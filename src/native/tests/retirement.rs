use super::*;

#[test]
fn input_retirement_preserves_native_clock_and_sample_offset_events() {
    let mut api = abi::Api::default();
    // SAFETY: exact initialized output table and negotiated layout.
    assert_eq!(
        unsafe { ferment_dsp_entry_v6(abi::ABI, size_of::<abi::Api>() as u32, &mut api) },
        abi::OK
    );
    let retire = api.retire_inputs.unwrap();
    let config = abi::Config {
        identity: abi::Identity {
            epoch: 1,
            instance: 2,
        },
        sample_rate: 48000,
        max_frames: 128,
    };
    let mut handle = std::ptr::null_mut();
    let inputs = [0.5, 0.5, 0.5, 0.5, 0., 0., 0., 0.].repeat(128);
    let mut outputs = [0.; 1024];
    let mut observation = abi::Observation::default();
    // SAFETY: unique live handle, borrowed aligned buffers, no concurrent call.
    unsafe {
        assert_eq!(
            ferment_dsp_create_with_host_v1(
                1,
                &config,
                std::ptr::null(),
                0,
                &mut handle,
                ferment_dsp_host::query_service
            ),
            abi::OK
        );
        assert_eq!(retire(std::ptr::null_mut(), 1), abi::INVALID);
        assert_eq!(retire(handle, 1), abi::OK);
        assert_eq!((*handle.cast::<Instance>()).next_frame, None);
        let mut block = abi::Block {
            context: abi::Context {
                identity: config.identity,
                device_frame: 4096,
                frames: 128,
                ..Default::default()
            },
            inputs: inputs.as_ptr(),
            input_samples: 1024,
            outputs: outputs.as_mut_ptr(),
            output_samples: 1024,
            events: std::ptr::null(),
            event_count: 0,
        };
        assert_eq!(process::render(handle, &block, &mut observation), abi::OK);
        for mask in [0, 256, 257, u32::MAX] {
            assert_eq!(retire(handle, mask), abi::INVALID);
        }
        assert_eq!(retire(handle, 15), abi::OK);
        assert_eq!((*handle.cast::<Instance>()).next_frame, Some(4224));
        // No repeated or skipped block permitted after history retirement.
        assert_eq!(
            process::render(handle, &block, &mut observation),
            abi::INVALID
        );
        block.context.device_frame = 4225;
        assert_eq!(
            process::render(handle, &block, &mut observation),
            abi::INVALID
        );
        let event = abi::Event {
            offset: 17,
            kind: abi::PARAMETER,
            index: 15,
            value: 0.,
            ..Default::default()
        };
        block.context.device_frame = 4224;
        block.events = &event;
        block.event_count = 1;
        assert_eq!(process::render(handle, &block, &mut observation), abi::OK);
        assert!(
            outputs[..18 * 8]
                .as_chunks::<8>()
                .0
                .iter()
                .all(|f| f[0] == 0.5)
        );
        assert_eq!(outputs[18 * 8], 0.5 * (1. - 1. / 960.));
        assert!(outputs[127 * 8] < outputs[18 * 8]);
        destroy(handle);

        let source = abi::Source {
            samples: inputs.as_ptr(),
            frames: 256,
            channels: 2,
            sample_rate: 48000,
            ..Default::default()
        };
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
        for mask in [0, 1, 15, u32::MAX] {
            assert_eq!(retire(handle, mask), abi::INVALID);
        }
        assert_eq!((*handle.cast::<Instance>()).next_frame, None);
        destroy(handle);
    }
}
