use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::secrets::{Vault, VaultState};
use crate::session::{AuthMethod, Session, SessionKind};
use crate::ssh;
use crate::term::TerminalPane;
use crate::tunnel::{TunnelDirection};
use crate::util;

use self::forms_helpers::*;
use super::{App, Field, Focus, FormKind, FormState, Modal, Pending, Snippet, TabKind};

fn field_val(fields: &[Field], i: usize) -> String {
    fields.get(i).map(|f| f.value_string()).unwrap_or_default()
}

fn move_focus(form: &mut FormState, delta: i32) {
    let n = form.fields.len() as i32;
    if n == 0 {
        return;
    }
    form.focus = ((form.focus as i32 + delta).rem_euclid(n)) as usize;
}

impl App {
    // ---- openers -----------------------------------------------------------

    pub fn open_session_form(&mut self, existing: Option<&Session>) {
        let s = existing.cloned().unwrap_or_else(|| Session {
            kind: SessionKind::Ssh,
            port: 22,
            compression: true,
            keepalive: 30,
            ..Default::default()
        });
        let pw = if s.auth == AuthMethod::Password {
            self.vault.get(&s.vault_password_key()).unwrap_or_default()
        } else {
            String::new()
        };
        let kind_labels: Vec<&str> = SessionKind::ALL.iter().map(|k| k.label()).collect();
        let auth_labels: Vec<&str> = AuthMethod::ALL.iter().map(|a| a.label()).collect();
        let port_val = if s.kind == SessionKind::Local || s.kind == SessionKind::Serial {
            if s.kind == SessionKind::Serial && s.serial_baud > 0 {
                s.serial_baud.to_string()
            } else {
                String::new()
            }
        } else if s.effective_port() > 0 {
            s.effective_port().to_string()
        } else {
            String::new()
        };
        let yesno = ["no", "yes"];
        let fields = vec![
            Field::text("Name", &s.name, "unique display name"),
            Field::text("Group", &s.group, "optional folder"),
            Field::choice("Type", &kind_labels, s.kind.label()),
            Field::text("Host", &s.host, "hostname, IP or serial device"),
            Field::text(
                "Port / baud",
                &port_val,
                "22 for SSH · 115200 for serial",
            ),
            Field::text("User", &s.user, "login name (empty = current)"),
            Field::choice("Auth", &auth_labels, s.auth.label()),
            Field::text("Key path", &s.key_path, "~/.ssh/id_ed25519 (for auth=key)"),
            Field::secret("Password", &pw, "stored encrypted in the vault"),
            Field::text("ProxyJump", &s.proxy_jump, "user@bastion[:port] (optional)"),
            Field::choice("X11 forward", &yesno, if s.x11 { "yes" } else { "no" }),
            Field::choice("Compression", &yesno, if s.compression { "yes" } else { "no" }),
            Field::text("Extra SSH args", &s.extra_args, "-o Foo=bar (optional)"),
            Field::text("Startup command", &s.startup, "run instead of an interactive shell"),
            Field::text("Local dir", &s.local_cwd, "working dir for local sessions"),
        ];
        let kind = FormKind::Session {
            id: existing.map(|e| e.id.clone()),
        };
        self.modal = Modal::Form(FormState::new(
            if existing.is_some() { "Edit session" } else { "New session" },
            kind,
            fields,
            "Tab/↑↓ move · ←→ change choices · Enter save · Esc cancel. Password goes to the encrypted vault.",
        ));
    }

    pub fn open_quick_connect_form(&mut self) {
        let fields = vec![
            Field::text("Target", "", "user@host[:port]"),
            Field::secret("Password", "", "optional — stored only for this connection"),
        ];
        self.modal = Modal::Form(FormState::new(
            "Quick connect",
            FormKind::QuickConnect,
            fields,
            "Connects immediately without saving a session. Empty password uses ssh-agent / keys / prompt.",
        ));
    }

