//! Optional versioned metering extension to ABI 6. No change to Api/Observation.
use super::{Status, c_void};

pub const METERS_ENTRY: &[u8] = b"ferment_dsp_meters_v1\0";
pub const MAX_METERS: usize = 16;

/// Nonnegative linear sample peaks (1 = 0 dBFS), not loudness or true-peak.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meter {
    pub level: f32,
    pub peak: f32,
    pub clipped: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meters {
    pub count: u32,
    pub values: [Meter; MAX_METERS],
}
impl Meters {
    pub fn valid(&self) -> bool {
        self.count as usize <= MAX_METERS
            && self.values[..self.count.min(MAX_METERS as u32) as usize]
                .iter()
                .all(|m| {
                    m.level.is_finite()
                        && m.level >= 0.
                        && m.peak.is_finite()
                        && m.peak >= 0.
                        && m.clipped <= 1
                })
    }
}
/// Optional symbol, called exclusively immediately after successful process.
/// `handle` is the same live instance; out is writable for exactly `size` bytes.
/// Reject an unknown size without writing. No allocation, I/O, blocking, clock
/// advancement, destructive read/reset or retained pointers. Count 0 = absent.
/// All metering advances on processed samples, independent of UI polling.
pub type ReadMeters =
    unsafe extern "C" fn(handle: *mut c_void, size: u32, out: *mut Meters) -> Status;
