use chrono::{DateTime, FixedOffset, Local, NaiveDateTime, TimeZone};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const LOG_TAIL_BYTES: u64 = 512 * 1024;

fn read_text(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_owned())
}

fn parse_time(s: &str) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(s).ok()
}

fn str_of(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn time_of(v: &Value, k: &str) -> Option<DateTime<FixedOffset>> {
    v.get(k).and_then(Value::as_str).and_then(parse_time)
}

fn strings_of(v: &Value, k: &str) -> Vec<String> {
    match v.get(k) {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => Vec::new(),
    }
}

#[derive(Clone, Default)]
pub struct Status {
    pub phase: String,
    pub detail: String,
    pub done: u32,
    pub total: u32,
    pub next_pass: Option<DateTime<FixedOffset>>,
    pub updated: Option<DateTime<FixedOffset>>,
    pub auth: String,
}

pub fn read_status(dir: &Path) -> Option<Status> {
    let v: Value = serde_json::from_str(&read_text(&dir.join("status.json"))?).ok()?;
    Some(Status {
        phase: str_of(&v, "phase"),
        detail: str_of(&v, "detail"),
        done: v.get("done").and_then(Value::as_u64).unwrap_or(0) as u32,
        total: v.get("total").and_then(Value::as_u64).unwrap_or(0) as u32,
        next_pass: time_of(&v, "next_pass"),
        updated: time_of(&v, "updated"),
        auth: str_of(&v, "auth"),
    })
}

fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Array(a) => a.into_iter().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
        Value::String(s) => vec![s],
        _ => Vec::new(),
    })
}

#[derive(Clone, Deserialize)]
pub struct Repo {
    pub key: String,
    pub url: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub clone: String,
    #[serde(default, deserialize_with = "one_or_many")]
    pub paths: Vec<String>,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub gone: Option<String>,
    #[serde(default)]
    pub dmca: Option<String>,
    #[serde(default)]
    pub renamed_from: Vec<Renamed>,
    #[serde(default)]
    pub mirror: Option<String>,
}

#[derive(Clone, Deserialize)]
pub struct Renamed {
    pub name: String,
    #[serde(default)]
    pub until: String,
}

impl Repo {
    pub fn id(&self) -> String {
        self.key.to_lowercase()
    }

    pub fn host(&self) -> String {
        host_of(&self.url)
    }

    pub fn links(&self) -> Vec<(String, String)> {
        let host = self.host();
        let main = if host.is_empty() || host == "github.com" { "Open on GitHub".to_owned() } else { format!("Open on {host}") };
        let mut out = vec![(main, self.url.clone())];
        if let Some(m) = self.mirror.as_deref().filter(|m| !m.is_empty() && *m != self.url) {
            out.push(("Open the GitHub mirror".to_owned(), m.to_owned()));
        }
        out
    }

    pub fn can_find_host(&self) -> bool {
        self.host() == "github.com" && self.mirror.as_deref().unwrap_or_default().is_empty()
    }

    pub fn hover(&self) -> String {
        match self.mirror.as_deref().filter(|m| !m.is_empty()) {
            Some(m) => format!("{}\nGitHub mirror: {m}\nbranch {}\n{}", self.url, self.branch, self.clone),
            None => format!("{}\nbranch {}\n{}", self.url, self.branch, self.clone),
        }
    }
}

pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let host = rest.split('/').next().unwrap_or_default().to_lowercase();
    host.strip_prefix("www.").map(str::to_owned).unwrap_or(host)
}

fn place_of(r: &str) -> String {
    let url = r.split_once(" (").and_then(|(_, b)| b.split_once(')')).map(|(u, _)| u).unwrap_or_default();
    match host_of(url).as_str() {
        "" | "github.com" => "GitHub".to_owned(),
        h => h.to_owned(),
    }
}

pub fn read_repos(dir: &Path) -> Option<Vec<Repo>> {
    let t = read_text(&dir.join("repos.json"))?;
    match serde_json::from_str::<Value>(&t).ok()? {
        Value::Array(a) => Some(a.into_iter().filter_map(|x| serde_json::from_value(x).ok()).collect()),
        o @ Value::Object(_) => Some(serde_json::from_value(o).ok().into_iter().collect()),
        _ => None,
    }
}

