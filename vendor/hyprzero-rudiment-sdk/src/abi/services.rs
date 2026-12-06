//! Optional per-instance constructor for DSP ABI 6. The base table stays the
//! same size. A plugin requiring host services returns UNSUPPORTED from its
//! ordinary create callback on older hosts. It may also implement a fallback.
use super::{Config, Source, Status};
use core::ffi::c_void;

pub const CREATE_WITH_HOST: &[u8] = b"ferment_dsp_create_with_host_v1\0";
pub const STEREO_FX: u32 = 1;
pub const STEREO_FX_VERSION: u32 = 1;

/// Called during construction on a control thread. Returns null for an unknown
/// service or version. A returned immutable table is live through plugin unload.
pub type QueryService = unsafe extern "C" fn(id: u32, version: u32) -> *const c_void;

/// All create inputs, output ownership and error cleanup follow ABI 6 Create.
pub type CreateWithHost = unsafe extern "C" fn(
    index: u32,
    config: *const Config,
    sources: *const Source,
    source_count: u32,
    out: *mut *mut c_void,
    query: QueryService,
) -> Status;

/// Each handle is owned by the issuing host. Create/destroy and key lookup
/// run off the audio thread. All handle calls are exclusive and may migrate
/// between threads. Keys are borrowed UTF-8 bytes for this call (1..=64).
/// Inputs may alias one another; both outputs must be exclusive. Each plane
/// has exactly frames samples. Failed construction leaves a null output handle.
#[repr(C)]
pub struct StereoFxV1 {
    pub create: unsafe extern "C" fn(*const u8, u32, u32, u32, *mut *mut c_void) -> Status,
    pub parameter: unsafe extern "C" fn(*mut c_void, *const u8, u32, *mut u32) -> Status,
    pub set_number: unsafe extern "C" fn(*mut c_void, u32, f64) -> Status,
    pub set_bool: unsafe extern "C" fn(*mut c_void, u32, u32) -> Status,
    pub enable: unsafe extern "C" fn(*mut c_void, u32),
    pub reset: unsafe extern "C" fn(*mut c_void),
    pub process: unsafe extern "C" fn(
        *mut c_void,
        u32,
        *const f32,
        *const f32,
        *mut f32,
        *mut f32,
    ) -> Status,
    pub destroy: unsafe extern "C" fn(*mut c_void),
}
