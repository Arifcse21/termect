use anyhow::{bail, Result};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::thread;
use std::time::Duration;

use crate::config::Config;
use crate::ssh::{self, SshSpec};

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub name: String,
    pub is_dir: bool,
    pub is_link: bool,
    pub size: u64,
    pub perms: String,
    pub modified: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferKind {
    Upload,
    Download,
}

#[derive(Clone, Debug, Default)]
pub struct TransferProgress {
    pub bytes_done: u64,
    pub total_bytes: u64,
    pub current_file: String,
    pub files_done: usize,
    pub files_total: usize,
    pub current_index: usize,
    pub file_percent: u8,
    pub scanning: bool,
}

impl TransferProgress {
    pub fn percent(&self) -> u8 {
        if self.scanning {
            return 0;
        }
        if self.total_bytes > 0 {
            let total = self.total_bytes as u128;
            let done = self.bytes_done.min(self.total_bytes) as u128;
            ((done * 100 + total / 2) / total) as u8
        } else if self.files_total > 0 {
            let total = self.files_total as u128;
            let done = self.files_done.min(self.files_total) as u128;
            ((done * 100 + total / 2) / total) as u8
        } else if self.files_done > 0 {
            100
        } else {
            0
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferOutcome {
    Completed,
    Cancelled,
}

#[derive(Clone, Debug)]
pub enum TransferRequest {
    Upload {
        local_path: String,
        remote_dir: String,
    },
    Download {
        remote_path: String,
        root_name: String,
        size: u64,
        is_dir: bool,
        is_link: bool,
        dest_dir: String,
    },
}

#[derive(Debug)]
struct TransferFile {
    local: String,
    remote: String,
    rel: String,
    size: u64,
    is_link: bool,
}

#[derive(Debug)]
struct TransferPlan {
    kind: TransferKind,
    local_dirs: Vec<String>,
    remote_dirs: Vec<String>,
    files: Vec<TransferFile>,
}

enum PlanError {
    Cancelled,
    Failed(String),
}

/// Quote a path for an sftp batch command (OpenSSH supports double quotes
/// with backslash escapes).
pub fn quote(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 2);
    out.push('"');
    for c in path.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' => {}
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Resolve `.` and `..` in a POSIX remote path.
pub fn normalize_remote(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let joined = parts.join("/");
    if absolute {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

pub fn join_remote(cwd: &str, name: &str) -> String {
    if name.starts_with('/') {
        normalize_remote(name)
    } else {
        normalize_remote(&format!("{}/{}", cwd.trim_end_matches('/'), name))
    }
}

pub fn parent_remote(path: &str) -> String {
    let normalized = normalize_remote(path);
    if normalized == "/" {
        return "/".into();
    }
    match normalized.rfind('/') {
        Some(0) => "/".into(),
        Some(i) => normalized[..i].to_string(),
        None => ".".into(),
    }
}

fn sftp_command(spec: &SshSpec, cfg: &Config) -> Command {
    let argv = ssh::sftp_argv(spec, cfg);
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]);
    cmd.stdin(Stdio::null());
    ssh::apply_ssh_command_env(&mut cmd, spec);
    cmd
}

/// Run a batch of sftp commands. Returns (success, stdout, stderr).
pub fn run_batch(spec: &SshSpec, cfg: &Config, batch: &str) -> Result<(bool, String, String)> {
    let mut cmd = sftp_command(spec, cfg);
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| anyhow::anyhow!("cannot start sftp: {e}"))?;
    {
        let mut stdin = child.stdin.take().ok_or_else(|| anyhow::anyhow!("no sftp stdin"))?;
        stdin.write_all(batch.as_bytes())?;
        stdin.flush()?;
    }
    let out = child.wait_with_output()?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    ))
}

fn clean_error(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(|l| l.trim().trim_start_matches("sftp> ").trim())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        "sftp command failed".into()
    } else {
        lines[lines.len().saturating_sub(2)..].join(" | ")
    }
}

/// List a remote directory. Returns (resolved cwd, entries).
pub fn list_remote(spec: &SshSpec, cfg: &Config, path: &str) -> Result<(String, Vec<FileEntry>)> {
    let target = if path.trim().is_empty() { "." } else { path };
    // Change into the target first: `pwd` must report the directory we are
    // listing, not the login directory. Otherwise navigating into nested
    // folders keeps building paths relative to $HOME and downloads fail.
    let batch = format!("cd {}\npwd\nls -la .\n", quote(target));
    let (ok, stdout, stderr) = run_batch(spec, cfg, &batch)?;
    let (pwd, mut entries) = parse_ls(&stdout);
    if !ok && entries.is_empty() {
        bail!("{}", clean_error(&stderr));
    }
    let cwd = pwd.unwrap_or_else(|| normalize_remote(target));
    sort_entries(&mut entries);
    Ok((cwd, entries))
}

