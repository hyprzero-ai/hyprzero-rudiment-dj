//! Native Deck consumer of the common DSP SDK. This owns only transport/source
//! adaptation, never a copied resampler/time-stretcher. Explicit preparation
//! primes Key Lock even at unity, so a first live control cannot cold-start its
//! history. Unity without Key Lock/pitch retains an explicitly dry path.
//! Once activated, DSP stays active even at unity to avoid latency/bypass jumps.
//! Ordinary pause freezes prepared output/history. A control change while
//! paused re-primes the new settings at the paused head during the following
//! host blocks, so Play starts at them at once, without a cold stall or a slow
//! start at the old speed. Seek and hard Stop discard prepared output too.
use super::{Deck, Error, Frame, FrameSource, Playback, SourceFrame};
use hyprzero_rudiment_sdk::stretch::{Latency, QUANTUM, StereoStretch};
use std::ops::Range;
mod history;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Preparation {
    Ready,
    Work,
    Source,
}

/// Paused preparation per host block: the same bound as cold work during
/// playback, four SDK quanta for a 512-frame callback.
const PAUSED_PREPARATION_QUANTA: u32 = 4;

pub(crate) struct ProcessedDeck<S: FrameSource> {
    deck: Deck<S>,
    processor: StereoStretch,
    active: bool,
    // Public transport position is NOT this speculative source read cursor.
    read_position: usize,
    known_end: Option<usize>,
    fraction: f64,
    history: history::History,
    input: Vec<f32>,
    output: [f32; QUANTUM * 2],
    output_index: usize,
    source_steps: [f64; QUANTUM],
    preparation: Preparation,
    drain_left: Option<usize>,
    missed_this_block: bool,
    preroll_wait: usize,
    /// The tempo ratio, and a nudge on top of it: the deck plays at their
    /// product. The nudge bends the playing speed for a moment; the tempo the
    /// deck reports and leads with stays the ratio.
    speed: f64,
    nudge: f64,
}
impl<S: FrameSource> ProcessedDeck<S> {
    #[cfg(test)]
    pub fn new(source: S, rate: u32) -> Result<Self, Error> {
        Self::with_stretch(source, crate::native::tests_stretch(rate))
    }

