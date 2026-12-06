//! A Rudiment as a native program: the author's side of [`crate::ffi`].
use crate::{
    ffi,
    json::Json,
    ui::{Input, Surface, Ui},
};
use std::{ffi::c_void, fmt, path::PathBuf, sync::OnceLock};

static NULL: Json = Json::Null;

/// A refusal from HyprZero or from the Rudiment itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// HyprZero's error code in lower case, such as `conflict` or `unavailable`.
    pub code: String,
    pub message: String,
}
impl Error {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
    /// The Rudiment could not do what was asked.
    pub fn failed(message: impl Into<String>) -> Self {
        Self::new("failed", message)
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::failed(error.to_string())
    }
}
pub type Result<T> = std::result::Result<T, Error>;

/// HyprZero, as the Rudiment sees it. Cheap to copy. Use it from the package
/// thread and from threads the Rudiment starts, never from an audio callback.
/// Host calls through a retained handle return an error after the program stops.
#[derive(Clone)]
pub struct Hypr {
    host: ffi::Host,
    information: std::sync::Arc<OnceLock<Json>>,
}
// SAFETY: the host table is immutable and HyprZero accepts `call` from any
// package thread through a permanent host gate. Stopped programs are refused.
unsafe impl Send for Hypr {}
// SAFETY: as above; `call` takes no exclusive state on the package's side.
unsafe impl Sync for Hypr {}

unsafe extern "C" fn collect(context: *mut c_void, reply: ffi::Slice) {
    // SAFETY: `context` is the `Vec<u8>` owned by the caller of `call`, and
    // the reply bytes are valid for this invocation.
    unsafe { (*context.cast::<Vec<u8>>()).extend_from_slice(reply.bytes()) }
}

impl Hypr {
    /// One raw request. Most code uses [`Hypr::call`] or [`Project`].
    pub fn request(&self, request: &Json) -> Result<Json> {
        let call = self
            .host
            .call
            .ok_or_else(|| Error::new("unavailable", "HyprZero offers no calls"))?;
        let text = request.to_string();
        let mut reply = Vec::<u8>::new();
        // SAFETY: the table came from HyprZero and is valid for the process lifetime; the
        // request and the reply buffer outlive this call.
        let status = unsafe {
            call(
                self.host.context,
                ffi::Slice::new(text.as_bytes()),
                collect,
                (&raw mut reply).cast(),
            )
        };
        if status != ffi::OK {
            return Err(Error::new("unavailable", "HyprZero refused the request"));
        }
        let reply = std::str::from_utf8(&reply)
            .map_err(|_| Error::new("protocol", "HyprZero replied with invalid text"))
            .and_then(|text| Json::parse(text).map_err(|e| Error::new("protocol", e)))?;
        match reply.get("error") {
            Some(error) => Err(Error::new(
                error["code"].as_str().unwrap_or("failed"),
                error["message"].as_str().unwrap_or("Request failed"),
            )),
            None => Ok(reply["result"].clone()),
        }
    }

    /// Call any operation of the HyprZero SDK: the same modules, methods and
    /// arguments that Python, TypeScript and the agent use.
    pub fn call(
        &self,
        session: Option<&str>,
        module: &str,
        method: &str,
        arguments: Json,
    ) -> Result<Json> {
        self.request(
            &Json::object()
                .with("kind", "sdk")
                .with("session", session)
                .with("module", module)
                .with("method", method)
                .with("arguments", arguments),
        )
    }

    /// Ask HyprZero to draw a view again, when its content changed for a
    /// reason other than the person's input: a timer, an event, a result.
    pub fn redraw(&self, view: &View) {
        let _ = self.request(
            &Json::object()
                .with("kind", "redraw")
                .with("view", view.id.as_str())
                .with("instance", view.instance.as_str()),
        );
    }

    /// Invalidate this instance's cached surfaces and return the surfaces read
    /// since the previous refresh. A hidden view is drawn again on its next
    /// native or SDK read. Stop your display timer when this returns empty.
    pub fn refresh_views(&self, view: &View) -> Result<Vec<Surface>> {
        self.refresh_views_if(view, true)
    }

    /// Observe recent readers. When the visible values are unchanged, retain
    /// their cached scenes. Hidden surfaces refresh on the next read.
    pub fn refresh_views_if(&self, view: &View, changed: bool) -> Result<Vec<Surface>> {
        let reply = self.request(
            &Json::object()
                .with("kind", "refresh_views")
                .with("changed", changed)
                .with(
                    "session",
                    view.project
                        .as_ref()
                        .map_or(Json::Null, |p| p.session.as_str().into()),
                )
                .with("view", view.id.as_str())
                .with("instance", view.instance.as_str()),
        )?;
        let surfaces = reply
            .as_array()
            .ok_or_else(|| Error::new("protocol", "Expected view surfaces"))?;
        Ok(surfaces
            .iter()
            .filter_map(|surface| match surface.as_str()? {
                "node" => Some(Surface::Node),
                "tile" => Some(Surface::Tile),
                "inspector" => Some(Surface::Inspector),
                "panel" => Some(Surface::Panel),
                _ => None,
            })
            .collect())
    }

    /// HyprZero outside any project: ticks and the menu bar.
    pub fn app(&self) -> App {
        App { hypr: self.clone() }
    }

