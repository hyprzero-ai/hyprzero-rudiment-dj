//! Two shared post-fader send effects and the final stereo master gain.
//! Handles and scratch are prepared before the callback; render never allocates.
use super::Error;
use hyprzero_rudiment_sdk::effects::{Effects, StereoEffect};

const QUANTUM: usize = 32;
const TRANSITION_MS: u32 = 5;

/// The rack's parameters, in manifest order: the two effect choices, the
/// master level, then seven for each send ([`SEND_PARAMETERS`]).
pub(crate) const PARAMETERS: u32 = 3 + 2 * SEND_PARAMETERS.len() as u32;

/// Each send's parameters after the first three: the host effect parameter
/// each sets (none for the return) and its manifest range.
const SEND_PARAMETERS: [(Effect, &str, f64, f64); 7] = [
    // A beat fraction ([`beats`]); the delay follows the node's tempo.
    (Effect::Delay, "note", 0., 14.),
    (Effect::Delay, "feedback", 0., 95.),
    (Effect::Delay, "high_cut", 1000., 20000.),
    (Effect::Reverb, "room", 10., 200.),
    (Effect::Reverb, "decay", 0.1, 30.),
    (Effect::Reverb, "high_damping", 1., 10.),
    (Effect::Return, "", 0., 1.),
];

/// The delay's time as one of fifteen beat fractions, shortest first: each
/// of 1/16, 1/8, 1/4, 1/2 and 1/1 as a triplet, straight and dotted. Returns
/// the host delay's note and rhythm choices.
fn beats(index: f64) -> (f64, f64) {
    let index = index.round() as usize;
    // The host's rhythms are Straight, Dotted and Triplet.
    let rhythm = [2., 0., 1.][index % 3];
    ((index / 3) as f64, rhythm)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    Delay,
    Reverb,
    Return,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Off,
    Delay,
    Reverb,
}
impl Choice {
    fn from_number(value: f64) -> Option<Self> {
        match value {
            0. => Some(Self::Off),
            1. => Some(Self::Delay),
            2. => Some(Self::Reverb),
            _ => None,
        }
    }
}

struct Slot {
    delay: StereoEffect,
    reverb: StereoEffect,
    /// Host handles of the send's effect parameters, as `SEND_PARAMETERS`.
    handles: [u32; 6],
    /// The host delay's rhythm, set with its note.
    rhythm: u32,
    /// How much of the effect goes to the master, slewed like the master.
    gain: Slew,
    active: Choice,
    previous: Choice,
    engaged: [bool; 2],
    remaining: u32,
    transition: u32,
    result: [[[f32; QUANTUM]; 2]; 2],
}
impl Slot {
    fn new(effects: Effects, rate: u32, active: Choice) -> Result<Self, Error> {
        let mut delay = effects
            .create("ferment.delay.v1", rate, QUANTUM as u32)
            .map_err(|_| Error::Processing)?;
        let mut reverb = effects
            .create("ferment.reverb.v1", rate, QUANTUM as u32)
            .map_err(|_| Error::Processing)?;
        for effect in [&mut delay, &mut reverb] {
            let mix = effect.parameter("mix").map_err(|_| Error::Processing)?;
            effect
                .set_number(mix, 100.)
                .map_err(|_| Error::Processing)?;
        }
        // The delay keeps time in beats of the tempo it is given.
        let sync = delay.parameter("sync").map_err(|_| Error::Processing)?;
        delay.set_bool(sync, true).map_err(|_| Error::Processing)?;
        let rhythm = delay.parameter("rhythm").map_err(|_| Error::Processing)?;
        let mut handles = [0; 6];
        for (handle, (effect, key, ..)) in handles.iter_mut().zip(SEND_PARAMETERS) {
            *handle = match effect {
                Effect::Delay => delay.parameter(key),
                Effect::Reverb => reverb.parameter(key),
                Effect::Return => unreachable!("the return is the rack's own"),
            }
            .map_err(|_| Error::Processing)?;
        }
        Ok(Self {
            delay,
            reverb,
            handles,
            rhythm,
            gain: Slew::new(1., (rate / 50).max(1)),
            active,
            previous: active,
            engaged: [false; 2],
            remaining: 0,
            transition: (rate * TRANSITION_MS / 1000).max(1),
            result: [[[0.; QUANTUM]; 2]; 2],
        })
    }

