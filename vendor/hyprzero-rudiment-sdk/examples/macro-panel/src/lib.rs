//! Macro Panel: an empty panel that grows knobs for other nodes' parameters.
//!
//! Drag a parameter by its name from the Inspector onto the node, or onto
//! its window, and the panel grows a knob with that parameter's name, unit
//! and range. The other way works too: add an empty knob with "+" and drag
//! its name onto a field of the Inspector. Turning a knob holds the parameter
//! live: sound and picture follow at once, and letting go writes one step of
//! Undo. A and B remember two positions of every knob and the fader between
//! them moves all the knobs together. Presets recall a saved position.
//!
//! Around that core: "Random" gives the knobs on show random values from a
//! seed and "Again" repeats the same seed; "Play" walks through the presets,
//! gliding from one to the next; an XY pad moves two knobs under one
//! pointer; layouts are named selections of knobs to show. A MIDI controller
//! moves a knob with soft takeover, and a knob's value goes out as a DMX
//! slot over Art-Net. With the node selected, the Inspector sets all of that
//! up. Everything the panel knows is the node's saved state, so it comes
//! back with the project.
use hyprzero_rudiment_sdk::prelude::*;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// The side of a knob's canvas, in points.
const KNOB: f64 = 64.;
/// A drag this long, in points, covers a knob's whole range.
const TRAVEL: f64 = 160.;
/// The side of the XY pad, in points.
const PAD: f64 = 132.;
/// The width of a knob's column: its name is a button of this width.
const COLUMN: f64 = 96.;
/// The room between the knobs.
const GAP: f64 = 12.;
/// Heights the panel counts with: a knob with its name and value, the pad
/// with its caption, and one row of buttons.
const KNOB_ROW: f64 = 124.;
const PAD_ROW: f64 = 160.;
const BAR: f64 = 40.;
const MAX_KNOBS: usize = 16;
const MAX_PRESETS: usize = 16;
const MAX_LAYOUTS: usize = 8;
/// The tick that moves the player.
const PLAY: &str = "play";
/// The tick that looks whether a MIDI controller has come to rest.
const SETTLE: &str = "settle";
/// The tick that sends the DMX frame again: lights expect one every second
/// or two.
const KEEP_LIT: &str = "dmx";
/// A controller that is still for this long has finished its move.
const REST: Duration = Duration::from_millis(400);

/// A knob and the parameter of another node it moves.
#[derive(Clone, Debug, Default, PartialEq)]
struct Knob {
    /// The node whose parameter the knob moves; zero until it has one.
    node: u64,
    parameter: String,
    /// The name under the knob: the parameter's, until the person renames it.
    label: String,
    renamed: bool,
    unit: String,
    minimum: f64,
    maximum: f64,
    /// The MIDI controller that moves the knob, when one was assigned.
    controller: Option<u8>,
    /// The DMX slot, 1 to 512, the knob's value goes out to.
    slot: Option<u16>,
}
impl Knob {
    fn bound(&self) -> bool {
        self.node != 0 && self.maximum > self.minimum
    }
    /// Where `value` stands in the knob's range, from 0 to 1.
    fn share(&self, value: f64) -> f64 {
        ((value - self.minimum) / (self.maximum - self.minimum)).clamp(0., 1.)
    }
    fn at(&self, share: f64) -> f64 {
        self.minimum + (self.maximum - self.minimum) * share.clamp(0., 1.)
    }
}

/// What a node saves in the project.
#[derive(Clone, Debug, PartialEq)]
struct Panel {
    knobs: Vec<Knob>,
    /// Two remembered positions, one value for each knob.
    a: Option<Vec<f64>>,
    b: Option<Vec<f64>>,
    /// Where the fader between A and B stands, from 0 to 1.
    morph: f64,
    presets: Vec<(String, Vec<f64>)>,
    /// The preset recalled last, if the knobs were not moved since.
    recalled: Option<usize>,
    /// The knobs the XY pad moves: the one across, then the one up and down.
    pad: Option<[usize; 2]>,
    /// The seed of the last "Random", so "Again" gives the same values.
    seed: u64,
    /// Named selections of knobs to show, in the order to show them.
    layouts: Vec<(String, Vec<usize>)>,
    /// The layout on show: 0 is "All knobs", 1 the first named one.
    layout: usize,
    /// Seconds the player stays on a preset, and seconds it takes to get
    /// to the next.
    stay: f64,
    glide: f64,
    /// The name of the MIDI input whose controllers move the knobs.
    midi_in: String,
    /// The address DMX goes to over Art-Net.
    dmx_to: String,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            knobs: Vec::new(),
            a: None,
            b: None,
            morph: 0.,
            presets: Vec::new(),
            recalled: None,
            pad: None,
            seed: 0,
            layouts: Vec::new(),
            layout: 0,
            stay: 4.,
            glide: 1.,
            midi_in: String::new(),
            dmx_to: "127.0.0.1".into(),
        }
    }
}

fn numbers(value: &Json, count: usize) -> Option<Vec<f64>> {
    let values: Vec<f64> = value.as_array()?.iter().filter_map(Json::as_f64).collect();
    (values.len() == count).then_some(values)
}

/// Places of knobs, as saved: each below `count`, none twice.
fn places(value: &Json, count: usize) -> Vec<usize> {
    let mut places = Vec::new();
    for place in value.as_array().unwrap_or_default() {
        if let Some(place) = place.as_u64().map(|place| place as usize)
            && place < count
            && !places.contains(&place)
        {
            places.push(place);
        }
    }
    places
}

impl Panel {
    fn read(state: &Json) -> Self {
        let knobs: Vec<Knob> = state["knobs"]
            .as_array()
            .unwrap_or_default()
            .iter()
            .filter_map(|knob| {
                Some(Knob {
                    node: knob["node"].as_u64()?,
                    parameter: knob["parameter"].as_str()?.to_owned(),
                    label: knob["label"].as_str()?.to_owned(),
                    renamed: knob["renamed"].as_bool().unwrap_or(false),
                    unit: knob["unit"].as_str().unwrap_or_default().to_owned(),
                    minimum: knob["minimum"].as_f64()?,
                    maximum: knob["maximum"].as_f64()?,
                    controller: knob["controller"]
                        .as_u64()
                        .filter(|controller| *controller < 128)
                        .map(|controller| controller as u8),
                    slot: knob["slot"]
                        .as_u64()
                        .filter(|slot| (1..=512).contains(slot))
                        .map(|slot| slot as u16),
                })
            })
            .take(MAX_KNOBS)
            .collect();
        let count = knobs.len();
        let presets: Vec<_> = state["presets"]
            .as_array()
            .unwrap_or_default()
            .iter()
            .filter_map(|preset| {
                Some((
                    preset["name"].as_str()?.to_owned(),
                    numbers(&preset["values"], count)?,
                ))
            })
            .take(MAX_PRESETS)
            .collect();
        let layouts: Vec<_> = state["layouts"]
            .as_array()
            .unwrap_or_default()
            .iter()
            .filter_map(|layout| {
                Some((
                    layout["name"].as_str()?.to_owned(),
                    places(&layout["knobs"], count),
                ))
            })
            .take(MAX_LAYOUTS)
            .collect();
        let pad = places(&state["pad"], count);
        let fresh = Self::default();
        Self {
            a: numbers(&state["a"], count),
            b: numbers(&state["b"], count),
            morph: state["morph"].as_f64().unwrap_or(0.).clamp(0., 1.),
            recalled: state["recalled"]
                .as_u64()
                .map(|index| index as usize)
                .filter(|index| *index < presets.len()),
            pad: (pad.len() == 2).then(|| [pad[0], pad[1]]),
            seed: state["seed"].as_u64().unwrap_or(0),
            layout: state["layout"]
                .as_u64()
                .map(|layout| layout as usize)
                .filter(|layout| *layout <= layouts.len())
                .unwrap_or(0),
            stay: state["stay"].as_f64().unwrap_or(fresh.stay).clamp(0.2, 60.),
            glide: state["glide"]
                .as_f64()
                .unwrap_or(fresh.glide)
                .clamp(0., 30.),
            midi_in: state["midi_in"].as_str().unwrap_or_default().to_owned(),
            dmx_to: state["dmx_to"].as_str().map_or(fresh.dmx_to, str::to_owned),
            presets,
            layouts,
            knobs,
        }
    }

