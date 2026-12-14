use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, SystemTime};
use walkdir::WalkDir;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "$RECYCLE.BIN",
    "System Volume Information",
    "Windows",
    "Program Files",
    "Program Files (x86)",
    "AppData",
];

#[derive(Clone, Debug)]
pub struct LargeFile {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub age_days: u64,
}

fn should_skip(name: &str) -> bool {
    SKIP_DIRS.iter().any(|s| name.eq_ignore_ascii_case(s))
}

/// Default folder to scan for large/old files (user's Downloads folder, falling back to home).
pub fn default_root() -> PathBuf {
    dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default()
}

/// Scan `root` for files with `size >= min_bytes` and `age_days >= min_days`.
pub fn scan_large_files(root: &Path, min_bytes: u64, min_days: u64) -> Vec<LargeFile> {
    scan_large_files_cancellable(root, min_bytes, min_days, &AtomicBool::new(false))
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn scan_large_files_cancellable(
    root: &Path,
    min_bytes: u64,
    min_days: u64,
    cancel: &AtomicBool,
) -> Vec<LargeFile> {
    let now = SystemTime::now();
    let mut files = Vec::new();
    let mut walker = WalkDir::new(root).into_iter();

    while let Some(entry) = walker.next() {
        if cancel.load(Relaxed) {
            break;
        }
        let Ok(entry) = entry else { continue };
        let ft = entry.file_type();
        if ft.is_dir() {
            if entry.depth() > 0 {
                let name = entry.file_name().to_string_lossy();
                if should_skip(&name) {
                    walker.skip_current_dir();
                }
            }
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let size_bytes = meta.len();
        if size_bytes < min_bytes {
            continue;
        }
        let age_days = meta
            .modified()
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .unwrap_or(Duration::ZERO)
            .as_secs()
            / 86_400;
        if age_days < min_days {
            continue;
        }
        let path = entry.path().to_path_buf();
        let name = entry.file_name().to_string_lossy().to_string();
        files.push(LargeFile {
            name,
            path,
            size_bytes,
            age_days,
        });
    }

    files.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.path.cmp(&b.path))
    });
    files
}

/// Remove a single file. Returns `Ok(bytes_removed)` or `Err(io::Error)`.
pub fn remove_file(path: &Path) -> std::io::Result<u64> {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    std::fs::remove_file(path)?;
    Ok(size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::UNIX_EPOCH;

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("cleanr_large_test_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn filters_by_min_size_and_deletes() {
        let root = temp_dir("size");
        let small = root.join("small.txt");
        let big = root.join("big.iso");
        fs::write(&small, vec![0u8; 512]).unwrap();
        fs::write(&big, vec![0u8; 4096]).unwrap();

        let found = scan_large_files(&root, 2048, 0);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "big.iso");

        let removed = remove_file(&found[0].path).unwrap();
        assert_eq!(removed, 4096);
        assert!(!big.exists());
        assert!(small.exists());

        let _ = fs::remove_dir_all(&root);
    }
}
