use egui::text::LayoutJob;
use egui::{Color32, Event, FontId, Key, TextFormat};

pub fn build_layout_job(
    screen: &vt100::Screen,
    font_id: FontId,
    default_fg: Color32,
    default_bg: Color32,
    cursor_bg: Color32,
    cursor_fg: Color32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;

    let (rows, cols) = screen.size();
    let (cur_row, cur_col) = screen.cursor_position();
    let show_cursor = !screen.hide_cursor() && screen.scrollback() == 0;

    for row in 0..rows {
        let mut run_text = String::with_capacity(cols as usize);
        let mut run_fg = default_fg;
        let mut run_bg = default_bg;

        for col in 0..cols {
            let Some(cell) = screen.cell(row, col) else {
                continue;
            };
            if cell.is_wide_continuation() {
                continue;
            }

            let mut fg = ansi_color(cell.fgcolor(), default_fg);
            let mut bg = ansi_color(cell.bgcolor(), default_bg);

            if cell.inverse() {
                std::mem::swap(&mut fg, &mut bg);
            }

            if show_cursor && row == cur_row && col == cur_col {
                fg = cursor_fg;
                bg = cursor_bg;
            }

            if !run_text.is_empty() && (fg != run_fg || bg != run_bg) {
                append_span(&mut job, &run_text, &font_id, run_fg, run_bg, default_bg);
                run_text.clear();
            }

            run_fg = fg;
            run_bg = bg;

            let contents = cell.contents();
            if contents.is_empty() {
                run_text.push(' ');
            } else {
                run_text.push_str(&contents);
            }
        }

        if !run_text.is_empty() {
            append_span(&mut job, &run_text, &font_id, run_fg, run_bg, default_bg);
        }

        if row + 1 < rows {
            job.append(
                "\n",
                0.0,
                TextFormat {
                    font_id: font_id.clone(),
                    color: default_fg,
                    background: Color32::TRANSPARENT,
                    ..Default::default()
                },
            );
        }
    }

    job
}

fn append_span(
    job: &mut LayoutJob,
    text: &str,
    font_id: &FontId,
    fg: Color32,
    bg: Color32,
    default_bg: Color32,
) {
    let background = if bg == default_bg {
        Color32::TRANSPARENT
    } else {
        bg
    };
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: font_id.clone(),
            color: fg,
            background,
            ..Default::default()
        },
    );
}

fn ansi_color(color: vt100::Color, default: Color32) -> Color32 {
    match color {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(idx) => match idx {
            0 => Color32::from_rgb(30, 30, 36),
            1 => Color32::from_rgb(224, 82, 82),
            2 => Color32::from_rgb(80, 196, 120),
            3 => Color32::from_rgb(230, 192, 85),
            4 => Color32::from_rgb(86, 156, 235),
            5 => Color32::from_rgb(198, 120, 221),
            6 => Color32::from_rgb(76, 198, 212),
            7 => Color32::from_rgb(212, 212, 218),
            8 => Color32::from_rgb(110, 110, 122),
            9 => Color32::from_rgb(245, 110, 110),
            10 => Color32::from_rgb(112, 224, 148),
            11 => Color32::from_rgb(245, 214, 118),
            12 => Color32::from_rgb(122, 182, 248),
            13 => Color32::from_rgb(218, 152, 240),
            14 => Color32::from_rgb(112, 222, 234),
            15 => Color32::from_rgb(248, 248, 250),
            16..=231 => {
                let v = idx - 16;
                let r = v / 36;
                let g = (v % 36) / 6;
                let b = v % 6;
                let map = |n: u8| if n == 0 { 0 } else { 55 + n * 40 };
                Color32::from_rgb(map(r), map(g), map(b))
            }
            232..=255 => {
                let gray = 8 + (idx - 232) * 10;
                Color32::from_rgb(gray, gray, gray)
            }
        },
    }
}

pub fn collect_input_bytes(ctx: &egui::Context) -> Vec<u8> {
    let mut out = Vec::new();
    let (events, modifiers) = ctx.input(|i| (i.events.clone(), i.modifiers));

    for event in events {
        match event {
            Event::Text(text) => {
                if !modifiers.ctrl && !modifiers.command {
                    out.extend_from_slice(text.as_bytes());
                }
            }
            Event::Paste(text) => {
                out.extend_from_slice(text.as_bytes());
            }
            Event::Key {
                key,
                pressed: true,
                modifiers: key_mod,
                ..
            } => {
                if key_mod.ctrl && !key_mod.shift {
                    if let Some(ctrl_byte) = key_to_ctrl_byte(key) {
                        out.push(ctrl_byte);
                        continue;
                    }
                }
                match key {
                    Key::Enter => out.push(b'\r'),
                    Key::Backspace => out.push(0x7f),
                    Key::Tab => out.push(b'\t'),
                    Key::Escape => out.push(0x1b),
                    Key::ArrowUp => out.extend_from_slice(b"\x1b[A"),
                    Key::ArrowDown => out.extend_from_slice(b"\x1b[B"),
                    Key::ArrowRight => out.extend_from_slice(b"\x1b[C"),
                    Key::ArrowLeft => out.extend_from_slice(b"\x1b[D"),
                    Key::Home => out.extend_from_slice(b"\x1b[H"),
                    Key::End => out.extend_from_slice(b"\x1b[F"),
                    Key::Delete => out.extend_from_slice(b"\x1b[3~"),
                    Key::PageUp => out.extend_from_slice(b"\x1b[5~"),
                    Key::PageDown => out.extend_from_slice(b"\x1b[6~"),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    out
}

fn key_to_ctrl_byte(key: Key) -> Option<u8> {
    let byte = match key {
        Key::A => 1,
        Key::B => 2,
        Key::C => 3,
        Key::D => 4,
        Key::E => 5,
        Key::F => 6,
        Key::G => 7,
        Key::H => 8,
        Key::I => 9,
        Key::J => 10,
        Key::K => 11,
        Key::L => 12,
        Key::M => 13,
        Key::N => 14,
        Key::O => 15,
        Key::P => 16,
        Key::Q => 17,
        Key::R => 18,
        Key::S => 19,
        Key::T => 20,
        Key::U => 21,
        Key::V => 22,
        Key::W => 23,
        Key::X => 24,
        Key::Y => 25,
        Key::Z => 26,
        _ => return None,
    };
    Some(byte)
}
