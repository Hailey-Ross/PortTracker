use crate::ports::{self, clamp_interval, every, Game, KeyMake, NewPort, Shared, MAX_INTERVAL, MIN_INTERVAL};
use crate::ui::*;
use chrono::Local;
use eframe::egui::{self, CornerRadius, Margin, RichText};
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
    ui.horizontal(|ui| {
        ui.label(RichText::new(&g.name).size(12.0));
        ui.label(RichText::new(note).size(11.0).color(MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if picked {
                badge(ui, "watching", GREEN);
            } else if ui.small_button("Watch").on_hover_text(format!("Watch {} for new ports", g.name)).clicked() {
                out.push(Action::Pick(g.clone()));
            }
        });
    });
}

impl PortsUi {
    pub fn settings_card(&mut self, ui: &mut egui::Ui, sh: &Shared, games: &[Game], key: &str, interval: u32) -> Vec<Action> {
        let mut out = Vec::new();
        card(ui, |ui| {
            ui.label(RichText::new("New ports").size(13.0).strong());
            ui.label(RichText::new("Watch games, and Port Tracker tells you when vi.hails.app finds a new port of one. Nothing is downloaded until you click Follow.").size(12.0).color(MUTED));
            if games.is_empty() {
                ui.label(RichText::new("Off: watch a game to turn it on.").size(12.0).color(AMBER));
            }
            for g in games {
                ui.horizontal(|ui| {
                    dot(ui, if sh.errors.contains_key(&g.id) { RED } else { GREEN });
                    ui.label(RichText::new(&g.name).size(12.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Remove").on_hover_text("Stop watching this game for new ports").clicked() {
                            out.push(Action::Unpick(g.id.clone()));
                        }
                    });
                });
                if let Some(e) = sh.errors.get(&g.id) {
                    ui.add(egui::Label::new(RichText::new(e).size(11.0).color(RED)).wrap());
                }
            }

            ui.add_space(4.0);
            let r = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("search games").desired_width(ui.available_width()));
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
                        ui.add(egui::Spinner::new().size(12.0).color(BLUE));
                        ui.label(RichText::new("Searching...").size(12.0).color(MUTED));
                    });
                } else {
                    match sh.searches.get(&q) {
                        Some(Ok(hits)) if hits.is_empty() => {
                            ui.label(RichText::new("No game matches.").size(12.0).color(MUTED));
                        }
                        Some(Ok(hits)) => {
                            for h in hits.iter().take(12) {
                                game_row(ui, &h.game, &plural(h.ports), picked(&h.game.id), &mut out);
                            }
                        }
                        Some(Err(e)) => {
                            ui.add(egui::Label::new(RichText::new(e).size(12.0).color(RED)).wrap());
                        }
                        None => {}
                    }
                }
            }

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Check for new ports every").size(12.0));
                let mut m = clamp_interval(interval);
                ui.add(egui::Slider::new(&mut m, MIN_INTERVAL..=MAX_INTERVAL).logarithmic(true).step_by(5.0).show_value(false));
                ui.label(RichText::new(every(m)).size(12.0));
                if m != clamp_interval(interval) {
                    out.push(Action::Interval(m));
                }
            });
            ui.label(RichText::new("Each check asks the site once per picked game.").size(11.0).color(MUTED));

            ui.add_space(6.0);
            ui.label(RichText::new("Site key (optional)").size(12.0).strong());
            ui.label(RichText::new("Without a key the site answers 15 requests per 12 minutes from your connection, and none through a VPN. A free key raises that to 50 and works from anywhere.").size(12.0).color(MUTED));
            if let Some(k) = self.created.clone() {
                banner(ui, GREEN, |ui| {
                    ui.label(RichText::new("Your new key, shown in full only now:").size(12.0).strong());
                    ui.add(egui::Label::new(RichText::new(&k).monospace().size(12.0)).wrap());
                    ui.label(RichText::new("Port Tracker saved it already. Copy it if you want to use it somewhere else too, and keep it private.").size(11.0).color(MUTED));
                    ui.horizontal(|ui| {
                        if ui.button("Copy").clicked() {
                            ui.ctx().copy_text(k.clone());
                        }
                        if ui.button("Hide").clicked() {
                            out.push(Action::HideKey);
                        }
                    });
                });
            } else if !key.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    dot(ui, if sh.key_bad { RED } else { GREEN });
                    ui.label(RichText::new(format!("Key {}", ports::mask(key))).size(12.0).monospace());
                    if let Some(Ok(i)) = &sh.key_info {
                        if let (Some(r), Some(l)) = (i.remaining, i.limit) {
                            ui.label(RichText::new(format!("{r} of {l} requests left")).size(12.0).color(MUTED));
                        }
                    }
                    if ui.small_button("Remove key").on_hover_text("Forget the key on this PC").clicked() {
                        out.push(Action::RemoveKey);
                    }
                });
                if let Some(Err(e)) = &sh.key_info {
                    ui.add(egui::Label::new(RichText::new(e).size(11.0).color(RED)).wrap());
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    let working = sh.key_make == KeyMake::Working;
                    if ui.add_enabled(!working, egui::Button::new("Get a free key")).on_hover_text("Asks vi.hails.app for a free key and saves it here").clicked() {
                        out.push(Action::MakeKey);
                    }
                    if working {
                        ui.add(egui::Spinner::new().size(12.0).color(BLUE));
                        ui.label(RichText::new("Asking the site...").size(12.0).color(MUTED));
                    }
                });
                if let KeyMake::Failed(e) = &sh.key_make {
                    ui.add(egui::Label::new(RichText::new(e).size(12.0).color(RED)).wrap());
                }
            }
            ui.horizontal_wrapped(|ui| {
                let w = (ui.available_width() - 90.0).max(120.0);
                let hint = if key.is_empty() { "or paste a key (pt_...)" } else { "paste another key" };
                ui.add(egui::TextEdit::singleline(&mut self.key_input).password(true).hint_text(hint).desired_width(w));
                let k = self.key_input.trim().to_owned();
                if ui.add_enabled(!k.is_empty(), egui::Button::new("Save key")).clicked() {
                    out.push(Action::SaveKey(k));
                    self.key_input.clear();
                }
            });
        });
        out
    }
}

