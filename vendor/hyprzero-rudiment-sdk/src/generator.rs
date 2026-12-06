//! Safe Rust interface for a stereo generator with parameters and performance actions.
//! All callbacks except construction and destruction run under the ABI's realtime rules.
use crate::abi;
use std::{ffi::c_void, mem::size_of, ptr, slice};

/// One native generator with two interleaved outputs. Callback indices follow the
/// manifest. Audio-thread callbacks must finish without allocating, blocking or
/// unwinding. Each returned sample must be finite.
pub trait StereoGenerator: Send + 'static {
    const MODULE: &'static str;
    const PARAMETERS: u32;
    const ACTIONS: u32;
    fn new(sample_rate: u32) -> Self;
    fn parameter(&mut self, index: u32, value: f64) -> bool;
    fn action(&mut self, input: abi::ActionInput);
    fn sample(&mut self) -> [f32; 2];
    /// Silence the instance and release any held notes or gestures.
    fn stop(&mut self);
}

/// Export a single stereo generator from the package's cdylib.
#[macro_export]
macro_rules! export_stereo_generator {
    ($generator:ty) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn ferment_dsp_entry_v6(
            version: u32,
            size: u32,
            output: *mut $crate::abi::Api,
        ) -> $crate::abi::Status {
            // SAFETY: the caller supplies the ABI output table.
            unsafe { $crate::generator::entry::<$generator>(version, size, output) }
        }
    };
}

struct Instance<T> {
    config: abi::Config,
    next_frame: Option<u64>,
    processor: T,
}

/// # Safety
/// The caller must own writable storage for the negotiated table and observe the
/// ownership, alignment and exclusive-call contract of the native ABI.
pub unsafe fn entry<T: StereoGenerator>(
    version: u32,
    size: u32,
    out: *mut abi::Api,
) -> abi::Status {
    if version != abi::ABI || size != size_of::<abi::Api>() as u32 || out.is_null() {
        return abi::UNSUPPORTED;
    }
    unsafe {
        out.write(abi::Api {
            abi: abi::ABI,
            type_count: 1,
            describe: Some(describe::<T>),
            create: Some(create::<T>),
            process: Some(process::<T>),
            prepare: Some(prepare::<T>),
            retire_inputs: Some(retire),
            destroy: Some(destroy::<T>),
        })
    };
    abi::OK
}

