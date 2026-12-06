//! The interface a Rudiment draws itself.
//!
//! HyprZero asks the program for a view and the program answers with a
//! scene: containers, HyprZero's own controls and canvases the program draws
//! on. HyprZero lays the scene out and renders it on its canvas, in the body
//! of a graph node, in a tile or in the Inspector. What the person does comes
//! back as [`UiEvent`]s addressed by element ID.
//!
//! Lengths are in the interface's points, so a scene follows the interface
//! font size. Colours are sRGB with alpha.
use crate::json::Json;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8, pub u8);
pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color(r, g, b, 255)
}
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color(r, g, b, a)
}
impl From<Color> for Json {
    fn from(c: Color) -> Json {
        Json::array([c.0, c.1, c.2, c.3])
    }
}

/// Where an image element's picture comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageSource<'a> {
    /// The cover picture the file in this node's source `slot` carries. The
    /// host reads and decodes it; the program never receives the pixels.
    /// `instanceRuntime` reports `cover: true` on the source when there is one.
    Cover { slot: &'a str },
    /// A PNG the program supplies as a `data:image/png;base64,` URL of at most
    /// 32 KiB and 256 pixels on its long side.
    Png { data_url: &'a str },
}

/// How a picture fills its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageFit {
    /// Fill the box and crop what overhangs.
    #[default]
    Cover,
    /// Show the whole picture within the box.
    Contain,
}

