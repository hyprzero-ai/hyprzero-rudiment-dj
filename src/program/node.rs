use super::{grid::Analysis, wave::Wave};
use hyprzero_rudiment_sdk::prelude::*;
use std::collections::BTreeMap;

pub(super) const DISPLAY_GRACE_TICKS: u8 = 3;

/// The live value with a deck's elapsed whole seconds.
pub(super) fn elapsed_id(node: &str) -> String {
    format!("elapsed-{node}")
}
/// The live value with a deck's remaining whole seconds.
pub(super) fn remaining_id(node: &str) -> String {
    format!("remaining-{node}")
}

/// What of a deck's runtime a person sees in its scene. The position, the
/// phase and the levels move on their own (`playhead`, `phase_beats`,
/// meters), and the sync's running correction is not shown: they never ask
/// for a drawing. Whether there is a position or a phase does.
fn visible(runtime: &Json) -> Json {
    let pick = |value: &Json, keys: &[&str]| {
        keys.iter().fold(Json::object(), |object, key| {
            object.with(key, value[*key].clone())
        })
    };
    let instance = &runtime["instance"];
    let performance = &runtime["performance"];
    Json::object()
        .with("instance", instance.is_null())
        .with("seconds", instance["seconds"].as_f64().is_some())
        .with(
            "state",
            pick(instance, &["ready", "playing", "issue", "sources"]),
        )
        .with("performance", performance.is_null())
        .with(
            "session",
            pick(
                performance,
                &["master", "enabled", "note", "grid", "offset_milliseconds"],
            ),
        )
        // The pitch shows hundredths of a percent.
        .with(
            "tempo",
            performance["tempo_ratio"]
                .as_f64()
                .map(|ratio| (ratio * 100_000.).round()),
        )
        .with("phase", performance["phase"]["beats"].as_f64().is_some())
        .with("playhead", pick(&runtime["playhead"], &["state", "play"]))
        .with("seek_preview", runtime["seek_preview"].clone())
        .with("transport_ready", runtime["transport_ready"].clone())
        .with("pending_transport", runtime["pending_transport"].clone())
        .with("error", runtime["error"].clone())
}

/// Native surface reads and SDK readers may miss a tick while a drawing is in flight.
pub(super) struct HoldSurface {
    pub(super) surface: Surface,
    missed: u8,
}

impl HoldSurface {
    pub(super) fn new(surface: Surface) -> Self {
        Self { surface, missed: 0 }
    }

    pub(super) fn absent(&mut self, readers: &[Surface]) -> bool {
        if readers.contains(&self.surface) {
            self.missed = 0;
        } else {
            self.missed = self.missed.saturating_add(1);
        }
        self.missed >= DISPLAY_GRACE_TICKS
    }
}

struct Gesture {
    owner: HoldSurface,
    parameter: String,
    nudge: Option<i8>,
    /// −/+ under the tempo fader: direction and repeats so far.
    step: Option<(i8, u32)>,
    value: f64,
    hold: Hold,
}

/// One −/+ step: a hundredth of a percent, a twentieth once held for a while.
const TEMPO_STEP: f64 = 0.0001;
const TEMPO_STEP_HELD: f64 = 0.0005;
const TEMPO_STEP_FAST_AFTER: u32 = 10;

pub(super) struct Node {
    pub view: View,
    pub project: Project,
    pub id: String,
    pub target: Json,
    pub values: BTreeMap<String, f64>,
    pub source: Json,
    source_base: Json,
    pub cues: Vec<Json>,
    pub runtime: Json,
    last_position: f64,
    queued_seek: Option<(Json, f64)>,
    /// A seek waiting for the audio graph to drop the loop it left.
    pub pending_seek: Option<f64>,
    pub wave: Wave,
    pub loop_in: Option<f64>,
    pub note: String,
    pub receipts: Vec<Json>,
    pub missed_refreshes: u8,
    pub wave_visible: bool,
    cue_hold: Option<(HoldSurface, Json)>,
    pub cue_taken_over: bool,
    pub(super) analysis: Analysis,
    gesture: Option<Gesture>,
    /// Which of decks A to D this is, read from the node's name once.
    pub letter: Option<usize>,
    letter_read: bool,
    /// The first of the loop lengths the loop bar shows.
    pub loop_window: usize,
    /// What the host read from the file of the track: its resource and the
    /// source's observation with its tags and whether it has a cover.
    described: Option<(String, Json)>,
    /// Play pressed while the deck was not ready yet (a track loading, the
    /// graph changing): when it was pressed and the last refusal. It starts
    /// as soon as the deck is ready.
    pub pending_play: Option<(std::time::Instant, String)>,
    /// A held nudge in SYNC: where it is held, its direction and when the
    /// offset last moved.
    sync_nudge: Option<(HoldSurface, i8, std::time::Instant)>,
    /// The whole elapsed and remaining seconds last set as live values.
    times_shown: Option<(f64, f64)>,
}

