use super::node::HoldSurface;
use hyprzero_rudiment_sdk::{prelude::*, ui::WaveformBin};

// Bounded media pages keep the native program independent of source length.
// One bucket per visible point avoids the coarse 96-column overview.
const COLUMNS: usize = 512;
const DETAIL_COLUMNS: usize = 768;
const MAX_DETAIL_FRAMES: u64 = 1_048_576;
const DEFAULT_ZOOM_BEATS: f64 = 16.;
/// Zoom steps around the default: 2 to 32 beats.
const ZOOM_STEPS: std::ops::RangeInclusive<i8> = -3..=1;

fn drawing_amplitude(value: f64) -> f64 {
    // A deck sends both waveforms in one 256 KiB scene. Five decimal
    // places are finer than the vertical resolution of any supported view.
    (value.clamp(-1., 1.) * 100_000.).round() / 100_000.
}

/// The source-time interval currently visible on a canvas.
#[derive(Clone, Copy)]
pub(super) struct Viewport {
    start: f64,
    end: f64,
    /// The width in seconds, exactly as chosen: `end - start` rounds
    /// differently from one head to the next, and the motion scale must not.
    span: f64,
    head: f64,
    /// Moves with the delivered playhead as HyprZero paints.
    live: bool,
    follows: bool,
}

impl Viewport {
    pub(super) fn overview(duration: f64, head: f64) -> Self {
        Self {
            start: 0.,
            end: duration,
            span: duration,
            head,
            live: false,
            follows: false,
        }
    }

    pub(super) fn detail(head: f64, span: f64) -> Self {
        Self {
            start: head - span / 2.,
            end: head + span / 2.,
            span,
            head,
            live: false,
            follows: true,
        }
    }

    pub(super) fn live(mut self, live: bool) -> Self {
        self.live = live;
        self
    }

    pub(super) fn time_at(self, x: f64, width: f64, duration: f64) -> Option<f64> {
        (width > 0. && duration > 0. && self.end > self.start).then(|| {
            (self.start + (self.end - self.start) * (x / width).clamp(0., 1.)).clamp(0., duration)
        })
    }
}

/// Keep buckets aligned to the same source frames when moving between pages.
/// The final page may extend beyond EOF; the media service returns those bins empty.
/// A page for a playing deck (`lead`) runs ahead: a quarter of its spare room
/// stays behind the view and the rest lies ahead, so a new page, and with it
/// a drawing of the deck, comes about every eight seconds instead of four.
fn detail_cache(head: f64, span: f64, rate: u64, lead: bool) -> (u64, u64) {
    let rate = rate as f64;
    let columns = DETAIL_COLUMNS as u64;
    let visible = (span * rate).ceil() as u64;
    let fine_bucket_limit = (MAX_DETAIL_FRAMES / columns).next_power_of_two() / 2;
    let padded_bucket = visible
        .saturating_mul(4)
        .div_ceil(columns)
        .max(1)
        .next_power_of_two();
    let bucket = if visible + (rate * 1.4).ceil() as u64 <= fine_bucket_limit * columns {
        padded_bucket.min(fine_bucket_limit)
    } else {
        padded_bucket
    };
    let page = bucket * columns;
    let padding = (page - visible) / 2;
    let stride = (padding / 3 / bucket).max(1) * bucket;
    let behind = if lead { padding / 4 } else { padding };
    let left = (head * rate).max(0.) as u64;
    let left = left.saturating_sub(visible / 2 + behind);
    let start = left / stride * stride;
    (start, start + page)
}

struct Scrub {
    owner: HoldSurface,
    origin: f64,
    width: f64,
    span: f64,
    head: f64,
    preview: Option<f64>,
}

#[derive(Default, PartialEq)]
pub(super) struct Envelope {
    pub start: f64,
    pub end: f64,
    channels: Vec<Vec<WaveformBin>>,
    bands: Vec<Vec<[f64; 3]>>,
    frames: [u64; 2],
    complete: bool,
    /// Measured from the page's own samples, not the whole-track envelope.
    fine: bool,
}

#[derive(Default)]
pub(super) struct Wave {
    rate: u64,
    zoom_step: i8,
    pub grid_bpm: Option<f64>,
    scrub: Option<Scrub>,
    pub error: Option<String>,
    pub duration: f64,
    pub overview: Envelope,
    pub detail: Envelope,
}