unsafe extern "C" fn describe<T: StereoGenerator>(
    index: u32,
    out: *mut abi::Descriptor,
) -> abi::Status {
    let name = T::MODULE.as_bytes();
    if index != 0
        || out.is_null()
        || name.is_empty()
        || name.len() >= 64
        || !name.is_ascii()
        || name.contains(&0)
        || T::PARAMETERS > abi::MAX_PARAMETERS
        || T::ACTIONS > abi::MAX_ACTIONS
    {
        return abi::INVALID;
    }
    let mut d = abi::Descriptor {
        outputs: 2,
        parameters: T::PARAMETERS,
        ..Default::default()
    }
    .with_actions(T::ACTIONS);
    d.id[..name.len()].copy_from_slice(name);
    unsafe { out.write(d) };
    abi::OK
}
unsafe extern "C" fn create<T: StereoGenerator>(
    index: u32,
    config: *const abi::Config,
    _: *const abi::Source,
    count: u32,
    out: *mut *mut c_void,
) -> abi::Status {
    if out.is_null() {
        return abi::INVALID;
    }
    unsafe { out.write(ptr::null_mut()) };
    if index != 0 || count != 0 || config.is_null() {
        return abi::INVALID;
    }
    let config = unsafe { *config };
    if config.identity.epoch == 0
        || config.identity.instance == 0
        || !(8000..=192000).contains(&config.sample_rate)
        || !(1..=abi::MAX_FRAMES).contains(&config.max_frames)
    {
        return abi::INVALID;
    }
    let processor = T::new(config.sample_rate);
    unsafe {
        out.write(
            Box::into_raw(Box::new(Instance {
                config,
                next_frame: None,
                processor,
            }))
            .cast(),
        )
    };
    abi::OK
}
unsafe fn events<'a>(ptr: *const abi::Event, len: u32) -> Option<&'a [abi::Event]> {
    if len == 0 {
        return Some(&[]);
    }
    if ptr.is_null() || len > abi::MAX_EVENTS {
        return None;
    }
    Some(unsafe { slice::from_raw_parts(ptr, len as usize) })
}
fn parameter<T: StereoGenerator>(dsp: &mut T, e: &abi::Event) -> bool {
    e.kind == abi::PARAMETER
        && e.reserved == 0
        && e.a == 0
        && e.b == 0
        && e.index < T::PARAMETERS
        && e.value.is_finite()
        && dsp.parameter(e.index, e.value)
}
unsafe extern "C" fn prepare<T: StereoGenerator>(
    handle: *mut c_void,
    items: *const abi::Event,
    count: u32,
    work: u32,
    obs: *mut abi::Observation,
) -> abi::Status {
    if handle.is_null() || obs.is_null() || !(1..=abi::MAX_PREPARE_WORK).contains(&work) {
        return abi::INVALID;
    }
    let Some(events) = (unsafe { events(items, count) }) else {
        return abi::INVALID;
    };
    let dsp = unsafe { &mut (*handle.cast::<Instance<T>>()).processor };
    if !events.iter().all(|e| e.offset == 0 && parameter(dsp, e)) {
        return abi::INVALID;
    }
    unsafe { obs.write(abi::Observation::default()) };
    abi::OK
}
unsafe extern "C" fn process<T: StereoGenerator>(
    handle: *mut c_void,
    block: *const abi::Block,
    obs: *mut abi::Observation,
) -> abi::Status {
    if handle.is_null() || block.is_null() || obs.is_null() {
        return abi::INVALID;
    }
    let (instance, block) = unsafe { (&mut *handle.cast::<Instance<T>>(), &*block) };
    let ctx = block.context;
    let Some(next) = ctx.device_frame.checked_add(u64::from(ctx.frames)) else {
        return abi::INVALID;
    };
    if ctx.identity != instance.config.identity
        || instance
            .next_frame
            .is_some_and(|frame| frame != ctx.device_frame)
        || !(1..=instance.config.max_frames).contains(&ctx.frames)
        || ctx.project_playing > 1
        || ctx.reserved != 0
        || ctx.flags & !abi::STOP_ALL != 0
        || block.input_samples != 0
        || block.output_samples != 2 * ctx.frames
        || block.outputs.is_null()
    {
        return abi::INVALID;
    }
    let output = unsafe { slice::from_raw_parts_mut(block.outputs, block.output_samples as usize) };
    let dsp = &mut instance.processor;
    if ctx.flags & abi::STOP_ALL != 0 {
        dsp.stop();
        output.fill(0.);
    } else {
        let Some(mut pending) = (unsafe { events(block.events, block.event_count) }) else {
            return abi::INVALID;
        };
        for (offset, frame) in output.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            while let Some((event, rest)) = pending.split_first()
                && event.offset as usize == offset
            {
                if let Some(action) = event.action().filter(|a| a.index < T::ACTIONS) {
                    dsp.action(action);
                } else if !parameter(dsp, event) {
                    return abi::INVALID;
                }
                pending = rest;
            }
            let sample = dsp.sample();
            if !sample.iter().all(|v| v.is_finite()) {
                return abi::INVALID;
            }
            frame.copy_from_slice(&sample);
        }
        if !pending.is_empty() {
            return abi::INVALID;
        }
    }
    instance.next_frame = Some(next);
    unsafe { obs.write(abi::Observation::default()) };
    abi::OK
}
unsafe extern "C" fn retire(_: *mut c_void, _: u32) -> abi::Status {
    abi::INVALID
}
unsafe extern "C" fn destroy<T: StereoGenerator>(handle: *mut c_void) {
    if !handle.is_null() {
        drop(unsafe { Box::from_raw(handle.cast::<Instance<T>>()) });
    }
}
