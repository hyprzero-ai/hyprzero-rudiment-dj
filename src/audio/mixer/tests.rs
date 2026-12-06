use super::*;

#[test]
fn send_is_post_fader_while_meter_remains_pre_fader() {
    let mut mixer = Mixer::new(48_000).unwrap();
    mixer.parameter(33, 1.).unwrap(); // Send 1, channel A.
    mixer.reset().unwrap();
    let input = [0.4, -0.4, 0., 0., 0., 0., 0., 0.].repeat(128);
    let mut output = [0.; 128 * 8];
    mixer.process(&input, &mut output).unwrap();
    assert!((output[0] - 0.2).abs() < 1e-6);
    assert!((output[4] - 0.2).abs() < 1e-6);
    assert_eq!(output[6], 0.);
    assert!((mixer.meters().values[0].level - 0.4).abs() < 1e-6);

    mixer.parameter(5, 0.).unwrap();
    mixer.reset().unwrap();
    output.fill(0.);
    mixer.process(&input, &mut output).unwrap();
    assert_eq!(output[4], 0.);
    assert!((mixer.meters().values[0].level - 0.4).abs() < 1e-6);
}

#[test]
fn independent_c_and_d_reach_the_master_with_the_ab_crossfader_at_either_end() {
    let mut mixer = Mixer::new(48000).unwrap();
    let input = [0., 0., 0., 0., 0.6, 0., 0., 0.4].repeat(48);
    for end in [0., 1.] {
        mixer.parameter(17, 0.).unwrap();
        mixer.parameter(0, end).unwrap();
        mixer.reset().unwrap();
        let mut out = [0.; 48 * 4];
        mixer.process(&input, &mut out).unwrap();
        assert_eq!(out[0..4], [0.3, 0.2, 0., 0.]);
        assert!(mixer.meters().values[4].level > 0. && mixer.meters().values[5].level > 0.);
    }
}

#[test]
fn meters_measure_post_eq_pre_fader_and_actual_stereo_master_with_peak_hold() {
    let mut mixer = Mixer::new(48000).unwrap();
    for (slot, value) in [(1, 2.), (5, 0.), (6, 0.)] {
        mixer.parameter(slot, value).unwrap();
    }
    mixer.reset().unwrap();
    let pcm = run(&mut mixer, 128, [0.6, -0.4, 0.2, -0.3]);
    assert!(pcm.iter().all(|v| *v == 0.));
    let m = mixer.meters();
    assert_eq!(m.count, 6);
    assert!((m.values[0].level - 1.2).abs() < 1e-6);
    assert_eq!(m.values[0].clipped, 1);
    assert!((m.values[1].level - 0.3).abs() < 1e-6);
    assert_eq!(m.values[2].level, 0.);
    assert_eq!(m.values[3].level, 0.);
    mixer.parameter(7, -15.).unwrap();
    mixer.reset().unwrap();
    run(&mut mixer, 48000, [0.6, -0.4, 0.2, -0.3]);
    assert!(
        mixer.meters().values[0].level < 0.25,
        "meter must follow EQ, not raw input"
    );
    mixer.parameter(5, 1.).unwrap();
    mixer.parameter(6, 1.).unwrap();
    mixer.reset().unwrap();
    let pcm = run(&mut mixer, 128, [0.6, -0.4, 0.2, -0.3]);
    let levels = mixer.meters();
    for side in 0..2 {
        let peak = pcm
            .as_chunks::<4>()
            .0
            .iter()
            .map(|f| f[side].abs())
            .fold(0., f32::max);
        assert!((levels.values[side + 2].peak - peak).abs() < 1e-6);
    }
    mixer.reset().unwrap();
    assert!(
        mixer
            .meters()
            .values
            .iter()
            .all(|v| *v == hyprzero_rudiment_sdk::abi::Meter::default())
    );
}

#[test]
fn bypass_ignores_saved_crossfader_position_and_preserves_centre_headroom() {
    for position in [0., 0.13, 0.5, 0.97, 1.] {
        let mut mixer = Mixer::new(48000).unwrap();
        mixer.parameter(0, position).unwrap();
        mixer.parameter(3, 1.).unwrap();
        mixer.parameter(4, 1.).unwrap();
        mixer.reset().unwrap();
        assert_eq!(
            run(&mut mixer, 128, [0.25, -0.5, 0.5, 0.25]),
            [0.375, -0.125, 0.375, -0.125].repeat(128)
        );
        mixer.parameter(5, 0.).unwrap();
        mixer.reset().unwrap();
        assert_eq!(
            run(&mut mixer, 128, [0.25, -0.5, 0.5, 0.25]),
            [0.25, 0.125, 0.375, -0.125].repeat(128)
        );
        // The legacy SDK parameter retains its semantics only with an explicit
        // opt-in. No normal tile, node or Inspector exposes this old control.
        mixer.parameter(17, 0.).unwrap();
        mixer.parameter(5, 1.).unwrap();
        mixer.parameter(0, 0.).unwrap();
        mixer.reset().unwrap();
        assert_eq!(
            run(&mut mixer, 128, [0.25, -0.5, 0.5, 0.25]),
            [0.25, -0.5, 0.375, -0.125].repeat(128)
        );
    }
}