/// How far a held nudge moves a deck in SYNC: like bending it by 4 %.
const SYNC_NUDGE_MS_PER_SECOND: f64 = 40.;
/// The nudge parameter of a deck: a speed factor around 1.
const NUDGE_PARAMETER: usize = 3;
/// How long a Play waits for a deck that is getting ready.
const PENDING_PLAY: std::time::Duration = std::time::Duration::from_secs(10);

impl Node {
    pub fn open(view: &View) -> Result<Self> {
        let project = view
            .project
            .clone()
            .ok_or_else(|| Error::failed("Open a project"))?;
        let id = view.instance.clone();
        if id.is_empty() {
            return Err(Error::failed("Invalid DJ node"));
        }
        let mut node = Self {
            view: view.clone(),
            project,
            id,
            target: Json::Null,
            values: BTreeMap::new(),
            source: Json::Null,
            source_base: Json::Null,
            cues: vec![],
            runtime: Json::Null,
            last_position: 0.,
            queued_seek: None,
            pending_seek: None,
            wave: Wave::default(),
            loop_in: None,
            note: String::new(),
            receipts: vec![],
            missed_refreshes: 0,
            wave_visible: matches!(view.surface, Surface::Tile | Surface::Inspector),
            cue_hold: None,
            cue_taken_over: false,
            gesture: None,
            analysis: Analysis::default(),
            letter: None,
            letter_read: false,
            loop_window: super::deck::DEFAULT_LOOP_WINDOW,
            described: None,
            pending_play: None,
            sync_nudge: None,
            times_shown: None,
        };
        node.reload()?;
        Ok(node)
    }

    fn part(&self, part: Json) -> Result<Json> {
        self.part_at(part, 0)
    }

    fn part_at(&self, part: Json, offset: u64) -> Result<Json> {
        self.project.query(
            "rudiment-node",
            Json::object()
                .with("id", self.id.as_str())
                .with("part", part)
                .with("offset", offset)
                .with("limit", 32),
        )
    }