    /// Write a line to HyprZero's journal.
    pub fn log(&self, message: &str) {
        let _ = self.request(&Json::object().with("kind", "log").with("message", message));
    }

    fn information(&self) -> Result<&Json> {
        if let Some(information) = self.information.get() {
            return Ok(information);
        }
        let information = self.request(&Json::object().with("kind", "information"))?;
        Ok(self.information.get_or_init(|| information))
    }

    /// The package's own folder. It exists and survives updates of the package.
    /// A convenient default place for its files, not a limit on where it may write.
    pub fn data_dir(&self) -> Result<PathBuf> {
        self.information()?["data_dir"]
            .as_str()
            .map(PathBuf::from)
            .ok_or_else(|| Error::new("protocol", "HyprZero named no data folder"))
    }
}

/// One open project window.
#[derive(Clone)]
pub struct Project {
    hypr: Hypr,
    session: String,
}
/// Two values are equal when they name the same open project window.
impl PartialEq for Project {
    fn eq(&self, other: &Self) -> bool {
        self.session == other.session
    }
}
impl Project {
    /// Call a method of `ferment.project`.
    pub fn call(&self, method: &str, arguments: Json) -> Result<Json> {
        self.module("ferment.project", method, arguments)
    }
    /// Call a method of another module of this project, such as `ferment.media`.
    pub fn module(&self, module: &str, method: &str, arguments: Json) -> Result<Json> {
        self.hypr
            .call(Some(&self.session), module, method, arguments)
    }
    pub fn status(&self) -> Result<Json> {
        self.call("status", Json::object())
    }
    /// Run a query of the root object's model, such as `inspect-parameters`.
    /// The answer is in `value`, whole: HyprZero sends a value larger than
    /// about 48 KiB as pages of text, and they are put together here.
    pub fn query(&self, query: &str, arguments: Json) -> Result<Json> {
        // The project may change between two pages; the read then starts
        // again from the new state.
        let mut changed = None;
        for _ in 0..4 {
            match self.query_once(query, &arguments) {
                Err(error) if error.code == "conflict" => changed = Some(error),
                done => return done,
            }
        }
        Err(changed.unwrap_or_else(|| Error::failed("The project kept changing")))
    }

    fn query_once(&self, query: &str, arguments: &Json) -> Result<Json> {
        let status = self.status()?;
        let read = |page: Option<Json>| {
            let mut request = Json::object()
                .with("base", status["current"].clone())
                .with("object", status["root"].clone())
                .with("query", query)
                .with("arguments", arguments.clone());
            if let Some(page) = page {
                request.set("page", page);
            }
            self.call("read", request)
        };
        let mut reply = read(None)?;
        if reply["fragment"].is_null() {
            return Ok(reply);
        }
        let mut text = String::new();
        let mut fragment = reply["fragment"].clone();
        loop {
            text.push_str(
                fragment["text"]
                    .as_str()
                    .ok_or_else(|| Error::new("protocol", "A page of the answer has no text"))?,
            );
            let Some(next) = fragment["next_offset"].as_u64() else {
                break;
            };
            // A page that does not move on would never end.
            if fragment["offset"].as_u64().is_some_and(|at| next <= at) {
                return Err(Error::new(
                    "protocol",
                    "A page of the answer does not advance",
                ));
            }
            let page = Json::object()
                .with("pointer", "")
                .with("offset", next)
                .with("etag", fragment["etag"].clone());
            fragment = read(Some(page))?["fragment"].clone();
        }
        let value = Json::parse(&text).map_err(|error| Error::new("protocol", error))?;
        reply.set("value", value);
        reply.set("fragment", Json::Null);
        Ok(reply)
    }
    /// Apply model commands to the root object as one step of the shared Undo.
    /// Each item is `(command, arguments)`. Returns the reply of `apply`.
    pub fn edit(&self, label: &str, commands: Vec<(&str, Json)>) -> Result<Json> {
        let status = self.status()?;
        let target = Json::object()
            .with("type", "object")
            .with("id", status["root"].clone());
        let edits = commands
            .into_iter()
            .map(|(command, arguments)| {
                Json::object()
                    .with("type", "command")
                    .with("target", target.clone())
                    .with("command", command)
                    .with("arguments", arguments)
            })
            .collect::<Vec<_>>();
        let prepared = self.call(
            "prepare",
            Json::object()
                .with("label", label)
                .with("base", status["current"].clone())
                .with("edits", Json::Array(edits)),
        )?;
        self.call(
            "apply",
            Json::object().with("ticket", prepared["ticket"].clone()),
        )
    }
    /// Send an action to the audio processor of one of this Rudiment's nodes:
    /// a trigger, or the steps of a hold. `node` is the node's ID, which a
    /// view of that node has as `view.instance`; `action` is an action the
    /// node's module declares in the manifest. The processor receives it in
    /// the audio thread at the start of its next block. Nothing is added to
    /// the project's Undo.
    pub fn action(
        &self,
        node: &str,
        action: &str,
        phase: Phase,
        position: [f64; 2],
    ) -> Result<Json> {
        // The action is addressed to the graph as it is now.
        let now = self.query("overview", Json::object())?;
        self.call(
            "rudimentAction",
            Json::object()
                .with("epoch", now["base"]["epoch"].clone())
                .with("object", now["object"].clone())
                .with("object_revision", now["object_revision"].clone())
                .with("module", node)
                .with("action", action)
                .with("phase", phase.name())
                .with("position", Json::array(position)),
        )
    }
}

