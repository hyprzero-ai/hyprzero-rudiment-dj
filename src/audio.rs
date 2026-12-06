//! Offline probe, not a published ABI or a replacement for host media services.
//! Prepare/validate borrowed stereo PCM before rendering. This probe requires
//! equal source/device sample rates and unit playback speed; it does not pretend
//! to provide resampling, key lock, smoothing or realtime worker scheduling.
//! The native consumer's `processed` adapter separately adds tempo/pitch through
//! the common engine DSP SDK; the original offline probe remains unit-speed.
use std::ops::Range;
pub(crate) mod fx;
pub(crate) mod mixer;
pub(crate) mod processed;

pub type Frame = [f32; 2];
pub const MAX_BLOCK_FRAMES: usize = 4096;
/// The longest stereo track the host hands over in memory: its whole
/// resident budget. Longer tracks arrive as a stream.
const MAX_SOURCE_FRAMES: usize = hyprzero_rudiment_sdk::abi::MAX_SOURCE_SAMPLES / 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidSource,
    SampleRateMismatch,
    InvalidPosition,
    InvalidLoop,
    InvalidGain,
    InvalidBlock,
    ClockExhausted,
    SourceUnavailable,
    Processing,
    InvalidParameter,
}

#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    frames: &'a [Frame],
    sample_rate: u32,
}

