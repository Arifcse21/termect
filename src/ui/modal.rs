use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::Frame;
use unicode_width::UnicodeWidthChar;

use crate::app::{App, Confirm, Focus, FormState, Hit, JobState, Modal, ModalTextState};
use crate::input::Action;
use crate::sftp::TransferKind;
use crate::theme::Theme;
use crate::tunnel::TunnelStatus;
use crate::util;

use super::{centered, chip, display_width, fill, popup_frame, put, put_right, wrap_text};

// ---------------------------------------------------------------------------
// Dispatcher
// ---------------------------------------------------------------------------

pub fn render(app: &mut App, f: &mut Frame, area: Rect, theme: &Theme) {
    let mut modal = std::mem::replace(&mut app.modal, Modal::None);
    let mut hits: Vec<(Rect, Hit)> = Vec::new();
    let mut cursor: Option<(u16, u16)> = None;
    match &mut modal {
        Modal::None => {}
        Modal::Help => render_help(app, f, area, theme, &mut hits),
        Modal::Message { title, body, error } => {
            render_message(
                f,
                area,
                title,
                body,
                *error,
                theme,
                &mut hits,
                &mut app.modal_text,
            )
        }
        Modal::Confirm(c) => render_confirm(f, area, c, theme, &mut hits),
        Modal::Update(info) => render_update(f, area, info, theme, &mut hits),
        Modal::Tunnels => render_tunnels(app, f, area, theme, &mut hits),
        Modal::Form(form) => render_form(f, area, form, theme, &mut hits, &mut cursor),
    }
    app.modal = modal;
    app.hits.extend(hits);
    if let Some(c) = cursor {
        app.cursor_override = Some(c);
    }
}

// ---------------------------------------------------------------------------
// Help
// ---------------------------------------------------------------------------

fn help_colors(theme: &Theme) -> (Style, Style, Style, Style, Style) {
    let bg = theme.menu_bg;
    let title = Style::default().bg(bg).fg(theme.accent).add_modifier(Modifier::BOLD);
    let section = Style::default().bg(bg).fg(theme.warn).add_modifier(Modifier::BOLD);
    let chord = Style::default().bg(bg).fg(theme.accent2).add_modifier(Modifier::BOLD);
    let fg = Style::default().bg(bg).fg(theme.menu_fg);
    let dim = Style::default().bg(bg).fg(theme.dim);
    (title, section, chord, fg, dim)
}

