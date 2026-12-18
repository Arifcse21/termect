use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::Frame;

use crate::app::{App, FileBtn, Hit, JobState};
use crate::s3;
use crate::theme::Theme;
use crate::util;

use super::{chip, fill, panel_block, put, put_right};

pub fn render(app: &mut App, f: &mut Frame, area: Rect, focused: bool, theme: &Theme) {
    if area.width < 10 || area.height < 5 {
        return;
    }
    let running = app.running_jobs();
    let running_info = app
        .jobs
        .iter()
        .rev()
        .find(|j| matches!(j.state, JobState::Running))
        .map(|j| (j.progress.percent(), j.progress.current_file.clone(), j.progress.scanning));

    let Some(fb) = app.files.as_mut() else { return };

    let title = if fb.is_s3() {
        format!("S3 · {}", fb.label)
    } else {
        format!("SFTP · {}", fb.label)
    };
    let title = util::truncate(&title, area.width.saturating_sub(2).max(1) as usize);
    let block = panel_block(&title, focused, theme).title_bottom(
        Line::from(" ↑↓ move · Enter open · F5 refresh ")
            .alignment(Alignment::Right)
            .style(Style::default().fg(theme.dim).bg(theme.panel)),
    );
    let inner = block.inner(area);
    fill(
        f.buffer_mut(),
        area,
        Style::default().bg(theme.panel).fg(theme.fg),
    );
    f.render_widget(block, area);
    if inner.width < 4 || inner.height < 2 {
        return;
    }

    let buf = f.buffer_mut();
    let mut hits: Vec<(Rect, Hit)> = Vec::new();
    let mut y = inner.y;

    // ---- header: current directory/prefix URI + loading -------------------
    if y < inner.bottom() {
        let loading_text = "⟳ loading…";
        let lw = if fb.loading {
            super::display_width(loading_text) + 1
        } else {
            0
        };
        let cwd = if fb.is_s3() {
            if fb.cwd.is_empty() {
                "s3:// (buckets)".to_string()
            } else {
                s3::display_uri(&fb.cwd)
            }
        } else if fb.cwd.is_empty() {
            "~".to_string()
        } else {
            fb.cwd.clone()
        };
        let text = format!(" {cwd}");
        let cw = inner.width.saturating_sub(lw);
        put(
            buf,
            inner.x,
            y,
            cw,
            &text,
            Style::default()
                .bg(theme.panel)
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        );
        if fb.loading && inner.width > lw {
            put_right(
                buf,
                inner.right() - 1,
                y,
                lw.saturating_sub(1),
                loading_text,
                Style::default().bg(theme.panel).fg(theme.warn),
            );
        }
        y += 1;
    }

    // ---- toolbar ----------------------------------------------------------
    if y < inner.bottom() {
        let buttons: Vec<(FileBtn, &str, bool)> = if fb.is_s3() {
            vec![
                (FileBtn::Up, "↑", false),
                (FileBtn::Refresh, "⟳", false),
                (FileBtn::Hidden, "◉", fb.show_hidden),
                (FileBtn::Upload, "⬆", false),
                (FileBtn::Download, "⬇", false),
                (FileBtn::Delete, "✕", false),
            ]
        } else {
            vec![
                (FileBtn::Up, "↑", false),
                (FileBtn::Refresh, "⟳", false),
                (FileBtn::Hidden, "◉", fb.show_hidden),
                (FileBtn::Upload, "⬆", false),
                (FileBtn::Download, "⬇", false),
                (FileBtn::NewDir, "＋", false),
                (FileBtn::Rename, "✎", false),
                (FileBtn::Delete, "✕", false),
            ]
        };
        let mut tx = inner.x;
        for (btn, label, active) in buttons {
            if tx >= inner.right() {
                break;
            }
            let style = if active {
                Style::default()
                    .bg(theme.accent)
                    .fg(theme.bg)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().bg(theme.panel_alt).fg(theme.accent)
            };
            let r = chip(buf, tx, y, inner.right(), label, style);
            if r.width == 0 {
                break;
            }
            hits.push((r, Hit::FileBtn(btn)));
            tx = r.right();
        }
        y += 1;
    }

    // ---- error line -------------------------------------------------------
    if let Some(err) = &fb.error {
        if y < inner.bottom() {
            let text = format!("✕ {err}");
            put(
                buf,
                inner.x,
                y,
                inner.width,
                &text,
                Style::default()
                    .bg(theme.panel)
                    .fg(theme.err)
                    .add_modifier(Modifier::BOLD),
            );
            y += 1;
        }
    }

    // ---- running transfers ------------------------------------------------
    if running > 0 && y < inner.bottom() {
        let row = Rect::new(inner.x, y, inner.width, 1);
        let mut text = format!(" ⇅ {running}");
        if let Some((pct, _, scanning)) = &running_info {
            if *scanning {
                text.push_str(" · scanning");
            } else {
                text.push_str(&format!(" · {pct}%"));
            }
        }
        text.push_str(" — click to view");
        if let Some((_, cur, scanning)) = &running_info {
            if !*scanning && !cur.is_empty() {
                text.push_str(&format!(" · {cur}"));
            }
        }
        put(
            buf,
            inner.x,
            y,
            inner.width,
            &text,
            Style::default()
                .bg(theme.panel_alt)
                .fg(theme.warn)
                .add_modifier(Modifier::BOLD),
        );
        hits.push((row, Hit::TransferOpen));
        y += 1;
    }

    // ---- list + footer ----------------------------------------------------
    let remaining = inner.bottom().saturating_sub(y);
    let footer_h = if remaining >= 3 { 1 } else { 0 };
    let list_rect = Rect::new(inner.x, y, inner.width, remaining.saturating_sub(footer_h));
    let total = fb.rows_len();
    let list_h = list_rect.height as usize;
    if list_h > 0 {
        let max_scroll = total.saturating_sub(list_h);
        if fb.selected < fb.scroll {
            fb.scroll = fb.selected;
        }
        if fb.selected >= fb.scroll + list_h {
            fb.scroll = fb.selected + 1 - list_h;
        }
        fb.scroll = fb.scroll.min(max_scroll);
    }
    let scroll = fb.scroll;
    let selected = fb.selected;
    let loading = fb.loading;
    let initialized = fb.initialized;
    let has_error = fb.error.is_some();
    let is_s3 = fb.is_s3();

    if list_rect.height > 0 && list_rect.width > 0 {
        let visible = fb.visible();
        let end = total.min(scroll + list_h);
        for row in scroll..end {
            let yy = list_rect.y + (row - scroll) as u16;
            let rr = Rect::new(list_rect.x, yy, list_rect.width, 1);
            let is_sel = row == selected;
            let row_bg = if is_sel {
                theme.selection_bg
            } else if row % 2 == 0 {
                theme.panel
            } else {
                theme.panel_alt
            };
            let row_fg = if is_sel { theme.selection_fg } else { theme.fg };
            fill(buf, rr, Style::default().bg(row_bg).fg(row_fg));

            if row == 0 {
                let style = if is_sel {
                    Style::default()
                        .bg(theme.selection_bg)
                        .fg(theme.selection_fg)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                        .bg(row_bg)
                        .fg(theme.dim)
                        .add_modifier(Modifier::BOLD)
                };
                put(buf, rr.x + 1, yy, rr.width.saturating_sub(1), "..", style);
            } else if let Some(e) = visible.get(row - 1) {
                let show_date = rr.width >= 44;
                let show_size = rr.width >= 24;
                let size_w = 8u16;
                let date_w = 12u16;
                let reserved = if show_date {
                    size_w + 1 + date_w + 1
                } else if show_size {
                    size_w + 1
                } else {
                    0
                };
                let prefix_w = 2u16.min(rr.width);
                let name_w = rr.width.saturating_sub(reserved + prefix_w).max(1);

                let marker = if e.is_dir {
                    "▸"
                } else if e.is_link {
                    "↪"
                } else {
                    " "
                };
                let marker_style = if is_sel {
                    Style::default().bg(row_bg).fg(theme.selection_fg)
                } else if e.is_dir {
                    Style::default().bg(row_bg).fg(theme.accent)
                } else if e.is_link {
                    Style::default().bg(row_bg).fg(theme.tool)
                } else {
                    Style::default().bg(row_bg).fg(theme.dim)
                };
                put(buf, rr.x, yy, 1, marker, marker_style);

                let mut name = e.name.clone();
                if e.is_dir {
                    name.push('/');
                } else if e.is_link {
                    name.push('@');
                }
                let name_color = if is_sel {
                    theme.selection_fg
                } else if e.is_dir {
                    theme.accent
                } else if e.is_link {
                    theme.tool
                } else if e.name.starts_with('.') {
                    theme.dim
                } else {
                    theme.fg
                };
                let mut nstyle = Style::default().bg(row_bg).fg(name_color);
                if e.is_dir || is_sel {
                    nstyle = nstyle.add_modifier(Modifier::BOLD);
                }
                if rr.width > prefix_w {
                    put(buf, rr.x + prefix_w, yy, name_w, &name, nstyle);
                }

                let meta_style = Style::default().bg(row_bg).fg(if is_sel {
                    theme.selection_fg
                } else {
                    theme.dim
                });
                let col_end = rr.right().saturating_sub(1);
                if show_date {
                    let date = util::truncate(e.modified.trim(), date_w as usize);
                    put_right(buf, col_end, yy, date_w, &date, meta_style);
                    let size = if e.is_dir {
                        "-".to_string()
                    } else {
                        util::human_bytes(e.size)
                    };
                    put_right(
                        buf,
                        col_end.saturating_sub(date_w + 1),
                        yy,
                        size_w,
                        &size,
                        meta_style,
                    );
                } else if show_size {
                    let size = if e.is_dir {
                        "-".to_string()
                    } else {
                        util::human_bytes(e.size)
                    };
                    put_right(buf, col_end, yy, size_w, &size, meta_style);
                }
            }
            hits.push((rr, Hit::FileRow(row)));
        }

        if visible.is_empty() && !loading && initialized && !has_error && list_rect.height >= 2 {
            let empty = if fb.is_s3() {
                if fb.cwd.is_empty() {
                    "(no buckets available)"
                } else {
                    "(empty prefix)"
                }
            } else {
                "(empty directory)"
            };
            put(
                buf,
                list_rect.x + 2,
                list_rect.y + 1,
                list_rect.width.saturating_sub(2),
                empty,
                Style::default().bg(theme.panel).fg(theme.dim),
            );
        }
        if loading && !initialized && list_rect.height >= 2 {
            let msg = if is_s3 {
                "Loading S3…"
            } else {
                "Loading remote directory…"
            };
            put(
                buf,
                list_rect.x + 2,
                list_rect.y + 1,
                list_rect.width.saturating_sub(2),
                msg,
                Style::default().bg(theme.panel).fg(theme.warn),
            );
        }
    }

    if footer_h == 1 {
        let fr = Rect::new(inner.x, inner.bottom() - 1, inner.width, 1);
        fill(
            buf,
            fr,
            Style::default().bg(theme.panel_alt).fg(theme.dim),
        );
        let hint = if running > 0 {
            format!(" ⇅ {running} transfer(s) running · t transfers · F5 refresh")
        } else if is_s3 {
            " ↑ up · Enter open · u upload · d download · x del · h hidden · r refresh · t transfers".to_string()
        } else {
            " ↑ up · Enter open · u upload · d download · n dir · m rename · x del · h hidden · r refresh · t transfers".to_string()
        };
        put(
            buf,
            fr.x,
            fr.y,
            fr.width,
            &hint,
            Style::default().bg(theme.panel_alt).fg(theme.dim),
        );
    }

    app.files_list_rect = list_rect;
    app.hits.extend(hits);
}