pub fn sort_entries(entries: &mut [FileEntry]) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

/// Parse the output of `pwd` + `ls -la` from the OpenSSH sftp client.
pub fn parse_ls(output: &str) -> (Option<String>, Vec<FileEntry>) {
    let mut pwd: Option<String> = None;
    let mut entries = Vec::new();
    for raw in output.lines() {
        let line = raw.trim_end_matches('\r').trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("Remote working directory:") {
            pwd = Some(rest.trim().to_string());
            continue;
        }
        let line = line.strip_prefix("sftp> ").unwrap_or(line).trim();
        if line.is_empty() || line.starts_with("sftp>") {
            continue;
        }
        let mut it = line.split_whitespace();
        let Some(perms) = it.next() else { continue };
        let pb = perms.as_bytes();
        let kind = pb.first().copied().unwrap_or(b'?');
        let looks_like_entry = pb.len() >= 10
            && matches!(kind, b'-' | b'd' | b'l' | b'c' | b'b' | b'p' | b's')
            && pb[1..10].iter().all(|c| b"rwxstST-".contains(c));
        if !looks_like_entry {
            // Bare `pwd` output (some clients omit the prefix).
            if line.starts_with('/') && pwd.is_none() {
                pwd = Some(line.to_string());
            }
            continue;
        }
        // perms links owner group size month day time name...
        let links = it.next();
        let owner = it.next();
        let group = it.next();
        let size = it.next();
        let month = it.next();
        let day = it.next();
        let time = it.next();
        if links.is_none() || owner.is_none() || group.is_none() || size.is_none() || month.is_none() || day.is_none() || time.is_none() {
            continue;
        }
        let name_parts: Vec<&str> = it.collect();
        if name_parts.is_empty() {
            continue;
        }
        let mut name = name_parts.join(" ");
        let is_link = kind == b'l';
        if is_link {
            if let Some(pos) = name.find(" -> ") {
                name = name[..pos].to_string();
            }
        }
        // OpenSSH's `sftp ls <dir>` prefixes each entry with the directory
        // (`/home/me/file`, `./file`, `sub/file`). Strip that prefix so names
        // are bare basenames and hidden-file detection works.
        while name.len() > 1 && name.ends_with('/') {
            name.pop();
        }
        if let Some(pos) = name.rfind('/') {
            name = name[pos + 1..].to_string();
        }
        if name.is_empty() || name == "." || name == ".." {
            continue;
        }
        entries.push(FileEntry {
            name,
            is_dir: kind == b'd',
            is_link,
            size: size.and_then(|s| s.parse().ok()).unwrap_or(0),
            perms: perms.to_string(),
            modified: format!(
                "{} {} {}",
                month.unwrap_or(""),
                day.unwrap_or(""),
                time.unwrap_or("")
            ),
        });
    }
    (pwd, entries)
}

/// Batch script to download a remote file/dir into a local directory.
pub fn download_batch(local_dir: &str, remote_path: &str) -> String {
    format!("lcd {}\nget -r {}\n", quote(local_dir), quote(remote_path))
}

/// Batch script to upload a local file/dir into a remote directory.
pub fn upload_batch(local_path: &str, remote_dir: &str) -> String {
    format!("cd {}\nput -r {}\n", quote(remote_dir), quote(local_path))
}

pub fn mkdir_batch(remote_dir: &str, name: &str) -> String {
    let target = join_remote(remote_dir, name);
    format!("mkdir {}\n", quote(&target))
}

pub fn remove_batch(remote_dir: &str, name: &str, is_dir: bool) -> String {
    let target = join_remote(remote_dir, name);
    let cmd = if is_dir { "rmdir" } else { "rm" };
    format!("{cmd} {}\n", quote(&target))
}

pub fn rename_batch(remote_dir: &str, old: &str, new: &str) -> String {
    let from = join_remote(remote_dir, old);
    let to = join_remote(remote_dir, new);
    format!("rename {} {}\n", quote(&from), quote(&to))
}

/// Run a batch and turn failures into a concise error string.
pub fn run_batch_checked(spec: &SshSpec, cfg: &Config, batch: &str) -> Result<String> {
    let (ok, stdout, stderr) = run_batch(spec, cfg, batch)?;
    if ok {
        Ok(stdout)
    } else {
        let detail = clean_error(&stderr);
        // Batch stops at the first failure; prefer the more specific message.
        bail!("{detail}");
    }
}


// ---------------------------------------------------------------------------
// Progress-aware transfers
// ---------------------------------------------------------------------------