    pub fn open_rename_tab_form(&mut self) {
        let Some(tab) = self.active_tab() else {
            self.toast_err("No active tab");
            return;
        };
        let fields = vec![Field::text("Tab title", &tab.title, "tab title")];
        self.modal = Modal::Form(FormState::new(
            "Rename tab",
            FormKind::RenameTab { tab_id: tab.id },
            fields,
            "Custom tab titles are kept when reconnecting.",
        ));
    }

    // ---- key handling ------------------------------------------------------

    pub fn handle_form_key(&mut self, key: KeyEvent) {
        let mut submit = false;
        let mut cancel = false;
        {
            let Modal::Form(form) = &mut self.modal else {
                return;
            };
            form.error = None;
            let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            match key.code {
                KeyCode::Esc => cancel = true,
                KeyCode::Enter => submit = true,
                KeyCode::Up => move_focus(form, -1),
                KeyCode::Down => move_focus(form, 1),
                KeyCode::BackTab => move_focus(form, -1),
                KeyCode::Tab => move_focus(form, 1),
                KeyCode::Left => {
                    if let Some(f) = form.fields.get_mut(form.focus) {
                        if f.is_choice() {
                            f.cycle(-1);
                        } else {
                            f.cursor = f.cursor.saturating_sub(1);
                        }
                    }
                }
                KeyCode::Right => {
                    if let Some(f) = form.fields.get_mut(form.focus) {
                        if f.is_choice() {
                            f.cycle(1);
                        } else {
                            f.cursor = (f.cursor + 1).min(f.value.len());
                        }
                    }
                }
                KeyCode::Home => {
                    if let Some(f) = form.fields.get_mut(form.focus) {
                        f.home();
                    }
                }
                KeyCode::End => {
                    if let Some(f) = form.fields.get_mut(form.focus) {
                        f.end();
                    }
                }
                KeyCode::Backspace => {
                    if let Some(f) = form.fields.get_mut(form.focus) {
                        f.backspace();
                    }
                }
                KeyCode::Delete => {
                    if let Some(f) = form.fields.get_mut(form.focus) {
                        f.delete();
                    }
                }
                KeyCode::Char(c) if ctrl => match c.to_ascii_lowercase() {
                    'u' => {
                        if let Some(f) = form.fields.get_mut(form.focus) {
                            f.clear();
                        }
                    }
                    'n' => move_focus(form, 1),
                    'p' => move_focus(form, -1),
                    _ => {}
                },
                KeyCode::Char(c) => {
                    if let Some(f) = form.fields.get_mut(form.focus) {
                        f.insert(c);
                    }
                }
                _ => {}
            }
        }
        if submit {
            self.submit_form();
        } else if cancel {
            let drop_pending = matches!(
                &self.modal,
                Modal::Form(FormState { kind: FormKind::VaultUnlock | FormKind::VaultCreate, .. })
            );
            self.modal = Modal::None;
            if drop_pending {
                self.pending = None;
            }
        }
    }

    // ---- submission --------------------------------------------------------

    pub fn submit_form(&mut self) {
        let Modal::Form(form) = std::mem::replace(&mut self.modal, Modal::None) else {
            return;
        };
        match self.eval_form(&form) {
            Ok(()) => {}
            Err(e) => {
                let mut f = form;
                f.error = Some(e);
                self.modal = Modal::Form(f);
            }
        }
    }

