use super::*;

#[test]
fn prepared_dry_unity_preserves_exact_samples_origin_loop_and_eof() {
    let samples = [[0.25, -0.125], [0.5, -0.75], [0.125, 0.625]];
    for rate in [8000, 44100, 48000, 96000, 192000] {
        let source = crate::audio::Source::prepare(&samples, rate).unwrap();
        let mut deck = ProcessedDeck::new(source, rate).unwrap();
        deck.parameter(2, 0.).unwrap();
        for origin in 0..samples.len() {
            deck.seek(origin).unwrap();
            assert_eq!(deck.prepare(1).unwrap(), Preparation::Ready);
            assert_eq!(deck.latency().pitch_output, 0);
            assert_eq!(deck.latency().source_lookahead, 0);
            assert_eq!(deck.playback().frame, origin as u64);
            assert!(!deck.playback().playing);
            deck.play().unwrap();
            deck.begin_block().unwrap();
            for expected in &samples[origin..] {
                assert_eq!(deck.try_next_frame().unwrap(), *expected);
                assert!(!deck.buffering());
            }
            assert!(!deck.playback().playing);
            assert_eq!(deck.playback().frame, samples.len() as u64);
            assert_eq!(deck.prepare(64).unwrap(), Preparation::Ready);
            assert_eq!(deck.play(), Err(Error::InvalidPosition));
        }
        deck.set_loop(Some(1..3)).unwrap();
        assert_eq!(deck.prepare(1).unwrap(), Preparation::Ready);
        deck.play().unwrap();
        for i in 0..100 {
            assert_eq!(deck.try_next_frame().unwrap(), samples[1 + i % 2]);
        }
    }
}

#[test]
fn prepared_dry_unity_checks_source_without_advancing_or_spectral_work() {
    let pages = Pages {
        ready: Cell::new(false),
        reads: Cell::new(0),
    };
    let mut deck = ProcessedDeck::new(&pages, 192000).unwrap();
    deck.parameter(2, 0.).unwrap();
    deck.seek(100).unwrap();
    for _ in 0..3 {
        let before = pages.reads.get();
        assert_eq!(deck.prepare(64).unwrap(), Preparation::Source);
        assert_eq!(pages.reads.get() - before, 1);
        assert_eq!(deck.playback().frame, 100);
        assert!(!deck.playback().playing);
    }
    pages.ready.set(true);
    assert_eq!(deck.prepare(1).unwrap(), Preparation::Ready);
    deck.play().unwrap();
    assert_eq!(deck.try_next_frame().unwrap(), [0.25; 2]);
    assert_eq!(deck.playback().frame, 101);
    // Non-unity processing remains sticky, even after returning to dry settings.
    deck.pause();
    deck.parameter(0, 1.25).unwrap();
    prime(&mut deck);
    deck.parameter(0, 1.).unwrap();
    prime(&mut deck);
    assert!(deck.latency().pitch_output > 0);
    deck.play().unwrap();
    deck.begin_block().unwrap();
    deck.try_next_frame().unwrap();
    assert!(!deck.buffering());
}

struct Tone(u32);

impl FrameSource for Tone {
    fn frames(&self) -> Option<usize> {
        None
    }

    fn read(&self, frame: usize) -> Result<SourceFrame, Error> {
        let phase = std::f64::consts::TAU * 440. * frame as f64 / f64::from(self.0);
        Ok(SourceFrame::Ready([
            (phase.sin() * 0.25) as f32,
            (phase.cos() * 0.25) as f32,
        ]))
    }
}

#[test]
fn prepared_default_key_lock_preserves_impulse_origin_and_noop_controls() {
    for rate in [8000, 44100, 48000, 96000, 192000] {
        let mut deck = ProcessedDeck::new(Impulses, rate).unwrap();
        for origin in [0, 17, 20_000] {
            deck.seek(origin).unwrap();
            prime(&mut deck);
            deck.parameter(0, 1.).unwrap();
            deck.parameter(1, 0.).unwrap();
            deck.parameter(2, 1.).unwrap();
            assert_eq!(deck.preparation(), Preparation::Ready);
            assert_eq!(deck.playback().frame, origin as u64);
            assert!(!deck.playback().playing);
            deck.play().unwrap();
            deck.begin_block().unwrap();
            assert!(deck.try_next_frame().unwrap()[0] > 0.3);
            assert_eq!(deck.playback().frame, origin as u64 + 1);
            assert!(!deck.buffering());
            deck.pause();
        }
    }
}

#[test]
fn prepared_default_key_lock_accepts_first_live_tempo_change_without_cold_buffering() {
    for rate in [8000, 44100, 48000, 96000, 192000] {
        let mut deck = ProcessedDeck::new(Tone(rate), rate).unwrap();
        prime(&mut deck);
        assert_eq!(deck.playback().frame, 0);
        assert!(!deck.playback().playing);
        deck.play().unwrap();
        // Start at the untouched manifest defaults, then exercise the same
        // processor as Sync or a user changes tempo/pitch/Key Lock. No reset,
        // re-create or preparation is permitted while it is playing.
        for (speed, semitones, lock) in [
            (1., 0., 1.),
            (1.125, 0., 1.),
            (0.8, 0., 1.),
            (1., 0., 1.),
            (1., 3., 1.),
            (1., 0., 0.),
            (1., 0., 1.),
        ] {
            deck.parameter(0, speed).unwrap();
            deck.parameter(1, semitones).unwrap();
            deck.parameter(2, lock).unwrap();
            for _ in 0..(rate as usize / QUANTUM / 2) {
                let before = deck.playback().frame;
                deck.begin_block().unwrap();
                let mut energy = 0.;
                for _ in 0..QUANTUM {
                    let frame = deck.try_next_frame().unwrap();
                    assert!(frame.iter().all(|x| x.is_finite() && x.abs() < 1.));
                    assert!(
                        !deck.buffering(),
                        "rate {rate}, speed {speed}, pitch {semitones}, lock {lock}"
                    );
                    energy += frame.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>();
                }
                assert!(energy > 0.01, "a Ready transport must actually emit PCM");
                assert!(deck.playback().frame > before);
                assert_eq!(deck.preparation(), Preparation::Ready);
            }
        }
    }
}

#[test]
fn default_preparation_is_bounded_and_source_misses_do_not_consume_origin() {
    let pages = Pages {
        ready: Cell::new(false),
        reads: Cell::new(0),
    };
    let mut deck = ProcessedDeck::new(&pages, 192000).unwrap();
    for _ in 0..3 {
        let before = pages.reads.get();
        assert_eq!(deck.prepare(1).unwrap(), Preparation::Source);
        assert_eq!(pages.reads.get() - before, 33);
        assert_eq!(deck.playback().frame, 0);
        assert!(!deck.playback().playing);
        assert!(!deck.buffering());
    }
    pages.ready.set(true);
    for _ in 0..10 {
        let before = pages.reads.get();
        assert_eq!(deck.prepare(1).unwrap(), Preparation::Work);
        assert!(pages.reads.get() - before <= deck.processor.max_input_frames());
        assert_eq!(deck.playback().frame, 0);
        assert!(!deck.playback().playing);
    }
    prime(&mut deck);
    let before = pages.reads.get();
    assert_eq!(deck.prepare(64).unwrap(), Preparation::Ready);
    assert_eq!(pages.reads.get(), before, "Ready is not re-primed");
    deck.play().unwrap();
    deck.begin_block().unwrap();
    assert!(deck.try_next_frame().unwrap()[0].abs() > 0.1);
    assert_eq!(deck.playback().frame, 1);
    assert!(!deck.buffering());
}
