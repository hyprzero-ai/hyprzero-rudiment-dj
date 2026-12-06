//! Explicit macOS C/C++ and Rust heap audit. Uses the audio SDK's test-only
//! interposer; never inject it into the application or a user process.
use crate::audio::mixer::Mixer;
use crate::audio::processed::{Preparation, ProcessedDeck};
use crate::audio::{Error, FrameSource, SourceFrame};
use std::ffi::{c_char, c_void};

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

fn interposer() -> (unsafe extern "C" fn(), unsafe extern "C" fn() -> u64) {
    // SAFETY: explicit task fixture exports the exact signatures declared
    // here. The sanity call verifies C++ new/delete interposition is active.
    unsafe {
        let handle = -2_isize as *mut c_void;
        let begin = dlsym(handle, c"ferment_heap_begin".as_ptr());
        let end = dlsym(handle, c"ferment_heap_end".as_ptr());
        let sanity = dlsym(handle, c"ferment_heap_sanity".as_ptr());
        assert!(!begin.is_null() && !end.is_null() && !sanity.is_null());
        let begin = std::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(begin);
        let end = std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> u64>(end);
        let sanity = std::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(sanity);
        begin();
        sanity();
        assert!(end() >= 2);
        (begin, end)
    }
}

#[test]
#[ignore = "inject audio-stretch/tests/native_heap.cpp into THIS test binary"]
fn family_mixer_processing_sweeps_stop_and_retirement_have_no_native_heap_calls() {
    let (begin, end) = interposer();
    for rate in [8000, 44100, 48000, 96000, 192000] {
        let mut mixer = Mixer::new(rate).unwrap();
        let input = [0.3; 1024];
        let mut output = [0.; 512];
        // SAFETY: thread-local fixture counters; construction/drop outside audit.
        unsafe {
            begin();
        }
        for i in 0..2000 {
            if i % 31 == 0 {
                mixer
                    .parameter(7, if i % 2 == 0 { -15. } else { 15. })
                    .unwrap();
                mixer
                    .parameter(10, if i % 3 == 0 { -1. } else { 1. })
                    .unwrap();
                mixer.parameter(5, (i % 2) as f64).unwrap();
            }
            if i % 127 == 0 {
                mixer.reset().unwrap();
            }
            if i % 37 == 0 {
                mixer.retire_inputs(1 << (i % 4)).unwrap();
            }
            mixer.process(&input, &mut output).unwrap();
        }
        let calls = unsafe { end() };
        assert_eq!(calls, 0, "native heap activity at {rate} Hz");
    }
}

struct Constant;

impl FrameSource for Constant {
    fn frames(&self) -> Option<usize> {
        None
    }

    fn read(&self, _: usize) -> Result<SourceFrame, Error> {
        Ok(SourceFrame::Ready([0.25, -0.25]))
    }
}

#[test]
#[ignore = "inject audio-stretch/tests/native_heap.cpp into THIS test binary"]
fn default_preparation_live_controls_and_reset_have_no_native_heap_calls() {
    let (begin, end) = interposer();
    for rate in [8000, 44100, 48000, 96000, 192000] {
        let mut deck = ProcessedDeck::new(Constant, rate).unwrap();
        // SAFETY: test-only thread-local counters. Creation/drop are excluded;
        // preparation, first controls, live processing and reset are included.
        unsafe { begin() };
        for i in 0..1000 {
            if i % 173 == 0 {
                deck.pause();
                deck.seek(i as usize * 128).unwrap();
                let mut ready = false;
                for _ in 0..4 {
                    if deck.prepare(64).unwrap() == Preparation::Ready {
                        ready = true;
                        break;
                    }
                }
                assert!(ready);
                deck.play().unwrap();
            }
            if i % 31 == 30 {
                deck.parameter(0, if i % 2 == 0 { 0.5 } else { 2. })
                    .unwrap();
                deck.parameter(1, if i % 3 == 0 { -12. } else { 12. })
                    .unwrap();
                deck.parameter(2, (i % 2) as f64).unwrap();
            }
            deck.begin_block().unwrap();
            for _ in 0..128 {
                deck.try_next_frame().unwrap();
                assert!(!deck.buffering());
            }
        }
        let calls = unsafe { end() };
        assert_eq!(calls, 0, "native Deck heap activity at {rate} Hz");
    }
}
