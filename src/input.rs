use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::config::Config;
use crate::tools::Tool;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Quit,
    Help,
    Palette,
    Menu,
    About,
    NewTab,
    NewSession,
    EditSession,
    DeleteSession,
    OpenSelected,
    QuickConnect,
    ImportSshConfig,
    NextTab,
    PrevTab,
    SelectTab(usize),
    CloseTab,
    SplitDown,
    SplitRight,
    NextPane,
    PrevPane,
    Reconnect,
    RenameTab,
    ToggleLog,
    ClearScrollback,
    ToggleMulti,
    Copy,
    Paste,
    ScrollUp,
    ScrollDown,
    PageUp,
    PageDown,
    ScrollTop,
    ScrollBottom,
    ToggleSidebar,
    ToggleFiles,
    ToggleTheme,
    FocusNext,
    FocusSidebar,
    FocusTerminal,
    FocusFiles,
    RefreshFiles,
    Upload,
    Download,
    NewDir,
    DeleteFile,
    RenameFile,
    ToggleHidden,
    Tunnels,
    NewTunnel,
    Tool(Tool),
    NewSnippet,
    RunSnippet(String),
    OpenSession(String),
    LockVault,
    UnlockVault,
    SetMasterPassword,
    Noop,
}

impl Action {
    pub fn id(&self) -> String {
        match self {
            Action::Quit => "quit".into(),
            Action::Help => "help".into(),
            Action::Palette => "palette".into(),
            Action::Menu => "menu".into(),
            Action::About => "about".into(),
            Action::NewTab => "new-tab".into(),
            Action::NewSession => "new-session".into(),
            Action::EditSession => "edit-session".into(),
            Action::DeleteSession => "delete-session".into(),
            Action::OpenSelected => "open-selected".into(),
            Action::QuickConnect => "quick-connect".into(),
            Action::ImportSshConfig => "import-ssh".into(),
            Action::NextTab => "next-tab".into(),
            Action::PrevTab => "prev-tab".into(),
            Action::SelectTab(n) => format!("tab-{n}"),
            Action::CloseTab => "close-tab".into(),
            Action::SplitDown => "split-down".into(),
            Action::SplitRight => "split-right".into(),
            Action::NextPane => "next-pane".into(),
            Action::PrevPane => "prev-pane".into(),
            Action::Reconnect => "reconnect".into(),
            Action::RenameTab => "rename-tab".into(),
            Action::ToggleLog => "toggle-log".into(),
            Action::ClearScrollback => "clear".into(),
            Action::ToggleMulti => "toggle-multi".into(),
            Action::Copy => "copy".into(),
            Action::Paste => "paste".into(),
            Action::ScrollUp => "scroll-up".into(),
            Action::ScrollDown => "scroll-down".into(),
            Action::PageUp => "page-up".into(),
            Action::PageDown => "page-down".into(),
            Action::ScrollTop => "scroll-top".into(),
            Action::ScrollBottom => "scroll-bottom".into(),
            Action::ToggleSidebar => "toggle-sidebar".into(),
            Action::ToggleFiles => "toggle-files".into(),
            Action::ToggleTheme => "toggle-theme".into(),
            Action::FocusNext => "focus-next".into(),
            Action::FocusSidebar => "focus-sidebar".into(),
            Action::FocusTerminal => "focus-terminal".into(),
            Action::FocusFiles => "focus-files".into(),
            Action::RefreshFiles => "refresh-files".into(),
            Action::Upload => "upload".into(),
            Action::Download => "download".into(),
            Action::NewDir => "new-dir".into(),
            Action::DeleteFile => "delete-file".into(),
            Action::RenameFile => "rename-file".into(),
            Action::ToggleHidden => "toggle-hidden".into(),
            Action::Tunnels => "tunnels".into(),
            Action::NewTunnel => "new-tunnel".into(),
            Action::Tool(t) => t.action_id().into(),
            Action::NewSnippet => "new-snippet".into(),
            Action::RunSnippet(id) => format!("run-snippet:{id}"),
            Action::OpenSession(id) => format!("open-session:{id}"),
            Action::LockVault => "lock-vault".into(),
            Action::UnlockVault => "unlock-vault".into(),
            Action::SetMasterPassword => "set-master-password".into(),
            Action::Noop => "noop".into(),
        }
    }