fn render_help(app: &App, f: &mut Frame, area: Rect, theme: &Theme, hits: &mut Vec<(Rect, Hit)>) {
    let (s_title, s_section, s_chord, s_fg, s_dim) = help_colors(theme);

    let curated: &[(Action, &str)] = &[
        (Action::Help, "this help"),
        (Action::Palette, "command palette"),
        (Action::NewTab, "new local tab"),
        (Action::NewSession, "new saved session…"),
        (Action::QuickConnect, "quick connect…"),
        (Action::CloseTab, "close focused pane/tab"),
        (Action::SplitDown, "split pane down"),
        (Action::SplitRight, "split pane right"),
        (Action::NextPane, "focus next split pane"),
        (Action::PrevPane, "focus previous split pane"),
        (Action::Reconnect, "reconnect pane"),
        (Action::NextTab, "next workspace"),
        (Action::PrevTab, "previous workspace"),
        (Action::ToggleSidebar, "toggle sessions sidebar"),
        (Action::ToggleFiles, "toggle SFTP/S3 browser"),
        (Action::FocusNext, "cycle sidebar/terminal/files focus"),
        (Action::Tunnels, "port-forwarding tunnels"),
        (Action::ImportSshConfig, "import ~/.ssh/config"),
        (Action::ToggleMulti, "multi-exec broadcast"),
        (Action::ToggleLog, "session logging"),
        (Action::ToggleTheme, "cycle color theme"),
        (Action::ClearScrollback, "clear scrollback"),
        (Action::Copy, "copy selection"),
        (Action::Upload, "upload (SFTP/S3)"),
        (Action::Download, "download (SFTP/S3)"),
        (Action::Quit, "quit Termect"),
    ];
    let items: Vec<(String, String)> = curated
        .iter()
        .filter_map(|(a, label)| app.keymap.shortcut(a).map(|s| (s, (*label).to_string())))
        .collect();

    let w = area
        .width
        .saturating_sub(4)
        .min(102)
        .max(20.min(area.width));
    let w = w.min(area.width);
    let inner_w = w.saturating_sub(2) as usize;
    let pad_inner = inner_w.saturating_sub(2);

    // Build content lines as lists of styled segments.
    let mut lines: Vec<Vec<(String, Style)>> = Vec::new();
    lines.push(vec![("Termect — keys & mouse".to_string(), s_title)]);
    lines.push(vec![]);

    let two_col = pad_inner >= 58 && items.len() > 1;
    if two_col {
        let col_w = (pad_inner - 3) / 2;
        let chord_w = items
            .iter()
            .map(|(c, _)| display_width(c) as usize)
            .max()
            .unwrap_or(8)
            .min(16)
            + 1;
        let label_w = col_w.saturating_sub(chord_w + 1).max(4);
        let mut i = 0;
        while i < items.len() {
            let mut segs: Vec<(String, Style)> = Vec::new();
            for c in 0..2 {
                if let Some((chord, label)) = items.get(i + c) {
                    let cpart = util::pad(chord, chord_w);
                    let lpart = util::pad(label, if c == 0 { label_w + 2 } else { label_w });
                    segs.push((cpart, s_chord));
                    segs.push((lpart, s_fg));
                }
            }
            lines.push(segs);
            i += 2;
        }
    } else {
        let chord_w = items
            .iter()
            .map(|(c, _)| display_width(c) as usize)
            .max()
            .unwrap_or(8)
            .min(16)
            + 1;
        for (chord, label) in &items {
            let cpart = util::pad(chord, chord_w);
            let lpart = util::truncate(label, pad_inner.saturating_sub(chord_w));
            lines.push(vec![(cpart, s_chord), (lpart, s_fg)]);
        }
    }

    lines.push(vec![]);
    lines.push(vec![("Leader key".to_string(), s_section)]);
    let leader = app
        .keymap
        .leader()
        .map(|c| c.display())
        .unwrap_or_else(|| "Ctrl+B".to_string());
    let leader_text = format!(
        "{leader} then: t new tab · n new session · o quick connect · w close pane/tab · v split right · - split down · ] next pane · [ previous pane · p palette · s sidebar · f files · m multi-exec · l logging · r reconnect · g tunnels · e focus files · h help · q quit · 1–9 or ←/→ switch workspaces"
    );
    for l in wrap_text(&leader_text, pad_inner.max(10)) {
        lines.push(vec![(l, s_fg)]);
    }

    lines.push(vec![]);
    lines.push(vec![("Mouse".to_string(), s_section)]);
    for l in wrap_text(
        "Click workspace tabs, sidebar folders/sessions, files and menu items. Click a folder to collapse or expand it. Double-click a session or file to open it (RDP/VNC sessions launch on single click); middle-click a tab to close its workspace. Drag a workspace tab onto the top, bottom, left or right edge of a visible pane to split; drop in the middle to cancel. Drag the divider between panes to resize. Click a pane header or terminal to focus it; click × in a pane header to close that pane. Drag over terminal text to select; dragging to the top/bottom edge auto-scrolls scrollback while extending the selection. Copy with Ctrl+Shift+C; triple-click selects a line. Shift+drag extends an existing selection even after scrolling. Wheel scrolls the pane under the pointer and lists. Hold Shift over a mouse-aware terminal app to send events to the app and select text instead.",
        pad_inner.max(10),
    ) {
        lines.push(vec![(l, s_fg)]);
    }

    lines.push(vec![]);
    lines.push(vec![("Clipboard & forms".to_string(), s_section)]);
    for l in wrap_text(
        "Copy: select text then Ctrl+Shift+C (system clipboard via wl-clipboard/xclip/xsel, OSC 52 fallback). Paste: Ctrl+Shift+V (or terminal bracketed paste) — works in terminals, forms and palette. In forms: Tab/↑↓ move, ←→ edit or change choices, Enter submit, Esc cancel, Ctrl+U clear a field.",
        pad_inner.max(10),
    ) {
        lines.push(vec![(l, s_fg)]);
    }

    let want_h = (lines.len() as u16).saturating_add(5).min(area.height.saturating_sub(2).max(8));
    let rect = centered(area, w, want_h.max(8).min(area.height));
    let inner = popup_frame(f, rect, "Help & shortcuts", theme.border_focus, theme);
    if inner.width < 8 || inner.height < 3 {
        return;
    }
    let buf = f.buffer_mut();
    let content_h = inner.height.saturating_sub(2) as usize; // blank + button row
    for (idx, segs) in lines.iter().enumerate() {
        if idx >= content_h {
            break;
        }
        let y = inner.y + idx as u16;
        let mut x = inner.x + 1;
        let mut remaining = inner.width.saturating_sub(2);
        for (txt, st) in segs {
            if remaining == 0 {
                break;
            }
            let wseg = display_width(txt).min(remaining);
            put(buf, x, y, remaining, txt, *st);
            x += wseg;
            remaining -= wseg;
        }
    }
    let by = inner.bottom().saturating_sub(1);
    let primary = Style::default()
        .bg(theme.accent)
        .fg(theme.bg)
        .add_modifier(Modifier::BOLD);
    let br = chip(buf, inner.x + 1, by, inner.right(), "Close (Esc)", primary);
    if br.width > 0 {
        hits.push((br, Hit::ModalButton(0)));
    }
    let hint = "Esc / Enter / q closes this help";
    if inner.width > 40 {
        put_right(
            buf,
            inner.right().saturating_sub(1),
            by,
            inner.width / 2,
            hint,
            s_dim,
        );
    }
}

// ---------------------------------------------------------------------------
// Message
// ---------------------------------------------------------------------------

fn draw_message_line(
    buf: &mut ratatui::buffer::Buffer,
    x: u16,
    y: u16,
    max_w: u16,
    line: &str,
    base: Style,
    selected: Style,
    sel_range: Option<(usize, usize)>,
) {
    if max_w == 0 {
        return;
    }
    let end_x = x.saturating_add(max_w);
    let mut cur_x = x;
    for (i, ch) in line.chars().enumerate() {
        if cur_x >= end_x {
            break;
        }
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        if cw == 0 {
            continue;
        }
        let style = match sel_range {
            Some((from, to)) if i >= from && i <= to => selected,
            _ => base,
        };
        let mut bytes = [0u8; 4];
        let glyph = ch.encode_utf8(&mut bytes);
        put(buf, cur_x, y, end_x.saturating_sub(cur_x), glyph, style);
        cur_x = cur_x.saturating_add(cw);
    }
}

