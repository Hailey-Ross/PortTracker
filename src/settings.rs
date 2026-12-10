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
