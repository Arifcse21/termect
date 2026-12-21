use std::ffi::CString;
use std::process::{Command, Stdio};
use std::time::Duration;

use chrono::Timelike;

use crate::config::Config;
use crate::ssh::{self, SshSpec};
use crate::util;

/// How often the active SSH/SFTP tab refreshes its server stats.
pub const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// One sample of the metrics shown on the right side of the status bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemStats {
    pub load: Option<f32>,
    pub mem_used: Option<u64>,
    pub mem_total: Option<u64>,
    pub disk_used: Option<u64>,
    pub disk_total: Option<u64>,
    /// Local time on the sampled host as seconds since midnight.
    pub time_secs: Option<u32>,
}

/// A fetched sample plus the instant it was received, so the server clock can
/// keep ticking between background polls.
#[derive(Clone, Debug)]
pub struct StatsSnapshot {
    pub stats: SystemStats,
    pub fetched_at: std::time::Instant,
}

impl SystemStats {
    pub fn local() -> Self {
        let (mem_used, mem_total) = match util::memory_usage() {
            Some((used, total)) => (Some(used), Some(total)),
            None => (None, None),
        };
        let (disk_used, disk_total) = match root_disk_usage() {
            Some((used, total)) => (Some(used), Some(total)),
            None => (None, None),
        };
        let now = chrono::Local::now();
        Self {
            load: Some(util::load_avg()),
            mem_used,
            mem_total,
            disk_used,
            disk_total,
            time_secs: Some(now.num_seconds_from_midnight()),
        }
    }

    /// Parse the line-oriented output produced by [`remote_stats_command`].
    pub fn parse_remote(text: &str) -> Self {
        let mut stats = Self::default();
        for line in text.lines() {
            let mut fields = line.split_whitespace();
            match fields.next() {
                Some("load") => {
                    stats.load = fields
                        .next()
                        .and_then(|v| v.parse::<f32>().ok())
                        .filter(|v| v.is_finite());
                }
                Some("mem") => {
                    let total_kb = fields.next().and_then(|v| v.parse::<u64>().ok());
                    let avail_kb = fields.next().and_then(|v| v.parse::<u64>().ok());
                    if let (Some(total_kb), Some(avail_kb)) = (total_kb, avail_kb) {
                        if total_kb > 0 {
                            let total = total_kb.saturating_mul(1024);
                            let avail = avail_kb.min(total_kb).saturating_mul(1024);
                            stats.mem_total = Some(total);
                            stats.mem_used = Some(total.saturating_sub(avail));
                        }
                    }
                }
                Some("disk") => {
                    let total_kb = fields.next().and_then(|v| v.parse::<u64>().ok());
                    let used_kb = fields.next().and_then(|v| v.parse::<u64>().ok());
                    if let (Some(total_kb), Some(used_kb)) = (total_kb, used_kb) {
                        if total_kb > 0 {
                            let total = total_kb.saturating_mul(1024);
                            let used = used_kb.min(total_kb).saturating_mul(1024);
                            stats.disk_total = Some(total);
                            stats.disk_used = Some(used);
                        }
                    }
                }
                Some("time") => {
                    stats.time_secs = fields.next().and_then(parse_hms);
                }
                _ => {}
            }
        }
        stats
    }

    /// Render the compact status-bar string. `elapsed` advances the sampled
    /// clock so it stays live between polls.
    pub fn format_right(&self, elapsed: Duration) -> String {
        let load = self
            .load
            .map(|v| format!("{v:.2}"))
            .unwrap_or_else(|| "?".into());
        let ram = format_usage(self.mem_used, self.mem_total);
        let disk = format_usage(self.disk_used, self.disk_total);
        let time = self
            .time_secs
            .map(|secs| {
                let secs = ((secs as u64) + elapsed.as_secs()) % 86_400;
                format_hms(secs as u32)
            })
            .unwrap_or_else(|| "--:--:--".into());
        format!("load {load}  ram {ram}  / {disk}  {time}")
    }
}

fn format_usage(used: Option<u64>, total: Option<u64>) -> String {
    match (used, total) {
        (Some(used), Some(total)) if total > 0 => {
            format!("{}/{}", util::human_bytes(used), util::human_bytes(total))
        }
        _ => "?".into(),
    }
}

fn parse_hms(value: &str) -> Option<u32> {
    let mut parts = value.split(':');
    let h: u32 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let s: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || h > 23 || m > 59 || s > 59 {
        return None;
    }
    Some(h * 3600 + m * 60 + s)
}

