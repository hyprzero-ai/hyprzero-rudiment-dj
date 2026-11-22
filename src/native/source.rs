//! Narrow host-reader FFI. Streaming and resident sources use the SAME Deck.
use super::{Source, abi};
use crate::audio::{Error, FrameSource, SourceFrame};

pub(super) enum NativeSource {
    Resident(Source<'static>),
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
            Self::Stream(_) => None,
        }
    }
    fn read(&self, frame: usize) -> Result<SourceFrame, Error> {
        match self {
            Self::Resident(source) => source.read(frame),
            Self::Stream(raw) => {
                let mut out = [0.; 2];
                // SAFETY: trusted negotiated callback/reader lives through
                // destroy. Output is a bounded borrowed stack frame, never held.
                let status = unsafe {
                    raw.read_frame.unwrap()(raw.reader, frame as u64, out.as_mut_ptr(), 2)
                };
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
