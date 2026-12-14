use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub timestamp_secs: u64,
    pub action: String,
    pub bytes_reclaimed: u64,
    pub detail: String,
}

fn history_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_default()
        .join("cleanr")
        .join("history.json")
}

pub fn load() -> Vec<HistoryEntry> {
    let Ok(text) = std::fs::read_to_string(history_path()) else {
        return Vec::new();
    };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|v| {
            Some(HistoryEntry {
                timestamp_secs: v.get("timestamp_secs")?.as_u64()?,
                action: v.get("action")?.as_str()?.to_string(),
                bytes_reclaimed: v.get("bytes_reclaimed")?.as_u64()?,
                detail: v
                    .get("detail")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            })
        })
        .collect()
}

pub fn record(action: &str, bytes_reclaimed: u64, detail: impl Into<String>) {
    if bytes_reclaimed == 0 {
        return;
    }
    let mut entries = load();
    let timestamp_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    entries.push(HistoryEntry {
        timestamp_secs,
        action: action.to_string(),
        bytes_reclaimed,
        detail: detail.into(),
    });
    // Keep the last 500 entries so the file stays tiny.
    if entries.len() > 500 {
        let drop_n = entries.len() - 500;
        entries.drain(0..drop_n);
    }
    save_all(&entries);
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn clear() {
    let _ = std::fs::remove_file(history_path());
}

fn save_all(entries: &[HistoryEntry]) {
    let path = history_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let arr: Vec<Value> = entries
        .iter()
        .map(|e| {
            json!({
                "timestamp_secs": e.timestamp_secs,
                "action": e.action,
                "bytes_reclaimed": e.bytes_reclaimed,
                "detail": e.detail,
            })
        })
        .collect();
    if let Ok(text) = serde_json::to_string_pretty(&arr) {
        let _ = std::fs::write(path, text);
    }
}

/// Format a Unix timestamp (UTC) as `YYYY-MM-DD HH:MM` without pulling in chrono.
pub fn format_timestamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02} {hour:02}:{min:02} UTC")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_unix_epoch_and_known_date() {
        assert_eq!(format_timestamp(0), "1970-01-01 00:00 UTC");
        // 2026-01-15 14:30:00 UTC
        assert_eq!(format_timestamp(1_768_487_400), "2026-01-15 14:30 UTC");
    }
}