    pub fn from_id(id: &str) -> Option<Action> {
        if let Some(rest) = id.strip_prefix("tab-") {
            if let Ok(n) = rest.parse::<usize>() {
                if (1..=9).contains(&n) {
                    return Some(Action::SelectTab(n));
                }
            }
        }
        if let Some(tool) = Tool::from_action_id(id) {
            return Some(Action::Tool(tool));
        }
        if let Some(rest) = id.strip_prefix("run-snippet:") {
            return Some(Action::RunSnippet(rest.to_string()));
        }
        if let Some(rest) = id.strip_prefix("open-session:") {
            return Some(Action::OpenSession(rest.to_string()));
        }
        Some(match id {
            "quit" => Action::Quit,
            "help" => Action::Help,
            "palette" => Action::Palette,
            "menu" => Action::Menu,
            "about" => Action::About,
            "new-tab" => Action::NewTab,
            "new-session" => Action::NewSession,
            "edit-session" => Action::EditSession,
            "delete-session" => Action::DeleteSession,
            "open-selected" => Action::OpenSelected,
            "quick-connect" => Action::QuickConnect,
            "import-ssh" => Action::ImportSshConfig,
            "next-tab" => Action::NextTab,
            "prev-tab" => Action::PrevTab,
            "close-tab" => Action::CloseTab,
            "split-down" => Action::SplitDown,
            "split-right" => Action::SplitRight,
            "next-pane" => Action::NextPane,
            "prev-pane" => Action::PrevPane,
            "reconnect" => Action::Reconnect,
            "rename-tab" => Action::RenameTab,
            "toggle-log" => Action::ToggleLog,
            "clear" => Action::ClearScrollback,
            "toggle-multi" => Action::ToggleMulti,
            "copy" => Action::Copy,
            "paste" => Action::Paste,
            "scroll-up" => Action::ScrollUp,
            "scroll-down" => Action::ScrollDown,
            "page-up" => Action::PageUp,
            "page-down" => Action::PageDown,
            "scroll-top" => Action::ScrollTop,
            "scroll-bottom" => Action::ScrollBottom,
            "toggle-sidebar" => Action::ToggleSidebar,
            "toggle-files" => Action::ToggleFiles,
            "toggle-theme" => Action::ToggleTheme,
            "focus-next" => Action::FocusNext,
            "focus-sidebar" => Action::FocusSidebar,
            "focus-terminal" => Action::FocusTerminal,
            "focus-files" => Action::FocusFiles,
            "refresh-files" => Action::RefreshFiles,
            "upload" => Action::Upload,
            "download" => Action::Download,
            "new-dir" => Action::NewDir,
            "delete-file" => Action::DeleteFile,
            "rename-file" => Action::RenameFile,
            "toggle-hidden" => Action::ToggleHidden,
            "tunnels" => Action::Tunnels,
            "new-tunnel" => Action::NewTunnel,
            "new-snippet" => Action::NewSnippet,
            "lock-vault" => Action::LockVault,
            "unlock-vault" => Action::UnlockVault,
            "set-master-password" => Action::SetMasterPassword,
            _ => return None,
        })
    }

