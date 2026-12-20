use crate::theme::{jp, mono, motion, p, title};
use crate::ui::*;
use eframe::egui::epaint::Mesh;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use std::f32::consts::{PI, TAU};

pub struct Hero {
    pub label: String,
    pub big: String,
    pub jp: &'static str,
    pub verdict: String,
    pub verdict_color: Color32,
    pub busy: bool,
    pub blips: Vec<Color32>,
    pub ticker: std::rc::Rc<[String]>,
    pub count: usize,
}

fn t(ui: &egui::Ui) -> f32 {
    if motion() {
        now(ui.ctx()) as f32
    } else {
        0.0
    }
}

pub fn radar(ui: &mut egui::Ui, h: &Hero, size: f32) {
    let c = p();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size), Sense::hover());
    let summary = format!("{} {} {}", h.label, h.big, h.verdict);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &summary));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let k = size / 184.0;
    let ctr = rect.center();
    let painter = ui.painter();
    let time = t(ui);
    glow(painter, ctr, 92.0 * k * 1.15, c.a.gamma_multiply(0.10));
    for i in 0..36 {
        let a = (i as f32 * 10.0 - 90.0).to_radians();
        let major = i % 3 == 0;
        let len = if major { 8.0 } else { 4.0 } * k;
        let d = Vec2::angled(a);
        painter.line_segment([ctr + d * 92.0 * k, ctr + d * (92.0 * k - len)], Stroke::new(1.6 * k.max(0.7), c.a.gamma_multiply(if major { 0.9 } else { 0.4 })));
    }
    dashed_ring(painter, ctr, 88.0 * k, &[2.0 * k, 7.0 * k], 1.2, c.b, time * TAU / 40.0);
    dashed_ring(painter, ctr, 78.0 * k, &[40.0 * k, 14.0 * k, 6.0 * k, 14.0 * k], 2.0, c.a, -time * TAU / 26.0);
    let disc = 82.0 * k;
    painter.circle_filled(ctr, disc, c.bg.gamma_multiply(0.35));
    painter.circle_stroke(ctr, disc * 0.30, Stroke::new(1.0_f32, c.a.gamma_multiply(0.07)));
    painter.circle_stroke(ctr, disc * 0.62, Stroke::new(1.0_f32, c.a.gamma_multiply(0.07)));
    let period = if h.busy { 0.8 } else { 4.0 };
    let head = -PI / 2.0 + if motion() { (now(ui.ctx()) as f32 / period).fract() * TAU } else { 0.9 };
    let mut m = Mesh::default();
    let n = 28u32;
    let tail = 70f32.to_radians();
    for j in 0..n {
        let a0 = head - tail * j as f32 / n as f32;
        let a1 = head - tail * (j + 1) as f32 / n as f32;
        let al0 = 0.55 * (1.0 - j as f32 / n as f32);
        let al1 = 0.55 * (1.0 - (j + 1) as f32 / n as f32);
        let base = m.vertices.len() as u32;
        m.colored_vertex(ctr, c.b.gamma_multiply((al0 + al1) / 2.0));
        m.colored_vertex(ctr + Vec2::angled(a0) * disc, c.b.gamma_multiply(al0));
        m.colored_vertex(ctr + Vec2::angled(a1) * disc, c.b.gamma_multiply(al1));
        m.add_triangle(base, base + 1, base + 2);
    }
    painter.add(Shape::mesh(m));
    for (i, col) in h.blips.iter().enumerate().take(40) {
        let ang = ((i * 137 + 40) as f32).to_radians();
        let rad = (58.0 + (i % 3) as f32 * 9.0) * k;
        let pos = ctr + Vec2::new(ang.cos(), ang.sin()) * rad;
        glow(painter, pos, 8.0 * k, col.gamma_multiply(0.6));
        painter.circle_filled(pos, 4.0 * k, *col);
        if motion() {
            let ph = ((now(ui.ctx()) as f32 - i as f32 * 0.45) / 2.0).rem_euclid(1.0);
            let e = 1.0 - (1.0 - ph).powi(2);
            painter.circle_stroke(pos, 4.0 * k * (0.6 + 2.0 * e), Stroke::new(1.0_f32, col.gamma_multiply(1.0 - e)));
        }
    }
    let breathe = if motion() { 0.5 - 0.5 * (TAU * now(ui.ctx()) as f32 / 4.0).cos() } else { 0.0 };
    let orb = 46.0 * k * (1.0 + 0.045 * breathe);
    glow(painter, ctr, orb * 1.9, c.a.gamma_multiply(0.30 + 0.12 * breathe));
    painter.circle_filled(ctr, orb, crate::theme::mix(c.bg, c.a, 0.22));
    glow(painter, ctr + Vec2::new(-0.2, -0.36) * orb, orb * 0.9, c.a2.gamma_multiply(0.45 + 0.1 * breathe));
    ring(painter, ctr, orb, c.a.gamma_multiply(0.35), orb * 0.62);
    painter.circle_stroke(ctr, orb, Stroke::new(1.0_f32, c.a.gamma_multiply(0.5)));
    let label = ui.fonts(|f| f.layout_job(layout(&h.label.to_uppercase(), mono(9.0 * k / 0.8043), c.fg2, 1.0, orb * 1.8, 1)));
    let mut big_size = 30.0 * k;
    let chars = h.big.chars().count().max(1) as f32;
    big_size = big_size.min(orb * 1.7 / (chars * 0.52));
    let big = ui.fonts(|f| f.layout_no_wrap(h.big.clone(), mono(big_size), c.fg));
    let jpg = ui.fonts(|f| f.layout_no_wrap(h.jp.to_owned(), jp(12.0 * k), c.a));
    let total = label.size().y + big.size().y + jpg.size().y;
    let mut y = ctr.y - total / 2.0;
    painter.galley(Pos2::new(ctr.x - label.size().x / 2.0, y), label, c.fg2);
    y += 9.0 * k / 0.8043 + 2.0;
    glow(painter, Pos2::new(ctr.x, y + big.size().y / 2.0), big.size().x * 0.6, c.a.gamma_multiply(0.18));
    painter.galley(Pos2::new(ctr.x - big.size().x / 2.0, y), big.clone(), c.fg);
    y += big.size().y;
    painter.galley(Pos2::new(ctr.x - jpg.size().x / 2.0, y), jpg, c.a);
}

