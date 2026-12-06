---
name: hyprzero-dj
description: Build and play a HyprZero DJ setup in HyprZero — Decks into the DJ Mixer and shared FX Rack, loading and beat-gridding tracks, Play/Pause/CUE/seek, MASTER/SYNC beatmatching, tempo, pitch, Key Lock, loops, EQ, filter, sends, faders, headphone cue and offline mix renders. Use for any DJ, deck, mixer or beatmatching request.
---

HyprZero DJ is the package `app.hyprzero/hyprzero-rudiment-dj`. Everything below
uses the ordinary project SDK from a Python `project_script`.

| Module | Ports | Controls |
| --- | --- | --- |
| `hyprzero.dj.deck` (DJ Deck) | out `audio` (stereo); source slot `track` | `speed` tempo ratio 0.5–2 (1), `pitch` −12…12 semitones (0), `key-lock` 0/1 (1) |
| `hyprzero.dj.mixer` (DJ Mixer) | in `a`–`d`; out `master`, `cue`, `send-1`, `send-2` (stereo) | see [the Mixer reference](references/mixer.md) |
| `hyprzero.dj.fx` (DJ FX Rack) | in `dry`, `send-1`, `send-2`; out `master` (stereo) | `effect-1`, `effect-2`: 0 Off, 1 Delay, 2 Reverb; `master-level` 0–1 |

The standard setup is Deck A `audio` → Mixer `a`, Deck B `audio` → Mixer `b`,
Mixer `master` → FX Rack `dry`, Mixer `send-1`/`send-2` → matching FX Rack inputs,
FX Rack `master` → an audio output on device channels 1–2, and optionally Mixer
`cue` → an audio output on channels 3–4 (a four-channel interface). Cue is
never mixed into Master. Decks are independent players: project Play/Space,
seek and loop do not move them, Stop All stops them, and closing a view does
not.

## Operate the program

Read a Deck, Mixer or FX Rack with `project.programView({"epoch": epoch, "request": {"node": id, "surface": "tile"}})`. Poll a pending scene. Address its controls with `project.programViewInput` using the same node and surface plus `element` and `input` inside `request`. Click `play` to toggle Deck transport. Read the next scene, then verify the delivered `instance.playing` and audio bus. For mixing, commit `fader-a` through `fader-d`. On a Mixer tile or Inspector the `decks` select accepts index 0 or 1. A person drops a track from the Browser or Finder on a Deck. For an already identified project resource, assign it with the track helper below.

## Budget and IDs

A `project_script` may make at most 32 SDK calls and run about 10 seconds;
host waits such as beat analysis do not count toward those seconds. Do one
task per script, group edits into one prepare/apply batch, and never poll in a
long loop. Each applied batch is one Undo step. If the access mode refuses an
apply, report the prepared change instead of retrying it.

Module and composition IDs from `overview`/`entities` are integers inside
command arguments and render plans. Runtime calls take the object and module
IDs as decimal strings, as the reference helpers do.

## Insert a console or expand one

Use `insert_dj(project)` to place the HyprZero DJ template with Deck A, Deck B,
Mixer, FX Rack and stereo Master. One Undo removes that insertion. Each insertion
creates a separate console. To reopen an existing console, select its name in
Layouts. For a drop at a specified graph position use `templateCommand` with
`action: "insert"` and the requested composition and position. The active editor
stays open. [Setup helpers](references/setup.py)

To switch a particular console, pass its mixer's node ID to
`set_decks(project, mixer, 4)` or `set_decks(project, mixer, 2)`.
Read the actual routes to identify the decks on that mixer. The first
expansion creates and connects C and D in one Undo. Two-deck view folds them
away while both channels keep playing. Use each channel's fader to mix.
The optional scratch crossfader controls A/B. To monitor separately, connect
the mixer's Cue output to device channels 3–4 on a four-output audio interface.

## Load a track

Use a project audio resource ID from `project.resources`; import a library track
first with the hypr-library workflow. For ordinary loading, assign the source
with `edit-rudiment-node` using `{"op":"source","slot":"track","resource":id}`.
When the import already supplies the verified name and duration, use the
slot's `import_target` with `import-rudiment-audio` to retain that metadata.
In the desktop audio runtime, beat analysis starts in the background. Read
`project.instanceRuntime` for that Deck. Its `performance.grid.bpm` is the
source tempo at the current playhead. Multiply by `performance.tempo_ratio`
for the playback BPM displayed on the Deck. While analysis runs the grid is
null. A track without a regular beat grid may keep that result.

