# HyprZero DJ development

## Build the native package

Run `cargo test --locked` and `hypr rudiment build` at the project root. Install the output directory with `hypr rudiment install <package-folder>`, then enable HyprZero DJ. The program in `src/program.rs` and the Deck, Mixer and FX Rack in `src/native.rs` export both entry points from this crate. The public Rust SDK is the only production dependency. The package declares Rudiments SDK 2.1, where a node is named by its identity string such as `module_1m9wja280b8y7`. HyprZero 0.4.0 is its earliest release; 0.3.1 and earlier have SDK 2.0 and refuse the package as one that requires a newer HyprZero.

The SDK comes from crates.io: `hyprzero-rudiment-sdk = "=0.2.0-alpha.3"`, published from Hypr commit `69e3a9ae3`. It has everything DJ uses: program controls, the spectral waveform canvas, slider defaults, repeating buttons, the `image` element with a source's cover, the `tile` room of program nodes and live values. Meters, the deck clocks, the beat-phase marker and the scrolling waveforms are live values: the scene names their source (`Live::Meter`, `Live::Node("playhead")`, `Live::Node("phase_beats")`, `Live::Value`) and HyprZero moves them on every frame. The program draws a deck again only when what it shows changes; it feeds the elapsed and remaining time with `set_live` when they change by a second. The tiles' room is manifest data: the decks work from 360 by 240 points, the Mixer is as wide as its strips and the FX Rack as high as its controls. To build against an unreleased SDK in a Hypr checkout, add a checkout-local `.cargo/config.toml` with a `paths` override; it stays out of git.

## Package and saved project identity

| Contract | Value |
| --- | --- |
| Package | HyprZero DJ 1.10.0, `hyprzero/hyprzero-rudiment-dj` |
| Program entry | ABI 1, views `deck`, `mixer` and `fx` |
| Native DSP entry | ABI 6, `ferment_dsp_entry_v6` |
| Deck | `hyprzero.dj.deck`, state version 1 |
| Mixer | `hyprzero.dj.mixer`, state version 2 |
| FX Rack | `hyprzero.dj.fx`, state version 1 |

Source slots, routes, parameters, cues and loops belong to the existing audio nodes. All program surfaces address the same instance. Project edits enter shared Undo. Transport receipts, waveform data and meters stay in memory.

### Deck

The Deck has one adaptive source slot (`track`), one stereo output (`audio`) and three ordered parameter slots — `speed` (0.5–2, default 1), `pitch` (−12 to +12 semitones, default 0) and `key-lock` (off/on, default on). The host supplies checked PCM from memory or streaming pages according to its budget. It also owns waveform generation, beat analysis and device routing.

Pause preserves the prepared output and source position. Seek, a source change or a loop edit that moves the head can require fresh preparation. While waiting for source data, that Deck outputs silence and holds its head. The other Deck can keep playing. Key Lock uses the shared `ferment-audio-stretch` processor. [Playback implementation](../src/audio/processed.rs)

### Mixer

Inputs `a`, `b`, `c` and `d` and outputs `master`, `cue`, `send-1` and `send-2` are stereo. Each strip applies gain, EQ and a sweep filter before the channel fader. EQ and filter use the SDK's host DSP service. The headphone tap is after the filter and before the fader; both sends are after the fader. The dry Master is `0.5 × sum(channel × fader) × legacy_mixer_master_level`. Cue sums the selected strips at half gain and applies the separate headphone level. FX Rack mixes its wet outputs with dry Master, then applies its own final `master-level` to both.

The Mixer has 41 saved parameter slots. The original 33 retain their indices; Send 1 and Send 2 for A/B/C/D append at slots 33–40. Slot 32 records the console configuration. The crossfader remains at slot 0. `crossfade-bypass` at slot 17 defaults to 1. Setting it to 0 enables the optional crossfader. The optional `ferment_dsp_meters_v1` extension reports A, B, master L, master R, C and D sample peaks in that order. [Control ranges](../skills/hyprzero-dj/references/mixer.md) · [Ordered parameter table](../src/parameters.rs)

### FX Rack

Three stereo inputs receive the dry mix and two shared sends. Its stereo Master output is the output of the template. Both sends feed one effect each, selectable as Off, Delay or Reverb; Delay/Reverb are prepared through the public SDK before the audio callback. Their mix is fixed wet, so the send knobs determine the amount. Selection crossfades for 5 ms, and final gain changes ramp for 20 ms. The callback has fixed scratch buffers and performs no Rust heap allocation.

## Verify a change

`cargo test --locked` checks program/manifest consistency, source-time seeking and offline PCM. From a Hypr development checkout, `cargo test --locked --manifest-path native/Cargo.toml` qualifies the actual processors with the host EQ, filter and stretch service tables. Only this host test harness needs `ferment-dsp-host`. Two allocator-interposition tests require their instrumented runner. Test the package on a device for playback, reopening and UI interactions.

## Store source

The pinned **Submit to Rudiments Store** workflow, `store/listing.json`, the root Cargo.lock and the source template follow the Rudiment Starter. The numeric contributor IDs are the accounts allowed to publish. Include both the program and DSP entry points in each target build. The manifest's Store metadata stays in the source. The installed manifest and its digest cover the runtime declarations, embedded skill and native artifact.