    pub fn reload(&mut self) -> Result<()> {
        let params = self.part(Json::object().with("type", "parameters"))?;
        self.target = Json::object()
            .with("base", params["base"].clone())
            .with("object", params["object"].clone())
            .with("object_revision", params["object_revision"].clone())
            .with("module", self.id.as_str());
        let mut values = BTreeMap::new();
        let mut page = params;
        loop {
            values.extend(
                page["value"]["items"]
                    .as_array()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|p| Some((p["id"].as_str()?.to_owned(), p["value"].as_f64()?))),
            );
            let Some(offset) = page["value"]["next_offset"].as_u64() else {
                break;
            };
            page = self.part_at(Json::object().with("type", "parameters"), offset)?;
            if page["base"] != self.target["base"] {
                return Err(Error::failed("DJ parameters changed while reading"));
            }
        }
        self.values = values;
        if self.view.id == "deck" {
            if !self.letter_read {
                let summary = self.part(Json::object().with("type", "summary"))?;
                self.letter = super::deck::deck_letter(summary["value"]["name"].as_str());
                self.letter_read = true;
            }
            let sources = self.part(Json::object().with("type", "sources"))?;
            let source = &sources["value"]["items"][0];
            if source["resource"] != self.source["resource"] {
                self.end_cue()?;
                self.wave
                    .release(&self.project, &self.target, self.id.as_str());
                self.wave = Wave::default();
                self.release_grid();
                self.loop_in = None;
                self.runtime = Json::Null;
                self.last_position = 0.;
                self.queued_seek = None;
                self.pending_seek = None;
                self.note.clear();
            } else if source["loop"] != self.source["loop"] {
                self.loop_in = None;
            }
            self.source = source.clone();
            self.wave.grid_bpm = self.grid()["bpm"].as_f64().filter(|bpm| *bpm > 0.);
            self.source_base = sources["base"].clone();
            self.cues.clear();
            if self.source["cues"].as_u64().unwrap_or(0) != 0 {
                let p = Json::object().with("type", "cues").with("slot", "track");
                let mut page = self.part(p.clone())?;
                loop {
                    self.cues
                        .extend_from_slice(page["value"]["items"].as_array().unwrap_or_default());
                    let Some(offset) = page["value"]["next_offset"].as_u64() else {
                        break;
                    };
                    page = self.project.query(
                        "rudiment-node",
                        Json::object()
                            .with("id", self.id.as_str())
                            .with("part", p.clone())
                            .with("offset", offset)
                            .with("limit", 32),
                    )?;
                }
            }
        }
        Ok(())
    }

    pub fn poll(&mut self, wave_visible: bool) -> Result<bool> {
        if self.view.id == "fx" {
            return Ok(false);
        }
        let mut changed = false;
        if self.analysis.waiting() {
            let note = self.note.clone();
            self.poll_grid();
            changed |= note != self.note || !self.analysis.waiting();
        }
        changed |= self.poll_receipts();
        changed |= self.advance_pending_play();
        self.advance_sync_nudge();
        let runtime = self.project.call("instanceRuntime", self.target.clone())?;
        // Position, phase and levels are live values HyprZero paints: only
        // what else a person sees asks for a drawing.
        changed |= visible(&self.runtime) != visible(&runtime);
        self.observe_runtime(runtime);
        if let Some(seconds) = self.pending_seek
            && !self.runtime["fence"].is_null()
            && self.source["loop"]["enabled"].as_bool() != Some(true)
        {
            self.pending_seek = None;
            let playing = self.playing();
            self.transport(
                Json::object()
                    .with("op", "seek")
                    .with("seconds", seconds)
                    .with("play", playing),
            )?;
            changed = true;
        }
        self.wave.grid_bpm = self.grid()["bpm"].as_f64().filter(|bpm| *bpm > 0.);
        if wave_visible {
            changed |= self.refresh_wave();
        }
        Ok(changed)
    }

    /// Fetch the waveform pages under the displayed head now. A seek calls it
    /// at once, so the new page arrives with the jump instead of a tick later.
    pub fn refresh_wave(&mut self) -> bool {
        if self.wave.error.is_some() {
            return false;
        }
        match self.wave.poll(
            &self.project,
            &self.target,
            &self.id,
            &self.source,
            self.display_position(),
            self.playing() && !self.seeking(),
        ) {
            Ok(changed) => changed,
            Err(error) => {
                self.wave
                    .release(&self.project, &self.target, self.id.as_str());
                self.wave.error = Some(error.to_string());
                true
            }
        }
    }

    pub fn begin_cue(&mut self, surface: Surface) -> Result<()> {
        if self.cue_hold.is_some() {
            return Ok(());
        }
        let ticket = self.project.call(
            "beginInstanceCuePreview",
            Json::object()
                .with("instance", self.target.clone())
                .with("fence", self.runtime["fence"].clone()),
        )?;
        let operation = Json::object()
            .with("epoch", self.target["base"]["epoch"].clone())
            .with("ticket", ticket);
        self.cue_hold = Some((HoldSurface::new(surface), operation));
        self.cue_taken_over = false;
        Ok(())
    }

    pub fn end_cue(&mut self) -> Result<()> {
        if let Some((_, operation)) = self.cue_hold.as_ref() {
            self.receipt("releaseInstanceOperation", operation)?;
            self.cue_hold = None;
        }
        self.cue_taken_over = false;
        Ok(())
    }

    pub fn cue_surface(&self) -> Option<Surface> {
        self.cue_hold.as_ref().map(|(owner, _)| owner.surface)
    }

    pub fn release_unobserved_holds(&mut self, readers: &[Surface]) {
        self.wave.release_unobserved_scrub(readers);
        if self
            .cue_hold
            .as_mut()
            .is_some_and(|(owner, _)| owner.absent(readers))
            && let Err(error) = self.end_cue()
        {
            self.note = error.to_string();
        }
        if self
            .gesture
            .as_mut()
            .is_some_and(|gesture| gesture.owner.absent(readers))
            && let Some(gesture) = self.gesture.take()
            && let Err(error) = gesture.hold.cancel()
        {
            self.note = error.to_string();
        }
        if self
            .sync_nudge
            .as_mut()
            .is_some_and(|(owner, _, _)| owner.absent(readers))
        {
            self.sync_nudge = None;
        }
    }

    /// A lost or revoked ticket has nothing left to poll or release. A transient
    /// refusal can be polled again without blocking the independent audio observations.
    fn receipt(&self, method: &str, operation: &Json) -> Result<Option<Json>> {
        match self.project.call(method, operation.clone()) {
            Err(error)
                if matches!(error.code.as_str(), "conflict" | "denied")
                    || error.message == "The project is closed" =>
            {
                Ok(None)
            }
            result => result.map(Some),
        }
    }

    pub fn poll_receipts(&mut self) -> bool {
        let mut changed = false;
        if let Some((_, operation)) = &self.cue_hold {
            match self.receipt("instanceOperation", operation) {
                Ok(None) => {
                    self.cue_hold = None;
                    self.cue_taken_over = false;
                    changed = true;
                }
                Ok(Some(outcome)) if outcome["status"].as_str() == Some("rejected") => {
                    self.note = outcome["message"]
                        .as_str()
                        .unwrap_or("Cue preview refused")
                        .to_owned();
                    if let Err(error) = self.end_cue() {
                        self.note = error.to_string();
                    }
                    changed = true;
                }
                Err(error) => {
                    self.note = error.to_string();
                }
                _ => {}
            }
        }
        for index in (0..self.receipts.len()).rev() {
            let receipt = &self.receipts[index];
            match self.receipt("instanceOperation", receipt) {
                Ok(Some(outcome)) if outcome["status"].as_str() == Some("pending") => continue,
                Ok(Some(outcome)) => {
                    if let Err(error) = self.receipt("releaseInstanceOperation", receipt) {
                        self.note = error.to_string();
                        continue;
                    }
                    if let Some(reason) = outcome["message"].as_str() {
                        self.note = reason.to_owned();
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    self.note = error.to_string();
                    continue;
                }
            }
            if self
                .queued_seek
                .as_ref()
                .is_some_and(|(seek, _)| seek == receipt)
            {
                self.queued_seek = None;
            }
            self.receipts.swap_remove(index);
            changed = true;
        }
        changed
    }

    /// Release display subscriptions when the last reader leaves. An ordinary
    /// Play or Pause has its own receipt and is allowed to finish first.
    pub fn close_display(&mut self) {
        let _ = self.end_cue();
        self.gesture.take();
        self.release_grid();
        if self.view.id == "deck" && !self.source["resource"].is_null() {
            self.wave
                .release(&self.project, &self.target, self.id.as_str());
        }
    }

    pub fn transport(&mut self, command: Json) -> Result<()> {
        let current = self.project.call("instanceRuntime", self.target.clone())?;
        if current["fence"].is_null() {
            return Err(Error::failed(
                current["error"].as_str().unwrap_or("Audio is not ready"),
            ));
        }
        let ticket = self.project.call(
            "instanceTransport",
            Json::object()
                .with("instance", self.target.clone())
                .with("fence", current["fence"].clone())
                .with("command", command.clone()),
        )?;
        let receipt = Json::object()
            .with("epoch", self.target["base"]["epoch"].clone())
            .with("ticket", ticket);
        if command["op"].as_str() == Some("seek")
            && let Some(seconds) = command["seconds"].as_f64()
        {
            // With SYNC the host moves a playing seek into phase. Show its
            // destination from the first frame, not the clicked point.
            let after = self
                .project
                .call("instanceRuntime", self.target.clone())
                .ok();
            let destination = after
                .as_ref()
                .and_then(|r| r["seek_preview"]["seconds"].as_f64())
                .unwrap_or(seconds);
            if let Some(after) = after {
                self.observe_runtime(after);
            }
            self.queued_seek = Some((receipt.clone(), destination));
        }
        self.receipts.push(receipt);
        Ok(())
    }

    /// The host's playhead stays steady while an edit republishes the graph
    /// or a seek prepares; a host without it reports the instance alone.
    pub fn observe_runtime(&mut self, runtime: Json) {
        let head = &runtime["playhead"];
        let delivered = if head["state"].as_str() == Some("seeking") {
            None
        } else {
            head["seconds"].as_f64()
        };
        if let Some(position) = delivered.or_else(|| runtime["instance"]["seconds"].as_f64()) {
            self.last_position = position;
        }
        // Kept for the track, so it does not flicker while the graph
        // republishes and the instance is briefly missing.
        if let Some(resource) = self.source["resource"].as_str()
            && let Some(source) = runtime["instance"]["sources"]
                .as_array()
                .unwrap_or_default()
                .iter()
                .find(|source| source["slot"].as_str() == Some("track"))
            && (!source["tags"].is_null() || source["cover"].as_bool() == Some(true))
        {
            self.described = Some((resource.to_owned(), source.clone()));
        }
        self.runtime = runtime;
    }

    /// What the host read from the file of the current track, if anything.
    pub fn described(&self) -> Option<&Json> {
        let (resource, source) = self.described.as_ref()?;
        (self.source["resource"].as_str() == Some(resource.as_str())).then_some(source)
    }

    pub fn position(&self) -> f64 {
        self.last_position
    }

    /// The live values of the deck's clock: elapsed and remaining whole
    /// seconds, set when one of them changes. The labels bound to them
    /// repaint; no view is drawn.
    pub fn publish_times(&mut self, hypr: &Hypr) {
        let position = self
            .wave
            .scrub_position()
            .unwrap_or_else(|| self.display_position());
        let (elapsed, remaining, _) = super::deck::times(position, self.duration());
        if self.times_shown == Some((elapsed, remaining)) {
            return;
        }
        self.times_shown = Some((elapsed, remaining));
        for (id, seconds) in [
            (elapsed_id(self.id.as_str()), elapsed),
            (remaining_id(self.id.as_str()), remaining),
        ] {
            if let Err(error) = hypr.set_live(&id, seconds) {
                hypr.log(&error.to_string());
            }
        }
    }

    fn seek_position(&self) -> Option<f64> {
        let head = &self.runtime["playhead"];
        self.queued_seek
            .as_ref()
            .map(|(_, position)| *position)
            .or_else(|| {
                (head["state"].as_str() == Some("seeking"))
                    .then(|| head["seconds"].as_f64())
                    .flatten()
            })
            .or_else(|| self.runtime["seek_preview"]["seconds"].as_f64())
    }

    pub fn display_position(&self) -> f64 {
        self.seek_position().unwrap_or_else(|| self.position())
    }

    pub fn seeking(&self) -> bool {
        self.seek_position().is_some()
    }
    /// Playing now, or playing on once a seek lands.
    pub fn playing(&self) -> bool {
        self.runtime["playhead"]["play"]
            .as_bool()
            .or_else(|| self.runtime["instance"]["playing"].as_bool())
            .unwrap_or(false)
    }
    pub fn duration(&self) -> f64 {
        self.source["info"]["duration_seconds"]
            .as_f64()
            .unwrap_or(self.wave.duration)
    }
    /// Authored corrections take precedence over the audio owner's detected grid.
    pub fn grid(&self) -> &Json {
        if !self.source["grid"].is_null() {
            &self.source["grid"]
        } else if !self.runtime["instance"].is_null()
            && !self.runtime["performance"]["grid"].is_null()
        {
            &self.runtime["performance"]["grid"]
        } else {
            self.analysis.suggestion().unwrap_or(&Json::Null)
        }
    }
    pub fn value(&self, id: &str, default: f64) -> f64 {
        if let Some(gesture) = &self.gesture
            && gesture.parameter == id
        {
            return gesture.value;
        }
        if id == "speed"
            && let Some(value) = self.runtime["performance"]["tempo_ratio"].as_f64()
        {
            return value;
        }
        self.values.get(id).copied().unwrap_or(default)
    }

    pub fn edit_source(&self, label: &str, edit: Json) -> Result<()> {
        // Derived values and field edits belong to the source revision the person saw.
        // A newer bind or correction must reject this edit even before ProjectChanged arrives.
        let target = Json::object()
            .with("type", "object")
            .with("id", self.target["object"].clone());
        let command = Json::object()
            .with("type", "command")
            .with("target", target)
            .with("command", "edit-rudiment-node")
            .with(
                "arguments",
                Json::object()
                    .with("id", self.id.as_str())
                    .with("edit", edit.with("slot", "track")),
            );
        let prepared = self.project.call(
            "prepare",
            Json::object()
                .with("base", self.source_base.clone())
                .with("label", label)
                .with("edits", Json::array([command])),
        )?;
        self.project.call(
            "apply",
            Json::object().with("ticket", prepared["ticket"].clone()),
        )?;
        Ok(())
    }

    /// All three surfaces use the same live gesture. The release writes one history entry.
    pub fn parameter(
        &mut self,
        surface: Surface,
        id: &str,
        index: usize,
        input: &Input,
    ) -> Result<bool> {
        let value = match input {
            Input::Change(v) | Input::Commit(v) => *v,
            Input::Toggle(on) => {
                self.commit_parameter(id, if *on { 1. } else { 0. })?;
                return Ok(true);
            }
            Input::Cancel => {
                if self.gesture.as_ref().is_some_and(|g| {
                    g.owner.surface == surface && g.parameter == id && g.nudge.is_none()
                }) {
                    self.gesture.take();
                    self.reload()?;
                    return Ok(true);
                }
                return Ok(false);
            }
            _ => return Ok(false),
        };
        if self
            .gesture
            .as_ref()
            .is_some_and(|g| g.owner.surface != surface)
        {
            return Err(Error::failed("A DJ control is held on another surface"));
        }
        if id == "speed" && matches!(input, Input::Commit(_)) && self.values.get(id) == Some(&value)
        {
            self.gesture.take();
            let current = self.project.call("instanceRuntime", self.target.clone())?;
            if current["performance"]["tempo_ratio"]
                .as_f64()
                .is_some_and(|actual| actual != value)
            {
                // SYNC can hold a live ratio that differs from the saved one.
                self.transport(
                    Json::object()
                        .with("op", "set_tempo_ratio")
                        .with("ratio", value),
                )?;
            }
            return Ok(true);
        }
        if self
            .gesture
            .as_ref()
            .is_none_or(|gesture| gesture.parameter != id || gesture.nudge.is_some())
        {
            self.gesture.take();
            self.gesture = Some(Gesture {
                owner: HoldSurface::new(surface),
                parameter: id.into(),
                nudge: None,
                step: None,
                value,
                hold: self.hold_parameter(index)?,
            });
        }
        let held = self.gesture.as_mut().expect("active gesture");
        held.owner.missed = 0;
        if let Err(error) = held.hold.set(&[value]) {
            self.gesture.take();
            return Err(error);
        }
        held.value = value;
        if !matches!(input, Input::Change(_)) {
            let held = self.gesture.take().expect("active gesture");
            held.hold.commit(&format!("DJ: {id}"))?;
            self.values.insert(id.into(), value);
        }
        Ok(true)
    }

    fn commit_parameter(&mut self, id: &str, value: f64) -> Result<()> {
        self.project.edit(
            &format!("DJ: {id}"),
            vec![(
                "set-rudiment-parameter",
                Json::object()
                    .with("id", self.id.as_str())
                    .with("parameter", id)
                    .with("value", value),
            )],
        )?;
        self.values.insert(id.into(), value);
        Ok(())
    }

    fn hold_parameter(&self, index: usize) -> Result<Hold> {
        self.project.hold(vec![(
            Some(node_selection(self.id.as_str())),
            &format!("rudiment.{index}"),
        )])
    }

    /// A free deck bends its speed only while held. A synced deck nudges the shared offset.
    pub(super) fn nudge(&mut self, surface: Surface, direction: i8, input: &Input) -> Result<bool> {
        match input {
            Input::Toggle(false) | Input::Cancel => {
                if self
                    .sync_nudge
                    .as_ref()
                    .is_some_and(|(owner, held, _)| owner.surface == surface && *held == direction)
                {
                    self.sync_nudge = None;
                }
                if self
                    .gesture
                    .as_ref()
                    .is_some_and(|g| g.owner.surface == surface && g.nudge == Some(direction))
                {
                    self.gesture.take().expect("held nudge").hold.cancel()?;
                }
                return Ok(true);
            }
            Input::Toggle(true) | Input::Click => {}
            _ => return Ok(false),
        }
        let runtime = self.project.call("instanceRuntime", self.target.clone())?;
        if runtime["performance"]["enabled"].as_bool() == Some(true) {
            // In SYNC the deck keeps the master's beat: a nudge moves its
            // offset instead, a step for a tap and on while held, and SYNC
            // keeps the new offset.
            self.transport(
                Json::object()
                    .with("op", "adjust_sync_offset")
                    .with("milliseconds", -2. * f64::from(direction)),
            )?;
            if matches!(input, Input::Toggle(true)) {
                self.sync_nudge = Some((
                    HoldSurface::new(surface),
                    direction,
                    std::time::Instant::now(),
                ));
            }
        } else if matches!(input, Input::Toggle(true)) {
            if self
                .gesture
                .as_ref()
                .is_some_and(|g| g.owner.surface != surface)
            {
                return Err(Error::failed("A DJ control is held on another surface"));
            }
            self.gesture.take();
            // A bend on top of the tempo: the tempo fader, the tempo the deck
            // reports and the tempo it leads the project with stay as they are.
            let value = 1. + f64::from(direction) * 0.04;
            let hold = self.hold_parameter(NUDGE_PARAMETER)?;
            hold.set(&[value])?;
            self.gesture = Some(Gesture {
                owner: HoldSurface::new(surface),
                parameter: "nudge".into(),
                nudge: Some(direction),
                step: None,
                value,
                hold,
            });
        }
        Ok(true)
    }
}