    fn eval_form(&mut self, form: &FormState) -> Result<(), String> {
        let values: Vec<String> = form.fields.iter().map(|f| f.value_string()).collect();
        let val = |i: usize| values.get(i).cloned().unwrap_or_default();
        match &form.kind {
            FormKind::Session { id } => {
                let existing = id.as_ref().and_then(|i| self.sessions.get(i)).cloned();
                let session = build_session_from_form(&values, existing.as_ref(), &self.sessions)?;
                let password = val(8);
                let needs_vault = session.auth == AuthMethod::Password && !password.is_empty();
                if needs_vault {
                    if matches!(self.vault, VaultState::Unlocked(_)) {
                        if let VaultState::Unlocked(v) = &mut self.vault {
                            v.set(&session.vault_password_key(), &password)
                                .map_err(|e| format!("Cannot save password: {e}"))?;
                        }
                    } else {
                        let pending = Pending::SaveSession {
                            session,
                            password,
                            open: false,
                        };
                        if matches!(self.vault, VaultState::Locked) {
                            self.open_vault_unlock(Some(pending));
                        } else {
                            self.open_vault_create(Some(pending));
                        }
                        return Ok(());
                    }
                }
                self.sessions
                    .update(session.clone())
                    .map_err(|e| format!("Cannot save session: {e}"))?;
                let msg = if existing.is_some() {
                    format!("Session ‘{}’ updated", session.display_name())
                } else {
                    format!("Session ‘{}’ saved", session.display_name())
                };
                self.select_session_by_id(&session.id);
                self.modal = Modal::None;
                self.toast_info(msg);
                Ok(())
            }
            FormKind::QuickConnect => {
                let target = val(0).trim().to_string();
                if target.is_empty() {
                    return Err("Target is required (user@host[:port])".into());
                }
                if target.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    return Err("Target must not contain whitespace".into());
                }
                let (user, host, port) = ssh::parse_target(&target);
                if host.trim().is_empty() {
                    return Err("Host is required".into());
                }
                let pw = val(1);
                let base = if user.is_empty() {
                    host.clone()
                } else {
                    format!("{user}@{host}")
                };
                let name = if port == 22 {
                    base
                } else {
                    format!("{base}:{port}")
                };
                let session = Session {
                    name,
                    kind: SessionKind::Ssh,
                    host,
                    port,
                    user,
                    auth: if pw.is_empty() {
                        AuthMethod::Agent
                    } else {
                        AuthMethod::Password
                    },
                    compression: true,
                    keepalive: 30,
                    ..Default::default()
                };
                self.modal = Modal::None;
                let password = if pw.is_empty() { None } else { Some(pw) };
                self.open_session_inner(&session, password);
                Ok(())
            }
            FormKind::Tunnel { id } => self.submit_tunnel_form(form, &values, id.as_deref()),
            FormKind::Tool(tool) => {
                let (title, argv) = tool.build(&values)?;
                let cwd = util::home().display().to_string();
                let pane = TerminalPane::spawn(
                    &argv,
                    &[],
                    &super::actions::askpass_remove_keys(),
                    Some(&cwd),
                    30,
                    100,
                    self.cfg.scrollback,
                )
                .map_err(|e| format!("{e:#}"))?;
                self.add_tab(title, TabKind::Tool, pane, argv, Some(cwd), None, None);
                self.modal = Modal::None;
                self.focus = Focus::Terminal;
                Ok(())
            }
            FormKind::VaultUnlock => {
                let pw = val(0);
                if pw.is_empty() {
                    return Err("Enter the master password".into());
                }
                match Vault::unlock(&pw) {
                    Ok(v) => {
                        let had_pending = self.pending.is_some();
                        self.vault = VaultState::Unlocked(v);
                        self.process_pending();
                        if !had_pending {
                            self.toast_info("Password vault unlocked");
                        }
                        Ok(())
                    }
                    Err(_) => Err("Wrong master password".into()),
                }
            }
            FormKind::VaultCreate => {
                let pw = val(0);
                let confirm = val(1);
                if pw.chars().count() < 4 {
                    return Err("Master password must be at least 4 characters".into());
                }
                if pw != confirm {
                    return Err("Passwords do not match".into());
                }
                let v = Vault::create(&pw).map_err(|e| e.to_string())?;
                let had_pending = self.pending.is_some();
                self.vault = VaultState::Unlocked(v);
                self.process_pending();
                if !had_pending {
                    self.toast_info("Encrypted password vault created");
                }
                Ok(())
            }
            FormKind::VaultChange => {
                let pw = val(0);
                let confirm = val(1);
                if pw.chars().count() < 4 {
                    return Err("Master password must be at least 4 characters".into());
                }
                if pw != confirm {
                    return Err("Passwords do not match".into());
                }
                match &mut self.vault {
                    VaultState::Unlocked(v) => {
                        v.change_password(&pw).map_err(|e| format!("Cannot re-encrypt vault: {e}"))?;
                    }
                    _ => return Err("Unlock the vault first".into()),
                }
                self.modal = Modal::None;
                self.toast_info("Master password changed");
                Ok(())
            }
            FormKind::SftpMkdir { tab_id, remote_dir } => {
                let name = val(0).trim().to_string();
                if name.is_empty() {
                    return Err("Directory name is required".into());
                }
                if name.contains('/') {
                    return Err("Name must not contain /".into());
                }
                if name == "." || name == ".." {
                    return Err("Invalid directory name".into());
                }
                self.files_mkdir_remote(*tab_id, remote_dir, &name)?;
                self.modal = Modal::None;
                Ok(())
            }
            FormKind::SftpRename {
                tab_id,
                remote_dir,
                old,
            } => {
                let new = val(0).trim().to_string();
                if new.is_empty() {
                    return Err("New name is required".into());
                }
                if new.contains('/') {
                    return Err("Name must not contain /".into());
                }
                if &new == old {
                    self.modal = Modal::None;
                    return Ok(());
                }
                self.files_rename_remote(*tab_id, remote_dir, old, &new)?;
                self.modal = Modal::None;
                Ok(())
            }
            FormKind::SftpUpload { tab_id, remote_dir } => {
                let local = val(0).trim().to_string();
                if local.is_empty() {
                    return Err("Local path is required".into());
                }
                // Spawning a transfer opens the progress modal.
                self.files_start_upload(*tab_id, remote_dir, &local)?;
                Ok(())
            }
            FormKind::SftpDownload {
                tab_id,
                remote_path,
                name,
                is_dir,
                is_link,
                size,
            } => {
                let dest = val(0).trim().to_string();
                if dest.is_empty() {
                    return Err("Destination directory is required".into());
                }
                // Spawning a transfer opens the progress modal.
                self.files_start_download(
                    *tab_id, remote_path, name, *is_dir, *is_link, *size, &dest,
                )?;
                Ok(())
            }
            FormKind::Snippet { id } => {
                let name = val(0).trim().to_string();
                let command = val(1);
                if name.is_empty() {
                    return Err("Name is required".into());
                }
                if command.trim().is_empty() {
                    return Err("Command is required".into());
                }
                let sn = Snippet {
                    id: id.clone().unwrap_or_default(),
                    name: name.clone(),
                    command,
                    send_enter: val(2) == "yes",
                };
                self.snippets.upsert(sn).map_err(|e| e.to_string())?;
                self.modal = Modal::None;
                self.toast_info(format!("Snippet ‘{name}’ saved"));
                Ok(())
            }
            FormKind::RenameTab { tab_id } => {
                let title = val(0).trim().to_string();
                if title.is_empty() {
                    return Err("Tab title is required".into());
                }
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == *tab_id) {
                    tab.title = title;
                    tab.custom_title = true;
                }
                self.modal = Modal::None;
                Ok(())
            }
        }
    }

    fn submit_tunnel_form(&mut self, form: &FormState, values: &[String], existing_id: Option<&str>) -> Result<(), String> {
        let val = |i: usize| values.get(i).cloned().unwrap_or_default();
        let name = val(0).trim().to_string();
        let session_name = val(1);
        let Some(session) = self
            .sessions
            .sessions
            .iter()
            .find(|s| s.name == session_name && matches!(s.kind, SessionKind::Ssh | SessionKind::Sftp))
            .cloned()
        else {
            return Err("Pick a session (create an SSH session first)".into());
        };
        let direction = TunnelDirection::from_label(&val(2));
        let local_port: u16 = val(3)
            .trim()
            .parse()
            .ok()
            .filter(|p| *p > 0)
            .ok_or("Local port must be a number between 1 and 65535")?;
        let remote_host = {
            let v = val(4).trim().to_string();
            if v.is_empty() { "localhost".to_string() } else { v }
        };
        if !remote_host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-:_".contains(c))
        {
            return Err("Remote host contains invalid characters".into());
        }
        let remote_port: u16 = if direction == TunnelDirection::Dynamic {
            0
        } else {
            val(5)
                .trim()
                .parse()
                .ok()
                .filter(|p| *p > 0)
                .ok_or("Remote port must be a number between 1 and 65535")?
        };
        let auto_start = val(6) == "yes";
        let mut t = existing_id
            .and_then(|id| self.tunnels.get(id).cloned())
            .unwrap_or_default();
        t.name = if name.is_empty() {
            format!("{} {}", direction.short(), local_port)
        } else {
            name
        };
        t.session_id = session.id.clone();
        t.direction = direction;
        t.local_port = local_port;
        t.remote_host = remote_host;
        t.remote_port = remote_port;
        t.auto_start = auto_start;
        if t.id.is_empty() {
            t.id = util::random_id();
        } else if let Some(slot) = self.tunnels.get_mut(&t.id) {
            *slot = t.clone();
        }
        if !self.tunnels.tunnels.iter().any(|x| x.id == t.id) {
            self.tunnels.tunnels.push(t.clone());
        }
        self.tunnels.save().map_err(|e| format!("Cannot save tunnels: {e}"))?;
        let tid = t.id.clone();
        self.modal = Modal::Tunnels;
        if let Some(pos) = self.tunnels.tunnels.iter().position(|x| x.id == tid) {
            self.tunnel_sel = pos;
        }
        let _ = form;
        match self.start_tunnel(&tid) {
            Ok(()) => {
                self.toast_info("Tunnel started");
                Ok(())
            }
            Err(e) => {
                self.toast_err(format!("Tunnel saved, but could not start: {e}"));
                Ok(())
            }
        }
    }
}

