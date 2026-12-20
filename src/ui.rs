use crate::theme::{body, mix, mono, motion, p, title};
use chrono::{DateTime, Local};
use eframe::egui::epaint::{Mesh, PathShape, Shadow};
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{self, Color32, CornerRadius, FontId, IconData, Id, Margin, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextFormat, Vec2, WidgetInfo, WidgetType};
use std::f32::consts::{PI, TAU};

pub fn icon(size: u32) -> IconData {
    IconData { rgba: crate::radar::radar_rgba(size), width: size, height: size }
}

pub fn good() -> Color32 {
    p().b
}

pub fn info() -> Color32 {
    p().a2
}

pub fn warn() -> Color32 {
    p().c2
}

pub fn bad() -> Color32 {
    p().c
}

pub fn muted() -> Color32 {
    p().fg3
}

pub fn style(ctx: &egui::Context) {
    let c = p();
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = mix(c.panel, c.bg, 0.2);
    v.window_stroke = Stroke::new(1.0_f32, c.a.gamma_multiply(0.4));
    v.window_corner_radius = CornerRadius::same(20);
    v.menu_corner_radius = CornerRadius::same(14);
    v.window_shadow = Shadow { offset: [0, 14], blur: 36, spread: 0, color: Color32::from_black_alpha(150) };
    v.popup_shadow = Shadow { offset: [0, 8], blur: 20, spread: 0, color: Color32::from_black_alpha(130) };
    v.extreme_bg_color = mix(c.bg, c.panel, 0.4);
    v.faint_bg_color = c.panel;
    v.code_bg_color = c.panel;
    v.override_text_color = Some(c.fg);
    v.selection.bg_fill = c.a.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0_f32, c.a);
    v.hyperlink_color = c.b;
    v.warn_fg_color = c.c2;
    v.error_fg_color = c.c;
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.text_cursor.stroke = Stroke::new(2.0_f32, c.a);
    let r = CornerRadius::same(18);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, c.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, c.fg2);
    w.noninteractive.corner_radius = r;
    w.inactive.bg_fill = c.line;
    w.inactive.weak_bg_fill = Color32::TRANSPARENT;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, c.line2);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, c.fg);
    w.inactive.corner_radius = r;
    w.hovered.bg_fill = c.a;
    w.hovered.weak_bg_fill = c.a.gamma_multiply(0.16);
    w.hovered.bg_stroke = Stroke::new(1.0_f32, c.a.gamma_multiply(0.8));
    w.hovered.fg_stroke = Stroke::new(1.5_f32, c.fg);
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;
    w.active.bg_fill = c.a;
    w.active.weak_bg_fill = c.a.gamma_multiply(0.28);
    w.active.bg_stroke = Stroke::new(1.0_f32, c.a);
    w.active.fg_stroke = Stroke::new(1.5_f32, c.fg);
    w.active.corner_radius = r;
    w.active.expansion = 0.0;
    w.open.weak_bg_fill = c.a.gamma_multiply(0.2);
    w.open.bg_stroke = Stroke::new(1.0_f32, c.a);
    w.open.corner_radius = r;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        use egui::TextStyle;
        s.text_styles.insert(TextStyle::Body, body(15.0));
        s.text_styles.insert(TextStyle::Button, body(15.0));
        s.text_styles.insert(TextStyle::Small, body(13.0));
        s.text_styles.insert(TextStyle::Monospace, mono(12.0));
        s.text_styles.insert(TextStyle::Heading, title(16.0));
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(12.0, 5.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.slider_rail_height = 4.0;
        s.spacing.menu_margin = Margin::same(8);
        s.interaction.selectable_labels = false;
    });
}

pub fn ago(t: DateTime<Local>) -> String {
    let s = (Local::now() - t).num_seconds().max(0);
    match s {
        0..=44 => "just now".into(),
        45..=5399 => format!("{} min ago", (s + 30) / 60),
        5400..=86_399 => format!("{} h ago", (s + 1800) / 3600),
        _ => format!("{} d ago", s / 86_400),
    }
}

pub fn time12(t: DateTime<Local>) -> String {
    t.format("%-I:%M %p").to_string()
}

pub fn clock(t: DateTime<Local>) -> String {
    if t.date_naive() == Local::now().date_naive() {
        time12(t)
    } else {
        t.format("%b %-d %-I:%M %p").to_string()
    }
}

pub fn mmss(secs: i64) -> String {
    let s = secs.max(0);
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn now(ctx: &egui::Context) -> f64 {
    ctx.input(|i| i.time)
}

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(4)
}

pub fn since(ctx: &egui::Context, t0: f64, secs: f32) -> f32 {
    if !motion() {
        return 1.0;
    }
    ease(((now(ctx) - t0) as f32 / secs).clamp(0.0, 1.0))
}

