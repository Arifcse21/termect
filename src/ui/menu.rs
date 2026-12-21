use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Block, Borders, Clear};
use ratatui::Frame;

use crate::app::{App, Hit};
use crate::menu;
use crate::theme::Theme;
use crate::util;

use super::{display_width, fill, put, put_right};

pub fn render_bar(app: &mut App, f: &mut Frame, rect: Rect, theme: &Theme) {
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    let menus = menu::menus_for(app.vault.is_unlocked());
    let mut hits: Vec<(Rect, Hit)> = Vec::new();
    let buf = f.buffer_mut();
    let bar_style = Style::default().bg(theme.menu_bg).fg(theme.menu_fg);
    fill(buf, rect, bar_style);

    let mut x = rect.x;
    let brand = " termect ";
    let brand_style = Style::default()
        .bg(theme.accent)
        .fg(theme.bg)
        .add_modifier(Modifier::BOLD);
    put(buf, x, rect.y, rect.width, brand, brand_style);
    x += display_width(brand);

    for (i, m) in menus.iter().enumerate() {
        if x >= rect.right() {
            break;
        }
        let label = format!(" {} ", m.title);
        let active = app.menu_open == Some(i);
        let style = if active {
            Style::default()
                .bg(theme.selection_bg)
                .fg(theme.selection_fg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().bg(theme.menu_bg).fg(theme.menu_fg)
        };
        let w = display_width(&label).min(rect.right().saturating_sub(x));
        if w == 0 {
            break;
        }
        let r = Rect::new(x, rect.y, w, 1);
        fill(buf, r, style);
        put(buf, x, rect.y, w, &label, style);
        hits.push((r, Hit::MenuTop(i)));
        x += w;
    }

    let who = format!(" {}@{} ", util::username(), util::hostname());
    let used = x.saturating_sub(rect.x);
    if rect.width > used + 4 {
        let style = Style::default().bg(theme.menu_bg).fg(theme.dim);
        put_right(buf, rect.right(), rect.y, rect.width - used, &who, style);
    }

    app.hits.extend(hits);
}

pub fn render_dropdown(
    app: &mut App,
    f: &mut Frame,
    area: Rect,
    bar_rect: Rect,
    mi: usize,
    theme: &Theme,
) {
    let menus = menu::menus_for(app.vault.is_unlocked());
    let Some(menu) = menus.get(mi) else { return };
    let items = &menu.items;

    // Position under its menu title in the bar.
    let mut x = bar_rect.x + display_width(" termect ");
    for m in menus.iter().take(mi) {
        x = x.saturating_add(display_width(&format!(" {} ", m.title)));
    }

    let mut max_label = 12usize;
    let mut max_sc = 0usize;
    for it in items {
        if it.separator {
            continue;
        }
        max_label = max_label.max(display_width(&it.label) as usize);
        max_sc = max_sc.max(display_width(it.shortcut) as usize);
    }
    let content = max_label + if max_sc > 0 { max_sc + 2 } else { 0 };
    let mut w = (content + 4) as u16;
    let max_w = area.width.saturating_sub(2).max(12);
    w = w.min(max_w).max(20.min(area.width));
    w = w.min(area.width);
    let y = bar_rect.y + bar_rect.height;
    let max_h = area.bottom().saturating_sub(y);
    let h = ((items.len() as u16) + 2).min(max_h);
    if h < 3 || w < 8 {
        return;
    }
    x = x.min(area.right().saturating_sub(w)).max(area.x);

    let rect = Rect::new(x, y, w, h);
    f.render_widget(Clear, rect);
    let buf = f.buffer_mut();
    fill(buf, rect, Style::default().bg(theme.menu_bg).fg(theme.menu_fg));
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border_focus).bg(theme.menu_bg))
        .style(Style::default().bg(theme.menu_bg).fg(theme.menu_fg));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let buf = f.buffer_mut();
    let mut hits: Vec<(Rect, Hit)> = Vec::new();
    for (ii, it) in items.iter().enumerate() {
        let row_y = inner.y + ii as u16;
        if row_y >= inner.bottom() {
            break;
        }
        if it.separator {
            let line = "─".repeat(inner.width as usize);
            put(
                buf,
                inner.x,
                row_y,
                inner.width,
                &line,
                Style::default().fg(theme.border).bg(theme.menu_bg),
            );
            continue;
        }
        let selected = ii == app.menu_sel;
        let row = Rect::new(inner.x, row_y, inner.width, 1);
        let (label_style, sc_style) = if selected {
            fill(buf, row, Style::default().bg(theme.selection_bg).fg(theme.selection_fg));
            (
                Style::default()
                    .bg(theme.selection_bg)
                    .fg(theme.selection_fg)
                    .add_modifier(Modifier::BOLD),
                Style::default().bg(theme.selection_bg).fg(theme.selection_fg),
            )
        } else {
            (
                Style::default().bg(theme.menu_bg).fg(theme.menu_fg),
                Style::default().bg(theme.menu_bg).fg(theme.dim),
            )
        };
        let sc_w = display_width(it.shortcut);
        let reserve = if sc_w > 0 { sc_w + 2 } else { 0 };
        let label_w = inner.width.saturating_sub(2 + reserve);
        if inner.width > 2 {
            put(buf, inner.x + 1, row_y, label_w, &it.label, label_style);
        }
        if sc_w > 0 && inner.width > sc_w + 1 {
            put_right(buf, inner.right() - 1, row_y, sc_w + 1, it.shortcut, sc_style);
        }
        hits.push((row, Hit::MenuItem(mi, ii)));
    }
    app.hits.extend(hits);
}
