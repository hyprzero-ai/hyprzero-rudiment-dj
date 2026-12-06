use crate::abi::Meter;

/// Reusable sample-domain ballistics. Construction is off audio; push/reset
/// allocate nothing. Instant attack, 60 dB/s release, 1 s peak hold followed by
/// 12 dB/s fall, 2 s overload hold. This is not an oversampled true-peak meter.
pub struct PeakMeter {
    value: Meter,
    rate: u32,
    release: f32,
    peak_release: f32,
    held: u32,
    clipped: u32,
}
impl PeakMeter {
    pub fn new(rate: u32) -> Option<Self> {
        (1..=384_000).contains(&rate).then(|| Self {
            value: Meter::default(),
            rate,
            release: 10_f32.powf(-60. / (20. * rate as f32)),
            peak_release: 10_f32.powf(-12. / (20. * rate as f32)),
            held: 0,
            clipped: 0,
        })
    }
    pub fn push(&mut self, sample: f32) {
        let v = if sample.is_finite() { sample.abs() } else { 0. };
        self.value.level = v.max(self.value.level * self.release);
        if v >= self.value.peak {
            self.value.peak = v;
            self.held = self.rate;
        } else if self.held > 0 {
            self.held -= 1;
        } else {
            self.value.peak = v.max(self.value.peak * self.peak_release);
        }
        if v >= 1. {
            self.clipped = self.rate * 2;
        } else {
            self.clipped = self.clipped.saturating_sub(1);
        }
        self.value.clipped = u32::from(self.clipped > 0);
        if self.value.level < 1e-12 {
            self.value.level = 0.;
        }
        if self.value.peak < 1e-12 {
            self.value.peak = 0.;
        }
    }
    pub fn read(&self) -> Meter {
        self.value
    }
    pub fn reset(&mut self) {
        self.value = Meter::default();
        self.held = 0;
        self.clipped = 0;
    }
}
