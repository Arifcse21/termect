use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub fn config_dir() -> PathBuf {
    if let Some(p) = env_dir("TERMECT_CONFIG_DIR") {
        return p;
    }
    dirs::config_dir()
        .unwrap_or_else(|| home().join(".config"))
        .join("termect")
}

pub fn data_dir() -> PathBuf {
    if let Some(p) = env_dir("TERMECT_DATA_DIR") {
        return p;
    }
    dirs::data_dir()
        .unwrap_or_else(|| home().join(".local/share"))
        .join("termect")
}

pub fn cache_dir() -> PathBuf {
    if let Some(p) = env_dir("TERMECT_CACHE_DIR") {
        return p;
    }
    dirs::cache_dir()
        .unwrap_or_else(|| home().join(".cache"))
        .join("termect")
}

pub fn ensure_dir(p: &Path) {
    let _ = std::fs::create_dir_all(p);
}

pub fn expand_tilde(s: &str) -> PathBuf {
    if s == "~" {
        return home();
    }
    if let Some(rest) = s.strip_prefix("~/") {
        return home().join(rest);
    }
    PathBuf::from(s)
}

pub fn random_id() -> String {
    use rand::Rng;
    format!("{:016x}", rand::thread_rng().gen::<u64>())
}

pub fn hash_id(s: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}

pub fn sanitize_filename(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn which(prog: &str) -> Option<PathBuf> {
    if prog.contains('/') {
        let p = expand_tilde(prog);
        return p.is_file().then_some(p);
    }
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .map(|d| d.join(prog))
        .find(|p| p.is_file())
}

pub fn has(prog: &str) -> bool {
    which(prog).is_some()
}

pub fn human_bytes(n: u64) -> String {
    const UNITS: [&str; 6] = ["B", "K", "M", "G", "T", "P"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{n}B")
    } else {
        format!("{v:.1}{}", UNITS[i])
    }
}

pub fn human_age(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86400)
    }
}

pub fn human_duration(d: Duration) -> String {
    let secs = d.as_secs();
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m{:02}s", secs / 60, secs % 60)
    } else {
        format!("{}h{:02}m", secs / 3600, (secs % 3600) / 60)
    }
}

/// Truncate to a maximum display width, appending an ellipsis when needed.
pub fn truncate(s: &str, max: usize) -> String {
    use unicode_width::UnicodeWidthChar;
    if max == 0 {
        return String::new();
    }
    let mut width = 0usize;
    let mut out = String::new();
    for c in s.chars() {
        let w = c.width().unwrap_or(0);
        if width + w > max {
            break;
        }
        out.push(c);
        width += w;
    }
    if out.chars().count() < s.chars().count() && max > 1 {
        while !out.is_empty() {
            let last = out.pop().unwrap();
            width -= last.width().unwrap_or(0);
            if width + 1 <= max {
                out.push('…');
                break;
            }
        }
    }
    out
}

/// Pad to a display width (truncating when necessary).
pub fn pad(s: &str, width: usize) -> String {
    let t = truncate(s, width);
    let w: usize = t.chars().map(|c| unicode_width::UnicodeWidthChar::width(c).unwrap_or(0)).sum();
    let mut out = t;
    if w < width {
        out.push_str(&" ".repeat(width - w));
    }
    out
}

/// Copy text through OSC 52 so it works over SSH and inside any terminal.
pub fn osc52_copy(text: &str) {
    use base64::Engine;
    use std::io::Write;
    let encoded = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b]52;c;{encoded}\x07");
    let _ = out.flush();
}

fn clipboard_write_candidates() -> Vec<(&'static str, Vec<&'static str>)> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY")
        .map(|v| !v.is_empty())
        .unwrap_or(false);
    let x11 = std::env::var_os("DISPLAY")
        .map(|v| !v.is_empty())
        .unwrap_or(false);
    let mut candidates = Vec::new();
    if wayland {
        candidates.push(("wl-copy", vec![]));
    }
    if x11 {
        candidates.push(("xclip", vec!["-selection", "clipboard", "-in"]));
        candidates.push(("xsel", vec!["--clipboard", "--input"]));
    }
    candidates
}

