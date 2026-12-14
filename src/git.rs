use crate::cleaner::{human_size, scan_dirs};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use walkdir::WalkDir;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Directories that never contain user git repos (or are too heavy to traverse).
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    "bin",
    "obj",
    ".nuget",
    ".cargo",
    ".rustup",
    ".gradle",
    ".m2",
    ".cache",
    ".next",
    ".nuxt",
    "dist",
    "vendor",
    "AppData",
    "$RECYCLE.BIN",
    "System Volume Information",
];

#[derive(Clone, Debug)]
pub struct GitRepo {
    pub name: String,
    pub path: PathBuf,
    pub git_dir: PathBuf,
    pub git_size_bytes: u64,
    /// Loose objects + garbage reported by `git count-objects -v`.
    pub loose_bytes: u64,
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub loose_count: u64,
    /// `Some(reason)` when the repo has an active lock or in-progress git operation.
    pub busy_reason: Option<String>,
}

#[derive(Clone, Debug)]
pub enum GcOutcome {
    Success { before_bytes: u64, after_bytes: u64 },
    Skipped { reason: String },
    Failed { message: String },
}

impl GcOutcome {
    pub fn reclaimed_bytes(&self) -> u64 {
        match self {
            GcOutcome::Success {
                before_bytes,
                after_bytes,
            } => before_bytes.saturating_sub(*after_bytes),
            _ => 0,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            GcOutcome::Success {
                before_bytes,
                after_bytes,
            } => {
                let saved = before_bytes.saturating_sub(*after_bytes);
                if saved > 0 {
                    format!(
                        "freed {} ({} -> {})",
                        human_size(saved),
                        human_size(*before_bytes),
                        human_size(*after_bytes)
                    )
                } else {
                    format!("already compact ({})", human_size(*after_bytes))
                }
            }
            GcOutcome::Skipped { reason } => format!("skipped: {reason}"),
            GcOutcome::Failed { message } => format!("failed: {message}"),
        }
    }
}

