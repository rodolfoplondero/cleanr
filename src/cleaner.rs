use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};
use walkdir::WalkDir;

pub struct ScanResult {
    pub size_bytes: u64,
    pub file_count: u64,
}

pub fn scan_dirs(dirs: &[PathBuf]) -> ScanResult {
    let mut size_bytes = 0u64;
    let mut file_count = 0u64;
    let mut stack: Vec<PathBuf> = Vec::new();
    for dir in dirs {
        match std::fs::symlink_metadata(dir) {
            Ok(m) if m.is_dir() => stack.push(dir.clone()),
            Ok(m) if m.is_file() => {
                size_bytes += m.len();
                file_count += 1;
            }
            _ => {}
        }
    }
    // std's read_dir returns each entry's size with the listing on Windows, so this avoids
    // the extra per-file metadata call a walkdir pass makes.
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.filter_map(|e| e.ok()) {
            let Ok(file_type) = entry.file_type() else { continue };
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file() {
                if let Ok(meta) = entry.metadata() {
                    size_bytes += meta.len();
                    file_count += 1;
                }
            }
        }
    }
    ScanResult {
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

/// Lowercase image names (e.g. "ms-teams.exe") of every running process.
pub fn running_processes() -> HashSet<String> {
    let Ok(out) = Command::new("tasklist").args(["/FO", "CSV", "/NH"]).output() else {
        return HashSet::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split(',').next())
        .map(|name| name.trim_matches('"').to_lowercase())
        .filter(|name| !name.is_empty())
        .collect()
}

/// Close each app, then wait up to `wait` for them to exit. Returns the ones still running.
/// Without `force` this is like clicking X, so the app can save work — but chat apps that
/// minimise to the tray stay running; `force` ends them outright.
pub fn close_apps(images: &[&str], force: bool, wait: Duration) -> Vec<String> {
    for image in images {
        let mut cmd = Command::new("taskkill");
        if force {
            cmd.arg("/F");
        }
        let _ = cmd.args(["/IM", image]).output();
    }
    let deadline = Instant::now() + wait;
    loop {
        let running = running_processes();
        let left: Vec<String> = images
            .iter()
            .filter(|i| running.contains(&i.to_lowercase()))
            .map(|i| i.to_string())
            .collect();
        if left.is_empty() || Instant::now() >= deadline {
            return left;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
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

pub enum CleanOutcome {
    NotDetected,
    DryRun { bytes: u64, files: u64 },
    Native { bytes: u64 },
    Removed { bytes: u64, skipped: u64 },
    /// Measured but never deleted; `hint` says how to reclaim it by hand.
    ReportOnly { bytes: u64, hint: &'static str },
    /// Left alone because an app that uses these files is still open.
    AppRunning { apps: String },
}

impl CleanOutcome {
    /// Bytes reclaimed (or that would be, for a dry-run). Report-only targets reclaim nothing.
    pub fn bytes(&self) -> u64 {
        match self {
            CleanOutcome::NotDetected
            | CleanOutcome::ReportOnly { .. }
            | CleanOutcome::AppRunning { .. } => 0,
            CleanOutcome::DryRun { bytes, .. }
            | CleanOutcome::Native { bytes }
            | CleanOutcome::Removed { bytes, .. } => *bytes,
        }
    }

    pub fn skipped(&self) -> u64 {
        match self {
            CleanOutcome::Removed { skipped, .. } => *skipped,
            _ => 0,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            CleanOutcome::NotDetected => "not detected, skipped".to_string(),
            CleanOutcome::DryRun { files, .. } => format!("would remove {files} files (dry-run)"),
            CleanOutcome::Native { .. } => "cleaned via native command".to_string(),
            CleanOutcome::Removed { skipped, .. } => format!("{skipped} files skipped, in use"),
            CleanOutcome::ReportOnly { hint, .. } => format!("report only: {hint}"),
            CleanOutcome::AppRunning { apps } => format!("skipped: {apps} still open"),
        }
    }
}

/// What to do when an app that uses a target's files is still open.
#[derive(Clone, Copy, PartialEq)]
pub enum OpenAppAction {
    /// Ask the app to close, then clean if it did.
    Close,
    /// End the app (unsaved work is lost), then clean.
    ForceClose,
    /// Clean anyway; files the app holds open are skipped.
    Ignore,
    /// Leave this target alone.
    Skip,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TargetGroup {
    General,
    Browser,
}

pub struct Target {
    pub name: &'static str,
    pub in_all: bool,
    pub group: TargetGroup,
    /// `Some(hint)` for targets that are only measured, never deleted (model stores, VM disks, ...).
    pub report_only: Option<&'static str>,
    pub dirs: fn() -> Vec<PathBuf>,
    /// Optional native "clean" command to prefer over raw deletion, e.g. ["npm", "cache", "clean", "--force"].
    pub native_clean: Option<(&'static str, &'static [&'static str])>,
    /// Lowercase process image names that hold this target's files open while running.
    pub apps: &'static [&'static str],
}

impl Target {
    /// Running apps (image names) that keep this target's files open, from `running`.
    pub fn open_apps(&self, running: &HashSet<String>) -> Vec<&'static str> {
        self.apps
            .iter()
            .copied()
            .filter(|image| running.contains(*image))
            .collect()
    }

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

    /// Dry-run or clean this target. Prefers the tool's own cache-clear command when `force`.
    pub fn clean(&self, force: bool) -> CleanOutcome {
        if !self.detected() {
            return CleanOutcome::NotDetected;
        }

        let dirs = (self.dirs)();
        let scan = scan_dirs(&dirs);

        if let Some(hint) = self.report_only {
            return CleanOutcome::ReportOnly {
                bytes: scan.size_bytes,
                hint,
            };
        }

        if !force {
            return CleanOutcome::DryRun {
                bytes: scan.size_bytes,
                files: scan.file_count,
            };
        }

        if self.run_native_clean() {
            return CleanOutcome::Native {
                bytes: scan.size_bytes,
            };
        }

        let mut bytes = 0u64;
        let mut skipped = 0u64;
        for dir in &dirs {
            let (b, _f, s) = clean_dir(dir);
            bytes += b;
            skipped += s;
        }
        CleanOutcome::Removed { bytes, skipped }
    }

    /// Force-clean a target whose `apps` are open, handling them as `action` says first.
    pub fn clean_with_open_apps(&self, apps: &[&str], action: OpenAppAction) -> CleanOutcome {
        let left = match action {
            OpenAppAction::Ignore => vec![],
            OpenAppAction::Skip => apps.iter().map(|a| a.to_string()).collect(),
            OpenAppAction::Close => close_apps(apps, false, Duration::from_secs(10)),
            OpenAppAction::ForceClose => close_apps(apps, true, Duration::from_secs(5)),
        };
        if left.is_empty() {
            return self.clean(true);
        }
        let labels: Vec<&str> = left.iter().map(|a| crate::targets::app_label(a)).collect();
        CleanOutcome::AppRunning {
            apps: labels.join(", "),
        }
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
