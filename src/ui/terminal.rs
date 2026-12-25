use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders};
use ratatui::Frame;

use crate::app::{App, DropZone, Hit, PaneGeom, SplitGeom, TabKind};
use crate::theme::Theme;

use super::{chip, display_width, fill, put};

pub fn render(app: &mut App, f: &mut Frame, area: Rect, focused: bool, theme: &Theme) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let tab_bar = Rect::new(area.x, area.y, area.width, 1);
    let term_area = Rect::new(
        area.x,
        area.y + 1,
        area.width,
        area.height.saturating_sub(1),
    );

    draw_tab_bar(app, f, tab_bar, theme);

    app.workspace_content_rect = term_area;
    app.pane_geoms.clear();
    app.split_geoms.clear();

    if app.workspaces.is_empty() || app.tabs.is_empty() {
        draw_welcome(f, term_area, theme);
        return;
    }

    let ws_idx = app.active_workspace.min(app.workspaces.len() - 1);
    let (panes, splits) = app.workspace_geoms(ws_idx, term_area);
    app.pane_geoms = panes;
    app.split_geoms = splits;

    let focused_tab = app.tabs.get(app.active).map(|tab| tab.id);
    let panes = app.pane_geoms.clone();
    for geom in &panes {
        if geom.content.width == 0 || geom.content.height == 0 {
            continue;
        }
        if let Some(tab) = app.tabs.iter_mut().find(|tab| tab.id == geom.tab_id) {
            tab.pane.resize(geom.content.height, geom.content.width);
            tab.pane.render(
                f,
                geom.content,
                focused && Some(tab.id) == focused_tab,
                theme,
            );
        }
    }

    for geom in &panes {
        if let Some(header) = geom.header {
            draw_pane_header(app, f, header, geom.tab_id, focused, theme);
        }
    }

    let splits = app.split_geoms.clone();
    for split in &splits {
        draw_divider(app, f, split, theme);
    }

    if let Some(preview) = app.drop_preview {
        if let Some(geom) = panes.iter().find(|geom| geom.tab_id == preview.tab_id) {
            draw_drop_preview(f, *geom, preview.zone, theme);
        }
    }
}

