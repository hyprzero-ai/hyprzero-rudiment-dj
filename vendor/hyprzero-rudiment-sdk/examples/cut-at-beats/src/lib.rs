//! Cut at Beats: a Rudiment program without sound or interface of its own.
//!
//! Its command asks HyprZero's beat analyzer for the beats of every audio
//! clip on the Timeline, cuts each clip at its beats in one step of Undo and
//! writes a report into the package's own folder.
use hyprzero_rudiment_sdk::prelude::*;

struct CutAtBeats;

impl Rudiment for CutAtBeats {
    fn new(_hypr: &Hypr) -> Self {
        Self
    }
    fn command(&mut self, command: &Command, hypr: &Hypr) -> Result<Json> {
        match command.id.as_str() {
            "cut" => cut(command, hypr),
            other => Err(Error::failed(format!("Unknown command {other}"))),
        }
    }
}

/// Every page of one kind of the composition's entities.
fn entities(project: &Project, kind: &str) -> Result<Vec<Json>> {
    let mut items = Vec::new();
    let mut offset = 0;
    loop {
        let page = project.query(
            "entities",
            Json::object()
                .with("kind", kind)
                .with("offset", offset)
                .with("limit", 32),
        )?;
        let page = &page["value"];
        items.extend(page["items"].as_array().unwrap_or_default().iter().cloned());
        match page["next_offset"].as_u64() {
            Some(next) => offset = next,
            None => return Ok(items),
        }
    }
}

/// Timeline beats strictly inside a clip for source times in seconds.
/// `start` is the clip's first beat; `offset` and `length` are seconds of its
/// source; the clip plays its source at the source's own speed.
fn cuts(beats: &[f64], start: f64, offset: f64, length: f64, bpm: f64) -> Vec<f64> {
    let per_second = bpm / 60.;
    beats
        .iter()
        .filter(|&&time| time > offset + 0.01 && time < offset + length - 0.01)
        .map(|time| start + (time - offset) * per_second)
        .collect()
}

fn cut(command: &Command, hypr: &Hypr) -> Result<Json> {
    let project = command
        .project
        .as_ref()
        .ok_or_else(|| Error::failed("Open a project and run the command from it"))?;
    let status = project.status()?;
    let epoch = status["current"]["epoch"].clone();
    let bpm = project.query("overview", Json::object())?["value"]["tempo_bpm"]
        .as_f64()
        .ok_or_else(|| Error::failed("The project has no tempo"))?;
    let materials = entities(project, "materials")?;

    let mut edits = Vec::new();
    let mut report = format!("Cut at Beats · project tempo {bpm} BPM\n");
    for clip in entities(project, "clips")? {
        let (id, clip) = (clip["id"].clone(), &clip["value"]);
        // A clip counts its length in beats, in seconds or in source units.
        let seconds = match clip["unit"].as_str() {
            Some("seconds") => 1.,
            Some("source units") => clip["unit_seconds"].as_f64().unwrap_or(0.),
            _ => 0.,
        };
        let resource = materials
            .iter()
            .find(|m| m["id"] == clip["material"])
            .and_then(|m| m["value"]["resources"][0].as_str().map(str::to_owned));
        let (Some(resource), true) = (resource, seconds > 0.) else {
            report.push_str(&format!(
                "clip {id}: skipped, it does not play a file at its own speed\n"
            ));
            continue;
        };
        // The analyzer waits for the result; the first call installs its model.
        let grid = project.module(
            "ferment.media",
            "analyzeBeats",
            Json::object()
                .with("epoch", epoch.clone())
                .with("resource", resource.as_str()),
        )?;
        let beats: Vec<f64> = grid["data"]["beats"]
            .as_array()
            .unwrap_or_default()
            .iter()
            .filter_map(Json::as_f64)
            .collect();
        let at = cuts(
            &beats,
            clip["start"].as_f64().unwrap_or(0.),
            clip["offset"].as_f64().unwrap_or(0.) * seconds,
            clip["length"].as_f64().unwrap_or(0.) * seconds,
            bpm,
        );
        report.push_str(&format!(
            "clip {id}: {resource}, {} beats found, detected {} BPM, {} cuts\n",
            beats.len(),
            grid["data"]["detected_bpm"],
            at.len()
        ));
        if !at.is_empty() {
            edits.push((
                "split-clips",
                Json::object()
                    .with("clips", Json::Array(vec![id]))
                    .with("at", at),
            ));
        }
    }

    let pieces = edits.len();
    if pieces > 0 {
        project.edit("Cut at beats", edits)?;
    }
    let path = hypr.data_dir()?.join("cut-at-beats-report.txt");
    std::fs::write(&path, &report)?;
    Ok(Json::from(format!(
        "Cut {pieces} clips at their beats. Report: {}",
        path.display()
    )))
}

rudiment!(CutAtBeats);

#[cfg(test)]
mod tests {
    use super::cuts;

    #[test]
    fn beats_inside_the_clip_become_timeline_beats() {
        // A clip at beat 8 that starts half a second into a 120 BPM recording.
        let beats = [0.0, 0.5, 1.0, 1.5, 2.0, 2.5];
        assert_eq!(cuts(&beats, 8., 0.5, 1.5, 120.), vec![9., 10.]);
        // At half the project tempo the same seconds are half as many beats.
        assert_eq!(cuts(&beats, 8., 0.5, 1.5, 60.), vec![8.5, 9.]);
        assert!(cuts(&beats, 0., 3., 1., 120.).is_empty());
    }
}
