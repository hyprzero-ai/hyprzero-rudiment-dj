//! Exclusive worker-side preparation. No device clock advancement or PLAY.
use super::{Engine, Instance, abi, process};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn prepare(
    handle: *mut c_void,
    events: *const abi::Event,
    count: u32,
    work: u32,
    observation: *mut abi::Observation,
) -> abi::Status {
    if handle.is_null()
        || observation.is_null()
        || count > abi::MAX_EVENTS
        || (count != 0 && events.is_null())
        || !(1..=abi::MAX_PREPARE_WORK).contains(&work)
    {
        return abi::INVALID;
    }
    // SAFETY: host provides exclusive live instance and bounded borrowed events.
    let instance = unsafe { &mut *handle.cast::<Instance>() };
    let events = if count == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(events, count as usize) }
    };
    if matches!(&instance.engine, Engine::Deck(deck) if deck.playback().playing)
        || !process::valid_events(events, 1)
        || events.iter().any(|e| {
            !matches!(
                e.kind,
                abi::PARAMETER | abi::SEEK | abi::LOOP | abi::CLEAR_LOOP
            )
        })
    {
        return abi::INVALID;
    }
    for event in events {
        if !process::apply(&mut instance.engine, *event) {
            return abi::INVALID;
        }
    }
    if let Engine::Deck(deck) = &mut instance.engine
        && deck.prepare(work).is_err()
    {
        return abi::FAILED;
    }
    if let Engine::Mixer(mixer) = &mut instance.engine
        && mixer.reset().is_err()
    {
        return abi::FAILED;
    }
    if let Engine::Fx(rack) = &mut instance.engine {
        rack.reset();
    }
    // SAFETY: writable caller-owned observation, no borrowed data escapes.
    unsafe { observation.write(process::observation_for(&instance.engine)) };
    abi::OK
}
