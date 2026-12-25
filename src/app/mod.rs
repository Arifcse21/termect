mod actions;
mod files;
mod forms;
mod input;
mod stats;
mod tunnels;
mod update;
mod workspace;

#[allow(unused_imports)]
pub use self::workspace::{
    DropPreview, DropZone, LayoutNode, PaneGeom, SplitAxis, SplitGeom, SplitNode, TabDrag, Workspace,
};

use std::collections::BTreeSet;
use std::io::Stdout;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event,
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::layout::Rect;
use ratatui::Terminal;
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::input::{Action, Keymap};
use crate::matrix::MatrixRain;
use crate::secrets::VaultState;
use crate::session::{Session, SessionStore};
use crate::s3::S3Spec;
use crate::sftp::{FileEntry, TransferKind, TransferOutcome, TransferProgress};
use crate::ssh::SshSpec;
use crate::term::TerminalPane;
use crate::theme::Theme;
use crate::tools::Tool;
use crate::tunnel::{TunnelManager, TunnelStore};
use crate::update::UpdateInfo;
use crate::util;

use self::forms::SessionFormCache;

/// Automatically lock an unlocked password vault after this much user inactivity.
const VAULT_IDLE_LOCK_AFTER: Duration = Duration::from_secs(15 * 60);

fn vault_idle_expired(unlocked: bool, idle_for: Duration) -> bool {
    unlocked && idle_for >= VAULT_IDLE_LOCK_AFTER
}

// ---------------------------------------------------------------------------
// Snippets
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Snippet {
    pub id: String,
    pub name: String,
    pub command: String,
    pub send_enter: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct SnippetFile {
    #[serde(default)]
    snippet: Vec<Snippet>,
}

#[derive(Clone, Debug, Default)]
pub struct SnippetStore {
    pub snippets: Vec<Snippet>,
}

impl SnippetStore {
    pub fn path() -> PathBuf {
        util::config_dir().join("snippets.toml")
    }

    pub fn load() -> Self {
        let store = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| toml::from_str::<SnippetFile>(&s).ok())
            .map(|f| Self {
                snippets: f.snippet,
            })
            .unwrap_or_default();
        store
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let file = SnippetFile {
            snippet: self.snippets.clone(),
        };
        let s = toml::to_string_pretty(&file)?;
        util::write_secure(&Self::path(), s.as_bytes())?;
        Ok(())
    }

    pub fn upsert(&mut self, mut s: Snippet) -> anyhow::Result<String> {
        if s.id.is_empty() {
            s.id = util::random_id();
        }
        let id = s.id.clone();
        if let Some(existing) = self.snippets.iter_mut().find(|x| x.id == s.id) {
            *existing = s;
        } else {
            self.snippets.push(s);
        }
        self.save()?;
        Ok(id)
    }

    pub fn get(&self, id: &str) -> Option<&Snippet> {
        self.snippets.iter().find(|s| s.id == id)
    }
}

// ---------------------------------------------------------------------------
// Tabs, focus, files, jobs
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    Local,
    Ssh,
    Tool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Sidebar,
    Terminal,
    Files,
    Transfers,
}

pub struct Tab {
    pub id: usize,
    pub title: String,
    pub kind: TabKind,
    pub pane: TerminalPane,
    pub session_id: Option<String>,
    pub ssh: Option<SshSpec>,
    /// argv used for non-SSH tabs (shell or tool) so they can be re-run.
    pub argv: Vec<String>,
    pub cwd: Option<String>,
    pub logging: bool,
    pub custom_title: bool,
    pub bell: bool,
    pub created: Instant,
    pub stats: Option<crate::stats::StatsSnapshot>,
    pub stats_rx: Option<Receiver<Result<crate::stats::SystemStats, String>>>,
    pub stats_last_poll: Option<Instant>,
}

impl Tab {
    /// Title shown in the tab bar, pane headers and file panel.
    ///
    /// SSH/SFTP tabs show only the server IP/host (plus a non-default port) —
    /// never the username, which stays in the session edit form and is still
    /// used for the connection. A tab the user explicitly renamed keeps the
    /// custom title.
    pub fn display_title(&self) -> String {
        if self.custom_title {
            return self.title.clone();
        }
        if let Some(spec) = &self.ssh {
            let host = crate::session::host_only_display(&spec.host);
            if !host.is_empty() {
                let port = spec.effective_port();
                return if port == 22 {
                    host
                } else if host.contains(':') {
                    format!("[{}]:{}", host, port)
                } else {
                    format!("{}:{}", host, port)
                };
            }
        }
        self.title.clone()
    }
}

#[derive(Clone)]
pub enum BrowserBackend {
    Sftp(SshSpec),
    S3(S3Spec),
}

pub struct FileBrowser {
    /// Browser owner tab id. S3 browsers are global and use id 0.
    pub tab_id: usize,
    pub label: String,
    pub backend: BrowserBackend,
    pub cwd: String,
    pub entries: Vec<FileEntry>,
    pub selected: usize,
    pub scroll: usize,
    pub show_hidden: bool,
    pub loading: bool,
    pub initialized: bool,
    pub error: Option<String>,
    pub pending_path: Option<String>,
    pub rx: Option<Receiver<Result<(String, Vec<FileEntry>), String>>>,
}

