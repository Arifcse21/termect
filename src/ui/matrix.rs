use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Clear;
use ratatui::Frame;

use crate::matrix::MatrixRain;

use super::put_right;

const BG: Color = Color::Rgb(0x00, 0x00, 0x00);

fn glyph_style(age: i32) -> Style {
    match age {
        0 => Style::default()
            .bg(BG)
            .fg(Color::Rgb(0xd8, 0xff, 0xe0))
            .add_modifier(Modifier::BOLD),
        1..=2 => Style::default()
            .bg(BG)
            .fg(Color::Rgb(0x7d, 0xff, 0x9a))
            .add_modifier(Modifier::BOLD),
        3..=5 => Style::default().bg(BG).fg(Color::Rgb(0x33, 0xff, 0x66)),
        6..=9 => Style::default().bg(BG).fg(Color::Rgb(0x1f, 0xbf, 0x4a)),
        _ => Style::default().bg(BG).fg(Color::Rgb(0x0f, 0x6b, 0x2c)),
    }
}

/// Draw the local matrix rain screensaver over the entire display. This is
/// rendered entirely by Termect and never runs anything on a connected server.
pub fn render(rain: &mut MatrixRain, f: &mut Frame, area: Rect) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    rain.resize(area.width, area.height);
    f.render_widget(Clear, area);
    let buf = f.buffer_mut();
    buf.set_style(
        area,
        Style::default().bg(BG).fg(Color::Rgb(0x33, 0xff, 0x66)),
    );

    let h = area.height as i32;
    for (x, col) in rain.columns().iter().enumerate() {
        if x >= area.width as usize {
            break;
        }
        let trail = col.glyphs.len() as i32;
        for age in 0..trail {
            let y = col.head - age;
            if y < 0 || y >= h {
                continue;
            }
            let ch = col.glyphs[age as usize] as char;
            let mut bytes = [0u8; 4];
            let glyph = ch.encode_utf8(&mut bytes);
            let style = glyph_style(age);
            let cell = &mut buf[(area.x + x as u16, area.y + y as u16)];
            cell.set_symbol(glyph).set_style(style);
        }
    }

    if area.height >= 2 && area.width >= 36 {
        let hint = " Termect matrix rain · press any key or move mouse to return ";
        put_right(
            buf,
            area.right().saturating_sub(1),
            area.bottom().saturating_sub(1),
            area.width.saturating_sub(2),
            hint,
            Style::default()
                .bg(BG)
                .fg(Color::Rgb(0x1f, 0x8f, 0x3f)),
        );
    }
}
