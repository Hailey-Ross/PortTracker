use crate::ports::{self, clamp_interval, every, Game, KeyMake, NewPort, Shared, MAX_INTERVAL, MIN_INTERVAL};
use crate::theme::{body, mono, p};
use crate::ui::*;
use chrono::Local;
use eframe::egui::{self, Stroke, Vec2};
use std::collections::HashSet;
use std::time::Duration;

const DEBOUNCE: f64 = 0.6;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Pick(Game),
    Unpick(String),
    Search(String),
    Interval(u32),
    MakeKey,
    SaveKey(String),
    RemoveKey,
    HideKey,
    Follow(String),
    Dismiss(String),
}

#[derive(Default)]
pub struct PortsUi {
    pub query: String,
    typed_at: Option<f64>,
    sent: String,
    pub key_input: String,
    pub created: Option<String>,
}

fn plural(n: u64) -> String {
    if n == 1 {
        "1 port".into()
    } else {
        format!("{n} ports")
    }
}

fn game_row(ui: &mut egui::Ui, g: &Game, note: &str, picked: bool, out: &mut Vec<Action>) {
    let c = p();
    ui.horizontal(|ui| {
        let right = if picked { 80.0 } else { 70.0 };
        ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - right).max(40.0), 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let nw = ui.available_width() * 0.62;
            ui.allocate_ui_with_layout(Vec2::new(nw, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                line(ui, &g.name, &g.name, body(15.0), c.fg, 0.0);
            });
            line(ui, note, note, mono(10.0), c.fg3, 0.0);
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if picked {
                badge(ui, "watching", good());
            } else if pill(ui, "Watch", Pill::Outline, 28.0).on_hover_text(format!("Watch {} for new ports", g.name)).clicked() {
                out.push(Action::Pick(g.clone()));
            }
        });
    });
}

impl PortsUi {
    pub fn settings_card(&mut self, ui: &mut egui::Ui, sh: &Shared, games: &[Game], key: &str, interval: u32) -> Vec<Action> {
        let mut out = Vec::new();
        let c = p();
        card(ui, |ui| {
            card_head(ui, "New ports", "新着");
            text(ui, "Watch games, and Port Tracker tells you when vi.hails.app finds a new port of one. Nothing is downloaded until you click Follow.", 14.0, c.fg2);
            if games.is_empty() {
                text(ui, "Off: watch a game to turn it on.", 14.0, warn());
            }
            for g in games {
                ui.horizontal(|ui| {
                    dot(ui, if sh.errors.contains_key(&g.id) { bad() } else { good() });
                    ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - 84.0).max(40.0), 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        line(ui, &g.name, &g.name, body(15.0), c.fg, 0.0);
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pill(ui, "Remove", Pill::Ghost, 28.0).on_hover_text("Stop watching this game for new ports").clicked() {
                            out.push(Action::Unpick(g.id.clone()));
                        }
                    });
                });
                if let Some(e) = sh.errors.get(&g.id) {
                    text(ui, e, 13.0, bad());
                }
            }

