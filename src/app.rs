use crate::data::{self, Event, Kind, Pass, Repo, RequestResult, Status};
use crate::ports::{self, Cmd, Ports};
use crate::ports_ui::{self, Action, PortsUi};
use crate::settings::Settings;
use crate::supervisor::{SupState, Supervisor};
use crate::system;
use crate::ui::*;
use crate::update::{self, UpdateState, Updater};
use chrono::{DateTime, Local, TimeZone};
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Sense, Vec2};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_HIDE, SW_SHOW};

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Activity,
    Repos,
    NewPorts,
}

#[derive(PartialEq, Clone, Copy)]
enum View {
    Main,
    Settings,
}

struct Pending {
    id: String,
    label: String,
}

pub struct App {
    dir: PathBuf,
    sup: Supervisor,
    upd: Updater,
    settings: Settings,
    status: Option<Status>,
    repos: Vec<Repo>,
    heads: HashMap<String, String>,
    events: Vec<Event>,
    passes: Vec<Pass>,
    feed: Vec<Event>,
    results: HashMap<String, RequestResult>,
    stamps: HashMap<String, Option<(u64, Option<SystemTime>)>>,
    last_read: Instant,
    tab: Tab,
    view: View,
    add_text: String,
    add_note: Option<(bool, String)>,
    pending: Vec<Pending>,
    search: String,
    on_top: bool,
    check_asked: Option<DateTime<Local>>,
    expanded: Option<String>,
    edit_branch: String,
    edit_paths: String,
    confirm_remove: bool,
    remove_delete: bool,
    token_input: String,
    token_help: bool,
    folder_note: Option<String>,
    close_prompt: bool,
    hwnd: isize,
    _tray: Option<TrayIcon>,
    git_ok: bool,
    seq: u32,
    ports: Ports,
    pui: PortsUi,
    was_settings: bool,
}

fn ports_config(s: &Settings) -> ports::Config {
    ports::Config { games: s.games.clone(), key: s.site_key.clone(), interval_min: s.ports_interval_min, notify: s.notify }
}

fn show(hwnd: isize) {
    unsafe {
        ShowWindow(hwnd as _, SW_SHOW);
        SetForegroundWindow(hwnd as _);
    }
}

fn hide(hwnd: isize) {
    unsafe {
        ShowWindow(hwnd as _, SW_HIDE);
    }
}

