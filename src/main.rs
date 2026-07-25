// SPDX-License-Identifier: GPL-3.0-or-later

//! pixrupt entry point and egui application shell.
//!
//! Module layout:
//!   - `effects`  — effect parameter structs + GPU uniform layouts.
//!   - `renderer` — the wgpu pipeline and the `egui_wgpu` paint callback.
//!   - this file  — eframe bootstrap, `Pixrupt` app state, and the egui UI
//!     (left control panel + central glitch canvas + file picker).
//!
//! eframe owns the window and the winit event loop; we never write our own.
//! `Pixrupt` implements `eframe::App::update`, which eframe calls once per
//! frame. Custom GPU drawing is injected into that egui frame via a paint
//! callback (see the `CentralPanel` below and `renderer.rs`).

mod effects;
#[cfg(test)]
mod golden;
mod picker;
mod renderer;

use effects::{Effect, EffectKind, Rng};
use eframe::egui;
use eframe::egui_wgpu;
use picker::{FilePicker, SaveDialog};
use renderer::{EffectCallback, RenderResources, TextureUpload};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        // Force the wgpu backend. eframe can also run on glow (OpenGL), but the
        // glitch canvas is painted through `egui_wgpu`, which needs the wgpu
        // render state to exist — so we pin the backend instead of letting
        // eframe choose. (On this dev machine wgpu runs on lavapipe software
        // Vulkan; see CLAUDE.md / the gpu-backend-bay-trail memory.)
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    // Hand control to eframe. The closure builds our app once the window, GPU
    // device, and wgpu render state are ready (all reachable via `cc`).
    // Returning `Ok(Box<dyn App>)` transfers ownership of the state to eframe,
    // which then drives `update` every frame until the window closes.
    eframe::run_native(
        "pixrupt",
        options,
        Box::new(|cc| Ok(Box::new(Pixrupt::new(cc)))),
    )
}

/// Whole-application state. eframe holds one of these and calls `update` on it
/// once per frame. The heavy GPU resources do *not* live here — they sit in
/// egui's callback type-map (see `new`); this struct only carries the small,
/// per-frame-mutable UI/CPU state.
struct Pixrupt {
    /// The active effect and its parameters, live-edited by the side-panel
    /// dropdown + sliders. Copied into the paint callback each frame and
    /// written to the GPU uniform buffer.
    effect: Effect,
    /// Global value multiplier (1..100). Scales the active effect's
    /// slider-backed params just before they reach the GPU (see
    /// `Effect::scaled`), so an effect can be pushed past its slider range
    /// without moving every slider. Toggles (axis/cycle/mode) are unaffected.
    multiplier: f32,
    /// PRNG backing the randomizer (the "rndm" button + click-on-canvas).
    /// Seeded once at startup; advanced on each randomize so repeated clicks
    /// give a fresh parameter set.
    rng: Rng,
    /// Loaded image dimensions in pixels. Drives the canvas aspect ratio so the
    /// preview is letterboxed, not stretched.
    image_size: [u32; 2],
    /// A decoded image awaiting GPU upload. Set by `load_image`, then `take`n by
    /// the paint callback next frame (upload must happen on the render thread
    /// inside `prepare`, not here). `None` once consumed.
    pending_upload: Option<TextureUpload>,
    /// Last image-load error, shown as a red label in the panel. Cleared on the
    /// next successful load.
    error: Option<String>,
    /// Extension of the currently-loaded image (lowercased, no dot). Used as the
    /// default output format so a save preserves the source extension. `"png"`
    /// for the startup placeholder.
    source_ext: String,
    /// Directory of the currently-loaded image. Used as the save dialog's
    /// default location so output lands next to the source. `None` until a real
    /// image is loaded.
    source_dir: Option<std::path::PathBuf>,
    /// In-app file browser (see `picker` module). Owns its own open/dir state.
    picker: FilePicker,
    /// In-app "Save image" dialog. Owns its own open/dir/filename state.
    save_dialog: SaveDialog,
}

/// Compact UTC timestamp `YYYYMMDD-HHMMSS` for default output file names.
/// Pure std (no chrono): civil date derived from the Unix epoch via Howard
/// Hinnant's algorithm.
fn timestamp() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // days since 1970-01-01 -> civil (year, month, day), UTC.
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}")
}