pub fn appear(ctx: &egui::Context, id: Id, secs: f32) -> f32 {
    if !motion() {
        return 1.0;
    }
    let t = now(ctx);
    let t0 = ctx.data_mut(|d| {
        let e = d.get_temp_mut_or_insert_with(id, || (t, t));
        if t - e.1 > 0.4 {
            e.0 = t;
        }
        e.1 = t;
        e.0
    });
    ease(((t - t0) as f32 / secs).clamp(0.0, 1.0))
}

pub fn layout(text: &str, font: FontId, color: Color32, spacing: f32, width: f32, rows: usize) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(text, 0.0, TextFormat { font_id: font, color, extra_letter_spacing: spacing, ..Default::default() });
    job.wrap = TextWrapping { max_width: width.max(1.0), max_rows: if rows == 0 { usize::MAX } else { rows }, break_anywhere: rows == 1, overflow_character: Some('…') };
    job
}

pub fn line(ui: &mut egui::Ui, shown: &str, a11y: &str, font: FontId, color: Color32, spacing: f32) -> Response {
    let width = ui.available_width();
    let galley = ui.fonts(|f| f.layout_job(layout(shown, font, color, spacing, width, 1)));
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::hover());
    let elided = galley.elided;
    ui.painter().galley(rect.min, galley, color);
    let label = a11y.to_owned();
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &label));
    if elided {
        resp.on_hover_text(a11y)
    } else {
        resp
    }
}

pub fn caps(ui: &mut egui::Ui, text: &str, size: f32, color: Color32) -> Response {
    line(ui, &text.to_uppercase(), text, title(size), color, size * 0.12)
}

pub fn monoline(ui: &mut egui::Ui, text: &str, size: f32, color: Color32) -> Response {
    line(ui, &text.to_uppercase(), text, mono(size), color, size * 0.06)
}

pub fn text(ui: &mut egui::Ui, text: &str, size: f32, color: Color32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(text).font(body(size)).color(color)).wrap())
}

pub fn clamp(ui: &mut egui::Ui, text: &str, font: FontId, color: Color32, rows: usize) -> Response {
    let galley = ui.fonts(|f| f.layout_job(layout(text, font, color, 0.0, ui.available_width(), rows)));
    let elided = galley.elided;
    let resp = ui.add(egui::Label::new(galley));
    if elided {
        resp.on_hover_text(text)
    } else {
        resp
    }
}

pub fn jp_label(ui: &mut egui::Ui, text: &str, size: f32, color: Color32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(text).font(crate::theme::jp(size)).color(color)).extend())
}

#[derive(Clone, Copy, PartialEq)]
pub enum Pill {
    Primary,
    Outline,
    Ghost,
    Danger,
}

pub fn pill(ui: &mut egui::Ui, label: &str, kind: Pill, h: f32) -> Response {
    pill_ex(ui, label, kind, h, true, None)
}

