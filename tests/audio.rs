use hyprzero_rudiment_dj::audio::{
    Error, Frame, FrameSource, MAX_BLOCK_FRAMES, Rig, Source, SourceFrame,
};

const A: &[Frame] = &[[0.125, 0.], [0.25, 0.], [0.5, 0.], [1., 0.]];
const B: &[Frame] = &[[0., 0.25], [0., 0.5], [0., 1.], [0., 0.125]];

fn rig() -> Rig<'static> {
    Rig::new(
        Source::prepare(A, 48_000).unwrap(),
        Source::prepare(B, 48_000).unwrap(),
    )
    .unwrap()
}

fn render<const N: usize>(rig: &mut Rig<'_>) -> ([Frame; N], [Frame; N]) {
    let mut master = [[99.; 2]; N];
    let mut cue = [[99.; 2]; N];
    rig.render(&mut master, &mut cue).unwrap();
    (master, cue)
}

#[test]
fn two_heads_render_real_pcm_while_project_is_paused() {
    let mut rig = rig();
    rig.decks[0].play().unwrap();
    rig.decks[1].seek(1).unwrap();
    rig.decks[1].play().unwrap();
    let (master, cue) = render::<2>(&mut rig);
    assert_eq!(master, [[0.0625, 0.25], [0.125, 0.5]]);
    assert_eq!(cue, [[0.; 2]; 2]);
    assert_eq!(rig.decks[0].playback().frame, 2);
    assert_eq!(rig.decks[1].playback().frame, 3);
    assert_eq!(rig.project_playback().frame, 0);
    assert!(!rig.project_playback().playing);
    assert_eq!(rig.audio_frame(), 2);
}

#[test]
fn project_play_does_not_start_decks() {
    let mut rig = rig();
    rig.project_play(true);
    assert_eq!(render::<3>(&mut rig).0, [[0.; 2]; 3]);
    assert_eq!(rig.project_playback().frame, 3);
    assert_eq!(rig.audio_frame(), 3);
    assert!(
        rig.decks
            .iter()
            .all(|d| !d.playback().playing && d.playback().frame == 0)
    );
}

#[test]
fn project_seek_pause_and_resume_do_not_move_deck_heads() {
    let mut rig = rig();
    rig.decks[0].play().unwrap();
    rig.mixer.set_crossfade(0.).unwrap();
    rig.project_play(true);
    assert_eq!(render::<1>(&mut rig).0, [[0.125, 0.]]);
    rig.project_seek(100_000);
    rig.project_play(false);
    assert_eq!(render::<1>(&mut rig).0, [[0.25, 0.]]);
    assert_eq!(rig.project_playback().frame, 100_000);
    rig.project_play(true);
    assert_eq!(render::<1>(&mut rig).0, [[0.5, 0.]]);
    assert_eq!(rig.project_playback().frame, 100_001);
    assert_eq!(rig.decks[0].playback().frame, 3);
}

#[test]
fn paused_deck_does_not_pause_other_deck_or_project() {
    let mut rig = rig();
    rig.project_play(true);
    for deck in &mut rig.decks {
        deck.play().unwrap();
    }
    render::<1>(&mut rig);
    rig.decks[0].pause();
    let (master, _) = render::<1>(&mut rig);
    assert_eq!(master, [[0., 0.25]]);
    assert_eq!(rig.decks[0].playback().frame, 1);
    assert_eq!(rig.decks[1].playback().frame, 2);
    assert_eq!(rig.project_playback().frame, 2);
}

#[test]
fn loop_wraps_at_exact_samples_across_blocks() {
    let mut rig = rig();
    rig.decks[0].set_loop(Some(1..3)).unwrap();
    assert!(!rig.decks[0].playback().playing);
    rig.decks[0].play().unwrap();
    rig.mixer.set_crossfade(0.).unwrap();
    assert_eq!(render::<3>(&mut rig).0, [[0.25, 0.], [0.5, 0.], [0.25, 0.]]);
    assert_eq!(render::<2>(&mut rig).0, [[0.5, 0.], [0.25, 0.]]);
    assert_eq!(rig.decks[0].playback().frame, 2);
}

#[test]
fn invalid_seek_and_loop_are_atomic() {
    let mut rig = rig();
    rig.decks[0].set_loop(Some(1..3)).unwrap();
    rig.decks[0].play().unwrap();
    let previous = rig.decks[0].playback();
    for (start, end) in [(0, 0), (3, 2), (0, 5), (usize::MAX, usize::MAX)] {
        let range = start..end;
        assert_eq!(rig.decks[0].set_loop(Some(range)), Err(Error::InvalidLoop));
        assert_eq!(rig.decks[0].playback(), previous);
    }
    for frame in [0, 3, 4, usize::MAX] {
        assert_eq!(rig.decks[0].seek(frame), Err(Error::InvalidPosition));
        assert_eq!(rig.decks[0].playback(), previous);
    }
    rig.mixer.set_crossfade(0.).unwrap();
    assert_eq!(render::<3>(&mut rig).0, [[0.25, 0.], [0.5, 0.], [0.25, 0.]]);
}

#[test]
fn end_of_source_is_silent_until_explicit_seek_and_play() {
    let mut rig = rig();
    rig.mixer.set_crossfade(0.).unwrap();
    rig.decks[0].seek(3).unwrap();
    rig.decks[0].play().unwrap();
    assert_eq!(render::<3>(&mut rig).0, [[1., 0.], [0., 0.], [0., 0.]]);
    assert_eq!(rig.decks[0].playback().frame, 4);
    assert_eq!(rig.decks[0].play(), Err(Error::InvalidPosition));
    rig.decks[0].seek(0).unwrap();
    assert_eq!(render::<1>(&mut rig).0, [[0.; 2]]);
    rig.decks[0].play().unwrap();
    assert_eq!(render::<1>(&mut rig).0, [[0.125, 0.]]);
}