fn run(mixer: &mut Mixer, frames: usize, input: [f32; 4]) -> Vec<f32> {
    let [al, ar, bl, br] = input;
    let input = [al, ar, bl, br, 0., 0., 0., 0.].repeat(frames);
    let mut output = vec![0.; frames * 4];
    for (input, output) in input.chunks(4096 * 8).zip(output.chunks_mut(4096 * 4)) {
        mixer.process(input, output).unwrap();
    }
    output
}

#[test]
fn default_is_transparent_and_cue_is_post_eq_but_pre_fader() {
    let mut mixer = Mixer::new(48000).unwrap();
    assert_eq!(
        run(&mut mixer, 100, [0.25, -0.25, 0.5, -0.5]),
        [0.375, -0.375, 0., 0.].repeat(100)
    );
    for (i, value) in [(3, 1.), (5, 0.), (6, 0.), (15, 0.)] {
        mixer.parameter(i, value).unwrap();
    }
    mixer.reset().unwrap();
    assert_eq!(
        run(&mut mixer, 100, [0.25, -0.25, 0.5, -0.5]),
        [0., 0., 0.125, -0.125].repeat(100)
    );
    mixer.parameter(7, -15.).unwrap();
    mixer.reset().unwrap();
    let output = run(&mut mixer, 4800, [0.25, -0.25, 0.5, -0.5]);
    let cue = output[output.len() - 2];
    assert!(
        (cue - 0.125 * 10_f32.powf(-15. / 20.)).abs() < 0.001,
        "{cue}"
    );
}

#[test]
fn neutral_eq_has_no_tail_after_source_pause_or_revoke() {
    for rate in [8000, 44100, 48000, 96000, 192000] {
        let mut mixer = Mixer::new(rate).unwrap();
        mixer.parameter(3, 1.).unwrap();
        mixer.reset().unwrap();
        for value in [0.13, -0.27, 0.001, 0.97] {
            run(&mut mixer, 31, [value, -value, 0., 0.]);
            assert!(run(&mut mixer, 17, [0.; 4]).iter().all(|v| *v == 0.));
        }
        // Returning an active EQ to neutral must not retain inaudible residue
        // or restore a stale tail on its next activation.
        mixer.parameter(7, 12.).unwrap();
        run(&mut mixer, rate as usize / 10, [0.2, -0.2, 0., 0.]);
        mixer.parameter(7, 0.).unwrap();
        run(&mut mixer, rate as usize / 10, [0.; 4]);
        assert!(run(&mut mixer, 37, [0.; 4]).iter().all(|v| *v == 0.));
        mixer.parameter(7, -12.).unwrap();
        assert!(run(&mut mixer, 41, [0.; 4]).iter().all(|v| *v == 0.));
    }
}

#[test]
fn level_changes_start_at_event_and_settle_in_twenty_ms_without_jump() {
    for rate in [8000, 44100, 48000, 96000, 192000] {
        let mut mixer = Mixer::new(rate).unwrap();
        mixer.parameter(5, 0.).unwrap();
        let n = (f64::from(rate) * SLEW_SECONDS).round() as usize;
        let output = run(&mut mixer, n + 2, [1., 0., 0., 0.]);
        assert_eq!(output[0], 0.5);
        assert_eq!(output[n * 4], 0.);
        let largest_step = output
            .as_chunks::<4>()
            .0
            .iter()
            .map(|f| f[0])
            .collect::<Vec<_>>()
            .windows(2)
            .map(|p| (p[1] - p[0]).abs())
            .fold(0_f32, f32::max);
        assert!(
            largest_step <= 0.5 / n as f32 + 1e-6,
            "{rate}: {largest_step}"
        );
    }
}

