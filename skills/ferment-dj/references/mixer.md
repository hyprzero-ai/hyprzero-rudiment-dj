# DJ Mixer controls

Each channel runs, in order: `gain` → `low`/`mid`/`high` EQ → `filter` →
`fader`. Channel suffixes are `-a`, `-b`, `-c` and `-d`.

| Parameter | Range (default) | Meaning |
| --- | --- | --- |
| `gain-*` | 0–2 linear (1) | Gain before the EQ. Match loudness with the channel meters, not the faders. |
| `low-*`, `mid-*`, `high-*` | −15…15 dB (0) | 250 Hz low shelf, 1 kHz bell, 4 kHz high shelf. Tone controls: −15 dB is a strong cut, not a full kill. |
| `filter-*` | −1…1 (0) | 0 is exactly dry. Negative sweeps a low-pass down to 20 Hz; positive sweeps a high-pass up. |
| `fader-*` | 0–1 linear (1) | Channel level into dry Master and sends. Top is unity; it cannot amplify. |
| `send-1-*`, `send-2-*` | 0–1 linear (0) | Post-fader feed to the shared FX Rack slots. No separate Return control. |
| `cue-*` | 0/1 (0) | Send the channel to the headphone output, taken after EQ/filter and before the fader. |
| `master-level` (Mixer) | 0–1 linear (1) | Legacy dry Master output level, before FX Rack. |
| `master-level` (FX Rack) | 0–1 linear (1) | Final dry plus wet output level. |
| `cue-level` | 0–1 linear (1) | Headphone output level. |
| `crossfade`, `crossfade-bypass` | 0–1 (0.5), 0/1 (1) | Enable Crossfader to set bypass to 0. At 0 the A/B pair sends A to Master, at 1 it sends B. |

With the crossfader bypassed, dry Master is `0.5 × sum(channel × fader) × mixer.master-level`. With it enabled, A is weighted by `1 − crossfade` and B by `crossfade`. C and D stay at half gain each. The two post-fader send sums enter the FX Rack, where Delay and Reverb are selectable per slot and `fx.master-level` attenuates the combined dry and wet signal. There is no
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
