//! Standalone `eframe 0.31` preview of `NotefyUi` with a scripted 16 s looping melody.
//!
//! Keyboard hooks:
//! - `Space`: toggle silence (closes active note, pauses new notes)
//! - `L`: toggle sustained long-note test
//! - `E`: toggle hostile edge-case snapshot (NaN/inf, end < start, out-of-range MIDI, 100k events)
//! - `C`: toggle the opt-in confidence meter (hidden by default)
//!
//! The top seek bar requests playback jumps via `UiActions::seek_to_sec`.

use std::time::Instant;

use eframe::egui;
use notefy_dsp::{
    midi_octave, midi_to_hz, midi_to_name, AccidentalStyle, NoteEvent, NoteInfo, PitchEstimate,
};
use notefy_ui::{NotefyUi, VisualizerSnapshot};

const LOOP_SEC: f64 = 16.0;
const SAMPLE_RATE: f32 = 48_000.0;
const MAX_HISTORY: usize = 512;

#[derive(Clone, Copy)]
struct ScriptNote {
    start: f64,
    end: f64,
    midi: u8,
    base_cents: f32,
    vibrato_cents: f32,
}

/// 16-second scripted melody: walking bass-to-mid line, vibrato note, legato run, rest, A0 & C7.
const SCRIPT: &[ScriptNote] = &[
    // E2..A4 walking line
    ScriptNote {
        start: 0.00,
        end: 0.48,
        midi: 40,
        base_cents: -2.0,
        vibrato_cents: 0.0,
    }, // E2
    ScriptNote {
        start: 0.52,
        end: 1.00,
        midi: 43,
        base_cents: 1.5,
        vibrato_cents: 0.0,
    }, // G2
    ScriptNote {
        start: 1.04,
        end: 1.52,
        midi: 45,
        base_cents: -4.0,
        vibrato_cents: 0.0,
    }, // A2
    ScriptNote {
        start: 1.56,
        end: 2.04,
        midi: 47,
        base_cents: 3.0,
        vibrato_cents: 0.0,
    }, // B2
    ScriptNote {
        start: 2.08,
        end: 2.56,
        midi: 50,
        base_cents: -1.0,
        vibrato_cents: 0.0,
    }, // D3
    ScriptNote {
        start: 2.60,
        end: 3.08,
        midi: 52,
        base_cents: 6.0,
        vibrato_cents: 0.0,
    }, // E3
    ScriptNote {
        start: 3.12,
        end: 3.60,
        midi: 55,
        base_cents: -8.0,
        vibrato_cents: 0.0,
    }, // G3
    ScriptNote {
        start: 3.64,
        end: 4.12,
        midi: 57,
        base_cents: 2.0,
        vibrato_cents: 0.0,
    }, // A3
    ScriptNote {
        start: 4.16,
        end: 4.64,
        midi: 60,
        base_cents: 0.0,
        vibrato_cents: 0.0,
    }, // C4
    ScriptNote {
        start: 4.68,
        end: 5.16,
        midi: 64,
        base_cents: -3.5,
        vibrato_cents: 0.0,
    }, // E4
    ScriptNote {
        start: 5.20,
        end: 5.60,
        midi: 69,
        base_cents: 1.0,
        vibrato_cents: 0.0,
    }, // A4
    // Vibrato note on A4 (oscillating cents)
    ScriptNote {
        start: 5.65,
        end: 7.75,
        midi: 69,
        base_cents: 0.0,
        vibrato_cents: 18.0,
    }, // A4 vib
    // Legato run (no gaps between notes)
    ScriptNote {
        start: 7.80,
        end: 8.00,
        midi: 71,
        base_cents: 2.0,
        vibrato_cents: 0.0,
    }, // B4
    ScriptNote {
        start: 8.00,
        end: 8.20,
        midi: 73,
        base_cents: -3.0,
        vibrato_cents: 0.0,
    }, // C#5
    ScriptNote {
        start: 8.20,
        end: 8.40,
        midi: 74,
        base_cents: 1.0,
        vibrato_cents: 0.0,
    }, // D5
    ScriptNote {
        start: 8.40,
        end: 8.60,
        midi: 76,
        base_cents: 4.0,
        vibrato_cents: 0.0,
    }, // E5
    ScriptNote {
        start: 8.60,
        end: 8.80,
        midi: 78,
        base_cents: -2.0,
        vibrato_cents: 0.0,
    }, // F#5
    ScriptNote {
        start: 8.80,
        end: 9.00,
        midi: 80,
        base_cents: 0.5,
        vibrato_cents: 0.0,
    }, // G#5
    ScriptNote {
        start: 9.00,
        end: 9.20,
        midi: 81,
        base_cents: -1.5,
        vibrato_cents: 0.0,
    }, // A5
    ScriptNote {
        start: 9.20,
        end: 9.45,
        midi: 83,
        base_cents: 2.5,
        vibrato_cents: 0.0,
    }, // B5
    ScriptNote {
        start: 9.45,
        end: 9.80,
        midi: 85,
        base_cents: -4.0,
        vibrato_cents: 0.0,
    }, // C#6
    // Rest: 9.80..11.40
    // Extremes: A0 (27.5 Hz) and C7 (2093 Hz)
    ScriptNote {
        start: 11.40,
        end: 13.30,
        midi: 21,
        base_cents: -2.0,
        vibrato_cents: 0.0,
    }, // A0
    ScriptNote {
        start: 13.40,
        end: 15.30,
        midi: 96,
        base_cents: 3.5,
        vibrato_cents: 0.0,
    }, // C7
       // Rest: 15.30..16.00
];