impl FileBrowser {
    pub fn new_sftp(tab_id: usize, spec: SshSpec, label: String) -> Self {
        Self {
            tab_id,
            label,
            backend: BrowserBackend::Sftp(spec),
            cwd: String::new(),
            entries: Vec::new(),
            selected: 0,
            scroll: 0,
            show_hidden: false,
            loading: false,
            initialized: false,
            error: None,
            pending_path: None,
            rx: None,
        }
    }

    pub fn new_s3(label: String, spec: S3Spec, start_path: String) -> Self {
        Self {
            tab_id: 0,
            label,
            backend: BrowserBackend::S3(spec),
            cwd: crate::s3::normalize_path(&start_path),
            entries: Vec::new(),
            selected: 0,
            scroll: 0,
            show_hidden: false,
            loading: false,
            initialized: false,
            error: None,
            pending_path: None,
            rx: None,
        }
    }

    pub fn is_s3(&self) -> bool {
        matches!(self.backend, BrowserBackend::S3(_))
    }

    pub fn visible(&self) -> Vec<&FileEntry> {
        self.entries
            .iter()
            .filter(|e| self.show_hidden || !e.name.starts_with('.'))
            .collect()
    }

    /// Row 0 is always ".."; entries follow.
    pub fn rows_len(&self) -> usize {
        1 + self.visible().len()
    }