    fn select(&mut self, next: Choice) {
        if next == self.active {
            return;
        }
        if self.remaining > 0 && next == self.previous {
            std::mem::swap(&mut self.active, &mut self.previous);
            self.remaining = self.transition - self.remaining;
            return;
        }
        if self.remaining > 0 {
            self.clear(self.previous);
        }
        self.previous = self.active;
        self.active = next;
        self.remaining = self.transition;
    }

    fn clear(&mut self, choice: Choice) {
        match choice {
            Choice::Delay => {
                self.delay.reset();
                self.engaged[0] = false;
            }
            Choice::Reverb => {
                self.reverb.reset();
                self.engaged[1] = false;
            }
            Choice::Off => {}
        }
    }

    fn process_effect(
        &mut self,
        choice: Choice,
        plane: usize,
        input: &[[f32; QUANTUM]; 2],
        frames: usize,
        signal: bool,
    ) -> Result<(), Error> {
        let [left, right] = &input;
        let [out_l, out_r] = &mut self.result[plane];
        let effect = match choice {
            Choice::Off => None,
            Choice::Delay => {
                self.engaged[0] |= signal;
                self.engaged[0].then_some(&mut self.delay)
            }
            Choice::Reverb => {
                self.engaged[1] |= signal;
                self.engaged[1].then_some(&mut self.reverb)
            }
        };
        if let Some(effect) = effect {
            effect
                .process(
                    &left[..frames],
                    &right[..frames],
                    &mut out_l[..frames],
                    &mut out_r[..frames],
                )
                .map_err(|_| Error::Processing)
        } else {
            out_l[..frames].fill(0.);
            out_r[..frames].fill(0.);
            Ok(())
        }
    }

    fn process(&mut self, input: &[[f32; QUANTUM]; 2], frames: usize) -> Result<(), Error> {
        let signal = input
            .iter()
            .any(|channel| channel[..frames].iter().any(|&sample| sample != 0.));
        self.process_effect(self.active, 0, input, frames, signal)?;
        if self.remaining > 0 && self.previous != self.active {
            self.process_effect(self.previous, 1, input, frames, signal)?;
        }
        Ok(())
    }

    /// One of the send's effect parameters, `which` as `SEND_PARAMETERS`.
    fn set(&mut self, which: usize, value: f64) -> Result<(), Error> {
        let (effect, _, low, high) = SEND_PARAMETERS[which];
        if !value.is_finite() || !(low..=high).contains(&value) {
            return Err(Error::InvalidParameter);
        }
        if which == 0 {
            let (note, rhythm) = beats(value);
            return self
                .delay
                .set_number(self.handles[0], note)
                .and_then(|()| self.delay.set_number(self.rhythm, rhythm))
                .map_err(|_| Error::InvalidParameter);
        }
        match effect {
            Effect::Delay => self.delay.set_number(self.handles[which], value),
            Effect::Reverb => self.reverb.set_number(self.handles[which], value),
            Effect::Return => {
                self.gain.to(value as f32);
                return Ok(());
            }
        }
        .map_err(|_| Error::InvalidParameter)
    }

    fn sample(&self, side: usize, frame: usize) -> f32 {
        let gain = self.gain.value;
        if self.remaining == 0 {
            return self.result[0][side][frame] * gain;
        }
        let before = self.remaining as f32 / self.transition as f32;
        (self.result[0][side][frame] * (1. - before) + self.result[1][side][frame] * before) * gain
    }

    fn advance(&mut self) {
        self.gain.advance();
        self.remaining = self.remaining.saturating_sub(1);
        if self.remaining == 0 && self.previous != self.active {
            self.clear(self.previous);
            self.previous = self.active;
        }
    }

    fn reset(&mut self) {
        self.clear(Choice::Delay);
        self.clear(Choice::Reverb);
        self.previous = self.active;
        self.remaining = 0;
    }
}

