// SPDX-License-Identifier: GPL-3.0-or-later

//! pixrupt entry point and egui application shell.
//!
//! Module layout:
//!   - `effects`  — effect parameter structs + GPU uniform layouts.
//!   - `renderer` — the wgpu pipeline and the `egui_wgpu` paint callback.
//!   - this file  — eframe bootstrap, the `Pixrupt` app state, and the egui UI
//!                  (left control panel + central glitch canvas + file picker).
//!
//! eframe owns the window and the winit event loop; we never write our own.
//! `Pixrupt` implements `eframe::App::update`, which eframe calls once per
//! frame. Custom GPU drawing is injected into that egui frame via a paint
//! callback (see the `CentralPanel` below and `renderer.rs`).

mod effects;
mod renderer;

use eframe::egui;
use eframe::egui_wgpu;
use effects::ChromaticUniforms;
use renderer::{ChromaticCallback, RenderResources, TextureUpload};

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
    /// Effect parameters, live-edited by the side-panel sliders. Copied into
    /// the paint callback each frame and written to the GPU uniform buffer.
    params: ChromaticUniforms,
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
    /// Whether the in-app file picker window is currently shown.
    picker_open: bool,
    /// Directory the picker is browsing. Persists between opens.
    picker_dir: std::path::PathBuf,
}

/// Image extensions the picker lists (compared case-insensitively). Anything
/// not in this set is hidden from the file list.
const PICKER_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "webp"];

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
        wgpu.renderer
            .write()
            .callback_resources
            .insert(resources);

        // Show a generated placeholder until the user loads a real image, so
        // the chromatic split is visible immediately on launch. Queued as a
        // pending upload — the first frame's callback uploads it like any load.
        let (w, h) = (512u32, 512u32);
        Self {
            params: ChromaticUniforms::default(),
            image_size: [w, h],
            pending_upload: Some(TextureUpload {
                rgba: renderer::default_image(w, h),
                width: w,
                height: h,
            }),
            error: None,
            picker_open: false,
            // Start the picker at $HOME, falling back to the process CWD, then
            // "/" — so it always opens somewhere readable.
            picker_dir: std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| std::path::PathBuf::from("/")),
        }
    }

    /// Minimal in-app file browser drawn as an egui window. Deliberately avoids
    /// the native rfd/XDG-portal dialog: on this Wayland/lavapipe box the portal
    /// path is flaky, so we browse the filesystem directly with `std::fs`.
    ///
    /// egui is immediate-mode, so this whole window is rebuilt every frame while
    /// open. Clicks can't borrow `self` mutably from inside the closure (the
    /// closure already borrows `self.picker_dir`), so the chosen action is
    /// stashed in locals (`go` / `chosen`) and applied *after* the closure ends.
    fn show_picker(&mut self, ctx: &egui::Context) {
        if !self.picker_open {
            return;
        }
        // `open` is bound to the window's close (X) button by `.open(&mut open)`.
        let mut open = true;
        // Deferred actions, applied after the UI closure releases its borrows:
        let mut go: Option<std::path::PathBuf> = None; // navigate into this dir
        let mut chosen: Option<std::path::PathBuf> = None; // load this file
        egui::Window::new("Load image")
            .open(&mut open)
            .resizable(true)
            .default_size([460.0, 360.0])
            .show(ctx, |ui| {
                // Current path breadcrumb.
                ui.label(self.picker_dir.display().to_string());
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // "Up one level" entry, unless already at the filesystem root.
                    if let Some(parent) = self.picker_dir.parent() {
                        if ui.button("../").clicked() {
                            go = Some(parent.to_path_buf());
                        }
                    }
                    // Scan the current directory once, splitting entries into
                    // sub-directories and image files (everything else dropped).
                    let mut dirs = Vec::new();
                    let mut files = Vec::new();
                    if let Ok(rd) = std::fs::read_dir(&self.picker_dir) {
                        for entry in rd.flatten() {
                            let p = entry.path();
                            let name = entry.file_name().to_string_lossy().into_owned();
                            if name.starts_with('.') {
                                continue; // skip dotfiles/dotdirs
                            }
                            if p.is_dir() {
                                dirs.push((name, p));
                            } else if p
                                .extension()
                                .and_then(|e| e.to_str())
                                .map(|e| PICKER_EXTS.contains(&e.to_lowercase().as_str()))
                                .unwrap_or(false)
                            {
                                // Keep only files with a known image extension.
                                files.push((name, p));
                            }
                        }
                    }
                    // Case-insensitive alpha sort; dirs first, then files.
                    dirs.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
                    files.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
                    for (name, p) in dirs {
                        // Trailing "/" marks a directory; click navigates in.
                        if ui.button(format!("{name}/")).clicked() {
                            go = Some(p);
                        }
                    }
                    for (name, p) in files {
                        // Click loads the image and closes the picker (below).
                        if ui.button(name).clicked() {
                            chosen = Some(p);
                        }
                    }
                });
            });
        // Apply deferred actions now that the closure's borrows are released.
        if let Some(dir) = go {
            self.picker_dir = dir;
        }
        if let Some(path) = chosen {
            self.load_image(path);
            self.picker_open = false;
        } else if !open {
            // Window's X button was pressed without a selection.
            self.picker_open = false;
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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Left column: all controls.
        egui::SidePanel::left("controls")
            .resizable(false)
            .default_width(220.0)
            .show(ctx, |ui| {
                ui.heading("pixrupt");
                ui.separator();
                // Open the in-app file browser (drawn later, after panels).
                if ui.button("Load image…").clicked() {
                    self.picker_open = true;
                }
                // Surface the last load failure, if any.
                if let Some(err) = &self.error {
                    ui.colored_label(egui::Color32::RED, err);
                }
                ui.separator();
                ui.label("Chromatic aberration");
                // Sliders mutate `params` in place; the new values reach the GPU
                // through the paint callback this same frame. Ranges are tuned
                // for subtle (0) to heavy (max) split in UV space.
                ui.add(
                    egui::Slider::new(&mut self.params.offset[0], 0.0..=0.05).text("X offset"),
                );
                ui.add(
                    egui::Slider::new(&mut self.params.offset[1], 0.0..=0.05).text("Y offset"),
                );
                ui.add(
                    egui::Slider::new(&mut self.params.strength, 0.0..=1.0).text("Strength"),
                );
                // Restore default offsets/strength.
                if ui.button("Reset").clicked() {
                    self.params = ChromaticUniforms::default();
                }
            });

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

            // Reserve the rect, then hand it to wgpu. `new_paint_callback`
            // schedules our `ChromaticCallback` to run inside egui's render
            // pass for exactly this rect. We move the current params and any
            // pending upload into the callback; `take()` ensures each upload is
            // consumed once.
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            ui.painter().add(egui_wgpu::Callback::new_paint_callback(
                rect,
                ChromaticCallback {
                    params: self.params,
                    upload: self.pending_upload.take(),
                },
            ));
        });

        // Draw the file picker window last so it floats above the panels.
        self.show_picker(ctx);
    }
}