/// What the Inspector would show a person: one node of the graph. Pass it
/// to [`Project::parameters`] and [`Project::hold`].
pub fn node_selection(id: u64) -> Json {
    Json::object().with("selection", "single").with(
        "entities",
        Json::object()
            .with("kind", "module")
            .with("id", id.to_string()),
    )
}

impl Project {
    /// The parameters the Inspector shows for a selection, with their IDs,
    /// labels, kinds and ranges, 32 to a page. `None` reads the composition's
    /// own parameters, such as tempo. The reply's `value` holds
    /// `inspection.parameters` and `next_offset`.
    pub fn parameters(&self, selection: Option<Json>, offset: usize) -> Result<Json> {
        let mut arguments = Json::object().with("offset", offset);
        if let Some(selection) = selection {
            arguments = arguments.with("selection", selection);
        }
        self.query("inspect-parameters", arguments)
    }
    fn targets(targets: Vec<(Option<Json>, &str)>) -> Json {
        Json::Array(
            targets
                .into_iter()
                .map(|(selection, parameter)| {
                    let target = Json::object().with("parameter", parameter);
                    match selection {
                        Some(selection) => target.with("selection", selection),
                        None => target,
                    }
                })
                .collect(),
        )
    }
    /// One numeric parameter as a person sees it: `label`, `unit`,
    /// `minimum`, `maximum`, `step`, the current `value`, and `live`, which
    /// says whether sound and picture follow it while it is held.
    pub fn parameter(&self, selection: Option<Json>, parameter: &str) -> Result<Json> {
        let read = self.read_parameters(vec![(selection, parameter)])?;
        Ok(read[0].clone())
    }
    /// Up to 64 numeric parameters at once, each described as
    /// [`Project::parameter`] does, in the order asked. One missing target
    /// fails the whole read.
    pub fn read_parameters(&self, targets: Vec<(Option<Json>, &str)>) -> Result<Json> {
        let status = self.status()?;
        let read = self.call(
            "parameterGesture",
            Json::object()
                .with("epoch", status["current"]["epoch"].clone())
                .with(
                    "request",
                    Json::object()
                        .with("action", "read")
                        .with("object", status["root"].clone())
                        .with("targets", Self::targets(targets)),
                ),
        )?;
        Ok(read["parameters"].clone())
    }
    /// Take hold of numeric parameters to move them the way a held Inspector
    /// control does: sound and picture follow every value at once, and the
    /// whole movement is one step of Undo when it is committed. Each target
    /// is a selection (or `None` for the composition) and a parameter ID
    /// from [`Project::parameters`]. Up to 64 parameters in one hold.
    pub fn hold(&self, targets: Vec<(Option<Json>, &str)>) -> Result<Hold> {
        let status = self.status()?;
        let epoch = status["current"]["epoch"].clone();
        let opened = self.call(
            "parameterGesture",
            Json::object().with("epoch", epoch.clone()).with(
                "request",
                Json::object()
                    .with("action", "begin")
                    .with("object", status["root"].clone())
                    .with("targets", Self::targets(targets)),
            ),
        )?;
        Ok(Hold {
            project: self.clone(),
            epoch,
            gesture: opened["gesture"].clone(),
            parameters: opened["parameters"].clone(),
            open: true,
        })
    }
}

/// Parameters held for a live movement. Dropping the value without a commit
/// puts every parameter back where it was.
pub struct Hold {
    project: Project,
    epoch: Json,
    gesture: Json,
    parameters: Json,
    open: bool,
}
impl Hold {
    /// The held parameters in the order they were asked for: `parameter`,
    /// `label`, `unit`, `minimum`, `maximum`, `step`, the starting `value`,
    /// and `live`, which is false when the engines cannot follow one.
    pub fn parameters(&self) -> &Json {
        &self.parameters
    }
    fn send(&self, request: Json) -> Result<Json> {
        self.project.call(
            "parameterGesture",
            Json::object()
                .with("epoch", self.epoch.clone())
                .with("request", request.with("gesture", self.gesture.clone())),
        )
    }
    /// Move every held parameter: one value for each, in order. A value is
    /// brought into the parameter's range and onto its step. Nothing is
    /// written to the project.
    pub fn set(&self, values: &[f64]) -> Result<()> {
        self.send(
            Json::object()
                .with("action", "update")
                .with("values", Json::array(values.iter().copied())),
        )
        .map(drop)
    }
    /// Let go and write the last values as one step of Undo named `label`.
    pub fn commit(self, label: &str) -> Result<Json> {
        self.commit_with(label, Vec::new())
    }
    /// Like [`Hold::commit`], with model commands of the same object written
    /// in the same step of Undo: what the Rudiment itself saves about the
    /// movement, such as its node's state. Each item is `(command, arguments)`.
    pub fn commit_with(mut self, label: &str, commands: Vec<(&str, Json)>) -> Result<Json> {
        let commands = commands.into_iter().map(|(command, arguments)| {
            Json::object()
                .with("command", command)
                .with("arguments", arguments)
        });
        let result = self.send(
            Json::object()
                .with("action", "end")
                .with("commit", true)
                .with("label", label)
                .with("commands", Json::Array(commands.collect())),
        );
        self.open = result.is_err(); // Drop cancels a refused end.
        result
    }
    /// Let go and put every parameter back where it was.
    pub fn cancel(mut self) -> Result<()> {
        self.open = false;
        self.send(Json::object().with("action", "end")).map(drop)
    }
}
impl Drop for Hold {
    fn drop(&mut self) {
        if self.open {
            let _ = self.send(Json::object().with("action", "end"));
        }
    }
}

