// SPDX-License-Identifier: GPL-3.0-or-later

//! In-app file chooser: a keyboard-driven list in a modal panel.
//!
//! Deliberately avoids the native rfd/XDG-portal dialog: on this Wayland
//! (wlroots/dwl) session the portal's FileChooser is unimplemented, so the
//! native dialog never opens. Instead we browse the filesystem directly with
//! `std::fs` and render the listing ourselves — zero extra dependencies.

use crate::theme;
use eframe::egui;
use egui::{Key, Modifiers};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};

/// Extensions the picker lists (compared case-insensitively): images plus
/// `.pixrupt` project files (the load path dispatches on the extension).
/// Anything not in this set is hidden from the file list.
const PICKER_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "webp", "pixrupt"];

/// Rows moved by PageUp / PageDown.
const PAGE: isize = 10;

/// Longest edge a preview is decoded to; it is scaled to fit the panel.
const PREVIEW_EDGE: u32 = 1024;
/// Width of the file list; the preview fills the rest of the chooser.
const LIST_W: f32 = 300.0;
/// Fixed chooser width, so a preview never moves or resizes the panel.
const LOAD_W: f32 = 780.0;
/// The cursor must rest this long (s) before a preview decode starts, so
/// holding j/k does not queue a decode per row.
const PREVIEW_DELAY: f64 = 0.15;
/// Decoded previews kept per picker before the cache is dropped.
const PREVIEW_CACHE: usize = 16;

/// A sensible starting directory: `$HOME`, else the process CWD, else `/` — so
/// a dialog always opens somewhere readable.
fn default_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// `dir` with `$HOME` shown as `~`.
fn display_dir(dir: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        if let Ok(rest) = dir.strip_prefix(&home) {
            return if rest.as_os_str().is_empty() {
                "~".into()
            } else {
                format!("~/{}", rest.display())
            };
        }
    }
    dir.display().to_string()
}

/// `1.2M`-style size: one decimal below 10 of a unit, none above.
fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["K", "M", "G", "T"];
    if bytes < 1024 {
        return format!("{bytes}B");
    }
    let mut v = bytes as f64 / 1024.0;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if v < 10.0 {
        format!("{v:.1}{}", UNITS[unit])
    } else {
        format!("{v:.0}{}", UNITS[unit])
    }
}

struct Entry {
    /// Shown name; directories carry a trailing `/`, the parent is `../`.
    name: String,
    path: PathBuf,
    is_dir: bool,
    size: Option<u64>,
}

/// What a key or click asked the dialog to do.
enum Action {
    Pick(PathBuf),
    Close,
}

/// The directory list both dialogs share: entries read once per directory,
/// a cursor over the filtered rows, and an optional type-to-filter string.
struct Browser {
    dir: PathBuf,
    entries: Vec<Entry>,
    error: Option<String>,
    /// Index into [`Browser::visible`].
    cursor: usize,
    filter: String,
    /// Save mode: only directories are listed.
    dirs_only: bool,
    /// Set when the cursor moved by key, so its row scrolls into view.
    scroll: bool,
}

impl Browser {
    fn new(dirs_only: bool) -> Self {
        Self {
            dir: default_dir(),
            entries: Vec::new(),
            error: None,
            cursor: 0,
            filter: String::new(),
            dirs_only,
            scroll: false,
        }
    }

    fn set_dir(&mut self, dir: PathBuf) {
        self.dir = dir;
        self.reload();
    }

