//! Pure-Rust note detection DSP for Notefy.
//!
//! This crate deliberately has no dependency on `nih_plug`, `egui` or `baseview`.

pub mod types;

pub mod history;
pub mod midi;
pub mod multi_f0;
pub mod note;
pub mod pitch;
pub mod tab;
pub mod tracker;

pub use types::*;