struct PreviewApp {
    ui: NotefyUi,
    started_at: Instant,
    /// Added to wall-clock elapsed time so the seek bar can jump playback.
    time_offset: f64,
    events: Vec<NoteEvent>,
    next_id: u64,
    active_step_key: Option<(u64, usize)>,
    accidental_style: AccidentalStyle,
    silence_mode: bool,
    long_note_mode: bool,
    edge_case_mode: bool,
    hostile_events: Vec<NoteEvent>,
    fps_last_update: Instant,
    fps_frames: u32,
}

impl PreviewApp {
    fn new() -> Self {
        let now = Instant::now();
        let mut hostile_events = Vec::with_capacity(100_000);
        for i in 0..100_000u64 {
            let start = if i == 50_000 {
                f64::NAN
            } else {
                i as f64 * 0.1
            };
            let end = if i == 99_998 {
                start - 5.0
            } else {
                start + 0.08
            };
            hostile_events.push(NoteEvent {
                id: i + 1,
                midi: if i == 99_999 {
                    200
                } else {
                    (21 + (i % 88)) as u8
                },
                start_sec: start,
                end_sec: end,
                avg_cents: if i % 7 == 0 { f32::NAN } else { 4.0 },
                confidence: 0.85,
                is_active: i == 99_999,
            });
        }
        Self {
            ui: NotefyUi::new(),
            started_at: now,
            time_offset: 0.0,
            events: Vec::with_capacity(MAX_HISTORY),
            next_id: 1,
            active_step_key: None,
            accidental_style: AccidentalStyle::Sharps,
            silence_mode: false,
            long_note_mode: false,
            edge_case_mode: false,
            hostile_events,
            fps_last_update: now,
            fps_frames: 0,
        }
    }

    fn close_active(&mut self, now_sec: f64) {
        if let Some(last) = self.events.last_mut() {
            if last.is_active {
                last.is_active = false;
                last.end_sec = now_sec;
            }
        }
        self.active_step_key = None;
    }

    fn push_active(&mut self, midi: u8, start_sec: f64, cents: f32, conf: f32) {
        let id = self.next_id;
        self.next_id += 1;
        self.events.push(NoteEvent {
            id,
            midi,
            start_sec,
            end_sec: start_sec,
            avg_cents: cents,
            confidence: conf,
            is_active: true,
        });
        // Keep history bounded like NoteHistory (512 events), never evicting active.
        // P4B: in long-note mode keep full history so the growing timeline can scroll back & zoom-to-fit.
        if !self.long_note_mode {
            while self.events.len() > MAX_HISTORY {
                if self.events.first().is_some_and(|e| !e.is_active) {
                    self.events.remove(0);
                } else {
                    break;
                }
            }
        }
    }

    fn step_script(&mut self, now_sec: f64) -> (Option<NoteInfo>, Option<PitchEstimate>) {
        if self.silence_mode {
            self.close_active(now_sec);
            return (None, None);
        }

        if self.long_note_mode {
            let long_key = (u64::MAX, usize::MAX);
            let midi = 57u8; // A3
            let cents = (now_sec as f32 * 2.0).sin() * 6.0;
            if self.active_step_key != Some(long_key) {
                self.close_active(now_sec);
                self.push_active(midi, now_sec, cents, 0.96);
                self.active_step_key = Some(long_key);
            } else if let Some(last) = self.events.last_mut() {
                last.end_sec = now_sec;
                last.avg_cents = cents;
            }
            return self.make_live_readout(midi, cents, 0.96, -16.0, now_sec);
        }

        let cycle = (now_sec / LOOP_SEC).floor() as u64;
        let phase = now_sec % LOOP_SEC;
        let found = SCRIPT
            .iter()
            .enumerate()
            .find(|(_, n)| phase >= n.start && phase < n.end);

        match found {
            Some((idx, note)) => {
                let key = (cycle, idx);
                let vibrato = if note.vibrato_cents > 0.0 {
                    ((phase - note.start) as f32 * std::f32::consts::TAU * 5.5).sin()
                        * note.vibrato_cents
                } else {
                    0.0
                };
                let cents = (note.base_cents + vibrato).clamp(-50.0, 50.0);
                let conf = 0.92;

                if self.active_step_key != Some(key) {
                    self.close_active(now_sec);
                    let exact_start = cycle as f64 * LOOP_SEC + note.start;
                    self.push_active(note.midi, exact_start.min(now_sec), cents, conf);
                    self.active_step_key = Some(key);
                } else if let Some(last) = self.events.last_mut() {
                    last.end_sec = now_sec;
                    last.avg_cents = cents;
                }

                self.make_live_readout(note.midi, cents, conf, -18.0, now_sec)
            }
            None => {
                self.close_active(now_sec);
                (None, None)
            }
        }
    }

