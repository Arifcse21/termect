use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::session::Session;
use crate::ssh::{self, SshSpec};
use crate::util;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TunnelDirection {
    #[default]
    Local,
    Remote,
    Dynamic,
}

impl TunnelDirection {
    pub const ALL: [TunnelDirection; 3] = [
        TunnelDirection::Local,
        TunnelDirection::Remote,
        TunnelDirection::Dynamic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TunnelDirection::Local => "Local (-L)",
            TunnelDirection::Remote => "Remote (-R)",
            TunnelDirection::Dynamic => "Dynamic SOCKS (-D)",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            TunnelDirection::Local => "-L",
            TunnelDirection::Remote => "-R",
            TunnelDirection::Dynamic => "-D",
        }
    }

    pub fn from_label(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "remote (-r)" | "remote" => TunnelDirection::Remote,
            "dynamic socks (-d)" | "dynamic" | "socks" => TunnelDirection::Dynamic,
            _ => TunnelDirection::Local,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Tunnel {
    pub id: String,
    pub name: String,
    pub session_id: String,
    pub direction: TunnelDirection,
    pub local_port: u16,
    pub remote_host: String,
    pub remote_port: u16,
    pub auto_start: bool,
}

impl Default for Tunnel {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            session_id: String::new(),
            direction: TunnelDirection::Local,
            local_port: 8080,
            remote_host: "localhost".into(),
            remote_port: 80,
            auto_start: false,
        }
    }
}

