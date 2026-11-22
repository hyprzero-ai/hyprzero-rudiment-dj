//! Runs only bounded synthetic PCM. Allocates on the control thread before
//! render, opens no devices/files, and returns no PCM through the control API.
use crate::{
    audio::{Frame, Rig, Source},
    contract::{Phase, Report, Scope, Settings, Step},
};
use ferment_module_api::{Error, ErrorCode, Id, Result};

pub fn run(settings: Settings) -> Result<Report> {
    if !(8_000..=192_000).contains(&settings.sample_rate)
        || !(1..=512).contains(&settings.block_frames)
    {
        return Err(Error::invalid(
            "Probe requires 8000..192000 Hz and 1..512 frames",
        ));
    }
    let block = usize::from(settings.block_frames);
    // Distinct channels let tests detect accidental shared heads/routing.
    let a = vec![[0.5, 0.]; block * 8];
    let b = vec![[0., 0.25]; block * 8];
    let mut rig = Rig::new(
        Source::prepare(&a, settings.sample_rate).map_err(internal)?,
        Source::prepare(&b, settings.sample_rate).map_err(internal)?,
    )
    .map_err(internal)?;
    rig.decks[0].play().map_err(internal)?;
    rig.decks[1].play().map_err(internal)?;
    rig.mixer.set_cue([false, true]);
    let mut master = vec![[0.; 2]; block];
    let mut cue = vec![[0.; 2]; block];
    let mut phases = Vec::with_capacity(5);
    for step in [
        Step::ProjectPaused,
        Step::ProjectStarted,
        Step::ProjectSeekAndPause,
        Step::DeckAPaused,
        Step::StopAll,
    ] {
        match step {
            Step::ProjectPaused => {}
            Step::ProjectStarted => rig.project_play(true),
            Step::ProjectSeekAndPause => {
                rig.project_seek(99_000);
                rig.project_play(false);
            }
            Step::DeckAPaused => rig.decks[0].pause(),
            Step::StopAll => rig.stop_all(),
        }
        rig.render(&mut master, &mut cue).map_err(internal)?;
        let project = rig.project_playback();
        let decks = rig.decks.each_ref().map(|deck| deck.playback());
        phases.push(Phase {
            step,
            audio_frame: Id(rig.audio_frame()),
            project_frame: Id(project.frame),
            project_playing: project.playing,
            deck_frames: decks.map(|d| Id(d.frame)),
            decks_playing: decks.map(|d| d.playing),
            master_peak: peak(&master),
            cue_peak: peak(&cue),
        });
    }
    Ok(Report {
        scope: Scope::OfflinePcmOnly,
        sample_rate: settings.sample_rate,
        block_frames: settings.block_frames,
        phases,
    })
}

fn peak(frames: &[Frame]) -> f32 {
    frames
        .iter()
        .flatten()
        .fold(0., |peak, value| peak.max(value.abs()))
}

fn internal(error: crate::audio::Error) -> Error {
    Error::new(
        ErrorCode::Internal,
        format!("Offline probe invariant: {error:?}"),
    )
}
