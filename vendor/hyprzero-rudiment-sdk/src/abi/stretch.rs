//! Stereo time stretch supplied by a host. The unit of each count is frames.
use super::Status;
use core::ffi::c_void;

pub const STRETCH: u32 = 2;
pub const STRETCH_VERSION: u32 = 1;
pub const STRETCH_FRAMES: usize = 128;

#[repr(C)]
#[derive(Default)]
pub struct StretchInfo {
    pub max_input: u32,
    pub drain_output: u32,
    pub source_lookahead: u32,
    pub output_latency: u32,
}

/// All handle calls are exclusive. Construction and destruction may allocate.
/// The host sets info on successful creation. Prepare is repeatable while a
/// source is pending. Process consumes that request only upon success. It borrows
/// nonoverlapping interleaved stereo buffers, one output quantum, a writable
/// discard count and STRETCH_FRAMES writable f64 source steps for this call.
/// Reset discards pending audio/history and retains the most recent controls.
#[repr(C)]
pub struct StretchV1 {
    pub create:
        unsafe extern "C" fn(rate: u32, out: *mut *mut c_void, info: *mut StretchInfo) -> Status,
    pub set_target:
        unsafe extern "C" fn(*mut c_void, speed: f64, semitones: f64, key_lock: u32) -> Status,
    pub prepare: unsafe extern "C" fn(*mut c_void, input_frames: *mut u32) -> Status,
    pub process: unsafe extern "C" fn(
        *mut c_void,
        input_frames: u32,
        input: *const f32,
        output: *mut f32,
        discard: *mut u32,
        steps: *mut f64,
    ) -> Status,
    pub reset: unsafe extern "C" fn(*mut c_void),
    pub destroy: unsafe extern "C" fn(*mut c_void),
}