impl Tunnel {
    pub fn summary(&self) -> String {
        match self.direction {
            TunnelDirection::Local => format!(
                "127.0.0.1:{} -> {}:{}",
                self.local_port, self.remote_host, self.remote_port
            ),
            TunnelDirection::Remote => format!(
                "remote:{} -> {}:{}",
                self.local_port, self.remote_host, self.remote_port
            ),
            TunnelDirection::Dynamic => format!("SOCKS5 on 127.0.0.1:{}", self.local_port),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct TunnelFile {
    #[serde(default)]
    tunnel: Vec<Tunnel>,
}

#[derive(Clone, Debug, Default)]
pub struct TunnelStore {
    pub tunnels: Vec<Tunnel>,
}

impl TunnelStore {
    pub fn path() -> PathBuf {
        util::config_dir().join("tunnels.toml")
    }

    pub fn load() -> Self {
        let mut store = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| toml::from_str::<TunnelFile>(&s).ok())
            .map(|f| Self { tunnels: f.tunnel })
            .unwrap_or_default();
        for t in &mut store.tunnels {
            if t.id.is_empty() {
                t.id = util::random_id();
            }
        }
        store
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let file = TunnelFile {
            tunnel: self.tunnels.clone(),
        };
        let s = toml::to_string_pretty(&file)?;
        util::write_secure(&Self::path(), s.as_bytes())?;
        Ok(())
    }

    pub fn add(&mut self, mut t: Tunnel) -> String {
        if t.id.is_empty() {
            t.id = util::random_id();
        }
        let id = t.id.clone();
        self.tunnels.push(t);
        let _ = self.save();
        id
    }

    pub fn remove(&mut self, id: &str) {
        self.tunnels.retain(|t| t.id != id);
        let _ = self.save();
    }

    pub fn get(&self, id: &str) -> Option<&Tunnel> {
        self.tunnels.iter().find(|t| t.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Tunnel> {
        self.tunnels.iter_mut().find(|t| t.id == id)
    }
}

struct Running {
    child: Child,
    started: Instant,
    log_path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TunnelStatus {
    Stopped,
    Running,
    Failed(String),
}

#[derive(Default)]
pub struct TunnelManager {
    running: HashMap<String, Running>,
    errors: HashMap<String, String>,
}

/// Build the destination part of -L/-R/-D from the tunnel definition.
fn forward_spec(t: &Tunnel) -> String {
    match t.direction {
        TunnelDirection::Local => format!(
            "127.0.0.1:{}:{}:{}",
            t.local_port, t.remote_host, t.remote_port
        ),
        TunnelDirection::Remote => format!(
            "127.0.0.1:{}:{}:{}",
            t.local_port, t.remote_host, t.remote_port
        ),
        TunnelDirection::Dynamic => format!("127.0.0.1:{}", t.local_port),
    }
}

impl TunnelManager {
    pub fn start(&mut self, t: &Tunnel, spec: &SshSpec, cfg: &Config) -> Result<(), String> {
        self.stop(&t.id);
        let mut argv = vec!["ssh".to_string()];
        argv.push("-N".into());
        argv.push("-o".into());
        argv.push("ExitOnForwardFailure=yes".into());
        argv.extend(ssh::tunnel_ssh_args(spec, cfg));
        if spec.password.is_none() {
            argv.push("-o".into());
            argv.push("BatchMode=yes".into());
        }
        let flag = match t.direction {
            TunnelDirection::Local => "-L",
            TunnelDirection::Remote => "-R",
            TunnelDirection::Dynamic => "-D",
        };
        argv.push(flag.into());
        argv.push(forward_spec(t));
        argv.push(spec.target());

        let log_dir = util::cache_dir().join("tunnels");
        util::ensure_dir(&log_dir);
        let log_path = log_dir.join(format!("{}.log", util::sanitize_filename(if t.name.is_empty() { &t.id } else { &t.name })));
        let log = std::fs::File::create(&log_path).map_err(|e| format!("cannot open tunnel log: {e}"))?;
        let log2 = log.try_clone().map_err(|e| e.to_string())?;

        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(log2));
        ssh::apply_ssh_command_env(&mut cmd, spec);
        let child = cmd.spawn().map_err(|e| format!("cannot start ssh: {e}"))?;
        self.errors.remove(&t.id);
        self.running.insert(
            t.id.clone(),
            Running {
                child,
                started: Instant::now(),
                log_path,
            },
        );
        Ok(())
    }

    pub fn stop(&mut self, id: &str) {
        if let Some(mut r) = self.running.remove(id) {
            let _ = r.child.kill();
            let _ = r.child.wait();
        }
    }

    pub fn stop_all(&mut self) {
        let ids: Vec<String> = self.running.keys().cloned().collect();
        for id in ids {
            self.stop(&id);
        }
    }

    /// Reap dead tunnel processes. Returns (tunnel_id, error message) events.
    pub fn poll(&mut self) -> Vec<(String, String)> {
        let mut events = Vec::new();
        let mut dead = Vec::new();
        for (id, r) in self.running.iter_mut() {
            match r.child.try_wait() {
                Ok(Some(status)) => {
                    let tail = std::fs::read_to_string(&r.log_path)
                        .unwrap_or_default()
                        .trim()
                        .lines()
                        .rev()
                        .take(3)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect::<Vec<_>>()
                        .join(" | ");
                    let msg = if tail.is_empty() {
                        format!("ssh exited with {}", status.code().map(|c| c.to_string()).unwrap_or_else(|| "signal".into()))
                    } else {
                        tail
                    };
                    dead.push((id.clone(), msg));
                }
                Ok(None) => {}
                Err(e) => dead.push((id.clone(), e.to_string())),
            }
        }
        for (id, msg) in dead {
            self.running.remove(&id);
            self.errors.insert(id.clone(), msg.clone());
            events.push((id, msg));
        }
        events
    }

    pub fn status(&self, id: &str) -> TunnelStatus {
        if self.running.contains_key(id) {
            TunnelStatus::Running
        } else if let Some(e) = self.errors.get(id) {
            TunnelStatus::Failed(e.clone())
        } else {
            TunnelStatus::Stopped
        }
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.running.contains_key(id)
    }

    pub fn running_since(&self, id: &str) -> Option<Instant> {
        self.running.get(id).map(|r| r.started)
    }

    pub fn log_path(&self, id: &str) -> Option<PathBuf> {
        self.running.get(id).map(|r| r.log_path.clone())
    }
}

/// Resolve the SSH spec for a tunnel's session.
pub fn tunnel_spec(
    t: &Tunnel,
    sessions: &crate::session::SessionStore,
    resolve_password: impl Fn(&Session) -> Option<String>,
) -> Result<SshSpec, String> {
    let session = sessions
        .get(&t.session_id)
        .ok_or_else(|| "tunnel refers to a session that no longer exists".to_string())?;
    if session.kind == crate::session::SessionKind::Local {
        return Err("tunnels need an SSH session".into());
    }
    let pw = resolve_password(session);
    Ok(ssh::spec_from_session(session, pw))
}
