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

fn parse_quick_connect_fields(
    target: &str,
    port: &str,
) -> Result<(String, String, u16), String> {
    let target = target.trim();
    if target.is_empty() {
        return Err("Target is required (user@host)".into());
    }
    if target.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Target must not contain whitespace".into());
    }
    let (user, host, embedded_port) = ssh::parse_target(target);
    if host.trim().is_empty() {
        return Err("Host is required".into());
    }
    let port_text = port.trim();
    let chosen_port = if port_text.is_empty() {
        22
    } else {
        let parsed: u16 = port_text
            .parse()
            .map_err(|_| "Port must be a number between 1 and 65535".to_string())?;
        if parsed == 0 {
            return Err("Port must be a number between 1 and 65535".into());
        }
        parsed
    };
    // Keep pasted user@host:port targets working when the port field is left
    // at its default; an explicitly changed Port field takes precedence.
    let port = if embedded_port != 22 && chosen_port == 22 {
        embedded_port
    } else {
        chosen_port
    };
    Ok((user, host, port))
}

const SESSION_HELP: &str = "Tab/↑↓ move · ←→ change choices · Enter save · Esc cancel.";
const SESSION_PASSWORD_HELP: &str =
    " Entering a password uses password auth and stores it in the encrypted vault.";
const SESSION_S3_HELP: &str = " For S3: put the secret access key in Password; leave S3 access key blank to use the profile/default AWS credential chain. S3-compatible endpoints accept an optional endpoint URL.";