#[test]
fn invalid_parameter_does_not_change_targets_or_state() {
    let mut mixer = Mixer::new(48000).unwrap();
    for (index, value) in [
        (COUNT as u32, 1.),
        (3, 0.5),
        (7, -16.),
        (10, 1.01),
        (15, f64::NAN),
    ] {
        assert_eq!(mixer.parameter(index, value), Err(Error::InvalidParameter));
    }
    assert_eq!(
        run(&mut mixer, 4, [0.25; 4]),
        [0.25, 0.25, 0., 0.].repeat(4)
    );
}

fn tone(rate: u32, hz: f64, parameter: u32, value: f64) -> f64 {
    let mut mixer = Mixer::new(rate).unwrap();
    mixer.parameter(0, 0.).unwrap();
    mixer.parameter(parameter, value).unwrap();
    mixer.reset().unwrap();
    let mut input = [0.; 2048];
    let mut output = [0.; 1024];
    let mut energy = 0.;
    let mut count = 0;
    for block in 0..128 {
        for (i, frame) in input.as_chunks_mut::<8>().0.iter_mut().enumerate() {
            frame[0] = (0.1
                * (std::f64::consts::TAU * hz * (block * 256 + i) as f64 / f64::from(rate)).sin())
                as f32;
        }
        mixer.process(&input, &mut output).unwrap();
        if block >= 64 {
            for frame in output.as_chunks::<4>().0 {
                assert!(frame.iter().all(|v| v.is_finite()));
                energy += f64::from(frame[0]).powi(2);
                count += 1;
            }
        }
    }
    (energy / count as f64).sqrt()
}

#[test]
fn three_band_eq_and_filter_change_real_pcm_at_supported_rates() {
    for rate in [8000, 44100, 48000, 96000, 192000] {
        let baseline = tone(rate, 1000., 8, 0.);
        let mid = tone(rate, 1000., 8, -12.);
        assert!(
            (20. * (mid / baseline).log10() + 12.).abs() < 0.1,
            "{rate} mid"
        );
        let bass = tone(rate, 60., 7, -12.) / tone(rate, 60., 7, 0.);
        assert!(bass < 0.3, "{rate} bass {bass}");
        let high_hz = (f64::from(rate) * 0.45).min(14000.);
        let high = tone(rate, high_hz, 9, -12.) / tone(rate, high_hz, 9, 0.);
        assert!(high < 0.6, "{rate} high {high}");
        let lp = tone(rate, 1000., 10, -1.) / baseline;
        let hp = tone(rate, 60., 10, 1.) / tone(rate, 60., 10, 0.);
        assert!(lp < 0.01 && hp < 0.01, "{rate}: LP {lp}, HP {hp}");
    }
}

#[test]
fn filter_direction_change_starts_from_the_current_output() {
    let mut strip = Strip::new(48_000, crate::native::tests_effects()).unwrap();
    strip.configure([0., 0., 0., -1.]).unwrap();
    let mut previous = 0.;
    for _ in 0..400 {
        let mut left = [0.5; QUANTUM];
        let mut right = left;
        strip.process(&mut left, &mut right).unwrap();
        previous = left[QUANTUM - 1];
    }
    assert!((previous - 0.5).abs() < 0.01, "warm low-pass: {previous}");

    strip.configure([0., 0., 0., 1.]).unwrap();
    let mut left = [0.5; QUANTUM];
    let mut right = left;
    strip.process(&mut left, &mut right).unwrap();
    assert!(
        (left[0] - previous).abs() < 0.02 && left == right,
        "the sweep must blend away from the current output: {previous} -> {}",
        left[0]
    );
}

#[test]
fn block_partition_and_interleaved_parameter_changes_are_identical() {
    fn render(partitions: &[usize]) -> Vec<f32> {
        let mut mixer = Mixer::new(48000).unwrap();
        let mut result = Vec::new();
        for (step, (index, value)) in [(7, -13.), (10, -0.7), (10, 0.8), (10, 0.), (3, 1.), (0, 1.)]
            .into_iter()
            .enumerate()
        {
            mixer.parameter(index, value).unwrap();
            let mut at = 0;
            let mut block = 0;
            while at < 1301 {
                let n = partitions[block % partitions.len()].min(1301 - at);
                let input: Vec<f32> = (at..at + n)
                    .flat_map(|i| {
                        let v = ((step * 1301 + i) as f32 * 0.073).sin() * 0.3;
                        [v, -v, -v, v, 0., 0., 0., 0.]
                    })
                    .collect();
                let mut output = vec![0.; n * 4];
                mixer.process(&input, &mut output).unwrap();
                assert!(output.iter().all(|v| v.is_finite() && v.abs() < 8.));
                result.extend(output);
                at += n;
                block += 1;
            }
        }
        result
    }
    assert_eq!(render(&[1301]), render(&[1, 17, 43, 256, 7]));
}

