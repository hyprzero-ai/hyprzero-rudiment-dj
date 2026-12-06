//! Host-supplied stereo rate and pitch processing with source-aligned timing.
use crate::abi;
use core::{ffi::c_void, ptr::NonNull};

pub const QUANTUM: usize = abi::STRETCH_FRAMES;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Controls {
    pub speed: f64,
    pub semitones: f64,
    pub key_lock: bool,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            speed: 1.,
            semitones: 0.,
            key_lock: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Latency {
    pub source_lookahead: usize,
    pub pitch_output: usize,
}

pub struct OutputTiming {
    pub discard: usize,
    pub source_steps: [f64; QUANTUM],
}

pub struct StereoStretch {
    api: &'static abi::StretchV1,
    handle: NonNull<c_void>,
    info: abi::StretchInfo,
    target: Controls,
}

// SAFETY: the service allows thread migration and all mutable operations are exclusive.
unsafe impl Send for StereoStretch {}

impl StereoStretch {
    /// Create on a control thread, initially at unity speed and pitch, with Key Lock.
    ///
    /// # Safety
    /// The current host must provide the versioned query and honor the table
    /// and exclusive handle lifetime documented in the native ABI.
    pub unsafe fn from_host(query: abi::QueryService, rate: u32) -> Result<Self, abi::Status> {
        // SAFETY: non-null response has the exact requested layout and host lifetime.
        let api = unsafe {
            query(abi::STRETCH, abi::STRETCH_VERSION)
                .cast::<abi::StretchV1>()
                .as_ref()
        }
        .ok_or(abi::UNSUPPORTED)?;
        let mut info = abi::StretchInfo::default();
        let mut handle = core::ptr::null_mut();
        // SAFETY: both output slots are writable during the call.
        crate::check(unsafe { (api.create)(rate, &mut handle, &mut info) })?;
        Ok(Self {
            api,
            handle: NonNull::new(handle).ok_or(abi::FAILED)?,
            info,
            target: Controls::default(),
        })
    }
    pub fn max_input_frames(&self) -> usize {
        self.info.max_input as usize
    }
    pub fn drain_output_frames(&self) -> usize {
        self.info.drain_output as usize
    }
    pub fn latency(&self) -> Latency {
        Latency {
            source_lookahead: self.info.source_lookahead as usize,
            pitch_output: self.info.output_latency as usize,
        }
    }
    pub fn target(&self) -> Controls {
        self.target
    }
    pub fn set_target(&mut self, controls: Controls) -> Result<(), abi::Status> {
        // SAFETY: self owns the live handle. Values are validated by the host.
        crate::check(unsafe {
            (self.api.set_target)(
                self.handle.as_ptr(),
                controls.speed,
                controls.semitones,
                u32::from(controls.key_lock),
            )
        })?;
        self.target = controls;
        Ok(())
    }
    pub fn reset(&mut self) {
        // SAFETY: self owns the live handle exclusively.
        unsafe { (self.api.reset)(self.handle.as_ptr()) }
    }
    /// Number of stereo frames to supply to the next process call.
    pub fn prepare(&mut self) -> Result<usize, abi::Status> {
        let mut frames = 0;
        // SAFETY: the handle is exclusive and frames is a writable output slot.
        crate::check(unsafe { (self.api.prepare)(self.handle.as_ptr(), &mut frames) })?;
        Ok(frames as usize)
    }
    pub fn process_timed(
        &mut self,
        input: &[f32],
        output: &mut [f32; QUANTUM * 2],
    ) -> Result<OutputTiming, abi::Status> {
        if !input.len().is_multiple_of(2) || input.len() / 2 > self.max_input_frames() {
            return Err(abi::INVALID);
        }
        let frames = (input.len() / 2).try_into().map_err(|_| abi::INVALID)?;
        let mut discard = 0;
        let mut steps = [0.; QUANTUM];
        // SAFETY: input contains two samples per frame and every output buffer
        // has its fixed negotiated size. All borrows end on return.
        crate::check(unsafe {
            (self.api.process)(
                self.handle.as_ptr(),
                frames,
                input.as_ptr(),
                output.as_mut_ptr(),
                &mut discard,
                steps.as_mut_ptr(),
            )
        })?;
        Ok(OutputTiming {
            discard: discard as usize,
            source_steps: steps,
        })
    }
}
impl Drop for StereoStretch {
    fn drop(&mut self) {
        // SAFETY: sole owner returns this live handle to its provider once.
        unsafe { (self.api.destroy)(self.handle.as_ptr()) }
    }
}
