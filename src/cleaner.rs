use std::path::PathBuf;
use std::process::Command;
use walkdir::WalkDir;

pub struct ScanResult {
    pub paths: Vec<PathBuf>,
    pub size_bytes: u64,
    pub file_count: u64,
}

pub fn scan_dirs(dirs: &[PathBuf]) -> ScanResult {
    let mut size_bytes = 0u64;
    let mut file_count = 0u64;
    let mut paths = Vec::new();
    for dir in dirs {
        if !dir.exists() {
            continue;
        }
        paths.push(dir.clone());
        for entry in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
            if entry.file_type().is_file() {
                if let Ok(meta) = entry.metadata() {
                    size_bytes += meta.len();
                    file_count += 1;
                }
            }
        }
    }
    ScanResult {
        paths,
        size_bytes,
        file_count,
    }
}

pub fn human_size(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit_idx = 0;
    while size >= 1024.0 && unit_idx < units.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }
    format!("{:.2} {}", size, units[unit_idx])
}

pub fn tool_installed(cmd: &str) -> bool {
    Command::new(cmd)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Delete all contents of a directory, skipping files that are in use.
/// Returns (bytes_removed, files_removed, files_skipped).
pub fn clean_dir(dir: &PathBuf) -> (u64, u64, u64) {
    let mut bytes_removed = 0u64;
    let mut files_removed = 0u64;
    let mut files_skipped = 0u64;

    if !dir.exists() {
        return (0, 0, 0);
    }

    // Walk deepest-first so directories empty out before we try removing them.
    let entries: Vec<_> = WalkDir::new(dir)
        .contents_first(true)
        .into_iter()
        .filter_map(|e| e.ok())
        .collect();

    for entry in entries {
        let path = entry.path();
        if path == dir {
            continue;
        }
        if entry.file_type().is_dir() {
            if std::fs::remove_dir(path).is_err() {
                // Non-empty (had skipped files) or in use — leave it.
            }
        } else {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            match std::fs::remove_file(path) {
                Ok(_) => {
                    bytes_removed += size;
                    files_removed += 1;
                }
                Err(_) => {
                    files_skipped += 1;
                }
            }
        }
    }

    (bytes_removed, files_removed, files_skipped)
}

pub struct Target {
    pub name: &'static str,
    pub in_all: bool,
    pub dirs: fn() -> Vec<PathBuf>,
    /// Optional native "clean" command to prefer over raw deletion, e.g. ["npm", "cache", "clean", "--force"].
    pub native_clean: Option<(&'static str, &'static [&'static str])>,
}

impl Target {
    pub fn detected(&self) -> bool {
        let dirs = (self.dirs)();
        if dirs.iter().any(|d| d.exists()) {
            return true;
        }
        // No fixed cache dir (e.g. docker) — fall back to checking the tool itself.
        dirs.is_empty()
            && self
                .native_clean
                .map(|(cmd, _)| tool_installed(cmd))
                .unwrap_or(false)
    }

    pub fn run_native_clean(&self) -> bool {
        if let Some((cmd, args)) = self.native_clean {
            if tool_installed(cmd) {
                return Command::new(cmd)
                    .args(args)
                    .output()
                    .map(|o| o.status.success())
                    .unwrap_or(false);
            }
        }
        false
    }
}
