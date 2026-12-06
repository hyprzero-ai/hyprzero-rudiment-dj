#![doc = include_str!("../README.md")]
pub mod abi;
pub mod devices;
pub mod effects;
pub mod ffi;
pub mod generator;
pub mod json;
pub mod meter;
pub mod program;
pub mod random;
pub mod stretch;
pub mod ui;

/// What most Rudiments import.
pub mod prelude {
    pub use crate::devices::{ArtNet, Osc, OscArg, OscIn, Pickup, Sacn};
    pub use crate::json::Json;
    pub use crate::program::{
        App, Command, Error, Event, Frame, Hold, Hypr, Phase, Picture, Project, Render, Result,
        Rudiment, View, Wired, node_selection,
    };
    pub use crate::random::Random;
    pub use crate::rudiment;
    pub use crate::ui::{
        ButtonStyle, Canvas, Color, ImageFit, ImageSource, Input, PanelStyle, Surface, TextStyle, Ui,
        rgb, rgba,
    };
}

fn check(status: abi::Status) -> Result<(), abi::Status> {
    match status {
        abi::OK => Ok(()),
        error => Err(error),
    }
}
