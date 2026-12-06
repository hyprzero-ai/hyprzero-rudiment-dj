//! Native channel strips over the shared Ferment Family DSP. The original
//! `audio::Mixer` remains the explicitly unit-speed offline control fixture.
//! No device, project, source or GUI ownership. All scratch is prepared once.
mod strip;
#[cfg(test)]
mod tests;

use super::Error;
use strip::Strip;

pub(crate) use crate::parameters::COUNT;
use crate::parameters::PARAMETERS;
const QUANTUM: usize = 32;
const SLEW_SECONDS: f64 = 0.02;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Slew {
    current: f64,
    target: f64,
    step: f64,
    remaining: u32,
}
impl Slew {
    fn new(value: f64) -> Self {
        Self {
            current: value,
            target: value,
            step: 0.,
            remaining: 0,
        }
    }
    fn set(&mut self, value: f64, frames: u32) {
        if value == self.target {
            return;
        }
        self.target = value;
        self.remaining = frames;
        self.step = (value - self.current) / f64::from(frames);
    }
    fn next(&mut self) -> f32 {
        let value = self.current as f32;
        if self.remaining > 0 {
            self.remaining -= 1;
            self.current = if self.remaining == 0 {
                self.target
            } else {
                self.current + self.step
            };
        }
        value
    }
    fn settle(&mut self) {
        *self = Self::new(self.target);
    }
}

// A/B and the master retain their published parameter and meter slots.
struct StripSlots {
    gain: usize,
    eq: usize,
    meter: usize,
    sends: [usize; 2],
}
const STRIPS: [StripSlots; 4] = [
    StripSlots {
        gain: 1,
        eq: 7,
        meter: 0,
        sends: [33, 34],
    },
    StripSlots {
        gain: 2,
        eq: 11,
        meter: 1,
        sends: [35, 36],
    },
    StripSlots {
        gain: 18,
        eq: 21,
        meter: 4,
        sends: [37, 38],
    },
    StripSlots {
        gain: 25,
        eq: 28,
        meter: 5,
        sends: [39, 40],
    },
];

pub(crate) struct Mixer {
    meters: [hyprzero_rudiment_sdk::meter::PeakMeter; 6],
    strips: [Strip; 4],
    parameters: [Slew; COUNT],
    slew_frames: u32,
    until_update: usize,
    controls: [[f32; COUNT]; QUANTUM],
    audio: [[[f32; QUANTUM]; 2]; 4],
}

impl Mixer {
    #[cfg(test)]
    pub fn new(rate: u32) -> Result<Self, Error> {
        Self::with_effects(rate, crate::native::tests_effects())
    }

