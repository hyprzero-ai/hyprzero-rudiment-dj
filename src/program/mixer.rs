use super::node::Node;
use crate::parameters::PARAMETERS;
use hyprzero_rudiment_sdk::prelude::*;

/// The mixer's wordmark, drawn in its own colour.
const LOGO: &str = include_str!("../../assets/mixer.svg");
/// The wordmark's place in the header; the drawing is three times as wide as high.
const LOGO_SIZE: [f64; 2] = [66., 22.];
/// Room between channel strips; a divider runs down its middle.
const STRIP_GAP: f64 = 6.;
/// Room between the knobs and the faders; a divider runs across its middle.
const BLOCK_GAP: f64 = 12.;
/// Per channel: gain, filter, high, mid, low, fader, headphones, send 1, send 2.
const CHANNELS: [[usize; 9]; 4] = [
    [1, 10, 9, 8, 7, 5, 3, 33, 34],
    [2, 14, 13, 12, 11, 6, 4, 35, 36],
    [18, 24, 23, 22, 21, 20, 19, 37, 38],
    [25, 31, 30, 29, 28, 27, 26, 39, 40],
];

pub(super) fn draw(ui: &mut Ui, view: &View, n: &Node) {
    let compact = view.surface == Surface::Node;
    let short = view.size[1] < 400.;
    let width = (view.size[0] - 8.).clamp(32., 800.);
    let expanded = n.value("four-decks", 0.) >= 0.5;
    if !compact {
        ui.row(|ui| {
            // The column takes the spare width, so the deck choice sits at the end.
            ui.column(|ui| {
                ui.canvas("logo", LOGO_SIZE, |canvas| {
                    canvas.svg(LOGO, [0., 0.], LOGO_SIZE);
                })
                .describe("Mixer");
            })
            .grow();
            ui.segmented("decks", &["2", "4"], usize::from(expanded))
                .label("Decks")
                .compact()
                .separated();
        })
        .gap(5.)
        .padding(2.)
        .centered();
    }
    if compact {
        node_levels(ui, n, width, expanded);
        return;
    }
    let count = if expanded { 4 } else { 2 };
    let fader_height = (view.size[1] - if short { 235. } else { 270. }).clamp(42., 128.);
    // Half a strip holds "Send 1" from about 84 points; narrower strips say "S1".
    let strip_width = (view.size[0] - STRIP_GAP * (count - 1) as f64) / count as f64;
    let terse = short || strip_width < 84.;
    // Knobs above, headphones and faders below: the dividers between the
    // channels and between the two blocks meet in one grid.
    ui.column(|ui| {
        ui.row(|ui| {
            for channel in 0..count {
                controls(ui, n, channel, terse);
            }
        })
        .gap(STRIP_GAP)
        .even()
        .divided();
        ui.row(|ui| {
            for channel in 0..count {
                strip_level(ui, n, channel, fader_height);
            }
        })
        .gap(STRIP_GAP)
        .even()
        .divided();
    })
    .gap(BLOCK_GAP)
    .divided();
    if view.surface == Surface::Inspector {
        ui.row(|ui| {
            ui.label("Headphones");
            ui.slider("cue-level", n.value("cue-level", 1.))
                .label("Headphones");
        });
        ui.row(|ui| {
            ui.label("Dry Master");
            ui.slider("master-level", n.value("master-level", 1.))
                .label("Dry Master");
        });
        let scratch = n.value("crossfade-bypass", 1.) < 0.5;
        ui.row(|ui| {
            ui.toggle_button("crossfader-on", "Scratch crossfader A/B", scratch)
                .compact();
            if scratch {
                ui.slider("crossfade", n.value("crossfade", 0.5))
                    .label("A ↔ B")
                    .range(0., 1.)
                    .grow();
            }
        });
    }
}

fn node_levels(ui: &mut Ui, n: &Node, width: f64, expanded: bool) {
    ui.canvas("levels", [width, 38.], |canvas| {
        let meters = n.runtime["meters"].as_array().unwrap_or_default();
        let channels: &[(&str, usize)] = if expanded
            || meters.get(4..6).is_some_and(|levels| {
                levels
                    .iter()
                    .any(|m| m["level"].as_f64().unwrap_or(0.) > 0.001)
            }) {
            &[("A", 0), ("B", 1), ("C", 4), ("D", 5), ("L", 2), ("R", 3)]
        } else {
            &[("A", 0), ("B", 1), ("L", 2), ("R", 3)]
        };
        for (i, &(name, channel)) in channels.iter().enumerate() {
            let x = width * i as f64 / channels.len() as f64;
            let span = (width / channels.len() as f64 - 6.).max(1.);
            let value = meters.get(channel);
            let db = |field: &str| {
                value
                    .and_then(|m| m[field].as_f64())
                    .unwrap_or(0.)
                    .max(0.001)
                    .log10()
                    * 20.
            };
            canvas
                .text(name, [x, 0.])
                .size(12.)
                .fill(rgb(195, 210, 211));
            canvas.rect([x, 19.], [span, 8.]).fill(rgb(34, 46, 49));
            canvas
                .rect(
                    [x, 19.],
                    [span * ((db("level") + 60.) / 60.).clamp(0., 1.), 8.],
                )
                .fill(
                    if value.is_some_and(|v| v["clipped"].as_bool() == Some(true)) {
                        rgb(247, 104, 68)
                    } else {
                        rgb(104, 212, 157)
                    },
                );
            let peak = x + span * ((db("peak") + 60.) / 60.).clamp(0., 1.);
            canvas
                .line([peak, 18.], [peak, 28.])
                .stroke(rgb(246, 212, 131), 1.);
        }
    })
    .describe("Channel levels after EQ and before faders, then master left and right");
}