fn plan_upload(local_path: &Path, remote_dir: &str, cancel: &AtomicBool) -> Result<TransferPlan, PlanError> {
    let meta = fs::metadata(local_path)
        .map_err(|e| PlanError::Failed(format!("Cannot read {}: {e}", local_path.display())))?;
    let name = local_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "item".into());
    let remote_root = join_remote(remote_dir, &name);
    let mut plan = TransferPlan {
        kind: TransferKind::Upload,
        local_dirs: Vec::new(),
        remote_dirs: Vec::new(),
        files: Vec::new(),
    };
    if meta.is_dir() {
        plan.remote_dirs.push(remote_root.clone());
        walk_upload(local_path, &remote_root, "", &mut plan, cancel)?;
    } else {
        plan.files.push(TransferFile {
            local: local_path.display().to_string(),
            remote: remote_root,
            rel: name,
            size: meta.len(),
            is_link: local_path.is_symlink(),
        });
    }
    Ok(plan)
}

fn walk_upload(
    local_dir: &Path,
    remote_dir: &str,
    rel_dir: &str,
    plan: &mut TransferPlan,
    cancel: &AtomicBool,
) -> Result<(), PlanError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(PlanError::Cancelled);
    }
    let rd = fs::read_dir(local_dir)
        .map_err(|e| PlanError::Failed(format!("Cannot read {}: {e}", local_dir.display())))?;
    let mut items: Vec<fs::DirEntry> = rd.filter_map(|e| e.ok()).collect();
    items.sort_by_key(|e| e.file_name());
    for ent in items {
        if cancel.load(Ordering::Relaxed) {
            return Err(PlanError::Cancelled);
        }
        let path = ent.path();
        let name = ent.file_name().to_string_lossy().to_string();
        let rel = if rel_dir.is_empty() {
            name.clone()
        } else {
            format!("{rel_dir}/{name}")
        };
        let remote = join_remote(remote_dir, &name);
        let ft = ent
            .file_type()
            .map_err(|e| PlanError::Failed(format!("Cannot inspect {}: {e}", path.display())))?;
        if ft.is_dir() {
            plan.remote_dirs.push(remote.clone());
            walk_upload(&path, &remote, &rel, plan, cancel)?;
        } else {
            let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            plan.files.push(TransferFile {
                local: path.display().to_string(),
                remote,
                rel,
                size,
                is_link: ft.is_symlink(),
            });
        }
    }
    Ok(())
}

fn plan_download(
    spec: &SshSpec,
    cfg: &Config,
    remote_path: &str,
    root_name: &str,
    size: u64,
    is_dir: bool,
    is_link: bool,
    dest_dir: &str,
    cancel: &AtomicBool,
) -> Result<TransferPlan, PlanError> {
    let remote = normalize_remote(remote_path);
    let root_name = if root_name.trim().is_empty() {
        remote
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("item")
            .to_string()
    } else {
        root_name.to_string()
    };
    let local_root = Path::new(dest_dir).join(&root_name);
    let mut plan = TransferPlan {
        kind: TransferKind::Download,
        local_dirs: Vec::new(),
        remote_dirs: Vec::new(),
        files: Vec::new(),
    };
    let dir = if is_dir {
        true
    } else if is_link {
        // A symlink may point at a directory; probe it before deciding how to
        // enumerate. If probing fails, fall back to a single-file download.
        if cancel.load(Ordering::Relaxed) {
            return Err(PlanError::Cancelled);
        }
        list_remote(spec, cfg, &remote).is_ok()
    } else {
        false
    };
    if dir {
        plan.local_dirs.push(local_root.display().to_string());
        walk_download(spec, cfg, &remote, &local_root, "", &mut plan, cancel)?;
    } else {
        plan.files.push(TransferFile {
            local: local_root.display().to_string(),
            remote,
            rel: root_name,
            size,
            is_link,
        });
    }
    Ok(plan)
}

fn walk_download(
    spec: &SshSpec,
    cfg: &Config,
    remote_dir: &str,
    local_dir: &Path,
    rel_dir: &str,
    plan: &mut TransferPlan,
    cancel: &AtomicBool,
) -> Result<(), PlanError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(PlanError::Cancelled);
    }
    let (cwd, entries) =
        list_remote(spec, cfg, remote_dir).map_err(|e| PlanError::Failed(format!("{e:#}")))?;
    for e in entries {
        if cancel.load(Ordering::Relaxed) {
            return Err(PlanError::Cancelled);
        }
        let remote = join_remote(&cwd, &e.name);
        let local = local_dir.join(&e.name);
        let rel = if rel_dir.is_empty() {
            e.name.clone()
        } else {
            format!("{rel_dir}/{}", e.name)
        };
        if e.is_dir && !e.is_link {
            plan.local_dirs.push(local.display().to_string());
            walk_download(spec, cfg, &remote, &local, &rel, plan, cancel)?;
        } else {
            plan.files.push(TransferFile {
                local: local.display().to_string(),
                remote,
                rel,
                size: e.size,
                is_link: e.is_link,
            });
        }
    }
    Ok(())
}

