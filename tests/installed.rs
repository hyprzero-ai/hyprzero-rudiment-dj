//! Actual packaging/install/child process, using only public Hypr SDK APIs.
use ferment_module_api::{Error, ErrorCode, Method, Module, Reply};
use ferment_module_process::{Cancellation, Installed, Process, install};
use hyprzero_rudiment_dj::{
    contract::{DjProbe, OfflineProbe, Report, Scope, Settings, Step, requirements},
    probe,
};
use serde_json::json;
use std::{path::PathBuf, time::Duration};

struct Package {
    root: tempfile::TempDir,
    source: PathBuf,
    installed: Installed,
}

impl Package {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("DJ probe package with spaces");
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_hyprzero-rudiment-dj"))
            .arg("--package")
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let installed = install(&source, &root.path().join("installed")).unwrap();
        Self {
            root,
            source,
            installed,
        }
    }

    fn start(&self) -> Process {
        Process::start(&self.installed, vec![], Duration::from_secs(5)).unwrap()
    }
}

fn invoke(process: &mut Process, settings: Settings) -> Report {
    let output = process
        .invoke(
            OfflineProbe::ID,
            serde_json::to_value(settings).unwrap(),
            &Cancellation::default(),
            |call| {
                Reply::new(
                    call.id,
                    Err(Error::new(
                        ErrorCode::Denied,
                        "Probe needs no host capabilities",
                    )),
                )
            },
        )
        .unwrap();
    serde_json::from_value(output).unwrap()
}

#[test]
fn installed_package_renders_pcm_and_returns_only_bounded_measurements() {
    let package = Package::new();
    assert_eq!(package.installed.manifest().module, DjProbe::descriptor());
    assert_eq!(package.installed.manifest().requires, requirements());
    let again = install(&package.source, &package.root.path().join("installed")).unwrap();
    assert_eq!(again.root(), package.installed.root());
    let mut process = package.start();
    assert_eq!(process.descriptor(), &DjProbe::descriptor());
    let report = invoke(&mut process, Settings::default());
    assert_eq!(report, probe::run(Settings::default()).unwrap());
    assert_eq!(report.scope, Scope::OfflinePcmOnly);
    assert_eq!(report.phases.len(), 5);
    let phases = &report.phases;
    assert_eq!(phases[0].step, Step::ProjectPaused);
    assert!(!phases[0].project_playing);
    assert_eq!(phases[0].master_peak, 0.25);
    assert_eq!(phases[2].project_frame.0, 99_000);
    assert_eq!(phases[2].deck_frames.map(|f| f.0), [384, 384]);
    assert_eq!(phases[2].master_peak, 0.25);
    assert_eq!(phases[3].deck_frames.map(|f| f.0), [384, 512]);
    assert_eq!(phases[3].master_peak, 0.125);
    assert_eq!(phases[4].master_peak, 0.);
    assert_eq!(phases[4].cue_peak, 0.);
    assert_eq!(phases[4].deck_frames, phases[3].deck_frames);
    assert_eq!(phases[4].audio_frame.0, 640);
    assert!(serde_json::to_vec(&report).unwrap().len() < 4096);
    // Reuse and a fresh process both reproduce the report: this offline method
    // does not pretend to own persistent Deck playback in the control process.
    assert_eq!(invoke(&mut process, Settings::default()), report);
    assert_eq!(invoke(&mut package.start(), Settings::default()), report);
}

#[test]
fn invalid_requests_do_not_poison_the_process() {
    let package = Package::new();
    let mut process = package.start();
    for arguments in [
        json!({"sample_rate": 48000, "block_frames": 0}),
        json!({"sample_rate": 0, "block_frames": 128}),
        json!({"sample_rate": 48000, "block_frames": 513}),
        json!({"sample_rate": 48000, "block_frames": 128, "play": true}),
        json!({"sample_rate": "48000", "block_frames": 128}),
    ] {
        let error = process
            .invoke(
                OfflineProbe::ID,
                arguments,
                &Cancellation::default(),
                |call| Reply::new(call.id, Ok(json!({}))),
            )
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Invalid);
        assert_eq!(
            invoke(&mut process, Settings::default()).scope,
            Scope::OfflinePcmOnly
        );
    }
}

#[test]
fn changed_installed_bytes_are_rejected_before_execution() {
    use std::io::Write;
    let package = Package::new();
    let binary = package
        .installed
        .root()
        .join(&package.installed.manifest().entry);
    std::fs::OpenOptions::new()
        .append(true)
        .open(binary)
        .unwrap()
        .write_all(b"tampered")
        .unwrap();
    assert!(Installed::open(package.installed.root()).is_err());
    assert!(Process::start(&package.installed, vec![], Duration::from_secs(5)).is_err());
}

#[test]
fn incompatible_manifest_is_not_installed() {
    let package = Package::new();
    let manifest_path = package.source.join("module.json");
    let original = std::fs::read(&manifest_path).unwrap();
    for (field, value) in [
        ("protocol", json!(999)),
        ("platform", json!("unsupported-os-cpu")),
    ] {
        let mut manifest: serde_json::Value = serde_json::from_slice(&original).unwrap();
        manifest[field] = value;
        std::fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        let destination = package.root.path().join(format!("rejected-{field}"));
        match install(&package.source, &destination) {
            Ok(_) => panic!("Incompatible manifest was installed"),
            Err(error) => assert_eq!(error.code, ErrorCode::Incompatible),
        }
        assert!(
            !destination.exists(),
            "Rejected install left a partial destination"
        );
    }
}

#[test]
fn packaging_never_overwrites_an_existing_destination() {
    let package = Package::new();
    let original = std::fs::read(package.source.join("module.json")).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_hyprzero-rudiment-dj"))
        .arg("--package")
        .arg(&package.source)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(
        std::fs::read(package.source.join("module.json")).unwrap(),
        original
    );
    Installed::open(&package.source).unwrap();
}

#[test]
fn cancelled_launch_does_not_start_a_worker() {
    let package = Package::new();
    let cancellation = Cancellation::default();
    cancellation.cancel();
    match Process::start_cancellable(
        &package.installed,
        vec![],
        Duration::from_secs(5),
        &cancellation,
    ) {
        Ok(_) => panic!("Cancelled launch succeeded"),
        Err(error) => assert_eq!(error.code, ErrorCode::Cancelled),
    }
}
