//! Ordinary SDK controls laid out as two mirrored channel strips. No host
//! special cases, invented meters or controls without a corresponding DSP slot.
use super::*;

pub(super) fn tile() -> Panel {
    let mut elements = vec![
        element(
            "strips",
            [4, 0, 432, 562],
            ElementKind::Drawing {
                primitives: vec![
                    Primitive::Rect {
                        bounds: [0., 0., 0.49, 1.],
                        ink: Ink::Raised,
                    },
                    Primitive::Rect {
                        bounds: [0.51, 0., 0.49, 1.],
                        ink: Ink::Raised,
                    },
                    Primitive::Line {
                        from: [0., 0.],
                        to: [0.49, 0.],
                        width: 2.,
                        ink: Ink::Accent,
                    },
                    Primitive::Line {
                        from: [0.51, 0.],
                        to: [1., 0.],
                        width: 2.,
                        ink: Ink::Accent,
                    },
                ],
            },
        ),
        caption("a", "CHANNEL A", [16, 8, 192, 22]),
        caption("b", "CHANNEL B", [240, 8, 192, 22]),
    ];
    for (suffix, outer, inner) in [("a", 12, 112), ("b", 340, 240)] {
        elements.push(element(
            &format!("meter-{suffix}"),
            [outer + 30, 350, 28, 202],
            ElementKind::LevelMeter {
                slot: if suffix == "a" { 0 } else { 1 },
                label: format!("Channel {} · post EQ / pre fader", suffix.to_uppercase()),
            },
        ));
        for (parameter, title, x, y) in [
            ("gain", "GAIN", outer, 34),
            ("filter", "FILTER", outer, 142),
            ("high", "HI · dB", inner, 34),
            ("mid", "MID · dB", inner, 142),
            ("low", "LOW · dB", inner, 250),
        ] {
            let id = format!("{parameter}-{suffix}");
            elements.push(caption(&format!("{id}-label"), title, [x, y, 88, 20]));
            elements.push(control(&id, [x, y + 20, 88, 80], ParameterStyle::Knob));
        }
        elements.extend([
            element(
                &format!("cue-{suffix}"),
                [outer, 280, 88, 28],
                ElementKind::ToggleButton {
                    parameter: format!("cue-{suffix}"),
                    icon: Some("headphones".into()),
                },
            ),
            caption(
                &format!("fader-{suffix}-label"),
                "LEVEL",
                [inner, 350, 88, 20],
            ),
            control(
                &format!("fader-{suffix}"),
                [inner, 378, 88, 174],
                ParameterStyle::VerticalSlider,
            ),
        ]);
    }
    for (id, title, x) in [
        ("master-level", "MASTER", 112),
        ("cue-level", "HEADPHONES", 240),
    ] {
        elements.push(caption(&format!("{id}-label"), title, [x, 576, 96, 20]));
        elements.push(control(id, [x, 596, 88, 80], ParameterStyle::Knob));
    }
    for (slot, name, x) in [(2, "Master L", 36), (3, "Master R", 65)] {
        elements.push(element(
            &format!("meter-master-{slot}"),
            [x, 576, 24, 100],
            ElementKind::LevelMeter {
                slot,
                label: name.into(),
            },
        ));
    }
    Panel::new("Mixer", [440, 688], elements)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn mixer_strips_expose_active_controls_without_legacy_crossfader() {
        let mixer = mixer();
        mixer.validate().unwrap();
        let tile = mixer.presentations.tile.unwrap();
        let mut controls = BTreeMap::new();
        let mut buttons = BTreeMap::new();
        for element in &tile.elements {
            match &element.content {
                ElementKind::Parameter { parameter, style } => {
                    assert!(controls.insert(parameter.as_str(), *style).is_none());
                }
                ElementKind::ToggleButton { parameter, icon } => {
                    assert!(
                        buttons
                            .insert(parameter.as_str(), icon.as_deref())
                            .is_none()
                    );
                }
                _ => (),
            }
        }
        // Headphone cues are latching buttons with the host's pack icon.
        assert_eq!(
            buttons,
            BTreeMap::from([("cue-a", Some("headphones")), ("cue-b", Some("headphones"))])
        );
        assert_eq!(controls.len() + buttons.len(), mixer.parameters.len() - 2);
        assert!(!controls.contains_key("crossfade"));
        assert!(!controls.contains_key("crossfade-bypass"));
        assert_eq!(
            controls
                .values()
                .filter(|s| **s == ParameterStyle::Knob)
                .count(),
            12
        );
        for id in ["fader-a", "fader-b"] {
            assert_eq!(controls[id], ParameterStyle::VerticalSlider);
        }
        for parameter in &mixer.parameters {
            if parameter.id.starts_with("crossfade") {
                continue;
            }
            let id = parameter.id.as_str();
            assert!(controls.contains_key(id) || buttons.contains_key(id));
        }
    }
}
