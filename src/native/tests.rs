//! Allocation audit runs in this binary, covering the plugin's own allocator.
//! Counting host allocations alone would miss a separately linked dylib's heap.
use super::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
#[cfg(target_os = "macos")]
mod heap;
mod retirement;

thread_local! {
    static AUDIT: Cell<bool> = const { Cell::new(false) };
    static HEAP_CALLS: Cell<usize> = const { Cell::new(0) };
}
struct Allocator;
fn count() {
    let _ = AUDIT.try_with(|enabled| {
        if enabled.get() {
            let _ = HEAP_CALLS.try_with(|n| n.set(n.get() + 1));
        }
    });
}
// SAFETY: exact delegation to System; thread-local accounting owns no heap data.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(ptr, layout, size) }
    }
}
#[global_allocator]
static ALLOCATOR: Allocator = Allocator;

#[test]
fn negotiation_rejects_wrong_versions_and_sizes_without_writes() {
    let mut table = abi::Api {
        type_count: 99,
        ..Default::default()
    };
    // SAFETY: output points to writable initialized storage; invalid requests
    // must not touch it, and a null pointer is explicitly rejected by entry.
    unsafe {
        assert_eq!(
            ferment_dsp_entry_v6(5, size_of::<abi::Api>() as u32, &mut table),
            abi::UNSUPPORTED
        );
        assert_eq!(
            ferment_dsp_entry_v6(abi::ABI, 1, &mut table),
            abi::UNSUPPORTED
        );
        assert_eq!(
            ferment_dsp_entry_v6(abi::ABI, size_of::<abi::Api>() as u32, std::ptr::null_mut()),
            abi::UNSUPPORTED
        );
        assert_eq!(table.type_count, 99);
        assert_eq!(
            ferment_dsp_entry_v6(abi::ABI, size_of::<abi::Api>() as u32, &mut table),
            abi::OK
        );
    }
    assert_eq!(table.type_count, 3);
    assert!(table.retire_inputs.is_some());
}

#[test]
fn fx_rack_callback_has_no_rust_heap_activity() {
    let mut rack = crate::audio::fx::Rack::new(48_000).unwrap();
    let mut input = [0.; 128 * 6];
    let mut output = [0.; 128 * 2];
    HEAP_CALLS.set(0);
    AUDIT.set(true);
    for block in 0..1000 {
        input[2] = if block % 97 == 0 { 0.5 } else { 0. };
        input[4] = if block % 127 == 0 { -0.5 } else { 0. };
        if block % 113 == 0 {
            rack.parameter(0, ((block / 113) % 3) as f64).unwrap();
        }
        rack.process(&input, &mut output).unwrap();
        if block % 251 == 0 {
            rack.reset();
        }
    }
    AUDIT.set(false);
    assert_eq!(HEAP_CALLS.get(), 0);
    assert!(output.iter().all(|sample| sample.is_finite()));
}