pub fn pill_ex(ui: &mut egui::Ui, label: &str, kind: Pill, h: f32, enabled: bool, width: Option<f32>) -> Response {
    let c = p();
    let size = if h >= 40.0 {
        12.0
    } else if h >= 30.0 {
        11.0
    } else {
        10.0
    };
    let pad = (h * 0.42).clamp(10.0, 18.0);
    let text_color = match kind {
        Pill::Primary => c.bg,
        Pill::Danger => c.c2,
        Pill::Ghost => c.fg2,
        _ => c.fg,
    };
    let max_w = width.unwrap_or_else(|| ui.available_width()).max(h) - pad * 2.0;
    let shown = match label.strip_suffix("...") {
        Some(s) => s.to_uppercase() + "…",
        None => label.to_uppercase(),
    };
    let galley = ui.fonts(|f| f.layout_job(layout(&shown, title(size), text_color, size * 0.12, max_w, 1)));
    let w = width.unwrap_or(galley.size().x + pad * 2.0).max(h);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), sense);
    let label_owned = label.to_owned();
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, &label_owned));
    if ui.is_rect_visible(rect) {
        let hot = enabled && resp.hovered();
        let down = enabled && resp.is_pointer_button_down_on();
        let r = rect.translate(Vec2::new(0.0, if down { 1.0 } else if hot { -1.0 } else { 0.0 }));
        let mut painter = ui.painter().clone();
        if !enabled {
            painter.multiply_opacity(0.4);
        }
        let round = CornerRadius::same((h / 2.0).min(127.0) as u8);
        match kind {
            Pill::Primary => {
                if enabled {
                    painter.add(Shadow { offset: [0, 0], blur: 16, spread: 0, color: c.a.gamma_multiply(if hot { 0.55 } else { 0.35 }) }.as_shape(r, round));
                }
                painter.rect_filled(r, round, if hot { mix(c.a, c.fg, 0.15) } else { c.a });
            }
            Pill::Outline => {
                painter.rect_filled(r, round, c.a.gamma_multiply(if hot { 0.18 } else { 0.0 }));
                painter.rect_stroke(r, round, Stroke::new(1.0_f32, c.a), StrokeKind::Inside);
            }
            Pill::Ghost => {
                painter.rect_filled(r, round, c.fg.gamma_multiply(if hot { 0.08 } else { 0.0 }));
                painter.rect_stroke(r, round, Stroke::new(1.0_f32, if hot { c.line2 } else { c.line }), StrokeKind::Inside);
            }
            Pill::Danger => {
                painter.rect_filled(r, round, c.c.gamma_multiply(if hot { 0.16 } else { 0.0 }));
                painter.rect_stroke(r, round, Stroke::new(1.0_f32, c.c.gamma_multiply(0.6)), StrokeKind::Inside);
            }        }
        let pos = r.center() - galley.size() / 2.0;
        painter.galley(pos, galley, text_color);
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Glyph {
    Orb,
    Pin,
    Gear,
    Close,
    Minimize,
}

pub fn icon_btn(ui: &mut egui::Ui, glyph: Glyph, a11y: &str, active: bool, size: f32) -> Response {
    let c = p();
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let label = a11y.to_owned();
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, active, &label));
    if ui.is_rect_visible(rect) {
        let hot = resp.hovered();
        let down = resp.is_pointer_button_down_on();
        let painter = ui.painter();
        let ctr = rect.center() + Vec2::new(0.0, if down { 1.0 } else if hot { -1.0 } else { 0.0 });
        let rad = size / 2.0 - 0.5;
        if active {
            painter.circle_filled(ctr, rad, c.a.gamma_multiply(0.16));
        } else if hot {
            painter.circle_filled(ctr, rad, c.fg.gamma_multiply(0.06));
        }
        painter.circle_stroke(ctr, rad, Stroke::new(1.0_f32, if active { c.a.gamma_multiply(0.7) } else if hot { c.line2 } else { c.line }));
        let col = if active { c.a } else if hot { c.fg } else { c.fg2 };
        let s = size / 36.0;
        let st = Stroke::new(1.7 * s.max(0.8), col);
        let pt = |x: f32, y: f32| ctr + Vec2::new((x - 12.0) * 0.75 * s, (y - 12.0) * 0.75 * s);
        match glyph {
            Glyph::Orb => {
                let r = 11.0 * s;
                glow(painter, ctr, r * 2.0, c.a.gamma_multiply(0.35));
                half_disc(painter, ctr, r, -PI / 2.0, c.a);
                half_disc(painter, ctr, r, PI / 2.0, c.b);
            }
            Glyph::Pin => {
                painter.line_segment([pt(12.0, 17.0), pt(12.0, 22.0)], st);
                painter.add(PathShape::closed_line(vec![pt(5.0, 17.0), pt(19.0, 17.0), pt(17.0, 13.0), pt(17.0, 5.0), pt(7.0, 5.0), pt(7.0, 13.0)], st));
            }
            Glyph::Gear => {
                painter.circle_stroke(pt(12.0, 12.0), 3.2 * 0.75 * s, st);
                for k in 0..8 {
                    let d = Vec2::angled(k as f32 * TAU / 8.0);
                    painter.line_segment([pt(12.0, 12.0) + d * 7.0 * 0.75 * s, pt(12.0, 12.0) + d * 9.5 * 0.75 * s], st);
                }
            }
            Glyph::Close => {
                painter.line_segment([pt(7.0, 7.0), pt(17.0, 17.0)], st);
                painter.line_segment([pt(17.0, 7.0), pt(7.0, 17.0)], st);
            }
            Glyph::Minimize => {
                painter.line_segment([pt(6.0, 12.0), pt(18.0, 12.0)], st);
            }
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn orb(ui: &mut egui::Ui, busy: bool, ok: bool) {
    let c = p();
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
    let ctr = rect.center();
    let col = if ok { c.a } else { c.c };
    let t = if motion() { now(ui.ctx()) as f32 } else { 0.0 };
    let breathe = 0.5 - 0.5 * (TAU * t / 4.0).cos();
    let painter = ui.painter();
    glow(painter, ctr, 22.0, col.gamma_multiply(0.3 + 0.1 * breathe));
    painter.circle_filled(ctr, 11.0 * (1.0 + 0.045 * breathe), mix(c.bg, col, 0.55));
    glow(painter, ctr + Vec2::new(-3.0, -4.0), 8.0, c.a2.gamma_multiply(0.5));
    dashed_ring(painter, ctr, 16.0, &[3.0, 5.0], 1.5, c.b, t * TAU / if busy { 4.0 } else { 40.0 });
}
pub fn half_disc(painter: &egui::Painter, c: Pos2, r: f32, start: f32, color: Color32) {
    let mut pts = vec![c];
    for k in 0..=24 {
        pts.push(c + Vec2::angled(start + PI * k as f32 / 24.0) * r);
    }
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

pub fn lazy_row(ui: &mut egui::Ui, key: Id, add: impl FnOnce(&mut egui::Ui)) {
    let width = ui.available_width();
    let top = ui.cursor().top();
    let clip = ui.clip_rect();
    let reach = clip.height().max(200.0);
    if let Some((w, h)) = ui.ctx().data(|d| d.get_temp::<(f32, f32)>(key)) {
        if (w - width).abs() < 0.5 && (top > clip.bottom() + reach || top + h < clip.top() - reach) {
            ui.allocate_space(Vec2::new(width, h));
            return;
        }
    }
    add(ui);
    let h = ui.cursor().top() - top - ui.spacing().item_spacing.y;
    ui.ctx().data_mut(|d| d.insert_temp(key, (width, h.max(0.0))));
}

pub fn keep_focus_in_view(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let focused = ctx.memory(|m| m.focused());
    let key = ui.id().with("focus-seen");
    let seen = ctx.data(|d| d.get_temp::<Option<Id>>(key)).flatten();
    if focused == seen {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(key, focused));
    if let Some(r) = focused.and_then(|id| ctx.read_response(id)) {
        if !ui.clip_rect().contains_rect(r.rect) {
            ui.scroll_to_rect(r.rect, None);
        }
    }
}

pub fn glow(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(c, color);
    let n = 48;
    for k in 0..n {
        m.colored_vertex(c + Vec2::angled(TAU * k as f32 / n as f32) * r, Color32::TRANSPARENT);
    }
    for k in 0..n {
        m.add_triangle(0, 1 + k, 1 + (k + 1) % n);
    }
    painter.add(Shape::mesh(m));
}

pub fn ring(painter: &egui::Painter, c: Pos2, r: f32, color: Color32, inner: f32) {
    let mut m = Mesh::default();
    let n = 64u32;
    for k in 0..n {
        let d = Vec2::angled(TAU * k as f32 / n as f32);
        m.colored_vertex(c + d * r, color);
        m.colored_vertex(c + d * inner, Color32::TRANSPARENT);
    }
    for k in 0..n {
        let (a, b) = (2 * k, 2 * ((k + 1) % n));
        m.add_triangle(a, a + 1, b);
        m.add_triangle(b, a + 1, b + 1);
    }
    painter.add(Shape::mesh(m));
}

pub fn dashed_ring(painter: &egui::Painter, c: Pos2, r: f32, dashes: &[f32], width: f32, color: Color32, turn: f32) {
    let circ = TAU * r;
    let mut at = 0.0;
    let mut k = 0;
    while at < circ - 0.5 {
        let len = dashes[k % dashes.len()].max(0.5);
        if k % 2 == 0 {
            let a0 = turn + at / r;
            let a1 = turn + (at + len).min(circ) / r;
            let steps = ((a1 - a0) * r / 3.0).ceil().max(1.0) as usize;
            let pts: Vec<Pos2> = (0..=steps).map(|i| c + Vec2::angled(a0 + (a1 - a0) * i as f32 / steps as f32) * r).collect();
            painter.add(Shape::line(pts, Stroke::new(width, color)));
        }
        at += len;
        k += 1;
    }
}

pub fn superellipse(rect: Rect, r: f32, n: f32) -> Vec<Pos2> {
    let r = r.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let steps = 24;
    let mut pts = Vec::with_capacity(4 * (steps + 1));
    let corners = [(rect.right() - r, rect.top() + r, -90.0f32), (rect.right() - r, rect.bottom() - r, 0.0), (rect.left() + r, rect.bottom() - r, 90.0), (rect.left() + r, rect.top() + r, 180.0)];
    for (cx, cy, a0) in corners {
        for k in 0..=steps {
            let t = (a0 + 90.0 * k as f32 / steps as f32).to_radians();
            let snap = |v: f32| if v.abs() < 1e-5 { 0.0 } else { v };
            let (cs, sn) = (snap(t.cos()), snap(t.sin()));
            let x = cx + r * cs.abs().powf(2.0 / n).copysign(cs);
            let y = cy + r * sn.abs().powf(2.0 / n).copysign(sn);
            pts.push(Pos2::new(x, y));
        }
    }
    pts
}

pub fn fill_squircle(painter: &egui::Painter, pts: &[Pos2], color: Color32) {
    if pts.is_empty() {
        return;
    }
    let ctr = pts.iter().fold(Vec2::ZERO, |a, q| a + q.to_vec2()) / pts.len() as f32;
    let mut m = Mesh::default();
    m.colored_vertex(ctr.to_pos2(), color);
    for q in pts {
        m.colored_vertex(*q, color);
    }
    let n = pts.len() as u32;
    for k in 0..n {
        m.add_triangle(0, 1 + k, 1 + (k + 1) % n);
    }
    painter.add(Shape::mesh(m));
    painter.add(PathShape::closed_line(pts.to_vec(), Stroke::new(1.0_f32, color)));
}

pub const WALL: Color32 = Color32::from_rgb(5, 6, 10);

pub const EDGE: f32 = 6.0;

pub fn backdrop(ctx: &egui::Context) -> Rect {
    let c = p();
    let screen = ctx.screen_rect();
    let painter = ctx.layer_painter(egui::LayerId::background());
    let shell = screen.shrink(EDGE);
    let r = 64.0f32.min(shell.width() / 4.0);
    for k in 1..=3 {
        let grow = k as f32 * 1.5;
        let pts = superellipse(shell.expand(grow).translate(Vec2::new(0.0, 1.5)), r + grow, 5.0);
        fill_squircle(&painter, &pts, Color32::from_black_alpha(26));
    }
    let pts = superellipse(shell, r, 5.0);
    fill_squircle(&painter, &pts, mix(WALL, c.bg, 0.86));
    let w = shell.width();
    glow(&painter, shell.center_top() + Vec2::new(0.0, w * 0.42), w * 0.42, c.a.gamma_multiply(0.10));
    painter.add(PathShape::closed_line(pts, Stroke::new(2.0_f32, c.a.gamma_multiply(0.3))));
    shell
}

pub fn progress_line(ctx: &egui::Context, shell: Rect, frac: Option<f32>) {
    let c = p();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("progress")));
    let r = Rect::from_min_max(Pos2::new(shell.left() + 30.0, shell.top() + 6.0), Pos2::new(shell.right() - 30.0, shell.top() + 8.0));
    painter.rect_filled(r, 1.0, c.line);
    if let Some(f) = frac {
        let done = Rect::from_min_max(r.min, Pos2::new(r.left() + r.width() * f.clamp(0.0, 1.0), r.bottom()));
        painter.rect_filled(done, 1.0, c.b.gamma_multiply(0.8));
    }
    if motion() {
        let t = (now(ctx) / 1.1).fract() as f32;
        let e = t * t * (3.0 - 2.0 * t);
        let w = r.width() * 0.4;
        let x = r.left() - w + (r.width() + w * 1.5) * e;
        let lo = x.max(r.left());
        let hi = (x + w).min(r.right());
        if hi > lo {
            hband(&painter, Rect::from_min_max(Pos2::new(lo, r.top()), Pos2::new(hi, r.bottom())), c.b);
        }
    }
}

pub fn hband(painter: &egui::Painter, band: Rect, col: Color32) {
    let mut m = Mesh::default();
    for (px, a) in [(band.left(), 0.0), (band.center().x, 1.0), (band.right(), 0.0)] {
        m.colored_vertex(Pos2::new(px, band.top()), col.gamma_multiply(a));
        m.colored_vertex(Pos2::new(px, band.bottom()), col.gamma_multiply(a));
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(2, 1, 3);
    m.add_triangle(2, 3, 4);
    m.add_triangle(4, 3, 5);
    painter.add(Shape::mesh(m));
}

pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    card_tint(ui, p().line, add)
}

pub fn card_tint<R>(ui: &mut egui::Ui, edge: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let c = p();
    let r = egui::Frame::new()
        .fill(c.panel.gamma_multiply(0.8))
        .stroke(Stroke::new(1.0_f32, edge))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::symmetric(14, 12))
        .shadow(Shadow { offset: [0, 10], blur: 26, spread: 0, color: Color32::from_black_alpha(90) })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    let rect = r.response.rect;
    ui.painter().line_segment([rect.left_top() + Vec2::new(18.0, 1.0), rect.right_top() + Vec2::new(-18.0, 1.0)], Stroke::new(1.0_f32, c.fg.gamma_multiply(0.08)));
    r.inner
}

