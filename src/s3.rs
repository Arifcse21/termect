//! S3-compatible object browser backend.
//!
//! Termect uses the system AWS CLI (`aws s3api` / `aws s3`) rather than a
//! bundled HTTP/TLS client. Credentials are passed only through child process
//! environment variables, never argv, and an optional custom endpoint enables
//! S3-compatible services such as MinIO, Ceph RGW or Cloudflare R2.

use std::fs;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde_json::Value;
use zeroize::Zeroizing;

use crate::sftp::{FileEntry, TransferOutcome, TransferProgress};
use crate::session::Session;
use crate::util;

#[derive(Clone, Default)]
pub struct S3Spec {
    pub aws_exe: String,
    pub endpoint: String,
    pub region: String,
    pub profile: String,
    pub access_key: String,
    pub secret_key: Option<Zeroizing<String>>,
}

impl std::fmt::Debug for S3Spec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3Spec")
            .field("aws_exe", &self.aws_exe)
            .field("endpoint", &self.endpoint)
            .field("region", &self.region)
            .field("profile", &self.profile)
            .field("access_key", &self.access_key)
            .field("has_secret_key", &self.secret_key.is_some())
            .finish()
    }
}

pub fn spec_from_session(session: &Session, secret: Option<String>, aws_exe: String) -> S3Spec {
    S3Spec {
        aws_exe,
        endpoint: session
            .s3_endpoint
            .trim()
            .trim_end_matches('/')
            .to_string(),
        region: session.s3_region.trim().to_string(),
        profile: session.s3_profile.trim().to_string(),
        access_key: session.s3_access_key.trim().to_string(),
        secret_key: secret.map(Zeroizing::new),
    }
}

/// Resolve the AWS CLI executable. `TERMECT_AWS` can point at a custom binary
/// or name on PATH (useful for wrappers/tests).
pub fn aws_exe() -> std::result::Result<String, String> {
    if let Ok(custom) = std::env::var("TERMECT_AWS") {
        let custom = custom.trim();
        if !custom.is_empty() {
            if custom.contains('/') {
                let p = util::expand_tilde(custom);
                if p.is_file() {
                    return Ok(p.display().to_string());
                }
                return Err(format!(
                    "TERMECT_AWS points to a missing file: {}",
                    p.display()
                ));
            }
            if let Some(p) = util::which(custom) {
                return Ok(p.display().to_string());
            }
            return Err(format!(
                "TERMECT_AWS names a program not found on PATH: {custom}"
            ));
        }
    }
    util::which("aws")
        .map(|p| p.display().to_string())
        .ok_or_else(|| {
            "AWS CLI (`aws`) not found on PATH.\n\nInstall AWS CLI v2 (Arch: `sudo pacman -S aws-cli`, or `pipx install awscli`) and try again.".into()
        })
}

// ---------------------------------------------------------------------------
// Paths and S3 URIs
// ---------------------------------------------------------------------------

