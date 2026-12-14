use serde_json::Value;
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

#[derive(Clone, Debug)]
pub struct DockerImage {
    pub id: String,
    pub repo_tag: String,
    pub size_str: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct DockerVolume {
    pub name: String,
    pub driver: String,
}

#[derive(Clone, Debug, Default)]
pub struct DockerReport {
    pub available: bool,
    pub build_cache_reclaimable: u64,
    pub build_cache_str: String,
    pub images: Vec<DockerImage>,
    pub volumes: Vec<DockerVolume>,
}

/// Parse Docker human sizes like "1.42GB", "320MB", "12.5kB", "0B".
fn parse_docker_size(s: &str) -> u64 {
    let s = s.trim();
    let num_end = s
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(s.len());
    let Ok(val) = s[..num_end].parse::<f64>() else {
        return 0;
    };
    let unit = s[num_end..].trim().to_uppercase();
    let mult: f64 = match unit.as_str() {
        "TB" => 1_000_000_000_000.0,
        "GB" => 1_000_000_000.0,
        "MB" => 1_000_000.0,
        "KB" => 1_000.0,
        _ => 1.0,
    };
    (val * mult) as u64
}

/// Inspect Docker build cache, images, and volumes.
pub fn scan_docker() -> DockerReport {
    let Ok(df_out) = silent_cmd("docker")
        .args(["system", "df", "--format", "{{json .}}"])
        .output()
    else {
        return DockerReport::default();
    };
    if !df_out.status.success() {
        return DockerReport::default();
    }

    let mut report = DockerReport {
        available: true,
        ..Default::default()
    };

    for line in String::from_utf8_lossy(&df_out.stdout).lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v.get("Type").and_then(Value::as_str) == Some("Build Cache") {
            let rec = v
                .get("Reclaimable")
                .and_then(Value::as_str)
                .unwrap_or("0B");
            let size_part = rec.split_whitespace().next().unwrap_or("0B");
            report.build_cache_reclaimable = parse_docker_size(size_part);
            report.build_cache_str = rec.to_string();
        }
    }

    if let Ok(img_out) = silent_cmd("docker")
        .args(["images", "--format", "{{.ID}}\t{{.Repository}}:{{.Tag}}\t{{.Size}}"])
        .output()
    {
        if img_out.status.success() {
            for line in String::from_utf8_lossy(&img_out.stdout).lines() {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() < 3 {
                    continue;
                }
                let size_bytes = parse_docker_size(parts[2]);
                report.images.push(DockerImage {
                    id: parts[0].to_string(),
                    repo_tag: parts[1].to_string(),
                    size_str: parts[2].to_string(),
                    size_bytes,
                });
            }
        }
    }
    report
        .images
        .sort_by_key(|i| std::cmp::Reverse(i.size_bytes));

    if let Ok(vol_out) = silent_cmd("docker")
        .args(["volume", "ls", "--format", "{{.Name}}\t{{.Driver}}"])
        .output()
    {
        if vol_out.status.success() {
            for line in String::from_utf8_lossy(&vol_out.stdout).lines() {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() < 2 {
                    continue;
                }
                report.volumes.push(DockerVolume {
                    name: parts[0].to_string(),
                    driver: parts[1].to_string(),
                });
            }
        }
    }

    report
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn prune_build_cache() -> Result<String, String> {
    let out = silent_cmd("docker")
        .args(["builder", "prune", "-f"])
        .output()
        .map_err(|e| format!("could not run docker: {e}"))?;
    if out.status.success() {
        let last = String::from_utf8_lossy(&out.stdout)
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("Build cache pruned")
            .trim()
            .to_string();
        Ok(last)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn remove_image(id: &str) -> Result<(), String> {
    let out = silent_cmd("docker")
        .args(["rmi", id])
        .output()
        .map_err(|e| format!("could not run docker: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn remove_volume(name: &str) -> Result<(), String> {
    let out = silent_cmd("docker")
        .args(["volume", "rm", name])
        .output()
        .map_err(|e| format!("could not run docker: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_docker_sizes() {
        assert_eq!(parse_docker_size("1.5GB"), 1_500_000_000);
        assert_eq!(parse_docker_size("250MB"), 250_000_000);
        assert_eq!(parse_docker_size("0B"), 0);
    }
}
