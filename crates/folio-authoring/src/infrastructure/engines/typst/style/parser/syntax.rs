use std::fmt::Write as _;

use crate::infrastructure::engines::typst::MarginPreset;

pub(super) fn normalize_hex_literal(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let digits = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if (digits.len() == 6 || digits.len() == 8) && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("#{}", digits.to_ascii_uppercase()))
    } else {
        None
    }
}

pub(super) fn parse_rgb_hex(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let inner = trimmed.strip_prefix("rgb(")?.strip_suffix(')')?.trim();
    let unquoted = unquote_typst_string(inner)?;
    normalize_hex_literal(&unquoted)
}

pub(super) fn parse_em_hundredths(raw: &str) -> Option<u16> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let val = trimmed.strip_suffix("em")?.trim().parse::<f32>().ok()?;
    let hundredths = (val * 100.0).round();
    if !hundredths.is_finite() {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some((hundredths as i32).clamp(40, 150) as u16)
}

pub(super) fn parse_pt_tenths(raw: &str) -> Option<u16> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let val = trimmed.strip_suffix("pt")?.trim().parse::<f32>().ok()?;
    let tenths = (val * 10.0).round();
    if !tenths.is_finite() {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some((tenths as i32).clamp(70, 200) as u16)
}

pub(super) fn find_set_call<'a>(src: &'a str, target: &str) -> Option<(usize, usize, &'a str)> {
    let bytes = src.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() {
        let Some(rel) = src[idx..].find("set") else {
            break;
        };
        let pos = idx + rel;
        let prev_ok = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric() && bytes[pos - 1] != b'_';
        let after_set = pos + 3;
        let next_ws = src[after_set..]
            .chars()
            .next()
            .is_some_and(char::is_whitespace);
        if prev_ok && next_ws {
            let trimmed_start = after_set
                + src[after_set..]
                    .find(|c: char| !c.is_whitespace())
                    .unwrap_or(0);
            if src[trimmed_start..].starts_with(target) {
                let after_target = trimmed_start + target.len();
                let rest = &src[after_target..];
                let ws_len = rest.find(|c: char| !c.is_whitespace()).unwrap_or(0);
                let open_paren = after_target + ws_len;
                if bytes.get(open_paren) == Some(&b'(')
                    && let Some(close_paren) = find_matching_paren(src, open_paren)
                {
                    return Some((
                        open_paren + 1,
                        close_paren,
                        &src[open_paren + 1..close_paren],
                    ));
                }
            }
        }
        idx = pos + 3;
    }
    None
}

pub(super) fn find_matching_paren(src: &str, open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    for (offset, ch) in src[open_idx..].char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }
        match ch {
            '"' => in_quotes = true,
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(open_idx + offset);
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn split_top_level_args(args: &str) -> Vec<(Option<String>, String)> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    let mut start = 0usize;

    for (idx, ch) in args.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }
        match ch {
            '"' => in_quotes = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                push_arg(&mut parts, &args[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    push_arg(&mut parts, &args[start..]);
    parts
}

pub(super) fn push_arg(out: &mut Vec<(Option<String>, String)>, raw: &str) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Some((key, val)) = trimmed.split_once(':') {
        let key = key.trim();
        if !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            out.push((Some(key.to_owned()), val.trim().to_owned()));
            return;
        }
    }
    out.push((None, trimmed.to_owned()));
}

pub(super) fn rewrite_arg_list(
    existing_args: &str,
    updates: &[(&str, Option<String>)],
    removable_when_none: &[&str],
) -> String {
    let mut parsed = split_top_level_args(existing_args);
    for (key, new_val) in updates {
        let pos = parsed
            .iter()
            .position(|(existing_key, _)| existing_key.as_deref() == Some(*key));
        match (pos, new_val) {
            (Some(idx), Some(val)) => parsed[idx].1.clone_from(val),
            (Some(idx), None) if removable_when_none.contains(key) => {
                parsed.remove(idx);
            }
            (None, Some(val)) => parsed.push((Some((*key).to_owned()), val.clone())),
            _ => {}
        }
    }

    let mut rendered = String::new();
    for (idx, (key, val)) in parsed.iter().enumerate() {
        if idx > 0 {
            rendered.push_str(", ");
        }
        if let Some(key) = key {
            let _ = write!(rendered, "{key}: {val}");
        } else {
            rendered.push_str(val);
        }
    }
    rendered
}

pub(super) fn insert_directive(src: &str, directive: &str) -> String {
    if let Some(project_pos) = src.find("#let project")
        && let Some(rel_brace) = src[project_pos..].find('{')
    {
        let insert_at = project_pos + rel_brace + 1;
        let mut out = String::with_capacity(src.len() + directive.len() + 6);
        out.push_str(&src[..insert_at]);
        out.push_str("\n  ");
        out.push_str(directive);
        out.push_str(&src[insert_at..]);
        return out;
    }
    format!("#{directive}\n{src}")
}

pub(super) fn unquote_typst_string(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        Some(
            trimmed[1..trimmed.len() - 1]
                .replace("\\\"", "\"")
                .replace("\\\\", "\\"),
        )
    } else {
        None
    }
}

pub(super) fn parse_font_family(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if let Some(single) = unquote_typst_string(trimmed) {
        return (!single.is_empty()).then_some(single);
    }
    if trimmed.starts_with('(') && trimmed.ends_with(')') {
        let inner = &trimmed[1..trimmed.len() - 1];
        for item in inner.split(',') {
            if let Some(first) = unquote_typst_string(item)
                && !first.is_empty()
            {
                return Some(first);
            }
        }
    }
    None
}

pub(super) fn parse_margin_preset(raw: &str) -> Option<MarginPreset> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if let Some(num) = trimmed
        .strip_suffix("cm")
        .and_then(|n| n.trim().parse::<f32>().ok())
    {
        if num <= 1.6 {
            return Some(MarginPreset::Narrow);
        }
        if num >= 2.7 {
            return Some(MarginPreset::Wide);
        }
        return Some(MarginPreset::Normal);
    }
    if let Some(num) = trimmed
        .strip_suffix("mm")
        .and_then(|n| n.trim().parse::<f32>().ok())
    {
        if num <= 16.0 {
            return Some(MarginPreset::Narrow);
        }
        if num >= 27.0 {
            return Some(MarginPreset::Wide);
        }
        return Some(MarginPreset::Normal);
    }
    None
}
