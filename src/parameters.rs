pub(crate) const COUNT: usize = 41;

pub(crate) struct Parameter {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub unit: &'static str,
    pub range: [f64; 3],
    pub toggle: bool,
}
const fn parameter(
    id: &'static str,
    name: &'static str,
    group: &'static str,
    unit: &'static str,
    range: [f64; 3],
) -> Parameter {
    Parameter {
        id,
        name,
        group,
        unit,
        range,
        toggle: false,
    }
}
// Stable native slot order, also checked against the source manifest.
pub(crate) const PARAMETERS: [Parameter; COUNT] = [
    parameter("crossfade", "Crossfader", "Mixer", "", [0., 1., 0.5]),
    parameter("gain-a", "Gain A", "Channel A", "linear", [0., 2., 1.]),
    parameter("gain-b", "Gain B", "Channel B", "linear", [0., 2., 1.]),
    Parameter {
        toggle: true,
        ..parameter("cue-a", "Cue A", "Headphones", "", [0., 1., 0.])
    },
    Parameter {
        toggle: true,
        ..parameter("cue-b", "Cue B", "Headphones", "", [0., 1., 0.])
    },
    parameter("fader-a", "Fader A", "Channel A", "linear", [0., 1., 1.]),
    parameter("fader-b", "Fader B", "Channel B", "linear", [0., 1., 1.]),
    parameter("low-a", "Low A", "Channel A", "dB", [-15., 15., 0.]),
    parameter("mid-a", "Mid A", "Channel A", "dB", [-15., 15., 0.]),
    parameter("high-a", "High A", "Channel A", "dB", [-15., 15., 0.]),
    parameter(
        "filter-a",
        "Filter A · LP / HP",
        "Channel A",
        "",
        [-1., 1., 0.],
    ),
    parameter("low-b", "Low B", "Channel B", "dB", [-15., 15., 0.]),
    parameter("mid-b", "Mid B", "Channel B", "dB", [-15., 15., 0.]),
    parameter("high-b", "High B", "Channel B", "dB", [-15., 15., 0.]),
    parameter(
        "filter-b",
        "Filter B · LP / HP",
        "Channel B",
        "",
        [-1., 1., 0.],
    ),
    parameter(
        "master-level",
        "Master level",
        "Mixer",
        "linear",
        [0., 1., 1.],
    ),
    parameter(
        "cue-level",
        "Headphone level",
        "Headphones",
        "linear",
        [0., 1., 1.],
    ),
    // Append, never renumber native slots. Existing projects keep their data;
    // the ordinary mixer now bypasses its legacy crossfader at centre gain.
    Parameter {
        toggle: true,
        ..parameter(
            "crossfade-bypass",
            "Bypass legacy crossfader",
            "Legacy",
            "",
            [0., 1., 1.],
        )
    },
    parameter("gain-c", "Gain C", "Channel C", "linear", [0.0, 2.0, 1.0]),
    Parameter {
        toggle: true,
        ..parameter("cue-c", "Cue C", "Headphones", "", [0.0, 1.0, 0.0])
    },
    parameter("fader-c", "Fader C", "Channel C", "linear", [0.0, 1.0, 1.0]),
    parameter("low-c", "Low C", "Channel C", "dB", [-15.0, 15.0, 0.0]),
    parameter("mid-c", "Mid C", "Channel C", "dB", [-15.0, 15.0, 0.0]),
    parameter("high-c", "High C", "Channel C", "dB", [-15.0, 15.0, 0.0]),
    parameter(
        "filter-c",
        "Filter C · LP / HP",
        "Channel C",
        "",
        [-1.0, 1.0, 0.0],
    ),
    parameter("gain-d", "Gain D", "Channel D", "linear", [0.0, 2.0, 1.0]),
    Parameter {
        toggle: true,
        ..parameter("cue-d", "Cue D", "Headphones", "", [0.0, 1.0, 0.0])
    },
    parameter("fader-d", "Fader D", "Channel D", "linear", [0.0, 1.0, 1.0]),
    parameter("low-d", "Low D", "Channel D", "dB", [-15.0, 15.0, 0.0]),
    parameter("mid-d", "Mid D", "Channel D", "dB", [-15.0, 15.0, 0.0]),
    parameter("high-d", "High D", "Channel D", "dB", [-15.0, 15.0, 0.0]),
    parameter(
        "filter-d",
        "Filter D · LP / HP",
        "Channel D",
        "",
        [-1.0, 1.0, 0.0],
    ),
    Parameter {
        toggle: true,
        ..parameter(
            "four-decks",
            "Show four decks",
            "Mixer",
            "",
            [0.0, 1.0, 0.0],
        )
    },
    parameter("send-1-a", "Send 1 A", "Channel A", "linear", [0., 1., 0.]),
    parameter("send-2-a", "Send 2 A", "Channel A", "linear", [0., 1., 0.]),
    parameter("send-1-b", "Send 1 B", "Channel B", "linear", [0., 1., 0.]),
    parameter("send-2-b", "Send 2 B", "Channel B", "linear", [0., 1., 0.]),
    parameter("send-1-c", "Send 1 C", "Channel C", "linear", [0., 1., 0.]),
    parameter("send-2-c", "Send 2 C", "Channel C", "linear", [0., 1., 0.]),
    parameter("send-1-d", "Send 1 D", "Channel D", "linear", [0., 1., 0.]),
    parameter("send-2-d", "Send 2 D", "Channel D", "linear", [0., 1., 0.]),
];
