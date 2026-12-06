//! Narrow host-reader FFI. Streaming and resident sources use the SAME Deck.
use super::{Source, abi};
use crate::audio::{Error, FrameSource, SourceFrame};

pub(super) enum NativeSource {
    Resident(Source<'static>),
    Mono(&'static [f32]),
    Stream(abi::Source),
}
impl NativeSource {
    pub(super) unsafe fn prepare(raw: abi::Source) -> Result<Self, Error> {
        if raw.read_frame.is_some() {
            if !raw.samples.is_null()
                || raw.reader.is_null()
                || raw.frames != abi::UNKNOWN_SOURCE_FRAMES
            {
                return Err(Error::InvalidSource);
            }
            return Ok(Self::Stream(raw));
        }
        if raw.samples.is_null()
            || !raw.reader.is_null()
            || raw.frames == 0
            || raw.frames > (abi::MAX_SOURCE_SAMPLES / 2) as u64
        {
            return Err(Error::InvalidSource);
        }
        if raw.channels == 1 {
            // SAFETY: the host retains one initialized sample per frame through destroy.
            let samples = unsafe { std::slice::from_raw_parts(raw.samples, raw.frames as usize) };
            if samples.iter().any(|n| !n.is_finite()) {
                return Err(Error::InvalidSource);
            }
            return Ok(Self::Mono(samples));
        }
        // SAFETY: host retains initialized interleaved stereo through destroy;
        // two f32 have the layout of [f32; 2], and checked count fits usize.
        let frames = unsafe {
            std::slice::from_raw_parts(raw.samples.cast::<[f32; 2]>(), raw.frames as usize)
        };
        Ok(Self::Resident(Source::prepare(frames, raw.sample_rate)?))
    }
}
impl FrameSource for NativeSource {
    fn frames(&self) -> Option<usize> {
        match self {
            Self::Resident(source) => source.frames(),
            Self::Mono(samples) => Some(samples.len()),
            Self::Stream(_) => None,
        }
    }
    fn read(&self, frame: usize) -> Result<SourceFrame, Error> {
        match self {
            Self::Resident(source) => source.read(frame),
            Self::Mono(samples) => Ok(samples
                .get(frame)
                .map_or(SourceFrame::End, |sample| SourceFrame::Ready([*sample; 2]))),
            Self::Stream(raw) => {
                let mut out = [0.; 2];
                // SAFETY: trusted negotiated callback/reader lives through
                // destroy. Output is a bounded borrowed stack frame, never held.
                let status = unsafe {
                    raw.read_frame.unwrap()(
                        raw.reader,
                        frame as u64,
                        out.as_mut_ptr(),
                        raw.channels,
                    )
                };
                if raw.channels == 1 {
                    out[1] = out[0];
                }
                match status {
                    abi::OK if out.iter().all(|s| s.is_finite()) => Ok(SourceFrame::Ready(out)),
                    abi::PENDING => Ok(SourceFrame::Pending),
                    abi::END => Ok(SourceFrame::End),
                    _ => Err(Error::SourceUnavailable),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mono_resident_track_plays_the_same_sample_on_both_outputs() {
        let samples = [-0.25f32, 1.375];
        let raw = abi::Source {
            samples: samples.as_ptr(),
            frames: samples.len() as u64,
            channels: 1,
            sample_rate: 48000,
            reader: std::ptr::null(),
            read_frame: None,
        };
        // SAFETY: samples outlive every read below.
        let source = unsafe { NativeSource::prepare(raw) }.unwrap();
        assert!(matches!(
            source.read(0),
            Ok(SourceFrame::Ready([-0.25, -0.25]))
        ));
        assert!(matches!(
            source.read(1),
            Ok(SourceFrame::Ready([1.375, 1.375]))
        ));
        assert!(matches!(source.read(2), Ok(SourceFrame::End)));
    }

    /// A 6-minute track at 44.1 kHz fits the host's memory budget, so the
    /// host hands it over in memory; the deck takes it.
    #[test]
    fn a_long_resident_stereo_track_is_accepted() {
        let frames = 16_500_456; // 374.16 s at 44.1 kHz
        let samples = vec![0.25f32; frames * 2];
        let raw = abi::Source {
            samples: samples.as_ptr(),
            frames: frames as u64,
            channels: 2,
            sample_rate: 44_100,
            reader: std::ptr::null(),
            read_frame: None,
        };
        // SAFETY: samples outlive every read below.
        let source = unsafe { NativeSource::prepare(raw) }.unwrap();
        assert_eq!(source.frames(), Some(frames));
        assert!(matches!(
            source.read(frames - 1),
            Ok(SourceFrame::Ready([0.25, 0.25]))
        ));
    }
}