impl Wave {
    pub(super) fn zoom_beats(&self) -> f64 {
        DEFAULT_ZOOM_BEATS * 2_f64.powi(i32::from(self.zoom_step))
    }

    fn detail_span(&self) -> f64 {
        self.zoom_beats() * 60. / self.grid_bpm.unwrap_or(60.)
    }

    pub(super) fn can_zoom(&self, step: i8) -> bool {
        self.scrub.is_none() && ZOOM_STEPS.contains(&(self.zoom_step + step))
    }

    pub(super) fn zoom(&mut self, step: i8) {
        if self.can_zoom(step) {
            self.zoom_step += step;
        }
    }

    /// The default detail zoom: sixteen beats, or sixteen seconds without a grid.
    pub(super) fn can_reset_zoom(&self) -> bool {
        self.scrub.is_none() && self.zoom_step != 0
    }

    pub(super) fn reset_zoom(&mut self) {
        if self.can_reset_zoom() {
            self.zoom_step = 0;
        }
    }

    pub(super) fn detail_view(&self, surface: Surface, delivered: f64) -> Viewport {
        match self.scrub.as_ref().filter(|g| g.owner.surface == surface) {
            Some(g) => Viewport::detail(g.preview.unwrap_or(g.head), g.span),
            None => Viewport::detail(delivered, self.detail_span()),
        }
    }

    /// Where a scrub in progress has put the track, on any surface: the
    /// clock, remaining time and overview follow it while the hand moves.
    pub(super) fn scrub_position(&self) -> Option<f64> {
        self.scrub.as_ref().map(|g| g.preview.unwrap_or(g.head))
    }

    pub(super) fn release_unobserved_scrub(&mut self, readers: &[Surface]) {
        if self.scrub.as_mut().is_some_and(|g| g.owner.absent(readers)) {
            self.scrub = None;
        }
    }

    pub(super) fn scrub(
        &mut self,
        surface: Surface,
        input: &Input,
        head: f64,
        width: f64,
        duration: f64,
    ) -> Option<f64> {
        if self
            .scrub
            .as_ref()
            .is_some_and(|g| g.owner.surface != surface)
        {
            return None;
        }
        let span = self.detail_span();
        match input {
            Input::Press([x, _]) if width > 0. && duration > 0. => {
                self.scrub = Some(Scrub {
                    owner: HoldSurface::new(surface),
                    origin: *x,
                    width,
                    span,
                    head,
                    preview: None,
                });
            }
            Input::Move([x, _]) | Input::Release([x, _]) => {
                let Some(g) = &mut self.scrub else {
                    return matches!(input, Input::Release(_))
                        .then(|| Viewport::detail(head, span).time_at(*x, width, duration))
                        .flatten();
                };
                let delta = g.origin - x;
                if delta.abs() >= 3. || g.preview.is_some() {
                    g.preview = Some((g.head + delta / g.width * g.span).clamp(0., duration));
                }
                if matches!(input, Input::Release(_)) {
                    let time = g.preview.or_else(|| {
                        Viewport::detail(g.head, g.span).time_at(*x, g.width, duration)
                    });
                    self.scrub = None;
                    return time;
                }
            }
            Input::Cancel => self.scrub = None,
            _ => {}
        }
        None
    }

    pub fn release(&self, project: &Project, target: &Json, id: &str) {
        for part in ["overview", "detail"] {
            let _ = project.module(
                "ferment.media",
                "releaseWaveform",
                waveform_scope(target, id, part),
            );
        }
    }