fn clipboard_read_candidates() -> Vec<(&'static str, Vec<&'static str>)> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY")
        .map(|v| !v.is_empty())
        .unwrap_or(false);
    let x11 = std::env::var_os("DISPLAY")
        .map(|v| !v.is_empty())
        .unwrap_or(false);
    let mut candidates = Vec::new();
    if wayland {
        candidates.push(("wl-paste", vec!["--no-newline"]));
    }
    if x11 {
        candidates.push(("xclip", vec!["-selection", "clipboard", "-o"]));
        candidates.push(("xsel", vec!["--clipboard", "--output"]));
    }
    candidates
}

fn write_clipboard_tool(prog: &str, args: &[&str], text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new(prog)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{prog}: {e}"))?;
    let write_err = child
        .stdin
        .take()
        .and_then(|mut stdin| stdin.write_all(text.as_bytes()).err());
    let status = child.wait().map_err(|e| format!("{prog}: {e}"))?;
    if let Some(e) = write_err {
        return Err(format!("{prog}: {e}"));
    }
    if status.success() {
        Ok(())
    } else {
        Err(format!("{prog} exited with {status}"))
    }
}

fn read_clipboard_tool(prog: &str, args: &[&str]) -> Result<String, String> {
    use std::process::{Command, Stdio};
    let output = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("{prog}: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let msg = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if msg.is_empty() {
            format!("{prog} exited with {}", output.status)
        } else {
            msg
        })
    }
}

/// Copy text to the system clipboard through wl-copy/xclip/xsel, falling back
/// to OSC 52 when no native clipboard tool is available. Returns the backend.
pub fn clipboard_copy(text: &str) -> &'static str {
    for (prog, args) in clipboard_write_candidates() {
        if which(prog).is_none() {
            continue;
        }
        if write_clipboard_tool(prog, &args, text).is_ok() {
            return prog;
        }
    }
    osc52_copy(text);
    "OSC 52"
}

/// Read text from the system clipboard through wl-paste/xclip/xsel.
pub fn clipboard_paste() -> Result<String, String> {
    let candidates = clipboard_read_candidates();
    if candidates.is_empty() {
        return Err("Cannot paste: no graphical display clipboard available".into());
    }
    let mut found_tool = false;
    let mut errors = Vec::new();
    for (prog, args) in candidates {
        if which(prog).is_none() {
            continue;
        }
        found_tool = true;
        match read_clipboard_tool(prog, &args) {
            Ok(text) => return Ok(text),
            Err(e) => errors.push(e),
        }
    }
    if !found_tool {
        Err("Cannot paste: install `wl-clipboard` (Wayland) or `xclip`/`xsel` (X11)".into())
    } else {
        Err(format!("Cannot read clipboard: {}", errors.join("; ")))
    }
}

/// Read system load average (1 minute).
pub fn load_avg() -> f32 {
    std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse().ok())
        .unwrap_or(0.0)
}

/// Read used / total memory in bytes.
pub fn memory_usage() -> Option<(u64, u64)> {
    let s = std::fs::read_to_string("/proc/meminfo").ok()?;
    let mut total = 0u64;
    let mut avail = 0u64;
    for line in s.lines() {
        if let Some(v) = line.strip_prefix("MemTotal:") {
            total = v.split_whitespace().next()?.parse::<u64>().ok()? * 1024;
        } else if let Some(v) = line.strip_prefix("MemAvailable:") {
            avail = v.split_whitespace().next()?.parse::<u64>().ok()? * 1024;
        }
    }
    (total > 0).then_some((total.saturating_sub(avail), total))
}

pub fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|s| s.trim().to_string())
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "localhost".into())
}

pub fn username() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_else(|_| "user".into())
}

pub fn shell() -> String {
    std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into())
}

pub fn now_hms() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

pub fn now_stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

pub fn now_epoch() -> i64 {
    chrono::Local::now().timestamp()
}

/// Very small JSON-file helper used for stores.
pub fn read_to_string(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok()
}

pub fn write_secure(p: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = p.with_extension(format!("tmp.{}", std::process::id()));
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
        }
        f.write_all(data)?;
        f.flush()?;
    }
    std::fs::rename(&tmp, p)
}
