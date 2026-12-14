use crate::cleaner::{clean_dir, scan_dirs};
use std::path::PathBuf;
use std::process::Command;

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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModelSource {
    Ollama,
    HuggingFace,
    Torch,
}

impl ModelSource {
    pub fn label(self) -> &'static str {
        match self {
            ModelSource::Ollama => "Ollama",
            ModelSource::HuggingFace => "HuggingFace",
            ModelSource::Torch => "PyTorch",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AiModel {
    pub source: ModelSource,
    pub name: String,
    pub size_bytes: u64,
    /// For Ollama, `None` (removed via `ollama rm <name>`). For HF/Torch, the path to delete.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub path: Option<PathBuf>,
}

/// Parse sizes like "4.7 GB", "637 MB", "1.2 TB", "850 KB" from `ollama list`.
fn parse_human_size(s: &str) -> u64 {
    let mut parts = s.split_whitespace();
    let Some(num_str) = parts.next() else { return 0 };
    let Ok(val) = num_str.parse::<f64>() else { return 0 };
    let unit = parts.next().unwrap_or("B").to_uppercase();
    let mult: f64 = match unit.as_str() {
        "TB" | "TIB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        "GB" | "GIB" => 1024.0 * 1024.0 * 1024.0,
        "MB" | "MIB" => 1024.0 * 1024.0,
        "KB" | "KIB" => 1024.0,
        _ => 1.0,
    };
    (val * mult) as u64
}

fn scan_ollama() -> Vec<AiModel> {
    let Ok(out) = silent_cmd("ollama").arg("list").output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut models = Vec::new();
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        // Format: NAME  ID  SIZE_NUM SIZE_UNIT  MODIFIED...
        if cols.len() < 4 {
            continue;
        }
        let name = cols[0].to_string();
        let size_str = format!("{} {}", cols[2], cols[3]);
        models.push(AiModel {
            source: ModelSource::Ollama,
            name,
            size_bytes: parse_human_size(&size_str),
            path: None,
        });
    }
    models
}

fn scan_huggingface() -> Vec<AiModel> {
    let hub = dirs::home_dir()
        .unwrap_or_default()
        .join(".cache")
        .join("huggingface")
        .join("hub");
    let Ok(entries) = std::fs::read_dir(&hub) else {
        return Vec::new();
    };
    let mut models = Vec::new();
    for entry in entries.filter_map(|e| e.ok()) {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let raw = entry.file_name().to_string_lossy().to_string();
        let pretty = raw
            .strip_prefix("models--")
            .or_else(|| raw.strip_prefix("datasets--"))
            .unwrap_or(&raw)
            .replace("--", "/");
        let path = entry.path();
        let size_bytes = scan_dirs(std::slice::from_ref(&path)).size_bytes;
        models.push(AiModel {
            source: ModelSource::HuggingFace,
            name: pretty,
            size_bytes,
            path: Some(path),
        });
    }
    models
}

fn scan_torch() -> Vec<AiModel> {
    let checkpoints = dirs::home_dir()
        .unwrap_or_default()
        .join(".cache")
        .join("torch")
        .join("hub")
        .join("checkpoints");
    let Ok(entries) = std::fs::read_dir(&checkpoints) else {
        return Vec::new();
    };
    let mut models = Vec::new();
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        let size_bytes = if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            scan_dirs(std::slice::from_ref(&path)).size_bytes
        } else {
            entry.metadata().map(|m| m.len()).unwrap_or(0)
        };
        models.push(AiModel {
            source: ModelSource::Torch,
            name: entry.file_name().to_string_lossy().to_string(),
            size_bytes,
            path: Some(path),
        });
    }
    models
}

/// Discover all locally cached Ollama, HuggingFace, and PyTorch models.
pub fn scan_models() -> Vec<AiModel> {
    let mut all = Vec::new();
    all.extend(scan_ollama());
    all.extend(scan_huggingface());
    all.extend(scan_torch());
    all.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.name.cmp(&b.name))
    });
    all
}

/// Remove a single AI model. Returns `Ok(bytes_reclaimed)` or `Err(message)`.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn remove_model(model: &AiModel) -> Result<u64, String> {
    match model.source {
        ModelSource::Ollama => {
            let out = silent_cmd("ollama")
                .args(["rm", &model.name])
                .output()
                .map_err(|e| format!("could not run ollama: {e}"))?;
            if out.status.success() {
                Ok(model.size_bytes)
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        }
        ModelSource::HuggingFace | ModelSource::Torch => {
            let Some(path) = &model.path else {
                return Err("missing path".to_string());
            };
            if path.is_dir() {
                let (bytes, _, _) = clean_dir(path);
                let _ = std::fs::remove_dir(path);
                Ok(bytes)
            } else {
                crate::large_files::remove_file(path).map_err(|e| e.to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ollama_sizes() {
        assert_eq!(parse_human_size("4.0 GB"), 4 * 1024 * 1024 * 1024);
        assert_eq!(parse_human_size("512 MB"), 512 * 1024 * 1024);
        assert_eq!(parse_human_size("100 KB"), 100 * 1024);
    }
}