fn render_message(
    f: &mut Frame,
    area: Rect,
    title: &str,
    body: &str,
    error: bool,
    theme: &Theme,
    hits: &mut Vec<(Rect, Hit)>,
    text_state: &mut ModalTextState,
) {
    let w = 70u16
        .min(area.width.saturating_sub(4).max(20.min(area.width)))
        .min(area.width)
        .max(20.min(area.width));
    let wrap_w = w.saturating_sub(6).max(10) as usize;
    let body_lines = wrap_text(body, wrap_w);
    let want_h = (body_lines.len() as u16).saturating_add(6);
    let h = want_h
        .min(area.height.saturating_sub(2).max(6.min(area.height)))
        .max(6.min(area.height));
    let rect = centered(area, w, h);
    let border = if error { theme.err } else { theme.info };
    let inner = popup_frame(f, rect, title, border, theme);
    if inner.width < 8 || inner.height < 2 {
        return;
    }
    let max_body = inner.height.saturating_sub(3) as usize;
    let pad_x = 1.min(inner.width);
    let body_x = inner.x + pad_x;
    let body_w = inner.width.saturating_sub(pad_x + 1);
    text_state.lines = body_lines.into_iter().take(max_body).collect();
    text_state.rect = Rect::new(body_x, inner.y, body_w, text_state.lines.len() as u16);

    let body_style = Style::default()
        .bg(theme.menu_bg)
        .fg(if error { theme.fg } else { theme.menu_fg });
    let selected_style = Style::default()
        .bg(theme.selection_bg)
        .fg(theme.selection_fg);
    let selection = text_state.selection;
    let buf = f.buffer_mut();
    for (i, line) in text_state.lines.iter().enumerate() {
        let y = inner.y + i as u16;
        let char_count = line.chars().count();
        let sel_range = selection.and_then(|sel| {
            if char_count == 0 {
                return None;
            }
            let ((sl, sc), (el, ec)) = sel.ordered();
            if i < sl || i > el {
                return None;
            }
            let from = if i == sl { sc.min(char_count - 1) } else { 0 };
            let to = if i == el {
                ec.min(char_count - 1)
            } else {
                char_count - 1
            };
            (from <= to).then_some((from, to))
        });
        draw_message_line(
            buf,
            body_x,
            y,
            body_w,
            line,
            body_style,
            selected_style,
            sel_range,
        );
    }
    if inner.height >= 3 {
        let by = inner.bottom().saturating_sub(1);
        let primary = Style::default()
            .bg(if error { theme.err } else { theme.accent })
            .fg(theme.bg)
            .add_modifier(Modifier::BOLD);
        let br = chip(buf, inner.x + 1, by, inner.right(), "OK (Enter)", primary);
        if br.width > 0 {
            hits.push((br, Hit::ModalButton(0)));
        }
        if inner.width > 36 {
            let hint = if inner.width > 50 {
                "Drag to select · Esc / Enter closes"
            } else {
                "Esc / Enter closes"
            };
            put_right(
                buf,
                inner.right().saturating_sub(1),
                by,
                inner.width / 2,
                hint,
                Style::default().bg(theme.menu_bg).fg(theme.dim),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Confirm
// ---------------------------------------------------------------------------

fn render_confirm(
    f: &mut Frame,
    area: Rect,
    c: &Confirm,
    theme: &Theme,
    hits: &mut Vec<(Rect, Hit)>,
) {
    let w = 66u16
        .min(area.width.saturating_sub(4).max(20.min(area.width)))
        .min(area.width)
        .max(20.min(area.width));
    let wrap_w = w.saturating_sub(6).max(10) as usize;
    let body_lines = wrap_text(&c.body, wrap_w);
    let want_h = (body_lines.len() as u16).saturating_add(7);
    let h = want_h
        .min(area.height.saturating_sub(2).max(6.min(area.height)))
        .max(6.min(area.height));
    let rect = centered(area, w, h);
    let inner = popup_frame(f, rect, &c.title, theme.warn, theme);
    if inner.width < 10 || inner.height < 2 {
        return;
    }
    let buf = f.buffer_mut();
    let max_body = inner.height.saturating_sub(4) as usize;
    let body_style = Style::default().bg(theme.menu_bg).fg(theme.menu_fg);
    for (i, line) in body_lines.iter().take(max_body).enumerate() {
        let y = inner.y + i as u16;
        let pad_x = 1.min(inner.width);
        put(
            buf,
            inner.x + pad_x,
            y,
            inner.width.saturating_sub(pad_x + 1),
            line,
            body_style,
        );
    }
    if inner.height >= 3 {
        let by = inner.bottom().saturating_sub(1);
        let mut bx = inner.x + 1;
        let primary = Style::default()
            .bg(theme.accent)
            .fg(theme.bg)
            .add_modifier(Modifier::BOLD);
        let secondary = Style::default().bg(theme.panel_alt).fg(theme.fg);
        let r1 = chip(buf, bx, by, inner.right(), "[ Confirm (y) ]", primary);
        if r1.width > 0 {
            hits.push((r1, Hit::ModalButton(0)));
            bx = r1.right().saturating_add(1);
        }
        let r2 = chip(buf, bx, by, inner.right(), "[ Cancel (Esc) ]", secondary);
        if r2.width > 0 {
            hits.push((r2, Hit::ModalButton(1)));
            bx = r2.right().saturating_add(1);
        }
        let hint = "y confirm · n cancel";
        let hint_w = inner.right().saturating_sub(1).saturating_sub(bx);
        if hint_w > 10 {
            put_right(
                buf,
                inner.right().saturating_sub(1),
                by,
                hint_w,
                hint,
                Style::default().bg(theme.menu_bg).fg(theme.dim),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Update available
// ---------------------------------------------------------------------------

fn render_update(
    f: &mut Frame,
    area: Rect,
    info: &crate::update::UpdateInfo,
    theme: &Theme,
    hits: &mut Vec<(Rect, Hit)>,
) {
    let w = 76u16
        .min(area.width.saturating_sub(4).max(20.min(area.width)))
        .min(area.width)
        .max(20.min(area.width));
    let wrap_w = w.saturating_sub(6).max(10) as usize;
    let install_dir = crate::update::current_install_dir();
    let body = crate::update::update_body(info, install_dir.as_deref());
    let body_lines = wrap_text(&body, wrap_w);
    let want_h = (body_lines.len() as u16).saturating_add(7);
    let h = want_h
        .min(area.height.saturating_sub(2).max(6.min(area.height)))
        .max(6.min(area.height));
    let rect = centered(area, w, h);
    let inner = popup_frame(f, rect, "Update available", theme.info, theme);
    if inner.width < 10 || inner.height < 2 {
        return;
    }
    let buf = f.buffer_mut();
    let max_body = inner.height.saturating_sub(4) as usize;
    let body_style = Style::default().bg(theme.menu_bg).fg(theme.menu_fg);
    for (i, line) in body_lines.iter().take(max_body).enumerate() {
        let y = inner.y + i as u16;
        let pad_x = 1.min(inner.width);
        put(
            buf,
            inner.x + pad_x,
            y,
            inner.width.saturating_sub(pad_x + 1),
            line,
            body_style,
        );
    }
    if inner.height >= 3 {
        let by = inner.bottom().saturating_sub(1);
        let mut bx = inner.x + 1;
        let primary = Style::default()
            .bg(theme.accent)
            .fg(theme.bg)
            .add_modifier(Modifier::BOLD);
        let secondary = Style::default().bg(theme.panel_alt).fg(theme.fg);
        let r1 = chip(buf, bx, by, inner.right(), "[ Update (Enter) ]", primary);
        if r1.width > 0 {
            hits.push((r1, Hit::ModalButton(0)));
            bx = r1.right().saturating_add(1);
        }
        let r2 = chip(buf, bx, by, inner.right(), "[ Cancel (Esc) ]", secondary);
        if r2.width > 0 {
            hits.push((r2, Hit::ModalButton(1)));
            bx = r2.right().saturating_add(1);
        }
        let hint = "Enter update · Esc cancel";
        let hint_w = inner.right().saturating_sub(1).saturating_sub(bx);
        if hint_w > 10 {
            put_right(
                buf,
                inner.right().saturating_sub(1),
                by,
                hint_w,
                hint,
                Style::default().bg(theme.menu_bg).fg(theme.dim),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Tunnels manager
// ---------------------------------------------------------------------------

fn render_tunnels(
    app: &App,
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    hits: &mut Vec<(Rect, Hit)>,
) {
    let w = area
        .width
        .saturating_sub(4)
        .min(94)
        .max(34.min(area.width))
        .min(area.width);
    let n = app.tunnels.tunnels.len();
    let want_h = (n as u16 * 2).saturating_add(9);
    let h = want_h
        .min(area.height.saturating_sub(2).max(9.min(area.height)))
        .max(9.min(area.height));
    let rect = centered(area, w, h);
    let inner = popup_frame(
        f,
        rect,
        "Port-forwarding tunnels",
        theme.border_focus,
        theme,
    );
    if inner.width < 12 || inner.height < 5 {
        return;
    }
    let buf = f.buffer_mut();
    let mut local_hits: Vec<(Rect, Hit)> = Vec::new();

    let dim = Style::default().bg(theme.menu_bg).fg(theme.dim);
    let fg = Style::default().bg(theme.menu_bg).fg(theme.fg);

    // Hint row.
    let hint_y = inner.y;
    put(
        buf,
        inner.x,
        hint_y,
        inner.width,
        " Enter/Space toggle · n new · e edit · d delete · Esc close",
        dim,
    );

    let buttons_y = inner.bottom().saturating_sub(2);
    let help_y = inner.bottom().saturating_sub(1);
    let list_top = inner.y.saturating_add(1);
    let list_bottom = buttons_y.saturating_sub(1);
    let list_rect = Rect::new(
        inner.x,
        list_top,
        inner.width,
        list_bottom.saturating_sub(list_top),
    );

    if n == 0 {
        put(
            buf,
            list_rect.x + 1,
            list_rect.y,
            list_rect.width.saturating_sub(2),
            "No tunnels configured yet. Press n or click “New tunnel” to add one.",
            fg,
        );
        if list_rect.height >= 2 {
            put(
                buf,
                list_rect.x + 1,
                list_rect.y + 1,
                list_rect.width.saturating_sub(2),
                "Tunnels reuse an SSH session's keys or stored password; active ones stay up until stopped.",
                dim,
            );
        }
    } else if list_rect.height >= 2 && list_rect.width > 8 {
        let sel = app.tunnel_sel.min(n - 1);
        let list_h = list_rect.height as usize;
        let mut start = 0usize;
        if sel * 2 + 2 > list_h && list_h >= 2 {
            start = (sel + 1).saturating_sub(list_h / 2);
        }
        let start = start.min(sel);
        let mut line_y = list_rect.y;
        for idx in start..n {
            if line_y + 2 > list_rect.bottom() {
                break;
            }
            let t = &app.tunnels.tunnels[idx];
            let is_sel = idx == sel;
            let row_rect = Rect::new(list_rect.x, line_y, list_rect.width, 2);
            let row_bg = if is_sel {
                theme.selection_bg
            } else {
                theme.panel
            };
            let row_fg = if is_sel { theme.selection_fg } else { theme.fg };
            let row_dim = if is_sel { theme.selection_fg } else { theme.dim };
            fill(buf, row_rect, Style::default().bg(row_bg).fg(row_fg));

            let status = app.tunnel_mgr.status(&t.id);
            let (sym, sym_color) = match &status {
                TunnelStatus::Running => ("●", theme.ok),
                TunnelStatus::Failed(_) => ("✕", theme.err),
                TunnelStatus::Stopped => ("○", theme.dim),
            };
            put(
                buf,
                list_rect.x,
                line_y,
                2,
                sym,
                Style::default()
                    .bg(row_bg)
                    .fg(if is_sel { theme.selection_fg } else { sym_color })
                    .add_modifier(Modifier::BOLD),
            );

            let del_w = 5u16.min(list_rect.width / 3);
            let name_max = list_rect.width.saturating_sub(2 + del_w + 1);
            let name = util::truncate(&t.name, name_max.max(1) as usize);
            put(
                buf,
                list_rect.x + 2,
                line_y,
                name_max.max(1),
                &name,
                Style::default()
                    .bg(row_bg)
                    .fg(row_fg)
                    .add_modifier(Modifier::BOLD),
            );

            // Delete chip at the right of line 0.
            if del_w >= 4 {
                let del_rect = Rect::new(list_rect.right() - del_w, line_y, del_w, 1);
                let del_style = if is_sel {
                    Style::default().bg(theme.err).fg(theme.bg).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().bg(theme.panel_alt).fg(theme.err)
                };
                fill(buf, del_rect, del_style);
                put(buf, del_rect.x, del_rect.y, del_rect.width, " del ", del_style);
                local_hits.push((row_rect, Hit::TunnelRow(t.id.clone())));
                local_hits.push((del_rect, Hit::TunnelDelete(t.id.clone())));
            } else {
                local_hits.push((row_rect, Hit::TunnelRow(t.id.clone())));
            }

            // Line 1: forward summary, session name, and failure detail.
            let session_name = app
                .sessions
                .get(&t.session_id)
                .map(|s| s.display_name())
                .unwrap_or_else(|| "missing session".to_string());
            let info = format!("  {} · via {}", t.summary(), session_name);
            let fail_msg = match &status {
                TunnelStatus::Failed(m) => Some(m.clone()),
                _ => None,
            };
            let msg_max = list_rect.width / 2;
            let info_w = if fail_msg.is_some() {
                list_rect.width.saturating_sub(msg_max + 2)
            } else {
                list_rect.width.saturating_sub(1)
            };
            put(
                buf,
                list_rect.x,
                line_y + 1,
                info_w.max(1),
                &info,
                Style::default().bg(row_bg).fg(row_dim),
            );
            if let Some(msg) = fail_msg {
                let text = format!("✕ {}", util::truncate(&msg, msg_max.saturating_sub(3) as usize));
                put_right(
                    buf,
                    list_rect.right().saturating_sub(1),
                    line_y + 1,
                    msg_max,
                    &text,
                    Style::default()
                        .bg(row_bg)
                        .fg(if is_sel { theme.selection_fg } else { theme.err }),
                );
            }
            if !is_sel {
                // subtle separator between rows
                if line_y + 2 < list_rect.bottom() {
                    let sep = "─".repeat(list_rect.width as usize);
                    put(
                        buf,
                        list_rect.x,
                        line_y + 2,
                        list_rect.width,
                        &sep,
                        Style::default().fg(theme.border).bg(theme.menu_bg),
                    );
                }
            }
            line_y = line_y.saturating_add(3);
        }
    }

    // Buttons.
    let mut bx = inner.x;
    let primary = Style::default()
        .bg(theme.accent)
        .fg(theme.bg)
        .add_modifier(Modifier::BOLD);
    let secondary = Style::default().bg(theme.panel_alt).fg(theme.fg);
    let r1 = chip(buf, bx, buttons_y, inner.right(), "＋ New tunnel", primary);
    if r1.width > 0 {
        local_hits.push((r1, Hit::TunnelNew));
        bx = r1.right().saturating_add(1);
    }
    let r2 = chip(buf, bx, buttons_y, inner.right(), "Close", secondary);
    if r2.width > 0 {
        local_hits.push((r2, Hit::TunnelClose));
    }
    put(
        buf,
        inner.x,
        help_y,
        inner.width,
        " Logs: cache_dir/tunnels/*.log · Auto-start tunnels launch with Termect",
        Style::default().bg(theme.menu_bg).fg(theme.dim),
    );

    hits.extend(local_hits);
}

// ---------------------------------------------------------------------------
// Transfers
// ---------------------------------------------------------------------------

pub(super) fn render_transfers(
    app: &mut App,
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    hits: &mut Vec<(Rect, Hit)>,
) {
    let focused = app.focus == Focus::Transfers;
    let n = app.jobs.len();
    if n == 0 {
        app.transfer_sel = 0;
    } else if app.transfer_sel >= n {
        app.transfer_sel = n - 1;
    }
    let w = 90u16
        .min(area.width.saturating_sub(4).max(24.min(area.width)))
        .min(area.width);
    let max_h = area.height.saturating_sub(2).max(8.min(area.height));
    let want_h = if n == 0 {
        10
    } else {
        (n as u16).saturating_mul(4).saturating_add(4)
    };
    let h = want_h.min(max_h).max(8.min(area.height));
    let rect = centered(area, w, h);
    let border = if focused {
        theme.border_focus
    } else {
        theme.border
    };
    let inner = popup_frame(f, rect, "Transfers", border, theme);
    if inner.width < 24 || inner.height < 4 {
        return;
    }
    let bg = theme.menu_bg;
    let bottom_y = inner.bottom().saturating_sub(1);
    let list_y = inner.y.saturating_add(1);
    let list_h = bottom_y.saturating_sub(list_y);
    let rows_per_job = 4u16;
    let visible_jobs = (list_h / rows_per_job).max(1) as usize;
    let sel = app.transfer_sel;
    let mut start_job = if n > 0 && sel >= visible_jobs {
        sel + 1 - visible_jobs
    } else {
        0
    };
    if n > visible_jobs {
        start_job = start_job.min(n - visible_jobs);
    } else {
        start_job = 0;
    }

    let running_n = app
        .jobs
        .iter()
        .filter(|j| matches!(j.state, JobState::Running))
        .count();
    let top = if focused {
        if running_n > 0 {
            format!("  {running_n} running · ↑↓ select · x cancel selected · Esc close")
        } else {
            "  Recent transfers · ↑↓ select · Esc close".to_string()
        }
    } else if running_n > 0 {
        format!("  {running_n} running · click ✕ to cancel · F6 focus")
    } else {
        "  Recent transfers · F6 focus".to_string()
    };
    let mut local_hits: Vec<(Rect, Hit)> = vec![(rect, Hit::TransferPanel)];
    {
        let buf = f.buffer_mut();
        put(
            buf,
            inner.x,
            inner.y,
            inner.width,
            &top,
            Style::default().bg(bg).fg(theme.dim),
        );

        if n == 0 {
            if list_h >= 2 {
                put(
                    buf,
                    inner.x + 2,
                    list_y + 1,
                    inner.width.saturating_sub(4),
                    "No active or recent transfers.",
                    Style::default().bg(bg).fg(theme.dim),
                );
            }
        } else {
            let end_job = (start_job + visible_jobs).min(n);
            for j in start_job..end_job {
                let job = &app.jobs[j];
                let selected = j == sel;
                let yy = list_y + ((j - start_job) as u16) * rows_per_job;
                if yy + 2 >= bottom_y {
                    break;
                }
                let row_bg = if selected { theme.panel_alt } else { bg };
                let row0 = Rect::new(inner.x, yy, inner.width, 1);
                fill(buf, row0, Style::default().bg(row_bg).fg(theme.menu_fg));
                local_hits.push((
                    Rect::new(inner.x, yy, inner.width, 3.min(bottom_y.saturating_sub(yy))),
                    Hit::TransferRow(j),
                ));

                let prefix = if selected { "▸ " } else { "  " };
                let icon = match job.kind {
                    TransferKind::Upload => "↑",
                    TransferKind::Download => "↓",
                };
                let prefix_text = format!("{prefix}{icon} ");
                let prefix_w = display_width(&prefix_text);
                put(
                    buf,
                    inner.x,
                    yy,
                    inner.width,
                    &prefix_text,
                    Style::default()
                        .bg(row_bg)
                        .fg(if selected { theme.accent } else { theme.dim })
                        .add_modifier(Modifier::BOLD),
                );

                let status_text = match &job.state {
                    JobState::Running => {
                        if job.cancelling {
                            "cancelling…"
                        } else {
                            ""
                        }
                    }
                    JobState::Done(_) => "✓ completed",
                    JobState::Failed(_) => "✕ failed",
                    JobState::Cancelled => "cancelled",
                };
                let show_cancel = matches!(job.state, JobState::Running) && !job.cancelling;
                let chip_label = "[ ✕ cancel ]";
                let chip_w = display_width(chip_label) + 2;
                let mut right_reserved = 0u16;
                if show_cancel {
                    let chip_x = inner.right().saturating_sub(chip_w.min(inner.width));
                    let cr = chip(
                        buf,
                        chip_x,
                        yy,
                        inner.right(),
                        chip_label,
                        Style::default()
                            .bg(theme.err)
                            .fg(theme.bg)
                            .add_modifier(Modifier::BOLD),
                    );
                    if cr.width > 0 {
                        local_hits.push((cr, Hit::TransferCancel(job.id)));
                    }
                    right_reserved = cr.width.saturating_add(1);
                } else if !status_text.is_empty() {
                    let sw = display_width(status_text).min(inner.width.saturating_sub(2));
                    let st_color = match &job.state {
                        JobState::Done(_) => theme.ok,
                        JobState::Failed(_) => theme.err,
                        JobState::Cancelled => theme.warn,
                        JobState::Running => theme.warn,
                    };
                    let style = Style::default().bg(row_bg).fg(st_color).add_modifier(
                        if matches!(job.state, JobState::Done(_)) {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        },
                    );
                    put_right(buf, inner.right(), yy, sw, status_text, style);
                    right_reserved = sw.saturating_add(1);
                }

                let label_avail = inner.width.saturating_sub(prefix_w.saturating_add(right_reserved));
                if label_avail > 0 {
                    let label = util::truncate(&job.label, label_avail as usize);
                    put(
                        buf,
                        inner.x + prefix_w,
                        yy,
                        label_avail,
                        &label,
                        Style::default()
                            .bg(row_bg)
                            .fg(if selected { theme.accent } else { theme.menu_fg })
                            .add_modifier(Modifier::BOLD),
                    );
                }

                let p = &job.progress;
                let detail = match &job.state {
                    JobState::Running => {
                        if p.scanning {
                            format!(
                                "  ↳ {}",
                                if p.current_file.is_empty() {
                                    "Scanning…"
                                } else {
                                    p.current_file.as_str()
                                }
                            )
                        } else if p.current_file.is_empty() {
                            "  ↳ Preparing transfer…".to_string()
                        } else if p.files_total > 0 {
                            format!(
                                "  ↳ {}  ·  file {}/{}",
                                p.current_file,
                                p.current_index.max(1),
                                p.files_total
                            )
                        } else {
                            format!("  ↳ {}", p.current_file)
                        }
                    }
                    JobState::Done(_) => format!(
                        "  ✓ Completed · {} file(s) · {}",
                        p.files_total,
                        util::human_bytes(p.total_bytes)
                    ),
                    JobState::Cancelled => format!(
                        "  ✕ Cancelled · {} of {} file(s) transferred",
                        p.files_done, p.files_total
                    ),
                    JobState::Failed(e) => format!("  ✕ {e}"),
                };
                let detail_color = match &job.state {
                    JobState::Running => theme.menu_fg,
                    JobState::Done(_) => theme.ok,
                    JobState::Failed(_) => theme.err,
                    JobState::Cancelled => theme.warn,
                };
                put(
                    buf,
                    inner.x,
                    yy + 1,
                    inner.width,
                    &detail,
                    Style::default().bg(bg).fg(detail_color),
                );

                let pct = if matches!(job.state, JobState::Done(_)) {
                    100
                } else {
                    p.percent()
                };
                let bar_color = match &job.state {
                    JobState::Done(_) => theme.ok,
                    JobState::Failed(_) => theme.err,
                    JobState::Cancelled => theme.warn,
                    JobState::Running => {
                        if job.cancelling {
                            theme.warn
                        } else {
                            theme.accent
                        }
                    }
                };
                let bar_x = inner.x + 2;
                let bar_avail = inner.width.saturating_sub(2);
                let suffix = if p.scanning && matches!(job.state, JobState::Running) {
                    " preparing…".to_string()
                } else {
                    format!(
                        " {:>3}%  {} / {}",
                        pct,
                        util::human_bytes(p.bytes_done.min(p.total_bytes)),
                        util::human_bytes(p.total_bytes)
                    )
                };
                let suffix_w = display_width(&suffix);
                let bar_max = 36u16;
                let bar_w = if bar_avail > suffix_w.saturating_add(4) {
                    bar_avail
                        .saturating_sub(suffix_w.saturating_add(2))
                        .min(bar_max)
                        .max(6)
                } else {
                    0
                };
                let mut sx = bar_x;
                if bar_w >= 4 {
                    let filled_w = bar_w.saturating_sub(2);
                    let filled = ((filled_w as u32 * pct as u32 + 50) / 100) as u16;
                    put(
                        buf,
                        sx,
                        yy + 2,
                        1,
                        "[",
                        Style::default().bg(bg).fg(theme.border),
                    );
                    sx += 1;
                    if filled > 0 {
                        let s = "█".repeat(filled as usize);
                        put(
                            buf,
                            sx,
                            yy + 2,
                            filled,
                            &s,
                            Style::default().bg(bg).fg(bar_color),
                        );
                    }
                    if filled_w > filled {
                        let s = "░".repeat((filled_w - filled) as usize);
                        put(
                            buf,
                            sx + filled,
                            yy + 2,
                            filled_w - filled,
                            &s,
                            Style::default().bg(bg).fg(theme.border),
                        );
                    }
                    put(
                        buf,
                        sx + filled_w,
                        yy + 2,
                        1,
                        "]",
                        Style::default().bg(bg).fg(theme.border),
                    );
                    sx = sx.saturating_add(filled_w).saturating_add(1);
                }
                if sx < inner.right() {
                    put(
                        buf,
                        sx,
                        yy + 2,
                        inner.right().saturating_sub(sx),
                        &suffix,
                        Style::default().bg(bg).fg(theme.menu_fg),
                    );
                }
            }
        }

        let secondary = Style::default().bg(theme.panel_alt).fg(theme.menu_fg);
        let bx = inner.x + 1;
        let close_label = if focused {
            "[ Close (Esc) ]"
        } else {
            "[ Close ]"
        };
        let r = chip(buf, bx, bottom_y, inner.right(), close_label, secondary);
        if r.width > 0 {
            local_hits.push((r, Hit::TransferClose));
        }
        let hint = if focused {
            "↑↓ select · x cancel selected · click ✕ to cancel"
        } else {
            "click a row or F6 to focus · click ✕ to cancel"
        };
        let remaining = inner.right().saturating_sub(r.right().saturating_add(2));
        if remaining > 14 {
            put_right(
                buf,
                inner.right().saturating_sub(1),
                bottom_y,
                remaining,
                hint,
                Style::default().bg(bg).fg(theme.dim),
            );
        }
    }
    hits.extend(local_hits);
}

// ---------------------------------------------------------------------------
// Form
// ---------------------------------------------------------------------------

fn render_form(
    f: &mut Frame,
    area: Rect,
    form: &mut FormState,
    theme: &Theme,
    hits: &mut Vec<(Rect, Hit)>,
    cursor: &mut Option<(u16, u16)>,
) {
    let n = form.fields.len();
    let w = 78u16
        .min(area.width.saturating_sub(4).max(20.min(area.width)))
        .min(area.width)
        .max(20.min(area.width));
    let est_help = wrap_text(&form.help, w.saturating_sub(4).max(10) as usize).len();
    let extra_help = est_help.saturating_sub(2).min(3) as u16;
    let want_h = (n as u16)
        .min(10)
        .saturating_add(8)
        .saturating_add(extra_help);
    let max_h = area.height.saturating_sub(2).max(7.min(area.height));
    let h = want_h.min(max_h).max(7.min(area.height));
    let rect = centered(area, w, h);
    let inner = popup_frame(f, rect, &form.title, theme.border_focus, theme);
    if inner.width < 16 || inner.height < 4 {
        return;
    }

    // Wrap help and decide how many help rows fit.
    let max_help = 2usize + extra_help as usize;
    let mut help_lines = wrap_text(&form.help, inner.width.saturating_sub(2) as usize);
    if help_lines.len() > max_help {
        help_lines.truncate(max_help);
    }
    let mut help_take = help_lines.len() as u16;
    while help_take > 0 && inner.height < 1 + 1 + 1 + 1 + help_take + 1 {
        help_take -= 1;
    }
    let fields_h = inner
        .height
        .saturating_sub(1 + 1 + help_take + 1)
        .max(1);

    // Keep the focused field inside the visible window.
    if n > 0 {
        if form.focus >= n {
            form.focus = n - 1;
        }
        let fh = fields_h as usize;
        if form.focus < form.scroll {
            form.scroll = form.focus;
        }
        if form.focus >= form.scroll + fh {
            form.scroll = form.focus + 1 - fh;
        }
        let max_scroll = n.saturating_sub(fh);
        form.scroll = form.scroll.min(max_scroll);
    } else {
        form.scroll = 0;
    }

    let buf = f.buffer_mut();

    let fields_y = inner.y;
    let sep_y = fields_y.saturating_add(fields_h);
    let err_y = sep_y.saturating_add(1);
    let help_y = err_y.saturating_add(1);
    let buttons_y = inner.bottom().saturating_sub(1);

    // Column layout.
    let max_label = form
        .fields
        .iter()
        .map(|f| display_width(&f.label))
        .max()
        .unwrap_or(8);
    let prefix_w = 2u16;
    let avail_for_label = inner.width.saturating_sub(prefix_w + 10);
    let label_col = (max_label + 1)
        .min(avail_for_label)
        .max(4.min(inner.width.saturating_sub(prefix_w)));
    let value_x = inner.x + prefix_w + label_col;
    let value_w = inner.right().saturating_sub(value_x);

    // Fields.
    if n > 0 && fields_h > 0 && value_w >= 2 {
        let end = (form.scroll + fields_h as usize).min(n);
        for i in form.scroll..end {
            let fld = &form.fields[i];
            let yy = fields_y + (i - form.scroll) as u16;
            let is_focus = i == form.focus;
            let base_bg = if is_focus {
                theme.panel_alt
            } else {
                theme.menu_bg
            };
            let row = Rect::new(inner.x, yy, inner.width, 1);
            if is_focus {
                fill(
                    buf,
                    row,
                    Style::default().bg(base_bg).fg(theme.fg),
                );
            }
            hits.push((row, Hit::FormField(i)));

            // Focus marker.
            put(
                buf,
                inner.x,
                yy,
                prefix_w.min(inner.width),
                if is_focus { "▸ " } else { "  " },
                Style::default()
                    .bg(base_bg)
                    .fg(if is_focus { theme.accent } else { theme.dim })
                    .add_modifier(Modifier::BOLD),
            );
            // Label.
            let label = util::truncate(&fld.label, label_col.saturating_sub(1) as usize);
            put(
                buf,
                inner.x + prefix_w,
                yy,
                label_col,
                &label,
                Style::default()
                    .bg(base_bg)
                    .fg(if is_focus { theme.accent } else { theme.fg })
                    .add_modifier(if is_focus { Modifier::BOLD } else { Modifier::empty() }),
            );

            if fld.is_choice() {
                if value_w >= 4 {
                    let max_val = value_w.saturating_sub(4);
                    let arrow = Style::default()
                        .bg(base_bg)
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD);
                    let prev_rect = Rect::new(value_x, yy, 1, 1);
                    put(buf, value_x, yy, 1, "‹", arrow);
                    hits.push((prev_rect, Hit::FormChoicePrev(i)));
                    let val = fld.value_string();
                    let shown = util::truncate(&val, max_val as usize);
                    let vstyle = Style::default()
                        .bg(base_bg)
                        .fg(if is_focus { theme.info } else { theme.fg })
                        .add_modifier(Modifier::BOLD);
                    if max_val > 0 {
                        put(buf, value_x + 2, yy, max_val, &shown, vstyle);
                    }
                    let next_x = value_x + 2 + max_val + 1;
                    if next_x < inner.right() {
                        put(buf, next_x, yy, 1, "›", arrow);
                        hits.push((Rect::new(next_x, yy, 1, 1), Hit::FormChoiceNext(i)));
                    }
                }
            } else {
                let cursor_idx = fld.cursor.min(fld.value.len());
                let chars: Vec<char> = if fld.secret {
                    vec!['•'; fld.value.len()]
                } else {
                    fld.value.clone()
                };
                let vw = value_w as usize;
                let start = if vw > 0 && cursor_idx >= vw {
                    cursor_idx + 1 - vw
                } else {
                    0
                };
                if fld.value.is_empty() && !fld.placeholder.is_empty() {
                    put(
                        buf,
                        value_x,
                        yy,
                        value_w,
                        &fld.placeholder,
                        Style::default().bg(base_bg).fg(theme.dim),
                    );
                } else {
                    let shown: String = chars.iter().skip(start).collect();
                    put(
                        buf,
                        value_x,
                        yy,
                        value_w,
                        &shown,
                        Style::default().bg(base_bg).fg(if fld.secret {
                            theme.warn
                        } else {
                            theme.fg
                        }),
                    );
                }
                if is_focus && vw > 0 {
                    let off = cursor_idx
                        .saturating_sub(start)
                        .min(vw.saturating_sub(1)) as u16;
                    *cursor = Some((value_x + off, yy));
                }
            }
        }
    }

    // Separator above the footer.
    if sep_y < inner.bottom() {
        let line = "─".repeat(inner.width as usize);
        put(
            buf,
            inner.x,
            sep_y,
            inner.width,
            &line,
            Style::default().fg(theme.border).bg(theme.menu_bg),
        );
    }

    // Error line (always reserved).
    if let Some(err) = &form.error {
        if err_y < buttons_y {
            let text = format!("✕ {err}");
            put(
                buf,
                inner.x + 1,
                err_y,
                inner.width.saturating_sub(2),
                &text,
                Style::default()
                    .bg(theme.menu_bg)
                    .fg(theme.err)
                    .add_modifier(Modifier::BOLD),
            );
        }
    }

    // Help lines.
    for k in 0..help_take {
        if let Some(line) = help_lines.get(k as usize) {
            let yy = help_y + k;
            if yy < buttons_y {
                put(
                    buf,
                    inner.x + 1,
                    yy,
                    inner.width.saturating_sub(2),
                    line,
                    Style::default().bg(theme.menu_bg).fg(theme.dim),
                );
            }
        }
    }

    // Buttons.
    let mut bx = inner.x + 1;
    let primary = Style::default()
        .bg(theme.accent)
        .fg(theme.bg)
        .add_modifier(Modifier::BOLD);
    let secondary = Style::default().bg(theme.panel_alt).fg(theme.fg);
    let submit = format!("[ {} ]", form.kind.submit_label());
    let r1 = chip(buf, bx, buttons_y, inner.right(), &submit, primary);
    if r1.width > 0 {
        hits.push((r1, Hit::FormSubmit));
        bx = r1.right().saturating_add(1);
    }
    let r2 = chip(buf, bx, buttons_y, inner.right(), "[ Cancel ]", secondary);
    if r2.width > 0 {
        hits.push((r2, Hit::FormCancel));
        bx = r2.right().saturating_add(1);
    }
    let hint = "Tab/↑↓ · ←→ · Enter submit · Esc cancel";
    if inner.right().saturating_sub(bx) > 20 {
        put_right(
            buf,
            inner.right().saturating_sub(1),
            buttons_y,
            inner.right().saturating_sub(bx),
            hint,
            Style::default().bg(theme.menu_bg).fg(theme.dim),
        );
    }
}