fn window_handle(cc: &eframe::CreationContext<'_>) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

fn make_tray(hwnd: isize, dir: PathBuf) -> Option<TrayIcon> {
    let open = MenuItem::new("Open Port Tracker", true, None);
    let check = MenuItem::new("Check now", true, None);
    let quit = MenuItem::new("Quit", true, None);
    let menu = Menu::new();
    menu.append(&open).ok()?;
    menu.append(&check).ok()?;
    menu.append(&quit).ok()?;
    let icon = tray_icon::Icon::from_rgba(crate::radar::radar_rgba(32), 32, 32).ok()?;
    let tray = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("Port Tracker").with_icon(icon).build().ok()?;
    let (open_id, check_id, quit_id) = (open.id().clone(), check.id().clone(), quit.id().clone());
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        if e.id == open_id {
            show(hwnd);
        } else if e.id == check_id {
            let _ = std::fs::write(dir.join("check-now.flag"), b"");
        } else if e.id == quit_id {
            std::process::exit(0);
        }
    }));
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            show(hwnd);
        }
    }));
    Some(tray)
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, dir: PathBuf) -> App {
        style(&cc.egui_ctx);
        let settings = Settings::load(&dir);
        let hwnd = window_handle(cc);
        let tray = make_tray(hwnd, dir.clone());
        let ports = Ports::start(dir.clone(), ports_config(&settings));
        let mut a = App {
            sup: Supervisor::start(dir.clone()),
            upd: Updater::start(settings.channel.clone()),
            settings,
            dir,
            status: None,
            repos: Vec::new(),
            heads: HashMap::new(),
            events: Vec::new(),
            passes: Vec::new(),
            feed: Vec::new(),
            results: HashMap::new(),
            stamps: HashMap::new(),
            last_read: Instant::now(),
            tab: Tab::Activity,
            view: View::Main,
            add_text: String::new(),
            add_note: None,
            pending: Vec::new(),
            search: String::new(),
            on_top: false,
            check_asked: None,
            expanded: None,
            edit_branch: String::new(),
            edit_paths: String::new(),
            confirm_remove: false,
            remove_delete: false,
            token_input: String::new(),
            token_help: false,
            folder_note: None,
            close_prompt: false,
            hwnd,
            _tray: tray,
            git_ok: system::has_program("git"),
            seq: 0,
            ports,
            pui: PortsUi::default(),
            was_settings: false,
        };
        a.reload();
        a
    }

    fn reload(&mut self) {
        self.last_read = Instant::now();
        let dir = self.dir.clone();
        let mut changed = |name: &str| {
            let stamp = std::fs::metadata(dir.join(name)).ok().map(|m| (m.len(), m.modified().ok()));
            let old = self.stamps.insert(name.to_owned(), stamp);
            old.is_none() || old.flatten() != stamp
        };
        let st = changed("status.json");
        let repos = changed("repos.json");
        let heads = changed("state.json");
        let log = changed("watch.log");
        let res = changed("results.json");
        let passes = changed("passes.json");
        if st {
            match data::read_status(&self.dir) {
                Some(s) => self.status = Some(s),
                None => {
                    self.stamps.remove("status.json");
                }
            }
        }
        if repos {
            match data::read_repos(&self.dir) {
                Some(r) => self.repos = r,
                None => {
                    if self.dir.join("repos.json").exists() {
                        self.stamps.remove("repos.json");
                    }
                }
            }
        }
        if heads {
            self.heads = data::read_heads(&self.dir);
        }
        if log {
            self.events = data::read_events(&self.dir, 300);
        }
        if log || repos {
            data::apply_renames(&mut self.events, &self.repos);
        }
        if res {
            self.results = data::read_results(&self.dir);
        }
        if passes {
            match data::read_passes(&self.dir) {
                Some(p) => self.passes = p,
                None => {
                    if self.dir.join("passes.json").exists() {
                        self.stamps.remove("passes.json");
                    }
                }
            }
        }
        if log || passes {
            self.feed = build_feed(&self.events, &self.passes);
        }
    }

    fn save_settings(&mut self) {
        let _ = self.settings.save(&self.dir);
        self.ports.configure(ports_config(&self.settings));
    }

    fn ports_actions(&mut self, acts: Vec<Action>) {
        for a in acts {
            match a {
                Action::Pick(g) => {
                    if !self.settings.games.iter().any(|x| x.id == g.id) {
                        self.ports.pick(&g);
                        self.settings.games.push(g);
                        self.save_settings();
                    }
                }
                Action::Unpick(id) => {
                    self.settings.games.retain(|g| g.id != id);
                    self.ports.forget(&id);
                    self.save_settings();
                }
                Action::Search(q) => self.ports.send(Cmd::Search(q)),
                Action::Interval(m) => {
                    self.settings.ports_interval_min = m;
                    self.save_settings();
                }
                Action::MakeKey => self.ports.make_key(),
                Action::SaveKey(k) => {
                    self.settings.site_key = k;
                    self.pui.created = None;
                    self.save_settings();
                    self.ports.send(Cmd::KeyInfo);
                }
                Action::RemoveKey => {
                    self.settings.site_key.clear();
                    self.pui.created = None;
                    self.save_settings();
                }
                Action::HideKey => self.pui.created = None,
                Action::Follow(repo) => {
                    self.add_text = repo.clone();
                    self.add_repo();
                    if self.add_note.is_none() {
                        self.ports.dismiss(&repo);
                    }
                }
                Action::Dismiss(repo) => self.ports.dismiss(&repo),
            }
        }
    }

    fn take_new_key(&mut self) {
        let made = self.ports.shared.lock().unwrap().new_key.take();
        if let Some(k) = made {
            self.settings.site_key = k.clone();
            self.pui.created = Some(k);
            self.save_settings();
            self.ports.send(Cmd::KeyInfo);
        }
    }

    fn request(&mut self, op: &str, repo: &str, extra: Value, label: String) {
        self.seq += 1;
        let id = format!("{}-{}", Local::now().format("%H%M%S%3f"), self.seq);
        let mut line = json!({ "id": id, "op": op, "repo": repo });
        if let (Value::Object(m), Value::Object(e)) = (&mut line, extra) {
            m.extend(e);
        }
        let written = OpenOptions::new().create(true).append(true).open(self.dir.join("requests.jsonl")).and_then(|mut f| writeln!(f, "{line}"));
        match written {
            Ok(()) => self.pending.push(Pending { id, label }),
            Err(e) => self.add_note = Some((false, format!("could not send the request: {e}"))),
        }
    }

    fn add_repo(&mut self) {
        let key = match data::normalize_repo(&self.add_text) {
            Ok(k) => k,
            Err(e) => {
                self.add_note = Some((false, e.to_owned()));
                return;
            }
        };
        let low = key.to_lowercase();
        if let Some(r) = self.repos.iter().find(|r| r.id() == low) {
            self.add_note = Some((true, format!("{} is already followed ({})", r.key, r.clone)));
            return;
        }
        self.add_note = None;
        self.add_text.clear();
        self.request("add", &key, json!({}), format!("Adding {key}"));
    }

    fn check_now(&mut self) {
        let _ = std::fs::write(self.dir.join("check-now.flag"), b"");
        self.check_asked = Some(Local::now());
    }

    fn check_pending(&self, now: DateTime<Local>) -> bool {
        self.check_asked.is_some_and(|a| (now - a).num_minutes() < 10 && !self.passes.last().is_some_and(|p| p.ended.with_timezone(&Local) >= a))
    }
}

fn tab_bar(ui: &mut egui::Ui, tab: &mut Tab, repos: usize, new_ports: Option<usize>, search: &mut String) {
    ui.horizontal(|ui| {
        ui.selectable_value(tab, Tab::Activity, RichText::new("Activity").size(13.0));
        ui.selectable_value(tab, Tab::Repos, RichText::new(format!("Repositories ({repos})")).size(13.0));
        if let Some(n) = new_ports {
            let label = if n > 0 { format!("New ports ({n})") } else { "New ports".to_owned() };
            ui.selectable_value(tab, Tab::NewPorts, RichText::new(label).size(13.0));
        }
        if *tab == Tab::Repos {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let w = ui.available_width().clamp(60.0, 130.0);
                ui.add(egui::TextEdit::singleline(search).hint_text("filter").desired_width(w));
            });
        }
    });
}

fn build_feed(events: &[Event], passes: &[Pass]) -> Vec<Event> {
    let mut rows: Vec<Event> = events.to_vec();
    let mut quiet: Vec<&Pass> = Vec::new();
    let flush = |quiet: &mut Vec<&Pass>, rows: &mut Vec<Event>| {
        let (Some(first), Some(last)) = (quiet.first(), quiet.last()) else { return };
        let at = last.ended.with_timezone(&Local);
        let (title, detail) = if quiet.len() == 1 {
            (format!("Checked {} repositories: nothing new", last.checked), format!("{}, {} s", last.why, last.seconds()))
        } else {
            (format!("{} quiet passes: nothing new", quiet.len()), format!("{} to {}", clock(first.ended.with_timezone(&Local)), clock(at)))
        };
        rows.push(Event { at, kind: Kind::Pass, repo: String::new(), title, detail, commits: 0, marked: None, lines: Vec::new() });
        quiet.clear();
    };
    for p in passes {
        if p.news.is_empty() {
            quiet.push(p);
            continue;
        }
        flush(&mut quiet, &mut rows);
        rows.push(Event {
            at: p.ended.with_timezone(&Local),
            kind: Kind::Pass,
            repo: String::new(),
            title: format!("Checked {} repositories: {}", p.checked, p.found()),
            detail: format!("{}, {} s", p.why, p.seconds()),
            commits: 0,
            marked: None,
            lines: Vec::new(),
        });
    }
    flush(&mut quiet, &mut rows);
    rows.sort_by(|a, b| b.at.cmp(&a.at));
    rows
}

