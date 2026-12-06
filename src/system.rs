use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

fn quiet(cmd: &mut Command) -> &mut Command {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW)
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("PortTracker")
}

pub fn start_menu_link() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs\Port Tracker.lnk"))
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

pub fn make_shortcut(link: &Path, target: &Path) -> Result<(), String> {
    let work = target.parent().unwrap_or(Path::new("."));
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut({});$s.TargetPath={};$s.WorkingDirectory={};$s.IconLocation={};$s.Description='Port Tracker';$s.Save()",
        ps_quote(&link.to_string_lossy()),
        ps_quote(&target.to_string_lossy()),
        ps_quote(&work.to_string_lossy()),
        ps_quote(&format!("{},0", target.to_string_lossy()))
    );
    let ok = quiet(Command::new("powershell.exe").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]))
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok && link.exists() {
        Ok(())
    } else {
        Err("the shortcut could not be made".into())
    }
}

pub fn set_autostart(on: bool) -> bool {
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(_) => return false,
    };
    let mut cmd = Command::new("reg.exe");
    if on {
        cmd.args(["add", RUN_KEY, "/v", "PortTracker", "/t", "REG_SZ", "/d", &format!("\"{}\"", exe.to_string_lossy()), "/f"]);
    } else {
        cmd.args(["delete", RUN_KEY, "/v", "PortTracker", "/f"]);
    }
    quiet(&mut cmd).status().map(|s| s.success()).unwrap_or(false) || !on
}

pub fn has_program(name: &str) -> bool {
    quiet(Command::new("where.exe").arg(name)).status().map(|s| s.success()).unwrap_or(false)
}

pub fn open_folder(path: &str) {
    let _ = Command::new("explorer.exe").arg(path).spawn();
}

pub fn open_file(path: &Path) {
    let _ = Command::new("notepad.exe").arg(path).spawn();
}
