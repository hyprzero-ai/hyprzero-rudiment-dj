use super::*;
use std::cell::Cell;

mod loops;
mod prepared;
mod resume;

struct Pages {
    ready: Cell<bool>,
    reads: Cell<usize>,
}
impl FrameSource for &Pages {
    fn frames(&self) -> Option<usize> {
        None
    }
    fn read(&self, frame: usize) -> Result<SourceFrame, Error> {
        assert!(
            frame <= i64::MAX as usize,
            "host reader's position contract"
        );
        self.reads.set(self.reads.get() + 1);
        Ok(if frame < 32 || self.ready.get() {
            SourceFrame::Ready([0.25; 2])
        } else {
            SourceFrame::Pending
        })
    }
}

#[test]
fn lookahead_never_passes_a_position_outside_the_native_reader_contract() {
    let pages = Pages {
        ready: Cell::new(true),
        reads: Cell::new(0),
    };
    let mut deck = ProcessedDeck::new(&pages, 48000).unwrap();
    deck.parameter(0, 0.5).unwrap();
    deck.seek(i64::MAX as usize - 10).unwrap();
    deck.play().unwrap();
    assert_eq!(deck.try_next_frame(), Err(Error::ClockExhausted));
    assert_eq!(pages.reads.get(), 11);
    assert_eq!(deck.playback().frame, i64::MAX as u64 - 10);
}

#[test]
fn partial_window_is_retried_once_per_callback_and_recovers_without_advancing() {
    let pages = Pages {
        ready: Cell::new(false),
        reads: Cell::new(0),
    };
    let mut deck = ProcessedDeck::new(&pages, 48000).unwrap();
    deck.parameter(0, 0.5).unwrap();
    deck.play().unwrap();
    for block in 0..3 {
        deck.begin_block().unwrap();
        for _ in 0..4096 {
            assert_eq!(deck.try_next_frame().unwrap(), [0.; 2]);
        }
        assert_eq!(pages.reads.get(), (block + 1) * 33);
        assert_eq!(deck.playback().frame, 0);
        assert!(deck.buffering());
    }
    pages.ready.set(true);
    for _ in 0..40 {
        deck.begin_block().unwrap();
        for _ in 0..128 {
            deck.try_next_frame().unwrap();
        }
        if !deck.buffering() {
            break;
        }
        assert_eq!(deck.playback().frame, 0, "pre-roll is not played time");
    }
    assert_eq!(deck.playback().frame, 64);
    assert!(!deck.buffering());
}

struct TailSource {
    finite: bool,
}
impl FrameSource for TailSource {
    fn frames(&self) -> Option<usize> {
        self.finite.then_some(9000)
    }
    fn read(&self, frame: usize) -> Result<SourceFrame, Error> {
        Ok(if self.finite && frame >= 9000 {
            SourceFrame::End
        } else {
            SourceFrame::Ready(if frame == 8999 { [0.5, -0.5] } else { [0.; 2] })
        })
    }
}

#[test]
fn finite_eof_drain_preserves_tail_against_an_unlimited_zero_padded_source() {
    for (speed, pitch, lock) in [
        (0.5, -12., true),
        (0.5, 12., true),
        (2., -12., true),
        (2., 12., true),
        (0.75, 7., false),
    ] {
        let mut finite = ProcessedDeck::new(TailSource { finite: true }, 48000).unwrap();
        let mut padded = ProcessedDeck::new(TailSource { finite: false }, 48000).unwrap();
        for deck in [&mut finite, &mut padded] {
            deck.parameter(0, speed).unwrap();
            deck.parameter(1, pitch).unwrap();
            deck.parameter(2, if lock { 1. } else { 0. }).unwrap();
            assert_eq!(deck.prepare(64).unwrap(), Preparation::Ready);
            deck.play().unwrap();
        }
        let mut residual_peak = 0_f32;
        let mut tail_energy = 0.;
        for _ in 0..38000 {
            let a = finite.try_next_frame().unwrap();
            let b = padded.try_next_frame().unwrap();
            residual_peak = residual_peak.max((a[0] - b[0]).abs());
            tail_energy += f64::from(a[0]).powi(2);
        }
        assert!(!finite.playback().playing);
        assert_eq!(finite.playback().frame, 9000);
        assert!(tail_energy > 0.001);
        assert!(
            residual_peak < 1e-5,
            "speed={speed} pitch={pitch} lock={lock}: discarded tail peak {residual_peak}"
        );
    }
}

