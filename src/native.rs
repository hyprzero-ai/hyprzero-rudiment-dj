//! Experimental C ABI adapter. The safe offline DSP stays in `audio`.
//! No host-private types, devices, JSON, registry or project access here.
#![allow(unsafe_code)]
mod prepare;
mod process;
mod source;
#[cfg(test)]
mod tests;
use crate::audio::{Source, mixer::Mixer, processed::ProcessedDeck};
use ferment_dsp_api as abi;
use source::NativeSource;
use std::ffi::c_void;

enum Engine {
    // Lifetime is guaranteed by the ABI: the host retains PCM/readers until
    // destroy returns. It is NOT owned/leaked here or allowed to escape Instance.
    Deck(Box<ProcessedDeck<NativeSource>>),
    Mixer(Box<Mixer>),
}
struct Instance {
    engine: Engine,
    config: abi::Config,
    next_frame: Option<u64>,
}

/// Optional ABI 6 extension. Exclusive read only, no clock or ballistics update.
/// # Safety
/// Handle is a live instance and out is writable, aligned, nonoverlapping storage
/// of the supplied size. The call is serialized with all other instance calls.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ferment_dsp_meters_v1(
    handle: *mut c_void,
    size: u32,
    out: *mut abi::Meters,
) -> abi::Status {
    if size as usize != size_of::<abi::Meters>() {
        return abi::UNSUPPORTED;
    }
    if handle.is_null() || out.is_null() {
        return abi::INVALID;
    }
    // SAFETY: caller guarantees a live exclusive handle and correctly sized output.
    let instance = unsafe { &*handle.cast::<Instance>() };
    let value = match &instance.engine {
        Engine::Mixer(m) => m.meters(),
        Engine::Deck(_) => abi::Meters::default(),
    };
    // SAFETY: validated size, caller-owned output borrowed for this call only.
    unsafe {
        out.write(value);
    }
    abi::OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ferment_dsp_entry_v6(
    version: u32,
    table_size: u32,
    out: *mut abi::Api,
) -> abi::Status {
    if version != abi::ABI || table_size as usize != size_of::<abi::Api>() || out.is_null() {
        return abi::UNSUPPORTED;
    }
    // SAFETY: caller supplies a writable table of the negotiated layout.
    unsafe {
        out.write(abi::Api {
            abi: abi::ABI,
            type_count: 2,
            describe: Some(describe),
            create: Some(create),
            process: Some(process::render),
            prepare: Some(prepare::prepare),
            retire_inputs: Some(retire_inputs),
            destroy: Some(destroy),
        });
    }
    abi::OK
}

unsafe extern "C" fn describe(index: u32, out: *mut abi::Descriptor) -> abi::Status {
    if out.is_null() {
        return abi::INVALID;
    }
    let (id, inputs, outputs, sources, parameters, flags) = match index {
        0 => (
            b"ferment.dj.deck".as_slice(),
            0,
            2,
            1,
            3,
            abi::HAS_TRANSPORT | abi::HAS_STREAMING_SOURCES,
        ),
        1 => (
            b"ferment.dj.mixer".as_slice(),
            4,
            4,
            0,
            crate::audio::mixer::COUNT as u32,
            0,
        ),
        _ => return abi::UNSUPPORTED,
    };
    let mut descriptor = abi::Descriptor {
        inputs,
        outputs,
        sources,
        parameters,
        flags,
        ..Default::default()
    };
    descriptor.id[..id.len()].copy_from_slice(id);
    // SAFETY: output is caller-owned, writable and properly aligned.
    unsafe { out.write(descriptor) };
    abi::OK
}

unsafe extern "C" fn create(
    index: u32,
    config: *const abi::Config,
    sources: *const abi::Source,
    source_count: u32,
    out: *mut *mut c_void,
) -> abi::Status {
    if out.is_null() || config.is_null() {
        return abi::INVALID;
    }
    // SAFETY: caller-owned output and config, borrowed for this call only.
    unsafe { out.write(std::ptr::null_mut()) };
    let config = unsafe { *config };
    if config.identity.epoch == 0
        || config.identity.instance == 0
        || !(8_000..=192_000).contains(&config.sample_rate)
        || !(1..=abi::MAX_FRAMES).contains(&config.max_frames)
    {
        return abi::INVALID;
    }
    let engine = match index {
        0 => {
            if source_count != 1 || sources.is_null() {
                return abi::INVALID;
            }
            // SAFETY: descriptor slice has one element; its PCM is retained by
            // the host for the whole instance lifetime, including destruction.
            let source = unsafe { *sources };
            if source.channels != 2 || source.sample_rate != config.sample_rate {
                return abi::INVALID;
            }
            // SAFETY: host retains the source/reader through native destroy.
            let Ok(source) = (unsafe { NativeSource::prepare(source) }) else {
                return abi::INVALID;
            };
            let Ok(deck) = ProcessedDeck::new(source, config.sample_rate) else {
                return abi::FAILED;
            };
            Engine::Deck(Box::new(deck))
        }
        1 if source_count == 0 => {
            let Ok(mixer) = Mixer::new(config.sample_rate) else {
                return abi::FAILED;
            };
            Engine::Mixer(Box::new(mixer))
        }
        _ => return abi::UNSUPPORTED,
    };
    let instance = Box::new(Instance {
        engine,
        config,
        next_frame: None,
    });
    // SAFETY: unique Box ownership transfers to caller until destroy exactly once.
    unsafe { out.write(Box::into_raw(instance).cast()) };
    abi::OK
}

unsafe extern "C" fn retire_inputs(handle: *mut c_void, channels: u32) -> abi::Status {
    if handle.is_null() {
        return abi::INVALID;
    }
    // SAFETY: ABI guarantees exclusive ownership of a live instance. This call
    // consumes neither events nor device frames, including before first render.
    let instance = unsafe { &mut *handle.cast::<Instance>() };
    match &mut instance.engine {
        Engine::Mixer(mixer) => match mixer.retire_inputs(channels) {
            Ok(()) => abi::OK,
            Err(crate::audio::Error::InvalidBlock) => abi::INVALID,
            Err(_) => abi::FAILED,
        },
        Engine::Deck(_) => abi::INVALID, // No graph input channels.
    }
}

unsafe extern "C" fn destroy(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller returns the unique live handle produced by create, only
        // after its last callback. Host PCM is still alive during this drop.
        drop(unsafe { Box::from_raw(handle.cast::<Instance>()) });
    }
}
