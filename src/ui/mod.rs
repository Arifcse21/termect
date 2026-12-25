//! Terminal UI rendering (ratatui). All mouse hit-regions are registered while
//! drawing so keyboard and mouse stay in sync.

mod files;
mod matrix;
mod menu;
mod modal;
mod palette;
mod sidebar;
mod status;
mod terminal;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Block, Borders, Clear};
use ratatui::Frame;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{App, Focus, Modal};
use crate::theme::Theme;

pub fn draw(app: &mut App, f: &mut Frame) {
    app.hits.clear();
    app.cursor_override = None;
    app.files_list_rect = Rect::default();
    app.sidebar_list_rect = Rect::default();

    let area = f.area();
    let theme = app.theme.clone();

    if area.width == 0 || area.height == 0 {
        return;
    }

    // The idle matrix rain is a local screensaver overlay; it covers the whole
    // display and does not depend on any connected SSH/SFTP server.
    if app.matrix_rain.is_some() {
        app.hits.clear();
        app.overlay_hit_start = 0;
        app.cursor_override = None;
        if let Some(rain) = app.matrix_rain.as_mut() {
            matrix::render(rain, f, area);
        }
        return;
    }

    f.buffer_mut()
        .set_style(area, Style::default().bg(theme.bg).fg(theme.fg));

    if area.width < 24 || area.height < 6 {
        let msg = "Termect: terminal too small (need at least 24x6)";
        put(
            f.buffer_mut(),
            area.x,
            area.y + area.height / 2,
            area.width,
            &util_truncate(msg, area.width),
            Style::default().fg(theme.warn).bg(theme.bg).add_modifier(Modifier::BOLD),
        );
        return;
    }

    let overlay = app.palette.open || app.menu_open.is_some() || !matches!(app.modal, Modal::None);
    let focus = if overlay { None } else { Some(app.focus) };

    let menu_rect = Rect::new(area.x, area.y, area.width, 1);
    let status_rect = Rect::new(area.x, area.y + area.height - 1, area.width, 1);
    let body = Rect::new(
        area.x,
        area.y + 1,
        area.width,
        area.height.saturating_sub(2),
    );

    // Horizontal layout: sidebar | main | files panel.
    let total = body.width;
    let show_files = app.files.is_some();
    let mut sidebar_w = if app.sidebar_visible && total >= 56 {
        app.cfg.sidebar_width.clamp(18, 40)
    } else {
        0
    };
    let mut files_w = if show_files && total >= 56 {
        app.cfg.files_width.clamp(24, 64)
    } else {
        0
    };
    while total.saturating_sub(sidebar_w + files_w) < 40 && (sidebar_w > 0 || files_w > 0) {
        if files_w > 24 {
            files_w -= 1;
        } else if sidebar_w > 18 {
            sidebar_w -= 1;
        } else if files_w > 0 {
            files_w = 0;
        } else {
            sidebar_w = 0;
        }
    }

    let sidebar_rect = Rect::new(body.x, body.y, sidebar_w, body.height);
    let main_rect = Rect::new(
        body.x + sidebar_w,
        body.y,
        body.width.saturating_sub(sidebar_w + files_w),
        body.height,
    );
    let files_rect = Rect::new(
        main_rect.x + main_rect.width,
        body.y,
        files_w,
        body.height,
    );

    menu::render_bar(app, f, menu_rect, &theme);

    if sidebar_w > 0 {
        sidebar::render(app, f, sidebar_rect, focus == Some(Focus::Sidebar), &theme);
    }
    if main_rect.width > 0 && main_rect.height > 0 {
        terminal::render(app, f, main_rect, focus == Some(Focus::Terminal), &theme);
    }
    if files_w > 0 && app.files.is_some() {
        files::render(app, f, files_rect, focus == Some(Focus::Files), &theme);
    }

    status::render(app, f, status_rect, &theme);

    // The transfers panel floats above the workspace but is non-modal: the
    // user can keep switching tabs/sessions and interacting with the base UI.
    if app.transfers_open {
        let mut transfer_hits = Vec::new();
        modal::render_transfers(app, f, area, &theme, &mut transfer_hits);
        app.hits.extend(transfer_hits);
    }

    // Overlays register their hits after the base layer so clicks on dimmed
    // base UI are rejected.
    app.overlay_hit_start = app.hits.len();

    if let Some(mi) = app.menu_open {
        menu::render_dropdown(app, f, area, menu_rect, mi, &theme);
    }
    if app.palette.open {
        palette::render(app, f, area, &theme);
    }
    if !matches!(app.modal, Modal::None) {
        modal::render(app, f, area, &theme);
    }

    if let Some((x, y)) = app.cursor_override {
        let x = x.min(area.right().saturating_sub(1)).max(area.x);
        let y = y.min(area.bottom().saturating_sub(1)).max(area.y);
        f.set_cursor_position((x, y));
    }
}

