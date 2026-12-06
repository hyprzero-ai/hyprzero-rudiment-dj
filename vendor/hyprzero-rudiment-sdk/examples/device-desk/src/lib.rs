//! Device Desk: one fader that hardware and the network share, with no
//! project open.
//!
//! The panel lists the computer's MIDI ports. Listening to an input shows its
//! messages, and controller 1 moves the Level fader with soft takeover: the
//! hardware fader is ignored until it reaches where Level stands. Level goes
//! out three ways: as controller 1 to the chosen MIDI output, as four DMX
//! slots over Art-Net, and as the OSC message `/desk/level`. The same OSC
//! message arriving on port 9001 sets Level. MIDI goes through HyprZero; OSC
//! and DMX are plain UDP the program sends and receives itself.
use hyprzero_rudiment_sdk::prelude::*;
use std::time::Duration;

/// The controller that moves Level and that Level is sent as.
const CONTROLLER: u8 = 1;
const KEEP_LIT: &str = "dmx";
/// Where the desk listens for OSC, and how often it looks.
const OSC_IN_PORT: u16 = 9001;
const LISTEN: &str = "osc";

struct Desk {
    panel: Option<View>,
    /// The ports as HyprZero listed them: ID and name.
    inputs: Vec<(String, String)>,
    outputs: Vec<(String, String)>,
    /// The chosen ports, by place in the lists above.
    input: Option<usize>,
    output: Option<usize>,
    /// The last message from the input, for the person to read.
    heard: String,
    /// 0 to 1.
    level: f64,
    pickup: Pickup,
    dmx_to: String,
    osc_to: String,
    lights: Option<ArtNet>,
    /// The port OSC arrives at, once the panel has been shown.
    osc_in: Option<OscIn>,
    /// What went wrong last, if anything.
    trouble: String,
}

impl Default for Desk {
    fn default() -> Self {
        Self {
            panel: None,
            inputs: Vec::new(),
            outputs: Vec::new(),
            input: None,
            output: None,
            heard: String::new(),
            level: 0.,
            pickup: Pickup::default(),
            dmx_to: "127.0.0.1".into(),
            osc_to: "127.0.0.1:9000".into(),
            lights: None,
            osc_in: None,
            trouble: String::new(),
        }
    }
}

/// A 7-bit controller value for a level of 0 to 1.
fn seven_bits(level: f64) -> u8 {
    (level.clamp(0., 1.) * 127.).round() as u8
}

/// A message as people write it: `B0 01 40`.
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The level a control-change message for `CONTROLLER` carries, on any
/// channel.
fn controller_level(bytes: &[u8]) -> Option<f64> {
    match bytes {
        [status, controller, value] if status & 0xF0 == 0xB0 && *controller == CONTROLLER => {
            Some(f64::from(*value & 0x7F) / 127.)
        }
        _ => None,
    }
}

impl Desk {
    fn find_ports(&mut self, hypr: &Hypr) {
        let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
        match hypr.app().midi_ports() {
            Ok(found) => {
                for port in found["ports"].as_array().unwrap_or_default() {
                    let (Some(id), Some(name)) = (port["id"].as_str(), port["name"].as_str())
                    else {
                        continue;
                    };
                    match port["direction"].as_str() {
                        Some("input") => inputs.push((id.to_owned(), name.to_owned())),
                        Some("output") => outputs.push((id.to_owned(), name.to_owned())),
                        _ => {}
                    }
                }
                self.trouble = found["error"].as_str().unwrap_or_default().to_owned();
            }
            Err(error) => self.trouble = error.to_string(),
        }
        // A chosen port keeps its place only while it is still there.
        let keep =
            |chosen: Option<usize>, before: &[(String, String)], now: &[(String, String)]| {
                let id = &before.get(chosen?)?.0;
                now.iter().position(|(other, _)| other == id)
            };
        let input = keep(self.input, &self.inputs, &inputs);
        let output = keep(self.output, &self.outputs, &outputs);
        if input.is_none()
            && let Some((port, _)) = self.input.and_then(|i| self.inputs.get(i))
        {
            let _ = hypr.app().midi_close_input(port);
        }
        if output.is_none()
            && let Some((port, _)) = self.output.and_then(|i| self.outputs.get(i))
        {
            let _ = hypr.app().midi_close_output(port);
        }
        self.input = input;
        self.output = output;
        self.inputs = inputs;
        self.outputs = outputs;
    }

