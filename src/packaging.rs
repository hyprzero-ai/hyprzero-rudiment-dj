//! Explicit build-tool operation. The public SDK verifies/copies/publishes the
//! artifact; packaging does not load the DLL or install into the user's store.
//! Agent skills are read from this source tree's `skills/` at packaging time.
use std::{io::Read, path::Path};
pub fn native(binary: &Path, destination: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let limit = ferment_rudiment_api::MAX_ARTIFACT_BYTES;
    let file = std::fs::File::open(binary)?;
    if !file.metadata()?.is_file() || file.metadata()?.len() > limit {
        return Err("Expected a bounded regular DSP artifact".into());
    }
    let mut bytes = vec![];
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() as u64 > limit {
        return Err("Invalid DSP artifact length".into());
    }
    let file = if cfg!(target_os = "macos") {
        "dj.dylib"
    } else if cfg!(target_os = "windows") {
        "dj.dll"
    } else {
        "dj.so"
    };
    let artifact = ferment_rudiment_api::Artifact {
        file: file.into(),
        bytes: bytes.len() as u64,
        blake3: blake3::hash(&bytes).to_hex().to_string(),
    };
    let skills = ferment_skill_files::load_collection(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("skills"),
    )?;
    let manifest =
        hyprzero_rudiment_dj::package::manifest(ferment_rudiment_host::target(), artifact, skills);
    let installed = ferment_rudiment_host::package(&manifest, binary, destination)?;
    println!("{}", serde_json::to_string_pretty(installed.pin())?);
    Ok(())
}