    /// Re-read the directory: `../`, sub-directories, then listed files.
    fn reload(&mut self) {
        self.entries.clear();
        self.error = None;
        self.cursor = 0;
        self.filter.clear();
        self.scroll = true;
        if let Some(parent) = self.dir.parent() {
            self.entries.push(Entry {
                name: "../".into(),
                path: parent.to_path_buf(),
                is_dir: true,
                size: None,
            });
        }
        let rd = match std::fs::read_dir(&self.dir) {
            Ok(rd) => rd,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        for entry in rd.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                dirs.push(Entry {
                    name: format!("{name}/"),
                    path,
                    is_dir: true,
                    size: None,
                });
            } else if !self.dirs_only
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| PICKER_EXTS.contains(&e.to_lowercase().as_str()))
            {
                let size = entry.metadata().ok().map(|m| m.len());
                files.push(Entry {
                    name,
                    path,
                    is_dir: false,
                    size,
                });
            }
        }
        dirs.sort_by_key(|e| e.name.to_lowercase());
        files.sort_by_key(|e| e.name.to_lowercase());
        self.entries.extend(dirs);
        self.entries.extend(files);
        self.reset_cursor();
    }

    /// Cursor on the first real row, so Enter never goes up by surprise.
    fn reset_cursor(&mut self) {
        let v = self.visible();
        self.cursor = usize::from(v.len() > 1 && self.entries[v[0]].name == "../");
        self.scroll = true;
    }

    /// Indices of the entries matching the filter; `../` always stays.
    fn visible(&self) -> Vec<usize> {
        let f = self.filter.to_lowercase();
        (0..self.entries.len())
            .filter(|&i| {
                let name = &self.entries[i].name;
                name == "../" || name.to_lowercase().contains(&f)
            })
            .collect()
    }

    fn move_cursor(&mut self, delta: isize) {
        let n = self.visible().len();
        if n == 0 {
            return;
        }
        self.cursor = (self.cursor as isize + delta).clamp(0, n as isize - 1) as usize;
        self.scroll = true;
    }

    /// Open the row under the cursor: enter a directory, or pick a file.
    fn activate(&mut self) -> Option<PathBuf> {
        let i = *self.visible().get(self.cursor)?;
        let e = &self.entries[i];
        if e.is_dir {
            let dir = e.path.clone();
            self.set_dir(dir);
            None
        } else {
            Some(e.path.clone())
        }
    }

    /// The file (not directory) under the cursor.
    fn current_file(&self) -> Option<&Path> {
        let i = *self.visible().get(self.cursor)?;
        let e = &self.entries[i];
        (!e.is_dir).then_some(e.path.as_path())
    }

    fn up(&mut self) {
        if let Some(parent) = self.dir.parent() {
            let parent = parent.to_path_buf();
            self.set_dir(parent);
        }
    }

    /// Cursor movement keys, consumed so nothing else sees them.
    fn nav_keys(&mut self, i: &mut egui::InputState) {
        let mut take = |k| i.consume_key(Modifiers::NONE, k);
        if take(Key::ArrowDown) {
            self.move_cursor(1);
        }
        if take(Key::ArrowUp) {
            self.move_cursor(-1);
        }
        if take(Key::PageDown) {
            self.move_cursor(PAGE);
        }
        if take(Key::PageUp) {
            self.move_cursor(-PAGE);
        }
        if take(Key::Home) {
            self.move_cursor(isize::MIN / 2);
        }
        if take(Key::End) {
            self.move_cursor(isize::MAX / 2);
        }
    }

    /// The path line, the list between dashed rules. Returns a picked file.
    fn list_ui(&mut self, ui: &mut egui::Ui, height: f32) -> Option<PathBuf> {
        let p = theme::palette(ui);
        ui.label(egui::RichText::new(display_dir(&self.dir)).color(p.dim));
        theme::dashed_hr(ui);
        let visible = self.visible();
        if self.cursor >= visible.len() {
            self.cursor = visible.len().saturating_sub(1);
        }
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(height)
            .min_scrolled_height(height)
            .show(ui, |ui| {
                if let Some(err) = &self.error {
                    ui.label(
                        egui::RichText::new(format!("CANNOT READ: {err}").to_uppercase())
                            .color(p.error),
                    );
                }
                for (row, &i) in visible.iter().enumerate() {
                    let e = &self.entries[i];
                    let size = e.size.map(human_size).unwrap_or_default();
                    let resp = theme::list_row(ui, row == self.cursor, &e.name, &size);
                    if row == self.cursor && self.scroll {
                        resp.scroll_to_me(None);
                    }
                    if resp.clicked() {
                        clicked = Some(row);
                    }
                }
            });
        self.scroll = false;
        theme::dashed_hr(ui);
        // Clicking the current row opens it, so a double-click opens too.
        match clicked {
            Some(row) if row == self.cursor => self.activate(),
            Some(row) => {
                self.cursor = row;
                None
            }
            None => None,
        }
    }
}

