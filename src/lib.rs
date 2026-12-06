//! HyprZero DJ's native program and its two audio processors.
// The fixture in native/ builds these same DSP modules with host services for unit tests.
#[cfg(not(test))]
pub mod audio;
#[cfg(not(test))]
mod native;
mod parameters;
mod program;
