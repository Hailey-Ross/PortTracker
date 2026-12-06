use serde_json::Value;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const REPO: &str = "Hailey-Ross/PortTracker";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const COMMIT: &str = match option_env!("PT_COMMIT") {
    Some(c) => c,
    None => "",
};
pub const BUILD_CHANNEL: &str = match option_env!("PT_CHANNEL") {
    Some(c) => c,
    None => "local",
};

#[derive(Clone)]
pub struct Release {
    pub version: String,
    pub commit: String,
    pub title: String,
    pub notes: String,
    pub url: String,
}

#[derive(Clone, Default)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading(Release),
    Failed(String),
}

pub struct Updater {
    pub state: Arc<Mutex<UpdateState>>,
    channel: Arc<Mutex<String>>,
    check: Arc<AtomicBool>,
    install: Arc<AtomicBool>,
    pub dismissed: Option<String>,
}

fn semver(v: &str) -> (u64, u64, u64) {
    let core = v.trim_start_matches('v').split(['-', '+']).next().unwrap_or_default();
    let mut it = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

fn get_json(url: &str) -> Result<Value, String> {
    ureq::get(url)
        .set("User-Agent", "PortTracker")
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(30))
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => "no release yet".to_owned(),
            ureq::Error::Status(code, _) => format!("GitHub answered {code}"),
            other => format!("GitHub could not be reached ({other})"),
        })?
        .into_json::<Value>()
        .map_err(|e| e.to_string())
}

fn latest(channel: &str) -> Result<Release, String> {
    let url = if channel == "dev" {
        format!("https://api.github.com/repos/{REPO}/releases/tags/dev")
    } else {
        format!("https://api.github.com/repos/{REPO}/releases/latest")
    };
    let v = get_json(&url)?;
    let body = v.get("body").and_then(Value::as_str).unwrap_or_default().to_owned();
    let commit = body
        .lines()
        .find_map(|l| l.trim().strip_prefix("Commit: ").map(|c| c.trim().to_owned()))
        .unwrap_or_default();
    let version = body
        .lines()
        .find_map(|l| l.trim().strip_prefix("Version: ").map(|c| c.trim().to_owned()))
        .unwrap_or_else(|| v.get("tag_name").and_then(Value::as_str).unwrap_or_default().trim_start_matches('v').to_owned());
    let url = v
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().find(|x| x.get("name").and_then(Value::as_str) == Some("PortTracker.exe")))
        .and_then(|x| x.get("browser_download_url").and_then(Value::as_str))
        .ok_or("the release has no PortTracker.exe")?
        .to_owned();
    let notes = body.lines().filter(|l| !l.starts_with("Commit: ") && !l.starts_with("Version: ")).collect::<Vec<_>>().join("\n").trim().to_owned();
    let title = v.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    Ok(Release { version, commit, title, notes, url })
}

fn newer(r: &Release, channel: &str) -> bool {
    if r.commit.is_empty() || r.commit == COMMIT {
        return false;
    }
    if COMMIT.is_empty() {
        return semver(&r.version) > semver(VERSION);
    }
    if channel == "dev" {
        return true;
    }
    semver(&r.version) >= semver(VERSION)
}

impl Updater {
    pub fn start(channel: String) -> Updater {
        let state = Arc::new(Mutex::new(UpdateState::Idle));
        let channel = Arc::new(Mutex::new(channel));
        let check = Arc::new(AtomicBool::new(true));
        let install = Arc::new(AtomicBool::new(false));
        let (st, ch, ck, ins) = (state.clone(), channel.clone(), check.clone(), install.clone());
        thread::spawn(move || {
            let mut last = Instant::now();
            loop {
                if ins.swap(false, Ordering::SeqCst) {
                    let rel = match &*st.lock().unwrap() {
                        UpdateState::Available(r) => Some(r.clone()),
                        _ => None,
                    };
                    if let Some(r) = rel {
                        *st.lock().unwrap() = UpdateState::Downloading(r.clone());
                        if let Err(e) = install_release(&r) {
                            *st.lock().unwrap() = UpdateState::Failed(e);
                        }
                    }
                }
                if ck.swap(false, Ordering::SeqCst) || last.elapsed() >= Duration::from_secs(3600) {
                    last = Instant::now();
                    if matches!(&*st.lock().unwrap(), UpdateState::Downloading(_)) {
                        continue;
                    }
                    *st.lock().unwrap() = UpdateState::Checking;
                    let chan = ch.lock().unwrap().clone();
                    *st.lock().unwrap() = match latest(&chan) {
                        Ok(r) if newer(&r, &chan) => UpdateState::Available(r),
                        Ok(_) => UpdateState::UpToDate,
                        Err(e) => UpdateState::Failed(e),
                    };
                }
                thread::sleep(Duration::from_millis(500));
            }
        });
        Updater { state, channel, check, install, dismissed: None }
    }

    pub fn set_channel(&self, channel: &str) {
        *self.channel.lock().unwrap() = channel.to_owned();
        self.check_now();
    }

    pub fn check_now(&self) {
        self.check.store(true, Ordering::SeqCst);
    }

    pub fn install(&self) {
        self.install.store(true, Ordering::SeqCst);
    }
}

fn install_release(r: &Release) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = exe.with_extension("exe.new");
    let resp = ureq::get(&r.url)
        .set("User-Agent", "PortTracker")
        .timeout(Duration::from_secs(300))
        .call()
        .map_err(|e| format!("download failed ({e})"))?;
    let mut bytes = Vec::new();
    resp.into_reader().take(200 * 1024 * 1024).read_to_end(&mut bytes).map_err(|e| format!("download failed ({e})"))?;
    if bytes.len() < 1024 * 1024 || !bytes.starts_with(b"MZ") {
        return Err("the download is not a program".into());
    }
    std::fs::write(&new, &bytes).map_err(|e| e.to_string())?;
    swap_in(&exe, &new)?;
    relaunch(&exe)
}

pub fn swap_in(exe: &PathBuf, new: &PathBuf) -> Result<(), String> {
    let old = exe.with_extension("exe.old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| format!("could not replace the program ({e})"))?;
    if let Err(e) = std::fs::rename(new, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(format!("could not replace the program ({e})"));
    }
    Ok(())
}

pub fn relaunch(exe: &PathBuf) -> ! {
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--relaunch");
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--dir") {
        if let Some(d) = args.get(i + 1) {
            cmd.arg("--dir").arg(d);
        }
    }
    let _ = cmd.spawn();
    std::process::exit(0);
}

pub fn clean_old() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("exe.old"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(semver("v0.1.10") > semver("0.1.9"));
        assert_eq!(semver("0.2.0-dev.3"), (0, 2, 0));
    }
}
