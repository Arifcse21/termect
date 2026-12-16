# Termect

A terminal workspace for Linux that runs **inside your terminal** (TUI):
tabs, SSH, SFTP, tunnels, an encrypted vault and network tools in one place.
Built with Rust, [ratatui](https://ratatui.rs) and [vt100](https://crates.io/crates/vt100),
with mouse and keyboard support.

One window gives you: tabs with real PTYs, SSH sessions (with a connection-sharing
ControlMaster), an SFTP file browser side-by-side with your session, SSH tunnels,
an encrypted password vault, network tools, command snippets, session logging,
multi-exec broadcast and more.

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

- **Tabs & panes** — multiple PTY tabs (local shell, SSH, SFTP, telnet, serial), rename,
  reconnect, close confirmation, clickable tab bar, session sidebar, SFTP file panel.
- **Mouse support** — click tabs, sidebar sessions (double-click to open), menu bar
  dropdowns, modal buttons, screen focus, scroll wheel in terminal scrollback, and
  drag selection (auto-copied through OSC 52). Mouse is forwarded to full-screen
  apps that request it.
- **Terminal emulation** — `vt100` emulator with scrollback (default 10,000 lines),
  256-color / truecolor, alternate screen, bracketed paste, mouse reporting,
  Kitty keyboard protocol (pushed on start when supported, legacy fallback).
- **SSH** — uses system OpenSSH. Password/key/agent/keyboard-interactive auth,
  jump hosts, X11 forwarding, compression, keepalive, extra args, startup command,
  Ctrl+Shift+R reconnect. Stored passwords are injected via `SSH_ASKPASS`; the
  password never appears on the command line. Sessions in the same run share one
  connection using `ControlMaster=auto` / `ControlPath` / `ControlPersist`.
- **SFTP browser (F3)** — side panel bound to the active SSH/SFTP tab: browse,
  upload local files/folders, download, mkdir, rename, delete (confirmed),
  toggle hidden files, refresh (F5). Uses the system `sftp` client in batch mode
  over the shared SSH connection for browsing and file operations.
- **Background transfers (progress + cancel)** — uploads and downloads run in
  the background and open a Transfers modal with a progress bar, percentage,
  transferred/total bytes, current file name and a clickable `✕ cancel` button
  (`x` cancels the selected job, `Esc` closes the modal while transfers keep
  running). A clickable running banner in the SFTP panel (or `t`) reopens it.
  Cancelling stops the transfer and removes the partial file. Each transfer
  uses its own short-lived SSH connection so cancellation reliably closes the
  PTY and remote subsystem.
- **Tunnels (F4)** — local (`-L`), remote (`-R`) and dynamic SOCKS (`-D`) port
  forwarding attached to a saved SSH session. Start/stop, auto-start option,
  live status, per-tunnel logs under the cache directory.
- **Encrypted password vault** — `vault.json` encrypted with Argon2id
  (19 MiB, t=2) + ChaCha20-Poly1305. Create/change master password, store named
  passwords, lock/unlock per run, zeroized on drop. Session forms can save the
  password straight into the vault.
- **Sessions** — saved SSH/SFTP/local/telnet/serial/RDP/VNC sessions grouped in the
  sidebar; add/edit/delete; import hosts from `~/.ssh/config` (Ctrl+Shift+I).
- **Tools menu** — Ping, Traceroute, DNS lookup, Whois, TCP port check, curl fetch,
  Wake-on-LAN. Each opens in its own tab. `termect --wol <mac> [broadcast]` also works.
- **Snippets** — save named commands (Tools ▸ New command snippet), run them from
  the command palette (Ctrl+P).
- **Multi-exec** — Ctrl+Shift+M broadcasts keystrokes to all open terminal tabs.
- **Session logging** — Ctrl+Shift+L records terminal output to the log directory.
- **Customizable** — themes (`midnight`, `nord`, `gruvbox`, `dracula`, `solarized`,
  `mono`, `light`), remappable keybindings, configurable panel widths and scrollback.

External programs used when the matching session kind is opened: `telnet`,
`picocom`/`screen`/`minicom` (serial), `xfreerdp`/`wlfreerdp` (RDP) and
`vncviewer` (VNC). RDP/VNC launch the installed GUI client on `$DISPLAY`.

## Requirements

- Linux (x86_64 or aarch64)
- Rust toolchain (stable, via [rustup](https://rustup.rs))
- OpenSSH client (`ssh`, `sftp`) on `PATH`
- A terminal with reasonable Unicode/256-color support. For Ctrl+Shift shortcuts,
  and to avoid collisions between terminal shortcuts and app input, a terminal
  that supports the Kitty keyboard protocol (kitty, foot, WezTerm, Ghostty,
  recent Alacritty/Kitty-compatible terminals) is recommended. Everything still
  works with legacy encodings; F-keys and Ctrl-letter keybindings are available.
- Optional tools: `ping`, `traceroute`/`tracepath`, `dig`/`nslookup`/`host`,
  `whois`, `curl`, `telnet`, `picocom`, `xfreerdp`, `vncviewer`.

## Build & install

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
| Toggle SFTP file browser | `F3`, `Ctrl+Shift+F` |
| Tunnels manager | `F4` |
| Refresh SFTP listing | `F5` |
| Focus next pane | `F6` |
| Menu bar | `F9` |
| Command palette | `Ctrl+P`, `Ctrl+Shift+P` |
| New local tab | `Ctrl+Shift+T` |
| New session… | `Ctrl+Shift+N` |
| Quick connect… | `Ctrl+Shift+O` |
| Close tab | `Ctrl+Shift+W` |
| Rename tab | Tabs ▸ Rename current tab |
| Reconnect tab | `Ctrl+Shift+R` |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab`, `Alt+Left` / `Alt+Right` |
| Select tab 1–9 | `Alt+1` … `Alt+9` |
| Quit | `Ctrl+Shift+Q` |
| Copy selection (OSC 52) | `Ctrl+Shift+C` |
| Paste | `Ctrl+Shift+V` |
| Clear scrollback | `Ctrl+Shift+K` |
| Toggle session logging | `Ctrl+Shift+L` |
| Toggle multi-exec broadcast | `Ctrl+Shift+M` |
| Import `~/.ssh/config` | `Ctrl+Shift+I` |
| Upload / download (SFTP) | `Ctrl+Shift+U` / `Ctrl+Shift+D` |
| Transfers modal / cancel selected | `t` (files panel) / `x` (modal) |
| Scroll up / down | `Shift+Up` / `Shift+Down` |
| Page up / down | `Shift+PgUp` / `Shift+PgDn` |
| Scroll to top / bottom | `Ctrl+Shift+Home` / `Ctrl+Shift+End` |
| Leader key | `Ctrl+B`, then `t n o w p s f m l r h q g e`, `1–9`, arrows |

Type while the terminal pane is focused and input goes to the shell; when the sidebar
or file panel is focused, arrow keys navigate and `Enter` opens.

Inside modals/forms: `Tab` / `↑↓` move between fields, `←→` change choices or move the
cursor, `Enter` submits, `Esc` cancels. Confirm dialogs accept `y`/`n` or `Enter`/`Esc`,
and every button is clickable.

## Mouse

- **Tab bar**: click to switch, click `×` to close, click `+` to add a local tab,
  middle-click to close.
- **Sidebar**: single click selects a session, double-click opens it.
- **Menu bar**: click a title to open its dropdown, click outside to dismiss.
- **File browser**: click a row to select, double-click a directory to enter,
  scroll wheel scrolls. Buttons in the panel footer are clickable.
- **Terminal**: click to focus, drag to select, scroll wheel for scrollback.
  Full-screen apps with mouse reporting (vim, htop, tmux, mc, …) receive mouse events.

## Configuration & data files

Directories follow XDG paths and can be overridden:

| Path | Override env | Contents |
| --- | --- | --- |
| `~/.config/termect/` | `TERMECT_CONFIG_DIR` | `config.toml`, `sessions.toml`, `tunnels.toml`, `snippets.toml`, `vault.json` |
| `~/.local/share/termect/` | `TERMECT_DATA_DIR` | default `logs/` directory |
| `~/.cache/termect/` | `TERMECT_CACHE_DIR` | SSH ControlMaster sockets (`cm/`), tunnel logs (`tunnels/`) |

Other environment variables:

- `TERMECT_SSH` — path/name of the SSH client binary (default `ssh`).
- `TERMECT_KEYBOARD_ENHANCEMENT=0` — do not push the Kitty keyboard protocol at startup.
- `TERMECT_ASKPASS_SECRET` — internal, used by `termect --askpass`.

`config.toml` is created with defaults on save; all fields are optional:

```toml
theme = "midnight"          # midnight | nord | gruvbox | dracula | solarized | mono | light
scrollback = 10000
mouse = true
sidebar = true
sidebar_width = 30
files_panel = false
files_width = 44
confirm_close = true
close_tab_on_exit = false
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
  startup, local_cwd, serial_baud, color, note). Prefer editing them through the UI
  (Session ▸ New/Edit session) so validation applies.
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
  environment variable is cleared from non-SSH child processes.
- The vault is unlocked for the current run only; use Session ▸ Lock password vault
  to drop the key. If the vault does not exist, Session ▸ Change vault password
  creates it.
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

- RDP and VNC sessions launch external graphical clients (`xfreerdp`/`wlfreerdp`,
  `vncviewer`); there is no embedded X server or embedded RDP widget in the TUI.
- Serial sessions need `picocom`, `screen` or `minicom`; telnet needs `telnet`.
- The `sftp` panel works through the OpenSSH `sftp` client in batch mode, so it needs
  a working `sftp-server` subsystem on the remote host.
- Standard terminal copy/paste shortcuts often get intercepted by the outer terminal;
  Termect uses `Ctrl+Shift+C`/`Ctrl+Shift+V` and OSC 52, so enable clipboard access
  in your terminal emulator if you want copying to reach the system clipboard.
- `known_hosts` handling is delegated to OpenSSH; host-key prompts appear in the tab.

See [ROADMAP.md](ROADMAP.md) for implemented vs. planned features.

## Development

```sh
cargo check
cargo test
cargo build --release
```

The codebase is a single binary crate:

- `src/main.rs` — CLI (`--ssh`, `--cwd`, hidden `--askpass`, `--wol`) and startup
- `src/app/` — state, event loop, actions, forms, dialogs, SFTP operations, tunnels
- `src/input.rs` — key chords, keymap, leader bindings, action ids
- `src/term.rs` — PTY + vt100 emulation, key/mouse encoding, rendering
- `src/ui/` — ratatui widgets: sidebar, tabs/terminal, files, modals, palette, menus
- `src/ssh.rs`, `src/sftp.rs`, `src/tunnel.rs`, `src/session.rs` — session/transfer plumbing
- `src/secrets.rs` — encrypted vault; `src/tools.rs` — network tools; `src/config.rs` — settings