/// The modal panel both dialogs draw into: backdrop, frame, `/TITLE [X]`.
/// Returns the body's value and whether `[X]` or the backdrop was clicked.
fn modal<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    width: f32,
    body: impl FnOnce(&mut egui::Ui) -> T,
) -> (T, bool) {
    let p = theme::palette_of(ctx);
    let screen = ctx.screen_rect();
    let width = width.min(screen.width() - 40.0).max(240.0);
    let resp = egui::Modal::new(egui::Id::new(id))
        .backdrop_color(egui::Color32::from_black_alpha(140))
        .frame(
            egui::Frame::new()
                .fill(p.panel)
                .stroke(egui::Stroke::new(1.0, p.rule))
                .inner_margin(12.0),
        )
        .show(ctx, |ui| {
            ui.set_width(width);
            let mut close = false;
            theme::header_with(ui, title, |ui| {
                close = theme::text_button(ui, "[X]").clicked();
            });
            (body(ui), close)
        });
    let (inner, close) = resp.inner;
    (inner, close || resp.backdrop_response.clicked())
}

/// Footer key hints, small and dim.
fn hints(ui: &mut egui::Ui, text: &str) {
    let dim = theme::palette(ui).dim;
    ui.label(egui::RichText::new(text).small().color(dim));
}

/// One footer row: `left` widgets, then `hint` right-aligned.
fn footer(ui: &mut egui::Ui, hint: &str, left: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        left(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            hints(ui, hint);
        });
    });
}

/// List height that keeps the panel on screen.
fn list_height(ctx: &egui::Context, reserved: f32, max: f32) -> f32 {
    (ctx.screen_rect().height() - reserved).clamp(120.0, max)
}

/// A decoded preview, ready to upload: an RGBA thumbnail (if there is an
/// image to show) and caption lines.
struct Thumb {
    image: Option<egui::ColorImage>,
    lines: Vec<String>,
}

/// Decode `path` into a [`Thumb`]: images become a thumbnail plus
/// `W x H FORMAT`; `.pixrupt` projects list their stack and preview the
/// source image when it still exists.
fn decode_thumb(path: &Path) -> Result<Thumb, String> {
    let is_project = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pixrupt"));
    if is_project {
        let file = crate::project::load(path)?;
        let mut lines = vec![format!("PROJECT, {} EFFECTS", file.stack.len())];
        lines.extend(file.stack.iter().take(8).map(|e| {
            let mark = if e.enabled { "*" } else { " " };
            format!("[{mark}] {}", e.kind.to_uppercase())
        }));
        let src = Path::new(&file.image.path);
        let image = match decode_thumb(src) {
            Ok(t) if !file.image.path.is_empty() => t.image,
            _ => {
                lines.push("SOURCE IMAGE MISSING".into());
                None
            }
        };
        return Ok(Thumb { image, lines });
    }
    let reader = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let format = reader
        .format()
        .map(|f| format!("{f:?}").to_uppercase())
        .unwrap_or_default();
    let img = reader.decode().map_err(|e| e.to_string())?;
    let (w, h) = (img.width(), img.height());
    let thumb = if w.max(h) > PREVIEW_EDGE {
        img.thumbnail(PREVIEW_EDGE, PREVIEW_EDGE).to_rgba8()
    } else {
        img.to_rgba8()
    };
    let size = [thumb.width() as usize, thumb.height() as usize];
    Ok(Thumb {
        image: Some(egui::ColorImage::from_rgba_unmultiplied(
            size,
            thumb.as_raw(),
        )),
        lines: vec![format!("{w} x {h} {format}")],
    })
}

