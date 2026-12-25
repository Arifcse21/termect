use std::path::PathBuf;
use std::process::{Command, Stdio};

use zeroize::Zeroizing;

use crate::config::Config;
use crate::session::{AuthMethod, Session, SessionKind};
use crate::util;

/// Everything needed to open an SSH/SFTP connection.
#[derive(Clone, Default)]
pub struct SshSpec {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub key_path: String,
    pub proxy_jump: String,
    pub x11: bool,
    pub compression: bool,
    pub keepalive: u32,
    pub extra_args: Vec<String>,
    pub startup: String,
    pub password: Option<Zeroizing<String>>,
}

impl std::fmt::Debug for SshSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshSpec")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("has_password", &self.password.is_some())
            .finish()
    }
}

impl SshSpec {
    pub fn target(&self) -> String {
        if self.user.is_empty() || self.host.contains('@') {
            return self.host.clone();
        }
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("{}@[{}]", self.user, self.host)
        } else {
            format!("{}@{}", self.user, self.host)
        }
    }

    pub fn display(&self) -> String {
        let t = self.target();
        if self.port == 22 || self.port == 0 {
            t
        } else {
            format!("{t}:{}", self.port)
        }
    }

    pub fn effective_port(&self) -> u16 {
        if self.port == 0 {
            22
        } else {
            self.port
        }
    }
}

pub fn spec_from_session(session: &Session, password: Option<String>) -> SshSpec {
    SshSpec {
        host: session.host.clone(),
        port: session.effective_port(),
        user: session.user.clone(),
        key_path: session.key_path.clone(),
        proxy_jump: session.proxy_jump.clone(),
        x11: session.x11,
        compression: session.compression,
        keepalive: session.keepalive,
        extra_args: shell_words::split(&session.extra_args).unwrap_or_default(),
        startup: session.startup.clone(),
        password: password.map(Zeroizing::new),
    }
}

pub fn control_path(spec: &SshSpec) -> PathBuf {
    let who = if spec.user.is_empty() {
        spec.host.clone()
    } else {
        format!("{}@{}", spec.user, spec.host)
    };
    let key = format!("{}:{}", who, spec.effective_port());
    let name = format!("{}-{}", util::sanitize_filename(&who), util::hash_id(&key));
    util::cache_dir().join("cm").join(name)
}

fn ssh_exe() -> String {
    std::env::var("TERMECT_SSH").unwrap_or_else(|_| "ssh".to_string())
}

/// Options that make independent `ssh`/`sftp`/`scp` invocations share one
/// authenticated connection (ControlMaster), so the file browser and tunnels
/// never prompt for credentials separately.
pub fn control_args(spec: &SshSpec, cfg: &Config) -> Vec<String> {
    if !cfg.ssh.control_master {
        return Vec::new();
    }
    let cp = control_path(spec);
    util::ensure_dir(cp.parent().unwrap_or(&cp));
    vec![
        "-o".into(),
        "ControlMaster=auto".into(),
        "-o".into(),
        format!("ControlPath={}", cp.display()),
        "-o".into(),
        format!("ControlPersist={}", cfg.ssh.control_persist),
    ]
}

pub fn base_ssh_args(spec: &SshSpec, cfg: &Config) -> Vec<String> {
    base_ssh_args_impl(spec, cfg, true)
}

/// Like [`base_ssh_args`] but without ControlMaster multiplexing. Long-lived
/// helpers such as port-forwarding tunnels must own their own connection:
/// multiplexed `ssh -N -L` exits as soon as it hands the forward to the master.
pub fn tunnel_ssh_args(spec: &SshSpec, cfg: &Config) -> Vec<String> {
    base_ssh_args_impl(spec, cfg, false)
}