fn point(p: [f64; 2]) -> Json {
    Json::array(p)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonStyle {
    Neutral,
    Primary,
    Quiet,
    Ghost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelStyle {
    Raised,
    Well,
    Group,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextStyle {
    Heading,
    Secondary,
    Tertiary,
}

/// One element being described. Each call sets a property and returns the
/// element, so properties chain.
pub struct El<'a>(&'a mut Json);
impl El<'_> {
    pub fn set(self, key: &str, value: impl Into<Json>) -> Self {
        self.0.set(key, value);
        self
    }
    /// How an image fills its box.
    pub fn fit(self, fit: ImageFit) -> Self {
        self.set(
            "fit",
            match fit {
                ImageFit::Cover => "cover",
                ImageFit::Contain => "contain",
            },
        )
    }
    /// Rounded corners of an image, in points.
    pub fn radius(self, radius: f64) -> Self {
        self.set("radius", radius)
    }
    /// A fixed size in points. Without it the element takes its natural size.
    pub fn size(self, width: f64, height: f64) -> Self {
        self.set("size", Json::array([width, height]))
    }
    /// Take the remaining room of the container along its direction.
    pub fn grow(self) -> Self {
        self.set("grow", true)
    }
    /// Give each child of a row an equal share of its available width.
    pub fn even(self) -> Self {
        self.set("even", true)
    }
    /// Center a column's children, or a label's text, in the available width.
    pub fn centered(self) -> Self {
        self.set("centered", true)
    }
    pub fn gap(self, gap: f64) -> Self {
        self.set("gap", gap)
    }
    /// For a row or column: a hairline in the host's border colour between
    /// each pair of its children, in the middle of the gap. A row's lines
    /// run its full height, a column's its full width. Give a gap of a few
    /// points to keep the children clear of it. Lines of nested divided
    /// rows and columns meet, so a divided column of divided rows draws one
    /// grid.
    pub fn divided(self) -> Self {
        self.set("divided", true)
    }
    pub fn padding(self, padding: f64) -> Self {
        self.set("padding", padding)
    }
    pub fn panel(self, style: PanelStyle) -> Self {
        self.set(
            "panel",
            match style {
                PanelStyle::Raised => "raised",
                PanelStyle::Well => "well",
                PanelStyle::Group => "group",
            },
        )
    }
    pub fn text_style(self, style: TextStyle) -> Self {
        self.set(
            "text_style",
            match style {
                TextStyle::Heading => "heading",
                TextStyle::Secondary => "secondary",
                TextStyle::Tertiary => "tertiary",
            },
        )
    }
    pub fn muted(self) -> Self {
        self.set("muted", true)
    }
    /// For a label or icon: the host theme's accent colour, as a value that
    /// is on or away from its default. [`El::color`] picks a colour instead.
    pub fn accent(self) -> Self {
        self.set("accent", true)
    }
    /// Use the common Compact metrics of a button or segmented control.
    pub fn compact(self) -> Self {
        self.set("compact", true)
    }
    /// For a segmented control: its choices stand apart by the host's
    /// control gap, like transport buttons, and are never narrower than
    /// tall, so one-character choices are square. By default they touch.
    pub fn separated(self) -> Self {
        self.set("separated", true)
    }
    pub fn button_style(self, style: ButtonStyle) -> Self {
        self.set(
            "button_style",
            match style {
                ButtonStyle::Neutral => "neutral",
                ButtonStyle::Primary => "primary",
                ButtonStyle::Quiet => "quiet",
                ButtonStyle::Ghost => "ghost",
            },
        )
    }
    /// A named Hypr icon. A button retains its text as the accessible name.
    pub fn icon(self, name: &str) -> Self {
        self.set("icon", name)
    }
    /// A Hypr icon alongside the button's visible caption.
    pub fn leading_icon(self, name: &str) -> Self {
        self.icon(name).set("icon_position", "leading")
    }
    /// A Hypr icon above the button's visible caption.
    pub fn stacked_icon(self, name: &str) -> Self {
        self.icon(name).set("icon_position", "above")
    }
    /// Use the shared destructive action appearance.
    pub fn danger(self) -> Self {
        self.set("button_style", "danger")
    }
    pub fn selected(self, selected: bool) -> Self {
        self.set("selected", selected)
    }
    pub fn accent_selection(self) -> Self {
        self.set("accent_selection", true)
    }
    /// A button that sends `Input::Toggle(true)` on press and false on
    /// release or cancellation. Removing a held native control releases it.
    pub fn momentary(self) -> Self {
        self.set("momentary", true)
    }
    /// A button that repeats while held: one `Input::Click` every 40 ms
    /// after 300 ms, without catching up after a stalled frame. Alone, the
    /// press itself is the first Click. With [`El::momentary`] the press and
    /// release still arrive as `Toggle(true)` and `Toggle(false)`, with the
    /// repeated Clicks between them. Accessibility activation is one Click.
    pub fn repeating(self) -> Self {
        self.set("repeating", true)
    }
    /// For a canvas: a drag released while moving glides on. Move inputs go
    /// on from the release with its velocity, slowing down over about a third
    /// of a second, and Release comes when it stops; those points can lie
    /// outside the canvas. A new press first ends the glide with a Release
    /// where it is. A slow or still release ends the drag at once.
    pub fn momentum(self) -> Self {
        self.set("momentum", true)
    }
    pub fn disabled(self, disabled: bool) -> Self {
        self.set("disabled", disabled)
    }
    /// The accent colour of a control, or the text colour of a label.
    pub fn color(self, color: Color) -> Self {
        self.set("color", color)
    }
    /// Text read by a screen reader and shown as a tooltip.
    pub fn describe(self, text: &str) -> Self {
        self.set("description", text)
    }
    /// For a knob, slider or number: the range the value moves in.
    pub fn range(self, minimum: f64, maximum: f64) -> Self {
        self.set("minimum", minimum).set("maximum", maximum)
    }
    /// For a knob or slider: the value a double click or Backspace returns it
    /// to. Without one a knob returns to its minimum and a slider has no reset;
    /// sliders reset on SDK 1.31 hosts, earlier hosts ignore it.
    pub fn default_value(self, value: f64) -> Self {
        self.set("default", value)
    }
    /// Numeric increment for a knob, slider or number. The host validates it.
    pub fn step(self, increment: f64) -> Self {
        self.set("step", increment)
    }
    /// Place a slider vertically, with its maximum at the top.
    pub fn vertical(self, vertical: bool) -> Self {
        self.set("vertical", vertical)
    }
    /// Reverse the physical direction without changing the numeric range.
    pub fn reversed(self, reversed: bool) -> Self {
        self.set("reversed", reversed)
    }
    /// Show or hide the slider's numeric readout. Its accessible value remains.
    pub fn value_label(self, visible: bool) -> Self {
        self.set("value_label", visible)
    }
    /// Paint a vertical slider's live signal independently of its value.
    /// Level and peak are linear amplitudes; 1 is 0 dBFS.
    pub fn meter(self, level: f64, peak: f64, clipped: bool) -> Self {
        self.set(
            "meter",
            Json::object()
                .with("level", level)
                .with("peak", peak)
                .with("clipped", clipped),
        )
    }
    /// Follow a zero-based DSP meter published by this slider's own audio node.
    /// The host samples its current reading without asking the program to redraw.
    pub fn meter_source(self, index: usize) -> Self {
        self.set("meter_source", index)
    }
    /// For a knob, slider or number: the name shown with it.
    pub fn label(self, text: &str) -> Self {
        self.set("label", text)
    }
    /// For a knob, slider or number: the unit after the value, such as `Hz`.
    pub fn unit(self, unit: &str) -> Self {
        self.set("unit", unit)
    }
    /// A button the person can carry out of the view. Dropped on a numeric
    /// field of the Inspector, the button receives that parameter as
    /// [`Input::Drop`], the same as when the parameter is dragged onto it.
    /// The button needs `.drop(&["parameter"])` as well. A click stays a click.
    pub fn drag(self) -> Self {
        self.set("drag", true)
    }
    /// The element accepts drops of these kinds. HyprZero delivers
    /// `parameter`: a numeric parameter dragged by its name from the
    /// Inspector. The element needs an ID; see [`Input::Drop`].
    pub fn drop(self, kinds: &[&str]) -> Self {
        self.set("drop", Json::array(kinds.iter().copied()))
    }
    /// The ID inputs to this element arrive under, for an element made
    /// without one, such as a container that accepts drops.
    pub fn id(self, id: &str) -> Self {
        self.set("id", id)
    }
}

/// The drawing of one canvas, in points from its top left corner.
#[derive(Default)]
pub struct Canvas {
    ops: Vec<Json>,
    motion: Option<Json>,
}
/// One uniformly spaced source envelope bucket. Zero frames means unknown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveformBin {
    pub min: f64,
    pub max: f64,
    pub rms: f64,
    pub frames: u64,
}
/// One shape being drawn. Without a fill or stroke it is not visible.
pub struct Shape<'a>(&'a mut Json);
impl Shape<'_> {
    pub fn fill(self, color: Color) -> Self {
        self.0.set("fill", color);
        self
    }
    pub fn stroke(self, color: Color, width: f64) -> Self {
        self.0.set("stroke", color);
        self.0.set("width", width);
        self
    }
    /// For text: its size in points.
    pub fn size(self, size: f64) -> Self {
        self.0.set("size", size);
        self
    }
    /// For text: centred on its point instead of starting there.
    pub fn centered(self) -> Self {
        self.0.set("align", "center");
        self
    }
}
impl Canvas {
    /// Translate one group horizontally between source-clock observations.
    /// Position is measured in source seconds, rate in source seconds per
    /// wall second, scale in canvas points per source second. A canvas has
    /// one moving group. Everything drawn before and after stays fixed.
    pub fn follow_x(&mut self, position: f64, rate: f64, scale: f64, draw: impl FnOnce(&mut Self)) {
        let start = self.ops.len();
        draw(self);
        if start != self.ops.len()
            && [position, rate, scale].iter().all(|v| v.is_finite())
            && rate != 0.
            && scale != 0.
        {
            self.motion = Some(
                Json::object()
                    .with("ops", Json::array([start, self.ops.len()]))
                    .with("position", position)
                    .with("rate", rate)
                    .with("scale", scale),
            );
        }
    }