pub fn card_head(ui: &mut egui::Ui, heading: &str, jp: &str) {
    let c = p();
    ui.horizontal(|ui| {
        let jw = ui.fonts(|f| f.layout_no_wrap(jp.to_owned(), crate::theme::jp(11.0), c.a).size().x);
        ui.allocate_ui(Vec2::new((ui.available_width() - jw - 8.0).max(20.0), 18.0), |ui| caps(ui, heading, 14.0, c.fg));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| jp_label(ui, jp, 11.0, c.a));
    });
}

pub fn banner(ui: &mut egui::Ui, color: Color32, add: impl FnOnce(&mut egui::Ui)) {
    let c = p();
    egui::Frame::new()
        .fill(mix(c.panel, color, 0.08).gamma_multiply(0.9))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
}

pub fn dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
    glow(ui.painter(), rect.center(), 7.0, color.gamma_multiply(0.45));
    ui.painter().circle_filled(rect.center(), 3.5, color);
}

pub fn blink(ui: &egui::Ui) -> f32 {
    if !motion() {
        return 1.0;
    }
    let t = now(ui.ctx()) as f32;
    0.65 + 0.35 * (PI * t / 1.1).cos()
}

pub fn diamond(painter: &egui::Painter, c: Pos2, half: f32, color: Color32) {
    painter.add(Shape::convex_polygon(vec![c + Vec2::new(0.0, -half), c + Vec2::new(half, 0.0), c + Vec2::new(0.0, half), c + Vec2::new(-half, 0.0)], color, Stroke::NONE));
}

