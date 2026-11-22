---
name: ferment-dj
description: Build and play a Ferment DJ setup in HyprZero — Decks into the DJ Mixer and audio outputs, loading and beat-gridding tracks, Play/Pause/CUE/seek, MASTER/SYNC beatmatching, tempo, pitch, Key Lock, loops, EQ, filter, faders, headphone cue and offline mix renders. Use for any DJ, deck, mixer or beatmatching request.
---

Ferment DJ is the package `org.ferment/ferment-rudiment-dj`. Everything below
uses the ordinary project SDK from a Python `project_script`.

| Module | Ports | Controls |
| --- | --- | --- |
| `ferment.dj.deck` (DJ Deck) | out `audio` (stereo); source slot `track` | `speed` tempo ratio 0.5–2 (1), `pitch` −12…12 semitones (0), `key-lock` 0/1 (1) |
| `ferment.dj.mixer` (DJ Mixer) | in `a`, `b`; out `master`, `cue` (headphones) | see [the Mixer reference](references/mixer.md) |

The standard setup is Deck A `audio` → Mixer `a`, Deck B `audio` → Mixer `b`,
Mixer `master` → an audio output on device channels 1–2, and optionally Mixer
`cue` → an audio output on channels 3–4 (a four-channel interface). Cue is
never mixed into Master. Decks are independent players: project Play/Space,
seek and loop do not move them, Stop All stops them, and closing a view does
not.

## Budget and IDs

A `project_script` may make at most 32 SDK calls and run about 10 seconds;
host waits such as beat analysis do not count toward those seconds. Do one
task per script, group edits into one prepare/apply batch, and never poll in a
long loop. Each applied batch is one Undo step. If the access mode refuses an
apply, report the prepared change instead of retrying it.

Module and composition IDs from `overview`/`entities` are integers inside
command arguments and render plans. Runtime calls take the object and module
IDs as decimal strings, as the reference helpers do.

## Find or complete the setup

[references/setup.py](references/setup.py): `find_dj(project)` lists the root
composition's Decks, Mixers, audio outputs and routes. `complete_setup` creates
whatever is missing — Deck A and Deck B, the Mixer, the Master output — and
every missing route, in at most two Undo steps. It keeps existing nodes and
routes, so it also repairs a partial setup.

Build the stereo setup first. Only for an interface with at least four outputs,
call `complete_setup(project, dj, headphones=True)` again to add the headphone
output and Cue route as a separate Undo step. On a stereo device the runtime
refuses the whole graph with "Device has 2 channels; graph requires output 3";
undo that step if it appears.

Creating a Rudiment node needs the installed package's exact `pin` and its
complete `module` declaration. `project.rudimentModules` returns both from the
same catalog as Graph's Rudiments menu, with the package state. Creating or
wiring nodes never enables code: if Ferment DJ is installed but not `enabled`,
the nodes stay silent until the user enables it in the Rudiments window; if it
is not installed, the user installs it there.

## Load a track

[references/tracks.py](references/tracks.py): `load_track(project, media, deck,
resource)` takes a project audio resource ID from `project.resources`; import
a library track first with the hypr-library workflow. It waits for
`media.analyzeBeats`, then applies one batch: `import-rudiment-audio` with the
name and duration the Deck header shows and, when the analysis is one uniform
tempo segment, the grid that the Deck's "Adopt uniform prediction" creates.
A variable-tempo, `events_only` or `no_pulse` result leaves the grid unset;
say so rather than invent a tempo. If BeatThis models are missing, follow
hypr-runtime's `analysisModels` steps, or assign the track without analysis
with `edit-rudiment-node` `{"op": "source", "slot": "track", "resource": id}`.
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
- Beat loops (0.25–32 beats) follow the Deck's loop buttons: `step = 60 /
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
install or enable Ferment DJ, or grant Full access.