    fn make_live_readout(
        &self,
        midi: u8,
        cents: f32,
        confidence: f32,
        rms_db: f32,
        now_sec: f64,
    ) -> (Option<NoteInfo>, Option<PitchEstimate>) {
        let freq = midi_to_hz(midi as f32 + cents / 100.0, 440.0);
        let note = NoteInfo {
            midi,
            name: midi_to_name(midi, self.accidental_style),
            octave: midi_octave(midi),
            cents,
        };
        let pitch = PitchEstimate {
            frequency_hz: freq,
            confidence,
            rms_db,
            is_voiced: true,
            timestamp_samples: (now_sec * SAMPLE_RATE as f64) as u64,
        };
        (Some(note), Some(pitch))
    }

    fn update_fps_title(&mut self, ctx: &egui::Context) {
        self.fps_frames += 1;
        let elapsed = self.fps_last_update.elapsed().as_secs_f32();
        if elapsed >= 0.25 {
            let fps = (self.fps_frames as f32 / elapsed).round() as u32;
            let mode = if self.edge_case_mode {
                " [EDGE-CASE]"
            } else if self.silence_mode {
                " [SILENCE]"
            } else if self.long_note_mode {
                " [LONG NOTE]"
            } else {
                ""
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
                "Notefy Preview — {fps} FPS{mode} | Space: Silence  L: Long  E: Edge  C: Conf"
            )));
            self.fps_frames = 0;
            self.fps_last_update = Instant::now();
        }
    }
}

impl eframe::App for PreviewApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Keyboard hooks
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Space) {
                self.silence_mode = !self.silence_mode;
                if self.silence_mode {
                    self.long_note_mode = false;
                }
            }
            if i.key_pressed(egui::Key::L) {
                self.long_note_mode = !self.long_note_mode;
                if self.long_note_mode {
                    self.silence_mode = false;
                }
            }
            if i.key_pressed(egui::Key::E) {
                self.edge_case_mode = !self.edge_case_mode;
            }
            if i.key_pressed(egui::Key::C) {
                let show = !self.ui.show_confidence_meter();
                self.ui.set_show_confidence_meter(show);
            }
        });

        let now_sec = (self.started_at.elapsed().as_secs_f64() + self.time_offset).max(0.0);
        let (active_note, current_pitch) = self.step_script(now_sec);

        let mut actions = notefy_ui::UiActions::default();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let snapshot = if self.edge_case_mode {
                    VisualizerSnapshot {
                        current_pitch: Some(PitchEstimate {
                            frequency_hz: f32::NAN,
                            confidence: f32::INFINITY,
                            rms_db: f32::NEG_INFINITY,
                            is_voiced: true,
                            timestamp_samples: u64::MAX,
                        }),
                        active_note: Some(NoteInfo {
                            midi: 200,
                            name: "?",
                            octave: 9,
                            cents: f32::NAN,
                        }),
                        events: &self.hostile_events,
                        now_sec: 10_000.0,
                        sample_rate: 0.0,
                        accidental_style: self.accidental_style,
                        window_sec: -1.0,
                    }
                } else {
                    VisualizerSnapshot {
                        current_pitch,
                        active_note,
                        events: &self.events,
                        now_sec,
                        sample_rate: SAMPLE_RATE,
                        accidental_style: self.accidental_style,
                        window_sec: 10.0,
                    }
                };
                actions = self.ui.show(ui, &snapshot);
            });

        if actions.clear_history {
            self.events.retain(|e| e.is_active);
        }
        if actions.toggle_accidental_style {
            self.accidental_style = match self.accidental_style {
                AccidentalStyle::Sharps => AccidentalStyle::Flats,
                AccidentalStyle::Flats => AccidentalStyle::Sharps,
            };
        }
        if let Some(t) = actions.seek_to_sec {
            self.time_offset = t - self.started_at.elapsed().as_secs_f64();
        }

        self.update_fps_title(ctx);
        ctx.request_repaint();
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 520.0])
            .with_min_inner_size([480.0, 300.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Notefy Preview",
        options,
        Box::new(|cc| {
            notefy_ui::apply_theme(&cc.egui_ctx);
            Ok(Box::new(PreviewApp::new()))
        }),
    )
}
