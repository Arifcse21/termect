use std::process::{Command, Stdio};

use serde_json::Value;

use crate::util;

/// Version compiled into this binary (without a leading `v`).
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Exact command shown and run in the update tab.
pub const UPDATE_COMMAND: &str = "curl -fsSl termect.arifcse21.com/install | sh";

/// GitHub's latest published release endpoint.
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/Arifcse21/termect/releases/latest";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    /// Current version formatted with a leading `v`, e.g. `v0.1.4`.
    pub current: String,
    /// Latest release version formatted with a leading `v`.
    pub latest: String,
    /// Raw release tag reported by GitHub.
    pub tag: String,
}

/// Directory containing the currently running binary. The installer uses this
/// as `TERMECT_INSTALL_DIR` so an update replaces the existing binary in place.
pub fn current_install_dir() -> Option<String> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(|p| p.display().to_string())
        .filter(|p| !p.is_empty())
}

fn display_version(value: &str) -> String {
    let trimmed = value.trim();
    if let Some(rest) = trimmed.strip_prefix(['v', 'V']) {
        format!("v{rest}")
    } else {
        format!("v{trimmed}")
    }
}

fn parse_version(value: &str) -> Option<Vec<u64>> {
    let trimmed = value.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    if core.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for part in core.split('.') {
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        parts.push(part.parse::<u64>().ok()?);
    }
    Some(parts)
}

/// Return true only when `candidate` is a strictly newer dotted version.
pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    let Some(a) = parse_version(candidate) else {
        return false;
    };
    let Some(b) = parse_version(current) else {
        return false;
    };
    let len = a.len().max(b.len());
    for i in 0..len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

fn parse_latest_tag(body: &str) -> Result<String, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|e| format!("invalid GitHub release response: {e}"))?;
    let tag = value
        .get("tag_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .ok_or_else(|| "GitHub release response has no tag_name".to_string())?;
    Ok(tag.to_string())
}

fn fetch_latest_release_json() -> Result<String, String> {
    let url = std::env::var("TERMECT_UPDATE_API_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| RELEASES_API_URL.to_string());
    let user_agent = format!("termect/{CURRENT_VERSION}");

    if let Some(curl) = util::which("curl") {
        let mut cmd = Command::new(curl);
        cmd.arg("-fsSL")
            .args(["--connect-timeout", "5", "--max-time", "10"])
            .arg("-H")
            .arg("Accept: application/vnd.github+json")
            .arg("-H")
            .arg(format!("User-Agent: {user_agent}"))
            .arg(&url)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let output = cmd.output().map_err(|e| format!("cannot run curl: {e}"))?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "curl failed: {}",
            detail.lines().last().unwrap_or("unknown error").trim()
        ));
    }

    if let Some(wget) = util::which("wget") {
        let mut cmd = Command::new(wget);
        cmd.args(["-q", "-T", "10", "-t", "1", "-O", "-"])
            .arg("--header=Accept: application/vnd.github+json")
            .arg(format!("--header=User-Agent: {user_agent}"))
            .arg(&url)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let output = cmd.output().map_err(|e| format!("cannot run wget: {e}"))?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "wget failed: {}",
            detail.lines().last().unwrap_or("unknown error").trim()
        ));
    }

    Err("curl or wget is required to check for updates".into())
}

/// Ask GitHub for the latest release and return it only if it is newer than
/// this binary.
pub fn check_for_update() -> Result<Option<UpdateInfo>, String> {
    let body = fetch_latest_release_json()?;
    let tag = parse_latest_tag(&body)?;
    if is_newer_version(&tag, CURRENT_VERSION) {
        Ok(Some(UpdateInfo {
            current: display_version(CURRENT_VERSION),
            latest: display_version(&tag),
            tag,
        }))
    } else {
        Ok(None)
    }
}

/// Body text for the startup update modal.
pub fn update_body(info: &UpdateInfo, install_dir: Option<&str>) -> String {
    let location = match install_dir.map(str::trim).filter(|dir| !dir.is_empty()) {
        Some(dir) => format!(
            "The update will replace the current termect binary in:\n  {dir}\nYour config, sessions and vault will be kept."
        ),
        None => "The update will replace the current termect binary. Your config, sessions and vault will be kept.".to_string(),
    };
    format!(
        "A new Termect release is available.\n\nCurrent version: {}\nLatest version:  {}\n\nUpdate now? A new local tab will run:\n  {}\n\n{}",
        info.current, info.latest, UPDATE_COMMAND, location
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer_version("v0.1.5", "0.1.4"));
        assert!(is_newer_version("0.1.10", "0.1.4"));
        assert!(is_newer_version("v0.2", "0.1.9"));
        assert!(is_newer_version("v0.1.4.1", "0.1.4"));
        assert!(!is_newer_version("v0.1.4", "0.1.4"));
        assert!(!is_newer_version("v0.1.3", "0.1.4"));
        assert!(!is_newer_version("not-a-version", "0.1.4"));
    }

    #[test]
    fn parses_github_release_tag() {
        let body = r#"{"tag_name":"v0.1.5","name":"Termect v0.1.5"}"#;
        assert_eq!(parse_latest_tag(body).unwrap(), "v0.1.5");
        assert!(parse_latest_tag("{}").is_err());
        assert!(parse_latest_tag("not json").is_err());
    }

    #[test]
    fn update_body_shows_versions_command_and_install_dir() {
        let info = UpdateInfo {
            current: "v0.1.4".into(),
            latest: "v0.1.5".into(),
            tag: "v0.1.5".into(),
        };
        let body = update_body(&info, Some("/home/user/.local/bin"));
        assert!(body.contains("Current version: v0.1.4"));
        assert!(body.contains("Latest version:  v0.1.5"));
        assert!(body.contains(UPDATE_COMMAND));
        assert!(body.contains("/home/user/.local/bin"));
        assert!(body.contains("Your config, sessions and vault will be kept."));
    }
}
