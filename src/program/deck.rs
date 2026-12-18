use super::{
    grid,
    node::{Node, elapsed_id, remaining_id},
    wave::Viewport,
};
use hyprzero_rudiment_sdk::prelude::*;

fn width(view: &View) -> f64 {
    (view.size[0] - 8.).clamp(32., 1000.)
}
/// The waveforms and the rows above them; the tempo column takes the rest.
fn wave_width(view: &View) -> f64 {
    (width(view) - TEMPO_COLUMN - COLUMN_GAP).max(32.)
}

/// Height of the deck's controls, as the application's transport buttons.
const ROW: f64 = 26.;
/// The tempo column: key lock, the fader and its square − +, the pitch over
/// them.
const TEMPO_COLUMN: f64 = 2. * ROW + 4.;
const COLUMN_GAP: f64 = 8.;
/// Between the detailed waveform and the overview.
const WAVE_GAP: f64 = 6.;
/// The cover's place in the header.
const COVER: f64 = 44.;
const SYNC_WIDTH: f64 = 72.;

/// The colours of decks A to D, as the mixer's channel letters.
pub(super) const DECK_COLORS: [Color; 4] = [
    rgb(239, 156, 103),
    rgb(151, 181, 239),
    rgb(219, 189, 113),
    rgb(192, 162, 244),
];

/// Which of decks A to D a node named like "Deck B" is.
pub(super) fn deck_letter(name: Option<&str>) -> Option<usize> {
    let letter = name?.trim().rsplit(' ').next()?;
    ["A", "B", "C", "D"].iter().position(|l| *l == letter)
}
fn playhead(node: &Node) -> Option<f64> {
    let instance = &node.runtime["instance"];
    if instance["ready"].as_bool() == Some(true) && instance["issue"].is_null() {
        instance["seconds"].as_f64()
    } else {
        None
    }
}
fn main_cue(node: &Node) -> Option<f64> {
    node.cues
        .iter()
        .find(|p| p["id"].as_str() == Some("main"))?["cue"]["seconds"]
        .as_f64()
}
/// Minutes and whole seconds, hours first from an hour: as HyprZero shows
/// a live clock.
fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.) as u64;
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

/// The room between the parts of a clock line, about one space of its text.
const CLOCK_GAP: f64 = 5.;

/// Elapsed, remaining and total time in whole seconds of the track. The
/// remainder is the total less the elapsed seconds, so the two always add up
/// to the total and the remainder never shows more than the track lasts.
pub(super) fn times(position: f64, duration: f64) -> (f64, f64, f64) {
    let total = duration.max(0.).floor();
    let elapsed = position.max(0.).floor().min(total);
    (elapsed, total - elapsed, total)
}

const BEAT_LOOPS: &[(&str, &str, &str, f64)] = &[
    ("loop-quarter", "¼", "Loop ¼ beat", 0.25),
    ("loop-half", "½", "Loop ½ beat", 0.5),
    ("loop-1", "1", "Loop 1 beat", 1.),
    ("loop-2", "2", "Loop 2 beats", 2.),
    ("loop-4", "4", "Loop 4 beats", 4.),
    ("loop-8", "8", "Loop 8 beats", 8.),
    ("loop-16", "16", "Loop 16 beats", 16.),
    ("loop-32", "32", "Loop 32 beats", 32.),
];

/// The loop bar shows five lengths at once, as Traktor's; its arrows move
/// the five along. By default it shows 2 to 32 beats.
const LOOP_WINDOW: usize = 5;
pub(super) const DEFAULT_LOOP_WINDOW: usize = BEAT_LOOPS.len() - LOOP_WINDOW;

/// The first length the loop bar shows: where the person moved it, moved
/// further to show the active loop.
fn loop_window(n: &Node) -> usize {
    let window = n.loop_window.min(DEFAULT_LOOP_WINDOW);
    match active_loop(n.grid(), &n.source["loop"]) {
        Some(active) if active < window => active,
        Some(active) if active >= window + LOOP_WINDOW => active + 1 - LOOP_WINDOW,
        _ => window,
    }
}

/// The pitch fader spans ±8 % around the track's own tempo, the usual range
/// of a DJ pitch fader (Technics, Mixxx); its middle is 0 %.
const PITCH_RANGE: f64 = 0.08;

/// Audio file suffixes removed from a displayed track name.
const AUDIO_SUFFIXES: &[&str] = &[
    "aac", "aif", "aiff", "alac", "flac", "m4a", "mp3", "mp4", "ogg", "opus", "wav", "wma",
];

