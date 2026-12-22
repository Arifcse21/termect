use anyhow::{bail, Result};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::Frame;
use std::io::{Read, Write};
use std::sync::mpsc::{channel, Receiver};
use std::time::Instant;

use crate::theme::Theme;

pub enum PaneEvent {
    Data(Vec<u8>),
    Eof,
}

/// One PTY-backed terminal emulator (vt100) with scrollback, selection,
/// mouse reporting and optional session logging.
pub struct TerminalPane {
    parser: vt100::Parser,
    writer: Option<Box<dyn Write + Send>>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    rx: Receiver<PaneEvent>,
    pub rows: u16,
    pub cols: u16,
    scrollback_len: usize,
    /// Scrollback offset (0 = live screen).
    pub scroll: usize,
    /// Number of rows currently retained in vt100's scrollback buffer.
    total_scrollback: usize,
    pub dirty: bool,
    pub exited: Option<String>,
    pub exit_code: Option<i32>,
    pub log: Option<std::fs::File>,
    pub log_path: Option<String>,
    pub viewport: Rect,
    /// Selection endpoints are stored as (buffer row, column), where buffer
    /// rows are anchored to the full scrollback + live-screen buffer rather
    /// than the current viewport. That keeps a selection attached to the same
    /// text while the user scrolls through scrollback.
    sel_anchor: Option<(isize, u16)>,
    sel_head: Option<(isize, u16)>,
    /// True once a drag has actually moved away from the click anchor, or a
    /// word/line selection was made with a multi-click.
    sel_active: bool,
    pub last_rx: Instant,
    last_bell: usize,
    pub bell: bool,
    pub total_bytes: u64,
}