fn git_command() -> Command {
    let mut cmd = Command::new("git");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn git_installed() -> bool {
    git_command()
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Check if a `.git` directory has a lock or an active merge/rebase/cherry-pick/bisect.
pub fn check_busy(git_dir: &Path) -> Option<String> {
    let checks: &[(&str, &str)] = &[
        ("index.lock", "index.lock present"),
        ("MERGE_HEAD", "merge in progress"),
        ("REBASE_HEAD", "rebase in progress"),
        ("rebase-merge", "rebase in progress"),
        ("rebase-apply", "rebase in progress"),
        ("CHERRY_PICK_HEAD", "cherry-pick in progress"),
        ("REVERT_HEAD", "revert in progress"),
        ("BISECT_LOG", "bisect in progress"),
    ];
    for (marker, reason) in checks {
        if git_dir.join(marker).exists() {
            return Some((*reason).to_string());
        }
    }
    None
}

/// Parse `git count-objects -v` stdout into `(loose_count, loose_and_garbage_bytes)`.
fn parse_count_objects(stdout: &str) -> (u64, u64) {
    let mut count = 0u64;
    let mut size_kib = 0u64;
    let mut garbage_kib = 0u64;
    for line in stdout.lines() {
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        let Ok(n) = val.trim().parse::<u64>() else {
            continue;
        };
        match key.trim() {
            "count" => count = n,
            "size" => size_kib = n,
            "size-garbage" => garbage_kib = n,
            _ => {}
        }
    }
    (count, size_kib.saturating_add(garbage_kib).saturating_mul(1024))
}

fn count_objects(repo_path: &Path) -> (u64, u64) {
    let Ok(out) = git_command()
        .arg("-C")
        .arg(repo_path)
        .args(["count-objects", "-v"])
        .output()
    else {
        return (0, 0);
    };
    if !out.status.success() {
        return (0, 0);
    }
    parse_count_objects(&String::from_utf8_lossy(&out.stdout))
}

fn should_skip_dir(name: &str) -> bool {
    SKIP_DIRS
        .iter()
        .any(|skip| name.eq_ignore_ascii_case(skip))
}

/// Discover standalone Git repositories under `root`.
/// Worktrees and submodules (where `.git` is a file, not a directory) are skipped to avoid
/// running GC multiple times on the same shared object store.
pub fn scan_git_repos(root: &Path) -> Vec<GitRepo> {
    scan_git_repos_cancellable(root, &AtomicBool::new(false))
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn scan_git_repos_cancellable(root: &Path, cancel: &AtomicBool) -> Vec<GitRepo> {
    let mut found: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut it = WalkDir::new(root).into_iter();

    while let Some(entry) = it.next() {
        if cancel.load(Relaxed) {
            return Vec::new();
        }
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_dir() {
            continue;
        }
        let path = entry.path();
        if entry.depth() > 0 {
            let name = entry.file_name().to_string_lossy();
            if name == ".git" || should_skip_dir(&name) {
                it.skip_current_dir();
                continue;
            }
        }
        let git_entry = path.join(".git");
        if let Ok(meta) = std::fs::symlink_metadata(&git_entry) {
            if meta.is_dir() {
                found.push((path.to_path_buf(), git_entry));
            }
            // Don't descend into `.git` or nested worktrees/submodules inside a repo.
            it.skip_current_dir();
        }
    }

    if found.is_empty() {
        return Vec::new();
    }

    let has_git = git_installed();
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(2, 8)
        .min(found.len());

    let results: Vec<GitRepo> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut local = Vec::new();
                    while !cancel.load(Relaxed) {
                        let Some((repo_path, git_dir)) = found.get(next.fetch_add(1, Relaxed)) else {
                            break;
                        };
                        let name = repo_path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .or_else(|| {
                                repo_path
                                    .canonicalize()
                                    .ok()
                                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                            })
                            .unwrap_or_else(|| repo_path.display().to_string());
                        let git_size_bytes = scan_dirs(std::slice::from_ref(git_dir)).size_bytes;
                        let (loose_count, loose_bytes) = if has_git {
                            count_objects(repo_path)
                        } else {
                            (0, 0)
                        };
                        let busy_reason = check_busy(git_dir);
                        local.push(GitRepo {
                            name,
                            path: repo_path.clone(),
                            git_dir: git_dir.clone(),
                            git_size_bytes,
                            loose_bytes,
                            loose_count,
                            busy_reason,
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

    let mut repos = results;
    repos.sort_by(|a, b| {
        b.git_size_bytes
            .cmp(&a.git_size_bytes)
            .then_with(|| a.path.cmp(&b.path))
    });
    repos
}

/// Run `git gc` (optionally `--aggressive`) on a single repository, measuring `.git` size before
/// and after. Skips repositories with an active lock or in-progress operation.
pub fn run_gc(repo: &GitRepo, aggressive: bool) -> GcOutcome {
    if let Some(reason) = check_busy(&repo.git_dir) {
        return GcOutcome::Skipped { reason };
    }
    let before_bytes = scan_dirs(std::slice::from_ref(&repo.git_dir)).size_bytes;

    let mut cmd = git_command();
    cmd.arg("-C").arg(&repo.path).arg("gc").arg("--quiet");
    if aggressive {
        cmd.arg("--aggressive");
    }

    match cmd.output() {
        Ok(out) if out.status.success() => {
            let after_bytes = scan_dirs(std::slice::from_ref(&repo.git_dir)).size_bytes;
            GcOutcome::Success {
                before_bytes,
                after_bytes,
            }
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let msg = stderr
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("git gc exited with an error")
                .to_string();
            GcOutcome::Failed { message: msg }
        }
        Err(e) => GcOutcome::Failed {
            message: format!("could not run git: {e}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("cleanr_git_test_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_count_objects_output() {
        let sample = "\
count: 42
size: 120
in-pack: 500
packs: 1
size-pack: 1024
prune-packable: 0
garbage: 2
size-garbage: 8
";
        let (count, bytes) = parse_count_objects(sample);
        assert_eq!(count, 42);
        assert_eq!(bytes, (120 + 8) * 1024);
    }

    #[test]
    fn detects_busy_git_dir() {
        let dir = temp_dir("busy");
        assert!(check_busy(&dir).is_none());

        fs::write(dir.join("index.lock"), b"").unwrap();
        assert_eq!(check_busy(&dir).as_deref(), Some("index.lock present"));
        fs::remove_file(dir.join("index.lock")).unwrap();

        fs::create_dir(dir.join("rebase-merge")).unwrap();
        assert_eq!(check_busy(&dir).as_deref(), Some("rebase in progress"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scans_repos_and_skips_worktrees_and_node_modules() {
        let root = temp_dir("scan");
        let real_repo = root.join("my-repo");
        fs::create_dir_all(real_repo.join(".git")).unwrap();
        fs::write(real_repo.join(".git").join("HEAD"), b"ref: refs/heads/main\n").unwrap();

        // Worktree has `.git` as a file — should be skipped.
        let worktree = root.join("my-worktree");
        fs::create_dir_all(&worktree).unwrap();
        fs::write(worktree.join(".git"), b"gitdir: ../my-repo/.git/worktrees/wt\n").unwrap();

        // Inside node_modules — should be skipped.
        let nm_repo = root.join("node_modules").join("some-pkg");
        fs::create_dir_all(nm_repo.join(".git")).unwrap();

        let repos = scan_git_repos(&root);
        assert_eq!(repos.len(), 1);
        assert_eq!(repos[0].path, real_repo);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn runs_gc_and_skips_when_locked() {
        if !git_installed() {
            return;
        }
        let root = temp_dir("gc");
        let repo_dir = root.join("sample");
        fs::create_dir_all(&repo_dir).unwrap();
        let status = git_command()
            .arg("-C")
            .arg(&repo_dir)
            .arg("init")
            .output()
            .unwrap()
            .status;
        assert!(status.success());

        let repos = scan_git_repos(&root);
        assert_eq!(repos.len(), 1);

        // Normal GC succeeds.
        assert!(matches!(run_gc(&repos[0], false), GcOutcome::Success { .. }));

        // Locked repo is skipped.
        fs::write(repos[0].git_dir.join("index.lock"), b"").unwrap();
        assert!(matches!(run_gc(&repos[0], false), GcOutcome::Skipped { .. }));

        let _ = fs::remove_dir_all(&root);
    }
}
