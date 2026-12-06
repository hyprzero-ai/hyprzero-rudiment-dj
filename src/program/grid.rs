use hyprzero_rudiment_sdk::prelude::*;

/// A detected grid is a suggestion for the currently bound source.
#[derive(Default)]
pub(super) enum Analysis {
    #[default]
    Idle,
    Pending,
    Ready(Json),
}

impl Analysis {
    pub(super) fn waiting(&self) -> bool {
        matches!(self, Self::Pending)
    }

    pub(super) fn suggestion(&self) -> Option<&Json> {
        match self {
            Self::Ready(grid) => Some(grid),
            _ => None,
        }
    }

    pub(super) fn receive(&mut self, reply: Result<Json>) -> String {
        *self = Self::Idle;
        let reply = match reply {
            Ok(reply) => reply,
            Err(error) => return error.to_string(),
        };
        if reply["status"].as_str() == Some("pending") {
            *self = Self::Pending;
            return format!(
                "Finding beat grid · {}",
                reply["stage"].as_str().unwrap_or("analyzing")
            );
        }
        let data = &reply["data"];
        if reply["status"].as_str() == Some("ready")
            && data["readiness"].as_str() == Some("predicted_grid")
            && data["total_segments"].as_u64() == Some(1)
        {
            let segment = &data["segments"][0];
            if let (Some(anchor), Some(bpm)) =
                (segment["first_seconds"].as_f64(), segment["bpm"].as_f64())
                && (0. ..=1e9).contains(&anchor)
                && (1. ..=1000.).contains(&bpm)
            {
                *self = Self::Ready(
                    Json::object()
                        .with("anchor_seconds", anchor)
                        .with("bpm", bpm)
                        .with("meter", segment["meter"].clone())
                        .with("downbeat_phase", segment["downbeat_phase"].clone()),
                );
                return format!("Detected {bpm:.2} BPM");
            }
        }
        if reply["status"].as_str() == Some("ready") {
            match data["readiness"].as_str() {
                Some("no_pulse") => return "No pulse found".to_owned(),
                Some("events_only") => return "Beats found without a regular grid".to_owned(),
                Some("predicted_grid") => {
                    if let Some(count) = data["total_segments"].as_u64().filter(|n| *n > 1) {
                        return format!("Variable tempo · {count} grid segments");
                    }
                }
                _ => {}
            }
        }
        reply["message"]
            .as_str()
            .unwrap_or("No uniform beat grid found")
            .to_owned()
    }
}

pub(super) fn draw(
    ui: &mut Ui,
    source: &Json,
    analysis: &Analysis,
    detected_bpm: Option<f64>,
    has_playhead: bool,
) {
    let authored = &source["grid"];
    if authored.is_null()
        && let Some(bpm) = detected_bpm
    {
        ui.label(&format!("Detected grid · {bpm:.2} BPM"));
    }
    ui.flow(|ui| {
        if analysis.suggestion().is_none() {
            ui.button(
                "analyze",
                if detected_bpm.is_some() && authored.is_null() {
                    "Review detected grid"
                } else {
                    "Check beat analysis"
                },
            )
            .disabled(source["resource"].is_null() || analysis.waiting());
        }
        if authored.is_null() {
            ui.button("new-grid", "Set grid")
                .disabled(source["resource"].is_null());
            if analysis.suggestion().is_some() {
                ui.button("adopt-grid", "Adopt detected grid");
            }
        } else {
            ui.button("grid-anchor", "First beat here")
                .disabled(!has_playhead);
            ui.button("clear-grid", "Clear grid");
        }
    });
    if authored.is_null() {
        return;
    }
    for (id, label, value) in [
        (
            "grid-bpm",
            "Grid BPM",
            authored["bpm"].as_f64().unwrap_or(120.).to_string(),
        ),
        (
            "grid-anchor-seconds",
            "First beat (s)",
            authored["anchor_seconds"]
                .as_f64()
                .unwrap_or(0.)
                .to_string(),
        ),
        (
            "grid-meter",
            "Beats per bar (0 = unknown)",
            authored["meter"].as_u64().unwrap_or(0).to_string(),
        ),
        (
            "grid-phase",
            "Downbeat offset (−1 = unknown)",
            authored["downbeat_phase"]
                .as_i64()
                .unwrap_or(-1)
                .to_string(),
        ),
    ] {
        ui.row(|ui| {
            ui.label(label);
            ui.text_field(id, &value)
                .grow()
                .disabled(id == "grid-phase" && authored["meter"].is_null());
        });
    }
}

pub(super) fn change(
    element: &str,
    input: &Input,
    grid: &Json,
    suggestion: Option<&Json>,
    head: Option<f64>,
) -> Result<Option<(&'static str, Json)>> {
    let edit = match (element, input) {
        ("new-grid" | "adopt-grid", Input::Click) if !grid.is_null() => {
            return Err(Error::failed("The track already has an authored grid"));
        }
        ("new-grid", Input::Click) => (
            "Set deck grid",
            Json::object().with("anchor_seconds", 0.).with("bpm", 120.),
        ),
        ("adopt-grid", Input::Click) => (
            "Adopt deck beat grid",
            suggestion
                .cloned()
                .ok_or_else(|| Error::failed("Detect a uniform beat grid first"))?,
        ),
        ("clear-grid", Input::Click) => ("Clear deck grid", Json::Null),
        ("grid-anchor", Input::Click) if !grid.is_null() => (
            "Set first deck beat",
            grid.clone().with(
                "anchor_seconds",
                head.ok_or_else(|| Error::failed("The audio playhead is not ready"))?,
            ),
        ),
        ("grid-bpm" | "grid-anchor-seconds" | "grid-meter" | "grid-phase", Input::Text(text))
            if !grid.is_null() =>
        {
            ("Edit deck grid", edit_field(grid, element, text.trim())?)
        }
        _ => return Ok(None),
    };
    Ok(Some(edit))
}

