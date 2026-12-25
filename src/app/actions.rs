use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use crate::input::Action;
use crate::secrets::VaultState;
use crate::session::{AuthMethod, Session, SessionKind};
use crate::ssh;
use crate::term::TerminalPane;
use crate::tools::Tool;
use crate::util;

use super::{
    App, Confirm, ConfirmAction, DropZone, Focus, FormKind, FormState, Modal, PaletteItem, Pending,
    SidebarRow, TabKind,
};

const ABOUT_MAINTAINER: &str = "Arifcse21";
const ABOUT_EMAIL: &str = "ping@arifcse21.com";
/// Solana network donation wallet address.
const SOLANA_DONATION_WALLET: &str = "A8qJWveDexeEtEzp8iXs7bG4451Dfqzpijg8GRqjhAvW";

pub fn about_body() -> String {
    let donate = if SOLANA_DONATION_WALLET.is_empty() {
        "Donate (Solana): address coming soon".to_string()
    } else {
        format!("Donate (Solana): {SOLANA_DONATION_WALLET}")
    };
    format!(
        "Termect {}\n\nAn all-in-one workspace, in the terminal.\n\n• Tabs with local shells, SSH, telnet, serial and network tools\n• SFTP and S3 file browsers with upload/download\n• SSH port forwarding manager (-L / -R / -D)\n• Encrypted credential vault (Argon2id + ChaCha20-Poly1305)\n• Multi-exec, session logging, snippets, command palette, mouse support\n\nBuilt with Rust, ratatui and OpenSSH.\n\nMaintainer: {}\nEmail: {}\n{}",
        env!("CARGO_PKG_VERSION"),
        ABOUT_MAINTAINER,
        ABOUT_EMAIL,
        donate
    )
}

