# Notefy

A real-time monophonic note detection and visualization audio plugin (VST3 / CLAP) built in Rust.

## What it does

Notefy listens to incoming monophonic audio (piano, guitar, voice, bass, etc. across A0–C7), detects the pitch in real time, and displays the played notes on a live HUD and scrolling note timeline inside your DAW. Audio passes through untouched.

## Building

```powershell
./scripts/build.ps1
```

Runs `cargo xtask bundle notefy-plugin --release` and copies the bundles to `builds/` in the project root.

Add `-Install` to also copy `Notefy.vst3` into `C:\Program Files\Common Files\VST3` so FL Studio picks it up. This writes to Program Files, so run it from an elevated (Administrator) PowerShell:

```powershell
./scripts/build.ps1 -Install
```

## Status

Currently in the specification and planning stage — see [`openspec/PLAN.md`](openspec/PLAN.md) for the architecture and implementation plan.
