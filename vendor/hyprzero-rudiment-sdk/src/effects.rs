//! Built-in stereo processors supplied by the installed host.
use crate::abi;
use core::{ffi::c_void, ptr::NonNull};

/// Checked host service shared by any number of privately owned processors.
#[derive(Clone, Copy)]
pub struct Effects(&'static abi::StereoFxV1);

impl Effects {
    /// Resolve the service once in the plugin's non-realtime constructor.
    ///
    /// # Safety
    /// `query` must come from the current host and obey the service ABI,
    /// including the table lifetime and the exclusive handle contract.
    pub unsafe fn from_host(query: abi::QueryService) -> Result<Self, abi::Status> {
        // SAFETY: caller establishes the versioned table contract.
        let pointer = unsafe { query(abi::STEREO_FX, abi::STEREO_FX_VERSION) };
        // SAFETY: a non-null answer points to the immutable V1 table.
        unsafe { pointer.cast::<abi::StereoFxV1>().as_ref() }
            .map(Self)
            .ok_or(abi::UNSUPPORTED)
    }

    /// Create on a control thread. IDs include ferment.filter.v1 and ferment.eq.v1.
    pub fn create(self, id: &str, rate: u32, max_frames: u32) -> Result<StereoEffect, abi::Status> {
        let length = id.len().try_into().map_err(|_| abi::INVALID)?;
        let mut handle = core::ptr::null_mut();
        // SAFETY: input bytes and output slot live through this call.
        crate::check(unsafe {
            (self.0.create)(id.as_ptr(), length, rate, max_frames, &mut handle)
        })?;
        Ok(StereoEffect {
            api: self.0,
            handle: NonNull::new(handle).ok_or(abi::FAILED)?,
        })
    }
}

/// Owns one processor. Drop off the realtime thread, after the last process call.
pub struct StereoEffect {
    api: &'static abi::StereoFxV1,
    handle: NonNull<c_void>,
}

// SAFETY: ownership is exclusive and the V1 host permits thread migration.
unsafe impl Send for StereoEffect {}

impl StereoEffect {
    pub fn parameter(&self, key: &str) -> Result<u32, abi::Status> {
        let length = key.len().try_into().map_err(|_| abi::INVALID)?;
        let mut index = 0;
        // SAFETY: the handle is live and both borrowed buffers outlive the call.
        crate::check(unsafe {
            (self.api.parameter)(self.handle.as_ptr(), key.as_ptr(), length, &mut index)
        })?;
        Ok(index)
    }

    pub fn set_number(&mut self, parameter: u32, value: f64) -> Result<(), abi::Status> {
        // SAFETY: exclusive live handle. The host validates index and value.
        crate::check(unsafe { (self.api.set_number)(self.handle.as_ptr(), parameter, value) })
    }

    pub fn set_bool(&mut self, parameter: u32, value: bool) -> Result<(), abi::Status> {
        // SAFETY: exclusive live handle.
        crate::check(unsafe {
            (self.api.set_bool)(self.handle.as_ptr(), parameter, u32::from(value))
        })
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        // SAFETY: exclusive live handle.
        unsafe { (self.api.enable)(self.handle.as_ptr(), u32::from(enabled)) }
    }

    pub fn reset(&mut self) {
        // SAFETY: exclusive live handle.
        unsafe { (self.api.reset)(self.handle.as_ptr()) }
    }

    pub fn process(
        &mut self,
        l: &[f32],
        r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) -> Result<(), abi::Status> {
        if l.len() != r.len() || l.len() != out_l.len() || l.len() != out_r.len() {
            return Err(abi::INVALID);
        }
        let frames = l.len().try_into().map_err(|_| abi::INVALID)?;
        // SAFETY: all planes contain frames samples, outputs are exclusively
        // borrowed, and the host retains no pointer beyond this call.
        crate::check(unsafe {
            (self.api.process)(
                self.handle.as_ptr(),
                frames,
                l.as_ptr(),
                r.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
            )
        })
    }
}

impl Drop for StereoEffect {
    fn drop(&mut self) {
        // SAFETY: sole owner returns the handle to the same provider exactly once.
        unsafe { (self.api.destroy)(self.handle.as_ptr()) }
    }
}