/// A step of an action sent to a node's audio processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// One shot: a pad hit, a button click.
    Trigger,
    /// A hold begins.
    Down,
    /// The hold moved; `position` says where, from 0 to 1 on both axes.
    Move,
    /// The hold ended.
    Up,
    /// The hold was taken away.
    Cancel,
}
impl Phase {
    fn name(self) -> &'static str {
        match self {
            Self::Trigger => "trigger",
            Self::Down => "down",
            Self::Move => "move",
            Self::Up => "up",
            Self::Cancel => "cancel",
        }
    }
}

/// One invocation of a command the package declares in its manifest.
pub struct Command {
    pub id: String,
    /// The project the command was started from, when there is one.
    pub project: Option<Project>,
    pub arguments: Json,
}

/// One place where a view of the Rudiment is shown.
#[derive(Clone)]
pub struct View {
    /// The view's ID from the manifest.
    pub id: String,
    pub surface: Surface,
    /// Which showing this is: the node's ID in a graph, or the tile's.
    pub instance: String,
    /// The project the view belongs to, when it belongs to one.
    pub project: Option<Project>,
    /// The room the view has, in points.
    pub size: [f64; 2],
}

impl View {
    /// Key for state shared by this node's surfaces. Instance IDs are local
    /// to each project; the empty session identifies application panels.
    pub fn key(&self) -> String {
        let session = self
            .project
            .as_ref()
            .map_or("", |project| project.session.as_str());
        format!("{}:{session}{}", session.len(), self.instance)
    }
}

/// A picture: 8-bit sRGB with alpha, four bytes for each pixel, top row
/// first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes: red, green, blue, alpha.
    pub rgba: Vec<u8>,
}
impl Frame {
    /// A picture filled with one colour.
    pub fn filled(width: u32, height: u32, color: [u8; 4]) -> Self {
        Self {
            width,
            height,
            rgba: color.repeat(width as usize * height as usize),
        }
    }
    /// The pixel at a column and a row. Outside the picture it is clear.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        Picture {
            width: self.width,
            height: self.height,
            rgba: &self.rgba,
        }
        .pixel(x, y)
    }
    /// Set one pixel. Outside the picture nothing happens.
    pub fn set(&mut self, x: u32, y: u32, color: [u8; 4]) {
        if x < self.width && y < self.height {
            let at = (y as usize * self.width as usize + x as usize) * 4;
            self.rgba[at..at + 4].copy_from_slice(&color);
        }
    }
    /// Fill a rectangle, cut to the picture, mixing the colour over what is
    /// there by its alpha.
    pub fn fill(&mut self, x: u32, y: u32, width: u32, height: u32, color: [u8; 4]) {
        let alpha = u32::from(color[3]);
        for row in y..y.saturating_add(height).min(self.height) {
            for column in x..x.saturating_add(width).min(self.width) {
                let at = (row as usize * self.width as usize + column as usize) * 4;
                let top = alpha * 255;
                let bottom = u32::from(self.rgba[at + 3]) * (255 - alpha);
                let total = top + bottom;
                for (channel, &over) in color[..3].iter().enumerate() {
                    let under = u32::from(self.rgba[at + channel]);
                    let mixed = u32::from(over) * top + under * bottom;
                    self.rgba[at + channel] =
                        (mixed + total / 2).checked_div(total).unwrap_or(0) as u8;
                }
                self.rgba[at + 3] = ((total + 127) / 255) as u8;
            }
        }
    }
}

/// A picture wired to an input of a node. It is readable while `render`
/// runs; copy what must outlive it.
#[derive(Clone, Copy, Debug)]
pub struct Picture<'a> {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes: red, green, blue, alpha.
    pub rgba: &'a [u8],
}
impl Picture<'_> {
    /// The pixel at a column and a row. Outside the picture it is clear.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        if x >= self.width || y >= self.height {
            return [0; 4];
        }
        let at = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.rgba[at],
            self.rgba[at + 1],
            self.rgba[at + 2],
            self.rgba[at + 3],
        ]
    }
    /// A copy to draw on.
    pub fn to_frame(&self) -> Frame {
        Frame {
            width: self.width,
            height: self.height,
            rgba: self.rgba.to_vec(),
        }
    }
}