/// Apply inherited-variable removals first, then explicit environment values so
/// session-specific values such as SSH askpass settings are not stripped.
fn apply_spawn_env(
    cmd: &mut CommandBuilder,
    envs: &[(String, String)],
    env_remove: &[String],
) {
    for k in env_remove {
        cmd.env_remove(k);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
}

impl TerminalPane {
    pub fn spawn(
        argv: &[String],
        envs: &[(String, String)],
        env_remove: &[String],
        cwd: Option<&str>,
        rows: u16,
        cols: u16,
        scrollback: usize,
    ) -> Result<Self> {
        if argv.is_empty() {
            bail!("empty command");
        }
        let rows = rows.max(2);
        let cols = cols.max(10);
        let pty = native_pty_system().openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })?;
        let mut cmd = CommandBuilder::new(&argv[0]);
        cmd.args(&argv[1..]);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERMECT", "1");
        cmd.env("TERM_PROGRAM", "termect");
        apply_spawn_env(&mut cmd, envs, env_remove);
        if let Some(dir) = cwd {
            if !dir.is_empty() {
                let p = crate::util::expand_tilde(dir);
                if p.is_dir() {
                    cmd.cwd(p);
                }
            }
        }
        let child = pty
            .slave
            .spawn_command(cmd)
            .map_err(|e| anyhow::anyhow!("cannot start {}: {e}", argv[0]))?;
        drop(pty.slave);

        let mut reader = pty.master.try_clone_reader()?;
        let writer = pty.master.take_writer()?;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if tx.send(PaneEvent::Data(buf[..n].to_vec())).is_err() {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            let _ = tx.send(PaneEvent::Eof);
        });

        Ok(Self {
            parser: vt100::Parser::new(rows, cols, scrollback),
            writer: Some(writer),
            master: pty.master,
            child,
            rx,
            rows,
            cols,
            scrollback_len: scrollback,
            scroll: 0,
            total_scrollback: 0,
            dirty: true,
            exited: None,
            exit_code: None,
            log: None,
            log_path: None,
            viewport: Rect::default(),
            sel_anchor: None,
            sel_head: None,
            sel_active: false,
            last_rx: Instant::now(),
            last_bell: 0,
            bell: false,
            total_bytes: 0,
        })
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.process_id()
    }

    pub fn is_alive(&self) -> bool {
        self.exited.is_none()
    }

    /// Pull pending output from the reader thread into the emulator.
    /// Returns the number of bytes consumed.
    pub fn drain(&mut self) -> usize {
        let mut total = 0;
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                PaneEvent::Data(bytes) => {
                    total += bytes.len();
                    self.total_bytes += bytes.len() as u64;
                    if let Some(f) = self.log.as_mut() {
                        let _ = f.write_all(&bytes);
                        let _ = f.flush();
                    }
                    self.parser.process(&bytes);
                    self.dirty = true;
                    self.last_rx = Instant::now();
                }
                PaneEvent::Eof => {}
            }
        }
        if total > 0 {
            self.refresh_scrollback_total();
            // New output on the live screen cancels a stale scrollback position.
            if self.scroll > 0 {
                let wanted = self.scroll;
                self.parser.set_scrollback(wanted);
                self.scroll = self.parser.screen().scrollback();
            }
            let bells = self.parser.screen().audible_bell_count() + self.parser.screen().visual_bell_count();
            if bells > self.last_bell {
                self.last_bell = bells;
                self.bell = true;
            }
        }
        total
    }

    /// Check whether the child process has exited.
    pub fn poll_exit(&mut self) -> Option<String> {
        if self.exited.is_some() {
            return None;
        }
        match self.child.try_wait() {
            Ok(Some(status)) => {
                let code = status.exit_code() as i32;
                let msg = if status.success() {
                    "exited".to_string()
                } else {
                    format!("exited ({code})")
                };
                self.exited = Some(msg.clone());
                self.exit_code = Some(code);
                self.dirty = true;
                Some(msg)
            }
            Ok(None) => None,
            Err(_) => None,
        }
    }

    pub fn write_input(&mut self, data: &[u8]) {
        if self.exited.is_some() {
            return;
        }
        if let Some(w) = self.writer.as_mut() {
            let _ = w.write_all(data);
            let _ = w.flush();
        }
    }

    pub fn send_text(&mut self, text: &str) {
        self.write_input(text.as_bytes());
    }

    pub fn paste(&mut self, text: &str) {
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        if self.parser.screen().bracketed_paste() {
            let mut data = Vec::new();
            data.extend_from_slice(b"\x1b[200~");
            data.extend_from_slice(normalized.as_bytes());
            data.extend_from_slice(b"\x1b[201~");
            self.write_input(&data);
        } else {
            let t = normalized.replace('\n', "\r");
            self.write_input(t.as_bytes());
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        let rows = rows.max(2);
        let cols = cols.max(10);
        if rows == self.rows && cols == self.cols {
            return;
        }
        self.rows = rows;
        self.cols = cols;
        let _ = self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        });
        self.parser.set_size(rows, cols);
        self.refresh_scrollback_total();
        self.scroll = self.parser.screen().scrollback();
        self.dirty = true;
    }

    pub fn shutdown(&mut self) {
        if self.exited.is_none() {
            let _ = self.child.kill();
        }
        self.writer.take();
    }

    pub fn app_cursor(&self) -> bool {
        self.parser.screen().application_cursor()
    }

    pub fn alt_screen(&self) -> bool {
        self.parser.screen().alternate_screen()
    }

    pub fn screen_title(&self) -> String {
        self.parser.screen().title().to_string()
    }

    // ---- logging -----------------------------------------------------------

    pub fn start_log(&mut self, path: &std::path::Path, header: &str) -> Result<()> {
        use std::io::Write as _;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
        writeln!(f, "{header}")?;
        self.log = Some(f);
        self.log_path = Some(path.display().to_string());
        Ok(())
    }

    pub fn stop_log(&mut self) {
        self.log = None;
        self.log_path = None;
    }

    // ---- scrolling ---------------------------------------------------------

    pub fn scroll_up(&mut self, n: usize) {
        let cur = self.parser.screen().scrollback();
        self.parser.set_scrollback(cur + n);
        self.scroll = self.parser.screen().scrollback();
        self.dirty = true;
    }

    pub fn scroll_down(&mut self, n: usize) {
        let cur = self.parser.screen().scrollback();
        self.parser.set_scrollback(cur.saturating_sub(n));
        self.scroll = self.parser.screen().scrollback();
        self.dirty = true;
    }

    pub fn scroll_to(&mut self, n: usize) {
        self.parser.set_scrollback(n);
        self.scroll = self.parser.screen().scrollback();
        self.dirty = true;
    }

    pub fn scroll_to_bottom(&mut self) {
        self.scroll_to(0);
    }

    pub fn scroll_to_top(&mut self) {
        self.scroll_to(usize::MAX / 2);
    }

    /// Drop scrollback history and start a fresh emulator with the same
    /// visible screen contents and size.
    pub fn clear_scrollback(&mut self) {
        let (rows, cols) = self.parser.screen().size();
        let contents = self.parser.screen().contents_formatted();
        let mut parser = vt100::Parser::new(rows, cols, self.scrollback_len);
        parser.process(&contents);
        self.parser = parser;
        self.scroll = 0;
        self.refresh_scrollback_total();
        self.sel_anchor = None;
        self.sel_head = None;
        self.sel_active = false;
        self.dirty = true;
    }

    // ---- selection ---------------------------------------------------------

    /// Refresh the cached number of scrollback rows. vt100 exposes the
    /// scrollback offset but not its total length, so query the clamped top
    /// offset and immediately restore the current view.
    fn refresh_scrollback_total(&mut self) {
        let saved = self.parser.screen().scrollback();
        self.parser.set_scrollback(usize::MAX / 2);
        self.total_scrollback = self.parser.screen().scrollback();
        self.parser.set_scrollback(saved);
    }

    /// Convert a viewport-relative row into a stable row in the full retained
    /// buffer (scrollback rows followed by the live screen rows).
    fn full_row(&self, viewport_row: u16) -> isize {
        let scroll = self.parser.screen().scrollback();
        full_buffer_row(self.total_scrollback, scroll, viewport_row)
    }

    fn selection_point(&self, viewport_row: u16, col: u16) -> (isize, u16) {
        (self.full_row(viewport_row), col)
    }

    pub fn selection_begin(&mut self, row: u16, col: u16) {
        let point = self.selection_point(row, col);
        self.sel_anchor = Some(point);
        self.sel_head = Some(point);
        self.sel_active = false;
    }

    pub fn selection_update(&mut self, row: u16, col: u16) {
        if self.sel_anchor.is_some() {
            self.sel_head = Some(self.selection_point(row, col));
            if self.sel_anchor != self.sel_head {
                self.sel_active = true;
            }
        }
    }

    /// Start a Shift+drag extension from the existing selection. The old
    /// selected range is kept and the far endpoint becomes the anchor so the
    /// selection grows toward the new target whether it is above or below.
    pub fn selection_extend(&mut self, row: u16, col: u16) {
        let target = self.selection_point(row, col);
        match self.selection_range() {
            Some((sr, sc, er, ec)) => {
                let (anchor, head) = extend_selection((sr, sc), (er, ec), target);
                self.sel_anchor = Some(anchor);
                self.sel_head = Some(head);
                self.sel_active = anchor != head;
            }
            None => self.selection_begin(row, col),
        }
    }

    pub fn selection_clear(&mut self) {
        self.sel_anchor = None;
        self.sel_head = None;
        self.sel_active = false;
    }

    pub fn has_selection(&self) -> bool {
        self.sel_active && self.sel_anchor.is_some() && self.sel_head.is_some()
    }

    /// Select a word around the clicked cell (double-click).
    pub fn select_word(&mut self, row: u16, col: u16) {
        let full_row = self.full_row(row);
        match word_bounds(self.parser.screen(), row, col) {
            Some((_, start, end)) => {
                self.sel_anchor = Some((full_row, start));
                self.sel_head = Some((full_row, end));
                self.sel_active = true;
            }
            None => self.selection_clear(),
        }
    }

    /// Select the whole text line under the clicked row (triple-click).
    pub fn select_line(&mut self, row: u16) {
        let full_row = self.full_row(row);
        match line_bounds(self.parser.screen(), row) {
            Some((_, end)) => {
                self.sel_anchor = Some((full_row, 0));
                self.sel_head = Some((full_row, end));
                self.sel_active = true;
            }
            None => self.selection_clear(),
        }
    }

    fn selection_range(&self) -> Option<(isize, u16, isize, u16)> {
        if !self.sel_active {
            return None;
        }
        let (ar, ac) = self.sel_anchor?;
        let (hr, hc) = self.sel_head?;
        let (_, cols) = self.parser.screen().size();
        let max_col = cols.saturating_sub(1);
        let ac = ac.min(max_col);
        let hc = hc.min(max_col);
        if (ar, ac) <= (hr, hc) {
            Some((ar, ac, hr, hc))
        } else {
            Some((hr, hc, ar, ac))
        }
    }

    /// Selected text using vt100's own row/column extraction (handles wrapping).
    /// Works across scrollback by temporarily scrolling each requested row
    /// into view, then restoring the user's scroll position.
    pub fn selection_text(&mut self) -> Option<String> {
        let (sr, sc, er, ec) = self.selection_range()?;
        let (rows, cols) = self.parser.screen().size();
        let max_row = (self.total_scrollback + usize::from(rows)).saturating_sub(1) as isize;
        let sr = sr.clamp(0, max_row);
        let er = er.clamp(0, max_row);
        if sr > er {
            return None;
        }
        let saved_scroll = self.parser.screen().scrollback();
        let out = extract_selection_text(
            &mut self.parser,
            self.total_scrollback,
            rows,
            cols,
            sr,
            sc,
            er,
            ec,
        );
        self.parser.set_scrollback(saved_scroll);
        self.scroll = self.parser.screen().scrollback();
        let cleaned: Vec<String> = out
            .split('\n')
            .map(|l| l.trim_end().to_string())
            .collect();
        let out = cleaned.join("\n");
        (!out.is_empty()).then_some(out)
    }

    pub fn select_all(&mut self) {
        let (rows, cols) = self.parser.screen().size();
        let last_row = (self.total_scrollback + usize::from(rows)).saturating_sub(1) as isize;
        self.sel_anchor = Some((0, 0));
        self.sel_head = Some((last_row, cols.saturating_sub(1)));
        self.sel_active = true;
    }

    // ---- mouse reporting to programs inside the terminal -------------------

    pub fn wants_mouse(&self) -> bool {
        self.parser.screen().mouse_protocol_mode() != vt100::MouseProtocolMode::None
    }

    pub fn encode_mouse(&self, ev: &MouseEvent, x: u16, y: u16) -> Option<Vec<u8>> {
        use vt100::{MouseProtocolEncoding, MouseProtocolMode};
        let screen = self.parser.screen();
        let mode = screen.mouse_protocol_mode();
        if mode == MouseProtocolMode::None {
            return None;
        }
        let is_motion = matches!(ev.kind, MouseEventKind::Drag(_) | MouseEventKind::Moved);
        if is_motion && mode == MouseProtocolMode::Press {
            return None;
        }
        if matches!(ev.kind, MouseEventKind::Moved) && mode != MouseProtocolMode::AnyMotion {
            return None;
        }
        let (sgr, cb) = match ev.kind {
            MouseEventKind::Down(b) => (false, button_code(b)),
            MouseEventKind::Up(_) => (true, 3),
            MouseEventKind::Drag(b) => (false, 32 + button_code(b)),
            MouseEventKind::Moved => (false, 35),
            MouseEventKind::ScrollUp => (false, 64),
            MouseEventKind::ScrollDown => (false, 65),
            MouseEventKind::ScrollLeft => (false, 66),
            MouseEventKind::ScrollRight => (false, 67),
        };
        if sgr && screen.mouse_protocol_encoding() != MouseProtocolEncoding::Sgr {
            return None; // legacy encoding cannot report releases reliably
        }
        let mut cb = cb;
        if ev.modifiers.contains(KeyModifiers::SHIFT) {
            cb += 4;
        }
        if ev.modifiers.contains(KeyModifiers::ALT) {
            cb += 8;
        }
        if ev.modifiers.contains(KeyModifiers::CONTROL) {
            cb += 16;
        }
        let x = x.saturating_add(1);
        let y = y.saturating_add(1);
        let mut out = Vec::new();
        if screen.mouse_protocol_encoding() == MouseProtocolEncoding::Sgr {
            let suffix = if matches!(ev.kind, MouseEventKind::Up(_)) { 'm' } else { 'M' };
            out.extend_from_slice(format!("\x1b[<{cb};{x};{y}{suffix}").as_bytes());
        } else {
            if cb as u16 + 32 > 255 || x + 32 > 255 || y + 32 > 255 {
                return None;
            }
            out.extend_from_slice(&[0x1b, b'[', b'M', 32 + cb as u8, 32 + x as u8, 32 + y as u8]);
        }
        Some(out)
    }

    // ---- rendering ---------------------------------------------------------

    pub fn render(&mut self, f: &mut Frame, area: Rect, focused: bool, theme: &Theme) {
        self.viewport = area;
        if area.width == 0 || area.height == 0 {
            return;
        }
        let (srows, scols) = self.parser.screen().size();
        let h = area.height.min(srows);
        let w = area.width.min(scols);
        let sel = self.selection_range();
        let visible_top = full_buffer_row(self.total_scrollback, self.scroll, 0);
        let cursor = {
            let screen = self.parser.screen();
            let buf = f.buffer_mut();
            for row in 0..h {
                let full_row = visible_top + row as isize;
                for col in 0..w {
                    let Some(cell) = screen.cell(row, col) else {
                        continue;
                    };
                    if cell.is_wide_continuation() {
                        continue;
                    }
                    let mut fg = vt_color(cell.fgcolor(), theme.fg);
                    let mut bg = vt_color(cell.bgcolor(), theme.bg);
                    let mut modifier = Modifier::empty();
                    if cell.bold() {
                        modifier |= Modifier::BOLD;
                    }
                    if cell.italic() {
                        modifier |= Modifier::ITALIC;
                    }
                    if cell.underline() {
                        modifier |= Modifier::UNDERLINED;
                    }
                    if cell.inverse() {
                        std::mem::swap(&mut fg, &mut bg);
                    }
                    if let Some((sr, sc, er, ec)) = sel {
                        let after_start = (full_row, col) >= (sr, sc);
                        let before_end = (full_row, col) <= (er, ec);
                        if after_start && before_end {
                            bg = theme.selection_bg;
                            fg = theme.selection_fg;
                        }
                    }
                    let contents = cell.contents();
                    let sym: &str = if contents.is_empty() { " " } else { &contents };
                    let pos = (area.x + col, area.y + row);
                    if let Some(c) = buf.cell_mut(pos) {
                        c.set_symbol(sym);
                        c.set_style(Style::default().fg(fg).bg(bg).add_modifier(modifier));
                    }
                }
            }
            let (crow, ccol) = screen.cursor_position();
            if focused && self.scroll == 0 && !screen.hide_cursor() && crow < h && ccol < w {
                Some((area.x + ccol, area.y + crow))
            } else {
                None
            }
        };
        if let Some((x, y)) = cursor {
            f.set_cursor_position((x, y));
        }
        if self.scroll > 0 {
            let label = format!(" SCROLL -{} ", self.scroll);
            let width = label.chars().count() as u16;
            if area.width > width {
                let rect = Rect {
                    x: area.x + area.width - width,
                    y: area.y,
                    width,
                    height: 1,
                };
                let style = Style::default()
                    .fg(theme.tab_active_fg)
                    .bg(theme.tab_active_bg)
                    .add_modifier(Modifier::BOLD);
                f.buffer_mut().set_stringn(rect.x, rect.y, label, width as usize, style);
            }
        }
        if let Some(msg) = &self.exited {
            let label = format!(" [{msg}] ");
            let width = label.chars().count() as u16;
            if area.width > width && area.height >= 2 {
                let rect = Rect {
                    x: area.x + area.width - width,
                    y: area.y + area.height - 1,
                    width,
                    height: 1,
                };
                let style = Style::default().fg(theme.warn).bg(theme.panel).add_modifier(Modifier::BOLD);
                f.buffer_mut().set_stringn(rect.x, rect.y, label, width as usize, style);
            }
        }
        self.dirty = false;
    }
}

