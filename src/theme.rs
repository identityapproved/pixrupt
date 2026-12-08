//! Look and feel: the bundled monospace font, the light/dark palettes, the
//! egui `Visuals` built from them, and the small text-mode widgets the panels
//! use (`[ ]`/`[*]` toggle rows, `[+]`/`[-]` groups, `/HEADER` titles, solid
//! buttons, dashed panel rules).
//!
//! A palette is plain data, so another theme is one more `Palette` const.

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, CornerRadius, FontFamily, FontId, Response, Sense, Shadow, Stroke, TextStyle, Theme,
    Ui, WidgetInfo, WidgetType,
};

/// Every colour role the UI paints with.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    /// Canvas surround, slider rails, text fields.
    pub ground: Color32,
    /// Side and top panels.
    pub panel: Color32,
    /// Body text.
    pub ink: Color32,
    /// Group titles, subtitles, hints.
    pub dim: Color32,
    /// Separators, dashed panel edges, widget outlines.
    pub rule: Color32,
    /// The one signal colour: `[*]` marks, focus, selection.
    pub accent: Color32,
    /// Solid (primary) button fill and its text.
    pub solid_bg: Color32,
    pub solid_fg: Color32,
    /// Error text; darker than `accent` on light grounds for legibility.
    pub error: Color32,
}

pub const LIGHT: Palette = Palette {
    ground: Color32::from_rgb(0xF4, 0xF4, 0xF1),
    panel: Color32::from_rgb(0xED, 0xED, 0xEA),
    ink: Color32::from_rgb(0x14, 0x14, 0x14),
    dim: Color32::from_rgb(0x6E, 0x6E, 0x6A),
    rule: Color32::from_rgb(0x9A, 0x9A, 0x96),
    accent: Color32::from_rgb(0xFF, 0x2D, 0x2D),
    solid_bg: Color32::from_rgb(0x14, 0x14, 0x14),
    solid_fg: Color32::from_rgb(0xF4, 0xF4, 0xF1),
    error: Color32::from_rgb(0xC4, 0x1E, 0x1E),
};

pub const DARK: Palette = Palette {
    ground: Color32::from_rgb(0x12, 0x12, 0x12),
    panel: Color32::from_rgb(0x1A, 0x1A, 0x1A),
    ink: Color32::from_rgb(0xED, 0xED, 0xEA),
    dim: Color32::from_rgb(0x8E, 0x8E, 0x8A),
    rule: Color32::from_rgb(0x5A, 0x5A, 0x56),
    accent: Color32::from_rgb(0xFF, 0x2D, 0x2D),
    solid_bg: Color32::from_rgb(0xED, 0xED, 0xEA),
    solid_fg: Color32::from_rgb(0x12, 0x12, 0x12),
    error: Color32::from_rgb(0xFF, 0x4D, 0x4D),
};

/// Font family name for the bold face (headers, solid buttons, wordmark).
const BOLD: &str = "pixrupt-bold";

/// The palette matching the visuals `ui` is drawn with.
pub fn palette(ui: &Ui) -> &'static Palette {
    if ui.visuals().dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

/// Bold font at `size` points.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

/// Register the bundled Iosevka Term subset as the primary face for every
/// family. egui's default fonts stay behind it as fallbacks (emoji, glyphs
/// outside the subset).
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let regular = "iosevka-term".to_owned();
    let bold_face = "iosevka-term-bold".to_owned();
    fonts.font_data.insert(
        regular.clone(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/IosevkaTerm-Regular.ttf"))
            .into(),
    );
    fonts.font_data.insert(
        bold_face.clone(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/IosevkaTerm-Bold.ttf")).into(),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        if let Some(list) = fonts.families.get_mut(&family) {
            list.insert(0, regular.clone());
        }
    }
    let mut bold_list = vec![bold_face, regular];
    bold_list.extend(
        fonts
            .families
            .get(&FontFamily::Proportional)
            .into_iter()
            .flatten()
            .skip(1)
            .cloned(),
    );
    fonts
        .families
        .insert(FontFamily::Name(BOLD.into()), bold_list);
    ctx.set_fonts(fonts);
}