/// Title and artist of a loaded track. Without tags the name is read the way
/// Mixxx reads a file name (`TrackInfo::parseArtistTitleFromFileName`): one
/// " - " separates the artist from the title.
/// The source's import info with the title and artist the file's own tags
/// give, when the host has read them.
fn track_info(info: &Json, described: Option<&Json>) -> Json {
    let mut merged = if info.as_object().is_some() {
        info.clone()
    } else {
        Json::object()
    };
    if let Some(tags) = described.map(|source| &source["tags"]) {
        for key in ["title", "artist"] {
            if let Some(value) = tags[key].as_str() {
                merged.set(key, value);
            }
        }
    }
    merged
}

fn track_names(info: &Json, fallback: &str) -> (String, Option<String>) {
    if let Some(title) = info["title"].as_str().filter(|t| !t.trim().is_empty()) {
        let artist = info["artist"]
            .as_str()
            .map(str::trim)
            .filter(|a| !a.is_empty());
        return (title.trim().to_owned(), artist.map(str::to_owned));
    }
    let name = info["name"].as_str().unwrap_or(fallback).trim();
    let stem = match name.rsplit_once('.') {
        Some((stem, suffix)) if AUDIO_SUFFIXES.contains(&suffix.to_ascii_lowercase().as_str()) => {
            stem.trim()
        }
        _ => name,
    };
    let separated = stem.replace(" - ", "_-_");
    match separated.split_once("_-_") {
        Some((artist, title)) if !title.contains("_-_") && !title.trim().is_empty() => {
            let artist = artist.trim();
            (
                title.trim().to_owned(),
                (!artist.is_empty()).then(|| artist.to_owned()),
            )
        }
        _ => (stem.to_owned(), None),
    }
}

/// A new loop starts at the latest beat at or before the head, or for a
/// fraction of a beat at the latest such fraction. A new length for an active
/// loop keeps its start: a longer loop grows from it, a shorter one takes the
/// part of the old loop the head is in. Either way the head stays inside and
/// plays on without a jump, so SYNC keeps following it.
fn beat_loop(
    grid: &Json,
    active: Option<f64>,
    head: f64,
    beats: f64,
    duration: f64,
) -> Option<(f64, f64)> {
    let step = 60. / grid["bpm"].as_f64()?;
    let anchor = grid["anchor_seconds"].as_f64()?;
    let length = beats * step;
    // A start read back from the document can sit a hair below its beat:
    // 10.999999999999998 beats is beat 11, not 10.
    let whole = |value: f64| (value + 1e-9).floor();
    let start = match active {
        Some(start) => start + whole((head - start) / length).max(0.) * length,
        None => {
            let unit = step * beats.min(1.);
            let index = whole((head - anchor) / unit).max((-anchor / unit).ceil());
            (anchor + index * unit).max(0.)
        }
    };
    let end = start + length;
    (end <= duration).then_some((start, end))
}

/// The start of the deck's active loop, if one is on.
fn active_loop_start(n: &Node) -> Option<f64> {
    let region = &n.source["loop"];
    (region["enabled"].as_bool() == Some(true))
        .then(|| region["start_seconds"].as_f64())
        .flatten()
}

fn active_loop(grid: &Json, region: &Json) -> Option<usize> {
    if region["enabled"].as_bool() != Some(true) {
        return None;
    }
    let beats = region["end_seconds"]
        .as_f64()
        .zip(region["start_seconds"].as_f64())
        .zip(grid["bpm"].as_f64())
        .map(|((end, start), bpm)| (end - start) * bpm / 60.)?;
    BEAT_LOOPS
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (a.3 - beats).abs().total_cmp(&(b.3 - beats).abs()))
        .map(|(index, _)| index)
}

/// The deck refuses a head outside its enabled loop, so a seek there leaves
/// the loop first, as a DJ expects. The seek waits until the audio graph is
/// ready without the loop.
fn seek_to(n: &mut Node, time: f64) -> Result<()> {
    let region = &n.source["loop"];
    if region["enabled"].as_bool() == Some(true) {
        let start = region["start_seconds"].as_f64().unwrap_or(0.);
        let end = region["end_seconds"].as_f64().unwrap_or(f64::INFINITY);
        if !(start..end).contains(&time) {
            n.edit_source(
                "Exit deck loop",
                Json::object()
                    .with("op", "loop")
                    .with("region", region.clone().with("enabled", false)),
            )?;
            n.reload()?;
            n.pending_seek = Some(time);
            return Ok(());
        }
    }
    n.pending_seek = None;
    n.transport(
        Json::object()
            .with("op", "seek")
            .with("seconds", time)
            .with("play", n.playing()),
    )?;
    n.refresh_wave();
    Ok(())
}