impl Node {
    /// Play while the deck could not take it yet. A deck that is getting
    /// ready (a track loading, the graph changing) starts once it is; a deck
    /// that cannot play its track says why.
    pub(super) fn wait_to_play(&mut self, refusal: String) {
        let runtime = self.project.call("instanceRuntime", self.target.clone());
        if let Some(issue) = runtime.as_ref().ok().and_then(Self::issue) {
            self.note = issue;
            return;
        }
        self.pending_play = Some((std::time::Instant::now(), refusal));
        self.note = "Starts as soon as the deck is ready…".into();
    }

    /// What keeps the deck's audio from playing, as the host reports it.
    fn issue(runtime: &Json) -> Option<String> {
        runtime["instance"]["issue"].as_str().map(str::to_owned)
    }

    fn advance_pending_play(&mut self) -> bool {
        let Some((since, _)) = &self.pending_play else {
            return false;
        };
        let since = *since;
        let Ok(runtime) = self.project.call("instanceRuntime", self.target.clone()) else {
            return false;
        };
        if let Some(issue) = Self::issue(&runtime) {
            self.pending_play = None;
            self.note = issue;
            return true;
        }
        if since.elapsed() > PENDING_PLAY {
            let (_, refusal) = self.pending_play.take().expect("pending Play");
            self.note = refusal;
            return true;
        }
        if runtime["transport_ready"].as_bool() != Some(true) {
            return false;
        }
        match self.transport(Json::object().with("op", "play")) {
            Ok(()) => {
                self.pending_play = None;
                self.note.clear();
                true
            }
            // Still changing: try again on the next tick.
            Err(error) => {
                if let Some((_, refusal)) = &mut self.pending_play {
                    *refusal = error.to_string();
                }
                false
            }
        }
    }

