use alacritty_terminal::vte::ansi::{Color as AnsiColor, NamedColor};
use gpui_kit::{Hsla, KeyDownEvent, rgb};

pub(super) fn ansi_color_to_hsla(color: AnsiColor, default_fg: Hsla) -> Hsla {
    ansi_color_to_hsla_opt(color, default_fg).unwrap_or(default_fg)
}

pub(super) fn ansi_color_to_hsla_opt(color: AnsiColor, default_fg: Hsla) -> Option<Hsla> {
    match color {
        AnsiColor::Named(named) => named_color_to_hsla(named, default_fg),
        AnsiColor::Spec(rgb_val) => {
            let hex =
                (u32::from(rgb_val.r) << 16) | (u32::from(rgb_val.g) << 8) | u32::from(rgb_val.b);
            Some(rgb(hex).into())
        }
        AnsiColor::Indexed(idx) => Some(ansi_256_to_hsla(idx)),
    }
}

fn named_color_to_hsla(named: NamedColor, default_fg: Hsla) -> Option<Hsla> {
    match named {
        NamedColor::Background => None,
        NamedColor::Foreground | NamedColor::Cursor | NamedColor::DimForeground => Some(default_fg),
        NamedColor::Black | NamedColor::DimBlack => Some(rgb(0x001e_1e2e).into()),
        NamedColor::Red | NamedColor::DimRed | NamedColor::BrightRed => {
            Some(rgb(0x00f3_8ba8).into())
        }
        NamedColor::Green | NamedColor::DimGreen | NamedColor::BrightGreen => {
            Some(rgb(0x00a6_e3a1).into())
        }
        NamedColor::Yellow | NamedColor::DimYellow | NamedColor::BrightYellow => {
            Some(rgb(0x00f9_e2af).into())
        }
        NamedColor::Blue | NamedColor::DimBlue | NamedColor::BrightBlue => {
            Some(rgb(0x0089_b4fa).into())
        }
        NamedColor::Magenta | NamedColor::DimMagenta | NamedColor::BrightMagenta => {
            Some(rgb(0x00cb_a6f7).into())
        }
        NamedColor::Cyan | NamedColor::DimCyan | NamedColor::BrightCyan => {
            Some(rgb(0x0094_e2d5).into())
        }
        NamedColor::White | NamedColor::DimWhite => Some(rgb(0x00cd_d6f4).into()),
        NamedColor::BrightBlack => Some(rgb(0x0058_5b70).into()),
        NamedColor::BrightWhite | NamedColor::BrightForeground => Some(rgb(0x00ff_ffff).into()),
    }
}

fn ansi_256_to_hsla(idx: u8) -> Hsla {
    const ANSI_16: [u32; 16] = [
        0x001e_1e2e,
        0x00f3_8ba8,
        0x00a6_e3a1,
        0x00f9_e2af,
        0x0089_b4fa,
        0x00cb_a6f7,
        0x0094_e2d5,
        0x00cd_d6f4,
        0x0058_5b70,
        0x00f3_8ba8,
        0x00a6_e3a1,
        0x00f9_e2af,
        0x0089_b4fa,
        0x00cb_a6f7,
        0x0094_e2d5,
        0x00ff_ffff,
    ];
    if idx < 16 {
        return rgb(ANSI_16[usize::from(idx)]).into();
    }
    if idx < 232 {
        let v = idx - 16;
        let r = (v / 36) % 6;
        let g = (v / 6) % 6;
        let b = v % 6;
        let scale = |c: u8| -> u32 { if c == 0 { 0 } else { 55 + u32::from(c) * 40 } };
        let hex = (scale(r) << 16) | (scale(g) << 8) | scale(b);
        return rgb(hex).into();
    }
    let gray = 8 + u32::from(idx - 232) * 10;
    let hex = (gray << 16) | (gray << 8) | gray;
    rgb(hex).into()
}

pub(in super::super) fn encode_keystroke(event: &KeyDownEvent, app_cursor: bool) -> Option<Vec<u8>> {
    let ks = &event.keystroke;
    let key = ks.key.as_str();
    let mods = ks.modifiers;

    if mods.control && !mods.alt && !mods.platform && key.len() == 1 {
        let ch = key.as_bytes()[0].to_ascii_lowercase();
        if ch.is_ascii_lowercase() {
            return Some(vec![ch - b'a' + 1]);
        }
        match ch {
            b'[' => return Some(vec![0x1b]),
            b'\\' => return Some(vec![0x1c]),
            b']' => return Some(vec![0x1d]),
            b'^' | b'6' => return Some(vec![0x1e]),
            b'_' | b'-' => return Some(vec![0x1f]),
            b' ' | b'2' => return Some(vec![0x00]),
            _ => {}
        }
    }

    let named: Option<&[u8]> = match key {
        "enter" => Some(b"\r"),
        "backspace" => Some(if mods.alt { b"\x1b\x7f" } else { b"\x7f" }),
        "tab" => Some(if mods.shift { b"\x1b[Z" } else { b"\t" }),
        "escape" => Some(b"\x1b"),
        "space" => Some(b" "),
        "up" => Some(if app_cursor { b"\x1bOA" } else { b"\x1b[A" }),
        "down" => Some(if app_cursor { b"\x1bOB" } else { b"\x1b[B" }),
        "right" => Some(if app_cursor { b"\x1bOC" } else { b"\x1b[C" }),
        "left" => Some(if app_cursor { b"\x1bOD" } else { b"\x1b[D" }),
        "home" => Some(if app_cursor { b"\x1bOH" } else { b"\x1b[H" }),
        "end" => Some(if app_cursor { b"\x1bOF" } else { b"\x1b[F" }),
        "insert" => Some(b"\x1b[2~"),
        "delete" => Some(b"\x1b[3~"),
        "pageup" => Some(b"\x1b[5~"),
        "pagedown" => Some(b"\x1b[6~"),
        "f1" => Some(b"\x1bOP"),
        "f2" => Some(b"\x1bOQ"),
        "f3" => Some(b"\x1bOR"),
        "f4" => Some(b"\x1bOS"),
        "f5" => Some(b"\x1b[15~"),
        "f6" => Some(b"\x1b[17~"),
        "f7" => Some(b"\x1b[18~"),
        "f8" => Some(b"\x1b[19~"),
        "f9" => Some(b"\x1b[20~"),
        "f10" => Some(b"\x1b[21~"),
        "f11" => Some(b"\x1b[23~"),
        "f12" => Some(b"\x1b[24~"),
        _ => None,
    };

    if let Some(seq) = named {
        return Some(seq.to_vec());
    }

    if !mods.control
        && !mods.platform
        && let Some(key_char) = ks.key_char.as_deref()
        && !key_char.is_empty()
    {
        let mut out = Vec::new();
        if mods.alt {
            out.push(0x1b);
        }
        out.extend_from_slice(key_char.as_bytes());
        return Some(out);
    }

    None
}