impl Pixrupt {
    /// Build the app. Called by eframe once the GPU is ready. This is where the
    /// one-time wgpu pipeline gets constructed and parked in egui's type-map.
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // We pinned `Renderer::Wgpu` in main, so this is always present.
        let wgpu = cc
            .wgpu_render_state
            .as_ref()
            .expect("pixrupt requires the wgpu backend");

        // Build the pipeline/bind-group/uniform buffer once, then move it into
        // egui's `callback_resources` (a type-keyed map). The paint callback
        // later fetches it by type via `resources.get()/get_mut()`. Keeping it
        // here — instead of in `Pixrupt` — is what lets the `&self` paint
        // callback reach mutable GPU state without threading it through the UI.
        let resources = RenderResources::new(&wgpu.device, wgpu.target_format);
        wgpu.renderer.write().callback_resources.insert(resources);

        // Show a generated placeholder until the user loads a real image, so
        // the chromatic split is visible immediately on launch. Queued as a
        // pending upload — the first frame's callback uploads it like any load.
        let (w, h) = (512u32, 512u32);
        // Seed the randomizer from the wall clock — good enough entropy for
        // glitch parameters, no `rand` dependency.
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self {
            effect: Effect::default(),
            multiplier: 1.0,
            rng: Rng::new(seed),
            image_size: [w, h],
            pending_upload: Some(TextureUpload {
                rgba: renderer::default_image(w, h),
                width: w,
                height: h,
            }),
            error: None,
            source_ext: "png".to_string(),
            source_dir: None,
            picker: FilePicker::new(),
            save_dialog: SaveDialog::new(),
        }
    }

    /// Draw the left control panel: load/save, the effect picker, the active
    /// effect's parameter sliders, the global multiplier, and reset/randomize.
    /// Split out of `update` so egui_kittest can exercise it without the wgpu
    /// canvas (which needs a live render state).
    fn controls_ui(&mut self, ui: &mut egui::Ui) {
        // Surface the last load/save failure, if any. The load/save/options
        // buttons themselves live in `actions_ui`, pinned to the panel bottom.
        if let Some(err) = &self.error {
            ui.colored_label(egui::Color32::RED, err);
            ui.separator();
        }
        // Effect picker: one collapsible list per category, collapsed by
        // default, each effect a checkbox. Checkboxes (not radio/selectable)
        // anticipate future multi-select — for now only one effect is active at
        // a time, so ticking a box swaps to that effect and unticks the rest.
        // Ticking randomizes the effect's parameters (a fresh look each time);
        // unticking the active box returns to the default no-effect state.
        // `None` is that default state, not a pickable effect — it isn't listed
        // here; unticking is the way back to it.
        ui.label("Effect");
        let active = self.effect.kind();
        for (group, kinds) in EffectKind::CATEGORIES {
            ui.add_space(2.0);
            egui::CollapsingHeader::new(*group)
                .default_open(false)
                .show(ui, |ui| {
                    for &k in *kinds {
                        let mut on = k == active;
                        if ui.checkbox(&mut on, k.label()).changed() {
                            if on {
                                let mut e = k.default_effect();
                                e.randomize(&mut self.rng);
                                self.effect = e;
                            } else {
                                self.effect = EffectKind::None.default_effect();
                            }
                        }
                    }
                });
        }
    }

    /// Draw the right panel: everything that belongs to the *chosen* effect —
    /// its plain name, its interaction hints, its parameter sliders, and the
    /// global multiplier that scales them. `update` only shows this panel while
    /// an effect is active, so it never renders for `EffectKind::None`.
    fn params_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.effect.kind().label());
        ui.label(self.effect.kind().subtitle());
        ui.separator();
        if self.effect.draggable() {
            ui.label("Drag on the image to move it.");
        }
        ui.label("Click the image to randomize.");
        ui.separator();
        // Per-effect controls, generated from the kind's ParamSpec table.
        // Sliders mutate the effect in place; the new values reach the GPU
        // through the paint callback this same frame.
        self.effect.ui(ui, &mut self.rng);
        ui.separator();
        // Global value multiplier (1..100). Scales the slider-backed params on
        // their way to the GPU (sliders keep their base values), so an effect
        // can be pushed past its normal range. Toggles are not scaled.
        // `SliderClamping::Always` clamps both drag and manual entry to the
        // range, so a typed-in huge number can't blow the value up.
        // Caption above, track fills width (matches the per-effect sliders, so
        // nothing overflows the fixed-width panel). Hidden for effects whose
        // params are levels/counts/locations — there the multiplier is a no-op.
        if self.effect.scalable() {
            ui.label("Multiplier");
            ui.spacing_mut().slider_width = (ui.available_width() - 56.0).max(80.0);
            ui.add(
                egui::Slider::new(&mut self.multiplier, 1.0..=100.0)
                    .step_by(1.0)
                    .max_decimals(0)
                    .clamping(egui::SliderClamping::Always),
            );
            ui.separator();
        }
        // Randomize the active effect's values (same as clicking the canvas).
        // Lives with the params it shuffles, so it only exists while an effect
        // is active.
        if ui.button("rndm").clicked() {
            self.effect.randomize(&mut self.rng);
        }
    }

    /// Draw the bottom action bar: three square, icon-only buttons (load, save,
    /// options) pinned to the foot of the left panel. Load/save open the in-app
    /// browsers (drawn later, after panels); options is a placeholder.
    fn actions_ui(&mut self, ui: &mut egui::Ui) {
        // Square buttons sized to split the panel width three ways, minus the
        // inter-button spacing, so they fill the row without overflowing.
        let gap = ui.spacing().item_spacing.x;
        let side = ((ui.available_width() - 2.0 * gap) / 3.0).floor().max(24.0);
        let sq = egui::vec2(side, side);
        let glyph = |s: &str| egui::RichText::new(s).size(side * 0.5);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui
                .add_sized(sq, egui::Button::new(glyph("📂")))
                .on_hover_text("Load image")
                .clicked()
            {
                self.picker.open();
            }
            if ui
                .add_sized(sq, egui::Button::new(glyph("💾")))
                .on_hover_text("Save image")
                .clicked()
            {
                // Default name: pixrupt_<UTC timestamp>.<source ext>,
                // preserving the loaded image's extension/format.
                let name = format!("pixrupt_{}.{}", timestamp(), self.source_ext);
                self.save_dialog
                    .open(name, self.source_ext.clone(), self.source_dir.clone());
            }
            // Options: not wired up yet.
            ui.add_sized(sq, egui::Button::new(glyph("⚙")))
                .on_hover_text("Options (coming soon)");
        });
        ui.add_space(4.0);
    }

    /// Draw the window-wide top bar: the app name on the left, an exit button on
    /// the right. Exit asks eframe to close the window.
    fn top_bar_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("pixrupt");
            // Push the exit button to the far right.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("✖").on_hover_text("Exit").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
    }

    /// Render the current image+effect at the original resolution and write it
    /// to `path`. The output format is chosen from `path`'s extension (png, jpg,
    /// bmp, …); the `image` crate encodes accordingly. Errors are surfaced in
    /// the UI rather than panicking.
    /// The effect stack handed to the renderer this frame. Still a single
    /// active effect (with the global multiplier applied); the stack UI
    /// arrives on the next v0.4 branch — the renderer already takes a list.
    /// `None` means an empty stack: the canvas shows the raw image.
    fn active_stack(&self) -> Vec<Effect> {
        if self.effect.kind() == EffectKind::None {
            Vec::new()
        } else {
            vec![self.effect.scaled(self.multiplier)]
        }
    }

    fn save_image(&mut self, path: std::path::PathBuf, frame: &eframe::Frame) {
        let Some(rs) = frame.wgpu_render_state() else {
            self.error = Some("Save failed: no wgpu render state".to_string());
            return;
        };
        let [w, h] = self.image_size;

        // Render + read back under the renderer read-lock, then release it
        // before touching the filesystem.
        let rgba = {
            let renderer = rs.renderer.read();
            let Some(res) = renderer.callback_resources.get::<RenderResources>() else {
                self.error = Some("Save failed: renderer not initialized".to_string());
                return;
            };
            match res.render_to_rgba(&rs.device, &rs.queue, w, h, &self.active_stack()) {
                Ok(rgba) => rgba,
                Err(e) => {
                    self.error = Some(format!("Save failed: {e}"));
                    return;
                }
            }
        };

        // Format follows the file extension. JPEG has no alpha channel, so drop
        // it; all other supported formats take RGBA directly.
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .unwrap_or_default();
        let result = if matches!(ext.as_str(), "jpg" | "jpeg") {
            let rgb: Vec<u8> = rgba
                .chunks_exact(4)
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            image::save_buffer(&path, &rgb, w, h, image::ExtendedColorType::Rgb8)
        } else {
            image::save_buffer(&path, &rgba, w, h, image::ExtendedColorType::Rgba8)
        };
        match result {
            Ok(()) => self.error = None,
            Err(e) => self.error = Some(format!("Save failed: {e}")),
        }
    }

    /// Decode an image file from disk and queue it for GPU upload next frame.
    ///
    /// Decoding (CPU) happens here; the actual texture upload (GPU) is deferred
    /// to the paint callback via `pending_upload`, because wgpu writes must run
    /// on the render thread inside `prepare`. On failure the error is surfaced
    /// in the UI rather than panicking.
    fn load_image(&mut self, path: std::path::PathBuf) {
        match image::open(&path) {
            Ok(img) => {
                // Normalize to RGBA8 — the texture format the shader samples.
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                self.image_size = [w, h];
                // Remember the source extension as the default save format.
                self.source_ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_lowercase())
                    .filter(|e| !e.is_empty())
                    .unwrap_or_else(|| "png".to_string());
                // Remember the source directory as the default save location.
                self.source_dir = path.parent().map(|p| p.to_path_buf());
                self.pending_upload = Some(TextureUpload {
                    rgba: rgba.into_raw(),
                    width: w,
                    height: h,
                });
                self.error = None; // clear any stale error
            }
            Err(e) => self.error = Some(format!("Load failed: {e}")),
        }
    }
}

