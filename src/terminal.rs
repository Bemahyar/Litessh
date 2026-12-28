use egui::text::LayoutJob;
use egui::{Color32, Event, FontId, Key, TextFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellPos {
    pub line: i32,
    pub col: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub start: CellPos,
    pub end: CellPos,
}

impl Selection {
    pub fn ordered(&self) -> (CellPos, CellPos) {
        if (self.start.line, self.start.col) <= (self.end.line, self.end.col) {
            (self.start, self.end)
        } else {
            (self.end, self.start)
        }
    }

    pub fn contains(&self, line: i32, col: u16) -> bool {
        let (a, b) = self.ordered();
        let pos = (line, col);
        pos >= (a.line, a.col) && pos <= (b.line, b.col)
    }
}

pub struct TerminalInput {
    pub bytes: Vec<u8>,
    pub copy_requested: bool,
}

pub fn scrollback_max(parser: &mut vt100::Parser) -> usize {
    let cur = parser.screen().scrollback();
    parser.set_scrollback(usize::MAX);
    let max_sb = parser.screen().scrollback();
    parser.set_scrollback(cur);
    max_sb
}

pub fn word_selection_at(screen: &vt100::Screen, row: u16, col: u16) -> Option<Selection> {
    let (rows, cols) = screen.size();
    if row >= rows || col >= cols {
        return None;
    }

    let is_word = |c: u16| -> bool {
        screen
            .cell(row, c)
            .map(|cell| {
                let s = cell.contents();
                !s.is_empty() && !s.chars().all(|ch| ch.is_whitespace())
            })
            .unwrap_or(false)
    };

    if !is_word(col) {
        return None;
    }

    let mut start_col = col;
    while start_col > 0 && is_word(start_col - 1) {
        start_col -= 1;
    }

    let mut end_col = col;
    while end_col + 1 < cols && is_word(end_col + 1) {
        end_col += 1;
    }

    let line = (row as i32) - (screen.scrollback() as i32);
    Some(Selection {
        start: CellPos { line, col: start_col },
        end: CellPos { line, col: end_col },
    })
}

pub fn build_layout_job(
    screen: &vt100::Screen,
    font_id: FontId,
    default_fg: Color32,
    default_bg: Color32,
    cursor_bg: Color32,
    cursor_fg: Color32,
    selection: Option<Selection>,
    selection_bg: Color32,
    dark: bool,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;

    let (rows, cols) = screen.size();
    let (cur_row, cur_col) = screen.cursor_position();
    let sb = screen.scrollback() as i32;
    let show_cursor = !screen.hide_cursor() && sb == 0;

    for row in 0..rows {
        let abs_line = (row as i32) - sb;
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

            let mut fg = ansi_color(cell.fgcolor(), default_fg, dark);
            let mut bg = ansi_color(cell.bgcolor(), default_bg, dark);

            if cell.inverse() {
                std::mem::swap(&mut fg, &mut bg);
            }

            if let Some(sel) = selection {
                if sel.contains(abs_line, col) {
                    bg = selection_bg;
                }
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

pub fn extract_selected_text(parser: &mut vt100::Parser, selection: Selection) -> String {
    let orig_sb = parser.screen().scrollback();
    let (rows, cols) = parser.screen().size();
    if rows == 0 || cols == 0 {
        return String::new();
    }

    let (a, b) = selection.ordered();
    let max_line = (rows as i32) - 1;
    let start_line = a.line.min(max_line);
    let end_line = b.line.min(max_line);

    let mut lines = Vec::new();
    let mut cur_line = start_line;

    while cur_line <= end_line {
        let desired_sb = if cur_line < 0 { (-cur_line) as usize } else { 0 };
        parser.set_scrollback(desired_sb);
        let actual_sb = parser.screen().scrollback();
        let screen = parser.screen();

        let view_top = -(actual_sb as i32);
        let view_bot = (rows as i32) - 1 - (actual_sb as i32);

        if cur_line < view_top {
            cur_line = view_top;
            if cur_line > end_line {
                break;
            }
        }

        let chunk_end = end_line.min(view_bot);
        for line_idx in cur_line..=chunk_end {
            let row = (line_idx + actual_sb as i32) as u16;
            let c_start = if line_idx == a.line {
                a.col.min(cols.saturating_sub(1))
            } else {
                0
            };
            let c_end = if line_idx == b.line {
                b.col.min(cols.saturating_sub(1))
            } else {
                cols.saturating_sub(1)
            };

            let mut line = String::new();
            for col in c_start..=c_end {
                if let Some(cell) = screen.cell(row, col) {
                    if cell.is_wide_continuation() {
                        continue;
                    }
                    let txt = cell.contents();
                    if txt.is_empty() {
                        line.push(' ');
                    } else {
                        line.push_str(&txt);
                    }
                }
            }
            lines.push(line.trim_end().to_string());
        }

        cur_line = chunk_end + 1;
    }

    parser.set_scrollback(orig_sb);
    lines.join("\n")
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

fn ansi_color(color: vt100::Color, default: Color32, dark: bool) -> Color32 {
    match color {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(idx) => match idx {
            0 => if dark { Color32::from_rgb(38, 40, 50) } else { Color32::from_rgb(30, 32, 40) },
            1 => if dark { Color32::from_rgb(248, 113, 113) } else { Color32::from_rgb(206, 48, 44) },
            2 => if dark { Color32::from_rgb(74, 222, 128) } else { Color32::from_rgb(22, 146, 68) },
            3 => if dark { Color32::from_rgb(250, 204, 21) } else { Color32::from_rgb(176, 122, 10) },
            4 => if dark { Color32::from_rgb(96, 165, 250) } else { Color32::from_rgb(29, 78, 216) },
            5 => if dark { Color32::from_rgb(192, 132, 252) } else { Color32::from_rgb(147, 51, 234) },
            6 => if dark { Color32::from_rgb(34, 211, 238) } else { Color32::from_rgb(8, 145, 178) },
            7 => if dark { Color32::from_rgb(220, 224, 234) } else { Color32::from_rgb(96, 102, 118) },
            8 => Color32::from_rgb(112, 118, 134),
            9 => Color32::from_rgb(252, 165, 165),
            10 => Color32::from_rgb(134, 239, 172),
            11 => Color32::from_rgb(253, 224, 71),
            12 => Color32::from_rgb(147, 197, 253),
            13 => Color32::from_rgb(216, 180, 254),
            14 => Color32::from_rgb(103, 232, 249),
            15 => if dark { Color32::from_rgb(248, 250, 252) } else { Color32::from_rgb(18, 20, 26) },
            16..=231 => {
                let v = idx - 16;
                let (r, g, b) = (v / 36, (v % 36) / 6, v % 6);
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

pub fn format_paste_bytes(text: &str, bracketed_paste: bool) -> Vec<u8> {
    let trimmed = text.trim_end_matches(|c| c == '\r' || c == '\n');
    if trimmed.is_empty() {
        return Vec::new();
    }
    let clean = trimmed.replace("\x1b[200~", "").replace("\x1b[201~", "");
    let normalized = clean.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed_paste {
        let mut out = Vec::with_capacity(normalized.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(normalized.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        normalized.into_bytes()
    }
}

pub fn collect_input_bytes(
    ctx: &egui::Context,
    has_selection: bool,
    bracketed_paste: bool,
) -> TerminalInput {
    let mut out = Vec::new();
    let mut copy_requested = false;
    let mut saw_copy_event = false;
    let mut saw_ctrl_c_key = false;
    let (events, modifiers) = ctx.input(|i| (i.events.clone(), i.modifiers));

    for event in events {
        match event {
            Event::Copy => saw_copy_event = true,
            Event::Text(text) => {
                if (!modifiers.ctrl || modifiers.alt) && !modifiers.command {
                    out.extend_from_slice(text.as_bytes());
                }
            }
            Event::Paste(text) => {
                out.extend_from_slice(&format_paste_bytes(&text, bracketed_paste));
            }
            Event::Key { key, pressed: true, modifiers: key_mod, .. } => {
                if key_mod.ctrl && key_mod.shift && key == Key::C {
                    copy_requested = true;
                    continue;
                }
                if key_mod.ctrl && !key_mod.shift && key == Key::C {
                    saw_ctrl_c_key = true;
                    continue;
                }
                if key_mod.ctrl && key_mod.shift && key == Key::E {
                    continue;
                }
                if key_mod.ctrl && (key == Key::V || key == Key::K || key == Key::B) {
                    continue;
                }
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
                    Key::Insert => out.extend_from_slice(b"\x1b[2~"),
                    Key::Delete => out.extend_from_slice(b"\x1b[3~"),
                    Key::PageUp if !key_mod.shift => out.extend_from_slice(b"\x1b[5~"),
                    Key::PageDown if !key_mod.shift => out.extend_from_slice(b"\x1b[6~"),
                    Key::F1 => out.extend_from_slice(b"\x1bOP"),
                    Key::F2 => out.extend_from_slice(b"\x1bOQ"),
                    Key::F3 => out.extend_from_slice(b"\x1bOR"),
                    Key::F4 => out.extend_from_slice(b"\x1bOS"),
                    Key::F5 => out.extend_from_slice(b"\x1b[15~"),
                    Key::F6 => out.extend_from_slice(b"\x1b[17~"),
                    Key::F7 => out.extend_from_slice(b"\x1b[18~"),
                    Key::F8 => out.extend_from_slice(b"\x1b[19~"),
                    Key::F9 => out.extend_from_slice(b"\x1b[20~"),
                    Key::F10 => out.extend_from_slice(b"\x1b[21~"),
                    Key::F11 => out.extend_from_slice(b"\x1b[23~"),
                    Key::F12 => out.extend_from_slice(b"\x1b[24~"),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    if saw_copy_event || saw_ctrl_c_key {
        if has_selection {
            copy_requested = true;
        } else {
            out.push(3);
        }
    }

    TerminalInput { bytes: out, copy_requested }
}

fn key_to_ctrl_byte(key: Key) -> Option<u8> {
    let byte = match key {
        Key::A => 1, Key::B => 2, Key::C => 3, Key::D => 4, Key::E => 5,
        Key::F => 6, Key::G => 7, Key::H => 8, Key::I => 9, Key::J => 10,
        Key::K => 11, Key::L => 12, Key::M => 13, Key::N => 14, Key::O => 15,
        Key::P => 16, Key::Q => 17, Key::R => 18, Key::S => 19, Key::T => 20,
        Key::U => 21, Key::V => 22, Key::W => 23, Key::X => 24, Key::Y => 25,
        Key::Z => 26, _ => return None,
    };
    Some(byte)
}
