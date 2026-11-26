//! Standalone runner.
//!
//! Linux audio backends (p3b: copy these flags to the README):
//!   cargo run -p notefy-plugin -- --backend alsa
//!   cargo run -p notefy-plugin -- --backend jack
//!   cargo run -p notefy-plugin -- --backend dummy   # opens the window without audio
//! `--backend auto` (the default) tries every backend and falls back to `dummy`.
//! Run `cargo run -p notefy-plugin -- --help` for device/period/sample-rate flags.

fn main() {
    nih_plug::nih_export_standalone::<notefy_plugin::NotefyPlugin>();
}
