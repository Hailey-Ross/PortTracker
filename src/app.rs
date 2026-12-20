use crate::data::{self, Event, Kind, Pass, Repo, RequestResult, Status};
use crate::hero::{self, Hero};
use crate::ports::{self, Cmd, Ports};
use crate::ports_ui::{self, Action, PortsUi};
use crate::settings::Settings;
use crate::supervisor::{SupState, Supervisor};
use crate::system;
use crate::theme::{self, body, jp, mono, motion, p, title, MAIN_SCREENS, SCHEMES};
use crate::ui::*;
use crate::update::{self, UpdateState, Updater};
use chrono::{DateTime, Local, TimeZone};
use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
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

impl Tab {
    fn index(self) -> usize {
        match self {
            Tab::Activity => 0,
            Tab::Repos => 1,
            Tab::NewPorts => 2,
        }
    }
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
    token_steps: bool,
    folder_note: Option<String>,
    close_prompt: bool,
    hwnd: isize,
    _tray: Option<TrayIcon>,
    git_ok: bool,
    seq: u32,
    ports: Ports,
    pui: PortsUi,
    was_settings: bool,
    fade: theme::Fade,
    styled: Option<theme::Pal>,
    adding: bool,
    add_since: f64,
    list_since: f64,
    hero_since: f64,
    toast: Option<(String, f64)>,
    open_events: HashSet<(i64, String)>,
    passes_seen: usize,
    shell: Rect,
    ticker: ((i64, usize, usize), Rc<[String]>),
    last: Rc<HashMap<String, DateTime<Local>>>,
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
        theme::install(&cc.egui_ctx);
        let settings = Settings::load(&dir);
        let fade = theme::Fade::new(&settings.scheme);
        theme::set_pal(fade.at(0.0));
        style(&cc.egui_ctx);
        let hwnd = window_handle(cc);
        if hwnd != 0 {
            let _ = std::fs::write(dir.join(crate::WINDOW_FILE), format!("{hwnd} {}", std::process::id()));
        }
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
            token_steps: false,
            folder_note: None,
            close_prompt: false,
            hwnd,
            _tray: tray,
            git_ok: system::has_program("git"),
            seq: 0,
            ports,
            pui: PortsUi::default(),
            was_settings: false,
            fade,
            styled: None,
            adding: false,
            add_since: 0.0,
            list_since: 0.0,
            hero_since: f64::NEG_INFINITY,
            toast: None,
            open_events: HashSet::new(),
            passes_seen: 0,
            shell: Rect::NOTHING,
            ticker: ((0, 0, 0), Rc::from(Vec::new())),
            last: Rc::default(),
        };
        a.reload();
        a.passes_seen = a.passes.len();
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
        if log || repos {
            self.last = self.last_activity();
        }
    }

    fn save_settings(&mut self) {
        let _ = self.settings.save(&self.dir);
        self.ports.configure(ports_config(&self.settings));
    }

    fn flash(&mut self, ctx: &egui::Context, text: impl Into<String>) {
        self.toast = Some((text.into(), now(ctx)));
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

    fn last_activity(&self) -> Rc<HashMap<String, DateTime<Local>>> {
        let mut last: HashMap<String, DateTime<Local>> = HashMap::new();
        for e in &self.events {
            if matches!(e.kind, Kind::Commits | Kind::Clone) {
                last.entry(e.repo.to_lowercase()).or_insert(e.at);
            }
        }
        Rc::new(last)
    }

    fn set_tab(&mut self, ctx: &egui::Context, t: Tab) {
        if t != self.tab {
            self.tab = t;
            self.list_since = now(ctx);
        }
    }
}

fn tab_bar(ui: &mut egui::Ui, tab: &mut Tab, repos: usize, new_ports: Option<usize>, search: &mut String) {
    let c = p();
    let mut tabs: Vec<(Tab, &str, String, String)> = vec![(Tab::Activity, "記録", "Log".to_owned(), "Activity".to_owned()), (Tab::Repos, "一覧", format!("Repos {repos}"), format!("Repositories ({repos})"))];
    if let Some(n) = new_ports {
        let (shown, a11y) = if n > 0 { (format!("New {n}"), format!("New ports ({n})")) } else { ("New".to_owned(), "New ports".to_owned()) };
        tabs.push((Tab::NewPorts, "新着", shown, a11y));
    }
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
    let w = rect.width() / tabs.len() as f32;
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0_f32, c.line));
    let sel = tabs.iter().position(|t| t.0 == *tab).unwrap_or(0) as f32;
    let id = ui.id().with("tab-underline");
    let tnow = now(ui.ctx());
    let (from, to, t0) = ui.ctx().data_mut(|d| {
        let e = d.get_temp_mut_or_insert_with(id, || (sel, sel, f64::NEG_INFINITY));
        if (e.1 - sel).abs() > f32::EPSILON {
            let cur = e.0 + (e.1 - e.0) * since_at(tnow, e.2, 0.45);
            *e = (cur, sel, tnow);
        }
        *e
    });
    let x = from + (to - from) * since_at(tnow, t0, 0.45);
    let under = Rect::from_min_size(Pos2::new(rect.left() + w * x + w * 0.1, rect.bottom() - 2.0), Vec2::new(w * 0.8, 2.0));
    ui.painter().rect_filled(under, 1.0, c.a);
    for (i, (t, kanji, shown, a11y)) in tabs.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(rect.left() + w * i as f32, rect.top()), Vec2::new(w, rect.height() - 2.0));
        let resp = ui.interact(r, id.with(i), Sense::click());
        let on = *tab == *t;
        let label = a11y.clone();
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, &label));
        let col = if on { c.fg } else if resp.hovered() { c.fg2 } else { c.fg3 };
        let jg = ui.fonts(|f| f.layout_no_wrap((*kanji).to_owned(), jp(13.0), if on { c.a } else { col }));
        let lg = ui.fonts(|f| f.layout_job(layout(&shown.to_uppercase(), title(12.0), col, 1.4, (w - jg.size().x - 14.0).max(10.0), 1)));
        let total = jg.size().x + 6.0 + lg.size().x;
        let x0 = r.center().x - total / 2.0;
        ui.painter().galley(Pos2::new(x0, r.center().y - jg.size().y / 2.0), jg, col);
        ui.painter().galley(Pos2::new(x0 + total - lg.size().x, r.center().y - lg.size().y / 2.0), lg, col);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *tab = *t;
        }
    }
    if *tab == Tab::Repos {
        ui.add_space(6.0);
        field(ui, search, "filter", false, ui.available_width());
    }
}

fn title_drag(ui: &mut egui::Ui) {
    let drag = ui.interact(ui.max_rect().expand2(Vec2::new(0.0, 12.0)), ui.id().with("drag"), Sense::click_and_drag());
    if drag.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
    }
}

fn to_next_second(subsec_ms: u32) -> u64 {
    1000 - u64::from(subsec_ms.min(999)) + 40
}

fn motion_wanted(shown: bool, reduce_motion: bool) -> bool {
    shown && !reduce_motion
}

fn since_at(now: f64, t0: f64, secs: f32) -> f32 {
    if !motion() {
        return 1.0;
    }
    ease(((now - t0) as f32 / secs).clamp(0.0, 1.0))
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

fn resize_dir(screen: Rect, at: Pos2) -> Option<egui::ResizeDirection> {
    use egui::ResizeDirection as D;
    let grab = EDGE + 4.0;
    let corner = 22.0;
    let l = at.x - screen.left();
    let r = screen.right() - at.x;
    let t = at.y - screen.top();
    let b = screen.bottom() - at.y;
    let near = |d: f32, other_a: f32, other_b: f32| d < grab || (d < corner && (other_a < corner || other_b < corner));
    let (left, right, top, bottom) = (near(l, t, b), near(r, t, b), near(t, l, r), near(b, l, r));
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(D::NorthWest),
        (_, true, true, _) => Some(D::NorthEast),
        (true, _, _, true) => Some(D::SouthWest),
        (_, true, _, true) => Some(D::SouthEast),
        (true, ..) => Some(D::West),
        (_, true, ..) => Some(D::East),
        (_, _, true, _) => Some(D::North),
        (_, _, _, true) => Some(D::South),
        _ => None,
    }
}

