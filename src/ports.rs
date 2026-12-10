use crate::data::normalize_repo;
use crate::update::VERSION;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

pub const API: &str = "https://vi.hails.app/api/v1/";
pub const VI_ID: &str = "~vi";
pub const VI_NAME: &str = "VI";
pub const MIN_INTERVAL: u32 = 10;
pub const MAX_INTERVAL: u32 = 360;
pub const DEFAULT_INTERVAL: u32 = 30;
const STORE_FILE: &str = "new-ports.json";
const SEEN_KEEP: usize = 1000;
const RETRY: Duration = Duration::from_secs(300);
const GAP: Duration = Duration::from_millis(300);

mod when {
    use chrono::{DateTime, Utc};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(t: &Option<DateTime<Utc>>, s: S) -> Result<S::Ok, S::Error> {
        match t {
            Some(t) => s.serialize_some(&t.to_rfc3339()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<DateTime<Utc>>, D::Error> {
        let raw: Option<String> = Option::deserialize(d)?;
        Ok(raw.and_then(|r| DateTime::parse_from_rfc3339(&r).ok()).map(|t| t.with_timezone(&Utc)))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    pub id: String,
    pub name: String,
}

impl Game {
    pub fn vi() -> Game {
        Game { id: VI_ID.into(), name: VI_NAME.into() }
    }

    pub fn is_vi(&self) -> bool {
        self.id == VI_ID
    }

    pub fn path(&self) -> String {
        if self.is_vi() {
            "radar".into()
        } else {
            format!("games/{}?sort=found&limit=50", encode(&self.id))
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameHit {
    pub game: Game,
    pub ports: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub repo: String,
    pub url: String,
    pub description: String,
    pub found: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewPort {
    pub game: String,
    pub game_name: String,
    pub repo: String,
    pub url: String,
    pub description: String,
    pub found: Option<String>,
    #[serde(with = "when")]
    pub at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GameSeen {
    #[serde(with = "when")]
    pub since: Option<DateTime<Utc>>,
    #[serde(with = "when")]
    pub checked: Option<DateTime<Utc>>,
    pub primed: bool,
    pub seen: Vec<String>,
    pub etag: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub games: HashMap<String, GameSeen>,
    pub items: Vec<NewPort>,
}

impl Store {
    pub fn load(dir: &Path) -> Store {
        std::fs::read(dir.join(STORE_FILE))
            .ok()
            .and_then(|b| serde_json::from_str(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let tmp = dir.join(format!("{STORE_FILE}.tmp"));
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).unwrap_or_default())?;
        std::fs::rename(tmp, dir.join(STORE_FILE))
    }

    pub fn start(&mut self, game: &Game, now: DateTime<Utc>) {
        self.games.entry(game.id.clone()).or_insert_with(|| GameSeen { since: Some(now), ..Default::default() });
    }

    pub fn record(&mut self, game: &Game, found: &[Found], now: DateTime<Utc>) -> Vec<NewPort> {
        self.start(game, now);
        let listed: HashSet<String> = self.items.iter().map(|p| p.repo.to_lowercase()).collect();
        let g = self.games.get_mut(&game.id).expect("started above");
        let since = *g.since.get_or_insert(now);
        let mut known: HashSet<String> = g.seen.iter().cloned().collect();
        let mut fresh = Vec::new();
        for f in found {
            let k = f.repo.to_lowercase();
            if !known.insert(k.clone()) {
                continue;
            }
            g.seen.push(k.clone());
            let after = f.found.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).is_none_or(|t| t.with_timezone(&Utc) >= since);
            if g.primed && after && !listed.contains(&k) {
                fresh.push(NewPort {
                    game: game.id.clone(),
                    game_name: game.name.clone(),
                    repo: f.repo.clone(),
                    url: f.url.clone(),
                    description: f.description.clone(),
                    found: f.found.clone(),
                    at: Some(now),
                });
            }
        }
        if g.seen.len() > SEEN_KEEP {
            let cut = g.seen.len() - SEEN_KEEP;
            g.seen.drain(..cut);
        }
        g.primed = true;
        g.checked = Some(now);
        self.items.extend(fresh.iter().cloned());
        fresh
    }

    pub fn dismiss(&mut self, repo: &str) {
        let k = repo.to_lowercase();
        self.items.retain(|p| p.repo.to_lowercase() != k);
    }

    pub fn forget(&mut self, game: &str) {
        self.games.remove(game);
        self.items.retain(|p| p.game != game);
    }
}

pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn every(m: u32) -> String {
    if m < 60 {
        format!("{m} min")
    } else if m.is_multiple_of(60) {
        format!("{} h", m / 60)
    } else {
        format!("{} h {} min", m / 60, m % 60)
    }
}

pub fn clamp_interval(m: u32) -> u32 {
    if m == 0 {
        DEFAULT_INTERVAL
    } else {
        m.clamp(MIN_INTERVAL, MAX_INTERVAL)
    }
}

pub fn wait_text(secs: u64) -> String {
    if secs < 60 {
        format!("{} s", secs.max(1))
    } else {
        every(secs.div_ceil(60).min(u32::MAX as u64) as u32)
    }
}

pub fn mask(key: &str) -> String {
    let head: String = key.chars().take(10).collect();
    format!("{head}…")
}

fn text(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_owned)
}

fn found_of(v: &Value, when: &str) -> Option<Found> {
    let repo = normalize_repo(v.get("repo").and_then(Value::as_str)?).ok()?;
    let description: String = text(v, "description").unwrap_or_default().trim().chars().take(300).collect();
    Some(Found { url: format!("https://github.com/{repo}"), repo, description, found: text(v, when).filter(|t| !t.is_empty()) })
}

pub fn parse_ports(v: &Value) -> Vec<Found> {
    v.get("ports").and_then(Value::as_array).map(|a| a.iter().filter_map(|p| found_of(p, "first_seen")).collect()).unwrap_or_default()
}

pub fn parse_radar(v: &Value) -> Vec<Found> {
    v.get("found")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter(|p| p.get("vi").and_then(Value::as_bool) == Some(true)).filter_map(|p| found_of(p, "found")).collect())
        .unwrap_or_default()
}

pub fn parse_games(v: &Value) -> Vec<GameHit> {
    v.get("games")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|g| {
                    let id = text(g, "id").filter(|s| !s.is_empty())?;
                    let name = text(g, "name").filter(|s| !s.is_empty())?;
                    Some(GameHit { game: Game { id, name }, ports: g.get("ports").and_then(Value::as_u64).unwrap_or(0) })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_key(v: &Value) -> Option<String> {
    text(v, "key").filter(|k| !k.trim().is_empty())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyInfo {
    pub limit: Option<u64>,
    pub remaining: Option<u64>,
    pub lapses: String,
}

pub fn parse_key_info(v: &Value) -> KeyInfo {
    KeyInfo { limit: v.get("limit").and_then(Value::as_u64), remaining: v.get("remaining").and_then(Value::as_u64), lapses: text(v, "lapses").unwrap_or_default() }
}

#[derive(Clone, Debug, Default)]
pub struct Reply {
    pub status: u16,
    pub body: Value,
    pub etag: String,
    pub retry_after: Option<u64>,
    pub remaining: Option<u64>,
    pub reset: Option<u64>,
}

impl Reply {
    pub fn code(&self) -> &str {
        self.body.pointer("/error/code").and_then(Value::as_str).unwrap_or("")
    }

    fn message(&self) -> &str {
        self.body.pointer("/error/message").and_then(Value::as_str).unwrap_or("")
    }

    fn later(&self) -> String {
        self.retry_after.map(wait_text).unwrap_or_else(|| "a while".into())
    }
}

pub fn clean_etag(e: &str) -> String {
    let inner = e.trim().trim_start_matches("W/").trim_matches('"');
    let inner = ["-gzip", "-br", "-zstd"].iter().fold(inner, |s, suf| s.strip_suffix(suf).unwrap_or(s));
    if inner.is_empty() {
        String::new()
    } else {
        format!("\"{inner}\"")
    }
}

pub fn explain(r: &Reply) -> String {
    match r.code() {
        "vpn_refused" => "The site doesn't answer VPNs or servers without a key. Turn the VPN off, or get a free key in Settings.".into(),
        "rate_limited" | "too_fast" => format!("The site's request limit is used up for now. Checking again in {}.", r.later()),
        "compiling" => format!("The site is updating its data. Checking again in {}.", r.later()),
        "invalid_key" => "The saved site key doesn't work anymore (deleted, banned, or unused for 90 days), so checks go without it. Remove it or get a new one in Settings.".into(),
        "banned" => format!("The site has blocked this connection or key for now: {}", r.message()),
        "unknown_game" => "The site doesn't list this game anymore.".into(),
        _ if !r.message().is_empty() => format!("The site answered {}: {}", r.status, r.message()),
        _ => format!("The site answered {}.", r.status),
    }
}

pub fn key_error(r: &Reply) -> String {
    match r.code() {
        "vpn_refused" => "Keys can only be made from a normal connection, not through a VPN or from a server. Turn the VPN off for a moment and try again; the key then works from anywhere.".into(),
        "key_making_banned" => format!("This connection can't make new keys right now, because too many keys were made or retired from it. Try again in {}.", r.later()),
        "one_key_a_day" => format!("Only one new key a day can be made from this connection. Try again in {}, or paste a key you already have below.", r.later()),
        "too_many_keys" => "This connection already has 3 working keys. Paste one of them below instead.".into(),
        "banned" => format!("The site has blocked this connection for now: {}", r.message()),
        _ => explain(r),
    }
}

pub const NETWORK: &str = "The site could not be reached. Check the internet connection.";

fn reply_of(resp: ureq::Response) -> Reply {
    let num = |n: &str| resp.header(n).and_then(|v| v.trim().parse::<u64>().ok());
    let (retry_after, remaining, reset) = (num("Retry-After"), num("RateLimit-Remaining"), num("RateLimit-Reset"));
    let etag = resp.header("ETag").map(clean_etag).unwrap_or_default();
    let status = resp.status();
    let body = if status == 304 { Value::Null } else { resp.into_json::<Value>().unwrap_or(Value::Null) };
    Reply { status, body, etag, retry_after, remaining, reset }
}

pub fn http(method: &str, path: &str, key: &str, etag: &str, body: Option<Value>) -> Result<Reply, String> {
    let mut req = ureq::request(method, &format!("{API}{path}"))
        .set("User-Agent", &format!("PortTracker/{VERSION}"))
        .set("Accept", "application/json")
        .timeout(Duration::from_secs(30));
    if !key.is_empty() {
        req = req.set("Authorization", &format!("Bearer {key}"));
    }
    if !etag.is_empty() {
        req = req.set("If-None-Match", etag);
    }
    let sent = match body {
        Some(b) => req.send_json(b),
        None => req.call(),
    };
    match sent {
        Ok(r) | Err(ureq::Error::Status(_, r)) => Ok(reply_of(r)),
        Err(_) => Err(NETWORK.into()),
    }
}

pub fn toast_text(items: &[NewPort]) -> (String, String) {
    match items {
        [one] => ("New port found".into(), format!("{} ({})", one.repo, one.game_name)),
        _ => {
            let names: Vec<&str> = items.iter().take(4).map(|p| p.repo.as_str()).collect();
            let more = if items.len() > 4 { format!(" and {} more", items.len() - 4) } else { String::new() };
            (format!("{} new ports found", items.len()), format!("{}{more}", names.join(", ")))
        }
    }
}

const TOAST: &str = r#"try { [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null; $x = New-Object Windows.Data.Xml.Dom.XmlDocument; $x.LoadXml(("<toast><visual><binding template='ToastGeneric'><text>{0}</text><text>{1}</text></binding></visual></toast>" -f [Security.SecurityElement]::Escape($env:PT_TOAST_TITLE), [Security.SecurityElement]::Escape($env:PT_TOAST_TEXT))); [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe').Show([Windows.UI.Notifications.ToastNotification]::new($x)) } catch { }"#;

pub fn toast(title: &str, body: &str) {
    let _ = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", TOAST])
        .env("PT_TOAST_TITLE", title)
        .env("PT_TOAST_TEXT", body)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub games: Vec<Game>,
    pub key: String,
    pub interval_min: u32,
    pub notify: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum KeyMake {
    #[default]
    Idle,
    Working,
    Failed(String),
}

#[derive(Default)]
pub struct Shared {
    pub config: Config,
    pub store: Store,
    pub errors: HashMap<String, String>,
    pub note: Option<String>,
    pub last_check: Option<DateTime<Utc>>,
    pub searches: HashMap<String, Result<Vec<GameHit>, String>>,
    pub searching: Option<String>,
    pub key_make: KeyMake,
    pub new_key: Option<String>,
    pub key_info: Option<Result<KeyInfo, String>>,
    pub key_bad: bool,
}

pub enum Cmd {
    Search(String),
    MakeKey,
    KeyInfo,
}

pub type Fetch = Box<dyn FnMut(&str, &str, &str, &str, Option<Value>) -> Result<Reply, String> + Send>;
pub type Notify = Box<dyn FnMut(&str, &str) + Send>;

pub struct Worker {
    shared: Arc<Mutex<Shared>>,
    dir: Option<PathBuf>,
    fetch: Fetch,
    notify: Notify,
    blocked: Option<Instant>,
    retry: HashMap<String, Instant>,
    last: Option<Instant>,
}

impl Worker {
    pub fn new(shared: Arc<Mutex<Shared>>, dir: Option<PathBuf>, fetch: Fetch, notify: Notify) -> Worker {
        Worker { shared, dir, fetch, notify, blocked: None, retry: HashMap::new(), last: None }
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        loop {
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(c) => self.handle(c),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.tick();
        }
    }

    fn pace(&mut self) {
        if let Some(l) = self.last {
            let gone = l.elapsed();
            if gone < GAP {
                std::thread::sleep(GAP - gone);
            }
        }
        self.last = Some(Instant::now());
    }

    fn blocked_for(&self) -> Option<Duration> {
        self.blocked.and_then(|b| b.checked_duration_since(Instant::now())).filter(|d| !d.is_zero())
    }

    fn key(&self) -> String {
        let s = self.shared.lock().unwrap();
        if s.key_bad {
            String::new()
        } else {
            s.config.key.clone()
        }
    }

    fn limits(&mut self, r: &Reply) {
        let wait = if matches!(r.status, 429 | 503) {
            Some(r.retry_after.unwrap_or(60))
        } else if r.remaining == Some(0) {
            Some(r.reset.unwrap_or(60))
        } else {
            None
        };
        if let Some(w) = wait {
            self.blocked = Some(Instant::now() + Duration::from_secs(w.max(1)));
        }
    }

    fn save(&self, s: &Shared) {
        if let Some(d) = &self.dir {
            let _ = s.store.save(d);
        }
    }

    pub fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Search(q) => self.search(q),
            Cmd::MakeKey => self.make_key(),
            Cmd::KeyInfo => self.key_info(),
        }
    }

    fn search(&mut self, q: String) {
        let q = q.trim().to_lowercase();
        if q.is_empty() || matches!(self.shared.lock().unwrap().searches.get(&q), Some(Ok(_))) {
            return;
        }
        if let Some(d) = self.blocked_for() {
            let msg = format!("The site's request limit is used up for now. Search again in {}.", wait_text(d.as_secs() + 1));
            self.shared.lock().unwrap().searches.insert(q, Err(msg));
            return;
        }
        self.shared.lock().unwrap().searching = Some(q.clone());
        self.pace();
        let key = self.key();
        let got = (self.fetch)("GET", &format!("games?q={}&limit=20", encode(&q)), &key, "", None);
        let out = match got {
            Ok(r) => {
                self.limits(&r);
                if r.code() == "invalid_key" {
                    self.shared.lock().unwrap().key_bad = true;
                }
                if r.status == 200 {
                    Ok(parse_games(&r.body))
                } else {
                    Err(explain(&r))
                }
            }
            Err(e) => Err(e),
        };
        let mut s = self.shared.lock().unwrap();
        s.searches.insert(q, out);
        s.searching = None;
    }

    fn make_key(&mut self) {
        self.shared.lock().unwrap().key_make = KeyMake::Working;
        self.pace();
        let got = (self.fetch)("POST", "keys", "", "", Some(json!({ "name": "Port Tracker" })));
        let mut s = self.shared.lock().unwrap();
        s.key_make = match got {
            Ok(r) if matches!(r.status, 200 | 201) => match parse_key(&r.body) {
                Some(k) => {
                    s.new_key = Some(k);
                    KeyMake::Idle
                }
                None => KeyMake::Failed("The site's answer had no key in it. Try again later.".into()),
            },
            Ok(r) => KeyMake::Failed(key_error(&r)),
            Err(e) => KeyMake::Failed(e),
        };
    }

    fn key_info(&mut self) {
        let key = self.shared.lock().unwrap().config.key.clone();
        if key.is_empty() {
            self.shared.lock().unwrap().key_info = None;
            return;
        }
        self.pace();
        let got = (self.fetch)("GET", "keys/me", &key, "", None);
        let mut s = self.shared.lock().unwrap();
        if s.config.key != key {
            return;
        }
        s.key_info = Some(match got {
            Ok(r) if r.status == 200 => {
                s.key_bad = false;
                Ok(parse_key_info(&r.body))
            }
            Ok(r) => {
                if r.code() == "invalid_key" {
                    s.key_bad = true;
                }
                Err(explain(&r))
            }
            Err(e) => Err(e),
        });
    }

    pub fn tick(&mut self) {
        if self.blocked_for().is_some() {
            return;
        }
        let now_i = Instant::now();
        let picked = {
            let s = self.shared.lock().unwrap();
            let gap = chrono::Duration::minutes(clamp_interval(s.config.interval_min) as i64);
            let now = Utc::now();
            let mut due: Vec<(Option<DateTime<Utc>>, Game)> = s
                .config
                .games
                .iter()
                .filter(|g| self.retry.get(&g.id).is_none_or(|t| now_i >= *t))
                .map(|g| (s.store.games.get(&g.id).and_then(|x| x.checked), g.clone()))
                .filter(|(c, _)| c.is_none_or(|c| now - c >= gap))
                .collect();
            due.sort_by_key(|(c, _)| *c);
            due.into_iter().next().map(|(_, g)| {
                let etag = s.store.games.get(&g.id).filter(|x| x.primed).map(|x| x.etag.clone()).unwrap_or_default();
                (g, etag, gap)
            })
        };
        let Some((game, etag, gap)) = picked else { return };
        self.pace();
        let key = self.key();
        let got = (self.fetch)("GET", &game.path(), &key, &etag, None);
        let shared = self.shared.clone();
        let mut s = shared.lock().unwrap();
        let still = s.config.games.iter().any(|g| g.id == game.id);
        let now = Utc::now();
        let id = game.id.clone();
        let mut fresh = Vec::new();
        match got {
            Err(e) => {
                s.errors.insert(id.clone(), e);
                self.retry.insert(id, now_i + RETRY);
            }
            Ok(r) => {
                self.limits(&r);
                if r.code() == "invalid_key" {
                    s.key_bad = true;
                    s.note = Some(explain(&r));
                } else if matches!(r.status, 429 | 503) {
                    s.note = Some(explain(&r));
                } else if still && r.status == 200 {
                    let found = if game.is_vi() { parse_radar(&r.body) } else { parse_ports(&r.body) };
                    fresh = s.store.record(&game, &found, now);
                    if let Some(g) = s.store.games.get_mut(&id) {
                        g.etag = r.etag.clone();
                    }
                    s.errors.remove(&id);
                    s.note = None;
                    s.last_check = Some(now);
                    self.save(&s);
                } else if still && r.status == 304 {
                    s.store.start(&game, now);
                    if let Some(g) = s.store.games.get_mut(&id) {
                        g.checked = Some(now);
                    }
                    s.errors.remove(&id);
                    s.note = None;
                    s.last_check = Some(now);
                    self.save(&s);
                } else if still && r.status != 200 && r.status != 304 {
                    s.errors.insert(id.clone(), explain(&r));
                    let wait = if r.code() == "unknown_game" { gap.to_std().unwrap_or(RETRY) } else { RETRY };
                    self.retry.insert(id, now_i + wait);
                }
            }
        }
        let notify = s.config.notify;
        drop(s);
        if notify && !fresh.is_empty() {
            let (t, b) = toast_text(&fresh);
            (self.notify)(&t, &b);
        }
    }
}

pub struct Ports {
    pub shared: Arc<Mutex<Shared>>,
    tx: Option<Sender<Cmd>>,
    dir: Option<PathBuf>,
}

impl Ports {
    pub fn start(dir: PathBuf, config: Config) -> Ports {
        let shared = Arc::new(Mutex::new(Shared { config, store: Store::load(&dir), ..Default::default() }));
        let (tx, rx) = channel();
        let worker = Worker::new(shared.clone(), Some(dir.clone()), Box::new(http), Box::new(toast));
        std::thread::spawn(move || worker.run(rx));
        Ports { shared, tx: Some(tx), dir: Some(dir) }
    }

    pub fn send(&self, c: Cmd) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(c);
        }
    }

    pub fn make_key(&self) {
        self.shared.lock().unwrap().key_make = KeyMake::Working;
        self.send(Cmd::MakeKey);
    }

    pub fn configure(&self, c: Config) {
        let mut s = self.shared.lock().unwrap();
        if s.config.key != c.key {
            s.key_bad = false;
            s.key_info = None;
            if s.key_make != KeyMake::Working {
                s.key_make = KeyMake::Idle;
            }
        }
        s.config = c;
    }

    fn save(&self, s: &Shared) {
        if let Some(d) = &self.dir {
            let _ = s.store.save(d);
        }
    }

    pub fn pick(&self, g: &Game) {
        let mut s = self.shared.lock().unwrap();
        s.store.start(g, Utc::now());
        self.save(&s);
    }

    pub fn forget(&self, id: &str) {
        let mut s = self.shared.lock().unwrap();
        s.store.forget(id);
        s.errors.remove(id);
        self.save(&s);
    }

    pub fn dismiss(&self, repo: &str) {
        let mut s = self.shared.lock().unwrap();
        s.store.dismiss(repo);
        self.save(&s);
    }

    pub fn busy(&self) -> bool {
        let s = self.shared.lock().unwrap();
        s.searching.is_some() || s.key_make == KeyMake::Working
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name);
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn ok(body: Value) -> Result<Reply, String> {
        Ok(Reply { status: 200, body, etag: "\"abc\"".into(), remaining: Some(10), reset: Some(700), ..Default::default() })
    }

    fn err_reply(code: &str) -> Reply {
        let all = fixture("errors.json");
        let e = all.as_array().unwrap().iter().find(|e| e.pointer("/body/error/code").and_then(Value::as_str) == Some(code)).unwrap().clone();
        Reply { status: e["status"].as_u64().unwrap() as u16, body: e["body"].clone(), retry_after: e["retry_after"].as_u64(), ..Default::default() }
    }

    fn racer() -> Game {
        Game { id: "star-racer-64".into(), name: "Star Racer 64".into() }
    }

    #[test]
    fn reads_the_game_search() {
        let hits = parse_games(&fixture("games-search.json"));
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].game, racer());
        assert_eq!(hits[0].ports, 28);
        assert_eq!(hits[1].ports, 1);
    }

    #[test]
    fn reads_catalog_ports_and_skips_bad_rows() {
        let f = parse_ports(&fixture("game-ports.json"));
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].repo, "alice/racer-pc");
        assert_eq!(f[0].url, "https://github.com/alice/racer-pc");
        assert_eq!(f[1].found.as_deref(), Some("2026-12-06T16:15:00-07:00"));
    }

    #[test]
    fn radar_keeps_only_the_vi_finds() {
        let f = parse_radar(&fixture("radar.json"));
        let repos: Vec<&str> = f.iter().map(|x| x.repo.as_str()).collect();
        assert_eq!(repos, ["frank/vi-port", "hank/vi-fork"]);
        assert_eq!(Game::vi().path(), "radar");
        assert_eq!(racer().path(), "games/star-racer-64?sort=found&limit=50");
    }

    #[test]
    fn first_check_is_silent_and_later_ones_report_only_new_finds() {
        let mut st = Store::default();
        let g = racer();
        let since = Utc::now();
        st.start(&g, since);
        let first = st.record(&g, &parse_ports(&fixture("game-ports.json")), since);
        assert!(first.is_empty(), "the first check must not report anything");
        assert!(st.items.is_empty());
        let later = st.record(&g, &parse_ports(&fixture("game-ports-later.json")), since + chrono::Duration::minutes(30));
        let repos: Vec<&str> = later.iter().map(|p| p.repo.as_str()).collect();
        assert_eq!(repos, ["carol/racer-recomp", "erin/racer-web"], "old finds, renamed case and ports found before picking stay quiet");
        assert_eq!(st.items.len(), 2);
        assert_eq!(later[0].game_name, "Star Racer 64");
        let again = st.record(&g, &parse_ports(&fixture("game-ports-later.json")), since + chrono::Duration::minutes(60));
        assert!(again.is_empty(), "nothing is reported twice");
        st.dismiss("CAROL/racer-recomp");
        assert_eq!(st.items.len(), 1);
        assert!(st.record(&g, &parse_ports(&fixture("game-ports-later.json")), since).is_empty(), "a dismissed port does not come back");
        st.forget(&g.id);
        assert!(st.items.is_empty() && st.games.is_empty());
    }

    #[test]
    fn store_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("pt-ports-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut st = Store::default();
        let g = racer();
        st.record(&g, &parse_ports(&fixture("game-ports.json")), Utc::now());
        st.record(&g, &parse_ports(&fixture("game-ports-later.json")), Utc::now());
        st.save(&dir).unwrap();
        let back = Store::load(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(back.items, st.items);
        assert!(back.games[&g.id].primed);
        assert_eq!(back.games[&g.id].seen.len(), 5);
    }

    #[test]
    fn reads_keys() {
        assert_eq!(parse_key(&fixture("key-created.json")).as_deref(), Some("pt_FAKEfakeFAKEfakeFAKEfakeFAKEfake"));
        let i = parse_key_info(&fixture("key-me.json"));
        assert_eq!((i.limit, i.remaining), (Some(50), Some(37)));
        assert_eq!(mask("pt_FAKEfakeFAKEfakeFAKEfakeFAKEfake"), "pt_FAKEfak…");
    }

    #[test]
    fn explains_every_refusal_in_plain_words() {
        assert!(key_error(&err_reply("vpn_refused")).contains("VPN"));
        assert!(key_error(&err_reply("key_making_banned")).contains("24 h"));
        assert!(key_error(&err_reply("one_key_a_day")).contains("1 h 30 min"));
        assert!(key_error(&err_reply("too_many_keys")).contains("3 working keys"));
        assert!(key_error(&err_reply("banned")).contains("blocked"));
        assert!(explain(&err_reply("rate_limited")).contains("5 min"));
        assert!(explain(&err_reply("compiling")).contains("1 min"));
        assert!(explain(&err_reply("invalid_key")).contains("doesn't work anymore"));
        assert!(explain(&err_reply("unknown_game")).contains("doesn't list this game"));
        assert!(explain(&Reply { status: 500, ..Default::default() }).contains("500"));
    }

    #[test]
    fn small_helpers() {
        assert_eq!(every(10), "10 min");
        assert_eq!(every(90), "1 h 30 min");
        assert_eq!(every(360), "6 h");
        assert_eq!(clamp_interval(0), 30);
        assert_eq!(clamp_interval(5), 10);
        assert_eq!(clamp_interval(1000), 360);
        assert_eq!(encode("star racer/64"), "star%20racer%2F64");
        assert_eq!(clean_etag("W/\"10d83b070e54212d7849-gzip\""), "\"10d83b070e54212d7849\"");
        assert_eq!(clean_etag("\"abc\""), "\"abc\"");
        let one = NewPort { repo: "a/b".into(), game_name: "VI".into(), ..Default::default() };
        assert_eq!(toast_text(std::slice::from_ref(&one)), ("New port found".to_owned(), "a/b (VI)".to_owned()));
        let many = vec![one.clone(); 6];
        assert_eq!(toast_text(&many).0, "6 new ports found");
        assert!(toast_text(&many).1.ends_with(" and 2 more"));
    }

    type Calls = Arc<Mutex<Vec<(String, String, String, String)>>>;

    fn worker(replies: Vec<Result<Reply, String>>, config: Config) -> (Worker, Calls, Arc<Mutex<Vec<String>>>) {
        let shared = Arc::new(Mutex::new(Shared { config, ..Default::default() }));
        let calls: Calls = Arc::default();
        let toasts: Arc<Mutex<Vec<String>>> = Arc::default();
        let (c, t) = (calls.clone(), toasts.clone());
        let mut queue = replies.into_iter();
        let fetch: Fetch = Box::new(move |m, p, k, e, _| {
            c.lock().unwrap().push((m.to_owned(), p.to_owned(), k.to_owned(), e.to_owned()));
            queue.next().unwrap_or(Err(NETWORK.into()))
        });
        let notify: Notify = Box::new(move |a, b| t.lock().unwrap().push(format!("{a}: {b}")));
        (Worker::new(shared, None, fetch, notify), calls, toasts)
    }

    fn cfg(games: Vec<Game>, key: &str, notify: bool) -> Config {
        Config { games, key: key.into(), interval_min: 30, notify }
    }

    fn age(w: &Worker, id: &str, mins: i64) {
        let mut s = w.shared.lock().unwrap();
        let g = s.store.games.get_mut(id).unwrap();
        g.checked = g.checked.map(|c| c - chrono::Duration::minutes(mins));
        g.since = g.since.map(|c| c - chrono::Duration::minutes(mins));
    }

    #[test]
    fn worker_makes_one_request_per_game_per_check_and_notifies_new_ports() {
        let replies = vec![ok(fixture("game-ports.json")), ok(fixture("radar.json")), ok(fixture("game-ports-later.json")), Ok(Reply { status: 304, ..Default::default() })];
        let (mut w, calls, toasts) = worker(replies, cfg(vec![racer(), Game::vi()], "pt_FAKE", true));
        for _ in 0..4 {
            w.tick();
        }
        assert_eq!(calls.lock().unwrap().len(), 2, "one request per game, then nothing until the interval passes");
        assert!(toasts.lock().unwrap().is_empty(), "the first check is silent");
        assert!(w.shared.lock().unwrap().store.items.is_empty());
        age(&w, "star-racer-64", 31);
        age(&w, VI_ID, 31);
        w.tick();
        w.tick();
        w.tick();
        let c = calls.lock().unwrap().clone();
        assert_eq!(c.len(), 4);
        assert_eq!(c[0].1, "games/star-racer-64?sort=found&limit=50");
        assert_eq!(c[1].1, "radar");
        assert_eq!(c[2].3, "\"abc\"", "the second check sends the ETag it got");
        assert!(c.iter().all(|x| x.2 == "pt_FAKE"), "the key goes with each request");
        assert_eq!(toasts.lock().unwrap().as_slice(), ["2 new ports found: carol/racer-recomp, erin/racer-web"]);
        let s = w.shared.lock().unwrap();
        assert_eq!(s.store.items.len(), 2);
        assert!(s.errors.is_empty());
    }

    #[test]
    fn notifications_follow_the_setting() {
        let replies = vec![ok(fixture("game-ports.json")), ok(fixture("game-ports-later.json"))];
        let (mut w, _, toasts) = worker(replies, cfg(vec![racer()], "", false));
        w.tick();
        age(&w, "star-racer-64", 31);
        w.tick();
        assert!(toasts.lock().unwrap().is_empty());
        assert_eq!(w.shared.lock().unwrap().store.items.len(), 2, "the list still fills with notifications off");
    }

    #[test]
    fn nothing_is_checked_without_a_picked_game() {
        let (mut w, calls, _) = worker(vec![], cfg(vec![], "", true));
        w.tick();
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn worker_backs_off_on_limits_and_drops_a_bad_key() {
        let mut limited = err_reply("rate_limited");
        limited.retry_after = Some(120);
        let replies = vec![Ok(limited), Ok(err_reply("invalid_key"))];
        let (mut w, calls, _) = worker(replies, cfg(vec![racer()], "pt_BAD", true));
        w.tick();
        w.tick();
        assert_eq!(calls.lock().unwrap().len(), 1, "no request while Retry-After runs");
        assert!(w.shared.lock().unwrap().note.as_deref().unwrap().contains("2 min"));
        w.blocked = None;
        w.tick();
        assert!(w.shared.lock().unwrap().key_bad);
        let mut more = vec![ok(fixture("game-ports.json"))].into_iter();
        let keys: Calls = Arc::default();
        let k2 = keys.clone();
        w.fetch = Box::new(move |m, p, k, e, _| {
            k2.lock().unwrap().push((m.to_owned(), p.to_owned(), k.to_owned(), e.to_owned()));
            more.next().unwrap_or(Err(NETWORK.into()))
        });
        w.tick();
        assert_eq!(keys.lock().unwrap()[0].2, "", "after the site refused the key, checks go without it");
        assert!(w.shared.lock().unwrap().store.games["star-racer-64"].primed);
    }

    #[test]
    fn network_errors_wait_before_trying_again() {
        let (mut w, calls, _) = worker(vec![Err(NETWORK.into())], cfg(vec![racer()], "", true));
        w.tick();
        w.tick();
        assert_eq!(calls.lock().unwrap().len(), 1);
        assert_eq!(w.shared.lock().unwrap().errors["star-racer-64"], NETWORK);
    }

    #[test]
    fn makes_a_key_and_reports_refusals() {
        let (mut w, calls, _) = worker(vec![Ok(Reply { status: 201, body: fixture("key-created.json"), ..Default::default() }), Ok(err_reply("vpn_refused"))], cfg(vec![], "", true));
        w.handle(Cmd::MakeKey);
        assert_eq!(w.shared.lock().unwrap().new_key.as_deref(), Some("pt_FAKEfakeFAKEfakeFAKEfakeFAKEfake"));
        assert_eq!(calls.lock().unwrap()[0].0, "POST");
        assert_eq!(calls.lock().unwrap()[0].1, "keys");
        w.handle(Cmd::MakeKey);
        assert!(matches!(&w.shared.lock().unwrap().key_make, KeyMake::Failed(m) if m.contains("VPN")));
        let (mut w, _, _) = worker(vec![Err(NETWORK.into())], cfg(vec![], "", true));
        w.handle(Cmd::MakeKey);
        assert_eq!(w.shared.lock().unwrap().key_make, KeyMake::Failed(NETWORK.into()));
    }

    #[test]
    fn searches_and_key_state() {
        let (mut w, calls, _) = worker(vec![ok(fixture("games-search.json")), ok(fixture("key-me.json"))], cfg(vec![], "pt_FAKE", true));
        w.handle(Cmd::Search("Star Racer".into()));
        w.handle(Cmd::Search("star racer".into()));
        assert_eq!(calls.lock().unwrap().len(), 1, "a search already answered is not asked again");
        assert_eq!(calls.lock().unwrap()[0].1, "games?q=star%20racer&limit=20");
        assert_eq!(w.shared.lock().unwrap().searches["star racer"].as_ref().unwrap().len(), 2);
        w.handle(Cmd::KeyInfo);
        assert_eq!(w.shared.lock().unwrap().key_info.clone().unwrap().unwrap().remaining, Some(37));
    }
}
