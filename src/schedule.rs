use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const TASK_NAME: &str = "cleanr-daily";

#[derive(Clone, Debug)]
pub struct ScheduleStatus {
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub enabled: bool,
    pub detail: String,
}

fn silent_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Query Windows Task Scheduler for `cleanr-daily`.
pub fn query_schedule() -> ScheduleStatus {
    let Ok(out) = silent_cmd("schtasks")
        .args(["/Query", "/TN", TASK_NAME, "/FO", "LIST"])
        .output()
    else {
        return ScheduleStatus {
            enabled: false,
            detail: "schtasks is not available".to_string(),
        };
    };

    if !out.status.success() {
        return ScheduleStatus {
            enabled: false,
            detail: "Not scheduled".to_string(),
        };
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let next_run = text
        .lines()
        .find(|l| {
            let lower = l.to_lowercase();
            lower.starts_with("next run time:") || lower.starts_with("próxima hora de execução:")
        })
        .and_then(|l| l.split_once(':'))
        .map(|(_, v)| v.trim().to_string());

    ScheduleStatus {
        enabled: true,
        detail: match next_run {
            Some(t) => format!("Enabled · Next run: {t}"),
            None => "Enabled".to_string(),
        },
    }
}

/// Create or update the `cleanr-daily` Windows Scheduled Task at `time_hhmm` (e.g. `"09:00"`).
pub fn enable_schedule(time_hhmm: &str) -> Result<String, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("could not locate cleanr.exe: {e}"))?;
    let tr = format!(
        "\"{}\" clean --all --except browsers,recyclebin --unattended --force",
        exe.display()
    );
    let out = silent_cmd("schtasks")
        .args([
            "/Create",
            "/F",
            "/SC",
            "DAILY",
            "/ST",
            time_hhmm.trim(),
            "/TN",
            TASK_NAME,
            "/TR",
            &tr,
        ])
        .output()
        .map_err(|e| format!("could not run schtasks: {e}"))?;

    if out.status.success() {
        Ok(format!("Scheduled daily cleanup at {}", time_hhmm.trim()))
    } else {
        let msg = String::from_utf8_lossy(&out.stderr)
            .lines()
            .chain(String::from_utf8_lossy(&out.stdout).lines())
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("schtasks /Create failed")
            .to_string();
        Err(msg)
    }
}

/// Remove the `cleanr-daily` Windows Scheduled Task.
pub fn disable_schedule() -> Result<String, String> {
    let out = silent_cmd("schtasks")
        .args(["/Delete", "/TN", TASK_NAME, "/F"])
        .output()
        .map_err(|e| format!("could not run schtasks: {e}"))?;

    if out.status.success() {
        Ok("Daily cleanup schedule removed".to_string())
    } else {
        let msg = String::from_utf8_lossy(&out.stderr)
            .lines()
            .chain(String::from_utf8_lossy(&out.stdout).lines())
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("schtasks /Delete failed")
            .to_string();
        Err(msg)
    }
}
