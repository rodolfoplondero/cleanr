#![cfg_attr(not(feature = "gui"), allow(dead_code))]

use std::path::Path;

/// Move a file or folder to the Windows Recycle Bin using `SHFileOperationW`.
/// Returns `Ok(bytes)` on success. On non-Windows platforms, falls back to direct removal.
#[cfg(windows)]
pub fn move_to_trash(path: &Path) -> std::io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    struct ShFileOpStructW {
        hwnd: *mut std::ffi::c_void,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: *mut std::ffi::c_void,
        lpsz_progress_title: *const u16,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHFileOperationW(lpFileOp: *mut ShFileOpStructW) -> i32;
    }

    const FO_DELETE: u32 = 0x0003;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;

    let size = if path.is_file() {
        std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
    } else {
        crate::cleaner::scan_dirs(&[path.to_path_buf()]).size_bytes
    };

    // SHFileOperationW requires a double-NUL-terminated UTF-16 string.
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain([0u16, 0u16])
        .collect();

    let mut op = ShFileOpStructW {
        hwnd: std::ptr::null_mut(),
        w_func: FO_DELETE,
        p_from: wide.as_ptr(),
        p_to: std::ptr::null(),
        f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI,
        f_any_operations_aborted: 0,
        h_name_mappings: std::ptr::null_mut(),
        lpsz_progress_title: std::ptr::null(),
    };

    // SAFETY: `wide` is double-NUL-terminated and lives across the call.
    let rc = unsafe { SHFileOperationW(&mut op) };
    if rc == 0 && op.f_any_operations_aborted == 0 {
        Ok(size)
    } else {
        Err(std::io::Error::other(format!(
            "SHFileOperationW failed with code {rc}"
        )))
    }
}

#[cfg(not(windows))]
pub fn move_to_trash(path: &Path) -> std::io::Result<u64> {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if path.is_dir() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }
    Ok(size)
}

/// Remove a file either via the Recycle Bin (`use_trash = true`) or permanently.
pub fn remove_file_option(path: &Path, use_trash: bool) -> std::io::Result<u64> {
    if use_trash {
        move_to_trash(path)
    } else {
        crate::large_files::remove_file(path)
    }
}