    pub fn poll(
        &mut self,
        project: &Project,
        target: &Json,
        id: &str,
        source: &Json,
        head: f64,
        playing: bool,
    ) -> Result<bool> {
        let Some(resource) = source["resource"].as_str() else {
            return Ok(false);
        };
        let saved_duration = source["info"]["duration_seconds"].as_f64();
        let mut changed = false;
        for part in ["overview", "detail"] {
            let duration = saved_duration.unwrap_or(self.duration);
            let rate = self.rate;
            let (start_frame, end_frame, columns, fine) = if part == "overview" {
                if self.overview.complete && self.overview.end == duration {
                    continue;
                }
                (
                    0,
                    (duration * rate as f64).round().max(1.) as u64,
                    COLUMNS,
                    false,
                )
            } else {
                if rate == 0 || duration <= 0. {
                    continue;
                }
                let (center, span) = self.scrub.as_ref().map_or((head, self.detail_span()), |g| {
                    (g.preview.unwrap_or(g.head), g.span)
                });
                let (start, end) =
                    detail_cache(center, span, rate, playing && self.scrub.is_none());
                let ahead = if playing { 0.70 } else { 0. };
                let range = Viewport::detail(center, span);
                let visible = self.detail.complete
                    && end - start == self.detail.frames[1] - self.detail.frames[0]
                    && self.detail.start <= range.start.max(0.)
                    && self.detail.end >= range.end.min(duration);
                let exact = end - start <= MAX_DETAIL_FRAMES;
                if visible
                    && self.detail.end >= (range.end + ahead).min(duration)
                    && (self.detail.fine || !exact)
                {
                    continue;
                }
                // After a jump the page first comes from the whole-track envelope
                // the overview already holds, at once; the exact page follows.
                // Pages ahead of playback load exactly while the old one shows.
                (start, end, DETAIL_COLUMNS, exact && visible)
            };
            let envelope = if part == "overview" {
                &mut self.overview
            } else {
                &mut self.detail
            };
            if envelope.complete
                && envelope.frames == [start_frame, end_frame]
                && envelope.fine == fine
            {
                continue;
            }
            let quality = if fine { "spectrum_detail" } else { "spectrum" };
            // Ask the media owner for its source rate before converting source seconds to frames.
            let query = waveform_scope(target, id, part)
                .with("resource", resource)
                .with("start_frame", start_frame.to_string())
                .with("end_frame", end_frame.to_string())
                .with("pixels", columns)
                .with("quality", quality);
            let page = |offset, count| {
                project.module(
                    "ferment.media",
                    "waveformProgress",
                    query
                        .clone()
                        .with("channel_offset", offset)
                        .with("max_channels", count),
                )
            };
            let (reply, right) = match page(0_u64, 2_u64) {
                Err(error) if error.code == "limit" => {
                    let left = page(0, 1)?;
                    let right = if left["data"]["source_channels"].as_u64().unwrap_or(0) >= 2 {
                        Some(page(1, 1)?)
                    } else {
                        None
                    };
                    (left, right)
                }
                other => (other?, None),
            };
            let data = &reply["data"];
            let Some(source_rate) = data["sample_rate"].as_u64().filter(|n| *n > 0) else {
                continue;
            };
            self.rate = source_rate;
            let frames = reply["expected_frames"]
                .as_u64()
                .or_else(|| data["prepared_frames"].as_u64())
                .unwrap_or(0);
            if part == "overview" {
                self.duration = saved_duration.unwrap_or(frames as f64 / source_rate as f64);
            }
            if rate != source_rate {
                continue;
            }
            let data_channels = data["channels"].as_array().unwrap_or_default();
            // The native deck displays one combined lane. Mix bucket energy
            // here once per page; preserve extrema even for anti-phase stereo.
            let mut channel = Vec::with_capacity(columns);
            let mut spectrum = Vec::with_capacity(columns);
            let inputs: Vec<_> = data_channels
                .iter()
                .chain(
                    right
                        .as_ref()
                        .and_then(|r| r["data"]["channels"].as_array())
                        .unwrap_or_default(),
                )
                .filter_map(Json::as_array)
                .collect();
            for i in 0..inputs.iter().map(|c| c.len()).max().unwrap_or(0) {
                let mut bin = WaveformBin {
                    min: 1.,
                    max: -1.,
                    rms: 0.,
                    frames: 0,
                };
                let mut measured = 0.;
                let mut energy = [0.; 3];
                for input in &inputs {
                    let Some(bucket) = input.get(i) else { continue };
                    let frames = bucket["frames"].as_u64().unwrap_or(0);
                    if frames == 0 {
                        continue;
                    }
                    bin.frames = bin.frames.max(frames);
                    bin.min = bin.min.min(bucket["min"].as_f64().unwrap_or(0.));
                    bin.max = bin.max.max(bucket["max"].as_f64().unwrap_or(0.));
                    bin.rms += bucket["rms"].as_f64().unwrap_or(0.).powi(2) * frames as f64;
                    measured += frames as f64;
                    for (j, sum) in energy.iter_mut().enumerate() {
                        *sum +=
                            bucket["band_rms"][j].as_f64().unwrap_or(0.).powi(2) * frames as f64;
                    }
                }
                if bin.frames == 0 {
                    bin.min = 0.;
                    bin.max = 0.;
                }
                bin.min = drawing_amplitude(bin.min);
                bin.max = drawing_amplitude(bin.max);
                let weight = measured.max(1.);
                bin.rms = drawing_amplitude((bin.rms / weight).sqrt());
                channel.push(bin);
                spectrum.push(energy.map(|sum| drawing_amplitude((sum / weight).sqrt())));
            }
            let complete = reply["status"].as_str() == Some("ready")
                && right
                    .as_ref()
                    .is_none_or(|r| r["status"].as_str() == Some("ready"));
            if !complete && envelope.complete && part == "detail" {
                continue;
            }
            let frames = [
                data["start_frame"].as_u64().unwrap_or(start_frame),
                data["end_frame"].as_u64().unwrap_or(end_frame),
            ];
            let next = Envelope {
                start: frames[0] as f64 / source_rate as f64,
                end: if part == "overview" {
                    duration
                } else {
                    frames[1] as f64 / source_rate as f64
                },
                channels: vec![channel],
                bands: vec![spectrum],
                frames,
                complete,
                fine,
            };
            changed |= *envelope != next;
            *envelope = next;
        }
        Ok(changed)
    }
}