When the user asks to load **and save a detected grid**, use
[`load_track(project, media, deck, resource)`](references/tracks.py).
It waits for the same host beat analysis, then applies one batch with the
track name and duration and, for one uniform segment, the grid offered by
**Review detected grid** and **Adopt detected grid** in the Inspector.
A variable-tempo, `events_only` or `no_pulse` result leaves the grid unset;
report the measured result. If BeatThis models are missing, use hypr-runtime's
`analysisModels` steps. The ordinary source assignment remains available while
the host prepares the models.
A new track clears that Deck's cues, loop and grid.

## Play, CUE, MASTER and SYNC

[references/transport.py](references/transport.py): `deck_command(project,
deck, command)` reads `instanceRuntime`, queues `instanceTransport` with its
fence, waits briefly for the receipt and releases it. Runtime control needs
Full access. `accepted` means the audio worker admitted the command; the
returned runtime `instance.playing` and `instance.seconds` show what is really
delivered. If the Deck is not projected yet (just edited, package disabled, no
device), report that state and try again in a later script.

Commands (`op`): `play`, `pause`, `seek` `{seconds, play}`, `set_master`,
`set_sync` `{enabled}`, `set_sync_offset` `{milliseconds}` (−100…100, SYNC on),
`adjust_sync_offset` `{milliseconds}`, `set_tempo_ratio` `{ratio}`,
`align_beat` `{reference_object, reference_module}` and `cancel_pending`.

- Beatmatch: `set_master` on the reference Deck (loaded and ready), `set_sync`
  `{"enabled": true}` on the other, then `play` it. SYNC uses the checked
  automatic or authored grid, waits for analysis and never starts a paused
  Deck. Read `performance` (`master`, `enabled`, `note`) and
  `instance.sync.state.status` (`pending`, `following`, `locked`, `suspended`).
- `set_tempo_ratio` is a live session tempo and turns that Deck's SYNC off.
  The saved tempo is the `speed` parameter; do not edit it while SYNC is on.
  `match-rudiment-tempo` `{"id": follower, "reference": master}` is a one-shot
  alternative: both Decks need authored grids, and it changes only `speed`.
- CUE: the Deck's CUE button uses cue `main` of slot `track`. Capture it with
  `edit-rudiment-node` `{"op": "cue", "slot": "track", "id": "main", "cue":
  {"name": "Main cue", "seconds": head}}`, where `head` is the delivered
  `instance.seconds`. Return to it with `seek` `{"seconds": cue, "play": false}`.
- Beat loops (0.25–32 beats) follow the Deck's loop selector: `step = 60 /
  grid.bpm`, `start = max(anchor + floor((head - anchor) / step) * step, 0)`
  (or the start of the active loop), `end = start + beats * step`. Author it
  with `{"op": "loop", "slot": "track", "region": {"start_seconds": start,
  "end_seconds": end, "enabled": true}}`; `"enabled": false` exits the loop and
  `"region": null` removes it.

## Mix

[references/mixer.md](references/mixer.md) explains every Mixer control and
the common moves. Set controls with `set-rudiment-parameter` `{"id": mixer,
"parameter": "fader-b", "value": 0.5}` and put simultaneous moves in one batch.
The Mixer ramps each change over 20 ms. For a long blend make a few deliberate
steps (each is an Undo step) or render the blend offline. Before starting the
incoming Deck, lower its fader or listen to it only on the headphone cue.

The Mixer's `instanceRuntime` `meters` are slot 0 Channel A and 1 Channel B
(after EQ/filter, before the fader), 2 and 3 Master L/R. `level` and `peak` are
linear sample peaks (1 = 0 dBFS); `clipped` reports overload.
The FX Rack's `master-level` is the final gain for both dry and wet audio;
the Mixer's legacy `master-level` controls only its dry Master output.

## Render a mix offline

Use hypr-runtime's `project.renderAudio` with a `plan.native` schedule. Every
Deck in the project needs exactly one head `{"module": deck, "seconds": start,
"playing": bool}` and a loaded track, even if it stays paused ("Assign project
media to Track" otherwise); the Mixer needs none. Events are `{"frame": f, "action":
{"op": "play", "module": deck}}` at device frames, nondecreasing; `pause`
takes the same fields, `seek` adds `seconds`, and `parameter` adds `parameter`
and `value` for any Deck or Mixer control, such as `fader-a`. The render is
cold: it ignores live heads, MASTER and SYNC. Set the follower's `speed` (for
example with `match-rudiment-tempo`) and choose its start seconds so the
downbeats meet. The render mixes to stereo, so an output on channels 3–4 makes
it fail with "graph requires output 3": render without the headphone output.
The new WAV is not added to the project.

## Report

Say what was applied (each batch is an Undo step), what the audio worker
accepted and what the runtime actually reported. Name what the user must do:
install or enable HyprZero DJ, or grant Full access.
