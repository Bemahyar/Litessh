use egui::text::LayoutJob;
use egui::{Color32, Event, FontId, Key, TextFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellPos {
    pub row: u16,
    pub col: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub start: CellPos,
    pub end: CellPos,
}

impl Selection {
    pub fn ordered(&self) -> (CellPos, CellPos) {
        if (self.start.row, self.start.col) <= (self.end.row, self.end.col) {
            (self.start, self.end)
        } else {
            (self.end, self.start)
        }
    }

    pub fn contains(&self, row: u16, col: u16) -> bool {
        let (a, b) = self.ordered();
        let pos = (row, col);
        pos >= (a.row, a.col) && pos <= (b.row, b.col)
    }
}

pub struct TerminalInput {
    pub bytes: Vec<u8>,
    pub copy_requested: bool,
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

            let mut fg = ansi_color(cell.fgcolor(), default_fg, dark);
            let mut bg = ansi_color(cell.bgcolor(), default_bg, dark);

            if cell.inverse() {
                std::mem::swap(&mut fg, &mut bg);
            }

            if let Some(sel) = selection {
                if sel.contains(row, col) {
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

pub fn extract_selected_text(screen: &vt100::Screen, selection: Selection) -> String {
    let (rows, cols) = screen.size();
    let (a, b) = selection.ordered();
    let start_row = a.row.min(rows.saturating_sub(1));
    let end_row = b.row.min(rows.saturating_sub(1));

    let mut lines = Vec::new();
    for row in start_row..=end_row {
        let c_start = if row == start_row {
            a.col.min(cols.saturating_sub(1))
        } else {
            0
        };
        let c_end = if row == end_row {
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
            0 => if dark {
                Color32::from_rgb(36, 36, 44)
            } else {
                Color32::from_rgb(30, 30, 36)
            },
            1 => if dark {
                Color32::from_rgb(255, 95, 86)
            } else {
                Color32::from_rgb(206, 48, 44)
            },
            2 => if dark {
                Color32::from_rgb(56, 212, 108)
            } else {
                Color32::from_rgb(26, 146, 68)
            },
            3 => if dark {
                Color32::from_rgb(255, 206, 68)
            } else {
                Color32::from_rgb(176, 122, 10)
            },
            4 => if dark {
                Color32::from_rgb(66, 160, 255)
            } else {
                Color32::from_rgb(18, 104, 212)
            },
            5 => if dark {
                Color32::from_rgb(208, 126, 242)
            } else {
                Color32::from_rgb(152, 58, 196)
            },
            6 => if dark {
                Color32::from_rgb(80, 214, 224)
            } else {
                Color32::from_rgb(16, 138, 152)
            },
            7 => if dark {
                Color32::from_rgb(218, 220, 228)
            } else {
                Color32::from_rgb(96, 98, 110)
            },
            8 => Color32::from_rgb(112, 114, 128),
            9 => Color32::from_rgb(255, 118, 112),
            10 => Color32::from_rgb(94, 230, 140),
            11 => Color32::from_rgb(255, 224, 108),
            12 => Color32::from_rgb(110, 184, 255),
            13 => Color32::from_rgb(226, 156, 252),
            14 => Color32::from_rgb(116, 232, 242),
            15 => if dark {
                Color32::from_rgb(248, 249, 252)
            } else {
                Color32::from_rgb(20, 20, 26)
            },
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

pub fn collect_input_bytes(ctx: &egui::Context) -> TerminalInput {
    let mut out = Vec::new();
    let mut copy_requested = false;
    let (events, modifiers) = ctx.input(|i| (i.events.clone(), i.modifiers));

    for event in events {
        match event {
            Event::Text(text) => {
                if (!modifiers.ctrl || modifiers.alt) && !modifiers.command {
                    out.extend_from_slice(text.as_bytes());
                }
            }
            Event::Paste(text) => {
                let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
                out.extend_from_slice(normalized.as_bytes());
            }
            Event::Key {
                key,
                pressed: true,
                modifiers: key_mod,
                ..
            } => {
                if key_mod.ctrl && key_mod.shift && key == Key::C {
                    copy_requested = true;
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
                    Key::PageUp => out.extend_from_slice(b"\x1b[5~"),
                    Key::PageDown => out.extend_from_slice(b"\x1b[6~"),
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

    TerminalInput {
        bytes: out,
        copy_requested,
    }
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
