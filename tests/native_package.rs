//! Actual `--package-native` CLI and host installer. Packaging only hashes and
//! copies the artifact, so arbitrary bytes stand in for the library here.
use ferment_rudiment_host::Manager;
use hyprzero_rudiment_dj::package::{MINIMUM_SDK, deck, mixer};
use std::{path::Path, process::Command};

#[test]
fn native_package_installs_with_the_source_tree_agent_skills() {
    let root = tempfile::tempdir().unwrap();
    let artifact = root.path().join("artifact");
    std::fs::write(&artifact, b"never loaded by packaging").unwrap();
    let package = root.path().join("DJ native package");
    let output = Command::new(env!("CARGO_BIN_EXE_hyprzero-rudiment-dj"))
        .arg("--package-native")
        .arg(&artifact)
        .arg(&package)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let mut manager = Manager::new(&root.path().join("installed")).unwrap();
    let pin = manager.install(&package).unwrap();
    let manifest = manager.manifest(&pin).unwrap();
    let skills =
        ferment_skill_files::load_collection(&Path::new(env!("CARGO_MANIFEST_DIR")).join("skills"))
            .unwrap();
    assert_eq!(manifest.skills, skills);
    let skill = &manifest.skills[0];
    assert_eq!(skill.name, "ferment-dj");
    for reference in ["setup.py", "tracks.py", "transport.py", "mixer.md"] {
        let file = format!("references/{reference}");
        assert!(skill.files.contains_key(&file), "missing {file}");
        assert!(skill.instructions.contains(&format!("]({file})")));
    }
    assert_eq!(manifest.sdk, MINIMUM_SDK);
    assert_eq!(manifest.modules, [deck(), mixer()]);
    assert!(
        manager.acquire(&pin).is_err(),
        "installation never grants execution"
    );
}
