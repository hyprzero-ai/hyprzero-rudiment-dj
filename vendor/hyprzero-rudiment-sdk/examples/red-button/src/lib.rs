//! Red Button: a Rudiment that draws its own node in the graph.
//!
//! The node's body is a red round button the program paints on a canvas. It
//! shows the project's tempo. A click raises the tempo by one BPM as an
//! ordinary step of Undo, and the number follows the project whoever changes
//! it: the person, the agent or an Undo. The button is lighter while held.
use hyprzero_rudiment_sdk::prelude::*;

#[derive(Default)]
struct RedButton {
    held: std::collections::BTreeSet<String>,
    /// The views drawn so far, each with the tempo it shows.
    shown: Vec<(View, Option<f64>)>,
}

impl Rudiment for RedButton {
    fn new(_hypr: &Hypr) -> Self {
        Self::default()
    }
    fn command(&mut self, command: &Command, _hypr: &Hypr) -> Result<Json> {
        Err(Error::failed(format!("Unknown command {}", command.id)))
    }

    fn view(&mut self, view: &View, ui: &mut Ui, _hypr: &Hypr) {
        let bpm = view
            .project
            .as_ref()
            .and_then(|project| tempo(project).ok());
        self.remember(view, bpm);
        // One square canvas that fills the node's body.
        let side = view.size[0].min(view.size[1]).max(24.);
        let middle = [side / 2., side / 2.];
        let colour = if self.held.contains(&view.key()) {
            rgb(255, 110, 90)
        } else {
            rgb(225, 35, 35)
        };
        let label = bpm.map_or_else(|| "?".to_owned(), |bpm| format!("{bpm:.0}"));
        ui.canvas("button", [side, side], |c| {
            c.circle(middle, side / 2. - 4.).fill(rgb(60, 12, 12));
            c.circle(middle, side / 2. - 10.).fill(colour);
            c.text(&label, middle)
                .size(side / 5.)
                .centered()
                .fill(rgb(255, 255, 255));
        })
        .describe("Raise the tempo by one BPM");
    }

    fn input(&mut self, view: &View, element: &str, input: &Input, hypr: &Hypr) -> bool {
        if element != "button" {
            return false;
        }
        match input {
            Input::Press(_) => {
                self.held.insert(view.key());
            }
            Input::Cancel => {
                self.held.remove(&view.key());
            }
            Input::Release(_) => {
                self.held.remove(&view.key());
                if let Some(project) = &view.project
                    && let Err(error) = faster(project)
                {
                    hypr.log(&format!("Red Button: {error}"));
                }
            }
            _ => return false,
        }
        true
    }

    fn event(&mut self, event: &Event, hypr: &Hypr) {
        let Event::ProjectChanged { project, .. } = event else {
            return;
        };
        let now = tempo(project).ok();
        // Draw again only the views of this project whose number is stale.
        for (view, shown) in &self.shown {
            if view.project.as_ref() == Some(project) && *shown != now {
                hypr.redraw(view);
            }
        }
    }
}

impl RedButton {
    fn remember(&mut self, view: &View, bpm: Option<f64>) {
        let known = self
            .shown
            .iter_mut()
            .find(|(v, _)| v.key() == view.key() && v.surface == view.surface);
        match known {
            Some(entry) => *entry = (view.clone(), bpm),
            None => self.shown.push((view.clone(), bpm)),
        }
    }
}

fn tempo(project: &Project) -> Result<f64> {
    project.query("overview", Json::object())?["value"]["tempo_bpm"]
        .as_f64()
        .ok_or_else(|| Error::failed("The project has no tempo"))
}

/// One BPM faster, as one step of the project's Undo.
fn faster(project: &Project) -> Result<()> {
    let bpm = tempo(project)?;
    project.edit(
        "Red Button: faster",
        vec![("set-tempo", Json::object().with("bpm", bpm + 1.))],
    )?;
    Ok(())
}

rudiment!(RedButton);