#[test]
fn stop_clears_history_without_losing_authored_settings() {
    let mut mixer = Mixer::new(48000).unwrap();
    mixer.parameter(3, 1.).unwrap();
    mixer.parameter(10, -0.9).unwrap();
    mixer.parameter(7, 15.).unwrap();
    mixer.reset().unwrap();
    run(&mut mixer, 41, [0.5; 4]);
    mixer.reset().unwrap();
    assert!(run(&mut mixer, 100, [0.; 4]).iter().all(|v| *v == 0.));
    assert_eq!(mixer.parameters[7].current, 15.);
    assert_eq!(mixer.parameters[10].current, -0.9);
}

#[test]
fn retirement_clears_real_eq_and_filter_history_without_aging_ramps_or_neighbours() {
    for rate in [8000, 44100, 48000, 96000, 192000] {
        for (mask, retired) in [(1, 0), (2, 0), (3, 0), (4, 1), (8, 1), (12, 1)] {
            let mut actual = Mixer::new(rate).unwrap();
            let mut reference = Mixer::new(rate).unwrap();
            for mixer in [&mut actual, &mut reference] {
                // Master isolates the retained strip; Cue isolates the retired
                // strip. Both really contain signal, not merely a reset flag.
                for (i, value) in [
                    (17, 0.), // explicit legacy crossfader isolation for this tail test
                    (0, if retired == 0 { 1. } else { 0. }),
                    (3 + retired, 1.),
                    (7, 12.),
                    (10, -0.7),
                    (11, -12.),
                    (14, -0.6),
                ] {
                    mixer.parameter(i, value).unwrap();
                }
                mixer.reset().unwrap();
                run(mixer, 41, [0.5, -0.25, 0.3, -0.6]);
                // Retirement must not settle these active controls or reset
                // the 32-frame coefficient cadence for the unrelated strip.
                mixer.parameter(7, -15.).unwrap();
                mixer.parameter(11, 15.).unwrap();
                mixer.parameter(15, 0.3).unwrap();
                run(mixer, 13, [0.5, -0.25, 0.3, -0.6]);
            }
            let parameters = actual.parameters;
            let until_update = actual.until_update;
            actual.retire_inputs(mask).unwrap();
            assert_eq!(actual.parameters, parameters);
            assert_eq!(actual.until_update, until_update);
            let input = if retired == 0 {
                [0., 0., 0.3, -0.6]
            } else {
                [0.5, -0.25, 0., 0.]
            };
            let output = run(&mut actual, 257, input);
            let expected = run(&mut reference, 257, input);
            assert!(
                expected
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|s| s[2].abs() > 1e-5),
                "{rate} / {mask}: fixture must have an actual tail"
            );
            for (a, b) in output
                .as_chunks::<4>()
                .0
                .iter()
                .zip(expected.as_chunks::<4>().0)
            {
                assert_eq!(
                    &a[..2],
                    &b[..2],
                    "{rate} / {mask}: neighbouring strip changed"
                );
                assert_eq!(&a[2..], &[0., 0.], "{rate} / {mask}: retired PCM escaped");
            }
            assert_eq!(actual.parameters, reference.parameters);
            assert_eq!(actual.until_update, reference.until_update);
        }
    }
}

#[test]
fn invalid_retirement_preserves_signal_and_valid_all_inputs_clears_both() {
    let mut actual = Mixer::new(48000).unwrap();
    let mut reference = Mixer::new(48000).unwrap();
    for mixer in [&mut actual, &mut reference] {
        for (i, value) in [
            (7, 15.),
            (11, 12.),
            (10, -0.5),
            (14, -0.8),
            (3, 1.),
            (4, 1.),
        ] {
            mixer.parameter(i, value).unwrap();
        }
        mixer.reset().unwrap();
        run(mixer, 83, [0.3; 4]);
    }
    for mask in [0, 256, 257, u32::MAX] {
        assert_eq!(actual.retire_inputs(mask), Err(Error::InvalidBlock));
    }
    assert_eq!(
        run(&mut actual, 7, [0.; 4]),
        run(&mut reference, 7, [0.; 4])
    );
    actual.retire_inputs(15).unwrap();
    assert!(run(&mut actual, 513, [0.; 4]).iter().all(|s| *s == 0.));
    assert!(
        run(&mut reference, 513, [0.; 4])
            .iter()
            .any(|s| s.abs() > 1e-5)
    );
}