/// Request and result ends of the decode worker.
type Worker = (Sender<PathBuf>, Receiver<(PathBuf, Result<Thumb, String>)>);
/// A cached preview: texture (if any) and caption lines, or the decode error.
type Cached = Result<(Option<egui::TextureHandle>, Vec<String>), String>;

/// Thumbnail state for the load picker: a worker thread decodes off the UI
/// thread (a large JPEG takes about a second on the dev laptop), results are
/// cached by path as GPU textures.
#[derive(Default)]
struct Preview {
    worker: Option<Worker>,
    cache: HashMap<PathBuf, Cached>,
    /// Path sent to the worker and not back yet.
    pending: Option<PathBuf>,
    /// Path under the cursor and the time it landed there.
    want: Option<(PathBuf, f64)>,
}

impl Preview {
    fn worker(&mut self) -> &Worker {
        self.worker.get_or_insert_with(|| {
            let (req_tx, req_rx) = std::sync::mpsc::channel::<PathBuf>();
            let (res_tx, res_rx) = std::sync::mpsc::channel();
            // Exits when the picker (and with it `req_tx`) is dropped.
            std::thread::spawn(move || {
                while let Ok(mut path) = req_rx.recv() {
                    // Only the newest request matters.
                    while let Ok(newer) = req_rx.try_recv() {
                        path = newer;
                    }
                    let thumb = decode_thumb(&path);
                    if res_tx.send((path, thumb)).is_err() {
                        break;
                    }
                }
            });
            (req_tx, res_rx)
        })
    }

    /// Track the cursor's file, start a decode once it rests, collect results.
    fn update(&mut self, ctx: &egui::Context, file: Option<&Path>) {
        let now = ctx.input(|i| i.time);
        match (file, &self.want) {
            (Some(f), Some((w, _))) if f == w => {}
            (Some(f), _) => self.want = Some((f.to_path_buf(), now)),
            (None, _) => self.want = None,
        }
        if let Some((path, since)) = self.want.clone() {
            if !self.cache.contains_key(&path) && self.pending.as_ref() != Some(&path) {
                if now - since >= PREVIEW_DELAY {
                    if self.worker().0.send(path.clone()).is_ok() {
                        self.pending = Some(path);
                    }
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(PREVIEW_DELAY));
                }
            }
        }
        if self.pending.is_none() {
            return;
        }
        let results: Vec<_> = self.worker().1.try_iter().collect();
        for (path, thumb) in results {
            if self.pending.as_ref() == Some(&path) {
                self.pending = None;
            }
            if self.cache.len() >= PREVIEW_CACHE {
                self.cache.clear();
            }
            let entry = thumb.map(|t| {
                let tex = t.image.map(|img| {
                    ctx.load_texture(
                        format!("preview:{}", path.display()),
                        img,
                        egui::TextureOptions::LINEAR,
                    )
                });
                (tex, t.lines)
            });
            self.cache.insert(path, entry);
        }
        if self.pending.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    /// The preview column: the image fitted into a framed `size` box, the
    /// caption on the last line.
    fn ui(&self, ui: &mut egui::Ui, file: &Path, size: egui::Vec2) {
        let p = theme::palette(ui);
        let caption_h = ui.text_style_height(&egui::TextStyle::Small) + 6.0;
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(size.x, (size.y - caption_h).max(60.0)),
            egui::Sense::hover(),
        );
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, p.ground);
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.0, p.rule),
            egui::StrokeKind::Inside,
        );
        let centre_text = |text: &str, color| {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(10.0),
                color,
            );
        };
        let caption = |ui: &mut egui::Ui, text: &str, color| {
            ui.label(egui::RichText::new(text).small().color(color));
        };
        match self.cache.get(file) {
            Some(Ok((tex, lines))) => {
                if let Some(tex) = tex {
                    let img = tex.size_vec2();
                    let inner = rect.shrink(6.0);
                    let scale = (inner.width() / img.x).min(inner.height() / img.y);
                    painter.image(
                        tex.id(),
                        egui::Rect::from_center_size(rect.center(), img * scale),
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                } else {
                    centre_text("NO IMAGE", p.dim);
                }
                caption(ui, &lines.join("  "), p.dim);
            }
            Some(Err(err)) => {
                centre_text("NO PREVIEW", p.dim);
                caption(ui, err, p.error);
            }
            None => centre_text("DECODING...", p.dim),
        }
    }
}