/// A gain that moves to a new value over a fiftieth of a second, so a turned
/// knob does not click.
struct Slew {
    value: f32,
    target: f32,
    step: f32,
    remaining: u32,
    frames: u32,
}
impl Slew {
    fn new(value: f32, frames: u32) -> Self {
        Self {
            value,
            target: value,
            step: 0.,
            remaining: 0,
            frames,
        }
    }
    fn to(&mut self, target: f32) {
        if target != self.target {
            self.target = target;
            self.remaining = self.frames;
            self.step = (target - self.value) / self.frames as f32;
        }
    }
    fn advance(&mut self) {
        if self.remaining > 0 {
            self.remaining -= 1;
            self.value = if self.remaining == 0 {
                self.target
            } else {
                self.value + self.step
            };
        }
    }
    fn settle(&mut self) {
        self.value = self.target;
        self.remaining = 0;
    }
}

pub(crate) struct Rack {
    slots: [Slot; 2],
    send: [[[f32; QUANTUM]; 2]; 2],
    master: Slew,
}
impl Rack {
    pub fn with_effects(rate: u32, effects: Effects) -> Result<Self, Error> {
        if !(8_000..=192_000).contains(&rate) {
            return Err(Error::InvalidSource);
        }
        Ok(Self {
            slots: [
                Slot::new(effects, rate, Choice::Delay)?,
                Slot::new(effects, rate, Choice::Reverb)?,
            ],
            send: [[[0.; QUANTUM]; 2]; 2],
            master: Slew::new(1., (rate / 50).max(1)),
        })
    }

    #[cfg(test)]
    pub fn new(rate: u32) -> Result<Self, Error> {
        Self::with_effects(rate, crate::native::tests_effects())
    }

    pub fn parameter(&mut self, index: u32, value: f64) -> Result<(), Error> {
        match index {
            0 | 1 => {
                let choice = Choice::from_number(value).ok_or(Error::InvalidParameter)?;
                self.slots[index as usize].select(choice);
            }
            2 if value.is_finite() && (0. ..=1.).contains(&value) => self.master.to(value as f32),
            3..PARAMETERS => {
                let index = (index - 3) as usize;
                let count = SEND_PARAMETERS.len();
                self.slots[index / count].set(index % count, value)?;
            }
            _ => return Err(Error::InvalidParameter),
        }
        Ok(())
    }

    pub fn process(&mut self, inputs: &[f32], outputs: &mut [f32]) -> Result<(), Error> {
        if !inputs.len().is_multiple_of(6)
            || outputs.len() != inputs.len() / 3
            || inputs.len() / 6 > super::MAX_BLOCK_FRAMES
        {
            return Err(Error::InvalidBlock);
        }
        let frames = inputs.len() / 6;
        for start in (0..frames).step_by(QUANTUM) {
            let count = (frames - start).min(QUANTUM);
            for i in 0..count {
                for slot in 0..2 {
                    for side in 0..2 {
                        self.send[slot][side][i] = inputs[(start + i) * 6 + 2 + slot * 2 + side];
                    }
                }
            }
            for slot in 0..2 {
                self.slots[slot].process(&self.send[slot], count)?;
            }
            for i in 0..count {
                let wet = [
                    self.slots[0].sample(0, i) + self.slots[1].sample(0, i),
                    self.slots[0].sample(1, i) + self.slots[1].sample(1, i),
                ];
                for side in 0..2 {
                    outputs[(start + i) * 2 + side] =
                        (inputs[(start + i) * 6 + side] + wet[side]) * self.master.value;
                }
                for slot in &mut self.slots {
                    slot.advance();
                }
                self.master.advance();
            }
        }
        Ok(())
    }

    pub fn retire_inputs(&mut self, channels: u32) -> Result<(), Error> {
        if channels == 0 || channels & !0x3f != 0 {
            return Err(Error::InvalidBlock);
        }
        for (slot, pair) in [(0, 0b001100), (1, 0b110000)] {
            if channels & pair != 0 {
                self.slots[slot].reset();
            }
        }
        Ok(())
    }

