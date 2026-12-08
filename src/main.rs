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

mod brush;
mod effects;
#[cfg(test)]
mod golden;
mod picker;
mod project;
mod renderer;
mod theme;

use std::collections::{HashMap, HashSet};

use brush::{mask_size, Brush, Mask};
use effects::{labeled_slider, EffectKind, Rng, StackEntry};
use eframe::egui;
use eframe::egui_wgpu;
use picker::{FilePicker, SaveDialog};
use renderer::{
    EffectCallback, EffectInstance, MaskUpload, RenderResources, TextureUpload, MAX_STACK,
};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        // Force the wgpu backend. eframe can also run on glow (OpenGL), but the
        // glitch canvas is painted through `egui_wgpu`, which needs the wgpu
        // render state to exist — so we pin the backend instead of letting
        // eframe choose. (On this dev machine wgpu runs on lavapipe software
        // Vulkan because its GL driver is broken.)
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
    /// The ordered effect stack, live-edited by the picker checkboxes and the
    /// right-panel entry list. Rendered top to bottom; copied into the paint
    /// callback each frame. One instance per effect kind for now (the picker
    /// is a checkbox per kind); duplicates need a different add UI.
    stack: Vec<StackEntry>,
    /// Index of the entry canvas clicks/drags apply to. Follows the newest
    /// added entry; switchable per entry in the right panel.
    selected: usize,
    /// Undo history: stack snapshots, oldest first. Snapshotting (rather than
    /// command objects) is fine here — a snapshot is at most `MAX_STACK` Copy
    /// entries of ~40 bytes. Param-slider drags coalesce into one step (see
    /// `history_tick`); structural changes (add/remove/reorder/toggle) commit
    /// immediately as their own steps.
    undo: Vec<Vec<StackEntry>>,
    /// Redo history: snapshots undone from `undo`, cleared by any new edit.
    redo: Vec<Vec<StackEntry>>,
    /// The stack as of the last committed undo point.
    baseline: Vec<StackEntry>,
    /// The stack as of the previous frame (change detector).
    last_stack: Vec<StackEntry>,
    /// A param-only coalescing window is open: changes are accumulating into
    /// one pending undo step that commits when the pointer is released.
    pending: bool,
    /// Painted masks by `StackEntry::id`. Kept app-side for the whole session
    /// (an undone removal can resurrect its entry, mask intact); the renderer
    /// holds its own GPU copies and prunes them independently. Outside undo
    /// history and outside `.pixrupt` (v1), by design.
    masks: HashMap<u64, Mask>,
    /// Shared brush settings (radius in mask texels, hardness, flow, erase).
    brush: Brush,
    /// Brush mode: canvas drags paint the selected entry's mask instead of
    /// driving its effect.
    painting: bool,
    /// Allocator for `StackEntry::id` (0 = unassigned).
    next_id: u64,
    /// Mask ids that were live (enabled entry + existing mask) last frame.
    /// A mask returning to this set (undo resurrect, eye re-enable) is
    /// re-dirtied so the renderer re-uploads what it may have pruned.
    prev_mask_ids: HashSet<u64>,
    /// Last stroke position in mask texels, for continuous painting across
    /// frames. `None` between strokes.
    stroke_last: Option<(f32, f32)>,
    /// Global value multiplier (1..100). Scales every enabled entry's
    /// slider-backed params just before they reach the GPU (see
    /// `Effect::scaled`), so effects can be pushed past their slider ranges
    /// without moving every slider. Toggles (axis/cycle/mode) are unaffected.
    /// A view knob, not an edit — not tracked by undo.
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
    /// Full path of the currently-loaded image, recorded in `.pixrupt`
    /// project files. `None` for the startup placeholder.
    source_path: Option<std::path::PathBuf>,
    /// In-app file browser (see `picker` module). Owns its own open/dir state.
    picker: FilePicker,
    /// In-app "Save image" dialog. Owns its own open/dir/filename state.
    save_dialog: SaveDialog,
}

/// A stack mutation requested from inside the entry list draw, applied after
/// the loop (mutating mid-iteration would shift the indices being walked).
enum StackOp {
    MoveUp(usize),
    MoveDown(usize),
    Remove(usize),
    Randomize(usize),
}

/// Undo history depth. Beyond this the oldest step is dropped.
const MAX_HISTORY: usize = 64;

/// Whether two stack states hold the same entries with the same parameters.
/// Uniform bytes stand in for per-field comparison — they *are* the params.
fn stacks_eq(a: &[StackEntry], b: &[StackEntry]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.enabled == y.enabled
                && x.effect.kind() == y.effect.kind()
                && x.effect.uniform_bytes() == y.effect.uniform_bytes()
        })
}