fn controls(ui: &mut Ui, n: &Node, channel: usize, terse: bool) {
    let [gain, filter, high, mid, low, _, _, send1, send2] = CHANNELS[channel];
    let name = ["A", "B", "C", "D"][channel];
    let tint = super::deck::DECK_COLORS[channel];
    // One size at any height: small knobs are hard to hit, and the mixer is
    // as wide as its strips, so the layout makes room for them.
    let knob_size = [40., 36.];
    ui.column(|ui| {
        // The channel's letter heads it, in its deck's colour.
        ui.column(|ui| {
            ui.label(name).text_style(TextStyle::Secondary).color(tint);
        })
        .centered();
        ui.row(|ui| {
            ui.column(|ui| {
                knob(ui, n, gain, "Gain", knob_size);
                knob(ui, n, filter, "Filter", knob_size);
            })
            .gap(2.)
            .centered();
            ui.column(|ui| {
                knob(ui, n, high, "High", knob_size);
                knob(ui, n, mid, "Mid", knob_size);
                knob(ui, n, low, "Low", knob_size);
            })
            .gap(2.)
            .centered();
        })
        .gap(2.)
        .even();
        ui.row(|ui| {
            knob(ui, n, send1, if terse { "S1" } else { "Send 1" }, knob_size);
            knob(ui, n, send2, if terse { "S2" } else { "Send 2" }, knob_size);
        })
        .gap(2.)
        .even();
    })
    .gap(3.);
}

fn strip_level(ui: &mut Ui, n: &Node, channel: usize, height: f64) {
    let [.., fader, cue, _, _] = CHANNELS[channel];
    let p = &PARAMETERS[fader];
    let meter_index = [0, 1, 4, 5][channel];
    let meter = &n.runtime["meters"][meter_index];
    // Headphones on the left, under the knobs of that side, beside the
    // top of the fader on the right.
    ui.row(|ui| {
        ui.column(|ui| {
            ui.toggle_button(
                PARAMETERS[cue].id,
                PARAMETERS[cue].name,
                n.value(PARAMETERS[cue].id, 0.) >= 0.5,
            )
            .icon("headphones")
            .compact()
            .accent_selection();
        })
        .centered();
        ui.column(|ui| {
            ui.slider(p.id, n.value(p.id, 1.))
                .label(p.name)
                .range(0., 1.)
                .step(0.001)
                .vertical(true)
                .value_label(false)
                .meter(
                    meter["level"].as_f64().unwrap_or(0.),
                    meter["peak"].as_f64().unwrap_or(0.),
                    meter["clipped"].as_bool().unwrap_or(false),
                )
                .meter_source(meter_index)
                .size(38., height);
        })
        .centered();
    })
    .gap(2.)
    .even();
}

fn knob(ui: &mut Ui, n: &Node, index: usize, label: &str, [width, height]: [f64; 2]) {
    let p = &PARAMETERS[index];
    ui.column(|ui| {
        ui.label(label)
            .text_style(TextStyle::Tertiary)
            .muted()
            .centered();
        ui.knob(p.id, n.value(p.id, p.range[2]))
            .label(p.name)
            .unit(p.unit)
            .describe(p.group)
            .range(p.range[0], p.range[1])
            .set("default", p.range[2])
            .value_label(false)
            .size(width, height);
    })
    .gap(0.)
    .centered();
}

pub(super) fn input(view: &View, n: &mut Node, element: &str, input: &Input) -> Result<bool> {
    if let ("decks", Input::Select(index @ (0 | 1))) = (element, input) {
        let base = &n.target["base"];
        n.project.call(
            "templateCommand",
            Json::object().with("epoch", base["epoch"].clone()).with(
                "request",
                Json::object()
                    .with("action", "configure")
                    .with("expected", base.clone())
                    .with("template", "dj")
                    .with("node", n.id)
                    .with("expanded", *index == 1),
            ),
        )?;
        n.reload()?;
        return Ok(true);
    }
    if let ("crossfader-on", Input::Toggle(on)) = (element, input) {
        return n.parameter(view.surface, "crossfade-bypass", 17, &Input::Toggle(!on));
    }
    let Some(i) = PARAMETERS.iter().position(|p| p.id == element) else {
        return Ok(false);
    };
    n.parameter(view.surface, element, i, input)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn program_and_processor_keep_the_manifest_parameter_order_and_ranges() {
        let manifest = Json::parse(include_str!("../../rudiment.template.json")).unwrap();
        let modules = manifest["modules"].as_array().unwrap();
        assert_eq!(modules.len(), 3);
        for (module, face) in modules
            .iter()
            .zip(manifest["program"]["nodes"].as_array().unwrap())
        {
            assert_eq!(module["id"], face["module"]);
            assert!(module.get("presentations").is_none());
        }
        let params = modules[1]["parameters"].as_array().unwrap();
        assert_eq!(PARAMETERS.len(), params.len());
        for (p, param) in PARAMETERS.iter().zip(params) {
            assert_eq!(Some(p.id), param["id"].as_str());
            assert_eq!(Some(p.group), param["group"].as_str());
            assert_eq!(p.toggle, param["kind"]["kind"].as_str() == Some("toggle"));
            for (key, value) in ["minimum", "maximum", "default"].into_iter().zip(p.range) {
                assert_eq!(Some(value), param[key].as_f64());
            }
        }
    }
}