fn base_ssh_args_impl(spec: &SshSpec, cfg: &Config, control: bool) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    if spec.effective_port() != 22 {
        args.push("-p".into());
        args.push(spec.effective_port().to_string());
    }
    if !spec.key_path.trim().is_empty() {
        args.push("-i".into());
        args.push(util::expand_tilde(spec.key_path.trim()).display().to_string());
    }
    if !spec.proxy_jump.trim().is_empty() {
        args.push("-J".into());
        args.push(spec.proxy_jump.trim().to_string());
    }
    if spec.x11 {
        // -X enables untrusted X11 forwarding; -Y would be trusted forwarding.
        args.push("-X".into());
    }
    if spec.compression {
        args.push("-C".into());
    }
    if cfg.ssh.connect_timeout > 0 {
        args.push("-o".into());
        args.push(format!("ConnectTimeout={}", cfg.ssh.connect_timeout));
    }
    if spec.keepalive > 0 {
        args.push("-o".into());
        args.push(format!("ServerAliveInterval={}", spec.keepalive));
        args.push("-o".into());
        args.push("ServerAliveCountMax=3".into());
    }
    if control {
        args.extend(control_args(spec, cfg));
    }
    for extra in &cfg.ssh.extra_args {
        args.push(extra.clone());
    }
    for extra in &spec.extra_args {
        args.push(extra.clone());
    }
    args
}

/// Full argv for an interactive SSH session or a remote command.
pub fn ssh_argv(spec: &SshSpec, cfg: &Config, tty: bool, remote_command: Option<&str>) -> Vec<String> {
    let mut args = vec![ssh_exe()];
    if tty {
        args.push("-tt".into());
    }
    args.extend(base_ssh_args(spec, cfg));
    args.push(spec.target());
    if let Some(cmd) = remote_command {
        if !cmd.trim().is_empty() {
            args.push(cmd.to_string());
        }
    }
    args
}

/// Full argv for a short-lived non-interactive remote command (such as the
/// server stats poll). It shares the ControlMaster connection when available
/// and fails fast instead of prompting when there is no stored password.
pub fn remote_command_argv(spec: &SshSpec, cfg: &Config, remote_command: &str) -> Vec<String> {
    let mut args = vec![ssh_exe()];
    args.extend(base_ssh_args(spec, cfg));
    if spec.password.is_none() {
        args.push("-o".into());
        args.push("BatchMode=yes".into());
    }
    args.push(spec.target());
    args.push(remote_command.to_string());
    args
}

/// argv for the batch-mode `sftp` client used by the file browser.
pub fn sftp_argv(spec: &SshSpec, cfg: &Config) -> Vec<String> {
    sftp_argv_with(spec, cfg, true, true, true)
}

/// argv for a progress-capable sftp transfer (no -q so the caller can run the
/// client on a pty with OpenSSH's default progress meter left enabled).
///
/// Transfers intentionally open their own connection instead of using the
/// ControlMaster: when a multiplexed sftp client's `ssh` child is killed, the
/// long-lived master can retain the pty slave fd and the remote channel, which
/// keeps a cancelled transfer from shutting down. A private connection ensures
/// killing the transfer group also closes the pty and remote subsystem.
///
/// Interactive mode (no `-b`) is required here: `sftp -b` forces
/// `BatchMode=yes` on its ssh child, which disables password authentication
/// entirely — so the vault password could never be used and transfers failed
/// with "Permission denied (publickey,...)". Interactive sftp still reads
/// commands from stdin; the caller detects failures from the output (and
/// verifies the transferred size) instead of relying on the exit code.
pub fn sftp_transfer_argv(spec: &SshSpec, cfg: &Config) -> Vec<String> {
    sftp_argv_with(spec, cfg, false, false, false)
}

/// Like [`sftp_transfer_argv`] but multiplexed over the existing
/// ControlMaster connection. Used for transfers when no vault password is
/// available for a fresh connection but the interactive session already
/// established (and authenticated) the master.
pub fn sftp_master_transfer_argv(spec: &SshSpec, cfg: &Config) -> Vec<String> {
    sftp_argv_with(spec, cfg, false, true, false)
}