/// What is wired to one input of a node.
#[derive(Clone, Copy, Debug)]
pub enum Wired<'a> {
    Picture(Picture<'a>),
    Text(&'a str),
}

/// One picture HyprZero asks of a node that has a picture output.
pub struct Render<'a> {
    /// The node kind's ID from the manifest.
    pub node: &'a str,
    /// Which node of that kind: its ID in the graph.
    pub instance: &'a str,
    /// The project the node is in.
    pub project: Option<Project>,
    /// The time of the frame on the node's clock, and the same in beats.
    pub seconds: f64,
    pub beats: f64,
    /// The project's frame size: what a node without a picture input fills.
    pub size: [u32; 2],
    /// The node's saved state, as `set-program-node-state` wrote it.
    pub state: &'a Json,
    inputs: Vec<(&'a str, Wired<'a>)>,
}
impl<'a> Render<'a> {
    /// What is wired to the input with this port ID, if anything is.
    pub fn input(&self, port: &str) -> Option<Wired<'a>> {
        self.inputs
            .iter()
            .find(|(name, _)| *name == port)
            .map(|(_, wired)| *wired)
    }
    pub fn picture(&self, port: &str) -> Option<Picture<'a>> {
        match self.input(port) {
            Some(Wired::Picture(picture)) => Some(picture),
            _ => None,
        }
    }
    pub fn text(&self, port: &str) -> Option<&'a str> {
        match self.input(port) {
            Some(Wired::Text(text)) => Some(text),
            _ => None,
        }
    }
}

/// The largest side of a picture a node may return.
pub const MAX_FRAME_SIDE: u32 = 8192;

/// Something HyprZero tells a running program without being asked.
#[non_exhaustive]
pub enum Event {
    /// A project accepted a new revision, whoever made the change: the
    /// person, the agent, a script or this program itself.
    ProjectChanged {
        project: Project,
        epoch: u64,
        revision: u64,
    },
    /// Time passed: a tick the program asked for with [`App::tick_every`].
    Tick {
        /// The ID the ticks were asked under.
        id: String,
    },
    /// A message from a MIDI input the program listens to with
    /// [`App::midi_listen`]: a status byte and its data bytes.
    Midi { port: String, bytes: Vec<u8> },
}

/// HyprZero itself, outside any project: what a program may ask of the
/// application whether a project is open or not. Get it with [`Hypr::app`].
#[derive(Clone)]
pub struct App {
    hypr: Hypr,
}
impl App {
    pub(crate) fn call(&self, method: &str, arguments: Json) -> Result<Json> {
        self.hypr.call(None, "ferment.app", method, arguments)
    }
    /// Have HyprZero send [`Event::Tick`] with this ID every `interval`,
    /// from 5 milliseconds up, until [`App::stop_ticks`] or until the
    /// program stops. Asking again under the same ID changes the interval.
    /// A program may keep eight kinds of tick.
    pub fn tick_every(&self, id: &str, interval: std::time::Duration) -> Result<()> {
        self.call(
            "tick",
            Json::object().with("id", id).with(
                "interval_ms",
                interval.as_millis().min(u128::from(u32::MAX)) as u32,
            ),
        )
        .map(drop)
    }
    pub fn stop_ticks(&self, id: &str) -> Result<()> {
        self.call("stopTicks", Json::object().with("id", id))
            .map(drop)
    }
    /// A short text next to HyprZero's icon in the menu bar, such as a
    /// countdown. An empty text takes it away.
    pub fn status(&self, text: &str) -> Result<()> {
        self.call("status", Json::object().with("text", text))
            .map(drop)
    }
    /// The MIDI ports of the computer: `ports` holds one object for each
    /// with `direction` (`input` or `output`), `id` and `name`. Open a port
    /// by its `id`; the name is for people.
    pub fn midi_ports(&self) -> Result<Json> {
        self.call("midiPorts", Json::object())
    }
    /// Listen to a MIDI input. Its messages arrive as [`Event::Midi`] until
    /// [`App::midi_close`] or until the program stops. A program may listen
    /// to eight inputs.
    pub fn midi_listen(&self, port: &str) -> Result<()> {
        self.call("midiListen", Json::object().with("port", port))
            .map(drop)
    }
    /// Send one message to a MIDI output: a status byte and its data bytes.
    /// The output is opened on the first message and kept open.
    pub fn midi_send(&self, port: &str, bytes: &[u8]) -> Result<()> {
        self.call(
            "midiSend",
            Json::object()
                .with("port", port)
                .with("bytes", Json::array(bytes.iter().copied())),
        )
        .map(drop)
    }
    /// Close an input or an output the program opened.
    pub fn midi_close(&self, port: &str) -> Result<()> {
        self.call("midiClose", Json::object().with("port", port))
            .map(drop)
    }
    /// Close only the input, preserving an output with the same system ID.
    pub fn midi_close_input(&self, port: &str) -> Result<()> {
        self.call(
            "midiClose",
            Json::object().with("port", port).with("direction", "input"),
        )
        .map(drop)
    }
    /// Close only the output, preserving an input with the same system ID.
    pub fn midi_close_output(&self, port: &str) -> Result<()> {
        self.call(
            "midiClose",
            Json::object()
                .with("port", port)
                .with("direction", "output"),
        )
        .map(drop)
    }
    /// Make a new project from media files and open it in a window of its
    /// own. Each file becomes a clip on a track of its own, starting at the
    /// given time into the composition. The files are copied into the
    /// project, so they may be temporary. Up to 16 files of 8 GiB each and 32 GiB altogether; no
    /// files gives an empty project. Works with no project open. Returns
    /// where the project was saved; its window opens a moment later.
    pub fn new_project(
        &self,
        title: &str,
        tracks: &[(&std::path::Path, std::time::Duration)],
    ) -> Result<PathBuf> {
        let tracks = tracks.iter().map(|(file, start)| {
            Json::object()
                .with("path", file.to_string_lossy().as_ref())
                .with(
                    "offset_ms",
                    start.as_millis().min(u128::from(u32::MAX)) as u32,
                )
        });
        let made = self.call(
            "newProject",
            Json::object()
                .with("title", title)
                .with("tracks", Json::Array(tracks.collect())),
        )?;
        made["project"]
            .as_str()
            .map(PathBuf::from)
            .ok_or_else(|| Error::failed("HyprZero did not say where the project is"))
    }
}