fn edit_field(grid: &Json, field: &str, text: &str) -> Result<Json> {
    let mut result = grid.clone();
    match field {
        "grid-bpm" | "grid-anchor-seconds" => {
            let (key, range, error) = if field == "grid-bpm" {
                ("bpm", 1. ..=1000., "Grid tempo is 1–1000 BPM")
            } else {
                (
                    "anchor_seconds",
                    0. ..=1e9,
                    "Enter a source time from 0 to 1000000000 seconds",
                )
            };
            let value = text
                .parse::<f64>()
                .ok()
                .filter(|n| range.contains(n))
                .ok_or_else(|| Error::failed(error))?;
            result.set(key, value);
        }
        "grid-meter" => {
            let meter = if text.is_empty() {
                Some(0)
            } else {
                text.parse::<u32>().ok()
            }
            .filter(|v| *v <= 32)
            .ok_or_else(|| Error::failed("Beats per bar must be 0–32"))?;
            result.set(
                "meter",
                if meter == 0 {
                    Json::Null
                } else {
                    Json::from(meter)
                },
            );
            if result["downbeat_phase"]
                .as_u64()
                .is_some_and(|p| p >= u64::from(meter))
            {
                result.set("downbeat_phase", Json::Null);
            }
        }
        _ => {
            let meter = grid["meter"]
                .as_i64()
                .ok_or_else(|| Error::failed("Set beats per bar first"))?;
            let phase = if text.is_empty() {
                Some(-1)
            } else {
                text.parse::<i64>().ok()
            }
            .filter(|v| (-1..meter).contains(v))
            .ok_or_else(|| {
                Error::failed("The downbeat offset must be inside the bar, or −1 for unknown")
            })?;
            result.set(
                "downbeat_phase",
                if phase < 0 {
                    Json::Null
                } else {
                    Json::from(phase)
                },
            );
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manual() -> Json {
        change("new-grid", &Input::Click, &Json::Null, None, Some(19.))
            .unwrap()
            .unwrap()
            .1
    }

    fn update(grid: &Json, field: &str, text: &str) -> Result<Json> {
        Ok(change(field, &Input::Text(text.into()), grid, None, None)?
            .unwrap()
            .1)
    }

    #[test]
    fn a_manual_grid_starts_at_zero_and_keeps_exact_bar_corrections() {
        let grid = manual();
        assert_eq!(grid["anchor_seconds"].as_f64(), Some(0.));
        let grid = update(&grid, "grid-anchor-seconds", "0.137").unwrap();
        let grid = update(&grid, "grid-meter", "7").unwrap();
        let grid = update(&grid, "grid-phase", "6").unwrap();
        assert_eq!(grid["anchor_seconds"].as_f64(), Some(0.137));
        assert_eq!(grid["downbeat_phase"].as_u64(), Some(6));
        let grid = update(&grid, "grid-meter", "4").unwrap();
        assert!(grid["downbeat_phase"].is_null());
        assert!(update(&grid, "grid-phase", "4").is_err());
        assert!(update(&grid, "grid-meter", "3.8").is_err());
        assert!(update(&grid, "grid-meter", "0").unwrap()["meter"].is_null());
    }

    #[test]
    fn inspection_distinguishes_tempo_changes_and_tracks_without_a_pulse() {
        let mut analysis = Analysis::Idle;
        for (readiness, segments, expected) in [
            ("predicted_grid", 3, "Variable tempo · 3 grid segments"),
            ("events_only", 0, "Beats found without a regular grid"),
            ("no_pulse", 0, "No pulse found"),
        ] {
            let data = Json::object()
                .with("readiness", readiness)
                .with("total_segments", segments);
            let reply = Json::object().with("status", "ready").with("data", data);
            assert_eq!(analysis.receive(Ok(reply)), expected);
            assert!(analysis.suggestion().is_none());
        }
    }

    #[test]
    fn analysis_stops_after_an_error_and_only_an_explicit_adopt_edits_the_grid() {
        let mut analysis = Analysis::Pending;
        analysis.receive(Err(Error::new("limit", "Too many beat analysis views")));
        assert!(!analysis.waiting());
        assert!(analysis.suggestion().is_none());
        let segment = Json::object()
            .with("first_seconds", 0.25)
            .with("bpm", 120.)
            .with("meter", 4)
            .with("downbeat_phase", 2);
        let data = Json::object()
            .with("readiness", "predicted_grid")
            .with("total_segments", 1)
            .with("segments", Json::array([segment]));
        let reply = Json::object()
            .with("status", "ready")
            .with("data", data.clone());
        analysis.receive(Ok(reply));
        let suggestion = analysis.suggestion().unwrap();
        let (_, accepted) = change(
            "adopt-grid",
            &Input::Click,
            &Json::Null,
            Some(suggestion),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(accepted["anchor_seconds"].as_f64(), Some(0.25));
        assert_eq!(accepted["downbeat_phase"].as_u64(), Some(2));
        assert!(
            change(
                "adopt-grid",
                &Input::Click,
                &manual(),
                Some(suggestion),
                None
            )
            .is_err()
        );
        analysis.receive(Ok(Json::object()
            .with("status", "ready")
            .with("data", data.with("total_segments", 2))));
        assert!(analysis.suggestion().is_none());
    }
}
