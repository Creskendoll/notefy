//! Pure-Rust note detection DSP for Notefy.
//!
//! This crate deliberately has no dependency on `nih_plug`, `egui` or `baseview`
//! (see `openspec/CONTRACTS.md` §1).

pub mod types;

pub mod history;
pub mod midi;
pub mod note;
pub mod pitch;
pub mod tracker;

// Declared in p0 for p1a; keeps Cargo's unused-dependency lint quiet until it is used.
extern crate realfft as _;

pub use types::*;
