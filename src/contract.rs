//! Experimental control descriptor, deliberately NOT the live Deck contract.
use ferment_media_control::{
    ReleaseQuery, Released, WaveformProgressReply, WaveformQuery, WaveformReply,
};
use ferment_module_api::{ApiVersion, Effect, Id, Method, Module, ModuleDescriptor};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub struct DjProbe;
pub struct OfflineProbe;
pub struct HostWaveform;
pub struct HostWaveformProgress;
pub struct ReleaseHostWaveform;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub sample_rate: u32,
    pub block_frames: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            block_frames: 128,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub scope: Scope,
    pub sample_rate: u32,
    pub block_frames: u16,
    pub phases: Vec<Phase>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    OfflinePcmOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    ProjectPaused,
    ProjectStarted,
    ProjectSeekAndPause,
    DeckAPaused,
    StopAll,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    pub step: Step,
    pub audio_frame: Id,
    pub project_frame: Id,
    pub project_playing: bool,
    pub deck_frames: [Id; 2],
    pub decks_playing: [bool; 2],
    pub master_peak: f32,
    pub cue_peak: f32,
}

impl Method for OfflineProbe {
    const ID: &'static str = "offlineProbe";
    const DESCRIPTION: &'static str = "Run a bounded offline PCM probe with generated samples; does not play audio or change a project. Returns measurements, never audio buffers.";
    const EFFECT: Effect = Effect::Read;
    const AGENT: bool = true;
    type Input = Settings;
    type Output = Report;
}

/// A real nested SDK call. The package owns no decoder, paths or waveform cache.
impl Method for HostWaveform {
    const ID: &'static str = "hostWaveform";
    const DESCRIPTION: &'static str = "Query the host's shared waveform service through its typed SDK. Requires a granted resource and project epoch; no playback or project edit.";
    const EFFECT: Effect = Effect::Read;
    const AGENT: bool = true;
    type Input = WaveformQuery;
    type Output = WaveformReply;
}
impl Method for HostWaveformProgress {
    const ID: &'static str = "hostWaveformProgress";
    const DESCRIPTION: &'static str = "Poll the host's progressive waveform service. Partial peaks carry decoded coverage, never playback authority. Uses the same source grants and releaseHostWaveform lifetime.";
    const EFFECT: Effect = Effect::Read;
    const AGENT: bool = true;
    type Input = WaveformQuery;
    type Output = WaveformProgressReply;
}

impl Method for ReleaseHostWaveform {
    const ID: &'static str = "releaseHostWaveform";
    const DESCRIPTION: &'static str = "Release this consumer's host waveform view, without cancelling other views or audio playback.";
    const EFFECT: Effect = Effect::Read;
    const AGENT: bool = true;
    type Input = ReleaseQuery;
    type Output = Released;
}

pub fn requirements() -> Vec<ferment_module_process::Requirement> {
    use ferment_media_control::{Media, ReadWaveform, ReadWaveformProgress, ReleaseWaveform};
    [
        ReadWaveform::descriptor(),
        ReleaseWaveform::descriptor(),
        ReadWaveformProgress::descriptor(),
    ]
    .into_iter()
    .map(|method| ferment_module_process::Requirement {
        module: Media::descriptor().id,
        method: method.id,
        effect: method.effect,
    })
    .collect()
}

impl Module for DjProbe {
    fn descriptor() -> ModuleDescriptor {
        ModuleDescriptor {
            id: "ferment.rudiment.dj.probe".into(),
            name: "DJ boundary probe (not a live instrument)".into(),
            version: ApiVersion { major: 1, minor: 2 },
            methods: vec![
                OfflineProbe::descriptor(),
                HostWaveform::descriptor(),
                HostWaveformProgress::descriptor(),
                ReleaseHostWaveform::descriptor(),
            ],
        }
    }
}
