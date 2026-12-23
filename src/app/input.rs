use std::time::{Duration, Instant};

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use unicode_width::UnicodeWidthChar;

use crate::input::{chord_from_event, Action};
use crate::menu;
use crate::term::encode_key;
use super::{
    App, Drag, Focus, FormKind, FormState, Hit, Modal, TerminalClick, TextSelection,
};

fn in_rect(r: Rect, col: u16, row: u16) -> bool {
    r.width > 0 && r.height > 0 && col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height
}

const DRAG_AUTOSCROLL_INTERVAL: Duration = Duration::from_millis(25);

/// Map an absolute mouse position to a terminal cell, clamping horizontally
/// and reporting whether the pointer is in the top/bottom auto-scroll zone.
/// Returns (direction, relative_row, relative_col), where direction is -1 for
/// scrolling up (older content), +1 for scrolling down, and 0 for no scroll.
fn drag_target(vp: Rect, col: u16, row: u16) -> (i8, u16, u16) {
    if vp.width == 0 || vp.height == 0 {
        return (0, 0, 0);
    }
    let rel_x = if col < vp.x {
        0
    } else {
        col.saturating_sub(vp.x).min(vp.width - 1)
    };
    let bottom = vp.y + vp.height - 1;
    if row <= vp.y {
        (-1, 0, rel_x)
    } else if row >= bottom {
        (1, vp.height - 1, rel_x)
    } else {
        (0, row - vp.y, rel_x)
    }
}

fn collapsed_copy_shortcut(key: &KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL)
        && !key.modifiers.contains(KeyModifiers::ALT)
        && !key.modifiers.contains(KeyModifiers::SHIFT)
        && matches!(key.code, KeyCode::Char('c'))
}