struct Impulses;
impl FrameSource for Impulses {
    fn frames(&self) -> Option<usize> {
        Some(100_000)
    }
    fn read(&self, frame: usize) -> Result<SourceFrame, Error> {
        Ok(SourceFrame::Ready(if [0, 17, 20_000].contains(&frame) {
            [0.5; 2]
        } else {
            [0.; 2]
        }))
    }
}

fn prime<S: FrameSource>(deck: &mut ProcessedDeck<S>) {
    for _ in 0..1000 {
        match deck.prepare(1).unwrap() {
            Preparation::Ready => return,
            Preparation::Work => (),
            Preparation::Source => panic!("resident fixture must not miss"),
        }
    }
    panic!("unbounded preparation");
}

#[test]
fn prepared_play_seek_and_resume_emit_the_requested_origin_without_clock_advance() {
    for rate in [8000, 44100, 48000, 192000] {
        let mut deck = ProcessedDeck::new(Impulses, rate).unwrap();
        prime(&mut deck); // Activate Key Lock before explicitly disabling it.
        deck.parameter(2, 0.).unwrap(); // Already active DSP does not bypass.
        for origin in [0, 17, 20_000] {
            deck.seek(origin).unwrap();
            prime(&mut deck);
            deck.set_loop(None).unwrap();
            deck.parameter(2, 0.).unwrap();
            assert_eq!(
                deck.preparation(),
                Preparation::Ready,
                "idempotent controls keep prepared audio"
            );
            assert_eq!(deck.playback().frame, origin as u64);
            assert!(!deck.playback().playing);
            assert!(!deck.buffering());
            deck.play().unwrap();
            deck.begin_block().unwrap();
            let first = deck.try_next_frame().unwrap();
            assert!(first[0] > 0.3, "rate {rate}, origin {origin}: {first:?}");
            assert_eq!(deck.playback().frame, origin as u64 + 1);
            deck.pause();
            assert_eq!(deck.preparation(), Preparation::Ready);
        }
    }
}

#[test]
fn cold_start_is_bounded_and_cannot_advance_during_preroll() {
    let pages = Pages {
        ready: Cell::new(true),
        reads: Cell::new(0),
    };
    let mut deck = ProcessedDeck::new(&pages, 192000).unwrap();
    deck.parameter(0, 2.).unwrap();
    deck.play().unwrap();
    for _ in 0..3 {
        let before = pages.reads.get();
        deck.begin_block().unwrap();
        for _ in 0..4096 {
            assert_eq!(deck.try_next_frame().unwrap(), [0.; 2]);
        }
        assert!(pages.reads.get() - before <= deck.processor.max_input_frames() * (4096 / QUANTUM));
        assert_eq!(deck.playback().frame, 0);
        assert_eq!(deck.preparation(), Preparation::Work);
        assert!(deck.buffering());
    }
    // An event storm cannot replenish the current callback's priming budget.
    // Consume one frame of the next quantum; resets cannot refill its budget.
    assert_eq!(deck.try_next_frame().unwrap(), [0.; 2]);
    let before = pages.reads.get();
    for origin in 100..200 {
        deck.seek(origin).unwrap();
        assert_eq!(deck.try_next_frame().unwrap(), [0.; 2]);
    }
    assert_eq!(pages.reads.get(), before);
}

#[test]
fn changing_speed_moves_the_output_head_only_when_that_audio_reaches_output() {
    let pages = Pages {
        ready: Cell::new(true),
        reads: Cell::new(0),
    };
    let mut deck = ProcessedDeck::new(&pages, 48000).unwrap();
    prime(&mut deck); // Keep an active pipeline after disabling Key Lock.
    deck.parameter(2, 0.).unwrap();
    prime(&mut deck);
    deck.play().unwrap();
    deck.parameter(0, 2.).unwrap();
    // The pipeline already contains unity-rate source audio. The new rate is
    // not yet audible and cannot move the waveform head at 2x immediately.
    for frame in 0..4000 {
        if frame % 128 == 0 {
            deck.begin_block().unwrap();
        }
        deck.try_next_frame().unwrap();
        assert_eq!(deck.playback().frame, frame + 1);
    }
    for frame in 4000..12000 {
        if frame % 128 == 0 {
            deck.begin_block().unwrap();
        }
        deck.try_next_frame().unwrap();
    }
    assert!(deck.playback().frame > 16_000);
    assert!(deck.playback().frame < 20_000);
}