impl Drop for TerminalPane {
    fn drop(&mut self) {
        if self.exited.is_none() {
            let _ = self.child.kill();
        }
    }
}

fn full_buffer_row(total_scrollback: usize, scroll: usize, viewport_row: u16) -> isize {
    total_scrollback as isize - scroll as isize + viewport_row as isize
}

fn extend_selection(
    start: (isize, u16),
    end: (isize, u16),
    target: (isize, u16),
) -> ((isize, u16), (isize, u16)) {
    let anchor = if target < start { end } else { start };
    (anchor, target)
}

fn extract_selection_text(
    parser: &mut vt100::Parser,
    total_scrollback: usize,
    rows: u16,
    cols: u16,
    sr: isize,
    sc: u16,
    er: isize,
    ec: u16,
) -> String {
    let mut out = String::new();
    let total = total_scrollback as isize;
    for full in sr..=er {
        let desired = if full <= total {
            (total - full).clamp(0, total) as usize
        } else {
            0
        };
        parser.set_scrollback(desired);
        let top = total - parser.screen().scrollback() as isize;
        let vr = full - top;
        if vr < 0 || vr >= rows as isize {
            continue;
        }
        let vr = vr as u16;
        let start_col = if full == sr { sc } else { 0 };
        let end_col = if full == er { (ec + 1).min(cols) } else { cols };
        if end_col > start_col {
            let row_text = parser
                .screen()
                .contents_between(vr, start_col, vr, end_col);
            out.push_str(&row_text);
        }
        if full < er && !parser.screen().row_wrapped(vr) {
            out.push('\n');
        }
    }
    out
}

