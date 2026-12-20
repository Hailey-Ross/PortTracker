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
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use supervisor::wide;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW};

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

fn focus_running() {
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), wide("Port Tracker").as_ptr());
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
        focus_running();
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
