use super::node::Node;
use hyprzero_rudiment_sdk::prelude::*;

const EFFECTS: &[&str] = &["Off", "Delay", "Reverb"];

/// A knob of a send: its parameter (with the send's number appended), the
/// name over it and how its value reads under it.
struct Knob {
    id: &'static str,
    name: &'static str,
    range: [f64; 3],
    reading: fn(f64) -> String,
}

/// The delay's beat fractions, shortest first, as the processor reads them.
const BEATS: [&str; 15] = [
    "1/16T", "1/16", "1/16D", "1/8T", "1/8", "1/8D", "1/4T", "1/4", "1/4D", "1/2T", "1/2", "1/2D",
    "1/1T", "1/1", "1/1D",
];

const DELAY: [Knob; 3] = [
    Knob {
        id: "delay-beats",
        name: "Time",
        range: [0., 14., 7.],
        reading: |index| BEATS[(index.round() as usize).min(BEATS.len() - 1)].to_owned(),
    },
    Knob {
        id: "delay-feedback",
        name: "Feedback",
        range: [0., 95., 35.],
        reading: |percent| format!("{percent:.0}%"),
    },
    Knob {
        id: "delay-filter",
        name: "Filter",
        range: [1000., 20000., 8000.],
        reading: |hz| format!("{:.1} kHz", hz / 1000.),
    },
];
const REVERB: [Knob; 3] = [
    Knob {
        id: "reverb-size",
        name: "Size",
        range: [10., 200., 80.],
        reading: |ms| format!("{ms:.0} ms"),
    },
    Knob {
        id: "reverb-decay",
        name: "Decay",
        range: [0.1, 30., 3.],
        reading: |seconds| format!("{seconds:.1} s"),
    },
    Knob {
        id: "reverb-damping",
        name: "Damping",
        range: [1., 10., 2.5],
        reading: |times| format!("{times:.1}×"),
    },
];
const RETURN: Knob = Knob {
    id: "return",
    name: "Return",
    range: [0., 1., 1.],
    reading: |gain| format!("{:.0}%", gain * 100.),
};

/// The rack's parameters in manifest order: the effect choices, the master,
/// then each send's delay, reverb and return.
fn parameter_index(id: &str) -> Option<usize> {
    let fixed = ["effect-1", "effect-2", "master-level"];
    if let Some(index) = fixed.iter().position(|f| *f == id) {
        return Some(index);
    }
    let (name, slot) = id.rsplit_once('-')?;
    let slot = match slot {
        "1" => 0,
        "2" => 1,
        _ => return None,
    };
    let order = DELAY.iter().chain(&REVERB).chain([&RETURN]);
    let which = order.map(|k| k.id).position(|k| k == name)?;
    Some(3 + slot * 7 + which)
}

fn decibels(gain: f64) -> String {
    if gain <= 0.000_001 {
        "−∞ dB".into()
    } else {
        format!("{:+.1} dB", 20. * gain.log10()).replace("+0.0", "0.0")
    }
}

/// One knob as the band shows it.
struct Dial<'a> {
    id: &'a str,
    name: &'a str,
    value: f64,
    range: [f64; 3],
    reading: String,
}

/// A knob with its name over it and its value under it, as the mixer's.
fn knob(ui: &mut Ui, dial: &Dial, off: bool) {
    ui.column(|ui| {
        ui.label(dial.name)
            .text_style(TextStyle::Tertiary)
            .muted()
            .centered();
        ui.knob(dial.id, dial.value)
            .label(dial.name)
            .range(dial.range[0], dial.range[1])
            .set("default", dial.range[2])
            .value_label(false)
            .disabled(off)
            .size(34., 31.);
        let label = ui
            .label(&dial.reading)
            .text_style(TextStyle::Tertiary)
            .centered();
        if off {
            label.muted();
        }
    })
    .gap(0.)
    .centered();
}