fn edge_resize(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) || ctx.dragged_id().is_some() {
        return;
    }
    let Some(at) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let Some(dir) = resize_dir(ctx.screen_rect(), at) else { return };
    use egui::ResizeDirection as D;
    ctx.set_cursor_icon(match dir {
        D::West | D::East => egui::CursorIcon::ResizeHorizontal,
        D::North | D::South => egui::CursorIcon::ResizeVertical,
        D::NorthWest | D::SouthEast => egui::CursorIcon::ResizeNwSe,
        D::NorthEast | D::SouthWest => egui::CursorIcon::ResizeNeSw,
    });
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

fn kind_color(k: Kind) -> Color32 {
    match k {
        Kind::Commits => good(),
        Kind::Clone | Kind::Added | Kind::Back => info(),
        Kind::Change | Kind::Renamed => p().a,
        Kind::Gone | Kind::Dmca => warn(),
        Kind::Error => bad(),
        Kind::Pass => muted(),
    }
}

fn status_text(st: Option<&Status>, running: bool, sup: &SupState, now: DateTime<Local>) -> (String, Color32, String) {
    if !running {
        return ("Watcher not running".into(), bad(), sup.last_exit.clone().unwrap_or_else(|| "starting".into()));
    }
    let Some(s) = st else { return ("Starting...".into(), info(), String::new()) };
    let stale = s.updated.map(|u| (now - u.with_timezone(&Local)).num_minutes()).unwrap_or(0);
    match s.phase.as_str() {
        "waiting" => {
            let left = s.next_pass.map(|n| (n.with_timezone(&Local) - now).num_seconds()).unwrap_or(0);
            (format!("Idle, next pass in {}", mmss(left)), good(), String::new())
        }
        "checking" if stale >= 10 => (format!("No progress for {stale} min"), warn(), format!("stuck at {} ({}/{})", s.detail, s.done, s.total)),
        "checking" => (format!("Checking {}/{}", s.done, s.total), info(), s.detail.clone()),
        "cloning" => ("Copying".into(), info(), s.detail.clone()),
        "setup" => ("Waiting for a folder".into(), warn(), String::new()),
        "starting" => ("Starting...".into(), info(), String::new()),
        other => (other.to_owned(), muted(), String::new()),
    }
}

fn hero_state(st: Option<&Status>, running: bool, sup: &SupState, now: DateTime<Local>, busy: bool, last: Option<&Pass>) -> Hero {
    let (title_text, color, _) = status_text(st, running, sup, now);
    let mut h = Hero { label: "Next pass".into(), big: "--:--".into(), jp: "待機中", verdict: title_text.clone(), verdict_color: color, busy, blips: Vec::new(), ticker: Vec::new().into(), count: 0 };
    if !running {
        h.label = "Watcher".into();
        h.big = "OFF".into();
        h.jp = "停止";
        return h;
    }
    let Some(s) = st else {
        h.label = "Starting".into();
        h.jp = "起動";
        return h;
    };
    match s.phase.as_str() {
        "waiting" => {
            let left = s.next_pass.map(|n| (n.with_timezone(&Local) - now).num_seconds()).unwrap_or(0);
            h.big = mmss(left);
            h.verdict = match last {
                Some(p) if p.news.is_empty() => "Standby · all up to date".into(),
                Some(p) => format!("Standby · {} {}", p.news.len(), if p.news.len() == 1 { "update" } else { "updates" }),
                None => "Standby".into(),
            };
        }
        "checking" => {
            h.label = "Checking".into();
            h.big = format!("{}/{}", s.done, s.total);
            h.jp = "走査中";
            if color == good() || color == info() {
                h.verdict = if s.detail.is_empty() { "Scanning".into() } else { format!("Scanning · {}", s.detail) };
            }
        }
        "cloning" => {
            h.label = "Copying".into();
            h.jp = "走査中";
            h.verdict = if s.detail.is_empty() { "Copying".into() } else { format!("Copying · {}", s.detail) };
        }
        "setup" => h.label = "Waiting".into(),
        "starting" => {
            h.label = "Starting".into();
            h.jp = "起動";
        }
        _ => {}
    }
    h
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let shown = theme::window_shown(self.hwnd);
        if self.last_read.elapsed() >= Duration::from_secs(1) {
            self.reload();
            theme::set_motion(motion_wanted(shown, self.settings.reduce_motion));
        }
        let now_t = now(ctx);
        self.fade.go(&self.settings.scheme, now_t);
        let pal = self.fade.at(now_t);
        theme::set_pal(pal);
        if self.styled != Some(pal) {
            style(ctx);
            self.styled = Some(pal);
        }
        self.take_new_key();
        let in_settings = self.view == View::Settings;
        if in_settings && !self.was_settings && !self.settings.site_key.is_empty() {
            self.ports.send(Cmd::KeyInfo);
        }
        if !in_settings && self.was_settings {
            self.pui.created = None;
            self.list_since = now_t;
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

        if self.passes.len() > self.passes_seen {
            if self.check_asked.is_some() {
                if let Some(p) = self.passes.last() {
                    let text = format!("Checked · {}", p.found());
                    self.flash(ctx, text);
                }
                self.check_asked = None;
            }
            self.passes_seen = self.passes.len();
        }

        self.shell = backdrop(ctx);
        let shell = self.shell;
        if busy {
            let frac = st.as_ref().filter(|s| s.total > 0).map(|s| s.done as f32 / s.total as f32);
            progress_line(ctx, shell, frac);
        }
        let side = (shell.left() + 16.0) as i8;

        let dim = ctx.animate_bool_with_time(egui::Id::new("close-dim"), self.close_prompt, if motion() { 0.2 } else { 0.0 });
        let dim = 1.0 - 0.72 * dim;
        egui::TopBottomPanel::top("head").show_separator_line(false).frame(egui::Frame::new().inner_margin(Margin { left: side, right: side, top: 24, bottom: 6 })).show(ctx, |ui| {
            ui.multiply_opacity(dim);
            self.header(ui, needs_folder);
        });

        egui::TopBottomPanel::bottom("foot").show_separator_line(false).frame(egui::Frame::new().inner_margin(Margin { left: side + 6, right: side + 6, top: 4, bottom: 22 })).show(ctx, |ui| {
            ui.multiply_opacity(dim);
            if self.view == View::Settings && !needs_folder {
                ui.vertical_centered(|ui| {
                    if pill_ex(ui, "Done", Pill::Primary, 38.0, true, Some(140.0)).clicked() {
                        self.view = View::Main;
                    }
                });
                ui.add_space(8.0);
            }
            self.footer(ui, &sup);
        });

        let gutter = if self.view == View::Settings && !needs_folder { 10 } else { 0 };
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(Margin { left: side, right: side - gutter, top: 4, bottom: 4 })).show(ctx, |ui| {
            ui.multiply_opacity(dim);
            if needs_folder {
                self.setup_view(ui);
            } else if self.view == View::Settings {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    keep_focus_in_view(ui);
                    egui::Frame::new().inner_margin(Margin { right: gutter, ..Default::default() }).show(ui, |ui| self.settings_view(ui));
                });
            } else {
                self.main_view(ui, st.as_ref(), running, busy, &phase, &sup, now);
            }
        });

        if self.close_prompt {
            self.close_dialog(ctx);
        }
        if let Some((text, t0)) = self.toast.clone() {
            if !toast(ctx, shell, &text, t0) {
                self.toast = None;
            }
        }
        edge_resize(ctx);
        let fast = busy || !self.pending.is_empty() || self.ports.busy() || matches!(&*self.upd.state.lock().unwrap(), UpdateState::Downloading(_) | UpdateState::Checking);
        let wait = if shown && motion() {
            33
        } else if fast || self.fade.running(now_t) || self.toast.is_some() {
            80
        } else {
            to_next_second(Local::now().timestamp_subsec_millis())
        };
        ctx.request_repaint_after(Duration::from_millis(wait));
    }
}