    pub fn label(&self) -> String {
        match self {
            Action::Quit => "Quit Termect".into(),
            Action::Help => "Keyboard shortcuts & help".into(),
            Action::Palette => "Command palette".into(),
            Action::Menu => "Open menu bar".into(),
            Action::About => "About Termect".into(),
            Action::NewTab => "New local terminal tab".into(),
            Action::NewSession => "New session…".into(),
            Action::EditSession => "Edit selected session…".into(),
            Action::DeleteSession => "Delete selected session".into(),
            Action::OpenSelected => "Open selected session".into(),
            Action::QuickConnect => "Quick connect (user@host + port)…".into(),
            Action::ImportSshConfig => "Import hosts from ~/.ssh/config".into(),
            Action::NextTab => "Next workspace".into(),
            Action::PrevTab => "Previous workspace".into(),
            Action::SelectTab(n) => format!("Go to workspace {n}"),
            Action::CloseTab => "Close current pane or tab".into(),
            Action::SplitDown => "Split pane down (new local terminal)".into(),
            Action::SplitRight => "Split pane right (new local terminal)".into(),
            Action::NextPane => "Focus next split pane".into(),
            Action::PrevPane => "Focus previous split pane".into(),
            Action::Reconnect => "Reconnect current pane".into(),
            Action::RenameTab => "Rename current tab…".into(),
            Action::ToggleLog => "Toggle session logging".into(),
            Action::ClearScrollback => "Clear terminal scrollback".into(),
            Action::ToggleMulti => "Toggle multi-exec (broadcast input)".into(),
            Action::Copy => "Copy selection to clipboard".into(),
            Action::Paste => "Paste from clipboard".into(),
            Action::ScrollUp => "Scroll up one line".into(),
            Action::ScrollDown => "Scroll down one line".into(),
            Action::PageUp => "Scroll up one page".into(),
            Action::PageDown => "Scroll down one page".into(),
            Action::ScrollTop => "Scroll to top of scrollback".into(),
            Action::ScrollBottom => "Scroll to bottom (live screen)".into(),
            Action::ToggleSidebar => "Toggle sessions sidebar".into(),
            Action::ToggleFiles => "Toggle SFTP/S3 file browser".into(),
            Action::ToggleTheme => "Cycle color theme".into(),
            Action::FocusNext => "Cycle focus (sidebar/terminal/files)".into(),
            Action::FocusSidebar => "Focus sessions sidebar".into(),
            Action::FocusTerminal => "Focus terminal".into(),
            Action::FocusFiles => "Focus file browser".into(),
            Action::RefreshFiles => "Refresh file listing".into(),
            Action::Upload => "Upload a local file or folder…".into(),
            Action::Download => "Download selected file or folder…".into(),
            Action::NewDir => "New remote directory (SFTP)…".into(),
            Action::DeleteFile => "Delete selected remote entry".into(),
            Action::RenameFile => "Rename selected remote entry (SFTP)…".into(),
            Action::ToggleHidden => "Show/hide hidden files".into(),
            Action::Tunnels => "Open port-forwarding manager".into(),
            Action::NewTunnel => "New port-forwarding tunnel…".into(),
            Action::Tool(t) => format!("Tool: {} — {}", t.label(), t.description()),
            Action::NewSnippet => "New command snippet…".into(),
            Action::RunSnippet(id) => format!("Snippet: run {id}"),
            Action::OpenSession(id) => format!("Open session: {id}"),
            Action::LockVault => "Lock password vault".into(),
            Action::UnlockVault => "Unlock password vault…".into(),
            Action::SetMasterPassword => "Change vault master password…".into(),
            Action::Noop => "No-op".into(),
        }
    }