/// egui visuals for `p`: square corners, no shadows, palette colours.
pub fn visuals(p: &Palette, dark: bool) -> egui::Visuals {
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.extreme_bg_color = p.ground;
    v.faint_bg_color = p.ground;
    v.code_bg_color = p.ground;
    v.hyperlink_color = p.ink;
    v.warn_fg_color = p.accent;
    v.error_fg_color = p.error;
    v.window_stroke = Stroke::new(1.0, p.rule);
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, p.accent);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.panel;
    w.noninteractive.weak_bg_fill = p.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.rule);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.ink);
    w.inactive.bg_fill = p.rule;
    w.inactive.weak_bg_fill = p.ground;
    w.inactive.bg_stroke = Stroke::new(1.0, p.rule);
    w.inactive.fg_stroke = Stroke::new(1.0, p.ink);
    w.hovered.bg_fill = p.ink;
    w.hovered.weak_bg_fill = p.ground;
    w.hovered.bg_stroke = Stroke::new(1.0, p.ink);
    w.hovered.fg_stroke = Stroke::new(1.0, p.ink);
    w.active.bg_fill = p.accent;
    w.active.weak_bg_fill = p.ground;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.active.fg_stroke = Stroke::new(1.0, p.ink);
    w.open = w.hovered;
    for wv in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        wv.corner_radius = CornerRadius::ZERO;
        wv.expansion = 0.0;
    }
    v
}

/// Install both palettes and the text sizes; the window follows the system
/// theme until the user flips it.
pub fn apply(ctx: &egui::Context) {
    ctx.set_visuals_of(Theme::Light, visuals(&LIGHT, false));
    ctx.set_visuals_of(Theme::Dark, visuals(&DARK, true));
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(10.0)),
            (TextStyle::Body, FontId::proportional(13.0)),
            (TextStyle::Button, FontId::proportional(13.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
            (TextStyle::Heading, bold(15.0)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 5.0);
        s.spacing.button_padding = egui::vec2(6.0, 3.0);
    });
    ctx.set_theme(egui::ThemePreference::System);
}

/// Lay out `parts` (text, colour) as one line in the body font.
fn line(ui: &Ui, parts: &[(&str, Color32)]) -> std::sync::Arc<egui::Galley> {
    let font = TextStyle::Body.resolve(ui.style());
    let mut job = LayoutJob::default();
    for (text, color) in parts {
        job.append(text, 0.0, TextFormat::simple(font.clone(), *color));
    }
    ui.fonts(|f| f.layout_job(job))
}

/// A full-width clickable text row: `left` drawn from the left edge, `right`
/// right-aligned. Hover tints the row with the ground colour. `info` is what
/// accessibility (and kittest) sees instead of the decorated text.
fn text_row(
    ui: &mut Ui,
    left: &[(&str, Color32)],
    right: &[(&str, Color32)],
    info: WidgetInfo,
) -> Response {
    let p = palette(ui);
    let left = line(ui, left);
    let right = line(ui, right);
    let h = left.size().y.max(right.size().y);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::click());
    resp.widget_info(|| info.clone());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if resp.hovered() {
            painter.rect_filled(rect.expand2(egui::vec2(2.0, 1.0)), 0.0, p.ground);
        }
        let rw = right.size().x;
        painter.galley(rect.left_top(), left, p.ink);
        painter.galley(egui::pos2(rect.right() - rw, rect.top()), right, p.ink);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Terminal slider: a dashed rule with one block cursor at the value, and a
/// number box on the right for typing. Click or drag anywhere on the rule;
/// Left/Right (1% of the range, or `step`) and Home/End while focused.
pub fn rule_slider(
    ui: &mut Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: Option<f32>,
    label: &str,
) -> Response {
    let p = palette(ui);
    let (min, max) = (*range.start(), *range.end());
    let span = (max - min).max(f32::EPSILON);
    let snap = |v: f32| match step {
        Some(s) if s > 0.0 => (min + ((v - min) / s).round() * s).clamp(min, max),
        _ => v.clamp(min, max),
    };
    let old = *value;
    let mut resp = ui
        .horizontal(|ui| {
            let h = ui.text_style_height(&TextStyle::Body);
            let w = (ui.available_width() - 64.0).max(80.0);
            let cell = 7.0;
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), Sense::click_and_drag());
            // Focus on click so the arrows can fine-tune right after.
            if resp.clicked() || resp.drag_started() {
                resp.request_focus();
            }
            if let Some(pos) = resp.interact_pointer_pos() {
                let t =
                    ((pos.x - rect.left() - cell / 2.0) / (rect.width() - cell)).clamp(0.0, 1.0);
                *value = snap(min + t * span);
            }
            if resp.has_focus() {
                // Keep arrows on the slider instead of moving focus.
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        resp.id,
                        egui::EventFilter {
                            horizontal_arrows: true,
                            ..Default::default()
                        },
                    )
                });
                let inc = step.unwrap_or(span / 100.0);
                ui.input(|i| {
                    if i.key_pressed(egui::Key::ArrowRight) {
                        *value = snap(*value + inc);
                    }
                    if i.key_pressed(egui::Key::ArrowLeft) {
                        *value = snap(*value - inc);
                    }
                    if i.key_pressed(egui::Key::Home) {
                        *value = min;
                    }
                    if i.key_pressed(egui::Key::End) {
                        *value = max;
                    }
                });
            }
            if ui.is_rect_visible(rect) {
                let painter = ui.painter();
                let y = rect.center().y;
                painter.extend(egui::Shape::dashed_line(
                    &[egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                    Stroke::new(1.0, p.rule),
                    3.0,
                    3.0,
                ));
                let t = ((*value - min) / span).clamp(0.0, 1.0);
                let x = rect.left() + t * (rect.width() - cell);
                let lit = resp.hovered() || resp.dragged() || resp.has_focus();
                painter.rect_filled(
                    egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(cell, h)),
                    0.0,
                    if lit { p.accent } else { p.ink },
                );
            }
            let mut dv = egui::DragValue::new(value)
                .range(min..=max)
                .speed(span / 200.0);
            if step == Some(1.0) {
                dv = dv.fixed_decimals(0);
            }
            ui.add(dv);
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        })
        .inner;
    if *value != old {
        resp.mark_changed();
    }
    let v = *value as f64;
    resp.widget_info(|| WidgetInfo::slider(ui.is_enabled(), v, label));
    resp
}

