#![windows_subsystem = "windows"]

mod app;
mod data;
mod hero;
mod install;
mod ports;
mod ports_ui;
mod radar;
mod settings;
mod supervisor;
mod system;
mod theme;
mod ui;
mod update;

use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use supervisor::wide;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowTextW, GetWindowThreadProcessId, IsWindow, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW};

fn take_mutex(name: &str, wait: Duration) -> bool {
    let until = Instant::now() + wait;
    loop {
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, wide(name).as_ptr());
            if !h.is_null() && GetLastError() != ERROR_ALREADY_EXISTS {
                return true;
            }
            if !h.is_null() {
                CloseHandle(h);
            }
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

pub const WINDOW_FILE: &str = "window.hwnd";

#[derive(Debug, PartialEq)]
enum Focus {
    Saved(isize),
    Search,
    Nothing,
}

fn focus_target(dir: &Path, alive: impl Fn(isize, u32) -> bool) -> Focus {
    let Ok(text) = std::fs::read_to_string(dir.join(WINDOW_FILE)) else { return Focus::Search };
    let mut parts = text.split_whitespace();
    match (parts.next().and_then(|h| h.parse::<isize>().ok()), parts.next().and_then(|p| p.parse::<u32>().ok())) {
        (Some(h), Some(pid)) if h != 0 && alive(h, pid) => Focus::Saved(h),
        _ => Focus::Nothing,
    }
}

fn is_tracker_window(h: isize, pid: u32) -> bool {
    unsafe {
        let hwnd = h as _;
        if IsWindow(hwnd) == 0 {
            return false;
        }
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, &mut owner);
        let mut buf = [0u16; 64];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        owner == pid && String::from_utf16_lossy(&buf[..n]) == "Port Tracker"
    }
}

fn focus_running(dir: &Path) {
    unsafe {
        let hwnd = match focus_target(dir, is_tracker_window) {
            Focus::Saved(h) => h as _,
            Focus::Search => FindWindowW(std::ptr::null(), wide("Port Tracker").as_ptr()),
            Focus::Nothing => return,
        };
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_SHOW);
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let dir_arg = args.iter().position(|a| a == "--dir").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let relaunch = args.iter().any(|a| a == "--relaunch");
    let dir = dir_arg.clone().unwrap_or_else(system::data_dir);
    let app_mutex = format!("Local\\PortTracker-App-{}", supervisor::dir_tag(&dir));

    if dir_arg.is_none() && !relaunch && !install::is_installed_copy() && !args.iter().any(|a| a == "--no-install") {
        return install::run(supervisor::mutex_exists(&app_mutex));
    }
    update::clean_old();
    if !take_mutex(&app_mutex, if relaunch { Duration::from_secs(20) } else { Duration::ZERO }) {
        focus_running(&dir);
        return Ok(());
    }
    let _ = std::fs::create_dir_all(&dir);
    app::watch_relaunch(&dir);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Port Tracker")
            .with_inner_size([456.0, 740.0])
            .with_min_inner_size([380.0, 460.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_icon(Arc::new(ui::icon(64))),
        dithering: false,
        ..Default::default()
    };
    eframe::run_native("Port Tracker", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, dir)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_start_focuses_only_the_window_of_its_own_folder() {
        let dir = std::env::temp_dir().join(format!("pt-focus-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let _ = std::fs::remove_file(dir.join(WINDOW_FILE));
        assert_eq!(focus_target(&dir, |_, _| true), Focus::Search, "no file: an older copy, search by title");
        std::fs::write(dir.join(WINDOW_FILE), "4242 77").unwrap();
        assert_eq!(focus_target(&dir, |h, pid| h == 4242 && pid == 77), Focus::Saved(4242));
        assert_eq!(focus_target(&dir, |_, _| false), Focus::Nothing, "a stale window is never swapped for another one");
        std::fs::write(dir.join(WINDOW_FILE), "garbage").unwrap();
        assert_eq!(focus_target(&dir, |_, _| true), Focus::Nothing);
        assert!(!is_tracker_window(0, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
