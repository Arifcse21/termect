use std::sync::mpsc::{channel, TryRecvError};

use crate::term::TerminalPane;
use crate::update::{self, UpdateInfo};
use crate::util;

use super::actions::askpass_remove_keys;
use super::{App, Focus, Modal, TabKind};

impl App {
    /// Kick off the one-shot startup check against GitHub Releases.
    pub fn start_update_check(&mut self) {
        if self.update_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(update::check_for_update());
        });
    }

    /// Poll the background check and show the update prompt once no other
    /// overlay is open.
    pub fn poll_update_check(&mut self) {
        let result = match &self.update_rx {
            Some(rx) => match rx.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("update check stopped".into())),
            },
            None => None,
        };
        if let Some(result) = result {
            self.update_rx = None;
            if let Ok(Some(info)) = result {
                self.pending_update = Some(info);
            }
        }
        if self.pending_update.is_some()
            && matches!(self.modal, Modal::None)
            && self.matrix_rain.is_none()
            && !self.palette.open
            && self.menu_open.is_none()
        {
            if let Some(info) = self.pending_update.take() {
                self.modal = Modal::Update(info);
            }
        }
    }

    pub fn begin_update(&mut self, info: UpdateInfo) {
        self.modal = Modal::None;
        self.open_update_tab(&info);
    }

    /// Open a local shell in a new tab, point the installer at the directory
    /// containing the currently running binary, and run the update command so
    /// the command and installer output are visible in the terminal.
    pub fn open_update_tab(&mut self, info: &UpdateInfo) {
        let dir = util::home().display().to_string();
        let argv = vec![util::shell()];
        let install_dir = update::current_install_dir();
        let mut envs: Vec<(String, String)> = Vec::new();
        if let Some(install_dir) = &install_dir {
            envs.push(("TERMECT_INSTALL_DIR".into(), install_dir.clone()));
        }
        let mut pane = match TerminalPane::spawn(
            &argv,
            &envs,
            &askpass_remove_keys(),
            Some(&dir),
            30,
            100,
            self.cfg.scrollback,
        ) {
            Ok(pane) => pane,
            Err(e) => {
                self.error_box("Cannot start update shell", format!("{e:#}"));
                return;
            }
        };
        let command = format!("{}\r", update::UPDATE_COMMAND);
        pane.write_input(command.as_bytes());
        let title = format!("update {}", info.latest);
        self.add_tab(
            title,
            TabKind::Local,
            pane,
            argv,
            Some(dir),
            None,
            None,
        );
        self.focus = Focus::Terminal;
        if let Some(dir) = install_dir {
            self.toast_info(format!("Updating Termect in {dir}…"));
        } else {
            self.toast_info("Starting Termect update…");
        }
    }
}