pub mod forms_helpers {
    use super::*;
    use crate::session::SessionStore;

    pub fn build_session_from_form(
        values: &[String],
        existing: Option<&Session>,
        store: &SessionStore,
    ) -> Result<Session, String> {
        let val = |i: usize| values.get(i).cloned().unwrap_or_default();
        let name = val(0).trim().to_string();
        let group = val(1).trim().to_string();
        let kind = SessionKind::from_label(&val(2));
        let host = val(3).trim().to_string();
        let port_raw = val(4).trim().to_string();
        let user = val(5).trim().to_string();
        let auth = AuthMethod::from_label(&val(6));
        let key_path = val(7).trim().to_string();
        let proxy_jump = val(9).trim().to_string();
        let x11 = val(10) == "yes";
        let compression = val(11) == "yes";
        let extra_args = val(12).trim().to_string();
        let startup = val(13).trim().to_string();
        let local_cwd = val(14).trim().to_string();

        let mut s = existing.cloned().unwrap_or_default();
        if existing.is_none() {
            s.id = String::new();
        }
        s.name = name;
        s.group = group;
        s.kind = kind;
        s.host = host;
        s.user = user;
        s.auth = auth;
        s.key_path = key_path;
        s.proxy_jump = proxy_jump;
        s.x11 = x11;
        s.compression = compression;
        s.extra_args = extra_args.clone();
        s.startup = startup;
        s.local_cwd = local_cwd;

        if !extra_args.is_empty() && shell_words::split(&extra_args).is_err() {
            return Err("Extra SSH args have unbalanced quotes".into());
        }
        if s.keepalive == 0 {
            s.keepalive = 30;
        }
        s.port = match kind {
            SessionKind::Local => 0,
            SessionKind::Serial => {
                s.serial_baud = if port_raw.is_empty() {
                    115_200
                } else {
                    port_raw
                        .parse::<u32>()
                        .ok()
                        .filter(|b| *b > 0)
                        .ok_or("Baud rate must be a positive number (e.g. 115200)")?
                };
                0
            }
            _ => {
                if port_raw.is_empty() {
                    Session::default_port(kind)
                } else {
                    port_raw
                        .parse::<u16>()
                        .map_err(|_| "Port must be a number between 1 and 65535")?
                }
            }
        };
        if s.password_key.trim().is_empty() && !s.name.is_empty() {
            s.password_key = s.name.clone();
        }
        s.validate()?;
        if s.name.is_empty() {
            return Err("Name is required".into());
        }
        if store.name_exists(&s.name, &s.id) {
            return Err(format!("A session named ‘{}’ already exists", s.name));
        }
        Ok(s)
    }
}