    fn push(&mut self, op: Json) -> Shape<'_> {
        self.ops.push(op);
        Shape(self.ops.last_mut().expect("pushed"))
    }
    pub fn rect(&mut self, origin: [f64; 2], size: [f64; 2]) -> Shape<'_> {
        self.push(
            Json::object()
                .with("op", "rect")
                .with("origin", point(origin))
                .with("size", point(size)),
        )
    }
    pub fn rounded_rect(&mut self, origin: [f64; 2], size: [f64; 2], radius: f64) -> Shape<'_> {
        self.push(
            Json::object()
                .with("op", "rect")
                .with("origin", point(origin))
                .with("size", point(size))
                .with("radius", radius),
        )
    }
    pub fn circle(&mut self, center: [f64; 2], radius: f64) -> Shape<'_> {
        self.push(
            Json::object()
                .with("op", "circle")
                .with("center", point(center))
                .with("radius", radius),
        )
    }
    pub fn line(&mut self, from: [f64; 2], to: [f64; 2]) -> Shape<'_> {
        self.push(
            Json::object()
                .with("op", "line")
                .with("from", point(from))
                .with("to", point(to)),
        )
    }
    /// An arc of a circle. Angles are in degrees, clockwise from three
    /// o'clock; `sweep` is how far the arc goes from `start`.
    pub fn arc(&mut self, center: [f64; 2], radius: f64, start: f64, sweep: f64) -> Shape<'_> {
        self.push(
            Json::object()
                .with("op", "arc")
                .with("center", point(center))
                .with("radius", radius)
                .with("start", start)
                .with("sweep", sweep),
        )
    }
    /// A path through the points, closed back to the first when `closed`.
    pub fn path(&mut self, points: &[[f64; 2]], closed: bool) -> Shape<'_> {
        self.push(
            Json::object()
                .with("op", "path")
                .with(
                    "points",
                    Json::Array(points.iter().map(|p| point(*p)).collect()),
                )
                .with("closed", closed),
        )
    }
    pub fn text(&mut self, text: &str, at: [f64; 2]) -> Shape<'_> {
        self.push(
            Json::object()
                .with("op", "text")
                .with("text", text)
                .with("at", point(at)),
        )
    }
    /// An SVG drawing, as large as fits the rectangle, centred, in its own
    /// proportions. Solid fills with their fill rules, solid strokes,
    /// transforms and opacity are drawn; gradients, patterns, images, text,
    /// clip paths, masks and filters are not, and nothing is loaded from
    /// files. [`Shape::fill`] paints every shape in that colour, as for a
    /// one-colour logo. The markup counts toward the scene's 256 KiB budget;
    /// drawing the same markup again costs the host no new reading.
    pub fn svg(&mut self, markup: &str, origin: [f64; 2], size: [f64; 2]) -> Shape<'_> {
        self.push(
            Json::object()
                .with("op", "svg")
                .with("markup", markup)
                .with("origin", point(origin))
                .with("size", point(size)),
        )
    }
    /// Draw one waveform with the host's peak and RMS renderer. `origin` and
    /// `size` map the entire half-open source interval to the canvas, which
    /// clips it. Supply at most 8 channels and 1024 bins per channel.
    pub fn waveform(
        &mut self,
        origin: [f64; 2],
        size: [f64; 2],
        frames: [u64; 2],
        channels: &[&[WaveformBin]],
    ) {
        self.waveform_layer(origin, size, frames, channels, None);
    }

    /// Draw the peak and RMS layers of the combined source with frequency colors.
    /// Supply the low/mid/high RMS triple of each source bucket in the same order.
    pub fn spectral_waveform(
        &mut self,
        origin: [f64; 2],
        size: [f64; 2],
        frames: [u64; 2],
        channels: &[&[WaveformBin]],
        bands: &[&[[f64; 3]]],
    ) {
        if bands.len() == channels.len()
            && bands
                .iter()
                .zip(channels)
                .all(|(bands, channel)| bands.len() == channel.len())
        {
            self.waveform_layer(origin, size, frames, channels, Some(bands));
        }
    }

    fn waveform_layer(
        &mut self,
        origin: [f64; 2],
        size: [f64; 2],
        frames: [u64; 2],
        channels: &[&[WaveformBin]],
        bands: Option<&[&[[f64; 3]]]>,
    ) {
        if channels.is_empty() || channels.len() > 8 || channels.iter().any(|c| c.len() > 1024) {
            return;
        }
        let channels = Json::array(channels.iter().map(|bins| {
            Json::array(bins.iter().map(|b| {
                Json::Array(vec![
                    b.min.into(),
                    b.max.into(),
                    b.rms.into(),
                    b.frames.into(),
                ])
            }))
        }));
        let mut op = Json::object()
            .with("op", "waveform")
            .with("origin", point(origin))
            .with("size", point(size))
            .with("frames", Json::array(frames))
            .with("channels", channels);
        if let Some(bands) = bands {
            op.set(
                "bands",
                Json::array(
                    bands
                        .iter()
                        .map(|channel| Json::array(channel.iter().map(|band| Json::array(*band)))),
                ),
            );
        }
        self.push(op);
    }
}

