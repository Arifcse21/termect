use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, TryRecvError};
use std::sync::Arc;
use std::time::Instant;

use crate::sftp::{
    self, FileEntry, TransferKind, TransferOutcome, TransferProgress, TransferRequest,
};
use crate::util;

use super::{App, Confirm, ConfirmAction, Field, FileBrowser, FileBtn, Focus, FormKind, FormState, Job, JobState, Modal};

fn drain_job_progress(job: &mut Job) {
    if let Some(rx) = &job.progress_rx {
        let mut disconnected = false;
        loop {
            match rx.try_recv() {
                Ok(p) => job.progress = p,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            job.progress_rx = None;
        }
    }
}

impl App {
    // ---- panel lifecycle ---------------------------------------------------

    pub fn toggle_files(&mut self) {
        self.files_open = !self.files_open;
        self.cfg.files_panel = self.files_open;
        if self.files_open {
            let has_ssh = self.active_tab().map(|t| t.ssh.is_some()).unwrap_or(false);
            if has_ssh {
                self.ensure_files_for_active();
                if self.files.is_some() {
                    self.focus = Focus::Files;
                    self.toast_info("SFTP file browser opened");
                }
            } else {
                self.toast_info("The file browser needs an SSH tab — it will appear when you open one");
            }
        } else {
            self.files = None;
            if self.focus == Focus::Files {
                self.focus = Focus::Terminal;
            }
            self.toast_info("File browser hidden");
        }
    }

    /// Keep `self.files` in sync with the active tab (create or drop the browser).
    pub fn ensure_files_for_active(&mut self) {
        if !self.files_open {
            self.files = None;
            return;
        }
        let (tab_id, spec, label) = match self.active_tab() {
            Some(t) => match &t.ssh {
                Some(spec) => (t.id, spec.clone(), t.title.clone()),
                None => {
                    self.files = None;
                    return;
                }
            },
            None => {
                self.files = None;
                return;
            }
        };
        let same = self
            .files
            .as_ref()
            .map(|f| {
                f.tab_id == tab_id
                    && f.spec.host == spec.host
                    && f.spec.port == spec.port
                    && f.spec.user == spec.user
            })
            .unwrap_or(false);
        if !same {
            self.files = Some(FileBrowser::new(tab_id, spec, label));
        }
        let needs_load = self
            .files
            .as_ref()
            .map(|f| !f.initialized && !f.loading)
            .unwrap_or(false);
        if needs_load {
            self.files_request_list(None);
        }
    }

    pub fn files_request_list(&mut self, path: Option<String>) {
        let Some(fb) = self.files.as_ref() else { return };
        let spec = fb.spec.clone();
        let cfg = self.cfg.clone();
        let target = path.unwrap_or_else(|| {
            if fb.cwd.trim().is_empty() {
                ".".to_string()
            } else {
                fb.cwd.clone()
            }
        });
        let (tx, rx) = channel();
        let target_for_thread = target.clone();
        std::thread::spawn(move || {
            let res = sftp::list_remote(&spec, &cfg, &target_for_thread).map_err(|e| format!("{e:#}"));
            let _ = tx.send(res);
        });
        if let Some(fb) = self.files.as_mut() {
            fb.rx = Some(rx);
            fb.loading = true;
            fb.pending_path = Some(target);
            fb.error = None;
        }
    }

    pub fn files_refresh(&mut self) {
        if self.files.is_none() {
            self.toast_err("File browser is not open (F3 on an SSH tab)");
            return;
        }
        self.files_request_list(None);
    }

    pub fn poll_files(&mut self) {
        let mut outcome: Option<Result<(String, Vec<FileEntry>), String>> = None;
        let mut disconnected = false;
        if let Some(fb) = self.files.as_mut() {
            if let Some(rx) = &fb.rx {
                match rx.try_recv() {
                    Ok(res) => outcome = Some(res),
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => disconnected = true,
                }
            }
        }
        if disconnected {
            if let Some(fb) = self.files.as_mut() {
                fb.rx = None;
                fb.loading = false;
                fb.pending_path = None;
                fb.initialized = true;
                fb.error = Some("listing task ended unexpectedly".into());
            }
            self.toast_err("File listing failed: task ended unexpectedly");
            return;
        }
        let Some(res) = outcome else { return };
        if let Some(fb) = self.files.as_mut() {
            fb.rx = None;
            fb.loading = false;
            fb.pending_path = None;
            fb.initialized = true;
        }
        match res {
            Ok((cwd, entries)) => {
                if let Some(fb) = self.files.as_mut() {
                    fb.cwd = cwd;
                    fb.entries = entries;
                    fb.error = None;
                    let max = fb.rows_len().saturating_sub(1);
                    if fb.selected > max {
                        fb.selected = max;
                    }
                    if fb.scroll > fb.selected {
                        fb.scroll = fb.selected;
                    }
                }
            }
            Err(e) => {
                if let Some(fb) = self.files.as_mut() {
                    fb.error = Some(e.clone());
                }
                self.toast_err(format!("File listing failed: {e}"));
            }
        }
    }

    // ---- selection / navigation -------------------------------------------

    pub fn files_move(&mut self, delta: i32) {
        let Some(fb) = self.files.as_mut() else { return };
        let n = fb.rows_len();
        if n == 0 {
            return;
        }
        let cur = fb.selected as i32;
        fb.selected = (cur + delta).clamp(0, n as i32 - 1) as usize;
    }

    pub fn files_activate_selected(&mut self) {
        let Some(fb) = self.files.as_ref() else { return };
        if fb.loading && !fb.initialized {
            return;
        }
        if fb.selected == 0 {
            self.files_parent();
            return;
        }
        let Some(entry) = fb.selected_entry().cloned() else { return };
        let cwd = fb.cwd.clone();
        if entry.is_dir || entry.is_link {
            // Symlinks are probed as directories; files fail gracefully and stay put.
            let target = sftp::join_remote(&cwd, &entry.name);
            self.files_request_list(Some(target));
        } else {
            self.files_begin_download();
        }
    }

    pub fn files_parent(&mut self) {
        let Some(fb) = self.files.as_ref() else { return };
        if fb.cwd.is_empty() {
            return;
        }
        let parent = sftp::parent_remote(&fb.cwd);
        if parent != fb.cwd {
            self.files_request_list(Some(parent));
        }
    }

    pub fn files_toggle_hidden(&mut self) {
        let Some(fb) = self.files.as_mut() else { return };
        fb.show_hidden = !fb.show_hidden;
        let max = fb.rows_len().saturating_sub(1);
        if fb.selected > max {
            fb.selected = max;
        }
    }

    // ---- form openers ------------------------------------------------------

    pub fn files_begin_mkdir(&mut self) {
        let Some(fb) = self.files.as_ref() else {
            self.toast_err("File browser is not open (F3 on an SSH tab)");
            return;
        };
        let (tab_id, cwd) = (fb.tab_id, fb.cwd.clone());
        let fields = vec![Field::text("Directory name", "", "new folder name")];
        self.modal = Modal::Form(FormState::new(
            "New remote directory",
            FormKind::SftpMkdir {
                tab_id,
                remote_dir: cwd.clone(),
            },
            fields,
            &format!("Creates a directory inside {cwd}"),
        ));
    }

    pub fn files_begin_rename(&mut self) {
        let Some(fb) = self.files.as_ref() else {
            self.toast_err("File browser is not open (F3 on an SSH tab)");
            return;
        };
        let Some(entry) = fb.selected_entry().cloned() else {
            self.toast_err("Select a file or folder to rename (row “..” cannot be renamed)");
            return;
        };
        let (tab_id, cwd, old) = (fb.tab_id, fb.cwd.clone(), entry.name.clone());
        let fields = vec![Field::text("New name", &old, "new name")];
        self.modal = Modal::Form(FormState::new(
            "Rename remote entry",
            FormKind::SftpRename {
                tab_id,
                remote_dir: cwd.clone(),
                old: old.clone(),
            },
            fields,
            &format!("Renames {old} inside {cwd}"),
        ));
    }

    pub fn files_begin_upload(&mut self) {
        let Some(fb) = self.files.as_ref() else {
            self.toast_err("File browser is not open (F3 on an SSH tab)");
            return;
        };
        let (tab_id, cwd) = (fb.tab_id, fb.cwd.clone());
        let default_local = util::home().display().to_string();
        let fields = vec![Field::text("Local path", &default_local, "/path/to/file-or-folder")];
        self.modal = Modal::Form(FormState::new(
            "Upload to remote",
            FormKind::SftpUpload {
                tab_id,
                remote_dir: cwd.clone(),
            },
            fields,
            &format!("Copies a local file or folder (recursively) into {cwd}. ~ is expanded."),
        ));
    }

    pub fn files_begin_download(&mut self) {
        let Some(fb) = self.files.as_ref() else {
            self.toast_err("File browser is not open (F3 on an SSH tab)");
            return;
        };
        let Some(entry) = fb.selected_entry().cloned() else {
            self.toast_err("Select a file or folder to download");
            return;
        };
        let (tab_id, cwd) = (fb.tab_id, fb.cwd.clone());
        let remote_path = sftp::join_remote(&cwd, &entry.name);
        let dest = util::expand_tilde(&self.cfg.download_dir).display().to_string();
        let fields = vec![Field::text("Destination folder", &dest, "/local/directory")];
        self.modal = Modal::Form(FormState::new(
            &format!("Download {}", entry.name),
            FormKind::SftpDownload {
                tab_id,
                remote_path: remote_path.clone(),
                name: entry.name.clone(),
                is_dir: entry.is_dir,
                is_link: entry.is_link,
                size: entry.size,
            },
            fields,
            &format!("Remote path: {remote_path}\nDownloads into the destination folder (created if missing)."),
        ));
    }

    pub fn files_begin_delete(&mut self) {
        let Some(fb) = self.files.as_ref() else {
            self.toast_err("File browser is not open (F3 on an SSH tab)");
            return;
        };
        let Some(entry) = fb.selected_entry().cloned() else {
            self.toast_err("Select a file or folder to delete");
            return;
        };
        let (tab_id, cwd) = (fb.tab_id, fb.cwd.clone());
        let what = if entry.is_dir { "directory" } else { "file" };
        let extra = if entry.is_dir {
            "\nOnly empty directories can be removed (rmdir)."
        } else {
            ""
        };
        self.modal = Modal::Confirm(Confirm {
            title: "Delete remote entry".into(),
            body: format!("Delete {what} ‘{}’ from {cwd}?{extra}", entry.name),
            action: ConfirmAction::DeleteFile {
                tab_id,
                dir: cwd,
                name: entry.name,
                is_dir: entry.is_dir,
            },
        });
    }

    // ---- synchronous remote operations (fast, run on the UI thread) --------

    fn spec_for_tab(&self, tab_id: usize) -> Result<crate::ssh::SshSpec, String> {
        self.files
            .as_ref()
            .filter(|f| f.tab_id == tab_id)
            .map(|f| f.spec.clone())
            .or_else(|| {
                self.tabs
                    .iter()
                    .find(|t| t.id == tab_id)
                    .and_then(|t| t.ssh.clone())
            })
            .ok_or_else(|| "No SSH connection is associated with this file browser".to_string())
    }

    fn refresh_files_if_tab(&mut self, tab_id: usize) {
        if self.files.as_ref().map(|f| f.tab_id) == Some(tab_id) {
            self.files_request_list(None);
        }
    }

    pub fn files_mkdir_remote(&mut self, tab_id: usize, remote_dir: &str, name: &str) -> Result<(), String> {
        let spec = self.spec_for_tab(tab_id)?;
        let cfg = self.cfg.clone();
        let batch = sftp::mkdir_batch(remote_dir, name);
        sftp::run_batch_checked(&spec, &cfg, &batch).map_err(|e| format!("mkdir failed: {e}"))?;
        self.toast_info(format!("Created directory ‘{name}’"));
        self.refresh_files_if_tab(tab_id);
        Ok(())
    }

    pub fn files_rename_remote(&mut self, tab_id: usize, remote_dir: &str, old: &str, new: &str) -> Result<(), String> {
        let spec = self.spec_for_tab(tab_id)?;
        let cfg = self.cfg.clone();
        let batch = sftp::rename_batch(remote_dir, old, new);
        sftp::run_batch_checked(&spec, &cfg, &batch).map_err(|e| format!("rename failed: {e}"))?;
        self.toast_info(format!("Renamed ‘{old}’ to ‘{new}’"));
        self.refresh_files_if_tab(tab_id);
        Ok(())
    }

    pub fn files_delete_remote(&mut self, tab_id: usize, remote_dir: &str, name: &str, is_dir: bool) {
        let Ok(spec) = self.spec_for_tab(tab_id) else {
            self.toast_err("No SSH connection for this file browser");
            return;
        };
        let cfg = self.cfg.clone();
        let batch = sftp::remove_batch(remote_dir, name, is_dir);
        match sftp::run_batch_checked(&spec, &cfg, &batch) {
            Ok(_) => {
                self.toast_info(format!("Deleted ‘{name}’"));
                self.refresh_files_if_tab(tab_id);
            }
            Err(e) => self.toast_err(format!("Delete failed: {e}")),
        }
    }

    // ---- transfers (background jobs) --------------------------------------

    pub fn files_start_upload(&mut self, tab_id: usize, remote_dir: &str, local: &str) -> Result<(), String> {
        let spec = self.spec_for_tab(tab_id)?;
        let path = util::expand_tilde(local);
        if !path.exists() {
            return Err(format!("Local path does not exist: {}", path.display()));
        }
        let basename = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "item".into());
        let request = TransferRequest::Upload {
            local_path: path.display().to_string(),
            remote_dir: remote_dir.to_string(),
        };
        self.spawn_transfer_job(
            format!("Upload {basename} → {remote_dir}"),
            TransferKind::Upload,
            tab_id,
            spec,
            request,
        );
        self.toast_info(format!("Uploading {basename}…"));
        Ok(())
    }

    pub fn files_start_download(
        &mut self,
        tab_id: usize,
        remote_path: &str,
        name: &str,
        is_dir: bool,
        is_link: bool,
        size: u64,
        dest: &str,
    ) -> Result<(), String> {
        let spec = self.spec_for_tab(tab_id)?;
        let dest_path = util::expand_tilde(dest);
        if dest_path.exists() && !dest_path.is_dir() {
            return Err(format!("Destination is not a directory: {}", dest_path.display()));
        }
        std::fs::create_dir_all(&dest_path)
            .map_err(|e| format!("Cannot create {}: {e}", dest_path.display()))?;
        let request = TransferRequest::Download {
            remote_path: remote_path.to_string(),
            root_name: name.to_string(),
            size,
            is_dir,
            is_link,
            dest_dir: dest_path.display().to_string(),
        };
        self.spawn_transfer_job(
            format!("Download {name} → {}", dest_path.display()),
            TransferKind::Download,
            tab_id,
            spec,
            request,
        );
        self.toast_info(format!("Downloading {name}…"));
        Ok(())
    }

    fn spawn_transfer_job(
        &mut self,
        label: String,
        kind: TransferKind,
        tab_id: usize,
        spec: crate::ssh::SshSpec,
        request: TransferRequest,
    ) {
        let cfg = self.cfg.clone();
        let (tx_prog, rx_prog) = channel();
        let (tx_done, rx_done) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel.clone();
        std::thread::spawn(move || {
            let res = sftp::transfer_worker(&spec, &cfg, request, &cancel_worker, &mut |p| {
                let _ = tx_prog.send(p);
            });
            let _ = tx_done.send(res);
        });
        let id = self.next_job_id;
        self.next_job_id += 1;
        self.jobs.push(Job {
            id,
            label,
            kind,
            state: JobState::Running,
            cancelling: false,
            rx: Some(rx_done),
            progress: TransferProgress {
                current_file: "Preparing transfer…".into(),
                ..Default::default()
            },
            progress_rx: Some(rx_prog),
            cancel,
            started: Instant::now(),
            finished: None,
            tab_id,
        });
        self.transfer_sel = self.jobs.len() - 1;
        self.modal = Modal::Transfers;
    }

    pub fn running_jobs(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| matches!(j.state, JobState::Running))
            .count()
    }

    pub fn cancel_job(&mut self, id: u64) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
            if matches!(job.state, JobState::Running) && !job.cancelling {
                job.cancelling = true;
                job.cancel.store(true, Ordering::Relaxed);
            }
        }
    }

    pub fn open_transfers(&mut self) {
        if self.jobs.is_empty() {
            self.toast_info("No transfers to show");
            return;
        }
        if let Some(idx) = self.jobs.iter().rposition(|j| matches!(j.state, JobState::Running)) {
            self.transfer_sel = idx;
        } else if self.transfer_sel >= self.jobs.len() {
            self.transfer_sel = self.jobs.len() - 1;
        }
        self.modal = Modal::Transfers;
    }

    pub fn poll_jobs(&mut self) {
        let mut results: Vec<(String, usize, Result<TransferOutcome, String>)> = Vec::new();
        for job in self.jobs.iter_mut() {
            drain_job_progress(job);
            let outcome = match &job.rx {
                None => continue,
                Some(rx) => match rx.try_recv() {
                    Ok(res) => Some(res),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => {
                        Some(Err("transfer task ended unexpectedly".to_string()))
                    }
                },
            };
            let Some(res) = outcome else { continue };
            drain_job_progress(job);
            job.rx = None;
            job.progress_rx = None;
            job.finished = Some(Instant::now());
            let label = job.label.clone();
            let tab_id = job.tab_id;
            match res {
                Ok(TransferOutcome::Completed) => {
                    job.state = JobState::Done(String::new());
                    job.progress.scanning = false;
                    job.progress.bytes_done = job.progress.total_bytes;
                    job.progress.files_done = job.progress.files_total;
                    job.progress.file_percent = 100;
                    job.progress.current_file.clear();
                    results.push((label, tab_id, Ok(TransferOutcome::Completed)));
                }
                Ok(TransferOutcome::Cancelled) => {
                    job.state = JobState::Cancelled;
                    job.cancelling = false;
                    results.push((label, tab_id, Ok(TransferOutcome::Cancelled)));
                }
                Err(e) => {
                    job.state = JobState::Failed(e.clone());
                    job.cancelling = false;
                    results.push((label, tab_id, Err(e)));
                }
            }
        }
        for (label, tab_id, res) in results {
            match res {
                Ok(TransferOutcome::Completed) => self.toast_info(format!("{label} finished")),
                Ok(TransferOutcome::Cancelled) => self.toast_info(format!("{label} cancelled")),
                Err(e) => self.toast_err(format!("{label} failed: {e}")),
            }
            self.refresh_files_if_tab(tab_id);
        }
    }

    pub fn file_btn_action(&mut self, btn: FileBtn) {
        self.focus = Focus::Files;
        match btn {
            FileBtn::Up => self.files_parent(),
            FileBtn::Refresh => self.files_refresh(),
            FileBtn::Hidden => self.files_toggle_hidden(),
            FileBtn::Upload => self.files_begin_upload(),
            FileBtn::Download => self.files_begin_download(),
            FileBtn::NewDir => self.files_begin_mkdir(),
            FileBtn::Rename => self.files_begin_rename(),
            FileBtn::Delete => self.files_begin_delete(),
        }
    }
}
