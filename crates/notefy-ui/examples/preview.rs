//! Minimal `eframe` preview of `NotefyUi` (p1c replaces the body).

use eframe::egui;
use notefy_ui::{NotefyUi, VisualizerSnapshot};

struct PreviewApp {
    ui: NotefyUi,
}

impl eframe::App for PreviewApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            let snapshot = VisualizerSnapshot {
                current_pitch: None,
                active_note: None,
                events: &[],
                now_sec: 0.0,
                sample_rate: 48_000.0,
                accidental_style: notefy_dsp::AccidentalStyle::Sharps,
                window_sec: 10.0,
            };
            self.ui.show(ui, &snapshot);
        });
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
            Ok(Box::new(PreviewApp {
                ui: NotefyUi::new(),
            }))
        }),
    )
}
