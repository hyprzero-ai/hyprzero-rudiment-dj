//! Data-only package/module/presentation declarations using the public SDK.
//! This describes the current ABI 6 implementation, not features it lacks.
//! Reading the manifest cannot load DSP, open files, request Play or own audio.
use ferment_module_api::Skill;
use ferment_rudiment_api::*;
use std::collections::BTreeMap;
mod mixer_view;

/// The Deck and Mixer require the installed stereo stretch and FX services.
pub const MINIMUM_SDK: ApiVersion = ApiVersion {
    major: 1,
    minor: 17,
};

pub fn manifest(target: &str, artifact: Artifact, skills: Vec<Skill>) -> Manifest {
    Manifest {
        format: FORMAT,
        package: PackageId {
            publisher: "org.ferment".into(),
            name: "ferment-rudiment-dj".into(),
        },
        version: env!("CARGO_PKG_VERSION").into(),
        name: "Ferment DJ".into(),
        sdk: MINIMUM_SDK,
        dsp_abi: ferment_dsp_api::ABI,
        artifacts: BTreeMap::from([(target.into(), artifact)]),
        modules: vec![deck(), mixer()],
        dependencies: vec![],
        agents: vec![],
        skills,
        visuals: vec![],
    }
}
fn parameter(
    id: &str,
    name: &str,
    group: &str,
    unit: &str,
    [min, max, default]: [f64; 3],
    kind: ParameterKind,
) -> Parameter {
    Parameter {
        id: id.into(),
        name: name.into(),
        group: group.into(),
        unit: unit.into(),
        minimum: min,
        maximum: max,
        default,
        kind,
        // DJ parameters stay manual-only; sample automation would need SDK 1.13.
        automation: None,
    }
}
fn port(id: &str, name: &str, direction: Direction, first_channel: u32) -> AudioPort {
    AudioPort {
        id: id.into(),
        name: name.into(),
        direction,
        first_channel,
        channels: 2,
    }
}
fn element(id: &str, bounds: [u16; 4], content: ElementKind) -> Element {
    Element {
        id: id.into(),
        bounds,
        content,
    }
}
fn control(id: &str, bounds: [u16; 4], style: ParameterStyle) -> Element {
    element(
        id,
        bounds,
        ElementKind::Parameter {
            parameter: id.into(),
            style,
        },
    )
}
fn caption(id: &str, text: &str, bounds: [u16; 4]) -> Element {
    element(id, bounds, ElementKind::Label { text: text.into() })
}

