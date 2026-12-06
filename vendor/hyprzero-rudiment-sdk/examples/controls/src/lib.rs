//! Controls: one node with every control a program can ask HyprZero to draw.
//!
//! What the person sets is kept in the node's saved state in the project, so
//! it survives a restart, travels with the project and follows Undo.
use hyprzero_rudiment_sdk::prelude::*;
use std::collections::BTreeMap;

const MODES: [&str; 3] = ["Soft", "Hard", "Wild"];

/// What one node shows. Each node of this kind has its own.
#[derive(Clone, PartialEq)]
struct Panel {
    presses: u64,
    level: f64,
    mix: f64,
    on: bool,
    name: String,
    mode: usize,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            presses: 0,
            level: 0.5,
            mix: 25.,
            on: false,
            name: "Hello".into(),
            mode: 0,
        }
    }
}
impl Panel {
    fn read(state: &Json) -> Self {
        let default = Self::default();
        Self {
            presses: state["presses"].as_u64().unwrap_or(default.presses),
            level: state["level"].as_f64().unwrap_or(default.level),
            mix: state["mix"].as_f64().unwrap_or(default.mix),
            on: state["on"].as_bool().unwrap_or(default.on),
            name: state["name"].as_str().map_or(default.name, str::to_owned),
            mode: (state["mode"].as_u64().unwrap_or(0) as usize).min(MODES.len() - 1),
        }
    }
    fn write(&self) -> Json {
        Json::object()
            .with("presses", self.presses)
            .with("level", self.level)
            .with("mix", self.mix)
            .with("on", self.on)
            .with("name", self.name.as_str())
            .with("mode", self.mode)
    }
}

#[derive(Default)]
struct Controls {
    /// The panels by node, as last read from the project or set by the person.
    panels: BTreeMap<String, Panel>,
    /// The views drawn so far: drawn again when their node's state changes.
    views: Vec<View>,
}

impl Rudiment for Controls {
    fn new(_hypr: &Hypr) -> Self {
        Self::default()
    }
    fn command(&mut self, command: &Command, _hypr: &Hypr) -> Result<Json> {
        Err(Error::failed(format!("Unknown command {}", command.id)))
    }

    fn view(&mut self, view: &View, ui: &mut Ui, _hypr: &Hypr) {
        if !self
            .views
            .iter()
            .any(|v| v.key() == view.key() && v.surface == view.surface)
        {
            self.views.push(view.clone());
        }
        let Ok(panel) = self.panel(view) else {
            ui.label("Could not read this panel's saved settings.");
            return;
        };
        ui.column(|ui| {
            ui.label(&format!("Pressed {} times", panel.presses));
            ui.row(|ui| {
                ui.button("press", "Press");
                ui.toggle("on", panel.on).label("On");
            });
            ui.row(|ui| {
                ui.knob("level", panel.level).label("Level").range(0., 1.);
                ui.slider("mix", panel.mix)
                    .label("Mix")
                    .range(0., 100.)
                    .unit("%");
            });
            ui.text_field("name", &panel.name).label("Name");
            ui.select("mode", &MODES, panel.mode).label("Mode");
            ui.label(&format!(
                "{} · {} · {} · level {:.2} · mix {:.0}%",
                panel.name,
                MODES[panel.mode],
                if panel.on { "on" } else { "off" },
                panel.level,
                panel.mix
            ));
        });
    }

    fn input(&mut self, view: &View, element: &str, input: &Input, hypr: &Hypr) -> bool {
        let Some(mut panel) = self.panels.get(&view.key()).cloned() else {
            return false;
        };
        // A knob or slider reports every step of a drag as Change and its end
        // as Commit. Only the end becomes a step of the project's Undo.
        let mut save = true;
        match (element, input) {
            ("press", Input::Click) => panel.presses += 1,
            ("on", Input::Toggle(on)) => panel.on = *on,
            ("level", Input::Change(value)) => (panel.level, save) = (*value, false),
            ("level", Input::Commit(value)) => panel.level = *value,
            ("mix", Input::Change(value)) => (panel.mix, save) = (*value, false),
            ("mix", Input::Commit(value)) => panel.mix = *value,
            ("name", Input::Text(text)) => panel.name = text.clone(),
            ("mode", Input::Select(index)) if *index < MODES.len() => panel.mode = *index,
            _ => return false,
        }
        if save && let Err(error) = store(view, &panel) {
            hypr.log(&format!("Controls: {error}"));
        }
        self.panels.insert(view.key(), panel);
        true
    }

    fn event(&mut self, event: &Event, hypr: &Hypr) {
        let Event::ProjectChanged { project, .. } = event else {
            return;
        };
        // An Undo or another editor may have changed a node's saved state.
        for view in &self.views {
            if view.project.as_ref() != Some(project) {
                continue;
            }
            let Ok(saved) = load(view) else {
                continue;
            };
            if self.panels.get(&view.key()) != Some(&saved) {
                self.panels.insert(view.key(), saved);
                hypr.redraw(view);
            }
        }
    }
}

impl Controls {
    /// The node's panel: what is kept here, else what the project has saved.
    fn panel(&mut self, view: &View) -> Result<&Panel> {
        Ok(match self.panels.entry(view.key()) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => entry.insert(load(view)?),
        })
    }
}

fn node(view: &View) -> Result<(&Project, u64)> {
    let project = view
        .project
        .as_ref()
        .ok_or_else(|| Error::failed("The view belongs to no project"))?;
    let id = view
        .instance
        .parse()
        .map_err(|_| Error::failed("The view is not a node"))?;
    Ok((project, id))
}

fn load(view: &View) -> Result<Panel> {
    let (project, id) = node(view)?;
    let saved = project.query("program-node", Json::object().with("id", id))?;
    Ok(Panel::read(&saved["value"]["state"]))
}

fn store(view: &View, panel: &Panel) -> Result<()> {
    let (project, id) = node(view)?;
    project.edit(
        "Controls: change",
        vec![(
            "set-program-node-state",
            Json::object().with("id", id).with("state", panel.write()),
        )],
    )?;
    Ok(())
}

rudiment!(Controls);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_survives_its_saved_form_and_fills_what_is_missing() {
        let panel = Panel {
            presses: 3,
            level: 0.75,
            mix: 40.,
            on: true,
            name: "Lead".into(),
            mode: 2,
        };
        assert!(Panel::read(&panel.write()) == panel);
        assert!(Panel::read(&Json::Null) == Panel::default());
        assert_eq!(Panel::read(&Json::object().with("mode", 9)).mode, 2);
    }
}