impl<'a> Source<'a> {
    /// Control/preparation work, O(source length), never called from render.
    pub fn prepare(frames: &'a [Frame], sample_rate: u32) -> Result<Self, Error> {
        if !(8_000..=192_000).contains(&sample_rate)
            || frames.is_empty()
            || frames.len() > MAX_SOURCE_FRAMES
            || frames.iter().flatten().any(|n| !n.is_finite())
        {
            return Err(Error::InvalidSource);
        }
        Ok(Self {
            frames,
            sample_rate,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Playback {
    pub frame: u64,
    pub playing: bool,
}

/// Local processing seam; never passed as a Rust trait object across native ABI.
pub trait FrameSource {
    fn frames(&self) -> Option<usize>;
    fn read(&self, frame: usize) -> Result<SourceFrame, Error>;
}
pub enum SourceFrame {
    Ready(Frame),
    Pending,
    End,
}
impl FrameSource for Source<'_> {
    fn frames(&self) -> Option<usize> {
        Some(self.frames.len())
    }
    fn read(&self, frame: usize) -> Result<SourceFrame, Error> {
        Ok(self
            .frames
            .get(frame)
            .copied()
            .map_or(SourceFrame::End, SourceFrame::Ready))
    }
}
pub struct Deck<S: FrameSource> {
    source: S,
    position: usize,
    playing: bool,
    loop_range: Option<Range<usize>>,
    buffering: bool,
    ended: bool,
}

impl<S: FrameSource> Deck<S> {
    pub(crate) fn new(source: S) -> Self {
        Self {
            source,
            position: 0,
            playing: false,
            loop_range: None,
            buffering: false,
            ended: false,
        }
    }

    pub fn playback(&self) -> Playback {
        Playback {
            frame: self.position as u64,
            playing: self.playing,
        }
    }

    pub fn play(&mut self) -> Result<(), Error> {
        if self.ended || self.source.frames() == Some(self.position) {
            return Err(Error::InvalidPosition);
        }
        self.playing = true;
        Ok(())
    }

    pub fn pause(&mut self) {
        self.playing = false;
        self.buffering = false;
    }
    pub fn buffering(&self) -> bool {
        self.buffering
    }

    /// Seek may reach EOF when not looping. Outside an active loop is rejected.
    pub fn seek(&mut self, frame: usize) -> Result<(), Error> {
        if frame > i64::MAX as usize
            || self.source.frames().is_some_and(|n| frame > n)
            || self
                .loop_range
                .as_ref()
                .is_some_and(|r| !r.contains(&frame))
        {
            return Err(Error::InvalidPosition);
        }
        self.position = frame;
        self.buffering = false;
        self.ended = self.source.frames() == Some(frame);
        if self.ended {
            self.playing = false;
        }
        Ok(())
    }

    /// A half-open sample range. Setting a loop outside the current head moves
    /// it to the loop start without starting playback; rejection changes nothing.
    pub fn set_loop(&mut self, range: Option<Range<usize>>) -> Result<(), Error> {
        if let Some(r) = &range {
            if r.start >= r.end
                || r.end > i64::MAX as usize
                || self.source.frames().is_some_and(|n| r.end > n)
            {
                return Err(Error::InvalidLoop);
            }
            if !r.contains(&self.position) {
                self.position = r.start;
                self.ended = false;
            }
        }
        self.loop_range = range;
        self.buffering = false;
        Ok(())
    }

    pub(crate) fn try_next_frame(&mut self) -> Result<Frame, Error> {
        if !self.playing {
            return Ok([0.; 2]);
        }
        let frame = match self.source.read(self.position)? {
            SourceFrame::Ready(frame) => {
                self.buffering = false;
                frame
            }
            SourceFrame::Pending => {
                self.buffering = true;
                return Ok([0.; 2]);
            }
            SourceFrame::End => {
                self.ended = true;
                self.pause();
                return Ok([0.; 2]);
            }
        };
        self.position = self.position.checked_add(1).ok_or(Error::ClockExhausted)?;
        if let Some(range) = &self.loop_range {
            if self.position == range.end {
                self.position = range.start;
            }
        } else if self.source.frames() == Some(self.position) {
            self.playing = false;
            self.ended = true;
        }
        Ok(frame)
    }
}
impl Deck<Source<'_>> {
    pub(crate) fn next_frame(&mut self) -> Frame {
        // Resident sources cannot fail: no callbacks or unavailable pages.
        self.try_next_frame().expect("validated resident source")
    }
}

/// Linear crossfade for boundary tests, not a production DJ mixer curve.
pub struct Mixer {
    gains: [f32; 2],
    crossfade: f32,
    cue: [bool; 2],
}

impl Default for Mixer {
    fn default() -> Self {
        Self {
            gains: [1.; 2],
            crossfade: 0.5,
            cue: [false; 2],
        }
    }
}

impl Mixer {
    pub fn set_gains(&mut self, gains: [f32; 2]) -> Result<(), Error> {
        if gains
            .iter()
            .any(|g| !g.is_finite() || !(0. ..=2.).contains(g))
        {
            return Err(Error::InvalidGain);
        }
        self.gains = gains;
        Ok(())
    }

    pub fn set_crossfade(&mut self, position: f32) -> Result<(), Error> {
        if !position.is_finite() || !(0. ..=1.).contains(&position) {
            return Err(Error::InvalidGain);
        }
        self.crossfade = position;
        Ok(())
    }

    pub fn set_cue(&mut self, enabled: [bool; 2]) {
        self.cue = enabled;
    }

    pub(crate) fn mix(&self, a: Frame, b: Frame) -> (Frame, Frame) {
        let mut master = [0.; 2];
        let mut cue = [0.; 2];
        for channel in 0..2 {
            master[channel] = a[channel] * self.gains[0] * (1. - self.crossfade)
                + b[channel] * self.gains[1] * self.crossfade;
            // Pre-fader/crossfade audition; 0.5 headroom for two selected inputs.
            cue[channel] = (if self.cue[0] { a[channel] } else { 0. }
                + if self.cue[1] { b[channel] } else { 0. })
                * 0.5;
        }
        (master, cue)
    }
}

pub struct Rig<'a> {
    pub decks: [Deck<Source<'a>>; 2],
    pub mixer: Mixer,
    project: Playback,
    audio_frame: u64,
}

impl<'a> Rig<'a> {
    pub fn new(a: Source<'a>, b: Source<'a>) -> Result<Self, Error> {
        if a.sample_rate != b.sample_rate {
            return Err(Error::SampleRateMismatch);
        }
        Ok(Self {
            decks: [Deck::new(a), Deck::new(b)],
            mixer: Mixer::default(),
            project: Playback::default(),
            audio_frame: 0,
        })
    }

    pub fn project_playback(&self) -> Playback {
        self.project
    }

    pub fn audio_frame(&self) -> u64 {
        self.audio_frame
    }

    pub fn project_play(&mut self, playing: bool) {
        self.project.playing = playing;
    }

    pub fn project_seek(&mut self, frame: u64) {
        self.project.frame = frame;
    }

    pub fn stop_all(&mut self) {
        self.project.playing = false;
        for deck in &mut self.decks {
            deck.pause();
        }
    }

    /// Fixed upper bound, no allocation, locks, I/O or document access here.
    /// Invalid buffers/clock overflow leave outputs and playback unchanged.
    /// This is synchronous offline processing, not a callback timing guarantee.
    pub fn render(&mut self, master: &mut [Frame], cue: &mut [Frame]) -> Result<(), Error> {
        if master.len() != cue.len() || master.len() > MAX_BLOCK_FRAMES {
            return Err(Error::InvalidBlock);
        }
        let frames = master.len() as u64;
        let next_audio = self
            .audio_frame
            .checked_add(frames)
            .ok_or(Error::ClockExhausted)?;
        let next_project = if self.project.playing {
            self.project
                .frame
                .checked_add(frames)
                .ok_or(Error::ClockExhausted)?
        } else {
            self.project.frame
        };
        for (master, cue) in master.iter_mut().zip(cue.iter_mut()) {
            let a = self.decks[0].next_frame();
            let b = self.decks[1].next_frame();
            (*master, *cue) = self.mixer.mix(a, b);
        }
        self.audio_frame = next_audio;
        self.project.frame = next_project;
        Ok(())
    }
}
