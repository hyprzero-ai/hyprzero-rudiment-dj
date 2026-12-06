//! Timer: a one-minute countdown that needs no project.
//!
//! The Rudiment adds three commands to HyprZero's menu. "Open Timer" shows a
//! small floating panel the program draws itself; "Start" and "Stop" work
//! from the menu and from the panel's buttons. While the countdown runs
//! HyprZero sends a tick four times a second: the program draws the panel
//! again and puts the remaining time next to HyprZero's icon in the menu bar.
use hyprzero_rudiment_sdk::prelude::*;
use std::time::{Duration, Instant};

const LENGTH: Duration = Duration::from_secs(60);
const TICK: &str = "clock";

#[derive(Default)]
struct Timer {
    /// When the running countdown ends.
    ends: Option<Instant>,
    /// The panel as HyprZero last asked for it, to have it drawn again.
    panel: Option<View>,
}

/// Minutes and seconds left, counting a started second as a whole one.
fn clock(left: Duration) -> String {
    let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Timer {
    fn left(&self) -> Option<Duration> {
        self.ends
            .map(|ends| ends.saturating_duration_since(Instant::now()))
    }
    /// The panel and the menu bar show the same time.
    fn show(&self, hypr: &Hypr) {
        let text = self.left().map(clock).unwrap_or_default();
        let _ = hypr.app().status(&text);
        if let Some(panel) = &self.panel {
            hypr.redraw(panel);
        }
    }
    fn start(&mut self, hypr: &Hypr) -> Result<()> {
        self.ends = Some(Instant::now() + LENGTH);
        hypr.app().tick_every(TICK, Duration::from_millis(250))?;
        self.show(hypr);
        Ok(())
    }
    fn stop(&mut self, hypr: &Hypr) {
        self.ends = None;
        let _ = hypr.app().stop_ticks(TICK);
        self.show(hypr);
    }
}

impl Rudiment for Timer {
    fn new(_hypr: &Hypr) -> Self {
        Self::default()
    }

    /// The menu's commands. They work with no project open.
    fn command(&mut self, command: &Command, hypr: &Hypr) -> Result<Json> {
        match command.id.as_str() {
            "start" => {
                self.start(hypr)?;
                Ok(Json::from("One minute started"))
            }
            "stop" => {
                self.stop(hypr);
                Ok(Json::from("Stopped"))
            }
            other => Err(Error::failed(format!("Unknown command {other}"))),
        }
    }

    fn view(&mut self, view: &View, ui: &mut Ui, _hypr: &Hypr) {
        if view.surface == Surface::Panel {
            self.panel = Some(view.clone());
        }
        let left = self.left();
        let text = clock(left.unwrap_or(LENGTH));
        let width = view.size[0].max(120.);
        // The time, large, with a bar that empties as it runs out.
        ui.canvas("time", [width, 96.], |c| {
            c.text(&text, [width / 2., 44.])
                .size(48.)
                .centered()
                .fill(rgb(240, 240, 244));
            c.rounded_rect([0., 84.], [width, 6.], 3.)
                .fill(rgb(48, 50, 58));
            if let Some(left) = left {
                let share = left.as_secs_f64() / LENGTH.as_secs_f64();
                c.rounded_rect([0., 84.], [width * share, 6.], 3.)
                    .fill(rgb(255, 140, 32));
            }
        })
        .describe(&format!("{text} left"));
        ui.row(|ui| {
            ui.button("start", if left.is_some() { "Restart" } else { "Start" });
            ui.button("stop", "Stop").disabled(left.is_none());
        });
    }

    fn input(&mut self, _view: &View, element: &str, input: &Input, hypr: &Hypr) -> bool {
        match (element, input) {
            ("start", Input::Click) => {
                if let Err(error) = self.start(hypr) {
                    hypr.log(&format!("Timer: {error}"));
                }
            }
            ("stop", Input::Click) => self.stop(hypr),
            _ => return false,
        }
        true
    }

    fn event(&mut self, event: &Event, hypr: &Hypr) {
        let Event::Tick { id } = event else {
            return;
        };
        if id != TICK {
            return;
        }
        // Time is up: the ticks end with the countdown.
        if self.left().is_some_and(|left| left.is_zero()) {
            self.stop(hypr);
        } else {
            self.show(hypr);
        }
    }
}

rudiment!(Timer);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_started_second_counts_as_a_whole_one() {
        assert_eq!(clock(Duration::from_secs(60)), "1:00");
        assert_eq!(clock(Duration::from_millis(59_001)), "1:00");
        assert_eq!(clock(Duration::from_millis(59_000)), "0:59");
        assert_eq!(clock(Duration::from_millis(1)), "0:01");
        assert_eq!(clock(Duration::ZERO), "0:00");
    }
}