#[test]
fn device_clock_binds_once_after_valid_processing_not_creation_or_preparation() {
    let config = abi::Config {
        identity: abi::Identity {
            epoch: 1,
            instance: 2,
        },
        sample_rate: 48000,
        max_frames: 2,
    };
    let mut pcm = [0.; 128];
    pcm[16] = 0.5;
    pcm[17] = -0.5;
    let source = abi::Source {
        samples: pcm.as_ptr(),
        frames: 64,
        channels: 2,
        sample_rate: 48000,
        ..Default::default()
    };
    let mut handle = std::ptr::null_mut();
    let mut output = [0.; 4];
    let mut observation = abi::Observation::default();
    let mut block = abi::Block {
        context: abi::Context {
            identity: config.identity,
            frames: 2,
            ..Default::default()
        },
        inputs: std::ptr::null(),
        input_samples: 0,
        outputs: output.as_mut_ptr(),
        output_samples: 4,
        events: std::ptr::null(),
        event_count: 0,
    };
    // SAFETY: exclusive instance, valid borrowed buffers; PCM outlives destroy.
    unsafe {
        assert_eq!(
            ferment_dsp_create_with_host_v1(
                0,
                &config,
                &source,
                1,
                &mut handle,
                ferment_dsp_host::query_service
            ),
            abi::OK
        );
        for at in [7, u64::MAX - 1] {
            block.context.device_frame = at;
            block.context.frames = if at == 7 { 0 } else { 2 };
            assert_eq!(
                process::render(handle, &block, &mut observation),
                abi::INVALID
            );
        }
        let seek = abi::Event {
            kind: abi::SEEK,
            a: 8,
            ..Default::default()
        };
        assert_eq!(
            prepare::prepare(handle, &seek, 1, 1, &mut observation),
            abi::OK
        );
        assert_eq!((observation.position, observation.playing), (8, 0));
        block.context.device_frame = 4096;
        assert_eq!(process::render(handle, &block, &mut observation), abi::OK);
        assert_eq!(observation.position, 8);

        // Neither STOP_ALL, pause nor worker-side seek can rebind an instance.
        for (at, flags, kind) in [(4098, abi::STOP_ALL, abi::PLAY), (4100, 0, abi::PAUSE)] {
            let event = abi::Event {
                kind,
                ..Default::default()
            };
            block.context.device_frame = at;
            block.context.flags = flags;
            block.events = &event;
            block.event_count = 1;
            assert_eq!(process::render(handle, &block, &mut observation), abi::OK);
            assert_eq!(observation.playing, 0);
            assert_eq!(
                prepare::prepare(handle, &seek, 1, 1, &mut observation),
                abi::OK
            );
            block.context.device_frame = 9000;
            assert_eq!(
                process::render(handle, &block, &mut observation),
                abi::INVALID
            );
        }
        let play = abi::Event {
            kind: abi::PLAY,
            ..Default::default()
        };
        // A successful work unit is not Ready. Finish stopped preparation;
        // neither the initial partial work nor this completion may rebind time.
        assert_eq!(
            prepare::prepare(handle, std::ptr::null(), 0, 64, &mut observation),
            abi::OK
        );
        assert_eq!(observation.preparation, abi::PREPARED);
        assert_eq!((observation.position, observation.playing), (8, 0));
        block.context.device_frame = 4102;
        block.events = &play;
        assert_eq!(process::render(handle, &block, &mut observation), abi::OK);
        assert_eq!((observation.position, observation.playing), (10, 1));
        assert!(output.iter().all(|x| x.is_finite()));
        assert!(output[0] > 0.3 && output[1] < -0.3);
        let mut meters = abi::Meters::default();
        assert_eq!(
            ferment_dsp_meters_v1(handle, size_of::<abi::Meters>() as u32, &mut meters),
            abi::OK
        );
        assert_eq!(meters.count, 2);
        assert!(meters.values[0].level > 0.3 && meters.values[1].level > 0.3);
        destroy(handle);
    }
}

