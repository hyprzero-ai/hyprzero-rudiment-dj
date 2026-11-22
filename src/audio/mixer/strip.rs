use super::{Error, QUANTUM};
use ferment_audio_fx::{EQUALIZER, FILTER, Processor, Value};

/// The strip maps DJ controls to the shared Rust DSP and owns its scratch audio.
pub(super) struct Strip {
    eq: Processor,
    filter: Processor,
    gain_parameters: [usize; 3],
    filter_mode: usize,
    filter_cutoff: usize,
    filter_mix: usize,
    top: f64,
    gains: [f32; 3],
    sweep: f32,
    scratch: [[f32; QUANTUM]; 2],
}

impl Strip {
    pub fn new(rate: u32) -> Result<Self, Error> {
        let mut eq = Processor::new(EQUALIZER, rate, QUANTUM).map_err(processing)?;
        for band in 1..=8 {
            let on = parameter(&eq, &format!("b{band}_on"))?;
            eq.set_parameter(on, Value::Boolean(band <= 3))
                .map_err(processing)?;
        }
        for (band, kind, hz) in [(1, 1., 250_f64), (2, 0., 1000.), (3, 2., 4000.)] {
            let kind_index = parameter(&eq, &format!("b{band}_type"))?;
            let frequency = parameter(&eq, &format!("b{band}_freq"))?;
            eq.set_parameter(kind_index, Value::Number(kind))
                .map_err(processing)?;
            eq.set_parameter(frequency, Value::Number(hz.min(f64::from(rate) * 0.25)))
                .map_err(processing)?;
        }
        let gain_parameters = [
            parameter(&eq, "b1_gain")?,
            parameter(&eq, "b2_gain")?,
            parameter(&eq, "b3_gain")?,
        ];
        eq.set_enabled(false);

        let mut filter = Processor::new(FILTER, rate, QUANTUM).map_err(processing)?;
        let filter_mode = parameter(&filter, "mode")?;
        let filter_cutoff = parameter(&filter, "cutoff")?;
        let filter_mix = parameter(&filter, "mix")?;
        let top = (f64::from(rate) * 0.45).min(20_000.);
        filter
            .set_parameter(filter_cutoff, Value::Number(top))
            .map_err(processing)?;
        filter
            .set_parameter(filter_mix, Value::Number(0.))
            .map_err(processing)?;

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
                    .set_parameter(index, Value::Number(f64::from(gain)))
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
                self.filter
                    .set_parameter(index, Value::Number(value))
                    .map_err(processing)?;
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

fn parameter(processor: &Processor, id: &str) -> Result<usize, Error> {
    processor
        .unit()
        .parameters
        .iter()
        .position(|parameter| parameter.id == id)
        .ok_or(Error::Processing)
}

fn processing(_: ferment_audio_fx::Error) -> Error {
    Error::Processing
}
