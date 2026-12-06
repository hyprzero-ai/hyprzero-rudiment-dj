use super::{Engine, Instance, abi};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn render(
    handle: *mut c_void,
    block: *const abi::Block,
    observation: *mut abi::Observation,
) -> abi::Status {
    if handle.is_null() || block.is_null() || observation.is_null() {
        return abi::INVALID;
    }
    // SAFETY: ABI guarantees a live exclusive instance and readable block.
    let instance = unsafe { &mut *handle.cast::<Instance>() };
    let block = unsafe { &*block };
    let c = block.context;
    let (input_channels, output_channels) = match instance.engine {
        Engine::Deck(_) => (0, 2),
        Engine::Mixer(_) => (8, 8),
        Engine::Fx(_) => (6, 2),
    };
    if c.identity != instance.config.identity
        || instance
            .next_frame
            .is_some_and(|next| c.device_frame != next)
        || c.frames == 0
        || c.frames > instance.config.max_frames
        || c.project_playing > 1
        || c.reserved != 0
        || c.flags & !abi::STOP_ALL != 0
        || block.input_samples != c.frames * input_channels
        || block.output_samples != c.frames * output_channels
        || block.outputs.is_null()
        || (block.input_samples != 0 && block.inputs.is_null())
        || block.event_count > abi::MAX_EVENTS
        || (block.event_count != 0 && block.events.is_null())
    {
        return abi::INVALID;
    }
    let Some(next) = c.device_frame.checked_add(u64::from(c.frames)) else {
        return abi::INVALID;
    };
    // SAFETY: host promises valid aligned nonoverlapping storage for these
    // checked lengths. Zero-length optional pointers need not be dereferenced.
    let outputs =
        unsafe { std::slice::from_raw_parts_mut(block.outputs, block.output_samples as usize) };
    let inputs = if block.input_samples == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(block.inputs, block.input_samples as usize) }
    };
    let events = if block.event_count == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(block.events, block.event_count as usize) }
    };
    outputs.fill(0.);
    if let Engine::Deck(deck) = &mut instance.engine
        && deck.begin_block().is_err()
    {
        return abi::FAILED;
    }
    if c.flags & abi::STOP_ALL != 0 {
        if let Some(meters) = &mut instance.deck_meters {
            for meter in meters {
                meter.reset();
            }
        }
        match &mut instance.engine {
            Engine::Deck(deck) => deck.stop(),
            Engine::Mixer(mixer) => {
                if mixer.reset().is_err() {
                    return abi::FAILED;
                }
            }
            Engine::Fx(rack) => rack.reset(),
        }
    } else {
        if inputs.iter().any(|v| !v.is_finite()) || !valid_events(events, c.frames) {
            return abi::INVALID;
        }
        if let Engine::Mixer(mixer) = &mut instance.engine {
            let status = render_mixer(mixer, inputs, outputs, events);
            if status != abi::OK {
                return status;
            }
        } else if let Engine::Fx(rack) = &mut instance.engine {
            let status = render_fx(rack, inputs, outputs, events);
            if status != abi::OK {
                return status;
            }
        } else {
            let mut event_index = 0;
            for frame in 0..c.frames as usize {
                while let Some(event) = events
                    .get(event_index)
                    .filter(|e| e.offset as usize == frame)
                {
                    if !apply(&mut instance.engine, *event) {
                        return abi::INVALID;
                    }
                    event_index += 1;
                }
                match &mut instance.engine {
                    Engine::Deck(deck) => {
                        let Ok(sample) = deck.try_next_frame() else {
                            return abi::FAILED;
                        };
                        outputs[frame * 2..frame * 2 + 2].copy_from_slice(&sample);
                        if let Some(meters) = &mut instance.deck_meters {
                            for (meter, value) in meters.iter_mut().zip(sample) {
                                meter.push(value);
                            }
                        }
                    }
                    Engine::Mixer(_) | Engine::Fx(_) => unreachable!(),
                }
            }
        }
    }
    let result = observation_for(&instance.engine);
    instance.next_frame = Some(next);
    // SAFETY: caller supplies a writable aligned observation for this call.
    unsafe { observation.write(result) };
    abi::OK
}