    fn write(&self) -> Json {
        let list = |values: &Vec<f64>| Json::array(values.iter().copied());
        let places = |places: &[usize]| Json::array(places.iter().copied());
        let mut state = Json::object()
            .with(
                "knobs",
                Json::Array(
                    self.knobs
                        .iter()
                        .map(|knob| {
                            let mut saved = Json::object()
                                .with("node", knob.node)
                                .with("parameter", knob.parameter.as_str())
                                .with("label", knob.label.as_str())
                                .with("renamed", knob.renamed)
                                .with("unit", knob.unit.as_str())
                                .with("minimum", knob.minimum)
                                .with("maximum", knob.maximum);
                            if let Some(controller) = knob.controller {
                                saved.set("controller", u64::from(controller));
                            }
                            if let Some(slot) = knob.slot {
                                saved.set("slot", u64::from(slot));
                            }
                            saved
                        })
                        .collect(),
                ),
            )
            .with("morph", self.morph)
            .with(
                "presets",
                Json::Array(
                    self.presets
                        .iter()
                        .map(|(name, values)| {
                            Json::object()
                                .with("name", name.as_str())
                                .with("values", list(values))
                        })
                        .collect(),
                ),
            )
            .with(
                "layouts",
                Json::Array(
                    self.layouts
                        .iter()
                        .map(|(name, shown)| {
                            Json::object()
                                .with("name", name.as_str())
                                .with("knobs", places(shown))
                        })
                        .collect(),
                ),
            )
            .with("layout", self.layout)
            .with("seed", self.seed)
            .with("stay", self.stay)
            .with("glide", self.glide)
            .with("midi_in", self.midi_in.as_str())
            .with("dmx_to", self.dmx_to.as_str());
        if let Some(a) = &self.a {
            state.set("a", list(a));
        }
        if let Some(b) = &self.b {
            state.set("b", list(b));
        }
        if let Some(recalled) = self.recalled {
            state.set("recalled", recalled);
        }
        if let Some(pad) = &self.pad {
            state.set("pad", places(pad));
        }
        state
    }

    /// Every remembered position: A, B and the presets.
    fn positions(&mut self) -> impl Iterator<Item = &mut Vec<f64>> {
        self.a
            .iter_mut()
            .chain(self.b.iter_mut())
            .chain(self.presets.iter_mut().map(|(_, position)| position))
    }

    /// The height the panel needs in a body `width` points wide: the knobs
    /// and the pad wrap into rows, and three rows of controls follow.
    fn height(&self, width: f64) -> f64 {
        let mut items = vec![(COLUMN, KNOB_ROW); self.shown().len()];
        if self.pad.is_some() {
            items.push((PAD, PAD_ROW));
        }
        let (mut above, mut across, mut tallest) = (0., 0., 0_f64);
        for (wide, tall) in items {
            if across > 0. && across + GAP + wide > width {
                above += tallest + GAP;
                (across, tallest) = (0., 0.);
            }
            across += if across > 0. { GAP + wide } else { wide };
            tallest = tallest.max(tall);
        }
        above + tallest + 3. * BAR
    }

    /// The knobs on show, in the order to show them.
    fn shown(&self) -> Vec<usize> {
        match self
            .layout
            .checked_sub(1)
            .and_then(|at| self.layouts.get(at))
        {
            Some((_, shown)) => shown.clone(),
            None => (0..self.knobs.len()).collect(),
        }
    }

    /// Add a knob at the end; what was remembered keeps it at `value`. The
    /// layout on show gets it too.
    fn push(&mut self, knob: Knob, value: f64) {
        self.positions().for_each(|position| position.push(value));
        self.knobs.push(knob);
        let place = self.knobs.len() - 1;
        if let Some((_, shown)) = self
            .layout
            .checked_sub(1)
            .and_then(|at| self.layouts.get_mut(at))
        {
            shown.push(place);
        }
    }

    /// Point the knob at a parameter; what was remembered keeps it at `value`.
    fn bind(&mut self, index: usize, to: Knob, value: f64) {
        self.positions()
            .for_each(|position| position[index] = value);
        let knob = &mut self.knobs[index];
        *knob = Knob {
            // A name the person gave stays, and so do the knob's own
            // controller and DMX slot.
            label: if knob.renamed {
                std::mem::take(&mut knob.label)
            } else {
                to.label
            },
            renamed: knob.renamed,
            controller: knob.controller,
            slot: knob.slot,
            ..to
        };
    }

    fn remove(&mut self, index: usize) {
        self.positions().for_each(|position| {
            position.remove(index);
        });
        self.knobs.remove(index);
        // The knobs after it move one place down, wherever they are named.
        let moved = |place: usize| if place > index { place - 1 } else { place };
        for (_, shown) in &mut self.layouts {
            shown.retain(|place| *place != index);
            shown.iter_mut().for_each(|place| *place = moved(*place));
        }
        self.pad = self
            .pad
            .filter(|axes| !axes.contains(&index))
            .map(|axes| axes.map(moved));
        if self.knobs.is_empty() {
            *self = Self::default();
        }
    }

    /// Whether the knob is the first one on its parameter. A panel saved
    /// with two knobs on one parameter still works: the first moves it and
    /// the other shows it.
    fn leads(&self, index: usize) -> bool {
        let knob = &self.knobs[index];
        !self.knobs[..index]
            .iter()
            .any(|other| other.node == knob.node && other.parameter == knob.parameter)
    }

    /// Every knob's value with the fader at `t` between A and B.
    fn morphed(&self, t: f64) -> Option<Vec<f64>> {
        let (a, b) = (self.a.as_ref()?, self.b.as_ref()?);
        Some(a.iter().zip(b).map(|(a, b)| a + (b - a) * t).collect())
    }

    /// The position "Random" gives from `seed`: a random value in its range
    /// for every knob on show that can move, the others as they stand. The
    /// same seed, knobs and layout give the same position.
    fn random(&self, now: &[f64], movable: &[bool], seed: u64) -> Vec<f64> {
        let mut random = Random::seeded(seed);
        let mut position = now.to_vec();
        for place in self.shown() {
            if movable[place] {
                let knob = &self.knobs[place];
                position[place] = random.between(knob.minimum, knob.maximum);
            }
        }
        position
    }

    /// The DMX frame for the knobs as they stand: each knob with a slot
    /// sends where it is in its range, 0 to 255. Empty with no slot in use.
    fn frame(&self, values: &[Option<f64>]) -> Vec<u8> {
        let mut frame = Vec::new();
        for (knob, value) in self.knobs.iter().zip(values) {
            let (Some(slot), Some(value)) = (knob.slot, value) else {
                continue;
            };
            let slot = usize::from(slot);
            if frame.len() < slot {
                frame.resize(slot, 0);
            }
            frame[slot - 1] = (knob.share(*value) * 255.).round() as u8;
        }
        frame
    }
}

/// Where a glide from `from` to `to` stands after the share `t` of its
/// time: slow at both ends, exactly `to` at the end.
fn glided(from: &[f64], to: &[f64], t: f64) -> Vec<f64> {
    let t = t.clamp(0., 1.);
    if t >= 1. {
        return to.to_vec();
    }
    let eased = t * t * (3. - 2. * t);
    from.iter()
        .zip(to)
        .map(|(from, to)| from + (to - from) * eased)
        .collect()
}

/// The controller number and position, 0 to 1, of a control-change message
/// on any channel.
fn controller(bytes: &[u8]) -> Option<(u8, f64)> {
    match bytes {
        [status, controller, value] if status & 0xF0 == 0xB0 => {
            Some((*controller & 0x7F, f64::from(*value & 0x7F) / 127.))
        }
        _ => None,
    }
}

/// What is moving the knobs.
enum Moving {
    /// One knob under the pointer: where the pointer went down and the
    /// value it had there.
    Knob {
        index: usize,
        from: f64,
        start: f64,
    },
    Fader,
    /// The XY pad under the pointer.
    Pad,
    /// A MIDI controller: when its last message came.
    Midi {
        last: Instant,
    },
    /// The player on its way to a preset: where the knobs started and when.
    Glide {
        to: usize,
        from: Vec<f64>,
        started: Instant,
    },
}

/// The player while it runs: the preset it goes to next, and when.
struct Playing {
    next: usize,
    at: Instant,
}

/// One node of the panel while its project is open.
#[derive(Default)]
struct Node {
    panel: Panel,
    /// Each knob's value in the project. `None` for a knob that moves
    /// nothing yet and for one whose target is gone.
    values: Vec<Option<f64>>,
    loaded: bool,
    moving: Option<(Moving, Hold)>,
    views: Vec<View>,
    playing: Option<Playing>,
    /// The knob waiting for a MIDI controller to be moved.
    learning: Option<usize>,
    /// Soft takeover, one for each knob.
    pickups: Vec<Pickup>,
    /// Where DMX goes, once a frame was sent.
    lights: Option<ArtNet>,
    /// What went wrong with a device last, for the Inspector.
    trouble: String,
}
impl Node {
    /// The knobs that can move now, as targets of one hold, with the place
    /// of each in the panel.
    fn targets(&self) -> (Vec<usize>, Vec<(Option<Json>, &str)>) {
        self.panel
            .knobs
            .iter()
            .enumerate()
            .filter(|(index, _)| self.moves(*index))
            .map(|(index, knob)| {
                (
                    index,
                    (Some(node_selection(knob.node)), knob.parameter.as_str()),
                )
            })
            .unzip()
    }
    /// Whether the knob can move its parameter now.
    fn moves(&self, index: usize) -> bool {
        self.panel.knobs[index].bound() && self.values[index].is_some() && self.panel.leads(index)
    }
    /// For each knob, whether it can move now.
    fn movable(&self) -> Vec<bool> {
        (0..self.panel.knobs.len())
            .map(|index| self.moves(index))
            .collect()
    }
    /// The knobs as they stand, a still knob counted at its lowest.
    fn position(&self) -> Vec<f64> {
        self.panel
            .knobs
            .iter()
            .zip(&self.values)
            .map(|(knob, value)| value.unwrap_or(knob.minimum))
            .collect()
    }
    /// The project the node is in, once a view of it has been shown.
    fn project(&self) -> Option<Project> {
        self.views.first()?.project.clone()
    }
    /// Whether the person's own hand is on the knobs.
    fn in_hand(&self) -> bool {
        matches!(
            self.moving,
            Some((Moving::Knob { .. } | Moving::Fader | Moving::Pad, _))
        )
    }
}