    pub fn with_stretch(source: S, processor: StereoStretch) -> Result<Self, Error> {
        let input = vec![0.; processor.max_input_frames() * 2];
        let history = history::History::new(
            processor.drain_output_frames() * 2 + processor.max_input_frames() + 1,
        );
        let known_end = source.frames();
        Ok(Self {
            deck: Deck::new(source),
            processor,
            active: false,
            read_position: 0,
            known_end,
            fraction: 0.,
            history,
            input,
            output: [0.; QUANTUM * 2],
            output_index: QUANTUM,
            source_steps: [0.; QUANTUM],
            preparation: Preparation::Ready,
            drain_left: None,
            missed_this_block: false,
            preroll_wait: 0,
            speed: 1.,
            nudge: 1.,
        })
    }
    pub fn playback(&self) -> Playback {
        self.deck.playback()
    }
    pub fn buffering(&self) -> bool {
        self.deck.buffering()
    }
    pub fn preparation(&self) -> Preparation {
        self.preparation
    }
    pub fn latency(&self) -> Latency {
        if self.active {
            self.processor.latency()
        } else {
            Latency {
                source_lookahead: 0,
                pitch_output: 0,
            }
        }
    }
    pub fn play(&mut self) -> Result<(), Error> {
        if self.known_end == Some(self.deck.position) {
            return Err(Error::InvalidPosition);
        }
        self.deck.play()
    }
    pub fn pause(&mut self) {
        self.deck.pause();
    }
    pub fn stop(&mut self) {
        self.deck.pause();
        if self.active {
            self.reset();
        }
    }
    pub fn seek(&mut self, frame: usize) -> Result<(), Error> {
        if self.known_end.is_some_and(|end| frame > end) {
            return Err(Error::InvalidPosition);
        }
        self.deck.seek(frame)?;
        if self.known_end == Some(frame) {
            self.deck.pause();
            self.deck.ended = true;
        }
        if self.active {
            self.reset();
        }
        Ok(())
    }
    pub fn set_loop(&mut self, range: Option<Range<usize>>) -> Result<(), Error> {
        if range
            .as_ref()
            .is_some_and(|r| self.known_end.is_some_and(|end| r.end > end))
        {
            return Err(Error::InvalidLoop);
        }
        if range == self.deck.loop_range {
            return Ok(());
        }
        let position = self.deck.position;
        self.deck.set_loop(range)?;
        if self.active {
            if position != self.deck.position {
                // A genuinely different head still needs prepared source/DSP.
                self.reset();
            } else if let Some(range) = &self.deck.loop_range
                && !range.contains(&self.read_position)
            {
                // Keep queued PCM and its original source mapping; only future
                // reads adopt the new bounds. Do not replay or discard audio.
                // Reads that already ran past the new end continue one loop
                // length back, as if the loop had been on: the queued audio
                // plays out and the deck stays on the beat.
                let length = range.end - range.start;
                self.read_position = if self.read_position >= range.end {
                    range.start + (self.read_position - range.end) % length
                } else {
                    range.start
                };
            }
        }
        Ok(())
    }
    /// 0: speed, 1: semitones, 2: Key Lock (0/1), 3: nudge (a speed factor
    /// around 1). Accepted at the event offset; DSP changes begin at the next
    /// unprepared 128-frame quantum and slew.
    pub fn parameter(&mut self, index: u32, value: f64) -> Result<(), Error> {
        let mut controls = self.processor.target();
        match index {
            0 => self.speed = value,
            1 => controls.semitones = value,
            2 if value == 0. || value == 1. => controls.key_lock = value == 1.,
            3 if value.is_finite() && (0.9..=1.1).contains(&value) => self.nudge = value,
            _ => return Err(Error::InvalidParameter),
        }
        controls.speed = (self.speed * self.nudge).clamp(0.5, 2.);
        if controls == self.processor.target() {
            return Ok(());
        }
        self.processor
            .set_target(controls)
            .map_err(|_| Error::InvalidParameter)?;
        let needs_processing = controls.speed != 1. || controls.semitones != 0.;
        // Prepared output carries the settings it was made with, and the
        // stretcher applies a new speed only a window later. While paused,
        // start over at the paused head with the new settings; begin_block
        // primes them before Play (a SYNC tempo match lands in phase).
        // During playback the change slews in from the next quantum.
        if (!self.active && needs_processing) || (self.active && !self.deck.playing) {
            self.active = true;
            self.reset();
        }
        Ok(())
    }
    fn reset(&mut self) {
        self.processor.reset();
        self.read_position = self.deck.position;
        self.fraction = 0.;
        self.history.reset(self.deck.position);
        self.output_index = QUANTUM;
        self.source_steps.fill(0.);
        self.preparation = Preparation::Work;
        self.drain_left = None;
        self.deck.buffering = false;
    }
    /// Exclusive stopped-instance preparation, normally on a control worker
    /// before handoff. One unit processes at most one common SDK quantum. No
    /// device/transport time advances, no polling loop waits for missing PCM.
    pub fn prepare(&mut self, work: u32) -> Result<Preparation, Error> {
        if self.deck.playing || work == 0 {
            return Err(Error::InvalidParameter);
        }
        if !self.active && self.processor.target().key_lock {
            // Ready covers future live controls, not just the first dry frame.
            // Otherwise default Key Lock starts its spectral history only when
            // Sync first changes tempo, causing avoidable render-side buffering.
            self.active = true;
            self.reset();
        }
        if !self.active {
            // Explicit unity/Key Lock off needs no DSP. Check source readiness
            // without consuming even one sample or priming a spectral history.
            self.preparation = if self.known_end == Some(self.deck.position) {
                Preparation::Ready
            } else {
                match self.deck.source.read(self.deck.position)? {
                    SourceFrame::Pending => Preparation::Source,
                    SourceFrame::Ready(_) | SourceFrame::End => Preparation::Ready,
                }
            };
            return Ok(self.preparation);
        }
        for _ in 0..work {
            if self.output_index < QUANTUM {
                self.preroll_wait = 0;
                return Ok(Preparation::Ready);
            }
            self.prepare_output()?;
            if self.preparation != Preparation::Work {
                break;
            }
        }
        if self.preparation == Preparation::Ready {
            self.preroll_wait = 0;
        }
        Ok(self.preparation)
    }
    /// At most one failed source-window preparation per host callback. A slow
    /// page must not cause O(host_frames * input_window) repeated reads.
    /// A paused deck whose prepared output was discarded (a control change,
    /// seek or Stop) primes it here, a bounded amount per block, before Play.
    pub fn begin_block(&mut self) -> Result<(), Error> {
        self.missed_this_block = false;
        if self.active && !self.deck.playing && self.preparation == Preparation::Work {
            self.prepare(PAUSED_PREPARATION_QUANTA)?;
        }
        Ok(())
    }
    pub fn try_next_frame(&mut self) -> Result<Frame, Error> {
        if !self.active {
            let sample = self.deck.try_next_frame()?;
            self.preparation = if self.deck.buffering() {
                Preparation::Source
            } else {
                Preparation::Ready
            };
            return Ok(sample);
        }
        if !self.deck.playing {
            return Ok([0.; 2]);
        }
        if self.missed_this_block {
            self.deck.buffering = true;
            return Ok([0.; 2]);
        }
        if self.output_index == QUANTUM {
            if self.preroll_wait != 0 {
                self.preroll_wait -= 1;
                self.deck.buffering = true;
                return Ok([0.; 2]);
            }
            if !self.prepare_output()? {
                self.deck.buffering = true;
                if self.preparation == Preparation::Source {
                    self.missed_this_block = true;
                } else {
                    // Bound cold work by output frames, NOT device callbacks.
                    // A 512-frame callback may prepare four SDK quanta, just
                    // like ordinary processing, rather than stretch 100 ms of
                    // pre-roll into 400 ms. Reset/events cannot refill this
                    // budget within a quantum. No source-miss polling storm.
                    self.preroll_wait = QUANTUM - 1;
                }
                return Ok([0.; 2]);
            }
        }
        self.deck.buffering = false;
        let i = self.output_index;
        let output = [self.output[i * 2], self.output[i * 2 + 1]];
        self.output_index += 1;
        // Time comes from the SAME delayed quantum as this audio, not today's
        // control target or speculative read head. Integer/fraction stay split.
        self.advance(self.source_steps[i])?;
        Ok(output)
    }
    fn prepare_output(&mut self) -> Result<bool, Error> {
        let input_frames = self.processor.prepare().map_err(|_| Error::Processing)?;
        self.history.reserve(input_frames)?;
        let mut position = self.read_position;
        let mut end = self.known_end;
        for frame in 0..input_frames {
            self.history.record(frame, position);
            let sample = if end.is_some_and(|end| position >= end) {
                [0.; 2] // verified EOF padding only, never a missing page
            } else {
                if position > i64::MAX as usize {
                    return Err(Error::ClockExhausted);
                }
                match self.deck.source.read(position)? {
                    SourceFrame::Ready(sample) => {
                        position = position.checked_add(1).ok_or(Error::ClockExhausted)?;
                        if let Some(range) = &self.deck.loop_range
                            && position == range.end
                        {
                            position = range.start;
                        }
                        sample
                    }
                    SourceFrame::Pending => {
                        self.preparation = Preparation::Source;
                        return Ok(false);
                    }
                    SourceFrame::End => {
                        end = Some(position);
                        [0.; 2]
                    }
                }
            };
            self.input[frame * 2..frame * 2 + 2].copy_from_slice(&sample);
        }
        let timing = self
            .processor
            .process_timed(&self.input[..input_frames * 2], &mut self.output)
            .map_err(|_| Error::Processing)?;
        // Commit only a complete prepared quantum. A miss above changes neither
        // processor history, speculative cursor nor public playback position.
        self.read_position = position;
        self.history.commit(input_frames, position);
        self.known_end = end;
        self.source_steps = timing.source_steps;
        self.output_index = timing.discard;
        self.preparation = if timing.discard == QUANTUM {
            Preparation::Work
        } else {
            Preparation::Ready
        };
        Ok(self.preparation == Preparation::Ready)
    }
    fn advance(&mut self, speed: f64) -> Result<(), Error> {
        if let Some(left) = &mut self.drain_left {
            *left -= 1;
            if *left == 0 {
                self.deck.ended = true;
                self.pause();
            }
            return Ok(());
        }
        self.fraction += speed;
        let frames = self.fraction.floor() as usize;
        self.fraction -= frames as f64;
        let position = self.history.advance(frames)?;
        if position > i64::MAX as usize {
            return Err(Error::ClockExhausted);
        }
        if let Some(end) = self.known_end.filter(|end| position >= *end) {
            self.deck.position = end;
            // Preserve the real spectral tail after logical EOF. Stop All/pause
            // instead discard it immediately. This bounded conservative padding
            // is not a claim of sample-exact offline duration/trim.
            self.drain_left =
                Some(self.processor.drain_output_frames() - self.processor.latency().pitch_output);
        } else {
            self.deck.position = position;
        }
        Ok(())
    }
}
