# Notefy

A real-time monophonic note detection and visualization audio plugin (VST3 / CLAP) built in Rust.

## What it does

Notefy listens to incoming monophonic audio (piano, guitar, voice, bass, etc. across A0–C7), detects the pitch in real time, and displays the played notes on a live HUD and scrolling note timeline inside your DAW. Audio passes through untouched.

## Status

Currently in the specification and planning stage — see [`openspec/PLAN.md`](openspec/PLAN.md) for the architecture and implementation plan.