#[derive(Default)]
struct MacroPanel {
    nodes: BTreeMap<String, Node>,
    /// The computer's MIDI inputs as HyprZero listed them: ID and name.
    inputs: Vec<(String, String)>,
    /// The IDs of the inputs the program listens to.
    listening: Vec<String>,
    /// Which of the ticks PLAY, SETTLE and KEEP_LIT are running.
    ticking: [bool; 3],
}

/// The knobs' current values, read from the project.
fn values(project: &Project, knobs: &[Knob]) -> Vec<Option<f64>> {
    fn target(knob: &Knob) -> (Option<Json>, &str) {
        (Some(node_selection(knob.node)), knob.parameter.as_str())
    }
    let bound: Vec<&Knob> = knobs.iter().filter(|knob| knob.bound()).collect();
    // One read for all; when a target was removed, find it one by one.
    let mut read: Vec<Option<f64>> = match bound.is_empty() {
        true => Vec::new(),
        false => match project.read_parameters(bound.iter().map(|knob| target(knob)).collect()) {
            Ok(all) => (0..bound.len())
                .map(|at| all[at]["value"].as_f64())
                .collect(),
            Err(_) => bound
                .iter()
                .map(|knob| {
                    project
                        .read_parameters(vec![target(knob)])
                        .ok()
                        .and_then(|one| one[0]["value"].as_f64())
                })
                .collect(),
        },
    };
    read.reverse();
    knobs
        .iter()
        .map(|knob| knob.bound().then(|| read.pop()).flatten().flatten())
        .collect()
}

fn saved(project: &Project, instance: &str) -> Option<Panel> {
    let id = instance.parse::<u64>().ok()?;
    let read = project
        .query("program-node", Json::object().with("id", id))
        .ok()?;
    Some(Panel::read(&read["value"]["state"]))
}

/// The command that saves a node's panel.
fn save(instance: &str, panel: &Panel) -> Option<(&'static str, Json)> {
    let id = instance.parse::<u64>().ok()?;
    Some((
        "set-program-node-state",
        Json::object().with("id", id).with("state", panel.write()),
    ))
}

fn shown(value: f64, unit: &str) -> String {
    let digits = match value.abs() {
        v if v >= 100. => 0,
        v if v >= 10. => 1,
        _ => 2,
    };
    if unit.is_empty() {
        format!("{value:.digits$}")
    } else {
        format!("{value:.digits$} {unit}")
    }
}

/// The panel's own look for a knob: a dark face, a lit arc up to the value
/// and a pointer.
fn draw_knob(c: &mut Canvas, share: Option<f64>, turning: bool) {
    let middle = [KNOB / 2., KNOB / 2.];
    let radius = KNOB / 2. - 6.;
    c.circle(middle, radius + 4.).fill(rgb(24, 26, 32));
    c.arc(middle, radius, 135., 270.)
        .stroke(rgb(64, 68, 80), 4.);
    let Some(share) = share else {
        // Nothing to move: an empty face.
        c.circle(middle, 4.).fill(rgb(96, 100, 112));
        return;
    };
    let lit = if turning {
        rgb(255, 196, 64)
    } else {
        rgb(255, 140, 32)
    };
    c.arc(middle, radius, 135., 270. * share).stroke(lit, 4.);
    let angle = (135. + 270. * share).to_radians();
    let tip = [
        middle[0] + angle.cos() * (radius - 6.),
        middle[1] + angle.sin() * (radius - 6.),
    ];
    c.line(middle, tip).stroke(rgb(240, 240, 244), 3.);
    c.circle(middle, 4.).fill(rgb(240, 240, 244));
}

/// The XY pad: a dot where its two knobs stand, the second one upwards.
fn draw_pad(c: &mut Canvas, at: Option<[f64; 2]>, held: bool) {
    c.rounded_rect([0., 0.], [PAD, PAD], 8.)
        .fill(rgb(24, 26, 32));
    c.line([PAD / 2., 6.], [PAD / 2., PAD - 6.])
        .stroke(rgb(48, 50, 58), 1.);
    c.line([6., PAD / 2.], [PAD - 6., PAD / 2.])
        .stroke(rgb(48, 50, 58), 1.);
    let Some([across, up]) = at else {
        return;
    };
    let point = [across * PAD, (1. - up) * PAD];
    c.line([point[0], 0.], [point[0], PAD])
        .stroke(rgb(64, 68, 80), 1.);
    c.line([0., point[1]], [PAD, point[1]])
        .stroke(rgb(64, 68, 80), 1.);
    let lit = if held {
        rgb(255, 196, 64)
    } else {
        rgb(255, 140, 32)
    };
    c.circle(point, 7.).fill(lit);
}

/// The panel itself: the node's body and its window.
fn panel_view(node: &Node, ui: &mut Ui) {
    // A parameter dropped anywhere on the panel becomes a new knob.
    ui.accept(&["parameter"]);
    let panel = &node.panel;
    if panel.knobs.is_empty() {
        ui.label("Drop a parameter here");
        ui.label("Drag its name from the Inspector");
        ui.button("add", "+").describe("Add an empty knob");
        return;
    }
    let turning = match &node.moving {
        Some((Moving::Knob { index, .. }, _)) => Some(*index),
        _ => None,
    };
    let on_show = panel.shown();
    if on_show.is_empty() {
        ui.label("This layout shows no knobs yet");
    }
    ui.flow(|ui| {
        for index in on_show {
            let knob = &panel.knobs[index];
            let value = node.values.get(index).copied().flatten();
            let share = value.map(|value| knob.share(value));
            ui.column(|ui| {
                // A parameter dropped on a knob or on its name goes to
                // that knob. The name can be carried to an Inspector field.
                ui.canvas(&format!("knob:{index}"), [KNOB, KNOB], |c| {
                    draw_knob(c, share, turning == Some(index));
                })
                .describe(&format!("{}: drag up or down", knob.label))
                .drop(&["parameter"]);
                ui.button(&format!("name:{index}"), &knob.label)
                    .size(COLUMN, 26.)
                    .describe(&format!(
                        "{}: drag onto a field of the Inspector to move that parameter",
                        knob.label
                    ))
                    .drop(&["parameter"])
                    .drag();
                ui.label(&match (value, knob.bound()) {
                    (Some(value), _) => shown(value, &knob.unit),
                    (None, true) => "missing".to_owned(),
                    (None, false) => "not set".to_owned(),
                });
            })
            .set("gap", 2);
        }
        if let Some([across, up]) = panel.pad {
            let knobs = [&panel.knobs[across], &panel.knobs[up]];
            let at = match (node.values[across], node.values[up]) {
                (Some(x), Some(y)) => Some([knobs[0].share(x), knobs[1].share(y)]),
                _ => None,
            };
            let held = matches!(node.moving, Some((Moving::Pad, _)));
            ui.column(|ui| {
                ui.canvas("pad", [PAD, PAD], |c| draw_pad(c, at, held))
                    .describe(&format!(
                        "XY pad: {} across, {} up",
                        knobs[0].label, knobs[1].label
                    ));
                ui.label(&format!("{} · {}", knobs[0].label, knobs[1].label));
            })
            .set("gap", 2);
        }
    })
    .set("gap", GAP);
    ui.row(|ui| {
        ui.button("set-a", "A").describe("Remember the knobs as A");
        ui.slider("morph", panel.morph)
            .range(0., 1.)
            .label("A to B")
            .disabled(panel.a.is_none() || panel.b.is_none());
        ui.button("set-b", "B").describe("Remember the knobs as B");
    });
    ui.row(|ui| {
        let mut names = vec!["Presets"];
        names.extend(panel.presets.iter().map(|(name, _)| name.as_str()));
        ui.select("preset", &names, panel.recalled.map_or(0, |at| at + 1))
            .disabled(panel.presets.is_empty());
        ui.button("save-preset", "Save preset")
            .disabled(panel.presets.len() >= MAX_PRESETS);
        ui.button("add", "+")
            .describe("Add an empty knob")
            .disabled(panel.knobs.len() >= MAX_KNOBS);
    });
    ui.row(|ui| {
        ui.button("random", "Random")
            .describe("Random values for the knobs on show");
        ui.button("again", "Again")
            .describe(&format!(
                "The same random values again: seed {}",
                panel.seed
            ))
            .disabled(panel.seed == 0);
        ui.button(
            "play",
            if node.playing.is_some() {
                "Stop"
            } else {
                "Play"
            },
        )
        .describe("Walk through the presets, gliding from one to the next")
        .disabled(node.playing.is_none() && panel.presets.len() < 2);
        if !panel.layouts.is_empty() {
            let mut names = vec!["All knobs"];
            names.extend(panel.layouts.iter().map(|(name, _)| name.as_str()));
            ui.select("layout", &names, panel.layout)
                .describe("The knobs to show");
        }
    });
}