/// Normalize an S3 browser path. An empty string is the bucket-list root;
/// otherwise the first segment is the bucket and the rest is a key prefix.
pub fn normalize_path(path: &str) -> String {
    let path = path.trim();
    let path = path.strip_prefix("s3://").unwrap_or(path);
    path.trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

pub fn join_path(dir: &str, name: &str) -> String {
    let d = normalize_path(dir);
    let n = name.trim_matches('/');
    if d.is_empty() {
        n.to_string()
    } else if n.is_empty() {
        d
    } else {
        format!("{d}/{n}")
    }
}

pub fn parent_path(path: &str) -> String {
    let p = normalize_path(path);
    match p.rfind('/') {
        Some(i) => p[..i].to_string(),
        None => String::new(),
    }
}

/// Split a normalized browser path into `(bucket, key-prefix)`.
pub fn split_bucket(path: &str) -> Option<(String, String)> {
    let p = normalize_path(path);
    if p.is_empty() {
        return None;
    }
    match p.split_once('/') {
        Some((bucket, rest)) if !bucket.is_empty() => {
            Some((bucket.to_string(), rest.trim_matches('/').to_string()))
        }
        Some(_) => None,
        None => Some((p, String::new())),
    }
}

/// Display a directory/prefix path with an `s3://` scheme and trailing slash.
pub fn display_uri(path: &str) -> String {
    let p = normalize_path(path);
    if p.is_empty() {
        return "s3://".into();
    }
    match p.split_once('/') {
        Some((bucket, rest)) if !rest.is_empty() => format!("s3://{bucket}/{rest}/"),
        Some((bucket, _)) => format!("s3://{bucket}/"),
        None => format!("s3://{p}/"),
    }
}

/// Display an object path with an `s3://` scheme (no trailing slash).
pub fn display_object(path: &str) -> String {
    format!("s3://{}", normalize_path(path))
}

pub fn display_target(path: &str, is_dir: bool) -> String {
    if is_dir {
        display_uri(path)
    } else {
        display_object(path)
    }
}

fn folder_uri(path: &str) -> String {
    let p = normalize_path(path);
    format!("s3://{p}/")
}

fn object_uri(path: &str) -> String {
    format!("s3://{}", normalize_path(path))
}

// ---------------------------------------------------------------------------
// CLI environment / invocation
// ---------------------------------------------------------------------------

fn apply_spec_env(cmd: &mut Command, spec: &S3Spec) {
    // Keep the pager out of captured stdout/stderr on AWS CLI v2.
    cmd.env("AWS_PAGER", "");
    let access = spec.access_key.trim();
    let profile = spec.profile.trim();
    if !access.is_empty() {
        // Explicit session keys win over any inherited profile or temporary
        // credentials; the secret key is only ever placed in the environment.
        cmd.env_remove("AWS_PROFILE");
        cmd.env_remove("AWS_DEFAULT_PROFILE");
        cmd.env_remove("AWS_SESSION_TOKEN");
        cmd.env("AWS_ACCESS_KEY_ID", access);
        if let Some(secret) = &spec.secret_key {
            cmd.env("AWS_SECRET_ACCESS_KEY", secret.as_str());
        } else {
            cmd.env_remove("AWS_SECRET_ACCESS_KEY");
        }
    } else if !profile.is_empty() {
        // Make the selected shared-credentials profile win over env keys.
        cmd.env_remove("AWS_ACCESS_KEY_ID");
        cmd.env_remove("AWS_SECRET_ACCESS_KEY");
        cmd.env_remove("AWS_SESSION_TOKEN");
        cmd.env_remove("AWS_DEFAULT_PROFILE");
        cmd.env("AWS_PROFILE", profile);
    }
    let region = spec.region.trim();
    if !region.is_empty() {
        cmd.env("AWS_REGION", region);
        cmd.env("AWS_DEFAULT_REGION", region);
    }
}

fn cli_command(spec: &S3Spec, args: &[String]) -> Command {
    let mut cmd = Command::new(&spec.aws_exe);
    cmd.args(args);
    apply_spec_env(&mut cmd, spec);
    cmd
}

fn global_args(spec: &S3Spec) -> Vec<String> {
    let mut args = Vec::new();
    if !spec.endpoint.trim().is_empty() {
        args.push("--endpoint-url".into());
        args.push(spec.endpoint.trim().trim_end_matches('/').to_string());
    }
    args
}

fn clean_error(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        "AWS CLI command failed".into()
    } else {
        let start = lines.len().saturating_sub(3);
        lines[start..].join(" | ")
    }
}

fn run_cli(spec: &S3Spec, args: &[String]) -> Result<(bool, String, String)> {
    let output = cli_command(spec, args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| anyhow::anyhow!("cannot start `{}`: {e}", spec.aws_exe))?;
    Ok((
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    ))
}

fn run_checked(spec: &S3Spec, args: &[String]) -> Result<String> {
    let (ok, stdout, stderr) = run_cli(spec, args)?;
    if !ok {
        bail!("{}", clean_error(&stderr));
    }
    Ok(stdout)
}

// ---------------------------------------------------------------------------
// JSON parsing (pure helpers, unit-tested)
// ---------------------------------------------------------------------------

fn short_date(raw: &str) -> String {
    let raw = raw.trim();
    let date = raw.split('T').next().unwrap_or(raw);
    date.chars().take(10).collect()
}

pub fn parse_buckets(json: &str) -> Result<Vec<FileEntry>> {
    let v: Value = serde_json::from_str(json).context("invalid AWS CLI JSON output")?;
    let mut entries = Vec::new();
    if let Some(buckets) = v.get("Buckets").and_then(Value::as_array) {
        for b in buckets {
            let Some(name) = b.get("Name").and_then(Value::as_str) else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            entries.push(FileEntry {
                name: name.to_string(),
                is_dir: true,
                is_link: false,
                size: 0,
                perms: "bucket".into(),
                modified: b
                    .get("CreationDate")
                    .and_then(Value::as_str)
                    .map(short_date)
                    .unwrap_or_default(),
            });
        }
    }
    Ok(entries)
}