/// A scene under construction.
#[derive(Default)]
pub struct Ui {
    children: Vec<Json>,
    accepts: Vec<String>,
}
impl Ui {
    /// The whole view accepts drops of these kinds wherever no element
    /// takes them. The input arrives with an empty element ID.
    pub fn accept(&mut self, kinds: &[&str]) {
        self.accepts = kinds.iter().map(|kind| (*kind).to_owned()).collect();
    }
    fn push(&mut self, element: Json) -> El<'_> {
        self.children.push(element);
        El(self.children.last_mut().expect("pushed"))
    }
    fn container(&mut self, kind: &str, build: impl FnOnce(&mut Ui)) -> El<'_> {
        let mut inner = Ui::default();
        build(&mut inner);
        self.push(
            Json::object()
                .with("type", kind)
                .with("children", Json::Array(inner.children)),
        )
    }
    /// Children one under another.
    pub fn column(&mut self, build: impl FnOnce(&mut Ui)) -> El<'_> {
        self.container("column", build)
    }
    /// Children side by side.
    pub fn row(&mut self, build: impl FnOnce(&mut Ui)) -> El<'_> {
        self.container("row", build)
    }
    /// Children side by side, wrapping to the next line at the edge.
    pub fn flow(&mut self, build: impl FnOnce(&mut Ui)) -> El<'_> {
        self.container("flow", build)
    }
    pub fn label(&mut self, text: &str) -> El<'_> {
        self.push(Json::object().with("type", "label").with("text", text))
    }
    /// Empty room that takes the rest of a row, so what follows it sits at
    /// the row's end.
    pub fn spacer(&mut self) -> El<'_> {
        self.row(|_| {}).grow()
    }
    pub fn button(&mut self, id: &str, text: &str) -> El<'_> {
        self.push(
            Json::object()
                .with("type", "button")
                .with("id", id)
                .with("text", text),
        )
    }
    /// Dismiss the local application panel. This does not send program input.
    pub fn close_panel_button(&mut self, id: &str, text: &str) -> El<'_> {
        self.button(id, text).set("close_panel", true)
    }
    /// A grip that moves the containing floating recording panel.
    pub fn window_grip(&mut self) -> El<'_> {
        self.icon("grip-dots-vertical")
            .set("window_grip", true)
            .label("Drag to move recording controls")
    }
    /// A native pressed-state button that sends the next `Input::Toggle` value.
    pub fn toggle_button(&mut self, id: &str, text: &str, selected: bool) -> El<'_> {
        self.button(id, text).selected(selected).set("toggle", true)
    }
    /// A non-interactive icon from the shared Hypr icon set.
    pub fn icon(&mut self, name: &str) -> El<'_> {
        self.push(Json::object().with("type", "icon").with("icon", name))
    }
    pub fn knob(&mut self, id: &str, value: f64) -> El<'_> {
        self.push(
            Json::object()
                .with("type", "knob")
                .with("id", id)
                .with("value", value),
        )
    }
    pub fn slider(&mut self, id: &str, value: f64) -> El<'_> {
        self.push(
            Json::object()
                .with("type", "slider")
                .with("id", id)
                .with("value", value),
        )
    }
    pub fn toggle(&mut self, id: &str, on: bool) -> El<'_> {
        self.push(
            Json::object()
                .with("type", "toggle")
                .with("id", id)
                .with("value", on),
        )
    }
    pub fn text_field(&mut self, id: &str, text: &str) -> El<'_> {
        self.push(
            Json::object()
                .with("type", "text_field")
                .with("id", id)
                .with("text", text),
        )
    }
    /// A native numeric field that sends a bounded `Input::Commit`.
    pub fn number(&mut self, id: &str, value: f64) -> El<'_> {
        self.slider(id, value).set("type", "number")
    }
    pub fn select(&mut self, id: &str, options: &[&str], selected: usize) -> El<'_> {
        self.push(
            Json::object()
                .with("type", "select")
                .with("id", id)
                .with("options", Json::array(options.iter().copied()))
                .with("selected", selected),
        )
    }
    /// An inline 1–16 choice list. Picks send `Input::Select` like `select`.
    pub fn segmented(&mut self, id: &str, options: &[&str], selected: usize) -> El<'_> {
        self.select(id, options, selected).set("type", "segmented")
    }
    /// A picture in `size`, from `source`. By default it fills the box and
    /// crops what overhangs (`.fit(ImageFit::Contain)` shows it whole);
    /// `.radius(r)` rounds its corners. Without a picture nothing is drawn,
    /// so put a placeholder behind it.
    pub fn image(&mut self, id: &str, source: ImageSource<'_>, size: [f64; 2]) -> El<'_> {
        let source = match source {
            ImageSource::Cover { slot } => Json::object().with("kind", "cover").with("slot", slot),
            ImageSource::Png { data_url } => {
                Json::object().with("kind", "png").with("data", data_url)
            }
        };
        self.push(
            Json::object()
                .with("type", "image")
                .with("id", id)
                .with("size", point(size))
                .with("source", source),
        )
    }
    /// A surface the Rudiment draws itself. With an ID it also receives the
    /// pointer: press, move and release with the point inside the canvas.
    pub fn canvas(&mut self, id: &str, size: [f64; 2], draw: impl FnOnce(&mut Canvas)) -> El<'_> {
        let mut canvas = Canvas::default();
        draw(&mut canvas);
        let mut element = Json::object()
            .with("type", "canvas")
            .with("id", id)
            .with("size", point(size))
            .with("draw", Json::Array(canvas.ops));
        if let Some(motion) = canvas.motion {
            element.set("motion", motion);
        }
        self.push(element)
    }
    pub(crate) fn finish(self) -> Json {
        let scene = Json::object()
            .with("type", "column")
            .with("children", Json::Array(self.children));
        if self.accepts.is_empty() {
            scene
        } else {
            scene.with("drop", Json::array(self.accepts.iter().map(String::as_str)))
        }
    }
}

