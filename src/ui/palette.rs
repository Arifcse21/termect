use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::Frame;

use crate::app::{App, Hit};
use crate::theme::Theme;
use crate::util;

use super::{display_width, fill, popup_frame, put, put_right};

pub fn render(app: &mut App, f: &mut Frame, area: Rect, theme: &Theme) {
    if area.width < 20 || area.height < 6 {
        return;
    }
    let w = area
        .width
        .saturating_sub(4)
        .min(84)
        .max(20.min(area.width));
    let h = area
        .height
        .saturating_sub(4)
        .min(18)
        .max(7.min(area.height));
    let x = area.x + (area.width - w) / 2;
    let mut y = area.y + 1;
    if y + h > area.bottom() {
        y = area.y + area.height.saturating_sub(h) / 2;
    }
    let rect = Rect::new(x, y, w, h);

    let inner = popup_frame(f, rect, "Command palette", theme.border_focus, theme);
    if inner.width < 6 || inner.height < 3 {
        return;
    }

    let buf = f.buffer_mut();
    let mut hits: Vec<(Rect, Hit)> = Vec::new();
    let mut cursor: Option<(u16, u16)> = None;

    // ---- query line -------------------------------------------------------
    let qy = inner.y;
    put(
        buf,
        inner.x,
        qy,
        2.min(inner.width),
        "› ",
        Style::default()
            .bg(theme.menu_bg)
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD),
    );
    let qx = inner.x.saturating_add(2);
    let qmax = inner.right().saturating_sub(qx);
    if qmax > 0 {
        let qtext: String = app.palette.query.iter().collect();
        if qtext.is_empty() {
            put(
                buf,
                qx,
                qy,
                qmax,
                "Type to filter commands, sessions, snippets…",
                Style::default().bg(theme.menu_bg).fg(theme.dim),
            );
            cursor = Some((qx, qy));
        } else {
            let cursor_col = app.palette.cursor.min(app.palette.query.len());
            let start_col = if cursor_col as u16 >= qmax {
                cursor_col + 1 - qmax as usize
            } else {
                0
            };
            let shown: String = qtext.chars().skip(start_col).collect();
            put(
                buf,
                qx,
                qy,
                qmax,
                &shown,
                Style::default().bg(theme.menu_bg).fg(theme.fg),
            );
            let off = (cursor_col.saturating_sub(start_col)).min(qmax.saturating_sub(1) as usize) as u16;
            cursor = Some((qx + off, qy));
        }
    }

    // ---- separator --------------------------------------------------------
    if inner.height >= 2 {
        let line = "─".repeat(inner.width as usize);
        put(
            buf,
            inner.x,
            inner.y + 1,
            inner.width,
            &line,
            Style::default().fg(theme.border).bg(theme.menu_bg),
        );
    }

    // ---- list -------------------------------------------------------------
    let footer_h = if inner.height >= 6 { 1 } else { 0 };
    let footer_y = inner.bottom().saturating_sub(footer_h);
    let list_y = inner.y.saturating_add(2);
    let list_rect = Rect::new(
        inner.x,
        list_y,
        inner.width,
        footer_y.saturating_sub(list_y),
    );

    let n = app.palette.items.len();
    let sel = if n == 0 { 0 } else { app.palette.sel.min(n - 1) };
    if list_rect.height > 0 && list_rect.width > 2 {
        if n == 0 {
            put(
                buf,
                list_rect.x + 1,
                list_rect.y,
                list_rect.width.saturating_sub(2),
                "No matching commands",
                Style::default()
                    .bg(theme.menu_bg)
                    .fg(theme.warn)
                    .add_modifier(Modifier::BOLD),
            );
            if list_rect.height >= 2 {
                put(
                    buf,
                    list_rect.x + 1,
                    list_rect.y + 1,
                    list_rect.width.saturating_sub(2),
                    "Try a substring or initials like 'sft', 'theme' or 'quit'",
                    Style::default().bg(theme.menu_bg).fg(theme.dim),
                );
            }
        } else {
            let h_list = list_rect.height as usize;
            let start = if sel >= h_list { sel + 1 - h_list } else { 0 };
            let end = (start + h_list).min(n);
            for idx in start..end {
                let it = &app.palette.items[idx];
                let yy = list_rect.y + (idx - start) as u16;
                let rr = Rect::new(list_rect.x, yy, list_rect.width, 1);
                let is_sel = idx == sel;
                if is_sel {
                    fill(
                        buf,
                        rr,
                        Style::default().bg(theme.selection_bg).fg(theme.selection_fg),
                    );
                }
                let badge_w = 10u16.min(rr.width);
                let badge_style = if is_sel {
                    Style::default()
                        .bg(theme.selection_bg)
                        .fg(theme.selection_fg)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                        .bg(theme.panel_alt)
                        .fg(theme.accent2)
                        .add_modifier(Modifier::BOLD)
                };
                let badge_rect = Rect::new(rr.x, yy, badge_w, 1);
                fill(buf, badge_rect, badge_style);
                let badge = format!(" {}", util::truncate(&it.category, badge_w.saturating_sub(1) as usize));
                put(buf, rr.x, yy, badge_w, &badge, badge_style);

                let hint_w = display_width(&it.hint);
                let hint_reserve = if hint_w > 0 && rr.width > badge_w + hint_w + 6 {
                    hint_w + 2
                } else {
                    0
                };
                let label_x = rr.x + badge_w + 1;
                let label_max = rr
                    .width
                    .saturating_sub(badge_w + 1 + hint_reserve)
                    .max(1);
                let label_style = if is_sel {
                    Style::default()
                        .bg(theme.selection_bg)
                        .fg(theme.selection_fg)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().bg(theme.menu_bg).fg(theme.fg)
                };
                put(buf, label_x, yy, label_max, &it.label, label_style);
                if hint_reserve > 0 {
                    let hstyle = if is_sel {
                        Style::default().bg(theme.selection_bg).fg(theme.selection_fg)
                    } else {
                        Style::default().bg(theme.menu_bg).fg(theme.dim)
                    };
                    put_right(buf, rr.right() - 1, yy, hint_reserve - 1, &it.hint, hstyle);
                }
                hits.push((rr, Hit::PaletteItem(idx)));
            }
        }
    }

    // ---- footer -----------------------------------------------------------
    if footer_h == 1 {
        let fr = Rect::new(inner.x, footer_y, inner.width, 1);
        fill(buf, fr, Style::default().bg(theme.panel_alt).fg(theme.dim));
        let hints = " ↑↓ select · Enter run · Esc close · Ctrl+U clear";
        put(
            buf,
            fr.x,
            fr.y,
            fr.width,
            hints,
            Style::default().bg(theme.panel_alt).fg(theme.dim),
        );
        if n > 0 && fr.width > 24 {
            let counts = format!(" {}/{} ", sel + 1, n);
            put_right(
                buf,
                fr.right(),
                fr.y,
                counts.len() as u16,
                &counts,
                Style::default().bg(theme.panel_alt).fg(theme.accent),
            );
        }
    }

    if let Some(c) = cursor {
        app.cursor_override = Some(c);
    }
    app.hits.extend(hits);
}
