use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::Frame;

use crate::app::{App, Focus, Hit};
use crate::secrets::VaultState;
use crate::theme::Theme;
use crate::util;

use super::{display_width, fill, put, put_right};

pub fn render(app: &mut App, f: &mut Frame, rect: Rect, theme: &Theme) {
    if rect.width == 0 || rect.height == 0 {
        return;
    }

    // Gather everything before borrowing the frame buffer.
    let mut badges: Vec<(String, Style)> = Vec::new();
    let (mode, mode_color) = match app.focus {
        Focus::Sidebar => ("SIDEBAR", theme.info),
        Focus::Terminal => ("TERMINAL", theme.accent),
        Focus::Files => ("FILES", theme.tool),
    };
    badges.push((
        format!(" {mode} "),
        Style::default()
            .bg(mode_color)
            .fg(theme.bg)
            .add_modifier(Modifier::BOLD),
    ));
    if app.multi_exec {
        badges.push((
            format!(" MULTI({}) ", app.broadcast_count()),
            Style::default()
                .bg(theme.warn)
                .fg(theme.bg)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if app.active_tab().map(|t| t.logging).unwrap_or(false) {
        badges.push((
            " LOG ".to_string(),
            Style::default()
                .bg(theme.ok)
                .fg(theme.bg)
                .add_modifier(Modifier::BOLD),
        ));
    }
    match &app.vault {
        VaultState::Unlocked(_) => badges.push((
            " VAULT:OPEN ".to_string(),
            Style::default()
                .bg(theme.panel_alt)
                .fg(theme.ok)
                .add_modifier(Modifier::BOLD),
        )),
        VaultState::Locked => badges.push((
            " VAULT:LOCKED ".to_string(),
            Style::default()
                .bg(theme.panel_alt)
                .fg(theme.warn)
                .add_modifier(Modifier::BOLD),
        )),
        VaultState::Missing => {}
    }

    let (mid_text, mid_style) = if app.leader_pending {
        (
            "LEADER — waiting for the next key (Esc cancels)".to_string(),
            Style::default()
                .bg(theme.status_bg)
                .fg(theme.warn)
                .add_modifier(Modifier::BOLD),
        )
    } else if let Some(t) = &app.toast {
        (
            t.text.clone(),
            if t.error {
                Style::default()
                    .bg(theme.status_bg)
                    .fg(theme.err)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().bg(theme.status_bg).fg(theme.status_fg)
            },
        )
    } else {
        (
            "F1 help · Ctrl+P palette · F9 menu · F6 focus".to_string(),
            Style::default().bg(theme.status_bg).fg(theme.dim),
        )
    };

    let load = util::load_avg();
    let mem = util::memory_usage()
        .map(|(used, total)| format!("{}/{}", util::human_bytes(used), util::human_bytes(total)))
        .unwrap_or_else(|| "?".into());
    let right = format!("load {load:.2}  mem {mem}  {}", util::now_hms());
    let right_w = display_width(&right) as u16;

    let buf = f.buffer_mut();
    fill(
        buf,
        rect,
        Style::default().bg(theme.status_bg).fg(theme.status_fg),
    );

    let mut x = rect.x;
    for (text, style) in &badges {
        let w = display_width(text).min(rect.right().saturating_sub(x));
        if w == 0 {
            break;
        }
        let r = Rect::new(x, rect.y, w, 1);
        fill(buf, r, *style);
        put(buf, x, rect.y, w, text, *style);
        if text.starts_with(" VAULT:") {
            app.hits.push((r, Hit::VaultBadge));
        }
        x = x.saturating_add(display_width(text));
    }

    let reserved_right = right_w.saturating_add(2);
    if rect.right().saturating_sub(x) > reserved_right {
        let right_start = rect.right().saturating_sub(right_w).saturating_sub(1);
        let mid_x = x.saturating_add(1);
        let max_mid = right_start.saturating_sub(mid_x + 1);
        if max_mid > 0 {
            put(buf, mid_x, rect.y, max_mid, &mid_text, mid_style);
        }
    }
    if right_w > 0 && right_w + 1 <= rect.width {
        put_right(
            buf,
            rect.right(),
            rect.y,
            right_w + 1,
            &format!("{right} "),
            Style::default().bg(theme.status_bg).fg(theme.dim),
        );
    }
}