    pub fn selected_entry(&self) -> Option<&FileEntry> {
        if self.selected == 0 {
            None
        } else {
            self.visible().get(self.selected - 1).copied()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobState {
    Running,
    Done(String),
    Failed(String),
    Cancelled,
}

pub struct Job {
    pub id: u64,
    pub label: String,
    pub kind: TransferKind,
    pub state: JobState,
    pub cancelling: bool,
    pub rx: Option<Receiver<Result<TransferOutcome, String>>>,
    pub progress: TransferProgress,
    pub progress_rx: Option<Receiver<TransferProgress>>,
    pub cancel: Arc<AtomicBool>,
    pub started: Instant,
    pub finished: Option<Instant>,
    pub tab_id: usize,
}

// ---------------------------------------------------------------------------
// Modals, forms, palette
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Field {
    pub label: String,
    pub value: Vec<char>,
    pub cursor: usize,
    pub secret: bool,
    pub choices: Option<Vec<String>>,
    pub placeholder: String,
}

impl Field {
    pub fn text(label: &str, value: &str, placeholder: &str) -> Self {
        let value: Vec<char> = value.chars().collect();
        let cursor = value.len();
        Self {
            label: label.to_string(),
            value,
            cursor,
            secret: false,
            choices: None,
            placeholder: placeholder.to_string(),
        }
    }

    pub fn secret(label: &str, value: &str, placeholder: &str) -> Self {
        let mut f = Self::text(label, value, placeholder);
        f.secret = true;
        f
    }

    pub fn choice(label: &str, choices: &[&str], current: &str) -> Self {
        let choices: Vec<String> = choices.iter().map(|s| s.to_string()).collect();
        let current = if choices.iter().any(|c| c == current) {
            current.to_string()
        } else {
            choices.first().cloned().unwrap_or_default()
        };
        let value: Vec<char> = current.chars().collect();
        let cursor = value.len();
        Self {
            label: label.to_string(),
            value,
            cursor,
            secret: false,
            choices: Some(choices),
            placeholder: String::new(),
        }
    }

    pub fn value_string(&self) -> String {
        self.value.iter().collect()
    }

    pub fn is_choice(&self) -> bool {
        self.choices.is_some()
    }

    pub fn choice_index(&self) -> Option<usize> {
        let v = self.value_string();
        self.choices.as_ref().and_then(|c| c.iter().position(|x| *x == v))
    }

    pub fn cycle(&mut self, delta: i32) {
        let Some(choices) = &self.choices else { return };
        if choices.is_empty() {
            return;
        }
        let cur = self.choice_index().unwrap_or(0) as i32;
        let n = choices.len() as i32;
        let next = ((cur + delta) % n + n) % n;
        self.value = choices[next as usize].chars().collect();
        self.cursor = self.value.len();
    }

    pub fn insert(&mut self, c: char) {
        if self.choices.is_some() {
            return;
        }
        let pos = self.cursor.min(self.value.len());
        self.value.insert(pos, c);
        self.cursor = pos + 1;
    }

    pub fn backspace(&mut self) {
        if self.choices.is_some() || self.cursor == 0 {
            return;
        }
        let pos = self.cursor.min(self.value.len());
        if pos > 0 {
            self.value.remove(pos - 1);
            self.cursor = pos - 1;
        }
    }

    pub fn delete(&mut self) {
        if self.choices.is_some() {
            return;
        }
        if self.cursor < self.value.len() {
            self.value.remove(self.cursor);
        }
    }

    pub fn clear(&mut self) {
        if self.choices.is_some() {
            return;
        }
        self.value.clear();
        self.cursor = 0;
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.value.len();
    }
}

#[derive(Clone, Debug)]
pub enum FormKind {
    Session { id: Option<String>, cache: SessionFormCache },
    QuickConnect,
    RdpPassword { session: Box<Session> },
    S3Secret { session: Box<Session> },
    Tunnel { id: Option<String> },
    Tool(Tool),
    VaultUnlock,
    VaultCreate,
    VaultChange,
    SftpMkdir { tab_id: usize, remote_dir: String },
    SftpRename { tab_id: usize, remote_dir: String, old: String },
    SftpUpload { tab_id: usize, remote_dir: String },
    SftpDownload {
        tab_id: usize,
        remote_path: String,
        name: String,
        is_dir: bool,
        is_link: bool,
        size: u64,
    },
    Snippet { id: Option<String> },
    RenameTab { tab_id: usize },
}

impl FormKind {
    pub fn submit_label(&self) -> &'static str {
        match self {
            FormKind::Session { .. } => "Save",
            FormKind::QuickConnect => "Connect",
            FormKind::RdpPassword { .. } => "Connect",
            FormKind::S3Secret { .. } => "Open",
            FormKind::Tunnel { .. } => "Save & start",
            FormKind::Tool(_) => "Run",
            FormKind::VaultUnlock => "Unlock",
            FormKind::VaultCreate => "Create vault",
            FormKind::VaultChange => "Change password",
            FormKind::SftpMkdir { .. } => "Create",
            FormKind::SftpRename { .. } => "Rename",
            FormKind::SftpUpload { .. } => "Upload",
            FormKind::SftpDownload { .. } => "Download",
            FormKind::Snippet { .. } => "Save",
            FormKind::RenameTab { .. } => "Rename",
        }
    }
}

#[derive(Clone, Debug)]
pub struct FormState {
    pub title: String,
    pub kind: FormKind,
    pub fields: Vec<Field>,
    pub focus: usize,
    pub scroll: usize,
    pub error: Option<String>,
    pub help: String,
}

impl FormState {
    pub fn new(title: &str, kind: FormKind, fields: Vec<Field>, help: &str) -> Self {
        Self {
            title: title.to_string(),
            kind,
            fields,
            focus: 0,
            scroll: 0,
            error: None,
            help: help.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum ConfirmAction {
    Quit,
    CloseTab(usize),
    CloseWorkspace(usize),
    DeleteSession(String),
    DeleteTunnel(String),
    DeleteFile {
        tab_id: usize,
        dir: String,
        name: String,
        is_dir: bool,
    },
}

#[derive(Clone, Debug)]
pub struct Confirm {
    pub title: String,
    pub body: String,
    pub action: ConfirmAction,
}

#[derive(Clone, Debug)]
pub enum Modal {
    None,
    Help,
    Form(FormState),
    Tunnels,
    Confirm(Confirm),
    Update(UpdateInfo),
    Message { title: String, body: String, error: bool },
}

#[derive(Clone, Debug)]
pub enum Pending {
    SaveSession {
        session: Session,
        password: String,
        open: bool,
    },
    OpenSession {
        session: Session,
    },
    DeleteSession {
        id: String,
    },
}

#[derive(Clone, Debug)]
pub struct PaletteItem {
    pub label: String,
    pub hint: String,
    pub category: String,
    pub detail: String,
    pub action: Action,
}

#[derive(Clone, Debug, Default)]
pub struct Palette {
    pub open: bool,
    pub query: Vec<char>,
    pub cursor: usize,
    pub sel: usize,
    pub items: Vec<PaletteItem>,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub error: bool,
    pub at: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hit {
    WorkspaceTab(usize),
    WorkspaceClose(usize),
    PaneFocus(usize),
    PaneClose(usize),
    SplitDivider(usize),
    TabNew,
    SidebarBlank,
    SidebarGroup(String),
    SidebarSession(String),
    SidebarNew,
    SidebarImport,
    SidebarFilter,
    FileRow(usize),
    FileBtn(FileBtn),
    MenuTop(usize),
    MenuItem(usize, usize),
    PaletteItem(usize),
    FormSubmit,
    FormCancel,
    FormField(usize),
    FormChoicePrev(usize),
    FormChoiceNext(usize),
    TunnelRow(String),
    TunnelDelete(String),
    TunnelNew,
    TunnelClose,
    ModalButton(usize),
    TransferOpen,
    TransferPanel,
    TransferClose,
    TransferCancel(u64),
    TransferRow(usize),
    VaultBadge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileBtn {
    Up,
    Refresh,
    Hidden,
    Upload,
    Download,
    NewDir,
    Rename,
    Delete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drag {
    Select,
    AppMouse,
    ModalSelect,
}

/// Anchor/focus cells for selecting text inside a Message modal. Both
/// endpoints are inclusive character indices within their wrapped lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextSelection {
    pub anchor_line: usize,
    pub anchor_col: usize,
    pub focus_line: usize,
    pub focus_col: usize,
}

impl TextSelection {
    pub fn ordered(&self) -> ((usize, usize), (usize, usize)) {
        let a = (self.anchor_line, self.anchor_col);
        let b = (self.focus_line, self.focus_col);
        if a <= b { (a, b) } else { (b, a) }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor_line == self.focus_line && self.anchor_col == self.focus_col
    }
}

/// Layout and selection state for selectable Message modal text.
#[derive(Clone, Debug, Default)]
pub struct ModalTextState {
    pub lines: Vec<String>,
    pub rect: Rect,
    pub selection: Option<TextSelection>,
}

impl ModalTextState {
    pub fn reset(&mut self) {
        self.lines.clear();
        self.rect = Rect::default();
        self.selection = None;
    }
}

/// Extract selected modal text. Selection endpoints are inclusive cells, so
/// dragging from the first to the last character of an address selects the
/// whole address.
pub fn selected_text(lines: &[String], sel: TextSelection) -> String {
    let ((start_line, start_col), (end_line, end_col)) = sel.ordered();
    let mut out = String::new();
    for line_idx in start_line..=end_line {
        let Some(line) = lines.get(line_idx) else {
            break;
        };
        let chars: Vec<char> = line.chars().collect();
        if !chars.is_empty() {
            let from = if line_idx == start_line {
                start_col.min(chars.len() - 1)
            } else {
                0
            };
            let to = if line_idx == end_line {
                end_col.min(chars.len() - 1)
            } else {
                chars.len() - 1
            };
            if from <= to {
                out.extend(&chars[from..=to]);
            }
        }
        if line_idx != end_line {
            out.push('\n');
        }
    }
    out
}

/// Last terminal click used to detect double/triple clicks at the same cell.
#[derive(Clone, Copy, Debug)]
pub struct TerminalClick {
    pub at: Instant,
    pub row: u16,
    pub col: u16,
    pub count: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SidebarRow {
    Group(String),
    Session(String),
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

pub struct App {
    pub cfg: Config,
    pub theme: Theme,
    pub keymap: Keymap,
    pub sessions: SessionStore,
    pub tunnels: TunnelStore,
    pub tunnel_mgr: TunnelManager,
    pub snippets: SnippetStore,
    pub vault: VaultState,
    pub pending: Option<Pending>,

    pub tabs: Vec<Tab>,
    pub active: usize,
    pub next_tab_id: usize,
    pub workspaces: Vec<Workspace>,
    pub active_workspace: usize,
    pub next_workspace_id: usize,
    pub next_split_id: usize,
    pub focus: Focus,
    pub multi_exec: bool,
    pub leader_pending: bool,

    pub sidebar_visible: bool,
    pub collapsed_groups: BTreeSet<String>,
    pub selected_group: Option<String>,
    pub selected_session: Option<String>,
    pub sidebar_scroll: usize,
    pub sidebar_filter: String,
    pub filter_editing: bool,

    pub files_open: bool,
    pub files: Option<FileBrowser>,
    pub jobs: Vec<Job>,
    pub next_job_id: u64,
    pub transfers_open: bool,
    pub transfers_return_focus: Option<Focus>,

    pub modal: Modal,
    pub modal_text: ModalTextState,
    pub palette: Palette,
    pub menu_open: Option<usize>,
    pub menu_sel: usize,
    pub tunnel_sel: usize,
    pub transfer_sel: usize,

    pub toast: Option<Toast>,
    pub hits: Vec<(Rect, Hit)>,
    pub overlay_hit_start: usize,
    pub cursor_override: Option<(u16, u16)>,
    pub drag: Option<Drag>,
    pub drag_pointer: Option<(u16, u16)>,
    pub drag_auto_scroll_at: Option<Instant>,
    pub tab_drag: Option<TabDrag>,
    pub drop_preview: Option<DropPreview>,
    pub split_drag: Option<usize>,
    pub pane_geoms: Vec<PaneGeom>,
    pub split_geoms: Vec<SplitGeom>,
    pub workspace_content_rect: Rect,
    pub files_list_rect: Rect,
    pub sidebar_list_rect: Rect,
    pub last_click: Option<(Instant, Hit)>,
    pub last_terminal_click: Option<TerminalClick>,
    pub should_quit: bool,
    pub terminal_size: (u16, u16),
    pub started: Instant,
    pub last_activity: Instant,
    pub matrix_rain: Option<MatrixRain>,
    pub update_rx: Option<Receiver<Result<Option<UpdateInfo>, String>>>,
    pub pending_update: Option<UpdateInfo>,
}

impl App {
    pub fn new(initial_cwd: Option<String>, initial_ssh: Option<String>) -> Result<Self> {
        let cfg = Config::load();
        let theme = Theme::by_name(&cfg.theme);
        let keymap = Keymap::from_config(&cfg);
        let sessions = SessionStore::load();
        let collapsed_groups: BTreeSet<String> = cfg.collapsed_groups.iter().cloned().collect();
        let tunnels = TunnelStore::load();
        let snippets = SnippetStore::load();
        let vault = VaultState::detect();
        let sidebar_visible = cfg.sidebar;
        let files_open = cfg.files_panel;

        let mut app = App {
            theme,
            keymap,
            sessions,
            tunnels,
            tunnel_mgr: TunnelManager::default(),
            snippets,
            vault,
            pending: None,
            tabs: Vec::new(),
            active: 0,
            next_tab_id: 1,
            workspaces: Vec::new(),
            active_workspace: 0,
            next_workspace_id: 1,
            next_split_id: 1,
            focus: Focus::Terminal,
            multi_exec: false,
            leader_pending: false,
            sidebar_visible,
            collapsed_groups,
            selected_group: None,
            selected_session: None,
            sidebar_scroll: 0,
            sidebar_filter: String::new(),
            filter_editing: false,
            files_open,
            files: None,
            jobs: Vec::new(),
            next_job_id: 1,
            transfers_open: false,
            transfers_return_focus: None,
            modal: Modal::None,
            modal_text: ModalTextState::default(),
            palette: Palette::default(),
            menu_open: None,
            menu_sel: 0,
            tunnel_sel: 0,
            transfer_sel: 0,
            toast: None,
            hits: Vec::new(),
            overlay_hit_start: 0,
            cursor_override: None,
            drag: None,
            drag_pointer: None,
            drag_auto_scroll_at: None,
            tab_drag: None,
            drop_preview: None,
            split_drag: None,
            pane_geoms: Vec::new(),
            split_geoms: Vec::new(),
            workspace_content_rect: Rect::default(),
            files_list_rect: Rect::default(),
            sidebar_list_rect: Rect::default(),
            last_click: None,
            last_terminal_click: None,
            should_quit: false,
            terminal_size: (0, 0),
            started: Instant::now(),
            last_activity: Instant::now(),
            matrix_rain: None,
            update_rx: None,
            pending_update: None,
            cfg,
        };

        // Sidebar selection starts on the first session.
        app.ensure_sidebar_selection();

        if let Some(target) = initial_ssh {
            app.quick_connect_target(&target);
        } else {
            app.open_local_tab(initial_cwd.as_deref());
        }

        app.auto_start_tunnels();
        Ok(app)
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        let i = self.active;
        self.tabs.get_mut(i)
    }

    pub fn active_pane_mut(&mut self) -> Option<&mut TerminalPane> {
        self.tabs.get_mut(self.active).map(|t| &mut t.pane)
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            error,
            at: Instant::now(),
        });
    }

    pub fn toast_info(&mut self, text: impl Into<String>) {
        self.toast(text, false);
    }

    pub fn toast_err(&mut self, text: impl Into<String>) {
        self.toast(text, true);
    }

    pub fn message(&mut self, title: &str, body: impl Into<String>, error: bool) {
        self.modal_text.reset();
        self.modal = Modal::Message {
            title: title.to_string(),
            body: body.into(),
            error,
        };
    }

    pub fn error_box(&mut self, title: &str, body: impl Into<String>) {
        self.message(title, body, true);
    }

    pub fn log_dir(&self) -> PathBuf {
        self.cfg.log_dir()
    }

    // ---- sidebar helpers (shared with ui) ---------------------------------

    pub fn sidebar_model(&self) -> Vec<SidebarRow> {
        sidebar_rows_for(&self.sessions, &self.collapsed_groups, &self.sidebar_filter)
    }

    pub fn sidebar_session_ids(&self) -> Vec<String> {
        self.sidebar_model()
            .into_iter()
            .filter_map(|r| match r {
                SidebarRow::Session(id) => Some(id),
                _ => None,
            })
            .collect()
    }

    pub fn ensure_sidebar_selection(&mut self) {
        let rows = self.sidebar_model();
        let group_valid = self
            .selected_group
            .as_ref()
            .map(|g| rows.iter().any(|r| matches!(r, SidebarRow::Group(name) if name == g)))
            .unwrap_or(false);
        let session_valid = self
            .selected_session
            .as_ref()
            .map(|id| rows.iter().any(|r| matches!(r, SidebarRow::Session(sid) if sid == id)))
            .unwrap_or(false);
        if group_valid {
            self.selected_session = None;
            return;
        }
        if session_valid {
            self.selected_group = None;
            return;
        }
        self.selected_group = None;
        self.selected_session = None;
        // Prefer the first visible session (same as before); if every folder
        // is collapsed, select the first folder so keyboard navigation works.
        for row in &rows {
            if let SidebarRow::Session(id) = row {
                self.selected_session = Some(id.clone());
                return;
            }
        }
        if let Some(SidebarRow::Group(group)) = rows.first() {
            self.selected_group = Some(group.clone());
        }
    }

    pub fn selected_sidebar_row(&self) -> Option<SidebarRow> {
        if let Some(group) = &self.selected_group {
            Some(SidebarRow::Group(group.clone()))
        } else {
            self.selected_session
                .as_ref()
                .map(|id| SidebarRow::Session(id.clone()))
        }
    }

    pub fn selected_session(&self) -> Option<&Session> {
        self.selected_session
            .as_ref()
            .and_then(|id| self.sessions.get(id))
    }

    pub fn select_session_by_id(&mut self, id: &str) {
        if let Some(group) = self.sessions.get(id).map(|s| s.group.clone()) {
            if !group.is_empty() {
                self.collapsed_groups.remove(&group);
            }
            self.selected_group = None;
            self.selected_session = Some(id.to_string());
            self.ensure_sidebar_visible();
        }
    }

    pub fn select_group(&mut self, group: &str) {
        if self.sessions.sessions.iter().any(|s| s.group == group) {
            self.selected_group = Some(group.to_string());
            self.selected_session = None;
            self.ensure_sidebar_visible();
        }
    }

    pub fn toggle_group(&mut self, group: &str) {
        if self.collapsed_groups.remove(group) {
            // Folder expanded; keep the selected folder or session.
        } else {
            self.collapsed_groups.insert(group.to_string());
            let selected_inside = self
                .selected_session
                .as_ref()
                .and_then(|id| self.sessions.get(id))
                .map(|s| s.group == group)
                .unwrap_or(false);
            if selected_inside {
                self.selected_group = Some(group.to_string());
                self.selected_session = None;
            }
        }
        self.ensure_sidebar_selection();
    }

    /// Adjust sidebar_scroll so the selected session is inside the visible window.
    /// The exact visible height is only known at draw time, so this is a coarse
    /// estimate refined by the sidebar renderer.
    pub fn ensure_sidebar_visible(&mut self) {
        // Renderer performs the final clamp; nothing to do here without a height.
    }

    // ---- terminal helpers -------------------------------------------------

    pub fn pane_rows_cols_for(&self, _tab: &Tab) -> (u16, u16) {
        (30, 100)
    }

    pub fn add_tab(
        &mut self,
        title: String,
        kind: TabKind,
        pane: TerminalPane,
        argv: Vec<String>,
        cwd: Option<String>,
        session_id: Option<String>,
        ssh: Option<SshSpec>,
    ) -> usize {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        self.tabs.push(Tab {
            id,
            title,
            kind,
            pane,
            session_id,
            ssh,
            argv,
            cwd,
            logging: false,
            custom_title: false,
            bell: false,
            created: Instant::now(),
            stats: None,
            stats_rx: None,
            stats_last_poll: None,
        });
        let workspace_id = self.next_workspace_id;
        self.next_workspace_id = self.next_workspace_id.saturating_add(1);
        self.workspaces.push(Workspace::new(workspace_id, id));
        self.active_workspace = self.workspaces.len() - 1;
        self.active = self.tabs.len() - 1;
        self.focus = Focus::Terminal;
        self.ensure_files_for_active();
        id
    }

    pub fn tab_index_by_id(&self, id: usize) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    pub fn select_tab_index(&mut self, idx: usize) {
        if idx < self.tabs.len() {
            self.active = idx;
            if let Some(ws_idx) = self.workspace_index_for_tab(self.tabs[idx].id) {
                self.active_workspace = ws_idx;
                self.workspaces[ws_idx].focused = self.tabs[idx].id;
            }
            let s3_browser = self.files.as_ref().map(|f| f.is_s3()).unwrap_or(false);
            if self.focus == Focus::Files && self.tabs[idx].ssh.is_none() && !s3_browser {
                self.focus = Focus::Terminal;
            }
            self.ensure_files_for_active();
        } else if self.focus == Focus::Files {
            self.focus = Focus::Terminal;
        }
    }

    pub fn select_tab_n(&mut self, n: usize) {
        if n >= 1 && n <= self.workspaces.len() {
            self.select_workspace_index(n - 1);
        }
    }

    pub fn next_tab(&mut self) {
        if self.workspaces.is_empty() {
            return;
        }
        let idx = (self.active_workspace + 1) % self.workspaces.len();
        self.select_workspace_index(idx);
    }

    pub fn prev_tab(&mut self) {
        if self.workspaces.is_empty() {
            return;
        }
        let idx = if self.active_workspace == 0 {
            self.workspaces.len() - 1
        } else {
            self.active_workspace - 1
        };
        self.select_workspace_index(idx);
    }

    pub fn focus_next(&mut self) {
        let mut order = vec![Focus::Terminal];
        if self.sidebar_visible {
            order.push(Focus::Sidebar);
        }
        if self.files.is_some() {
            order.push(Focus::Files);
        }
        if self.transfers_open {
            order.push(Focus::Transfers);
        }
        let cur = order.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = order[(cur + 1) % order.len()];
    }

    pub fn normalize_focus(&mut self) {
        match self.focus {
            Focus::Sidebar if !self.sidebar_visible => self.focus = Focus::Terminal,
            Focus::Files if self.files.is_none() => self.focus = Focus::Terminal,
            Focus::Transfers if !self.transfers_open => {
                self.focus = if self.files.is_some() {
                    Focus::Files
                } else {
                    Focus::Terminal
                };
            }
            _ => {}
        }
    }

    /// Send bytes to the active terminal, or to every session tab when
    /// multi-exec is enabled.
    pub fn send_bytes(&mut self, data: &[u8]) {
        if self.multi_exec {
            let mut count = 0;
            for tab in self.tabs.iter_mut() {
                if tab.kind != TabKind::Tool && tab.pane.is_alive() {
                    tab.pane.write_input(data);
                    tab.pane.scroll_to_bottom();
                    count += 1;
                }
            }
            if count == 0 {
                self.toast_err("Multi-exec is on but there are no live session tabs");
            }
        } else if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.pane.write_input(data);
            tab.pane.scroll_to_bottom();
        }
    }

    pub fn broadcast_count(&self) -> usize {
        self.tabs
            .iter()
            .filter(|t| t.kind != TabKind::Tool && t.pane.is_alive())
            .count()
    }

    fn update_idle_matrix(&mut self) {
        let now = Instant::now();
        if self.matrix_rain.is_none() && crate::matrix::matrix_rain_due(self.last_activity.elapsed()) {
            self.matrix_rain = Some(MatrixRain::new());
            self.leader_pending = false;
        }
        if let Some(rain) = &mut self.matrix_rain {
            rain.advance(now);
        }
    }

    fn auto_lock_vault_if_idle(&mut self) {
        if vault_idle_expired(self.vault.is_unlocked(), self.last_activity.elapsed()) {
            self.vault = VaultState::Locked;
            self.pending = None;
            self.toast_info("Password vault locked after 15 minutes idle");
        }
    }

    // ---- tick --------------------------------------------------------------

    pub fn tick(&mut self) {
        let mut exits: Vec<(usize, usize, String)> = Vec::new();
        let mut bells = false;
        for tab in self.tabs.iter_mut() {
            tab.pane.drain();
            if tab.pane.bell {
                tab.pane.bell = false;
                tab.bell = true;
                bells = true;
            }
            if let Some(msg) = tab.pane.poll_exit() {
                exits.push((tab.id, tab.id, msg));
            }
        }
        let _ = bells;
        for (tab_id, _, msg) in exits {
            if let Some(idx) = self.tab_index_by_id(tab_id) {
                let title = self.tabs[idx].title.clone();
                let idle = self.tabs[idx].kind != TabKind::Ssh || !self.multi_exec;
                let _ = idle;
                if self.cfg.close_tab_on_exit {
                    self.close_tab_by_id(tab_id);
                } else {
                    self.toast_info(format!("Tab ‘{title}’ {msg}"));
                }
            }
        }
        self.poll_tunnels();
        self.poll_jobs();
        self.poll_files();
        self.poll_stats();
        self.update_idle_matrix();
        self.tick_drag_autoscroll();
        self.poll_update_check();
        self.normalize_focus();
        self.auto_lock_vault_if_idle();
        if !matches!(self.modal, Modal::Message { .. }) {
            self.modal_text.reset();
        }
        if let Some(t) = &self.toast {
            let ttl = if t.error { 8 } else { 5 };
            if t.at.elapsed() > Duration::from_secs(ttl) {
                self.toast = None;
            }
        }
        let keep = if self.transfers_open { 300 } else { 30 };
        self.jobs.retain(|j| j.finished.map(|t| t.elapsed() < Duration::from_secs(keep)).unwrap_or(true));
        if self.jobs.is_empty() {
            self.transfer_sel = 0;
        } else if self.transfer_sel >= self.jobs.len() {
            self.transfer_sel = self.jobs.len() - 1;
        }
    }

    pub fn draw(&mut self, f: &mut ratatui::Frame) {
        crate::ui::draw(self, f);
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.tunnel_mgr.stop_all();
    }
}

// ---------------------------------------------------------------------------
// Terminal setup / event loop
// ---------------------------------------------------------------------------

struct TermGuard;

fn setup_terminal() -> Result<(Terminal<CrosstermBackend<Stdout>>, TermGuard)> {
    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture, EnableBracketedPaste)?;
    // Ask capable terminals for disambiguated key events (Kitty keyboard
    // protocol) so Ctrl+Shift+<key> can be distinguished from Ctrl+<key>.
    // Terminals that do not support it ignore the sequence harmlessly.
    if std::env::var("TERMECT_KEYBOARD_ENHANCEMENT").as_deref() != Ok("0") {
        let _ = execute!(
            stdout,
            PushKeyboardEnhancementFlags(
                KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                    | KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES
            )
        );
    }
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;
    Ok((terminal, TermGuard))
}

fn restore_terminal() {
    let mut stdout = std::io::stdout();
    if std::env::var("TERMECT_KEYBOARD_ENHANCEMENT").as_deref() != Ok("0") {
        let _ = execute!(stdout, PopKeyboardEnhancementFlags);
    }
    let _ = execute!(stdout, DisableBracketedPaste, DisableMouseCapture, LeaveAlternateScreen);
    let _ = disable_raw_mode();
}

impl Drop for TermGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}

pub fn run(initial_cwd: Option<String>, initial_ssh: Option<String>) -> Result<()> {
    let mut app = App::new(initial_cwd, initial_ssh)?;
    app.start_update_check();
    let (mut terminal, _guard) = setup_terminal()?;
    let result = event_loop(&mut app, &mut terminal);
    // Persist UI preferences.
    app.cfg.sidebar = app.sidebar_visible;
    app.cfg.files_panel = app.files_open;
    app.cfg.theme = app.theme.name.to_string();
    app.cfg.collapsed_groups = app.collapsed_groups.iter().cloned().collect();
    let _ = app.cfg.save();
    result
}

fn event_loop(
    app: &mut App,
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
) -> Result<()> {
    loop {
        app.tick();
        terminal.draw(|f| app.draw(f))?;
        if app.should_quit {
            break;
        }
        let timeout = Duration::from_millis(30);
        if event::poll(timeout)? {
            loop {
                match event::read()? {
                    Event::Key(key) => app.handle_key(key),
                    Event::Mouse(mouse) => app.handle_mouse(mouse),
                    Event::Paste(text) => app.handle_paste(&text),
                    Event::Resize(w, h) => {
                        app.terminal_size = (w, h);
                        app.last_activity = Instant::now();
                        app.matrix_rain = None;
                    }
                    _ => {}
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
    }
    Ok(())
}

fn sidebar_rows_for(
    sessions: &SessionStore,
    collapsed_groups: &BTreeSet<String>,
    filter: &str,
) -> Vec<SidebarRow> {
    let filter = filter.trim().to_lowercase();
    let filtering = !filter.is_empty();
    let matches = |s: &Session| -> bool {
        if !filtering {
            return true;
        }
        let hay = format!(
            "{} {} {} {} {}",
            s.name,
            s.group,
            s.host,
            s.user,
            s.kind.label()
        )
        .to_lowercase();
        filter.split_whitespace().all(|tok| hay.contains(tok))
    };
    let mut rows = Vec::new();
    let mut groups = sessions.groups();
    groups.sort();
    for group in &groups {
        let members: Vec<&Session> = sessions
            .sessions
            .iter()
            .filter(|s| &s.group == group && matches(s))
            .collect();
        if members.is_empty() {
            continue;
        }
        rows.push(SidebarRow::Group(group.clone()));
        // While searching, always reveal matches even if the folder was collapsed.
        if filtering || !collapsed_groups.contains(group) {
            for s in members {
                rows.push(SidebarRow::Session(s.id.clone()));
            }
        }
    }
    for s in sessions
        .sessions
        .iter()
        .filter(|s| s.group.is_empty() && matches(s))
    {
        rows.push(SidebarRow::Session(s.id.clone()));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionKind;

    fn session(id: &str, name: &str, group: &str) -> Session {
        Session {
            id: id.into(),
            name: name.into(),
            group: group.into(),
            kind: SessionKind::Local,
            ..Default::default()
        }
    }

    #[test]
    fn vault_auto_locks_after_15_minutes_idle() {
        assert_eq!(VAULT_IDLE_LOCK_AFTER, Duration::from_secs(15 * 60));
        assert!(!vault_idle_expired(true, Duration::from_secs(15 * 60 - 1)));
        assert!(vault_idle_expired(true, Duration::from_secs(15 * 60)));
        assert!(!vault_idle_expired(false, Duration::from_secs(60 * 60)));
    }

    #[test]
    fn extracts_modal_selection_text_in_both_directions() {
        let lines = vec![
            "Donate (Solana): A8qJ".to_string(),
            "second line".to_string(),
        ];
        let forward = TextSelection {
            anchor_line: 0,
            anchor_col: 17,
            focus_line: 0,
            focus_col: 19,
        };
        assert_eq!(selected_text(&lines, forward), "A8q");

        let reversed = TextSelection {
            anchor_line: 1,
            anchor_col: 5,
            focus_line: 0,
            focus_col: 0,
        };
        assert_eq!(selected_text(&lines, reversed), "Donate (Solana): A8qJ\nsecond");
        assert!(TextSelection {
            anchor_line: 0,
            anchor_col: 3,
            focus_line: 0,
            focus_col: 3,
        }
        .is_empty());
    }

    #[test]
    fn sidebar_folders_collapse_expand_and_filter() {
        let store = SessionStore {
            sessions: vec![
                session("a", "alpha", "Lab"),
                session("b", "beta", "Lab"),
                session("c", "gamma", "Prod"),
                session("u", "solo", ""),
            ],
            path: PathBuf::new(),
        };
        let empty = BTreeSet::new();
        assert_eq!(
            sidebar_rows_for(&store, &empty, ""),
            vec![
                SidebarRow::Group("Lab".into()),
                SidebarRow::Session("a".into()),
                SidebarRow::Session("b".into()),
                SidebarRow::Group("Prod".into()),
                SidebarRow::Session("c".into()),
                SidebarRow::Session("u".into()),
            ]
        );

        let mut collapsed = BTreeSet::new();
        collapsed.insert("Lab".into());
        assert_eq!(
            sidebar_rows_for(&store, &collapsed, ""),
            vec![
                SidebarRow::Group("Lab".into()),
                SidebarRow::Group("Prod".into()),
                SidebarRow::Session("c".into()),
                SidebarRow::Session("u".into()),
            ]
        );

        // Filtering reveals matching members of a collapsed folder.
        assert_eq!(
            sidebar_rows_for(&store, &collapsed, "beta"),
            vec![
                SidebarRow::Group("Lab".into()),
                SidebarRow::Session("b".into()),
            ]
        );
    }
}