pub fn chip(ui: &mut egui::Ui, color: Color32, text: &str, tip: &str) {
    let c = p();
    let r = egui::Frame::new().stroke(Stroke::new(1.0_f32, c.line)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(8, 3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            dot(ui, color);
            monoline(ui, text, 10.0, c.fg2);
        });
    });
    if !tip.is_empty() {
        r.response.on_hover_text(tip);
    }
}

pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new().stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.6))).corner_radius(CornerRadius::same(9)).inner_margin(Margin::symmetric(6, 1)).show(ui, |ui| {
        monoline(ui, text, 10.0, color);
    });
}

pub fn field(ui: &mut egui::Ui, text: &mut String, hint: &str, password: bool, width: f32) -> Response {
    let c = p();
    ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(egui::RichText::new(hint).color(c.fg3))
            .password(password)
            .font(body(15.0))
            .margin(Margin::symmetric(14, 8))
            .background_color(c.bg.gamma_multiply(0.75))
            .desired_width((width - 28.0).max(20.0)),
    )
}

pub fn toggle(ui: &mut egui::Ui, on: &mut bool, label: &str) -> Response {
    let c = p();
    let wrap = (ui.available_width() - 52.0).max(40.0);
    let galley = ui.fonts(|f| f.layout_job(layout(label, body(15.0), c.fg, 0.0, wrap, 0)));
    let h = galley.size().y.max(22.0) + 12.0;
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let state = *on;
    let label_owned = label.to_owned();
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, state, &label_owned));
    let t = ui.ctx().animate_bool_with_time(resp.id, state, if motion() { 0.25 } else { 0.0 });
    let sw = Rect::from_min_size(Pos2::new(rect.left(), rect.center().y - 11.0), Vec2::new(40.0, 22.0));
    let painter = ui.painter();
    painter.rect_filled(sw, 11.0, mix(c.bg, c.a, t));
    painter.rect_stroke(sw, 11.0, Stroke::new(1.0_f32, if resp.hovered() { c.a } else { c.line2 }), StrokeKind::Inside);
    let kx = sw.left() + 11.0 + 18.0 * t;
    painter.circle_filled(Pos2::new(kx, sw.center().y), 8.0, if state { c.bg } else { c.fg2 });
    painter.galley(Pos2::new(rect.left() + 52.0, rect.center().y - galley.size().y / 2.0), galley, c.fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn segmented(ui: &mut egui::Ui, items: &[(&str, &str)], sel: usize, salt: &str) -> Option<usize> {
    let c = p();
    let h = 34.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    ui.painter().rect_stroke(rect, h / 2.0, Stroke::new(1.0_f32, c.line), StrokeKind::Inside);
    let inner = rect.shrink(3.0);
    let w = inner.width() / items.len() as f32;
    let id = ui.id().with(("seg", salt));
    let x = ui.ctx().animate_value_with_time(id, sel as f32, if motion() { 0.3 } else { 0.0 });
    let knob = Rect::from_min_size(Pos2::new(inner.left() + w * x, inner.top()), Vec2::new(w, inner.height()));
    ui.painter().rect_filled(knob, inner.height() / 2.0, c.a);
    let mut picked = None;
    for (i, (a11y, shown)) in items.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(inner.left() + w * i as f32, inner.top()), Vec2::new(w, inner.height()));
        let resp = ui.interact(r, id.with(i), Sense::click());
        let selected = i == sel;
        let label = a11y.to_string();
        resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, selected, &label));
        let color = if selected { c.bg } else if resp.hovered() { c.fg } else { c.fg2 };
        let g = ui.fonts(|f| f.layout_job(layout(&shown.to_uppercase(), title(11.0), color, 1.2, w - 12.0, 1)));
        let elided = g.elided;
        ui.painter().galley(r.center() - g.size() / 2.0, g, color);
        let resp = if elided { resp.on_hover_text(*a11y) } else { resp };
        if resp.clicked() && !selected {
            picked = Some(i);
        }
    }
    picked
}

