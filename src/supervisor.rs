use std::fs::File;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::Threading::{OpenMutexW, CREATE_NO_WINDOW, IDLE_PRIORITY_CLASS};

const SYNCHRONIZE: u32 = 0x0010_0000;
pub const SCRIPT: &str = include_str!("../watcher/watcher.ps1");

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn dir_tag(dir: &Path) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in dir.to_string_lossy().to_lowercase().bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

#[derive(Clone, Default)]
pub struct SupState {
    pub pid: Option<u32>,
    pub adopted: bool,
    pub restart_at: Option<Instant>,
    pub last_exit: Option<String>,
}

pub struct Supervisor {
    pub state: Arc<Mutex<SupState>>,
    restart: Arc<AtomicBool>,
}

struct Job(HANDLE);
unsafe impl Send for Job {}

fn make_job() -> Job {
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        Job(job)
    }
}

pub fn mutex_exists(name: &str) -> bool {
    unsafe {
        let h = OpenMutexW(SYNCHRONIZE, 0, wide(name).as_ptr());
        if h.is_null() {
            false
        } else {
            CloseHandle(h);
            true
        }
    }
}

pub fn install_script(dir: &Path) -> std::io::Result<PathBuf> {
    let path = dir.join("watcher.ps1");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(SCRIPT.as_bytes());
    if std::fs::read(&path).ok().as_deref() != Some(&bytes[..]) {
        std::fs::write(&path, &bytes)?;
    }
    Ok(path)
}

fn spawn(dir: &Path, script: &Path, mutex: &str) -> std::io::Result<Child> {
    let out = File::create(dir.join("watcher-console.log"))?;
    let err = File::create(dir.join("watcher-console.err.log"))?;
    Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script)
        .arg("-DataDir")
        .arg(dir)
        .arg("-MutexName")
        .arg(mutex)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .creation_flags(CREATE_NO_WINDOW | IDLE_PRIORITY_CLASS)
        .spawn()
}

impl Supervisor {
    pub fn start(dir: PathBuf) -> Supervisor {
        let state = Arc::new(Mutex::new(SupState::default()));
        let restart = Arc::new(AtomicBool::new(false));
        let (st, rs) = (state.clone(), restart.clone());
        thread::spawn(move || run(dir, st, rs));
        Supervisor { state, restart }
    }

    pub fn restart(&self) {
        self.restart.store(true, Ordering::SeqCst);
    }
}

fn run(dir: PathBuf, state: Arc<Mutex<SupState>>, restart: Arc<AtomicBool>) {
    let job = make_job();
    let mutex = format!("Local\\PortTracker-Watcher-{}", dir_tag(&dir));
    let mut fast_fails = 0u32;
    loop {
        if mutex_exists(&mutex) {
            state.lock().unwrap().adopted = true;
            thread::sleep(Duration::from_secs(3));
            continue;
        }
        let started = Instant::now();
        let child = install_script(&dir).and_then(|script| spawn(&dir, &script, &mutex));
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                let mut s = state.lock().unwrap();
                s.last_exit = Some(format!("could not start the watcher: {e}"));
                s.restart_at = Some(Instant::now() + Duration::from_secs(30));
                drop(s);
                thread::sleep(Duration::from_secs(30));
                continue;
            }
        };
        unsafe {
            AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE);
        }
        {
            let mut s = state.lock().unwrap();
            s.pid = Some(child.id());
            s.adopted = false;
            s.restart_at = None;
        }
        let mut asked = false;
        let code = loop {
            if restart.swap(false, Ordering::SeqCst) {
                unsafe {
                    TerminateJobObject(job.0, 1);
                }
                asked = true;
            }
            match child.try_wait() {
                Ok(Some(st)) => break st.code().unwrap_or(-1),
                Ok(None) => thread::sleep(Duration::from_millis(300)),
                Err(_) => break -1,
            }
        };
        let mins = started.elapsed().as_secs_f64() / 60.0;
        let wait = if asked {
            0
        } else if mins < 2.0 {
            fast_fails += 1;
            (30 * fast_fails).min(600)
        } else {
            fast_fails = 0;
            30
        };
        {
            let mut s = state.lock().unwrap();
            s.pid = None;
            s.last_exit = Some(if asked {
                "restarted".to_owned()
            } else {
                format!("the watcher stopped (exit code {code}) after {mins:.0} min; starting it again in {wait} s")
            });
            s.restart_at = Some(Instant::now() + Duration::from_secs(wait as u64));
        }
        let until = Instant::now() + Duration::from_secs(wait as u64);
        while Instant::now() < until {
            if restart.swap(false, Ordering::SeqCst) {
                break;
            }
            thread::sleep(Duration::from_millis(250));
        }
    }
}
