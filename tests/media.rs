//! Real installed extension -> typed host callback -> existing waveform DSP.
//! The reader is deterministic/in-memory here; no file decoder or audio device.
use ferment_media_api::{Preview, PreviewKind, PreviewReader, PreviewSnapshot, WaveformBuilder};
use ferment_media_control::{
    Media, Quality, ReadWaveform, ReleaseQuery, ReleaseWaveform, Service, WaveformProgressReply,
    WaveformQuery, WaveformReply,
};
use ferment_module_api::{ErrorCode, Id, Method, Module, Result};
use ferment_module_host::{Client, Policy, Registry};
use ferment_module_process::{Cancellation, Installed, Process, Session, SessionStatus, install};
use hyprzero_rudiment_dj::contract::{HostWaveform, HostWaveformProgress, ReleaseHostWaveform};
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
    time::Duration,
};

struct ReaderState {
    pending: bool,
    granted: bool,
    owners: BTreeSet<String>,
    calls: usize,
    cancels: usize,
}
struct Reader {
    waveform: Arc<Preview>,
    partial: Arc<Preview>,
    state: Mutex<ReaderState>,
}
impl Reader {
    fn new() -> Arc<Self> {
        let mut builder = WaveformBuilder::new(48_000, 2, 0, 1, 16).unwrap();
        builder
            .push(&[0., 0.5, -0.75, -0.25, 1., 0., -0.5, 0.75])
            .unwrap();
        Arc::new(Self {
            partial: Arc::new(Preview::Waveform(builder.snapshot(Some(8)))),
            waveform: Arc::new(Preview::Waveform(builder.finish())),
            state: Mutex::new(ReaderState {
                pending: true,
                granted: true,
                owners: BTreeSet::new(),
                calls: 0,
                cancels: 0,
            }),
        })
    }
}
impl PreviewReader for Reader {
    fn request(
        &self,
        scope: u64,
        owner: &str,
        resource: &str,
        _kind: PreviewKind,
    ) -> std::result::Result<PreviewSnapshot, String> {
        let mut state = self.state.lock().unwrap();
        state.calls += 1;
        if !state.granted || scope != 7 || resource != "fixture" {
            return Err("Resource /private/fixture.wav is not granted".into());
        }
        state.owners.insert(owner.into());
        Ok(PreviewSnapshot {
            ticket: 1,
            pending: state.pending,
            result: Some(Ok(if state.pending {
                self.partial.clone()
            } else {
                self.waveform.clone()
            })),
        })
    }
    fn cancel(&self, owner: &str) {
        let mut state = self.state.lock().unwrap();
        state.owners.remove(owner);
        state.cancels += 1;
    }
}

struct Host {
    _directory: tempfile::TempDir,
    installed: Installed,
    registry: Registry<Service>,
    service: Service,
    reader: Arc<Reader>,
    policy: Policy,
}
impl Host {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let package = directory.path().join("media package");
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_hyprzero-rudiment-dj"))
            .args([std::ffi::OsStr::new("--package"), package.as_os_str()])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let installed = install(&package, &directory.path().join("installed")).unwrap();
        let reader = Reader::new();
        Self {
            _directory: directory,
            installed,
            registry: ferment_media_control::registry().unwrap(),
            service: Service::new(Id(7), reader.clone()).unwrap(),
            reader,
            policy: Policy::new(Client::Extension),
        }
    }
    fn start(&self) -> Process {
        Process::start(
            &self.installed,
            vec![Media::descriptor()],
            Duration::from_secs(5),
        )
        .unwrap()
    }
    fn grant(&mut self) {
        for method in Media::descriptor().methods {
            self.policy
                .allow("ferment.media", &method.id, method.effect);
        }
    }
    fn call<M: Method>(&mut self, process: &mut Process, input: M::Input) -> Result<M::Output> {
        let output = process.invoke(
            M::ID,
            serde_json::to_value(input).unwrap(),
            &Cancellation::default(),
            |call| {
                self.registry
                    .dispatch(&mut self.service, &self.policy, &call)
            },
        )?;
        Ok(serde_json::from_value(output).unwrap())
    }
}
fn query(view: &str) -> WaveformQuery {
    WaveformQuery {
        epoch: Id(7),
        view: view.into(),
        resource: "fixture".into(),
        start_frame: Id(0),
        end_frame: Id(4),
        pixels: 2,
        channel_offset: 0,
        max_channels: 2,
        quality: Quality::Overview,
    }
}
fn release(view: &str) -> ReleaseQuery {
    ReleaseQuery {
        epoch: Id(7),
        view: view.into(),
    }
}