/// The program of a Rudiment. HyprZero creates one value per enabled package,
/// on a thread that belongs to the package, and calls it there one at a time.
pub trait Rudiment: Send + 'static {
    fn new(hypr: &Hypr) -> Self
    where
        Self: Sized;
    /// Run a command. The returned value is shown to whoever started it.
    fn command(&mut self, command: &Command, hypr: &Hypr) -> Result<Json>;
    /// Told of changes while the program runs. Keep it short: commands and
    /// other events wait until it returns.
    fn event(&mut self, _event: &Event, _hypr: &Hypr) {}
    /// Describe one view's interface. HyprZero calls it when the view
    /// appears, when its size changes, after `input` returns `true` and
    /// after [`Hypr::redraw`].
    fn view(&mut self, _view: &View, _ui: &mut Ui, _hypr: &Hypr) {}
    /// What the person did to an element of a view. Return `true` when the
    /// view should be drawn again.
    fn input(&mut self, _view: &View, _element: &str, _input: &Input, _hypr: &Hypr) -> bool {
        false
    }
    /// Compute the picture of a node that declares a picture output.
    /// HyprZero calls it for every frame the graph needs, with what is wired
    /// to the node's inputs. It runs on the package's thread while the
    /// renderer waits, so keep it short and call HyprZero from it sparingly.
    fn render(&mut self, _render: &Render<'_>, _hypr: &Hypr) -> Result<Frame> {
        Err(Error::new(
            "unsupported",
            "This Rudiment computes no pictures",
        ))
    }
}

struct Instance<T> {
    hypr: Hypr,
    rudiment: T,
    /// The saved state of each node HyprZero asked a picture of. HyprZero
    /// sends a node's state again only when it changed.
    states: std::collections::BTreeMap<String, Json>,
    /// The last picture returned. HyprZero copies it before it sends the
    /// next message, so it lives until the next `render`.
    frame: Frame,
}

fn guarded<R>(run: impl FnOnce() -> R) -> std::result::Result<R, Error> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).map_err(|panic| {
        let message = panic
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "no message".into());
        Error::new("internal", format!("The Rudiment stopped: {message}"))
    })
}

fn view_of(hypr: &Hypr, message: &Json) -> Result<View> {
    Ok(View {
        id: message["view"]
            .as_str()
            .ok_or_else(|| Error::new("invalid", "View has no id"))?
            .into(),
        surface: match message["surface"].as_str() {
            Some("node") => Surface::Node,
            Some("tile") => Surface::Tile,
            Some("inspector") => Surface::Inspector,
            Some("panel") => Surface::Panel,
            _ => return Err(Error::new("unsupported", "Unknown surface")),
        },
        instance: message["instance"].as_str().unwrap_or_default().into(),
        project: message["project"]["session"]
            .as_str()
            .map(|session| Project {
                hypr: hypr.clone(),
                session: session.into(),
            }),
        size: [
            message["size"][0].as_f64().unwrap_or(0.),
            message["size"][1].as_f64().unwrap_or(0.),
        ],
    })
}