/// "Load" chooser: images and `.pixrupt` files, with a preview of the file
/// under the cursor. Render with [`FilePicker::show`].
pub struct FilePicker {
    open: bool,
    browser: Browser,
    preview: Preview,
}

impl FilePicker {
    /// Create a closed picker rooted at [`default_dir`].
    pub fn new() -> Self {
        Self {
            open: false,
            browser: Browser::new(false),
            preview: Preview::default(),
        }
    }

    /// Show the picker, re-reading the last-browsed directory.
    pub fn open(&mut self) {
        if !self.open {
            self.browser.reload();
        }
        self.open = true;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Render the picker for this frame if open, and return the chosen file
    /// on the frame it is picked (Enter, or a click on the current row).
    pub fn show(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
        if !self.open {
            return None;
        }
        let action = ctx.input_mut(|i| self.keys(i));
        let height = list_height(ctx, 200.0, 300.0);
        let file = self.browser.current_file().map(Path::to_path_buf);
        self.preview.update(ctx, file.as_deref());
        let (picked, close) = modal(ctx, "pixrupt_load", "/LOAD", LOAD_W, |ui| {
            let picked = ui
                .horizontal_top(|ui| {
                    // Fixed panel: the list takes the full width until the
                    // cursor is on a file, then makes room for the preview.
                    let list_w = if file.is_some() {
                        LIST_W
                    } else {
                        ui.available_width()
                    };
                    let list = ui.vertical(|ui| {
                        ui.set_width(list_w);
                        self.browser.list_ui(ui, height)
                    });
                    if let Some(f) = &file {
                        let size = egui::vec2(ui.available_width(), list.response.rect.height());
                        ui.vertical(|ui| self.preview.ui(ui, f, size));
                    }
                    list.inner
                })
                .inner;
            let filter = format!("FILTER: {}_", self.browser.filter);
            footer(
                ui,
                "[↑↓] MOVE  [ENTER] OPEN  [BKSP] UP  [ESC] CLOSE",
                |ui| {
                    ui.label(filter);
                },
            );
            picked
        });
        let chosen = match action {
            Some(Action::Pick(p)) => Some(p),
            Some(Action::Close) => {
                self.open = false;
                None
            }
            None => picked,
        };
        if chosen.is_some() || close {
            self.open = false;
        }
        chosen
    }

    /// Keyboard: navigation, Enter, Backspace, Esc, and typed filter text.
    fn keys(&mut self, i: &mut egui::InputState) -> Option<Action> {
        let b = &mut self.browser;
        b.nav_keys(i);
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            if b.filter.is_empty() {
                return Some(Action::Close);
            }
            b.filter.clear();
            b.reset_cursor();
        }
        if i.consume_key(Modifiers::NONE, Key::Backspace) {
            if b.filter.pop().is_none() {
                b.up();
            } else {
                b.reset_cursor();
            }
        }
        if i.consume_key(Modifiers::NONE, Key::Enter) {
            if let Some(path) = b.activate() {
                return Some(Action::Pick(path));
            }
        }
        // Typed text filters; j/k move while the filter is empty.
        let mut typed = String::new();
        i.events.retain(|e| match e {
            egui::Event::Text(t) => {
                typed.push_str(t);
                false
            }
            _ => true,
        });
        for c in typed.chars().filter(|c| !c.is_control()) {
            match c {
                'j' if b.filter.is_empty() => b.move_cursor(1),
                'k' if b.filter.is_empty() => b.move_cursor(-1),
                _ => {
                    b.filter.push(c);
                    b.reset_cursor();
                }
            }
        }
        None
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Zone {
    List,
    Name,
}

/// "Save" dialog: browse to a directory and type a file name. The file
/// extension chooses the output format (the caller decides which extensions
/// it can encode). Render with [`SaveDialog::show`].
pub struct SaveDialog {
    open: bool,
    browser: Browser,
    /// Editable output file name.
    filename: String,
    /// Extension appended when the typed name has none (e.g. the source image's
    /// extension). No leading dot.
    fallback_ext: String,
    zone: Zone,
}

impl SaveDialog {
    /// Create a closed dialog rooted at [`default_dir`].
    pub fn new() -> Self {
        Self {
            open: false,
            browser: Browser::new(true),
            filename: String::new(),
            fallback_ext: "png".to_string(),
            zone: Zone::Name,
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
        match start_dir {
            Some(dir) => self.browser.set_dir(dir),
            None => self.browser.reload(),
        }
        self.zone = Zone::Name;
        self.open = true;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Render the dialog for this frame if open. Returns the chosen output path
    /// (directory + file name) on the frame it is saved (Enter in the name
    /// field or `[SAVE]`); the name keeps whatever extension the user typed,
    /// or gets `fallback_ext` appended if it has none.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
        if !self.open {
            return None;
        }
        let mut close = ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Tab) {
                self.zone = match self.zone {
                    Zone::List => Zone::Name,
                    Zone::Name => Zone::List,
                };
            }
            if self.zone == Zone::List {
                self.browser.nav_keys(i);
                if i.consume_key(Modifiers::NONE, Key::Enter) {
                    self.browser.activate();
                }
                if i.consume_key(Modifiers::NONE, Key::Backspace) {
                    self.browser.up();
                }
            }
            i.consume_key(Modifiers::NONE, Key::Escape)
        });
        let height = list_height(ctx, 260.0, 300.0);
        let (save, x) = modal(ctx, "pixrupt_save", "/SAVE", 520.0, |ui| {
            let before = self.browser.cursor;
            self.browser.list_ui(ui, height);
            if ui.input(|i| i.pointer.any_click()) && self.browser.cursor != before {
                self.zone = Zone::List;
            }
            let mut save = false;
            let can_save = !self.filename.trim().is_empty();
            ui.horizontal(|ui| {
                ui.label("NAME:");
                let te = ui.add(
                    egui::TextEdit::singleline(&mut self.filename)
                        .desired_width(ui.available_width() - 70.0),
                );
                if te.clicked() {
                    self.zone = Zone::Name;
                }
                if self.zone == Zone::Name && !te.has_focus() && !te.lost_focus() {
                    te.request_focus();
                } else if self.zone == Zone::List && te.has_focus() {
                    te.surrender_focus();
                }
                if te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && can_save {
                    save = true;
                }
                ui.add_enabled_ui(can_save, |ui| {
                    if theme::solid_button(ui, "[SAVE]").clicked() {
                        save = true;
                    }
                });
            });

            let zone = match self.zone {
                Zone::List => "[TAB] NAME  [↑↓] MOVE  [ENTER] OPEN  [BKSP] UP  [ESC] CLOSE",
                Zone::Name => "[TAB] LIST  [ENTER] SAVE  [ESC] CLOSE",
            };
            footer(ui, "EXT SETS FORMAT", |ui| hints(ui, zone));
            save
        });
        close |= x;
        if save {
            self.open = false;
            let mut name = self.filename.trim().to_string();
            // Keep the user's extension; only append the fallback if none typed.
            if Path::new(&name).extension().is_none() {
                name.push('.');
                name.push_str(&self.fallback_ext);
            }
            return Some(self.browser.dir.join(name));
        }
        if close {
            self.open = false;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    /// A fresh temp dir with two images, a text file and a sub-directory.
    fn fixture(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pixrupt-picker-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for f in ["a.png", "b.jpg", "notes.txt"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        dir
    }

    fn names(b: &Browser) -> Vec<&str> {
        b.visible()
            .iter()
            .map(|&i| b.entries[i].name.as_str())
            .collect()
    }

    #[test]
    fn lists_dirs_then_known_files() {
        let dir = fixture("list");
        let mut b = Browser::new(false);
        b.set_dir(dir.clone());
        assert_eq!(names(&b), ["../", "sub/", "a.png", "b.jpg"]);
        b.filter = "JP".into();
        assert_eq!(names(&b), ["../", "b.jpg"]);
        let mut s = Browser::new(true);
        s.set_dir(dir.clone());
        assert_eq!(names(&s), ["../", "sub/"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn preview_decodes_dims_and_thumbnail() {
        let dir = fixture("thumb");
        let path = dir.join("wide.png");
        image::RgbaImage::new(600, 300).save(&path).unwrap();
        let t = decode_thumb(&path).unwrap();
        assert_eq!(t.lines, ["600 x 300 PNG"]);
        assert_eq!(
            t.image.unwrap().size,
            [600, 300],
            "small images keep their size"
        );
        image::RgbaImage::new(2048, 1024).save(&path).unwrap();
        let t = decode_thumb(&path).unwrap();
        let e = PREVIEW_EDGE as usize;
        assert_eq!(t.image.unwrap().size, [e, e / 2]);
        assert!(
            decode_thumb(&dir.join("a.png")).is_err(),
            "junk bytes must not decode"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn human_sizes() {
        assert_eq!(human_size(512), "512B");
        assert_eq!(human_size(4096), "4.0K");
        assert_eq!(human_size(640 * 1024), "640K");
        assert_eq!(human_size(1_258_291), "1.2M");
    }

    /// Fonts go in one frame before the dialog draws (bold family).
    fn harness<S>(
        mut app: impl FnMut(&egui::Context, &mut S) + 'static,
        state: S,
    ) -> Harness<'static, S> {
        let mut ready = false;
        let mut h = Harness::new_state(
            move |ctx, s: &mut S| {
                if !ready {
                    theme::install_fonts(ctx);
                    theme::apply(ctx);
                    ready = true;
                    return;
                }
                app(ctx, s);
            },
            state,
        );
        h.run();
        h
    }

    #[test]
    fn typing_filters_and_enter_picks() {
        let dir = fixture("pick");
        let mut picker = FilePicker::new();
        picker.browser.dir = dir.clone();
        picker.open();
        let mut h = harness(
            |ctx, s: &mut (FilePicker, Option<PathBuf>)| {
                if let Some(p) = s.0.show(ctx) {
                    s.1 = Some(p);
                }
            },
            (picker, None),
        );
        h.input_mut().events.push(egui::Event::Text("b.".into()));
        h.run();
        h.press_key(Key::Enter);
        h.run();
        assert_eq!(h.state().1.as_deref(), Some(dir.join("b.jpg").as_path()));
        assert!(!h.state().0.is_open());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn escape_clears_filter_then_closes() {
        let dir = fixture("esc");
        let mut picker = FilePicker::new();
        picker.browser.dir = dir.clone();
        picker.open();
        let mut h = harness(
            |ctx, p: &mut FilePicker| {
                p.show(ctx);
            },
            picker,
        );
        h.input_mut().events.push(egui::Event::Text("zz".into()));
        h.run();
        h.press_key(Key::Escape);
        h.run();
        assert!(h.state().is_open());
        assert!(h.state().browser.filter.is_empty());
        h.press_key(Key::Escape);
        h.run();
        assert!(!h.state().is_open());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_enter_appends_fallback_ext() {
        let dir = fixture("save");
        let mut dialog = SaveDialog::new();
        dialog.open("out".into(), "png".into(), Some(dir.clone()));
        let mut h = harness(
            |ctx, s: &mut (SaveDialog, Option<PathBuf>)| {
                if let Some(p) = s.0.show(ctx) {
                    s.1 = Some(p);
                }
            },
            (dialog, None),
        );
        h.run();
        h.press_key(Key::Enter);
        h.run();
        assert_eq!(h.state().1.as_deref(), Some(dir.join("out.png").as_path()));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