    /// Level goes out to everything the desk drives.
    fn send(&mut self, hypr: &Hypr) {
        let mut trouble = Vec::new();
        if let Some((port, _)) = self.output.and_then(|at| self.outputs.get(at)) {
            let message = [0xB0, CONTROLLER, seven_bits(self.level)];
            if let Err(error) = hypr.app().midi_send(port, &message) {
                trouble.push(format!("MIDI: {error}"));
            }
        }
        let slot = (self.level.clamp(0., 1.) * 255.).round() as u8;
        if self.lights.is_none() {
            match ArtNet::to(&self.dmx_to, 0) {
                Ok(lights) => {
                    self.lights = Some(lights);
                    // Nodes forget a frame after a few seconds: keep it lit.
                    let _ = hypr.app().tick_every(KEEP_LIT, Duration::from_secs(1));
                }
                Err(error) => trouble.push(format!("DMX: {error}")),
            }
        }
        if let Some(lights) = &mut self.lights
            && let Err(error) = lights.send(&[slot; 4])
        {
            trouble.push(format!("DMX: {error}"));
        }
        let sent =
            Osc::to(&self.osc_to).and_then(|osc| osc.send("/desk/level", &[self.level.into()]));
        if let Err(error) = sent {
            trouble.push(format!("OSC: {error}"));
        }
        self.trouble = trouble.join("; ");
    }

    fn listen(&mut self, to: Option<usize>, hypr: &Hypr) {
        if let Some((old, _)) = self.input.and_then(|at| self.inputs.get(at)) {
            let _ = hypr.app().midi_close_input(old);
        }
        self.input = to;
        self.heard.clear();
        self.pickup.release();
        if let Some((port, _)) = to.and_then(|at| self.inputs.get(at))
            && let Err(error) = hypr.app().midi_listen(port)
        {
            self.trouble = format!("MIDI: {error}");
            self.input = None;
        }
    }
}

impl Rudiment for Desk {
    fn new(_hypr: &Hypr) -> Self {
        Self::default()
    }

    fn command(&mut self, command: &Command, _hypr: &Hypr) -> Result<Json> {
        Err(Error::failed(format!("Unknown command {}", command.id)))
    }

    fn view(&mut self, view: &View, ui: &mut Ui, hypr: &Hypr) {
        if self.panel.is_none() {
            self.find_ports(hypr);
            // Nothing waits on the port: a tick looks at what has arrived.
            match OscIn::listen(OSC_IN_PORT) {
                Ok(listener) => {
                    self.osc_in = Some(listener);
                    let _ = hypr.app().tick_every(LISTEN, Duration::from_millis(50));
                }
                Err(error) => self.trouble = format!("OSC in: {error}"),
            }
        }
        self.panel = Some(view.clone());
        let names = |ports: &[(String, String)]| {
            let mut names = vec!["None".to_owned()];
            names.extend(ports.iter().map(|(_, name)| name.clone()));
            names
        };
        fn borrowed(names: &[String]) -> Vec<&str> {
            names.iter().map(String::as_str).collect()
        }
        let (inputs, outputs) = (names(&self.inputs), names(&self.outputs));
        ui.row(|ui| {
            ui.label("MIDI in");
            ui.select(
                "input",
                &borrowed(&inputs),
                self.input.map_or(0, |at| at + 1),
            );
            ui.button("find", "Find ports");
        });
        ui.label(if self.heard.is_empty() {
            "Nothing heard yet"
        } else {
            &self.heard
        });
        ui.row(|ui| {
            ui.label("MIDI out");
            ui.select(
                "output",
                &borrowed(&outputs),
                self.output.map_or(0, |at| at + 1),
            );
        });
        ui.slider("level", self.level).range(0., 1.).label("Level");
        ui.label(&format!(
            "Level {:.0}% · controller {CONTROLLER} {}",
            self.level * 100.,
            if self.pickup.caught() || self.input.is_none() {
                "moves it"
            } else {
                "waits to reach it"
            }
        ));
        ui.row(|ui| {
            ui.label("DMX to");
            ui.text_field("dmx", &self.dmx_to);
        });
        ui.row(|ui| {
            ui.label("OSC to");
            ui.text_field("osc", &self.osc_to);
        });
        if self.osc_in.is_some() {
            ui.label(&format!("OSC in: /desk/level on port {OSC_IN_PORT}"));
        }
        if !self.trouble.is_empty() {
            ui.label(&self.trouble).color(rgb(255, 120, 90));
        }
    }