    fn advance_sync_nudge(&mut self) {
        let Some((_, direction, since)) = &mut self.sync_nudge else {
            return;
        };
        let now = std::time::Instant::now();
        // Display ticks come every 120 ms; a late one moves the deck no
        // further than a quarter second of holding does.
        let seconds = (now - *since).as_secs_f64().min(0.25);
        let milliseconds = seconds * SYNC_NUDGE_MS_PER_SECOND;
        if milliseconds < 0.5 {
            return;
        }
        *since = now;
        let direction = *direction;
        let moved = self.transport(
            Json::object()
                .with("op", "adjust_sync_offset")
                .with("milliseconds", -milliseconds * f64::from(direction)),
        );
        if let Err(error) = moved {
            self.sync_nudge = None;
            self.note = error.to_string();
        }
    }

    /// −/+ under the tempo fader change the deck's tempo for good: one step on
    /// the press and one on each repeat while held, live during the hold and
    /// one history entry on release, like a fader drag. Within the fader's
    /// range, never pulling an outside value back into it.
    pub(super) fn step_tempo(
        &mut self,
        surface: Surface,
        direction: i8,
        input: &Input,
        range: (f64, f64),
    ) -> Result<bool> {
        let ours =
            |g: &Gesture| g.owner.surface == surface && g.step.is_some_and(|s| s.0 == direction);
        match input {
            Input::Toggle(true) => {
                if self
                    .gesture
                    .as_ref()
                    .is_some_and(|g| g.owner.surface != surface)
                {
                    return Err(Error::failed("A DJ control is held on another surface"));
                }
                if let Some(old) = self.gesture.take() {
                    old.hold.cancel()?;
                }
                let value = self.value("speed", 1.);
                let hold = self.hold_parameter(0)?;
                self.gesture = Some(Gesture {
                    owner: HoldSurface::new(surface),
                    parameter: "speed".into(),
                    nudge: None,
                    step: Some((direction, 0)),
                    value,
                    hold,
                });
                self.apply_tempo_step(range)
            }
            Input::Click if self.gesture.as_ref().is_some_and(ours) => self.apply_tempo_step(range),
            Input::Click => {
                // Accessibility activation: one committed step.
                let value = tempo_step(self.value("speed", 1.), direction, 0, range);
                self.commit_parameter("speed", value)?;
                Ok(true)
            }
            Input::Toggle(false) | Input::Cancel => {
                if self.gesture.as_ref().is_some_and(ours) {
                    let held = self.gesture.take().expect("held tempo step");
                    held.hold.commit("DJ: speed")?;
                    self.values.insert("speed".into(), held.value);
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn apply_tempo_step(&mut self, range: (f64, f64)) -> Result<bool> {
        let held = self.gesture.as_mut().expect("held tempo step");
        let (direction, repeats) = held.step.expect("tempo step gesture");
        let value = tempo_step(held.value, direction, repeats, range);
        held.owner.missed = 0;
        if let Err(error) = held.hold.set(&[value]) {
            self.gesture.take();
            return Err(error);
        }
        held.value = value;
        held.step = Some((direction, repeats.saturating_add(1)));
        Ok(true)
    }

    pub fn request_grid(&mut self) -> Result<()> {
        if self.source["resource"].as_str().is_none() {
            return Err(Error::failed("Load a track first"));
        }
        if !self.analysis.waiting() {
            self.analysis = Analysis::Pending;
            self.poll_grid();
        }
        Ok(())
    }

    fn grid_scope(&self) -> Json {
        Json::object()
            .with("epoch", self.target["base"]["epoch"].clone())
            .with("view", format!("dj-{}-grid", self.id))
    }

    pub(super) fn release_grid(&mut self) {
        if self.analysis.waiting() {
            let _ = self
                .project
                .module("ferment.media", "releaseBeatGrid", self.grid_scope());
        }
        self.analysis = Analysis::Idle;
    }

    fn poll_grid(&mut self) {
        let scope = self.grid_scope();
        let reply = self.project.module(
            "ferment.media",
            "beatGrid",
            scope
                .clone()
                .with("resource", self.source["resource"].clone())
                .with("offset", 0)
                .with("limit", 1),
        );
        self.note = self.analysis.receive(reply);
        if !self.analysis.waiting()
            && let Err(error) = self
                .project
                .module("ferment.media", "releaseBeatGrid", scope)
        {
            self.note = format!("{} · {error}", self.note);
        }
    }
}

/// The tempo after one −/+ step from `value`.
fn tempo_step(value: f64, direction: i8, repeats: u32, (low, high): (f64, f64)) -> f64 {
    let step = if repeats < TEMPO_STEP_FAST_AFTER {
        TEMPO_STEP
    } else {
        TEMPO_STEP_HELD
    };
    let next = value + f64::from(direction) * step;
    // Round to whole hundredths of a percent, as the fader steps.
    let next = (next / TEMPO_STEP).round() * TEMPO_STEP;
    next.clamp(low.min(value), high.max(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_keeps_reading_while_an_inspector_hold_expires() {
        let mut inspector = HoldSurface::new(Surface::Inspector);
        assert!(!inspector.absent(&[Surface::Tile]));
        assert!(!inspector.absent(&[Surface::Inspector, Surface::Tile]));
        assert!(!inspector.absent(&[Surface::Tile]));
        assert!(!inspector.absent(&[Surface::Tile]));
        assert!(inspector.absent(&[Surface::Tile]));
    }
}
