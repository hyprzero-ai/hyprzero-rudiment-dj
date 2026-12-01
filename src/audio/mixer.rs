//! Native channel strips over the shared Ferment Family DSP. The original
//! `audio::Mixer` remains the explicitly unit-speed offline control fixture.
//! No device, project, source or GUI ownership. All scratch is prepared once.
mod strip;
#[cfg(test)]
mod tests;

use super::Error;
use strip::Strip;

pub(crate) const COUNT: usize = 18;
const QUANTUM: usize = 32;
const SLEW_SECONDS: f64 = 0.02;

pub(crate) struct Parameter {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub unit: &'static str,
    pub range: [f64; 3],
    pub toggle: bool,
}
const fn parameter(
    id: &'static str,
    name: &'static str,
    group: &'static str,
    unit: &'static str,
    range: [f64; 3],
) -> Parameter {
    Parameter {
        id,
        name,
        group,
        unit,
        range,
        toggle: false,
    }
}
// Stable native slot order; the manifest is generated from this same table.
pub(crate) const PARAMETERS: [Parameter; COUNT] = [
    parameter("crossfade", "Crossfader", "Mixer", "", [0., 1., 0.5]),
    parameter("gain-a", "Gain A", "Channel A", "linear", [0., 2., 1.]),
    parameter("gain-b", "Gain B", "Channel B", "linear", [0., 2., 1.]),
    Parameter {
        toggle: true,
        ..parameter("cue-a", "Cue A", "Headphones", "", [0., 1., 0.])
    },
    Parameter {
        toggle: true,
        ..parameter("cue-b", "Cue B", "Headphones", "", [0., 1., 0.])
    },
    parameter("fader-a", "Fader A", "Channel A", "linear", [0., 1., 1.]),
    parameter("fader-b", "Fader B", "Channel B", "linear", [0., 1., 1.]),
    parameter("low-a", "Low A", "Channel A", "dB", [-15., 15., 0.]),
    parameter("mid-a", "Mid A", "Channel A", "dB", [-15., 15., 0.]),
    parameter("high-a", "High A", "Channel A", "dB", [-15., 15., 0.]),
    parameter(
        "filter-a",
        "Filter A · LP / HP",
        "Channel A",
        "",
        [-1., 1., 0.],
    ),
    parameter("low-b", "Low B", "Channel B", "dB", [-15., 15., 0.]),
    parameter("mid-b", "Mid B", "Channel B", "dB", [-15., 15., 0.]),
    parameter("high-b", "High B", "Channel B", "dB", [-15., 15., 0.]),
    parameter(
        "filter-b",
        "Filter B · LP / HP",
        "Channel B",
        "",
        [-1., 1., 0.],
    ),
    parameter(
        "master-level",
        "Master level",
        "Mixer",
        "linear",
        [0., 1., 1.],
    ),
    parameter(
        "cue-level",
        "Headphone level",
        "Headphones",
        "linear",
        [0., 1., 1.],
    ),
    // Append, never renumber native slots. Existing projects keep their data;
    // the ordinary mixer now bypasses its legacy crossfader at centre gain.
    Parameter {
        toggle: true,
        ..parameter(
            "crossfade-bypass",
            "Bypass legacy crossfader",
            "Legacy",
            "",
            [0., 1., 1.],
        )
    },
];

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

pub(crate) struct Mixer {
    meters: [hyprzero_rudiments_sdk::meter::PeakMeter; 4],
    strips: [Strip; 2],
    parameters: [Slew; COUNT],
    slew_frames: u32,
    until_update: usize,
    controls: [[f32; COUNT]; QUANTUM],
    audio: [[[f32; QUANTUM]; 2]; 2],
}

impl Mixer {
    #[cfg(test)]
    pub fn new(rate: u32) -> Result<Self, Error> {
        Self::with_effects(rate, crate::native::tests_effects())
    }