#[test]
fn installed_dj_forwards_partial_waveforms_and_rechecks_revocation() {
    let mut host = Host::new();
    host.grant();
    let mut process = host.start();
    let mut request = query("streaming-deck");
    request.end_frame = Id(8);
    let WaveformProgressReply::Progress {
        ticket,
        data,
        expected_frames,
    } = host
        .call::<HostWaveformProgress>(&mut process, request.clone())
        .unwrap()
    else {
        panic!("the independent process must forward partial SDK data");
    };
    assert_eq!(ticket, Id(1));
    assert_eq!(expected_frames, Some(Id(8)));
    assert_eq!(data.prepared_frames, Id(4));
    assert_eq!(data.channels[0].last().unwrap().frames, Id(0));
    host.reader.state.lock().unwrap().pending = false;
    assert!(matches!(
        host.call::<HostWaveformProgress>(&mut process, request.clone())
            .unwrap(),
        WaveformProgressReply::Ready { .. }
    ));
    host.reader.state.lock().unwrap().granted = false;
    assert_eq!(
        host.call::<HostWaveformProgress>(&mut process, request)
            .unwrap_err()
            .code,
        ErrorCode::Unavailable
    );
}

#[test]
fn separate_installed_package_reuses_host_preparation_across_views_and_worker_restarts() {
    let mut host = Host::new();
    host.grant();
    let mut process = host.start();
    assert_eq!(
        host.call::<HostWaveform>(&mut process, query("deck-a"))
            .unwrap(),
        WaveformReply::Pending { ticket: Id(1) }
    );
    host.reader.state.lock().unwrap().pending = false;
    let reply = host
        .call::<HostWaveform>(&mut process, query("deck-a"))
        .unwrap();
    let WaveformReply::Ready { data, .. } = &reply else {
        panic!("expected ready")
    };
    assert_eq!(data.sample_rate, 48_000);
    assert_eq!(data.channels.len(), 2);
    assert_eq!(
        (data.channels[0][0].min, data.channels[0][0].max),
        (-0.75, 0.)
    );
    assert_eq!(
        (data.channels[0][1].min, data.channels[0][1].max),
        (-0.5, 1.)
    );
    assert_eq!(
        (data.channels[1][0].min, data.channels[1][0].max),
        (-0.25, 0.5)
    );
    assert_eq!(data.channels[0][0].frames, Id(2));
    assert_eq!(
        host.call::<HostWaveform>(&mut process, query("deck-b"))
            .unwrap(),
        reply
    );
    assert_eq!(host.reader.state.lock().unwrap().owners.len(), 1);
    assert!(
        host.call::<ReleaseHostWaveform>(&mut process, release("deck-a"))
            .unwrap()
            .released
    );
    assert_eq!(host.reader.state.lock().unwrap().cancels, 0);

    // The composition root can retain authorized preparation across an explicit
    // control-process replacement; a restart is never an implicit permission.
    drop(process);
    let mut process = host.start();
    assert_eq!(
        host.call::<HostWaveform>(&mut process, query("deck-b"))
            .unwrap(),
        reply
    );
    assert_eq!(host.reader.state.lock().unwrap().owners.len(), 1);
    host.call::<ReleaseHostWaveform>(&mut process, release("deck-b"))
        .unwrap();
    assert_eq!(host.reader.state.lock().unwrap().cancels, 1);
    assert!(host.reader.state.lock().unwrap().owners.is_empty());
}

#[test]
fn installed_manifest_is_not_a_grant_and_revocation_or_stale_epoch_blocks_reads() {
    let mut host = Host::new();
    let mut process = host.start();
    assert_eq!(
        host.call::<HostWaveform>(&mut process, query("a"))
            .unwrap_err()
            .code,
        ErrorCode::Denied
    );
    assert_eq!(host.reader.state.lock().unwrap().calls, 0);
    host.grant();
    host.reader.state.lock().unwrap().pending = false;
    host.call::<HostWaveform>(&mut process, query("a")).unwrap();
    host.policy.revoke("ferment.media", ReadWaveform::ID);
    assert_eq!(
        host.call::<HostWaveform>(&mut process, query("a"))
            .unwrap_err()
            .code,
        ErrorCode::Denied
    );
    assert_eq!(host.reader.state.lock().unwrap().calls, 1);
    host.grant();
    let mut stale = query("a");
    stale.epoch = Id(6);
    assert_eq!(
        host.call::<HostWaveform>(&mut process, stale)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    assert_eq!(host.reader.state.lock().unwrap().calls, 1);
    host.reader.state.lock().unwrap().granted = false;
    let error = host
        .call::<HostWaveform>(&mut process, query("a"))
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Unavailable);
    assert!(!error.message.contains("/private"));
    host.service.close();
    assert!(host.reader.state.lock().unwrap().owners.is_empty());
    assert_eq!(
        host.call::<HostWaveform>(&mut process, query("a"))
            .unwrap_err()
            .code,
        ErrorCode::Cancelled
    );
}