pub(super) fn draw(ui: &mut Ui, view: &View, n: &Node) {
    let compact = view.surface == Surface::Node;
    let w = width(view);
    let title = n.source["info"]["name"]
        .as_str()
        .or(n.source["resource"].as_str())
        .unwrap_or("Drop a track");
    // Everything shows the scrub as it happens, not after the release.
    let pos = n
        .wave
        .scrub_position()
        .unwrap_or_else(|| n.display_position());
    let duration = n.duration();
    let ratio = n.runtime["performance"]["tempo_ratio"]
        .as_f64()
        .unwrap_or_else(|| n.value("speed", 1.));
    let bpm = n.grid()["bpm"].as_f64().map(|bpm| bpm * ratio);
    let (track_title, artist) = track_names(&track_info(&n.source["info"], n.described()), title);
    if compact {
        ui.row(|ui| {
            ui.label(&track_title).size((w - 48.).max(0.), 20.);
            ui.button("play", "Play")
                .icon("custom-media-play")
                .compact()
                .selected(n.playing() || n.pending_play.is_some())
                .accent_selection()
                .describe(if n.pending_play.is_some() {
                    "Starts as soon as the deck is ready · press to cancel"
                } else if n.playing() {
                    "Playing · press to pause"
                } else {
                    "Play deck"
                });
        });
        // The clock and the levels are live: HyprZero repaints them, and the
        // node is drawn again only when something else changes.
        let (elapsed, _, total) = times(pos, duration);
        // Separate labels keep their own spacing: a label's trailing space
        // does not count, so the row's gap stands for the spaces.
        ui.row(|ui| {
            ui.label(&bpm.map_or_else(|| "—".to_owned(), |value| format!("{value:.2}")));
            ui.label("·");
            ui.label(&clock(elapsed))
                .live(Live::Value(&elapsed_id(&n.id)), Format::Clock)
                .describe("Elapsed time");
            ui.label("/");
            ui.label(&clock(total));
        })
        .gap(CLOCK_GAP);
        ui.column(|ui| {
            for (meter, side) in [(0, "left"), (1, "right")] {
                ui.meter(Live::Meter(meter))
                    .size(w, 3.)
                    .label(&format!("Deck output level, {side}"));
            }
        })
        .gap(0.);
        return;
    }
    let loaded = duration > 0.;
    // Header: the cover's place, the track, its tempo and times; the pitch
    // stands over the tempo column.
    ui.row(|ui| {
        let colour = n
            .letter
            .map_or(rgb(110, 110, 110), |deck| DECK_COLORS[deck]);
        if n.described()
            .is_some_and(|source| source["cover"].as_bool() == Some(true))
        {
            ui.image(
                "cover",
                ImageSource::Cover { slot: "track" },
                [COVER, COVER],
            )
            .radius(4.)
            .describe("Track cover");
        } else {
            ui.canvas("cover", [COVER, COVER], |canvas| {
                canvas
                    .rounded_rect([0., 0.], [COVER, COVER], 4.)
                    .fill(rgb(18, 18, 18));
                canvas
                    .circle([COVER / 2., COVER / 2.], COVER * 0.18)
                    .fill(colour);
            })
            .describe("Track cover");
        }
        ui.column(|ui| {
            if loaded {
                ui.label(&track_title);
                if let Some(artist) = &artist {
                    ui.label(artist).text_style(TextStyle::Secondary).muted();
                }
            } else {
                ui.label("Drop a track").muted();
            }
        })
        .gap(2.)
        .grow();
        ui.column(|ui| {
            ui.row(|ui| {
                ui.spacer();
                match bpm.filter(|_| loaded) {
                    Some(bpm) => {
                        ui.label(&format!("{bpm:.2}"))
                            .text_style(TextStyle::Heading)
                            .describe("Playback tempo, beats per minute");
                    }
                    None => {
                        ui.label("—").text_style(TextStyle::Heading).muted();
                    }
                }
            });
            ui.row(|ui| {
                ui.spacer();
                if loaded {
                    let (elapsed, remaining, total) = times(pos, duration);
                    ui.row(|ui| {
                        ui.label(&clock(elapsed))
                            .live(Live::Value(&elapsed_id(&n.id)), Format::Clock)
                            .text_style(TextStyle::Secondary)
                            .describe("Elapsed time");
                        ui.label("/").text_style(TextStyle::Secondary);
                        ui.label(&clock(remaining))
                            .live(Live::Value(&remaining_id(&n.id)), Format::Clock)
                            .text_style(TextStyle::Secondary)
                            .describe("Remaining time");
                        ui.label("/").text_style(TextStyle::Secondary);
                        ui.label(&clock(total))
                            .text_style(TextStyle::Secondary)
                            .describe("Total time");
                    })
                    .gap(CLOCK_GAP);
                } else {
                    ui.label("–:–– / –:–– / –:––")
                        .text_style(TextStyle::Secondary)
                        .muted();
                }
            });
        })
        .gap(2.);
        let pitch = (ratio - 1.) * 100.;
        let percent = ui
            .label(&if loaded {
                format!("{pitch:+.2}%")
            } else {
                "—".to_owned()
            })
            .text_style(TextStyle::Secondary)
            .centered()
            .describe("Tempo change from the track's own tempo")
            .size(TEMPO_COLUMN, 16.);
        if !loaded {
            percent.muted();
        } else if pitch.abs() >= 0.005 {
            percent.accent();
        }
    })
    .gap(COLUMN_GAP)
    .centered();

    let performance = &n.runtime["performance"];
    let master = performance["master"].as_str() == Some(n.id.as_str());
    let synced = performance["enabled"].as_bool() == Some(true);
    // Sync, Master, the beat phase, nudge and the waveform's zoom; key lock
    // heads the tempo column.
    ui.row(|ui| {
        ui.row(|ui| {
            ui.row(|ui| {
                ui.toggle_button("sync", "Sync", synced)
                    .accent_selection()
                    .disabled(master)
                    .size(SYNC_WIDTH, ROW);
                ui.button("master", "Master")
                    .selected(master)
                    .size(SYNC_WIDTH, ROW);
            })
            .gap(4.);
            let span = (wave_width(view) - 334.).max(24.);
            ui.canvas("beat-phase", [span, ROW], |canvas| {
                for fraction in [0.25, 0.5, 0.75] {
                    canvas
                        .line([span * fraction, 7.], [span * fraction, ROW - 7.])
                        .stroke(rgb(109, 109, 109), 1.);
                }
                // The host reports phase only while this deck and Master both play.
                // A later deck (positive) draws left, where the slower arrow moves it.
                // HyprZero moves the marker with the phase as it paints.
                if performance["phase"]["beats"].as_f64().is_some() {
                    canvas.follow(Live::Node("phase_beats"), 0., -0.9 * span, |canvas| {
                        canvas
                            .line([span * 0.5, 5.], [span * 0.5, ROW - 5.])
                            .stroke(rgb(85, 204, 201), 2.);
                    });
                }
            })
            .grow()
            .describe("Beat phase relative to Master");
            ui.row(|ui| {
                for (id, label, icon) in [
                    ("nudge-slower", "Nudge slower", "chevron-left"),
                    ("nudge-faster", "Nudge faster", "chevron-right"),
                ] {
                    ui.button(id, label)
                        .icon(icon)
                        .momentary()
                        .disabled(playhead(n).is_none())
                        .size(ROW, ROW);
                }
            })
            .gap(4.);
            ui.row(|ui| {
                ui.button("wave-zoom-out", "Show more beats")
                    .icon("minus")
                    .disabled(!loaded || !n.wave.can_zoom(1))
                    .size(ROW, ROW);
                ui.button("wave-zoom-reset", &format!("{:.0}", n.wave.zoom_beats()))
                    .describe("Beats on the waveform · press for 16")
                    .disabled(!loaded)
                    .size(34., ROW);
                ui.button("wave-zoom-in", "Show fewer beats")
                    .icon("plus")
                    .disabled(!loaded || !n.wave.can_zoom(-1))
                    .size(ROW, ROW);
            })
            .gap(4.);
        })
        .gap(12.)
        .centered()
        .grow();
        let lock = n.value("key-lock", 1.) >= 0.5;
        ui.toggle_button("key-lock", "Key", lock)
            .accent_selection()
            .describe("Key lock · a tempo change keeps the key")
            .size(TEMPO_COLUMN, ROW);
    })
    .gap(COLUMN_GAP)
    .centered();

    let wave_width = wave_width(view);
    let detail_height = if view.surface == Surface::Inspector {
        70.
    } else {
        // Two thirds of the height left: the main waveform does not crowd
        // the deck.
        ((view.size[1] - 164.) * 2. / 3.).clamp(48., 213.)
    };
    // The tempo fader runs exactly beside the detailed waveform, its − +
    // beside the overview.
    ui.row(|ui| {
        ui.column(|ui| {
            let size = [wave_width, detail_height];
            // The waveforms follow the delivered playhead as HyprZero paints,
            // unless a seek or a scrub holds them where the hand put the track.
            let live = !n.seeking() && n.wave.scrub_position().is_none();
            let detail = n.wave.detail_view(view.surface, pos).live(live);
            ui.canvas("detail", size, |c| {
                n.wave
                    .detail
                    .draw(c, size, detail, &n.source, n.grid(), &n.cues)
            })
            .momentum()
            .describe("Detailed waveform · drag the track under the playhead");
            let size = [wave_width, ROW];
            ui.canvas("overview", size, |c| {
                n.wave.overview.draw(
                    c,
                    size,
                    Viewport::overview(duration, pos).live(live),
                    &n.source,
                    n.grid(),
                    &n.cues,
                )
            })
            .describe("Track overview · click to seek");
        })
        .gap(WAVE_GAP);
        ui.column(|ui| {
            ui.slider("speed", n.value("speed", 1.))
                .label("Tempo")
                .range(1. - PITCH_RANGE, 1. + PITCH_RANGE)
                .default_value(1.)
                .step(0.0001)
                .vertical(true)
                .reversed(true)
                .value_label(false)
                .size(38., detail_height);
            ui.row(|ui| {
                for (id, label, icon) in [
                    ("speed-minus", "Tempo down · hold to keep going", "minus"),
                    ("speed-plus", "Tempo up · hold to keep going", "plus"),
                ] {
                    ui.button(id, label)
                        .icon(icon)
                        .momentary()
                        .repeating()
                        .disabled(playhead(n).is_none())
                        .size(ROW, ROW);
                }
            })
            .gap(4.);
        })
        .gap(WAVE_GAP)
        .centered();
    })
    .gap(COLUMN_GAP);

    if let Some(error) = &n.wave.error {
        ui.row(|ui| {
            ui.label(error).text_style(TextStyle::Secondary).grow();
            ui.button("retry-wave", "Retry waveform").compact();
        })
        .gap(4.);
    }
    let playing = n.playing() && (n.cue_surface().is_none() || n.cue_taken_over);
    let waiting = n.pending_play.is_some();
    let transport = |ui: &mut Ui| {
        // The play glyph stays; playback shows as the green selected state.
        ui.button("play", "Play")
            .icon("custom-media-play")
            .momentary()
            .selected(playing || waiting)
            .accent_selection()
            .describe(if waiting {
                "Starts as soon as the deck is ready · press to cancel"
            } else if playing {
                "Playing · press to pause"
            } else {
                "Play"
            })
            .disabled(!loaded)
            .size(40., ROW);
        ui.button("cue", "CUE")
            .momentary()
            .describe("Set a cue while paused, hold at the cue to listen, or return while playing")
            .disabled(!loaded)
            .size(52., ROW);
        ui.button("cup", "CUP")
            .momentary()
            .describe("Play from the main cue")
            .disabled(main_cue(n).is_none())
            .size(52., ROW);
    };
    let window = loop_window(n);
    let loops = |ui: &mut Ui| {
        let active = active_loop(n.grid(), &n.source["loop"]);
        ui.button("loops-shorter", "Shorter loop lengths")
            .icon("chevron-left")
            .disabled(window == 0 || n.grid().is_null())
            .size(ROW, ROW);
        for (index, (id, caption, label, _)) in
            BEAT_LOOPS.iter().enumerate().skip(window).take(LOOP_WINDOW)
        {
            ui.toggle_button(id, caption, active == Some(index))
                .accent_selection()
                .describe(label)
                .disabled(n.grid().is_null())
                .size(38., ROW);
        }
        ui.button("loops-longer", "Longer loop lengths")
            .icon("chevron-right")
            .disabled(window >= DEFAULT_LOOP_WINDOW || n.grid().is_null())
            .size(ROW, ROW);
    };
    if w >= 440. {
        ui.row(|ui| {
            ui.row(transport).gap(4.);
            ui.row(loops).gap(4.);
        })
        .gap(16.);
    } else {
        ui.column(|ui| {
            ui.row(transport).gap(4.);
            ui.row(loops).gap(4.);
        })
        .gap(8.);
    }
    if view.surface == Surface::Tile {
        return;
    }
    if let Some(reason) = n.runtime["performance"]["note"].as_str() {
        ui.label(reason);
    }
    if synced {
        let offset = n.runtime["performance"]["offset_milliseconds"]
            .as_f64()
            .unwrap_or(0.);
        ui.row(|ui| {
            ui.label("Sync offset (ms)");
            ui.text_field("sync-offset", &format!("{offset:.1}"));
            ui.button("sync-offset-reset", "Reset offset");
        });
    }
    ui.flow(|ui| {
        ui.button("cue-return", "Return to cue")
            .disabled(main_cue(n).is_none());
        ui.button("cue-clear", "Clear cue")
            .disabled(main_cue(n).is_none());
        ui.button("in", "Loop In").disabled(playhead(n).is_none());
        ui.button("out", "Loop Out").disabled(
            !n.loop_in
                .zip(playhead(n))
                .is_some_and(|(start, end)| end > start),
        );
        ui.button("loop-clear", "Clear loop")
            .disabled(n.source["loop"].is_null());
    });
    if let Some(t) = n.loop_in {
        ui.row(|ui| {
            ui.label(&format!("Loop In at {}", clock(t)));
            ui.button("cancel-in", "Cancel Loop In");
        });
    }
    let region = &n.source["loop"];
    if !region.is_null() {
        ui.row(|ui| {
            for (id, label, field) in [
                ("loop-start", "From (s)", "start_seconds"),
                ("loop-end", "To (s)", "end_seconds"),
            ] {
                ui.label(label);
                ui.text_field(id, &format!("{:.3}", region[field].as_f64().unwrap_or(0.)))
                    .grow();
            }
        });
    }
    grid::draw(
        ui,
        &n.source,
        &n.analysis,
        n.grid()["bpm"].as_f64(),
        playhead(n).is_some(),
    );
    ui.knob("pitch", n.value("pitch", 0.))
        .range(-12., 12.)
        .default_value(0.)
        .label("Pitch · st");
}