/// File-list row: `> name` on an inverted bar when `current`, `right`
/// (a size) right-aligned. Reports as a selectable label named `name`.
pub fn list_row(ui: &mut Ui, current: bool, name: &str, right: &str) -> Response {
    let p = palette(ui);
    let (fg, side, marker) = if current {
        (p.solid_fg, p.solid_fg, "> ")
    } else {
        (p.ink, p.dim, "  ")
    };
    let right = line(ui, &[(right, side)]);
    // One line, cut with an ellipsis before the size column.
    let font = TextStyle::Body.resolve(ui.style());
    let mut job = LayoutJob::default();
    job.append(marker, 0.0, TextFormat::simple(font.clone(), fg));
    job.append(name, 0.0, TextFormat::simple(font, fg));
    job.wrap = egui::text::TextWrapping {
        max_width: (ui.available_width() - right.size().x - 12.0).max(40.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let left = ui.fonts(|f| f.layout_job(job));
    let h = left.size().y.max(right.size().y);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::click());
    resp.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), current, name)
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bar = rect.expand2(egui::vec2(0.0, 1.0));
        if current {
            painter.rect_filled(bar, 0.0, p.solid_bg);
        } else if resp.hovered() {
            painter.rect_filled(bar, 0.0, p.ground);
        }
        painter.galley(rect.left_top(), left, fg);
        let rw = right.size().x;
        painter.galley(egui::pos2(rect.right() - rw - 4.0, rect.top()), right, side);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Full-width dashed horizontal rule inside the current layout.
pub fn dashed_hr(ui: &mut Ui) {
    let rule = palette(ui).rule;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 5.0), Sense::hover());
    let y = rect.center().y;
    ui.painter().extend(egui::Shape::dashed_line(
        &[egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
        Stroke::new(1.0, rule),
        2.0,
        2.0,
    ));
}

/// Bold section title, e.g. `/EFFECTS`.
pub fn header(ui: &mut Ui, text: &str) -> Response {
    let p = palette(ui);
    ui.label(egui::RichText::new(text).font(bold(14.0)).color(p.ink))
}

/// Section title with widgets laid out right to left at the far end.
pub fn header_with(ui: &mut Ui, text: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        header(ui, text);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
}

/// `[*] LABEL` / `[ ] LABEL` checkbox row; the star is the accent colour.
/// Reports as a checkbox named `label`.
pub fn toggle_row(ui: &mut Ui, on: bool, label: &str) -> Response {
    let p = palette(ui);
    let mark = if on { "*" } else { " " };
    let info = WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), on, label);
    text_row(
        ui,
        &[
            ("[", p.ink),
            (mark, p.accent),
            ("] ", p.ink),
            (label, p.ink),
        ],
        &[],
        info,
    )
}

