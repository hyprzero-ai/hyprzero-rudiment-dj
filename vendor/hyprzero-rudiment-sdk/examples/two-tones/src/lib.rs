//! Two Tones: a menu command that makes a project out of nothing.
//!
//! "Create two tracks" writes two one-second tones as WAV files into the
//! Rudiment's own folder and asks HyprZero for a new project with them: a
//! low tone on one track from the start, a high one on another half a second
//! later. It needs no project open; the new project opens in its own window.
use hyprzero_rudiment_sdk::prelude::*;
use std::time::Duration;

const RATE: u32 = 44_100;

/// One second of a sine tone as a 16-bit mono WAV, with a short fade at both
/// ends so it does not click.
fn tone(hz: f64) -> Vec<u8> {
    let frames = RATE as usize;
    let fade = RATE as f64 * 0.01;
    let mut wav = Vec::with_capacity(44 + frames * 2);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + frames as u32 * 2).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1_u16.to_le_bytes()); // mono
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes()); // bytes a second
    wav.extend_from_slice(&2_u16.to_le_bytes()); // bytes a frame
    wav.extend_from_slice(&16_u16.to_le_bytes()); // bits
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(frames as u32 * 2).to_le_bytes());
    for frame in 0..frames {
        let at = frame as f64;
        let edge = (at / fade).min((frames as f64 - at) / fade).min(1.);
        let sample = (at * hz * std::f64::consts::TAU / f64::from(RATE)).sin() * 0.5 * edge;
        wav.extend_from_slice(&((sample * f64::from(i16::MAX)) as i16).to_le_bytes());
    }
    wav
}

#[derive(Default)]
struct TwoTones;

impl Rudiment for TwoTones {
    fn new(_hypr: &Hypr) -> Self {
        Self
    }

    fn command(&mut self, command: &Command, hypr: &Hypr) -> Result<Json> {
        if command.id != "generate" {
            return Err(Error::failed(format!("Unknown command {}", command.id)));
        }
        // The Rudiment's own folder is the place for files it makes.
        let folder = hypr.data_dir()?;
        let (low, high) = (folder.join("Low.wav"), folder.join("High.wav"));
        for (file, hz) in [(&low, 220.), (&high, 440.)] {
            std::fs::write(file, tone(hz))
                .map_err(|error| Error::failed(format!("{}: {error}", file.display())))?;
        }
        let project = hypr.app().new_project(
            "Two Tones",
            &[
                (low.as_path(), Duration::ZERO),
                (high.as_path(), Duration::from_millis(500)),
            ],
        )?;
        let name = project
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("Two Tones");
        Ok(Json::from(format!("Created {name}").as_str()))
    }
}

rudiment!(TwoTones);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_is_one_second_of_sound_that_starts_and_ends_silent() {
        let wav = tone(220.);
        assert_eq!(wav.len(), 44 + RATE as usize * 2);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        let sample = |frame: usize| i16::from_le_bytes([wav[44 + frame * 2], wav[45 + frame * 2]]);
        assert_eq!(sample(0), 0);
        assert!(sample(RATE as usize - 1).abs() < 200);
        // Loud in the middle: half of full scale at the peaks.
        let peak = (0..RATE as usize)
            .map(|frame| sample(frame).abs())
            .max()
            .unwrap();
        assert!((16_000..=16_500).contains(&peak), "{peak}");
        // 220 Hz crosses zero upwards 220 times in a second.
        let ups = (1..RATE as usize)
            .filter(|frame| sample(frame - 1) < 0 && sample(*frame) >= 0)
            .count();
        assert!((219..=221).contains(&ups), "{ups}");
    }
}