    pub fn with_effects(
        rate: u32,
        effects: hyprzero_rudiments_sdk::effects::Effects,
    ) -> Result<Self, Error> {
        if !(8_000..=192_000).contains(&rate) {
            return Err(Error::InvalidSource);
        }
        Ok(Self {
            meters: std::array::from_fn(|_| {
                hyprzero_rudiments_sdk::meter::PeakMeter::new(rate).expect("validated sample rate")
            }),
            strips: [Strip::new(rate, effects)?, Strip::new(rate, effects)?],
            parameters: std::array::from_fn(|i| Slew::new(PARAMETERS[i].range[2])),
            slew_frames: (f64::from(rate) * SLEW_SECONDS).round() as u32,
            until_update: 0,
            controls: [[0.; COUNT]; QUANTUM],
            audio: [[[0.; QUANTUM]; 2]; 2],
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
        if channels == 0 || channels & !0b1111 != 0 {
            return Err(Error::InvalidBlock);
        }
        for (index, strip) in self.strips.iter_mut().enumerate() {
            if channels & (0b11 << (index * 2)) != 0 {
                strip.reset()?;
                self.meters[index].reset();
            }
        }
        Ok(())
    }
    /// Interleaved A L/R + B L/R to Master L/R + Cue L/R. A call can be split
    /// at any event/sample boundary without changing smoothing/control cadence.
    pub fn process(&mut self, inputs: &[f32], outputs: &mut [f32]) -> Result<(), Error> {
        if inputs.len() != outputs.len()
            || !inputs.len().is_multiple_of(4)
            || inputs.len() / 4 > super::MAX_BLOCK_FRAMES
        {
            return Err(Error::InvalidBlock);
        }
        let mut position = 0;
        while position < inputs.len() / 4 {
            if self.until_update == 0 {
                for channel in 0..2 {
                    let base = 7 + channel * 4;
                    self.strips[channel].configure(std::array::from_fn(|i| {
                        self.parameters[base + i].current as f32
                    }))?;
                }
                self.until_update = QUANTUM;
            }
            let count = self.until_update.min(inputs.len() / 4 - position);
            for frame in 0..count {
                self.controls[frame] = self.parameters.each_mut().map(Slew::next);
                for channel in 0..2 {
                    for side in 0..2 {
                        self.audio[channel][side][frame] = inputs
                            [(position + frame) * 4 + channel * 2 + side]
                            * self.controls[frame][1 + channel];
                    }
                }
            }
            for channel in 0..2 {
                let [left, right] = &mut self.audio[channel];
                self.strips[channel].process(&mut left[..count], &mut right[..count])?;
            }
            for frame in 0..count {
                let p = self.controls[frame];
                for channel in 0..2 {
                    self.meters[channel].push(
                        self.audio[channel][0][frame]
                            .abs()
                            .max(self.audio[channel][1][frame].abs()),
                    );
                }
                let crossfade = p[0] * (1. - p[17]) + 0.5 * p[17];
                for side in 0..2 {
                    let a = self.audio[0][side][frame];
                    let b = self.audio[1][side][frame];
                    outputs[(position + frame) * 4 + side] =
                        (a * p[5] * (1. - crossfade) + b * p[6] * crossfade) * p[15];
                    self.meters[side + 2].push(outputs[(position + frame) * 4 + side]);
                    // Post-trim/EQ/filter, pre-channel/cross/master faders.
                    outputs[(position + frame) * 4 + side + 2] =
                        (a * p[3] + b * p[4]) * 0.5 * p[16];
                }
            }
            self.until_update -= count;
            position += count;
        }
        Ok(())
    }
    pub fn meters(&self) -> hyprzero_rudiments_sdk::abi::Meters {
        let mut result = hyprzero_rudiments_sdk::abi::Meters {
            count: 4,
            ..Default::default()
        };
        for (out, meter) in result.values.iter_mut().zip(&self.meters) {
            *out = meter.read();
        }
        result
    }
}
