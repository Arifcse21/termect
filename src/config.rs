use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::util;

/// Current config schema version. Older files omit this field and are
/// migrated once on load.
const CONFIG_VERSION: u32 = 1;

fn legacy_config_version() -> u32 {
    0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Internal schema version used for one-time migrations.
    #[serde(default = "legacy_config_version")]
    pub config_version: u32,
    pub theme: String,
    pub scrollback: usize,
    pub mouse: bool,
    pub sidebar: bool,
    pub sidebar_width: u16,
    /// Sidebar folder names (session groups) currently collapsed.
    pub collapsed_groups: Vec<String>,
    pub files_panel: bool,
    pub files_width: u16,
    pub leader: String,
    pub confirm_close: bool,
    pub close_tab_on_exit: bool,
    pub bell: bool,
    pub download_dir: String,
    pub ssh: SshSettings,
    pub logging: LoggingSettings,
    /// chord -> action id, e.g. "ctrl+shift+t" = "new-tab"
    pub keybindings: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SshSettings {
    pub control_master: bool,
    pub control_persist: u32,
    pub connect_timeout: u32,
    pub server_alive: u32,
    pub extra_args: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LoggingSettings {
    pub enabled: bool,
    pub dir: String,
    pub timestamps: bool,
}

impl Default for SshSettings {
    fn default() -> Self {
        Self {
            control_master: true,
            control_persist: 600,
            connect_timeout: 12,
            server_alive: 30,
            extra_args: Vec::new(),
        }
    }
}

impl Default for LoggingSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            dir: util::data_dir().join("logs").to_string_lossy().to_string(),
            timestamps: false,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            config_version: CONFIG_VERSION,
            theme: "midnight".into(),
            scrollback: 10_000,
            mouse: true,
            sidebar: true,
            sidebar_width: 30,
            collapsed_groups: Vec::new(),
            files_panel: false,
            files_width: 44,
            leader: "ctrl+b".into(),
            confirm_close: true,
            close_tab_on_exit: true,
            bell: true,
            download_dir: util::home().join("Downloads").to_string_lossy().to_string(),
            ssh: SshSettings::default(),
            logging: LoggingSettings::default(),
            keybindings: default_keybindings(),
        }
    }
}

pub fn default_keybindings() -> BTreeMap<String, String> {
    let pairs: &[(&str, &str)] = &[
        ("f1", "help"),
        ("f2", "toggle-sidebar"),
        ("f3", "toggle-files"),
        ("f4", "tunnels"),
        ("f5", "refresh-files"),
        ("f6", "focus-next"),
        ("f9", "menu"),
        ("ctrl+p", "palette"),
        ("ctrl+shift+p", "palette"),
        ("ctrl+shift+t", "new-tab"),
        ("ctrl+shift+n", "new-session"),
        ("ctrl+shift+o", "quick-connect"),
        ("ctrl+shift+w", "close-tab"),
        ("alt+q", "quit"),
        ("ctrl+shift+e", "toggle-sidebar"),
        ("ctrl+shift+f", "toggle-files"),
        ("ctrl+shift+m", "toggle-multi"),
        ("ctrl+shift+l", "toggle-log"),
        ("ctrl+shift+k", "clear"),
        ("ctrl+shift+c", "copy"),
        ("ctrl+shift+v", "paste"),
        ("ctrl+shift+r", "reconnect"),
        ("ctrl+shift+i", "import-ssh"),
        ("ctrl+shift+s", "save-session"),
        ("ctrl+shift+u", "upload"),
        ("ctrl+shift+d", "download"),
        ("ctrl+tab", "next-tab"),
        ("ctrl+shift+tab", "prev-tab"),
        ("alt+1", "tab-1"),
        ("alt+2", "tab-2"),
        ("alt+3", "tab-3"),
        ("alt+4", "tab-4"),
        ("alt+5", "tab-5"),
        ("alt+6", "tab-6"),
        ("alt+7", "tab-7"),
        ("alt+8", "tab-8"),
        ("alt+9", "tab-9"),
        ("alt+left", "prev-tab"),
        ("alt+right", "next-tab"),
        ("shift+up", "scroll-up"),
        ("shift+down", "scroll-down"),
        ("shift+pageup", "page-up"),
        ("shift+pagedown", "page-down"),
        ("ctrl+shift+home", "scroll-top"),
        ("ctrl+shift+end", "scroll-bottom"),
        ("leader+t", "new-tab"),
        ("leader+n", "new-session"),
        ("leader+o", "quick-connect"),
        ("leader+w", "close-tab"),
        ("leader+v", "split-right"),
        ("leader+-", "split-down"),
        ("leader+]", "next-pane"),
        ("leader+[", "prev-pane"),
        ("leader+p", "palette"),
        ("leader+s", "toggle-sidebar"),
        ("leader+f", "toggle-files"),
        ("leader+m", "toggle-multi"),
        ("leader+l", "toggle-log"),
        ("leader+r", "reconnect"),
        ("leader+h", "help"),
        ("leader+q", "quit"),
        ("leader+1", "tab-1"),
        ("leader+2", "tab-2"),
        ("leader+3", "tab-3"),
        ("leader+4", "tab-4"),
        ("leader+5", "tab-5"),
        ("leader+6", "tab-6"),
        ("leader+7", "tab-7"),
        ("leader+8", "tab-8"),
        ("leader+9", "tab-9"),
        ("leader+right", "next-tab"),
        ("leader+left", "prev-tab"),
        ("leader+g", "tunnels"),
        ("leader+e", "focus-files"),
    ];
    let mut map = BTreeMap::new();
    for (k, v) in pairs {
        map.insert((*k).to_string(), (*v).to_string());
    }
    map
}

