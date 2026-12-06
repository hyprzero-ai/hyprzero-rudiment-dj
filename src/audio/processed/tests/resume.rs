use super::*;

#[test]
fn hard_stop_clears_even_paused_history_and_cold_work_is_callback_size_independent() {
    for rate in [44_100, 48_000, 96_000] {
        let mut delays = vec![];
        for quantum in [128, 256, 512] {
            let pages = Pages {
                ready: Cell::new(true),
                reads: Cell::new(0),
            };
            let mut deck = ProcessedDeck::new(&pages, rate).unwrap();
            prime(&mut deck);
            deck.play().unwrap();
            deck.begin_block().unwrap();
            for _ in 0..37 {
                deck.try_next_frame().unwrap();
            }
            deck.pause();
            let position = deck.playback().frame;
            deck.stop();
            assert_eq!(
                deck.preparation(),
                Preparation::Work,
                "hard Stop is not Pause"
            );
            deck.play().unwrap();
            let mut silent = 0;
            loop {
                if silent % quantum == 0 {
                    deck.begin_block().unwrap();
                }
                let sample = deck.try_next_frame().unwrap();
                if !deck.buffering() {
                    assert!(sample[0] > 0.01);
                    break;
                }
                assert_eq!(sample, [0.; 2]);
                assert_eq!(deck.playback().frame, position);
                silent += 1;
                assert!(silent <= rate as usize / 10 + QUANTUM);
            }
            delays.push(silent);
        }
        assert!(
            delays.iter().all(|v| *v == delays[0]),
            "rate {rate}: {delays:?}"
        );
    }
}

#[test]
fn ordinary_pause_resumes_prepared_pcm_without_one_frame_of_preroll() {
    for rate in [44_100, 48_000, 96_000] {
        for quantum in [256, 512] {
            for (speed, pitch) in [(1., 0.), (0.92, -3.), (1.08, 4.)] {
                let mut reference = ProcessedDeck::new(Impulses, rate).unwrap();
                let mut paused = ProcessedDeck::new(Impulses, rate).unwrap();
                for deck in [&mut reference, &mut paused] {
                    deck.parameter(0, speed).unwrap();
                    deck.parameter(1, pitch).unwrap();
                    prime(deck);
                    deck.play().unwrap();
                }
                for n in 0..quantum * 3 + 37 {
                    if n % quantum == 0 {
                        reference.begin_block().unwrap();
                        paused.begin_block().unwrap();
                    }
                    assert_eq!(
                        reference.try_next_frame().unwrap(),
                        paused.try_next_frame().unwrap()
                    );
                }
                paused.pause();
                let position = paused.playback().frame;
                for _ in 0..10 {
                    paused.begin_block().unwrap();
                    for _ in 0..quantum {
                        assert_eq!(paused.try_next_frame().unwrap(), [0.; 2]);
                    }
                }
                assert_eq!(paused.playback().frame, position);
                paused.play().unwrap();
                for n in 0..quantum * 5 {
                    if n % quantum == 0 {
                        reference.begin_block().unwrap();
                        paused.begin_block().unwrap();
                    }
                    assert_eq!(
                        reference.try_next_frame().unwrap(),
                        paused.try_next_frame().unwrap(),
                        "rate {rate}, quantum {quantum}, resumed frame {n}"
                    );
                    assert!(
                        !paused.buffering(),
                        "ordinary Pause must not discard prepared DSP"
                    );
                    assert_eq!(reference.playback().frame, paused.playback().frame);
                }
            }
        }
    }
}

/// A SYNC tempo match lands on a paused, prepared deck. Play must start on its
/// first frame and at the new speed: a SYNC start is timed to the beat.
#[test]
fn a_tempo_change_while_paused_starts_at_the_new_tempo_without_a_stall() {
    for rate in [44_100, 48_000] {
        let mut deck = ProcessedDeck::new(Impulses, rate).unwrap();
        prime(&mut deck);
        let position = deck.playback().frame;
        deck.parameter(0, 1.0164).unwrap();
        // The paused deck primes the new tempo over the following host blocks.
        for _ in 0..64 {
            deck.begin_block().unwrap();
            deck.try_next_frame().unwrap();
        }
        assert_eq!(
            deck.preparation(),
            Preparation::Ready,
            "rate {rate}: primed while paused"
        );
        assert_eq!(
            deck.playback().frame,
            position,
            "rate {rate}: the paused head stays"
        );
        deck.play().unwrap();
        let frames = 4096;
        deck.begin_block().unwrap();
        for _ in 0..frames {
            deck.try_next_frame().unwrap();
            assert!(!deck.buffering(), "rate {rate}: no cold stall at Play");
        }
        // From the first frame at the new tempo, not a window at the old one.
        let advanced = (deck.playback().frame - position) as f64;
        assert!(
            (advanced - frames as f64 * 1.0164).abs() <= 2.,
            "rate {rate}: advanced {advanced} frames in {frames}"
        );
    }
}
