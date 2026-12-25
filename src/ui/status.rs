use std::time::Duration;

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::Frame;

use crate::app::{App, Focus, Hit, JobState};
use crate::secrets::VaultState;
use crate::stats::SystemStats;
use crate::theme::Theme;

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
        Focus::Transfers => ("TRANSFERS", theme.warn),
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
    let running_jobs = app.running_jobs();
    if running_jobs > 0 {
        let latest = app
            .jobs
            .iter()
            .rev()
            .find(|j| matches!(j.state, JobState::Running));
        let label = match latest {
            Some(job) if job.progress.scanning => {
                if running_jobs > 1 {
                    format!(" XFER {running_jobs} scan ")
                } else {
                    " XFER scan ".to_string()
                }
            }
            Some(job) => {
                if running_jobs > 1 {
                    format!(" XFER {running_jobs} {}% ", job.progress.percent())
                } else {
                    format!(" XFER {}% ", job.progress.percent())
                }
            }
            None => format!(" XFER {running_jobs} "),
        };
        badges.push((
            label,
            Style::default()
                .bg(theme.panel_alt)
                .fg(theme.warn)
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

    let active_ssh = app
        .active_tab()
        .map(|tab| tab.ssh.is_some())
        .unwrap_or(false);
    let (right, right_style) = if active_ssh {
        let text = app
            .active_tab()
            .and_then(|tab| tab.stats.as_ref())
            .map(|snapshot| snapshot.stats.format_right(snapshot.fetched_at.elapsed()))
            .unwrap_or_else(|| SystemStats::default().format_right(Duration::ZERO));
        (text, Style::default().bg(theme.status_bg).fg(theme.ssh))
    } else {
        let stats = SystemStats::local();
        (
            stats.format_right(Duration::ZERO),
            Style::default().bg(theme.status_bg).fg(theme.dim),
        )
    };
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
        if text.starts_with(" XFER ") {
            app.hits.push((r, Hit::TransferOpen));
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
    let right_room = rect.right().saturating_sub(x);
    if right_w > 0 && right_w + 1 <= right_room {
        put_right(
            buf,
            rect.right(),
            rect.y,
            right_w + 1,
            &format!("{right} "),
            right_style,
        );
    }
}