            ui.add_space(4.0);
            let r = field(ui, &mut self.query, "search games", false, ui.available_width());
            let now = ui.input(|i| i.time);
            if r.changed() {
                self.typed_at = Some(now);
            }
            let q = self.query.trim().to_lowercase();
            if let Some(t) = self.typed_at {
                if now - t >= DEBOUNCE {
                    self.typed_at = None;
                    if q.chars().count() >= 2 && q != self.sent && !matches!(sh.searches.get(&q), Some(Ok(_))) {
                        self.sent = q.clone();
                        out.push(Action::Search(q.clone()));
                    }
                } else {
                    ui.ctx().request_repaint_after(Duration::from_secs_f64(DEBOUNCE - (now - t) + 0.02));
                }
            }
            let picked = |id: &str| games.iter().any(|g| g.id == id);
            if !picked(ports::VI_ID) {
                game_row(ui, &Game::vi(), "ports on vi.hails.app", false, &mut out);
            }
            if q.chars().count() >= 2 {
                if self.typed_at.is_some() || sh.searching.as_deref() == Some(q.as_str()) {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(12.0).color(c.b));
                        monoline(ui, "Searching...", 11.0, c.fg3);
                    });
                } else {
                    match sh.searches.get(&q) {
                        Some(Ok(hits)) if hits.is_empty() => {
                            text(ui, "No game matches.", 14.0, c.fg3);
                        }
                        Some(Ok(hits)) => {
                            for h in hits.iter().take(12) {
                                game_row(ui, &h.game, &plural(h.ports), picked(&h.game.id), &mut out);
                            }
                        }
                        Some(Err(e)) => {
                            text(ui, e, 13.0, bad());
                        }
                        None => {}
                    }
                }
            }

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                text(ui, "Check for new ports every", 14.0, c.fg);
                let mut m = clamp_interval(interval);
                ui.add(egui::Slider::new(&mut m, MIN_INTERVAL..=MAX_INTERVAL).logarithmic(true).step_by(5.0).show_value(false));
                monoline(ui, &every(m), 12.0, c.b);
                if m != clamp_interval(interval) {
                    out.push(Action::Interval(m));
                }
            });
            text(ui, "Each check asks the site once per picked game.", 12.0, c.fg3);

            ui.add_space(6.0);
            caps(ui, "Site key (optional)", 11.0, c.fg2);
            text(ui, "Without a key the site answers 15 requests per 12 minutes from your connection, and none through a VPN. A free key raises that to 50 and works from anywhere.", 13.0, c.fg3);
            if let Some(k) = self.created.clone() {
                banner(ui, good(), |ui| {
                    text(ui, "Your new key, shown in full only now:", 14.0, c.fg);
                    ui.add(egui::Label::new(egui::RichText::new(&k).font(mono(12.0)).color(c.b)).wrap());
                    text(ui, "Port Tracker saved it already. Copy it if you want to use it somewhere else too, and keep it private.", 12.0, c.fg3);
                    ui.horizontal(|ui| {
                        if pill(ui, "Copy", Pill::Primary, 30.0).clicked() {
                            ui.ctx().copy_text(k.clone());
                        }
                        if pill(ui, "Hide", Pill::Ghost, 30.0).clicked() {
                            out.push(Action::HideKey);
                        }
                    });
                });
            } else if !key.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    dot(ui, if sh.key_bad { bad() } else { good() });
                    monoline(ui, &format!("Key {}", ports::mask(key)), 12.0, c.fg);
                    if let Some(Ok(i)) = &sh.key_info {
                        if let (Some(r), Some(l)) = (i.remaining, i.limit) {
                            text(ui, &format!("{r} of {l} requests left"), 13.0, c.fg3);
                        }
                    }
                    if pill(ui, "Remove key", Pill::Ghost, 28.0).on_hover_text("Forget the key on this PC").clicked() {
                        out.push(Action::RemoveKey);
                    }
                });
                if let Some(Err(e)) = &sh.key_info {
                    text(ui, e, 13.0, bad());
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    let working = sh.key_make == KeyMake::Working;
                    if pill_ex(ui, "Get a free key", Pill::Outline, 30.0, !working, None).on_hover_text("Asks vi.hails.app for a free key and saves it here").clicked() {
                        out.push(Action::MakeKey);
                    }
                    if working {
                        ui.add(egui::Spinner::new().size(12.0).color(c.b));
                        monoline(ui, "Asking the site...", 11.0, c.fg3);
                    }
                });
                if let KeyMake::Failed(e) = &sh.key_make {
                    text(ui, e, 13.0, bad());
                }
            }
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 100.0).max(80.0);
                let hint = if key.is_empty() { "or paste a key (pt_...)" } else { "paste another key" };
                field(ui, &mut self.key_input, hint, true, w);
                let k = self.key_input.trim().to_owned();
                if pill_ex(ui, "Save key", Pill::Primary, 34.0, !k.is_empty(), Some(92.0)).clicked() {
                    out.push(Action::SaveKey(k));
                    self.key_input.clear();
                }
            });
        });
        out
    }
}