pub fn stamp(ui: &mut egui::Ui, text: &str, color: Color32, size: f32, key: &str) -> Response {
    let g = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), crate::theme::jp(size), color));
    let box_size = g.size() + Vec2::new(size * 0.8, size * 0.35);
    let (rect, resp) = ui.allocate_exact_size(box_size + Vec2::splat(6.0), Sense::hover());
    let label = text.to_owned();
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &label));
    paint_stamp(ui, rect.center(), text, color, size, key);
    resp
}

pub fn paint_stamp(ui: &egui::Ui, ctr: Pos2, text: &str, color: Color32, size: f32, key: &str) {
    let g = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), crate::theme::jp(size), color));
    let box_size = g.size() + Vec2::new(size * 0.8, size * 0.35);
    let k = appear(ui.ctx(), Id::new(("stamp", key, text)), 0.5);
    let scale = if k < 0.55 { 2.2 - (2.2 - 0.94) * (k / 0.55) } else { 0.94 + 0.06 * ((k - 0.55) / 0.45) };
    let angle = (-8.0 + 4.0 * k).to_radians();
    let alpha = (k / 0.4).min(1.0);
    let half = box_size / 2.0 * scale;
    let rot = |v: Vec2| Vec2::new(v.x * angle.cos() - v.y * angle.sin(), v.x * angle.sin() + v.y * angle.cos());
    let corners: Vec<Pos2> = [Vec2::new(-half.x, -half.y), Vec2::new(half.x, -half.y), Vec2::new(half.x, half.y), Vec2::new(-half.x, half.y)].iter().map(|v| ctr + rot(*v)).collect();
    let painter = ui.painter();
    let col = color.gamma_multiply(alpha);
    painter.add(PathShape::closed_line(corners, Stroke::new(2.0_f32, col)));
    let g2 = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), crate::theme::jp(size * scale), col));
    let off = rot(-g2.size() / 2.0);
    painter.add(egui::epaint::TextShape::new(ctr + off, g2, col).with_angle(angle));
}

