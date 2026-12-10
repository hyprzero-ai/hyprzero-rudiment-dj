//! The program owns the views. The project owns authored edits and the audio owner owns playback.
mod deck;
mod fx;
mod grid;
mod mixer;
mod node;
mod wave;

use hyprzero_rudiment_sdk::prelude::*;
use node::{DISPLAY_GRACE_TICKS, Node};
use std::{collections::BTreeMap, time::Duration};

#[derive(Default)]
struct Dj {
    nodes: BTreeMap<String, Node>,
    ticking: bool,
}

impl Dj {
    /// SDK input may arrive before a view has ever been drawn.
    fn node(&mut self, view: &View, hypr: &Hypr) -> Result<&mut Node> {
        let node = match self.nodes.entry(view.key()) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => entry.insert(Node::open(view)?),
        };
        if !self.ticking {
            hypr.app()
                .tick_every("dj-display", Duration::from_millis(120))?;
            self.ticking = true;
        }
        Ok(node)
    }
}

impl Rudiment for Dj {
    fn new(_: &Hypr) -> Self {
        Self::default()
    }

    fn command(&mut self, command: &Command, _: &Hypr) -> Result<Json> {
        Err(Error::failed(format!("Unknown DJ command {}", command.id)))
    }

    fn view(&mut self, view: &View, ui: &mut Ui, hypr: &Hypr) {
        let node = match self.node(view, hypr) {
            Ok(node) => node,
            Err(error) => {
                ui.label(&error.to_string());
                return;
            }
        };
        match view.id.as_str() {
            "deck" => deck::draw(ui, view, node),
            "mixer" => mixer::draw(ui, view, node),
            "fx" => fx::draw(ui, view, node),
            _ => {
                ui.label("Unknown DJ view");
            }
        }
        if !node.note.is_empty() {
            ui.label(&node.note);
        }
    }

    fn input(&mut self, view: &View, element: &str, input: &Input, hypr: &Hypr) -> bool {
        let node = match self.node(view, hypr) {
            Ok(node) => node,
            Err(error) => {
                hypr.log(&error.to_string());
                return false;
            }
        };
        node.note.clear();
        let result = match view.id.as_str() {
            "deck" => deck::input(view, node, element, input),
            "mixer" => mixer::input(view, node, element, input),
            "fx" => fx::input(view, node, element, input),
            _ => Ok(false),
        };
        match result {
            Ok(false) => return false,
            Err(error) => {
                node.note = error.to_string();
                hypr.log(&node.note);
            }
            Ok(true) => {}
        }
        if view.id == "deck" {
            node.publish_times(hypr);
        }
        hypr.redraw(view);
        false // redraw above also updates the other surfaces of this instance
    }

    fn event(&mut self, event: &Event, hypr: &Hypr) {
        match event {
            Event::ProjectChanged { project, .. } => {
                self.nodes.retain(|_, node| {
                    if &node.project != project {
                        return true;
                    }
                    match node.reload() {
                        Ok(()) => {
                            hypr.redraw(&node.view);
                            true
                        }
                        Err(error) => {
                            hypr.log(&error.to_string());
                            node.close_display();
                            false
                        }
                    }
                });
            }
            Event::Tick { id } if id == "dj-display" => {
                self.nodes.retain(|_, node| {
                    let result = if node.missed_refreshes == 0 {
                        node.poll(node.wave_visible)
                    } else {
                        Ok(false)
                    }
                    .or_else(|error| {
                        if error.code == "conflict" {
                            // The owner may accept an edit between the tick and ProjectChanged.
                            // Refresh observations only. Never replay a transport or document edit.
                            node.reload().map(|()| true)
                        } else {
                            Err(error)
                        }
                    });
                    let changed = match result {
                        Ok(changed) => changed,
                        Err(error) if error.code == "conflict" => false,
                        Err(error) if error.message == "The project is closed" => {
                            node.close_display();
                            return false;
                        }
                        Err(error) if node.note != error.to_string() => {
                            node.note = error.to_string();
                            true
                        }
                        _ => false,
                    };
                    if node.view.id == "deck" {
                        node.publish_times(hypr);
                    }
                    let readers = match hypr.refresh_views_if(&node.view, changed) {
                        Ok(readers) => readers,
                        Err(error) => {
                            hypr.log(&error.to_string());
                            node.close_display();
                            return false;
                        }
                    };
                    node.release_unobserved_holds(&readers);
                    if readers.is_empty() {
                        node.missed_refreshes = node.missed_refreshes.saturating_add(1);
                        if node.missed_refreshes < DISPLAY_GRACE_TICKS {
                            return true;
                        }
                        if node.missed_refreshes == DISPLAY_GRACE_TICKS {
                            node.close_display();
                        }
                        node.poll_receipts();
                        return node.cue_surface().is_some() || !node.receipts.is_empty();
                    } else {
                        node.missed_refreshes = 0;
                    }
                    node.wave_visible = readers
                        .iter()
                        .any(|surface| matches!(surface, Surface::Tile | Surface::Inspector));
                    true
                });
                if self.nodes.is_empty() && hypr.app().stop_ticks("dj-display").is_ok() {
                    self.ticking = false;
                }
            }
            _ => {}
        }
    }
}
rudiment!(Dj);