pub(super) fn input(view: &View, n: &mut Node, element: &str, input: &Input) -> Result<bool> {
    if matches!(element, "speed-minus" | "speed-plus") {
        return n.step_tempo(
            view.surface,
            if element == "speed-minus" { -1 } else { 1 },
            input,
            (1. - PITCH_RANGE, 1. + PITCH_RANGE),
        );
    }
    // Play and CUP act on the press; their release carries nothing.
    if matches!(element, "play" | "cup") && matches!(input, Input::Toggle(false) | Input::Cancel) {
        return Ok(true);
    }
    if let Some(i) = ["speed", "pitch", "key-lock"]
        .iter()
        .position(|p| *p == element)
    {
        return n.parameter(view.surface, element, i, input);
    }
    let command = |op: &str| Json::object().with("op", op);
    let seek = |time: f64, playing| command("seek").with("seconds", time).with("play", playing);
    let cue = |value| command("cue").with("id", "main").with("cue", value);
    if element == "cue" && matches!(input, Input::Toggle(false) | Input::Cancel) {
        if n.cue_surface() == Some(view.surface) {
            n.end_cue()?;
        }
        return Ok(true);
    }
    let beats = BEAT_LOOPS
        .iter()
        .find(|(id, ..)| *id == element)
        .map(|(.., beats)| *beats);
    if beats.is_some()
        || matches!(
            element,
            "play" | "cue" | "cup" | "in" | "out" | "grid-anchor"
        )
        || (element == "overview" && matches!(input, Input::Press(_)))
        || (element == "detail"
            && (matches!(input, Input::Release(_)) || n.runtime["instance"].is_null()))
    {
        n.observe_runtime(n.project.call("instanceRuntime", n.target.clone())?);
    }
    let pos = n.position();
    if let Some((label, grid)) = grid::change(
        element,
        input,
        &n.source["grid"],
        n.analysis.suggestion(),
        playhead(n),
    )? {
        n.edit_source(label, command("grid").with("grid", grid))?;
        return Ok(true);
    }
    if let Some(beats) = beats {
        match input {
            Input::Toggle(true) | Input::Click => {
                let (start, end) = beat_loop(
                    n.grid(),
                    active_loop_start(n),
                    n.position(),
                    beats,
                    n.duration(),
                )
                .ok_or_else(|| Error::failed("This beat loop does not fit the track"))?;
                set_loop(n, start, end)?;
            }
            Input::Toggle(false) if !n.source["loop"].is_null() => n.edit_source(
                "Exit deck loop",
                command("loop").with("region", n.source["loop"].clone().with("enabled", false)),
            )?,
            _ => return Ok(false),
        }
        return Ok(true);
    }
    match (element, input) {
        ("retry-wave", Input::Click) => n.wave.error = None,
        ("loops-shorter", Input::Click) => n.loop_window = loop_window(n).saturating_sub(1),
        ("loops-longer", Input::Click) => {
            n.loop_window = (loop_window(n) + 1).min(DEFAULT_LOOP_WINDOW)
        }
        ("wave-zoom-in", Input::Click) => n.wave.zoom(-1),
        ("wave-zoom-out", Input::Click) => n.wave.zoom(1),
        ("wave-zoom-reset", Input::Click) => n.wave.reset_zoom(),
        ("load", Input::Click) => {
            n.project.call(
                "pickRudimentSource",
                Json::object()
                    .with("epoch", n.target["base"]["epoch"].clone())
                    .with(
                        "request",
                        Json::object()
                            .with("node", n.id.as_str())
                            .with("slot", "track"),
                    ),
            )?;
        }
        ("play", Input::Toggle(true) | Input::Click) => {
            // A second press while waiting for the deck cancels the wait.
            if n.pending_play.take().is_some() {
                n.note.clear();
                return Ok(true);
            }
            let takeover = n.cue_surface().is_some() && !n.cue_taken_over;
            let play = !n.playing() || takeover;
            match n.transport(command(if play { "play" } else { "pause" })) {
                // A track loading or the graph changing: start once ready.
                Err(error) if play && !takeover => n.wait_to_play(error.to_string()),
                result => result?,
            }
            n.cue_taken_over |= takeover;
        }
        ("cup", Input::Toggle(true) | Input::Click) => {
            let time = main_cue(n).ok_or_else(|| Error::failed("Set the main cue first"))?;
            n.transport(seek(time, true))?;
        }
        // Master again lets go: the project's clock leads SYNC again.
        ("master", Input::Click) => {
            let master = n.runtime["performance"]["master"].as_str() == Some(n.id.as_str());
            n.transport(command(if master {
                "release_master"
            } else {
                "set_master"
            }))?
        }
        ("nudge-slower" | "nudge-faster", input) => {
            return n.nudge(
                view.surface,
                if element == "nudge-slower" { -1 } else { 1 },
                input,
            );
        }
        ("sync", Input::Toggle(on)) => n.transport(command("set_sync").with("enabled", *on))?,
        ("sync-offset", Input::Text(text)) => {
            n.transport(command("set_sync_offset").with("milliseconds", number(text)?))?;
        }
        ("sync-offset-reset", Input::Click) => {
            n.transport(command("set_sync_offset").with("milliseconds", 0.))?;
        }
        ("overview", Input::Press(point)) => {
            if let Some(time) = Viewport::overview(n.duration(), pos).time_at(
                point[0],
                wave_width(view),
                n.duration(),
            ) {
                seek_to(n, time)?;
            }
        }
        ("overview", Input::Move(_) | Input::Release(_) | Input::Cancel) => {}
        ("detail", Input::Press(_) | Input::Move(_) | Input::Release(_) | Input::Cancel) => {
            if let Some(time) = n.wave.scrub(
                view.surface,
                input,
                n.display_position(),
                wave_width(view),
                n.duration(),
            ) {
                seek_to(n, time)?;
            }
        }
        ("cue", Input::Toggle(true)) if n.cue_surface().is_some() => {}
        ("cue", Input::Toggle(true))
            if !n.playing() && main_cue(n).is_some_and(|t| (pos - t).abs() <= 1. / 8000.) =>
        {
            n.begin_cue(view.surface)?;
        }
        ("cue", Input::Click | Input::Toggle(true)) if !n.playing() => {
            n.edit_source(
                "Set deck cue",
                cue(Json::object().with("seconds", pos).with("name", "Main cue")),
            )?;
        }
        ("cue", Input::Toggle(true)) | ("cue" | "cue-return", Input::Click) => {
            n.transport(seek(main_cue(n).unwrap_or(0.), false))?
        }
        ("cue-clear", Input::Click) => n.edit_source("Clear deck cue", cue(Json::Null))?,
        ("in", Input::Click) => {
            n.loop_in =
                Some(playhead(n).ok_or_else(|| Error::failed("The audio playhead is not ready"))?);
        }
        ("cancel-in", Input::Click) => n.loop_in = None,
        ("out", Input::Click) => {
            let pos =
                playhead(n).ok_or_else(|| Error::failed("The audio playhead is not ready"))?;
            let start = n
                .loop_in
                .filter(|s| *s < pos)
                .ok_or_else(|| Error::failed("Set Loop In before Loop Out"))?;
            set_loop(n, start, pos)?;
            n.loop_in = None;
        }
        ("loop-clear", Input::Click) => n.edit_source(
            "Clear deck loop",
            command("loop").with("region", Json::Null),
        )?,
        ("loop-start" | "loop-end", Input::Text(text)) => {
            let value = number(text)?;
            let old = &n.source["loop"];
            let (start, end) = match element {
                "loop-start" => (value, old["end_seconds"].as_f64()),
                _ => (
                    old["start_seconds"]
                        .as_f64()
                        .ok_or_else(|| Error::failed("Set a loop first"))?,
                    Some(value),
                ),
            };
            let end = end.ok_or_else(|| Error::failed("Set a loop first"))?;
            if start < 0. || end <= start || end > n.duration() {
                return Err(Error::failed("Loop bounds must lie within the track"));
            }
            n.edit_source(
                "Edit deck loop",
                command("loop").with(
                    "region",
                    old.clone()
                        .with("start_seconds", start)
                        .with("end_seconds", end),
                ),
            )?;
        }
        ("analyze", Input::Click) => n.request_grid()?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn number(text: &str) -> Result<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| Error::failed("Enter a finite number"))
}

