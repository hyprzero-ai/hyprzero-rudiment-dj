use super::*;

struct Constant;
impl FrameSource for Constant {
    fn frames(&self) -> Option<usize> {
        Some(100_000)
    }
    fn read(&self, _: usize) -> Result<SourceFrame, Error> {
        Ok(SourceFrame::Ready([0.25; 2]))
    }
}

#[test]
fn warm_loop_changes_keep_prepared_audio_and_the_delivered_cursor() {
    for rate in [44_100, 48_000, 96_000] {
        let mut deck = ProcessedDeck::new(Constant, rate).unwrap();
        prime(&mut deck);
        deck.play().unwrap();
        for _ in 0..2000 {
            deck.try_next_frame().unwrap();
        }
        for range in [Some(0..20_000), Some(0..19_000), None, Some(0..30_000)] {
            let before = deck.playback().frame;
            deck.set_loop(range).unwrap();
            assert_eq!(deck.playback().frame, before);
            assert_eq!(
                deck.preparation(),
                Preparation::Ready,
                "warm loop edit cannot prime again"
            );
            for _ in 0..1500 {
                let pcm = deck.try_next_frame().unwrap();
                assert!(!deck.buffering());
                assert!(pcm[0] > 0.15, "warm loop must not insert silence: {pcm:?}");
            }
        }
    }
}

/// A loop set just before the head reaches its end, after the stretcher has
/// already read past that end: the queued audio plays out, but the deck stays
/// where an exact wrap would have put it (the beat, and SYNC, hold).
#[test]
fn a_loop_set_behind_the_read_cursor_keeps_the_beat() {
    for rate in [44_100, 48_000] {
        let mut deck = ProcessedDeck::new(Constant, rate).unwrap();
        prime(&mut deck);
        deck.play().unwrap();
        for _ in 0..8192 {
            deck.try_next_frame().unwrap();
        }
        let head = deck.playback().frame as usize;
        let (start, end) = (head - 2_000, head + 200);
        deck.set_loop(Some(start..end)).unwrap();
        let frames = 20_000;
        for _ in 0..frames {
            assert!(deck.try_next_frame().unwrap()[0] > 0.15);
        }
        let ideal = start + (head + frames - start) % (end - start);
        let actual = deck.playback().frame as usize;
        assert!(
            actual.abs_diff(ideal) <= 2,
            "rate {rate}: head {actual}, an exact wrap gives {ideal}"
        );
    }
}

#[test]
fn disabling_a_short_loop_keeps_queued_wraps_in_the_delivered_head() {
    let mut deck = ProcessedDeck::new(Constant, 48_000).unwrap();
    deck.set_loop(Some(100..228)).unwrap();
    prime(&mut deck);
    deck.play().unwrap();
    for _ in 0..64 {
        deck.try_next_frame().unwrap();
    }
    let head = deck.playback().frame;
    deck.set_loop(None).unwrap();
    // This whole output quantum was already processed with the original loop.
    // Its head must wrap with that audio, not with today's disabled loop flag.
    for i in 1..=64 {
        assert!(deck.try_next_frame().unwrap()[0] > 0.15);
        assert_eq!(deck.playback().frame, 100 + (head - 100 + i) % 128);
    }
    for _ in 0..20_000 {
        assert!(deck.try_next_frame().unwrap()[0] > 0.15);
    }
    assert!(
        deck.playback().frame > 228,
        "eventually reaches post-loop source"
    );
}

#[test]
fn repeated_short_loop_edits_and_live_speed_changes_keep_bounded_history() {
    for rate in [44_100, 48_000, 96_000] {
        let mut deck = ProcessedDeck::new(Constant, rate).unwrap();
        let mut reference = ProcessedDeck::new(Constant, rate).unwrap();
        deck.set_loop(Some(0..128)).unwrap();
        reference.set_loop(Some(0..128)).unwrap();
        prime(&mut deck);
        prime(&mut reference);
        deck.play().unwrap();
        reference.play().unwrap();
        for block in 0..1200 {
            if block % 7 == 0 {
                deck.parameter(0, if block % 2 == 0 { 0.5 } else { 2. })
                    .unwrap();
                reference
                    .parameter(0, if block % 2 == 0 { 0.5 } else { 2. })
                    .unwrap();
                deck.set_loop(Some(
                    0..if block % 3 == 0 && deck.playback().frame < 256 {
                        256
                    } else {
                        512
                    },
                ))
                .unwrap();
            }
            deck.begin_block().unwrap();
            reference.begin_block().unwrap();
            for _ in 0..128 {
                let pcm = deck.try_next_frame().unwrap();
                assert_eq!(
                    pcm,
                    reference.try_next_frame().unwrap(),
                    "loop edit changed identical source PCM: rate={rate} block={block}"
                );
                assert!(pcm.iter().all(|s| s.is_finite()));
                assert!(!deck.buffering());
                assert!(deck.playback().frame < 512);
            }
        }
    }
}