fn format_hms(secs: u32) -> String {
    let secs = secs % 86_400;
    format!("{:02}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
}

fn root_disk_usage() -> Option<(u64, u64)> {
    let path = CString::new("/").ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(path.as_ptr(), &mut stat) };
    if rc != 0 {
        return None;
    }
    let block = if stat.f_frsize > 0 {
        stat.f_frsize as u64
    } else {
        stat.f_bsize as u64
    };
    if block == 0 {
        return None;
    }
    let total = (stat.f_blocks as u64).saturating_mul(block);
    let avail = (stat.f_bavail as u64).saturating_mul(block).min(total);
    Some((total.saturating_sub(avail), total))
}

/// POSIX shell script run on the connected server. It uses only standard
/// utilities and `/proc` (Linux); missing values simply produce no line.
fn remote_stats_script() -> &'static str {
    r#"LC_ALL=C; export LC_ALL; awk '{print "load", $1}' /proc/loadavg 2>/dev/null; awk '/^MemTotal:/{t=$2} /^MemAvailable:/{a=$2} /^MemFree:/{f=$2} END{if (a=="") a=f; print "mem", t, a}' /proc/meminfo 2>/dev/null; df -Pk / 2>/dev/null | awk 'NR==2{print "disk", $2, $3}'; date '+time %H:%M:%S' 2>/dev/null"#
}

/// Command passed to the remote login shell for one stats sample.
pub fn remote_stats_command() -> String {
    format!("sh -c '{}'", remote_stats_script().replace('\'', "'\\''"))
}

/// Fetch one sample from the connected server in a short-lived, non-interactive
/// SSH invocation (which reuses the ControlMaster when available).
pub fn fetch_remote(spec: &SshSpec, cfg: &Config) -> Result<SystemStats, String> {
    let command = remote_stats_command();
    let argv = ssh::remote_command_argv(spec, cfg, &command);
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    ssh::apply_ssh_command_env(&mut cmd, spec);
    let output = cmd.output().map_err(|e| format!("cannot run ssh: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("");
        return Err(if detail.is_empty() {
            format!("ssh exited with {}", output.status)
        } else {
            detail.trim().to_string()
        });
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let stats = SystemStats::parse_remote(&text);
    if stats.load.is_none()
        && stats.mem_total.is_none()
        && stats.disk_total.is_none()
        && stats.time_secs.is_none()
    {
        return Err("empty stats response".into());
    }
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_remote_stats_sample() {
        let text = "\
load 0.42
mem 8123456 4061728
disk 104857600 52428800
time 22:44:05
";
        let stats = SystemStats::parse_remote(text);
        assert_eq!(stats.load, Some(0.42));
        assert_eq!(stats.mem_total, Some(8_123_456 * 1024));
        assert_eq!(stats.mem_used, Some((8_123_456 - 4_061_728) * 1024));
        assert_eq!(stats.disk_total, Some(104_857_600 * 1024));
        assert_eq!(stats.disk_used, Some(52_428_800 * 1024));
        assert_eq!(stats.time_secs, Some(22 * 3600 + 44 * 60 + 5));
    }

    #[test]
    fn formats_stats_and_advances_clock() {
        let stats = SystemStats {
            load: Some(1.25),
            mem_used: Some(2 * 1024 * 1024 * 1024),
            mem_total: Some(4 * 1024 * 1024 * 1024),
            disk_used: Some(20 * 1024 * 1024 * 1024),
            disk_total: Some(50 * 1024 * 1024 * 1024),
            time_secs: Some(23 * 3600 + 59 * 60 + 59),
        };
        let text = stats.format_right(Duration::from_secs(2));
        assert_eq!(
            text,
            "load 1.25  ram 2.0G/4.0G  / 20.0G/50.0G  00:00:01"
        );
    }

    #[test]
    fn missing_remote_values_render_placeholders() {
        let stats = SystemStats::parse_remote("load nope\nmem 0 0\ndisk 0 0\ntime 99:99:99\n");
        assert_eq!(
            stats.format_right(Duration::ZERO),
            "load ?  ram ?  / ?  --:--:--"
        );
    }

    #[test]
    fn remote_command_is_wrapped_for_remote_shell() {
        let command = remote_stats_command();
        assert!(command.starts_with("sh -c '"));
        assert!(command.ends_with('\''));
        assert!(command.contains("/proc/loadavg"));
        assert!(command.contains("df -Pk /"));
        assert!(command.contains("time %H:%M:%S"));
    }
}
