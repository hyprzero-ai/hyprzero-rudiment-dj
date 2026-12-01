# HyprZero Rudiment DJ

**Ferment DJ** adds two modules to HyprZero. Use a **DJ Deck** to play, cue and loop a track independently of the project Timeline. Connect two Decks to a **DJ Mixer** to blend them with channel faders, three-band EQ, sweep filters and a separate headphone mix.

The 1.5.3-alpha.1 native candidate uses DSP ABI 6 and requires the installed Hypr host services for stereo FX and time stretch. Version 1.5.2 is the previous build for hosts without those services. If you have this source checkout, [build the package folder](docs/development.md#build-the-native-package) first.

## Set up two decks

1. Open a project in HyprZero. Open **Rudiments…**, select that project, choose **Install or update…**, and select the folder containing `rudiment.json` and the native library. Check that **Ferment DJ** is enabled. Enabling a native package allows its code to run inside HyprZero.
2. Right-click empty space in the Graph and choose **Add Rudiment…**. Add **DJ Deck** twice and **DJ Mixer** once.
3. Connect the stereo ports as shown below. Start with the first three connections. Add the headphone route only if your audio interface exposes a second stereo pair.

| From | To |
| --- | --- |
| Deck A · Audio | DJ Mixer · Channel A |
| Deck B · Audio | DJ Mixer · Channel B |
| DJ Mixer · Master | Audio Output on device channels 1–2 |
| DJ Mixer · Headphones (optional) | Separate Audio Output on device channels 3–4 |

## Play your first mix

Open each Deck and use **Load…** to choose a track. Lower the Mixer’s B fader, then press **Play** on Deck A. With a headphone pair connected, enable **Cue B** on the Mixer and start Deck B. You can hear B in the headphones with its fader down. Raise B’s fader to bring it into the main mix, then lower A’s. The channel meters show the signal before the faders. The Master meters show what goes to the main output.

To beatmatch, choose **MASTER** on the reference Deck and **SYNC** on the other once their beat grids are available. A paused Deck waits for you to press **Play**. **Key Lock** keeps pitch steady when you change tempo. The Deck’s **CUE** controls a playback position. The Mixer’s **Cue A/B** buttons select what you hear in your headphones.

**Space** controls the project transport. Each Deck keeps its own playhead through project pauses and seeks. Closing its editor keeps the audio running. Use **Transport → Panic — Stop All Audio** to stop all playback.

## Agent and developer resources

Enabling Ferment DJ makes its `ferment-dj` skill available to the project agent. For example, ask it to “connect two DJ Decks to a Mixer and route Master to stereo outputs 1–2.” The skill also covers loading tracks, cueing, beatmatching and rendering a stereo mix offline. [Agent workflow](skills/ferment-dj/SKILL.md) · [Mixer controls](skills/ferment-dj/references/mixer.md)

For build commands, saved module compatibility, the offline probe and host integration tests, see the [development guide](docs/development.md).