fn ensure_remote_dirs(spec: &SshSpec, cfg: &Config, dirs: &[String]) -> Result<(), String> {
    if dirs.is_empty() {
        return Ok(());
    }
    let mut batch = String::new();
    for d in dirs {
        // Prefixing with '-' makes sftp ignore "already exists" errors while
        // still creating missing parent/child directories in order.
        batch.push_str(&format!("-mkdir {}\n", quote(d)));
    }
    let (ok, _stdout, stderr) = run_batch(spec, cfg, &batch).map_err(|e| format!("{e:#}"))?;
    if !ok {
        return Err(clean_error(&stderr));
    }
    Ok(())
}

/// Execute a planned upload/download, reporting aggregate progress and
/// honoring the shared cancel flag. Runs on a worker thread.
pub fn transfer_worker(
    spec: &SshSpec,
    cfg: &Config,
    request: TransferRequest,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(TransferProgress),
) -> Result<TransferOutcome, String> {
    let scanning_text = match &request {
        TransferRequest::Upload { .. } => "Scanning local files…",
        TransferRequest::Download { .. } => "Scanning remote folders…",
    };
    progress(TransferProgress {
        current_file: scanning_text.to_string(),
        scanning: true,
        ..Default::default()
    });
    if cancel.load(Ordering::Relaxed) {
        return Ok(TransferOutcome::Cancelled);
    }
    let plan_res = match &request {
        TransferRequest::Upload {
            local_path,
            remote_dir,
        } => plan_upload(Path::new(local_path), remote_dir, cancel),
        TransferRequest::Download {
            remote_path,
            root_name,
            size,
            is_dir,
            is_link,
            dest_dir,
        } => plan_download(
            spec,
            cfg,
            remote_path,
            root_name,
            *size,
            *is_dir,
            *is_link,
            dest_dir,
            cancel,
        ),
    };
    let plan = match plan_res {
        Ok(p) => p,
        Err(PlanError::Cancelled) => return Ok(TransferOutcome::Cancelled),
        Err(PlanError::Failed(e)) => return Err(e),
    };
    if cancel.load(Ordering::Relaxed) {
        return Ok(TransferOutcome::Cancelled);
    }

    match plan.kind {
        TransferKind::Upload => {
            ensure_remote_dirs(spec, cfg, &plan.remote_dirs)?;
        }
        TransferKind::Download => {
            for dir in &plan.local_dirs {
                if cancel.load(Ordering::Relaxed) {
                    return Ok(TransferOutcome::Cancelled);
                }
                fs::create_dir_all(dir)
                    .map_err(|e| format!("Cannot create local directory {dir}: {e}"))?;
            }
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Ok(TransferOutcome::Cancelled);
    }

    let total_bytes: u64 = plan.files.iter().map(|f| f.size).sum();
    let files_total = plan.files.len();
    let mut completed_bytes = 0u64;
    let mut files_done = 0usize;
    progress(TransferProgress {
        bytes_done: 0,
        total_bytes,
        current_file: plan.files.first().map(|f| f.rel.clone()).unwrap_or_default(),
        files_done: 0,
        files_total,
        current_index: if files_total > 0 { 1 } else { 0 },
        file_percent: if files_total == 0 { 100 } else { 0 },
        scanning: false,
    });

    for (idx, file) in plan.files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(TransferOutcome::Cancelled);
        }
        progress(TransferProgress {
            bytes_done: completed_bytes,
            total_bytes,
            current_file: file.rel.clone(),
            files_done,
            files_total,
            current_index: idx + 1,
            file_percent: 0,
            scanning: false,
        });
        let res = transfer_one(
            spec,
            cfg,
            plan.kind,
            file,
            cancel,
            &mut |pct| {
                let pct = pct.min(100);
                let file_bytes = if file.size == 0 {
                    0
                } else {
                    ((file.size as u128 * pct as u128) / 100) as u64
                };
                let bytes_done = completed_bytes + file_bytes.min(file.size);
                progress(TransferProgress {
                    bytes_done,
                    total_bytes,
                    current_file: file.rel.clone(),
                    files_done,
                    files_total,
                    current_index: idx + 1,
                    file_percent: pct,
                    scanning: false,
                });
            },
        );
        match res {
            Ok(SingleOutcome::Done) => {
                completed_bytes += file.size;
                files_done += 1;
            }
            Ok(SingleOutcome::Cancelled) => {
                cleanup_partial(spec, cfg, plan.kind, file);
                return Ok(TransferOutcome::Cancelled);
            }
            Err(e) => {
                cleanup_partial(spec, cfg, plan.kind, file);
                return Err(format!("{}: {e}", file.rel));
            }
        }
    }

    progress(TransferProgress {
        bytes_done: total_bytes,
        total_bytes,
        current_file: String::new(),
        files_done: files_total,
        files_total,
        current_index: files_total,
        file_percent: 100,
        scanning: false,
    });
    Ok(TransferOutcome::Completed)
}