pub fn deck() -> ModuleType {
    let tile = Panel::new(
        "Deck",
        [640, 352],
        vec![
            element(
                "track",
                [12, 8, 616, 44],
                ElementKind::Source {
                    slot: "track".into(),
                },
            ),
            element(
                "detail",
                [12, 60, 554, 144],
                ElementKind::Waveform {
                    slot: "track".into(),
                    window_seconds: Some([0., 8.]),
                },
            ),
            element(
                "overview",
                [12, 212, 554, 52],
                ElementKind::Waveform {
                    slot: "track".into(),
                    window_seconds: None,
                },
            ),
            caption("speed-label", "Tempo", [574, 60, 54, 20]),
            control("speed", [578, 84, 46, 180], ParameterStyle::VerticalSlider),
            element("playback", [12, 274, 616, 30], ElementKind::Playback),
            caption("pitch-label", "Pitch", [12, 314, 64, 30]),
            control("pitch", [80, 314, 164, 30], ParameterStyle::Number),
            control("key-lock", [260, 314, 196, 30], ParameterStyle::Toggle),
            element(
                "speed-value",
                [472, 314, 156, 30],
                ElementKind::Parameter {
                    parameter: "speed".into(),
                    style: ParameterStyle::Number,
                },
            ),
        ],
    );
    let node = Panel::new(
        "Deck overview",
        [320, 120],
        vec![
            element(
                "waveform",
                [0, 0, 320, 70],
                ElementKind::Waveform {
                    slot: "track".into(),
                    window_seconds: None,
                },
            ),
            control("speed", [0, 80, 150, 20], ParameterStyle::Number),
            control("pitch", [160, 80, 160, 20], ParameterStyle::Number),
        ],
    );
    ModuleType {
        id: "ferment.dj.deck".into(),
        name: "DJ Deck".into(),
        state_version: 1,
        inputs: 0,
        outputs: 2,
        ports: vec![port("audio", "Audio", Direction::Output, 0)],
        note_input: None,
        sources: vec![SourceSlot {
            id: "track".into(),
            name: "Track".into(),
            policy: SourcePolicy::Adaptive,
        }],
        parameters: vec![
            parameter(
                "speed",
                "Tempo ratio",
                "Playback",
                "ratio",
                [0.5, 2., 1.],
                ParameterKind::Continuous,
            ),
            parameter(
                "pitch",
                "Pitch",
                "Playback",
                "st",
                [-12., 12., 0.],
                ParameterKind::Continuous,
            ),
            parameter(
                "key-lock",
                "Key Lock",
                "Playback",
                "",
                [0., 1., 1.],
                ParameterKind::Toggle,
            ),
        ],
        transport: true,
        streaming: true,
        tempo: Some(TempoControl {
            source: "track".into(),
            ratio_parameter: "speed".into(),
        }),
        presentations: Presentations {
            tile: Some(tile),
            node: Some(node),
            inspector: None,
        },
    }
}
pub fn mixer() -> ModuleType {
    let tile = mixer_view::tile();
    let node = Panel::new(
        "Mixer levels",
        [320, 120],
        vec![
            control("gain-a", [0, 0, 320, 24], ParameterStyle::Number),
            control("gain-b", [0, 30, 320, 24], ParameterStyle::Number),
            control("master-level", [0, 70, 320, 24], ParameterStyle::Number),
        ],
    );
    ModuleType {
        id: "ferment.dj.mixer".into(),
        name: "DJ Mixer".into(),
        state_version: 2,
        inputs: 4,
        outputs: 4,
        ports: vec![
            port("a", "Channel A", Direction::Input, 0),
            port("b", "Channel B", Direction::Input, 2),
            port("master", "Master", Direction::Output, 0),
            port("cue", "Headphones", Direction::Output, 2),
        ],
        note_input: None,
        sources: vec![],
        parameters: crate::audio::mixer::PARAMETERS
            .iter()
            .map(|p| {
                parameter(
                    p.id,
                    p.name,
                    p.group,
                    p.unit,
                    p.range,
                    if p.toggle {
                        ParameterKind::Toggle
                    } else {
                        ParameterKind::Continuous
                    },
                )
            })
            .collect(),
        transport: false,
        streaming: false,
        tempo: None,
        presentations: Presentations {
            tile: Some(tile.clone()),
            node: Some(node),
            inspector: Some(tile),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn declarations_round_trip_and_match_current_native_slot_counts() {
        let skills = ferment_skill_files::load_collection(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("skills"),
        )
        .unwrap();
        let manifest = manifest(
            "aarch64-apple-darwin",
            Artifact {
                file: "dj.dylib".into(),
                bytes: 1,
                blake3: "a".repeat(64),
            },
            skills,
        );
        manifest.validate().unwrap();
        let mut template: Manifest =
            serde_json::from_str(include_str!("../rudiment.template.json")).unwrap();
        assert!(template.artifacts.is_empty() && template.skills.is_empty());
        template.artifacts = manifest.artifacts.clone();
        template.skills = manifest.skills.clone();
        assert_eq!(
            template, manifest,
            "the standalone package must declare the same modules"
        );
        assert_eq!(
            serde_json::from_slice::<Manifest>(&serde_json::to_vec(&manifest).unwrap()).unwrap(),
            manifest
        );
        let deck = &manifest.modules[0];
        assert!(SDK.satisfies(manifest.sdk));
        assert_eq!(deck.sources[0].policy, SourcePolicy::Adaptive);
        let mut streaming_deck = deck.clone();
        streaming_deck.sources[0].policy = SourcePolicy::Streaming;
        assert!(deck.same_state_contract(&streaming_deck));
        assert_eq!(
            deck.tempo,
            Some(TempoControl {
                source: "track".into(),
                ratio_parameter: "speed".into(),
            })
        );
        let native = deck.native_descriptor().unwrap();
        assert_eq!(
            (
                native.inputs,
                native.outputs,
                native.sources,
                native.parameters
            ),
            (0, 2, 1, 3)
        );
        assert_eq!(
            deck.parameters
                .iter()
                .map(|p| p.default)
                .collect::<Vec<_>>(),
            [1., 0., 1.]
        );
        let mixer = &manifest.modules[1];
        assert!(mixer.tempo.is_none());
        let native = mixer.native_descriptor().unwrap();
        assert_eq!(
            (
                native.inputs,
                native.outputs,
                native.sources,
                native.parameters
            ),
            (4, 4, 0, crate::audio::mixer::COUNT as u32)
        );
        assert_eq!(
            mixer
                .parameters
                .iter()
                .map(|p| p.default)
                .collect::<Vec<_>>(),
            crate::audio::mixer::PARAMETERS
                .each_ref()
                .map(|p| p.range[2])
        );
        assert!(mixer.presentations.inspector.is_some());
        assert!(deck.presentations.tile.is_some() && deck.presentations.node.is_some());
    }

    #[test]
    fn declared_source_tempo_matches_without_changing_pitch_or_transport_state() {
        let pin = Pin {
            package: PackageId {
                publisher: "org.ferment".into(),
                name: "ferment-rudiment-dj".into(),
            },
            version: env!("CARGO_PKG_VERSION").into(),
            manifest: "a".repeat(64),
        };
        let player = |bpm| {
            let mut state = Authored::new(pin.clone(), deck()).unwrap();
            let mut track = SourceBinding::new("sample".into());
            track.grid = Some(SourceGrid {
                anchor_seconds: 1.,
                bpm,
                meter: None,
                downbeat_phase: None,
            });
            state.sources.insert("track".into(), track);
            state
        };
        let mut target = player(120.);
        let reference = player(150.);
        target.parameters.insert("pitch".into(), 3.);
        let before = target.clone();
        target
            .edit(&target.match_tempo(&reference).unwrap())
            .unwrap();
        assert_eq!(target.tempo().unwrap().target_bpm, 150.);
        assert_eq!(target.parameters["speed"], 1.25);
        target.parameters.insert("speed".into(), 1.);
        assert_eq!(target, before);
    }
}