/// The Inspector, while the node is selected: names and removal, layouts,
/// the XY pad, the player's timing, MIDI and DMX.
fn settings_view(node: &Node, inputs: &[(String, String)], ui: &mut Ui) {
    let panel = &node.panel;
    if panel.knobs.is_empty() {
        ui.label("No knobs yet");
        return;
    }
    let on_show = panel.shown();
    for (index, knob) in panel.knobs.iter().enumerate() {
        ui.row(|ui| {
            ui.text_field(&format!("rename:{index}"), &knob.label)
                .describe("The knob's name");
            ui.button(&format!("remove:{index}"), "Remove");
        });
        ui.row(|ui| {
            ui.toggle(&format!("show:{index}"), on_show.contains(&index))
                .label("Show")
                .describe("Show the knob in the layout on show")
                .disabled(panel.layout == 0);
            let assigned = match (node.learning == Some(index), knob.controller) {
                (true, _) => "Move a control…".to_owned(),
                (false, Some(controller)) => format!("CC {controller}"),
                (false, None) => "MIDI".to_owned(),
            };
            ui.button(&format!("learn:{index}"), &assigned).describe(
                "Press, then move a control on the MIDI input. Press again to take it away",
            );
            let slot = knob.slot.map(|slot| slot.to_string()).unwrap_or_default();
            ui.text_field(&format!("slot:{index}"), &slot)
                .label("DMX")
                .describe("The DMX slot the knob goes out to, 1 to 512; empty for none");
        });
    }
    ui.button("clear", "Remove all");

    ui.label("Layout");
    ui.row(|ui| {
        let mut names = vec!["All knobs"];
        names.extend(panel.layouts.iter().map(|(name, _)| name.as_str()));
        ui.select("layout", &names, panel.layout);
        ui.button("new-layout", "New layout")
            .describe("A copy of the layout on show, to take knobs out of")
            .disabled(panel.layouts.len() >= MAX_LAYOUTS);
    });
    if let Some((name, _)) = panel
        .layout
        .checked_sub(1)
        .and_then(|at| panel.layouts.get(at))
    {
        ui.row(|ui| {
            ui.text_field("layout-name", name)
                .describe("The layout's name");
            ui.button("delete-layout", "Delete layout");
        });
    }

    ui.label("XY pad");
    ui.row(|ui| {
        let mut names = vec!["None"];
        names.extend(panel.knobs.iter().map(|knob| knob.label.as_str()));
        ui.select("pad-x", &names, panel.pad.map_or(0, |axes| axes[0] + 1))
            .describe("The knob the pad moves across");
        ui.select("pad-y", &names, panel.pad.map_or(0, |axes| axes[1] + 1))
            .describe("The knob the pad moves up and down");
    });

    ui.label("Player");
    ui.slider("stay", panel.stay)
        .range(0.2, 30.)
        .label("Seconds on a preset")
        .unit("s");
    ui.slider("glide", panel.glide)
        .range(0., 10.)
        .label("Seconds to the next")
        .unit("s");

    ui.label("Devices");
    ui.row(|ui| {
        ui.label("MIDI in");
        let mut names = vec!["None"];
        names.extend(inputs.iter().map(|(_, name)| name.as_str()));
        let known = inputs.iter().position(|(_, name)| *name == panel.midi_in);
        // A chosen input that is not plugged in keeps its place in the list.
        if known.is_none() && !panel.midi_in.is_empty() {
            names.push(panel.midi_in.as_str());
        }
        let selected = match (known, panel.midi_in.is_empty()) {
            (Some(at), _) => at + 1,
            (None, true) => 0,
            (None, false) => names.len() - 1,
        };
        ui.select("midi-in", &names, selected);
        ui.button("find-ports", "Find ports");
    });
    ui.row(|ui| {
        ui.label("DMX to");
        ui.text_field("dmx-to", &panel.dmx_to)
            .describe("The address of the Art-Net node");
    });
    if !node.trouble.is_empty() {
        ui.label(&node.trouble).color(rgb(255, 120, 90));
    }
}

impl MacroPanel {
    /// Ask HyprZero for the MIDI inputs of this computer.
    fn find_inputs(&mut self, hypr: &Hypr) {
        match hypr.app().midi_ports() {
            Ok(found) => {
                self.inputs = found["ports"]
                    .as_array()
                    .unwrap_or_default()
                    .iter()
                    .filter(|port| port["direction"].as_str() == Some("input"))
                    .filter_map(|port| {
                        Some((
                            port["id"].as_str()?.to_owned(),
                            port["name"].as_str()?.to_owned(),
                        ))
                    })
                    .collect();
            }
            Err(error) => hypr.log(&format!("Macro Panel: {error}")),
        }
    }