fn render_mixer(
    mixer: &mut crate::audio::mixer::Mixer,
    inputs: &[f32],
    outputs: &mut [f32],
    events: &[abi::Event],
) -> abi::Status {
    let mut position = 0;
    for event in events {
        let end = event.offset as usize;
        if mixer
            .process(
                &inputs[position * 8..end * 8],
                &mut outputs[position * 8..end * 8],
            )
            .is_err()
        {
            return abi::FAILED;
        }
        if !mixer_parameter(mixer, *event) {
            return abi::INVALID;
        }
        position = end;
    }
    if mixer
        .process(&inputs[position * 8..], &mut outputs[position * 8..])
        .is_err()
    {
        return abi::FAILED;
    }
    abi::OK
}

fn render_fx(
    rack: &mut crate::audio::fx::Rack,
    inputs: &[f32],
    outputs: &mut [f32],
    events: &[abi::Event],
) -> abi::Status {
    let mut position = 0;
    for event in events {
        let end = event.offset as usize;
        if rack
            .process(
                &inputs[position * 6..end * 6],
                &mut outputs[position * 2..end * 2],
            )
            .is_err()
        {
            return abi::FAILED;
        }
        if event.kind != abi::PARAMETER
            || event.a != 0
            || event.b != 0
            || rack.parameter(event.index, event.value).is_err()
        {
            return abi::INVALID;
        }
        position = end;
    }
    if rack
        .process(&inputs[position * 6..], &mut outputs[position * 2..])
        .is_err()
    {
        return abi::FAILED;
    }
    abi::OK
}

fn mixer_parameter(mixer: &mut crate::audio::mixer::Mixer, event: abi::Event) -> bool {
    event.kind == abi::PARAMETER
        && event.a == 0
        && event.b == 0
        && mixer.parameter(event.index, event.value).is_ok()
}

pub(super) fn observation_for(engine: &Engine) -> abi::Observation {
    use crate::audio::processed::Preparation;
    match engine {
        Engine::Deck(deck) => {
            let p = deck.playback();
            abi::Observation {
                position: p.frame,
                playing: u32::from(p.playing),
                buffering: u32::from(deck.buffering()),
                source_lookahead: deck.latency().source_lookahead as u32,
                output_latency: deck.latency().pitch_output as u32,
                preparation: match deck.preparation() {
                    Preparation::Ready => abi::PREPARED,
                    Preparation::Work => abi::PREPARE_WORK,
                    Preparation::Source => abi::PREPARE_SOURCE,
                },
                reserved: 0,
            }
        }
        Engine::Mixer(_) | Engine::Fx(_) => abi::Observation::default(),
    }
}

pub(super) fn valid_events(events: &[abi::Event], frames: u32) -> bool {
    let mut offset = 0;
    for e in events {
        if e.offset < offset || e.offset >= frames || e.reserved != 0 || !e.value.is_finite() {
            return false;
        }
        offset = e.offset;
    }
    true
}

pub(super) fn apply(engine: &mut Engine, e: abi::Event) -> bool {
    match engine {
        Engine::Deck(deck) if e.kind == abi::PARAMETER && e.a == 0 && e.b == 0 => {
            deck.parameter(e.index, e.value).is_ok()
        }
        Engine::Deck(deck) if e.index == 0 && e.value == 0. => match e.kind {
            abi::PLAY if e.a == 0 && e.b == 0 => deck.play().is_ok(),
            abi::PAUSE if e.a == 0 && e.b == 0 => {
                deck.pause();
                true
            }
            abi::SEEK if e.b == 0 => {
                usize::try_from(e.a).is_ok_and(|frame| deck.seek(frame).is_ok())
            }
            abi::LOOP => match (usize::try_from(e.a), usize::try_from(e.b)) {
                (Ok(a), Ok(b)) => deck.set_loop(Some(a..b)).is_ok(),
                _ => false,
            },
            abi::CLEAR_LOOP if e.a == 0 && e.b == 0 => deck.set_loop(None).is_ok(),
            _ => false,
        },
        Engine::Mixer(mixer) => mixer_parameter(mixer, e),
        Engine::Fx(rack) => {
            e.kind == abi::PARAMETER
                && e.a == 0
                && e.b == 0
                && rack.parameter(e.index, e.value).is_ok()
        }
        _ => false,
    }
}