impl eframe::App for Pixrupt {
    /// Build the entire UI for one frame. eframe calls this on every repaint;
    /// because egui is immediate-mode, the panels/widgets are re-emitted each
    /// time and reflect the current `self` state.
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Left column: all controls. The body lives in `controls_ui` so it can
        // be driven headless by egui_kittest (no wgpu canvas needed).
        // `exact_width` (not `default_width`) pins the panel so it doesn't
        // re-fit — and shove the canvas — when effects with longer slider
        // labels become active.
        // Window-wide top bar: app name + exit. Shown before the side panel so
        // it spans the full window width.
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| self.top_bar_ui(ui));

        egui::SidePanel::left("controls")
            .resizable(false)
            .exact_width(220.0)
            .show(ctx, |ui| {
                // Action bar pinned to the panel foot; the scrollable controls
                // fill the space above it.
                egui::TopBottomPanel::bottom("controls_actions")
                    .show_inside(ui, |ui| self.actions_ui(ui));
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.controls_ui(ui));
                });
            });

        // Right column: the active effect's parameters. Only exists while an
        // effect is picked — with no effect there is nothing to adjust, so the
        // canvas gets the space back.
        if self.effect.kind() != EffectKind::None {
            egui::SidePanel::right("params")
                .resizable(false)
                .exact_width(220.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.params_ui(ui));
                });
        }

        // Center: the GPU-rendered preview canvas.
        egui::CentralPanel::default().show(ctx, |ui| {
            // Aspect-fit the canvas inside the available space (letterbox):
            // scale the longer image axis down so the whole image fits without
            // distortion, leaving empty bars on the other axis.
            let avail = ui.available_size();
            let [iw, ih] = self.image_size;
            let aspect = iw as f32 / ih as f32;
            let mut size = avail;
            if avail.x / avail.y > aspect {
                // Space is wider than the image: limit width.
                size.x = avail.y * aspect;
            } else {
                // Space is taller than the image: limit height.
                size.y = avail.x / aspect;
            }

            // Claim the whole panel, then center the image rect inside it so the
            // letterbox bars split evenly on both sides rather than pooling at
            // the bottom-right. Sensing is bound to the image rect only, so
            // clicks/drags on the empty bars don't count.
            let (outer, _) = ui.allocate_exact_size(avail, egui::Sense::hover());
            let rect = egui::Rect::from_center_size(outer.center(), size);
            let response = ui.interact(rect, ui.id().with("canvas"), egui::Sense::click_and_drag());

            // A click (press-release without a drag) randomizes the active
            // effect's values — a fast way to explore the parameter space.
            if response.clicked() {
                self.effect.randomize(&mut self.rng);
            }

            // Route a drag on the image to the active effect. The delta is
            // normalized by the displayed rect so it maps to image space
            // regardless of how the canvas is scaled/letterboxed. The effect
            // (via `CanvasDrag`) decides what the drag means.
            if response.dragged() && rect.width() > 0.0 && rect.height() > 0.0 {
                let d = response.drag_delta();
                self.effect.drag(d.x / rect.width(), d.y / rect.height());
            }
            // Grab affordance while hovering/dragging a draggable effect.
            if self.effect.draggable() && (response.hovered() || response.dragged()) {
                let icon = if response.dragged() {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::Grab
                };
                ctx.set_cursor_icon(icon);
            }

            // Hand the rect to wgpu. `new_paint_callback` schedules our
            // `ChromaticCallback` to run inside egui's render pass for exactly
            // this rect. We move the current params and any pending upload into
            // the callback; `take()` ensures each upload is consumed once.
            ui.painter().add(egui_wgpu::Callback::new_paint_callback(
                rect,
                EffectCallback {
                    effects: self.active_stack(),
                    upload: self.pending_upload.take(),
                },
            ));
        });

        // Draw the dialog windows last so they float above the panels. Each
        // returns a path on the frame its action button is clicked.
        if let Some(path) = self.picker.show(ctx) {
            self.load_image(path);
        }
        if let Some(path) = self.save_dialog.show(ctx) {
            self.save_image(path, frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    /// Build the app's CPU state without any GPU resources (those live in
    /// egui's callback type-map, not in `Pixrupt`), so `controls_ui` can be
    /// driven headless by egui_kittest.
    fn headless() -> Pixrupt {
        Pixrupt {
            effect: Effect::default(),
            multiplier: 1.0,
            rng: Rng::new(1),
            image_size: [512, 512],
            pending_upload: None,
            error: None,
            source_ext: "png".to_string(),
            source_dir: None,
            picker: FilePicker::new(),
            save_dialog: SaveDialog::new(),
        }
    }

    fn harness() -> Harness<'static, Pixrupt> {
        // Drive both the controls and the bottom action bar so tests can reach
        // either.
        Harness::new_ui_state(
            |ui, app: &mut Pixrupt| {
                app.controls_ui(ui);
                app.actions_ui(ui);
            },
            headless(),
        )
    }

    /// Expanding a category list and ticking an effect's checkbox makes that
    /// kind active — the checkbox→effect wiring in `controls_ui`. (Ticking also
    /// randomizes the params, so assert the kind, not exact values.)
    #[test]
    fn picker_selects_pixelate() {
        let mut h = harness();
        // Startup default is no effect, not pixelate.
        assert!(matches!(h.state().effect, Effect::None(_)));
        // The list is collapsed by default; its checkboxes only exist once the
        // "distortion" header is expanded.
        h.get_by_label("distortion").click();
        h.run();
        h.get_by_label("pxl8").click();
        h.run();
        assert!(
            matches!(h.state().effect, Effect::Pixelate(_)),
            "expected pixelate, got {:?}",
            h.state().effect.kind().label()
        );
    }

    /// Unticking the active effect's checkbox returns to the default no-effect
    /// state — the checkbox→`None` wiring in `controls_ui`.
    #[test]
    fn unchecking_clears_to_none() {
        let mut h = harness();
        h.state_mut().effect = EffectKind::Pixelate.default_effect();
        h.get_by_label("distortion").click();
        h.run();
        // Box is ticked because pixelate is active; clicking it unticks.
        h.get_by_label("pxl8").click();
        h.run();
        assert!(matches!(h.state().effect, Effect::None(_)));
    }
}
