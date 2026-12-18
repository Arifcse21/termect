use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::Frame;

use crate::app::{App, Hit, TabKind};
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

    if app.tabs.is_empty() {
        draw_welcome(f, term_area, theme);
        return;
    }

    let active = app.active.min(app.tabs.len() - 1);
    if let Some(tab) = app.tabs.get_mut(active) {
        if term_area.width > 0 && term_area.height > 0 {
            tab.pane.resize(term_area.height, term_area.width);
            tab.pane.render(f, term_area, focused, theme);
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

    let n = app.tabs.len();
    let reserve_new = 3u16;
    let avail = bar.width.saturating_sub(reserve_new);

    let mut widths: Vec<u16> = app
        .tabs
        .iter()
        .map(|t| {
            let indicators = u16::from(t.logging) + u16::from(t.bell) + if t.logging && t.bell { 1 } else { 0 };
            let title_w = display_width(&t.title);
            (title_w + 8 + indicators).clamp(10, 26)
        })
        .collect();

    let mut sum: u16 = widths.iter().sum();
    if sum > avail {
        while sum > avail {
            let mut changed = false;
            for w in widths.iter_mut() {
                if sum <= avail {
                    break;
                }
                if *w > 10 {
                    *w -= 1;
                    sum -= 1;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    let active = app.active.min(n.saturating_sub(1));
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
            let t = &app.tabs[i];
            let is_active = i == app.active;
            let (bg, fg) = if is_active {
                (theme.tab_active_bg, theme.tab_active_fg)
            } else {
                (theme.tab_bg, theme.tab_fg)
            };
            let rect = Rect::new(x, bar.y, w, 1);
            fill(buf, rect, Style::default().bg(bg).fg(fg));

            let close_w = 3u16.min(w);
            let inner_w = w.saturating_sub(close_w + 1);
            let icon = match t.kind {
                TabKind::Local => ">_",
                TabKind::Ssh => "ssh",
                TabKind::Tool => "⚙",
            };
            let label = format!("{icon} {}", t.title);
            let mut style = Style::default().bg(bg).fg(fg);
            if is_active {
                style = style.add_modifier(Modifier::BOLD);
            }
            if inner_w > 0 {
                put(buf, x + 1, bar.y, inner_w, &label, style);
            }

            // Status indicators sit just left of the close button.
            let mut ind = String::new();
            if t.logging {
                ind.push('●');
            }
            if t.bell {
                ind.push('✦');
            }
            if !ind.is_empty() {
                let iw = display_width(&ind);
                let space = (w.saturating_sub(close_w)).saturating_sub(2);
                if iw > 0 && iw <= space {
                    let ix = x + w - close_w - iw;
                    let istyle = Style::default()
                        .bg(bg)
                        .fg(if is_active { fg } else { theme.warn });
                    put(buf, ix, bar.y, iw, &ind, istyle);
                }
            }

            if close_w > 0 {
                let close_rect = Rect::new(x + w - close_w, bar.y, close_w, 1);
                let cstyle = Style::default()
                    .bg(bg)
                    .fg(if is_active { fg } else { theme.dim });
                put(buf, close_rect.x, close_rect.y, close_rect.width, " × ", cstyle);
                hits_tmp.push((rect, Hit::Tab(t.id)));
                hits_tmp.push((close_rect, Hit::TabClose(t.id)));
            } else {
                hits_tmp.push((rect, Hit::Tab(t.id)));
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
        ("  quick connect (user@host:port)".to_string(), fg),
    ]);
    logo.push(vec![
        ("Ctrl+P".to_string(), key),
        ("  command palette".to_string(), fg),
    ]);
    logo.push(vec![
        ("Ctrl+B".to_string(), key),
        ("  leader key (then t, n, o, w, p, s, f, …)".to_string(), fg),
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
