# HyprZero Rudiment DJ

[![Submit to Rudiments Store](https://img.shields.io/badge/Submit_to-Rudiments_Store-2ea44f?logo=github)](../../actions/workflows/submit-to-store.yml)

**HyprZero DJ** plays two or four tracks independently of the project Timeline. Each deck has a peak/RMS waveform, transport, cues, loops, tempo and Key Lock. The mixer provides a fader, three-band EQ, filter, two post-fader sends and headphone cue per channel. One shared FX Rack contains two Delay/Reverb slots.

![Four-deck console: the FX Rack on top, Decks A to D around a four-channel mixer](store/images/four-decks.webp)

![Two-deck console: Deck A as master, Deck B in Sync, the mixer between them](store/images/two-decks.webp)

HyprZero DJ 1.8.31 requires HyprZero 0.2.0-beta.5 with Rudiments SDK 1.36 and uses Project SDK 1.71 for continuous waveform seeking. Run `hypr rudiment build`, then `hypr rudiment install <package-folder>` for your running HyprZero session. [Development guide](docs/development.md)

## Open the console

1. Enable **HyprZero DJ** in **Rudiments**. In your project, open **Browser → Templates → HyprZero DJ**. A click previews the contents. Double-click or press **Enter** to create Deck A, DJ Mixer, Deck B, DJ FX Rack and a stereo Master output. Their tiles open together.
2. To place the same setup in a graph, drag the template to the desired point. Open its saved console from **Layouts**. Using the template again creates an independent console.
3. Select **4** on the Mixer to add and wire Decks C and D. Select **2** to fold them away. Their tracks, levels and audio keep running. Select **4** again to return to the same decks.

For headphone monitoring on an interface with four outputs, connect the Mixer's **Headphones** port to an Audio Output on channels 3–4.

## Play your first mix

Drop a track from the Browser or Finder on each Deck. Lower the Mixer’s B fader, then press **Play** on Deck A. With a headphone pair connected, enable **Cue B** on the Mixer and start Deck B. You can hear B in the headphones with its fader down. Raise B’s fader to bring it into the main mix, then lower A’s. The channel meters show the signal before the faders. Turn up Send 1 or 2 on a channel to feed the shared effects. The FX Rack's Master controls the final dry and wet signal.

When you load a track, Hypr analyzes its beats in the background. The Deck shows the measured playback BPM as soon as a grid is available. Its Inspector shows analysis status and lets you review or correct the grid. You can press **Play** while analysis runs.

To beatmatch, choose **MASTER** on the reference Deck and **SYNC** on the other once their beat grids are available. A paused Deck waits for you to press **Play**. **Key Lock** keeps pitch steady when you change tempo. The Deck’s **CUE** controls a playback position. Each channel’s **Cue** button on the Mixer sends that channel to the headphones.

Enable **Scratch crossfader A/B** on the Mixer to blend A and B with **A ↔ B**. Older projects retain their saved channel mix and crossfader bypass.

**Space** and **Shift+Space** control the project transport. Each Deck keeps its own playhead through project pauses and seeks. Closing its editor keeps the audio running. Use **Transport → Panic — Stop All Audio** to stop all playback.

## Agent and developer resources

Enabling HyprZero DJ makes its `hyprzero-dj` skill available to the project agent. For example, ask it to “connect two DJ Decks to a Mixer and route Master to stereo outputs 1–2.” The skill also covers loading tracks, cueing, beatmatching and rendering a stereo mix offline. [Agent workflow](skills/hyprzero-dj/SKILL.md) · [Mixer controls](skills/hyprzero-dj/references/mixer.md)

Press the button above, then **Run workflow** (or push a `v*` tag). The workflow opens a submission pull request in the Store automatically, prints the PR link in the run log and summary, and waits for Store checks to finish. Each submission uses the package, contributors and platforms in `rudiment.template.json` and the card in `store/listing.json`, identifying one commit and one version. [Development and qualification](docs/development.md)