fn migrate_keybindings(bindings: &mut BTreeMap<String, String>) {
    // Ctrl+Shift+Q is intercepted by many terminal emulators to close the
    // outer terminal window. Drop the legacy default so Alt+Q takes over;
    // preserve the key if the user rebound it to a different action.
    const LEGACY_QUIT: &str = "ctrl+shift+q";
    if bindings
        .get(LEGACY_QUIT)
        .map(|v| v.trim() == "quit")
        .unwrap_or(false)
    {
        bindings.remove(LEGACY_QUIT);
    }
}

/// Apply one-time config migrations. Returns true when the config should be
/// written back so the migration does not run again.
fn migrate_config(cfg: &mut Config) -> bool {
    if cfg.config_version >= CONFIG_VERSION {
        return false;
    }

    // Before config version 1, keeping a tab open after its process exited was
    // the default. Traditional terminal behavior is to close the tab/pane.
    // Existing files that explicitly saved the old default are migrated too.
    cfg.close_tab_on_exit = true;
    cfg.config_version = CONFIG_VERSION;
    true
}

impl Config {
    pub fn path() -> PathBuf {
        util::config_dir().join("config.toml")
    }

    pub fn load() -> Self {
        let mut cfg: Config = match std::fs::read_to_string(Self::path()) {
            Ok(s) => toml::from_str(&s).unwrap_or_default(),
            Err(_) => Config::default(),
        };
        let migrated = migrate_config(&mut cfg);
        migrate_keybindings(&mut cfg.keybindings);
        for (k, v) in default_keybindings() {
            cfg.keybindings.entry(k).or_insert(v);
        }
        if cfg.scrollback < 100 {
            cfg.scrollback = 100;
        }
        if migrated {
            let _ = cfg.save();
        }
        cfg
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let s = toml::to_string_pretty(self)?;
        util::write_secure(&path, s.as_bytes())?;
        Ok(())
    }

    pub fn log_dir(&self) -> PathBuf {
        util::expand_tilde(&self.logging.dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_quit_shortcut_is_alt_q() {
        let defaults = default_keybindings();
        assert_eq!(defaults.get("alt+q").map(String::as_str), Some("quit"));
        assert!(!defaults.contains_key("ctrl+shift+q"));
    }

    #[test]
    fn legacy_quit_shortcut_is_migrated() {
        let mut bindings = BTreeMap::new();
        bindings.insert("ctrl+shift+q".to_string(), "quit".to_string());
        migrate_keybindings(&mut bindings);
        assert!(!bindings.contains_key("ctrl+shift+q"));

        let mut custom = BTreeMap::new();
        custom.insert("ctrl+shift+q".to_string(), "copy".to_string());
        migrate_keybindings(&mut custom);
        assert_eq!(custom.get("ctrl+shift+q").map(String::as_str), Some("copy"));
    }

    #[test]
    fn close_on_exit_is_the_new_default() {
        let cfg = Config::default();
        assert_eq!(cfg.config_version, CONFIG_VERSION);
        assert!(cfg.close_tab_on_exit);
    }

    #[test]
    fn legacy_config_gets_close_on_exit_migration() {
        let mut cfg: Config = toml::from_str("close_tab_on_exit = false\n").unwrap();
        assert_eq!(cfg.config_version, 0);
        assert!(!cfg.close_tab_on_exit);

        assert!(migrate_config(&mut cfg));
        assert_eq!(cfg.config_version, CONFIG_VERSION);
        assert!(cfg.close_tab_on_exit);

        // A second load must not repeat the migration.
        assert!(!migrate_config(&mut cfg));
    }

    #[test]
    fn current_config_respects_explicit_close_on_exit_false() {
        let mut cfg: Config = toml::from_str(&format!(
            "config_version = {CONFIG_VERSION}\nclose_tab_on_exit = false\n"
        ))
        .unwrap();
        assert!(!cfg.close_tab_on_exit);
        assert!(!migrate_config(&mut cfg));
        assert!(!cfg.close_tab_on_exit);
    }
}