pub fn parse_objects_page(
    json: &str,
    prefix: &str,
) -> Result<(Vec<FileEntry>, Option<String>)> {
    let v: Value = serde_json::from_str(json).context("invalid AWS CLI JSON output")?;
    let mut entries = Vec::new();
    if let Some(prefixes) = v.get("CommonPrefixes").and_then(Value::as_array) {
        for cp in prefixes {
            let Some(raw) = cp.get("Prefix").and_then(Value::as_str) else {
                continue;
            };
            if !raw.starts_with(prefix) {
                continue;
            }
            let rel = &raw[prefix.len()..];
            let rel = rel.trim_end_matches('/');
            let name = rel.rsplit('/').next().unwrap_or(rel);
            if name.is_empty() {
                continue;
            }
            entries.push(FileEntry {
                name: name.to_string(),
                is_dir: true,
                is_link: false,
                size: 0,
                perms: "prefix".into(),
                modified: String::new(),
            });
        }
    }
    if let Some(contents) = v.get("Contents").and_then(Value::as_array) {
        for obj in contents {
            let Some(key) = obj.get("Key").and_then(Value::as_str) else {
                continue;
            };
            if key.ends_with('/') || key == prefix || !key.starts_with(prefix) {
                continue;
            }
            let rel = &key[prefix.len()..];
            if rel.is_empty() || rel.contains('/') {
                continue;
            }
            entries.push(FileEntry {
                name: rel.to_string(),
                is_dir: false,
                is_link: false,
                size: obj.get("Size").and_then(Value::as_u64).unwrap_or(0),
                perms: "object".into(),
                modified: obj
                    .get("LastModified")
                    .and_then(Value::as_str)
                    .map(short_date)
                    .unwrap_or_default(),
            });
        }
    }
    let token = v
        .get("NextContinuationToken")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    Ok((entries, token))
}

// ---------------------------------------------------------------------------
// Browsing
// ---------------------------------------------------------------------------

fn list_buckets(spec: &S3Spec) -> Result<Vec<FileEntry>> {
    let mut args = global_args(spec);
    args.extend([
        "--no-paginate".into(),
        "s3api".into(),
        "list-buckets".into(),
        "--output".into(),
        "json".into(),
    ]);
    let out = run_checked(spec, &args)?;
    let mut entries = parse_buckets(&out)?;
    crate::sftp::sort_entries(&mut entries);
    Ok(entries)
}

fn list_bucket_prefix(spec: &S3Spec, bucket: &str, prefix: &str) -> Result<Vec<FileEntry>> {
    let list_prefix = if prefix.is_empty() {
        String::new()
    } else {
        format!("{prefix}/")
    };
    let mut entries = Vec::new();
    let mut token: Option<String> = None;
    loop {
        let mut args = global_args(spec);
        args.extend([
            "--no-paginate".into(),
            "s3api".into(),
            "list-objects-v2".into(),
            "--bucket".into(),
            bucket.to_string(),
            "--delimiter".into(),
            "/".into(),
            "--output".into(),
            "json".into(),
        ]);
        if !list_prefix.is_empty() {
            args.push("--prefix".into());
            args.push(list_prefix.clone());
        }
        if let Some(t) = &token {
            args.push("--continuation-token".into());
            args.push(t.clone());
        }
        let out = run_checked(spec, &args)?;
        let (mut page, next) = parse_objects_page(&out, &list_prefix)?;
        entries.append(&mut page);
        match next {
            Some(t) => token = Some(t),
            None => break,
        }
    }
    crate::sftp::sort_entries(&mut entries);
    Ok(entries)
}

/// List buckets at the root, or objects/prefixes inside a bucket path.
/// Returns `(normalized_cwd, entries)`.
pub fn list_path(spec: &S3Spec, path: &str) -> Result<(String, Vec<FileEntry>)> {
    let cwd = normalize_path(path);
    match split_bucket(&cwd) {
        None => Ok((String::new(), list_buckets(spec)?)),
        Some((bucket, prefix)) => Ok((cwd, list_bucket_prefix(spec, &bucket, &prefix)?)),
    }
}