/// Compact clickable text such as `[CLEAR]` or `[X]`.
pub fn text_button(ui: &mut Ui, text: &str) -> Response {
    let p = palette(ui);
    ui.add(egui::Button::new(egui::RichText::new(text).color(p.ink)).frame(false))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Full-width solid button, e.g. `/EXPORT`.
pub fn solid_button(ui: &mut Ui, text: &str) -> Response {
    let p = palette(ui);
    ui.add_sized(
        [ui.available_width(), 26.0],
        egui::Button::new(egui::RichText::new(text).font(bold(13.0)).color(p.solid_fg))
            .fill(p.solid_bg)
            .stroke(Stroke::NONE),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Collapsible group: dim `TITLE` with `[+]` / `[-]` at the right edge,
/// closed by default; egui remembers the open state per `id_salt`.
pub fn group(ui: &mut Ui, id_salt: impl std::hash::Hash, title: &str, body: impl FnOnce(&mut Ui)) {
    let dim = palette(ui).dim;
    collapsible(ui, id_salt, title, dim, false, body);
}

/// Stack entry: like [`group`] but an ink title, open by default, and an
/// indented body.
pub fn entry(ui: &mut Ui, id_salt: impl std::hash::Hash, title: &str, body: impl FnOnce(&mut Ui)) {
    let ink = palette(ui).ink;
    collapsible(ui, id_salt, title, ink, true, |ui| {
        ui.indent("entry_body", body);
    });
}

fn collapsible(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    title: &str,
    color: Color32,
    default_open: bool,
    body: impl FnOnce(&mut Ui),
) {
    let id = ui.make_persistent_id(id_salt);
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        id,
        default_open,
    );
    let marker = if state.is_open() { "[-]" } else { "[+]" };
    let info = WidgetInfo::labeled(WidgetType::CollapsingHeader, ui.is_enabled(), title);
    if text_row(ui, &[(title, color)], &[(marker, color)], info).clicked() {
        state.toggle(ui);
    }
    state.store(ui.ctx());
    if state.is_open() {
        body(ui);
    }
}

/// The palette matching the context's current theme.
pub fn palette_of(ctx: &egui::Context) -> &'static Palette {
    if ctx.style().visuals.dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

/// Dashed rule from `a` to `b`, painted on the background layer (after the
/// panels, so it sits on their edge).
pub fn dashed_rule(ctx: &egui::Context, a: egui::Pos2, b: egui::Pos2) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    painter.extend(egui::Shape::dashed_line(
        &[a, b],
        Stroke::new(1.0, palette_of(ctx).rule),
        2.0,
        2.0,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clicking the rule's centre lands mid-range; Right then steps 1%.
    #[test]
    fn rule_slider_click_and_keys() {
        use egui_kittest::kittest::Queryable;
        let mut ready = false;
        let mut h = egui_kittest::Harness::new_ui_state(
            move |ui, v: &mut f32| {
                if !ready {
                    install_fonts(ui.ctx());
                    apply(ui.ctx());
                    ready = true;
                    return;
                }
                rule_slider(ui, v, 0.0..=100.0, None, "AMOUNT");
            },
            10.0_f32,
        );
        h.run();
        // A real press/release: kittest's click() is an accesskit action
        // without a pointer position.
        let r = h.get_by_label("AMOUNT").bounding_box().unwrap();
        let pos = egui::pos2(((r.x0 + r.x1) / 2.0) as f32, ((r.y0 + r.y1) / 2.0) as f32);
        for pressed in [true, false] {
            let ev = &mut h.input_mut().events;
            ev.push(egui::Event::PointerMoved(pos));
            ev.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.run();
        }
        let mid = *h.state();
        assert!((mid - 50.0).abs() < 3.0, "centre click gave {mid}");
        h.press_key(egui::Key::ArrowRight);
        h.run();
        assert!((*h.state() - (mid + 1.0)).abs() < 1e-3);
    }

    /// WCAG relative luminance of an sRGB colour.
    fn luminance(c: Color32) -> f64 {
        let lin = |v: u8| {
            let s = v as f64 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// Body text and solid buttons clear WCAG AAA (7:1); the accent mark,
    /// dim text and errors clear the 3:1 / 4.5:1 floors on both grounds.
    #[test]
    fn palettes_have_contrast() {
        for (name, p) in [("light", LIGHT), ("dark", DARK)] {
            for bg in [p.ground, p.panel] {
                assert!(contrast(p.ink, bg) >= 7.0, "{name}: ink");
                assert!(contrast(p.dim, bg) >= 3.0, "{name}: dim");
                assert!(contrast(p.accent, bg) >= 3.0, "{name}: accent");
                assert!(contrast(p.error, bg) >= 4.5, "{name}: error");
            }
            assert!(contrast(p.solid_fg, p.solid_bg) >= 7.0, "{name}: solid");
        }
    }
}