    pub fn with_effects(
        rate: u32,
        effects: hyprzero_rudiment_sdk::effects::Effects,
    ) -> Result<Self, Error> {
        if !(8_000..=192_000).contains(&rate) {
            return Err(Error::InvalidSource);
        }
        Ok(Self {
            meters: std::array::from_fn(|_| {
                hyprzero_rudiment_sdk::meter::PeakMeter::new(rate).expect("validated sample rate")
            }),
            strips: [
                Strip::new(rate, effects)?,
                Strip::new(rate, effects)?,
                Strip::new(rate, effects)?,
                Strip::new(rate, effects)?,
            ],
            parameters: std::array::from_fn(|i| Slew::new(PARAMETERS[i].range[2])),
            slew_frames: (f64::from(rate) * SLEW_SECONDS).round() as u32,
            until_update: 0,
            controls: [[0.; COUNT]; QUANTUM],
            audio: [[[0.; QUANTUM]; 2]; 4],
        })
    }
    pub fn parameter(&mut self, index: u32, value: f64) -> Result<(), Error> {
        let i = index as usize;
        let Some(spec) = PARAMETERS.get(i) else {
            return Err(Error::InvalidParameter);
        };
        if !value.is_finite()
            || !(spec.range[0]..=spec.range[1]).contains(&value)
            || (spec.toggle && value != 0. && value != 1.)
        {
            return Err(Error::InvalidParameter);
        }
        if self.parameters[i].target != value {
            self.parameters[i].set(value, self.slew_frames);
            self.until_update = 0;
        }
        Ok(())
    }
    /// Worker-side initial configuration, or explicit hard Stop All. Not a live
    /// smoothing bypass for ordinary edits. Clears tails without allocating.
    pub fn reset(&mut self) -> Result<(), Error> {
        for meter in &mut self.meters {
            meter.reset();
        }
        for value in &mut self.parameters {
            value.settle();
        }
        for strip in &mut self.strips {
            strip.reset()?;
        }
        self.until_update = 0;
        Ok(())
    }
    /// Forget signal history from affected stereo inputs. Either side retires
    /// its whole strip; the other strip, parameter ramps and coefficient-update
    /// cadence remain intact. Scratch is overwritten before use, not queued PCM.
    pub fn retire_inputs(&mut self, channels: u32) -> Result<(), Error> {
        if channels == 0 || channels & !0xff != 0 {
            return Err(Error::InvalidBlock);
        }
        for (index, strip) in self.strips.iter_mut().enumerate() {
            if channels & (0b11 << (index * 2)) != 0 {
                strip.reset()?;
                self.meters[STRIPS[index].meter].reset();
            }
        }
        Ok(())
    }
    /// Four interleaved stereo inputs to Master L/R, Cue L/R and, when the
    /// caller provides eight output channels, two post-fader stereo send buses.
    /// The four-channel form keeps offline qualification fixtures compatible.
    pub fn process(&mut self, inputs: &[f32], outputs: &mut [f32]) -> Result<(), Error> {
        if !inputs.len().is_multiple_of(8) || inputs.len() / 8 > super::MAX_BLOCK_FRAMES {
            return Err(Error::InvalidBlock);
        }
        let frames = inputs.len() / 8;
        let stride = if outputs.len() == frames * 4 {
            4
        } else if outputs.len() == frames * 8 {
            8
        } else {
            return Err(Error::InvalidBlock);
        };
        let mut position = 0;
        while position < inputs.len() / 8 {
            if self.until_update == 0 {
                for (channel, slots) in STRIPS.iter().enumerate() {
                    let base = slots.eq;
                    self.strips[channel].configure(std::array::from_fn(|i| {
                        self.parameters[base + i].current as f32
                    }))?;
                }
                self.until_update = QUANTUM;
            }
            let count = self.until_update.min(inputs.len() / 8 - position);
            for frame in 0..count {
                self.controls[frame] = self.parameters.each_mut().map(Slew::next);
                for (channel, slots) in STRIPS.iter().enumerate() {
                    for side in 0..2 {
                        self.audio[channel][side][frame] = inputs
                            [(position + frame) * 8 + channel * 2 + side]
                            * self.controls[frame][slots.gain];
                    }
                }
            }
            for channel in 0..4 {
                let [left, right] = &mut self.audio[channel];
                self.strips[channel].process(&mut left[..count], &mut right[..count])?;
            }
            for frame in 0..count {
                let p = self.controls[frame];
                for (channel, slots) in STRIPS.iter().enumerate() {
                    self.meters[slots.meter].push(
                        self.audio[channel][0][frame]
                            .abs()
                            .max(self.audio[channel][1][frame].abs()),
                    );
                }
                let crossfade = p[0] * (1. - p[17]) + 0.5 * p[17];
                for side in 0..2 {
                    let a = self.audio[0][side][frame];
                    let b = self.audio[1][side][frame];
                    let c = self.audio[2][side][frame];
                    let d = self.audio[3][side][frame];
                    let post = [a * p[5], b * p[6], c * p[20], d * p[27]];
                    let offset = (position + frame) * stride + side;
                    let dry = (post[0] * (1. - crossfade)
                        + post[1] * crossfade
                        + 0.5 * (post[2] + post[3]))
                        * p[15];
                    outputs[offset] = dry;
                    self.meters[side + 2].push(dry);
                    // Post-trim/EQ/filter, pre-channel/cross/master faders.
                    outputs[offset + 2] =
                        (a * p[3] + b * p[4] + c * p[19] + d * p[26]) * 0.5 * p[16];
                    if stride == 8 {
                        for send in 0..2 {
                            outputs[offset + 4 + send * 2] = 0.5
                                * STRIPS.iter().enumerate().fold(0., |sum, (channel, slots)| {
                                    sum + post[channel] * p[slots.sends[send]]
                                });
                        }
                    }
                }
            }
            self.until_update -= count;
            position += count;
        }
        Ok(())
    }
    pub fn meters(&self) -> hyprzero_rudiment_sdk::abi::Meters {
        let mut result = hyprzero_rudiment_sdk::abi::Meters {
            count: 6,
            ..Default::default()
        };
        for (out, meter) in result.values.iter_mut().zip(&self.meters) {
            *out = meter.read();
        }
        result
    }
}
