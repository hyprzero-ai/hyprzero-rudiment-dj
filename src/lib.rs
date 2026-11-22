//! Independent Rudiment qualification package. No app-private dependencies.
//!
//! `audio` is a temporary, deterministic offline processing probe. `contract`
//! describes only the bounded control request that runs that probe. PCM never
//! travels over the control protocol; no device, GUI or project is mutated.
pub mod audio;
pub mod contract;
mod native;
pub mod package;
pub mod probe;