fn handle<T: Rudiment>(instance: &mut Instance<T>, message: &[u8]) -> Result<Json> {
    let message = std::str::from_utf8(message)
        .map_err(|_| Error::new("invalid", "Message is not UTF-8"))
        .and_then(|text| Json::parse(text).map_err(|e| Error::new("invalid", e)))?;
    match message["kind"].as_str() {
        Some("command") => {
            let command = Command {
                id: message["id"]
                    .as_str()
                    .ok_or_else(|| Error::new("invalid", "Command has no id"))?
                    .into(),
                project: message["project"]["session"]
                    .as_str()
                    .map(|session| Project {
                        hypr: instance.hypr.clone(),
                        session: session.into(),
                    }),
                arguments: message["arguments"].clone(),
            };
            instance.rudiment.command(&command, &instance.hypr)
        }
        Some("view") => {
            let view = view_of(&instance.hypr, &message)?;
            let mut ui = Ui::default();
            instance.rudiment.view(&view, &mut ui, &instance.hypr);
            Ok(ui.finish())
        }
        Some("input") => {
            let view = view_of(&instance.hypr, &message)?;
            let element = message["element"].as_str().unwrap_or_default();
            // An input this program was not built for changes nothing.
            let redraw = Input::parse(&message).is_some_and(|input| {
                instance
                    .rudiment
                    .input(&view, element, &input, &instance.hypr)
            });
            Ok(Json::object().with("redraw", redraw))
        }
        Some("render") => {
            let id = message["instance"].as_str().unwrap_or_default();
            if let Some(state) = message.get("state") {
                instance.states.insert(id.to_owned(), state.clone());
            }
            let mut inputs = Vec::new();
            for (name, input) in message["inputs"].as_object().unwrap_or_default() {
                match input["kind"].as_str() {
                    Some("image") => {
                        let side = |key: &str| {
                            input[key]
                                .as_u64()
                                .and_then(|side| u32::try_from(side).ok())
                                .filter(|side| (1..=MAX_FRAME_SIDE).contains(side))
                        };
                        let (Some(width), Some(height), Some(address), Some(len)) = (
                            side("width"),
                            side("height"),
                            input["data"].as_u64(),
                            input["len"].as_u64(),
                        ) else {
                            return Err(Error::new("invalid", "A picture input has no pixels"));
                        };
                        if address == 0 || len != u64::from(width) * u64::from(height) * 4 {
                            return Err(Error::new("invalid", "A picture input has no pixels"));
                        }
                        // SAFETY: HyprZero keeps these bytes readable and
                        // unchanged until this message returns, and the
                        // length was checked against the picture's size.
                        let rgba = unsafe {
                            std::slice::from_raw_parts(address as usize as *const u8, len as usize)
                        };
                        inputs.push((
                            name.as_str(),
                            Wired::Picture(Picture {
                                width,
                                height,
                                rgba,
                            }),
                        ));
                    }
                    Some("text") => inputs.push((
                        name.as_str(),
                        Wired::Text(input["text"].as_str().unwrap_or_default()),
                    )),
                    // A kind of input from a newer HyprZero: as if not wired.
                    _ => {}
                }
            }
            let side = |at: usize| {
                message["size"][at]
                    .as_u64()
                    .and_then(|side| u32::try_from(side).ok())
                    .unwrap_or(0)
            };
            let render = Render {
                node: message["view"].as_str().unwrap_or_default(),
                instance: id,
                project: message["project"]["session"]
                    .as_str()
                    .map(|session| Project {
                        hypr: instance.hypr.clone(),
                        session: session.into(),
                    }),
                seconds: message["seconds"].as_f64().unwrap_or(0.),
                beats: message["beats"].as_f64().unwrap_or(0.),
                size: [side(0), side(1)],
                state: instance.states.get(id).unwrap_or(&NULL),
                inputs,
            };
            let frame = instance.rudiment.render(&render, &instance.hypr)?;
            let fits = (1..=MAX_FRAME_SIDE).contains(&frame.width)
                && (1..=MAX_FRAME_SIDE).contains(&frame.height)
                && frame.rgba.len() == frame.width as usize * frame.height as usize * 4;
            if !fits {
                return Err(Error::failed(format!(
                    "The picture must be 1 to {MAX_FRAME_SIDE} pixels on each side with four bytes for each pixel"
                )));
            }
            instance.frame = frame;
            Ok(Json::object()
                .with("width", instance.frame.width)
                .with("height", instance.frame.height)
                .with("data", instance.frame.rgba.as_ptr() as usize as u64)
                .with("len", instance.frame.rgba.len()))
        }
        Some("event") => {
            let event = match message["event"].as_str() {
                Some("project_changed") => {
                    message["project"]["session"]
                        .as_str()
                        .map(|session| Event::ProjectChanged {
                            project: Project {
                                hypr: instance.hypr.clone(),
                                session: session.into(),
                            },
                            epoch: message["current"]["epoch"].as_u64().unwrap_or(0),
                            revision: message["current"]["revision"].as_u64().unwrap_or(0),
                        })
                }
                Some("tick") => Some(Event::Tick {
                    id: message["id"].as_str().unwrap_or_default().to_owned(),
                }),
                Some("midi") => Some(Event::Midi {
                    port: message["port"].as_str().unwrap_or_default().to_owned(),
                    bytes: message["bytes"]
                        .as_array()
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|byte| byte.as_u64().and_then(|byte| u8::try_from(byte).ok()))
                        .collect(),
                }),
                // An event from a newer HyprZero that this program was not built for.
                _ => None,
            };
            if let Some(event) = event {
                instance.rudiment.event(&event, &instance.hypr);
            }
            Ok(Json::Null)
        }
        _ => Err(Error::new(
            "unsupported",
            "This Rudiment does not know the message",
        )),
    }
}

/// # Safety
/// `out` must be writable storage for the table the host negotiated.
pub unsafe fn entry<T: Rudiment>(version: u32, size: u32, out: *mut ffi::Program) -> ffi::Status {
    if version != ffi::ABI || size != size_of::<ffi::Program>() as u32 || out.is_null() {
        return ffi::UNSUPPORTED;
    }
    // SAFETY: checked non-null; the caller owns storage of the negotiated size.
    unsafe {
        out.write(ffi::Program {
            abi: ffi::ABI,
            size,
            create: Some(create::<T>),
            message: Some(message::<T>),
            destroy: Some(destroy::<T>),
        });
    }
    ffi::OK
}