pub fn new_ports(ui: &mut egui::Ui, sh: &Shared, games: &[Game], followed: &HashSet<String>, interval: u32) -> Vec<Action> {
    let mut out = Vec::new();
    let head = if games.is_empty() {
        "No game watched. Watch games in Settings to hear about their new ports.".to_owned()
    } else {
        let names: Vec<&str> = games.iter().map(|g| g.name.as_str()).collect();
        format!("Watching {} for new ports, every {}.", names.join(", "), every(clamp_interval(interval)))
    };
    ui.add(egui::Label::new(RichText::new(head).size(12.0).color(MUTED)).wrap());
    if let Some(t) = sh.last_check {
        ui.label(RichText::new(format!("Last check {}", clock(t.with_timezone(&Local)))).size(11.0).color(MUTED));
    }
    if let Some(n) = &sh.note {
        ui.add(egui::Label::new(RichText::new(n).size(12.0).color(AMBER)).wrap());
    }
    for g in games {
        if let Some(e) = sh.errors.get(&g.id) {
            ui.add(egui::Label::new(RichText::new(format!("{}: {e}", g.name)).size(12.0).color(RED)).wrap());
        }
    }
    if sh.store.items.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new("No new ports yet. Ports the site finds from now on show up here.").color(MUTED));
        return out;
    }
    let mut items: Vec<&NewPort> = sh.store.items.iter().collect();
    items.sort_by_key(|p| std::cmp::Reverse(p.at));
    for p in items {
        ui.add_space(2.0);
        egui::Frame::new().fill(CARD).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(10, 7)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if ui.small_button("Dismiss").on_hover_text("Take it off this list").clicked() {
                    out.push(Action::Dismiss(p.repo.clone()));
                }
                if followed.contains(&p.repo.to_lowercase()) {
                    badge(ui, "followed", GREEN);
                } else if ui.small_button("Follow").on_hover_text("Add it to your repositories and download a copy").clicked() {
                    out.push(Action::Follow(p.repo.clone()));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    ui.hyperlink_to(RichText::new(&p.repo).size(13.0).strong(), &p.url).on_hover_text(&p.url);
                });
            });
            ui.horizontal_wrapped(|ui| {
                badge(ui, &p.game_name, BLUE);
                if let Some(at) = p.at {
                    ui.label(RichText::new(format!("found {}", ago(at.with_timezone(&Local)))).size(11.0).color(MUTED));
                }
            });
            if !p.description.is_empty() {
                ui.add(egui::Label::new(RichText::new(&p.description).size(12.0).color(MUTED)).wrap());
            }
        });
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
        let mut draw = |ui: &mut egui::Ui| acts.extend(new_ports(ui, &sh, &games, &followed, 30));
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
    fn empty_list_explains_itself() {
        let mut k = Kit::new();
        let sh = Shared::default();
        let followed = HashSet::new();
        let mut draw = |ui: &mut egui::Ui| {
            new_ports(ui, &sh, &[], &followed, 30);
        };
        k.frame(vec![], &mut draw);
        assert!(k.all_text().contains("No game watched"));
        assert!(k.all_text().contains("No new ports yet"));
    }
}