fn waveform_scope(target: &Json, id: &str, part: &str) -> Json {
    Json::object()
        .with("epoch", target["base"]["epoch"].clone())
        .with("view", format!("dj-{id}-waveform-{part}"))
}

impl Envelope {
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        size: [f64; 2],
        view: Viewport,
        source: &Json,
        grid: &Json,
        cues: &[Json],
    ) {
        let [w, h] = size;
        canvas.rect([0., 0.], size).fill(rgb(0, 0, 0));
        if self.channels.is_empty() {
            canvas
                .line([0., h / 2.], [w, h / 2.])
                .stroke(rgb(73, 78, 81), 1.);
        }
        if view.end <= view.start || source["resource"].is_null() {
            return;
        }
        let x = |seconds: f64| (seconds - view.start) / view.span * w;
        let region = &source["loop"];
        let media_end = source["info"]["duration_seconds"]
            .as_f64()
            .unwrap_or(self.end);
        let scale = w / view.span;
        // A strip that moves under the playhead covers the whole page, so it
        // runs until the next page arrives; while that page is on its way,
        // half a window on each side.
        let (left, right) = if view.live && view.follows {
            let page = !self.channels.is_empty()
                && self.start <= view.start.max(0.)
                && self.end >= view.end.min(media_end);
            let (start, end) = if page {
                (self.start, self.end)
            } else {
                (view.start, view.end)
            };
            (
                start.min(view.start - view.span / 2.),
                end.max(view.end + view.span / 2.),
            )
        } else {
            (view.start, view.end)
        };
        let (left, right) = (left.max(0.), right.min(media_end));
        let content = |canvas: &mut Canvas| {
            if let [left, rest @ ..] = self.channels.as_slice() {
                let channels: [&[WaveformBin]; 2] = [left, rest.first().map_or(&[], Vec::as_slice)];
                let bands: [&[[f64; 3]]; 2] = std::array::from_fn(|index| {
                    self.bands.get(index).map(Vec::as_slice).unwrap_or_default()
                });
                let count = self.channels.len().min(2);
                canvas.spectral_waveform(
                    [x(self.start), 0.],
                    [x(self.end) - x(self.start), h],
                    self.frames,
                    &channels[..count],
                    &bands[..count],
                );
            }
            // Beat lines lie over the waveform so the kick shows against them.
            for (seconds, downbeat) in beat_marks(grid, left, right, x(right) - x(left)) {
                let at = x(seconds);
                let (color, width) = if downbeat {
                    (rgb(134, 155, 171), 1.5)
                } else {
                    (rgb(58, 72, 79), 1.)
                };
                canvas.line([at, 0.], [at, h]).stroke(color, width);
            }
            if region["enabled"].as_bool() == Some(true) {
                // Shade outside the loop over everything drawn, so no edge
                // of the shade shows while the strip moves.
                let (first, last) = (x(left).min(0.), x(right).max(w));
                let start = x(region["start_seconds"].as_f64().unwrap_or(0.)).clamp(first, last);
                let end = x(region["end_seconds"].as_f64().unwrap_or(0.)).clamp(start, last);
                canvas
                    .rect([first, 0.], [start - first, h])
                    .fill(rgba(0, 0, 0, 145));
                canvas
                    .rect([end, 0.], [last - end, h])
                    .fill(rgba(0, 0, 0, 145));
            }
            for cue in cues {
                if let Some(t) = cue["cue"]["seconds"].as_f64() {
                    let at = x(t);
                    if (left..=right).contains(&t) {
                        canvas.line([at, 0.], [at, h]).stroke(rgb(250, 188, 78), 2.);
                    }
                }
            }
        };
        let playhead = |canvas: &mut Canvas| {
            let at = x(view.head);
            if (0. ..=w).contains(&at) {
                canvas
                    .line([at, 0.], [at, h])
                    .stroke(rgb(249, 249, 245), 2.);
            }
        };
        let delivered = Live::Node("playhead");
        match (view.follows, view.live) {
            (true, true) => {
                canvas.follow(delivered, view.head, -scale, content);
                playhead(canvas);
            }
            (false, true) => {
                content(canvas);
                canvas.follow(delivered, view.head, scale, playhead);
            }
            (_, false) => {
                content(canvas);
                playhead(canvas);
            }
        }
    }
}

