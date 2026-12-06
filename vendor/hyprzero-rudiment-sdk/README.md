# HyprZero Rudiment SDK

This crate is the Rust SDK for Rudiments: native programs that run inside
HyprZero. A Rudiment is built as a `cdylib` for the operating system and
architecture of its host and has two halves, either of which may be absent.

- **The program** (`prelude`, `rudiment!`) runs on a thread of its own with
  the rights of HyprZero itself. It answers menu commands, calls the whole
  HyprZero SDK, analyzes media, reads and writes files, draws its own
  interface in a graph node, a tile, the Inspector or a panel of its own,
  computes a node's picture, and talks to MIDI, OSC and DMX devices. It works
  with or without an open project.
- **The audio processor** (`abi`, `generator`, `effects`) runs in the audio
  engine: sound and notes, sample by sample.

Start a program with `hypr rudiment new NAME --template program`, or ask the
built-in agent. `examples/` holds complete packages to start from:

| Example | What it shows |
| --- | --- |
| `cut-at-beats` | A menu command that reads the project, asks an analyzer for beats, cuts clips and writes a report |
| `red-button`, `controls` | A graph node the program draws, with a canvas and with the shared controls |
| `sound-button`, `xy-pad` | A node with sound: the processor plays, the program draws the node and sends it the pointer |
| `macro-panel` | Knobs for other nodes' parameters from drag and drop, presets, an A/B fader, random values, a preset player, an XY pad, layouts, MIDI controllers and DMX |
| `title-card` | A node with picture and text inputs that computes a picture |
| `timer` | A panel with no project open, ticks and a text in the menu bar |
| `device-desk` | MIDI in and out with soft takeover, DMX over Art-Net, OSC out and in |
| `two-tones` | A command that writes media and opens it as a new project |

A package without code (a saved visual graph, an ACP agent, skills) starts
with `hypr rudiment new NAME --template package`. The installed Hypr Builder
reads the manifest to decide whether a library needs to be compiled.

The `abi` module contains the DSP ABI 6 entry point, audio buffers, events,
source reader and metering contract. Its instance, thread and buffer lifetime
requirements apply to each processor loaded through the DSP ABI.

Use `view.key()` for state the program remembers about a node, because node numbers repeat across projects. A cloned `Hypr` may be used from a package-owned thread. Host calls return an error once the program stops.

## Build your first effect

With the Hypr CLI and Rust installed, run:

```sh
hypr rudiment new my-effect
cd my-effect
hypr rudiment build
```

Choose the package directory printed by the command in Hypr’s **Rudiments → Install or update**. Add
the new module to a graph and route a stereo source through it. Both channels
pass through at their original levels. Edit `src/processor.rs` to change the
sound. Declare any new controls in `rudiment.template.json`. The official
[Gain example](https://github.com/hyprzero-ai/hyprzero-rudiment-starter/tree/main/examples/gain)
shows how to connect a parameter to the DSP.

Inside Hypr, ask the built-in agent to create the effect. Hypr puts the same
editable starter and matching SDK in `rudiments/<name>/` inside the project
and provisions the compiler on first use. The public crate supplies the native
Rust interface. The installed Hypr supplies the starter, packager and engine.

### Calling an installed effect

Resolve services during instance creation. Cache parameter indices so that the
audio callback only processes samples and changes numeric values.

```rust
use hyprzero_rudiment_sdk::{abi, effects::{Effects, StereoEffect}};

fn create_filter(effects: Effects, sample_rate: u32) -> Result<StereoEffect, abi::Status> {
    let mut filter = effects.create("ferment.filter.v1", sample_rate, 128)?;
    let cutoff = filter.parameter("cutoff")?;
    filter.set_number(cutoff, 1_000.)?;
    Ok(filter)
}
```

The optional constructor receives a versioned service query from Hypr.
`effects::Effects` supplies stereo filter and EQ handles. `stretch::StereoStretch`
supplies stereo rate and pitch processing with a source-time map. The built-in
DSP runs inside the installed host. The `meter` module includes a small peak
meter for extensions that publish their own meter readings.

The generator includes an offline copy of the SDK. An independent project
can depend on the matching crate version from its Cargo registry. The build command includes an optional `skills/` directory in the package.

Licensed under MIT or Apache-2.0, at your option.

## A node with sound and a face of its own

`examples/sound-button` and `examples/xy-pad` are one library with both
halves: the processor is a `StereoGenerator` with one stereo output, and the
program draws the module's node and sends it what the person does with
`Project::action`. Create a project with `hypr rudiment new NAME --template
program`, copy the example's `src/lib.rs` and `rudiment.template.json` from
the vendored SDK over the starter's, and run `hypr rudiment build`. For a
different module ID update both the manifest and `StereoGenerator::MODULE`.

Sound Button plays a tone when its round button is pressed and keeps the
tone's frequency as a parameter. XY Pad sounds while the pad is held: left to
right sets the pitch, bottom to top the volume; release or cancellation
silences it.

For a held control, use `ui.button("listen", "Listen").momentary()` and handle
`Input::Toggle(true)` and `Input::Toggle(false)`. If the person closes the
surface during the hold, the native control releases it. For metering and
other live displays, `hypr.refresh_views(view)?` returns the surfaces read
since the previous refresh. Stop the display timer when no readers remain.
The next call to `Rudiment::view` can resume it. Both facilities require
Rudiments SDK 1.22.

In SDK 1.30, `ui.slider("gain", gain).vertical(true).meter_source(0)` binds the rail to meter 0 of the audio processor for this node. Its node, tile and Inspector sample the delivered level independently of the program's drawing. `programView` exposes `meter_source` and the current `meter` object or `null` when unavailable. The slider value stays independent. Use `meter(level, peak, clipped)` for a value supplied by the program.