pub fn toast(ctx: &egui::Context, shell: Rect, text: &str, t0: f64) -> bool {
    let age = (now(ctx) - t0) as f32;
    if age > 2.2 {
        return false;
    }
    let c = p();
    let k = if motion() { ease((age / 0.5).min(1.0)) } else { 1.0 };
    let fade = if age > 1.9 { ((2.2 - age) / 0.3).clamp(0.0, 1.0) } else { 1.0 };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("toast")));
    let w = (shell.width() - 80.0).max(120.0);
    let a = k * fade;
    let g = ctx.fonts(|f| f.layout_job(layout(&text.to_uppercase(), title(13.0), c.b.gamma_multiply(a), 1.3, w - 28.0, 1)));
    let scale = 1.0 + (1.0 - k) * 0.5;
    let size = Vec2::new((g.size().x + 32.0).min(w), 38.0) * scale;
    let ctr = Pos2::new(shell.center().x, shell.bottom() - 74.0);
    let r = Rect::from_center_size(ctr, size);
    painter.rect_filled(r, 19.0, c.bg.gamma_multiply(0.94 * a));
    painter.rect_stroke(r, 19.0, Stroke::new(2.0_f32, c.b.gamma_multiply(a)), StrokeKind::Inside);
    painter.galley(ctr - g.size() / 2.0, g, c.b);
    true
}

pub fn scanlines(painter: &egui::Painter, rect: Rect, radius: f32) {
    let mut y = rect.top() + 1.0;
    while y < rect.bottom() {
        let (x0, x1) = span(rect, radius, y);
        painter.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(1.0_f32, Color32::from_black_alpha(56)));
        y += 3.0;
    }
}

pub fn span(rect: Rect, r: f32, y: f32) -> (f32, f32) {
    let dy = if y < rect.top() + r {
        rect.top() + r - y
    } else if y > rect.bottom() - r {
        y - (rect.bottom() - r)
    } else {
        0.0
    };
    let d = dy.min(r);
    let inset = if dy > 0.0 { r - (r * r - d * d).max(0.0).sqrt() } else { 0.0 };
    (rect.left() + inset, rect.right() - inset)
}

pub fn band(painter: &egui::Painter, rect: Rect, radius: f32, top: f32, height: f32, color: Color32) {
    let mut m = Mesh::default();
    let steps = 12;
    let mut idx = 0u32;
    for k in 0..steps {
        let y0 = top + height * k as f32 / steps as f32;
        let y1 = top + height * (k + 1) as f32 / steps as f32;
        if y1 < rect.top() || y0 > rect.bottom() {
            continue;
        }
        let (y0, y1) = (y0.max(rect.top()), y1.min(rect.bottom()));
        let a = (PI * (k as f32 + 0.5) / steps as f32).sin();
        let (x0, x1) = span(rect, radius, (y0 + y1) / 2.0);
        let col = color.gamma_multiply(a);
        m.colored_vertex(Pos2::new(x0, y0), col);
        m.colored_vertex(Pos2::new(x1, y0), col);
        m.colored_vertex(Pos2::new(x0, y1), col);
        m.colored_vertex(Pos2::new(x1, y1), col);
        m.add_triangle(idx, idx + 1, idx + 2);
        m.add_triangle(idx + 1, idx + 3, idx + 2);
        idx += 4;
    }
    painter.add(Shape::mesh(m));
}

pub fn brackets(painter: &egui::Painter, rect: Rect, inset: f32, len: f32, radius: f32, color: Color32) {
    let r = rect.shrink(inset);
    let st = Stroke::new(2.0_f32, color);
    for (corner, sx, sy) in [(r.left_top(), 1.0f32, 1.0f32), (r.right_top(), -1.0, 1.0), (r.left_bottom(), 1.0, -1.0), (r.right_bottom(), -1.0, -1.0)] {
        let ctr = corner + Vec2::new(sx * radius, sy * radius);
        let mut pts = vec![corner + Vec2::new(0.0, sy * len)];
        for k in 0..=8 {
            let a = PI / 2.0 * k as f32 / 8.0;
            pts.push(ctr + Vec2::new(-sx * radius * a.cos(), -sy * radius * a.sin()));
        }
        pts.push(corner + Vec2::new(sx * len, 0.0));
        painter.add(Shape::line(pts, st));
    }
}

