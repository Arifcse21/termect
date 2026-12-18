# Termect Roadmap

Termect aims to be a complete all-in-one terminal workspace for Linux, implemented as a TUI.
This file tracks what is implemented, what is approximated with external tools, and
what is still planned.

## Implemented

| Area | Status |
| --- | --- |
| Tabbed terminal with real PTYs, mouse + keyboard | Done |
| Local shell tabs, rename, close confirmation, reconnect | Done |
| Session sidebar with groups, add/edit/delete sessions | Done |
| SSH sessions (system OpenSSH): password, key, agent, keyboard-interactive, jump host, X11, compression, keepalive, extra args, startup command | Done |
| SSH connection sharing (ControlMaster + ControlPersist) across tabs and SFTP | Done |
| Import hosts from `~/.ssh/config` | Done |
| SFTP file browser side panel: list, mkdir, upload (file/folder), download, rename, delete, hidden toggle, refresh | Done (via `sftp` batch client) |
| Background SFTP transfers with progress bar, percentage, bytes, current file, cancel, partial cleanup | Done (Transfers modal + running banner) |
| S3 / S3-compatible browser: buckets/prefixes, upload, download, delete, profiles/default AWS credentials, vault-stored secret access keys, custom endpoint | Done (via external AWS CLI; coarse progress, no folder create/rename or bucket delete) |
| Background S3 transfers in the Transfers modal with cancel (stops `aws` child, cleans partial single-file download) | Done |
| SSH tunnels: local `-L`, remote `-R`, dynamic SOCKS `-D`, save/start/stop, auto-start, logs | Done (standalone `ssh -N` per tunnel) |
| Encrypted password vault (Argon2id + ChaCha20-Poly1305), lock/unlock, change password | Done |
| Network tools: Ping, Traceroute, DNS lookup, Whois, TCP port check, curl, Wake-on-LAN | Done |
| Command snippets (saved, runnable from palette) | Done |
| Command palette with fuzzy matching | Done |
| Menus (mouse + keyboard), F-keys, Ctrl+Shift shortcuts, leader key, remappable bindings | Done |
| Session logging to files | Done |
| Multi-exec broadcast to all tabs | Done |
| Terminal scrollback, selection, system clipboard via Ctrl+Shift+C/V (with OSC 52 fallback), bracketed paste, mouse reporting | Done |
| Themes, configurable layout/scrollback | Done |
| Telnet and serial sessions | Done (external `telnet`, `picocom`/`screen`/`minicom`) |
| RDP / VNC sessions | Done as launchers for `xfreerdp3`/`wlfreerdp3` (`xfreerdp`/`wlfreerdp` on older FreeRDP) and `vncviewer`; RDP passwords come from the vault or an in-app prompt and are passed via stdin |
| Help screen, about dialog, config/data/cache directory overrides | Done |

## Planned / ideas

### Terminal & UX
- Split panes (horizontal/vertical tiling inside a tab)
- Find/search in scrollback (`Ctrl+Shift+F` style dialog with highlights)
- Drag-and-drop / paste file paths to upload in SFTP
- Built-in graphical file picker for upload/download paths
- Queued/parallel SFTP/S3 transfers with retry and resume
- Session restore on startup (reopen last tabs)
- Configurable status bar segments and tab-position options
- Scrollback export (save buffer to file), wider Unicode/emoji width handling
- Desktop notifications / bell indicators per tab

### SSH & networking
- Pure-Rust SSH backend (`russh`) with built-in SFTP to remove the system `ssh`/`sftp` dependency
- In-app SSH key manager (generate/import keys, deploy public key)
- Socks/HTTP proxy and ProxyCommand presets in the session form
- Mosh session kind
- Local port-forward health checks / auto-restart, and tunnels bound to session lifecycle
- SSH config writer (export Termect sessions back to `~/.ssh/config`)
- Serial settings (data bits, parity, stop bits, flow control) and built-in serial backend

### Feature parity & expansion
- Embedded X server integration (launch Xephyr/Xvfb helpers, `DISPLAY` management)
- Embedded RDP/VNC rendering inside the TUI (e.g. via a framebuffer viewer)
- Macro recorder / playback for repetitive multi-exec commands
- Import legacy terminal-suite session files, PuTTY session registry and `.ppk` keys
- Native S3 browser backend without the external AWS CLI, and S3 object rename/copy + bucket management
- Snippet folders and parameterized snippets
- Per-session terminal appearance (font/color overrides)
- Password vault import/export (encrypted backup), per-entry metadata

### Platform & polish
- Optional encrypted session sync / portable config bundle
- More themes and user theme files
- Shell completion scripts and packaged releases (deb/rpm/tarball)