fn audit(index: u32, streaming: bool, processed: bool) {
    let config = abi::Config {
        identity: abi::Identity {
            epoch: 1,
            instance: 2,
        },
        sample_rate: 48_000,
        max_frames: 128,
    };
    let pcm = [0.25; 256];
    let state = std::sync::atomic::AtomicU32::new(abi::PENDING);
    let source = if streaming {
        abi::Source {
            frames: abi::UNKNOWN_SOURCE_FRAMES,
            channels: 2,
            sample_rate: 48000,
            reader: (&state as *const std::sync::atomic::AtomicU32).cast(),
            read_frame: Some(read_frame),
            ..Default::default()
        }
    } else {
        abi::Source {
            samples: pcm.as_ptr(),
            frames: 128,
            channels: 2,
            sample_rate: 48_000,
            ..Default::default()
        }
    };
    let mut handle = std::ptr::null_mut();
    // SAFETY: PCM is retained until destroy, descriptors/config through create.
    let status = unsafe {
        ferment_dsp_create_with_host_v1(
            index,
            &config,
            &source,
            u32::from(index == 0),
            &mut handle,
            ferment_dsp_host::query_service,
        )
    };
    assert_eq!(status, abi::OK);
    let mut output = [0.; 1024];
    let input = [0.125; 1024];
    let events = [
        abi::Event {
            kind: abi::PARAMETER,
            index: 0,
            value: if processed { 1.5 } else { 1. },
            ..Default::default()
        },
        abi::Event {
            kind: abi::LOOP,
            a: 0,
            b: 128,
            ..Default::default()
        },
        abi::Event {
            kind: abi::PLAY,
            ..Default::default()
        },
    ];
    let mut block = abi::Block {
        context: abi::Context {
            identity: config.identity,
            frames: 128,
            ..Default::default()
        },
        inputs: input.as_ptr(),
        input_samples: if index == 0 { 0 } else { 1024 },
        outputs: output.as_mut_ptr(),
        output_samples: if index == 0 { 256 } else { 1024 },
        events: events.as_ptr(),
        event_count: if index == 0 { 3 } else { 0 },
    };
    let mut observation = abi::Observation::default();
    let mut all_ok = true;
    HEAP_CALLS.set(0);
    AUDIT.set(true);
    if index == 0 && processed {
        // Include both resident priming and missing-page preparation in the
        // plugin allocator audit, before the ordinary render/reset workload.
        all_ok &= unsafe { prepare::prepare(handle, events.as_ptr(), 2, 64, &mut observation) }
            == abi::OK;
        all_ok &= observation.position == 0 && observation.playing == 0;
    }
    for i in 0..1000 {
        let mixer_events = [
            abi::Event {
                kind: abi::PARAMETER,
                index: 5,
                value: (i % 2) as f64,
                ..Default::default()
            },
            abi::Event {
                kind: abi::PARAMETER,
                index: 7,
                value: if i % 2 == 0 { -15. } else { 15. },
                ..Default::default()
            },
            abi::Event {
                offset: 17,
                kind: abi::PARAMETER,
                index: 10,
                value: if i % 3 == 0 { -1. } else { 1. },
                ..Default::default()
            },
        ];
        if i == 250 {
            state.store(abi::OK, std::sync::atomic::Ordering::Release);
        }
        block.context.device_frame = 4096 + i * 128;
        if i > 0 {
            block.event_count = 0;
        }
        if index == 1 {
            block.events = mixer_events.as_ptr();
            block.event_count = mixer_events.len() as u32;
        }
        if i == 999 {
            block.context.flags = abi::STOP_ALL;
        }
        // SAFETY: exclusive live instance, borrowed bounded nonoverlapping data.
        all_ok &= unsafe { process::render(handle, &block, &mut observation) } == abi::OK;
        if index == 1 && i % 31 == 0 {
            // Include the ABI boundary during live ramps, not just full Stop.
            all_ok &= unsafe { retire_inputs(handle, 1 << (i % 4)) } == abi::OK;
        }
        if streaming && i < 250 {
            all_ok &= observation.position == 0 && observation.buffering == 1;
        }
    }
    AUDIT.set(false);
    assert!(all_ok);
    assert_eq!(HEAP_CALLS.get(), 0);
    assert_eq!(observation.playing, 0);
    assert!(
        output[..block.output_samples as usize]
            .iter()
            .all(|s| *s == 0.)
    );
    // SAFETY: all callbacks completed; transfer unique ownership back exactly once.
    unsafe { destroy(handle) };
}

#[test]
fn deck_callbacks_have_no_heap_allocations_or_deallocations() {
    audit(0, false, false);
}

#[test]
fn mixer_callbacks_have_no_heap_allocations_or_deallocations() {
    audit(1, false, false);
}

unsafe extern "C" fn read_frame(
    reader: *const c_void,
    _: u64,
    output: *mut f32,
    channels: u32,
) -> abi::Status {
    // SAFETY: test retains this atomic for the instance lifetime, the native
    // caller supplies a writable stereo frame for just this invocation.
    let state = unsafe { &*reader.cast::<std::sync::atomic::AtomicU32>() };
    let status = state.load(std::sync::atomic::Ordering::Acquire);
    assert_eq!(channels, 2);
    unsafe { std::slice::from_raw_parts_mut(output, 2) }.fill(if status == abi::OK {
        0.25
    } else {
        0.
    });
    status
}
#[test]
fn streaming_pending_ready_loop_and_stop_do_not_allocate_or_deallocate() {
    audit(0, true, false);
}

#[test]
fn processed_stream_pending_loop_and_stop_do_not_allocate_or_deallocate() {
    audit(0, true, true);
}

#[test]
fn prepared_resident_processing_and_reset_do_not_allocate_or_deallocate() {
    audit(0, false, true);
}