fn beat_marks(grid: &Json, start: f64, end: f64, width: f64) -> Vec<(f64, bool)> {
    let (Some(bpm), Some(anchor)) = (grid["bpm"].as_f64(), grid["anchor_seconds"].as_f64()) else {
        return Vec::new();
    };
    if !(1. ..=1000.).contains(&bpm) || end <= start || width <= 0. {
        return Vec::new();
    }
    let step = 60. / bpm;
    let distance = ((end - start) * 7. / (step * width)).ceil().max(1.) as i64;
    let bar = grid["meter"]
        .as_i64()
        .zip(grid["downbeat_phase"].as_i64())
        .filter(|&(meter, phase)| (1..=32).contains(&meter) && (0..meter).contains(&phase));
    let (stride, align) = match bar {
        Some((meter, phase)) if distance > 1 => (((distance + meter - 1) / meter) * meter, phase),
        _ => (distance, 0),
    };
    let first = ((start - anchor) / step).ceil() as i64;
    let mut beat = first + (align - first).rem_euclid(stride);
    let mut marks = Vec::new();
    while anchor + beat as f64 * step <= end {
        let downbeat = bar.is_some_and(|(meter, phase)| (beat - phase).rem_euclid(meter) == 0);
        marks.push((anchor + beat as f64 * step, downbeat));
        beat += stride;
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_eight_beat_detail_page_covers_a_drag_in_both_directions() {
        let rate = 44_100;
        let span = 8. * 60. / 124.145;
        let head = 152.5;
        let (start, end) = detail_cache(head, span, rate, false);
        assert!(end - start <= MAX_DETAIL_FRAMES);
        assert!(start as f64 / (rate as f64) <= head - 1.5 * span);
        assert!(end as f64 / (rate as f64) >= head + 1.5 * span);
    }

    #[test]
    fn a_playing_deck_gets_a_new_detail_page_less_than_ten_times_a_minute() {
        // Sixteen beats at 176 BPM, as a tone's grid gives, at 48 kHz.
        let rate = 48_000;
        let span = 16. * 60. / 176.47;
        let seconds = |frames: u64| frames as f64 / rate as f64;
        let mut head = 30.;
        let (mut start, mut end) = detail_cache(head, span, rate, true);
        let mut pages = 0;
        // A minute of playback in 120 ms ticks; a page is fetched when the
        // one held no longer reaches 0.7 s past the view, as `poll` asks.
        for _ in 0..500 {
            head += 0.12;
            assert!(
                seconds(start) <= head - span / 2.,
                "the view's left edge is on the page"
            );
            if seconds(end) < head + span / 2. + 0.7 {
                (start, end) = detail_cache(head, span, rate, true);
                pages += 1;
            }
        }
        assert!(pages < 10, "{pages} pages in a minute");
        // Stopped, the same view keeps at least half a view of room on both
        // sides for a drag.
        let (still_start, still_end) = detail_cache(head, span, rate, false);
        assert!(seconds(still_start) <= head - span);
        assert!(seconds(still_end) >= head + span);
    }

    #[test]
    fn waveform_amplitudes_keep_the_program_view_reply_small() {
        let sample = drawing_amplitude(0.12345678901234568);
        assert!(Json::from(-sample).to_string().len() <= 8);
        assert!(Json::from(sample).to_string().len() <= 7);
        assert!((sample - 0.12345678901234568).abs() <= 0.000005);
    }

    #[test]
    fn detail_scrubbing_freezes_the_press_head_and_keeps_it_centered_at_track_edges() {
        // Eight beats without a grid: an eight-second window.
        let mut wave = Wave {
            zoom_step: -1,
            ..Wave::default()
        };
        let tile = Surface::Tile;
        assert_eq!(wave.detail_view(tile, 0.).start, -4.);
        assert_eq!(wave.detail_view(tile, 42.).end, 46.);
        wave.scrub(tile, &Input::Press([100., 8.]), 10., 400., 42.);
        assert_eq!(
            wave.scrub(tile, &Input::Move([200., 8.]), 11., 400., 42.),
            None
        );
        assert_eq!(wave.detail_view(tile, 11.).head, 8.);
        assert_eq!(
            wave.scrub(tile, &Input::Release([200., 8.]), 12., 400., 42.),
            Some(8.)
        );
        wave.scrub(tile, &Input::Press([100., 8.]), 10., 400., 42.);
        assert_eq!(
            wave.scrub(tile, &Input::Release([100., 8.]), 12., 400., 42.),
            Some(8.)
        );
        wave.scrub(tile, &Input::Press([200., 8.]), 41., 400., 42.);
        assert_eq!(
            wave.scrub(tile, &Input::Release([0., 8.]), 41., 400., 42.),
            Some(42.)
        );
        wave.scrub(tile, &Input::Press([100., 8.]), 1., 400., 42.);
        assert_eq!(
            wave.scrub(tile, &Input::Release([400., 8.]), 2., 400., 42.),
            Some(0.)
        );
        let (start, end) = detail_cache(10., 8., 44_100, false);
        let (next_start, next_end) = detail_cache(18., 8., 44_100, true);
        assert_eq!(end - start, next_end - next_start);
        assert_eq!(
            (next_start - start) % ((end - start) / DETAIL_COLUMNS as u64),
            0
        );
    }

    #[test]
    fn zoom_uses_beats_and_preserves_the_scale_of_a_scrub_in_progress() {
        let tile = Surface::Tile;
        let mut wave = Wave {
            grid_bpm: Some(120.),
            ..Wave::default()
        };
        assert_eq!(wave.zoom_beats(), 16.);
        wave.zoom(-1);
        wave.zoom(-1);
        assert_eq!(wave.zoom_beats(), 4.);
        assert_eq!(wave.detail_view(tile, 10.).start, 9.);

        wave.scrub(tile, &Input::Press([100., 8.]), 10., 400., 42.);
        wave.zoom(-1);
        wave.grid_bpm = Some(60.);
        assert_eq!(
            wave.scrub(tile, &Input::Release([200., 8.]), 10., 400., 42.),
            Some(9.5)
        );
        assert_eq!(wave.detail_view(tile, 10.).start, 8.);
        wave.scrub(tile, &Input::Press([100., 8.]), 10., 400., 42.);
        assert!(!wave.can_reset_zoom(), "not while a scrub holds the scale");
        wave.scrub(tile, &Input::Cancel, 10., 400., 42.);
        wave.reset_zoom();
        assert_eq!(wave.zoom_beats(), 16.);
        assert!(!wave.can_reset_zoom());
        assert!(wave.can_zoom(1) && !wave.can_zoom(2), "32 beats at most");
        assert!(wave.can_zoom(-3) && !wave.can_zoom(-4), "2 beats at least");
    }

    #[test]
    fn downbeats_follow_the_authored_phase_on_both_sides_of_the_anchor() {
        let grid = Json::object()
            .with("anchor_seconds", 2.)
            .with("bpm", 120.)
            .with("meter", 3)
            .with("downbeat_phase", 1);
        let marks = beat_marks(&grid, 0., 4., 400.);
        let downbeats = marks
            .iter()
            .filter(|(_, down)| *down)
            .map(|(at, _)| *at)
            .collect::<Vec<_>>();
        assert_eq!(downbeats, [1., 2.5, 4.]);
        assert_eq!(marks.len(), 9);
        let narrow = beat_marks(&grid, 0., 4., 30.);
        assert!(narrow.iter().all(|(_, down)| *down));
        assert_eq!(narrow.len(), 3);
    }

    #[test]
    fn detail_seek_uses_the_drawn_source_window() {
        let view = Viewport::detail(20., 8.);
        assert_eq!(view.time_at(75., 300., 42.), Some(18.));
        assert_eq!(view.time_at(380., 300., 42.), Some(24.));
        assert_eq!(view.time_at(25., 300., 0.), None);
    }
}