fn util_truncate(s: &str, max: u16) -> String {
    crate::util::truncate(s, max as usize)
}

// ---------------------------------------------------------------------------
// Shared drawing helpers
// ---------------------------------------------------------------------------

/// Write styled text at (x, y), clipped to `max_w` columns and the buffer area.
pub(crate) fn put(buf: &mut Buffer, x: u16, y: u16, max_w: u16, text: &str, style: Style) {
    if max_w == 0 {
        return;
    }
    let area = buf.area;
    if x < area.left() || y < area.top() || x >= area.right() || y >= area.bottom() {
        return;
    }
    let w = max_w.min(area.right() - x);
    buf.set_stringn(x, y, text, w as usize, style);
}

/// Right-align text ending at `right_x` (exclusive), clipped to `max_w`.
pub(crate) fn put_right(buf: &mut Buffer, right_x: u16, y: u16, max_w: u16, text: &str, style: Style) {
    let clipped = crate::util::truncate(text, max_w as usize);
    let w = display_width(&clipped).min(max_w);
    let x = right_x.saturating_sub(w);
    put(buf, x, y, w, &clipped, style);
}

pub(crate) fn display_width(s: &str) -> u16 {
    s.width().min(u16::MAX as usize) as u16
}

pub(crate) fn fill(buf: &mut Buffer, rect: Rect, style: Style) {
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    buf.set_style(rect, style);
}

/// Centered popup rectangle clamped to `area` (with a 1-cell safety margin
/// applied by the caller through want_w/want_h).
pub(crate) fn centered(area: Rect, want_w: u16, want_h: u16) -> Rect {
    let w = want_w.min(area.width).max(1);
    let h = want_h.min(area.height).max(1);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

pub(crate) fn panel_block(title: &str, focused: bool, theme: &Theme) -> Block<'static> {
    let border = if focused {
        theme.border_focus
    } else {
        theme.border
    };
    let title_style = if focused {
        Style::default()
            .fg(theme.accent)
            .bg(theme.panel)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.fg).bg(theme.panel)
    };
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border).bg(theme.panel))
        .style(Style::default().bg(theme.panel).fg(theme.fg))
        .title(ratatui::widgets::block::Title::from(
            ratatui::text::Line::from(format!(" {title} ")).style(title_style),
        ))
}

/// Simple, dependency-free word wrapping. Long words are hard-split.
pub(crate) fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for para in text.split('\n') {
        if para.trim().is_empty() {
            out.push(String::new());
            continue;
        }
        let mut line = String::new();
        for word in para.split_whitespace() {
            let wlen = display_width(word) as usize;
            let cur_len = display_width(&line) as usize;
            if line.is_empty() {
                if wlen <= width {
                    line.push_str(word);
                } else {
                    let mut chunk = String::new();
                    for ch in word.chars() {
                        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
                        if display_width(&chunk) as usize + cw > width {
                            out.push(std::mem::take(&mut chunk));
                        }
                        chunk.push(ch);
                    }
                    line = chunk;
                }
            } else if cur_len + 1 + wlen <= width {
                line.push(' ');
                line.push_str(word);
            } else {
                out.push(std::mem::take(&mut line));
                if wlen <= width {
                    line.push_str(word);
                } else {
                    let mut chunk = String::new();
                    for ch in word.chars() {
                        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
                        if display_width(&chunk) as usize + cw > width {
                            out.push(std::mem::take(&mut chunk));
                        }
                        chunk.push(ch);
                    }
                    line = chunk;
                }
            }
        }
        if !line.is_empty() {
            out.push(line);
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Draw a small clickable chip/button; returns the rectangle it occupies.
pub(crate) fn chip(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    max_right: u16,
    label: &str,
    style: Style,
) -> Rect {
    let text = format!(" {label} ");
    let w = display_width(&text);
    if x >= max_right || w == 0 {
        return Rect::new(x, y, 0, 1);
    }
    let w = w.min(max_right.saturating_sub(x));
    fill(buf, Rect::new(x, y, w, 1), style);
    put(buf, x, y, w, &text, style);
    Rect::new(x, y, w, 1)
}

/// Paint a modal popup frame: clear, fill, block. Returns the inner area.
pub(crate) fn popup_frame(
    f: &mut Frame,
    rect: Rect,
    title: &str,
    border: ratatui::style::Color,
    theme: &Theme,
) -> Rect {
    f.render_widget(Clear, rect);
    let buf = f.buffer_mut();
    fill(buf, rect, Style::default().bg(theme.menu_bg).fg(theme.menu_fg));
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border).bg(theme.menu_bg))
        .style(Style::default().bg(theme.menu_bg).fg(theme.menu_fg))
        .title(ratatui::widgets::block::Title::from(
            ratatui::text::Line::from(format!(" {title} ")).style(
                Style::default()
                    .fg(theme.accent)
                    .bg(theme.menu_bg)
                    .add_modifier(Modifier::BOLD),
            ),
        ));
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    inner
}
