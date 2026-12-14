use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use walkdir::WalkDir;

pub struct PackageUsage {
    pub name: String,
    pub version_counts: HashMap<String, u32>, // version -> count of projects pinning it
    pub projects: Vec<PathBuf>,
}

pub struct CachedPackage {
    pub id: String, // folder name under .nuget/packages, lowercase
    pub versions: Vec<String>, // version subfolder names
    pub size_bytes: u64,
}

/// Strip NuGet version-range decoration ("[1.2.3]", "(1.2.3,2.0.0)") down to a bare version for matching.
fn normalize_version(v: &str) -> String {
    v.trim()
        .trim_start_matches(['[', '('])
        .trim_end_matches([']', ')'])
        .split(',')
        .next()
        .unwrap_or(v)
        .trim()
        .to_lowercase()
}

fn dir_size(dir: &Path) -> u64 {
    WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

/// Scan the NuGet global-packages folder (`~/.nuget/packages`) for cached package/version folders.
pub fn scan_nuget_cache(nuget_packages_dir: &Path) -> Vec<CachedPackage> {
    let mut result = Vec::new();
    let Ok(entries) = std::fs::read_dir(nuget_packages_dir) else {
        return result;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let path = entry.path();
        let id = entry.file_name().to_string_lossy().to_string();
        let versions = std::fs::read_dir(&path)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        result.push(CachedPackage {
            id,
            size_bytes: dir_size(&path),
            versions,
        });
    }
    result
}

/// Build a lowercase package-id -> set of normalized versions map from `scan_packages` results.
pub fn used_version_index(usages: &[PackageUsage]) -> HashMap<String, HashSet<String>> {
    let mut index: HashMap<String, HashSet<String>> = HashMap::new();
    for u in usages {
        let versions = index.entry(u.name.to_lowercase()).or_default();
        for v in u.version_counts.keys() {
            versions.insert(normalize_version(v));
        }
    }
    index
}

pub enum CacheUsageStatus {
    /// At least one cached version matches a version pinned by a scanned project.
    Used,
    /// The package id is used somewhere, but none of the cached versions match.
    StaleVersion,
    /// No scanned project references this package at all.
    Unused,
}

pub fn cache_status(pkg: &CachedPackage, used: &HashMap<String, HashSet<String>>) -> CacheUsageStatus {
    match used.get(&pkg.id.to_lowercase()) {
        None => CacheUsageStatus::Unused,
        Some(versions) => {
            let hit = pkg
                .versions
                .iter()
                .any(|v| versions.contains(&normalize_version(v)));
            if hit {
                CacheUsageStatus::Used
            } else {
                CacheUsageStatus::StaleVersion
            }
        }
    }
}

/// Delete a cached package's whole folder (every version) from the NuGet global-packages folder.
/// Returns (bytes_removed, files_skipped); files in use are left behind.
#[cfg_attr(not(feature = "gui"), allow(dead_code))] // only the desktop UI removes single packages
pub fn remove_cached_package(nuget_packages_dir: &Path, id: &str) -> (u64, u64) {
    // Guard against ids like ".." or "a\b" escaping the cache folder.
    if id.is_empty() || id == "." || id == ".." || id.contains(['/', '\\', ':']) {
        return (0, 0);
    }
    let dir = nuget_packages_dir.join(id);
    let (bytes, _files, skipped) = crate::cleaner::clean_dir(&dir);
    let _ = std::fs::remove_dir(&dir);
    (bytes, skipped)
}

/// Scan `root` for UiPath `project.json` files and tally NuGet dependency usage.
pub fn scan_packages(root: &Path) -> Vec<PackageUsage> {
    scan_packages_cancellable(root, &AtomicBool::new(false))
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn scan_packages_cancellable(root: &Path, cancel: &AtomicBool) -> Vec<PackageUsage> {
    let mut usage: HashMap<String, PackageUsage> = HashMap::new();

    for entry in WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !(e.file_type().is_dir() && (name == ".git" || name == "node_modules" || name == ".local_feed" || name == "bin" || name == "obj"))
        })
        .filter_map(|e| e.ok())
    {
        if cancel.load(Relaxed) {
            break;
        }
        if entry.file_type().is_file() && entry.file_name() == "project.json" {
            let path = entry.path().to_path_buf();
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) else {
                continue;
            };
            let Some(deps) = json.get("dependencies").and_then(|d| d.as_object()) else {
                continue;
            };
            for (pkg_name, version) in deps {
                let version_str = version.as_str().unwrap_or("unknown").to_string();
                let entry = usage.entry(pkg_name.clone()).or_insert_with(|| PackageUsage {
                    name: pkg_name.clone(),
                    version_counts: HashMap::new(),
                    projects: Vec::new(),
                });
                *entry.version_counts.entry(version_str).or_insert(0) += 1;
                entry.projects.push(path.clone());
            }
        }
    }

    let mut result: Vec<PackageUsage> = usage.into_values().collect();
    result.sort_by(|a, b| b.projects.len().cmp(&a.projects.len()).then(a.name.cmp(&b.name)));
    result
}