impl App {
    fn header(&mut self, ui: &mut egui::Ui, needs_folder: bool) {
        let c = p();
        let scheme = &SCHEMES[theme::scheme_index(&self.settings.scheme)];
        let (kanji, name, sub) = if needs_folder {
            ("起動", "Port Tracker", "First start".to_owned())
        } else if self.view == View::Settings {
            ("設定", "Settings", format!("v{} · 色調 {}", update::VERSION, scheme.name))
        } else {
            ("追跡", "Port Tracker", format!("{} followed · 色調 {}", self.repos.len(), scheme.name))
        };
        title_drag(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add_space(4.0);
            let g = ui.fonts(|f| f.layout_no_wrap(kanji.to_owned(), jp(22.0), c.a));
            let (kr, _) = ui.allocate_exact_size(g.size(), Sense::hover());
            glow(ui.painter(), kr.center(), g.size().x * 0.8, c.a.gamma_multiply(0.22));
            ui.painter().galley(kr.min, g, c.a);
            let n = if needs_folder { 4.0 } else { 5.0 };
            let icons = 36.0 * n + 10.0;
            ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - icons).max(40.0), 36.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(1.0);
                line(ui, &name.to_uppercase(), name, title(15.0), c.fg, 2.4);
                monoline(ui, &sub, 10.0, c.fg3);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if icon_btn(ui, Glyph::Close, "Close", false, 32.0).on_hover_text("Close").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if icon_btn(ui, Glyph::Minimize, "Minimize", false, 32.0).on_hover_text("Minimize").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                let (div, _) = ui.allocate_exact_size(Vec2::new(1.0, 20.0), Sense::hover());
                ui.painter().line_segment([div.center_top(), div.center_bottom()], Stroke::new(1.0_f32, c.line2));
                if !needs_folder {
                    let in_settings = self.view == View::Settings;
                    let label = if in_settings { "Done" } else { "Settings" };
                    if icon_btn(ui, Glyph::Gear, label, in_settings, 32.0).on_hover_text(if in_settings { "Back to the main screen" } else { "Settings" }).clicked() {
                        self.view = if in_settings { View::Main } else { View::Settings };
                        self.adding = false;
                    }
                }
                let pin = if self.on_top { "Pinned" } else { "Pin" };
                if icon_btn(ui, Glyph::Pin, pin, self.on_top, 32.0).on_hover_text("Keep this window above the others").clicked() {
                    self.on_top = !self.on_top;
                    let lvl = if self.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::WindowLevel(lvl));
                    let ctx = ui.ctx().clone();
                    self.flash(&ctx, if self.on_top { "Pinned on top" } else { "Unpinned" });
                }
                let tip = format!("Color scheme: {} ({}). Click for the next one.", scheme.name, scheme.tag);
                if icon_btn(ui, Glyph::Orb, "Color scheme", false, 32.0).on_hover_text(tip).clicked() {
                    let next = &SCHEMES[(theme::scheme_index(&self.settings.scheme) + 1) % SCHEMES.len()];
                    self.settings.scheme = next.name.to_owned();
                    self.save_settings();
                    let ctx = ui.ctx().clone();
                    self.flash(&ctx, format!("色調 {} · {}", next.name, next.jp));
                }
            });
        });
    }

    fn footer(&mut self, ui: &mut egui::Ui, sup: &SupState) {
        let c = p();
        let text = if sup.pid.is_some() {
            "Watcher running".to_owned()
        } else if sup.adopted {
            "Another watcher is running; taken over when it stops".to_owned()
        } else if let Some(at) = sup.restart_at {
            format!("Watcher stopped; starting again in {} s", at.saturating_duration_since(Instant::now()).as_secs())
        } else {
            "Starting the watcher...".to_owned()
        };
        ui.horizontal(|ui| {
            let (cr, _) = ui.allocate_exact_size(Vec2::new(44.0, 6.0), Sense::hover());
            chevrons(ui.painter(), cr, if sup.pid.is_some() { c.a } else { c.c }, now(ui.ctx()));
            let mut right = 40.0 + 8.0;
            if sup.pid.is_some() {
                right += 70.0;
            }
            ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - right).max(30.0), 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                monoline(ui, &format!("{text} · v{}", update::VERSION), 11.0, c.fg3);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pill(ui, "Log", Pill::Ghost, 28.0).on_hover_text("Open the watcher's log").clicked() {
                    system::open_file(&self.dir.join("watch.log"));
                }
                if sup.pid.is_some() && pill(ui, "Restart", Pill::Ghost, 28.0).on_hover_text("Stop the watcher and start it again").clicked() {
                    self.sup.restart();
                }
            });
        });
    }

    fn close_dialog(&mut self, ctx: &egui::Context) {
        let c = p();
        let w = (self.shell.width() - 40.0 - 36.0).clamp(200.0, 360.0);
        egui::Window::new("When you close the window")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Tooltip)
            .frame(
                egui::Frame::new()
                    .fill(mix_panel())
                    .stroke(Stroke::new(1.0_f32, c.a.gamma_multiply(0.35)))
                    .corner_radius(CornerRadius::same(22))
                    .inner_margin(Margin::same(18))
                    .shadow(egui::epaint::Shadow { offset: [0, 18], blur: 50, spread: 0, color: Color32::from_black_alpha(140) }),
            )
            .show(ctx, |ui| {
                ui.set_width(w);
                card_head(ui, "When you close the window", "終了");
                ui.add_space(6.0);
                text(ui, "Should Port Tracker keep following your repositories from the system tray, or stop?", 15.0, c.fg2);
                text(ui, "You can change this later in Settings.", 13.0, c.fg3);
                ui.add_space(10.0);
                let full = ui.available_width();
                if pill_ex(ui, "Keep running in the tray", Pill::Primary, 44.0, true, Some(full)).clicked() {
                    self.settings.close_action = "tray".into();
                    self.save_settings();
                    self.close_prompt = false;
                    hide(self.hwnd);
                }
                ui.add_space(2.0);
                if pill_ex(ui, "Stop Port Tracker", Pill::Danger, 40.0, true, Some(full)).clicked() {
                    self.settings.close_action = "stop".into();
                    self.save_settings();
                    self.close_prompt = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ui.add_space(2.0);
                if pill_ex(ui, "Cancel", Pill::Ghost, 36.0, true, Some(full)).clicked() {
                    self.close_prompt = false;
                }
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
        let c = p();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(18.0);
            ui.vertical_centered(|ui| {
                stamp(ui, "起動", c.b, 24.0, "setup");
            });
            ui.add_space(14.0);
            card_tint(ui, c.a.gamma_multiply(0.3), |ui| {
                card_head(ui, "Welcome to Port Tracker", "起動");
                ui.add_space(6.0);
                text(ui, "Port Tracker keeps copies of the GitHub repositories you follow and brings them up to date by itself.", 15.0, c.fg2);
                ui.add_space(4.0);
                text(ui, "First, choose a folder where the copies will be kept. Each repository gets its own folder inside it.", 15.0, c.fg2);
                ui.add_space(12.0);
                let w = ui.available_width();
                if pill_ex(ui, "Choose a folder...", Pill::Primary, 44.0, true, Some(w)).clicked() {
                    if let Some(d) = self.pick_folder() {
                        self.settings.clones_dir = Some(d);
                        self.save_settings();
                    }
                }
            });
            if !self.git_ok {
                ui.add_space(10.0);
                self.git_banner(ui);
            }
        });
    }

    fn git_banner(&self, ui: &mut egui::Ui) {
        let c = p();
        banner(ui, c.c, |ui| {
            card_head(ui, "Git is not installed", "警告");
            text(ui, "Port Tracker uses Git to make and update copies. Install Git for Windows, then restart Port Tracker.", 14.0, c.fg2);
            ui.add_space(4.0);
            if pill(ui, "Download Git for Windows", Pill::Ghost, 32.0).on_hover_text("https://git-scm.com/download/win").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab("https://git-scm.com/download/win"));
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn main_view(&mut self, ui: &mut egui::Ui, st: Option<&Status>, running: bool, busy: bool, phase: &str, sup: &SupState, now: DateTime<Local>) {
        let compact = ui.available_height() < 470.0;
        if compact {
            egui::ScrollArea::vertical().id_salt("whole").auto_shrink([false, false]).show(ui, |ui| {
                keep_focus_in_view(ui);
                self.main_top(ui, st, running, busy, phase, sup, now, 104.0);
                self.main_list(ui, running, phase, false);
            });
        } else {
            let size = if ui.available_height() < 600.0 { 116.0 } else { 148.0 };
            self.main_top(ui, st, running, busy, phase, sup, now, size);
            self.main_list(ui, running, phase, true);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn main_top(&mut self, ui: &mut egui::Ui, st: Option<&Status>, running: bool, busy: bool, phase: &str, sup: &SupState, now: DateTime<Local>, radar_size: f32) {
        let c = p();
        let ctx = ui.ctx().clone();
        if !self.git_ok {
            self.git_banner(ui);
            ui.add_space(6.0);
        }
        self.update_banner(ui);
        if st.is_some_and(|s| s.auth == "none") {
            banner(ui, warn(), |ui| {
                card_head(ui, "Sign in to GitHub", "接続");
                text(ui, "Checks are slower and limited without it. Run  gh auth login  in a terminal (GitHub CLI), or add a token in Settings.", 14.0, c.fg2);
                ui.horizontal_wrapped(|ui| {
                    ui.hyperlink_to(egui::RichText::new("Get the GitHub CLI").font(body(14.0)), "https://cli.github.com/");
                    if pill(ui, "Add a token", Pill::Ghost, 28.0).clicked() {
                        self.view = View::Settings;
                        self.token_help = true;
                    }
                });
            });
            ui.add_space(6.0);
        }

        let mut h = hero_state(st, running, sup, now, busy, self.passes.last());
        let screen = theme::main_screen_index(&self.settings.main_screen);
        let last = self.last.clone();
        h.count = self.repos.len();
        for r in &self.repos {
            let col = if r.dmca.is_some() {
                warn()
            } else if r.gone.is_some() {
                muted()
            } else if r.paused {
                info()
            } else {
                good()
            };
            h.blips.push(col);
        }
        if screen == 1 {
            let stamp = (now.timestamp(), self.repos.len(), Rc::as_ptr(&last) as usize);
            if self.ticker.0 != stamp {
                let items: Vec<String> = self
                    .repos
                    .iter()
                    .map(|r| {
                        let state = if r.dmca.is_some() {
                            "DMCA".to_owned()
                        } else if r.gone.is_some() {
                            "gone".to_owned()
                        } else if r.paused {
                            "paused".to_owned()
                        } else {
                            last.get(&r.id()).map(|t| ago(*t)).unwrap_or_else(|| "quiet".into())
                        };
                        format!("{} · {state}", r.key).to_uppercase()
                    })
                    .collect();
                self.ticker = (stamp, items.into());
            }
            h.ticker = self.ticker.1.clone();
        }
        let fade = since(&ctx, self.hero_since, 0.35);
        ui.scope(|ui| {
            ui.multiply_opacity(fade);
            if screen == 1 {
                hero::feed(ui, &h);
            } else {
                hero::radar(ui, &h, radar_size);
                ui.vertical_centered(|ui| {
                    line(ui, &h.verdict.to_uppercase(), &h.verdict, title(13.0), h.verdict_color, 1.8);
                });
            }
        });
        let (_, _, sub) = status_text(st, running, sup, now);
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if !sub.is_empty() {
                monoline(ui, &sub, 10.0, c.fg3);
            }
            if let Some(p) = self.passes.last() {
                let at = p.ended.with_timezone(&Local);
                let fresh = (now - at).num_seconds() < 20;
                let text = format!("Last pass {} ({}, {} s): {}", clock(at), p.why, p.seconds(), p.found());
                monoline(ui, &text, 10.0, if fresh { c.b } else { c.fg3 });
            }
        });
        let dmca = self.repos.iter().filter(|r| r.dmca.is_some()).count();
        let gone = self.repos.iter().filter(|r| r.gone.is_some()).count();
        let paused = self.repos.iter().filter(|r| r.paused && r.dmca.is_none() && r.gone.is_none()).count();
        if dmca + gone + paused > 0 {
            ui.horizontal_wrapped(|ui| {
                chip(ui, good(), &format!("{} followed", self.repos.len() - dmca - gone - paused), "Checked every pass");
                if paused > 0 {
                    chip(ui, info(), &format!("{paused} paused"), "Skipped until resumed");
                }
                if dmca > 0 {
                    chip(ui, warn(), &format!("{dmca} DMCA"), "Taken down; asked again once an hour; the copy is kept");
                }
                if gone > 0 {
                    chip(ui, muted(), &format!("{gone} gone"), "Deleted or private; asked again once an hour; the copy is kept");
                }
            });
        }
        ui.add_space(6.0);
        if self.adding {
            self.add_row(ui);
        } else {
            let asked = self.check_pending(now);
            let label = if asked { if busy { "Checking..." } else { "Starting..." } } else { "Check now" };
            let can = running && phase == "waiting" && !asked;
            let (w1, w2, gap) = (132.0, 112.0, 8.0);
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - w1 - w2 - gap) / 2.0).max(0.0));
                if pill_ex(ui, label, Pill::Primary, 38.0, can, Some(w1)).on_hover_text("Start the next pass now").clicked() {
                    self.check_now();
                    self.flash(&ctx, format!("Checking {} repositories", self.repos.len()));
                }
                if pill_ex(ui, "+ Follow", Pill::Outline, 38.0, true, Some(w2)).on_hover_text("Follow a repository").clicked() {
                    self.adding = true;
                    self.add_since = now_secs(&ctx);
                }
            });
        }
        if let Some((ok, t)) = &self.add_note {
            ui.vertical_centered(|ui| text(ui, t, 13.0, if *ok { c.fg3 } else { c.c }));
        }
        let mut clear = Vec::new();
        for pnd in &self.pending {
            ui.horizontal(|ui| {
                let res = self.results.get(&pnd.id);
                match res {
                    Some(r) => badge(ui, if r.ok { "done" } else { "failed" }, if r.ok { good() } else { bad() }),
                    None => {
                        ui.add(egui::Spinner::new().size(12.0).color(c.b));
                    }
                }
                let w = (ui.available_width() - if res.is_some() { 30.0 } else { 0.0 }).max(30.0);
                ui.allocate_ui_with_layout(Vec2::new(w, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| match res {
                    Some(r) => {
                        monoline(ui, &format!("{}: {}", pnd.label, r.text), 11.0, c.fg2);
                    }
                    None => {
                        let when = if running && phase == "waiting" { "starting" } else { "after the pass under way" };
                        monoline(ui, &format!("{} ({when})", pnd.label), 11.0, c.fg3);
                    }
                });
                if res.is_some() && icon_btn(ui, Glyph::Close, "Clear", false, 22.0).on_hover_text("Clear").clicked() {
                    clear.push(pnd.id.clone());
                }
            });
        }
        self.pending.retain(|p| !clear.contains(&p.id));
        ui.add_space(4.0);
    }

    fn add_row(&mut self, ui: &mut egui::Ui) {
        let k = since(ui.ctx(), self.add_since, 0.45);
        let row_top = ui.cursor().top();
        let full = ui.max_rect();
        ui.scope(|ui| {
            let clip = Rect::from_min_max(Pos2::new(full.left(), row_top - 4.0), Pos2::new(full.left() + full.width() * k, row_top + 48.0));
            ui.set_clip_rect(clip.intersect(ui.clip_rect()));
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 100.0 - 16.0 - 32.0).max(60.0);
                let r = field(ui, &mut self.add_text, "owner/repo or a GitHub link", false, w);
                if since(ui.ctx(), self.add_since, 0.05) < 1.0 || (k < 1.0 && !r.has_focus()) {
                    r.request_focus();
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if r.changed() {
                    self.add_note = None;
                }
                let can = !self.add_text.trim().is_empty();
                let go = pill_ex(ui, "Follow", Pill::Primary, 36.0, can, Some(100.0)).clicked();
                let x = icon_btn(ui, Glyph::Close, "Cancel", false, 32.0).on_hover_text("Close").clicked();
                if (go || enter) && can {
                    let key = self.add_text.trim().to_owned();
                    self.add_repo();
                    if self.add_note.is_none() {
                        self.adding = false;
                        let ctx = ui.ctx().clone();
                        self.flash(&ctx, format!("Following {key}"));
                    }
                }
                if x || esc {
                    self.adding = false;
                    self.add_text.clear();
                    self.add_note = None;
                }
            });
        });
        let a = p().a;
        if k < 1.0 {
            let x = full.left() + full.width() * k;
            ui.painter().line_segment([Pos2::new(x, row_top - 2.0), Pos2::new(x, row_top + 40.0)], Stroke::new(2.0_f32, a.gamma_multiply(1.0 - k)));
        }
    }

    fn main_list(&mut self, ui: &mut egui::Ui, _running: bool, _phase: &str, scroll: bool) {
        let ctx = ui.ctx().clone();
        let new_count = self.ports.shared.lock().unwrap().store.items.len();
        let show_new = (!self.settings.games.is_empty() || new_count > 0).then_some(new_count);
        if show_new.is_none() && self.tab == Tab::NewPorts {
            self.tab = Tab::Activity;
        }
        let mut tab = self.tab;
        tab_bar(ui, &mut tab, self.repos.len(), show_new, &mut self.search);
        self.set_tab(&ctx, tab);
        ui.add_space(2.0);
        let top = ui.cursor().top();
        let body = |this: &mut App, ui: &mut egui::Ui| match this.tab {
            Tab::Activity => this.activity(ui),
            Tab::Repos => this.repo_list(ui),
            Tab::NewPorts => {
                let followed: HashSet<String> = this.repos.iter().map(|r| r.id()).collect();
                let acts = {
                    let sh = this.ports.shared.lock().unwrap();
                    ports_ui::new_ports(ui, &sh, &this.settings.games, &followed, this.settings.ports_interval_min, this.list_since)
                };
                this.ports_actions(acts);
            }
        };
        if scroll {
            egui::ScrollArea::vertical().id_salt(("list", self.tab.index())).auto_shrink([false, false]).show(ui, |ui| {
                keep_focus_in_view(ui);
                body(self, ui)
            });
        } else {
            body(self, ui);
        }
        let area = Rect::from_min_max(Pos2::new(ui.max_rect().left(), top), Pos2::new(ui.max_rect().right(), ui.max_rect().bottom()));
        let k = since(&ctx, self.list_since, 0.7);
        if k < 1.0 {
            let y = area.top() - 40.0 + (area.height() + 40.0) * k;
            let painter = ui.painter_at(area);
            band(&painter, area, 0.0, y, 40.0, p().a.gamma_multiply(0.22 * (1.0 - k)));
        }
    }

    fn update_banner(&mut self, ui: &mut egui::Ui) {
        let c = p();
        let state = self.upd.state.lock().unwrap().clone();
        match state {
            UpdateState::Available(r) if self.upd.dismissed.as_deref() != Some(r.commit.as_str()) => {
                banner(ui, c.b, |ui| {
                    let what = if self.settings.channel == "dev" { format!("A new dev build is ready ({})", r.title) } else { format!("Version {} is ready", r.version) };
                    card_head(ui, &what, "更新");
                    if !r.notes.is_empty() {
                        clamp(ui, &r.notes.lines().take(3).collect::<Vec<_>>().join("\n"), body(14.0), c.fg2, 3);
                    }
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        if pill(ui, "Install and restart", Pill::Primary, 32.0).clicked() {
                            self.upd.install();
                        }
                        if pill(ui, "Later", Pill::Ghost, 32.0).clicked() {
                            self.upd.dismissed = Some(r.commit.clone());
                        }
                    });
                });
                ui.add_space(6.0);
            }
            UpdateState::Downloading(r) => {
                banner(ui, c.b, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0).color(c.b));
                        text(ui, &format!("Downloading {}; Port Tracker restarts by itself", if r.version.is_empty() { "the update" } else { &r.version }), 14.0, c.fg);
                    });
                });
                ui.add_space(6.0);
            }
            _ => {}
        }
    }

    fn settings_view(&mut self, ui: &mut egui::Ui) {
        let c = p();
        let ctx = ui.ctx().clone();
        ui.add_space(4.0);
        card(ui, |ui| {
            card_head(ui, "Folder for copies", "保存");
            ui.add(egui::Label::new(egui::RichText::new(self.settings.clones_dir.clone().unwrap_or_default()).font(mono(12.0)).color(c.b)).wrap());
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                if pill(ui, "Change...", Pill::Ghost, 32.0).clicked() {
                    if let Some(d) = self.pick_folder() {
                        if Some(&d) != self.settings.clones_dir.as_ref() {
                            self.settings.clones_dir = Some(d.clone());
                            self.save_settings();
                            self.folder_note = Some(d);
                        }
                    }
                }
                if let Some(d) = &self.settings.clones_dir {
                    if pill(ui, "Open", Pill::Ghost, 32.0).clicked() {
                        system::open_folder(d);
                    }
                }
            });
            text(ui, "Changing the folder does not move anything. Copies already downloaded stay where they are and keep being updated there; only repositories added from now on go to the new folder.", 13.0, c.fg3);
            if let Some(d) = &self.folder_note {
                text(ui, &format!("New copies now go to {d}"), 13.0, c.b);
            }
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            card_head(ui, "GitHub sign-in", "接続");
            let auth = self.status.as_ref().map(|s| s.auth.clone()).unwrap_or_default();
            let (label, color) = match auth.as_str() {
                "gh" => ("Signed in through the GitHub CLI", good()),
                "token" => ("Using the token saved here", good()),
                _ => ("Not signed in: checks are slower and limited", warn()),
            };
            ui.horizontal(|ui| {
                dot(ui, color);
                text(ui, label, 15.0, c.fg);
            });
            text(ui, "The easiest way: install the GitHub CLI and run  gh auth login  once in a terminal. Port Tracker uses that login by itself.", 13.0, c.fg3);
            ui.hyperlink_to(egui::RichText::new("Get the GitHub CLI").font(body(14.0)), "https://cli.github.com/");
            ui.add_space(6.0);
            caps(ui, "Or use a personal access token", 11.0, c.fg2);
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 80.0).max(80.0);
                field(ui, &mut self.token_input, if self.settings.token.is_empty() { "paste a token" } else { "a token is saved" }, true, w);
                if pill_ex(ui, "Save", Pill::Primary, 34.0, !self.token_input.trim().is_empty(), Some(72.0)).clicked() {
                    self.settings.token = self.token_input.trim().to_owned();
                    self.token_input.clear();
                    self.save_settings();
                }
            });
            if self.token_help {
                self.token_steps = true;
            }
            ui.horizontal_wrapped(|ui| {
                if pill_ex(ui, "Remove", Pill::Ghost, 30.0, !self.settings.token.is_empty(), None).clicked() {
                    self.settings.token.clear();
                    self.save_settings();
                }
                let steps = if self.token_steps { "Hide the steps" } else { "How to make a token" };
                if pill(ui, steps, Pill::Ghost, 30.0).clicked() {
                    self.token_steps = !self.token_steps;
                }
            });
            if self.token_steps {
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
                    text(ui, &format!("{}. {step}", i + 1), 14.0, c.fg2);
                }
                ui.hyperlink_to(egui::RichText::new("Open the token page").font(body(14.0)), "https://github.com/settings/personal-access-tokens/new");
                text(ui, "The token is kept only on this PC, in Port Tracker's settings file. A saved token is used instead of the GitHub CLI login.", 12.0, c.fg3);
            }
            self.token_help = false;
        });

        ui.add_space(10.0);
        let acts = {
            let sh = self.ports.shared.lock().unwrap();
            self.pui.settings_card(ui, &sh, &self.settings.games, &self.settings.site_key, self.settings.ports_interval_min)
        };
        self.ports_actions(acts);

        ui.add_space(10.0);
        card(ui, |ui| {
            card_head(ui, "Display", "表示");
            caps(ui, "Main screen", 11.0, c.fg2);
            let items: Vec<(&str, &str)> = MAIN_SCREENS.iter().map(|m| (m.1, m.1)).collect();
            if let Some(i) = segmented(ui, &items, theme::main_screen_index(&self.settings.main_screen), "main-screen") {
                self.settings.main_screen = MAIN_SCREENS[i].0.to_owned();
                self.save_settings();
                self.hero_since = now(&ctx);
                self.flash(&ctx, MAIN_SCREENS[i].1);
            }
            ui.add_space(6.0);
            caps(ui, "Color scheme", 11.0, c.fg2);
            let names: Vec<(&str, &str)> = SCHEMES.iter().map(|s| (s.name, s.name)).collect();
            if let Some(i) = segmented(ui, &names, theme::scheme_index(&self.settings.scheme), "scheme") {
                self.settings.scheme = SCHEMES[i].name.to_owned();
                self.save_settings();
            }
            let s = &SCHEMES[theme::scheme_index(&self.settings.scheme)];
            monoline(ui, &format!("{} {} · {}", s.name, s.jp, s.tag), 10.0, c.fg3);
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            card_head(ui, "Behavior", "動作");
            ui.horizontal(|ui| {
                text(ui, "Check every", 15.0, c.fg);
                let mut m = self.settings.interval_min;
                ui.add(egui::Slider::new(&mut m, 5..=60).suffix(" min"));
                if m != self.settings.interval_min {
                    self.settings.interval_min = m;
                    self.save_settings();
                }
            });
            let mut auto = self.settings.autostart;
            if toggle(ui, &mut auto, "Start Port Tracker when I sign in to Windows").changed() && system::set_autostart(auto) {
                self.settings.autostart = auto;
                self.save_settings();
            }
            let mut notify = self.settings.notify;
            if toggle(ui, &mut notify, "Show a notification when a repository gets new commits or a new port is found").changed() {
                self.settings.notify = notify;
                self.save_settings();
            }
            let mut calm = self.settings.reduce_motion;
            if toggle(ui, &mut calm, "Reduce motion").on_hover_text("Stops the sweeping radar, the scan lines, the breathing orb and the blinking lights").changed() {
                self.settings.reduce_motion = calm;
                self.save_settings();
                theme::set_motion(motion_wanted(true, calm));
            }
            ui.add_space(4.0);
            caps(ui, "Closing the window", 11.0, c.fg2);
            let opts = [("ask", "Ask what to do", "Ask"), ("tray", "Keep it running in the tray", "Keep in tray"), ("stop", "Stop Port Tracker", "Stop")];
            let items: Vec<(&str, &str)> = opts.iter().map(|o| (o.1, o.2)).collect();
            let sel = opts.iter().position(|o| o.0 == self.settings.close_action).unwrap_or(0);
            if let Some(i) = segmented(ui, &items, sel, "close") {
                self.settings.close_action = opts[i].0.to_owned();
                self.save_settings();
            }
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            card_head(ui, "Updates", "更新");
            let chans = [("stable", "Stable"), ("dev", "Dev (bleeding edge)")];
            let items: Vec<(&str, &str)> = chans.iter().map(|o| (o.1, o.1)).collect();
            let sel = chans.iter().position(|o| o.0 == self.settings.channel).unwrap_or(0);
            if let Some(i) = segmented(ui, &items, sel, "channel") {
                let ch = chans[i].0.to_owned();
                self.settings.channel = ch.clone();
                self.save_settings();
                self.upd.set_channel(&ch);
            }
            let state = self.upd.state.lock().unwrap().clone();
            let state_line = match state {
                UpdateState::Idle => "Not checked yet".to_owned(),
                UpdateState::Checking => "Checking...".to_owned(),
                UpdateState::UpToDate => "Up to date".to_owned(),
                UpdateState::Available(r) => format!("Update available: {}", if r.title.is_empty() { r.version } else { r.title }),
                UpdateState::Downloading(_) => "Downloading the update...".to_owned(),
                UpdateState::Failed(e) => format!("Could not check: {e}"),
            };
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - 110.0).max(40.0), 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    monoline(ui, &state_line, 11.0, c.b);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill(ui, "Check now", Pill::Ghost, 30.0).clicked() {
                        self.upd.dismissed = None;
                        self.upd.check_now();
                    }
                });
            });
            let build = if update::COMMIT.is_empty() { "local build".to_owned() } else { format!("{} build {}", update::BUILD_CHANNEL, &update::COMMIT[..update::COMMIT.len().min(7)]) };
            text(ui, &format!("This is version {} ({build}).", update::VERSION), 12.0, c.fg3);
        });
        ui.add_space(10.0);
    }

    fn activity(&mut self, ui: &mut egui::Ui) {
        let c = p();
        let ctx = ui.ctx().clone();
        if self.feed.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                stamp(ui, "待機中", c.b, 22.0, "activity");
                ui.add_space(8.0);
                caps(ui, "Nothing yet", 14.0, c.fg);
                text(ui, "Follow a repository to start.", 15.0, c.fg2);
            });
            return;
        }
        let mut day = String::new();
        let mut toggle_key = None;
        for (i, e) in self.feed.iter().enumerate() {
            let d = if e.at.date_naive() == Local::now().date_naive() { "Today".to_owned() } else { e.at.format("%A, %b %-d").to_string() };
            if d != day {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    jp_label(ui, "記録", 10.0, c.a);
                    monoline(ui, &d, 10.0, c.fg3);
                });
                day = d;
            }
            let key = (e.at.timestamp(), e.repo.clone());
            let row_id = ui.id().with(("activity-row", &key, &e.title));
            lazy_row(ui, row_id, |ui| {
                let k = row_in(&ctx, self.list_since, i);
                let open = self.open_events.contains(&key);
                let expandable = e.kind == Kind::Commits && !e.lines.is_empty();
                let newest = i == 0;
                let r = egui::Frame::new().outer_margin(Margin { left: (14.0 * (1.0 - k)) as i8, ..Default::default() }).inner_margin(Margin::symmetric(0, 7)).show(ui, |ui| {
                    ui.multiply_opacity(k);
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (mr, _) = ui.allocate_exact_size(Vec2::new(12.0, 18.0), Sense::hover());
                        if newest {
                            glow(ui.painter(), mr.center(), 8.0, c.a.gamma_multiply(0.4));
                            diamond(ui.painter(), mr.center(), 4.5, c.a);
                        } else {
                            diamond(ui.painter(), mr.center(), 2.5, kind_color(e.kind).gamma_multiply(0.8));
                        }
                        ui.allocate_ui_with_layout(Vec2::new(62.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_min_width(62.0);
                            monoline(ui, &time12(e.at), 12.0, if newest { c.a } else { c.fg3 });
                        });
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.horizontal(|ui| {
                                let mut tags = Vec::new();
                                if e.kind == Kind::Commits {
                                    tags.push((format!("{} new", e.commits), info()));
                                    if let Some(m) = e.marked.filter(|m| *m > 0) {
                                        tags.push((format!("{m} watched"), good()));
                                    }
                                }
                                let tw: f32 = tags.iter().map(|t| t.0.len() as f32 * 6.5 + 22.0).sum();
                                ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - tw).max(40.0), 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    line(ui, &e.title, &e.title, body(16.0), c.fg, 0.0);
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    for (t, col) in tags.iter().rev() {
                                        badge(ui, t, *col);
                                    }
                                });
                            });
                            let sub = if e.kind == Kind::Commits {
                                let head = if e.detail.is_empty() { format!("{} commits", e.lines.len()) } else { e.detail.clone() };
                                if expandable {
                                    format!("{head} · {}", if open { "hide" } else { "show" })
                                } else {
                                    head
                                }
                            } else if e.detail.is_empty() {
                                e.repo.clone()
                            } else {
                                e.detail.clone()
                            };
                            if !sub.is_empty() {
                                line(ui, &sub, &sub, mono(11.0), c.fg3, 0.3);
                            }
                            if open {
                                ui.add_space(4.0);
                                for l in &e.lines {
                                    let (sha, msg) = l.split_once(' ').unwrap_or((l, ""));
                                    let mut job = egui::text::LayoutJob::default();
                                    job.append(sha, 0.0, egui::TextFormat { font_id: mono(11.0), color: c.a2, ..Default::default() });
                                    job.append(msg, 6.0, egui::TextFormat { font_id: body(14.0), color: c.fg2, ..Default::default() });
                                    ui.add(egui::Label::new(job).wrap());
                                }
                            }
                        });
                    });
                });
                let rect = r.response.rect;
                ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0_f32, c.line));
                if expandable {
                    let resp = r.response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        toggle_key = Some(key.clone());
                    }
                }
            });
        }
        if let Some(k) = toggle_key {
            if !self.open_events.remove(&k) {
                self.open_events.insert(k);
            }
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
        let c = p();
        let ctx = ui.ctx().clone();
        let last = self.last.clone();
        let q = self.search.trim().to_lowercase();
        let mut rows: Vec<Repo> = self.repos.iter().filter(|r| q.is_empty() || r.id().contains(&q)).cloned().collect();
        let epoch = Local.timestamp_opt(0, 0).unwrap();
        rows.sort_by_key(|r| std::cmp::Reverse(last.get(&r.id()).copied().unwrap_or(epoch)));
        if rows.is_empty() {
            ui.add_space(16.0);
            ui.vertical_centered(|ui| {
                text(ui, if self.repos.is_empty() { "No repositories yet. Follow one with + Follow." } else { "Nothing matches the filter." }, 15.0, c.fg2);
            });
        }
        for (i, r) in rows.into_iter().enumerate() {
            let id = r.id();
            let open = self.expanded.as_deref() == Some(id.as_str());
            let (color, tag) = if r.dmca.is_some() {
                (warn(), Some("DMCA"))
            } else if r.gone.is_some() {
                (muted(), Some("gone"))
            } else if r.paused {
                (info(), Some("paused"))
            } else {
                (good(), None)
            };
            let row_id = ui.id().with(("repo-row", &id, open));
            lazy_row(ui, row_id, |ui| {
                let k = row_in(&ctx, self.list_since, i);
                let frame = egui::Frame::new()
                    .outer_margin(Margin { left: (14.0 * (1.0 - k)) as i8, top: if open { 4 } else { 0 }, bottom: if open { 4 } else { 0 }, right: 0 })
                    .fill(if open { c.panel.gamma_multiply(0.8) } else { Color32::TRANSPARENT })
                    .stroke(if open { Stroke::new(1.0_f32, c.a.gamma_multiply(0.45)) } else { Stroke::NONE })
                    .corner_radius(CornerRadius::same(18))
                    .inner_margin(if open { Margin::symmetric(12, 10) } else { Margin::symmetric(2, 9) })
                    .show(ui, |ui| {
                        ui.multiply_opacity(k);
                        ui.set_width(ui.available_width());
                        let head = ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 36.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(t) = tag {
                                badge(ui, t, color);
                            }
                            let when = match last.get(&id) {
                                Some(t) => ago(*t),
                                None => "quiet".to_owned(),
                            };
                            ui.allocate_ui_with_layout(Vec2::new(70.0, 20.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                monoline(ui, &when, 10.0, c.fg3);
                            });
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                dot(ui, color);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    line(ui, &r.key, &r.key, body(16.0), c.fg, 0.0);
                                    let sha = self.heads.get(&id).map(|h| format!(" · {}", &h[..h.len().min(7)])).unwrap_or_default();
                                    let sub = format!("{}{sha}", r.clone);
                                    line(ui, &sub, &sub, mono(11.0), c.fg3, 0.2);
                                });
                            });
                        });
                        if open {
                            self.editor(ui, &r);
                        }
                        head.response
                    });
                if !open {
                    let rect = frame.response.rect;
                    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0_f32, c.line));
                }
                let resp = frame.inner.interact(Sense::click()).on_hover_text(r.hover()).on_hover_cursor(egui::CursorIcon::PointingHand);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &r.key));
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
            });
        }
    }

    fn editor(&mut self, ui: &mut egui::Ui, r: &Repo) {
        let c = p();
        ui.add_space(6.0);
        ui.add(egui::Label::new(egui::RichText::new(format!("COPY: {}", r.clone)).font(mono(11.0)).color(c.fg3)).wrap());
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(u) = link_buttons(ui, r, true) {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&u));
            }
            if pill(ui, "Open the folder", Pill::Ghost, 30.0).clicked() {
                system::open_folder(&r.clone);
            }
            let pause = if r.paused { "Resume" } else { "Pause" };
            if pill(ui, pause, Pill::Ghost, 30.0).clicked() {
                let op = if r.paused { "resume" } else { "pause" };
                self.request(op, &r.key, json!({}), format!("{pause} {}", r.key));
            }
        });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(64.0, 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(64.0);
                caps(ui, "Branch", 11.0, c.fg2);
            });
            let w = (ui.available_width() - 88.0).max(60.0);
            field(ui, &mut self.edit_branch, "", false, w);
            let b = self.edit_branch.trim().to_owned();
            if pill_ex(ui, "Follow", Pill::Primary, 34.0, !b.is_empty() && b != r.branch, Some(80.0)).clicked() {
                self.request("branch", &r.key, json!({ "branch": b }), format!("Follow '{b}' on {}", r.key));
            }
        });
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(64.0, 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(64.0);
                line(ui, "WATCHED", "Watched paths", title(11.0), c.fg2, 1.3)
                    .on_hover_text("Commits that touch these folders or files get a highlight. Separate them with commas, like src, docs/readme.md");
            });
            let w = (ui.available_width() - 88.0).max(60.0);
            field(ui, &mut self.edit_paths, "src, assets", false, w);
            let paths: Vec<String> = self.edit_paths.split(',').map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()).collect();
            if pill_ex(ui, "Save", Pill::Primary, 34.0, paths != r.paths, Some(80.0)).clicked() {
                self.request("paths", &r.key, json!({ "paths": paths }), format!("Watched paths for {}", r.key));
            }
        });
        ui.add_space(2.0);
        if self.confirm_remove {
            banner(ui, c.c, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(format!("STOP FOLLOWING {}?", r.key.to_uppercase())).font(title(13.0)).extra_letter_spacing(1.0).color(c.fg)).wrap());
                toggle(ui, &mut self.remove_delete, "Also delete the copy on this PC");
                ui.horizontal_wrapped(|ui| {
                    let label = if self.remove_delete { "Stop following and delete" } else { "Stop following" };
                    if pill(ui, label, Pill::Danger, 32.0).clicked() {
                        self.request("remove", &r.key, json!({ "delete": self.remove_delete }), format!("Stop following {}", r.key));
                        self.confirm_remove = false;
                        self.expanded = None;
                    }
                    if pill(ui, "Cancel", Pill::Ghost, 32.0).clicked() {
                        self.confirm_remove = false;
                    }
                });
            });
        } else if pill(ui, "Stop following...", Pill::Danger, 30.0).clicked() {
            self.confirm_remove = true;
        }
    }
}

