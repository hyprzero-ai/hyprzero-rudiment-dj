//! XY Pad: a node with sound and a pad the program draws.
//!
//! The audio half is a sine whose pitch follows the pad from left to right
//! and whose volume follows it from bottom to top while the pad is held. The
//! program half draws the pad in the node's body and sends the pointer to
//! the processor as the steps of one hold.
use hyprzero_rudiment_sdk::{abi, export_stereo_generator, generator::StereoGenerator, prelude::*};
use std::f64::consts::TAU;

struct Pad {
    rate: f64,
    phase: f64,
    frequency: f64,
    gain: f64,
    target: f64,
}
impl StereoGenerator for Pad {
    const MODULE: &'static str = "local.xy-pad";
    const PARAMETERS: u32 = 0;
    const ACTIONS: u32 = 1;
    fn new(rate: u32) -> Self {
        Self {
            rate: f64::from(rate),
            phase: 0.,
            frequency: 220.,
            gain: 0.,
            target: 0.,
        }
    }
    fn parameter(&mut self, _: u32, _: f64) -> bool {
        false
    }
    fn action(&mut self, input: abi::ActionInput) {
        let [x, y] = input.position;
        match input.phase {
            abi::ACTION_DOWN | abi::ACTION_MOVE => {
                self.frequency = 110. * 2_f64.powf(x * 3.);
                self.target = 0.18 * (1. - y);
            }
            abi::ACTION_UP | abi::ACTION_CANCEL => self.target = 0.,
            _ => {}
        }
    }
    fn sample(&mut self) -> [f32; 2] {
        self.gain +=
            (self.target - self.gain).clamp(-1. / (self.rate * 0.005), 1. / (self.rate * 0.005));
        let sample = (self.gain * (TAU * self.phase).sin()) as f32;
        self.phase = (self.phase + self.frequency / self.rate).fract();
        [sample; 2]
    }
    fn stop(&mut self) {
        self.gain = 0.;
        self.target = 0.;
    }
}
export_stereo_generator!(Pad);

/// The program half: the pad in the node's body.
#[derive(Default)]
struct Face {
    /// Where the pad is held, from 0 to 1 on both axes, top left first.
    held: std::collections::BTreeMap<String, [f64; 2]>,
}

/// The room the pad takes in a view, in points.
fn pad_size(view: &View) -> [f64; 2] {
    [view.size[0].max(48.), view.size[1].max(48.)]
}

/// A point of the pad's canvas as the processor wants it.
fn position(at: [f64; 2], size: [f64; 2]) -> [f64; 2] {
    [
        (at[0] / size[0]).clamp(0., 1.),
        (at[1] / size[1]).clamp(0., 1.),
    ]
}

impl Rudiment for Face {
    fn new(_hypr: &Hypr) -> Self {
        Self::default()
    }
    fn command(&mut self, command: &Command, _hypr: &Hypr) -> Result<Json> {
        Err(Error::failed(format!("Unknown command {}", command.id)))
    }

    fn view(&mut self, view: &View, ui: &mut Ui, _hypr: &Hypr) {
        let [width, height] = pad_size(view);
        ui.canvas("pad", [width, height], |c| {
            c.rounded_rect([0., 0.], [width, height], 6.)
                .fill(rgb(28, 30, 36));
            c.line([0., height / 2.], [width, height / 2.])
                .stroke(rgb(64, 68, 80), 1.);
            c.line([width / 2., 0.], [width / 2., height])
                .stroke(rgb(64, 68, 80), 1.);
            if let Some([x, y]) = self.held.get(&view.key()).copied() {
                c.circle([x * width, y * height], 9.)
                    .fill(rgb(255, 140, 32));
            }
        })
        .describe("Hold and move: pitch left to right, volume bottom to top");
    }

    fn input(&mut self, view: &View, element: &str, input: &Input, hypr: &Hypr) -> bool {
        if element != "pad" {
            return false;
        }
        let size = pad_size(view);
        let (phase, at) = match input {
            Input::Press(at) => (Phase::Down, Some(position(*at, size))),
            Input::Move(at) if self.held.contains_key(&view.key()) => {
                (Phase::Move, Some(position(*at, size)))
            }
            Input::Release(at) => (Phase::Up, Some(position(*at, size))),
            Input::Cancel => (Phase::Cancel, self.held.get(&view.key()).copied()),
            _ => return false,
        };
        if let (Phase::Down | Phase::Move, Some(at)) = (phase, at) {
            self.held.insert(view.key(), at);
        } else {
            self.held.remove(&view.key());
        }
        // The node this view draws is the audio node itself.
        if let Some(project) = &view.project
            && let Err(error) =
                project.action(&view.instance, "touch", phase, at.unwrap_or([0.5, 0.5]))
        {
            hypr.log(&format!("XY Pad: {error}"));
        }
        true
    }
}

rudiment!(Face);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pad_reports_where_it_is_held_from_zero_to_one() {
        assert_eq!(position([100., 35.], [200., 140.]), [0.5, 0.25]);
        // A drag that leaves the pad stays at its edge.
        assert_eq!(position([-20., 400.], [200., 140.]), [0., 1.]);
    }
}
