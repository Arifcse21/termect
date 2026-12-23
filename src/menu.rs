//! Menu bar definitions and navigation helpers.

use crate::input::Action;

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub label: String,
    pub shortcut: &'static str,
    pub action: Option<Action>,
    pub separator: bool,
}

impl MenuItem {
    pub fn item(label: impl Into<String>, shortcut: &'static str, action: Action) -> Self {
        Self {
            label: label.into(),
            shortcut,
            action: Some(action),
            separator: false,
        }
    }

        pub fn sep() -> Self {
        Self {
            label: String::new(),
            shortcut: "",
            action: None,
            separator: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub title: &'static str,
    pub items: Vec<MenuItem>,
    /// Action executed directly by clicking the top-level navbar label (no dropdown).
    pub action: Option<Action>,
}

/// Build the full menu bar for a locked/missing vault. Rebuilt on demand so
/// dynamic labels stay in sync.
pub fn menus() -> Vec<Menu> {
    menus_for(false)
}

/// Build the full menu bar, showing the vault action that applies to the
/// current vault state (Unlock when locked, Lock when unlocked).
pub fn menus_for(vault_unlocked: bool) -> Vec<Menu> {
    let vault_item = if vault_unlocked {
        MenuItem::item("Lock password vault", "", Action::LockVault)
    } else {
        MenuItem::item("Unlock password vault…", "", Action::UnlockVault)
    };
    let session = Menu {
        title: "Session",
        items: vec![
            MenuItem::item("New local tab", "Ctrl+Shift+T", Action::NewTab),
            MenuItem::item("New session…", "Ctrl+Shift+N", Action::NewSession),
            MenuItem::item("Quick connect…", "Ctrl+Shift+O", Action::QuickConnect),
            MenuItem::sep(),
            MenuItem::item("Edit selected session…", "", Action::EditSession),
            MenuItem::item("Open selected session", "", Action::OpenSelected),
            MenuItem::item("Delete selected session", "", Action::DeleteSession),
            MenuItem::sep(),
            MenuItem::item("Import ~/.ssh/config", "Ctrl+Shift+I", Action::ImportSshConfig),
            MenuItem::sep(),
            MenuItem::item("Tunnels manager…", "F4", Action::Tunnels),
            MenuItem::item("New tunnel…", "", Action::NewTunnel),
            MenuItem::sep(),
            vault_item,
            MenuItem::item("Change vault password…", "", Action::SetMasterPassword),
            MenuItem::sep(),
            MenuItem::item("Quit Termect", "Alt+Q", Action::Quit),
        ],
        action: None,
    };

    let edit = Menu {
        title: "Edit",
        items: vec![
            MenuItem::item("Copy selection", "Ctrl+Shift+C", Action::Copy),
            MenuItem::item("Paste", "Ctrl+Shift+V", Action::Paste),
            MenuItem::item("Clear scrollback", "Ctrl+Shift+K", Action::ClearScrollback),
            MenuItem::sep(),
            MenuItem::item("Toggle session logging", "Ctrl+Shift+L", Action::ToggleLog),
            MenuItem::item("Toggle multi-exec (broadcast)", "Ctrl+Shift+M", Action::ToggleMulti),
            MenuItem::sep(),
            MenuItem::item("New command snippet…", "", Action::NewSnippet),
            MenuItem::sep(),
            MenuItem::item("Refresh file listing", "F5", Action::RefreshFiles),
            MenuItem::item("Upload local file/folder…", "Ctrl+Shift+U", Action::Upload),
            MenuItem::item("Download selected entry…", "Ctrl+Shift+D", Action::Download),
            MenuItem::item("New remote directory (SFTP)…", "", Action::NewDir),
            MenuItem::item("Rename remote entry (SFTP)…", "", Action::RenameFile),
            MenuItem::item("Delete remote entry", "", Action::DeleteFile),
            MenuItem::item("Toggle hidden files", "", Action::ToggleHidden),
        ],
        action: None,
    };

    let view = Menu {
        title: "View",
        items: vec![
            MenuItem::item("Toggle sessions sidebar", "F2", Action::ToggleSidebar),
            MenuItem::item("Toggle SFTP/S3 file browser", "F3", Action::ToggleFiles),
            MenuItem::item("Cycle focus (sidebar/terminal/files)", "F6", Action::FocusNext),
            MenuItem::item("Focus next split pane", "", Action::NextPane),
            MenuItem::item("Focus previous split pane", "", Action::PrevPane),
            MenuItem::item("Focus terminal", "", Action::FocusTerminal),
            MenuItem::item("Focus sessions sidebar", "", Action::FocusSidebar),
            MenuItem::item("Focus file browser", "", Action::FocusFiles),
            MenuItem::sep(),
            MenuItem::item("Cycle color theme", "", Action::ToggleTheme),
            MenuItem::sep(),
            MenuItem::item("Scroll up", "Shift+↑", Action::ScrollUp),
            MenuItem::item("Scroll down", "Shift+↓", Action::ScrollDown),
            MenuItem::item("Page up", "Shift+PgUp", Action::PageUp),
            MenuItem::item("Page down", "Shift+PgDn", Action::PageDown),
            MenuItem::item("Scroll to top", "Ctrl+Shift+Home", Action::ScrollTop),
            MenuItem::item("Scroll to bottom", "Ctrl+Shift+End", Action::ScrollBottom),
        ],
        action: None,
    };

    let mut tab_items = vec![
        MenuItem::item("New local tab", "Ctrl+Shift+T", Action::NewTab),
        MenuItem::item("Split pane down", "", Action::SplitDown),
        MenuItem::item("Split pane right", "", Action::SplitRight),
        MenuItem::sep(),
        MenuItem::item("Close current pane or tab", "Ctrl+Shift+W", Action::CloseTab),
        MenuItem::item("Rename current tab…", "", Action::RenameTab),
        MenuItem::item("Reconnect current pane", "Ctrl+Shift+R", Action::Reconnect),
        MenuItem::sep(),
        MenuItem::item("Next tab", "Ctrl+Tab", Action::NextTab),
        MenuItem::item("Previous tab", "Ctrl+Shift+Tab", Action::PrevTab),
        MenuItem::sep(),
    ];
    let alt = ["Alt+1", "Alt+2", "Alt+3", "Alt+4", "Alt+5", "Alt+6", "Alt+7", "Alt+8", "Alt+9"];
    for (i, sc) in alt.iter().enumerate() {
        tab_items.push(MenuItem::item(
            format!("Select tab {}", i + 1),
            sc,
            Action::SelectTab(i + 1),
        ));
    }
    let tabs = Menu {
        title: "Tabs",
        items: tab_items,
        action: None,
    };

    let mut tool_items = Vec::new();
    for t in crate::tools::Tool::ALL {
        tool_items.push(MenuItem::item(t.label(), "", Action::Tool(t)));
    }
    tool_items.push(MenuItem::sep());
    tool_items.push(MenuItem::item("New command snippet…", "", Action::NewSnippet));
    let tools = Menu {
        title: "Tools",
        items: tool_items,
        action: None,
    };

    let tunnels = Menu {
        title: "Tunnels",
        items: vec![
            MenuItem::item("Open port-forwarding manager", "F4", Action::Tunnels),
            MenuItem::item("New tunnel…", "", Action::NewTunnel),
        ],
        action: None,
    };

    let help = Menu {
        title: "Help",
        items: vec![
            MenuItem::item("Keyboard shortcuts & help", "F1", Action::Help),
            MenuItem::item("Command palette", "Ctrl+P", Action::Palette),
        ],
        action: None,
    };

    let about = Menu {
        title: "About",
        items: Vec::new(),
        action: Some(Action::About),
    };

    vec![session, edit, view, tabs, tools, tunnels, help, about]
}

/// Index of the first actionable (non-separator) item.
pub fn first_selectable(items: &[MenuItem]) -> usize {
    items
        .iter()
        .position(|it| !it.separator && it.action.is_some())
        .unwrap_or(0)
}

/// Move to the next dropdown menu in `delta` direction, skipping direct-action
/// top-level labels such as About.
pub fn step_menu(menus: &[Menu], current: usize, delta: i32) -> usize {
    let n = menus.len();
    if n == 0 {
        return 0;
    }
    let mut i = current.min(n - 1) as i32;
    for _ in 0..n {
        i = (i + delta).rem_euclid(n as i32);
        let idx = i as usize;
        if !menus[idx].items.is_empty() {
            return idx;
        }
    }
    current.min(n - 1)
}

/// Move the selection by `delta`, skipping separators and wrapping around.
pub fn step_selectable(items: &[MenuItem], cur: usize, delta: i32) -> usize {
    let n = items.len();
    if n == 0 {
        return 0;
    }
    let mut i = cur.min(n - 1) as i32;
    for _ in 0..n {
        i = (i + delta).rem_euclid(n as i32);
        let idx = i as usize;
        if !items[idx].separator && items[idx].action.is_some() {
            return idx;
        }
    }
    cur.min(n - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_is_its_own_navbar_menu_not_under_help() {
        let menus = menus();
        let help = menus.iter().find(|m| m.title == "Help").expect("Help menu");
        assert!(help.items.iter().all(|it| it.action != Some(Action::About)));
        let about = menus.iter().find(|m| m.title == "About").expect("About menu");
        assert_eq!(about.action, Some(Action::About));
        assert!(about.items.is_empty());
    }

    #[test]
    fn session_menu_shows_only_the_applicable_vault_action() {
        let locked = menus_for(false);
        let session = locked.iter().find(|m| m.title == "Session").expect("Session menu");
        assert!(session.items.iter().any(|it| it.action == Some(Action::UnlockVault)));
        assert!(session.items.iter().all(|it| it.action != Some(Action::LockVault)));

        let unlocked = menus_for(true);
        let session = unlocked.iter().find(|m| m.title == "Session").expect("Session menu");
        assert!(session.items.iter().any(|it| it.action == Some(Action::LockVault)));
        assert!(session.items.iter().all(|it| it.action != Some(Action::UnlockVault)));
    }
}
