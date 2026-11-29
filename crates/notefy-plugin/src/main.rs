//! Standalone runner.
//!
//! Linux audio backends:
//!   cargo run -p notefy-plugin -- --backend alsa
//!   cargo run -p notefy-plugin -- --backend jack
//!   cargo run -p notefy-plugin -- --backend dummy   # opens the window without audio
//! `--backend auto` (the default) tries every backend and falls back to `dummy`.
//! Run `cargo run -p notefy-plugin -- --help` for device/period/sample-rate flags.

#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

fn main() {
    #[cfg(target_os = "windows")]
    {
        let args = with_wasapi_safe_period_size(std::env::args().collect());
        nih_plug::prelude::nih_export_standalone_with_args::<notefy_plugin::NotefyPlugin, _>(args);
    }

    #[cfg(not(target_os = "windows"))]
    nih_plug::nih_export_standalone::<notefy_plugin::NotefyPlugin>();
}

#[cfg(target_os = "windows")]
fn with_wasapi_safe_period_size(mut args: Vec<String>) -> Vec<String> {
    let options_end = args
        .iter()
        .position(|arg| arg == "--")
        .unwrap_or(args.len());
    let has_period_size = args.get(1..options_end).is_some_and(|args| {
        args.iter().any(|arg| {
            arg == "-p"
                || arg.starts_with("-p")
                || arg == "--period-size"
                || arg.starts_with("--period-size=")
        })
    });
    if !has_period_size {
        args.splice(
            options_end..options_end,
            ["--period-size".to_owned(), "4096".to_owned()],
        );
    }
    args
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::with_wasapi_safe_period_size;

    #[test]
    fn defaults_wasapi_period_to_4096_and_preserves_explicit_values() {
        let args = with_wasapi_safe_period_size(vec![
            "notefy".to_owned(),
            "--backend".to_owned(),
            "wasapi".to_owned(),
        ]);
        assert_eq!(
            &args[args.len() - 2..],
            ["--period-size", "4096"].map(str::to_owned)
        );

        for period_args in [
            vec!["-p", "512"],
            vec!["-p512"],
            vec!["--period-size", "512"],
            vec!["--period-size=512"],
        ] {
            let mut args = vec!["notefy".to_owned()];
            args.extend(period_args.into_iter().map(str::to_owned));
            let original = args.clone();
            assert_eq!(with_wasapi_safe_period_size(args), original);
        }

        let args = with_wasapi_safe_period_size(vec![
            "notefy".to_owned(),
            "--".to_owned(),
            "--period-size".to_owned(),
            "512".to_owned(),
        ]);
        assert_eq!(&args[1..3], ["--period-size", "4096"].map(str::to_owned));
    }
}