pub fn new_ports(ui: &mut egui::Ui, sh: &Shared, games: &[Game], followed: &HashSet<String>, interval: u32, since: f64) -> Vec<Action> {
    let c = p();
    let mut out = Vec::new();
    let head = if games.is_empty() {
        "No game watched. Watch games in Settings to hear about their new ports.".to_owned()
    } else {
        let names: Vec<&str> = games.iter().map(|g| g.name.as_str()).collect();
        format!("Watching {} for new ports, every {}.", names.join(", "), every(clamp_interval(interval)))
    };
    ui.add_space(4.0);
    text(ui, &head, 14.0, c.fg2);
    if let Some(t) = sh.last_check {
        monoline(ui, &format!("Last check {}", clock(t.with_timezone(&Local))), 10.0, c.fg3);
    }
    if let Some(n) = &sh.note {
        text(ui, n, 13.0, warn());
    }
    for g in games {
        if let Some(e) = sh.errors.get(&g.id) {
            text(ui, &format!("{}: {e}", g.name), 13.0, bad());
        }
    }
    if sh.store.items.is_empty() {
        ui.add_space(18.0);
        ui.vertical_centered(|ui| {
            stamp(ui, "待機中", c.b, 22.0, "new-ports");
            ui.add_space(8.0);
            caps(ui, "No new ports yet", 14.0, c.fg);
            text(ui, "Ports the site finds from now on show up here.", 15.0, c.fg2);
        });
        return out;
    }
    let mut items: Vec<&NewPort> = sh.store.items.iter().collect();
    items.sort_by_key(|p| std::cmp::Reverse(p.at));
    for (i, it) in items.into_iter().enumerate() {
        let k = crate::app::row_in(ui.ctx(), since, i);
        let r = egui::Frame::new().outer_margin(egui::Margin { left: (14.0 * (1.0 - k)) as i8, ..Default::default() }).inner_margin(egui::Margin::symmetric(2, 8)).show(ui, |ui| {
            ui.multiply_opacity(k);
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let followed_now = followed.contains(&it.repo.to_lowercase());
                let right = if followed_now { 150.0 } else { 160.0 };
                ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - right).max(50.0), 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let resp = line(ui, &it.repo, &it.repo, body(16.0), c.b, 0.0).interact(egui::Sense::click()).on_hover_text(&it.url).on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&it.url));
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill(ui, "Dismiss", Pill::Ghost, 28.0).on_hover_text("Take it off this list").clicked() {
                        out.push(Action::Dismiss(it.repo.clone()));
                    }
                    if followed_now {
                        badge(ui, "followed", good());
                    } else if pill(ui, "Follow", Pill::Primary, 28.0).on_hover_text("Add it to your repositories and download a copy").clicked() {
                        out.push(Action::Follow(it.repo.clone()));
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                badge(ui, &it.game_name, info());
                if let Some(at) = it.at {
                    monoline(ui, &format!("found {}", ago(at.with_timezone(&Local))), 10.0, c.fg3);
                }
            });
            if !it.description.is_empty() {
                clamp(ui, &it.description, body(14.0), c.fg2, 2);
            }
        });
        let rect = r.response.rect;
        ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0_f32, c.line));
    }
    out
}

#[cfg(test)]
pub mod kit {
    use eframe::egui::{self, accesskit::Role, Pos2, Rect, Vec2};

    pub struct Node {
        pub label: String,
        pub value: String,
        pub role: Role,
        pub rect: Rect,
        pub disabled: bool,
    }

    pub struct Kit {
        pub ctx: egui::Context,
        pub time: f64,
        pub nodes: Vec<Node>,
        pub copied: Vec<String>,
    }

    impl Kit {
        pub fn new() -> Kit {
            let ctx = egui::Context::default();
            crate::theme::install(&ctx);
            crate::ui::style(&ctx);
            ctx.enable_accesskit();
            Kit { ctx, time: 0.0, nodes: Vec::new(), copied: Vec::new() }
        }