    pub fn category(&self) -> &'static str {
        match self {
            Action::NewTab
            | Action::NewSession
            | Action::EditSession
            | Action::DeleteSession
            | Action::OpenSelected
            | Action::QuickConnect
            | Action::ImportSshConfig
            | Action::Reconnect
            | Action::OpenSession(_) => "Session",
            Action::NextTab
            | Action::PrevTab
            | Action::SelectTab(_)
            | Action::CloseTab
            | Action::RenameTab
            | Action::SplitDown
            | Action::SplitRight
            | Action::NextPane
            | Action::PrevPane => "Tabs",
            Action::Copy | Action::Paste | Action::ToggleLog | Action::ClearScrollback | Action::ToggleMulti => "Terminal",
            Action::ScrollUp
            | Action::ScrollDown
            | Action::PageUp
            | Action::PageDown
            | Action::ScrollTop
            | Action::ScrollBottom => "Scroll",
            Action::ToggleSidebar
            | Action::ToggleFiles
            | Action::ToggleTheme
            | Action::FocusNext
            | Action::FocusSidebar
            | Action::FocusTerminal
            | Action::FocusFiles
            | Action::Menu => "View",
            Action::RefreshFiles
            | Action::Upload
            | Action::Download
            | Action::NewDir
            | Action::DeleteFile
            | Action::RenameFile
            | Action::ToggleHidden => "Files",
            Action::Tunnels | Action::NewTunnel => "Tunnels",
            Action::Tool(_) => "Tools",
            Action::NewSnippet | Action::RunSnippet(_) => "Snippets",
            Action::LockVault | Action::UnlockVault | Action::SetMasterPassword => "Vault",
            _ => "App",
        }
    }

    /// Commands shown in the command palette (dynamic items are added by the app).
    pub fn catalog() -> Vec<Action> {
        use Action::*;
        let mut v = vec![
            NewTab,
            NewSession,
            QuickConnect,
            EditSession,
            DeleteSession,
            ImportSshConfig,
            Reconnect,
            RenameTab,
            CloseTab,
            SplitDown,
            SplitRight,
            NextPane,
            PrevPane,
            NextTab,
            PrevTab,
            Palette,
            Help,
            ToggleSidebar,
            ToggleFiles,
            FocusNext,
            ToggleTheme,
            ToggleLog,
            ToggleMulti,
            ClearScrollback,
            Copy,
            Paste,
            Tunnels,
            NewTunnel,
            NewSnippet,
            UnlockVault,
            LockVault,
            SetMasterPassword,
        ];
        for t in crate::tools::Tool::ALL {
            v.push(Tool(t));
        }
        v.push(Quit);
        v.push(About);
        v
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub code: KeyCode,
    pub mods: KeyModifiers,
}

fn normalize_chord(code: KeyCode, mods: KeyModifiers) -> Chord {
    let mut code = code;
    let mut mods = mods & (KeyModifiers::CONTROL | KeyModifiers::SHIFT | KeyModifiers::ALT);
    if let KeyCode::Char(c) = code {
        if c.is_uppercase() {
            // Some terminals report Shift+letter as an uppercase character
            // while dropping the SHIFT modifier (notably in CSI-u reports).
            // Treat it like the equivalent shifted key chord.
            mods |= KeyModifiers::SHIFT;
            code = KeyCode::Char(c.to_ascii_lowercase());
        }
    }
    if code == KeyCode::BackTab {
        mods |= KeyModifiers::SHIFT;
    } else if code == KeyCode::Tab && mods.contains(KeyModifiers::SHIFT) {
        code = KeyCode::BackTab;
    }
    Chord { code, mods }
}

/// Normalize an incoming key event so shifted letters and BackTab match
/// bindings regardless of how the outer terminal encodes them.
pub fn chord_from_event(ev: &KeyEvent) -> Chord {
    normalize_chord(ev.code, ev.modifiers)
}

pub fn parse_chord(s: &str) -> Option<Chord> {
    let s = s.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    let parts: Vec<&str> = s.split('+').collect();
    let mut mods = KeyModifiers::empty();
    let last = *parts.last()?;
    if last.is_empty() {
        return None;
    }
    for p in &parts[..parts.len() - 1] {
        match *p {
            "ctrl" | "control" => mods |= KeyModifiers::CONTROL,
            "shift" => mods |= KeyModifiers::SHIFT,
            "alt" | "meta" | "option" => mods |= KeyModifiers::ALT,
            _ => return None,
        }
    }
    let code = match last {
        "tab" => KeyCode::Tab,
        "backtab" => KeyCode::BackTab,
        "enter" | "return" => KeyCode::Enter,
        "esc" | "escape" => KeyCode::Esc,
        "space" => KeyCode::Char(' '),
        "backspace" => KeyCode::Backspace,
        "delete" | "del" => KeyCode::Delete,
        "insert" | "ins" => KeyCode::Insert,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" | "pgup" => KeyCode::PageUp,
        "pagedown" | "pgdn" => KeyCode::PageDown,
        other => {
            if let Some(num) = other.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
                if (1..=12).contains(&num) {
                    KeyCode::F(num)
                } else {
                    return None;
                }
            } else if other.chars().count() == 1 {
                // Shift is kept as a modifier (needed for ctrl+shift+x).
                let c = other.chars().next()?;
                let _ = mods.contains(KeyModifiers::SHIFT);
                KeyCode::Char(c)
            } else {
                return None;
            }
        }
    };
    Some(normalize_chord(code, mods))
}

