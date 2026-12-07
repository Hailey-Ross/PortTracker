use chrono::{DateTime, Local};
use eframe::egui::{self, Color32, CornerRadius, IconData, Margin, RichText, Sense, Stroke, Vec2};

pub const BG: Color32 = Color32::from_rgb(18, 21, 27);
pub const CARD: Color32 = Color32::from_rgb(27, 31, 39);
pub const CARD_HI: Color32 = Color32::from_rgb(34, 39, 49);
pub const LINE: Color32 = Color32::from_rgb(44, 50, 62);
pub const TEXT: Color32 = Color32::from_rgb(221, 226, 234);
pub const MUTED: Color32 = Color32::from_rgb(128, 138, 154);
pub const GREEN: Color32 = Color32::from_rgb(62, 207, 142);
pub const AMBER: Color32 = Color32::from_rgb(240, 180, 41);
pub const RED: Color32 = Color32::from_rgb(239, 83, 80);
pub const BLUE: Color32 = Color32::from_rgb(90, 169, 255);
pub const VIOLET: Color32 = Color32::from_rgb(171, 136, 255);

pub fn icon(size: u32) -> IconData {
    IconData { rgba: crate::radar::radar_rgba(size), width: size, height: size }
}

pub fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0_f32, LINE);
    v.extreme_bg_color = Color32::from_rgb(13, 15, 20);
    v.faint_bg_color = CARD;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = Color32::from_rgb(38, 92, 72);
    v.selection.stroke = Stroke::new(1.0_f32, GREEN);
    v.hyperlink_color = BLUE;
    let r = CornerRadius::same(6);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r;
    }
    v.widgets.inactive.weak_bg_fill = CARD_HI;
    v.widgets.inactive.bg_fill = CARD_HI;
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(44, 51, 64);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(10.0, 4.0);
        s.interaction.selectable_labels = false;
    });
}

pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn banner(ui: &mut egui::Ui, color: Color32, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.5)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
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

pub fn clock(t: DateTime<Local>) -> String {
    if t.date_naive() == Local::now().date_naive() {
        t.format("%H:%M").to_string()
    } else {
        t.format("%b %d %H:%M").to_string()
    }
}

pub fn mmss(secs: i64) -> String {
    let s = secs.max(0);
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, color);
}

pub fn chip(ui: &mut egui::Ui, color: Color32, text: &str, tip: &str) {
    let r = egui::Frame::new().fill(CARD).corner_radius(CornerRadius::same(20)).inner_margin(Margin::symmetric(9, 4)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            dot(ui, color);
            ui.label(RichText::new(text).size(12.0));
        });
    });
    if !tip.is_empty() {
        r.response.on_hover_text(tip);
    }
}

pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new().fill(color.gamma_multiply(0.18)).corner_radius(CornerRadius::same(4)).inner_margin(Margin::symmetric(5, 1)).show(ui, |ui| {
        ui.label(RichText::new(text).size(11.0).color(color));
    });
}

pub fn radar(ui: &mut egui::Ui, busy: bool, ok: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let r = 14.0;
    let col = if ok { GREEN } else { RED };
    p.circle_filled(c, r, Color32::from_rgb(20, 30, 38));
    p.circle_stroke(c, r - 0.5, Stroke::new(1.5_f32, col));
    p.circle_stroke(c, r * 0.55, Stroke::new(1.0_f32, col.gamma_multiply(0.6)));
    let t = ui.input(|i| i.time) as f32;
    let a = if busy { t * 3.2 } else { -1.2 };
    let steps = 14;
    for k in 0..steps {
        let a0 = a - k as f32 * 0.09;
        let a1 = a0 - 0.09;
        let alpha = (1.0 - k as f32 / steps as f32) * if busy { 0.55 } else { 0.25 };
        let pts = vec![c, c + Vec2::angled(a0) * (r - 1.0), c + Vec2::angled(a1) * (r - 1.0)];
        p.add(egui::Shape::convex_polygon(pts, col.gamma_multiply(alpha), Stroke::NONE));
    }
    p.line_segment([c, c + Vec2::angled(a) * (r - 1.0)], Stroke::new(1.5_f32, col));
    p.circle_filled(c + Vec2::new(5.0, 4.0), 2.0, AMBER);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_clicks(button: egui::PointerButton) -> (bool, bool) {
        let ctx = egui::Context::default();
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
                                dot(ui, GREEN);
                                let r = ui.add(egui::Label::new(RichText::new("someone/a-repository").size(13.0)).wrap());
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
}