        pub fn frame(&mut self, events: Vec<egui::Event>, add: &mut dyn FnMut(&mut egui::Ui)) {
            self.time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(440.0, 1600.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let out = self.ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| add(ui));
            });
            for c in &out.platform_output.commands {
                if let egui::OutputCommand::CopyText(t) = c {
                    self.copied.push(t.clone());
                }
            }
            if let Some(u) = out.platform_output.accesskit_update {
                self.nodes = u
                    .nodes
                    .iter()
                    .filter_map(|(_, n)| {
                        let b = n.bounds()?;
                        Some(Node {
                            label: n.label().unwrap_or_default().to_owned(),
                            value: n.value().unwrap_or_default().to_owned(),
                            role: n.role(),
                            rect: Rect::from_min_max(Pos2::new(b.x0 as f32, b.y0 as f32), Pos2::new(b.x1 as f32, b.y1 as f32)),
                            disabled: n.is_disabled(),
                        })
                    })
                    .collect();
                self.nodes.sort_by(|a, b| (a.rect.top(), a.rect.left()).partial_cmp(&(b.rect.top(), b.rect.left())).unwrap_or(std::cmp::Ordering::Equal));
            }
        }

        pub fn idle(&mut self, secs: f64, add: &mut dyn FnMut(&mut egui::Ui)) {
            self.time += secs;
            self.frame(vec![], add);
        }

        pub fn find(&self, label: &str, nth: usize) -> Option<&Node> {
            self.nodes.iter().filter(|n| n.label == label).nth(nth)
        }

        pub fn count(&self, label: &str) -> usize {
            self.nodes.iter().filter(|n| n.label == label).count()
        }

        pub fn of_role(&self, role: Role, nth: usize) -> Option<&Node> {
            self.nodes.iter().filter(|n| n.role == role).nth(nth)
        }

        pub fn all_text(&self) -> String {
            self.nodes.iter().map(|n| format!("{} {}", n.label, n.value)).collect::<Vec<_>>().join("\n")
        }

        pub fn click_at(&mut self, p: Pos2, add: &mut dyn FnMut(&mut egui::Ui)) {
            let press = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            self.frame(vec![egui::Event::PointerMoved(p)], add);
            self.frame(vec![press(true)], add);
            self.frame(vec![press(false)], add);
            self.frame(vec![], add);
        }

        pub fn click(&mut self, label: &str, nth: usize, add: &mut dyn FnMut(&mut egui::Ui)) {
            self.frame(vec![], add);
            let n = self.find(label, nth).unwrap_or_else(|| panic!("no control labeled {label:?} (#{nth}) in:\n{}", self.all_text()));
            assert!(!n.disabled, "{label:?} is disabled");
            let p = n.rect.center();
            self.click_at(p, add);
        }

        pub fn type_into(&mut self, role_nth: usize, text: &str, add: &mut dyn FnMut(&mut egui::Ui)) {
            let p = self.of_role(Role::TextInput, role_nth).or_else(|| self.of_role(Role::PasswordInput, 0)).expect("a text field").rect.center();
            self.click_at(p, add);
            self.frame(vec![egui::Event::Text(text.to_owned())], add);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::kit::Kit;
    use super::*;
    use crate::ports::{GameHit, KeyInfo};
    use eframe::egui::accesskit::Role;

    fn racer() -> Game {
        Game { id: "star-racer-64".into(), name: "Star Racer 64".into() }
    }

    struct Card {
        ui: PortsUi,
        sh: Shared,
        games: Vec<Game>,
        key: String,
        interval: u32,
        acts: Vec<Action>,
    }

    impl Card {
        fn new() -> Card {
            Card { ui: PortsUi::default(), sh: Shared::default(), games: Vec::new(), key: String::new(), interval: 30, acts: Vec::new() }
        }

        fn draw(&mut self) -> impl FnMut(&mut egui::Ui) + '_ {
            move |ui| {
                let a = self.ui.settings_card(ui, &self.sh, &self.games, &self.key, self.interval);
                self.acts.extend(a);
            }
        }
    }

    #[test]
    fn game_search_waits_for_typing_to_stop_then_picks() {
        let mut k = Kit::new();
        let mut c = Card::new();
        k.frame(vec![], &mut c.draw());
        assert!(k.all_text().contains("Off: watch a game"));
        k.type_into(0, "star", &mut c.draw());
        k.idle(0.1, &mut c.draw());
        assert!(c.acts.is_empty(), "no search while typing");
        k.idle(0.7, &mut c.draw());
        k.idle(0.7, &mut c.draw());
        assert_eq!(c.acts, [Action::Search("star".into())], "exactly one search once typing stops");
        c.acts.clear();
        c.sh.searches.insert("star".into(), Ok(vec![GameHit { game: racer(), ports: 28 }]));
        k.frame(vec![], &mut c.draw());
        assert!(k.all_text().contains("28 ports"));
        assert_eq!(k.count("Watch"), 2, "the VI entry and the search result");
        k.click("Watch", 1, &mut c.draw());
        assert_eq!(c.acts, [Action::Pick(racer())]);
        c.acts.clear();
        k.click("Watch", 0, &mut c.draw());
        assert_eq!(c.acts, [Action::Pick(Game::vi())]);
    }

    #[test]
    fn search_errors_show_and_nothing_is_sent_for_one_letter() {
        let mut k = Kit::new();
        let mut c = Card::new();
        k.frame(vec![], &mut c.draw());
        k.type_into(0, "s", &mut c.draw());
        k.idle(1.0, &mut c.draw());
        assert!(c.acts.is_empty());
        c.sh.searches.insert("st".into(), Err("The site could not be reached. Check the internet connection.".into()));
        k.frame(vec![egui::Event::Text("t".into())], &mut c.draw());
        k.idle(1.0, &mut c.draw());
        k.idle(0.1, &mut c.draw());
        assert_eq!(c.acts, [Action::Search("st".into())], "a failed search is asked again");
        assert!(k.all_text().contains("could not be reached"));
    }

    #[test]
    fn picked_games_can_be_removed_and_vi_is_offered_until_picked() {
        let mut k = Kit::new();
        let mut c = Card::new();
        c.games = vec![Game::vi(), racer()];
        c.sh.errors.insert("star-racer-64".into(), "The site doesn't list this game anymore.".into());
        k.frame(vec![], &mut c.draw());
        assert_eq!(k.count("Watch"), 0);
        assert!(k.find("Remove", 1).unwrap().rect.bottom() < 300.0, "rows keep their own height");
        assert!(k.all_text().contains("doesn't list this game"));
        k.click("Remove", 1, &mut c.draw());
        assert_eq!(c.acts, [Action::Unpick("star-racer-64".into())]);
    }

    #[test]
    fn interval_slider_reaches_six_hours_and_ten_minutes() {
        let mut k = Kit::new();
        let mut c = Card::new();
        k.frame(vec![], &mut c.draw());
        assert!(k.all_text().contains("30 min"));
        let r = k.of_role(Role::Slider, 0).expect("a slider").rect;
        k.click_at(egui::pos2(r.right() - 1.0, r.center().y), &mut c.draw());
        assert_eq!(c.acts.last(), Some(&Action::Interval(360)));
        c.acts.clear();
        k.click_at(egui::pos2(r.left() + 1.0, r.center().y), &mut c.draw());
        assert_eq!(c.acts.last(), Some(&Action::Interval(10)));
    }

    #[test]
    fn free_key_button_and_pasted_key() {
        let mut k = Kit::new();
        let mut c = Card::new();
        k.frame(vec![], &mut c.draw());
        assert!(k.find("Save key", 0).unwrap().disabled);
        assert!(k.find("Save key", 0).unwrap().rect.bottom() < 700.0, "rows keep their own height");
        k.click("Get a free key", 0, &mut c.draw());
        assert_eq!(c.acts, [Action::MakeKey]);
        c.acts.clear();
        c.sh.key_make = KeyMake::Working;
        k.frame(vec![], &mut c.draw());
        assert!(k.find("Get a free key", 0).unwrap().disabled, "no second request while one runs");
        c.sh.key_make = KeyMake::Failed(crate::ports::key_error(&crate::ports::Reply {
            status: 403,
            body: serde_json::json!({"error": {"code": "vpn_refused", "message": "x"}}),
            ..Default::default()
        }));
        k.frame(vec![], &mut c.draw());
        assert!(k.all_text().contains("VPN"));
        let field = k.of_role(Role::PasswordInput, 0).or_else(|| k.of_role(Role::TextInput, 1)).expect("the key field").rect.center();
        k.click_at(field, &mut c.draw());
        k.frame(vec![egui::Event::Text("pt_PASTEDpastedPASTED".into())], &mut c.draw());
        k.click("Save key", 0, &mut c.draw());
        assert_eq!(c.acts, [Action::SaveKey("pt_PASTEDpastedPASTED".into())]);
        assert!(c.ui.key_input.is_empty());
    }

    #[test]
    fn saved_key_is_masked_and_can_be_removed() {
        let mut k = Kit::new();
        let mut c = Card::new();
        c.key = "pt_SECRETsecretSECRETsecret".into();
        c.sh.key_info = Some(Ok(KeyInfo { limit: Some(50), remaining: Some(37), lapses: String::new() }));
        k.frame(vec![], &mut c.draw());
        let all = k.all_text();
        assert!(!all.contains("pt_SECRETsecretSECRETsecret"), "the full key never shows after creation");
        assert!(all.contains("pt_SECRETs…"));
        assert!(all.contains("37 of 50 requests left"));
        assert_eq!(k.count("Get a free key"), 0);
        k.click("Remove key", 0, &mut c.draw());
        assert_eq!(c.acts, [Action::RemoveKey]);
    }

    #[test]
    fn a_new_key_is_shown_once_with_copy_and_hide() {
        let mut k = Kit::new();
        let mut c = Card::new();
        c.key = "pt_NEWnewNEWnewNEWnew".into();
        c.ui.created = Some(c.key.clone());
        k.frame(vec![], &mut c.draw());
        assert!(k.all_text().contains("pt_NEWnewNEWnewNEWnew"));
        k.click("Copy", 0, &mut c.draw());
        assert_eq!(k.copied, ["pt_NEWnewNEWnewNEWnew"]);
        k.click("Hide", 0, &mut c.draw());
        assert_eq!(c.acts, [Action::HideKey]);
    }

    fn item(repo: &str, game: &Game) -> NewPort {
        NewPort {
            game: game.id.clone(),
            game_name: game.name.clone(),
            repo: repo.into(),
            url: format!("https://github.com/{repo}"),
            description: "A port".into(),
            found: None,
            at: Some(chrono::Utc::now()),
        }
    }

    #[test]
    fn new_ports_list_follows_and_dismisses() {
        let mut k = Kit::new();
        let mut sh = Shared::default();
        let games = vec![racer(), Game::vi()];
        sh.store.items = vec![item("carol/racer-recomp", &games[0]), item("frank/vi-port", &games[1]), item("Alice/Racer-PC", &games[0])];
        let followed: HashSet<String> = ["alice/racer-pc".to_owned()].into();
        let mut acts = Vec::new();
        let mut draw = |ui: &mut egui::Ui| acts.extend(new_ports(ui, &sh, &games, &followed, 30, 0.0));
        k.frame(vec![], &mut draw);
        assert_eq!(k.count("Follow"), 2, "an already followed port has no Follow button");
        assert_eq!(k.count("Dismiss"), 3);
        assert!(k.find("Dismiss", 2).unwrap().rect.bottom() < 500.0, "rows keep their own height");
        assert!(k.all_text().contains("Watching Star Racer 64, VI for new ports, every 30 min."));
        k.click("Follow", 0, &mut draw);
        k.click("Dismiss", 2, &mut draw);
        assert_eq!(acts.len(), 2);
        assert!(matches!(&acts[0], Action::Follow(_)));
        assert!(matches!(&acts[1], Action::Dismiss(_)));
    }

    #[test]
    fn a_long_description_shows_in_full_on_hover() {
        let mut k = Kit::new();
        let mut sh = Shared::default();
        let games = vec![racer()];
        let mut it = item("carol/racer-recomp", &games[0]);
        it.description = format!("Begins here. {} Ends right here.", "Much more about the port and how it runs. ".repeat(12));
        sh.store.items = vec![it];
        let followed = HashSet::new();
        let mut draw = |ui: &mut egui::Ui| {
            new_ports(ui, &sh, &games, &followed, 30, 0.0);
        };
        k.frame(vec![], &mut draw);
        k.frame(vec![], &mut draw);
        let shown = |k: &Kit| k.nodes.iter().filter(|n| n.value.starts_with("Begins here.")).count();
        assert_eq!(shown(&k), 1, "no tooltip before hovering");
        let row = k.nodes.iter().find(|n| n.value.starts_with("Begins here.")).expect("description shown").rect;
        assert!(row.height() < 60.0, "the row shows two lines only, got {row:?}");
        k.frame(vec![egui::Event::PointerMoved(row.center())], &mut draw);
        for _ in 0..30 {
            k.frame(vec![], &mut draw);
        }
        assert!(shown(&k) > 1, "hovering shows the whole description");
    }

    #[test]
    fn empty_list_explains_itself() {
        let mut k = Kit::new();
        let sh = Shared::default();
        let followed = HashSet::new();
        let mut draw = |ui: &mut egui::Ui| {
            new_ports(ui, &sh, &[], &followed, 30, 0.0);
        };
        k.frame(vec![], &mut draw);
        assert!(k.all_text().contains("No game watched"));
        assert!(k.all_text().contains("No new ports yet"));
    }
}
