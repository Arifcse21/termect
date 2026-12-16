use crate::session::{Session, SessionKind};
use crate::ssh;
use crate::tunnel::{Tunnel, TunnelDirection};

use super::{App, Confirm, ConfirmAction, Field, FormKind, FormState, Modal};

impl App {
    pub fn open_tunnel_form(&mut self, existing: Option<&Tunnel>) {
        let ssh_sessions: Vec<Session> = self
            .sessions
            .sessions
            .iter()
            .filter(|s| matches!(s.kind, SessionKind::Ssh | SessionKind::Sftp))
            .cloned()
            .collect();
        if ssh_sessions.is_empty() {
            self.toast_err("Create an SSH session first — tunnels need a remote host");
            return;
        }
        let names: Vec<String> = ssh_sessions.iter().map(|s| s.name.clone()).collect();
        let name_refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        let ex = existing.cloned().unwrap_or_default();
        let session_name = ssh_sessions
            .iter()
            .find(|s| s.id == ex.session_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| names[0].clone());
        let dir_labels: Vec<&str> = TunnelDirection::ALL.iter().map(|d| d.label()).collect();
        let local_port = if existing.is_some() {
            ex.local_port.to_string()
        } else {
            "8080".to_string()
        };
        let remote_host = if existing.is_some() {
            ex.remote_host.clone()
        } else {
            "localhost".to_string()
        };
        let remote_port = if existing.is_some() {
            ex.remote_port.to_string()
        } else {
            "80".to_string()
        };
        let fields = vec![
            Field::text("Name", &ex.name, "e.g. web via bastion"),
            Field::choice("Session", &name_refs, &session_name),
            Field::choice("Direction", &dir_labels, ex.direction.label()),
            Field::text("Local port", &local_port, "listen port on 127.0.0.1"),
            Field::text("Remote host", &remote_host, "target host seen from the server"),
            Field::text("Remote port", &remote_port, "target port (ignored for Dynamic)"),
            Field::choice("Auto start", &["no", "yes"], if ex.auto_start { "yes" } else { "no" }),
        ];
        let kind = FormKind::Tunnel {
            id: existing.map(|t| t.id.clone()),
        };
        self.modal = Modal::Form(FormState::new(
            if existing.is_some() { "Edit tunnel" } else { "New port-forwarding tunnel" },
            kind,
            fields,
            "Local (-L): 127.0.0.1:local → remote_host:remote_port · Remote (-R): reverse · Dynamic (-D): SOCKS5 proxy on local port.",
        ));
    }

    pub fn start_tunnel(&mut self, id: &str) -> Result<(), String> {
        let Some(t) = self.tunnels.get(id).cloned() else {
            return Err("Tunnel not found".into());
        };
        let Some(session) = self.sessions.get(&t.session_id).cloned() else {
            return Err("the tunnel's session no longer exists".into());
        };
        if !matches!(session.kind, SessionKind::Ssh | SessionKind::Sftp) {
            return Err("tunnels need an SSH session".into());
        }
        let pw = self.resolve_password_for(&session);
        let spec = ssh::spec_from_session(&session, pw);
        self.tunnel_mgr.start(&t, &spec, &self.cfg)
    }

    pub fn toggle_tunnel(&mut self, id: &str) {
        if self.tunnel_mgr.is_running(id) {
            self.tunnel_mgr.stop(id);
            let name = self
                .tunnels
                .get(id)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "tunnel".into());
            self.toast_info(format!("Tunnel ‘{name}’ stopped"));
            return;
        }
        match self.start_tunnel(id) {
            Ok(()) => {
                let name = self
                    .tunnels
                    .get(id)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "tunnel".into());
                self.toast_info(format!("Tunnel ‘{name}’ started"));
            }
            Err(e) => {
                self.modal = Modal::Tunnels;
                self.toast_err(format!("Cannot start tunnel: {e}"));
            }
        }
    }

    pub fn request_delete_tunnel(&mut self, id: &str) {
        let Some(t) = self.tunnels.get(id).cloned() else { return };
        self.modal = Modal::Confirm(Confirm {
            title: "Delete tunnel".into(),
            body: format!(
                "Delete tunnel ‘{}’ ({})?\nIt will be stopped if it is running.",
                t.name,
                t.summary()
            ),
            action: ConfirmAction::DeleteTunnel(id.to_string()),
        });
    }

    pub fn poll_tunnels(&mut self) {
        let events = self.tunnel_mgr.poll();
        for (id, msg) in events {
            let name = self
                .tunnels
                .get(&id)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "tunnel".into());
            self.toast_err(format!("Tunnel ‘{name}’ stopped: {msg}"));
        }
    }

    pub fn auto_start_tunnels(&mut self) {
        let ids: Vec<String> = self
            .tunnels
            .tunnels
            .iter()
            .filter(|t| t.auto_start)
            .map(|t| t.id.clone())
            .collect();
        for id in ids {
            if let Err(e) = self.start_tunnel(&id) {
                let name = self
                    .tunnels
                    .get(&id)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "tunnel".into());
                self.toast_err(format!("Auto-start tunnel ‘{name}’ failed: {e}"));
            }
        }
    }
}