unsafe extern "C" fn create<T: Rudiment>(
    host: *const ffi::Host,
    out: *mut *mut c_void,
) -> ffi::Status {
    if host.is_null() || out.is_null() {
        return ffi::INVALID;
    }
    // SAFETY: checked non-null; the host table is readable for this call.
    let host = unsafe { *host };
    if host.abi != ffi::ABI || host.size != size_of::<ffi::Host>() as u32 {
        return ffi::UNSUPPORTED;
    }
    let hypr = Hypr {
        host,
        information: Default::default(),
    };
    match guarded(|| T::new(&hypr)) {
        Ok(rudiment) => {
            let instance = Box::new(Instance {
                hypr,
                rudiment,
                states: Default::default(),
                frame: Frame::default(),
            });
            // SAFETY: checked non-null writable output.
            unsafe { out.write(Box::into_raw(instance).cast()) };
            ffi::OK
        }
        Err(_) => ffi::FAILED,
    }
}

unsafe extern "C" fn message<T: Rudiment>(
    instance: *mut c_void,
    message: ffi::Slice,
    sink: ffi::Sink,
    sink_context: *mut c_void,
) -> ffi::Status {
    if instance.is_null() {
        return ffi::INVALID;
    }
    // SAFETY: the host passes the pointer `create` returned and calls one at a time.
    let instance = unsafe { &mut *instance.cast::<Instance<T>>() };
    // SAFETY: the message bytes are valid for this call.
    let bytes = unsafe { message.bytes() };
    let reply = match guarded(|| handle(instance, bytes)).and_then(|r| r) {
        Ok(result) => Json::object().with("result", result),
        Err(error) => Json::object().with(
            "error",
            Json::object()
                .with("code", error.code)
                .with("message", error.message),
        ),
    }
    .to_string();
    // SAFETY: the sink is valid for this call and borrows the reply only now.
    unsafe { sink(sink_context, ffi::Slice::new(reply.as_bytes())) };
    ffi::OK
}

unsafe extern "C" fn destroy<T: Rudiment>(instance: *mut c_void) {
    if !instance.is_null() {
        // SAFETY: the pointer came from `create` and is destroyed once.
        let instance = unsafe { Box::from_raw(instance.cast::<Instance<T>>()) };
        let _ = guarded(|| drop(instance));
    }
}

/// Export the package's program from its library.
#[macro_export]
macro_rules! rudiment {
    ($program:ty) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn hypr_rudiment_entry_v1(
            version: u32,
            size: u32,
            out: *mut $crate::ffi::Program,
        ) -> $crate::ffi::Status {
            // SAFETY: the host supplies the output table.
            unsafe { $crate::program::entry::<$program>(version, size, out) }
        }
    };
}

#[cfg(test)]
mod frame_tests {
    use super::Frame;
    #[test]
    fn refresh_views_addresses_its_project_and_returns_the_observed_surfaces() {
        use super::*;
        unsafe extern "C" fn respond(
            _: *mut c_void,
            raw: ffi::Slice,
            sink: ffi::Sink,
            context: *mut c_void,
        ) -> ffi::Status {
            // SAFETY: the caller retains the request and reply sink for this call.
            let bytes = unsafe { raw.bytes() };
            let message = std::str::from_utf8(bytes)
                .ok()
                .and_then(|s| Json::parse(s).ok());
            let valid = message.is_some_and(|m| {
                m["kind"].as_str() == Some("refresh_views")
                    && m["changed"].as_bool() == Some(false)
                    && m["session"].as_str() == Some("test")
                    && m["instance"].as_str() == Some("7")
            });
            if !valid {
                return ffi::FAILED;
            }
            unsafe { sink(context, ffi::Slice::new(br#"{"result":["tile","node"]}"#)) };
            ffi::OK
        }
        let hypr = Hypr {
            host: ffi::Host {
                abi: 1,
                size: size_of::<ffi::Host>() as u32,
                context: std::ptr::null_mut(),
                call: Some(respond),
            },
            information: Default::default(),
        };
        let view = View {
            id: "deck".into(),
            instance: "7".into(),
            surface: Surface::Node,
            size: [200., 100.],
            project: Some(Project {
                session: "test".into(),
                hypr: hypr.clone(),
            }),
        };
        assert_eq!(
            hypr.refresh_views_if(&view, false).unwrap(),
            [Surface::Tile, Surface::Node]
        );
    }
    #[test]
    fn fill_composites_straight_alpha() {
        for (alpha, expected) in [
            (128, [170, 0, 85, 192]),
            (0, [255, 0, 0, 128]),
            (255, [128, 0, 127, 255]),
        ] {
            let mut frame = Frame::filled(1, 1, [0, 0, 255, alpha]);
            frame.fill(0, 0, 1, 1, [255, 0, 0, 128]);
            assert_eq!(frame.pixel(0, 0), expected);
        }
    }
}

#[cfg(test)]
mod capture_contract_tests {
    use super::*;
    #[test]
    fn capture_request_sends_options_but_cannot_name_or_confirm_a_source() {
        let options = crate::capture::Options {
            source: crate::capture::Source::Window,
            microphone: true,
            mac_audio: false,
            countdown_seconds: 3,
        };
        assert_eq!(options.request(), Json::parse(r#"{"action":"request","source":"window","microphone":true,"mac_audio":false,"countdown_seconds":3}"#).unwrap());
    }
}
