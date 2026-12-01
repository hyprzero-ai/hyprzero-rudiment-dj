use super::{Error, QUANTUM};
use hyprzero_rudiments_sdk::effects::{Effects, StereoEffect};

/// The strip maps DJ controls to the shared Rust DSP and owns its scratch audio.
pub(super) struct Strip {
    eq: StereoEffect,
    filter: StereoEffect,
    gain_parameters: [u32; 3],
    filter_mode: u32,
    filter_cutoff: u32,
    filter_mix: u32,
    top: f64,
    gains: [f32; 3],
    sweep: f32,
    scratch: [[f32; QUANTUM]; 2],
}

impl Strip {
    pub fn new(rate: u32, effects: Effects) -> Result<Self, Error> {
        let mut eq = effects
            .create("ferment.eq.v1", rate, QUANTUM as u32)
            .map_err(processing)?;
        for band in 1..=8 {
            let on = eq.parameter(&format!("b{band}_on")).map_err(processing)?;
            eq.set_bool(on, band <= 3).map_err(processing)?;
        }
        for (band, kind, hz) in [(1, 1., 250_f64), (2, 0., 1000.), (3, 2., 4000.)] {
            let kind_index = eq.parameter(&format!("b{band}_type")).map_err(processing)?;
            let frequency = eq.parameter(&format!("b{band}_freq")).map_err(processing)?;
            eq.set_number(kind_index, kind).map_err(processing)?;
            eq.set_number(frequency, hz.min(f64::from(rate) * 0.25))
                .map_err(processing)?;
        }
        let gain_parameters = [
            eq.parameter("b1_gain").map_err(processing)?,
            eq.parameter("b2_gain").map_err(processing)?,
            eq.parameter("b3_gain").map_err(processing)?,
        ];
        eq.set_enabled(false);

        let mut filter = effects
            .create("ferment.filter.v1", rate, QUANTUM as u32)
            .map_err(processing)?;
        let filter_mode = filter.parameter("mode").map_err(processing)?;
        let filter_cutoff = filter.parameter("cutoff").map_err(processing)?;
        let filter_mix = filter.parameter("mix").map_err(processing)?;
        let top = (f64::from(rate) * 0.45).min(20_000.);
        filter.set_number(filter_cutoff, top).map_err(processing)?;
        filter.set_number(filter_mix, 0.).map_err(processing)?;

        Ok(Self {
            eq,
            filter,
            gain_parameters,
            filter_mode,
            filter_cutoff,
            filter_mix,
            top,
            gains: [0.; 3],
            sweep: 0.,
            scratch: [[0.; QUANTUM]; 2],
        })
    }

    pub fn configure(&mut self, [low, mid, high, sweep]: [f32; 4]) -> Result<(), Error> {
        let gains = [low, mid, high];
        if gains != self.gains {
            if self.gains == [0.; 3] {
                // The shared EQ warms its history in bypass. A neutral DJ
                // strip starts with fresh history when the bands are engaged.
                self.eq.reset();
            }
            for (index, gain) in self.gain_parameters.into_iter().zip(gains) {
                self.eq
                    .set_number(index, f64::from(gain))
                    .map_err(processing)?;
            }
            self.eq.set_enabled(gains != [0.; 3]);
            self.gains = gains;
        }
        if sweep != self.sweep {
            let high_pass = sweep > 0.;
            let depth = f64::from(sweep.abs().min(1.));
            let exponent = if high_pass { depth } else { 1. - depth };
            let cutoff = 20. * (self.top / 20.).powf(exponent);
            let mix = (depth * 20.).min(1.) * 100.;
            for (index, value) in [
                (self.filter_mode, f64::from(high_pass)),
                (self.filter_cutoff, cutoff),
                (self.filter_mix, mix),
            ] {
                self.filter.set_number(index, value).map_err(processing)?;
            }
            self.sweep = sweep;
        }
        Ok(())
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) -> Result<(), Error> {
        let [scratch_l, scratch_r] = &mut self.scratch;
        let frames = left.len();
        let scratch_l = &mut scratch_l[..frames];
        let scratch_r = &mut scratch_r[..frames];
        self.eq
            .process(left, right, scratch_l, scratch_r)
            .map_err(processing)?;
        self.filter
            .process(scratch_l, scratch_r, left, right)
            .map_err(processing)
    }

    pub fn reset(&mut self) -> Result<(), Error> {
        self.eq.reset();
        self.filter.reset();
        Ok(())
    }
}

fn processing(_: hyprzero_rudiments_sdk::abi::Status) -> Error {
    Error::Processing
}