pub fn askpass_remove_keys() -> Vec<String> {
    ["SSH_ASKPASS", "SSH_ASKPASS_REQUIRE", "TERMECT_ASKPASS_SECRET"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

fn session_has_stored_password(session: &Session) -> bool {
    session.auth == AuthMethod::Password
        && matches!(
            session.kind,
            SessionKind::Ssh | SessionKind::Sftp | SessionKind::Rdp | SessionKind::S3
        )
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut chars = haystack.chars();
    for n in needle.chars() {
        if n.is_whitespace() {
            continue;
        }
        if !chars.any(|c| c == n) {
            return false;
        }
    }
    true
}

/// Candidate FreeRDP binaries, including the versioned v3 names used by
/// current distro packages (e.g. Arch ships `xfreerdp3` / `wlfreerdp3`).
fn rdp_clients(
    host: &str,
    port: u16,
    user: &str,
    password: bool,
) -> Vec<(String, Vec<String>)> {
    let user = user.trim();
    let mut args = vec![format!("/v:{host}:{port}")];
    // Always pass /u:, even when empty: otherwise FreeRDP prompts for a
    // Username on the controlling terminal and exits immediately because
    // Termect redirects the child's stdin/stderr.
    args.push(format!("/u:{user}"));
    args.push("/cert:ignore".into());
    if password {
        // FreeRDP 3 otherwise tries to read the password from a TTY and
        // immediately exits when launched from a TUI with stdin redirected.
        // /from-stdin also keeps the password out of the process list.
        args.push("/from-stdin".into());
        // FreeRDP also prompts for a domain when none is supplied (which
        // fails without a TTY). A backslash in the user name supplies it.
        if !user.contains('\\') {
            args.push("/d:".into());
        }
    }

    let wayland_only = std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var_os("DISPLAY").is_none();
    let names = if wayland_only {
        ["wlfreerdp3", "wlfreerdp", "xfreerdp3", "xfreerdp"]
    } else {
        ["xfreerdp3", "xfreerdp", "wlfreerdp3", "wlfreerdp"]
    };
    names
        .into_iter()
        .map(|name| (name.to_string(), args.clone()))
        .collect()
}

impl App {
    pub fn resolve_password_for(&self, session: &Session) -> Option<String> {
        if session.auth == AuthMethod::Password {
            self.vault.get(&session.vault_password_key())
        } else {
            None
        }
    }

    // ---- action dispatch ---------------------------------------------------

    pub fn dispatch(&mut self, action: Action) {
        match action {
            Action::Noop => {}
            Action::Quit => self.request_quit(),
            Action::Help => self.modal = Modal::Help,
            Action::Palette => self.open_palette(),
            Action::Menu => self.open_menu(None),
            Action::About => {
                self.modal_text.reset();
                self.modal = Modal::Message {
                    title: "About Termect".into(),
                    body: about_body(),
                    error: false,
                };
            }
            Action::NewTab => self.open_local_tab(None),
            Action::NewSession => self.open_session_form(None),
            Action::EditSession => self.edit_selected_session(),
            Action::DeleteSession => self.delete_selected_session(),
            Action::OpenSelected => self.open_selected_session(),
            Action::QuickConnect => self.open_quick_connect_form(),
            Action::ImportSshConfig => self.import_ssh_config(),
            Action::NextTab => self.next_tab(),
            Action::PrevTab => self.prev_tab(),
            Action::SelectTab(n) => self.select_tab_n(n),
            Action::CloseTab => {
                if let Some(tab) = self.active_tab() {
                    let id = tab.id;
                    self.request_close_tab(id);
                } else {
                    self.toast_err("No tab to close");
                }
            }
            Action::SplitDown => self.split_active_new_local(DropZone::Bottom),
            Action::SplitRight => self.split_active_new_local(DropZone::Right),
            Action::NextPane => self.focus_relative_pane(1),
            Action::PrevPane => self.focus_relative_pane(-1),
            Action::Reconnect => self.reconnect_active(),
            Action::RenameTab => self.open_rename_tab_form(),
            Action::ToggleLog => self.toggle_logging(),
            Action::ClearScrollback => {
                if let Some(pane) = self.active_pane_mut() {
                    pane.scroll_to_bottom();
                    pane.clear_scrollback();
                    self.toast_info("Scrollback cleared");
                } else {
                    self.toast_err("No active terminal");
                }
            }
            Action::ToggleMulti => {
                if self.tabs.is_empty() {
                    self.toast_err("No tabs open");
                } else if !self.multi_exec && self.broadcast_count() < 2 {
                    self.toast_err("Multi-exec needs at least two live session tabs");
                } else {
                    self.multi_exec = !self.multi_exec;
                    let n = self.broadcast_count();
                    if self.multi_exec {
                        self.toast_info(format!("Multi-exec ON — keyboard input goes to {n} tabs"));
                    } else {
                        self.toast_info("Multi-exec OFF");
                    }
                }
            }
            Action::Copy => self.copy_selection(),
            Action::Paste => self.paste_clipboard(),
            Action::ScrollUp => self.scroll_active(|p| p.scroll_up(1)),
            Action::ScrollDown => self.scroll_active(|p| p.scroll_down(1)),
            Action::PageUp => {
                let page = self
                    .active_tab()
                    .map(|t| t.pane.rows.saturating_sub(1) as usize)
                    .unwrap_or(20);
                self.scroll_active(move |p| p.scroll_up(page));
            }
            Action::PageDown => {
                let page = self
                    .active_tab()
                    .map(|t| t.pane.rows.saturating_sub(1) as usize)
                    .unwrap_or(20);
                self.scroll_active(move |p| p.scroll_down(page));
            }
            Action::ScrollTop => self.scroll_active(|p| p.scroll_to_top()),
            Action::ScrollBottom => self.scroll_active(|p| p.scroll_to_bottom()),
            Action::ToggleSidebar => {
                self.sidebar_visible = !self.sidebar_visible;
                self.cfg.sidebar = self.sidebar_visible;
                if !self.sidebar_visible && self.focus == Focus::Sidebar {
                    self.focus = Focus::Terminal;
                }
                let msg = if self.sidebar_visible { "Sidebar shown" } else { "Sidebar hidden" };
                self.toast_info(msg);
            }
            Action::ToggleFiles => self.toggle_files(),
            Action::ToggleTheme => {
                self.theme = self.theme.next();
                self.cfg.theme = self.theme.name.to_string();
                let name = self.theme.name;
                self.toast_info(format!("Theme: {name}"));
            }
            Action::FocusNext => self.focus_next(),
            Action::FocusSidebar => {
                if self.sidebar_visible {
                    self.focus = Focus::Sidebar;
                } else {
                    self.toast_info("Sidebar is hidden (F2 to show)");
                }
            }
            Action::FocusTerminal => self.focus = Focus::Terminal,
            Action::FocusFiles => {
                if self.files.is_some() {
                    self.focus = Focus::Files;
                } else {
                    self.toast_info("No file browser open (F3 on an SSH/SFTP tab or open an S3 session)");
                }
            }
            Action::RefreshFiles => self.files_refresh(),
            Action::Upload => self.files_begin_upload(),
            Action::Download => self.files_begin_download(),
            Action::NewDir => self.files_begin_mkdir(),
            Action::DeleteFile => self.files_begin_delete(),
            Action::RenameFile => self.files_begin_rename(),
            Action::ToggleHidden => self.files_toggle_hidden(),
            Action::Tunnels => {
                self.tunnel_sel = 0;
                self.modal = Modal::Tunnels;
            }
            Action::NewTunnel => self.open_tunnel_form(None),
            Action::Tool(t) => self.open_tool_form(t),
            Action::NewSnippet => self.open_snippet_form(None),
            Action::RunSnippet(id) => self.run_snippet(&id),
            Action::OpenSession(id) => self.open_session_by_id(&id),
            Action::LockVault => self.lock_vault(),
            Action::UnlockVault => self.unlock_vault(),
            Action::SetMasterPassword => self.open_vault_change_form(),
        }
    }

    fn scroll_active<F: FnOnce(&mut TerminalPane)>(&mut self, f: F) {
        if let Some(tab) = self.tabs.get_mut(self.active) {
            f(&mut tab.pane);
        }
    }

    // ---- quit / close ------------------------------------------------------

    pub fn request_quit(&mut self) {
        if self.cfg.confirm_close && self.tabs.iter().any(|t| t.pane.is_alive()) {
            self.modal = Modal::Confirm(Confirm {
                title: "Quit Termect".into(),
                body: "Quit and close all tabs, sessions and tunnels?".into(),
                action: ConfirmAction::Quit,
            });
        } else {
            self.should_quit = true;
        }
    }

    pub fn request_close_tab(&mut self, tab_id: usize) {
        let Some(idx) = self.tab_index_by_id(tab_id) else { return };
        let tab = &self.tabs[idx];
        let multi_pane = self
            .workspace_index_for_tab(tab_id)
            .and_then(|ws_idx| self.workspaces.get(ws_idx))
            .map(|workspace| workspace.pane_count() > 1)
            .unwrap_or(false);
        if self.cfg.confirm_close && tab.pane.is_alive() {
            let title = tab.title.clone();
            self.modal = Modal::Confirm(Confirm {
                title: if multi_pane { "Close pane" } else { "Close tab" }.into(),
                body: format!("Close ‘{title}’? The running process will be terminated."),
                action: ConfirmAction::CloseTab(tab_id),
            });
        } else {
            self.close_tab_by_id(tab_id);
        }
    }

    pub fn request_close_workspace(&mut self, workspace_id: usize) {
        let Some(ws_idx) = self.workspace_index_by_id(workspace_id) else {
            return;
        };
        let workspace = &self.workspaces[ws_idx];
        let pane_ids = workspace.pane_ids();
        let pane_count = pane_ids.len();
        let running = pane_ids
            .iter()
            .filter_map(|id| self.tab_index_by_id(*id))
            .filter(|idx| self.tabs[*idx].pane.is_alive())
            .count();
        if self.cfg.confirm_close && running > 0 {
            let title = self
                .workspace_focused_tab(workspace)
                .map(|tab| tab.title.clone())
                .unwrap_or_else(|| "workspace".to_string());
            let body = if pane_count > 1 {
                format!(
                    "Close workspace ‘{title}’ with {pane_count} panes? Running processes will be terminated."
                )
            } else {
                format!("Close ‘{title}’? The running process will be terminated.")
            };
            self.modal = Modal::Confirm(Confirm {
                title: if pane_count > 1 {
                    "Close workspace"
                } else {
                    "Close tab"
                }
                .into(),
                body,
                action: ConfirmAction::CloseWorkspace(workspace_id),
            });
        } else {
            self.close_workspace_by_id(workspace_id);
        }
    }

    pub fn close_tab_by_id(&mut self, tab_id: usize) {
        let Some(idx) = self.tab_index_by_id(tab_id) else { return };
        let Some(ws_idx) = self.workspace_index_for_tab(tab_id) else {
            // Defensive fallback for a pane that somehow lost its workspace.
            let mut tab = self.tabs.remove(idx);
            tab.pane.shutdown();
            self.reconcile_active();
            self.ensure_files_for_active();
            return;
        };
        let workspace_id = self.workspaces[ws_idx].id;
        if self.workspaces[ws_idx].pane_count() <= 1 {
            self.close_workspace_by_id(workspace_id);
            return;
        }

        let active_id = self.tabs.get(self.active).map(|tab| tab.id);
        let was_focused = self.workspaces[ws_idx].focused == tab_id;
        if was_focused {
            self.workspaces[ws_idx].layout.remove_leaf(tab_id);
            let new_focus = self.workspaces[ws_idx].layout.first_pane();
            self.workspaces[ws_idx].focused = new_focus;
        } else {
            self.workspaces[ws_idx].layout.remove_leaf(tab_id);
        }

        let mut tab = self.tabs.remove(idx);
        tab.pane.shutdown();
        if self.files.as_ref().map(|f| f.tab_id) == Some(tab_id) {
            self.files = None;
        }
        if active_id == Some(tab_id) {
            self.active_workspace = ws_idx;
            let focused = self.workspaces[ws_idx].focused;
            self.active = self.tab_index_by_id(focused).unwrap_or(0);
        } else if let Some(active_id) = active_id {
            if let Some(active_idx) = self.tab_index_by_id(active_id) {
                self.active = active_idx;
            }
        }
        self.reconcile_active();
        if self.files.is_none() && self.focus == Focus::Files {
            self.focus = Focus::Terminal;
        }
        self.ensure_files_for_active();
        self.toast_info(format!("Closed pane ‘{}’", tab.title));
    }

    pub fn close_workspace_by_id(&mut self, workspace_id: usize) {
        let Some(ws_idx) = self.workspace_index_by_id(workspace_id) else {
            return;
        };
        if self
            .tab_drag
            .as_ref()
            .map(|drag| drag.workspace == workspace_id)
            .unwrap_or(false)
        {
            self.tab_drag = None;
            self.drop_preview = None;
        }
        let active_id = self.tabs.get(self.active).map(|tab| tab.id);
        let workspace = self.workspaces.remove(ws_idx);
        let pane_ids = workspace.pane_ids();
        let title = self
            .tabs
            .iter()
            .find(|tab| pane_ids.contains(&tab.id))
            .map(|tab| tab.title.clone())
            .unwrap_or_else(|| "workspace".to_string());
        let pane_count = pane_ids.len();
        for tab_id in pane_ids {
            if let Some(idx) = self.tab_index_by_id(tab_id) {
                let mut tab = self.tabs.remove(idx);
                tab.pane.shutdown();
            }
            if self.files.as_ref().map(|f| f.tab_id) == Some(tab_id) {
                self.files = None;
            }
        }

        if self.workspaces.is_empty() {
            self.active = 0;
            self.active_workspace = 0;
        } else if let Some(active_id) = active_id {
            if let Some(active_idx) = self.tab_index_by_id(active_id) {
                self.active = active_idx;
                let active_ws = self
                    .workspace_index_for_tab(active_id)
                    .unwrap_or(ws_idx.min(self.workspaces.len() - 1));
                self.active_workspace = active_ws;
            } else {
                self.active_workspace = ws_idx.min(self.workspaces.len() - 1);
            }
        } else {
            self.active_workspace = ws_idx.min(self.workspaces.len() - 1);
        }
        self.reconcile_active();
        if self.files.is_none() && self.focus == Focus::Files {
            self.focus = Focus::Terminal;
        }
        self.ensure_files_for_active();
        if pane_count > 1 {
            self.toast_info(format!("Closed workspace ‘{title}’ ({pane_count} panes)"));
        } else {
            self.toast_info(format!("Closed tab ‘{title}’"));
        }
    }

    pub fn confirm_action(&mut self, action: ConfirmAction) {
        match action {
            ConfirmAction::Quit => {
                self.modal = Modal::None;
                self.should_quit = true;
            }
            ConfirmAction::CloseTab(id) => {
                self.modal = Modal::None;
                self.close_tab_by_id(id);
            }
            ConfirmAction::CloseWorkspace(id) => {
                self.modal = Modal::None;
                self.close_workspace_by_id(id);
            }
            ConfirmAction::DeleteSession(id) => {
                self.modal = Modal::None;
                self.delete_session_confirmed(&id);
            }
            ConfirmAction::DeleteTunnel(id) => {
                self.modal = Modal::Tunnels;
                self.tunnel_mgr.stop(&id);
                self.tunnels.remove(&id);
                if self.tunnel_sel >= self.tunnels.tunnels.len() {
                    self.tunnel_sel = self.tunnels.tunnels.len().saturating_sub(1);
                }
                self.toast_info("Tunnel deleted");
            }
            ConfirmAction::DeleteFile {
                tab_id,
                dir,
                name,
                is_dir,
            } => {
                self.modal = Modal::None;
                self.files_delete_remote(tab_id, &dir, &name, is_dir);
            }
        }
    }

    // ---- tabs / sessions ---------------------------------------------------

    pub fn open_local_tab(&mut self, cwd: Option<&str>) {
        let dir = cwd
            .filter(|s| !s.is_empty())
            .map(|s| util::expand_tilde(s).display().to_string())
            .unwrap_or_else(|| util::home().display().to_string());
        let argv = vec![util::shell()];
        let pane = match TerminalPane::spawn(
            &argv,
            &[],
            &askpass_remove_keys(),
            Some(&dir),
            30,
            100,
            self.cfg.scrollback,
        ) {
            Ok(p) => p,
            Err(e) => {
                self.error_box("Cannot start shell", format!("{e:#}"));
                return;
            }
        };
        let title = if dir == util::home().display().to_string() {
            "local".to_string()
        } else {
            Path::new(&dir)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "local".into())
        };
        self.add_tab(title, TabKind::Local, pane, argv, Some(dir), None, None);
    }

    pub fn open_local_session(&mut self, session: &Session) {
        let dir = if session.local_cwd.trim().is_empty() {
            util::home().display().to_string()
        } else {
            util::expand_tilde(session.local_cwd.trim()).display().to_string()
        };
        let command = session.startup.trim();
        let argv = if command.is_empty() {
            vec![util::shell()]
        } else {
            // Run the user's single-line command through their shell so
            // pipes, chains, ~ and shell syntax work.
            vec![util::shell(), "-c".into(), command.to_string()]
        };
        let pane = match TerminalPane::spawn(
            &argv,
            &[],
            &askpass_remove_keys(),
            Some(&dir),
            30,
            100,
            self.cfg.scrollback,
        ) {
            Ok(p) => p,
            Err(e) => {
                self.error_box("Cannot start shell", format!("{e:#}"));
                return;
            }
        };
        self.add_tab(
            session.display_name(),
            TabKind::Local,
            pane,
            argv,
            Some(dir),
            Some(session.id.clone()),
            None,
        );
    }

    pub fn open_session_by_id(&mut self, id: &str) {
        let Some(session) = self.sessions.get(id).cloned() else {
            self.toast_err("Session not found");
            return;
        };
        self.open_session(session);
    }

    pub fn open_selected_session(&mut self) {
        if let Some(group) = self.selected_group.clone() {
            self.toggle_group(&group);
            return;
        }
        let Some(session) = self.selected_session().cloned() else {
            self.toast_err("No session selected — press n in the sidebar to create one");
            return;
        };
        self.open_session(session);
    }

    pub fn quick_connect_target(&mut self, target: &str) {
        let (user, host, port) = ssh::parse_target(target);
        if host.trim().is_empty() {
            self.toast_err("Enter a target like user@host:port");
            return;
        }
        let name = {
            let base = if user.is_empty() { host.clone() } else { format!("{user}@{host}") };
            if port == 22 { base } else { format!("{base}:{port}") }
        };
        let session = Session {
            name,
            kind: SessionKind::Ssh,
            host,
            port,
            user,
            auth: AuthMethod::Agent,
            compression: true,
            keepalive: 30,
            ..Default::default()
        };
        self.open_session(session);
    }

    pub fn open_session(&mut self, session: Session) {
        match session.kind {
            SessionKind::Local => self.open_local_session(&session),
            SessionKind::Telnet | SessionKind::Serial => self.open_other_session(&session),
            SessionKind::Rdp => self.open_rdp_session(session),
            SessionKind::Vnc => self.launch_external(&session, None),
            SessionKind::S3 => self.open_s3_session(session),
            SessionKind::Ssh | SessionKind::Sftp => {
                if session.auth == AuthMethod::Password {
                    let key = session.vault_password_key();
                    match &self.vault {
                        VaultState::Unlocked(v) => {
                            let pw = v.get(&key).map(|s| s.to_string());
                            if pw.is_none() {
                                self.toast_info(format!(
                                    "No stored password for ‘{}’ — log in in the terminal",
                                    session.display_name()
                                ));
                            }
                            self.open_ssh_session(&session, pw);
                        }
                        VaultState::Locked => {
                            self.open_vault_unlock(Some(Pending::OpenSession { session }));
                        }
                        VaultState::Missing => {
                            self.open_vault_create(Some(Pending::OpenSession { session }));
                        }
                    }
                } else {
                    self.open_ssh_session(&session, None);
                }
            }
        }
    }

    fn open_rdp_session(&mut self, session: Session) {
        if session.auth != AuthMethod::Password {
            self.open_rdp_password_form(session);
            return;
        }
        let key = session.vault_password_key();
        match &self.vault {
            VaultState::Unlocked(v) => {
                if let Some(pw) = v.get(&key).map(|s| s.to_string()) {
                    self.launch_external(&session, Some(&pw));
                } else {
                    self.open_rdp_password_form(session);
                }
            }
            VaultState::Locked => self.open_vault_unlock(Some(Pending::OpenSession { session })),
            VaultState::Missing => self.open_vault_create(Some(Pending::OpenSession { session })),
        }
    }

    fn open_s3_session(&mut self, session: Session) {
        let has_key = !session.s3_access_key.trim().is_empty();
        if session.auth == AuthMethod::Password && !has_key {
            self.error_box(
                "S3 access key missing",
                "Edit the session and enter the S3 access key ID (put the secret access key in Password).",
            );
            return;
        }
        if has_key {
            let key = session.vault_password_key();
            match &self.vault {
                VaultState::Unlocked(v) => {
                    if let Some(secret) = v.get(&key).map(|s| s.to_string()) {
                        self.open_s3_browser(&session, Some(secret));
                    } else {
                        self.open_s3_secret_form(session);
                    }
                }
                VaultState::Locked if session.auth == AuthMethod::Password => {
                    self.open_vault_unlock(Some(Pending::OpenSession { session }));
                }
                VaultState::Missing if session.auth == AuthMethod::Password => {
                    self.open_vault_create(Some(Pending::OpenSession { session }));
                }
                _ => self.open_s3_secret_form(session),
            }
        } else {
            // Empty access key: use the profile / default AWS credential chain.
            self.open_s3_browser(&session, None);
        }
    }

    fn open_s3_secret_form(&mut self, session: Session) {
        let key = session.s3_access_key.trim().to_string();
        let help = format!(
            "Secret access key for access key ID {key} — used for this browser session only. To store it in the vault, edit the session and enter it in the Password field (Auth becomes password)."
        );
        let fields = vec![super::Field::secret(
            "S3 secret access key",
            "",
            "required for an explicit access key",
        )];
        self.modal = Modal::Form(FormState::new(
            &format!("S3 login · {}", session.display_name()),
            FormKind::S3Secret {
                session: Box::new(session),
            },
            fields,
            &help,
        ));
    }

    pub fn open_s3_browser(&mut self, session: &Session, secret: Option<String>) {
        let exe = match crate::s3::aws_exe() {
            Ok(exe) => exe,
            Err(e) => {
                self.error_box("AWS CLI not found", e);
                return;
            }
        };
        let spec = crate::s3::spec_from_session(session, secret, exe);
        let start = crate::s3::normalize_path(&session.s3_bucket);
        self.files = Some(super::FileBrowser::new_s3(
            session.display_name(),
            spec,
            start,
        ));
        self.files_open = true;
        self.focus = Focus::Files;
        self.files_request_list(None);
        self.toast_info(format!(
            "S3 file browser opened · {}",
            session.display_name()
        ));
    }

    fn open_rdp_password_form(&mut self, session: Session) {
        let help = format!(
            "Password for {}@{} — used for this launch only. To store it in the vault, edit the session and enter it in the Password field.",
            session.user.trim(),
            session.host.trim()
        );
        let fields = vec![super::Field::secret(
            "RDP password",
            "",
            "required by the FreeRDP client",
        )];
        self.modal = Modal::Form(FormState::new(
            &format!("RDP login · {}", session.display_name()),
            FormKind::RdpPassword {
                session: Box::new(session),
            },
            fields,
            &help,
        ));
    }

    pub fn open_ssh_session(&mut self, session: &Session, password: Option<String>) {
        let spec = ssh::spec_from_session(session, password);
        let startup = spec.startup.clone();
        let cmd = if startup.trim().is_empty() {
            None
        } else {
            Some(startup.as_str())
        };
        let argv = ssh::ssh_argv(&spec, &self.cfg, true, cmd);
        let envs = ssh::askpass_env(&spec);
        let pane = match TerminalPane::spawn(
            &argv,
            &envs,
            &askpass_remove_keys(),
            None,
            30,
            100,
            self.cfg.scrollback,
        ) {
            Ok(p) => p,
            Err(e) => {
                self.error_box(
                    "Cannot start SSH",
                    format!("{e:#}\n\nIs OpenSSH installed (package `openssh`)?\nCommand: {}", argv.join(" ")),
                );
                return;
            }
        };
        let is_sftp = session.kind == SessionKind::Sftp;
        self.add_tab(
            session.display_name(),
            TabKind::Ssh,
            pane,
            argv,
            None,
            Some(session.id.clone()),
            Some(spec),
        );
        if is_sftp {
            self.files_open = true;
            self.ensure_files_for_active();
            if self.files.is_some() {
                self.focus = Focus::Files;
            }
        }
    }

    fn open_other_session(&mut self, session: &Session) {
        let port = session.effective_port();
        let host = session.host.trim().to_string();
        let argv: Vec<String> = match session.kind {
            SessionKind::Telnet => {
                let Some(exe) = util::which("telnet") else {
                    self.error_box(
                        "Telnet client not found",
                        "Install a telnet client (e.g. `inetutils` or `telnet` on Arch) and try again.\n\nTip: prefer SSH whenever possible.",
                    );
                    return;
                };
                vec![exe.display().to_string(), host, port.to_string()]
            }
            SessionKind::Serial => {
                let baud = if session.serial_baud == 0 { 115_200 } else { session.serial_baud };
                let baud_s = baud.to_string();
                if let Some(p) = util::which("picocom") {
                    vec![p.display().to_string(), "-b".into(), baud_s, host]
                } else if let Some(p) = util::which("screen") {
                    vec![p.display().to_string(), host, baud_s]
                } else if let Some(p) = util::which("minicom") {
                    vec![p.display().to_string(), "-D".into(), host, "-b".into(), baud_s]
                } else {
                    self.error_box(
                        "No serial terminal found",
                        "Install `picocom`, `screen` or `minicom` to open serial consoles.",
                    );
                    return;
                }
            }
            _ => return,
        };
        let pane = match TerminalPane::spawn(
            &argv,
            &[],
            &askpass_remove_keys(),
            None,
            30,
            100,
            self.cfg.scrollback,
        ) {
            Ok(p) => p,
            Err(e) => {
                self.error_box("Cannot start session", format!("{e:#}"));
                return;
            }
        };
        self.add_tab(
            session.display_name(),
            TabKind::Tool,
            pane,
            argv,
            None,
            Some(session.id.clone()),
            None,
        );
        self.focus = Focus::Terminal;
    }

    pub(super) fn launch_external(&mut self, session: &Session, password: Option<&str>) {
        if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
            self.error_box(
                "No graphical display",
                format!(
                    "{} sessions launch an external GUI client, but neither DISPLAY nor WAYLAND_DISPLAY is set.",
                    session.kind.label()
                ),
            );
            return;
        }
        let host = session.host.trim().to_string();
        let port = session.effective_port();
        let rdp_password = if session.kind == SessionKind::Rdp {
            password
        } else {
            None
        };
        let candidates: Vec<(String, Vec<String>)> = match session.kind {
            SessionKind::Rdp => rdp_clients(&host, port, &session.user, rdp_password.is_some()),
            SessionKind::Vnc => {
                let display = port.saturating_sub(5900);
                let target = format!("{host}:{display}");
                vec![("vncviewer".to_string(), vec![target])]
            }
            _ => Vec::new(),
        };
        for (prog, args) in &candidates {
            if util::which(prog).is_some() {
                let mut cmd = Command::new(prog);
                cmd.args(args)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                if rdp_password.is_some() {
                    cmd.stdin(Stdio::piped());
                } else {
                    cmd.stdin(Stdio::null());
                }
                match cmd.spawn() {
                    Ok(mut child) => {
                        if let Some(pw) = rdp_password {
                            if let Some(mut stdin) = child.stdin.take() {
                                if let Err(e) = stdin.write_all(format!("{pw}\n").as_bytes()) {
                                    let _ = child.kill();
                                    self.error_box(
                                        "Cannot pass password to FreeRDP",
                                        format!("{prog}: {e}"),
                                    );
                                    return;
                                }
                            }
                        }
                        self.toast_info(format!("Launched {prog} for {}", session.display_name()));
                    }
                    Err(e) => {
                        self.error_box("Cannot launch external client", format!("{prog}: {e}"));
                    }
                }
                return;
            }
        }
        let hint = match session.kind {
            SessionKind::Rdp => "Install `freerdp` (xfreerdp3/xfreerdp or wlfreerdp3/wlfreerdp) to open RDP sessions.",
            _ => "Install `tigervnc` (vncviewer) to open VNC sessions.",
        };
        self.error_box(
            &format!("{} client not found", session.kind.label()),
            format!("{hint}\n\nTermect launches the external GUI client because RDP/VNC need a graphical display."),
        );
    }

    pub fn reconnect_active(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            self.toast_err("No active tab to reconnect");
            return;
        };
        let title = tab.title.clone();
        let (argv, envs, cwd) = if let Some(spec) = &tab.ssh {
            let startup = spec.startup.clone();
            let cmd = if startup.trim().is_empty() {
                None
            } else {
                Some(startup.as_str())
            };
            (
                ssh::ssh_argv(spec, &self.cfg, true, cmd),
                ssh::askpass_env(spec),
                None,
            )
        } else {
            (tab.argv.clone(), Vec::new(), tab.cwd.clone())
        };
        let pane = match TerminalPane::spawn(
            &argv,
            &envs,
            &askpass_remove_keys(),
            cwd.as_deref(),
            30,
            100,
            self.cfg.scrollback,
        ) {
            Ok(p) => p,
            Err(e) => {
                self.error_box("Cannot reconnect", format!("{e:#}"));
                return;
            }
        };
        if let Some(tab) = self.tabs.get_mut(self.active) {
            let old = std::mem::replace(&mut tab.pane, pane);
            drop(old);
            tab.logging = false;
            tab.bell = false;
            tab.created = Instant::now();
            tab.stats = None;
            tab.stats_rx = None;
            tab.stats_last_poll = None;
        }
        self.toast_info(format!("Reconnecting ‘{title}’…"));
    }

    pub fn toggle_logging(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            self.toast_err("No active tab");
            return;
        };
        if tab.logging {
            if let Some(tab) = self.tabs.get_mut(self.active) {
                tab.pane.stop_log();
                tab.logging = false;
            }
            let msg = if let Some(t) = self.tabs.get(self.active) {
                format!("Stopped logging ‘{}’", t.title)
            } else {
                "Stopped logging".to_string()
            };
            self.toast_info(msg);
            return;
        }
        let title = tab.title.clone();
        let path = self
            .log_dir()
            .join(format!("{}-{}.log", util::sanitize_filename(&title), util::now_stamp()));
        let header = format!(
            "=== Termect session log: {title} — started {} ===",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
        );
        let res = self
            .tabs
            .get_mut(self.active)
            .map(|tab| tab.pane.start_log(&path, &header));
        match res {
            Some(Ok(())) => {
                if let Some(tab) = self.tabs.get_mut(self.active) {
                    tab.logging = true;
                }
                self.toast_info(format!("Logging ‘{title}’ to {}", path.display()));
            }
            Some(Err(e)) => self.toast_err(format!("Cannot open log file: {e}")),
            None => self.toast_err("No active tab"),
        }
    }

    pub fn copy_text_to_clipboard(&mut self, text: &str) {
        let backend = util::clipboard_copy(text);
        let n = text.chars().count();
        let msg = if backend == "OSC 52" {
            format!("Copied {n} characters (OSC 52 clipboard)")
        } else {
            format!("Copied {n} characters to clipboard")
        };
        self.toast_info(msg);
    }

    pub fn copy_selection(&mut self) {
        let text = self
            .active_tab_mut()
            .and_then(|t| t.pane.selection_text());
        match text {
            Some(t) if !t.is_empty() => self.copy_text_to_clipboard(&t),
            _ => self.toast_err("Nothing selected — drag the mouse over terminal text first"),
        }
    }

    /// Copy selected text from a Message modal (About, errors, etc.). Returns
    /// true when there was a non-empty selection to copy.
    pub fn copy_modal_selection(&mut self) -> bool {
        let Some(sel) = self.modal_text.selection else {
            return false;
        };
        let text = super::selected_text(&self.modal_text.lines, sel);
        if text.is_empty() {
            return false;
        }
        self.copy_text_to_clipboard(&text);
        true
    }

    pub fn paste_clipboard(&mut self) {
        match util::clipboard_paste() {
            Ok(text) if text.is_empty() => self.toast_info("Clipboard is empty"),
            Ok(text) => self.handle_paste(&text),
            Err(e) => self.toast_err(e),
        }
    }

    // ---- sidebar -----------------------------------------------------------

    fn edit_selected_session(&mut self) {
        let Some(session) = self.selected_session().cloned() else {
            self.toast_err("Select a session in the sidebar first (F2)");
            return;
        };
        self.open_session_form(Some(&session));
    }

    fn delete_selected_session(&mut self) {
        let Some(session) = self.selected_session().cloned() else {
            self.toast_err("Select a session in the sidebar first (F2)");
            return;
        };
        let name = session.display_name();
        let has_stored_password = session_has_stored_password(&session)
            && !matches!(self.vault, VaultState::Missing);
        let password_removable = self.vault_password_removable(&session);
        let body = if has_stored_password && password_removable {
            let unlock_note = if matches!(self.vault, VaultState::Locked) {
                "\nYou will be asked to unlock the vault to delete it."
            } else {
                ""
            };
            format!(
                "Delete session ‘{name}’?\nThis removes it from sessions.toml and deletes its stored password from the vault.{unlock_note}"
            )
        } else if has_stored_password {
            format!(
                "Delete session ‘{name}’?\nThis removes it from sessions.toml. Its stored password is still used by another session and will be kept."
            )
        } else {
            format!("Delete session ‘{name}’?\nThis removes it from sessions.toml.")
        };
        self.modal = Modal::Confirm(Confirm {
            title: "Delete session".into(),
            body,
            action: ConfirmAction::DeleteSession(session.id),
        });
    }

    fn delete_session_confirmed(&mut self, id: &str) {
        let Some(session) = self.sessions.get(id).cloned() else {
            self.toast_err("Session not found");
            return;
        };
        if self.vault_password_removable(&session) && matches!(self.vault, VaultState::Locked) {
            self.open_vault_unlock(Some(Pending::DeleteSession { id: id.to_string() }));
            return;
        }
        self.delete_session_now(id);
    }

    fn delete_session_now(&mut self, id: &str) {
        let Some(session) = self.sessions.get(id).cloned() else {
            self.toast_err("Session not found");
            return;
        };
        let removed_password = match self.remove_session_vault_password(&session) {
            Ok(removed) => removed,
            Err(e) => {
                self.error_box("Cannot delete stored password", e);
                return;
            }
        };
        if let Err(e) = self.sessions.remove(id) {
            self.error_box("Cannot delete session", e.to_string());
            return;
        }
        self.selected_group = None;
        self.selected_session = None;
        self.ensure_sidebar_selection();
        if removed_password {
            self.toast_info(format!(
                "Deleted session ‘{}’ and its stored password",
                session.display_name()
            ));
        } else {
            self.toast_info(format!("Deleted session ‘{}’", session.display_name()));
        }
    }

    fn vault_password_removable(&self, session: &Session) -> bool {
        if !session_has_stored_password(session) {
            return false;
        }
        let key = session.vault_password_key();
        !key.is_empty()
            && !self.sessions.sessions.iter().any(|other| {
                other.id != session.id
                    && session_has_stored_password(other)
                    && other.vault_password_key() == key
            })
    }

    fn remove_session_vault_password(&mut self, session: &Session) -> Result<bool, String> {
        if !self.vault_password_removable(session) {
            return Ok(false);
        }
        let key = session.vault_password_key();
        let VaultState::Unlocked(v) = &mut self.vault else {
            return Ok(false);
        };
        if v.get(&key).is_none() {
            return Ok(false);
        }
        v.remove(&key).map_err(|e| e.to_string())?;
        Ok(true)
    }

    pub fn sidebar_move(&mut self, delta: i32) {
        let rows = self.sidebar_model();
        if rows.is_empty() {
            self.selected_group = None;
            self.selected_session = None;
            return;
        }
        let current = self.selected_sidebar_row();
        let cur = current
            .as_ref()
            .and_then(|row| rows.iter().position(|x| x == row));
        let next = match cur {
            Some(i) => ((i as i32 + delta).rem_euclid(rows.len() as i32)) as usize,
            None => {
                if delta >= 0 {
                    0
                } else {
                    rows.len() - 1
                }
            }
        };
        match &rows[next] {
            SidebarRow::Group(group) => {
                self.selected_group = Some(group.clone());
                self.selected_session = None;
            }
            SidebarRow::Session(id) => {
                self.selected_group = None;
                self.selected_session = Some(id.clone());
            }
        }
    }

    /// Left arrow: collapse the selected folder, or the selected session's folder.
    pub fn sidebar_collapse(&mut self) {
        if let Some(group) = self.selected_group.clone() {
            self.collapsed_groups.insert(group);
            return;
        }
        if let Some(id) = self.selected_session.clone() {
            if let Some(group) = self.sessions.get(&id).map(|s| s.group.clone()) {
                if !group.is_empty() {
                    self.collapsed_groups.insert(group.clone());
                    self.selected_group = Some(group);
                    self.selected_session = None;
                }
            }
        }
    }

    /// Right arrow: expand the selected folder, or open the selected session.
    pub fn sidebar_expand(&mut self) {
        if let Some(group) = self.selected_group.clone() {
            self.collapsed_groups.remove(&group);
            return;
        }
        if self.selected_session.is_some() {
            self.open_selected_session();
        }
    }

    pub fn import_ssh_config(&mut self) {
        let path = util::home().join(".ssh").join("config");
        if !path.is_file() {
            self.message(
                "Import SSH config",
                format!("{} was not found.\n\nCreate it (or add hosts with ssh) and try again.", path.display()),
                false,
            );
            return;
        }
        let hosts = ssh::import_ssh_config(&path);
        if hosts.is_empty() {
            self.message(
                "Import SSH config",
                format!("No concrete Host entries were found in {}.", path.display()),
                false,
            );
            return;
        }
        let mut added = 0usize;
        let mut skipped = 0usize;
        let mut first_new: Option<String> = None;
        for h in hosts {
            if self.sessions.name_exists(&h.name, "") {
                skipped += 1;
                continue;
            }
            if first_new.is_none() {
                first_new = Some(h.id.clone());
            }
            self.sessions.sessions.push(h);
            added += 1;
        }
        if added > 0 {
            if let Err(e) = self.sessions.save() {
                self.error_box("Cannot save sessions", e.to_string());
                return;
            }
            if let Some(id) = first_new {
                self.select_session_by_id(&id);
            }
        }
        self.toast_info(format!("Imported {added} host(s) from ~/.ssh/config ({skipped} already present)"));
    }

    // ---- logs of tabs ------------------------------------------------------

    pub fn sidebar_rows_hint(&self) -> Vec<SidebarRow> {
        self.sidebar_model()
    }

    // ---- palette -----------------------------------------------------------

    pub fn open_palette(&mut self) {
        self.palette.open = true;
        self.palette.query.clear();
        self.palette.cursor = 0;
        self.palette.sel = 0;
        self.rebuild_palette();
    }

    pub fn close_palette(&mut self) {
        self.palette.open = false;
    }

    pub fn rebuild_palette(&mut self) {
        let mut items: Vec<PaletteItem> = Vec::new();
        let vault_action = if self.vault.is_unlocked() {
            Action::LockVault
        } else {
            Action::UnlockVault
        };
        for a in Action::catalog() {
            let a = match a {
                Action::UnlockVault => vault_action.clone(),
                Action::LockVault => continue,
                other => other,
            };
            items.push(PaletteItem {
                label: a.label(),
                hint: self.keymap.shortcut(&a).unwrap_or_default(),
                category: a.category().to_string(),
                detail: String::new(),
                action: a,
            });
        }
        for s in &self.sessions.sessions {
            items.push(PaletteItem {
                label: format!("Open session · {}", s.display_name()),
                hint: "session".into(),
                category: "Sessions".into(),
                detail: format!("{} {}", s.kind.label(), s.summary()),
                action: Action::OpenSession(s.id.clone()),
            });
        }
        for sn in &self.snippets.snippets {
            items.push(PaletteItem {
                label: format!("Run snippet · {}", sn.name),
                hint: "snippet".into(),
                category: "Snippets".into(),
                detail: sn.command.clone(),
                action: Action::RunSnippet(sn.id.clone()),
            });
        }
        let q: String = self.palette.query.iter().collect::<String>().to_lowercase();
        let tokens: Vec<&str> = q.split_whitespace().collect();
        if !tokens.is_empty() {
            items.retain(|it| {
                let hay = format!("{} {} {} {}", it.category, it.label, it.detail, it.hint).to_lowercase();
                tokens.iter().all(|t| is_subsequence(t, &hay))
            });
        }
        self.palette.items = items;
        if self.palette.sel >= self.palette.items.len() {
            self.palette.sel = 0;
        }
        if self.palette.items.is_empty() {
            self.palette.sel = 0;
        }
        if self.palette.cursor > self.palette.query.len() {
            self.palette.cursor = self.palette.query.len();
        }
    }

    pub fn execute_palette_selection(&mut self) {
        let Some(item) = self.palette.items.get(self.palette.sel).cloned() else {
            return;
        };
        self.palette.open = false;
        self.dispatch(item.action);
    }

    // ---- menus -------------------------------------------------------------

    pub fn open_menu(&mut self, index: Option<usize>) {
        let menus = super::super::menu::menus_for(self.vault.is_unlocked());
        let mut idx = index.unwrap_or(0).min(menus.len().saturating_sub(1));
        if menus.get(idx).map(|m| m.items.is_empty()).unwrap_or(false) {
            if let Some(pos) = menus.iter().position(|m| !m.items.is_empty()) {
                idx = pos;
            }
        }
        self.menu_open = Some(idx);
        self.menu_sel = menus[idx]
            .items
            .iter()
            .position(|it| !it.separator && it.action.is_some())
            .unwrap_or(0);
    }

    // ---- snippets ----------------------------------------------------------

    pub fn open_snippet_form(&mut self, existing: Option<&super::Snippet>) {
        let s = existing.cloned().unwrap_or_default();
        let fields = vec![
            super::Field::text("Name", &s.name, "e.g. disk usage"),
            super::Field::text("Command", &s.command, "e.g. df -h"),
            super::Field::choice("Send Enter", &["no", "yes"], if s.send_enter { "yes" } else { "no" }),
        ];
        let kind = FormKind::Snippet {
            id: existing.map(|e| e.id.clone()),
        };
        self.modal = Modal::Form(FormState::new(
            if existing.is_some() { "Edit snippet" } else { "New command snippet" },
            kind,
            fields,
            "Snippets appear in the command palette and run in the active terminal (or all tabs with multi-exec).",
        ));
    }

    pub fn run_snippet(&mut self, id: &str) {
        let Some(sn) = self.snippets.get(id).cloned() else {
            self.toast_err("Snippet not found");
            return;
        };
        let mut text = sn.command.clone();
        if sn.send_enter {
            text.push('\r');
        }
        if self.tabs.is_empty() {
            self.toast_err("No terminal tab open");
            return;
        }
        self.send_bytes(text.as_bytes());
        let name = sn.name.clone();
        self.toast_info(format!("Ran snippet ‘{name}’"));
    }

    // ---- tool forms --------------------------------------------------------

    pub fn open_tool_form(&mut self, tool: Tool) {
        let fields: Vec<super::Field> = tool
            .fields()
            .into_iter()
            .map(|(label, default)| super::Field::text(label, default, ""))
            .collect();
        self.modal = Modal::Form(FormState::new(
            &format!("Tool · {}", tool.label()),
            FormKind::Tool(tool),
            fields,
            tool.description(),
        ));
    }

    // ---- vault -------------------------------------------------------------

    pub fn lock_vault(&mut self) {
        match self.vault {
            VaultState::Unlocked(_) => {
                self.vault = VaultState::Locked;
                self.pending = None;
                self.toast_info("Password vault locked");
            }
            VaultState::Locked => self.toast_info("Vault is already locked"),
            VaultState::Missing => self.toast_info("No password vault yet — use Session ▸ Unlock password vault to create one"),
        }
    }

    pub fn unlock_vault(&mut self) {
        match &self.vault {
            VaultState::Unlocked(_) => self.toast_info("Password vault is already unlocked"),
            VaultState::Locked => self.open_vault_unlock(None),
            VaultState::Missing => self.open_vault_create(None),
        }
    }

    pub fn open_vault_unlock(&mut self, pending: Option<Pending>) {
        self.pending = pending;
        let fields = vec![super::Field::secret("Master password", "", "vault master password")];
        self.modal = Modal::Form(FormState::new(
            "Unlock password vault",
            FormKind::VaultUnlock,
            fields,
            "Unlocks stored session passwords for this run. Esc cancels.",
        ));
    }

    pub fn open_vault_create(&mut self, pending: Option<Pending>) {
        self.pending = pending;
        let fields = vec![
            super::Field::secret("Master password", "", "at least 4 characters"),
            super::Field::secret("Confirm password", "", "repeat master password"),
        ];
        self.modal = Modal::Form(FormState::new(
            "Create password vault",
            FormKind::VaultCreate,
            fields,
            "The vault is encrypted with Argon2id + ChaCha20-Poly1305 and stored in vault.json.",
        ));
    }

    pub fn open_vault_change_form(&mut self) {
        match &self.vault {
            VaultState::Unlocked(_) => {
                let fields = vec![
                    super::Field::secret("New master password", "", "at least 4 characters"),
                    super::Field::secret("Confirm password", "", "repeat new password"),
                ];
                self.modal = Modal::Form(FormState::new(
                    "Change vault master password",
                    FormKind::VaultChange,
                    fields,
                    "Re-encrypts the vault with the new master password.",
                ));
            }
            VaultState::Locked => self.open_vault_unlock(None),
            VaultState::Missing => self.open_vault_create(None),
        }
    }

    /// Run the follow-up action that was waiting for the vault to unlock.
    pub fn process_pending(&mut self) {
        let Some(p) = self.pending.take() else {
            self.modal = Modal::None;
            return;
        };
        match p {
            Pending::SaveSession {
                mut session,
                password,
                open,
            } => {
                if let VaultState::Unlocked(v) = &mut self.vault {
                    if let Err(e) = v.set(&session.vault_password_key(), &password) {
                        self.error_box("Cannot save password", e.to_string());
                        return;
                    }
                }
                let session_id = match self.sessions.update(session.clone()) {
                    Ok(id) => id,
                    Err(e) => {
                        self.error_box("Cannot save session", e.to_string());
                        return;
                    }
                };
                session.id = session_id.clone();
                self.select_session_by_id(&session_id);
                self.modal = Modal::None;
                let name = session.display_name();
                self.toast_info(format!("Session ‘{name}’ saved"));
                if open {
                    self.open_session_inner(&session, Some(password));
                }
            }
            Pending::OpenSession { session } => {
                let key = session.vault_password_key();
                let pw = match &self.vault {
                    VaultState::Unlocked(v) => v.get(&key).map(|s| s.to_string()),
                    _ => None,
                };
                self.modal = Modal::None;
                if pw.is_none()
                    && !matches!(
                        session.kind,
                        SessionKind::Rdp | SessionKind::Vnc | SessionKind::S3
                    )
                {
                    self.toast_info(format!(
                        "No stored password for ‘{}’ — log in in the terminal",
                        session.display_name()
                    ));
                }
                self.open_session_inner(&session, pw);
            }
            Pending::DeleteSession { id } => {
                self.modal = Modal::None;
                self.delete_session_now(&id);
            }
        }
    }

    /// Open a session with an already-resolved password (never touches the vault).
    pub fn open_session_inner(&mut self, session: &Session, password: Option<String>) {
        match session.kind {
            SessionKind::Ssh | SessionKind::Sftp => self.open_ssh_session(session, password),
            SessionKind::Local => self.open_local_session(session),
            SessionKind::Rdp => match password {
                Some(pw) => self.launch_external(session, Some(&pw)),
                None => self.open_rdp_password_form(session.clone()),
            },
            SessionKind::Vnc => self.launch_external(session, None),
            SessionKind::S3 => {
                if password.is_some() {
                    self.open_s3_browser(session, password);
                } else if !session.s3_access_key.trim().is_empty() {
                    self.open_s3_secret_form(session.clone());
                } else if session.auth == AuthMethod::Password {
                    self.error_box(
                        "S3 access key missing",
                        "Edit the session and enter the S3 access key ID (put the secret access key in Password).",
                    );
                } else {
                    self.open_s3_browser(session, None);
                }
            }
            _ => self.open_session(session.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::input::Keymap;
    use crate::secrets::Vault;
    use crate::session::SessionStore;
    use crate::theme::Theme;
    use crate::tunnel::{TunnelManager, TunnelStore};
    use crate::app::{ModalTextState, Palette, SnippetStore};
    use ratatui::layout::Rect;
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    fn temp_dir(prefix: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("termect-{prefix}-{}", util::random_id()));
        util::ensure_dir(&dir);
        dir
    }

    fn password_session(id: &str, name: &str) -> Session {
        Session {
            id: id.into(),
            name: name.into(),
            kind: SessionKind::Ssh,
            host: "example.com".into(),
            user: "alice".into(),
            auth: AuthMethod::Password,
            password_key: name.into(),
            ..Default::default()
        }
    }

    fn test_app(sessions: SessionStore, vault: VaultState) -> App {
        let cfg = Config::default();
        let theme = Theme::by_name(&cfg.theme);
        let keymap = Keymap::from_config(&cfg);
        App {
            theme,
            keymap,
            sessions,
            tunnels: TunnelStore::default(),
            tunnel_mgr: TunnelManager::default(),
            snippets: SnippetStore::default(),
            vault,
            pending: None,
            tabs: Vec::new(),
            active: 0,
            next_tab_id: 1,
            workspaces: Vec::new(),
            active_workspace: 0,
            next_workspace_id: 1,
            next_split_id: 1,
            focus: Focus::Terminal,
            multi_exec: false,
            leader_pending: false,
            sidebar_visible: true,
            collapsed_groups: BTreeSet::new(),
            selected_group: None,
            selected_session: None,
            sidebar_scroll: 0,
            sidebar_filter: String::new(),
            filter_editing: false,
            files_open: false,
            files: None,
            jobs: Vec::new(),
            next_job_id: 1,
            transfers_open: false,
            transfers_return_focus: None,
            modal: Modal::None,
            modal_text: ModalTextState::default(),
            palette: Palette::default(),
            menu_open: None,
            menu_sel: 0,
            tunnel_sel: 0,
            transfer_sel: 0,
            toast: None,
            hits: Vec::new(),
            overlay_hit_start: 0,
            cursor_override: None,
            drag: None,
            drag_pointer: None,
            drag_auto_scroll_at: None,
            tab_drag: None,
            drop_preview: None,
            split_drag: None,
            pane_geoms: Vec::new(),
            split_geoms: Vec::new(),
            workspace_content_rect: Rect::default(),
            files_list_rect: Rect::default(),
            sidebar_list_rect: Rect::default(),
            last_click: None,
            last_terminal_click: None,
            should_quit: false,
            terminal_size: (0, 0),
            started: Instant::now(),
            last_activity: Instant::now(),
            matrix_rain: None,
            update_rx: None,
            pending_update: None,
            cfg,
        }
    }

    #[test]
    fn deleting_session_removes_its_vault_password_after_confirmation() {
        let dir = temp_dir("delete-vault");
        let mut store = SessionStore {
            sessions: Vec::new(),
            path: dir.join("sessions.toml"),
        };
        store.update(password_session("a", "alice")).unwrap();
        store.update(password_session("b", "bob")).unwrap();
        let vault_path = dir.join("vault.json");
        let mut vault = Vault::create_for_test(vault_path.clone(), "master").unwrap();
        vault.set("alice", "secret1").unwrap();
        vault.set("bob", "secret2").unwrap();

        let mut app = test_app(store, VaultState::Unlocked(vault));
        app.select_session_by_id("a");
        app.delete_selected_session();
        let Modal::Confirm(confirm) = &app.modal else {
            panic!("expected confirmation modal");
        };
        assert!(confirm.body.contains("deletes its stored password"));
        let action = confirm.action.clone();
        app.confirm_action(action);

        assert!(app.sessions.get("a").is_none());
        assert!(app.sessions.get("b").is_some());
        let reloaded = Vault::unlock_for_test(vault_path, "master").unwrap();
        assert_eq!(reloaded.get("alice"), None);
        assert_eq!(reloaded.get("bob"), Some("secret2"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_session_keeps_vault_password_shared_by_another_session() {
        let dir = temp_dir("delete-shared-vault");
        let mut store = SessionStore {
            sessions: Vec::new(),
            path: dir.join("sessions.toml"),
        };
        let mut first = password_session("a", "alice");
        first.password_key = "shared".into();
        let mut second = password_session("b", "bob");
        second.password_key = "shared".into();
        store.update(first).unwrap();
        store.update(second).unwrap();
        let vault_path = dir.join("vault.json");
        let mut vault = Vault::create_for_test(vault_path.clone(), "master").unwrap();
        vault.set("shared", "shared-secret").unwrap();

        let mut app = test_app(store, VaultState::Unlocked(vault));
        app.select_session_by_id("a");
        app.delete_selected_session();
        let Modal::Confirm(confirm) = &app.modal else {
            panic!("expected confirmation modal");
        };
        assert!(confirm.body.contains("still used by another session"));
        let action = confirm.action.clone();
        app.confirm_action(action);

        assert!(app.sessions.get("a").is_none());
        assert!(app.sessions.get("b").is_some());
        let reloaded = Vault::unlock_for_test(vault_path, "master").unwrap();
        assert_eq!(reloaded.get("shared"), Some("shared-secret"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_session_with_locked_vault_waits_for_unlock() {
        let dir = temp_dir("delete-locked-vault");
        let mut store = SessionStore {
            sessions: Vec::new(),
            path: dir.join("sessions.toml"),
        };
        store.update(password_session("a", "alice")).unwrap();
        let vault_path = dir.join("vault.json");
        let mut vault = Vault::create_for_test(vault_path.clone(), "master").unwrap();
        vault.set("alice", "secret").unwrap();
        drop(vault);

        let mut app = test_app(store, VaultState::Locked);
        app.select_session_by_id("a");
        app.delete_selected_session();
        let Modal::Confirm(confirm) = &app.modal else {
            panic!("expected confirmation modal");
        };
        assert!(confirm.body.contains("deletes its stored password"));
        assert!(confirm.body.contains("unlock the vault"));
        let action = confirm.action.clone();
        app.confirm_action(action);

        assert!(matches!(
            &app.modal,
            Modal::Form(FormState {
                kind: FormKind::VaultUnlock,
                ..
            })
        ));
        assert!(matches!(
            app.pending,
            Some(Pending::DeleteSession { ref id }) if id == "a"
        ));
        assert!(app.sessions.get("a").is_some());

        app.vault =
            VaultState::Unlocked(Vault::unlock_for_test(vault_path.clone(), "master").unwrap());
        app.process_pending();
        assert!(app.sessions.get("a").is_none());
        let reloaded = Vault::unlock_for_test(vault_path, "master").unwrap();
        assert_eq!(reloaded.get("alice"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn about_includes_brief_contact_and_donate() {
        let body = about_body();
        assert!(body.contains("An all-in-one workspace, in the terminal."));
        assert!(body.contains("Maintainer: Arifcse21"));
        assert!(body.contains("Email: ping@arifcse21.com"));
        assert!(body.contains("Donate (Solana): A8qJWveDexeEtEzp8iXs7bG4451Dfqzpijg8GRqjhAvW"));
    }

    #[test]
    fn rdp_clients_include_freerdp3_names() {
        let names: Vec<String> = rdp_clients("host", 3389, "user", true)
            .into_iter()
            .map(|(name, args)| {
                assert!(args.iter().any(|a| a == "/v:host:3389"));
                assert!(args.iter().any(|a| a == "/u:user"));
                assert!(args.iter().any(|a| a == "/from-stdin"));
                assert!(args.iter().any(|a| a == "/d:"));
                assert!(!args.iter().any(|a| a.starts_with("/p:")));
                name
            })
            .collect();
        for expected in ["xfreerdp3", "xfreerdp", "wlfreerdp3", "wlfreerdp"] {
            assert!(names.iter().any(|n| n == expected), "missing {expected}");
        }
        let domain_user = &rdp_clients("host", 3389, "LAB\\alice", true)[0].1;
        assert!(domain_user.iter().any(|a| a == "/from-stdin"));
        assert!(domain_user.iter().any(|a| a == "/u:LAB\\alice"));
        assert!(!domain_user.iter().any(|a| a == "/d:"));

        // An empty username must still be supplied as /u: so FreeRDP does
        // not try to prompt for it on the hidden terminal.
        let empty_user = &rdp_clients("host", 3389, "  ", true)[0].1;
        assert!(empty_user.iter().any(|a| a == "/u:"));
        assert!(empty_user.iter().any(|a| a == "/d:"));
        assert!(empty_user.iter().any(|a| a == "/from-stdin"));
    }
}