fn cleanup_partial(spec: &SshSpec, cfg: &Config, kind: TransferKind, file: &TransferFile) {
    match kind {
        TransferKind::Download => {
            let _ = fs::remove_file(&file.local);
        }
        TransferKind::Upload => {
            let batch = format!("-rm {}\n", quote(&file.remote));
            let _ = run_batch(spec, cfg, &batch);
        }
    }
}

enum SingleOutcome {
    Done,
    Cancelled,
}

fn append_sample(out: &mut String, s: &str) {
    out.push_str(s);
    if out.len() > 16_384 {
        let mut idx = out.len() - 8_192;
        while idx < out.len() && !out.is_char_boundary(idx) {
            idx += 1;
        }
        *out = out[idx..].to_string();
    }
}

fn trim_tail(tail: &mut String) {
    if tail.len() > 4_096 {
        let mut idx = tail.len() - 2_048;
        while idx < tail.len() && !tail.is_char_boundary(idx) {
            idx += 1;
        }
        *tail = tail[idx..].to_string();
    }
}

/// Extract the rightmost OpenSSH sftp progress percentage from a terminal
/// chunk. Progress lines look like `big.bin  45%  4.5MB  20.0MB/s  00:05 ETA`.
pub fn parse_progress_percent(text: &str) -> Option<u8> {
    let bytes = text.as_bytes();
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        if bytes[i] != b'%' {
            continue;
        }
        let mut j = i;
        while j > 0 && bytes[j - 1].is_ascii_digit() {
            j -= 1;
        }
        if j == i {
            continue;
        }
        if j > 0 && !bytes[j - 1].is_ascii_whitespace() && bytes[j - 1] != b'\r' {
            continue;
        }
        if i + 1 < bytes.len() && !bytes[i + 1].is_ascii_whitespace() {
            continue;
        }
        let mut k = i + 1;
        while k < bytes.len() && bytes[k].is_ascii_whitespace() {
            k += 1;
        }
        if k < bytes.len() && !bytes[k].is_ascii_digit() {
            continue;
        }
        if let Ok(v) = text[j..i].parse::<u16>() {
            if v <= 100 {
                return Some(v as u8);
            }
        }
    }
    None
}