    pub fn reset(&mut self) {
        for slot in &mut self.slots {
            slot.reset();
            slot.gain.settle();
        }
        self.master.settle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_path_is_transparent_and_master_controls_wet_and_dry() {
        let mut rack = Rack::new(48_000).unwrap();
        let input = [0.25, -0.25, 0., 0., 0., 0.].repeat(64);
        let mut output = [0.; 128];
        rack.process(&input, &mut output).unwrap();
        assert!(
            output
                .as_chunks::<2>()
                .0
                .iter()
                .all(|frame| *frame == [0.25, -0.25])
        );
        rack.parameter(2, 0.).unwrap();
        rack.reset();
        rack.process(&input, &mut output).unwrap();
        assert!(output.iter().all(|value| *value == 0.));
    }

    #[test]
    fn delay_and_reverb_sends_make_wet_audio_and_off_silences_them() {
        let mut rack = Rack::new(48_000).unwrap();
        let mut input = [0.; 128 * 6];
        input[2] = 1.;
        input[4] = 1.;
        let mut output = [0.; 128 * 2];
        let mut wet_peak = 0_f32;
        for block in 0..130 {
            rack.process(&input, &mut output).unwrap();
            if block == 0 {
                input.fill(0.);
            }
            wet_peak = wet_peak.max(output.iter().copied().map(f32::abs).fold(0., f32::max));
        }
        assert!(wet_peak > 0.01, "wet effects must receive the impulse");
        rack.parameter(0, 0.).unwrap();
        rack.parameter(1, 0.).unwrap();
        for _ in 0..4 {
            rack.process(&input, &mut output).unwrap();
        }
        assert!(output.iter().all(|sample| sample.abs() < 1e-6));
    }

    #[test]
    fn each_send_takes_its_effect_settings_and_its_return_level() {
        let wet_peak = |rack: &mut Rack| {
            let mut input = [0.; 128 * 6];
            input[2] = 1.;
            input[4] = 1.;
            let mut output = [0.; 128 * 2];
            let mut peak = 0_f32;
            for block in 0..130 {
                rack.process(&input, &mut output).unwrap();
                if block == 0 {
                    input.fill(0.);
                }
                peak = peak.max(output.iter().copied().map(f32::abs).fold(0., f32::max));
            }
            peak
        };
        let mut rack = Rack::new(48_000).unwrap();
        // Delay time, feedback and filter, then reverb size, decay, damping.
        for (index, value) in [
            (3, 4.),
            (4, 50.),
            (5, 6000.),
            (13, 40.),
            (14, 1.5),
            (15, 4.),
        ] {
            rack.parameter(index, value).unwrap();
        }
        assert!(wet_peak(&mut rack) > 0.01);
        // Both returns down: the sends are silent, the rack takes no new value
        // outside a parameter's range.
        rack.parameter(9, 0.).unwrap();
        rack.parameter(16, 0.).unwrap();
        rack.reset();
        assert!(wet_peak(&mut rack) < 1e-6);
        assert!(rack.parameter(4, 96.).is_err());
        assert!(rack.parameter(3, 15.).is_err());
        // Beat fractions: a dotted 1/8 is the 1/8 note, dotted.
        assert_eq!(beats(5.), (1., 1.));
        assert_eq!(beats(7.), (2., 0.));
        assert_eq!(beats(0.), (0., 2.));
        assert!(rack.parameter(PARAMETERS, 0.).is_err());
    }

    #[test]
    fn returning_to_an_effect_does_not_replay_an_old_tail() {
        let mut rack = Rack::new(48_000).unwrap();
        let mut input = [0.; 128 * 6];
        input[2] = 1.;
        let mut output = [0.; 128 * 2];
        rack.process(&input, &mut output).unwrap();
        input.fill(0.);
        rack.parameter(0, 0.).unwrap();
        for _ in 0..4 {
            rack.process(&input, &mut output).unwrap();
        }
        rack.parameter(0, 1.).unwrap();
        for _ in 0..200 {
            rack.process(&input, &mut output).unwrap();
            assert!(output.iter().all(|sample| sample.abs() < 1e-6));
        }
    }
}
