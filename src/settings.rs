use crate::ports::{Game, DEFAULT_INTERVAL};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub clones_dir: Option<String>,
    pub channel: String,
    pub token: String,
    pub interval_min: u32,
    pub notify: bool,
    pub autostart: bool,
    pub close_action: String,
    pub games: Vec<Game>,
    pub site_key: String,
    pub ports_interval_min: u32,
    pub scheme: String,
    pub reduce_motion: bool,
    pub main_screen: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            clones_dir: None,
            channel: "stable".into(),
            token: String::new(),
            interval_min: 10,
            notify: false,
            autostart: false,
            close_action: "ask".into(),
            games: Vec::new(),
            site_key: String::new(),
            ports_interval_min: DEFAULT_INTERVAL,
            scheme: "NERV".into(),
            reduce_motion: false,
            main_screen: "radar".into(),
        }
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Settings {
        std::fs::read(dir.join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_str(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let tmp = dir.join("settings.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).unwrap_or_default())?;
        std::fs::rename(tmp, dir.join("settings.json"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_from_before_the_color_schemes_still_load() {
        let dir = std::env::temp_dir().join(format!("pt-settings-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), "\u{feff}{\"clones_dir\":\"C:\\\\copies\",\"channel\":\"dev\",\"close_action\":\"tray\",\"interval_min\":15}").unwrap();
        let s = Settings::load(&dir);
        assert_eq!(s.clones_dir.as_deref(), Some("C:\\copies"));
        assert_eq!(s.channel, "dev");
        assert_eq!(s.interval_min, 15);
        assert_eq!(s.scheme, "NERV");
        assert!(!s.reduce_motion);
        assert_eq!(s.main_screen, "radar");
        let mut s = s;
        s.main_screen = "feed".into();
        s.scheme = "GHOST".into();
        s.reduce_motion = true;
        s.save(&dir).unwrap();
        let back = Settings::load(&dir);
        assert_eq!(back.scheme, "GHOST");
        assert!(back.reduce_motion);
        assert_eq!(back.main_screen, "feed");
        let _ = std::fs::remove_dir_all(&dir);
    }
}