#[derive(Clone, Debug)]
struct Binding {
    chord: Chord,
    action: Action,
    raw: String,
}

#[derive(Clone, Debug, Default)]
pub struct Keymap {
    leader: Option<Chord>,
    bindings: Vec<Binding>,
    leader_bindings: Vec<Binding>,
}

impl Keymap {
    pub fn from_config(cfg: &Config) -> Self {
        let leader = parse_chord(&cfg.leader);
        let mut bindings = Vec::new();
        let mut leader_bindings = Vec::new();
        for (chord_str, action_id) in &cfg.keybindings {
            let id = action_id.trim();
            if id.is_empty() || id == "none" {
                continue;
            }
            let Some(action) = Action::from_id(id) else {
                continue;
            };
            let key = chord_str.trim().to_ascii_lowercase();
            if let Some(rest) = key.strip_prefix("leader+") {
                if let Some(chord) = parse_chord(rest) {
                    leader_bindings.push(Binding {
                        chord,
                        action,
                        raw: format!("{} {}", cfg.leader, rest),
                    });
                }
            } else if let Some(chord) = parse_chord(&key) {
                bindings.push(Binding {
                    chord,
                    action,
                    raw: key,
                });
            }
        }
        Self {
            leader,
            bindings,
            leader_bindings,
        }
    }

    pub fn leader(&self) -> Option<Chord> {
        self.leader
    }

    pub fn is_leader(&self, chord: &Chord) -> bool {
        self.leader == Some(*chord)
    }

    pub fn lookup(&self, chord: &Chord) -> Option<Action> {
        self.bindings
            .iter()
            .find(|b| b.chord == *chord)
            .map(|b| b.action.clone())
    }

    pub fn lookup_leader(&self, chord: &Chord) -> Option<Action> {
        self.leader_bindings
            .iter()
            .find(|b| b.chord == *chord)
            .map(|b| b.action.clone())
    }

    /// Preferred shortcut string for display, preferring direct chords.
    pub fn shortcut(&self, action: &Action) -> Option<String> {
        let id = action.id();
        for b in &self.bindings {
            if b.action.id() == id {
                return Some(pretty_chord(&b.raw));
            }
        }
        for b in &self.leader_bindings {
            if b.action.id() == id {
                return Some(b.raw.clone());
            }
        }
        None
    }

    pub fn leader_bindings(&self) -> Vec<(String, String)> {
        self.leader_bindings
            .iter()
            .map(|b| (b.chord_string(), b.action.label()))
            .collect()
    }

    pub fn all_bindings(&self) -> Vec<(String, Action)> {
        self.bindings
            .iter()
            .map(|b| (pretty_chord(&b.raw), b.action.clone()))
            .collect()
    }
}

impl Binding {
    fn chord_string(&self) -> String {
        self.chord.display()
    }
}