pub fn feed(ui: &mut egui::Ui, h: &Hero) {
    let c = p();
    let fill = c.panel.gamma_multiply(0.72);
    let r = egui::Frame::new()
        .fill(fill)
        .corner_radius(24)
        .inner_margin(egui::Margin::symmetric(16, 12))
        .shadow(egui::epaint::Shadow { offset: [0, 14], blur: 36, spread: 0, color: Color32::from_black_alpha(110) })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (dr, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                let b = blink(ui);
                glow(ui.painter(), dr.center(), 8.0, c.c.gamma_multiply(0.5 * b));
                ui.painter().circle_filled(dr.center(), 4.0, c.c.gamma_multiply(b));
                monoline(ui, &format!("Live watch · {} repos", h.count), 11.0, c.fg2);
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let sw = ui.fonts(|f| f.layout_no_wrap(h.jp.to_owned(), jp(20.0), c.b).size().x) + 30.0;
                ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - sw).max(60.0), 60.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    monoline(ui, &h.label, 10.0, c.fg3);
                    let w = ui.available_width();
                    let chars = h.big.chars().count().max(1) as f32;
                    let size = 42.0f32.min(w / (chars * 0.52));
                    let g = ui.fonts(|f| f.layout_no_wrap(h.big.clone(), mono(size), c.fg));
                    let (br, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                    glow(ui.painter(), br.center(), g.size().x * 0.6, c.a.gamma_multiply(0.16));
                    ui.painter().galley(br.min, g, c.fg);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Max), |ui| {
                    stamp(ui, h.jp, c.b, 20.0, "feed");
                });
            });
            ui.add_space(2.0);
            line(ui, &h.verdict.to_uppercase(), &h.verdict, title(13.0), h.verdict_color, 1.8);
            ui.add_space(4.0);
            let (tr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
            ui.painter().line_segment([tr.left_top(), tr.right_top()], Stroke::new(1.0_f32, c.line));
            ticker(ui, Rect::from_min_max(tr.left_top() + Vec2::new(0.0, 8.0), tr.right_bottom()), &h.ticker);
        });
    let rect = r.response.rect;
    let painter = ui.painter_at(rect);
    scanlines(&painter, rect, 24.0);
    if motion() {
        let ph = ((now(ui.ctx()) / 5.0).fract()) as f32;
        let e = if ph < 0.5 { 2.0 * ph * ph } else { 1.0 - (-2.0 * ph + 2.0).powi(2) / 2.0 };
        let bh = rect.height() * 0.3;
        band(&painter, rect, 24.0, rect.top() - bh + rect.height() * 1.3 * e, bh, c.b.gamma_multiply(0.12));
    }
    brackets(ui.painter(), rect, 8.0, 18.0, 8.0, c.a);
}

fn ticker(ui: &mut egui::Ui, rect: Rect, items: &[String]) {
    let c = p();
    let painter = ui.painter_at(rect);
    if items.is_empty() {
        let g = ui.fonts(|f| f.layout_no_wrap("NO REPOSITORIES YET".to_owned(), mono(11.0), c.fg3));
        painter.galley(Pos2::new(rect.left(), rect.top()), g, c.fg3);
        return;
    }
    let gals: Vec<_> = ui.fonts(|f| items.iter().map(|s| f.layout_no_wrap(s.clone(), mono(11.0), c.fg2)).collect());
    let gap = 26.0;
    let total: f32 = gals.iter().map(|g| g.size().x + gap).sum();
    let speed = (total / 22.0).max(12.0);
    let off = if motion() { (now(ui.ctx()) as f32 * speed).rem_euclid(total) } else { 0.0 };
    let mut x = rect.left() - off;
    while x < rect.right() {
        for g in &gals {
            if x + g.size().x + gap > rect.left() && x < rect.right() {
                diamond(&painter, Pos2::new(x + 4.0, rect.top() + 7.0), 3.0, c.a);
                painter.galley(Pos2::new(x + 12.0, rect.top()), g.clone(), c.fg2);
            }
            x += g.size().x + gap;
        }
        if total <= 1.0 {
            break;
        }
    }
    let edge = rect.width() * 0.12;
    let bg = crate::theme::mix(crate::theme::mix(WALL, c.bg, 0.86), c.panel, 0.72);
    for (x0, x1, a0, a1) in [(rect.left() - 1.0, rect.left() + edge, 1.0, 0.0), (rect.right() - edge, rect.right() + 1.0, 0.0, 1.0)] {
        let mut m = Mesh::default();
        m.colored_vertex(Pos2::new(x0, rect.top() - 2.0), bg.gamma_multiply(a0));
        m.colored_vertex(Pos2::new(x1, rect.top() - 2.0), bg.gamma_multiply(a1));
        m.colored_vertex(Pos2::new(x0, rect.bottom()), bg.gamma_multiply(a0));
        m.colored_vertex(Pos2::new(x1, rect.bottom()), bg.gamma_multiply(a1));
        m.add_triangle(0, 1, 2);
        m.add_triangle(1, 3, 2);
        painter.add(Shape::mesh(m));
    }
}
