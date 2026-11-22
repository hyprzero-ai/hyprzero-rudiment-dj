use ferment_module_api::{
    Call, Client, Effect, Error, ErrorCode, Id, Method, Module, Reply, Result, Transport,
};
use ferment_module_host::{Client as Caller, MethodHandler, Policy, Registry};
use hyprzero_rudiment_dj::{
    contract::{
        DjProbe, HostWaveform, HostWaveformProgress, OfflineProbe, ReleaseHostWaveform, Scope,
        Settings,
    },
    probe,
};

struct Host {
    registry: Registry<usize>,
    policy: Policy,
    calls: usize,
    sequence: u64,
}

impl Host {
    fn new() -> Self {
        let mut registry = Registry::default();
        registry
            .register(
                DjProbe::descriptor(),
                vec![
                    MethodHandler::typed::<OfflineProbe>(|calls, settings| {
                        *calls += 1;
                        probe::run(settings)
                    }),
                    MethodHandler::typed::<HostWaveform>(|_, _| {
                        Err(Error::new(
                            ErrorCode::Unavailable,
                            "No media host in offline fixture",
                        ))
                    }),
                    MethodHandler::typed::<ReleaseHostWaveform>(|_, _| {
                        Err(Error::new(
                            ErrorCode::Unavailable,
                            "No media host in offline fixture",
                        ))
                    }),
                    MethodHandler::typed::<HostWaveformProgress>(|_, _| {
                        Err(Error::new(
                            ErrorCode::Unavailable,
                            "No media host in offline fixture",
                        ))
                    }),
                ],
            )
            .unwrap();
        Self {
            registry,
            policy: Policy::new(Caller::Agent),
            calls: 0,
            sequence: 0,
        }
    }

    fn grant(&mut self) {
        self.policy
            .allow(&DjProbe::descriptor().id, OfflineProbe::ID, Effect::Read);
    }
}

impl Transport for Host {
    fn next_id(&mut self) -> Result<Id> {
        self.sequence += 1;
        Ok(Id(self.sequence))
    }

    fn exchange(&mut self, call: Call) -> Result<Reply> {
        Ok(self.registry.dispatch(&mut self.calls, &self.policy, &call))
    }
}

#[test]
fn typed_sdk_discovery_and_calls_require_exact_grants() {
    let mut host = Host::new();
    let module = DjProbe::descriptor();
    let client = Client::<DjProbe>::connect(host.registry.describe(&module.id).unwrap()).unwrap();
    assert!(host.registry.catalog(&host.policy).is_empty());
    assert_eq!(
        client
            .call::<OfflineProbe>(&mut host, Settings::default())
            .unwrap_err()
            .code,
        ErrorCode::Denied
    );
    assert_eq!(host.calls, 0);
    host.grant();
    let catalog = host.registry.catalog(&host.policy);
    assert_eq!(catalog.len(), 1);
    assert_eq!(catalog[0].id, module.id);
    assert_eq!(catalog[0].methods, vec![OfflineProbe::descriptor()]);
    assert_eq!(
        client
            .call::<OfflineProbe>(&mut host, Settings::default())
            .unwrap()
            .scope,
        Scope::OfflinePcmOnly
    );
    assert_eq!(host.calls, 1);
    host.policy.revoke(&module.id, OfflineProbe::ID);
    assert_eq!(
        client
            .call::<OfflineProbe>(&mut host, Settings::default())
            .unwrap_err()
            .code,
        ErrorCode::Denied
    );
    assert_eq!(host.calls, 1, "Revocation must prevent handler execution");
}

#[test]
fn incompatible_schemas_fail_typed_connection() {
    let mut descriptor = DjProbe::descriptor();
    descriptor.methods[0].effect = Effect::Runtime;
    assert!(Client::<DjProbe>::connect(&descriptor).is_err());
    let mut descriptor = DjProbe::descriptor();
    descriptor.version.major += 1;
    assert!(Client::<DjProbe>::connect(&descriptor).is_err());
}

#[test]
fn offline_probe_reports_actual_bounds_without_device_claims() {
    let mut host = Host::new();
    host.grant();
    let client = Client::<DjProbe>::connect(&DjProbe::descriptor()).unwrap();
    for sample_rate in [8_000, 44_100, 48_000, 192_000] {
        for block_frames in [1, 127, 512] {
            let report = client
                .call::<OfflineProbe>(
                    &mut host,
                    Settings {
                        sample_rate,
                        block_frames,
                    },
                )
                .unwrap();
            assert_eq!(report.sample_rate, sample_rate);
            assert_eq!(report.scope, Scope::OfflinePcmOnly);
            assert_eq!(
                report.phases.last().unwrap().audio_frame.0,
                u64::from(block_frames) * 5
            );
            assert_eq!(
                report.phases[2].deck_frames.map(|f| f.0),
                [u64::from(block_frames) * 3; 2]
            );
            assert_eq!(
                report.phases[3].deck_frames[0].0,
                u64::from(block_frames) * 3
            );
            assert_eq!(
                report.phases[3].deck_frames[1].0,
                u64::from(block_frames) * 4
            );
        }
    }
}