/// Delete one object or recursively delete a key prefix (virtual folder).
pub fn delete_entry(spec: &S3Spec, path: &str, is_dir: bool) -> Result<()> {
    let Some((bucket, key)) = split_bucket(path) else {
        bail!("No bucket selected");
    };
    if key.is_empty() {
        bail!("Removing whole buckets is not supported — open the bucket and delete its objects instead");
    }
    let mut args = global_args(spec);
    let uri = if is_dir {
        folder_uri(&format!("{bucket}/{key}"))
    } else {
        object_uri(&format!("{bucket}/{key}"))
    };
    args.extend([
        "s3".into(),
        "rm".into(),
        uri,
        "--only-show-errors".into(),
    ]);
    if is_dir {
        args.push("--recursive".into());
    }
    run_checked(spec, &args)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Transfers
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub enum S3TransferRequest {
    Upload {
        local_path: String,
        remote_dir: String,
    },
    Download {
        remote_path: String,
        root_name: String,
        size: u64,
        is_dir: bool,
        dest_dir: String,
    },
}

fn build_transfer_args(spec: &S3Spec, request: &S3TransferRequest) -> Result<Vec<String>, String> {
    let mut args = global_args(spec);
    match request {
        S3TransferRequest::Upload {
            local_path,
            remote_dir,
        } => {
            let local = Path::new(local_path);
            let meta = fs::metadata(local)
                .map_err(|e| format!("Cannot read {}: {e}", local.display()))?;
            let Some((bucket, prefix)) = split_bucket(remote_dir) else {
                return Err("Open a bucket before uploading".into());
            };
            if bucket.is_empty() {
                return Err("Open a bucket before uploading".into());
            }
            let name = local
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "item".into());
            let target = if prefix.is_empty() {
                format!("{bucket}/{name}")
            } else {
                format!("{bucket}/{prefix}/{name}")
            };
            let dest_uri = if meta.is_dir() {
                folder_uri(&target)
            } else {
                object_uri(&target)
            };
            args.extend([
                "s3".into(),
                "cp".into(),
                local.display().to_string(),
                dest_uri,
                "--only-show-errors".into(),
            ]);
            if meta.is_dir() {
                args.push("--recursive".into());
            }
        }
        S3TransferRequest::Download {
            remote_path,
            root_name,
            is_dir,
            dest_dir,
            ..
        } => {
            let Some((bucket, key)) = split_bucket(remote_path) else {
                return Err("No bucket selected".into());
            };
            if key.is_empty() {
                return Err("Cannot download a whole bucket — open the bucket and choose an object or prefix".into());
            }
            let root = if root_name.trim().is_empty() {
                key.trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or("item")
                    .to_string()
            } else {
                root_name.trim_matches('/').to_string()
            };
            let target_local = Path::new(dest_dir).join(&root);
            let src_uri = if *is_dir {
                folder_uri(&format!("{bucket}/{key}"))
            } else {
                object_uri(&format!("{bucket}/{key}"))
            };
            args.extend([
                "s3".into(),
                "cp".into(),
                src_uri,
                target_local.display().to_string(),
                "--only-show-errors".into(),
            ]);
            if *is_dir {
                args.push("--recursive".into());
            }
        }
    }
    Ok(args)
}

enum CliOutcome {
    Finished { ok: bool, stderr: String },
    Cancelled,
}