/// Scan interactive-sftp output for a failure message. Interactive sftp
/// exits 0 even when a get/put fails, so errors must be detected from the
/// output. Command echoes, prompts, progress lines and transfer banners
/// are skipped; the remaining signatures are the messages OpenSSH prints
/// for authentication, missing-file and remote-open failures.
fn find_transfer_error(output: &str) -> Option<String> {
    for raw in output.split(|c| c == '\r' || c == '\n') {
        let line = raw.trim().trim_start_matches("sftp> ").trim();
        if line.is_empty() || line.starts_with("sftp>") {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("connected to ")
            || lower.starts_with("progress meter enabled")
            || lower.starts_with("fetching ")
            || lower.starts_with("uploading ")
            || lower == "progress"
            || lower == "quit"
            || lower.starts_with("progress ")
            || lower.starts_with("get ")
            || lower.starts_with("put ")
            || lower.starts_with("lcd ")
            || lower.starts_with("cd ")
            || lower.starts_with("ls ")
            || parse_progress_percent(line).is_some()
        {
            continue;
        }
        if lower.contains("permission denied")
            || lower.contains("not found.")
            || lower.contains("couldn't")
            || lower.contains("dest open")
            || lower.contains("connection closed")
            || lower.contains("connection reset")
            || lower.contains("access denied")
            || lower.contains("broken pipe")
        {
            return Some(line.to_string());
        }
    }
    None
}

fn clean_transfer_error(output: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for raw in output.split(|c| c == '\r' || c == '\n') {
        let line = raw.trim().trim_start_matches("sftp> ").trim();
        if line.is_empty() || line.starts_with("sftp>") {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower == "progress"
            || lower == "quit"
            || lower.starts_with("progress ")
            || lower.starts_with("get ")
            || lower.starts_with("put ")
            || lower.starts_with("lcd ")
            || lower.starts_with("cd ")
            || lower.starts_with("ls ")
        {
            continue;
        }
        if parse_progress_percent(line).is_some() {
            continue;
        }
        lines.push(line.to_string());
    }
    if lines.is_empty() {
        "sftp transfer failed".into()
    } else {
        lines[lines.len().saturating_sub(2)..].join(" | ")
    }
}

fn transfer_batch(kind: TransferKind, file: &TransferFile) -> String {
    // OpenSSH enables its live progress meter by default in interactive mode.
    // Sending `progress` here would *toggle* it off ("Progress meter disabled"),
    // leaving the transfer with no intermediate percentages.
    match kind {
        TransferKind::Download => format!(
            "get {} {}\nquit\n",
            quote(&file.remote),
            quote(&file.local)
        ),
        TransferKind::Upload => format!(
            "put {} {}\nls -l {}\nquit\n",
            quote(&file.local),
            quote(&file.remote),
            quote(&file.remote)
        ),
    }
}

fn transfer_one(
    spec: &SshSpec,
    cfg: &Config,
    kind: TransferKind,
    file: &TransferFile,
    cancel: &AtomicBool,
    on_pct: &mut dyn FnMut(u8),
) -> Result<SingleOutcome, String> {
    let pty = native_pty_system();
    let pair = pty
        .openpty(PtySize {
            rows: 40,
            cols: 220,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("cannot allocate pty: {e}"))?;
    // Prefer a fresh connection authenticated with the vault password via
    // askpass. When no password is available but the interactive session's
    // ControlMaster is already authenticated, ride that master instead.
    let argv = if spec.password.is_none() && ssh::master_alive(spec, cfg) {
        ssh::sftp_master_transfer_argv(spec, cfg)
    } else {
        ssh::sftp_transfer_argv(spec, cfg)
    };
    if argv.is_empty() {
        return Err("empty sftp argv".into());
    }
    let mut cmd = CommandBuilder::new(&argv[0]);
    cmd.args(&argv[1..]);
    cmd.env("TERM", "xterm-256color");
    for key in ["SSH_ASKPASS", "SSH_ASKPASS_REQUIRE", "TERMECT_ASKPASS_SECRET"] {
        cmd.env_remove(key);
    }
    for (k, v) in ssh::askpass_env(spec) {
        cmd.env(k, v);
    }
    let mut child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|e| format!("cannot start sftp: {e}"))?;
    let child_pid = child.process_id();
    drop(pair.slave);
    let master = pair.master;
    let mut reader = master
        .try_clone_reader()
        .map_err(|e| format!("cannot read sftp pty: {e}"))?;
    let mut writer = master
        .take_writer()
        .map_err(|e| format!("cannot write sftp pty: {e}"))?;

    let batch = transfer_batch(kind, file);
    // The batch includes an explicit `quit`, so the client exits after the
    // transfer even though the pty master stays open for reading.
    if let Err(e) = writer.write_all(batch.as_bytes()).and_then(|_| writer.flush()) {
        if let Some(pid) = child_pid {
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
        } else {
            let _ = child.kill();
        }
        return Err(format!("cannot feed sftp commands: {e}"));
    }
    drop(writer);

    let (chunk_tx, chunk_rx) = mpsc::channel::<Vec<u8>>();
    let reader_thread = thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if chunk_tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    let mut output = String::new();
    let mut tail = String::new();
    let mut last_emit = 0u8;
    let mut cancelled = false;
    let mut status = None;
    loop {
        if cancel.load(Ordering::Relaxed) && !cancelled {
            cancelled = true;
            // portable-pty's kill() sends SIGHUP, which OpenSSH's sftp client
            // can ignore. Send SIGKILL so a cancelled transfer actually stops.
            if let Some(pid) = child_pid {
                // sftp spawns an `ssh` child which inherits the pty slave and
                // keeps the master from reaching EOF. portable-pty starts the
                // child as a session/process-group leader, so signal the whole
                // process group rather than just the sftp pid.
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
            } else {
                let _ = child.kill();
            }
        }
        loop {
            match chunk_rx.try_recv() {
                Ok(bytes) => {
                    let s = String::from_utf8_lossy(&bytes);
                    append_sample(&mut output, &s);
                    tail.push_str(&s);
                    if let Some(pct) = parse_progress_percent(&tail) {
                        if pct != last_emit {
                            last_emit = pct;
                            on_pct(pct);
                        }
                    }
                    if let Some(pos) = tail.rfind(|c: char| c == '\r' || c == '\n') {
                        tail.drain(..=pos);
                    }
                    trim_tail(&mut tail);
                }
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
        match child.try_wait() {
            Ok(Some(st)) => {
                status = Some(st);
                break;
            }
            Ok(None) => {}
            Err(_) => {
                let _ = child.kill();
                break;
            }
        }
        thread::sleep(Duration::from_millis(10));
    }

    let _ = reader_thread.join();
    while let Ok(bytes) = chunk_rx.try_recv() {
        let s = String::from_utf8_lossy(&bytes);
        append_sample(&mut output, &s);
        tail.push_str(&s);
        if let Some(pct) = parse_progress_percent(&tail) {
            if pct != last_emit {
                last_emit = pct;
                on_pct(pct);
            }
        }
        if let Some(pos) = tail.rfind(|c: char| c == '\r' || c == '\n') {
            tail.drain(..=pos);
        }
        trim_tail(&mut tail);
    }

    if cancelled {
        return Ok(SingleOutcome::Cancelled);
    }
    let ok = status.map(|s| s.success()).unwrap_or(false);
    if !ok {
        return Err(clean_transfer_error(&output));
    }
    // Interactive sftp exits 0 even on transfer failure; check the output.
    if let Some(err) = find_transfer_error(&output) {
        return Err(err);
    }
    match kind {
        TransferKind::Download => {
            // The planned size of a symlink is the link length, not the
            // target content, so only verify regular files.
            match fs::metadata(&file.local) {
                Ok(m) => {
                    if !file.is_link && file.size > 0 && m.len() != file.size {
                        return Err(format!(
                            "download incomplete: got {} of {} bytes",
                            m.len(),
                            file.size
                        ));
                    }
                }
                Err(e) => return Err(format!("downloaded file missing: {e}")),
            }
        }
        TransferKind::Upload => {
            // The trailing `ls -l` in the batch verifies the remote size.
            let local_len = fs::metadata(&file.local).map(|m| m.len()).unwrap_or(u64::MAX);
            let base = file
                .remote
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or(&file.remote);
            let (_, entries) = parse_ls(&output);
            if !entries.iter().any(|e| e.name == base && e.size == local_len) {
                return Err(format!("upload verification failed for {}", file.remote));
            }
        }
    }
    if last_emit != 100 {
        on_pct(100);
    }
    Ok(SingleOutcome::Done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_and_quotes() {
        assert_eq!(join_remote("/home/me", "docs"), "/home/me/docs");
        assert_eq!(join_remote("/home/me", ".."), "/home");
        assert_eq!(join_remote("/", ".."), "/");
        assert_eq!(parent_remote("/home/me"), "/home");
        assert_eq!(parent_remote("/"), "/");
        assert_eq!(quote(r#"/tmp/a "b" c"#), r#""/tmp/a \"b\" c""#);
    }

    #[test]
    fn parses_sftp_ls_output() {
        let sample = "\
sftp> pwd
Remote working directory: /home/deploy
sftp> ls -la \"/home/deploy\"
drwxr-xr-x    5 deploy   deploy       4096 Jan 12 10:22 .
drwxr-xr-x    3 root     root         4096 Jan  1 09:00 ..
-rw-r--r--    1 deploy   deploy        220 Jan  2 11:00 .bashrc
drwxr-xr-x    2 deploy   deploy       4096 Feb 14  2024 my project
-rw-r--r--    1 deploy   deploy      12345 Mar  5 08:15 notes with spaces.txt
lrwxrwxrwx    1 deploy   deploy          9 Jan  1 09:00 link -> /etc/hosts
";
        let (pwd, entries) = parse_ls(sample);
        assert_eq!(pwd.as_deref(), Some("/home/deploy"));
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].name, ".bashrc");
        assert!(!entries[0].is_dir);
        assert!(entries[1].is_dir);
        assert_eq!(entries[1].name, "my project");
        assert_eq!(entries[2].name, "notes with spaces.txt");
        assert_eq!(entries[2].size, 12345);
        assert!(entries[3].is_link);
        assert_eq!(entries[3].name, "link");
    }

    #[test]
    fn parses_sftp_prefixed_output() {
        let sample = "\
sftp> pwd
Remote working directory: /home/me
sftp> ls -la \"/home/me\"
drwx------    ? me       me            628 Dec 16 20:56 /home/me/.
drwxr-xr-x    ? root     root            8 Aug 29 20:28 /home/me/..
-rw-r--r--    ? me       me             78 Dec 16 20:14 /home/me/.bashrc
drwxr-xr-x    ? me       me             12 Sep 11 09:27 /home/me/Documents
lrwxrwxrwx    ? me       me              9 Jan  1 09:00 /home/me/link -> /etc/hosts
";
        let (pwd, entries) = parse_ls(sample);
        assert_eq!(pwd.as_deref(), Some("/home/me"));
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec![".bashrc", "Documents", "link"]);
        assert!(entries[1].is_dir);
        assert!(entries[2].is_link);
    }

    #[test]
    fn parses_relative_ls_after_cd() {
        let sample = "\
sftp> cd \"/home/me/a/b\"\r
sftp> pwd\r
Remote working directory: /home/me/a/b\r
sftp> ls -la .\r
drwxr-xr-x    ? me       me             80 Dec 16 22:43 ./.\r
drwxr-xr-x    ? me       me             60 Dec 16 22:43 ./..\r
-rw-r--r--    ? me       me       15728640 Dec 16 22:43 ./deep file.bin\r
";
        let (pwd, entries) = parse_ls(sample);
        assert_eq!(pwd.as_deref(), Some("/home/me/a/b"));
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "deep file.bin");
        assert_eq!(entries[0].size, 15728640);
    }

    #[test]
    fn extracts_sftp_progress_percentages() {
        assert_eq!(parse_progress_percent("big.bin   0%    0     0.0KB/s   --:-- ETA"), Some(0));
        assert_eq!(
            parse_progress_percent("big.bin  45%    4.5MB  20.0MB/s   00:05 ETA"),
            Some(45)
        );
        assert_eq!(
            parse_progress_percent("big.bin 100%   15MB 217.9MB/s   00:00"),
            Some(100)
        );
        assert_eq!(
            parse_progress_percent("report 50% done.txt  42%  1MB  1MB/s  00:01"),
            Some(42)
        );
        assert_eq!(parse_progress_percent("File \"50%.txt\" not found."), None);
        assert_eq!(parse_progress_percent("no progress here"), None);
        // Chunk split right after a percentage token.
        assert_eq!(parse_progress_percent("file.bin  7"), None);
        assert_eq!(parse_progress_percent("file.bin  73%"), Some(73));
    }

    #[test]
    fn transfer_batches_leave_live_progress_enabled() {
        let file = TransferFile {
            local: "/tmp/a b.bin".into(),
            remote: "/tmp/c d.bin".into(),
            rel: "a b.bin".into(),
            size: 1,
            is_link: false,
        };
        let download = transfer_batch(TransferKind::Download, &file);
        assert!(download.starts_with("get "));
        assert!(!download.lines().any(|line| line.trim() == "progress"));

        let upload = transfer_batch(TransferKind::Upload, &file);
        assert!(upload.starts_with("put "));
        assert!(!upload.lines().any(|line| line.trim() == "progress"));
    }

    #[test]
    fn computes_overall_transfer_percent() {
        let p = TransferProgress {
            bytes_done: 250,
            total_bytes: 1000,
            ..Default::default()
        };
        assert_eq!(p.percent(), 25);
        let zero = TransferProgress {
            files_done: 1,
            files_total: 4,
            ..Default::default()
        };
        assert_eq!(zero.percent(), 25);
        let scanning = TransferProgress {
            scanning: true,
            ..Default::default()
        };
        assert_eq!(scanning.percent(), 0);
    }

    #[test]
    fn cleans_transfer_error_output() {
        let out = "sftp> progress\r\nprogress\r\nget \"/tmp/a\" \"/tmp/b\"\r\nFile \"/tmp/a\" not found.\r\n";
        assert_eq!(clean_transfer_error(out), "File \"/tmp/a\" not found.");
    }

    #[test]
    fn detects_interactive_transfer_errors() {
        // Authentication failure (batch mode used to hide this behind
        // "Permission denied (publickey,...)" with no password attempt).
        let auth = "alpine@127.0.0.1: Permission denied (publickey,password).\r\nConnection closed\r\n";
        assert_eq!(
            find_transfer_error(auth).as_deref(),
            Some("alpine@127.0.0.1: Permission denied (publickey,password).")
        );
        let missing = "Connected to 127.0.0.1.\nsftp> get \"/x\" \"/y\"\nFile \"/x\" not found.\nsftp> quit\n";
        assert_eq!(find_transfer_error(missing).as_deref(), Some("File \"/x\" not found."));
        let dest = "sftp> put \"/tmp/a\" \"/bad/a\"\nUploading /tmp/a to /bad/a\ndest open \"/bad/a\": No such file or directory\nsftp> quit\n";
        assert!(find_transfer_error(dest).unwrap().starts_with("dest open"));

        // Successful interactive output must not false-positive.
        let ok = "Connected to 127.0.0.1.\nsftp> progress\nProgress meter enabled\nsftp> get \"/home/alpine/hello.txt\" \"/tmp/hello.txt\"\nFetching /home/alpine/hello.txt to /tmp/hello.txt\nhello.txt             100%   15     1.5KB/s   00:00\nsftp> put \"/tmp/up.txt\" \"/home/alpine/up.txt\"\nUploading /tmp/up.txt to /home/alpine/up.txt\nsftp> ls -l \"/home/alpine/up.txt\"\n-rw-r--r--    ? alpine   alpine         15 Dec 23 21:17 /home/alpine/up.txt\nsftp> quit\n";
        assert_eq!(find_transfer_error(ok), None);
    }
}