fn draw_tab_bar(app: &mut App, f: &mut Frame, bar: Rect, theme: &Theme) {
    let mut hits: Vec<(Rect, Hit)> = Vec::new();
    let buf = f.buffer_mut();
    fill(
        buf,
        bar,
        Style::default().bg(theme.tab_bg).fg(theme.tab_fg),
    );

    let n = app.workspaces.len();
    let reserve_new = 3u16;
    let avail = bar.width.saturating_sub(reserve_new);

    // Desired width per tab, plus a minimum that keeps the full title (in
    // particular a full server IP) visible whenever the bar has room.
    let sized: Vec<(u16, u16)> = app
        .workspaces
        .iter()
        .map(|workspace| {
            let tab = app.workspace_focused_tab(workspace);
            let title = tab
                .map(|tab| tab.display_title())
                .unwrap_or_else(|| "workspace".to_string());
            let title_w = display_width(&title) as u16;
            let icon_w = match tab.map(|tab| tab.kind) {
                Some(TabKind::Local) => display_width(">_") as u16,
                Some(TabKind::Ssh) => display_width("ssh") as u16,
                Some(TabKind::Tool) => display_width("⚙") as u16,
                None => 1,
            };
            // Reserve room for the plain stacked-pane count (" 2") suffix.
            let count_w = if workspace.pane_count() > 1 {
                workspace.pane_count().to_string().len() as u16 + 1
            } else {
                0
            };
            let desired = (title_w + 8 + count_w).clamp(10, 56);
            // leading space + icon + space + title + count + gap + close " × "
            let needed = 1 + icon_w + 1 + title_w + count_w + 1 + 3;
            let min_w = needed.min(56).max(10);
            (desired.max(min_w), min_w)
        })
        .collect();
    let (mut widths, mins): (Vec<u16>, Vec<u16>) = sized.into_iter().unzip();

    let mut sum: u16 = widths.iter().sum();
    // Shrink in two phases: first down to each tab's minimum (full IP stays
    // visible), then — only if the bar is still too narrow — below that.
    for phase in 0..2 {
        while sum > avail {
            let mut changed = false;
            for i in 0..widths.len() {
                if sum <= avail {
                    break;
                }
                let floor = if phase == 0 { mins[i] } else { 10 };
                if widths[i] > floor {
                    widths[i] -= 1;
                    sum -= 1;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    let active = app.active_workspace.min(n.saturating_sub(1));
    let mut start = 0usize;
    if n > 0 {
        while start < active {
            let total_vis: u16 = widths[start..=active].iter().sum();
            if total_vis <= avail {
                break;
            }
            start += 1;
        }
    }

    let mut x = bar.x;
    let mut hits_tmp: Vec<(Rect, Hit)> = Vec::new();
    if n > 0 {
        for i in start..n {
            let w = widths[i];
            if x >= bar.right() || x.saturating_add(w) > bar.right() {
                break;
            }
            let workspace = &app.workspaces[i];
            let tab = app.workspace_focused_tab(workspace);
            let is_active = i == app.active_workspace;
            let is_dragging = app
                .tab_drag
                .as_ref()
                .map(|drag| drag.workspace == workspace.id && drag.moved)
                .unwrap_or(false);
            let (bg, fg) = if is_active {
                (theme.tab_active_bg, theme.tab_active_fg)
            } else if is_dragging {
                (theme.panel_alt, theme.warn)
            } else {
                (theme.tab_bg, theme.tab_fg)
            };
            let rect = Rect::new(x, bar.y, w, 1);
            fill(buf, rect, Style::default().bg(bg).fg(fg));

            let close_w = 3u16.min(w);
            let inner_w = w.saturating_sub(close_w + 1);
            let icon = match tab.map(|tab| tab.kind) {
                Some(TabKind::Local) => ">_",
                Some(TabKind::Ssh) => "ssh",
                Some(TabKind::Tool) => "⚙",
                None => "?",
            };
            let title = tab
                .map(|tab| tab.display_title())
                .unwrap_or_else(|| "workspace".to_string());
            let mut style = Style::default().bg(bg).fg(fg);
            if is_active || is_dragging {
                style = style.add_modifier(Modifier::BOLD);
            }
            if inner_w > 0 {
                // Plain number only: how many panes are stacked in this workspace.
                // Drawn last (title truncates first) so it never gets squeezed off.
                let suffix = if workspace.pane_count() > 1 {
                    format!(" {}", workspace.pane_count())
                } else {
                    String::new()
                };
                let suffix_w = display_width(&suffix) as u16;
                let prefix = format!("{icon} {title}");
                if suffix_w > 0 && inner_w > suffix_w {
                    put(buf, x + 1, bar.y, inner_w - suffix_w, &prefix, style);
                    put(
                        buf,
                        x + 1 + (inner_w - suffix_w),
                        bar.y,
                        suffix_w,
                        &suffix,
                        style,
                    );
                } else {
                    put(buf, x + 1, bar.y, inner_w, &prefix, style);
                }
            }

            if close_w > 0 {
                let close_rect = Rect::new(x + w - close_w, bar.y, close_w, 1);
                let cstyle = Style::default()
                    .bg(bg)
                    .fg(if is_active { fg } else { theme.dim });
                put(buf, close_rect.x, close_rect.y, close_rect.width, " × ", cstyle);
                hits_tmp.push((rect, Hit::WorkspaceTab(workspace.id)));
                hits_tmp.push((close_rect, Hit::WorkspaceClose(workspace.id)));
            } else {
                hits_tmp.push((rect, Hit::WorkspaceTab(workspace.id)));
            }
            x = x.saturating_add(w);
        }
    }

    // "+" button directly after the visible tabs.
    if x < bar.right() {
        let r = chip(
            buf,
            x,
            bar.y,
            bar.right(),
            "+",
            Style::default()
                .bg(theme.tab_bg)
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        );
        if r.width > 0 {
            hits_tmp.push((r, Hit::TabNew));
        }
    }

    hits.extend(hits_tmp);
    app.hits.extend(hits);
}

fn draw_pane_header(
    app: &mut App,
    f: &mut Frame,
    header: Rect,
    tab_id: usize,
    global_focused: bool,
    theme: &Theme,
) {
    if header.width == 0 || header.height == 0 {
        return;
    }
    let Some(tab) = app.tabs.iter().find(|tab| tab.id == tab_id) else {
        return;
    };
    let focused = global_focused && app.tabs.get(app.active).map(|t| t.id) == Some(tab_id);
    let bg = if focused {
        theme.tab_active_bg
    } else {
        theme.panel_alt
    };
    let fg = if focused {
        theme.tab_active_fg
    } else {
        theme.fg
    };
    let buf = f.buffer_mut();
    fill(buf, header, Style::default().bg(bg).fg(fg));

    let close_w = 3u16.min(header.width);
    let inner_w = header.width.saturating_sub(close_w + 1);
    let icon = match tab.kind {
        TabKind::Local => ">_",
        TabKind::Ssh => "ssh",
        TabKind::Tool => "⚙",
    };
    let title = tab.display_title();
    let label = format!("{icon} {}", title);
    let mut style = Style::default().bg(bg).fg(fg);
    if focused {
        style = style.add_modifier(Modifier::BOLD);
    }
    if inner_w > 0 {
        // Keep the full title (server IP) visible: drop the kind icon first
        // when space is tight instead of truncating the IP.
        if display_width(&label) as u16 <= inner_w || display_width(&title) as u16 > inner_w {
            put(buf, header.x + 1, header.y, inner_w, &label, style);
        } else {
            put(buf, header.x + 1, header.y, inner_w, &title, style);
        }
    }

    let close_rect = Rect::new(header.right().saturating_sub(close_w), header.y, close_w, 1);
    let cstyle = Style::default()
        .bg(bg)
        .fg(if focused { fg } else { theme.dim });
    put(
        buf,
        close_rect.x,
        close_rect.y,
        close_rect.width,
        " × ",
        cstyle,
    );

    app.hits.push((header, Hit::PaneFocus(tab_id)));
    if close_rect.width > 0 {
        app.hits.push((close_rect, Hit::PaneClose(tab_id)));
    }
}

fn draw_divider(app: &mut App, f: &mut Frame, split: &SplitGeom, theme: &Theme) {
    if split.divider.width == 0 || split.divider.height == 0 {
        return;
    }
    let fg = if app.split_drag == Some(split.id) {
        theme.accent
    } else {
        theme.border
    };
    let buf = f.buffer_mut();
    fill(buf, split.divider, Style::default().bg(theme.bg).fg(fg));
    match split.axis {
        crate::app::SplitAxis::TopBottom => {
            let line = "─".repeat(split.divider.width as usize);
            put(
                buf,
                split.divider.x,
                split.divider.y,
                split.divider.width,
                &line,
                Style::default().bg(theme.bg).fg(fg),
            );
        }
        crate::app::SplitAxis::LeftRight => {
            for row in split.divider.y..split.divider.bottom() {
                put(
                    buf,
                    split.divider.x,
                    row,
                    split.divider.width,
                    "│",
                    Style::default().bg(theme.bg).fg(fg),
                );
            }
        }
    }
    app.hits.push((split.divider, Hit::SplitDivider(split.id)));
}

fn draw_drop_preview(f: &mut Frame, geom: PaneGeom, zone: DropZone, theme: &Theme) {
    let content = geom.content;
    if content.width < 2 || content.height < 2 {
        return;
    }
    let rect = match zone {
        DropZone::Top => Rect::new(
            content.x,
            content.y,
            content.width,
            (content.height / 2).max(1),
        ),
        DropZone::Bottom => Rect::new(
            content.x,
            content.y + content.height / 2,
            content.width,
            content.height.saturating_sub(content.height / 2).max(1),
        ),
        DropZone::Left => Rect::new(
            content.x,
            content.y,
            (content.width / 2).max(1),
            content.height,
        ),
        DropZone::Right => Rect::new(
            content.x + content.width / 2,
            content.y,
            content.width.saturating_sub(content.width / 2).max(1),
            content.height,
        ),
    };
    if rect.width < 2 || rect.height < 2 {
        return;
    }
    let title = format!(" split {} ", zone.label());
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent))
        .title(Line::from(title).style(
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ));
    f.render_widget(block, rect);
}

fn draw_welcome(f: &mut Frame, rect: Rect, theme: &Theme) {
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    let buf = f.buffer_mut();
    fill(buf, rect, Style::default().bg(theme.bg).fg(theme.fg));

    let accent = Style::default()
        .bg(theme.bg)
        .fg(theme.accent)
        .add_modifier(Modifier::BOLD);
    let accent2 = Style::default().bg(theme.bg).fg(theme.accent2);
    let fg = Style::default().bg(theme.bg).fg(theme.fg);
    let dim = Style::default().bg(theme.bg).fg(theme.dim);
    let key = Style::default()
        .bg(theme.bg)
        .fg(theme.accent2)
        .add_modifier(Modifier::BOLD);

    let mut logo: Vec<Vec<(String, Style)>> = Vec::new();
    if rect.width >= 36 {
        logo.push(vec![("╭──────────────────────────────╮".to_string(), accent)]);
        logo.push(vec![("│      T E R M E C T   ›_      │".to_string(), accent)]);
        logo.push(vec![("╰──────────────────────────────╯".to_string(), accent)]);
    } else {
        logo.push(vec![("Termect".to_string(), accent)]);
    }
    logo.push(vec![]);
    logo.push(vec![("terminal workspace · SSH · SFTP · S3 · tunnels".to_string(), dim)]);
    logo.push(vec![]);
    logo.push(vec![
        ("Ctrl+Shift+T".to_string(), key),
        ("  new local terminal".to_string(), fg),
    ]);
    logo.push(vec![
        ("Ctrl+Shift+N".to_string(), key),
        ("  new saved session".to_string(), fg),
    ]);
    logo.push(vec![
        ("Ctrl+Shift+O".to_string(), key),
        ("  quick connect (user@host + port)".to_string(), fg),
    ]);
    logo.push(vec![
        ("Ctrl+P".to_string(), key),
        ("  command palette".to_string(), fg),
    ]);
    logo.push(vec![
        ("Ctrl+B".to_string(), key),
        ("  leader key (then t, n, o, w, v, -, ], [, …)".to_string(), fg),
    ]);
    logo.push(vec![]);
    logo.push(vec![(
        "F1 help · F2 sidebar · F3 files · F4 tunnels · F9 menu".to_string(),
        accent2,
    )]);

    let total_h = logo.len() as u16;
    let start_y = rect.y + rect.height.saturating_sub(total_h) / 2;
    for (idx, line) in logo.iter().enumerate() {
        let y = start_y.saturating_add(idx as u16);
        if y >= rect.bottom() {
            break;
        }
        if y < rect.y {
            continue;
        }
        let total_w: u16 = line.iter().map(|(s, _)| display_width(s)).sum();
        if total_w == 0 {
            continue;
        }
        let mut x = if total_w <= rect.width.saturating_sub(2) {
            rect.x + (rect.width - total_w) / 2
        } else {
            rect.x + 1
        };
        let mut remaining = rect.right().saturating_sub(x).saturating_sub(1).max(1);
        if rect.width <= 2 {
            remaining = rect.width;
        }
        for (s, st) in line {
            if remaining == 0 {
                break;
            }
            put(buf, x, y, remaining, s, *st);
            let w = display_width(s).min(remaining);
            x += w;
            remaining = remaining.saturating_sub(w);
        }
    }
}