fn sftp_argv_with(
    spec: &SshSpec,
    cfg: &Config,
    quiet: bool,
    control: bool,
    batch: bool,
) -> Vec<String> {
    let mut args = vec!["sftp".to_string()];
    if quiet {
        args.push("-q".into());
    }
    if batch {
        args.extend(["-b".into(), "-".into()]);
    }
    args.extend(["-P".into(), spec.effective_port().to_string()]);
    if !spec.key_path.trim().is_empty() {
        args.push("-i".into());
        args.push(util::expand_tilde(spec.key_path.trim()).display().to_string());
    }
    if !spec.proxy_jump.trim().is_empty() {
        args.push("-J".into());
        args.push(spec.proxy_jump.trim().to_string());
    }
    if control {
        args.extend(control_args(spec, cfg));
    } else {
        args.push("-o".into());
        args.push("ControlMaster=no".into());
        args.push("-o".into());
        args.push("ControlPath=none".into());
    }
    if spec.password.is_none() {
        // Fail fast rather than hanging on a prompt nobody can see.
        args.push("-o".into());
        args.push("BatchMode=yes".into());
    }
    for extra in &cfg.ssh.extra_args {
        args.push(extra.clone());
    }
    for extra in &spec.extra_args {
        args.push(extra.clone());
    }
    args.push(spec.target());
    args
}

/// Environment that lets OpenSSH fetch a stored password through our
/// `--askpass` helper instead of prompting on the terminal.
pub fn askpass_env(spec: &SshSpec) -> Vec<(String, String)> {
    let Some(pw) = &spec.password else {
        return Vec::new();
    };
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "termect".into());
    vec![
        ("SSH_ASKPASS".into(), exe),
        ("SSH_ASKPASS_REQUIRE".into(), "force".into()),
        (
            "DISPLAY".into(),
            std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into()),
        ),
        ("TERMECT_ASKPASS_SECRET".into(), pw.as_str().to_string()),
    ]
}

/// Apply environment shared by every spawned ssh/sftp/scp child.
pub fn apply_ssh_command_env(cmd: &mut Command, spec: &SshSpec) {
    for key in ["SSH_ASKPASS", "SSH_ASKPASS_REQUIRE", "TERMECT_ASKPASS_SECRET"] {
        cmd.env_remove(key);
    }
    for (k, v) in askpass_env(spec) {
        cmd.env(k, v);
    }
}

pub fn master_alive(spec: &SshSpec, cfg: &Config) -> bool {
    if !cfg.ssh.control_master {
        return false;
    }
    let out = Command::new(ssh_exe())
        .arg("-O")
        .arg("check")
        .arg("-o")
        .arg(format!("ControlPath={}", control_path(spec).display()))
        .arg("-p")
        .arg(spec.effective_port().to_string())
        .arg(spec.target())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    matches!(out, Ok(s) if s.success())
}

/// Ask the shared master connection to shut down.
pub fn stop_master(spec: &SshSpec, cfg: &Config) -> bool {
    if !master_alive(spec, cfg) {
        return false;
    }
    let out = Command::new(ssh_exe())
        .arg("-O")
        .arg("exit")
        .arg("-o")
        .arg(format!("ControlPath={}", control_path(spec).display()))
        .arg("-p")
        .arg(spec.effective_port().to_string())
        .arg(spec.target())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    matches!(out, Ok(s) if s.success())
}

/// Parse `[user@]host[:port]` into (user, host, port).
pub fn parse_target(input: &str) -> (String, String, u16) {
    let s = input.trim();
    let (user, rest) = match s.rsplit_once('@') {
        Some((u, h)) => (u.to_string(), h.to_string()),
        None => (String::new(), s.to_string()),
    };
    if let Some(stripped) = rest.strip_prefix('[') {
        if let Some(end) = stripped.find(']') {
            let host = stripped[..end].to_string();
            let port = stripped[end + 1..]
                .strip_prefix(':')
                .and_then(|p| p.parse().ok())
                .unwrap_or(22);
            return (user, host, port);
        }
    }
    match rest.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') && p.parse::<u16>().is_ok() => {
            (user, h.to_string(), p.parse().unwrap())
        }
        _ => (user, rest, 22),
    }
}