#[test]
fn absent_or_incompatible_host_is_not_silently_replaced_by_plugin_decoding() {
    let mut host = Host::new();
    host.grant();
    let mut absent = Process::start(&host.installed, vec![], Duration::from_secs(5)).unwrap();
    assert_eq!(
        host.call::<HostWaveform>(&mut absent, query("a"))
            .unwrap_err()
            .code,
        ErrorCode::Unavailable
    );
    let mut changed = Media::descriptor();
    changed.version.major += 1;
    let mut incompatible =
        Process::start(&host.installed, vec![changed], Duration::from_secs(5)).unwrap();
    assert_eq!(
        host.call::<HostWaveform>(&mut incompatible, query("a"))
            .unwrap_err()
            .code,
        ErrorCode::Incompatible
    );
    assert_eq!(host.reader.state.lock().unwrap().calls, 0);
}

#[test]
fn detail_and_wire_validation_use_the_same_public_contract_through_ipc() {
    let mut host = Host::new();
    host.grant();
    host.reader.state.lock().unwrap().pending = false;
    let mut process = host.start();
    let mut detail = query("a");
    detail.quality = Quality::Samples;
    detail.pixels = 100;
    let WaveformReply::Ready { data, .. } = host
        .call::<HostWaveform>(&mut process, detail.clone())
        .unwrap()
    else {
        panic!("expected ready")
    };
    assert_eq!(data.channels[0].len(), 4);
    assert!(!data.needs_detail);
    assert_eq!(
        data.channels[0].iter().map(|b| b.min).collect::<Vec<_>>(),
        [0., -0.75, 1., -0.5]
    );
    detail.pixels = 1025;
    assert_eq!(
        host.call::<HostWaveform>(&mut process, detail)
            .unwrap_err()
            .code,
        ErrorCode::Invalid
    );
    assert_eq!(host.reader.state.lock().unwrap().calls, 1);
    let mut numeric_id = serde_json::to_value(query("a")).unwrap();
    numeric_id["epoch"] = 7.into();
    let result = process.invoke(
        HostWaveform::ID,
        numeric_id,
        &Cancellation::default(),
        |_| panic!("invalid numeric Id reached host"),
    );
    assert_eq!(result.unwrap_err().code, ErrorCode::Invalid);
    // Release itself requires its exact capability, not a broad Read switch.
    host.policy.revoke("ferment.media", ReleaseWaveform::ID);
    assert_eq!(
        host.call::<ReleaseHostWaveform>(&mut process, release("a"))
            .unwrap_err()
            .code,
        ErrorCode::Denied
    );
    host.service.close();
    assert!(host.reader.state.lock().unwrap().owners.is_empty());
}

#[test]
fn retained_session_uses_real_typed_peer_with_live_grants_and_explicit_shutdown() {
    let mut host = Host::new();
    host.grant();
    let session = Session::new(
        Arc::new(Installed::open(host.installed.root()).unwrap()),
        vec![Media::descriptor()],
        Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(session.status(), SessionStatus::Idle);
    let mut callbacks = Vec::new();
    let mut read = |host: &mut Host| -> Result<WaveformReply> {
        let value = session.invoke(
            HostWaveform::ID,
            serde_json::to_value(query("a")).unwrap(),
            &Cancellation::default(),
            |call, cancel| {
                assert!(!cancel.is_cancelled());
                callbacks.push(call.id);
                host.registry
                    .dispatch(&mut host.service, &host.policy, &call)
            },
        )?;
        Ok(serde_json::from_value(value).unwrap())
    };
    assert_eq!(
        read(&mut host).unwrap(),
        WaveformReply::Pending { ticket: Id(1) }
    );
    host.reader.state.lock().unwrap().pending = false;
    assert!(matches!(
        read(&mut host).unwrap(),
        WaveformReply::Ready { .. }
    ));
    host.policy.revoke("ferment.media", ReadWaveform::ID);
    assert_eq!(read(&mut host).unwrap_err().code, ErrorCode::Denied);
    assert_eq!(
        session.status(),
        SessionStatus::Ready,
        "domain refusal is not a crash"
    );
    host.grant();
    read(&mut host).unwrap();
    assert_eq!(
        callbacks,
        [Id(1), Id(2), Id(3), Id(4)],
        "Peer identity persists across calls"
    );
    assert_eq!(host.reader.state.lock().unwrap().owners.len(), 1);

    // Both lifetimes are owned explicitly here. Desktop media wiring is a
    // separate integration step, not implied by this installed SDK harness.
    host.service.close();
    session.close();
    let end = std::time::Instant::now() + Duration::from_secs(3);
    while session.status() != SessionStatus::Closed {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(host.reader.state.lock().unwrap().owners.is_empty());
    assert_eq!(
        session
            .invoke(
                HostWaveform::ID,
                serde_json::to_value(query("a")).unwrap(),
                &Cancellation::default(),
                |_, _| panic!("closed session dispatched a callback"),
            )
            .unwrap_err()
            .code,
        ErrorCode::Cancelled
    );
}
