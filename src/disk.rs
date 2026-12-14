use crate::cleaner::human_size;
use crate::targets::find_vhdx;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn silent_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Returns true when the current process has Administrator privileges on Windows.
pub fn is_admin() -> bool {
    #[cfg(windows)]
    {
        silent_cmd("net")
            .arg("session")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Relaunch `cleanr.exe` with UAC elevation (`runas`). Returns `true` if the elevated launch
/// was accepted by Windows, so the caller can exit the current non-elevated instance.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn relaunch_as_admin() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;

        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                lpOperation: *const u16,
                lpFile: *const u16,
                lpParameters: *const u16,
                lpDirectory: *const u16,
                nShowCmd: i32,
            ) -> isize;
        }

        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let verb: Vec<u16> = "runas\0".encode_utf16().collect();
        let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: both pointers are NUL-terminated UTF-16 strings living across the call.
        let rc = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1, // SW_SHOWNORMAL
            )
        };
        rc > 32
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[derive(Clone, Debug)]
pub struct VhdxInfo {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

#[derive(Clone, Debug)]
pub enum DiskOutcome {
    Success { before_bytes: u64, after_bytes: u64 },
    NeedsAdmin,
    Failed { message: String },
}

impl DiskOutcome {
    pub fn reclaimed_bytes(&self) -> u64 {
        match self {
            DiskOutcome::Success {
                before_bytes,
                after_bytes,
            } => before_bytes.saturating_sub(*after_bytes),
            _ => 0,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            DiskOutcome::Success {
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
            DiskOutcome::NeedsAdmin => {
                "requires Administrator privileges (re-run as admin)".to_string()
            }
            DiskOutcome::Failed { message } => format!("failed: {message}"),
        }
    }
}

/// Discover WSL2 and Docker Desktop `.vhdx` virtual disks with their current sizes.
pub fn scan_vhdx() -> Vec<VhdxInfo> {
    let mut list: Vec<VhdxInfo> = find_vhdx()
        .into_iter()
        .filter_map(|path| {
            let size_bytes = std::fs::metadata(&path).ok()?.len();
            let name = path
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.file_name())
                .or_else(|| path.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            Some(VhdxInfo {
                name,
                path,
                size_bytes,
            })
        })
        .collect();
    list.sort_by_key(|v| std::cmp::Reverse(v.size_bytes));
    list
}

/// Compact a `.vhdx` virtual disk using `wsl --shutdown` + `diskpart`.
/// Requires Administrator privileges.
pub fn compact_vhdx(path: &Path) -> DiskOutcome {
    if !is_admin() {
        return DiskOutcome::NeedsAdmin;
    }
    let before_bytes = match std::fs::metadata(path) {
        Ok(m) => m.len(),
        Err(e) => {
            return DiskOutcome::Failed {
                message: format!("cannot read file: {e}"),
            }
        }
    };

    // Shut down WSL so ext4.vhdx / docker_data.vhdx is not locked.
    let _ = silent_cmd("wsl").arg("--shutdown").output();

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let script_path = std::env::temp_dir().join(format!("cleanr_diskpart_{nanos}.txt"));
    let script = format!(
        "select vdisk file=\"{}\"\r\nattach vdisk readonly\r\ncompact vdisk\r\ndetach vdisk\r\n",
        path.display()
    );
    if let Err(e) = std::fs::write(&script_path, script) {
        return DiskOutcome::Failed {
            message: format!("could not write diskpart script: {e}"),
        };
    }

    let out = silent_cmd("diskpart").arg("/s").arg(&script_path).output();
    let _ = std::fs::remove_file(&script_path);

    match out {
        Ok(o) if o.status.success() => {
            let after_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(before_bytes);
            DiskOutcome::Success {
                before_bytes,
                after_bytes,
            }
        }
        Ok(o) => {
            let msg = String::from_utf8_lossy(&o.stderr)
                .lines()
                .chain(String::from_utf8_lossy(&o.stdout).lines())
                .map(str::trim)
                .rev()
                .find(|l| !l.is_empty())
                .unwrap_or("diskpart failed")
                .to_string();
            DiskOutcome::Failed { message: msg }
        }
        Err(e) => DiskOutcome::Failed {
            message: format!("could not run diskpart: {e}"),
        },
    }
}

/// Measure actual allocated on-disk size of a file (accounts for NTFS compression).
#[cfg(windows)]
fn file_disk_size(path: &Path) -> u64 {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCompressedFileSizeW(lpFileName: *const u16, lpFileSizeHigh: *mut u32) -> u32;
    }

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut high: u32 = 0;
    // SAFETY: `wide` is NUL-terminated and `high` is a valid mutable pointer.
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    if low == u32::MAX && std::io::Error::last_os_error().raw_os_error() != Some(0) {
        return std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    ((high as u64) << 32) | (low as u64)
}

#[cfg(not(windows))]
fn file_disk_size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Returns `(logical_bytes, on_disk_bytes)` for a file or directory tree.
pub fn measure_disk_usage(path: &Path) -> (u64, u64) {
    let mut logical = 0u64;
    let mut on_disk = 0u64;
    for entry in WalkDir::new(path).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() {
            if let Ok(meta) = entry.metadata() {
                logical += meta.len();
            }
            on_disk += file_disk_size(entry.path());
        }
    }
    (logical, on_disk)
}

/// Run Windows transparent NTFS compression (`compact.exe /c /exe:lzx`) or decompression (`/u`).
/// Does not delete any files; compressed files remain transparently readable by all apps.
pub fn ntfs_compact(path: &Path, uncompact: bool) -> DiskOutcome {
    if !path.exists() {
        return DiskOutcome::Failed {
            message: format!("path does not exist: {}", path.display()),
        };
    }

    let (_, before_bytes) = measure_disk_usage(path);

    let mut cmd = silent_cmd("compact.exe");
    if uncompact {
        cmd.arg("/u");
    } else {
        cmd.arg("/c");
    }
    if path.is_dir() {
        cmd.arg(format!("/s:{}", path.display()));
    }
    cmd.arg("/i").arg("/q");
    if !uncompact {
        cmd.arg("/exe:lzx");
    }
    if path.is_file() {
        cmd.arg(path);
    }

    match cmd.output() {
        Ok(o) if o.status.success() => {
            let (_, after_bytes) = measure_disk_usage(path);
            DiskOutcome::Success {
                before_bytes,
                after_bytes,
            }
        }
        Ok(o) => {
            let msg = String::from_utf8_lossy(&o.stderr)
                .lines()
                .chain(String::from_utf8_lossy(&o.stdout).lines())
                .map(str::trim)
                .rev()
                .find(|l| !l.is_empty())
                .unwrap_or("compact.exe failed")
                .to_string();
            DiskOutcome::Failed { message: msg }
        }
        Err(e) => DiskOutcome::Failed {
            message: format!("could not run compact.exe: {e}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn ntfs_compact_compresses_compressible_folder() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("cleanr_ntfs_test_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        // 512 KB of highly compressible text
        let data = "cleanr ntfs compression test line\n".repeat(16_000);
        fs::write(dir.join("sample.txt"), data).unwrap();

        let (logical, on_disk) = measure_disk_usage(&dir);
        assert!(logical > 500_000);
        assert!(on_disk > 0);

        #[cfg(windows)]
        {
            let outcome = ntfs_compact(&dir, false);
            assert!(matches!(outcome, DiskOutcome::Success { .. }));
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