pub fn read_heads(dir: &Path) -> HashMap<String, String> {
    read_text(&dir.join("state.json")).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

#[derive(Clone)]
pub struct RequestResult {
    pub ok: bool,
    pub text: String,
}

pub fn read_results(dir: &Path) -> HashMap<String, RequestResult> {
    let Some(v) = read_text(&dir.join("results.json")).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
        return HashMap::new();
    };
    v.as_object()
        .map(|o| {
            o.iter()
                .map(|(k, x)| (k.clone(), RequestResult { ok: x.get("ok").and_then(Value::as_bool).unwrap_or(false), text: str_of(x, "text") }))
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Clone)]
pub struct Pass {
    pub started: Option<DateTime<FixedOffset>>,
    pub ended: DateTime<FixedOffset>,
    pub checked: u32,
    pub news: Vec<String>,
    pub why: String,
}

impl Pass {
    pub fn seconds(&self) -> i64 {
        self.started.map(|s| (self.ended - s).num_seconds()).unwrap_or(0)
    }

    pub fn found(&self) -> String {
        if self.news.is_empty() {
            "nothing new".to_owned()
        } else {
            self.news.iter().map(|n| pretty_news(n)).collect::<Vec<_>>().join(", ")
        }
    }
}

pub fn pretty_news(n: &str) -> String {
    let marked = n.ends_with("(watched paths)");
    let base = n.split_once(" (watched paths)").map(|(a, _)| a).unwrap_or(n);
    match base.rsplit_once(' ') {
        Some((name, k)) if k.parse::<u32>().is_ok() => format!("{name} +{k}{}", if marked { " (watched paths)" } else { "" }),
        _ => n.to_owned(),
    }
}

pub fn read_passes(dir: &Path) -> Option<Vec<Pass>> {
    let v: Value = serde_json::from_str(&read_text(&dir.join("passes.json"))?).ok()?;
    let items = match v {
        Value::Array(a) => a,
        o @ Value::Object(_) => vec![o],
        _ => return None,
    };
    Some(
        items
            .iter()
            .filter_map(|p| {
                Some(Pass {
                    started: time_of(p, "started"),
                    ended: time_of(p, "ended")?,
                    checked: p.get("checked").and_then(Value::as_u64).unwrap_or(0) as u32,
                    news: strings_of(p, "news"),
                    why: str_of(p, "why"),
                })
            })
            .collect(),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pass,
    Commits,
    Clone,
    Added,
    Change,
    Gone,
    Dmca,
    Back,
    Renamed,
    Error,
}

#[derive(Clone)]
pub struct Event {
    pub at: DateTime<Local>,
    pub kind: Kind,
    pub repo: String,
    pub title: String,
    pub detail: String,
    pub commits: u32,
    pub marked: Option<u32>,
    pub lines: Vec<String>,
}

pub fn read_events(dir: &Path, max: usize) -> Vec<Event> {
    let Ok(mut f) = fs::File::open(dir.join("watch.log")) else { return Vec::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(LOG_TAIL_BYTES);
    let mut buf = Vec::new();
    if f.seek(SeekFrom::Start(start)).is_err() || f.read_to_end(&mut buf).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&buf);
    let mut lines = text.lines();
    if start > 0 {
        lines.next();
    }
    let mut out: Vec<Event> = Vec::new();
    for line in lines {
        let line = line.trim_start_matches('\u{feff}');
        if line.len() < 21 || !line.is_char_boundary(19) {
            continue;
        }
        let (stamp, rest) = line.split_at(19);
        let Ok(naive) = NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d %H:%M:%S") else { continue };
        let Some(at) = Local.from_local_datetime(&naive).earliest() else { continue };
        let msg = rest.trim_start_matches(' ');
        if rest.starts_with("      ") {
            if let Some(last) = out.last_mut() {
                let m = msg.trim();
                if last.kind == Kind::Commits {
                    if let Some((_, r)) = m.split_once(" copy: ") {
                        last.detail = r.to_owned();
                    } else if last.lines.len() < 40 {
                        last.lines.push(m.to_owned());
                    }
                }
            }
            continue;
        }
        if let Some(e) = parse_event(at, msg) {
            out.push(e);
        }
    }
    out.reverse();
    out.truncate(max);
    out
}

fn ev(at: DateTime<Local>, kind: Kind, repo: &str, title: String) -> Event {
    Event { at, kind, repo: repo.to_owned(), title, detail: String::new(), commits: 0, marked: None, lines: Vec::new() }
}

fn first_word(s: &str) -> &str {
    s.split(' ').next().unwrap_or_default()
}

pub fn parse_event(at: DateTime<Local>, msg: &str) -> Option<Event> {
    if let Some(body) = msg.strip_prefix("=== ").and_then(|m| m.strip_suffix(" ===")) {
        if let Some(r) = body.strip_prefix("NEW CLONE: ") {
            let name = first_word(r);
            let mut e = ev(at, Kind::Clone, name, format!("Copied {name}"));
            e.detail = r.split_once(" into ").map(|(_, b)| format!("into {b}")).unwrap_or_default();
            return Some(e);
        }
        if let Some(r) = body.strip_prefix("GONE: ") {
            let name = first_word(r);
            return Some(ev(at, Kind::Gone, name, format!("{name} is gone from {}", place_of(r))));
        }
        if let Some(r) = body.strip_prefix("TAKEN DOWN (DMCA): ") {
            let name = first_word(r);
            return Some(ev(at, Kind::Dmca, name, format!("{name} was taken down (DMCA)")));
        }
        if let Some(r) = body.strip_prefix("RENAMED: ") {
            let (old, rest) = r.split_once(" -> ")?;
            let new = first_word(rest);
            let mut e = ev(at, Kind::Renamed, new, format!("{old} is now {new}"));
            e.detail = "renamed on GitHub".to_owned();
            return Some(e);
        }
        if let Some(r) = body.strip_prefix("BACK: ") {
            let name = first_word(r);
            return Some(ev(at, Kind::Back, name, format!("{name} is back on {}", place_of(r))));
        }
        if let Some(r) = body.strip_prefix("REAL HOST: ") {
            let (name, rest) = r.split_once(" -> ")?;
            let url = first_word(rest);
            let mut e = ev(at, Kind::Renamed, name, format!("{name} now follows {}", host_of(url)));
            e.detail = format!("its GitHub repository was a mirror of {url}");
            return Some(e);
        }
        if let Some(r) = body.strip_prefix("FELL BACK: ") {
            let (name, rest) = r.split_once(" -> ")?;
            let gone = rest.split_once("the real host ").map(|(_, b)| first_word(b)).unwrap_or_default();
            let mut e = ev(at, Kind::Renamed, name, format!("{name} follows its GitHub mirror again"));
            e.detail = format!("{} is gone", host_of(gone));
            return Some(e);
        }
        if let Some((name, rest)) = body.split_once(": ") {
            if rest.contains(" -> ") && rest.contains("new commit") {
                let num = |s: &str| s.trim().split(' ').next().and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
                let parts: Vec<&str> = rest.split(", ").collect();
                let mut e = ev(at, Kind::Commits, name, name.to_owned());
                e.commits = parts.get(1).map(|s| num(s)).unwrap_or(0);
                e.marked = parts.get(2).map(|s| num(s));
                e.detail = parts.first().map(|s| s.to_string()).unwrap_or_default();
                return Some(e);
            }
        }
        return None;
    }
    if let Some(r) = msg.strip_prefix("ERROR ") {
        let repo = r.split(':').next().unwrap_or_default();
        let repo = if repo.contains(' ') { "" } else { repo };
        return Some(ev(at, Kind::Error, repo, r.to_owned()));
    }
    if let Some(r) = msg.strip_prefix("added by hand: ") {
        return Some(ev(at, Kind::Added, r.trim(), format!("Added {}", r.trim())));
    }
    for (prefix, verb) in [("removed: ", "Stopped following"), ("paused: ", "Paused"), ("resumed: ", "Resumed")] {
        if let Some(r) = msg.strip_prefix(prefix) {
            let name = first_word(r);
            let mut e = ev(at, Kind::Change, name, format!("{verb} {name}"));
            e.detail = r.split_once(" (").map(|(_, b)| b.trim_end_matches(')').to_owned()).unwrap_or_default();
            return Some(e);
        }
    }
    if let Some(r) = msg.strip_prefix("branch: ") {
        let name = first_word(r);
        return Some(ev(at, Kind::Change, name, format!("{name}: {}", r.trim_start_matches(name).trim())));
    }
    None
}

pub fn apply_renames(events: &mut [Event], repos: &[Repo]) {
    let mut moves: Vec<(DateTime<Local>, String, String)> = Vec::new();
    for r in repos {
        for x in &r.renamed_from {
            let at = parse_time(&x.until).map(|t| t.with_timezone(&Local)).unwrap_or_else(Local::now);
            moves.push((at, x.name.to_lowercase(), r.key.clone()));
        }
    }
    if moves.is_empty() {
        return;
    }
    moves.sort_by_key(|m| m.0);
    for e in events.iter_mut() {
        if e.repo.is_empty() || e.kind == Kind::Renamed {
            continue;
        }
        let mut name = e.repo.clone();
        for (at, old, new) in &moves {
            if e.at <= *at && name.to_lowercase() == *old {
                name = new.clone();
            }
        }
        if name != e.repo {
            e.title = e.title.replace(&e.repo, &name);
            e.repo = name;
        }
    }
}

pub fn normalize_repo(input: &str) -> Result<String, &'static str> {
    let mut s = input.trim().trim_end_matches('/').to_owned();
    for p in ["https://", "http://", "www."] {
        if let Some(r) = s.strip_prefix(p) {
            s = r.to_owned();
        }
    }
    if let Some(r) = s.strip_prefix("github.com/") {
        s = r.to_owned();
    }
    let parts: Vec<&str> = s.split('/').collect();
    if parts.len() < 2 || parts[0].is_empty() || parts[1].is_empty() {
        return Err("type it as owner/repo");
    }
    let name = parts[1].trim_end_matches(".git");
    let ok = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !ok(parts[0]) || !ok(name) {
        return Err("only letters, digits, - _ and . in owner/repo");
    }
    Ok(format!("{}/{}", parts[0], name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_what_people_paste() {
        assert_eq!(normalize_repo("someone/some-port").unwrap(), "someone/some-port");
        assert_eq!(normalize_repo(" https://github.com/someone/some-port.git/ ").unwrap(), "someone/some-port");
        assert_eq!(normalize_repo("github.com/a/b/tree/main").unwrap(), "a/b");
        assert!(normalize_repo("justone").is_err());
        assert!(normalize_repo("a b/c").is_err());
    }

    #[test]
    fn reads_log_events() {
        let at = Local::now();
        let e = parse_event(at, "=== someone/port: ab2b8f9 -> e59395b, 34 new commit(s), 31 touch the watched paths ===").unwrap();
        assert!(e.kind == Kind::Commits && e.commits == 34 && e.marked == Some(31) && e.repo == "someone/port");
        let p = parse_event(at, "=== someone/port: ab2b8f9 -> e59395b, 2 new commit(s) ===").unwrap();
        assert!(p.commits == 2 && p.marked.is_none());
        let c = parse_event(at, "=== NEW CLONE: someone/port (added) into C:\\x\\port, branch main ===").unwrap();
        assert!(c.kind == Kind::Clone && c.repo == "someone/port");
        let r = parse_event(at, "removed: someone/port (no longer followed; the copy was kept)").unwrap();
        assert!(r.kind == Kind::Change && r.detail.starts_with("no longer"));
    }

    #[test]
    fn renames_move_older_events_to_the_new_name() {
        let t = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Local);
        let r = parse_event(t("2026-12-06T19:10:00-07:00"), "=== RENAMED: old-owner/port -> new-owner/port on GitHub; the copy at C:\\x\\port stays where it is ===").unwrap();
        assert!(r.kind == Kind::Renamed && r.repo == "new-owner/port" && r.title == "old-owner/port is now new-owner/port");
        let mut events = vec![
            parse_event(t("2026-12-05T10:00:00-07:00"), "=== old-owner/port: ab2b8f9 -> e59395b, 3 new commit(s) ===").unwrap(),
            parse_event(t("2026-12-04T10:00:00-07:00"), "=== NEW CLONE: old-owner/port (added) into C:\\x\\port, branch main ===").unwrap(),
            parse_event(t("2026-12-07T10:00:00-07:00"), "=== old-owner/port: e59395b -> 1111111, 1 new commit(s) ===").unwrap(),
            parse_event(t("2026-12-05T11:00:00-07:00"), "=== other/port: ab2b8f9 -> e59395b, 2 new commit(s) ===").unwrap(),
            r,
        ];
        let repos: Vec<Repo> = serde_json::from_str(
            r#"[{"key":"new-owner/port","url":"https://github.com/new-owner/port","renamed_from":[{"name":"Old-Owner/port","until":"2026-12-06T19:10:00-07:00"}]},
                {"key":"other/port","url":"https://github.com/other/port"}]"#,
        )
        .unwrap();
        apply_renames(&mut events, &repos);
        assert_eq!(events[0].repo, "new-owner/port");
        assert_eq!(events[0].title, "new-owner/port");
        assert_eq!(events[1].title, "Copied new-owner/port");
        assert_eq!(events[2].repo, "old-owner/port");
        assert_eq!(events[3].repo, "other/port");
        assert_eq!(events[4].title, "old-owner/port is now new-owner/port");
        apply_renames(&mut events, &repos);
        assert_eq!(events[0].repo, "new-owner/port");
    }

    #[test]
    fn real_host_events_and_places() {
        let at = Local::now();
        let e = parse_event(at, "=== REAL HOST: someone/port -> https://git.example.org/someone/port (forks of it on GitHub name it); GitHub https://github.com/someone/port was a mirror; the copy at C:\\x\\port now fetches from remote 'git.example.org' ===").unwrap();
        assert!(e.kind == Kind::Renamed && e.repo == "someone/port");
        assert_eq!(e.title, "someone/port now follows git.example.org");
        assert_eq!(e.detail, "its GitHub repository was a mirror of https://git.example.org/someone/port");
        let g = parse_event(at, "=== GONE: someone/port (https://github.com/someone/port) is no longer on GitHub (deleted or private); the copy at C:\\x is kept; checked again once an hour ===").unwrap();
        assert_eq!(g.title, "someone/port is gone from GitHub");
        let g = parse_event(at, "=== GONE: someone/port (https://git.example.org/someone/port) is no longer on git.example.org (deleted or private); the copy at C:\\x is kept; checked again once an hour ===").unwrap();
        assert_eq!(g.title, "someone/port is gone from git.example.org");
        let b = parse_event(at, "=== BACK: someone/port (https://git.example.org/someone/port) is on git.example.org again; followed every pass again ===").unwrap();
        assert_eq!(b.title, "someone/port is back on git.example.org");
        let b = parse_event(at, "=== BACK: someone/port (https://github.com/someone/port) is on GitHub again; followed every pass again ===").unwrap();
        assert_eq!(b.title, "someone/port is back on GitHub");
        let f = parse_event(at, "=== FELL BACK: someone/port -> https://github.com/someone/port; the real host https://git.example.org/someone/port is gone, so its GitHub mirror is followed again; the copy at C:\\x fetches from remote 'origin' ===").unwrap();
        assert!(f.kind == Kind::Renamed && f.repo == "someone/port");
        assert_eq!(f.title, "someone/port follows its GitHub mirror again");
        assert_eq!(f.detail, "git.example.org is gone");
    }

    #[test]
    fn mirrors_keep_both_links() {
        let repos: Vec<Repo> = serde_json::from_str(
            r#"[{"key":"someone/port","url":"https://git.example.org/someone/port","mirror":"https://github.com/someone/port","branch":"main","clone":"C:\\x"},
                {"key":"other/port","url":"https://github.com/other/port"}]"#,
        )
        .unwrap();
        let l = repos[0].links();
        assert_eq!(l[0], ("Open on git.example.org".to_owned(), "https://git.example.org/someone/port".to_owned()));
        assert_eq!(l[1], ("Open the GitHub mirror".to_owned(), "https://github.com/someone/port".to_owned()));
        assert!(repos[0].hover().contains("GitHub mirror: https://github.com/someone/port"));
        assert_eq!(repos[1].links(), vec![("Open on GitHub".to_owned(), "https://github.com/other/port".to_owned())]);
        assert_eq!(host_of("https://www.github.com/a/b"), "github.com");
    }

    #[test]
    fn news_reads_as_new_commits() {
        assert_eq!(pretty_news("someone/port 13 (watched paths)"), "someone/port +13 (watched paths)");
        assert_eq!(pretty_news("cloned someone/port"), "cloned someone/port");
    }
}