/// Where a view is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// The body of a graph node.
    Node,
    Tile,
    Inspector,
    /// A floating panel of the application, declared under
    /// `application.panels` with `"drawn": true`. It belongs to no project.
    Panel,
}

/// What the person did to one element.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// A button was pressed and released, or activated from the keyboard.
    Click,
    /// The pointer went down on a canvas, at this point inside it.
    Press([f64; 2]),
    /// The pointer moved while down on a canvas.
    Move([f64; 2]),
    Release([f64; 2]),
    /// The gesture was taken away: Escape, focus loss or a closed view.
    Cancel,
    /// A knob, slider or number is being moved to this value.
    Change(f64),
    /// The gesture that changed a value ended; one step of Undo ends here.
    Commit(f64),
    Toggle(bool),
    Text(String),
    Select(usize),
    /// Something was dropped on the element, or on the view itself when
    /// the element ID is empty. For the kind `parameter` the payload is
    /// `{"node": <node ID>, "parameter": "<parameter ID>"}`: pass them to
    /// `Project::parameter` and `Project::hold` with `node_selection`.
    Drop {
        kind: String,
        payload: Json,
    },
}

impl Input {
    pub(crate) fn parse(message: &Json) -> Option<Self> {
        let at = || Some([message["point"][0].as_f64()?, message["point"][1].as_f64()?]);
        Some(match message["input"].as_str()? {
            "click" => Self::Click,
            "press" => Self::Press(at()?),
            "move" => Self::Move(at()?),
            "release" => Self::Release(at()?),
            "cancel" => Self::Cancel,
            "change" => Self::Change(message["value"].as_f64()?),
            "commit" => Self::Commit(message["value"].as_f64()?),
            "toggle" => Self::Toggle(message["value"].as_bool()?),
            "text" => Self::Text(message["value"].as_str()?.to_owned()),
            "select" => Self::Select(message["value"].as_u64()? as usize),
            "drop" => Self::Drop {
                kind: message["drop"]["kind"].as_str()?.to_owned(),
                payload: message["drop"]["payload"].clone(),
            },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn motion_is_limited_to_the_moving_canvas_operations() {
        let mut ui = super::Ui::default();
        ui.canvas("track", [100., 40.], |canvas| {
            canvas.rect([0., 0.], [100., 40.]);
            canvas.follow_x(12., 1.5, -25., |canvas| {
                canvas.line([10., 0.], [10., 40.]);
            });
            canvas.line([50., 0.], [50., 40.]);
        });
        let motion = &ui.finish()["children"][0]["motion"].clone();
        assert_eq!(motion["ops"], Json::array([1_u64, 2]));
        assert_eq!(motion["position"].as_f64(), Some(12.));
        assert_eq!(motion["rate"].as_f64(), Some(1.5));
        assert_eq!(motion["scale"].as_f64(), Some(-25.));
    }

    #[test]
    fn a_momentary_button_declares_both_held_edges() {
        let mut ui = super::Ui::default();
        ui.button("listen", "Listen").momentary();
        assert_eq!(
            ui.finish()["children"][0]["momentary"].as_bool(),
            Some(true)
        );
    }

    #[test]
    fn a_canvas_declares_momentum() {
        let mut ui = super::Ui::default();
        ui.canvas("detail", [400., 100.], |_| {}).momentum();
        assert_eq!(ui.finish()["children"][0]["momentum"].as_bool(), Some(true));
    }

    #[test]
    fn a_divided_row_separated_choices_and_an_svg_drawing_reach_the_scene() {
        let mut ui = super::Ui::default();
        ui.row(|ui| {
            ui.segmented("decks", &["2", "4"], 0).compact().separated();
        })
        .gap(8.)
        .divided();
        ui.canvas("logo", [90., 30.], |canvas| {
            canvas
                .svg("<svg viewBox='0 0 3 1'/>", [0., 0.], [90., 30.])
                .fill(super::rgb(250, 244, 225));
        });
        let scene = ui.finish();
        let row = &scene["children"][0];
        assert_eq!(row["divided"].as_bool(), Some(true));
        assert_eq!(row["children"][0]["separated"].as_bool(), Some(true));
        let op = &scene["children"][1]["draw"][0];
        assert_eq!(op["op"].as_str(), Some("svg"));
        assert_eq!(op["markup"].as_str(), Some("<svg viewBox='0 0 3 1'/>"));
        assert!(op["fill"].as_array().is_some());
    }

    #[test]
    fn a_held_step_button_declares_its_edges_and_repeats() {
        let mut ui = super::Ui::default();
        ui.button("tempo-up", "+").momentary().repeating();
        let button = &ui.finish()["children"][0];
        assert_eq!(button["momentary"].as_bool(), Some(true));
        assert_eq!(button["repeating"].as_bool(), Some(true));
    }

    use super::*;

    #[test]
    fn native_control_styles_keep_the_same_semantic_input() {
        let mut ui = Ui::default();
        ui.row(|ui| {
            ui.button("play", "Play")
                .icon("media-play")
                .compact()
                .button_style(ButtonStyle::Primary);
            ui.toggle_button("sync", "Sync", true).compact();
            ui.segmented("decks", &["2", "4"], 1).compact();
            ui.slider("speed", 1.).vertical(true).reversed(true);
        })
        .even()
        .panel(PanelStyle::Raised);
        let scene = ui.finish();
        let row = &scene["children"][0];
        assert_eq!(row["even"].as_bool(), Some(true));
        assert_eq!(row["panel"].as_str(), Some("raised"));
        let controls = row["children"].as_array().unwrap();
        assert_eq!(controls[0]["icon"].as_str(), Some("media-play"));
        assert_eq!(controls[0]["compact"].as_bool(), Some(true));
        assert_eq!(controls[1]["selected"].as_bool(), Some(true));
        assert_eq!(controls[2]["type"].as_str(), Some("segmented"));
        assert_eq!(controls[2]["selected"].as_u64(), Some(1));
        assert_eq!(controls[3]["reversed"].as_bool(), Some(true));
    }

    #[test]
    fn a_canvas_can_project_source_envelopes_under_its_own_overlays() {
        let mut ui = Ui::default();
        ui.canvas("track", [200., 80.], |c| {
            c.waveform(
                [0., 0.],
                [200., 80.],
                [0, 400],
                &[&[WaveformBin {
                    min: -0.75,
                    max: 0.9,
                    rms: 0.3,
                    frames: 400,
                }]],
            );
            c.line([100., 0.], [100., 80.])
                .stroke(rgb(255, 255, 255), 1.);
        });
        let scene = ui.finish();
        let ops = &scene["children"][0]["draw"];
        assert_eq!(ops[0]["op"].as_str(), Some("waveform"));
        assert_eq!(ops[0]["channels"][0][0][2].as_f64(), Some(0.3));
        assert_eq!(ops[1]["op"].as_str(), Some("line"));
    }

    #[test]
    fn a_vertical_fader_can_bind_a_meter_of_its_own_audio_node() {
        let mut ui = Ui::default();
        ui.slider("input", 0.25).vertical(true).meter_source(7);
        let scene = ui.finish();
        let fader = &scene["children"][0];
        assert_eq!(fader["meter_source"].as_u64(), Some(7));
        assert_eq!(fader["value"].as_f64(), Some(0.25));
        assert!(fader["meter"].is_null());
    }

    #[test]
    fn a_vertical_fader_can_show_a_signal_independent_of_its_value() {
        let mut ui = Ui::default();
        ui.slider("channel", 0.)
            .vertical(true)
            .meter(0.75, 0.9, false);
        let scene = ui.finish();
        let fader = &scene["children"][0];
        assert_eq!(fader["value"].as_f64(), Some(0.));
        assert_eq!(fader["meter"]["level"].as_f64(), Some(0.75));
        assert_eq!(fader["meter"]["peak"].as_f64(), Some(0.9));
    }

    #[test]
    fn a_program_can_request_a_fine_vertical_fader_without_a_readout() {
        let mut ui = Ui::default();
        ui.slider("tempo", 1.)
            .range(0.5, 2.)
            .step(0.0001)
            .vertical(true)
            .value_label(false)
            .size(42., 160.);
        let scene = ui.finish();
        let fader = &scene["children"][0];
        assert_eq!(fader["step"].as_f64(), Some(0.0001));
        assert_eq!(fader["vertical"].as_bool(), Some(true));
        assert_eq!(fader["value_label"].as_bool(), Some(false));
    }

    #[test]
    fn a_scene_is_plain_data_in_the_order_it_was_described() {
        let mut ui = Ui::default();
        ui.row(|ui| {
            ui.canvas("play", [96., 96.], |c| {
                c.circle([48., 48.], 44.).fill(rgb(230, 40, 40));
                c.arc([48., 48.], 40., 135., 270.)
                    .stroke(rgba(0, 0, 0, 80), 3.);
                c.text("PLAY", [48., 48.])
                    .size(14.)
                    .centered()
                    .fill(rgb(255, 255, 255));
            })
            .describe("Play a tone");
            ui.knob("freq", 440.)
                .range(40., 2000.)
                .label("Frequency")
                .unit("Hz");
        })
        .set("gap", 12);
        ui.button("save", "Save preset").disabled(true);
        let scene = ui.finish();
        assert_eq!(
            scene.to_string(),
            concat!(
                r#"{"type":"column","children":[{"type":"row","children":["#,
                r#"{"type":"canvas","id":"play","size":[96.0,96.0],"draw":["#,
                r#"{"op":"circle","center":[48.0,48.0],"radius":44.0,"fill":[230,40,40,255]},"#,
                r#"{"op":"arc","center":[48.0,48.0],"radius":40.0,"start":135.0,"sweep":270.0,"stroke":[0,0,0,80],"width":3.0},"#,
                r#"{"op":"text","text":"PLAY","at":[48.0,48.0],"size":14.0,"align":"center","fill":[255,255,255,255]}"#,
                r#"],"description":"Play a tone"},"#,
                r#"{"type":"knob","id":"freq","value":440.0,"minimum":40.0,"maximum":2000.0,"label":"Frequency","unit":"Hz"}"#,
                r#"],"gap":12},{"type":"button","id":"save","text":"Save preset","disabled":true}]}"#
            )
        );
    }

    #[test]
    fn what_the_person_did_is_read_from_a_message() {
        let read = |text: &str| Input::parse(&Json::parse(text).unwrap());
        assert_eq!(read(r#"{"input":"click"}"#), Some(Input::Click));
        assert_eq!(
            read(r#"{"input":"press","point":[3,4.5]}"#),
            Some(Input::Press([3., 4.5]))
        );
        assert_eq!(
            read(r#"{"input":"change","value":0.25}"#),
            Some(Input::Change(0.25))
        );
        assert_eq!(
            read(r#"{"input":"toggle","value":true}"#),
            Some(Input::Toggle(true))
        );
        assert_eq!(
            read(r#"{"input":"select","value":2}"#),
            Some(Input::Select(2))
        );
        assert_eq!(
            read(
                r#"{"input":"drop","drop":{"kind":"parameter","payload":{"node":7,"parameter":"rudiment.0"}},"point":[4,5]}"#
            ),
            Some(Input::Drop {
                kind: "parameter".into(),
                payload: Json::object()
                    .with("node", 7)
                    .with("parameter", "rudiment.0")
            })
        );
        // An input from a newer HyprZero is ignored, not misread.
        assert_eq!(read(r#"{"input":"pinch","value":2}"#), None);
        assert_eq!(read(r#"{"input":"press"}"#), None);
    }
}
