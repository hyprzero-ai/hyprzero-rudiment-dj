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
            deck.begin_block();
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
                    deck.begin_block();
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
                        reference.begin_block();
                        paused.begin_block();
                    }
                    assert_eq!(
                        reference.try_next_frame().unwrap(),
                        paused.try_next_frame().unwrap()
                    );
                }
                paused.pause();
                let position = paused.playback().frame;
                for _ in 0..10 {
                    paused.begin_block();
                    for _ in 0..quantum {
                        assert_eq!(paused.try_next_frame().unwrap(), [0.; 2]);
                    }
                }
                assert_eq!(paused.playback().frame, position);
                paused.play().unwrap();
                for n in 0..quantum * 5 {
                    if n % quantum == 0 {
                        reference.begin_block();
                        paused.begin_block();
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