fn now_secs(ctx: &egui::Context) -> f64 {
    now(ctx)
}

fn mix_panel() -> Color32 {
    let c = p();
    theme::mix(c.panel, c.bg, 0.15)
}

pub fn row_in(ctx: &egui::Context, t0: f64, i: usize) -> f32 {
    if !motion() {
        return 1.0;
    }
    let delay = i.min(14) as f64 * 0.05;
    ease((((now(ctx) - t0 - delay) / 0.45) as f32).clamp(0.0, 1.0))
}

fn link_buttons(ui: &mut egui::Ui, r: &Repo, small: bool) -> Option<String> {
    let mut picked = None;
    for (label, url) in r.links() {
        let clicked = if small { pill(ui, &label, Pill::Ghost, 30.0) } else { ui.button(&label) }.on_hover_text(&url).clicked();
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
    fn motion_follows_only_the_reduce_motion_toggle_and_the_window_being_shown() {
        assert!(motion_wanted(true, false));
        assert!(!motion_wanted(true, true));
        assert!(!motion_wanted(false, false));
        assert!(!motion_wanted(false, true));
        let theme_src = include_str!("theme.rs");
        assert!(!theme_src.contains(&["SPI_GET", "CLIENTAREAANIMATION"].concat()), "the Windows animation setting is not read");
    }

    #[test]
    fn a_still_screen_wakes_just_after_each_new_second() {
        for ms in [0u32, 1, 500, 984, 999] {
            let wait = to_next_second(ms);
            let lands = (ms as u64 + wait) % 1000;
            assert!(wait <= 1040 && (20..60).contains(&lands), "{ms} ms waits {wait} ms and lands {lands} ms into the next second");
            let early = (ms as u64 + wait - 17) % 1000;
            assert!(early < 500, "a wake one frame early still lands in the new second, not {early} ms before it ends");
        }
    }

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
        k.click("Activity", 0, &mut |ui| tab_bar(ui, &mut tab, 4, shown, &mut search));
        assert!(tab == Tab::Activity);
    }

    #[test]
    fn a_double_click_on_the_title_area_maximizes_and_restores() {
        let ctx = egui::Context::default();
        let t = std::cell::Cell::new(0.0);
        let run = |events: Vec<egui::Event>, maximized: bool| {
            t.set(t.get() + 0.05);
            let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(456.0, 740.0))), time: Some(t.get()), events, ..Default::default() };
            input.viewports.entry(egui::ViewportId::ROOT).or_default().maximized = Some(maximized);
            let out = ctx.run(input, |ctx| {
                egui::TopBottomPanel::top("head").show(ctx, |ui| {
                    ui.set_min_height(40.0);
                    title_drag(ui);
                });
            });
            out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default()
        };
        let at = Pos2::new(200.0, 20.0);
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let double = |maximized: bool| {
            let mut cmds = run(vec![egui::Event::PointerMoved(at)], maximized);
            for pressed in [true, false, true, false] {
                cmds.extend(run(vec![press(pressed)], maximized));
            }
            cmds
        };
        let cmds = double(false);
        assert!(cmds.iter().any(|c| matches!(c, egui::ViewportCommand::Maximized(true))), "{cmds:?}");
        assert!(!cmds.iter().any(|c| matches!(c, egui::ViewportCommand::StartDrag)), "a click without moving does not drag");
        t.set(t.get() + 1.0);
        let cmds = double(true);
        assert!(cmds.iter().any(|c| matches!(c, egui::ViewportCommand::Maximized(false))), "{cmds:?}");
    }

    fn sup_running() -> SupState {
        SupState { pid: Some(1), ..Default::default() }
    }

    #[test]
    fn the_window_edges_resize_and_the_middle_does_not() {
        use egui::ResizeDirection as D;
        let s = Rect::from_min_size(Pos2::ZERO, Vec2::new(456.0, 740.0));
        assert!(matches!(resize_dir(s, Pos2::new(2.0, 300.0)), Some(D::West)));
        assert!(matches!(resize_dir(s, Pos2::new(454.0, 300.0)), Some(D::East)));
        assert!(matches!(resize_dir(s, Pos2::new(200.0, 738.0)), Some(D::South)));
        assert!(matches!(resize_dir(s, Pos2::new(200.0, 1.0)), Some(D::North)));
        assert!(matches!(resize_dir(s, Pos2::new(452.0, 736.0)), Some(D::SouthEast)));
        assert!(matches!(resize_dir(s, Pos2::new(3.0, 12.0)), Some(D::NorthWest)));
        assert!(resize_dir(s, Pos2::new(200.0, 300.0)).is_none());
        assert!(resize_dir(s, Pos2::new(456.0 - 40.0, 48.0)).is_none(), "the close button stays clickable");
    }

    #[test]
    fn the_hero_reads_the_watcher_state() {
        let now = Local::now();
        let waiting = Status { phase: "waiting".into(), next_pass: Some((now + chrono::Duration::seconds(534)).fixed_offset()), ..Default::default() };
        let h = hero_state(Some(&waiting), true, &sup_running(), now, false, None);
        assert_eq!(h.jp, "待機中");
        assert!(h.big == "8:54" || h.big == "8:53", "{}", h.big);
        let pass = Pass { started: None, ended: now.fixed_offset(), checked: 2, news: vec!["cloned someone/port".into(), "other/port 3".into()], why: "start".into() };
        assert_eq!(hero_state(Some(&waiting), true, &sup_running(), now, false, Some(&pass)).verdict, "Standby · 2 updates");
        let checking = Status { phase: "checking".into(), done: 3, total: 12, detail: "someone/port".into(), updated: Some(now.fixed_offset()), ..Default::default() };
        let h = hero_state(Some(&checking), true, &sup_running(), now, true, None);
        assert_eq!((h.jp, h.big.as_str()), ("走査中", "3/12"));
        assert!(h.verdict.contains("someone/port"));
        let h = hero_state(None, false, &SupState::default(), now, false, None);
        assert_eq!((h.jp, h.big.as_str()), ("停止", "OFF"));
    }

    #[test]
    fn both_main_screens_draw_without_overflowing_a_narrow_window() {
        for width in [328.0f32, 412.0] {
            for screen in 0..2 {
                let ctx = egui::Context::default();
                theme::install(&ctx);
                style(&ctx);
                let h = Hero {
                    label: "Next pass".into(),
                    big: "12:34".into(),
                    jp: "待機中",
                    verdict: "Standby · a very long verdict that has to end in an ellipsis instead of running past the edge".into(),
                    verdict_color: good(),
                    busy: false,
                    blips: vec![good(); 7],
                    ticker: vec!["SOMEONE/A-PORT-WITH-A-LONG-NAME · 3 MIN AGO".to_owned(); 4].into(),
                    count: 7,
                };
                let mut used = Rect::NOTHING;
                let mut avail = Rect::NOTHING;
                for _ in 0..2 {
                    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 600.0))), ..Default::default() };
                    let _ = ctx.run(input, |ctx| {
                        egui::CentralPanel::default().frame(egui::Frame::new()).show(ctx, |ui| {
                            avail = ui.max_rect();
                            if screen == 1 {
                                hero::feed(ui, &h);
                            } else {
                                hero::radar(ui, &h, 148.0);
                                line(ui, &h.verdict.to_uppercase(), &h.verdict, title(13.0), h.verdict_color, 1.8);
                            }
                            used = ui.min_rect();
                        });
                    });
                }
                assert!(used.right() <= avail.right() + 0.5, "screen {screen} at {width}: {used:?} past {avail:?}");
            }
        }
    }
}
