use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::theme::Theme;
use crate::util;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SessionKind {
    #[default]
    Ssh,
    Local,
    Sftp,
    Telnet,
    Rdp,
    Vnc,
    Serial,
    S3,
}

impl SessionKind {
    pub const ALL: [SessionKind; 8] = [
        SessionKind::Ssh,
        SessionKind::Local,
        SessionKind::Sftp,
        SessionKind::Telnet,
        SessionKind::Rdp,
        SessionKind::Vnc,
        SessionKind::Serial,
        SessionKind::S3,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SessionKind::Ssh => "SSH",
            SessionKind::Local => "Local",
            SessionKind::Sftp => "SFTP",
            SessionKind::Telnet => "Telnet",
            SessionKind::Rdp => "RDP",
            SessionKind::Vnc => "VNC",
            SessionKind::Serial => "Serial",
            SessionKind::S3 => "S3",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            SessionKind::Ssh => "ssh",
            SessionKind::Local => ">_",
            SessionKind::Sftp => "ftp",
            SessionKind::Telnet => "tel",
            SessionKind::Rdp => "rdp",
            SessionKind::Vnc => "vnc",
            SessionKind::Serial => "ser",
            SessionKind::S3 => "s3",
        }
    }

    pub fn color(self, theme: &Theme) -> ratatui::style::Color {
        match self {
            SessionKind::Ssh | SessionKind::Sftp => theme.ssh,
            SessionKind::Local => theme.local,
            SessionKind::S3 => theme.info,
            _ => theme.tool,
        }
    }

    pub fn needs_host(self) -> bool {
        !matches!(self, SessionKind::Local | SessionKind::S3)
    }

    /// RDP and VNC launch external GUI clients rather than opening an app tab.
    pub fn launches_externally(self) -> bool {
        matches!(self, SessionKind::Rdp | SessionKind::Vnc)
    }

    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            SessionKind::Ssh | SessionKind::Local | SessionKind::Sftp | SessionKind::Telnet | SessionKind::Serial
        )
    }

    pub fn from_label(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "local" => SessionKind::Local,
            "sftp" => SessionKind::Sftp,
            "telnet" => SessionKind::Telnet,
            "rdp" => SessionKind::Rdp,
            "vnc" => SessionKind::Vnc,
            "serial" => SessionKind::Serial,
            "s3" | "aws" => SessionKind::S3,
            _ => SessionKind::Ssh,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AuthMethod {
    #[default]
    Agent,
    Key,
    Password,
    KeyboardInteractive,
    None,
}

impl AuthMethod {
    pub const ALL: [AuthMethod; 5] = [
        AuthMethod::Agent,
        AuthMethod::Key,
        AuthMethod::Password,
        AuthMethod::KeyboardInteractive,
        AuthMethod::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AuthMethod::Agent => "agent",
            AuthMethod::Key => "key",
            AuthMethod::Password => "password",
            AuthMethod::KeyboardInteractive => "keyboard-interactive",
            AuthMethod::None => "none",
        }
    }

    pub fn from_label(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "key" => AuthMethod::Key,
            "password" => AuthMethod::Password,
            "keyboard-interactive" => AuthMethod::KeyboardInteractive,
            "none" => AuthMethod::None,
            _ => AuthMethod::Agent,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub id: String,
    pub name: String,
    pub group: String,
    pub kind: SessionKind,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub auth: AuthMethod,
    pub key_path: String,
    /// Name of the entry in the encrypted vault holding this session's password.
    pub password_key: String,
    pub proxy_jump: String,
    pub x11: bool,
    pub compression: bool,
    pub keepalive: u32,
    pub extra_args: String,
    pub startup: String,
    pub local_cwd: String,
    pub serial_baud: u32,
    pub color: String,
    pub note: String,
    pub s3_endpoint: String,
    pub s3_region: String,
    pub s3_profile: String,
    pub s3_access_key: String,
    pub s3_bucket: String,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            group: String::new(),
            kind: SessionKind::Ssh,
            host: String::new(),
            port: 22,
            user: String::new(),
            auth: AuthMethod::Agent,
            key_path: String::new(),
            password_key: String::new(),
            proxy_jump: String::new(),
            x11: true,
            compression: true,
            keepalive: 30,
            extra_args: String::new(),
            startup: String::new(),
            local_cwd: String::new(),
            serial_baud: 115_200,
            color: String::new(),
            note: String::new(),
            s3_endpoint: String::new(),
            s3_region: String::new(),
            s3_profile: String::new(),
            s3_access_key: String::new(),
            s3_bucket: String::new(),
        }
    }
}

