use ferment_media_control::{Media, ReadWaveform, ReadWaveformProgress, ReleaseWaveform};
mod packaging;
use ferment_module_api::{Client, Module};
use ferment_module_host::{MethodHandler, Registry};
use hyprzero_rudiment_dj::{
    contract::{
        DjProbe, HostWaveform, HostWaveformProgress, OfflineProbe, ReleaseHostWaveform, Settings,
        requirements,
    },
    probe,
};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments.len() == 3 && arguments[0] == "--package-native" {
        packaging::native(
            std::path::Path::new(&arguments[1]),
            std::path::Path::new(&arguments[2]),
        )?;
    } else if arguments.len() == 2 && arguments[0] == "--package" {
        ferment_module_process::package(
            &std::env::current_exe()?,
            std::path::Path::new(&arguments[1]),
            DjProbe::descriptor(),
            requirements(),
        )?;
    } else if arguments.len() == 1 && arguments[0] == "--ferment-module" {
        let mut registry = Registry::<ferment_module_process::Peer>::default();
        registry.register(
            DjProbe::descriptor(),
            vec![
                MethodHandler::typed::<OfflineProbe>(|_, settings| probe::run(settings)),
                MethodHandler::typed::<HostWaveform>(
                    |peer: &mut ferment_module_process::Peer, query| {
                        let media = Client::<Media>::connect(peer.host("ferment.media")?)?;
                        media.call::<ReadWaveform>(peer, query)
                    },
                ),
                MethodHandler::typed::<ReleaseHostWaveform>(
                    |peer: &mut ferment_module_process::Peer, query| {
                        let media = Client::<Media>::connect(peer.host("ferment.media")?)?;
                        media.call::<ReleaseWaveform>(peer, query)
                    },
                ),
                MethodHandler::typed::<HostWaveformProgress>(
                    |peer: &mut ferment_module_process::Peer, query| {
                        let media = Client::<Media>::connect(peer.host("ferment.media")?)?;
                        media.call::<ReadWaveformProgress>(peer, query)
                    },
                ),
            ],
        )?;
        ferment_module_process::serve(DjProbe::descriptor(), registry)?;
    } else if arguments.len() == 1 && arguments[0] == "--probe" {
        println!(
            "{}",
            serde_json::to_string_pretty(&probe::run(Settings::default())?)?
        );
    } else {
        return Err(
            "Use --probe, --package NEW_DIRECTORY, or --package-native DSP_ARTIFACT NEW_DIRECTORY. Desktop playback is not yet qualified.".into(),
        );
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("DJ probe: {error}");
        std::process::exit(1);
    }
}