fn set_loop(n: &Node, start: f64, end: f64) -> Result<()> {
    if end <= start {
        return Err(Error::failed("The loop must contain audio"));
    }
    n.edit_source(
        "Set deck loop",
        Json::object().with("op", "loop").with(
            "region",
            Json::object()
                .with("start_seconds", start)
                .with("end_seconds", end)
                .with("enabled", true),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_start_at_the_heads_beat_or_beat_fraction_and_keep_their_length() {
        let grid = Json::object()
            .with("bpm", 120.)
            .with("anchor_seconds", 0.125);
        assert_eq!(beat_loop(&grid, None, 0., 0.25, 1.), Some((0., 0.125)));
        assert_eq!(beat_loop(&grid, None, 0.8, 0.5, 1.), Some((0.625, 0.875)));
        // Past the first half of its beat, a half-beat loop takes the second half.
        assert_eq!(beat_loop(&grid, None, 0.9, 0.5, 2.), Some((0.875, 1.125)));
        assert_eq!(beat_loop(&grid, None, 0.8, 1., 2.), Some((0.625, 1.125)));
        assert_eq!(beat_loop(&grid, None, 0.8, 2., 1.), None);
        // An active 4-beat loop from 0.625: 8 beats keep its start; 1 beat and
        // half a beat take the part the head is in.
        assert_eq!(
            beat_loop(&grid, Some(0.625), 2.1, 8., 9.),
            Some((0.625, 4.625))
        );
        assert_eq!(
            beat_loop(&grid, Some(0.625), 2.1, 1., 9.),
            Some((1.625, 2.125))
        );
        assert_eq!(
            beat_loop(&grid, Some(0.625), 2.1, 0.5, 9.),
            Some((1.875, 2.125))
        );
        let region = Json::object()
            .with("start_seconds", 0.)
            .with("end_seconds", 2.)
            .with("enabled", true);
        assert_eq!(active_loop(&grid, &region), Some(4));
        assert_eq!(active_loop(&grid, &region.with("enabled", false)), None);
    }

    #[test]
    fn a_longer_loop_keeps_the_start_of_the_active_one_on_any_beat() {
        // The real grid of the owner's track: recomputing a beat from its
        // stored start used to land one beat early on 20 of 800 beats.
        let grid = Json::object()
            .with("bpm", 124.)
            .with("anchor_seconds", 0.028408692131180222);
        let step = 60. / 124.;
        for beat in 0..800 {
            let head = 0.028408692131180222 + beat as f64 * step + 0.3 * step;
            let (start, _) = beat_loop(&grid, None, head, 4., 1e4).unwrap();
            let expected = 0.028408692131180222 + beat as f64 * step;
            assert!(
                (start - expected).abs() < 1e-9,
                "beat {beat}: {start} vs {expected}"
            );
            assert_eq!(
                beat_loop(&grid, Some(start), head, 8., 1e4),
                Some((start, start + 8. * step)),
                "beat {beat}"
            );
        }
    }

    #[test]
    fn a_deck_reads_its_letter_and_its_times_add_up() {
        assert_eq!(deck_letter(Some("Deck A")), Some(0));
        assert_eq!(deck_letter(Some("Deck D ")), Some(3));
        assert_eq!(deck_letter(Some("Left deck")), None);
        assert_eq!(deck_letter(None), None);
        // 7.3 s into 6:27.2: the remainder rounds up, so 0:07 + 6:20 = 6:27.
        assert_eq!(times(7.3, 387.2), (7., 380., 387.));
        assert_eq!(times(0., 347.27), (0., 347., 347.));
        assert_eq!(times(400., 387.2), (387., 0., 387.));
        assert_eq!(clock(0.), "0:00");
        assert_eq!(clock(380.), "6:20");
        assert_eq!(clock(3_725.), "1:02:05");
    }

    #[test]
    fn the_files_own_tags_name_the_track_over_its_file_name() {
        let info = Json::object().with("name", "Dubfire - Sound Bath.m4a");
        let described = Json::object().with(
            "tags",
            Json::object()
                .with("title", "Sound Bath (Original Mix)")
                .with("artist", "Dubfire"),
        );
        assert_eq!(
            track_names(&track_info(&info, Some(&described)), ""),
            ("Sound Bath (Original Mix)".into(), Some("Dubfire".into()))
        );
        assert_eq!(
            track_names(&track_info(&info, None), ""),
            ("Sound Bath".into(), Some("Dubfire".into()))
        );
        assert_eq!(
            track_names(&track_info(&Json::Null, Some(&described)), "x"),
            ("Sound Bath (Original Mix)".into(), Some("Dubfire".into()))
        );
    }

    #[test]
    fn track_names_follow_tags_then_the_file_name() {
        let named = |name: &str| track_names(&Json::object().with("name", name), "");
        assert_eq!(
            named("Danturu -  Yes, Smile and Laugth😊"),
            (
                "Yes, Smile and Laugth😊".to_owned(),
                Some("Danturu".to_owned())
            )
        );
        assert_eq!(
            named("Artist - Title.mp3"),
            ("Title".to_owned(), Some("Artist".to_owned()))
        );
        assert_eq!(named("Mr. Brightside"), ("Mr. Brightside".to_owned(), None));
        assert_eq!(named("A - B - C"), ("A - B - C".to_owned(), None));
        let tagged = Json::object()
            .with("name", "x - y")
            .with("title", "Song")
            .with("artist", "Band");
        assert_eq!(
            track_names(&tagged, ""),
            ("Song".to_owned(), Some("Band".to_owned()))
        );
    }
}