fn kind_color(k: Kind) -> Color32 {
    match k {
        Kind::Commits => GREEN,
        Kind::Clone | Kind::Added | Kind::Back => BLUE,
        Kind::Change | Kind::Renamed => VIOLET,
        Kind::Gone | Kind::Dmca => AMBER,
        Kind::Error => RED,
        Kind::Pass => MUTED,
    }
}

fn status_text(st: Option<&Status>, running: bool, sup: &SupState, now: DateTime<Local>) -> (String, Color32, String) {
    if !running {
        return ("Watcher not running".into(), RED, sup.last_exit.clone().unwrap_or_else(|| "starting".into()));
    }
    let Some(s) = st else { return ("Starting...".into(), BLUE, String::new()) };
    let stale = s.updated.map(|u| (now - u.with_timezone(&Local)).num_minutes()).unwrap_or(0);
    match s.phase.as_str() {
        "waiting" => {
            let left = s.next_pass.map(|n| (n.with_timezone(&Local) - now).num_seconds()).unwrap_or(0);
            (format!("Idle, next pass in {}", mmss(left)), GREEN, String::new())
        }
        "checking" if stale >= 10 => (format!("No progress for {stale} min"), AMBER, format!("stuck at {} ({}/{})", s.detail, s.done, s.total)),
        "checking" => (format!("Checking {}/{}", s.done, s.total), BLUE, s.detail.clone()),
        "cloning" => ("Copying".into(), BLUE, s.detail.clone()),
        "setup" => ("Waiting for a folder".into(), AMBER, String::new()),
        "starting" => ("Starting...".into(), BLUE, String::new()),
        other => (other.to_owned(), MUTED, String::new()),
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.last_read.elapsed() >= Duration::from_secs(1) {
            self.reload();
        }
        self.take_new_key();
        let in_settings = self.view == View::Settings;
        if in_settings && !self.was_settings && !self.settings.site_key.is_empty() {
            self.ports.send(Cmd::KeyInfo);
        }
        if !in_settings && self.was_settings {
            self.pui.created = None;
        }
        self.was_settings = in_settings;
        if ctx.input(|i| i.viewport().close_requested()) {
            match self.settings.close_action.as_str() {
                "stop" => {}
                "tray" => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    hide(self.hwnd);
                }
                _ => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    self.close_prompt = true;
                }
            }
        }
        let sup = self.sup.state.lock().unwrap().clone();
        let now = Local::now();
        let st = self.status.clone();
        let running = sup.pid.is_some() || sup.adopted;
        let phase = st.as_ref().map(|s| s.phase.clone()).unwrap_or_default();
        let busy = running && matches!(phase.as_str(), "checking" | "cloning" | "starting");
        let needs_folder = self.settings.clones_dir.is_none();

        egui::TopBottomPanel::top("head").frame(egui::Frame::new().fill(BG).inner_margin(Margin::symmetric(14, 10))).show(ctx, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                {
                    let gear = if self.view == View::Settings { "Done" } else { "Settings" };
                    if !needs_folder && ui.button(gear).clicked() {
                        self.view = if self.view == View::Settings { View::Main } else { View::Settings };
                    }
                    if ui.selectable_label(self.on_top, if self.on_top { "Pinned" } else { "Pin" }).on_hover_text("Keep this window above the others").clicked() {
                        self.on_top = !self.on_top;
                        let lvl = if self.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
                        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(lvl));
                    }
                    if !needs_folder && self.view == View::Main {
                        let asked = self.check_pending(now);
                        let label = if asked { if busy { "Checking..." } else { "Starting..." } } else { "Check now" };
                        if ui.add_enabled(running && phase == "waiting" && !asked, egui::Button::new(label)).on_hover_text("Start the next pass now").clicked() {
                            self.check_now();
                        }
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    radar(ui, busy, running);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.add(egui::Label::new(RichText::new("Port Tracker").size(17.0).strong()).truncate());
                        ui.add(egui::Label::new(RichText::new(format!("{} repositories followed", self.repos.len())).size(11.0).color(MUTED)).truncate());
                    });
                });
            });
        });

        egui::TopBottomPanel::bottom("foot").frame(egui::Frame::new().fill(BG).inner_margin(Margin::symmetric(14, 6))).show(ctx, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let text = if sup.pid.is_some() {
                    "Watcher running".to_owned()
                } else if sup.adopted {
                    "Another watcher is running; taken over when it stops".to_owned()
                } else if let Some(at) = sup.restart_at {
                    format!("Watcher stopped; starting again in {} s", at.saturating_duration_since(Instant::now()).as_secs())
                } else {
                    "Starting the watcher...".to_owned()
                };
                {
                    ui.label(RichText::new(format!("v{}", update::VERSION)).size(11.0).color(MUTED));
                    if ui.small_button("Log").on_hover_text("Open the watcher's log").clicked() {
                        system::open_file(&self.dir.join("watch.log"));
                    }
                    if sup.pid.is_some() && ui.small_button("Restart").on_hover_text("Stop the watcher and start it again").clicked() {
                        self.sup.restart();
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(text).size(11.0).color(MUTED)).truncate());
                });
            });
        });

        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(Margin { left: 14, right: 14, top: 2, bottom: 6 })).show(ctx, |ui| {
            if needs_folder {
                self.setup_view(ui);
            } else if self.view == View::Settings {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.settings_view(ui));
            } else {
                self.main_view(ui, st.as_ref(), running, busy, &phase, &sup, now);
            }
        });

        if self.close_prompt {
            self.close_dialog(ctx);
        }
        let fast = busy || !self.pending.is_empty() || self.ports.busy() || matches!(&*self.upd.state.lock().unwrap(), UpdateState::Downloading(_) | UpdateState::Checking);
        ctx.request_repaint_after(if fast { Duration::from_millis(80) } else { Duration::from_millis(1000) });
    }
}

