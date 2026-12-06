//! Sound Button: one node with a sound and a face of its own.
//!
//! The package has two halves in one library. The audio half is a processor
//! that runs in the audio thread: a short tone at the node's Frequency. The
//! program half draws the node's body, a red round button, and tells the
//! processor to play when the button is pressed. Frequency is an ordinary
//! parameter of the node: change it in the Inspector, automate it, save it.
use hyprzero_rudiment_sdk::{abi, export_stereo_generator, generator::StereoGenerator, prelude::*};
use std::f64::consts::TAU;

/// The audio half. It only makes samples: no SDK calls, no waiting.
struct Tone {
    rate: f64,
    frequency: f64,
    phase: f64,
    remaining: u32,
}

/// How long one press sounds, in seconds.
const LENGTH: f64 = 0.25;

impl StereoGenerator for Tone {
    const MODULE: &'static str = "local.sound-button";
    const PARAMETERS: u32 = 1;
    const ACTIONS: u32 = 1;
    fn new(sample_rate: u32) -> Self {
        Self {
            rate: f64::from(sample_rate),
            frequency: 440.,
            phase: 0.,
            remaining: 0,
        }
    }
    fn parameter(&mut self, index: u32, value: f64) -> bool {
        if index != 0 || !(40. ..=2000.).contains(&value) {
            return false;
        }
        self.frequency = value;
        true
    }
    fn action(&mut self, input: abi::ActionInput) {
        if input.phase == abi::ACTION_TRIGGER {
            self.remaining = (self.rate * LENGTH).round() as u32;
            self.phase = 0.;
        }
    }
    fn sample(&mut self) -> [f32; 2] {
        if self.remaining == 0 {
            return [0.; 2];
        }
        // A short fade at both ends keeps the tone free of clicks.
        let left = f64::from(self.remaining) / self.rate;
        let envelope = (left / 0.02).min(1.) * ((LENGTH - left) / 0.004).clamp(0., 1.);
        let sample = (0.2 * envelope * (TAU * self.phase).sin()) as f32;
        self.phase = (self.phase + self.frequency / self.rate).fract();
        self.remaining -= 1;
        [sample; 2]
    }
    fn stop(&mut self) {
        self.remaining = 0;
    }
}

export_stereo_generator!(Tone);

/// The program half: the node's face.
#[derive(Default)]
struct Face {
    held: std::collections::BTreeSet<String>,
}

impl Rudiment for Face {
    fn new(_hypr: &Hypr) -> Self {
        Self::default()
    }
    fn command(&mut self, command: &Command, _hypr: &Hypr) -> Result<Json> {
        Err(Error::failed(format!("Unknown command {}", command.id)))
    }

    fn view(&mut self, view: &View, ui: &mut Ui, _hypr: &Hypr) {
        let side = view.size[0].min(view.size[1]).max(24.);
        let middle = [side / 2., side / 2.];
        let colour = if self.held.contains(&view.key()) {
            rgb(255, 110, 90)
        } else {
            rgb(225, 35, 35)
        };
        ui.canvas("play", [side, side], |c| {
            c.circle(middle, side / 2. - 4.).fill(rgb(60, 12, 12));
            c.circle(middle, side / 2. - 10.).fill(colour);
            c.text("PLAY", middle)
                .size(side / 6.)
                .centered()
                .fill(rgb(255, 255, 255));
        })
        .describe("Play the tone");
    }

    fn input(&mut self, view: &View, element: &str, input: &Input, hypr: &Hypr) -> bool {
        if element != "play" {
            return false;
        }
        match input {
            Input::Press(_) => {
                self.held.insert(view.key());
                // The node this view draws is the audio node itself.
                if let Some(project) = &view.project
                    && let Err(error) =
                        project.action(&view.instance, "play-tone", Phase::Trigger, [0.5, 0.5])
                {
                    hypr.log(&format!("Sound Button: {error}"));
                }
            }
            Input::Release(_) | Input::Cancel => {
                self.held.remove(&view.key());
            }
            _ => return false,
        }
        true
    }
}

rudiment!(Face);