#[derive(Debug, Clone)]
struct RawHost {
    patterns: Vec<String>,
    hostname: Option<String>,
    user: Option<String>,
    port: Option<u16>,
    identity: Option<String>,
    proxy_jump: Option<String>,
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2 && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\''))) {
        v[1..v.len() - 1].to_string()
    } else {
        v.to_string()
    }
}

/// Import concrete `Host` entries from an OpenSSH client config.
pub fn import_ssh_config(path: &std::path::Path) -> Vec<Session> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut blocks: Vec<RawHost> = Vec::new();
    let mut current: Option<RawHost> = None;
    let mut ignoring = false;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Split "Key value", "Key=value" and "Key = value".
        let Some(split_at) = line.find(|c: char| c.is_whitespace() || c == '=') else {
            continue;
        };
        let key = line[..split_at].to_ascii_lowercase();
        let value = unquote(line[split_at..].trim_start_matches(|c: char| c.is_whitespace() || c == '='));
        match key.as_str() {
            "host" => {
                if let Some(b) = current.take() {
                    blocks.push(b);
                }
                let patterns: Vec<String> = value.split_whitespace().map(|s| s.to_string()).collect();
                ignoring = patterns.iter().any(|p| p.starts_with('!'));
                current = Some(RawHost {
                    patterns,
                    hostname: None,
                    user: None,
                    port: None,
                    identity: None,
                    proxy_jump: None,
                });
            }
            "match" => {
                if let Some(b) = current.take() {
                    blocks.push(b);
                }
                ignoring = true;
            }
            _ => {
                if ignoring {
                    continue;
                }
                if let Some(b) = current.as_mut() {
                    match key.as_str() {
                        "hostname" => b.hostname = Some(value),
                        "user" => b.user = Some(value),
                        "port" => b.port = value.parse().ok(),
                        "identityfile" => b.identity = Some(util::expand_tilde(&value).display().to_string()),
                        "proxyjump" => b.proxy_jump = Some(value),
                        _ => {}
                    }
                }
            }
        }
    }
    if let Some(b) = current.take() {
        blocks.push(b);
    }

    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for b in blocks {
        for pat in b.patterns {
            if pat.contains('*') || pat.contains('?') || pat.starts_with('!') {
                continue;
            }
            if !seen.insert(pat.clone()) {
                continue;
            }
            let session = Session {
                id: util::random_id(),
                name: pat.clone(),
                group: "ssh config".into(),
                kind: SessionKind::Ssh,
                host: b.hostname.clone().unwrap_or_else(|| pat.clone()),
                port: b.port.unwrap_or(22),
                user: b.user.clone().unwrap_or_default(),
                auth: if b.identity.is_some() { AuthMethod::Key } else { AuthMethod::Agent },
                key_path: b.identity.clone().unwrap_or_default(),
                proxy_jump: b.proxy_jump.clone().unwrap_or_default(),
                ..Default::default()
            };
            out.push(session);
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_targets() {
        assert_eq!(parse_target("root@example.com:2222"), ("root".into(), "example.com".into(), 2222));
        assert_eq!(parse_target("example.com"), ("".into(), "example.com".into(), 22));
        assert_eq!(parse_target("u@[::1]:2200"), ("u".into(), "::1".into(), 2200));
    }

    #[test]
    fn ssh_config_import() {
        let dir = std::env::temp_dir().join(format!("rx-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("config");
        std::fs::write(
            &p,
            "Host *\n  ServerAliveInterval 30\n\nHost web\n  HostName 10.0.0.5\n  User deploy\n  Port 2222\n  IdentityFile ~/.ssh/id_web\n\nHost db *.internal\n  User postgres\n",
        )
        .unwrap();
        let hosts = import_ssh_config(&p);
        assert_eq!(hosts.len(), 2);
        assert_eq!(hosts[0].name, "db");
        assert_eq!(hosts[0].host, "db");
        assert_eq!(hosts[1].name, "web");
        assert_eq!(hosts[1].host, "10.0.0.5");
        assert_eq!(hosts[1].port, 2222);
        assert_eq!(hosts[1].user, "deploy");
        std::fs::remove_dir_all(&dir).ok();
    }
}
