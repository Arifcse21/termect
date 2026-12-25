<p align="center">
  <img src="https://raw.githubusercontent.com/Arifcse21/termect/refs/heads/main/assets/termect-logo.svg" alt="Termect" width="560">
</p>

![GitHub Downloads (all assets, all releases)](https://img.shields.io/github/downloads/Arifcse21/termect/total)

# Termect

A workspace that runs **inside your terminal** (TUI):
tabs, SSH, SFTP, S3, tunnels, an encrypted vault and network tools in one place.
Built with Rust, [ratatui](https://ratatui.rs) and [vt100](https://crates.io/crates/vt100),
with mouse and keyboard support.

One window gives you: tabs with real PTYs, SSH sessions (with a connection-sharing
ControlMaster), SFTP and S3 file browsers side-by-side with your session, SSH
tunnels, an encrypted password vault, network tools, command snippets, session
logging, multi-exec broadcast and more.

```
┌ Sessions ─────┬─ [Local shell] [prod-web] [+] ─────────────────┬─ SFTP /home/me ─────┐
│ ▾ Production  │ $ ls                                          │ ..                  │
│   ssh prod    │ deploy  logs  README.md                       │ deploy/             │
│ ▾ Lab         │ $                                             │ logs/               │
│   local       │                                               │ README.md           │
├───────────────┴───────────────────────────────────────────────┴─────────────────────┤
│ F1 help · Ctrl+P palette · F9 menu · F6 focus                                       │
└─────────────────────────────────────────────────────────────────────────────────────┘
```

## Features

- **Workspaces & split panes** — multiple PTY workspaces (local shell, SSH, SFTP,
  telnet, serial), rename, reconnect, close confirmation, clickable tab bar, session
  sidebar, SFTP/S3 file panel. Drag a workspace tab onto the top, bottom, left or
  right edge of a visible pane to split it; drag the divider to resize. Layouts are
  runtime-only and are not saved to disk.
- **Traditional exit** — typing `exit` in a local shell, or logging out of an SSH
  session, closes that pane. Closing the last pane also closes its workspace. Set
  `close_tab_on_exit = false` in `config.toml` to keep exited tabs open.
- **Local command sessions** — a Local session has an optional **Command** field
  (alongside Local dir). Opening it runs that single-line CLI command, app or script
  through your shell in that directory; leave it blank for a normal interactive shell.
- **Mouse support** — click workspace tabs, sidebar sessions (RDP/VNC launch on click;
  other sessions double-click to open), menu bar
  dropdowns, modal buttons, pane headers, dividers, screen focus, scroll wheel in
  terminal scrollback, and drag selection (copy with `Ctrl+Shift+C`, paste with
  `Ctrl+Shift+V`; triple-click selects a line). Mouse is forwarded to full-screen
  apps that request it.
- **Terminal emulation** — `vt100` emulator with scrollback (default 10,000 lines),
  256-color / truecolor, alternate screen, bracketed paste, mouse reporting,
  Kitty keyboard protocol (pushed on start when supported, legacy fallback).
- **SSH** — uses system OpenSSH. Password/key/agent/keyboard-interactive auth,
  jump hosts, X11 forwarding (on by default), compression, keepalive, extra args, startup command,
  Ctrl+Shift+R reconnect. Stored passwords are injected via `SSH_ASKPASS`; the
  password never appears on the command line. Sessions in the same run share one
  connection using `ControlMaster=auto` / `ControlPath` / `ControlPersist`.
- **Live server stats** — when the active tab is SSH or SFTP, the status bar shows
  that server's 1-minute load, RAM usage, `/` disk usage and server time, refreshed
  every 2 seconds over the shared SSH connection. Local and tool tabs keep showing
  the local machine's stats.
- **Update check** — on every startup Termect checks GitHub Releases for a newer
  version and shows an Update/Cancel modal with the current and latest versions.
  Choosing Update opens a new local tab that runs
  `curl -fsSl termect.arifcse21.com/install | sh` with `TERMECT_INSTALL_DIR` set to
  the current binary's directory, replacing that binary in place while keeping your
  config, sessions and vault.
- **Idle matrix rain** — after 5 minutes without keyboard or mouse activity,
  Termect displays a full-screen matrix rain animation rendered locally by Termect
  itself (never on the connected SSH/SFTP server). Any key, click, paste or resize
  dismisses it and returns to the previous view.
- **SFTP browser (F3)** — side panel bound to the active SSH/SFTP tab: browse,
  upload local files/folders, download, mkdir, rename, delete (confirmed),
  toggle hidden files, refresh (F5). Uses the system `sftp` client in batch mode
  over the shared SSH connection for browsing and file operations.
- **S3 browser** — saved S3 sessions (Type = S3, labeled `s3`) open a global S3
  panel in the Files area: list buckets, browse prefixes, upload local
  files/folders, download files/folders, and delete objects or recursively delete
  prefixes (confirmed). Works with AWS S3 and S3-compatible endpoints (MinIO,
  Ceph RGW, Cloudflare R2, …) through the external `aws` CLI. Create-folder and
  rename are intentionally unsupported for S3 (folders are implicit prefixes);
  removing whole buckets is intentionally rejected. S3 credentials are passed to
  the `aws` child process only through environment variables, never argv. Use an
  AWS profile/default credential chain, or enter an access key ID plus secret
  access key (the secret is stored in the encrypted vault when Auth = password;
  missing secrets prompt in-app).
- **Background transfers (live progress + cancel)** — SFTP and S3
  uploads/downloads run in the background without blocking the workspace, so
  you can keep switching tabs, sessions and panes while they run. Live progress
  appears in the Files panel's running banner and in a clickable `XFER` status
  bar badge. Press `t` in the Files panel (or click the banner/badge) to open a
  non-modal Transfers panel with a progress bar, percentage,
  transferred/total bytes, current file name and clickable `✕ cancel` buttons
  (`x` cancels the selected job; `Esc`/Close hides the panel while transfers
  keep running; `F6` cycles focus to/from it). Cancelling stops the transfer and
  removes the partial SFTP file (and a partial single-file S3 download). Each
  SFTP transfer uses its own short-lived SSH connection so cancellation reliably
  closes the PTY and remote subsystem; S3 transfers cancel the `aws` child
  process and show coarse per-item progress.
- **Tunnels (F4)** — local (`-L`), remote (`-R`) and dynamic SOCKS (`-D`) port
  forwarding attached to a saved SSH session. Start/stop, auto-start option,
  live status, per-tunnel logs under the cache directory.
- **Encrypted password vault** — `vault.json` encrypted with Argon2id
  (19 MiB, t=2) + ChaCha20-Poly1305. Create/change master password, store named
  passwords, lock/unlock per run, zeroized on drop. Session forms can save the
  password straight into the vault.
- **Sessions** — saved SSH/SFTP/S3/local/telnet/serial/RDP/VNC sessions grouped into
  collapsible/expandable sidebar folders; add/edit/delete; import hosts from
  `~/.ssh/config` (Ctrl+Shift+I). A typed Group creates a new folder automatically,
  and New session (`n`) defaults into the selected folder; clicking elsewhere in the
  sidebar clears that folder selection. The session editor dynamically
  shows only the fields relevant to the selected Type (plus SSH key path when
  Auth = key; hidden values survive Type changes while the form stays open, and only
  the selected Type's settings are saved).
- **Tools menu** — Ping, Traceroute, DNS lookup, Whois, TCP port check, curl fetch,
  Wake-on-LAN. Each opens in its own tab. `termect --wol <mac> [broadcast]` also works.
- **Snippets** — save named commands (Tools ▸ New command snippet), run them from
  the command palette (Ctrl+P).
- **Multi-exec** — Ctrl+Shift+M broadcasts keystrokes to all open terminal tabs.
- **Session logging** — Ctrl+Shift+L records terminal output to the log directory.
- **Customizable** — themes (`midnight`, `nord`, `gruvbox`, `dracula`, `solarized`,
  `matrix`, `mono`, `light`), remappable keybindings, configurable panel widths and scrollback.

External programs used when the matching session kind is opened: `telnet`,
`picocom`/`screen`/`minicom` (serial), `xfreerdp3`/`xfreerdp`/`wlfreerdp3`/`wlfreerdp` (RDP),
`vncviewer` (VNC) and `aws` (S3/S3-compatible browser). RDP/VNC launch the installed
GUI client on `$DISPLAY`.
When an RDP session has a vault-stored password (Auth = password), Termect unlocks the
vault and feeds it to FreeRDP through stdin (`/from-stdin`, never argv); otherwise it
asks for the RDP password in an in-app prompt before launching. Leaving the RDP
Username blank is allowed — FreeRDP still opens the remote login UI instead of
prompting for a username on Termect's hidden terminal stdin.

## Requirements

- Linux (x86_64 or aarch64), or Windows via WSL
- Rust toolchain (stable, via [rustup](https://rustup.rs)) — only needed when building from source
- OpenSSH client (`ssh`, `sftp`) on `PATH`
- A terminal with reasonable Unicode/256-color support. For Ctrl+Shift shortcuts,
  and to avoid collisions between terminal shortcuts and app input, a terminal
  that supports the Kitty keyboard protocol (kitty, foot, WezTerm, Ghostty,
  recent Alacritty/Kitty-compatible terminals) is recommended. Everything still
  works with legacy encodings; F-keys and Ctrl-letter keybindings are available.
- Optional tools: `ping`, `traceroute`/`tracepath`, `dig`/`nslookup`/`host`,
  `whois`, `curl`, `telnet`, `picocom`, `freerdp` (`xfreerdp3`/`wlfreerdp3`), `vncviewer`,
  and AWS CLI v2 (`aws`) for S3 sessions.

## Install

### One-line installer (Linux, macOS, WSL)

```sh
curl -fsSL https://termect.arifcse21.com/install | sh
```

The script detects your OS and architecture (`x86_64` / `aarch64` Linux glibc or
musl, and `x86_64` / `aarch64` macOS), downloads the matching
`termect-<target>.tar.gz` from `https://termect.arifcse21.com/releases/latest/` (falling
back to GitHub Releases), verifies `SHA256SUMS` when present, and installs
`termect` plus `termect-uninstall.sh` to `~/.local/bin` (or `/usr/local/bin`
when run as root). It installs prebuilt binaries only — Rust/Cargo is not needed.
If no prebuilt archive is available for your platform, the installer exits with
an error. `/install.sh` is also accepted as an alias for `/install`.

**Windows:** Termect currently needs Unix PTYs, so native Windows is not
supported. Install and run it inside [WSL](https://learn.microsoft.com/windows/wsl/):

```sh
wsl sh -c "curl -fsSL https://termect.arifcse21.com/install | sh"
```

From Git Bash / MSYS2 / Cygwin, the installer automatically delegates to
`wsl.exe` when available. Platform target support in the installer is wired up
for macOS, but Termect is primarily developed and tested on Linux.

Installer environment overrides:

| Variable | Meaning |
| --- | --- |
| `TERMECT_VERSION` | `latest` (default) or a release tag such as `v0.1.0` |
| `TERMECT_INSTALL_DIR` | install directory (default: `~/.local/bin`, or `/usr/local/bin` as root) |
| `TERMECT_SITE_URL` | site hosting `/install` and releases (default: `https://termect.arifcse21.com`) |
| `TERMECT_RELEASE_BASE_URL` | exact base URL containing `termect-<target>.tar.gz`, `termect-uninstall.sh` and `SHA256SUMS` |
| `TERMECT_INSTALL_SCRIPT_URL` | installer URL used when delegating from Git Bash to WSL (default: `$TERMECT_SITE_URL/install`) |
| `TERMECT_REQUIRE_CHECKSUM=1` | fail if `SHA256SUMS` is missing |
| `TERMECT_NO_WSL=1` | do not auto-delegate from Git Bash to WSL |
| `TERMECT_WSL_DISTRO` | specific WSL distribution to install into |

### Uninstall

The installer copies `termect-uninstall.sh` next to the `termect` binary. Run
that local script:

```sh
~/.local/bin/termect-uninstall.sh
```

When installed as root, run `/usr/local/bin/termect-uninstall.sh`. The
uninstaller removes both the installed `termect` binary and the copied
`termect-uninstall.sh` script, and leaves your configuration, sessions, vault,
logs and caches untouched. To remove those as well:

```sh
TERMECT_PURGE=1 ~/.local/bin/termect-uninstall.sh
```

If Termect was installed into a custom directory, run
`$TERMECT_INSTALL_DIR/termect-uninstall.sh` (or pass the same
`TERMECT_INSTALL_DIR`). On Windows, run the installed uninstaller inside WSL;
the script is never fetched and executed via curl. From Git Bash, the local
uninstaller delegates to the installed copy inside WSL automatically.

### From source

```sh
cargo build --release
install -Dm755 target/release/termect ~/.local/bin/termect
```

Run it:

```sh
termect                 # open a local shell tab
termect --cwd /tmp      # local shell starting in /tmp
termect --ssh user@host # quick-connect an SSH session (port: user@host:2222)
```

## Keybindings

All bindings can be changed in `config.toml` (`[keybindings]` table, chord → action id).
Default bindings (also shown in F1 help and the menus):

| Action | Default shortcuts |
| --- | --- |
| Help | `F1` |
| Toggle sessions sidebar | `F2`, `Ctrl+Shift+E` |
| Toggle SFTP/S3 file browser | `F3`, `Ctrl+Shift+F` |
| Tunnels manager | `F4` |
| Refresh file listing | `F5` |
| Cycle focus (sidebar/terminal/files) | `F6` |
| Menu bar | `F9` |
| Command palette | `Ctrl+P`, `Ctrl+Shift+P` |
| New local tab | `Ctrl+Shift+T` |
| New session… | `Ctrl+Shift+N` |
| Quick connect… | `Ctrl+Shift+O` |
| Close focused pane or tab | `Ctrl+Shift+W`, `Ctrl+B` then `w` |
| Split pane down / right | `Ctrl+B` then `-` / `v` |
| Focus next / previous split pane | `Ctrl+B` then `]` / `[` |
| Rename tab | Tabs ▸ Rename current tab |
| Reconnect pane | `Ctrl+Shift+R` |
| Next / previous workspace | `Ctrl+Tab` / `Ctrl+Shift+Tab`, `Alt+Left` / `Alt+Right` |
| Select workspace 1–9 | `Alt+1` … `Alt+9` |
| Quit | `Alt+Q` |
| Copy selection | `Ctrl+Shift+C` |
| Paste from clipboard | `Ctrl+Shift+V` |
| Clear scrollback | `Ctrl+Shift+K` |
| Toggle session logging | `Ctrl+Shift+L` |
| Toggle multi-exec broadcast | `Ctrl+Shift+M` |
| Import `~/.ssh/config` | `Ctrl+Shift+I` |
| Upload / download (SFTP or S3) | `Ctrl+Shift+U` / `Ctrl+Shift+D` |
| Transfers panel / cancel selected | `t` or click `XFER` / `x` (panel focused) |
| Scroll up / down | `Shift+Up` / `Shift+Down` |
| Page up / down | `Shift+PgUp` / `Shift+PgDn` |
| Scroll to top / bottom | `Ctrl+Shift+Home` / `Ctrl+Shift+End` |
| Leader key | `Ctrl+B`, then `t n o w v - ] [ p s f m l r h q g e`, `1–9`, arrows |

Type while the terminal pane is focused and input goes to the shell; when the sidebar
or file panel is focused, arrow keys navigate and `Enter` opens. In the sidebar,
`←`/`→` (or `h`/`l`) collapse/expand the selected folder (or open the selected
session), `Space` toggles a folder, and folder state is remembered in `config.toml`.

Inside modals/forms: `Tab` / `↑↓` move between fields, `←→` change choices or move the
cursor, `Enter` submits, `Esc` cancels. Confirm dialogs accept `y`/`n` or `Enter`/`Esc`,
and every button is clickable.

## Mouse

- **Workspace tab bar**: click to switch, click `×` to close the whole workspace,
  click `+` to add a local tab, middle-click to close. Drag a tab onto the top,
  bottom, left or right edge of a visible pane to merge the workspace into a split;
  dropping in the middle cancels. The dragged tab switches only if you release
  without moving.
- **Sidebar**: click a folder to collapse/expand it; single click selects a session,
  double-click opens it; RDP/VNC sessions launch their GUI client on single click.
  Clicking empty sidebar space, the filter, or New/Import clears the current
  folder/session selection.
- **Menu bar**: click a title to open its dropdown, click outside to dismiss.
- **File browser**: click a row to select, double-click a directory to enter,
  scroll wheel scrolls. Buttons in the panel footer are clickable.
- **Split panes**: click a pane header or its terminal to focus it; click `×` in a
  pane header to close that pane. Drag the divider between panes to resize. Wheel
  scrolling follows the pane under the pointer.
- **Terminal**: click to focus, drag to select, scroll wheel for scrollback. Dragging
  to the top/bottom edge auto-scrolls while extending the selection; Shift+drag
  extends an existing selection (including after scrolling). Copy with
  `Ctrl+Shift+C`; triple-click selects a line. Full-screen apps with mouse reporting
  (vim, htop, tmux, mc, …) receive mouse events; hold Shift to select text instead.

## Configuration & data files

Directories follow XDG paths and can be overridden:

| Path | Override env | Contents |
| --- | --- | --- |
| `~/.config/termect/` | `TERMECT_CONFIG_DIR` | `config.toml`, `sessions.toml`, `tunnels.toml`, `snippets.toml`, `vault.json` |
| `~/.local/share/termect/` | `TERMECT_DATA_DIR` | default `logs/` directory |
| `~/.cache/termect/` | `TERMECT_CACHE_DIR` | SSH ControlMaster sockets (`cm/`), tunnel logs (`tunnels/`) |

Other environment variables:

- `TERMECT_SSH` — path/name of the SSH client binary (default `ssh`).
- `TERMECT_AWS` — path/name of the AWS CLI binary used for S3 sessions (default `aws`).
- `TERMECT_KEYBOARD_ENHANCEMENT=0` — do not push the Kitty keyboard protocol at startup.
- `TERMECT_ASKPASS_SECRET` — internal, used by `termect --askpass`.

`config.toml` is created with defaults on save; all fields are optional:

```toml
theme = "midnight"          # midnight | nord | gruvbox | dracula | solarized | matrix | mono | light
scrollback = 10000
mouse = true
sidebar = true
sidebar_width = 30
collapsed_groups = []       # folders collapsed in the sidebar
files_panel = false
files_width = 44
confirm_close = true
close_tab_on_exit = true   # `exit` / SSH logout closes the pane; last pane closes the workspace
bell = true
download_dir = "/home/you/Downloads"
leader = "ctrl+b"

[ssh]
control_master = true
control_persist = 600
connect_timeout = 12
server_alive = 30
extra_args = []

[logging]
enabled = false
dir = "/home/you/.local/share/termect/logs"
timestamps = false

[keybindings]
"f1" = "help"
"ctrl+shift+t" = "new-tab"
# ...
```

### Sessions, tunnels, snippets

- `sessions.toml` stores `[[session]]` entries (id, name, group, kind, host, port, user,
  auth, key_path, password_key, proxy_jump, x11, compression, keepalive, extra_args,
  startup, local_cwd, serial_baud, color, note, s3_endpoint, s3_region, s3_profile,
  s3_access_key, s3_bucket). Prefer editing them through the UI
  (Session ▸ New/Edit session) so validation applies. `startup` is the SSH startup
  command or, for Local sessions, the single-line Command run on opening.
  For S3 sessions, `s3_bucket`
  is the optional starting bucket/prefix and the secret access key (when Auth is
  password) is stored in the vault under the session's `password_key`.
- `tunnels.toml` stores `[[tunnels]]` entries (id, name, session_id, direction,
  local_port, remote_host, remote_port, auto_start).
- `snippets.toml` stores named snippets runnable from the palette.

### Password vault & authentication

- `vault.json` contains `version`, `kdf`, `salt`, `nonce`, `data`. The key is derived
  with Argon2id (19 MiB memory, 2 iterations, 1 lane); entries are encrypted as one
  ChaCha20-Poly1305 message with associated data `termect-vault-v1`.
- A session stores only the vault entry name (`password_key`), never the password in
  `sessions.toml`. When opening an SSH/SFTP tab, the decrypted password is passed to
  OpenSSH through an internal askpass helper (`termect --askpass`) and the
  environment variable is cleared from non-SSH child processes. For S3 sessions,
  an S3 access key ID plus Password saves the secret access key in the vault and
  passes it to the `aws` child only via `AWS_SECRET_ACCESS_KEY` (never argv);
  missing secrets prompt in-app, and an empty access key uses the selected AWS
  profile or the default AWS credential chain.
- The vault starts locked on each run and is unlocked only for that run; use
  Session ▸ Unlock password vault (or click the `VAULT:LOCKED` status badge) to
  open it. When unlocked, that menu item becomes Lock password vault and clicking
  the `VAULT:OPEN` badge locks it. An unlocked vault also locks automatically
  after 15 minutes without keyboard, mouse or paste activity. Opening a session
  that uses a stored password or saving a new one while locked prompts for the
  master password. If the vault does not exist, Unlock/Change vault password
  creates it. Entering a password in a session form switches Auth to password
  and stores the password only after the vault is unlocked.
- Sessions with no stored password use the SSH agent, a key file, or prompt normally
  inside the PTY.

### SSH connection sharing

SSH and SFTP tabs open `ssh` with `ControlMaster=auto`, a per-target socket under
`cache/cm/` and `ControlPersist` from config. The first tab authenticates and
subsequent tabs/SFTP operations reuse the shared connection. Tunnels intentionally
run as independent `ssh -N` processes (no ControlMaster) so they stay in the
foreground of their own child process and exit cleanly on stop. Progress-capable
SFTP transfers also use private connections so that cancelling a transfer can
kill its process group and close the PTY/remote channel cleanly.

## Notes & limitations

- RDP and VNC sessions launch external graphical clients (`xfreerdp3`/`wlfreerdp3`
  or the older `xfreerdp`/`wlfreerdp`, and `vncviewer`); there is no embedded X
  server or embedded RDP widget in the TUI. FreeRDP 3 needs a password before it
  connects, so RDP sessions with Auth = password read it from the vault, and other
  RDP sessions prompt for it in-app first (passwords are sent via stdin, not argv).
- Serial sessions need `picocom`, `screen` or `minicom`; telnet needs `telnet`.
- The `sftp` panel works through the OpenSSH `sftp` client in batch mode, so it needs
  a working `sftp-server` subsystem on the remote host.
- Copy/paste shortcuts are handled inside Termect: `Ctrl+Shift+C`/`Ctrl+Shift+V`
  use `wl-copy`/`wl-paste` on Wayland or `xclip`/`xsel` on X11 (with OSC 52 as a
  copy fallback). Install `wl-clipboard` and/or `xclip` so paste can read the system
  clipboard; terminal bracketed paste also works.
- `known_hosts` handling is delegated to OpenSSH; host-key prompts appear in the tab.
- The S3 browser delegates operations to AWS CLI (`aws s3api` / `aws s3`), so S3
  sessions need AWS CLI v2 (or a compatible `aws` binary) and configured
  credentials/profile or environment variables. S3-compatible services use the
  optional `S3 endpoint` field (`--endpoint-url`), e.g. `http://localhost:9000`;
  set a Region if the service/config does not provide one (most S3-compatible
  services accept `us-east-1`). S3 transfers show coarse progress, cancelling
  stops the `aws` process, and renaming/creating empty prefixes or deleting whole
  buckets is not supported. Deleting an S3 prefix recursively deletes every
  object under it.

See [ROADMAP.md](ROADMAP.md) for implemented vs. planned features.

## Development

```sh
cargo check
cargo test
cargo build --release
```

### Testing S3 against a local container

Termect's live S3 test runs when `TERMECT_TEST_S3_ENDPOINT` is set and skips
itself otherwise, so the normal test suite stays offline by default. Start an
S3-compatible server such as S3Mock, then run the test with its endpoint and
credentials:

```sh
docker run -d --name termect-s3mock -p 127.0.0.1:9090:9090 adobe/s3mock:latest

TERMECT_TEST_S3_ENDPOINT=http://127.0.0.1:9090 \
TERMECT_TEST_S3_ACCESS_KEY=termecttest \
TERMECT_TEST_S3_SECRET_KEY=termecttestsecret \
TERMECT_TEST_S3_REGION=us-east-1 \
cargo test real_s3_browser_and_transfer_roundtrip -- --nocapture
```

The test creates a temporary bucket, then exercises bucket/prefix listing,
file and recursive folder upload/download, object deletion, recursive prefix
deletion, and the guard against deleting whole buckets. Set
`TERMECT_TEST_S3_AWS` if the AWS CLI is not named `aws` on `PATH`.

### Hosting releases for the installer

Pushing a tag such as `v0.1.0` runs `.github/workflows/release.yml`, which builds
all supported targets, packages `termect-<target>.tar.gz`, generates
`SHA256SUMS`, and publishes a GitHub Release with the archives, `install.sh`
and `termect-uninstall.sh` attached.

```sh
git tag v0.1.0
git push origin v0.1.0
```

To mirror a release on the domain, serve `install.sh` at:

- `https://termect.arifcse21.com/install` (canonical)
- `https://termect.arifcse21.com/install.sh` (alias)

Place release archives, `termect-uninstall.sh` and checksums at:

- `https://termect.arifcse21.com/releases/latest/termect-<target>.tar.gz`
- `https://termect.arifcse21.com/releases/latest/termect-uninstall.sh`
- `https://termect.arifcse21.com/releases/latest/SHA256SUMS`
- versioned: `https://termect.arifcse21.com/releases/v<version>/...`

Do not expose a standalone `/termect-uninstall.sh` or `/uninstall` route.
Instead, the installer downloads the release's `termect-uninstall.sh` and
copies it locally next to the `termect` binary so users uninstall with that
local script. See [CLOUDFLARE.md](CLOUDFLARE.md) for the Cloudflare subdomain
and Worker setup.

Each archive must contain an executable named `termect`. Supported target names
are `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`,
`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`,
`x86_64-apple-darwin` and `aarch64-apple-darwin`. `SHA256SUMS` uses the standard
`sha256sum` format (`<hash>  <filename>`). The installer checks the domain URL
first, then falls back to the same assets under
`https://github.com/Arifcse21/termect/releases/...`.

The codebase is a single binary crate:

- `src/main.rs` — CLI (`--ssh`, `--cwd`, hidden `--askpass`, `--wol`) and startup
- `src/app/` — state, event loop, actions, forms, dialogs, SFTP/S3 browser operations, tunnels
- `src/input.rs` — key chords, keymap, leader bindings, action ids
- `src/term.rs` — PTY + vt100 emulation, key/mouse encoding, rendering
- `src/ui/` — ratatui widgets: sidebar, tabs/terminal, files, modals, palette, menus
- `src/ssh.rs`, `src/sftp.rs`, `src/s3.rs`, `src/tunnel.rs`, `src/session.rs` — session/transfer plumbing
- `src/secrets.rs` — encrypted vault; `src/tools.rs` — network tools; `src/config.rs` — settings

## Contributors

- [Arifcse21](https://github.com/Arifcse21) — author and maintainer

## License

Termect is released under the [MIT License](LICENSE).