impl App {
    fn close_dialog(&mut self, ctx: &egui::Context) {
        egui::Window::new("When you close the window")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label("Should Port Tracker keep following your repositories from the system tray, or stop?");
                ui.label(RichText::new("You can change this later in Settings.").size(12.0).color(MUTED));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Keep running in the tray").clicked() {
                        self.settings.close_action = "tray".into();
                        self.save_settings();
                        self.close_prompt = false;
                        hide(self.hwnd);
                    }
                    if ui.button("Stop Port Tracker").clicked() {
                        self.settings.close_action = "stop".into();
                        self.save_settings();
                        self.close_prompt = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.button("Cancel").clicked() {
                        self.close_prompt = false;
                    }
                });
            });
    }

    fn pick_folder(&mut self) -> Option<String> {
        let mut dialog = rfd::FileDialog::new().set_title("Choose a folder for your copies");
        if let Some(d) = &self.settings.clones_dir {
            dialog = dialog.set_directory(d);
        }
        dialog.pick_folder().map(|p| p.to_string_lossy().into_owned())
    }

    fn setup_view(&mut self, ui: &mut egui::Ui) {
        ui.add_space(30.0);
        card(ui, |ui| {
            ui.label(RichText::new("Welcome to Port Tracker").size(18.0).strong());
            ui.add_space(4.0);
            ui.label("Port Tracker keeps copies of the GitHub repositories you follow and brings them up to date by itself.");
            ui.add_space(6.0);
            ui.label("First, choose a folder where the copies will be kept. Each repository gets its own folder inside it.");
            ui.add_space(10.0);
            if ui.add(egui::Button::new(RichText::new("Choose a folder...").size(14.0)).min_size(Vec2::new(160.0, 30.0))).clicked() {
                if let Some(d) = self.pick_folder() {
                    self.settings.clones_dir = Some(d);
                    self.save_settings();
                }
            }
        });
        if !self.git_ok {
            ui.add_space(8.0);
            self.git_banner(ui);
        }
    }

    fn git_banner(&self, ui: &mut egui::Ui) {
        banner(ui, RED, |ui| {
            ui.label(RichText::new("Git is not installed").strong());
            ui.label(RichText::new("Port Tracker uses Git to make and update copies. Install Git for Windows, then restart Port Tracker.").size(12.0));
            ui.hyperlink_to("Download Git for Windows", "https://git-scm.com/download/win");
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn main_view(&mut self, ui: &mut egui::Ui, st: Option<&Status>, running: bool, busy: bool, phase: &str, sup: &SupState, now: DateTime<Local>) {
        if !self.git_ok {
            self.git_banner(ui);
            ui.add_space(4.0);
        }
        self.update_banner(ui);
        if st.is_some_and(|s| s.auth == "none") {
            banner(ui, AMBER, |ui| {
                ui.label(RichText::new("Sign in to GitHub").strong());
                ui.label(RichText::new("Checks are slower and limited without it. Run  gh auth login  in a terminal (GitHub CLI), or add a token in Settings.").size(12.0));
                ui.horizontal_wrapped(|ui| {
                    ui.hyperlink_to("Get the GitHub CLI", "https://cli.github.com/");
                    if ui.small_button("Add a token").clicked() {
                        self.view = View::Settings;
                        self.token_help = true;
                    }
                });
            });
            ui.add_space(4.0);
        }

        card(ui, |ui| {
            let (title, color, sub) = status_text(st, running, sup, now);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                let pulse = if busy { 0.6 + 0.4 * ((ui.input(|i| i.time) * 4.0).sin() as f32).abs() } else { 1.0 };
                ui.painter().circle_filled(rect.center(), 4.5, color.gamma_multiply(pulse));
                ui.add(egui::Label::new(RichText::new(title).size(15.0).strong()).wrap());
            });
            if let Some(s) = st.filter(|_| busy) {
                let f = if s.total > 0 { s.done as f32 / s.total as f32 } else { 0.0 };
                ui.add(egui::ProgressBar::new(f).desired_height(5.0).fill(GREEN));
            }
            if !sub.is_empty() {
                ui.label(RichText::new(sub).size(12.0).color(MUTED));
            }
            if let Some(p) = self.passes.last() {
                let at = p.ended.with_timezone(&Local);
                let fresh = (now - at).num_seconds() < 20;
                let text = format!("Last pass {} ({}, {} s): {}", clock(at), p.why, p.seconds(), p.found());
                ui.label(RichText::new(text).size(12.0).color(if fresh { GREEN } else { TEXT }));
            }
        });

        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            let dmca = self.repos.iter().filter(|r| r.dmca.is_some()).count();
            let gone = self.repos.iter().filter(|r| r.gone.is_some()).count();
            let paused = self.repos.iter().filter(|r| r.paused && r.dmca.is_none() && r.gone.is_none()).count();
            chip(ui, GREEN, &format!("{} followed", self.repos.len() - dmca - gone - paused), "Checked every pass");
            if paused > 0 {
                chip(ui, BLUE, &format!("{paused} paused"), "Skipped until resumed");
            }
            if dmca > 0 {
                chip(ui, AMBER, &format!("{dmca} DMCA"), "Taken down; asked again once an hour; the copy is kept");
            }
            if gone > 0 {
                chip(ui, MUTED, &format!("{gone} gone"), "Deleted or private; asked again once an hour; the copy is kept");
            }
        });

        ui.add_space(4.0);
        card(ui, |ui| {
            ui.label(RichText::new("Add a repository").size(13.0).strong());
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 62.0).max(60.0);
                let r = ui.add(egui::TextEdit::singleline(&mut self.add_text).hint_text("owner/repo or a GitHub link").desired_width(w));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if r.changed() {
                    self.add_note = None;
                }
                let can = !self.add_text.trim().is_empty();
                if ui.add_enabled(can, egui::Button::new("Add")).clicked() || (enter && can) {
                    self.add_repo();
                }
            });
            if let Some((ok, t)) = &self.add_note {
                ui.label(RichText::new(t).size(12.0).color(if *ok { MUTED } else { RED }));
            }
            let mut clear = Vec::new();
            for p in &self.pending {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    let res = self.results.get(&p.id);
                    if res.is_some() && ui.small_button("x").on_hover_text("Clear").clicked() {
                        clear.push(p.id.clone());
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| match res {
                        Some(r) => {
                            badge(ui, if r.ok { "done" } else { "failed" }, if r.ok { GREEN } else { RED });
                            ui.add(egui::Label::new(RichText::new(format!("{}: {}", p.label, r.text)).size(12.0)).wrap());
                        }
                        None => {
                            ui.add(egui::Spinner::new().size(12.0).color(BLUE));
                            let when = if running && phase == "waiting" { "starting" } else { "after the pass under way" };
                            ui.add(egui::Label::new(RichText::new(format!("{} ({when})", p.label)).size(12.0).color(MUTED)).wrap());
                        }
                    });
                });
            }
            self.pending.retain(|p| !clear.contains(&p.id));
        });

        ui.add_space(4.0);
        let new_count = self.ports.shared.lock().unwrap().store.items.len();
        let show_new = (!self.settings.games.is_empty() || new_count > 0).then_some(new_count);
        if show_new.is_none() && self.tab == Tab::NewPorts {
            self.tab = Tab::Activity;
        }
        tab_bar(ui, &mut self.tab, self.repos.len(), show_new, &mut self.search);
        ui.add_space(2.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.tab {
            Tab::Activity => self.activity(ui),
            Tab::Repos => self.repo_list(ui),
            Tab::NewPorts => {
                let followed: HashSet<String> = self.repos.iter().map(|r| r.id()).collect();
                let acts = {
                    let sh = self.ports.shared.lock().unwrap();
                    ports_ui::new_ports(ui, &sh, &self.settings.games, &followed, self.settings.ports_interval_min)
                };
                self.ports_actions(acts);
            }
        });
    }

    fn update_banner(&mut self, ui: &mut egui::Ui) {
        let state = self.upd.state.lock().unwrap().clone();
        match state {
            UpdateState::Available(r) if self.upd.dismissed.as_deref() != Some(r.commit.as_str()) => {
                banner(ui, GREEN, |ui| {
                    let what = if self.settings.channel == "dev" { format!("A new dev build is ready ({})", r.title) } else { format!("Version {} is ready", r.version) };
                    ui.label(RichText::new(what).strong());
                    if !r.notes.is_empty() {
                        ui.label(RichText::new(r.notes.lines().take(3).collect::<Vec<_>>().join("\n")).size(12.0).color(MUTED));
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Install and restart").clicked() {
                            self.upd.install();
                        }
                        if ui.small_button("Later").clicked() {
                            self.upd.dismissed = Some(r.commit.clone());
                        }
                    });
                });
                ui.add_space(4.0);
            }
            UpdateState::Downloading(r) => {
                banner(ui, GREEN, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0).color(GREEN));
                        ui.label(format!("Downloading {}; Port Tracker restarts by itself", if r.version.is_empty() { "the update" } else { &r.version }));
                    });
                });
                ui.add_space(4.0);
            }
            _ => {}
        }
    }

    fn settings_view(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        card(ui, |ui| {
            ui.label(RichText::new("Folder for copies").size(13.0).strong());
            ui.label(RichText::new(self.settings.clones_dir.clone().unwrap_or_default()).size(12.0).monospace());
            ui.horizontal(|ui| {
                if ui.button("Change...").clicked() {
                    if let Some(d) = self.pick_folder() {
                        if Some(&d) != self.settings.clones_dir.as_ref() {
                            self.settings.clones_dir = Some(d.clone());
                            self.save_settings();
                            self.folder_note = Some(d);
                        }
                    }
                }
                if let Some(d) = &self.settings.clones_dir {
                    if ui.button("Open").clicked() {
                        system::open_folder(d);
                    }
                }
            });
            banner(ui, AMBER, |ui| {
                ui.label(RichText::new("Changing the folder does not move anything. Copies already downloaded stay where they are and keep being updated there; only repositories added from now on go to the new folder.").size(12.0));
            });
            if let Some(d) = &self.folder_note {
                ui.label(RichText::new(format!("New copies now go to {d}")).size(12.0).color(GREEN));
            }
        });

        ui.add_space(4.0);
        card(ui, |ui| {
            ui.label(RichText::new("GitHub sign-in").size(13.0).strong());
            let auth = self.status.as_ref().map(|s| s.auth.clone()).unwrap_or_default();
            let (text, color) = match auth.as_str() {
                "gh" => ("Signed in through the GitHub CLI", GREEN),
                "token" => ("Using the token saved here", GREEN),
                _ => ("Not signed in: checks are slower and limited", AMBER),
            };
            ui.horizontal_wrapped(|ui| {
                dot(ui, color);
                ui.label(RichText::new(text).size(12.0));
            });
            ui.label(RichText::new("The easiest way: install the GitHub CLI and run  gh auth login  once in a terminal. Port Tracker uses that login by itself.").size(12.0).color(MUTED));
            ui.hyperlink_to("Get the GitHub CLI", "https://cli.github.com/");
            ui.add_space(6.0);
            ui.label(RichText::new("Or use a personal access token").size(12.0).strong());
            ui.horizontal_wrapped(|ui| {
                let w = (ui.available_width() - 130.0).max(120.0);
                ui.add(egui::TextEdit::singleline(&mut self.token_input).password(true).hint_text(if self.settings.token.is_empty() { "paste a token" } else { "a token is saved" }).desired_width(w));
                if ui.add_enabled(!self.token_input.trim().is_empty(), egui::Button::new("Save")).clicked() {
                    self.settings.token = self.token_input.trim().to_owned();
                    self.token_input.clear();
                    self.save_settings();
                }
                if ui.add_enabled(!self.settings.token.is_empty(), egui::Button::new("Remove")).clicked() {
                    self.settings.token.clear();
                    self.save_settings();
                }
            });
            egui::CollapsingHeader::new(RichText::new("How to make a token").size(12.0)).open(if self.token_help { Some(true) } else { None }).show(ui, |ui| {
                for (i, step) in [
                    "Open github.com and sign in.",
                    "Click your picture (top right), then Settings.",
                    "At the bottom of the left menu: Developer settings, then Personal access tokens, then Fine-grained tokens.",
                    "Click Generate new token. Give it a name (Port Tracker) and an expiration.",
                    "Under Repository access, choose Public repositories (read-only). No other permissions are needed.",
                    "Click Generate token, copy it, paste it above and press Save.",
                ]
                .iter()
                .enumerate()
                {
                    ui.label(RichText::new(format!("{}. {step}", i + 1)).size(12.0));
                }
                ui.hyperlink_to("Open the token page", "https://github.com/settings/personal-access-tokens/new");
                ui.label(RichText::new("The token is kept only on this PC, in Port Tracker's settings file. A saved token is used instead of the GitHub CLI login.").size(11.0).color(MUTED));
            });
            self.token_help = false;
        });

        ui.add_space(4.0);
        let acts = {
            let sh = self.ports.shared.lock().unwrap();
            self.pui.settings_card(ui, &sh, &self.settings.games, &self.settings.site_key, self.settings.ports_interval_min)
        };
        self.ports_actions(acts);

        ui.add_space(4.0);
        card(ui, |ui| {
            ui.label(RichText::new("Updates").size(13.0).strong());
            ui.horizontal_wrapped(|ui| {
                let mut ch = self.settings.channel.clone();
                ui.radio_value(&mut ch, "stable".to_owned(), "Stable");
                ui.radio_value(&mut ch, "dev".to_owned(), "Dev (bleeding edge)");
                if ch != self.settings.channel {
                    self.settings.channel = ch.clone();
                    self.save_settings();
                    self.upd.set_channel(&ch);
                }
            });
            let state = self.upd.state.lock().unwrap().clone();
            let line = match state {
                UpdateState::Idle => "Not checked yet".to_owned(),
                UpdateState::Checking => "Checking...".to_owned(),
                UpdateState::UpToDate => "Up to date".to_owned(),
                UpdateState::Available(r) => format!("Update available: {}", if r.title.is_empty() { r.version } else { r.title }),
                UpdateState::Downloading(_) => "Downloading the update...".to_owned(),
                UpdateState::Failed(e) => format!("Could not check: {e}"),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(line).size(12.0).color(MUTED));
                if ui.small_button("Check now").clicked() {
                    self.upd.dismissed = None;
                    self.upd.check_now();
                }
            });
            let build = if update::COMMIT.is_empty() { "local build".to_owned() } else { format!("{} build {}", update::BUILD_CHANNEL, &update::COMMIT[..update::COMMIT.len().min(7)]) };
            ui.label(RichText::new(format!("This is version {} ({build}).", update::VERSION)).size(11.0).color(MUTED));
        });

        ui.add_space(4.0);
        card(ui, |ui| {
            ui.label(RichText::new("Behavior").size(13.0).strong());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Check every").size(12.0));
                let mut m = self.settings.interval_min;
                ui.add(egui::Slider::new(&mut m, 5..=60).suffix(" min"));
                if m != self.settings.interval_min {
                    self.settings.interval_min = m;
                    self.save_settings();
                }
            });
            let mut auto = self.settings.autostart;
            if ui.checkbox(&mut auto, "Start Port Tracker when I sign in to Windows").changed() {
                if system::set_autostart(auto) {
                    self.settings.autostart = auto;
                    self.save_settings();
                }
            }
            let mut notify = self.settings.notify;
            if ui.checkbox(&mut notify, "Show a notification when a repository gets new commits or a new port is found").changed() {
                self.settings.notify = notify;
                self.save_settings();
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Closing the window").size(12.0));
                let mut c = self.settings.close_action.clone();
                egui::ComboBox::from_id_salt("close")
                    .selected_text(match c.as_str() {
                        "tray" => "keeps it running in the tray",
                        "stop" => "stops Port Tracker",
                        _ => "asks what to do",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut c, "ask".to_owned(), "asks what to do");
                        ui.selectable_value(&mut c, "tray".to_owned(), "keeps it running in the tray");
                        ui.selectable_value(&mut c, "stop".to_owned(), "stops Port Tracker");
                    });
                if c != self.settings.close_action {
                    self.settings.close_action = c;
                    self.save_settings();
                }
            });
        });
    }

    fn activity(&self, ui: &mut egui::Ui) {
        if self.feed.is_empty() {
            ui.label(RichText::new("Nothing yet. Add a repository above to start.").color(MUTED));
            return;
        }
        let mut day = String::new();
        for (i, e) in self.feed.iter().enumerate() {
            let d = if e.at.date_naive() == Local::now().date_naive() { "Today".to_owned() } else { e.at.format("%A, %b %d").to_string() };
            if d != day {
                ui.add_space(4.0);
                ui.label(RichText::new(&d).size(11.0).color(MUTED).strong());
                day = d;
            }
            let color = kind_color(e.kind);
            egui::Frame::new().fill(CARD).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(10, 7)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if e.kind == Kind::Commits {
                        if let Some(m) = e.marked.filter(|m| *m > 0) {
                            badge(ui, &format!("{m} watched"), GREEN);
                        }
                        badge(ui, &format!("{} new", e.commits), BLUE);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(3.0, 16.0), Sense::hover());
                        ui.painter().rect_filled(rect, CornerRadius::same(2), color);
                        ui.label(RichText::new(clock(e.at)).size(11.0).color(MUTED).monospace());
                        ui.add(egui::Label::new(RichText::new(&e.title).size(13.0).strong()).wrap());
                    });
                });
                if !e.detail.is_empty() && e.kind != Kind::Commits {
                    ui.add(egui::Label::new(RichText::new(&e.detail).size(12.0).color(MUTED)).wrap());
                }
                if e.kind == Kind::Commits && !e.lines.is_empty() {
                    let head = if e.detail.is_empty() { format!("{} commits", e.lines.len()) } else { e.detail.clone() };
                    egui::CollapsingHeader::new(RichText::new(head).size(11.0).color(MUTED)).id_salt(("ev", i, e.at.timestamp())).show(ui, |ui| {
                        for l in &e.lines {
                            let (sha, msg) = l.split_once(' ').unwrap_or((l, ""));
                            let mut job = egui::text::LayoutJob::default();
                            job.append(sha, 0.0, egui::TextFormat { font_id: egui::FontId::monospace(11.0), color: AMBER, ..Default::default() });
                            job.append(msg, 6.0, egui::TextFormat { font_id: egui::FontId::proportional(12.0), color: TEXT, ..Default::default() });
                            ui.add(egui::Label::new(job).wrap());
                        }
                    });
                }
            });
        }
    }

    fn open_editor(&mut self, r: &Repo) {
        self.expanded = Some(r.id());
        self.edit_branch = r.branch.clone();
        self.edit_paths = r.paths.join(", ");
        self.confirm_remove = false;
        self.remove_delete = false;
    }

    fn repo_list(&mut self, ui: &mut egui::Ui) {
        let mut last: HashMap<String, DateTime<Local>> = HashMap::new();
        for e in &self.events {
            if matches!(e.kind, Kind::Commits | Kind::Clone) {
                last.entry(e.repo.to_lowercase()).or_insert(e.at);
            }
        }
        let q = self.search.trim().to_lowercase();
        let mut rows: Vec<Repo> = self.repos.iter().filter(|r| q.is_empty() || r.id().contains(&q)).cloned().collect();
        let epoch = Local.timestamp_opt(0, 0).unwrap();
        rows.sort_by_key(|r| std::cmp::Reverse(last.get(&r.id()).copied().unwrap_or(epoch)));
        if rows.is_empty() {
            ui.label(RichText::new(if self.repos.is_empty() { "No repositories yet. Add one above." } else { "Nothing matches the filter." }).color(MUTED));
        }
        for r in rows {
            let id = r.id();
            let open = self.expanded.as_deref() == Some(id.as_str());
            let (color, tag) = if r.dmca.is_some() {
                (AMBER, Some("DMCA"))
            } else if r.gone.is_some() {
                (MUTED, Some("gone"))
            } else if r.paused {
                (BLUE, Some("paused"))
            } else {
                (GREEN, None)
            };
            let frame = egui::Frame::new()
                .fill(if open { CARD_HI } else { CARD })
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let head = ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        match last.get(&id) {
                            Some(t) => ui.label(RichText::new(ago(*t)).size(11.0).color(MUTED)),
                            None => ui.label(RichText::new("quiet").size(11.0).color(MUTED)),
                        };
                        if ui.available_width() > 200.0 {
                            if let Some(h) = self.heads.get(&id) {
                                ui.label(RichText::new(&h[..h.len().min(7)]).size(11.0).monospace().color(AMBER));
                            }
                        }
                        if let Some(t) = tag {
                            badge(ui, t, color);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                            dot(ui, color);
                            ui.add(egui::Label::new(RichText::new(&r.key).size(13.0)).wrap());
                        });
                    });
                    if open {
                        self.editor(ui, &r);
                    }
                    head.response
                });
            let resp = frame.inner.interact(Sense::click()).on_hover_text(r.hover());
            if resp.clicked() {
                if open {
                    self.expanded = None;
                } else {
                    self.open_editor(&r);
                }
            }
            resp.context_menu(|ui| {
                if let Some(u) = link_buttons(ui, &r, false) {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(&u));
                    ui.close_menu();
                }
                if find_host_item(ui, &r) {
                    self.request("find-host", &r.key, json!({}), format!("Find the real host of {}", r.key));
                    ui.close_menu();
                }
                if ui.button("Open the folder").clicked() {
                    system::open_folder(&r.clone);
                    ui.close_menu();
                }
                ui.separator();
                let pause = if r.paused { "Resume" } else { "Pause" };
                if ui.button(pause).clicked() {
                    let op = if r.paused { "resume" } else { "pause" };
                    self.request(op, &r.key, json!({}), format!("{pause} {}", r.key));
                    ui.close_menu();
                }
                if ui.button("Change branch...").clicked() {
                    self.open_editor(&r);
                    ui.close_menu();
                }
                if ui.button("Watched paths...").clicked() {
                    self.open_editor(&r);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Stop following...").clicked() {
                    self.open_editor(&r);
                    self.confirm_remove = true;
                    ui.close_menu();
                }
            });
        }
    }

    fn editor(&mut self, ui: &mut egui::Ui, r: &Repo) {
        ui.add_space(4.0);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if let Some(u) = link_buttons(ui, r, true) {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&u));
            }
            if ui.small_button("Open the folder").clicked() {
                system::open_folder(&r.clone);
            }
            let pause = if r.paused { "Resume" } else { "Pause" };
            if ui.small_button(pause).clicked() {
                let op = if r.paused { "resume" } else { "pause" };
                self.request(op, &r.key, json!({}), format!("{pause} {}", r.key));
            }
        });
        ui.add(egui::Label::new(RichText::new(format!("Copy: {}", r.clone)).size(11.0).color(MUTED)).wrap());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Branch").size(12.0));
            let w = (ui.available_width() - 70.0).max(100.0);
            ui.add(egui::TextEdit::singleline(&mut self.edit_branch).desired_width(w));
            let b = self.edit_branch.trim().to_owned();
            if ui.add_enabled(!b.is_empty() && b != r.branch, egui::Button::new("Follow")).clicked() {
                self.request("branch", &r.key, json!({ "branch": b }), format!("Follow '{b}' on {}", r.key));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Watched paths").size(12.0)).on_hover_text("Commits that touch these folders or files get a highlight. Separate them with commas, like src, docs/readme.md");
            let w = (ui.available_width() - 60.0).max(100.0);
            ui.add(egui::TextEdit::singleline(&mut self.edit_paths).hint_text("src, assets").desired_width(w));
            let paths: Vec<String> = self.edit_paths.split(',').map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()).collect();
            if ui.add_enabled(paths != r.paths, egui::Button::new("Save")).clicked() {
                self.request("paths", &r.key, json!({ "paths": paths }), format!("Watched paths for {}", r.key));
            }
        });
        if self.confirm_remove {
            banner(ui, RED, |ui| {
                ui.label(RichText::new(format!("Stop following {}?", r.key)).strong());
                ui.checkbox(&mut self.remove_delete, "Also delete the copy on this PC");
                ui.horizontal_wrapped(|ui| {
                    let label = if self.remove_delete { "Stop following and delete" } else { "Stop following" };
                    if ui.button(RichText::new(label).color(RED)).clicked() {
                        self.request("remove", &r.key, json!({ "delete": self.remove_delete }), format!("Stop following {}", r.key));
                        self.confirm_remove = false;
                        self.expanded = None;
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_remove = false;
                    }
                });
            });
        } else if ui.small_button(RichText::new("Stop following...").color(RED)).clicked() {
            self.confirm_remove = true;
        }
    }
}

