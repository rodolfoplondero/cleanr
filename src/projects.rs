use crate::cleaner::{clean_dir, scan_dirs};
use crate::targets::has_dotnet_project;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, SystemTime};
use walkdir::WalkDir;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "AppData",
    "Library",
    ".cache",
    ".cargo",
    ".rustup",
    ".nuget",
    "$RECYCLE.BIN",
    "System Volume Information",
    "Windows",
    "Program Files",
    "Program Files (x86)",
];

#[derive(Clone, Debug)]
pub struct ProjectArtifact {
    pub project_name: String,
    pub kind: &'static str,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub days_inactive: u64,
}

fn classify_artifact(path: &Path, name: &str) -> Option<&'static str> {
    match name {
        "node_modules" => Some("node_modules"),
        ".venv" | "venv" => Some("venv"),
        "target" if path.parent().is_some_and(|p| p.join("Cargo.toml").exists()) => {
            Some("rust-target")
        }
        "bin" | "obj" if path.parent().is_some_and(has_dotnet_project) => Some("dotnet-build"),
        ".next" | ".nuxt" | ".turbo" | ".parcel-cache" | ".vite" => Some("js-build"),
        "__pycache__" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" => Some("py-cache"),
        ".terraform" => Some("terraform"),
        _ => None,
    }
}

/// Estimate how long ago a project was last touched by checking its top-level entries
/// and `.git/index` / `.git/HEAD` (avoids a deep walk of the whole project).
fn project_days_inactive(project_dir: &Path, artifact_path: &Path, now: SystemTime) -> u64 {
    let mut latest = std::fs::metadata(artifact_path)
        .and_then(|m| m.modified())
        .ok();

    let mut consider = |p: &Path| {
        if let Ok(mtime) = std::fs::metadata(p).and_then(|m| m.modified()) {
            latest = Some(match latest {
                Some(prev) if prev >= mtime => prev,
                _ => mtime,
            });
        }
    };

    consider(&project_dir.join(".git").join("index"));
    consider(&project_dir.join(".git").join("HEAD"));

    if let Ok(entries) = std::fs::read_dir(project_dir) {
        for entry in entries.filter_map(|e| e.ok()).take(128) {
            let p = entry.path();
            if p != artifact_path {
                consider(&p);
            }
        }
    }

    let elapsed = latest
        .and_then(|t| now.duration_since(t).ok())
        .unwrap_or(Duration::ZERO);
    elapsed.as_secs() / 86_400
}

fn should_skip(name: &str) -> bool {
    SKIP_DIRS.iter().any(|s| name.eq_ignore_ascii_case(s))
}

/// Scan `root` for removable project build/dependency folders, measuring size and inactivity.
pub fn scan_project_artifacts(root: &Path) -> Vec<ProjectArtifact> {
    scan_project_artifacts_cancellable(root, &AtomicBool::new(false))
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn scan_project_artifacts_cancellable(
    root: &Path,
    cancel: &AtomicBool,
) -> Vec<ProjectArtifact> {
    let mut found: Vec<(PathBuf, &'static str)> = Vec::new();
    let mut walker = WalkDir::new(root).into_iter();

    while let Some(entry) = walker.next() {
        if cancel.load(Relaxed) {
            return Vec::new();
        }
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.depth() > 0 {
            if let Some(kind) = classify_artifact(entry.path(), &name) {
                found.push((entry.path().to_path_buf(), kind));
                walker.skip_current_dir();
                continue;
            }
            if should_skip(&name) {
                walker.skip_current_dir();
                continue;
            }
        }
    }

    if found.is_empty() {
        return Vec::new();
    }

    let now = SystemTime::now();
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(2, 8)
        .min(found.len());

    let mut artifacts: Vec<ProjectArtifact> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut local = Vec::new();
                    while !cancel.load(Relaxed) {
                        let Some((path, kind)) = found.get(next.fetch_add(1, Relaxed)) else {
                            break;
                        };
                        let parent = path.parent().unwrap_or(path);
                        let project_name = parent
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| parent.display().to_string());
                        let size_bytes = scan_dirs(std::slice::from_ref(path)).size_bytes;
                        let days_inactive = project_days_inactive(parent, path, now);
                        local.push(ProjectArtifact {
                            project_name,
                            kind,
                            path: path.clone(),
                            size_bytes,
                            days_inactive,
                        });
                    }
                    local
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });

    artifacts.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.path.cmp(&b.path))
    });
    artifacts
}

/// Remove a project artifact folder, skipping locked files. Returns `(bytes_removed, files_skipped)`.
pub fn remove_artifact(path: &Path) -> (u64, u64) {
    let dir = path.to_path_buf();
    let (bytes, _files, skipped) = clean_dir(&dir);
    let _ = std::fs::remove_dir(&dir);
    (bytes, skipped)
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
        let dir = std::env::temp_dir().join(format!("cleanr_proj_test_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_and_removes_project_artifacts() {
        let root = temp_dir("artifacts");
        // Rust project with target/
        let rust_proj = root.join("my-rust");
        fs::create_dir_all(rust_proj.join("target")).unwrap();
        fs::write(rust_proj.join("Cargo.toml"), b"[package]\nname = \"x\"\n").unwrap();
        fs::write(rust_proj.join("target").join("a.bin"), vec![1u8; 2048]).unwrap();

        // Non-rust folder named target/ should be ignored
        let other = root.join("not-rust");
        fs::create_dir_all(other.join("target")).unwrap();
        fs::write(other.join("target").join("keep.txt"), b"keep").unwrap();

        // Node project with node_modules/ and .next/
        let js_proj = root.join("my-web");
        fs::create_dir_all(js_proj.join("node_modules")).unwrap();
        fs::create_dir_all(js_proj.join(".next")).unwrap();
        fs::write(js_proj.join("node_modules").join("dep.js"), vec![2u8; 1024]).unwrap();

        let found = scan_project_artifacts(&root);
        assert_eq!(found.len(), 3);
        assert!(found.iter().any(|a| a.kind == "rust-target" && a.project_name == "my-rust"));
        assert!(found.iter().any(|a| a.kind == "node_modules" && a.project_name == "my-web"));
        assert!(found.iter().any(|a| a.kind == "js-build" && a.project_name == "my-web"));

        let target_art = found.iter().find(|a| a.kind == "rust-target").unwrap();
        let (bytes, skipped) = remove_artifact(&target_art.path);
        assert_eq!(bytes, 2048);
        assert_eq!(skipped, 0);
        assert!(!target_art.path.exists());

        let _ = fs::remove_dir_all(&root);
    }
}
