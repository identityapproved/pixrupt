// SPDX-License-Identifier: GPL-3.0-or-later

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        // Force the wgpu backend; the glitch canvas is drawn via egui_wgpu later.
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "pixrupt",
        options,
        Box::new(|_cc| Ok(Box::<Pixrupt>::default())),
    )
}

#[derive(Default)]
struct Pixrupt;

impl eframe::App for Pixrupt {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("pixrupt");
            ui.label("empty window — step 1");
        });
    }
}