/// Whether two stack states differ *structurally* — different length, order,
/// kinds, or enable flags — as opposed to differing only in parameter values.
/// Structural edits are discrete clicks and get their own undo step at once;
/// param edits coalesce while a slider/canvas drag is in flight.
fn stacks_differ_structurally(a: &[StackEntry], b: &[StackEntry]) -> bool {
    a.len() != b.len()
        || a.iter()
            .zip(b)
            .any(|(x, y)| x.enabled != y.enabled || x.effect.kind() != y.effect.kind())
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
        theme::install_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx);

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
            stack: Vec::new(),
            selected: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            baseline: Vec::new(),
            last_stack: Vec::new(),
            pending: false,
            masks: HashMap::new(),
            brush: Brush::default(),
            painting: false,
            next_id: 1,
            prev_mask_ids: HashSet::new(),
            stroke_last: None,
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
            source_path: None,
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
            ui.colored_label(theme::palette(ui).error, err);
            ui.separator();
        }
        // Effect picker: one collapsible list per category, collapsed by
        // default, each effect a checkbox. Ticking appends that effect to the
        // stack with randomized parameters (a fresh look each time) and makes
        // it the canvas target; unticking removes it. One instance per kind
        // for now — the checkbox model can't express duplicates. An empty
        // stack is the default no-effect state, so `none` isn't listed.
        theme::header(ui, "/EFFECTS");
        for (group, kinds) in EffectKind::CATEGORIES {
            ui.add_space(2.0);
            theme::group(ui, ("effect_group", *group), &group.to_uppercase(), |ui| {
                for &k in *kinds {
                    let on = self.stack.iter().any(|e| e.effect.kind() == k);
                    if theme::toggle_row(ui, on, &k.label().to_uppercase()).clicked() {
                        if !on {
                            if self.stack.len() >= MAX_STACK {
                                self.error =
                                    Some(format!("Stack is full ({MAX_STACK} effects max)"));
                            } else {
                                let mut e = k.default_effect();
                                e.randomize(&mut self.rng);
                                let mut entry = StackEntry::new(e);
                                entry.id = self.next_id;
                                self.next_id += 1;
                                self.stack.push(entry);
                                self.selected = self.stack.len() - 1;
                            }
                        } else {
                            self.stack.retain(|e| e.effect.kind() != k);
                            self.selected = self.selected.min(self.stack.len().saturating_sub(1));
                        }
                    }
                }
            });
        }
    }

    /// Draw the right panel: the ordered effect stack. One collapsible section
    /// per entry with its per-entry controls (enable, reorder, remove,
    /// randomize, canvas-target selector) and its generated parameter sliders,
    /// then the global multiplier. `update` only shows this panel while the
    /// stack is non-empty.
    fn stack_ui(&mut self, ui: &mut egui::Ui) {
        theme::header_with(ui, "/STACK", |ui| {
            // Clears the whole chain. A structural edit like any other, so it
            // lands in the undo history automatically.
            if theme::text_button(ui, "[CLEAR]")
                .on_hover_text("Remove all effects (undoable)")
                .clicked()
            {
                self.stack.clear();
                self.selected = 0;
            }
        });
        ui.label(
            egui::RichText::new("APPLIED TOP TO BOTTOM")
                .small()
                .color(theme::palette(ui).dim),
        );
        ui.separator();
        // Reorder/remove ops are collected during the draw and applied after
        // the loop — mutating the vec mid-iteration would shift the very
        // indices the loop is walking.
        let mut op = None;
        for i in 0..self.stack.len() {
            let kind = self.stack[i].effect.kind();
            // Salt with the position, not the kind, so egui's open/closed
            // memory follows the slot through reorders.
            theme::entry(ui, ("stack_entry", i), &kind.label().to_uppercase(), |ui| {
                let dim = theme::palette(ui).dim;
                ui.label(egui::RichText::new(kind.subtitle()).color(dim));
                ui.horizontal(|ui| {
                    let entry = &mut self.stack[i];
                    let state = if entry.enabled { "[ON]" } else { "[OFF]" };
                    if theme::text_button(ui, state)
                        .on_hover_text("Render this entry (off keeps it in the list)")
                        .clicked()
                    {
                        entry.enabled = !entry.enabled;
                    }
                    if theme::text_button(ui, "[↑]")
                        .on_hover_text("Move up")
                        .clicked()
                    {
                        op = Some(StackOp::MoveUp(i));
                    }
                    if theme::text_button(ui, "[↓]")
                        .on_hover_text("Move down")
                        .clicked()
                    {
                        op = Some(StackOp::MoveDown(i));
                    }
                    if theme::text_button(ui, "[X]")
                        .on_hover_text("Remove from stack")
                        .clicked()
                    {
                        op = Some(StackOp::Remove(i));
                    }
                    if theme::text_button(ui, "[RNDM]")
                        .on_hover_text("Randomize parameters")
                        .clicked()
                    {
                        op = Some(StackOp::Randomize(i));
                    }
                });
                // Canvas clicks/drags apply to the target entry only.
                if theme::toggle_row(ui, self.selected == i, "TARGET")
                    .on_hover_text("Image clicks randomize / drags manipulate this entry")
                    .clicked()
                {
                    self.selected = i;
                }
                if self.stack[i].effect.draggable() && self.selected == i && !self.painting {
                    ui.label(egui::RichText::new("DRAG ON THE IMAGE TO MOVE IT").color(dim));
                }
                self.mask_controls_ui(ui, i);
                ui.separator();
                self.stack[i].effect.ui(ui, &mut self.rng);
            });
        }
        if let Some(op) = op {
            self.apply_stack_op(op);
        }
        ui.separator();
        // Global value multiplier (1..100). Scales every enabled entry's
        // slider-backed params on their way to the GPU (sliders keep their
        // base values). Hidden when no enabled entry has a magnitude to scale.
        // The track and the number box both clamp to the range.
        if self.stack.iter().any(|e| e.enabled && e.effect.scalable()) {
            ui.label("MULTIPLIER");
            theme::rule_slider(
                ui,
                &mut self.multiplier,
                1.0..=100.0,
                Some(1.0),
                "MULTIPLIER",
            );
        }
    }

    /// End-of-frame history bookkeeping. Detects what this frame's UI did to
    /// the stack and turns it into undo steps:
    /// - a *structural* change (add / remove / reorder / enable-toggle)
    ///   commits immediately as its own step (closing any open param window
    ///   first, as an earlier separate step);
    /// - *param-only* changes open a coalescing window that commits as one
    ///   step when the pointer is released — a whole slider or canvas drag
    ///   becomes a single undo, without a timer.
    fn history_tick(&mut self, pointer_down: bool) {
        if !stacks_eq(&self.stack, &self.last_stack) {
            self.redo.clear();
            if stacks_differ_structurally(&self.stack, &self.last_stack) {
                if self.pending {
                    // The param window that preceded this click becomes its
                    // own committed step first.
                    self.push_undo(self.baseline.clone());
                    self.pending = false;
                }
                let snap = std::mem::take(&mut self.last_stack);
                self.push_undo(snap);
                self.baseline = self.stack.clone();
            } else {
                self.pending = true;
            }
        }
        if self.pending && !pointer_down {
            self.push_undo(self.baseline.clone());
            self.baseline = self.stack.clone();
            self.pending = false;
        }
        self.last_stack = self.stack.clone();
    }

    /// Push one snapshot onto the undo stack, dropping the oldest past the
    /// depth cap.
    fn push_undo(&mut self, snap: Vec<StackEntry>) {
        self.undo.push(snap);
        if self.undo.len() > MAX_HISTORY {
            self.undo.remove(0);
        }
    }

    /// Step back one undo point. The current state moves to the redo stack.
    fn undo(&mut self) {
        // An open param window is an uncommitted edit: close it first so the
        // undo returns to the pre-drag state, not something mid-drag.
        if self.pending {
            self.push_undo(self.baseline.clone());
            self.pending = false;
        }
        if let Some(prev) = self.undo.pop() {
            self.redo.push(self.stack.clone());
            self.stack = prev;
            self.baseline = self.stack.clone();
            self.last_stack = self.stack.clone();
            self.selected = self.selected.min(self.stack.len().saturating_sub(1));
        }
    }

    /// Reapply the most recently undone step.
    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.stack.clone());
            self.stack = next;
            self.baseline = self.stack.clone();
            self.last_stack = self.stack.clone();
            self.selected = self.selected.min(self.stack.len().saturating_sub(1));
        }
    }

    /// Per-entry mask row in the stack panel: enter/leave brush mode, and
    /// fill / clear / remove for an existing mask. Brush settings show under
    /// the entry while it is being painted.
    fn mask_controls_ui(&mut self, ui: &mut egui::Ui, i: usize) {
        let is_painting = self.painting && self.selected == i;
        ui.horizontal(|ui| {
            let toggle = if is_painting { "[DONE]" } else { "[BRUSH]" };
            if theme::text_button(ui, toggle)
                .on_hover_text("Paint this entry's mask on the image (0 = hidden, paint it in)")
                .clicked()
            {
                if is_painting {
                    self.painting = false;
                } else {
                    self.selected = i;
                    self.painting = true;
                    self.stroke_last = None;
                    // Entries from project files / old snapshots may not have
                    // an id yet; masks need one. (id is invisible to the undo
                    // comparator, so this doesn't create a history step.)
                    if self.stack[i].id == 0 {
                        self.stack[i].id = self.next_id;
                        self.next_id += 1;
                    }
                    let id = self.stack[i].id;
                    let (mw, mh) = mask_size(self.image_size[0], self.image_size[1]);
                    self.masks.entry(id).or_insert_with(|| Mask::new(mw, mh));
                }
            }
            let id = self.stack[i].id;
            if self.masks.contains_key(&id) {
                if theme::text_button(ui, "[FILL]")
                    .on_hover_text("Mask fully on (effect everywhere)")
                    .clicked()
                {
                    if let Some(m) = self.masks.get_mut(&id) {
                        m.fill(255);
                    }
                }
                if theme::text_button(ui, "[EMPTY]")
                    .on_hover_text("Mask fully off (effect hidden, paint it back in)")
                    .clicked()
                {
                    if let Some(m) = self.masks.get_mut(&id) {
                        m.fill(0);
                    }
                }
                if theme::text_button(ui, "[UNMASK]")
                    .on_hover_text("Remove the mask (effect applies everywhere again)")
                    .clicked()
                {
                    self.masks.remove(&id);
                    if is_painting {
                        self.painting = false;
                    }
                }
            }
        });
        if self.painting && self.selected == i {
            let dim = theme::palette(ui).dim;
            ui.label(
                egui::RichText::new("PAINT ON THE IMAGE; THE EFFECT SHOWS WHERE THE MASK IS WHITE")
                    .small()
                    .color(dim),
            );
            labeled_slider(ui, &mut self.brush.radius, 1.0..=256.0, "Brush radius");
            labeled_slider(ui, &mut self.brush.hardness, 0.0..=1.0, "Hardness");
            labeled_slider(ui, &mut self.brush.flow, 0.0..=1.0, "Flow");
            if theme::toggle_row(ui, self.brush.erase, "ERASE").clicked() {
                self.brush.erase = !self.brush.erase;
            }
        }
    }

    /// Move dirtied masks to the GPU: one [`MaskUpload`] per mask changed
    /// since last frame. Also re-dirties masks that just returned to the live
    /// set (undo resurrect / eye re-enable) — the renderer may have pruned
    /// its copy while they were gone.
    fn drain_mask_uploads(&mut self) -> Vec<MaskUpload> {
        let live: HashSet<u64> = self
            .stack
            .iter()
            .filter(|e| e.enabled && e.id != 0 && self.masks.contains_key(&e.id))
            .map(|e| e.id)
            .collect();
        for id in live.difference(&self.prev_mask_ids) {
            if let Some(m) = self.masks.get_mut(id) {
                m.dirty = true;
            }
        }
        self.prev_mask_ids = live;
        self.masks
            .iter_mut()
            .filter(|(_, m)| m.dirty)
            .map(|(id, m)| {
                m.dirty = false;
                MaskUpload {
                    id: *id,
                    r8: m.data.clone(),
                    width: m.width,
                    height: m.height,
                }
            })
            .collect()
    }

    /// Apply a deferred stack operation, keeping `selected` pointing at the
    /// same logical entry (or the nearest survivor after a removal).
    fn apply_stack_op(&mut self, op: StackOp) {
        match op {
            StackOp::MoveUp(i) if i > 0 => {
                self.stack.swap(i, i - 1);
                if self.selected == i {
                    self.selected = i - 1;
                } else if self.selected == i - 1 {
                    self.selected = i;
                }
            }
            StackOp::MoveDown(i) if i + 1 < self.stack.len() => {
                self.stack.swap(i, i + 1);
                if self.selected == i {
                    self.selected = i + 1;
                } else if self.selected == i + 1 {
                    self.selected = i;
                }
            }
            StackOp::Remove(i) if i < self.stack.len() => {
                self.stack.remove(i);
                if self.selected > i {
                    self.selected -= 1;
                }
                self.selected = self.selected.min(self.stack.len().saturating_sub(1));
            }
            StackOp::Randomize(i) => {
                if let Some(entry) = self.stack.get_mut(i) {
                    entry.effect.randomize(&mut self.rng);
                }
            }
            // Out-of-range move at the ends: nothing to do.
            _ => {}
        }
    }

    /// Draw the bottom action bar: solid load/export buttons pinned to the
    /// foot of the left panel. Both open the in-app browsers (drawn later,
    /// after the panels).
    fn actions_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        if theme::solid_button(ui, "/LOAD")
            .on_hover_text("Load image or .pixrupt project")
            .clicked()
        {
            self.picker.open();
        }
        ui.add_space(4.0);
        if theme::solid_button(ui, "/EXPORT")
            .on_hover_text("Save image (name it .pixrupt to save the project)")
            .clicked()
        {
            // Default name: pixrupt_<UTC timestamp>.<source ext>, preserving
            // the loaded image's extension/format.
            let name = format!("pixrupt_{}.{}", timestamp(), self.source_ext);
            self.save_dialog
                .open(name, self.source_ext.clone(), self.source_dir.clone());
        }
        ui.add_space(6.0);
    }

    /// Draw the window-wide top bar: the wordmark on the left; exit, theme
    /// toggle and undo/redo on the right. Exit asks eframe to close the window.
    fn top_bar_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("PIXRUPT").font(theme::bold(18.0)));
            // Push the exit button to the far right; undo/redo sit beside it
            // so they stay reachable even when the stack panel is hidden
            // (e.g. right after undoing into an empty stack).
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::text_button(ui, "[X]")
                    .on_hover_text("Exit")
                    .clicked()
                {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ui.separator();
                let dark = ui.visuals().dark_mode;
                let (label, next) = if dark {
                    ("[LIGHT]", egui::Theme::Light)
                } else {
                    ("[DARK]", egui::Theme::Dark)
                };
                if theme::text_button(ui, label)
                    .on_hover_text("Switch theme")
                    .clicked()
                {
                    ui.ctx().set_theme(next);
                }
                ui.separator();
                if ui
                    .add_enabled(!self.redo.is_empty(), egui::Button::new("[↷]").frame(false))
                    .on_hover_text("Redo (Ctrl+Shift+Z / Ctrl+Y)")
                    .clicked()
                {
                    self.redo();
                }
                if ui
                    .add_enabled(
                        !self.undo.is_empty() || self.pending,
                        egui::Button::new("[↶]").frame(false),
                    )
                    .on_hover_text("Undo (Ctrl+Z)")
                    .clicked()
                {
                    self.undo();
                }
            });
        });
    }

    /// Render the current image+effect at the original resolution and write it
    /// to `path`. The output format is chosen from `path`'s extension (png, jpg,
    /// bmp, …); the `image` crate encodes accordingly. Errors are surfaced in
    /// the UI rather than panicking.
    /// The effect stack handed to the renderer this frame: enabled entries in
    /// order, each with the global multiplier applied and its mask id (if a
    /// mask exists), capped at the renderer's `MAX_STACK`. Empty means the
    /// canvas shows the raw image.
    fn active_stack(&self) -> Vec<EffectInstance> {
        self.stack
            .iter()
            .filter(|e| e.enabled)
            .map(|e| EffectInstance {
                effect: e.effect.scaled(self.multiplier),
                mask: (e.id != 0 && self.masks.contains_key(&e.id)).then_some(e.id),
            })
            .take(MAX_STACK)
            .collect()
    }

    fn save_image(&mut self, path: std::path::PathBuf, frame: &eframe::Frame) {
        // A `.pixrupt` name saves the project (stack + image reference), not
        // a rendered image — one Save dialog serves both.
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("pixrupt"))
        {
            self.save_project(&path);
            return;
        }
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
        // A picked `.pixrupt` file is a project, not an image — one Load
        // button serves both.
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("pixrupt"))
        {
            self.load_project(&path);
            return;
        }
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
                self.source_path = Some(path);
                // Masks were painted against the old image's geometry; a new
                // source invalidates them.
                self.masks.clear();
                self.painting = false;
                self.stroke_last = None;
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

    /// Write the current stack (+ image reference and multiplier) to `path`
    /// as a `.pixrupt` project file.
    fn save_project(&mut self, path: &std::path::Path) {
        let (image_path, hash) = match &self.source_path {
            Some(p) => (p.to_string_lossy().into_owned(), project::hash_file(p)),
            // Startup placeholder: no source file to reference.
            None => (String::new(), String::new()),
        };
        let file = project::to_file(&image_path, hash, self.multiplier, &self.stack);
        match project::save(path, &file) {
            Ok(()) => self.error = None,
            Err(e) => self.error = Some(format!("Project save failed: {e}")),
        }
    }

    /// Load a `.pixrupt` project: restore the stack + multiplier and reload
    /// the referenced image. A missing image or hash mismatch warns but still
    /// applies the stack (to whatever image is current). The stack swap is a
    /// structural edit, so loading is undoable like anything else.
    fn load_project(&mut self, path: &std::path::Path) {
        let file = match project::load(path) {
            Ok(f) => f,
            Err(e) => {
                self.error = Some(format!("Project load failed: {e}"));
                return;
            }
        };
        let mut stack = match project::to_stack(&file) {
            Ok(s) => s,
            Err(e) => {
                self.error = Some(format!("Project load failed: {e}"));
                return;
            }
        };
        // Loaded entries need fresh ids for mask side data (masks themselves
        // are not in the file; painting starts clean).
        for entry in &mut stack {
            entry.id = self.next_id;
            self.next_id += 1;
        }

        let mut warning = None;
        if !file.image.path.is_empty() {
            let mut img = std::path::PathBuf::from(&file.image.path);
            if !img.exists() {
                // The project may have moved with its image: try the image's
                // file name next to the project file itself.
                if let (Some(dir), Some(name)) = (path.parent(), img.file_name()) {
                    img = dir.join(name);
                }
            }
            if img.exists() {
                if !file.image.hash.is_empty() && project::hash_file(&img) != file.image.hash {
                    warning = Some("Project image has changed since save".to_string());
                }
                self.load_image(img);
                if self.error.is_some() {
                    // load_image already set a message; keep it.
                    warning = self.error.take();
                }
            } else {
                warning = Some(format!(
                    "Project image not found: {} (stack applied to current image)",
                    file.image.path
                ));
            }
        }

        self.stack = stack;
        self.selected = 0;
        self.multiplier = file.multiplier.clamp(1.0, 100.0);
        self.error = warning;
    }
}