    /// Listen to the inputs the panels have chosen, and to no others.
    fn listen(&mut self, hypr: &Hypr) {
        let wanted: Vec<String> = self
            .inputs
            .iter()
            .filter(|(_, name)| {
                self.nodes
                    .values()
                    .any(|node| node.loaded && node.panel.midi_in == *name)
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in &wanted {
            if !self.listening.contains(id) {
                match hypr.app().midi_listen(id) {
                    Ok(()) => self.listening.push(id.clone()),
                    Err(error) => hypr.log(&format!("Macro Panel: {error}")),
                }
            }
        }
        self.listening.retain(|id| {
            let keep = wanted.contains(id);
            if !keep {
                let _ = hypr.app().midi_close(id);
            }
            keep
        });
    }

    /// Run the ticks some panel needs, and only those.
    fn tick(&mut self, hypr: &Hypr) {
        let need = [
            self.nodes.values().any(|node| node.playing.is_some()),
            self.nodes
                .values()
                .any(|node| matches!(node.moving, Some((Moving::Midi { .. }, _)))),
            self.nodes.values().any(|node| node.lights.is_some()),
        ];
        let ticks = [(PLAY, 40), (SETTLE, 100), (KEEP_LIT, 1000)];
        for ((need, running), (id, every)) in need.into_iter().zip(&mut self.ticking).zip(ticks) {
            if need == *running {
                continue;
            }
            let done = if need {
                hypr.app().tick_every(id, Duration::from_millis(every))
            } else {
                hypr.app().stop_ticks(id)
            };
            if done.is_ok() {
                *running = need;
            }
        }
    }
}

impl Rudiment for MacroPanel {
    fn new(_hypr: &Hypr) -> Self {
        Self::default()
    }

    fn command(&mut self, command: &Command, _hypr: &Hypr) -> Result<Json> {
        Err(Error::failed(format!("Unknown command {}", command.id)))
    }

    fn view(&mut self, view: &View, ui: &mut Ui, hypr: &Hypr) {
        let node = self.nodes.entry(view.key()).or_default();
        match node
            .views
            .iter_mut()
            .find(|known| known.surface == view.surface)
        {
            Some(known) => *known = view.clone(),
            None => node.views.push(view.clone()),
        }
        let mut arrived = false;
        // A panel that could not be read stays unread and is asked for again:
        // an empty panel in its place would be saved over the real one.
        if !node.loaded
            && let Some(project) = &view.project
            && let Some(panel) = saved(project, &view.instance)
        {
            node.panel = panel;
            node.values = values(project, &node.panel.knobs);
            node.loaded = true;
            // The lights take the knobs as they stand.
            moved(node, false);
            arrived = true;
        }
        // The inputs are looked up when a panel that listens to one arrives
        // and when the Inspector first lists them.
        let listens = arrived && !node.panel.midi_in.is_empty();
        if self.inputs.is_empty() && (listens || view.surface == Surface::Inspector) {
            self.find_inputs(hypr);
        }
        if arrived {
            self.listen(hypr);
            self.tick(hypr);
        }
        let node = &self.nodes[&view.key()];
        if !node.loaded {
            ui.label("Reading the panel…");
            return;
        }
        match view.surface {
            Surface::Inspector => settings_view(node, &self.inputs, ui),
            _ => panel_view(node, ui),
        }
    }

    fn input(&mut self, view: &View, element: &str, input: &Input, hypr: &Hypr) -> bool {
        let Some(project) = view.project.as_ref() else {
            return false;
        };
        if element == "find-ports" {
            self.find_inputs(hypr);
            self.listen(hypr);
            return true;
        }
        let instance = view.instance.as_str();
        let Self { nodes, inputs, .. } = self;
        let Some(node) = nodes.get_mut(&view.key()) else {
            return false;
        };
        // Nothing is changed in a panel whose saved state was not read.
        if !node.loaded {
            return false;
        }
        let (name, index) = match element.split_once(':') {
            Some((name, index)) => (name, index.parse::<usize>().ok()),
            None => (element, None),
        };
        let index = index.filter(|index| *index < node.panel.knobs.len());
        node.trouble.clear();
        let done = match (name, index, input) {
            (_, at, Input::Drop { kind, payload }) if kind == "parameter" => {
                take(node, instance, project, payload, at)
            }
            ("add", _, Input::Click) => {
                let label = format!("Knob {}", node.panel.knobs.len() + 1);
                node.panel.push(
                    Knob {
                        label,
                        ..Knob::default()
                    },
                    0.,
                );
                node.values.push(None);
                store(node, instance, project, "Macro Panel: add a knob")
            }
            ("rename", Some(at), Input::Text(text)) => rename(node, instance, project, at, text),
            ("remove", Some(at), Input::Click) => remove(node, instance, project, at),
            ("clear", _, Input::Click) => {
                node.moving = None;
                node.playing = None;
                node.learning = None;
                node.panel = Panel::default();
                node.values.clear();
                moved(node, false);
                store(node, instance, project, "Macro Panel: remove all")
            }
            ("set-a", _, Input::Click) => remember(node, instance, project, true),
            ("set-b", _, Input::Click) => remember(node, instance, project, false),
            ("save-preset", _, Input::Click) => save_preset(node, instance, project),
            ("preset", _, Input::Select(choice)) => match choice.checked_sub(1) {
                Some(preset) => recall(node, instance, project, preset),
                None => Ok(()),
            },
            ("morph", _, Input::Change(t)) => fade(node, instance, project, *t, false),
            ("morph", _, Input::Commit(t)) => fade(node, instance, project, *t, true),
            ("random", _, Input::Click) => {
                // A seed small enough to read back and to save exactly.
                let seed = Random::fresh_seed().max(1);
                randomize(node, instance, project, seed)
            }
            ("again", _, Input::Click) => randomize(node, instance, project, node.panel.seed),
            ("play", _, Input::Click) => play(node, instance),
            ("layout", _, Input::Select(choice)) => {
                node.panel.layout = (*choice).min(node.panel.layouts.len());
                store(node, instance, project, "Macro Panel: layout")
            }
            ("new-layout", _, Input::Click) => {
                if node.panel.layouts.len() < MAX_LAYOUTS {
                    let name = format!("Layout {}", node.panel.layouts.len() + 1);
                    let on_show = node.panel.shown();
                    node.panel.layouts.push((name, on_show));
                    node.panel.layout = node.panel.layouts.len();
                }
                store(node, instance, project, "Macro Panel: new layout")
            }
            ("layout-name", _, Input::Text(text)) => {
                let text = text.trim();
                if !text.is_empty()
                    && let Some((name, _)) = node
                        .panel
                        .layout
                        .checked_sub(1)
                        .and_then(|at| node.panel.layouts.get_mut(at))
                {
                    *name = text.chars().take(32).collect();
                }
                store(node, instance, project, "Macro Panel: rename a layout")
            }
            ("delete-layout", _, Input::Click) => {
                if let Some(at) = node
                    .panel
                    .layout
                    .checked_sub(1)
                    .filter(|at| *at < node.panel.layouts.len())
                {
                    node.panel.layouts.remove(at);
                    node.panel.layout = 0;
                }
                store(node, instance, project, "Macro Panel: delete a layout")
            }
            ("show", Some(at), Input::Toggle(on)) => {
                if let Some((_, on_show)) = node
                    .panel
                    .layout
                    .checked_sub(1)
                    .and_then(|layout| node.panel.layouts.get_mut(layout))
                {
                    on_show.retain(|place| *place != at);
                    if *on {
                        on_show.push(at);
                    }
                }
                store(node, instance, project, "Macro Panel: layout")
            }
            ("pad-x", _, Input::Select(choice)) => axis(node, instance, project, 0, *choice),
            ("pad-y", _, Input::Select(choice)) => axis(node, instance, project, 1, *choice),
            ("stay", _, Input::Change(seconds)) => {
                node.panel.stay = seconds.clamp(0.2, 30.);
                Ok(())
            }
            ("glide", _, Input::Change(seconds)) => {
                node.panel.glide = seconds.clamp(0., 10.);
                Ok(())
            }
            ("stay", _, Input::Commit(seconds)) => {
                node.panel.stay = seconds.clamp(0.2, 30.);
                store(node, instance, project, "Macro Panel: player timing")
            }
            ("glide", _, Input::Commit(seconds)) => {
                node.panel.glide = seconds.clamp(0., 10.);
                store(node, instance, project, "Macro Panel: player timing")
            }
            ("midi-in", _, Input::Select(choice)) => {
                // The last choice may be a kept input that is not plugged in.
                match choice.checked_sub(1) {
                    None => node.panel.midi_in.clear(),
                    Some(at) => {
                        if let Some((_, name)) = inputs.get(at) {
                            node.panel.midi_in = name.clone();
                        }
                    }
                }
                node.learning = None;
                store(node, instance, project, "Macro Panel: MIDI input")
            }
            ("learn", Some(at), Input::Click) => learn(node, instance, project, at),
            ("slot", Some(at), Input::Text(text)) => slot(node, instance, project, at, text),
            ("dmx-to", _, Input::Text(to)) => {
                node.panel.dmx_to = to.trim().to_owned();
                // The old node goes dark; the next frame opens the new one.
                node.lights = None;
                moved(node, true);
                store(node, instance, project, "Macro Panel: DMX address")
            }
            (_, _, Input::Cancel) => {
                // Dropping the hold puts the parameters back where they were.
                node.moving = None;
                node.values = values(project, &node.panel.knobs);
                moved(node, false);
                Ok(())
            }
            ("knob", Some(at), input) => turn(node, instance, project, at, input),
            ("pad", _, input) => pad(node, instance, project, input),
            _ => return false,
        };
        if let Err(error) = done {
            node.moving = None;
            node.trouble = error.to_string();
            hypr.log(&format!("Macro Panel: {error}"));
        }
        // Every showing of this node draws the same panel.
        for other in &node.views {
            if other.surface != view.surface {
                hypr.redraw(other);
            }
        }
        if name == "midi-in" {
            self.listen(hypr);
        }
        self.tick(hypr);
        true
    }

    fn event(&mut self, event: &Event, hypr: &Hypr) {
        let now = Instant::now();
        match event {
            Event::ProjectChanged { project, .. } => {
                for node in self.nodes.values_mut() {
                    let Some(view) = node.views.first() else {
                        continue;
                    };
                    // What is on the move is not read back.
                    if view.project.as_ref() != Some(project) || node.moving.is_some() {
                        continue;
                    }
                    let Some(panel) = saved(project, &view.instance) else {
                        continue;
                    };
                    let read = values(project, &panel.knobs);
                    if panel != node.panel || read != node.values {
                        node.panel = panel;
                        node.values = read;
                        node.learning = None;
                        moved(node, false);
                        node.views.iter().for_each(|view| hypr.redraw(view));
                    }
                }
                self.listen(hypr);
            }
            Event::Tick { id } if id == PLAY => {
                for node in self.nodes.values_mut() {
                    let Some(instance) = node.views.first().map(|v| v.instance.clone()) else {
                        continue;
                    };
                    let drawn = step(node, &instance, now).unwrap_or_else(|error| {
                        // The player stops where something went wrong.
                        node.playing = None;
                        node.moving = None;
                        hypr.log(&format!("Macro Panel: {error}"));
                        true
                    });
                    if drawn {
                        node.views.iter().for_each(|view| hypr.redraw(view));
                    }
                }
            }
            Event::Tick { id } if id == SETTLE => {
                for node in self.nodes.values_mut() {
                    let rested = matches!(
                        node.moving,
                        Some((Moving::Midi { last }, _)) if now.duration_since(last) >= REST
                    );
                    if rested
                        && let Some(instance) = node.views.first().map(|v| v.instance.clone())
                        && let Err(error) = settle(node, &instance)
                    {
                        hypr.log(&format!("Macro Panel: {error}"));
                    }
                }
            }
            Event::Tick { id } if id == KEEP_LIT => {
                self.nodes.values_mut().for_each(light);
            }
            Event::Midi { port, bytes } => {
                let Some((number, control)) = controller(bytes) else {
                    return;
                };
                let Some(name) = self
                    .inputs
                    .iter()
                    .find(|(id, _)| id == port)
                    .map(|(_, name)| name.clone())
                else {
                    return;
                };
                for node in self.nodes.values_mut() {
                    if !node.loaded || node.panel.midi_in != name {
                        continue;
                    }
                    let Some(instance) = node.views.first().map(|v| v.instance.clone()) else {
                        continue;
                    };
                    let drawn =
                        ride(node, &instance, number, control, now).unwrap_or_else(|error| {
                            node.moving = None;
                            hypr.log(&format!("Macro Panel: {error}"));
                            true
                        });
                    if drawn {
                        node.views.iter().for_each(|view| hypr.redraw(view));
                    }
                }
            }
            _ => {}
        }
        self.tick(hypr);
    }
}

/// Save the node's panel as one step of Undo. When the panel no longer fits
/// the node's body, the same step makes the body taller.
fn store(node: &Node, instance: &str, project: &Project, label: &str) -> Result<()> {
    let command = save(instance, &node.panel)
        .ok_or_else(|| Error::failed("This view does not belong to a node"))?;
    let mut commands = vec![command];
    let body = node
        .views
        .iter()
        .find(|view| view.surface == Surface::Node)
        .map(|view| view.size);
    if let (Some([width, height]), Ok(id)) = (body, instance.parse::<u64>()) {
        let needed = node.panel.height(width);
        if needed > height {
            commands.push((
                "set-program-node-size",
                Json::object()
                    .with("id", id)
                    .with("size", Json::array([width, needed.min(2048.)])),
            ));
        }
    }
    project.edit(label, commands).map(drop)
}

/// The knobs' values changed. A hardware control has to reach its knob again
/// unless the change came from it, and the lights follow.
fn moved(node: &mut Node, by_controller: bool) {
    node.pickups
        .resize(node.panel.knobs.len(), Pickup::default());
    if !by_controller {
        node.pickups.iter_mut().for_each(Pickup::release);
    }
    light(node);
}

/// Send the knobs with a DMX slot as one frame. With no slot in use the
/// output is closed, which sends a blackout.
fn light(node: &mut Node) {
    let frame = node.panel.frame(&node.values);
    if frame.is_empty() {
        node.lights = None;
        return;
    }
    if node.lights.is_none() {
        match ArtNet::to(&node.panel.dmx_to, 0) {
            Ok(lights) => node.lights = Some(lights),
            Err(error) => {
                node.trouble = format!("DMX: {error}");
                return;
            }
        }
    }
    if let Some(lights) = &mut node.lights
        && let Err(error) = lights.send(&frame)
    {
        node.trouble = format!("DMX: {error}");
    }
}

/// End a move the panel was making on its own, the player's glide or a MIDI
/// controller's ride, and keep the knobs where they stand: one step of Undo.
/// A move under the person's hand is left alone.
fn settle(node: &mut Node, instance: &str) -> Result<()> {
    let label = match &node.moving {
        Some((Moving::Glide { .. }, _)) => "Macro Panel: play",
        Some((Moving::Midi { .. }, _)) => "Macro Panel: MIDI",
        _ => return Ok(()),
    };
    if let Some((_, held)) = node.moving.take() {
        held.commit_with(label, save(instance, &node.panel).into_iter().collect())?;
    }
    Ok(())
}

/// A parameter handed to the panel: on a knob it becomes what that knob
/// moves; anywhere else it becomes a new knob.
fn take(
    node: &mut Node,
    instance: &str,
    project: &Project,
    payload: &Json,
    onto: Option<usize>,
) -> Result<()> {
    let (Some(target), Some(parameter)) = (payload["node"].as_u64(), payload["parameter"].as_str())
    else {
        return Err(Error::failed("The drop names no parameter"));
    };
    let same = |knob: &Knob| knob.node == target && knob.parameter == parameter;
    // One parameter has one knob. Nothing to do when this knob already
    // moves it or the panel already has it; another knob cannot take it too.
    if let Some(owner) = node.panel.knobs.iter().position(same) {
        return match onto {
            Some(index) if index != owner => Err(Error::failed(format!(
                "{} already moves this parameter",
                node.panel.knobs[owner].label
            ))),
            _ => Ok(()),
        };
    }
    if onto.is_none() && node.panel.knobs.len() >= MAX_KNOBS {
        return Err(Error::failed(format!("The panel holds {MAX_KNOBS} knobs")));
    }
    let read = project.parameter(Some(node_selection(target)), parameter)?;
    let (Some(minimum), Some(maximum), Some(value)) = (
        read["minimum"].as_f64(),
        read["maximum"].as_f64(),
        read["value"].as_f64(),
    ) else {
        return Err(Error::failed("The parameter has no range"));
    };
    let knob = Knob {
        node: target,
        parameter: parameter.to_owned(),
        label: read["label"].as_str().unwrap_or(parameter).to_owned(),
        unit: read["unit"].as_str().unwrap_or_default().to_owned(),
        minimum,
        maximum,
        ..Knob::default()
    };
    let label = match onto {
        Some(_) => format!("Macro Panel: point a knob at {}", knob.label),
        None => format!("Macro Panel: add {}", knob.label),
    };
    settle(node, instance)?;
    node.moving = None;
    match onto {
        Some(index) => {
            node.panel.bind(index, knob, value);
            node.values[index] = Some(value);
        }
        None => {
            node.panel.push(knob, value);
            node.values.push(Some(value));
        }
    }
    moved(node, false);
    store(node, instance, project, &label)
}

fn remove(node: &mut Node, instance: &str, project: &Project, index: usize) -> Result<()> {
    settle(node, instance)?;
    node.moving = None;
    node.learning = None;
    let label = format!("Macro Panel: remove {}", node.panel.knobs[index].label);
    node.panel.remove(index);
    node.values.remove(index);
    if node.panel.presets.len() < 2 {
        node.playing = None;
    }
    moved(node, false);
    store(node, instance, project, &label)
}

/// The person's name for a knob; an empty one returns the parameter's.
fn rename(
    node: &mut Node,
    instance: &str,
    project: &Project,
    index: usize,
    text: &str,
) -> Result<()> {
    let text = text.trim();
    let knob = &mut node.panel.knobs[index];
    if text.is_empty() {
        knob.renamed = false;
        if knob.bound() {
            let read = project.parameter(Some(node_selection(knob.node)), &knob.parameter)?;
            knob.label = read["label"].as_str().unwrap_or(&knob.parameter).to_owned();
        } else {
            knob.label = format!("Knob {}", index + 1);
        }
    } else {
        knob.label = text.chars().take(48).collect();
        knob.renamed = true;
    }
    store(node, instance, project, "Macro Panel: rename a knob")
}

fn remember(node: &mut Node, instance: &str, project: &Project, a: bool) -> Result<()> {
    let now = node.position();
    if a {
        node.panel.a = Some(now);
        node.panel.morph = 0.;
    } else {
        node.panel.b = Some(now);
        node.panel.morph = 1.;
    }
    let label = if a {
        "Macro Panel: set A"
    } else {
        "Macro Panel: set B"
    };
    store(node, instance, project, label)
}

fn save_preset(node: &mut Node, instance: &str, project: &Project) -> Result<()> {
    let name = format!("Preset {}", node.panel.presets.len() + 1);
    node.panel.presets.push((name.clone(), node.position()));
    node.panel.recalled = Some(node.panel.presets.len() - 1);
    store(
        node,
        instance,
        project,
        &format!("Macro Panel: save {name}"),
    )
}

/// Move the knobs that can move to `position`, live.
fn hold(node: &Node, project: &Project, position: &[f64]) -> Result<Hold> {
    let (places, targets) = node.targets();
    if targets.is_empty() {
        return Err(Error::failed("No knob moves a parameter yet"));
    }
    let hold = project.hold(targets)?;
    hold.set(&places.iter().map(|at| position[*at]).collect::<Vec<_>>())?;
    Ok(hold)
}

/// The values of `position` for the knobs one hold moves, in its order.
fn held_values(node: &Node, position: &[f64]) -> Vec<f64> {
    node.targets()
        .0
        .iter()
        .map(|place| position[*place])
        .collect()
}

fn follow(node: &mut Node, position: &[f64]) {
    for (value, to) in node.values.iter_mut().zip(position) {
        if value.is_some() {
            *value = Some(*to);
        }
    }
}

/// Move every knob to a preset as one step of Undo.
fn recall(node: &mut Node, instance: &str, project: &Project, preset: usize) -> Result<()> {
    let Some((name, position)) = node.panel.presets.get(preset).cloned() else {
        return Ok(());
    };
    settle(node, instance)?;
    let hold = hold(node, project, &position)?;
    node.panel.recalled = Some(preset);
    hold.commit_with(
        &format!("Macro Panel: recall {name}"),
        save(instance, &node.panel).into_iter().collect(),
    )?;
    follow(node, &position);
    moved(node, false);
    Ok(())
}

/// The fader between A and B: every knob follows it live, and letting go
/// writes the knobs and the fader's place as one step of Undo.
fn fade(node: &mut Node, instance: &str, project: &Project, t: f64, commit: bool) -> Result<()> {
    let t = t.clamp(0., 1.);
    let Some(position) = node.panel.morphed(t) else {
        return Ok(());
    };
    match &node.moving {
        Some((Moving::Fader, held)) => held.set(&held_values(node, &position))?,
        _ => {
            settle(node, instance)?;
            node.moving = Some((Moving::Fader, hold(node, project, &position)?));
        }
    }
    node.panel.morph = t;
    node.panel.recalled = None;
    follow(node, &position);
    if commit && let Some((_, held)) = node.moving.take() {
        held.commit_with(
            "Macro Panel: A to B",
            save(instance, &node.panel).into_iter().collect(),
        )?;
    }
    moved(node, false);
    Ok(())
}

/// One knob under the pointer: up raises the value, down lowers it.
fn turn(
    node: &mut Node,
    instance: &str,
    project: &Project,
    index: usize,
    input: &Input,
) -> Result<()> {
    let knob = node.panel.knobs[index].clone();
    let span = knob.maximum - knob.minimum;
    match input {
        Input::Press(at) => {
            let Some(start) = node.values[index] else {
                return Err(Error::failed(format!("{} moves nothing yet", knob.label)));
            };
            settle(node, instance)?;
            let held = project.hold(vec![(
                Some(node_selection(knob.node)),
                knob.parameter.as_str(),
            )])?;
            node.moving = Some((
                Moving::Knob {
                    index,
                    from: at[1],
                    start,
                },
                held,
            ));
        }
        Input::Move(at) | Input::Release(at) => {
            let Some((
                Moving::Knob {
                    index: turning,
                    from,
                    start,
                },
                held,
            )) = &node.moving
            else {
                return Ok(());
            };
            if *turning != index {
                return Ok(());
            }
            let value = (start + (from - at[1]) / TRAVEL * span).clamp(knob.minimum, knob.maximum);
            held.set(&[value])?;
            node.values[index] = Some(value);
            if matches!(input, Input::Release(_))
                && let Some((_, held)) = node.moving.take()
            {
                node.panel.recalled = None;
                held.commit(&format!("Macro Panel: turn {}", knob.label))?;
            }
            moved(node, false);
        }
        _ => {}
    }
    Ok(())
}

/// Random values for the knobs on show, as one step of Undo. The seed is
/// kept, so the same values can be had again.
fn randomize(node: &mut Node, instance: &str, project: &Project, seed: u64) -> Result<()> {
    settle(node, instance)?;
    let position = node.panel.random(&node.position(), &node.movable(), seed);
    let held = hold(node, project, &position)?;
    node.panel.seed = seed;
    node.panel.recalled = None;
    held.commit_with(
        &format!("Macro Panel: random values, seed {seed}"),
        save(instance, &node.panel).into_iter().collect(),
    )?;
    follow(node, &position);
    moved(node, false);
    Ok(())
}

/// The XY pad under the pointer: across moves one knob, up and down the
/// other, both live; letting go writes one step of Undo.
fn pad(node: &mut Node, instance: &str, project: &Project, input: &Input) -> Result<()> {
    let Some([across, up]) = node.panel.pad else {
        return Ok(());
    };
    let (Input::Press(at) | Input::Move(at) | Input::Release(at)) = input else {
        return Ok(());
    };
    if matches!(input, Input::Press(_)) {
        settle(node, instance)?;
        let position = node.position();
        node.moving = Some((Moving::Pad, hold(node, project, &position)?));
    }
    let Some((Moving::Pad, held)) = &node.moving else {
        return Ok(());
    };
    let movable = node.movable();
    let mut position = node.position();
    if movable[across] {
        position[across] = node.panel.knobs[across].at(at[0] / PAD);
    }
    if movable[up] {
        position[up] = node.panel.knobs[up].at(1. - at[1] / PAD);
    }
    held.set(&held_values(node, &position))?;
    node.panel.recalled = None;
    follow(node, &position);
    if matches!(input, Input::Release(_))
        && let Some((_, held)) = node.moving.take()
    {
        held.commit_with(
            "Macro Panel: XY",
            save(instance, &node.panel).into_iter().collect(),
        )?;
    }
    moved(node, false);
    Ok(())
}

/// Choose the knob for one axis of the XY pad; choice 0 takes the pad away.
fn axis(
    node: &mut Node,
    instance: &str,
    project: &Project,
    which: usize,
    choice: usize,
) -> Result<()> {
    let count = node.panel.knobs.len();
    node.panel.pad = match choice.checked_sub(1).filter(|place| *place < count) {
        None => None,
        Some(place) => {
            // The other axis keeps its knob, or takes the first other one.
            node.panel
                .pad
                .map(|axes| axes[1 - which])
                .filter(|other| *other != place)
                .or_else(|| (0..count).find(|other| *other != place))
                .map(|other| {
                    if which == 0 {
                        [place, other]
                    } else {
                        [other, place]
                    }
                })
        }
    };
    store(node, instance, project, "Macro Panel: XY pad")
}

/// Start or stop the player. Stopping keeps the knobs where it left them.
fn play(node: &mut Node, instance: &str) -> Result<()> {
    if node.playing.take().is_some() {
        return settle(node, instance);
    }
    let presets = node.panel.presets.len();
    if presets < 2 {
        return Err(Error::failed("The player needs two presets"));
    }
    settle(node, instance)?;
    node.playing = Some(Playing {
        next: node.panel.recalled.map_or(0, |at| (at + 1) % presets),
        at: Instant::now(),
    });
    Ok(())
}

/// One step of the player. True when the panel changed on screen.
fn step(node: &mut Node, instance: &str, now: Instant) -> Result<bool> {
    let (Some(project), Some(playing)) = (node.project(), &node.playing) else {
        return Ok(false);
    };
    let (next, at) = (playing.next, playing.at);
    match node.moving.take() {
        Some((Moving::Glide { to, from, started }, held)) => {
            let Some((name, target)) = node.panel.presets.get(to).cloned() else {
                // The preset was removed on the way: stop where the knobs are.
                node.playing = None;
                return Ok(true);
            };
            let t = match node.panel.glide > 0. {
                true => now.duration_since(started).as_secs_f64() / node.panel.glide,
                false => 1.,
            };
            let position = glided(&from, &target, t);
            held.set(&held_values(node, &position))?;
            follow(node, &position);
            if t >= 1. {
                // Arrived: one step of Undo, then the stay.
                node.panel.recalled = Some(to);
                held.commit_with(
                    &format!("Macro Panel: play {name}"),
                    save(instance, &node.panel).into_iter().collect(),
                )?;
                node.playing = Some(Playing {
                    next: (to + 1) % node.panel.presets.len(),
                    at: now + Duration::from_secs_f64(node.panel.stay),
                });
            } else {
                node.moving = Some((Moving::Glide { to, from, started }, held));
            }
            moved(node, false);
            Ok(true)
        }
        None if now >= at => {
            let to = next.min(node.panel.presets.len().saturating_sub(1));
            let from = node.position();
            let held = hold(node, &project, &from)?;
            node.moving = Some((
                Moving::Glide {
                    to,
                    from,
                    started: now,
                },
                held,
            ));
            Ok(false)
        }
        // The person's hand or a controller has the knobs: the player waits.
        other => {
            node.moving = other;
            Ok(false)
        }
    }
}

/// Start or end waiting for a controller for a knob; a knob that has one
/// loses it.
fn learn(node: &mut Node, instance: &str, project: &Project, index: usize) -> Result<()> {
    if node.learning == Some(index) {
        node.learning = None;
        return Ok(());
    }
    if node.panel.knobs[index].controller.take().is_some() {
        return store(node, instance, project, "Macro Panel: no controller");
    }
    if node.panel.midi_in.is_empty() {
        return Err(Error::failed("Choose a MIDI input first"));
    }
    node.learning = Some(index);
    Ok(())
}

/// The DMX slot a knob goes out to; empty text takes it away.
fn slot(
    node: &mut Node,
    instance: &str,
    project: &Project,
    index: usize,
    text: &str,
) -> Result<()> {
    let text = text.trim();
    node.panel.knobs[index].slot = match text.is_empty() {
        true => None,
        false => Some(
            text.parse::<u16>()
                .ok()
                .filter(|slot| (1..=512).contains(slot))
                .ok_or_else(|| Error::failed("A DMX slot is a number from 1 to 512"))?,
        ),
    };
    moved(node, true);
    store(node, instance, project, "Macro Panel: DMX slot")
}

/// A controller message for one node: it is assigned to the knob that waits
/// for one, or it moves its knob once the control has reached the knob's
/// value. True when the panel changed on screen.
fn ride(node: &mut Node, instance: &str, number: u8, control: f64, now: Instant) -> Result<bool> {
    let Some(project) = node.project() else {
        return Ok(false);
    };
    if let Some(index) = node.learning.take() {
        if index >= node.panel.knobs.len() {
            return Ok(true);
        }
        // One controller moves one knob.
        for knob in &mut node.panel.knobs {
            if knob.controller == Some(number) {
                knob.controller = None;
            }
        }
        node.panel.knobs[index].controller = Some(number);
        let label = format!(
            "Macro Panel: controller {number} moves {}",
            node.panel.knobs[index].label
        );
        moved(node, false);
        store(node, instance, &project, &label)?;
        return Ok(true);
    }
    let Some(index) = node
        .panel
        .knobs
        .iter()
        .position(|knob| knob.controller == Some(number))
    else {
        return Ok(false);
    };
    let knob = node.panel.knobs[index].clone();
    let Some(value) = node.values[index].filter(|_| knob.bound()) else {
        return Ok(false);
    };
    // The person's hand comes first.
    if node.in_hand() {
        return Ok(false);
    }
    node.pickups
        .resize(node.panel.knobs.len(), Pickup::default());
    let Some(share) = node.pickups[index].take(control, knob.share(value)) else {
        return Ok(false);
    };
    // A controller takes the knobs from the player's glide.
    if matches!(node.moving, Some((Moving::Glide { .. }, _))) {
        settle(node, instance)?;
    }
    let mut position = node.position();
    position[index] = knob.at(share);
    let values = held_values(node, &position);
    match &mut node.moving {
        Some((Moving::Midi { last }, held)) => {
            *last = now;
            held.set(&values)?;
        }
        _ => {
            let held = hold(node, &project, &position)?;
            node.moving = Some((Moving::Midi { last: now }, held));
        }
    }
    node.panel.recalled = None;
    follow(node, &position);
    moved(node, true);
    Ok(true)
}

rudiment!(MacroPanel);

#[cfg(test)]
mod tests {
    use super::*;

    fn knob(node: u64) -> Knob {
        Knob {
            node,
            parameter: "rudiment.0".into(),
            label: "Frequency".into(),
            unit: "Hz".into(),
            minimum: 40.,
            maximum: 2000.,
            ..Knob::default()
        }
    }

    #[test]
    fn a_panel_survives_its_saved_form() {
        let panel = Panel {
            knobs: vec![
                Knob {
                    controller: Some(16),
                    slot: Some(7),
                    ..knob(7)
                },
                knob(9),
            ],
            a: Some(vec![100., 200.]),
            b: None,
            morph: 0.25,
            presets: vec![("Preset 1".into(), vec![440., 880.])],
            recalled: Some(0),
            pad: Some([1, 0]),
            seed: 4_000_000_000,
            layouts: vec![("Lead".into(), vec![1])],
            layout: 1,
            stay: 2.5,
            glide: 0.5,
            midi_in: "Desk".into(),
            dmx_to: "10.0.0.5".into(),
        };
        assert_eq!(Panel::read(&panel.write()), panel);
        assert_eq!(Panel::read(&Json::Null), Panel::default());
    }

    #[test]
    fn a_position_for_other_knobs_is_not_read() {
        // A list that does not match the knobs would move the wrong ones.
        let mut state = Panel {
            knobs: vec![knob(7)],
            a: Some(vec![100.]),
            ..Panel::default()
        }
        .write();
        state.set("b", Json::array([1., 2.]));
        // A layout and a pad that name a knob the panel does not have.
        state.set(
            "layouts",
            Json::Array(vec![
                Json::object()
                    .with("name", "Lead")
                    .with("knobs", Json::array([0_usize, 5, 0])),
            ]),
        );
        state.set("pad", Json::array([0_usize, 3]));
        state.set("layout", 9_usize);
        let panel = Panel::read(&state);
        assert_eq!(panel.a, Some(vec![100.]));
        assert_eq!(panel.b, None);
        assert_eq!(panel.layouts, [("Lead".to_owned(), vec![0])]);
        assert_eq!(panel.pad, None);
        assert_eq!(panel.layout, 0);
    }

    #[test]
    fn the_fader_moves_every_knob_between_a_and_b() {
        let panel = Panel {
            knobs: vec![knob(7), knob(9)],
            a: Some(vec![100., 1000.]),
            b: Some(vec![300., 500.]),
            ..Panel::default()
        };
        assert_eq!(panel.morphed(0.), Some(vec![100., 1000.]));
        assert_eq!(panel.morphed(0.5), Some(vec![200., 750.]));
        assert_eq!(panel.morphed(1.), Some(vec![300., 500.]));
        assert_eq!(Panel::default().morphed(0.5), None);
    }

    #[test]
    fn remembered_positions_follow_the_knobs_as_they_come_and_go() {
        let mut panel = Panel::default();
        panel.push(knob(7), 440.);
        panel.a = Some(vec![100.]);
        panel.presets.push(("Preset 1".into(), vec![200.]));
        // An empty knob joins, then gets a parameter that stands at 880.
        panel.push(
            Knob {
                label: "Mine".into(),
                renamed: true,
                controller: Some(3),
                ..Knob::default()
            },
            0.,
        );
        assert!(!panel.knobs[1].bound());
        panel.bind(1, knob(9), 880.);
        assert!(panel.knobs[1].bound());
        // The person's name and the knob's controller stay; the parameter's
        // unit and range arrive.
        assert_eq!(panel.knobs[1].label, "Mine");
        assert_eq!(panel.knobs[1].controller, Some(3));
        assert_eq!(panel.knobs[1].unit, "Hz");
        assert_eq!(panel.a, Some(vec![100., 880.]));
        assert_eq!(panel.presets[0].1, vec![200., 880.]);
        panel.remove(0);
        assert_eq!(panel.a, Some(vec![880.]));
        assert_eq!(panel.presets[0].1, vec![880.]);
        panel.remove(0);
        assert_eq!(panel, Panel::default());
    }

    #[test]
    fn only_the_first_knob_on_a_parameter_moves_it() {
        let node = Node {
            panel: Panel {
                knobs: vec![knob(7), knob(7), knob(9)],
                ..Panel::default()
            },
            values: vec![Some(100.), Some(100.), Some(300.)],
            ..Node::default()
        };
        assert_eq!(node.movable(), [true, false, true]);
        // One hold never names a parameter twice.
        assert_eq!(node.targets().0, [0, 2]);
        assert_eq!(held_values(&node, &[1., 2., 3.]), [1., 3.]);
    }

    #[test]
    fn the_panel_counts_the_height_its_rows_need() {
        let mut panel = Panel::default();
        for node in 1..=4 {
            panel.push(knob(node), 100.);
        }
        // Four knobs in one row of a body 460 wide: 4 x 96 and three gaps.
        assert_eq!(panel.height(460.), KNOB_ROW + 3. * BAR);
        // The pad does not fit beside them and starts a second row.
        panel.pad = Some([0, 1]);
        assert_eq!(panel.height(460.), KNOB_ROW + GAP + PAD_ROW + 3. * BAR);
        // A layout with two knobs leaves room for the pad in the same row.
        panel.layouts.push(("Lead".into(), vec![0, 1]));
        panel.layout = 1;
        assert_eq!(panel.height(460.), PAD_ROW + 3. * BAR);
        // A narrow body takes one thing a row.
        assert_eq!(
            panel.height(100.),
            2. * (KNOB_ROW + GAP) + PAD_ROW + 3. * BAR
        );
    }

    #[test]
    fn a_value_is_shown_with_its_unit() {
        assert_eq!(shown(440., "Hz"), "440 Hz");
        assert_eq!(shown(12.34, "dB"), "12.3 dB");
        assert_eq!(shown(0.5, ""), "0.50");
    }

    #[test]
    fn the_same_seed_gives_the_same_random_values() {
        let mut panel = Panel {
            knobs: vec![knob(7), knob(8), knob(9)],
            ..Panel::default()
        };
        let now = [100., 200., 300.];
        // The second knob has lost its target: it stays where it stands.
        let movable = [true, false, true];
        let first = panel.random(&now, &movable, 42);
        assert_eq!(first, panel.random(&now, &movable, 42));
        assert_ne!(first, panel.random(&now, &movable, 43));
        assert_eq!(first[1], 200.);
        assert!(first.iter().all(|value| (40. ..=2000.).contains(value)));
        assert_ne!(first[0], 100.);
        // A layout that shows one knob leaves the others alone.
        panel.layouts.push(("Lead".into(), vec![2]));
        panel.layout = 1;
        let lead = panel.random(&now, &movable, 42);
        assert_eq!(&lead[..2], &[100., 200.]);
        assert_ne!(lead[2], 300.);
    }

    #[test]
    fn layouts_and_the_pad_follow_a_removed_knob() {
        let mut panel = Panel::default();
        for node in [7, 8, 9] {
            panel.push(knob(node), 100.);
        }
        assert_eq!(panel.shown(), [0, 1, 2]);
        panel.layouts.push(("Lead".into(), vec![2, 0]));
        panel.layout = 1;
        panel.pad = Some([2, 1]);
        assert_eq!(panel.shown(), [2, 0]);
        // A new knob joins the layout on show.
        panel.push(knob(10), 100.);
        assert_eq!(panel.shown(), [2, 0, 3]);
        // The first knob goes: the others are counted one place down.
        panel.remove(0);
        assert_eq!(panel.shown(), [1, 2]);
        assert_eq!(panel.pad, Some([1, 0]));
        // A knob of the pad goes: the pad goes with it.
        panel.remove(0);
        assert_eq!(panel.pad, None);
        assert_eq!(panel.shown(), [0, 1]);
    }

    #[test]
    fn a_glide_starts_where_the_knobs_stand_and_ends_exactly_on_the_preset() {
        let (from, to) = ([100., 2000.], [300., 40.]);
        assert_eq!(glided(&from, &to, 0.), from);
        assert_eq!(glided(&from, &to, 0.5), [200., 1020.]);
        assert_eq!(glided(&from, &to, 1.), to);
        assert_eq!(glided(&from, &to, 7.), to);
        // Slow at the start: a tenth of the time is less than a tenth of
        // the way.
        assert!(glided(&from, &to, 0.1)[0] < 120.);
    }

    #[test]
    fn a_controller_message_gives_its_number_and_position() {
        assert_eq!(controller(&[0xB0, 16, 127]), Some((16, 1.)));
        assert_eq!(controller(&[0xB5, 7, 0]), Some((7, 0.)));
        assert_eq!(controller(&[0x90, 60, 100]), None);
        assert_eq!(controller(&[0xB0, 16]), None);
    }

    #[test]
    fn knobs_with_a_slot_fill_the_dmx_frame() {
        let panel = Panel {
            knobs: vec![
                Knob {
                    slot: Some(3),
                    ..knob(7)
                },
                knob(8),
                Knob {
                    slot: Some(1),
                    ..knob(9)
                },
            ],
            ..Panel::default()
        };
        // Lowest, no slot, highest.
        assert_eq!(
            panel.frame(&[Some(40.), Some(500.), Some(2000.)]),
            [255, 0, 0]
        );
        // The middle of the range is half of 255; a missing knob sends
        // nothing.
        assert_eq!(panel.frame(&[Some(1020.), None, None]), [0, 0, 128]);
        assert!(Panel::default().frame(&[]).is_empty());
    }
}
