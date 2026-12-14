#![cfg_attr(not(feature = "gui"), allow(dead_code))]

use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct Settings {
    pub dark_mode: Option<bool>,
    pub use_recycle_bin: bool,
    pub packages_root: Option<String>,
    pub git_root: Option<String>,
    pub projects_root: Option<String>,
    pub large_root: Option<String>,
    pub duplicates_root: Option<String>,
    pub explorer_root: Option<String>,
    pub ntfs_path: Option<String>,
}

fn settings_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_default()
        .join("cleanr")
        .join("settings.json")
}

pub fn load() -> Settings {
    let mut s = Settings {
        use_recycle_bin: true,
        ..Default::default()
    };
    let Ok(text) = std::fs::read_to_string(settings_path()) else {
        return s;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return s;
    };
    s.dark_mode = v.get("dark_mode").and_then(Value::as_bool);
    if let Some(b) = v.get("use_recycle_bin").and_then(Value::as_bool) {
        s.use_recycle_bin = b;
    }
    let str_field = |k: &str| v.get(k).and_then(Value::as_str).map(String::from);
    s.packages_root = str_field("packages_root");
    s.git_root = str_field("git_root");
    s.projects_root = str_field("projects_root");
    s.large_root = str_field("large_root");
    s.duplicates_root = str_field("duplicates_root");
    s.explorer_root = str_field("explorer_root");
    s.ntfs_path = str_field("ntfs_path");
    s
}

pub fn save(s: &Settings) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let payload = json!({
        "dark_mode": s.dark_mode,
        "use_recycle_bin": s.use_recycle_bin,
        "packages_root": s.packages_root,
        "git_root": s.git_root,
        "projects_root": s.projects_root,
        "large_root": s.large_root,
        "duplicates_root": s.duplicates_root,
        "explorer_root": s.explorer_root,
        "ntfs_path": s.ntfs_path,
    });
    if let Ok(text) = serde_json::to_string_pretty(&payload) {
        let _ = std::fs::write(path, text);
    }
}