fn kill_cli(child: &mut std::process::Child) {
    // Put the AWS CLI in its own process group before spawning so a cancelled
    // transfer also stops any helper process a wrapper script may have started.
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn run_cli_cancellable(
    spec: &S3Spec,
    args: &[String],
    cancel: &AtomicBool,
) -> Result<CliOutcome, String> {
    let mut cmd = cli_command(spec, args);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    unsafe {
        cmd.pre_exec(|| {
            if libc::setpgid(0, 0) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot start `{}`: {e}", spec.aws_exe))?;
    let stderr = child.stderr.take();
    let reader = thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut pipe) = stderr {
            let mut buf = [0u8; 4096];
            loop {
                match pipe.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => text.push_str(&String::from_utf8_lossy(&buf[..n])),
                    Err(_) => break,
                }
            }
        }
        text
    });
    loop {
        if cancel.load(Ordering::Relaxed) {
            kill_cli(&mut child);
            let _ = reader.join();
            return Ok(CliOutcome::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let stderr = reader.join().unwrap_or_default();
                return Ok(CliOutcome::Finished {
                    ok: status.success(),
                    stderr,
                });
            }
            Ok(None) => {}
            Err(e) => {
                kill_cli(&mut child);
                let _ = reader.join();
                return Err(format!("cannot wait for `{}`: {e}", spec.aws_exe));
            }
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn cleanup_failed_download(request: &S3TransferRequest) {
    if let S3TransferRequest::Download {
        root_name,
        is_dir: false,
        dest_dir,
        ..
    } = request
    {
        let root = root_name.trim_matches('/');
        if !root.is_empty() {
            let _ = fs::remove_file(Path::new(dest_dir).join(root));
        }
    }
}

pub fn transfer_worker(
    spec: &S3Spec,
    request: S3TransferRequest,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(TransferProgress),
) -> Result<TransferOutcome, String> {
    let (current_file, total_bytes) = match &request {
        S3TransferRequest::Upload { local_path, .. } => {
            let name = Path::new(local_path)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "item".into());
            let size = fs::metadata(local_path)
                .map(|m| if m.is_file() { m.len() } else { 0 })
                .unwrap_or(0);
            (format!("Uploading {name}…"), size)
        }
        S3TransferRequest::Download {
            root_name, size, ..
        } => (format!("Downloading {root_name}…"), *size),
    };
    progress(TransferProgress {
        total_bytes,
        current_file,
        files_total: 1,
        current_index: 1,
        scanning: false,
        ..Default::default()
    });
    if cancel.load(Ordering::Relaxed) {
        return Ok(TransferOutcome::Cancelled);
    }
    let args = build_transfer_args(spec, &request)?;
    let outcome = run_cli_cancellable(spec, &args, cancel)?;
    match outcome {
        CliOutcome::Cancelled => {
            cleanup_failed_download(&request);
            Ok(TransferOutcome::Cancelled)
        }
        CliOutcome::Finished { ok: true, .. } => {
            progress(TransferProgress {
                bytes_done: total_bytes,
                total_bytes,
                current_file: String::new(),
                files_done: 1,
                files_total: 1,
                current_index: 1,
                file_percent: 100,
                scanning: false,
            });
            Ok(TransferOutcome::Completed)
        }
        CliOutcome::Finished { ok: false, stderr } => {
            cleanup_failed_download(&request);
            Err(clean_error(&stderr))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn paths_and_uris() {
        assert_eq!(normalize_path(" /bucket//dir/ "), "bucket/dir");
        assert_eq!(normalize_path("s3://bucket/dir"), "bucket/dir");
        assert_eq!(join_path("bucket/dir", "file.txt"), "bucket/dir/file.txt");
        assert_eq!(join_path("", "bucket"), "bucket");
        assert_eq!(parent_path("bucket/dir/file.txt"), "bucket/dir");
        assert_eq!(parent_path("bucket"), "");
        assert_eq!(
            split_bucket("bucket/dir"),
            Some(("bucket".into(), "dir".into()))
        );
        assert_eq!(split_bucket(""), None);
        assert_eq!(display_uri(""), "s3://");
        assert_eq!(display_uri("bucket"), "s3://bucket/");
        assert_eq!(display_uri("bucket/dir"), "s3://bucket/dir/");
        assert_eq!(display_object("bucket/dir/file.txt"), "s3://bucket/dir/file.txt");
        assert_eq!(display_target("bucket/dir", true), "s3://bucket/dir/");
        assert_eq!(display_target("bucket/dir/file", false), "s3://bucket/dir/file");
    }

    #[test]
    fn parses_buckets_and_objects() {
        let buckets = r#"{"Buckets":[
            {"Name":"alpha","CreationDate":"2026-01-02T03:04:05Z"},
            {"Name":"beta"}
        ]}"#;
        let entries = parse_buckets(buckets).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "alpha");
        assert!(entries[0].is_dir);
        assert_eq!(entries[0].modified, "2026-01-02");

        let page = r#"{
            "CommonPrefixes":[{"Prefix":"dir/sub/"},{"Prefix":"dir/empty/"}],
            "Contents":[
                {"Key":"dir/","Size":0,"LastModified":"2026-02-03T04:05:06Z"},
                {"Key":"dir/a.txt","Size":42,"LastModified":"2026-02-03T04:05:06Z"},
                {"Key":"dir/nested/b.txt","Size":7}
            ],
            "NextContinuationToken":"next-page"
        }"#;
        let (mut entries, token) = parse_objects_page(page, "dir/").unwrap();
        assert_eq!(token.as_deref(), Some("next-page"));
        crate::sftp::sort_entries(&mut entries);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["empty", "sub", "a.txt"]);
        assert_eq!(entries[0].is_dir, true);
        assert_eq!(entries[2].size, 42);
        assert_eq!(entries[2].modified, "2026-02-03");
        let (empty, token) = parse_objects_page(r#"{"Contents":[]}"#, "").unwrap();
        assert!(empty.is_empty());
        assert_eq!(token, None);
    }

    #[test]
    fn cli_env_keeps_secret_out_of_argv() {
        let spec = S3Spec {
            aws_exe: "aws".into(),
            endpoint: "http://localhost:9000/".into(),
            region: "us-east-1".into(),
            profile: "ignored-when-key".into(),
            access_key: "AKIAEXAMPLE".into(),
            secret_key: Some(Zeroizing::new("SUPER-SECRET".into())),
        };
        let args = build_transfer_args(
            &spec,
            &S3TransferRequest::Upload {
                local_path: "Cargo.toml".into(),
                remote_dir: "bucket/prefix".into(),
            },
        )
        .unwrap();
        assert!(args.iter().any(|a| a == "--endpoint-url"));
        assert!(args.iter().any(|a| a == "http://localhost:9000"));
        assert!(!args.iter().any(|a| a.contains("SUPER-SECRET")));
        assert!(!args.iter().any(|a| a.contains("AKIAEXAMPLE")));

        let cmd = cli_command(&spec, &Vec::<String>::new());
        let env = |key: &str| {
            cmd.get_envs()
                .find(|(k, _)| *k == OsStr::new(key))
                .and_then(|(_, v)| v)
        };
        assert_eq!(env("AWS_ACCESS_KEY_ID"), Some(OsStr::new("AKIAEXAMPLE")));
        assert_eq!(env("AWS_SECRET_ACCESS_KEY"), Some(OsStr::new("SUPER-SECRET")));
        assert_eq!(env("AWS_REGION"), Some(OsStr::new("us-east-1")));
        assert_eq!(env("AWS_PROFILE"), None);

        let profile = S3Spec {
            aws_exe: "aws".into(),
            profile: "work".into(),
            ..Default::default()
        };
        let cmd = cli_command(&profile, &Vec::<String>::new());
        let env = |key: &str| {
            cmd.get_envs()
                .find(|(k, _)| *k == OsStr::new(key))
                .and_then(|(_, v)| v)
        };
        assert_eq!(env("AWS_PROFILE"), Some(OsStr::new("work")));
        assert_eq!(env("AWS_ACCESS_KEY_ID"), None);
    }

    #[test]
    fn rejects_whole_bucket_and_root_upload() {
        let spec = S3Spec {
            aws_exe: "definitely-missing-aws".into(),
            ..Default::default()
        };
        let err = delete_entry(&spec, "bucket", true).unwrap_err().to_string();
        assert!(err.contains("bucket"), "{err}");
        let err = build_transfer_args(
            &spec,
            &S3TransferRequest::Upload {
                local_path: "Cargo.toml".into(),
                remote_dir: String::new(),
            },
        )
        .unwrap_err();
        assert!(err.contains("bucket"), "{err}");
    }

    #[test]
    fn fake_aws_cli_transfer_completes_with_coarse_progress() {
        let dir = std::env::temp_dir().join(format!("termect-s3-xfer-{}", util::random_id()));
        fs::create_dir_all(&dir).unwrap();
        let args_log = dir.join("args.log");
        let env_log = dir.join("env.log");
        let script = dir.join("aws");
        let body = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" > '{}'\nprintf '%s' \"$AWS_SECRET_ACCESS_KEY\" > '{}'\nexit 0\n",
            args_log.display(),
            env_log.display()
        );
        fs::write(&script, body).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let spec = S3Spec {
            aws_exe: script.display().to_string(),
            access_key: "AKIAEXAMPLE".into(),
            secret_key: Some(Zeroizing::new("SUPER-SECRET".into())),
            ..Default::default()
        };
        let mut updates = Vec::new();
        let outcome = transfer_worker(
            &spec,
            S3TransferRequest::Upload {
                local_path: "Cargo.toml".into(),
                remote_dir: "bucket/prefix".into(),
            },
            &AtomicBool::new(false),
            &mut |p| updates.push(p),
        )
        .unwrap();
        assert!(matches!(outcome, TransferOutcome::Completed));
        assert_eq!(updates.last().unwrap().percent(), 100);
        assert_eq!(updates.last().unwrap().files_done, 1);
        let args = fs::read_to_string(&args_log).unwrap();
        assert!(args.contains("s3 cp"), "{args}");
        assert!(args.contains("Cargo.toml"), "{args}");
        assert!(args.contains("s3://bucket/prefix/Cargo.toml"), "{args}");
        assert!(args.contains("--only-show-errors"), "{args}");
        assert!(!args.contains("SUPER-SECRET"));
        assert!(!args.contains("AKIAEXAMPLE"));
        assert_eq!(fs::read_to_string(&env_log).unwrap(), "SUPER-SECRET");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fake_aws_cli_cancel_stops_process_group() {
        let dir = std::env::temp_dir().join(format!("termect-s3-cancel-{}", util::random_id()));
        fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("started");
        let script = dir.join("aws");
        let body = format!(
            "#!/bin/sh\necho started > '{}'\nsleep 15\n",
            marker.display()
        );
        fs::write(&script, body).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let spec = S3Spec {
            aws_exe: script.display().to_string(),
            ..Default::default()
        };
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel.clone();
        let handle = thread::spawn(move || {
            transfer_worker(
                &spec,
                S3TransferRequest::Upload {
                    local_path: "Cargo.toml".into(),
                    remote_dir: "bucket/prefix".into(),
                },
                &cancel_worker,
                &mut |_| {},
            )
        });
        for _ in 0..100 {
            if marker.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(marker.exists(), "fake AWS CLI did not start");
        let started = std::time::Instant::now();
        cancel.store(true, Ordering::Relaxed);
        let outcome = handle.join().unwrap().unwrap();
        assert!(matches!(outcome, TransferOutcome::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(3));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fake_aws_cli_browses_buckets_and_prefixes() {
        let dir = std::env::temp_dir().join(format!("termect-s3-test-{}", util::random_id()));
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("aws");
        fs::write(
            &script,
            r#"#!/bin/sh
case "$*" in
  *"s3api list-buckets"*)
    printf '%s' '{"Buckets":[{"Name":"demo","CreationDate":"2026-01-02T03:04:05Z"}]}'
    ;;
  *"s3api list-objects-v2"*)
    printf '%s' '{"CommonPrefixes":[{"Prefix":"logs/"}],"Contents":[{"Key":"a.txt","Size":5,"LastModified":"2026-02-03T04:05:06Z"}]}'
    ;;
  *)
    echo "unexpected: $*" >&2
    exit 2
    ;;
esac
"#,
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let spec = S3Spec {
            aws_exe: script.display().to_string(),
            ..Default::default()
        };
        let (cwd, buckets) = list_path(&spec, "").unwrap();
        assert_eq!(cwd, "");
        assert_eq!(buckets.len(), 1);
        assert_eq!(buckets[0].name, "demo");
        let (cwd, entries) = list_path(&spec, "demo").unwrap();
        assert_eq!(cwd, "demo");
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["logs", "a.txt"]);
        let _ = fs::remove_dir_all(&dir);
    }

    fn real_s3_spec() -> S3Spec {
        let endpoint = std::env::var("TERMECT_TEST_S3_ENDPOINT")
            .expect("set TERMECT_TEST_S3_ENDPOINT (for example http://127.0.0.1:9090)");
        let access_key = std::env::var("TERMECT_TEST_S3_ACCESS_KEY")
            .unwrap_or_else(|_| "termecttest".into());
        let secret_key = std::env::var("TERMECT_TEST_S3_SECRET_KEY")
            .unwrap_or_else(|_| "termecttestsecret".into());
        let region = std::env::var("TERMECT_TEST_S3_REGION")
            .unwrap_or_else(|_| "us-east-1".into());
        let aws_exe = std::env::var("TERMECT_TEST_S3_AWS").unwrap_or_else(|_| "aws".into());
        S3Spec {
            aws_exe,
            endpoint,
            region,
            profile: String::new(),
            access_key,
            secret_key: Some(Zeroizing::new(secret_key)),
        }
    }

    #[test]
    #[ignore = "requires TERMECT_TEST_S3_ENDPOINT (local S3-compatible server) and aws CLI"]
    fn real_s3_browser_and_transfer_roundtrip() {
        let spec = real_s3_spec();
        let bucket = format!("termect-it-{}", util::random_id());
        let create_args = {
            let mut args = global_args(&spec);
            args.extend([
                "s3api".into(),
                "create-bucket".into(),
                "--bucket".into(),
                bucket.clone(),
            ]);
            args
        };
        let create = cli_command(&spec, &create_args)
            .output()
            .expect("run aws s3api create-bucket");
        assert!(
            create.status.success(),
            "create-bucket failed: {}",
            String::from_utf8_lossy(&create.stderr)
        );

        let (cwd, buckets) = list_path(&spec, "").unwrap();
        assert_eq!(cwd, "");
        let listed = buckets.iter().find(|e| e.name == bucket);
        assert!(listed.is_some(), "bucket {bucket} missing from {buckets:?}");
        assert!(listed.unwrap().is_dir);

        let (cwd, entries) = list_path(&spec, &bucket).unwrap();
        assert_eq!(cwd, bucket);
        assert!(entries.is_empty(), "new bucket should be empty: {entries:?}");

        let dir = std::env::temp_dir().join(format!("termect-s3-live-{}", util::random_id()));
        let local_dir = dir.join("local");
        let downloads = dir.join("downloads");
        fs::create_dir_all(local_dir.join("input").join("sub")).unwrap();
        fs::create_dir_all(&downloads).unwrap();
        let single_bytes = b"single upload payload\n".to_vec();
        let alpha_bytes = b"alpha contents\n".to_vec();
        let beta_bytes: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let single = local_dir.join("single file.txt");
        fs::write(&single, &single_bytes).unwrap();
        fs::write(local_dir.join("input").join("alpha.txt"), &alpha_bytes).unwrap();
        fs::write(local_dir.join("input").join("sub").join("beta.bin"), &beta_bytes).unwrap();

        let run = format!("run-{}", util::random_id());
        let base = format!("{bucket}/{run}");
        let single_dir = format!("{base}/single-dir");
        let folder_parent = format!("{base}/folder-parent");
        let folder_path = format!("{folder_parent}/input");

        let mut updates = Vec::new();
        let outcome = transfer_worker(
            &spec,
            S3TransferRequest::Upload {
                local_path: single.display().to_string(),
                remote_dir: single_dir.clone(),
            },
            &AtomicBool::new(false),
            &mut |p| updates.push(p),
        )
        .unwrap();
        assert!(matches!(outcome, TransferOutcome::Completed));
        assert_eq!(updates.last().unwrap().percent(), 100);
        assert_eq!(
            updates.last().unwrap().bytes_done,
            single_bytes.len() as u64
        );

        let outcome = transfer_worker(
            &spec,
            S3TransferRequest::Upload {
                local_path: local_dir.join("input").display().to_string(),
                remote_dir: folder_parent.clone(),
            },
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .unwrap();
        assert!(matches!(outcome, TransferOutcome::Completed));

        let (_, entries) = list_path(&spec, &base).unwrap();
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["folder-parent", "single-dir"]);

        let (_, entries) = list_path(&spec, &single_dir).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "single file.txt");
        assert!(!entries[0].is_dir);
        assert_eq!(entries[0].size, single_bytes.len() as u64);

        let (_, entries) = list_path(&spec, &folder_path).unwrap();
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["sub", "alpha.txt"]);
        assert!(entries[0].is_dir);
        assert_eq!(entries[1].size, alpha_bytes.len() as u64);

        let (_, entries) = list_path(&spec, &format!("{folder_path}/sub")).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "beta.bin");
        assert_eq!(entries[0].size, beta_bytes.len() as u64);

        // Download a single object with spaces in its name.
        let outcome = transfer_worker(
            &spec,
            S3TransferRequest::Download {
                remote_path: format!("{single_dir}/single file.txt"),
                root_name: "single file.txt".into(),
                size: single_bytes.len() as u64,
                is_dir: false,
                dest_dir: downloads.display().to_string(),
            },
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .unwrap();
        assert!(matches!(outcome, TransferOutcome::Completed));
        assert_eq!(
            fs::read(downloads.join("single file.txt")).unwrap(),
            single_bytes
        );

        // Download a whole prefix recursively.
        fs::create_dir_all(downloads.join("input")).unwrap();
        let outcome = transfer_worker(
            &spec,
            S3TransferRequest::Download {
                remote_path: folder_path.clone(),
                root_name: "input".into(),
                size: 0,
                is_dir: true,
                dest_dir: downloads.display().to_string(),
            },
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .unwrap();
        assert!(matches!(outcome, TransferOutcome::Completed));
        assert_eq!(
            fs::read(downloads.join("input").join("alpha.txt")).unwrap(),
            alpha_bytes
        );
        assert_eq!(
            fs::read(downloads.join("input").join("sub").join("beta.bin")).unwrap(),
            beta_bytes
        );

        // Delete one object.
        delete_entry(&spec, &format!("{single_dir}/single file.txt"), false).unwrap();
        let (_, entries) = list_path(&spec, &single_dir).unwrap();
        assert!(entries.is_empty(), "object still listed: {entries:?}");

        // Recursively delete a prefix.
        delete_entry(&spec, &folder_path, true).unwrap();
        let (_, entries) = list_path(&spec, &folder_parent).unwrap();
        assert!(entries.is_empty(), "prefix still listed: {entries:?}");

        // Whole-bucket deletion stays rejected.
        let err = delete_entry(&spec, &bucket, true).unwrap_err().to_string();
        assert!(err.contains("whole buckets"), "{err}");

        // Clean up the test prefix and bucket via the backend/CLI.
        let _ = delete_entry(&spec, &base, true);
        let mut delete_bucket = global_args(&spec);
        delete_bucket.extend([
            "s3api".into(),
            "delete-bucket".into(),
            "--bucket".into(),
            bucket.clone(),
        ]);
        let _ = cli_command(&spec, &delete_bucket).output();
        let _ = fs::remove_dir_all(&dir);
    }
}