#[test]
fn cue_is_separate_from_master_crossfade_and_fader() {
    let mut rig = rig();
    for deck in &mut rig.decks {
        deck.play().unwrap();
    }
    rig.mixer.set_cue([false, true]);
    rig.mixer.set_crossfade(0.).unwrap();
    rig.mixer.set_gains([1., 0.]).unwrap();
    let (master, cue) = render::<1>(&mut rig);
    assert_eq!(master, [[0.125, 0.]]);
    assert_eq!(cue, [[0., 0.125]]);
}

#[test]
fn stop_all_silences_both_outputs_without_resetting_heads() {
    let mut rig = rig();
    for deck in &mut rig.decks {
        deck.play().unwrap();
    }
    rig.mixer.set_cue([true, true]);
    rig.project_play(true);
    render::<2>(&mut rig);
    rig.stop_all();
    assert_eq!(render::<2>(&mut rig), ([[0.; 2]; 2], [[0.; 2]; 2]));
    assert_eq!(rig.project_playback().frame, 2);
    assert!(!rig.project_playback().playing);
    assert_eq!(rig.audio_frame(), 4);
    assert!(
        rig.decks
            .iter()
            .all(|d| !d.playback().playing && d.playback().frame == 2)
    );
}

#[test]
fn invalid_audio_parameters_are_rejected_before_processing() {
    assert!(Source::prepare(&[], 48_000).is_err());
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for frame in [[value, 0.], [0., value]] {
            assert!(matches!(
                Source::prepare(&[frame], 48_000),
                Err(Error::InvalidSource)
            ));
        }
    }
    let overshoot = [[1.1, -1.1]];
    let source = Source::prepare(&overshoot, 48_000).unwrap();
    assert!(matches!(source.read(0), Ok(SourceFrame::Ready(frame)) if frame == overshoot[0]));
    for rate in [0, 7999, 192001, u32::MAX] {
        assert!(Source::prepare(A, rate).is_err());
    }
    assert!(matches!(
        Rig::new(
            Source::prepare(A, 44_100).unwrap(),
            Source::prepare(B, 48_000).unwrap()
        ),
        Err(Error::SampleRateMismatch)
    ));
    let mut rig = rig();
    rig.decks[0].play().unwrap();
    for value in [f32::NAN, f32::INFINITY, -0.1, 2.1] {
        assert_eq!(rig.mixer.set_gains([value, 1.]), Err(Error::InvalidGain));
        assert_eq!(rig.mixer.set_crossfade(value), Err(Error::InvalidGain));
    }
    assert_eq!(render::<1>(&mut rig).0, [[0.0625, 0.]]);
}

#[test]
fn invalid_blocks_do_not_touch_output_or_advance_heads() {
    let mut rig = rig();
    rig.decks[0].play().unwrap();
    let mut master = [[99.; 2]; 2];
    assert_eq!(
        rig.render(&mut master, &mut [[0.; 2]; 1]),
        Err(Error::InvalidBlock)
    );
    assert_eq!(master, [[99.; 2]; 2]);
    assert_eq!(rig.audio_frame(), 0);
    assert_eq!(rig.decks[0].playback().frame, 0);
    let mut oversized = vec![[99.; 2]; MAX_BLOCK_FRAMES + 1];
    let mut cue = vec![[99.; 2]; MAX_BLOCK_FRAMES + 1];
    assert_eq!(
        rig.render(&mut oversized, &mut cue),
        Err(Error::InvalidBlock)
    );
    assert!(oversized.iter().chain(&cue).all(|frame| *frame == [99.; 2]));
}

#[test]
fn clock_overflow_rejects_whole_block_and_pause_allows_audio_to_continue() {
    let mut rig = rig();
    rig.decks[0].play().unwrap();
    rig.project_seek(u64::MAX);
    rig.project_play(true);
    let mut master = [[99.; 2]; 1];
    let mut cue = [[99.; 2]; 1];
    assert_eq!(
        rig.render(&mut master, &mut cue),
        Err(Error::ClockExhausted)
    );
    assert_eq!(master, [[99.; 2]]);
    assert_eq!(cue, [[99.; 2]]);
    assert_eq!(rig.audio_frame(), 0);
    assert_eq!(rig.decks[0].playback().frame, 0);
    rig.project_play(false);
    assert_eq!(render::<1>(&mut rig).0, [[0.0625, 0.]]);
}

#[test]
fn block_partition_does_not_change_pcm_or_positions() {
    let mut whole = rig();
    let mut split = rig();
    for rig in [&mut whole, &mut split] {
        for deck in &mut rig.decks {
            deck.set_loop(Some(0..4)).unwrap();
            deck.play().unwrap();
        }
        rig.project_play(true);
        rig.mixer.set_cue([true, false]);
    }
    let (expected, expected_cue) = render::<37>(&mut whole);
    let mut actual = vec![];
    let mut actual_cue = vec![];
    for count in [1, 7, 0, 16, 13] {
        let mut master = vec![[0.; 2]; count];
        let mut cue = vec![[0.; 2]; count];
        split.render(&mut master, &mut cue).unwrap();
        actual.extend(master);
        actual_cue.extend(cue);
    }
    assert_eq!(actual, expected);
    assert_eq!(actual_cue, expected_cue);
    assert_eq!(split.audio_frame(), whole.audio_frame());
    assert_eq!(split.project_playback(), whole.project_playback());
    for i in 0..2 {
        assert_eq!(split.decks[i].playback(), whole.decks[i].playback());
    }
}
