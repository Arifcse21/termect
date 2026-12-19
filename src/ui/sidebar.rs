use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::Frame;

use crate::app::{App, Hit, SidebarRow};
use crate::theme::Theme;
use crate::util;

use super::{chip, display_width, fill, panel_block, put};

pub fn render(app: &mut App, f: &mut Frame, area: Rect, focused: bool, theme: &Theme) {
    if area.width < 8 || area.height < 4 {
        return;
    }
    fill(
        f.buffer_mut(),
        area,
        Style::default().bg(theme.panel).fg(theme.fg),
    );
    let block = panel_block("Sessions", focused, theme);
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.width == 0 || inner.height < 3 {
        return;
    }

    let mut hits: Vec<(Rect, Hit)> = Vec::new();
    // Lowest-priority hit covering the panel; clicking empty sidebar space
    // clears the current folder/session selection.
    hits.push((area, Hit::SidebarBlank));
    let mut cursor: Option<(u16, u16)> = None;
    let buf = f.buffer_mut();

    let mut y = inner.y;

    // ---- chips row --------------------------------------------------------
    let mut cx = inner.x;
    let new_rect = chip(
        buf,
        cx,
        y,
        inner.right(),
        "+ New",
        Style::default()
            .bg(theme.accent)
            .fg(theme.bg)
            .add_modifier(Modifier::BOLD),
    );
    if new_rect.width > 0 {
        hits.push((new_rect, Hit::SidebarNew));
        cx = new_rect.right().saturating_add(1);
    }
    let import_rect = chip(
        buf,
        cx,
        y,
        inner.right(),
        "Import",
        Style::default().bg(theme.panel_alt).fg(theme.accent),
    );
    if import_rect.width > 0 {
        hits.push((import_rect, Hit::SidebarImport));
    }
    y += 1;

    // ---- filter row -------------------------------------------------------
    if y < inner.bottom() {
        let frect = Rect::new(inner.x, y, inner.width, 1);
        fill(
            buf,
            frect,
            Style::default().bg(theme.panel).fg(theme.fg),
        );
        if app.filter_editing {
            let text = format!("/{}", app.sidebar_filter);
            put(
                buf,
                inner.x,
                y,
                inner.width,
                &text,
                Style::default().bg(theme.panel).fg(theme.accent),
            );
            let off = display_width(&text).min(inner.width.saturating_sub(1));
            cursor = Some((inner.x + off, y));
        } else if !app.sidebar_filter.is_empty() {
            let text = format!("/{}", app.sidebar_filter);
            put(
                buf,
                inner.x,
                y,
                inner.width,
                &text,
                Style::default().bg(theme.panel).fg(theme.accent2),
            );
        } else {
            put(
                buf,
                inner.x,
                y,
                inner.width,
                "/ filter sessions…",
                Style::default().bg(theme.panel).fg(theme.dim),
            );
        }
        hits.push((frect, Hit::SidebarFilter));
        y += 1;
    }

    // ---- separator --------------------------------------------------------
    if y < inner.bottom() {
        let line = "─".repeat(inner.width as usize);
        put(
            buf,
            inner.x,
            y,
            inner.width,
            &line,
            Style::default().fg(theme.border).bg(theme.panel),
        );
        y += 1;
    }

    // ---- list + footer ----------------------------------------------------
    let remaining = inner.bottom().saturating_sub(y);
    let footer_h = if remaining >= 4 { 1 } else { 0 };
    let footer_y = inner.bottom().saturating_sub(footer_h);
    let list_rect = Rect::new(inner.x, y, inner.width, footer_y.saturating_sub(y));

    let model = app.sidebar_model();
    let selected_id = app.selected_session.clone();
    let selected_group = app.selected_group.clone();
    let filter_active = !app.sidebar_filter.trim().is_empty();
    let mut offsets: Vec<(usize, usize)> = Vec::with_capacity(model.len());
    let mut total = 0usize;
    for r in &model {
        let h = match r {
            SidebarRow::Group(_) => 1,
            SidebarRow::Session(_) => 2,
        };
        offsets.push((total, h));
        total += h;
    }
    let list_h = list_rect.height as usize;
    if list_h > 0 {
        if let Some(sel_idx) = model.iter().position(|r| match r {
            SidebarRow::Group(group) => selected_group.as_deref() == Some(group.as_str()),
            SidebarRow::Session(id) => selected_id.as_deref() == Some(id.as_str()),
        }) {
            let start = offsets[sel_idx].0;
            let height = offsets[sel_idx].1;
            let mut scroll = app.sidebar_scroll;
            if start < scroll {
                scroll = start;
            }
            if start + height > scroll + list_h {
                scroll = start + height - list_h;
            }
            let max_scroll = total.saturating_sub(list_h);
            app.sidebar_scroll = scroll.min(max_scroll);
        } else {
            let max_scroll = total.saturating_sub(list_h);
            app.sidebar_scroll = app.sidebar_scroll.min(max_scroll);
        }
    }
    let scroll = app.sidebar_scroll;

    if list_rect.height > 0 && list_rect.width > 0 {
        if model.is_empty() {
            let msg = if app.sidebar_filter.trim().is_empty() {
                "No sessions yet"
            } else {
                "No matching sessions"
            };
            put(
                buf,
                list_rect.x + 1,
                list_rect.y + 1.min(list_rect.height.saturating_sub(1)),
                list_rect.width.saturating_sub(2),
                msg,
                Style::default().fg(theme.dim).bg(theme.panel),
            );
        }

        for (idx, row) in model.iter().enumerate() {
            let (start, _height) = offsets[idx];
            let row_y = list_rect.y as i32 + start as i32 - scroll as i32;
            match row {
                SidebarRow::Group(g) => {
                    if row_y >= list_rect.y as i32 && row_y < list_rect.bottom() as i32 {
                        let yy = row_y as u16;
                        let r = Rect::new(list_rect.x, yy, list_rect.width, 1);
                        let selected = selected_group.as_deref() == Some(g.as_str());
                        let collapsed = !filter_active && app.collapsed_groups.contains(g);
                        let bg = if selected { theme.selection_bg } else { theme.panel_alt };
                        let fg = if selected { theme.selection_fg } else { theme.dim };
                        let style = Style::default()
                            .bg(bg)
                            .fg(fg)
                            .add_modifier(Modifier::BOLD);
                        fill(buf, r, style);
                        let arrow = if collapsed { "▸" } else { "▾" };
                        let text = format!("{arrow} {g}");
                        put(
                            buf,
                            list_rect.x + 1,
                            yy,
                            list_rect.width.saturating_sub(1),
                            &text,
                            style,
                        );
                        hits.push((r, Hit::SidebarGroup(g.clone())));
                    }
                }
                SidebarRow::Session(id) => {
                    let Some(s) = app.sessions.get(id) else { continue };
                    let grouped = !s.group.trim().is_empty();
                    let continues_tree = grouped
                        && matches!(
                            model.get(idx + 1),
                            Some(SidebarRow::Session(next_id))
                                if app
                                    .sessions
                                    .get(next_id)
                                    .map(|n| n.group == s.group)
                                    .unwrap_or(false)
                        );
                    let selected = selected_id.as_deref() == Some(id.as_str());
                    let row_sel_style = Style::default().bg(theme.selection_bg).fg(theme.selection_fg);
                    let full_row_style = if selected {
                        row_sel_style
                    } else {
                        Style::default().bg(theme.panel).fg(theme.fg)
                    };
                    let show_marker = list_rect.width >= 10;
                    let tree_style = if selected {
                        Style::default()
                            .bg(theme.selection_bg)
                            .fg(theme.selection_fg)
                    } else {
                        Style::default().bg(theme.panel).fg(theme.dim)
                    };

                    // Line 0: tree branch (grouped sessions only) + icon + name
                    let y0 = row_y;
                    if y0 >= list_rect.y as i32 && y0 < list_rect.bottom() as i32 {
                        let yy = y0 as u16;
                        let r = Rect::new(list_rect.x, yy, list_rect.width, 1);
                        fill(buf, r, full_row_style);
                        let mut tx = list_rect.x;
                        if show_marker {
                            let marker = if selected {
                                "▌"
                            } else {
                                " "
                            };
                            let mstyle = if selected {
                                Style::default()
                                    .bg(theme.selection_bg)
                                    .fg(if focused { theme.accent } else { theme.selection_fg })
                                    .add_modifier(Modifier::BOLD)
                            } else {
                                Style::default().bg(theme.panel).fg(theme.panel)
                            };
                            put(buf, tx, yy, 1, marker, mstyle);
                            tx += 1;
                        }
                        if grouped && tx < list_rect.right() {
                            let branch = if continues_tree { "├── " } else { "└── " };
                            put(
                                buf,
                                tx,
                                yy,
                                list_rect.right().saturating_sub(tx).min(4),
                                branch,
                                tree_style,
                            );
                            tx = tx.saturating_add(4);
                        }
                        let icon = s.kind.icon();
                        let icon_fg = if selected {
                            theme.selection_fg
                        } else {
                            s.kind.color(theme)
                        };
                        put(
                            buf,
                            tx,
                            yy,
                            list_rect.width.saturating_sub(tx - list_rect.x).min(3),
                            icon,
                            Style::default()
                                .bg(if selected { theme.selection_bg } else { theme.panel })
                                .fg(icon_fg)
                                .add_modifier(Modifier::BOLD),
                        );
                        let name_x = tx.saturating_add(4);
                        if name_x < list_rect.right() {
                            let max_w = list_rect.right() - name_x;
                            let name = util::truncate(&s.display_name(), max_w as usize);
                            let nstyle = if selected {
                                Style::default()
                                    .bg(theme.selection_bg)
                                    .fg(theme.selection_fg)
                                    .add_modifier(Modifier::BOLD)
                            } else {
                                Style::default().bg(theme.panel).fg(theme.fg)
                            };
                            put(buf, name_x, yy, max_w, &name, nstyle);
                        }
                    }

                    // Line 1: summary
                    let y1 = row_y + 1;
                    if y1 >= list_rect.y as i32 && y1 < list_rect.bottom() as i32 {
                        let yy = y1 as u16;
                        let r = Rect::new(list_rect.x, yy, list_rect.width, 1);
                        fill(buf, r, full_row_style);
                        let branch_x = list_rect.x + if show_marker { 1 } else { 0 };
                        if grouped && continues_tree && branch_x < list_rect.right() {
                            put(buf, branch_x, yy, 1, "│", tree_style);
                        }
                        let indent = if show_marker { 5 } else { 0 }
                            + if grouped { 4 } else { 0 };
                        if list_rect.width > indent {
                            let max_w = list_rect.width - indent;
                            let summary = util::truncate(&s.summary(), max_w as usize);
                            let sstyle = if selected {
                                Style::default().bg(theme.selection_bg).fg(theme.selection_fg)
                            } else {
                                Style::default().bg(theme.panel).fg(theme.dim)
                            };
                            put(buf, list_rect.x + indent, yy, max_w, &summary, sstyle);
                        }
                    }

                    // Click target for the (clipped) two-line row.
                    let top = row_y.max(list_rect.y as i32);
                    let bottom = (row_y + 2).min(list_rect.bottom() as i32);
                    if bottom > top {
                        hits.push((
                            Rect::new(
                                list_rect.x,
                                top as u16,
                                list_rect.width,
                                (bottom - top) as u16,
                            ),
                            Hit::SidebarSession(id.clone()),
                        ));
                    }
                }
            }
        }
    }

    if footer_h == 1 {
        let r = Rect::new(inner.x, footer_y, inner.width, 1);
        fill(buf, r, Style::default().bg(theme.panel_alt).fg(theme.dim));
        let hint = "n new · e edit · d del · / filter";
        put(
            buf,
            r.x + 1,
            r.y,
            r.width.saturating_sub(1),
            hint,
            Style::default().bg(theme.panel_alt).fg(theme.dim),
        );
    }

    app.sidebar_list_rect = list_rect;
    if let Some(c) = cursor {
        app.cursor_override = Some(c);
    }
    app.hits.extend(hits);
}
