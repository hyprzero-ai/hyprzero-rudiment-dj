# DJ Mixer controls

Each channel runs, in order: `gain` → `low`/`mid`/`high` EQ → `filter` →
`fader`. Channel A controls end in `-a`, Channel B controls in `-b`.

| Parameter | Range (default) | Meaning |
| --- | --- | --- |
| `gain-a`, `gain-b` | 0–2 linear (1) | Trim before the EQ. Match loudness with the channel meters, not the faders. |
| `low-*`, `mid-*`, `high-*` | −15…15 dB (0) | 250 Hz low shelf, 1 kHz bell, 4 kHz high shelf. Tone controls: −15 dB is a strong cut, not a full kill. |
| `filter-a`, `filter-b` | −1…1 (0) | 0 is exactly dry. Negative sweeps a low-pass down to 20 Hz; positive sweeps a high-pass up. |
| `fader-a`, `fader-b` | 0–1 linear (1) | Channel level into Master. |
| `cue-a`, `cue-b` | 0/1 (0) | Send the channel to the headphone output, taken after EQ/filter and before the fader. |
| `master-level` | 0–1 linear (1) | Master output level. |
| `cue-level` | 0–1 linear (1) | Headphone output level. |
| `crossfade`, `crossfade-bypass` | legacy | Not part of the normal Mixer: leave them unchanged. |

Master is `0.5 × (A × fader-a + B × fader-b) × master-level`. There is no
limiter and EQ boosts are not compensated, so watch the Master meters (`peak`,
`clipped`) after boosting. Headphones sum the cued channels at 0.5 ×
`cue-level`.

Common moves, each one batch of `set-rudiment-parameter` edits:

- Prepare the incoming track: `fader-b` 0 and `cue-b` 1, then start Deck B.
- Bass swap on a phrase boundary: `low-a` −15 and `low-b` 0 together.
- Blend: raise `fader-b` in a few steps, then lower `fader-a`.
- Filter out: move `filter-a` toward −0.6 (low-pass) or 0.6 (high-pass) before
  lowering `fader-a`.
- Reset a channel: set its controls back to the defaults above.