impl App {
    // ---- key routing -------------------------------------------------------

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }
        self.last_activity = Instant::now();
        if self.matrix_rain.is_some() {
            self.matrix_rain = None;
            return;
        }
        if self.palette.open {
            self.handle_palette_key(key);
            return;
        }
        if self.menu_open.is_some() {
            self.handle_menu_key(key);
            return;
        }
        let tag = match &self.modal {
            Modal::None => 0,
            Modal::Form(_) => 1,
            Modal::Confirm(_) => 2,
            Modal::Tunnels => 3,
            Modal::Help | Modal::Message { .. } => 4,
            Modal::Transfers => 5,
            Modal::Update(_) => 6,
        };
        match tag {
            0 => self.handle_normal_key(key),
            1 => self.handle_form_key(key),
            2 => self.handle_confirm_key(key),
            3 => self.handle_tunnels_key(key),
            5 => self.handle_transfers_key(key),
            6 => self.handle_update_key(key),
            _ => self.handle_info_key(key),
        }
    }

    fn handle_normal_key(&mut self, key: KeyEvent) {
        let chord = chord_from_event(&key);
        if self.leader_pending {
            self.leader_pending = false;
            if let Some(action) = self.keymap.lookup_leader(&chord) {
                self.dispatch(action);
            }
            return;
        }
        if self.keymap.is_leader(&chord) {
            self.leader_pending = true;
            return;
        }
        if let Some(action) = self.keymap.lookup(&chord) {
            self.dispatch(action);
            return;
        }
        // Terminals that do not support keyboard enhancement collapse
        // Ctrl+Shift+C into a plain Ctrl+C (0x03). If the terminal has a
        // selection, treat that collapsed key as Copy so the advertised
        // shortcut still works; clearing the selection lets a following
        // Ctrl+C deliver SIGINT as usual.
        if collapsed_copy_shortcut(&key) && self.copy_selected_text_fallback() {
            return;
        }
        match self.focus {
            Focus::Sidebar => self.handle_sidebar_key(key),
            Focus::Files => self.handle_files_key(key),
            Focus::Terminal => self.forward_key(key),
        }
    }

    fn copy_selected_text_fallback(&mut self) -> bool {
        let Some(text) = self.active_tab_mut().and_then(|t| t.pane.selection_text()) else {
            return false;
        };
        if text.is_empty() {
            return false;
        }
        self.copy_text_to_clipboard(&text);
        if let Some(tab) = self.active_tab_mut() {
            tab.pane.selection_clear();
        }
        true
    }

    fn forward_key(&mut self, key: KeyEvent) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if !tab.pane.is_alive() {
            if key.code == KeyCode::Enter {
                self.reconnect_active();
            }
            return;
        }
        let app_cursor = tab.pane.app_cursor();
        let Some(bytes) = encode_key(&key, app_cursor) else {
            return;
        };
        self.send_bytes(&bytes);
    }

    fn handle_sidebar_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        if self.filter_editing {
            match key.code {
                KeyCode::Esc => {
                    self.filter_editing = false;
                    self.sidebar_filter.clear();
                    self.ensure_sidebar_selection();
                }
                KeyCode::Enter => self.filter_editing = false,
                KeyCode::Up => self.sidebar_move(-1),
                KeyCode::Down => self.sidebar_move(1),
                KeyCode::Backspace => {
                    self.sidebar_filter.pop();
                    self.ensure_sidebar_selection();
                }
                KeyCode::Char('u') if ctrl => {
                    self.sidebar_filter.clear();
                    self.ensure_sidebar_selection();
                }
                KeyCode::Char(c) if !ctrl && !alt => {
                    self.sidebar_filter.push(c);
                    self.ensure_sidebar_selection();
                }
                _ => {}
            }
            return;
        }
        if ctrl || alt {
            return;
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.sidebar_move(-1),
            KeyCode::Down | KeyCode::Char('j') => self.sidebar_move(1),
            KeyCode::Left | KeyCode::Char('h') => self.sidebar_collapse(),
            KeyCode::Right | KeyCode::Char('l') => self.sidebar_expand(),
            KeyCode::Enter => self.dispatch(Action::OpenSelected),
            KeyCode::Char(' ') => {
                if let Some(group) = self.selected_group.clone() {
                    self.toggle_group(&group);
                }
            }
            KeyCode::Char('n') => self.dispatch(Action::NewSession),
            KeyCode::Char('e') => self.dispatch(Action::EditSession),
            KeyCode::Char('d') | KeyCode::Delete => self.dispatch(Action::DeleteSession),
            KeyCode::Char('i') => self.dispatch(Action::ImportSshConfig),
            KeyCode::Char('/') => self.filter_editing = true,
            KeyCode::Esc => {
                if !self.sidebar_filter.is_empty() {
                    self.sidebar_filter.clear();
                    self.ensure_sidebar_selection();
                } else {
                    self.focus = Focus::Terminal;
                }
            }
            KeyCode::Tab => self.focus = Focus::Terminal,
            _ => {}
        }
    }

    fn handle_files_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) || key.modifiers.contains(KeyModifiers::ALT) {
            return;
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.files_move(-1),
            KeyCode::Down | KeyCode::Char('j') => self.files_move(1),
            KeyCode::PageUp => self.files_move(-10),
            KeyCode::PageDown => self.files_move(10),
            KeyCode::Home => self.files_move(-1_000_000),
            KeyCode::End => self.files_move(1_000_000),
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => self.files_activate_selected(),
            KeyCode::Backspace | KeyCode::Left => self.files_parent(),
            KeyCode::Char('u') => self.files_begin_upload(),
            KeyCode::Char('d') => self.files_begin_download(),
            KeyCode::Char('n') => self.files_begin_mkdir(),
            KeyCode::Char('m') => self.files_begin_rename(),
            KeyCode::Char('x') | KeyCode::Delete => self.files_begin_delete(),
            KeyCode::Char('h') => self.files_toggle_hidden(),
            KeyCode::Char('r') => self.files_refresh(),
            KeyCode::Char('t') => self.open_transfers(),
            KeyCode::Esc | KeyCode::Tab => self.focus = Focus::Terminal,
            _ => {}
        }
    }

    pub fn cancel_form(&mut self) {
        let drop_pending = matches!(
            &self.modal,
            Modal::Form(FormState {
                kind: FormKind::VaultUnlock | FormKind::VaultCreate,
                ..
            })
        );
        self.modal = Modal::None;
        if drop_pending {
            self.pending = None;
        }
    }

    fn handle_confirm_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y') => {
                if let Modal::Confirm(c) = std::mem::replace(&mut self.modal, Modal::None) {
                    self.confirm_action(c.action);
                }
            }
            KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Char('q') => {
                self.modal = Modal::None;
            }
            _ => {}
        }
    }

    fn handle_update_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter
            | KeyCode::Char('u')
            | KeyCode::Char('U')
            | KeyCode::Char('y')
            | KeyCode::Char('Y') => {
                if let Modal::Update(info) = std::mem::replace(&mut self.modal, Modal::None) {
                    self.begin_update(info);
                }
            }
            KeyCode::Esc
            | KeyCode::Char('n')
            | KeyCode::Char('N')
            | KeyCode::Char('q')
            | KeyCode::Char('Q') => {
                self.modal = Modal::None;
            }
            _ => {}
        }
    }

    fn handle_info_key(&mut self, key: KeyEvent) {
        let chord = chord_from_event(&key);
        let is_copy = self.keymap.lookup(&chord) == Some(Action::Copy);
        if (is_copy || collapsed_copy_shortcut(&key)) && self.copy_modal_selection() {
            return;
        }
        if matches!(
            key.code,
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') | KeyCode::Char(' ') | KeyCode::Char('?')
        ) {
            self.modal = Modal::None;
            self.modal_text.reset();
        }
    }

    fn handle_transfers_key(&mut self, key: KeyEvent) {
        let n = self.jobs.len();
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.modal = Modal::None,
            KeyCode::Up | KeyCode::Char('k') => {
                if n > 0 {
                    self.transfer_sel = (self.transfer_sel + n - 1) % n;
                }
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                if n > 0 {
                    self.transfer_sel = (self.transfer_sel + 1) % n;
                }
            }
            KeyCode::Char('x') | KeyCode::Char('X') | KeyCode::Delete | KeyCode::Backspace => {
                if let Some(id) = self.jobs.get(self.transfer_sel).map(|j| j.id) {
                    self.cancel_job(id);
                }
            }
            _ => {}
        }
    }

    fn handle_tunnels_key(&mut self, key: KeyEvent) {
        let n = self.tunnels.tunnels.len();
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.modal = Modal::None,
            KeyCode::Up | KeyCode::Char('k') => {
                if n > 0 {
                    self.tunnel_sel = (self.tunnel_sel + n - 1) % n;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if n > 0 {
                    self.tunnel_sel = (self.tunnel_sel + 1) % n;
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(id) = self.tunnels.tunnels.get(self.tunnel_sel).map(|t| t.id.clone()) {
                    self.toggle_tunnel(&id);
                }
            }
            KeyCode::Char('n') => {
                self.modal = Modal::None;
                self.open_tunnel_form(None);
            }
            KeyCode::Char('e') => {
                if let Some(t) = self.tunnels.tunnels.get(self.tunnel_sel).cloned() {
                    self.modal = Modal::None;
                    self.open_tunnel_form(Some(&t));
                }
            }
            KeyCode::Char('d') | KeyCode::Delete | KeyCode::Backspace => {
                if let Some(id) = self.tunnels.tunnels.get(self.tunnel_sel).map(|t| t.id.clone()) {
                    self.request_delete_tunnel(&id);
                }
            }
            _ => {}
        }
    }

    // ---- palette keys ------------------------------------------------------

    fn handle_palette_key(&mut self, key: KeyEvent) {
        let mut execute = false;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        {
            let pal = &mut self.palette;
            let n = pal.items.len();
            match key.code {
                KeyCode::Esc => {
                    pal.open = false;
                    return;
                }
                KeyCode::Enter => execute = true,
                KeyCode::Up => {
                    if n > 0 {
                        pal.sel = (pal.sel + n - 1) % n;
                    }
                }
                KeyCode::Down | KeyCode::Tab => {
                    if n > 0 {
                        pal.sel = (pal.sel + 1) % n;
                    }
                }
                KeyCode::Backspace => {
                    if pal.cursor > 0 && pal.cursor <= pal.query.len() {
                        pal.cursor -= 1;
                        pal.query.remove(pal.cursor);
                    }
                }
                KeyCode::Delete => {
                    if pal.cursor < pal.query.len() {
                        pal.query.remove(pal.cursor);
                    }
                }
                KeyCode::Left => pal.cursor = pal.cursor.saturating_sub(1),
                KeyCode::Right => pal.cursor = (pal.cursor + 1).min(pal.query.len()),
                KeyCode::Home => pal.cursor = 0,
                KeyCode::End => pal.cursor = pal.query.len(),
                KeyCode::Char(c) if ctrl => match c.to_ascii_lowercase() {
                    'u' => {
                        pal.query.clear();
                        pal.cursor = 0;
                    }
                    'n' => {
                        if n > 0 {
                            pal.sel = (pal.sel + 1) % n;
                        }
                    }
                    'p' => {
                        if n > 0 {
                            pal.sel = (pal.sel + n - 1) % n;
                        }
                    }
                    'w' => {
                        while pal.cursor > 0 && pal.query.get(pal.cursor - 1).map(|c| c.is_whitespace()).unwrap_or(false) {
                            pal.cursor -= 1;
                            pal.query.remove(pal.cursor);
                        }
                        while pal.cursor > 0 && pal.query.get(pal.cursor - 1).map(|c| !c.is_whitespace()).unwrap_or(false) {
                            pal.cursor -= 1;
                            pal.query.remove(pal.cursor);
                        }
                    }
                    _ => return,
                },
                KeyCode::Char(c) if !alt => {
                    let pos = pal.cursor.min(pal.query.len());
                    pal.query.insert(pos, c);
                    pal.cursor = pos + 1;
                }
                _ => return,
            }
        }
        // Rebuild after both edits and selection changes (items may have changed).
        if execute {
            self.execute_palette_selection();
        } else {
            self.rebuild_palette();
        }
    }

    // ---- menu keys ---------------------------------------------------------

    fn handle_menu_key(&mut self, key: KeyEvent) {
        let Some(mi) = self.menu_open else { return };
        let menus = menu::menus_for(self.vault.is_unlocked());
        if mi >= menus.len() {
            self.menu_open = None;
            return;
        }
        match key.code {
            KeyCode::Esc | KeyCode::F(9) => self.menu_open = None,
            KeyCode::Left => {
                let next = menu::step_menu(&menus, mi, -1);
                self.menu_open = Some(next);
                self.menu_sel = menu::first_selectable(&menus[next].items);
            }
            KeyCode::Right => {
                let next = menu::step_menu(&menus, mi, 1);
                self.menu_open = Some(next);
                self.menu_sel = menu::first_selectable(&menus[next].items);
            }
            KeyCode::Up => {
                self.menu_sel = menu::step_selectable(&menus[mi].items, self.menu_sel, -1);
            }
            KeyCode::Down => {
                self.menu_sel = menu::step_selectable(&menus[mi].items, self.menu_sel, 1);
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let action = menus[mi].items.get(self.menu_sel).and_then(|it| it.action.clone());
                self.menu_open = None;
                if let Some(a) = action {
                    self.dispatch(a);
                }
            }
            _ => {}
        }
    }

    // ---- paste -------------------------------------------------------------

    pub fn handle_paste(&mut self, text: &str) {
        self.last_activity = Instant::now();
        if self.matrix_rain.is_some() {
            self.matrix_rain = None;
            return;
        }
        if self.palette.open {
            let clean: String = text.chars().filter(|c| !c.is_control()).collect();
            let pos = self.palette.cursor.min(self.palette.query.len());
            for (i, c) in clean.chars().enumerate() {
                self.palette.query.insert(pos + i, c);
            }
            self.palette.cursor = pos + clean.chars().count();
            self.rebuild_palette();
            return;
        }
        if self.menu_open.is_some() || !matches!(self.modal, Modal::None) {
            if let Modal::Form(form) = &mut self.modal {
                let single: String = text
                    .chars()
                    .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
                    .filter(|c| !c.is_control())
                    .collect();
                if let Some(f) = form.fields.get_mut(form.focus) {
                    if !f.is_choice() {
                        for c in single.chars() {
                            f.insert(c);
                        }
                    }
                }
            }
            return;
        }
        if self.focus == Focus::Sidebar && self.filter_editing {
            let clean: String = text.chars().filter(|c| !c.is_control()).collect();
            self.sidebar_filter.push_str(&clean);
            self.ensure_sidebar_selection();
            return;
        }
        if self.focus != Focus::Terminal {
            return;
        }
        if self.tabs.is_empty() {
            return;
        }
        if self.multi_exec {
            for tab in self.tabs.iter_mut() {
                if tab.kind != super::TabKind::Tool && tab.pane.is_alive() {
                    tab.pane.paste(text);
                    tab.pane.scroll_to_bottom();
                }
            }
        } else if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.pane.paste(text);
            tab.pane.scroll_to_bottom();
        }
    }

    // ---- mouse -------------------------------------------------------------

    fn hit_index(&self, col: u16, row: u16) -> Option<usize> {
        self.hits
            .iter()
            .rposition(|(r, _)| in_rect(*r, col, row))
    }

    pub fn handle_mouse(&mut self, m: MouseEvent) {
        self.last_activity = Instant::now();
        if self.matrix_rain.is_some() {
            self.matrix_rain = None;
            return;
        }
        let col = m.column;
        let row = m.row;
        let shift = m.modifiers.contains(KeyModifiers::SHIFT);
        match m.kind {
            MouseEventKind::ScrollUp => {
                self.handle_wheel(&m, true, shift);
                return;
            }
            MouseEventKind::ScrollDown => {
                self.handle_wheel(&m, false, shift);
                return;
            }
            _ => {}
        }
        let overlay = self.palette.open || !matches!(self.modal, Modal::None);
        match m.kind {
            MouseEventKind::Down(btn) => {
                // The palette/modal keep their existing overlay behavior:
                // only hits registered by the overlay itself are clickable.
                if self.palette.open {
                    if let Some(idx) = self.hit_index(col, row) {
                        if idx >= self.overlay_hit_start {
                            let hit = self.hits[idx].1.clone();
                            self.on_click(hit, btn, &m);
                        }
                    }
                    return;
                }
                // A click anywhere while a navbar menu is open is consumed by
                // the menu layer: menu items run, another top-level menu
                // switches, and anything else closes the menu.
                if self.menu_open.is_some() {
                    self.handle_menu_mouse(btn, col, row, &m);
                    return;
                }
                if let Some(idx) = self.hit_index(col, row) {
                    if overlay && idx < self.overlay_hit_start {
                        return;
                    }
                    let hit = self.hits[idx].1.clone();
                    self.on_click(hit, btn, &m);
                    return;
                }
                if overlay {
                    if btn == MouseButton::Left
                        && matches!(self.modal, Modal::Message { .. })
                        && self.begin_modal_selection(col, row)
                    {
                        return;
                    }
                    return;
                }
                self.terminal_mouse_down(col, row, &m);
            }
            MouseEventKind::Drag(_) => {
                if self.tab_drag.is_some() {
                    self.update_tab_drag(col, row);
                    return;
                }
                if self.split_drag.is_some() {
                    self.update_split_drag(col, row);
                    return;
                }
                if self.drag == Some(Drag::ModalSelect) {
                    if matches!(m.kind, MouseEventKind::Drag(MouseButton::Left)) {
                        self.update_modal_selection(col, row);
                    }
                    return;
                }
                if overlay || self.menu_open.is_some() {
                    return;
                }
                self.terminal_mouse_drag(col, row, &m);
            }
            MouseEventKind::Up(_) => {
                if self.tab_drag.is_some() {
                    self.finish_tab_drag(col, row);
                    return;
                }
                if self.split_drag.is_some() {
                    self.finish_split_drag();
                    return;
                }
                if self.drag == Some(Drag::ModalSelect) {
                    self.drag = None;
                    if let Some(sel) = self.modal_text.selection {
                        if !sel.is_empty() {
                            self.copy_modal_selection();
                        }
                    }
                    return;
                }
                if overlay || self.menu_open.is_some() {
                    return;
                }
                self.terminal_mouse_up(&m);
            }
            MouseEventKind::Moved => {
                if self.tab_drag.is_some() {
                    self.update_tab_drag(col, row);
                    return;
                }
                if self.split_drag.is_some() {
                    self.update_split_drag(col, row);
                    return;
                }
                if self.drag == Some(Drag::ModalSelect) {
                    self.update_modal_selection(col, row);
                    return;
                }
                if overlay || self.menu_open.is_some() {
                    return;
                }
                if matches!(self.drag, Some(Drag::AppMouse) | Some(Drag::Select)) {
                    self.terminal_mouse_drag(col, row, &m);
                }
            }
            _ => {}
        }
    }

    fn handle_menu_mouse(&mut self, btn: MouseButton, col: u16, row: u16, m: &MouseEvent) {
        if btn != MouseButton::Left {
            self.menu_open = None;
            return;
        }
        match self.hit_index(col, row).map(|idx| self.hits[idx].1.clone()) {
            Some(Hit::MenuTop(i)) => self.on_click(Hit::MenuTop(i), btn, m),
            Some(Hit::MenuItem(mi, ii)) => self.on_click(Hit::MenuItem(mi, ii), btn, m),
            _ => self.menu_open = None,
        }
    }

    fn on_click(&mut self, hit: Hit, btn: MouseButton, m: &MouseEvent) {
        self.last_terminal_click = None;
        // Middle click closes tabs/panes (classic terminal behaviour).
        if btn == MouseButton::Middle {
            match hit {
                Hit::WorkspaceTab(id) | Hit::WorkspaceClose(id) => {
                    self.request_close_workspace(id)
                }
                Hit::PaneFocus(id) | Hit::PaneClose(id) => self.request_close_tab(id),
                _ => {}
            }
            return;
        }
        if btn == MouseButton::Right {
            return;
        }
        // A workspace tab selects on release so that dragging it can split a
        // different (currently visible) workspace without switching first.
        if btn == MouseButton::Left {
            if let Hit::WorkspaceTab(id) = &hit {
                self.begin_tab_drag(*id, m.column, m.row);
                return;
            }
        }
        if !matches!(
            hit,
            Hit::FormSubmit | Hit::FormCancel | Hit::FormChoicePrev(_) | Hit::FormChoiceNext(_) | Hit::ModalButton(_)
        ) {
            let now = Instant::now();
            let is_double = self
                .last_click
                .as_ref()
                .map(|(t, h)| h == &hit && now.duration_since(*t) < Duration::from_millis(450))
                .unwrap_or(false);
            self.last_click = Some((now, hit.clone()));
            if !matches!(hit, Hit::SidebarGroup(_) | Hit::SidebarSession(_)) {
                self.selected_group = None;
            }
            match hit {
                Hit::WorkspaceTab(_) => {}
                Hit::WorkspaceClose(id) => self.request_close_workspace(id),
                Hit::PaneFocus(id) => {
                    self.focus_pane(id);
                }
                Hit::PaneClose(id) => self.request_close_tab(id),
                Hit::SplitDivider(id) => self.begin_split_drag(id),
                Hit::TabNew => self.dispatch(Action::NewTab),
                Hit::SidebarBlank => {
                    self.selected_group = None;
                    self.selected_session = None;
                    self.focus = Focus::Sidebar;
                    self.filter_editing = false;
                }
                Hit::SidebarGroup(group) => {
                    self.select_group(&group);
                    self.toggle_group(&group);
                    self.focus = Focus::Sidebar;
                    self.filter_editing = false;
                }
                Hit::SidebarSession(id) => {
                    self.select_session_by_id(&id);
                    self.focus = Focus::Sidebar;
                    self.filter_editing = false;
                    // External clients (RDP/VNC) open on a single click. Ignore
                    // the second click of a double-click so they don't launch twice.
                    let launches_on_click = self
                        .sessions
                        .get(&id)
                        .map(|s| s.kind.launches_externally())
                        .unwrap_or(false);
                    let open_now = if launches_on_click { !is_double } else { is_double };
                    if open_now {
                        self.open_session_by_id(&id);
                    }
                }
                Hit::SidebarNew => {
                    self.selected_session = None;
                    self.dispatch(Action::NewSession);
                }
                Hit::SidebarImport => {
                    self.selected_session = None;
                    self.dispatch(Action::ImportSshConfig);
                }
                Hit::SidebarFilter => {
                    self.selected_session = None;
                    self.focus = Focus::Sidebar;
                    self.filter_editing = true;
                }
                Hit::FileRow(idx) => {
                    self.focus = Focus::Files;
                    if let Some(fb) = self.files.as_mut() {
                        fb.selected = idx;
                    }
                    if is_double {
                        self.files_activate_selected();
                    }
                }
                Hit::FileBtn(b) => self.file_btn_action(b),
                Hit::MenuTop(i) => {
                    if let Some(action) = menu::menus_for(self.vault.is_unlocked())
                        .get(i)
                        .and_then(|m| m.action.clone())
                    {
                        self.menu_open = None;
                        self.dispatch(action);
                    } else if self.menu_open == Some(i) {
                        self.menu_open = None;
                    } else {
                        self.open_menu(Some(i));
                    }
                }
                Hit::MenuItem(mi, ii) => {
                    self.menu_open = None;
                    let action = menu::menus_for(self.vault.is_unlocked())
                        .get(mi)
                        .and_then(|mnu| mnu.items.get(ii))
                        .and_then(|it| it.action.clone());
                    if let Some(a) = action {
                        self.dispatch(a);
                    }
                }
                Hit::PaletteItem(i) => {
                    self.palette.sel = i;
                    self.execute_palette_selection();
                }
                Hit::TunnelRow(id) => self.toggle_tunnel(&id),
                Hit::TunnelDelete(id) => self.request_delete_tunnel(&id),
                Hit::TunnelNew => {
                    self.modal = Modal::None;
                    self.open_tunnel_form(None);
                }
                Hit::TunnelClose => self.modal = Modal::None,
                Hit::TransferOpen => self.open_transfers(),
                Hit::TransferClose => {
                    if matches!(self.modal, Modal::Transfers) {
                        self.modal = Modal::None;
                    }
                }
                Hit::TransferCancel(id) => {
                    self.cancel_job(id);
                    if let Some(idx) = self.jobs.iter().position(|j| j.id == id) {
                        self.transfer_sel = idx;
                    }
                }
                Hit::TransferRow(idx) => {
                    if idx < self.jobs.len() {
                        self.transfer_sel = idx;
                    }
                }
                Hit::VaultBadge => {
                    let action = if self.vault.is_unlocked() {
                        Action::LockVault
                    } else {
                        Action::UnlockVault
                    };
                    self.dispatch(action);
                }
                _ => {}
            }
            return;
        }
        // Overlay controls that should act on every click.
        match hit {
            Hit::FormSubmit => self.submit_form(),
            Hit::FormCancel => self.cancel_form(),
            Hit::FormField(i) => {
                if let Modal::Form(form) = &mut self.modal {
                    if i < form.fields.len() {
                        form.focus = i;
                    }
                }
            }
            Hit::FormChoicePrev(i) => {
                if let Modal::Form(form) = &mut self.modal {
                    if let Some(f) = form.fields.get_mut(i) {
                        form.focus = i;
                        f.cycle(-1);
                    }
                }
            }
            Hit::FormChoiceNext(i) => {
                if let Modal::Form(form) = &mut self.modal {
                    if let Some(f) = form.fields.get_mut(i) {
                        form.focus = i;
                        f.cycle(1);
                    }
                }
            }
            Hit::ModalButton(0) => match std::mem::replace(&mut self.modal, Modal::None) {
                Modal::Confirm(c) => self.confirm_action(c.action),
                Modal::Update(info) => self.begin_update(info),
                _ => self.modal = Modal::None,
            },
            Hit::ModalButton(_) => {
                // Cancel button (confirm/update dialogs) — verify it is not a message OK button.
                let is_confirm = matches!(self.modal, Modal::Confirm(_) | Modal::Update(_));
                if is_confirm {
                    self.modal = Modal::None;
                }
            }
            _ => {}
        }
        self.sync_session_form_fields();
        let _ = m;
    }

    fn handle_wheel(&mut self, m: &MouseEvent, up: bool, shift: bool) {
        if self.palette.open || self.menu_open.is_some() || !matches!(self.modal, Modal::None) {
            return;
        }
        let (col, row) = (m.column, m.row);
        // Scroll the pane under the pointer, not only the focused pane.
        if let Some(tab_id) = self.pane_at(col, row) {
            if let Some(idx) = self.tab_index_by_id(tab_id) {
                if let Some(tab) = self.tabs.get_mut(idx) {
                    let vp = tab.pane.viewport;
                    if tab.pane.wants_mouse() && !shift && tab.pane.is_alive() {
                        let rx = col.saturating_sub(vp.x);
                        let ry = row.saturating_sub(vp.y);
                        if let Some(bytes) = tab.pane.encode_mouse(m, rx, ry) {
                            tab.pane.write_input(&bytes);
                        }
                    } else if up {
                        tab.pane.scroll_up(3);
                    } else {
                        tab.pane.scroll_down(3);
                    }
                }
            }
            return;
        }
        if in_rect(self.files_list_rect, col, row) && self.files.is_some() {
            self.files_move(if up { -3 } else { 3 });
            return;
        }
        if in_rect(self.sidebar_list_rect, col, row) && self.sidebar_visible {
            self.sidebar_move(if up { -1 } else { 1 });
        }
    }

    // ---- selectable Message modal text -------------------------------------

    fn modal_cell_at(&self, col: u16, row: u16) -> Option<(usize, usize)> {
        if !matches!(self.modal, Modal::Message { .. }) {
            return None;
        }
        let r = self.modal_text.rect;
        if !in_rect(r, col, row) {
            return None;
        }
        let line_idx = (row - r.y) as usize;
        let line = self.modal_text.lines.get(line_idx)?;
        let rel_col = col.saturating_sub(r.x);
        let mut width = 0u16;
        let mut char_idx = line.chars().count().saturating_sub(1);
        for (i, ch) in line.chars().enumerate() {
            let cw = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
            if rel_col < width.saturating_add(cw) {
                char_idx = i;
                break;
            }
            width = width.saturating_add(cw);
        }
        Some((line_idx, char_idx))
    }

    fn begin_modal_selection(&mut self, col: u16, row: u16) -> bool {
        let Some((line, c)) = self.modal_cell_at(col, row) else {
            return false;
        };
        self.modal_text.selection = Some(TextSelection {
            anchor_line: line,
            anchor_col: c,
            focus_line: line,
            focus_col: c,
        });
        self.drag = Some(Drag::ModalSelect);
        true
    }

    fn update_modal_selection(&mut self, col: u16, row: u16) {
        let r = self.modal_text.rect;
        if r.width == 0 || r.height == 0 {
            return;
        }
        let clamped_col = col.clamp(r.x, r.x + r.width - 1);
        let clamped_row = row.clamp(r.y, r.y + r.height - 1);
        if let Some((line, c)) = self.modal_cell_at(clamped_col, clamped_row) {
            if let Some(sel) = &mut self.modal_text.selection {
                sel.focus_line = line;
                sel.focus_col = c;
            }
        }
    }

    fn terminal_mouse_down(&mut self, col: u16, row: u16, m: &MouseEvent) {
        // Clicking anywhere outside a sidebar row clears folder selection so
        // "New session" does not keep inheriting that folder.
        self.selected_group = None;
        let Some(tab_id) = self.pane_at(col, row) else {
            self.last_terminal_click = None;
            return;
        };
        if self.active_tab().map(|tab| tab.id) != Some(tab_id) {
            self.focus_pane(tab_id);
        }
        let Some(idx) = self.tab_index_by_id(tab_id) else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(idx) else { return };
        let vp = tab.pane.viewport;
        if !in_rect(vp, col, row) {
            self.last_terminal_click = None;
            return;
        }
        self.focus = Focus::Terminal;
        self.filter_editing = false;
        let rel_x = col - vp.x;
        let rel_y = row - vp.y;
        let shift = m.modifiers.contains(KeyModifiers::SHIFT);
        if let MouseEventKind::Down(btn) = m.kind {
            match btn {
                MouseButton::Left => {
                    if shift {
                        // Shift+drag extends an existing selection (anchored to
                        // scrollback content), even in mouse-aware apps where
                        // Shift is the escape hatch for local selection.
                        self.last_terminal_click = None;
                        if tab.pane.has_selection() {
                            tab.pane.selection_extend(rel_y, rel_x);
                        } else {
                            tab.pane.selection_begin(rel_y, rel_x);
                        }
                        self.drag = Some(Drag::Select);
                        self.drag_pointer = Some((col, row));
                        self.drag_auto_scroll_at = None;
                    } else if tab.pane.wants_mouse() && tab.pane.is_alive() {
                        self.last_terminal_click = None;
                        if let Some(bytes) = tab.pane.encode_mouse(m, rel_x, rel_y) {
                            tab.pane.write_input(&bytes);
                        }
                        self.drag = Some(Drag::AppMouse);
                        self.drag_pointer = None;
                        self.drag_auto_scroll_at = None;
                    } else {
                        let now = Instant::now();
                        let count = match self.last_terminal_click {
                            Some(prev)
                                if prev.row == rel_y
                                    && prev.col == rel_x
                                    && now.duration_since(prev.at) <= Duration::from_millis(450)
                                    && prev.count < 3 =>
                            {
                                prev.count + 1
                            }
                            _ => 1,
                        };
                        self.last_terminal_click = Some(TerminalClick {
                            at: now,
                            row: rel_y,
                            col: rel_x,
                            count,
                        });
                        match count {
                            2 => {
                                tab.pane.select_word(rel_y, rel_x);
                                self.drag = None;
                                self.drag_pointer = None;
                                self.drag_auto_scroll_at = None;
                            }
                            3 => {
                                tab.pane.select_line(rel_y);
                                self.drag = None;
                                self.drag_pointer = None;
                                self.drag_auto_scroll_at = None;
                            }
                            _ => {
                                tab.pane.selection_begin(rel_y, rel_x);
                                self.drag = Some(Drag::Select);
                                self.drag_pointer = Some((col, row));
                                self.drag_auto_scroll_at = None;
                            }
                        }
                    }
                }
                MouseButton::Right => {
                    self.last_terminal_click = None;
                    if tab.pane.wants_mouse() && !shift && tab.pane.is_alive() {
                        if let Some(bytes) = tab.pane.encode_mouse(m, rel_x, rel_y) {
                            tab.pane.write_input(&bytes);
                        }
                    } else {
                        tab.pane.selection_clear();
                    }
                }
                MouseButton::Middle => {
                    self.last_terminal_click = None;
                }
            }
        }
    }

    fn terminal_mouse_drag(&mut self, col: u16, row: u16, m: &MouseEvent) {
        let Some(drag) = self.drag else { return };
        if drag == Drag::Select {
            self.drag_pointer = Some((col, row));
        }
        let selected = {
            let Some(tab) = self.tabs.get_mut(self.active) else { return };
            let vp = tab.pane.viewport;
            let (_, rel_y, rel_x) = drag_target(vp, col, row);
            match drag {
                Drag::Select => {
                    if matches!(
                        m.kind,
                        MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Moved
                    ) {
                        tab.pane.selection_update(rel_y, rel_x);
                    }
                }
                Drag::AppMouse => {
                    if let Some(bytes) = tab.pane.encode_mouse(m, rel_x, rel_y) {
                        tab.pane.write_input(&bytes);
                    }
                }
                Drag::ModalSelect => {}
            }
            drag == Drag::Select && tab.pane.has_selection()
        };
        if selected {
            // An actual drag is not a click; don't let it count toward a
            // multi-click. Small jitter within the same cell does not count.
            self.last_terminal_click = None;
        }
        if drag == Drag::Select {
            self.drag_autoscroll_now();
        }
    }

    fn drag_autoscroll_now(&mut self) {
        if self.drag != Some(Drag::Select) {
            return;
        }
        if self.palette.open || self.menu_open.is_some() || !matches!(self.modal, Modal::None) {
            return;
        }
        let Some((col, row)) = self.drag_pointer else { return };
        let now = Instant::now();
        if let Some(last) = self.drag_auto_scroll_at {
            if now.duration_since(last) < DRAG_AUTOSCROLL_INTERVAL {
                return;
            }
        }
        let Some(tab) = self.tabs.get_mut(self.active) else { return };
        let vp = tab.pane.viewport;
        let (dir, rel_y, rel_x) = drag_target(vp, col, row);
        if dir == 0 {
            return;
        }
        if dir < 0 {
            tab.pane.scroll_up(1);
        } else {
            tab.pane.scroll_down(1);
        }
        // After scrolling, point the selection head at the edge cell so newly
        // revealed scrollback/live lines are included in the selection.
        tab.pane.selection_update(rel_y, rel_x);
        self.drag_auto_scroll_at = Some(now);
        self.last_terminal_click = None;
    }

    pub(super) fn tick_drag_autoscroll(&mut self) {
        if self.drag == Some(Drag::Select) {
            self.drag_autoscroll_now();
        } else {
            self.drag_pointer = None;
            self.drag_auto_scroll_at = None;
        }
    }

    fn terminal_mouse_up(&mut self, m: &MouseEvent) {
        match self.drag.take() {
            // Selection stays visible until the next click; copy explicitly
            // with Ctrl+Shift+C instead of copying on mouse release.
            Some(Drag::Select) => {
                self.drag_pointer = None;
                self.drag_auto_scroll_at = None;
            }
            Some(Drag::AppMouse) => {
                self.drag_pointer = None;
                self.drag_auto_scroll_at = None;
                if let Some(tab) = self.tabs.get_mut(self.active) {
                    let vp = tab.pane.viewport;
                    let rx = m.column.saturating_sub(vp.x).min(vp.width.saturating_sub(1));
                    let ry = m.row.saturating_sub(vp.y).min(vp.height.saturating_sub(1));
                    if let Some(bytes) = tab.pane.encode_mouse(m, rx, ry) {
                        tab.pane.write_input(&bytes);
                    }
                }
            }
            Some(Drag::ModalSelect) => {}
            None => {}
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_collapsed_ctrl_shift_c_as_ctrl_c() {
        assert!(collapsed_copy_shortcut(&KeyEvent::new(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL
        )));
        assert!(!collapsed_copy_shortcut(&KeyEvent::new(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT
        )));
        assert!(!collapsed_copy_shortcut(&KeyEvent::new(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL | KeyModifiers::ALT
        )));
        assert!(!collapsed_copy_shortcut(&KeyEvent::new(
            KeyCode::Char('c'),
            KeyModifiers::empty()
        )));
    }

    #[test]
    fn drag_target_clamps_and_reports_autoscroll_zones() {
        let vp = Rect::new(10, 5, 80, 20);
        assert_eq!(drag_target(vp, 20, 5), (-1, 0, 10));
        assert_eq!(drag_target(vp, 20, 4), (-1, 0, 10));
        assert_eq!(drag_target(vp, 20, 24), (1, 19, 10));
        assert_eq!(drag_target(vp, 20, 25), (1, 19, 10));
        assert_eq!(drag_target(vp, 20, 15), (0, 10, 10));
        assert_eq!(drag_target(vp, 2, 15), (0, 10, 0));
        assert_eq!(drag_target(vp, 500, 15), (0, 10, 79));
    }
}