/// One send: its name and effect over each other, then the chosen effect's
/// knobs and the return spread over the rest.
fn send(ui: &mut Ui, node: &Node, slot: usize) {
    let id = format!("effect-{slot}");
    let choice = node.value(&id, slot as f64) as usize;
    let off = choice == 0;
    ui.row(|ui| {
        ui.column(|ui| {
            ui.label(&format!("Send {slot}"))
                .text_style(TextStyle::Tertiary)
                .muted();
            ui.select(&id, EFFECTS, choice)
                .label(&format!("Send {slot} effect"))
                .size(128., 28.);
        })
        .gap(4.);
        ui.row(|ui| {
            // With no effect the reverb's knobs stay, dimmed, so nothing moves.
            let knobs = if choice == 1 { &DELAY } else { &REVERB };
            for k in knobs.iter().chain([&RETURN]) {
                let id = format!("{}-{slot}", k.id);
                let value = node.value(&id, k.range[2]);
                let dial = Dial {
                    id: &id,
                    name: k.name,
                    value,
                    range: k.range,
                    reading: (k.reading)(value),
                };
                knob(ui, &dial, off);
            }
        })
        .gap(18.);
    })
    .gap(24.)
    .centered();
}

pub(super) fn draw(ui: &mut Ui, view: &View, node: &Node) {
    if view.surface == Surface::Node {
        ui.row(|ui| {
            for slot in 1..=2 {
                let choice = node.value(&format!("effect-{slot}"), slot as f64) as usize;
                ui.label(&format!("{slot} {}", EFFECTS.get(choice).unwrap_or(&"Off")));
            }
        });
        return;
    }
    // The band is as high as what it shows (`"height": "content"` in the
    // manifest), so it never needs a lower form.
    let master = |ui: &mut Ui| {
        let level = node.value("master-level", 1.);
        let dial = Dial {
            id: "master-level",
            name: "Master",
            value: level,
            range: [0., 1., 1.],
            reading: decibels(level),
        };
        knob(ui, &dial, false);
    };
    if view.size[0] >= 760. {
        // The two sends side by side with the mixer's line between them,
        // the master at the far end.
        ui.row(|ui| {
            ui.row(|ui| {
                send(ui, node, 1);
                send(ui, node, 2);
            })
            .gap(28.)
            .centered()
            .divided();
            ui.spacer();
            master(ui);
        })
        .gap(12.)
        .padding(4.)
        .centered();
    } else {
        ui.column(|ui| {
            send(ui, node, 1);
            send(ui, node, 2);
            ui.row(master);
        })
        .gap(12.)
        .divided();
    }
}

pub(super) fn input(view: &View, node: &mut Node, element: &str, input: &Input) -> Result<bool> {
    let Some(index) = parameter_index(element) else {
        return Ok(false);
    };
    match input {
        Input::Select(choice) if index < 2 && *choice < EFFECTS.len() => {
            node.parameter(view.surface, element, index, &Input::Commit(*choice as f64))
        }
        // The delay's time snaps from one beat fraction to the next.
        Input::Change(value) if element.starts_with("delay-beats") => {
            node.parameter(view.surface, element, index, &Input::Change(value.round()))
        }
        Input::Commit(value) if element.starts_with("delay-beats") => {
            node.parameter(view.surface, element, index, &Input::Commit(value.round()))
        }
        _ => node.parameter(view.surface, element, index, input),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_knob_reaches_its_parameter_in_manifest_order() {
        let manifest = Json::parse(include_str!("../../rudiment.template.json")).unwrap();
        let fx = &manifest["modules"].as_array().unwrap()[2];
        assert_eq!(fx["id"].as_str(), Some("hyprzero.dj.fx"));
        let parameters = fx["parameters"].as_array().unwrap();
        // The effect choices and the master, then seven for each send.
        assert_eq!(parameters.len(), 3 + 2 * 7);
        for (index, parameter) in parameters.iter().enumerate() {
            let id = parameter["id"].as_str().unwrap();
            assert_eq!(parameter_index(id), Some(index), "{id}");
        }
        for k in DELAY.iter().chain(&REVERB).chain([&RETURN]) {
            for slot in 1..=2 {
                let id = format!("{}-{slot}", k.id);
                let p = &parameters[parameter_index(&id).unwrap()];
                assert_eq!(p["minimum"].as_f64(), Some(k.range[0]), "{id}");
                assert_eq!(p["maximum"].as_f64(), Some(k.range[1]), "{id}");
                assert_eq!(p["default"].as_f64(), Some(k.range[2]), "{id}");
            }
        }
        assert_eq!(decibels(1.), "0.0 dB");
        assert_eq!(decibels(0.5), "-6.0 dB");
        assert_eq!(decibels(0.), "−∞ dB");
    }
}
