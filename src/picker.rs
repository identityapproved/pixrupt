// SPDX-License-Identifier: GPL-3.0-or-later

//! Minimal in-app file browser, drawn as an egui window.
//!
//! Deliberately avoids the native rfd/XDG-portal dialog: on this Wayland
//! (wlroots/dwl) session the portal's FileChooser is unimplemented, so the
//! native dialog never opens. Instead we browse the filesystem directly with
//! `std::fs` and render the listing ourselves — zero extra dependencies.

use eframe::egui;
use std::path::PathBuf;

/// Extensions the picker lists (compared case-insensitively): images plus
/// `.pixrupt` project files (the load path dispatches on the extension).
/// Anything not in this set is hidden from the file list.
const PICKER_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "webp", "pixrupt"];

/// A sensible starting directory: `$HOME`, else the process CWD, else `/` — so
/// a dialog always opens somewhere readable.
fn default_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// List the immediate sub-directories of `dir` (visible, non-dotfile), sorted
/// case-insensitively. Returns `(name, path)` pairs. Unreadable dirs yield empty.
fn subdirs(dir: &std::path::Path) -> Vec<(String, PathBuf)> {
    let mut dirs = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') && p.is_dir() {
                dirs.push((name, p));
            }
        }
    }
    dirs.sort_by_key(|a| a.0.to_lowercase());
    dirs
}

/// File-browser state. Owns its open flag and the directory being browsed
/// (which persists between opens). Render with [`FilePicker::show`].
pub struct FilePicker {
    /// Whether the picker window is currently shown.
    open: bool,
    /// Directory currently being browsed.
    dir: PathBuf,
}

impl FilePicker {
    /// Create a closed picker rooted at [`default_dir`].
    pub fn new() -> Self {
        Self {
            open: false,
            dir: default_dir(),
        }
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
                    dirs.sort_by_key(|a| a.0.to_lowercase());
                    files.sort_by_key(|a| a.0.to_lowercase());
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

/// In-app "Save image" dialog: browse to a directory and type a file name.
/// Mirrors [`FilePicker`] but for choosing an output path rather than an
/// existing file. The file extension chooses the output format (the caller
/// decides which extensions it can encode). Render with [`SaveDialog::show`].
pub struct SaveDialog {
    open: bool,
    dir: PathBuf,
    /// Editable output file name.
    filename: String,
    /// Extension appended when the typed name has none (e.g. the source image's
    /// extension). No leading dot.
    fallback_ext: String,
}

impl SaveDialog {
    /// Create a closed dialog rooted at [`default_dir`].
    pub fn new() -> Self {
        Self {
            open: false,
            dir: default_dir(),
            filename: String::new(),
            fallback_ext: "png".to_string(),
        }
    }

    /// Open the dialog, seeding the file-name field with `suggested_name` and
    /// the `fallback_ext` used if the user clears the extension. When `start_dir`
    /// is `Some` (e.g. the loaded image's directory), the browser starts there;
    /// otherwise it keeps the last-used directory. Idempotent.
    pub fn open(
        &mut self,
        suggested_name: String,
        fallback_ext: String,
        start_dir: Option<PathBuf>,
    ) {
        self.filename = suggested_name;
        self.fallback_ext = fallback_ext;
        if let Some(dir) = start_dir {
            self.dir = dir;
        }
        self.open = true;
    }

    /// Render the dialog for this frame if open. Returns the chosen output path
    /// (directory + file name) on the frame the Save button is clicked; the
    /// file name keeps whatever extension the user typed, or gets `fallback_ext`
    /// appended if it has none. Same deferred-action pattern as [`FilePicker`].
    pub fn show(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
        if !self.open {
            return None;
        }
        let mut win_open = true;
        let mut go: Option<PathBuf> = None;
        let mut save = false;
        egui::Window::new("Save image")
            .open(&mut win_open)
            .resizable(true)
            .default_size([460.0, 360.0])
            .show(ctx, |ui| {
                ui.label(self.dir.display().to_string());
                ui.separator();
                // Directory navigation only (the output file need not exist yet).
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| {
                        if let Some(parent) = self.dir.parent() {
                            if ui.button("../").clicked() {
                                go = Some(parent.to_path_buf());
                            }
                        }
                        for (name, p) in subdirs(&self.dir) {
                            if ui.button(format!("{name}/")).clicked() {
                                go = Some(p);
                            }
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("File name:");
                    ui.text_edit_singleline(&mut self.filename);
                });
                ui.label("Extension sets the format (png, jpg, bmp, …).");
                // Disable Save while the name is blank.
                let can_save = !self.filename.trim().is_empty();
                if ui
                    .add_enabled(can_save, egui::Button::new("Save"))
                    .clicked()
                {
                    save = true;
                }
            });
        if let Some(dir) = go {
            self.dir = dir;
        }
        if save {
            self.open = false;
            let mut name = self.filename.trim().to_string();
            // Keep the user's extension; only append the fallback if none typed.
            if std::path::Path::new(&name).extension().is_none() {
                name.push('.');
                name.push_str(&self.fallback_ext);
            }
            return Some(self.dir.join(name));
        }
        if !win_open {
            self.open = false;
        }
        None
    }
}