fn cell_char(screen: &vt100::Screen, row: u16, col: u16) -> Option<char> {
    let cell = screen.cell(row, col)?;
    if cell.is_wide_continuation() {
        return None;
    }
    cell.contents().chars().next()
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn word_bounds(screen: &vt100::Screen, row: u16, col: u16) -> Option<(u16, u16, u16)> {
    let (rows, cols) = screen.size();
    if rows == 0 || cols == 0 {
        return None;
    }
    let row = row.min(rows - 1);
    let mut col = col.min(cols - 1);
    if screen
        .cell(row, col)
        .map(|c| c.is_wide_continuation())
        .unwrap_or(false)
        && col > 0
    {
        col -= 1;
    }
    let ch = cell_char(screen, row, col)?;
    if ch.is_whitespace() {
        return None;
    }
    let word = is_word_char(ch);
    let matches = |c: char| if word { is_word_char(c) } else { !c.is_whitespace() };
    let mut start = col;
    while start > 0 {
        let prev = start - 1;
        let Some(c) = cell_char(screen, row, prev) else { break };
        if !matches(c) {
            break;
        }
        start = prev;
    }
    let mut end = col;
    while end + 1 < cols {
        let next = end + 1;
        let Some(c) = cell_char(screen, row, next) else { break };
        if !matches(c) {
            break;
        }
        end = next;
    }
    Some((row, start, end))
}

fn line_bounds(screen: &vt100::Screen, row: u16) -> Option<(u16, u16)> {
    let (rows, cols) = screen.size();
    if rows == 0 || cols == 0 {
        return None;
    }
    let row = row.min(rows - 1);
    let mut last = None;
    for col in 0..cols {
        let Some(cell) = screen.cell(row, col) else {
            continue;
        };
        if cell.is_wide_continuation() {
            continue;
        }
        if cell.contents().chars().any(|c| !c.is_whitespace()) {
            last = Some(col);
        }
    }
    last.map(|end| (row, end))
}

fn button_code(b: MouseButton) -> u8 {
    match b {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    }
}

pub fn vt_color(c: vt100::Color, default: Color) -> Color {
    match c {
        vt100::Color::Default => default,
        vt100::Color::Idx(i) => Color::Indexed(i),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

/// Translate a key press from our terminal into the byte sequence a program
/// running inside the PTY expects. This lets us speak Kitty keyboard protocol
/// with the outer terminal while inner programs still receive classic xterm
/// sequences.
pub fn encode_key(key: &KeyEvent, app_cursor: bool) -> Option<Vec<u8>> {
    let mods = key.modifiers;
    let ctrl = mods.contains(KeyModifiers::CONTROL);
    let alt = mods.contains(KeyModifiers::ALT);
    let shift = mods.contains(KeyModifiers::SHIFT);
    let mut out: Vec<u8> = Vec::with_capacity(8);
    let modifier_param = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);

    let cursor_final = |out: &mut Vec<u8>, final_ch: char| {
        if modifier_param > 1 {
            out.extend_from_slice(format!("\x1b[1;{modifier_param}{final_ch}").as_bytes());
        } else if app_cursor {
            out.extend_from_slice(format!("\x1bO{final_ch}").as_bytes());
        } else {
            out.extend_from_slice(format!("\x1b[{final_ch}").as_bytes());
        }
    };
    let tilde = |out: &mut Vec<u8>, num: u8| {
        if modifier_param > 1 {
            out.extend_from_slice(format!("\x1b[{num};{modifier_param}~").as_bytes());
        } else {
            out.extend_from_slice(format!("\x1b[{num}~").as_bytes());
        }
    };

    match key.code {
        KeyCode::Char(c) => {
            if ctrl {
                let b = match c {
                    'a'..='z' => (c as u8) & 0x1f,
                    'A'..='Z' => (c.to_ascii_lowercase() as u8) & 0x1f,
                    '@' | ' ' | '2' => 0x00,
                    '[' | '3' => 0x1b,
                    '\\' | '4' => 0x1c,
                    ']' | '5' => 0x1d,
                    '^' | '6' => 0x1e,
                    '_' | '7' | '/' => 0x1f,
                    '?' | '8' => 0x7f,
                    _ => return None,
                };
                if alt {
                    out.push(0x1b);
                }
                out.push(b);
            } else {
                if alt {
                    out.push(0x1b);
                }
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
        KeyCode::Enter => {
            if alt {
                out.push(0x1b);
            }
            out.push(b'\r');
        }
        KeyCode::Tab => {
            if shift {
                out.extend_from_slice(b"\x1b[Z");
            } else {
                if alt {
                    out.push(0x1b);
                }
                out.push(b'\t');
            }
        }
        KeyCode::BackTab => out.extend_from_slice(b"\x1b[Z"),
        KeyCode::Backspace => {
            if alt {
                out.push(0x1b);
            }
            out.push(0x7f);
        }
        KeyCode::Esc => out.push(0x1b),
        KeyCode::Up => cursor_final(&mut out, 'A'),
        KeyCode::Down => cursor_final(&mut out, 'B'),
        KeyCode::Right => cursor_final(&mut out, 'C'),
        KeyCode::Left => cursor_final(&mut out, 'D'),
        KeyCode::Home => cursor_final(&mut out, 'H'),
        KeyCode::End => cursor_final(&mut out, 'F'),
        KeyCode::Insert => tilde(&mut out, 2),
        KeyCode::Delete => tilde(&mut out, 3),
        KeyCode::PageUp => tilde(&mut out, 5),
        KeyCode::PageDown => tilde(&mut out, 6),
        KeyCode::F(n) => match n {
            1..=4 => {
                let ch = ['P', 'Q', 'R', 'S'][(n - 1) as usize];
                if modifier_param > 1 {
                    out.extend_from_slice(format!("\x1b[1;{modifier_param}{ch}").as_bytes());
                } else {
                    out.extend_from_slice(format!("\x1bO{ch}").as_bytes());
                }
            }
            5 => tilde(&mut out, 15),
            6 => tilde(&mut out, 17),
            7 => tilde(&mut out, 18),
            8 => tilde(&mut out, 19),
            9 => tilde(&mut out, 20),
            10 => tilde(&mut out, 21),
            11 => tilde(&mut out, 23),
            12 => tilde(&mut out, 24),
            _ => return None,
        },
        KeyCode::Null => out.push(0x00),
        _ => return None,
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_env_removal_precedes_explicit_askpass_env() {
        let mut cmd = CommandBuilder::new("ssh");
        cmd.env("SSH_ASKPASS", "/inherited/askpass");
        cmd.env("SSH_ASKPASS_REQUIRE", "never");
        cmd.env("TERMECT_ASKPASS_SECRET", "inherited");
        apply_spawn_env(
            &mut cmd,
            &[
                ("SSH_ASKPASS".into(), "/termect".into()),
                ("SSH_ASKPASS_REQUIRE".into(), "force".into()),
                ("TERMECT_ASKPASS_SECRET".into(), "vault-secret".into()),
            ],
            &[
                "SSH_ASKPASS".into(),
                "SSH_ASKPASS_REQUIRE".into(),
                "TERMECT_ASKPASS_SECRET".into(),
            ],
        );
        assert_eq!(cmd.get_env("SSH_ASKPASS").and_then(|v| v.to_str()), Some("/termect"));
        assert_eq!(
            cmd.get_env("SSH_ASKPASS_REQUIRE").and_then(|v| v.to_str()),
            Some("force")
        );
        assert_eq!(
            cmd.get_env("TERMECT_ASKPASS_SECRET").and_then(|v| v.to_str()),
            Some("vault-secret")
        );

        let mut local = CommandBuilder::new("sh");
        local.env("SSH_ASKPASS", "/inherited/askpass");
        apply_spawn_env(
            &mut local,
            &[],
            &["SSH_ASKPASS".into(), "SSH_ASKPASS_REQUIRE".into(), "TERMECT_ASKPASS_SECRET".into()],
        );
        assert!(local.get_env("SSH_ASKPASS").is_none());
    }

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    #[test]
    fn encodes_basic_keys() {
        assert_eq!(encode_key(&key(KeyCode::Char('a'), KeyModifiers::NONE), false).unwrap(), b"a");
        assert_eq!(encode_key(&key(KeyCode::Char('c'), KeyModifiers::CONTROL), false).unwrap(), vec![0x03]);
        assert_eq!(encode_key(&key(KeyCode::Char('b'), KeyModifiers::ALT), false).unwrap(), b"\x1bb");
        assert_eq!(encode_key(&key(KeyCode::Enter, KeyModifiers::NONE), false).unwrap(), b"\r");
        assert_eq!(encode_key(&key(KeyCode::Up, KeyModifiers::NONE), false).unwrap(), b"\x1b[A");
        assert_eq!(encode_key(&key(KeyCode::Up, KeyModifiers::NONE), true).unwrap(), b"\x1bOA");
        assert_eq!(encode_key(&key(KeyCode::Up, KeyModifiers::CONTROL), false).unwrap(), b"\x1b[1;5A");
        assert_eq!(encode_key(&key(KeyCode::F(5), KeyModifiers::NONE), false).unwrap(), b"\x1b[15~");
    }

    fn parser_total_scrollback(parser: &mut vt100::Parser) -> usize {
        let saved = parser.screen().scrollback();
        parser.set_scrollback(usize::MAX / 2);
        let total = parser.screen().scrollback();
        parser.set_scrollback(saved);
        total
    }

    fn test_parser(rows: u16, cols: u16, scrollback: usize) -> vt100::Parser {
        vt100::Parser::new(rows, cols, scrollback)
    }

    #[test]
    fn selection_coordinates_stay_anchored_across_scrollback() {
        // 4 visible rows, 10 lines written => 7 lines in scrollback and
        // L7/L8/L9/blank on the live screen.
        assert_eq!(full_buffer_row(7, 0, 0), 7);
        assert_eq!(full_buffer_row(7, 3, 0), 4);
        // Content that was at viewport row 0 with scroll=0 is at viewport row
        // 3 after scrolling up three lines: the full-buffer row is unchanged.
        assert_eq!(full_buffer_row(7, 0, 0), full_buffer_row(7, 3, 3));
    }

    #[test]
    fn extracts_selection_text_across_scrollback_rows() {
        let mut parser = test_parser(4, 20, 100);
        for i in 0..10 {
            parser.process(format!("line {i}\r\n").as_bytes());
        }
        let total = parser_total_scrollback(&mut parser);
        assert_eq!(total, 7);
        let out = extract_selection_text(&mut parser, total, 4, 20, 1, 0, 7, 5);
        assert_eq!(
            out,
            "line 1\nline 2\nline 3\nline 4\nline 5\nline 6\nline 7"
        );
    }

    #[test]
    fn shift_extension_keeps_existing_selection_in_both_directions() {
        // Existing selection spans rows 10..12. Extending downward to row 35
        // keeps row 10 as the anchor; extending upward to row 5 keeps row 12.
        let (anchor, head) = extend_selection((10, 0), (12, 4), (35, 2));
        assert_eq!(anchor, (10, 0));
        assert_eq!(head, (35, 2));

        let (anchor, head) = extend_selection((10, 0), (12, 4), (5, 7));
        assert_eq!(anchor, (12, 4));
        assert_eq!(head, (5, 7));
    }

    #[test]
    fn finds_word_and_line_bounds() {
        let mut parser = test_parser(4, 20, 0);
        parser.process(b"  hello world   \r\nsecond line\r\nx\r\n");
        let screen = parser.screen();
        assert_eq!(word_bounds(screen, 0, 5), Some((0, 2, 6)));
        assert_eq!(word_bounds(screen, 0, 9), Some((0, 8, 12)));
        assert_eq!(word_bounds(screen, 0, 1), None);
        assert_eq!(line_bounds(screen, 0), Some((0, 12)));
        assert_eq!(line_bounds(screen, 1), Some((1, 10)));
        assert_eq!(line_bounds(screen, 2), Some((2, 0)));
        assert_eq!(line_bounds(screen, 3), None);
    }
}
