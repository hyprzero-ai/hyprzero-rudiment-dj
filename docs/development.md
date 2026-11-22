# Ferment DJ development

## Build the native package

This is a standalone Cargo project. Place `hyprzero-rudiment-dj/` beside `ferment-hypr/` (the host SDK crates) and `ferment-perception-engine/` (the SDK’s FFmpeg build helper). The package declares Rust 1.96 as its minimum. The Signalsmith dependency builds C++ and uses libclang to generate Rust bindings. On macOS, install the Xcode command-line tools.

Run these commands in `hyprzero-rudiment-dj/` on Apple Silicon macOS. They use Cargo’s default target directory. Pick a new package directory for each build.

```sh
cargo build --locked --lib --bin hyprzero-rudiment-dj
mkdir -p .local
target/debug/hyprzero-rudiment-dj --package-native \
  target/debug/libhyprzero_rudiment_dj.dylib .local/dj-native-package
```

The packager prints the package pin and writes `rudiment.json` and `dj.dylib` into the destination. Select that directory in **Install or update…**. Installation checks the target, manifest and artifact digest. Updating stops the affected audio. Start the Decks again when you are ready. [Install and connect the modules](../README.md#set-up-two-decks)

The packager labels the artifact for the platform on which the packager itself runs. On Linux, Cargo’s library filename is `libhyprzero_rudiment_dj.so`. On Windows it is `hyprzero_rudiment_dj.dll`, and the packager executable has the `.exe` suffix. The build and packaging procedure above was checked on macOS arm64.

## Package and saved project identity

| Contract | Value |
| --- | --- |
| Cargo package and binary | `hyprzero-rudiment-dj` 1.5.2 |
| Installed package name and ID | **Ferment DJ**, `org.ferment/ferment-rudiment-dj` |
| Native package format | 1 |
| Minimum Rudiments SDK | 1.11, for embedded package skills |
| Native DSP ABI | 6, entry point `ferment_dsp_entry_v6` |
| Deck | `ferment.dj.deck`, state version 1 |
| Mixer | `ferment.dj.mixer`, state version 2 |

Projects save their package pin, module types, source slots, ports and parameters. Preserve existing IDs, native slot order, units, ranges and defaults across compatible 1.x updates. A newer compatible build must be explicitly enabled. A change to an already published build needs a new package version. Package version, saved state version and native ABI are independent. [Manifest declarations](../src/package.rs) · [Packaging code](../src/packaging.rs)

### Deck

The Deck has one adaptive source slot (`track`), one stereo output (`audio`) and three ordered parameter slots — `speed` (0.5–2, default 1), `pitch` (−12 to +12 semitones, default 0) and `key-lock` (off/on, default on). The host supplies checked PCM from memory or streaming pages according to its budget. It also owns waveform generation, beat analysis and device routing.

Pause preserves the prepared output and source position. Seek, a source change or a loop edit that moves the head can require fresh preparation. While waiting for source data, that Deck outputs silence and holds its head. The other Deck can keep playing. Key Lock uses the shared `ferment-audio-stretch` processor. [Playback implementation](../src/audio/processed.rs)

### Mixer

Inputs `a` and `b` and outputs `master` and `cue` are stereo. Each strip applies gain, EQ and a sweep filter before the channel fader. EQ and filter use the host SDK’s `ferment-audio-fx` processors compiled into the package. The headphone tap is after the filter and before the fader. With the default crossfader bypass, Master is `0.5 × (A × faderA + B × faderB) × master_level`. Cue sums the selected strips at half gain and applies the separate headphone level.

The Mixer has 18 saved parameter slots. The legacy crossfader remains at slot 0. The appended `crossfade-bypass` at slot 17 defaults to 1. Setting it to 0 explicitly restores crossfading for SDK clients. Normal mixing uses the channel faders. The optional `ferment_dsp_meters_v1` extension reports channel A/B and master L/R sample peaks. [Control ranges](../skills/ferment-dj/references/mixer.md) · [Ordered parameter table](../src/audio/mixer.rs)

## Verify a change

```sh
cargo test --locked
cargo run --locked -- --probe
```

The probe generates its own stereo samples. Its JSON report has five phases, moving from a paused project through project start, seek/pause and Deck A pause to Stop All. Both output peaks should be zero in the last phase. The default tests use temporary stores and synthetic audio. Two allocator-interposition tests require an explicit instrumented run.

| Check | What it exercises |
| --- | --- |
| `cargo test --locked --test installed` | Packages the control executable, installs it into a temporary store and invokes the typed process contract |
| `cargo test --locked --test media` | Calls the host waveform service from an installed control process, including progressive results, independent views and revoked access |
| `cargo test --locked --test native_package` | Runs the native packager, installs the result and checks the manifest and embedded skill. This fixture uses placeholder library bytes. |

To exercise the actual compiled library, run the following from this checkout after the native build above. The host test loads the library, plays synthetic stereo PCM through two Decks and the Mixer, and checks master/headphone routing and independent transport. It runs without an audio device.

```sh
FERMENT_TEST_DJ_DYLIB="$PWD/target/debug/libhyprzero_rudiment_dj.dylib" \
  cargo test --locked --manifest-path ../ferment-hypr/Cargo.toml \
  -p ferment-dsp-host --test dj \
  separate_decks_route_pcm_to_generic_mixer_with_independent_transport -- --ignored --exact
```

Interactive controls, listening quality and hardware latency require a run in HyprZero on the intended interface. The native host runs trusted code in-process.

## Control probe and agent skill

`--package-native LIBRARY NEW_DIRECTORY` produces the installable Deck and Mixer. The separate `--package NEW_DIRECTORY` command packages the control executable for integration tests. Its module, `ferment.rudiment.dj.probe`, exposes `offlineProbe`, `hostWaveform`, `hostWaveformProgress` and `releaseHostWaveform`. The waveform calls use the host’s checked resource ID and project epoch. Clients can display progressive coverage and release their own view when it closes. [Control contract](../src/contract.rs)

Native packaging embeds `skills/ferment-dj/` in the manifest. Repackage after editing its text or helpers. The skill uses existing project APIs and the selected agent’s permissions. For an offline render, assign a track and an explicit starting head to every Deck, even if paused. Use a stereo Master route, omit the 3–4 headphone output, and set the Deck speeds explicitly and supply the starting heads in the render plan. [Offline rendering with the agent](../skills/ferment-dj/SKILL.md#render-a-mix-offline)
