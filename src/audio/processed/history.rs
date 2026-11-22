//! Source positions for audio already inside the shared DSP. A loop edit changes
//! future reads, not the trajectory of that prepared audio. Storage is allocated
//! at creation and bounded by the processor's lookahead/drain and max speed (2x).
use super::Error;

pub(super) struct History {
    positions: Vec<usize>,
    written: u64,
    consumed: u64,
}
impl History {
    pub fn new(capacity: usize) -> Self {
        Self {
            positions: vec![0; capacity],
            written: 0,
            consumed: 0,
        }
    }
    pub fn reset(&mut self, position: usize) {
        self.written = 0;
        self.consumed = 0;
        self.positions[0] = position;
    }
    pub fn reserve(&self, frames: usize) -> Result<(), Error> {
        let end = self
            .written
            .checked_add(frames as u64)
            .ok_or(Error::ClockExhausted)?;
        if end - self.consumed >= self.positions.len() as u64 {
            return Err(Error::Processing);
        }
        Ok(())
    }
    // Speculative writes only occupy unconsumed free space. A missing source
    // page commits neither history nor DSP; the next attempt overwrites them.
    pub fn record(&mut self, offset: usize, position: usize) {
        let index = ((self.written + offset as u64) % self.positions.len() as u64) as usize;
        self.positions[index] = position;
    }
    pub fn commit(&mut self, frames: usize, position: usize) {
        self.record(frames, position);
        self.written += frames as u64;
    }
    pub fn advance(&mut self, frames: usize) -> Result<usize, Error> {
        let next = self
            .consumed
            .checked_add(frames as u64)
            .ok_or(Error::ClockExhausted)?;
        if next > self.written {
            return Err(Error::Processing);
        }
        self.consumed = next;
        Ok(self.positions[(next % self.positions.len() as u64) as usize])
    }
}