fn session_help(kind: SessionKind) -> String {
    match kind {
        SessionKind::Ssh | SessionKind::Sftp | SessionKind::Rdp => {
            format!("{SESSION_HELP}{SESSION_PASSWORD_HELP}")
        }
        SessionKind::S3 => format!("{SESSION_HELP}{SESSION_PASSWORD_HELP}{SESSION_S3_HELP}"),
        _ => SESSION_HELP.to_string(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionKey {
    Name,
    Group,
    Kind,
    Host,
    Port,
    User,
    Auth,
    KeyPath,
    Password,
    ProxyJump,
    X11,
    Compression,
    ExtraArgs,
    Startup,
    LocalCwd,
    SerialBaud,
    S3Endpoint,
    S3Region,
    S3Profile,
    S3AccessKey,
    S3Bucket,
}

const SESSION_KEY_COUNT: usize = 21;

impl SessionKey {
    fn index(self) -> usize {
        self as usize
    }
}

/// Values for every session-form field, including fields hidden by the
/// currently selected Type/Auth, plus the ordered keys currently displayed.
#[derive(Clone, Debug)]
pub struct SessionFormCache {
    values: [String; SESSION_KEY_COUNT],
    order: Vec<SessionKey>,
}

impl SessionFormCache {
    fn empty() -> Self {
        Self {
            values: std::array::from_fn(|_| String::new()),
            order: Vec::new(),
        }
    }

    fn from_session(s: &Session, password: &str) -> Self {
        let mut c = Self::empty();
        c.set(SessionKey::Name, &s.name);
        c.set(SessionKey::Group, &s.group);
        c.set(SessionKey::Kind, s.kind.label());
        c.set(SessionKey::Host, &s.host);
        let port = match s.kind {
            SessionKind::Ssh
            | SessionKind::Sftp
            | SessionKind::Telnet
            | SessionKind::Rdp
            | SessionKind::Vnc => s.effective_port().to_string(),
            _ => String::new(),
        };
        c.set(SessionKey::Port, &port);
        c.set(SessionKey::User, &s.user);
        c.set(SessionKey::Auth, s.auth.label());
        c.set(SessionKey::KeyPath, &s.key_path);
        c.set(SessionKey::Password, password);
        c.set(SessionKey::ProxyJump, &s.proxy_jump);
        c.set(SessionKey::X11, if s.x11 { "yes" } else { "no" });
        c.set(
            SessionKey::Compression,
            if s.compression { "yes" } else { "no" },
        );
        c.set(SessionKey::ExtraArgs, &s.extra_args);
        c.set(SessionKey::Startup, &s.startup);
        c.set(SessionKey::LocalCwd, &s.local_cwd);
        let baud = if s.serial_baud > 0 {
            s.serial_baud
        } else {
            115_200
        }
        .to_string();
        c.set(SessionKey::SerialBaud, &baud);
        c.set(SessionKey::S3Endpoint, &s.s3_endpoint);
        c.set(SessionKey::S3Region, &s.s3_region);
        c.set(SessionKey::S3Profile, &s.s3_profile);
        c.set(SessionKey::S3AccessKey, &s.s3_access_key);
        c.set(SessionKey::S3Bucket, &s.s3_bucket);
        c
    }

    fn get(&self, key: SessionKey) -> &str {
        &self.values[key.index()]
    }

    fn set(&mut self, key: SessionKey, value: &str) {
        self.values[key.index()] = value.to_string();
    }

    fn kind(&self) -> SessionKind {
        SessionKind::from_label(self.get(SessionKey::Kind))
    }

    fn auth(&self) -> AuthMethod {
        AuthMethod::from_label(self.get(SessionKey::Auth))
    }

    fn capture(&mut self, fields: &[Field]) {
        for (key, field) in self.order.iter().zip(fields) {
            self.values[key.index()] = field.value_string();
        }
    }
}

fn session_field_defs(cache: &SessionFormCache) -> Vec<(SessionKey, Field)> {
    let kind = cache.kind();
    let auth = cache.auth();
    let kind_labels: Vec<&str> = SessionKind::ALL.iter().map(|k| k.label()).collect();
    let auth_labels: Vec<&str> = AuthMethod::ALL.iter().map(|a| a.label()).collect();
    let yesno = ["no", "yes"];
    let mut defs = vec![
        (
            SessionKey::Name,
            Field::text("Name", cache.get(SessionKey::Name), "unique display name"),
        ),
        (
            SessionKey::Group,
            Field::text("Group", cache.get(SessionKey::Group), "folder (existing or new)"),
        ),
        (
            SessionKey::Kind,
            Field::choice("Type", &kind_labels, kind.label()),
        ),
    ];

    let push_host = |defs: &mut Vec<(SessionKey, Field)>, label: &str, placeholder: &str| {
        defs.push((
            SessionKey::Host,
            Field::text(label, cache.get(SessionKey::Host), placeholder),
        ));
    };
    let push_port = |defs: &mut Vec<(SessionKey, Field)>, placeholder: &str| {
        defs.push((
            SessionKey::Port,
            Field::text("Port", cache.get(SessionKey::Port), placeholder),
        ));
    };
    let push_auth = |defs: &mut Vec<(SessionKey, Field)>| {
        defs.push((
            SessionKey::Auth,
            Field::choice("Auth", &auth_labels, cache.get(SessionKey::Auth)),
        ));
    };
    let push_password = |defs: &mut Vec<(SessionKey, Field)>, placeholder: &str| {
        defs.push((
            SessionKey::Password,
            Field::secret("Password", cache.get(SessionKey::Password), placeholder),
        ));
    };

    match kind {
        SessionKind::Ssh | SessionKind::Sftp => {
            push_host(&mut defs, "Host", "hostname or IP");
            push_port(&mut defs, "22 (default)");
            defs.push((
                SessionKey::User,
                Field::text(
                    "User",
                    cache.get(SessionKey::User),
                    "login name (empty = current)",
                ),
            ));
            push_auth(&mut defs);
            if auth == AuthMethod::Key {
                defs.push((
                    SessionKey::KeyPath,
                    Field::text(
                        "Key path",
                        cache.get(SessionKey::KeyPath),
                        "~/.ssh/id_ed25519",
                    ),
                ));
            }
            push_password(&mut defs, "stored encrypted in the vault");
            defs.push((
                SessionKey::ProxyJump,
                Field::text(
                    "ProxyJump",
                    cache.get(SessionKey::ProxyJump),
                    "user@bastion[:port] (optional)",
                ),
            ));
            defs.push((
                SessionKey::X11,
                Field::choice(
                    "X11 forward",
                    &yesno,
                    if cache.get(SessionKey::X11) == "yes" {
                        "yes"
                    } else {
                        "no"
                    },
                ),
            ));
            defs.push((
                SessionKey::Compression,
                Field::choice(
                    "Compression",
                    &yesno,
                    if cache.get(SessionKey::Compression) == "yes" {
                        "yes"
                    } else {
                        "no"
                    },
                ),
            ));
            defs.push((
                SessionKey::ExtraArgs,
                Field::text(
                    "Extra SSH args",
                    cache.get(SessionKey::ExtraArgs),
                    "-o Foo=bar (optional)",
                ),
            ));
            defs.push((
                SessionKey::Startup,
                Field::text(
                    "Startup command",
                    cache.get(SessionKey::Startup),
                    "run instead of an interactive shell",
                ),
            ));
        }
        SessionKind::Local => {
            defs.push((
                SessionKey::LocalCwd,
                Field::text(
                    "Local dir",
                    cache.get(SessionKey::LocalCwd),
                    "working directory (blank = home)",
                ),
            ));
            defs.push((
                SessionKey::Startup,
                Field::text(
                    "Command",
                    cache.get(SessionKey::Startup),
                    "optional command to run on opening (e.g. btop, ~/script.sh)",
                ),
            ));
        }
        SessionKind::Telnet => {
            push_host(&mut defs, "Host", "hostname or IP");
            push_port(&mut defs, "23 (default)");
        }
        SessionKind::Serial => {
            push_host(&mut defs, "Serial device", "/dev/ttyUSB0");
            defs.push((
                SessionKey::SerialBaud,
                Field::text(
                    "Baud rate",
                    cache.get(SessionKey::SerialBaud),
                    "115200 (default)",
                ),
            ));
        }
        SessionKind::Rdp => {
            push_host(&mut defs, "Host", "hostname or IP");
            push_port(&mut defs, "3389 (default)");
            defs.push((
                SessionKey::User,
                Field::text(
                    "User",
                    cache.get(SessionKey::User),
                    "login name (empty = prompt)",
                ),
            ));
            push_auth(&mut defs);
            push_password(&mut defs, "stored encrypted in the vault");
        }
        SessionKind::Vnc => {
            push_host(&mut defs, "Host", "hostname or IP");
            push_port(&mut defs, "5900 (default, display 0)");
        }
        SessionKind::S3 => {
            defs.push((
                SessionKey::S3Endpoint,
                Field::text(
                    "S3 endpoint",
                    cache.get(SessionKey::S3Endpoint),
                    "S3-compatible URL, blank = AWS (e.g. http://localhost:9000)",
                ),
            ));
            defs.push((
                SessionKey::S3Region,
                Field::text(
                    "S3 region",
                    cache.get(SessionKey::S3Region),
                    "e.g. us-east-1 (blank = AWS default)",
                ),
            ));
            defs.push((
                SessionKey::S3Profile,
                Field::text(
                    "S3 profile",
                    cache.get(SessionKey::S3Profile),
                    "~/.aws profile name (optional)",
                ),
            ));
            defs.push((
                SessionKey::S3AccessKey,
                Field::text(
                    "S3 access key",
                    cache.get(SessionKey::S3AccessKey),
                    "access key ID (leave blank for profile/default chain)",
                ),
            ));
            push_auth(&mut defs);
            push_password(&mut defs, "S3 secret access key (stored in the vault)");
            defs.push((
                SessionKey::S3Bucket,
                Field::text(
                    "S3 start path",
                    cache.get(SessionKey::S3Bucket),
                    "bucket or bucket/prefix (optional)",
                ),
            ));
        }
    }
    defs
}

fn session_form_state(
    title: &str,
    id: Option<String>,
    session: &Session,
    password: &str,
) -> FormState {
    let mut cache = SessionFormCache::from_session(session, password);
    let defs = session_field_defs(&cache);
    cache.order = defs.iter().map(|(key, _)| *key).collect();
    let fields = defs.into_iter().map(|(_, field)| field).collect();
    let help = session_help(session.kind);
    FormState::new(title, FormKind::Session { id, cache }, fields, &help)
}

fn adjust_default_port(cache: &mut SessionFormCache, old_kind: SessionKind, new_kind: SessionKind) {
    let old_default = Session::default_port(old_kind);
    let new_default = Session::default_port(new_kind);
    let current = cache.get(SessionKey::Port).trim().to_string();
    let was_default =
        old_default == 0 || current.is_empty() || current == old_default.to_string();
    if new_default == 0 {
        if was_default {
            cache.set(SessionKey::Port, "");
        }
    } else if was_default {
        cache.set(SessionKey::Port, &new_default.to_string());
    }
}

/// Keep session fields in sync with the selected Type (and SSH auth) while
/// preserving hidden values in the cache for the lifetime of the form.
fn sync_session_fields(form: &mut FormState) {
    let FormKind::Session { cache, .. } = &mut form.kind else {
        return;
    };
    let old_kind = cache.kind();
    cache.capture(&form.fields);
    let new_kind = cache.kind();
    if old_kind != new_kind {
        adjust_default_port(cache, old_kind, new_kind);
    }
    let defs = session_field_defs(cache);
    let new_order: Vec<SessionKey> = defs.iter().map(|(key, _)| *key).collect();
    form.help = session_help(new_kind);
    if new_order != cache.order {
        let focused = cache.order.get(form.focus).copied();
        form.fields = defs.into_iter().map(|(_, field)| field).collect();
        cache.order = new_order;
        form.focus = focused
            .and_then(|key| cache.order.iter().position(|k| *k == key))
            .unwrap_or_else(|| {
                cache
                    .order
                    .iter()
                    .position(|k| *k == SessionKey::Kind)
                    .unwrap_or(0)
            });
        if form.scroll >= form.fields.len() {
            form.scroll = form.fields.len().saturating_sub(1);
        }
    }
}

impl App {
    // ---- openers -----------------------------------------------------------

    pub fn open_session_form(&mut self, existing: Option<&Session>) {
        // New sessions default into the selected folder (or the folder of the
        // selected session), so "New" inside a folder adds to that folder.
        let default_group = if existing.is_none() {
            self.selected_group
                .clone()
                .or_else(|| {
                    self.selected_session
                        .as_ref()
                        .and_then(|id| self.sessions.get(id))
                        .map(|s| s.group.clone())
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        let s = existing.cloned().unwrap_or_else(|| Session {
            kind: SessionKind::Ssh,
            port: 22,
            group: default_group,
            compression: true,
            keepalive: 30,
            ..Default::default()
        });
        let pw = if s.auth == AuthMethod::Password
            && matches!(
                s.kind,
                SessionKind::Ssh | SessionKind::Sftp | SessionKind::Rdp | SessionKind::S3
            )
        {
            self.vault.get(&s.vault_password_key()).unwrap_or_default()
        } else {
            String::new()
        };
        let title = if existing.is_some() {
            "Edit session"
        } else {
            "New session"
        };
        let state = session_form_state(title, existing.map(|e| e.id.clone()), &s, &pw);
        self.modal = Modal::Form(state);
    }

    /// Keep fields and help in sync when the session Type or SSH auth changes.
    pub(super) fn sync_session_form_fields(&mut self) {
        if let Modal::Form(form) = &mut self.modal {
            sync_session_fields(form);
        }
    }

    pub fn open_quick_connect_form(&mut self) {
        let fields = vec![
            Field::text("Target", "", "user@host"),
            Field::text("Port", "22", "22 (default)"),
            Field::secret("Password", "", "optional — stored only for this connection"),
        ];
        self.modal = Modal::Form(FormState::new(
            "Quick connect",
            FormKind::QuickConnect,
            fields,
            "Connects immediately without saving a session. Port defaults to 22; Target may also include user@host:port. Empty password uses ssh-agent / keys / prompt.",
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
        self.sync_session_form_fields();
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
            FormKind::Session { id, cache } => {
                let mut cache = cache.clone();
                cache.capture(&form.fields);
                let existing = id.as_ref().and_then(|i| self.sessions.get(i)).cloned();
                let session = build_session_from_form(&cache, existing.as_ref(), &self.sessions)?;
                let password = cache.get(SessionKey::Password).to_string();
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
                let session_id = self
                    .sessions
                    .update(session.clone())
                    .map_err(|e| format!("Cannot save session: {e}"))?;
                let msg = if existing.is_some() {
                    format!("Session ‘{}’ updated", session.display_name())
                } else {
                    format!("Session ‘{}’ saved", session.display_name())
                };
                self.select_session_by_id(&session_id);
                self.modal = Modal::None;
                self.toast_info(msg);
                Ok(())
            }
            FormKind::QuickConnect => {
                let (user, host, port) =
                    parse_quick_connect_fields(&val(0), &val(1))?;
                let pw = val(2);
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
            FormKind::RdpPassword { session } => {
                let pw = val(0);
                if pw.is_empty() {
                    return Err("RDP password is required".into());
                }
                let session = (**session).clone();
                self.modal = Modal::None;
                self.launch_external(&session, Some(&pw));
                Ok(())
            }
            FormKind::S3Secret { session } => {
                let secret = val(0);
                if secret.trim().is_empty() {
                    return Err("S3 secret access key is required".into());
                }
                let session = (**session).clone();
                self.modal = Modal::None;
                self.open_s3_browser(&session, Some(secret));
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
                // Spawning a transfer runs it in the background; progress stays
                // visible in the Files panel and status bar without blocking.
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
                // Spawning a transfer runs it in the background; progress stays
                // visible in the Files panel and status bar without blocking.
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

    fn parse_port(raw: &str, kind: SessionKind) -> Result<u16, String> {
        let raw = raw.trim();
        if raw.is_empty() {
            Ok(Session::default_port(kind))
        } else {
            raw.parse::<u16>()
                .map_err(|_| "Port must be a number between 1 and 65535".into())
        }
    }

    pub fn build_session_from_form(
        cache: &SessionFormCache,
        existing: Option<&Session>,
        store: &SessionStore,
    ) -> Result<Session, String> {
        let kind = cache.kind();
        let name = cache.get(SessionKey::Name).trim().to_string();
        let group = cache.get(SessionKey::Group).trim().to_string();
        let password = cache.get(SessionKey::Password);
        let mut auth = AuthMethod::from_label(cache.get(SessionKey::Auth));
        // Entering a password implies password authentication; otherwise the
        // field would silently be ignored when Auth is left on agent/key.
        if matches!(
            kind,
            SessionKind::Ssh | SessionKind::Sftp | SessionKind::Rdp | SessionKind::S3
        ) && !password.is_empty()
            && auth != AuthMethod::Password
        {
            auth = AuthMethod::Password;
        }

        let mut s = existing.cloned().unwrap_or_default();
        if existing.is_none() {
            s.id = util::random_id();
        }
        s.name = name;
        s.group = group;
        s.kind = kind;
        // Only persist fields that exist for the selected Type. Hidden cache
        // values remain available while switching Type, but are cleared on save.
        s.host.clear();
        s.port = 0;
        s.user.clear();
        s.auth = AuthMethod::Agent;
        s.key_path.clear();
        s.proxy_jump.clear();
        s.x11 = false;
        s.compression = true;
        s.extra_args.clear();
        s.startup.clear();
        s.local_cwd.clear();
        s.serial_baud = 115_200;
        s.s3_endpoint.clear();
        s.s3_region.clear();
        s.s3_profile.clear();
        s.s3_access_key.clear();
        s.s3_bucket.clear();

        match kind {
            SessionKind::Ssh | SessionKind::Sftp => {
                s.host = cache.get(SessionKey::Host).trim().to_string();
                s.port = parse_port(cache.get(SessionKey::Port), kind)?;
                s.user = cache.get(SessionKey::User).trim().to_string();
                s.auth = auth;
                s.key_path = cache.get(SessionKey::KeyPath).trim().to_string();
                s.proxy_jump = cache.get(SessionKey::ProxyJump).trim().to_string();
                s.x11 = cache.get(SessionKey::X11) == "yes";
                s.compression = cache.get(SessionKey::Compression) == "yes";
                s.extra_args = cache.get(SessionKey::ExtraArgs).trim().to_string();
                s.startup = cache.get(SessionKey::Startup).trim().to_string();
                if !s.extra_args.is_empty() && shell_words::split(&s.extra_args).is_err() {
                    return Err("Extra SSH args have unbalanced quotes".into());
                }
            }
            SessionKind::Local => {
                s.local_cwd = cache.get(SessionKey::LocalCwd).trim().to_string();
                s.startup = cache.get(SessionKey::Startup).trim().to_string();
            }
            SessionKind::Telnet => {
                s.host = cache.get(SessionKey::Host).trim().to_string();
                s.port = parse_port(cache.get(SessionKey::Port), kind)?;
            }
            SessionKind::Serial => {
                s.host = cache.get(SessionKey::Host).trim().to_string();
                let raw = cache.get(SessionKey::SerialBaud).trim();
                s.serial_baud = if raw.is_empty() {
                    115_200
                } else {
                    raw.parse::<u32>()
                        .ok()
                        .filter(|b| *b > 0)
                        .ok_or("Baud rate must be a positive number (e.g. 115200)")?
                };
            }
            SessionKind::Rdp => {
                s.host = cache.get(SessionKey::Host).trim().to_string();
                s.port = parse_port(cache.get(SessionKey::Port), kind)?;
                s.user = cache.get(SessionKey::User).trim().to_string();
                s.auth = auth;
            }
            SessionKind::Vnc => {
                s.host = cache.get(SessionKey::Host).trim().to_string();
                s.port = parse_port(cache.get(SessionKey::Port), kind)?;
            }
            SessionKind::S3 => {
                s.auth = auth;
                s.s3_endpoint = cache
                    .get(SessionKey::S3Endpoint)
                    .trim()
                    .trim_end_matches('/')
                    .to_string();
                s.s3_region = cache.get(SessionKey::S3Region).trim().to_string();
                s.s3_profile = cache.get(SessionKey::S3Profile).trim().to_string();
                s.s3_access_key = cache.get(SessionKey::S3AccessKey).trim().to_string();
                s.s3_bucket = cache.get(SessionKey::S3Bucket).trim().to_string();
            }
        }

        if s.keepalive == 0 {
            s.keepalive = 30;
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{SessionFile, SessionStore};

    fn empty_store() -> SessionStore {
        SessionStore {
            sessions: Vec::new(),
            path: std::path::PathBuf::new(),
        }
    }

    fn base_session(kind: SessionKind) -> Session {
        let mut s = Session {
            name: "Lab".into(),
            kind,
            port: Session::default_port(kind),
            ..Default::default()
        };
        if kind.needs_host() {
            s.host = "example.com".into();
        }
        s
    }

    fn form_for(session: &Session, password: &str) -> FormState {
        session_form_state("Session", None, session, password)
    }

    fn field_keys(form: &FormState) -> Vec<SessionKey> {
        match &form.kind {
            FormKind::Session { cache, .. } => cache.order.clone(),
            _ => panic!("not a session form"),
        }
    }

    fn field_value(form: &FormState, key: SessionKey) -> String {
        let pos = field_keys(form)
            .iter()
            .position(|k| *k == key)
            .unwrap_or_else(|| panic!("field {key:?} is not visible"));
        form.fields[pos].value_string()
    }

    fn set_field(form: &mut FormState, key: SessionKey, value: &str) {
        let pos = field_keys(form)
            .iter()
            .position(|k| *k == key)
            .unwrap_or_else(|| panic!("field {key:?} is not visible"));
        let field = &mut form.fields[pos];
        field.value = value.chars().collect();
        field.cursor = field.value.len();
    }

    fn build(form: &FormState, existing: Option<&Session>, store: &SessionStore) -> Result<Session, String> {
        let FormKind::Session { cache, .. } = &form.kind else {
            panic!("not a session form");
        };
        let mut cache = cache.clone();
        cache.capture(&form.fields);
        build_session_from_form(&cache, existing, store)
    }

    #[test]
    fn password_field_implies_password_auth() {
        let store = empty_store();
        let form = form_for(&base_session(SessionKind::Ssh), "secret");
        let with_password = build(&form, None, &store).unwrap();
        assert_eq!(with_password.auth, AuthMethod::Password);
        assert!(with_password.x11);

        // A password also satisfies auth=key without requiring a key path.
        let mut form = form_for(&base_session(SessionKind::Ssh), "secret");
        set_field(&mut form, SessionKey::Auth, "key");
        sync_session_fields(&mut form);
        assert!(field_keys(&form).contains(&SessionKey::KeyPath));
        let replaces_key = build(&form, None, &store).unwrap();
        assert_eq!(replaces_key.auth, AuthMethod::Password);

        let form = form_for(&base_session(SessionKind::Ssh), "");
        let without_password = build(&form, None, &store).unwrap();
        assert_eq!(without_password.auth, AuthMethod::Agent);
    }

    fn s3_form(password: &str) -> FormState {
        let mut s = base_session(SessionKind::S3);
        s.name = "S3 archive".into();
        s.s3_endpoint = " https://minio.example:9000/ ".into();
        s.s3_region = " us-east-1 ".into();
        s.s3_profile = " work ".into();
        s.s3_access_key = " AKIA123 ".into();
        s.s3_bucket = " bucket/prefix/ ".into();
        form_for(&s, password)
    }

    #[test]
    fn s3_session_fields_are_parsed() {
        let store = empty_store();
        let s = build(&s3_form(""), None, &store).unwrap();
        assert_eq!(s.kind, SessionKind::S3);
        assert_eq!(s.port, 0);
        assert_eq!(s.host, "");
        assert_eq!(s.s3_endpoint, "https://minio.example:9000");
        assert_eq!(s.s3_region, "us-east-1");
        assert_eq!(s.s3_profile, "work");
        assert_eq!(s.s3_access_key, "AKIA123");
        assert_eq!(s.s3_bucket, "bucket/prefix/");
        assert_eq!(s.summary(), "s3://bucket/prefix · us-east-1");

        // Entering a secret implies password auth; S3 requires an access key ID.
        let s = build(&s3_form("SECRET"), None, &store).unwrap();
        assert_eq!(s.auth, AuthMethod::Password);

        let mut missing_key = s3_form("SECRET");
        set_field(&mut missing_key, SessionKey::S3AccessKey, "");
        let err = build(&missing_key, None, &store).unwrap_err();
        assert!(err.contains("access key ID"), "{err}");

        // Leaving the access key empty is valid and uses the profile/default chain.
        let mut profile_only = s3_form("");
        set_field(&mut profile_only, SessionKey::S3Endpoint, "");
        set_field(&mut profile_only, SessionKey::S3AccessKey, "");
        set_field(&mut profile_only, SessionKey::S3Bucket, "");
        let s = build(&profile_only, None, &store).unwrap();
        assert_eq!(s.s3_access_key, "");
        assert_eq!(s.s3_profile, "work");
        assert_eq!(s.summary(), "profile work · us-east-1");
    }

    #[test]
    fn session_fields_are_dynamic_per_type() {
        let ssh_keys = vec![
            SessionKey::Name,
            SessionKey::Group,
            SessionKey::Kind,
            SessionKey::Host,
            SessionKey::Port,
            SessionKey::User,
            SessionKey::Auth,
            SessionKey::Password,
            SessionKey::ProxyJump,
            SessionKey::X11,
            SessionKey::Compression,
            SessionKey::ExtraArgs,
            SessionKey::Startup,
        ];
        let ssh = form_for(&base_session(SessionKind::Ssh), "");
        assert_eq!(field_keys(&ssh), ssh_keys);
        assert_eq!(field_value(&ssh, SessionKey::X11), "yes");
        let sftp = form_for(&base_session(SessionKind::Sftp), "");
        assert_eq!(field_keys(&sftp), ssh_keys);
        assert_eq!(field_value(&sftp, SessionKey::X11), "yes");
        assert_eq!(sftp.help, session_help(SessionKind::Sftp));

        let local = form_for(&base_session(SessionKind::Local), "");
        assert_eq!(
            field_keys(&local),
            vec![
                SessionKey::Name,
                SessionKey::Group,
                SessionKey::Kind,
                SessionKey::LocalCwd,
                SessionKey::Startup
            ]
        );
        assert_eq!(local.fields[4].label, "Command");

        let telnet = form_for(&base_session(SessionKind::Telnet), "");
        assert_eq!(
            field_keys(&telnet),
            vec![
                SessionKey::Name,
                SessionKey::Group,
                SessionKey::Kind,
                SessionKey::Host,
                SessionKey::Port
            ]
        );
        assert_eq!(field_value(&telnet, SessionKey::Port), "23");

        let serial = form_for(&base_session(SessionKind::Serial), "");
        assert_eq!(
            field_keys(&serial),
            vec![
                SessionKey::Name,
                SessionKey::Group,
                SessionKey::Kind,
                SessionKey::Host,
                SessionKey::SerialBaud
            ]
        );
        assert_eq!(serial.fields[3].label, "Serial device");
        assert_eq!(serial.fields[4].label, "Baud rate");

        let rdp = form_for(&base_session(SessionKind::Rdp), "");
        assert_eq!(
            field_keys(&rdp),
            vec![
                SessionKey::Name,
                SessionKey::Group,
                SessionKey::Kind,
                SessionKey::Host,
                SessionKey::Port,
                SessionKey::User,
                SessionKey::Auth,
                SessionKey::Password
            ]
        );
        assert_eq!(field_value(&rdp, SessionKey::Port), "3389");

        let vnc = form_for(&base_session(SessionKind::Vnc), "");
        assert_eq!(
            field_keys(&vnc),
            vec![
                SessionKey::Name,
                SessionKey::Group,
                SessionKey::Kind,
                SessionKey::Host,
                SessionKey::Port
            ]
        );
        assert_eq!(field_value(&vnc, SessionKey::Port), "5900");

        let s3 = form_for(&base_session(SessionKind::S3), "");
        assert_eq!(
            field_keys(&s3),
            vec![
                SessionKey::Name,
                SessionKey::Group,
                SessionKey::Kind,
                SessionKey::S3Endpoint,
                SessionKey::S3Region,
                SessionKey::S3Profile,
                SessionKey::S3AccessKey,
                SessionKey::Auth,
                SessionKey::Password,
                SessionKey::S3Bucket
            ]
        );

        for kind in SessionKind::ALL {
            let form = form_for(&base_session(kind), "");
            assert_eq!(
                form.help.contains("For S3:"),
                kind == SessionKind::S3,
                "S3 help for {kind:?}"
            );
        }
    }

    #[test]
    fn switching_type_updates_fields_and_preserves_values() {
        let mut form = form_for(&base_session(SessionKind::Ssh), "secret");
        assert_eq!(field_value(&form, SessionKey::Host), "example.com");
        assert_eq!(field_value(&form, SessionKey::Port), "22");

        set_field(&mut form, SessionKey::Kind, "S3");
        sync_session_fields(&mut form);
        assert!(!field_keys(&form).contains(&SessionKey::Host));
        assert!(field_keys(&form).contains(&SessionKey::S3Endpoint));
        assert!(form.help.contains("For S3:"));
        set_field(&mut form, SessionKey::S3Endpoint, "http://minio:9000");
        sync_session_fields(&mut form);

        set_field(&mut form, SessionKey::Kind, "SSH");
        sync_session_fields(&mut form);
        assert_eq!(field_value(&form, SessionKey::Host), "example.com");
        assert_eq!(field_value(&form, SessionKey::Password), "secret");
        assert_eq!(field_value(&form, SessionKey::Port), "22");
        assert!(!form.help.contains("For S3:"));

        set_field(&mut form, SessionKey::Kind, "S3");
        sync_session_fields(&mut form);
        assert_eq!(
            field_value(&form, SessionKey::S3Endpoint),
            "http://minio:9000"
        );

        // Default ports follow the selected Type; custom ports are preserved.
        let mut form = form_for(&base_session(SessionKind::Ssh), "");
        set_field(&mut form, SessionKey::Kind, "RDP");
        sync_session_fields(&mut form);
        assert_eq!(field_value(&form, SessionKey::Port), "3389");
        set_field(&mut form, SessionKey::Port, "4000");
        sync_session_fields(&mut form);
        set_field(&mut form, SessionKey::Kind, "VNC");
        sync_session_fields(&mut form);
        assert_eq!(field_value(&form, SessionKey::Port), "4000");

        // Key path is auth-dependent for SSH/SFTP.
        let mut form = form_for(&base_session(SessionKind::Ssh), "");
        assert!(!field_keys(&form).contains(&SessionKey::KeyPath));
        set_field(&mut form, SessionKey::Auth, "key");
        sync_session_fields(&mut form);
        let keys = field_keys(&form);
        let auth_pos = keys
            .iter()
            .position(|k| *k == SessionKey::Auth)
            .unwrap();
        assert_eq!(keys[auth_pos + 1], SessionKey::KeyPath);
        set_field(&mut form, SessionKey::Auth, "password");
        sync_session_fields(&mut form);
        assert!(!field_keys(&form).contains(&SessionKey::KeyPath));
    }

    #[test]
    fn dynamic_fields_parse_and_clear_hidden_values() {
        let store = empty_store();

        let mut local = base_session(SessionKind::Local);
        local.local_cwd = " /tmp ".into();
        local.startup = " echo hi ".into();
        let parsed = build(&form_for(&local, ""), None, &store).unwrap();
        assert_eq!(parsed.kind, SessionKind::Local);
        assert_eq!(parsed.local_cwd, "/tmp");
        assert_eq!(parsed.startup, "echo hi");
        assert_eq!(parsed.host, "");
        assert_eq!(parsed.port, 0);
        assert_eq!(parsed.auth, AuthMethod::Agent);

        let mut serial = base_session(SessionKind::Serial);
        serial.host = " /dev/ttyUSB0 ".into();
        serial.serial_baud = 9600;
        let parsed = build(&form_for(&serial, ""), None, &store).unwrap();
        assert_eq!(parsed.host, "/dev/ttyUSB0");
        assert_eq!(parsed.serial_baud, 9600);
        assert_eq!(parsed.port, 0);

        let mut telnet = base_session(SessionKind::Telnet);
        telnet.host = " router.lab ".into();
        let parsed = build(&form_for(&telnet, ""), None, &store).unwrap();
        assert_eq!(parsed.host, "router.lab");
        assert_eq!(parsed.port, 23);
        assert_eq!(parsed.user, "");

        let mut rdp = base_session(SessionKind::Rdp);
        rdp.host = "win.lab".into();
        rdp.user = " admin ".into();
        rdp.auth = AuthMethod::Password;
        let parsed = build(&form_for(&rdp, ""), None, &store).unwrap();
        assert_eq!(parsed.host, "win.lab");
        assert_eq!(parsed.port, 3389);
        assert_eq!(parsed.user, "admin");
        assert_eq!(parsed.auth, AuthMethod::Password);

        let mut vnc = base_session(SessionKind::Vnc);
        vnc.host = "vnc.lab".into();
        vnc.port = 5901;
        vnc.user = "ignored".into();
        vnc.key_path = "/ignored/key".into();
        vnc.s3_endpoint = "http://ignored".into();
        let parsed = build(&form_for(&vnc, ""), None, &store).unwrap();
        assert_eq!(parsed.host, "vnc.lab");
        assert_eq!(parsed.port, 5901);
        assert_eq!(parsed.user, "");
        assert_eq!(parsed.key_path, "");
        assert_eq!(parsed.s3_endpoint, "");

        // Switching an existing SSH session to Local clears SSH/S3-only fields.
        let existing = base_session(SessionKind::Ssh);
        let mut form = form_for(&existing, "");
        set_field(&mut form, SessionKey::Kind, "Local");
        sync_session_fields(&mut form);
        set_field(&mut form, SessionKey::LocalCwd, "/var/tmp");
        sync_session_fields(&mut form);
        let parsed = build(&form, Some(&existing), &store).unwrap();
        assert_eq!(parsed.kind, SessionKind::Local);
        assert_eq!(parsed.local_cwd, "/var/tmp");
        assert_eq!(parsed.host, "");
        assert_eq!(parsed.user, "");
        assert_eq!(parsed.key_path, "");
        assert_eq!(parsed.s3_endpoint, "");
    }

    #[test]
    fn adding_multiple_sessions_keeps_all_ids_and_persists() {
        let dir = std::env::temp_dir().join(format!(
            "termect-sessions-test-{}",
            util::random_id()
        ));
        util::ensure_dir(&dir);
        let path = dir.join("sessions.toml");
        let mut store = SessionStore {
            sessions: Vec::new(),
            path: path.clone(),
        };

        let mut first_form = form_for(&base_session(SessionKind::Ssh), "");
        set_field(&mut first_form, SessionKey::Name, "alpha");
        set_field(&mut first_form, SessionKey::Host, "alpha.lab");
        let first = build(&first_form, None, &store).unwrap();

        let mut second_form = form_for(&base_session(SessionKind::Ssh), "");
        set_field(&mut second_form, SessionKey::Name, "beta");
        set_field(&mut second_form, SessionKey::Host, "beta.lab");
        let second = build(&second_form, None, &store).unwrap();

        assert!(!first.id.is_empty());
        assert!(!second.id.is_empty());
        assert_ne!(first.id, second.id);

        let first_id = store.update(first.clone()).unwrap();
        let second_id = store.update(second.clone()).unwrap();
        assert_eq!(first_id, first.id);
        assert_eq!(second_id, second.id);
        assert_eq!(store.sessions.len(), 2);
        assert_eq!(store.get(&first_id).unwrap().name, "alpha");
        assert_eq!(store.get(&second_id).unwrap().name, "beta");

        let persisted: SessionFile =
            toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(persisted.session.len(), 2);
        assert!(persisted
            .session
            .iter()
            .any(|s| s.name == "alpha" && s.id == first_id));
        assert!(persisted
            .session
            .iter()
            .any(|s| s.name == "beta" && s.id == second_id));

        // Editing an existing session updates it in place, without adding another.
        let mut edit_form = form_for(&first, "");
        set_field(&mut edit_form, SessionKey::Host, "alpha2.lab");
        let edited = build(&edit_form, Some(&first), &store).unwrap();
        assert_eq!(edited.id, first_id);
        let edited_id = store.update(edited).unwrap();
        assert_eq!(edited_id, first_id);
        assert_eq!(store.sessions.len(), 2);
        assert_eq!(store.get(&first_id).unwrap().host, "alpha2.lab");

        // A caller that supplies an empty id still gets a fresh entry.
        let mut direct = base_session(SessionKind::Local);
        direct.id.clear();
        direct.name = "gamma".into();
        let gamma_id = store.update(direct).unwrap();
        assert!(!gamma_id.is_empty());
        assert_eq!(store.sessions.len(), 3);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_kind_all_includes_s3() {
        assert_eq!(SessionKind::ALL.len(), 8);
        assert!(SessionKind::ALL.contains(&SessionKind::S3));
        assert_eq!(SessionKind::from_label("aws"), SessionKind::S3);
        assert_eq!(SessionKind::from_label("s3"), SessionKind::S3);
    }

    #[test]
    fn quick_connect_uses_port_field_and_target_fallback() {
        assert_eq!(
            parse_quick_connect_fields("bob@example.com", "2222").unwrap(),
            ("bob".into(), "example.com".into(), 2222)
        );
        assert_eq!(
            parse_quick_connect_fields("example.com", "").unwrap(),
            ("".into(), "example.com".into(), 22)
        );
        assert_eq!(
            parse_quick_connect_fields("root@example.com:2200", "22").unwrap(),
            ("root".into(), "example.com".into(), 2200)
        );
        assert_eq!(
            parse_quick_connect_fields("root@example.com:2200", "2201").unwrap(),
            ("root".into(), "example.com".into(), 2201)
        );
        assert_eq!(
            parse_quick_connect_fields("u@[::1]", "2222").unwrap(),
            ("u".into(), "::1".into(), 2222)
        );
        assert!(parse_quick_connect_fields("host", "0").is_err());
        assert!(parse_quick_connect_fields("host", "abc").is_err());
        assert!(parse_quick_connect_fields("host", "70000").is_err());
        assert!(parse_quick_connect_fields("bad host", "22").is_err());
        assert!(parse_quick_connect_fields("", "22").is_err());
    }
}