fn link_buttons(ui: &mut egui::Ui, r: &Repo, small: bool) -> Option<String> {
    let mut picked = None;
    for (label, url) in r.links() {
        let clicked = if small { ui.small_button(&label) } else { ui.button(&label) }.on_hover_text(&url).clicked();
        if clicked {
            picked = Some(url);
        }
    }
    picked
}

fn find_host_item(ui: &mut egui::Ui, r: &Repo) -> bool {
    r.can_find_host() && ui.button("Find the real host").on_hover_text("Checks once whether this GitHub repository is a mirror of another Git host, and follows that host if it has the same history").clicked()
}

pub fn watch_relaunch(dir: &Path) {
    let flag = dir.join("relaunch.flag");
    std::thread::spawn(move || loop {
        if flag.exists() {
            let _ = std::fs::remove_file(&flag);
            let installed = system::data_dir().join("PortTracker.exe");
            let exe = if installed.exists() { installed } else { std::env::current_exe().unwrap_or(installed) };
            update::relaunch(&exe);
        }
        std::thread::sleep(Duration::from_secs(1));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports_ui::kit::Kit;

    #[test]
    fn new_ports_tab_shows_only_when_on_and_opens() {
        let mut k = Kit::new();
        let mut tab = Tab::Activity;
        let mut search = String::new();
        let mut shown: Option<usize> = None;
        k.frame(vec![], &mut |ui| tab_bar(ui, &mut tab, 4, shown, &mut search));
        assert_eq!(k.count("New ports"), 0, "no tab until a game is picked");
        shown = Some(3);
        k.frame(vec![], &mut |ui| tab_bar(ui, &mut tab, 4, shown, &mut search));
        k.click("New ports (3)", 0, &mut |ui| tab_bar(ui, &mut tab, 4, shown, &mut search));
        assert!(tab == Tab::NewPorts);
        k.click("Repositories (4)", 0, &mut |ui| tab_bar(ui, &mut tab, 4, shown, &mut search));
        assert!(tab == Tab::Repos);
    }

    #[test]
    fn mirrored_repositories_link_to_the_real_host_and_the_mirror() {
        let repos: Vec<Repo> = serde_json::from_str(
            r#"[{"key":"someone/port","url":"https://git.example.org/someone/port","mirror":"https://github.com/someone/port","branch":"main","clone":"C:\\x\\port"},
                {"key":"other/port","url":"https://github.com/other/port","branch":"main","clone":"C:\\x\\other"}]"#,
        )
        .unwrap();
        for small in [true, false] {
            let mut k = Kit::new();
            let mut got: Option<String> = None;
            let r = repos[0].clone();
            k.frame(vec![], &mut |ui| {
                link_buttons(ui, &r, small);
            });
            assert_eq!(k.count("Open on git.example.org"), 1);
            assert_eq!(k.count("Open the GitHub mirror"), 1);
            assert_eq!(k.count("Open on GitHub"), 0);
            k.click("Open on git.example.org", 0, &mut |ui| {
                if let Some(u) = link_buttons(ui, &r, small) {
                    got = Some(u);
                }
            });
            assert_eq!(got.as_deref(), Some("https://git.example.org/someone/port"));
            got = None;
            k.click("Open the GitHub mirror", 0, &mut |ui| {
                if let Some(u) = link_buttons(ui, &r, small) {
                    got = Some(u);
                }
            });
            assert_eq!(got.as_deref(), Some("https://github.com/someone/port"));
            let plain = repos[1].clone();
            got = None;
            k.click("Open on GitHub", 0, &mut |ui| {
                if let Some(u) = link_buttons(ui, &plain, small) {
                    got = Some(u);
                }
            });
            assert_eq!(got.as_deref(), Some("https://github.com/other/port"));
            assert_eq!(k.count("Open the GitHub mirror"), 0);
        }
    }

    #[test]
    fn find_the_real_host_shows_only_for_plain_github_repositories() {
        let repos: Vec<Repo> = serde_json::from_str(
            r#"[{"key":"someone/port","url":"https://git.example.org/someone/port","mirror":"https://github.com/someone/port"},
                {"key":"other/port","url":"https://github.com/other/port"}]"#,
        )
        .unwrap();
        let mut k = Kit::new();
        let mirrored = repos[0].clone();
        k.frame(vec![], &mut |ui| {
            find_host_item(ui, &mirrored);
        });
        assert_eq!(k.count("Find the real host"), 0);
        let plain = repos[1].clone();
        let mut asked = false;
        k.click("Find the real host", 0, &mut |ui| {
            asked |= find_host_item(ui, &plain);
        });
        assert!(asked, "the click did not reach Find the real host");
    }
}