fn pretty_chord(raw: &str) -> String {
    raw.split('+')
        .map(|p| match p {
            "ctrl" => "Ctrl".to_string(),
            "shift" => "Shift".to_string(),
            "alt" => "Alt".to_string(),
            "tab" => "Tab".to_string(),
            "backtab" => "Shift+Tab".to_string(),
            "enter" => "Enter".to_string(),
            "esc" => "Esc".to_string(),
            "space" => "Space".to_string(),
            "pageup" => "PgUp".to_string(),
            "pagedown" => "PgDn".to_string(),
            "up" => "↑".to_string(),
            "down" => "↓".to_string(),
            "left" => "←".to_string(),
            "right" => "→".to_string(),
            other => {
                if other.len() == 1 {
                    other.to_ascii_uppercase()
                } else {
                    let mut c = other.chars();
                    match c.next() {
                        Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
                        None => String::new(),
                    }
                }
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

impl Chord {
    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.mods.contains(KeyModifiers::CONTROL) {
            parts.push("Ctrl".to_string());
        }
        if self.mods.contains(KeyModifiers::ALT) {
            parts.push("Alt".to_string());
        }
        if self.mods.contains(KeyModifiers::SHIFT) && !matches!(self.code, KeyCode::Char(_)) {
            parts.push("Shift".to_string());
        }
        let key = match self.code {
            KeyCode::Char(' ') => "Space".to_string(),
            KeyCode::Char(c) => c.to_ascii_uppercase().to_string(),
            KeyCode::Tab => "Tab".into(),
            KeyCode::BackTab => "BackTab".into(),
            KeyCode::Enter => "Enter".into(),
            KeyCode::Esc => "Esc".into(),
            KeyCode::Backspace => "Backspace".into(),
            KeyCode::Delete => "Delete".into(),
            KeyCode::Insert => "Insert".into(),
            KeyCode::Up => "↑".into(),
            KeyCode::Down => "↓".into(),
            KeyCode::Left => "←".into(),
            KeyCode::Right => "→".into(),
            KeyCode::Home => "Home".into(),
            KeyCode::End => "End".into(),
            KeyCode::PageUp => "PgUp".into(),
            KeyCode::PageDown => "PgDn".into(),
            KeyCode::F(n) => format!("F{n}"),
            _ => "?".into(),
        };
        parts.push(key);
        parts.join("+")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_chords() {
        let c = parse_chord("ctrl+shift+t").unwrap();
        assert_eq!(c, chord_from_event(&KeyEvent::new(KeyCode::Char('T'), KeyModifiers::CONTROL | KeyModifiers::SHIFT)));
        let c = parse_chord("f1").unwrap();
        assert_eq!(c.code, KeyCode::F(1));
        let c = parse_chord("ctrl+shift+tab").unwrap();
        assert_eq!(c.code, KeyCode::BackTab);
        assert!(c.mods.contains(KeyModifiers::CONTROL) && c.mods.contains(KeyModifiers::SHIFT));
        let c = parse_chord("shift+tab").unwrap();
        assert_eq!(c, chord_from_event(&KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT)));
        assert!(parse_chord("hyper+x").is_none());
    }

    #[test]
    fn uppercase_character_implies_shift_for_control_shortcuts() {
        let cfg = Config::default();
        let km = Keymap::from_config(&cfg);
        let chord = chord_from_event(&KeyEvent::new(
            KeyCode::Char('C'),
            KeyModifiers::CONTROL,
        ));
        assert_eq!(chord, parse_chord("ctrl+shift+c").unwrap());
        assert_eq!(km.lookup(&chord), Some(Action::Copy));

        let ctrl_c = chord_from_event(&KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert_eq!(km.lookup(&ctrl_c), None);
    }

    #[test]
    fn actions_roundtrip() {
        for a in Action::catalog() {
            let id = a.id();
            assert_eq!(Action::from_id(&id).as_ref(), Some(&a), "action id {id}");
        }
        assert_eq!(Action::from_id("tab-3"), Some(Action::SelectTab(3)));
        assert_eq!(Action::from_id("tab-12"), None);
    }

    #[test]
    fn keymap_resolves_leader() {
        let cfg = Config::default();
        let km = Keymap::from_config(&cfg);
        let leader = km.leader().unwrap();
        assert_eq!(leader.code, KeyCode::Char('b'));
        let t = parse_chord("t").unwrap();
        assert_eq!(km.lookup_leader(&t), Some(Action::NewTab));
        let direct = parse_chord("f1").unwrap();
        assert_eq!(km.lookup(&direct), Some(Action::Help));
    }
}
