// SPDX-License-Identifier: GPL-3.0-or-later

//! Minimal in-app file browser, drawn as an egui window.
//!
//! Deliberately avoids the native rfd/XDG-portal dialog: on this Wayland
//! (wlroots/dwl) session the portal's FileChooser is unimplemented, so the
//! native dialog never opens. Instead we browse the filesystem directly with
//! `std::fs` and render the listing ourselves — zero extra dependencies.

use eframe::egui;
use std::path::PathBuf;

/// Image extensions the picker lists (compared case-insensitively). Anything
/// not in this set is hidden from the file list.
const PICKER_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "webp"];

/// File-browser state. Owns its open flag and the directory being browsed
/// (which persists between opens). Render with [`FilePicker::show`].
pub struct FilePicker {
    /// Whether the picker window is currently shown.
    open: bool,
    /// Directory currently being browsed.
    dir: PathBuf,
}

impl FilePicker {
    /// Create a closed picker rooted at `$HOME`, falling back to the process
    /// CWD, then `/` — so it always opens somewhere readable.
    pub fn new() -> Self {
        let dir = std::env::var_os("HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("/"));
        Self { open: false, dir }
    }

    /// Show the picker window. Marks it visible (idempotent if already open).
    pub fn open(&mut self) {
        self.open = true;
    }

    /// Render the picker for this frame if open, and return the chosen file
    /// (if a file was clicked this frame). egui is immediate-mode, so the whole
    /// window is rebuilt every frame while open.
    ///
    /// Clicks can't borrow `self` mutably from inside the UI closure (it already
    /// borrows `self.dir`), so the chosen action is stashed in locals
    /// (`go` / `chosen`) and applied *after* the closure ends.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
        if !self.open {
            return None;
        }
        // `win_open` is bound to the window's close (X) button.
        let mut win_open = true;
        // Deferred actions, applied after the UI closure releases its borrows:
        let mut go: Option<PathBuf> = None; // navigate into this dir
        let mut chosen: Option<PathBuf> = None; // load this file
        egui::Window::new("Load image")
            .open(&mut win_open)
            .resizable(true)
            .default_size([460.0, 360.0])
            .show(ctx, |ui| {
                // Current path breadcrumb.
                ui.label(self.dir.display().to_string());
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // "Up one level" entry, unless already at the filesystem root.
                    if let Some(parent) = self.dir.parent() {
                        if ui.button("../").clicked() {
                            go = Some(parent.to_path_buf());
                        }
                    }
                    // Scan the current directory once, splitting entries into
                    // sub-directories and image files (everything else dropped).
                    let mut dirs = Vec::new();
                    let mut files = Vec::new();
                    if let Ok(rd) = std::fs::read_dir(&self.dir) {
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
                        // Click selects the image and closes the picker (below).
                        if ui.button(name).clicked() {
                            chosen = Some(p);
                        }
                    }
                });
            });
        // Apply deferred actions now that the closure's borrows are released.
        if let Some(dir) = go {
            self.dir = dir;
        }
        if chosen.is_some() {
            // A file was picked: close and hand it back to the caller.
            self.open = false;
            return chosen;
        }
        if !win_open {
            // Window's X button was pressed without a selection.
            self.open = false;
        }
        None
    }
}