impl eframe::App for Pixrupt {
    /// Build the entire UI for one frame. eframe calls this on every repaint;
    /// because egui is immediate-mode, the panels/widgets are re-emitted each
    /// time and reflect the current `self` state.
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Undo/redo shortcuts. Consumed first so a focused slider's arrow-key
        // handling can't swallow them. Ctrl+Shift+Z before Ctrl+Z — shortcut
        // matching ignores extra modifiers otherwise.
        // An open file dialog owns the keyboard: no stack edits behind it.
        let dialog_open = self.picker.is_open() || self.save_dialog.is_open();
        let (undo_hit, redo_hit) = ctx.input_mut(|i| {
            if dialog_open {
                return (false, false);
            }
            let redo = i.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
                egui::Key::Z,
            )) || i.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::CTRL,
                egui::Key::Y,
            ));
            let undo = i.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::CTRL,
                egui::Key::Z,
            ));
            (undo, redo)
        });
        if redo_hit {
            self.redo();
        } else if undo_hit {
            self.undo();
        }

        // Left column: all controls. The body lives in `controls_ui` so it can
        // be driven headless by egui_kittest (no wgpu canvas needed).
        // `exact_width` (not `default_width`) pins the panel so it doesn't
        // re-fit — and shove the canvas — when effects with longer slider
        // labels become active.
        // Window-wide top bar: app name + exit. Shown before the side panel so
        // it spans the full window width.
        let top = egui::TopBottomPanel::top("top_bar")
            .show_separator_line(false)
            .show(ctx, |ui| self.top_bar_ui(ui))
            .response
            .rect;

        let left = egui::SidePanel::left("controls")
            .resizable(false)
            .show_separator_line(false)
            .exact_width(220.0)
            .show(ctx, |ui| {
                // Action bar pinned to the panel foot; the scrollable controls
                // fill the space above it.
                egui::TopBottomPanel::bottom("controls_actions")
                    .show_separator_line(false)
                    .show_inside(ui, |ui| self.actions_ui(ui));
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.controls_ui(ui));
                });
            });

        // Right column: the effect stack. Only exists while the stack is
        // non-empty — with no effects there is nothing to adjust, so the
        // canvas gets the space back.
        let right = (!self.stack.is_empty()).then(|| {
            egui::SidePanel::right("params")
                .resizable(false)
                .show_separator_line(false)
                .exact_width(220.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.stack_ui(ui));
                })
                .response
                .rect
        });
        // Dashed rules on the panels' canvas-facing edges.
        let l = left.response.rect;
        let y = top.bottom() - 0.5;
        theme::dashed_rule(ctx, egui::pos2(top.left(), y), egui::pos2(top.right(), y));
        let x = l.right() - 0.5;
        theme::dashed_rule(ctx, egui::pos2(x, l.top()), egui::pos2(x, l.bottom()));
        if let Some(r) = right {
            let x = r.left() + 0.5;
            theme::dashed_rule(ctx, egui::pos2(x, r.top()), egui::pos2(x, r.bottom()));
        }

        // Center: the GPU-rendered preview canvas.
        // The canvas surround uses the ground colour so the panels read as
        // separate surfaces.
        let canvas_frame =
            egui::Frame::central_panel(&ctx.style()).fill(theme::palette_of(ctx).ground);
        egui::CentralPanel::default()
            .frame(canvas_frame)
            .show(ctx, |ui| {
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
                let response =
                    ui.interact(rect, ui.id().with("canvas"), egui::Sense::click_and_drag());

                // Brush mode: canvas interaction paints the selected entry's
                // mask instead of driving its effect.
                let paint_target = if self.painting {
                    self.stack
                        .get(self.selected)
                        .map(|e| e.id)
                        .filter(|id| *id != 0 && self.masks.contains_key(id))
                } else {
                    None
                };
                if let Some(mask_id) = paint_target {
                    if (response.dragged() || response.clicked())
                        && rect.width() > 0.0
                        && rect.height() > 0.0
                    {
                        if let (Some(pos), Some(mask)) = (
                            response.interact_pointer_pos(),
                            self.masks.get_mut(&mask_id),
                        ) {
                            // Pointer -> uv over the displayed rect -> mask texels.
                            let mx = (pos.x - rect.min.x) / rect.width() * mask.width as f32;
                            let my = (pos.y - rect.min.y) / rect.height() * mask.height as f32;
                            match self.stroke_last {
                                Some(last) if response.dragged() => {
                                    self.brush.stroke(mask, last, (mx, my))
                                }
                                _ => self.brush.dab(mask, mx, my),
                            }
                            self.stroke_last = Some((mx, my));
                        }
                    } else {
                        self.stroke_last = None;
                    }
                    if response.hovered() || response.dragged() {
                        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
                    }
                } else {
                    // A click (press-release without a drag) randomizes the target
                    // entry's values — a fast way to explore the parameter space.
                    if response.clicked() {
                        if let Some(entry) = self.stack.get_mut(self.selected) {
                            entry.effect.randomize(&mut self.rng);
                        }
                    }

                    // Route a drag on the image to the target entry. The delta is
                    // normalized by the displayed rect so it maps to image space
                    // regardless of how the canvas is scaled/letterboxed. The
                    // effect (via `CanvasDrag`) decides what the drag means.
                    if response.dragged() && rect.width() > 0.0 && rect.height() > 0.0 {
                        let d = response.drag_delta();
                        if let Some(entry) = self.stack.get_mut(self.selected) {
                            entry.effect.drag(d.x / rect.width(), d.y / rect.height());
                        }
                    }
                    // Grab affordance while hovering/dragging a draggable target.
                    let draggable = self
                        .stack
                        .get(self.selected)
                        .is_some_and(|e| e.effect.draggable());
                    if draggable && (response.hovered() || response.dragged()) {
                        let icon = if response.dragged() {
                            egui::CursorIcon::Grabbing
                        } else {
                            egui::CursorIcon::Grab
                        };
                        ctx.set_cursor_icon(icon);
                    }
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
                        mask_uploads: self.drain_mask_uploads(),
                        // Same pointer-up signal `history_tick` coalesces undo
                        // steps with: a gesture is one edit, so a compute entry
                        // recomputes once at its end rather than every frame.
                        settled: !ctx.input(|i| i.pointer.any_down()),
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

        // History bookkeeping after every widget has had its say this frame.
        // Pointer-down keeps a param coalescing window open so a slider or
        // canvas drag undoes as one step.
        let pointer_down = ctx.input(|i| i.pointer.any_down());
        self.history_tick(pointer_down);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use effects::Effect;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    /// Build the app's CPU state without any GPU resources (those live in
    /// egui's callback type-map, not in `Pixrupt`), so `controls_ui` can be
    /// driven headless by egui_kittest.
    fn headless() -> Pixrupt {
        Pixrupt {
            stack: Vec::new(),
            selected: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            baseline: Vec::new(),
            last_stack: Vec::new(),
            pending: false,
            masks: HashMap::new(),
            brush: Brush::default(),
            painting: false,
            next_id: 1,
            prev_mask_ids: HashSet::new(),
            stroke_last: None,
            multiplier: 1.0,
            rng: Rng::new(1),
            image_size: [512, 512],
            pending_upload: None,
            error: None,
            source_ext: "png".to_string(),
            source_dir: None,
            source_path: None,
            picker: FilePicker::new(),
            save_dialog: SaveDialog::new(),
        }
    }

    fn harness() -> Harness<'static, Pixrupt> {
        // Drive both the controls and the bottom action bar so tests can reach
        // either.
        // Fonts registered with `set_fonts` take effect from the next frame,
        // so the first frame only installs them.
        let mut fonts_ready = false;
        let mut h = Harness::new_ui_state(
            move |ui, app: &mut Pixrupt| {
                if !fonts_ready {
                    theme::install_fonts(ui.ctx());
                    fonts_ready = true;
                    return;
                }
                app.controls_ui(ui);
                app.actions_ui(ui);
            },
            headless(),
        );
        h.run();
        h
    }

    /// The top bar's theme button flips the window between light and dark.
    #[test]
    fn theme_toggle_flips_theme() {
        let mut ready = false;
        let mut h = Harness::new_ui_state(
            move |ui, app: &mut Pixrupt| {
                if !ready {
                    theme::install_fonts(ui.ctx());
                    theme::apply(ui.ctx());
                    ready = true;
                    return;
                }
                app.top_bar_ui(ui);
            },
            headless(),
        );
        h.run();
        let before = h.ctx.theme();
        let label = match before {
            egui::Theme::Dark => "[LIGHT]",
            egui::Theme::Light => "[DARK]",
        };
        h.get_by_label(label).click();
        h.run();
        assert_ne!(h.ctx.theme(), before);
    }

    /// Expanding a category list and ticking an effect's checkbox appends
    /// that kind to the stack and makes it the canvas target — the
    /// checkbox→stack wiring in `controls_ui`. (Ticking also randomizes the
    /// params, so assert the kind, not exact values.)
    #[test]
    fn picker_appends_pixelate() {
        let mut h = harness();
        // Startup default is an empty stack.
        assert!(h.state().stack.is_empty());
        // The list is collapsed by default; its checkboxes only exist once the
        // "distortion" header is expanded.
        h.get_by_label("DISTORTION").click();
        h.run();
        h.get_by_label("PIXELATE").click();
        h.run();
        let stack = &h.state().stack;
        assert_eq!(stack.len(), 1);
        assert_eq!(stack[0].effect.kind(), EffectKind::Pixelate);
        assert!(stack[0].enabled);
        assert_eq!(h.state().selected, 0);
    }

    /// Unticking a stacked effect's checkbox removes its entry — the
    /// checkbox→remove wiring in `controls_ui`.
    #[test]
    fn unchecking_removes_entry() {
        let mut h = harness();
        h.state_mut()
            .stack
            .push(StackEntry::new(EffectKind::Pixelate.default_effect()));
        h.get_by_label("DISTORTION").click();
        h.run();
        // Box is ticked because pixelate is stacked; clicking it unticks.
        h.get_by_label("PIXELATE").click();
        h.run();
        assert!(h.state().stack.is_empty());
    }

    /// Reorder/remove ops keep `selected` on the same logical entry (or the
    /// nearest survivor), and no-op cleanly at the ends.
    #[test]
    fn stack_ops_track_selection() {
        let mut app = headless();
        app.stack = vec![
            StackEntry::new(EffectKind::Chromatic.default_effect()),
            StackEntry::new(EffectKind::Invert.default_effect()),
            StackEntry::new(EffectKind::Pixelate.default_effect()),
        ];
        app.selected = 1;

        // Moving the selected entry down follows it.
        app.apply_stack_op(StackOp::MoveDown(1));
        assert_eq!(app.stack[2].effect.kind(), EffectKind::Invert);
        assert_eq!(app.selected, 2);

        // Moving it up follows it back.
        app.apply_stack_op(StackOp::MoveUp(2));
        assert_eq!(app.stack[1].effect.kind(), EffectKind::Invert);
        assert_eq!(app.selected, 1);

        // Moves at the ends are no-ops.
        app.apply_stack_op(StackOp::MoveUp(0));
        app.apply_stack_op(StackOp::MoveDown(2));
        assert_eq!(app.stack[0].effect.kind(), EffectKind::Chromatic);
        assert_eq!(app.stack[2].effect.kind(), EffectKind::Pixelate);

        // Removing before the selection shifts it left with its entry.
        app.apply_stack_op(StackOp::Remove(0));
        assert_eq!(app.selected, 0);
        assert_eq!(app.stack[0].effect.kind(), EffectKind::Invert);

        // Removing the last entry clamps the selection.
        app.selected = 1;
        app.apply_stack_op(StackOp::Remove(1));
        assert_eq!(app.selected, 0);
        assert_eq!(app.stack.len(), 1);
    }

    /// Enabled entries with a stored mask carry their mask id to the
    /// renderer; disabled entries are filtered; entries without a mask (or
    /// after mask removal) render unmasked.
    #[test]
    fn active_stack_carries_mask_ids() {
        let mut app = headless();
        let mut masked = StackEntry::new(EffectKind::Invert.default_effect());
        masked.id = 7;
        let mut disabled = StackEntry::new(EffectKind::Pixelate.default_effect());
        disabled.id = 8;
        disabled.enabled = false;
        app.stack = vec![masked, disabled];
        app.masks.insert(7, Mask::new(4, 4));

        let instances = app.active_stack();
        assert_eq!(instances.len(), 1, "disabled entry filtered");
        assert_eq!(instances[0].mask, Some(7));

        app.masks.clear();
        assert_eq!(app.active_stack()[0].mask, None, "no mask -> unmasked");
    }

    /// Structural edits become immediate single undo steps; undo restores the
    /// prior state and redo reapplies, with redo cleared by a fresh edit.
    #[test]
    fn history_structural_undo_redo() {
        let mut app = headless();
        // Frame 1: add an effect (structural).
        app.stack
            .push(StackEntry::new(EffectKind::Invert.default_effect()));
        app.history_tick(false);
        // Frame 2: add another.
        app.stack
            .push(StackEntry::new(EffectKind::Pixelate.default_effect()));
        app.history_tick(false);
        assert_eq!(app.undo.len(), 2);

        app.undo();
        assert_eq!(app.stack.len(), 1);
        assert_eq!(app.stack[0].effect.kind(), EffectKind::Invert);
        app.undo();
        assert!(app.stack.is_empty());
        app.redo();
        app.redo();
        assert_eq!(app.stack.len(), 2);

        // A new edit after an undo clears the redo branch.
        app.undo();
        app.stack[0].enabled = false;
        app.history_tick(false);
        assert!(app.redo.is_empty());
    }

    /// Param-only changes coalesce while the pointer is held and commit as a
    /// single step on release — a whole slider drag is one undo.
    #[test]
    fn history_coalesces_param_drag() {
        let mut app = headless();
        app.stack
            .push(StackEntry::new(EffectKind::Pixelate.default_effect()));
        app.history_tick(false);
        assert_eq!(app.undo.len(), 1);

        // Three frames of slider movement with the button held: no commits.
        for cells in [10.0, 20.0, 30.0] {
            if let Effect::Pixelate(u) = &mut app.stack[0].effect {
                u.cells = cells;
            }
            app.history_tick(true);
        }
        assert_eq!(app.undo.len(), 1);

        // Release: the drag commits as one step.
        app.history_tick(false);
        assert_eq!(app.undo.len(), 2);

        // Undo returns to the pre-drag (default) value, not a mid-drag one.
        app.undo();
        match &app.stack[0].effect {
            Effect::Pixelate(u) => {
                assert_eq!(u.cells, effects::PixelateUniforms::default().cells)
            }
            other => panic!("expected pixelate, got {:?}", other.kind()),
        }
    }
}