pub fn chevrons(painter: &egui::Painter, rect: Rect, color: Color32, t: f64) {
    let c = p();
    painter.rect_filled(rect, rect.height() / 2.0, c.a.gamma_multiply(0.12));
    let clip = painter.with_clip_rect(rect.shrink2(Vec2::new(rect.height() / 2.0, 0.0)).intersect(painter.clip_rect()));
    let shift = if motion() { ((t / 1.2).fract() as f32) * 14.0 } else { 0.0 };
    let mut x = rect.left() - 14.0 + shift;
    let h = rect.height();
    while x < rect.right() + h {
        clip.add(Shape::convex_polygon(vec![Pos2::new(x, rect.bottom()), Pos2::new(x + 7.0, rect.bottom()), Pos2::new(x + 7.0 + h, rect.top()), Pos2::new(x + h, rect.top())], color, Stroke::NONE));
        x += 14.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_clicks(button: egui::PointerButton) -> (bool, bool) {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        style(&ctx);
        let mut name_pos = egui::Pos2::ZERO;
        let mut hit = (false, false);
        let frame = |ctx: &egui::Context, events: Vec<egui::Event>, name_pos: &mut egui::Pos2, hit: &mut (bool, bool)| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 300.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let framed = egui::Frame::new().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let head = ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                            ui.label("quiet");
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                                dot(ui, good());
                                let r = line(ui, "someone/a-repository", "someone/a-repository", body(16.0), p().fg, 0.0);
                                *name_pos = r.rect.center();
                            });
                        });
                        head.response
                    });
                    let resp = framed.inner.interact(Sense::click());
                    hit.0 |= resp.clicked();
                    hit.1 |= resp.secondary_clicked();
                });
            });
        };
        frame(&ctx, vec![], &mut name_pos, &mut hit);
        let p = name_pos;
        let press = |pressed| egui::Event::PointerButton { pos: p, button, pressed, modifiers: Default::default() };
        frame(&ctx, vec![egui::Event::PointerMoved(p)], &mut name_pos, &mut hit);
        frame(&ctx, vec![press(true)], &mut name_pos, &mut hit);
        frame(&ctx, vec![press(false)], &mut name_pos, &mut hit);
        frame(&ctx, vec![], &mut name_pos, &mut hit);
        hit
    }

    #[test]
    fn clicks_on_a_repository_name_reach_the_row() {
        assert!(row_clicks(egui::PointerButton::Primary).0, "left click on the name did not reach the row");
        assert!(row_clicks(egui::PointerButton::Secondary).1, "right click on the name did not reach the row");
    }

    #[test]
    fn a_text_with_no_row_limit_wraps_and_shows_everything() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            let g = ctx.fonts(|f| f.layout_job(layout("Show a notification when a repository gets new commits", body(15.0), Color32::WHITE, 0.0, 120.0, 0)));
            assert!(g.rows.len() >= 2, "{} rows", g.rows.len());
            assert!(!g.elided);
        });
    }

    #[test]
    fn rows_far_outside_the_list_keep_their_space_without_being_drawn() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let run = |drawn: &mut Vec<usize>| {
            let mut total = 0.0;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 600.0))), ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let out = egui::ScrollArea::vertical().show(ui, |ui| {
                        for i in 0..300usize {
                            lazy_row(ui, Id::new(("row", i)), |ui| {
                                drawn.push(i);
                                ui.label(format!("row {i}"));
                                if i % 7 == 0 {
                                    ui.label("a second line");
                                }
                            });
                        }
                    });
                    total = out.content_size.y;
                });
            });
            total
        };
        let mut first = Vec::new();
        let full = run(&mut first);
        assert_eq!(first.len(), 300, "the first frame lays out every row once to learn its height");
        let mut later = Vec::new();
        let again = run(&mut later);
        assert!((full - again).abs() < 0.5, "the list keeps its height: {full} then {again}");
        assert!(later.contains(&0) && later.len() < 100, "only rows near the view are laid out, got {}", later.len());
    }

    #[test]
    fn squircle_stays_inside_its_rect_and_clears_the_padding() {
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(436.0, 720.0));
        let pts = superellipse(r, 64.0, 5.0);
        assert!(pts.iter().all(|q| r.expand(0.01).contains(*q)));
        assert!(pts.iter().any(|q| (q.x - 436.0).abs() < 0.01));
        assert!(pts.iter().any(|q| q.y.abs() < 0.01));
        let n = pts.len();
        let cross = |a: Pos2, b: Pos2, c: Pos2| (b - a).x * (c - b).y - (b - a).y * (c - b).x;
        assert!((0..n).all(|i| cross(pts[i], pts[(i + 1) % n], pts[(i + 2) % n]) >= -1e-3), "the outline turns one way all around, no concave kinks");
        let left_at_16 = pts.iter().filter(|q| q.x < 100.0 && (q.y - 16.0).abs() < 3.0).map(|q| q.x).fold(f32::MAX, f32::min);
        assert!(left_at_16 < 16.0, "the curve at 16 px down sits left of the 16 px content padding");
    }
}