/// Host/IP only, for display: strips any `user@` prefix and IPv6 brackets.
/// Usernames are never shown outside the edit forms; the stored user is
/// still used for the actual connection.
pub fn host_only_display(host: &str) -> String {
    let h = host.trim();
    let h = h.rsplit('@').next().unwrap_or(h).trim();
    h.trim_start_matches('[').trim_end_matches(']').to_string()
}

impl Session {
    /// Host/IP portion of this session, for display (no username).
    pub fn host_display(&self) -> String {
        host_only_display(&self.host)
    }

    pub fn new_local() -> Self {
        Self {
            name: "Local shell".into(),
            kind: SessionKind::Local,
            local_cwd: util::home().to_string_lossy().to_string(),
            port: 0,
            ..Default::default()
        }
    }

    pub fn target(&self) -> String {
        if self.kind == SessionKind::Local {
            return "local".into();
        }
        if self.user.is_empty() || self.host.contains('@') {
            return self.host.clone();
        }
        let host = if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{0}]", self.host)
        } else {
            self.host.clone()
        };
        format!("{}@{}", self.user, host)
    }

    /// Default TCP port for a session kind (0 when not applicable).
    pub fn default_port(kind: SessionKind) -> u16 {
        match kind {
            SessionKind::Ssh | SessionKind::Sftp => 22,
            SessionKind::Telnet => 23,
            SessionKind::Rdp => 3389,
            SessionKind::Vnc => 5900,
            _ => 0,
        }
    }

    pub fn effective_port(&self) -> u16 {
        if self.port == 0 {
            Self::default_port(self.kind)
        } else {
            self.port
        }
    }

    pub fn summary(&self) -> String {
        match self.kind {
            SessionKind::Local => {
                let cwd = if self.local_cwd.is_empty() {
                    util::home().to_string_lossy().to_string()
                } else {
                    self.local_cwd.clone()
                };
                cwd
            }
            SessionKind::Serial => format!(
                "{} @ {}",
                if self.host.is_empty() { "/dev/ttyUSB0" } else { &self.host },
                self.serial_baud
            ),
            SessionKind::S3 => {
                let mut parts: Vec<String> = Vec::new();
                let bucket = self.s3_bucket.trim().trim_matches('/');
                if !bucket.is_empty() {
                    parts.push(format!("s3://{bucket}"));
                } else if !self.s3_endpoint.trim().is_empty() {
                    parts.push(self.s3_endpoint.trim().trim_end_matches('/').to_string());
                } else if !self.s3_profile.trim().is_empty() {
                    parts.push(format!("profile {}", self.s3_profile.trim()));
                } else if !self.s3_access_key.trim().is_empty() {
                    parts.push("access key".into());
                } else {
                    parts.push("AWS S3".into());
                }
                if !self.s3_region.trim().is_empty() {
                    parts.push(self.s3_region.trim().to_string());
                }
                parts.join(" · ")
            }
            SessionKind::Ssh | SessionKind::Sftp => {
                // Display only the server IP/host — never the username
                // (it stays visible in the session edit form only).
                let base = self.host_display();
                if self.effective_port() == 22 {
                    base
                } else if base.contains(':') {
                    format!("[{}]:{}", base, self.effective_port())
                } else {
                    format!("{}:{}", base, self.effective_port())
                }
            }
            _ => {
                let base = self.host_display();
                if base.contains(':') {
                    format!("[{}]:{}", base, self.effective_port())
                } else {
                    format!("{}:{}", base, self.effective_port())
                }
            }
        }
    }

    pub fn display_name(&self) -> String {
        if self.name.is_empty() {
            self.summary()
        } else {
            self.name.clone()
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("Name is required".into());
        }
        if self.kind == SessionKind::Serial {
            if self.host.trim().is_empty() {
                return Err("Serial device is required (e.g. /dev/ttyUSB0)".into());
            }
        } else if self.kind.needs_host() && self.host.trim().is_empty() {
            return Err("Host is required".into());
        }
        if self.kind == SessionKind::Ssh || self.kind == SessionKind::Sftp {
            if self.auth == AuthMethod::Key && self.key_path.trim().is_empty() {
                return Err("Key path is required for key authentication".into());
            }
        }
        if self.kind == SessionKind::S3
            && self.auth == AuthMethod::Password
            && self.s3_access_key.trim().is_empty()
        {
            return Err("S3 access key ID is required for password auth".into());
        }
        if let Ok(port) = self.port.to_string().parse::<u32>() {
            let _ = port;
        }
        Ok(())
    }

    pub fn vault_password_key(&self) -> String {
        if self.password_key.trim().is_empty() {
            self.name.clone()
        } else {
            self.password_key.clone()
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SessionFile {
    #[serde(default)]
    pub session: Vec<Session>,
}

#[derive(Clone, Debug)]
pub struct SessionStore {
    pub sessions: Vec<Session>,
    pub path: PathBuf,
}

impl SessionStore {
    pub fn path() -> PathBuf {
        util::config_dir().join("sessions.toml")
    }

    pub fn load() -> Self {
        let path = Self::path();
        let mut store = match std::fs::read_to_string(&path) {
            Ok(s) => match toml::from_str::<SessionFile>(&s) {
                Ok(f) => Self {
                    sessions: f.session,
                    path,
                },
                Err(_) => Self {
                    sessions: Vec::new(),
                    path,
                },
            },
            Err(_) => Self {
                sessions: Vec::new(),
                path,
            },
        };
        let mut changed = false;
        for s in &mut store.sessions {
            if s.id.is_empty() {
                s.id = util::random_id();
                changed = true;
            }
            if s.kind == SessionKind::Local && s.local_cwd.is_empty() {
                s.local_cwd = util::home().to_string_lossy().to_string();
                changed = true;
            }
        }
        if store.sessions.is_empty() {
            store.sessions.push(Session::new_local());
            changed = true;
        }
        if changed {
            let _ = store.save();
        }
        store
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let file = SessionFile {
            session: self.sessions.clone(),
        };
        let s = toml::to_string_pretty(&file)?;
        util::write_secure(&self.path, s.as_bytes())?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&Session> {
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    pub fn add(&mut self, mut s: Session) -> String {
        if s.id.is_empty() {
            s.id = util::random_id();
        }
        let id = s.id.clone();
        self.sessions.push(s);
        let _ = self.save();
        id
    }

    pub fn update(&mut self, mut s: Session) -> anyhow::Result<String> {
        // Never let a blank id match an existing blank-id entry: that would
        // overwrite a previously saved session instead of adding a new one.
        if s.id.is_empty() {
            s.id = util::random_id();
        }
        let id = s.id.clone();
        if let Some(existing) = self.get_mut(&id) {
            *existing = s;
        } else {
            self.sessions.push(s);
        }
        self.save()?;
        Ok(id)
    }

    pub fn remove(&mut self, id: &str) -> anyhow::Result<()> {
        self.sessions.retain(|s| s.id != id);
        self.save()
    }

    pub fn groups(&self) -> Vec<String> {
        let mut groups: Vec<String> = self
            .sessions
            .iter()
            .map(|s| s.group.clone())
            .filter(|g| !g.is_empty())
            .collect();
        groups.sort();
        groups.dedup();
        groups
    }

    pub fn name_exists(&self, name: &str, except_id: &str) -> bool {
        self.sessions
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(name) && s.id != except_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_only_display_strips_user_and_brackets() {
        assert_eq!(host_only_display("arif@192.168.1.100"), "192.168.1.100");
        assert_eq!(host_only_display("[2001:db8::1]"), "2001:db8::1");
        assert_eq!(host_only_display("example.com"), "example.com");
    }

    #[test]
    fn ssh_summary_shows_ip_only_never_username() {
        let s = Session {
            name: "prod".into(),
            kind: SessionKind::Ssh,
            host: "192.168.1.100".into(),
            port: 22,
            user: "arif".into(),
            ..Default::default()
        };
        assert_eq!(s.summary(), "192.168.1.100");
        assert!(!s.summary().contains("arif"));

        let s2 = Session {
            port: 2222,
            ..s.clone()
        };
        assert_eq!(s2.summary(), "192.168.1.100:2222");

        // The connection target still carries the username for ssh itself.
        assert_eq!(s.target(), "arif@192.168.1.100");
    }
}