    fn input(&mut self, _view: &View, element: &str, input: &Input, hypr: &Hypr) -> bool {
        match (element, input) {
            ("find", Input::Click) => self.find_ports(hypr),
            ("input", Input::Select(choice)) => self.listen(choice.checked_sub(1), hypr),
            ("output", Input::Select(choice)) => {
                let next = choice.checked_sub(1).filter(|&at| at < self.outputs.len());
                if self.output != next
                    && let Some((port, _)) = self.output.and_then(|at| self.outputs.get(at))
                    && let Err(error) = hypr.app().midi_close_output(port)
                {
                    self.trouble = error.to_string();
                    return true;
                }
                self.output = next;
                self.send(hypr);
            }
            ("level", Input::Change(level) | Input::Commit(level)) => {
                self.level = level.clamp(0., 1.);
                // Moved by hand on screen: the hardware has to reach it again.
                self.pickup.release();
                self.send(hypr);
            }
            ("dmx", Input::Text(to)) => {
                self.dmx_to = to.trim().to_owned();
                // The old node goes dark; the next frame opens the new one.
                self.lights = None;
                self.send(hypr);
            }
            ("osc", Input::Text(to)) => {
                self.osc_to = to.trim().to_owned();
                self.send(hypr);
            }
            _ => return false,
        }
        true
    }

    fn event(&mut self, event: &Event, hypr: &Hypr) {
        match event {
            Event::Midi { bytes, .. } => {
                self.heard = hex(bytes);
                if let Some(control) = controller_level(bytes)
                    && let Some(level) = self.pickup.take(control, self.level)
                {
                    self.level = level;
                    self.send(hypr);
                }
            }
            Event::Tick { id } if id == LISTEN => {
                let heard = self.osc_in.as_ref().map(OscIn::poll).unwrap_or_default();
                // The last level of this look wins.
                let level = heard.iter().rev().find_map(|(address, arguments)| {
                    match (address.as_str(), arguments.first()) {
                        ("/desk/level", Some(OscArg::Float(level))) => Some(f64::from(*level)),
                        ("/desk/level", Some(OscArg::Int(level))) => Some(f64::from(*level)),
                        _ => None,
                    }
                });
                let Some(level) = level else {
                    return;
                };
                self.level = level.clamp(0., 1.);
                // Moved from the network: the hardware has to reach it again.
                self.pickup.release();
                self.send(hypr);
            }
            Event::Tick { id } if id == KEEP_LIT => {
                let slot = (self.level.clamp(0., 1.) * 255.).round() as u8;
                if let Some(lights) = &mut self.lights {
                    let _ = lights.send(&[slot; 4]);
                }
                return;
            }
            _ => return,
        }
        if let Some(panel) = &self.panel {
            hypr.redraw(panel);
        }
    }
}

rudiment!(Desk);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_desk_s_controller_carries_a_level() {
        assert_eq!(controller_level(&[0xB0, 1, 127]), Some(1.));
        assert_eq!(controller_level(&[0xB3, 1, 0]), Some(0.));
        assert_eq!(controller_level(&[0xB0, 7, 64]), None);
        assert_eq!(controller_level(&[0x90, 1, 64]), None);
        assert_eq!(controller_level(&[0xB0, 1]), None);
        assert_eq!(seven_bits(0.5), 64);
        assert_eq!(seven_bits(2.), 127);
        assert_eq!(hex(&[0xB0, 1, 64]), "B0 01 40");
    }
}
