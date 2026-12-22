//! Markdown (and hybrid ```` ```{=typst} ````) to Typst markup converter.

use std::fmt::Write as _;
use std::path::Path;

use folio_kernel::WorkspaceFileResolver;

use super::paths::resolve_image_path;

/// Converts a Markdown (or Markdown + ```` ```{=typst} ```` hybrid) document into Typst markup.
#[must_use]
pub fn markdown_to_typst(markdown: &str, doc_dir: Option<&Path>) -> String {
    markdown_to_typst_with_resolver(markdown, doc_dir, None)
}

#[expect(clippy::too_many_lines)]
pub(super) fn markdown_to_typst_with_resolver(
    markdown: &str,
    doc_dir: Option<&Path>,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> String {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out = String::with_capacity(markdown.len() + 128);
    let mut idx = 0;
    let mut center_depth = 0usize;

    if lines.first().is_some_and(|l| l.trim() == "---") {
        let mut end = 1;
        while end < lines.len() {
            if matches!(lines[end].trim(), "---" | "...") {
                idx = end + 1;
                break;
            }
            end += 1;
        }
    }

    while idx < lines.len() {
        let line = lines[idx];
        let trimmed = line.trim();

        if let Some((fence_char, fence_len, info)) = parse_fence_open(trimmed) {
            let mut body = Vec::new();
            idx += 1;
            while idx < lines.len() {
                let candidate = lines[idx].trim();
                if is_fence_close(candidate, fence_char, fence_len) {
                    idx += 1;
                    break;
                }
                body.push(lines[idx]);
                idx += 1;
            }
            if info == "{=typst}" {
                for b in body {
                    out.push_str(b);
                    out.push('\n');
                }
            } else if info != "{=html}" {
                let lang = info.split_whitespace().next().unwrap_or("");
                let _ = writeln!(out, "```{lang}");
                for b in body {
                    out.push_str(b);
                    out.push('\n');
                }
                out.push_str("```\n");
            }
            continue;
        }

        if trimmed.eq_ignore_ascii_case("[[toc]]") || trimmed.eq_ignore_ascii_case("<!-- toc -->") {
            out.push_str("#outline(indent: auto)\n");
            idx += 1;
            continue;
        }

        if trimmed.starts_with("<!--") {
            if !trimmed.contains("-->") {
                idx += 1;
                while idx < lines.len() && !lines[idx].contains("-->") {
                    idx += 1;
                }
            }
            idx += 1;
            continue;
        }

        if is_center_open_tag(trimmed) {
            center_depth += 1;
            out.push_str("#align(center)[\n");
            idx += 1;
            continue;
        }
        if is_center_close_tag(trimmed) && center_depth > 0 {
            center_depth -= 1;
            out.push_str("]\n");
            idx += 1;
            continue;
        }

        if trimmed.starts_with(":::") {
            idx += 1;
            continue;
        }

        if trimmed.eq_ignore_ascii_case("<br>") || trimmed.eq_ignore_ascii_case("<br/>") {
            out.push_str("#v(0.6em)\n");
            idx += 1;
            continue;
        }
        if trimmed.eq_ignore_ascii_case("<hr>") || trimmed.eq_ignore_ascii_case("<hr/>") {
            out.push_str("#line(length: 100%, stroke: 0.5pt + luma(180))\n");
            idx += 1;
            continue;
        }
        if let Some((src, width)) = parse_html_img_line(trimmed) {
            emit_typst_image(&mut out, &src, width.as_deref(), doc_dir, resolver);
            idx += 1;
            continue;
        }

        if is_horizontal_rule(trimmed) {
            out.push_str("#line(length: 100%, stroke: 0.5pt + luma(180))\n");
            idx += 1;
            continue;
        }

        if let Some((level, rest)) = parse_heading(trimmed) {
            let eqs = "=".repeat(level);
            let _ = writeln!(
                out,
                "{eqs} {}",
                format_inline_typst_ctx(rest, doc_dir, resolver)
            );
            idx += 1;
            continue;
        }

        if trimmed.starts_with('|')
            && idx + 1 < lines.len()
            && is_table_separator(lines[idx + 1].trim())
        {
            let headers = split_table_row(trimmed);
            let cols = headers.len().max(1);
            idx += 2;
            let mut rows = Vec::new();
            while idx < lines.len() && lines[idx].trim().starts_with('|') {
                rows.push(split_table_row(lines[idx].trim()));
                idx += 1;
            }
            let _ = writeln!(
                out,
                "#table(columns: {cols}, stroke: 0.5pt + luma(200), inset: 6pt,"
            );
            for cell in headers {
                if cell.trim().is_empty() {
                    out.push_str("  [],\n");
                } else {
                    let _ = writeln!(
                        out,
                        "  [#strong[{}]],",
                        format_inline_typst_ctx(&cell, doc_dir, resolver)
                    );
                }
            }
            for row in rows {
                for col_idx in 0..cols {
                    let cell = row.get(col_idx).map_or("", String::as_str);
                    let _ = writeln!(
                        out,
                        "  [{}],",
                        format_inline_typst_ctx(cell, doc_dir, resolver)
                    );
                }
            }
            out.push_str(")\n");
            continue;
        }

        if let Some(quoted) = trimmed.strip_prefix("> ") {
            let _ = writeln!(
                out,
                "#quote[{}]",
                format_inline_typst_ctx(quoted, doc_dir, resolver)
            );
            idx += 1;
            continue;
        }

        if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let _ = writeln!(
                out,
                "- {}",
                format_inline_typst_ctx(item, doc_dir, resolver)
            );
            idx += 1;
            continue;
        }

        if let Some(item) = strip_ordered_list_prefix(trimmed) {
            let _ = writeln!(
                out,
                "+ {}",
                format_inline_typst_ctx(item, doc_dir, resolver)
            );
            idx += 1;
            continue;
        }

        if let Some((src, width)) = parse_markdown_image_line(trimmed) {
            emit_typst_image(&mut out, &src, width.as_deref(), doc_dir, resolver);
            idx += 1;
            continue;
        }

        if trimmed.is_empty() {
            out.push('\n');
        } else {
            let _ = writeln!(out, "{}", format_inline_typst_ctx(line, doc_dir, resolver));
        }
        idx += 1;
    }

    while center_depth > 0 {
        out.push_str("]\n");
        center_depth -= 1;
    }

    out
}

fn parse_fence_open(trimmed: &str) -> Option<(char, usize, &str)> {
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let len = trimmed.chars().take_while(|&c| c == first).count();
    if len < 3 {
        return None;
    }
    Some((first, len, trimmed[len..].trim()))
}

fn is_fence_close(trimmed: &str, fence_char: char, min_len: usize) -> bool {
    let count = trimmed.chars().take_while(|&c| c == fence_char).count();
    count >= min_len && trimmed[count..].trim().is_empty()
}

fn is_center_open_tag(trimmed: &str) -> bool {
    if trimmed.find('>') != Some(trimmed.len().saturating_sub(1)) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower == "<center>"
        || (lower.starts_with("<div") && lower.contains("align=\"center\""))
        || (lower.starts_with("<p") && lower.contains("align=\"center\""))
}

fn is_center_close_tag(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower == "</center>" || lower == "</div>" || lower == "</p>"
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    (trimmed.len() >= 3 && trimmed.chars().all(|c| c == '-'))
        || (trimmed.len() >= 3 && trimmed.chars().all(|c| c == '*'))
}

fn parse_heading(trimmed: &str) -> Option<(usize, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = trimmed[hashes..].strip_prefix(' ')?;
    Some((hashes, rest.trim()))
}

fn is_table_separator(trimmed: &str) -> bool {
    trimmed.starts_with('|')
        && trimmed.contains('-')
        && trimmed
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_table_row(trimmed: &str) -> Vec<String> {
    let inner = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    inner
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect()
}

fn strip_ordered_list_prefix(trimmed: &str) -> Option<&str> {
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    trimmed[digits..].strip_prefix(". ")
}

fn parse_html_img_line(trimmed: &str) -> Option<(String, Option<String>)> {
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("<img ") {
        return None;
    }
    let src = extract_attr(trimmed, "src")?;
    let width = extract_attr(trimmed, "width").map(|w| normalize_typst_length(&w));
    Some((src, width))
}

fn parse_markdown_image_line(trimmed: &str) -> Option<(String, Option<String>)> {
    if !trimmed.starts_with("![") {
        return None;
    }
    let close_alt = trimmed.find("](")?;
    let rest = &trimmed[close_alt + 2..];
    let close_url = rest.find(')')?;
    let raw_target = rest[..close_url].trim();
    let src = strip_markdown_target_title(raw_target).to_owned();
    let after = rest[close_url + 1..].trim();
    if !(after.is_empty() || after.starts_with('{') && after.ends_with('}')) {
        return None;
    }
    let width = after
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .and_then(|attrs| {
            attrs.split_whitespace().find_map(|tok| {
                tok.strip_prefix("width=")
                    .map(|val| normalize_typst_length(val.trim_matches('"')))
            })
        });
    Some((src, width))
}

fn strip_markdown_target_title(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('<')
        && let Some(end) = inner.find('>')
    {
        return inner[..end].trim();
    }
    if let Some(ws_idx) = trimmed.find(char::is_whitespace) {
        let after = trimmed[ws_idx..].trim_start();
        if after.starts_with('"') || after.starts_with('\'') || after.starts_with('(') {
            return &trimmed[..ws_idx];
        }
    }
    trimmed
}

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{name}=\"");
    let start = lower.find(&needle)? + needle.len();
    let end = tag[start..].find('"')?;
    Some(tag[start..start + end].to_owned())
}

fn normalize_typst_length(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(px_val) = trimmed.strip_suffix("px") {
        format!("{px_val}pt")
    } else if trimmed.chars().all(|c| c.is_ascii_digit()) {
        format!("{trimmed}pt")
    } else {
        trimmed.to_owned()
    }
}

fn emit_typst_image(
    out: &mut String,
    src: &str,
    width: Option<&str>,
    doc_dir: Option<&Path>,
    resolver: Option<&dyn WorkspaceFileResolver>,
) {
    if src.starts_with("http://") || src.starts_with("https://") {
        let escaped = format_inline_typst(src);
        let _ = writeln!(out, "#emph[({escaped})]");
        return;
    }

    if let Some(path) = resolve_image_path(src, doc_dir, resolver) {
        let safe = path.replace('\\', "\\\\").replace('"', "\\\"");
        match width {
            Some(w) => {
                let _ = writeln!(out, "#image(\"{safe}\", width: {w})");
            }
            None => {
                let _ = writeln!(out, "#image(\"{safe}\")");
            }
        }
    } else {
        let escaped = format_inline_typst(src);
        let _ = writeln!(out, "#emph[Missing image: {escaped}]");
    }
}

fn format_inline_typst(input: &str) -> String {
    format_inline_typst_ctx(input, None, None)
}

fn format_inline_typst_ctx(
    input: &str,
    doc_dir: Option<&Path>,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'<'
            && let Some(consumed) =
                try_consume_inline_html(&input[i..], &mut out, doc_dir, resolver)
        {
            i += consumed;
            continue;
        }

        if bytes[i] == b'`'
            && let Some(end) = input[i + 1..].find('`')
        {
            let code = &input[i + 1..i + 1 + end];
            out.push('`');
            out.push_str(code);
            out.push('`');
            i += end + 2;
            continue;
        }

        if input[i..].starts_with("**")
            && let Some(end) = input[i + 2..].find("**")
        {
            let inner = &input[i + 2..i + 2 + end];
            if !inner.trim().is_empty() {
                let _ = write!(
                    out,
                    "#strong[{}]",
                    format_inline_typst_ctx(inner, doc_dir, resolver)
                );
            }
            i += end + 4;
            continue;
        }

        if bytes[i] == b'*'
            && let Some(end) = input[i + 1..].find('*')
        {
            let inner = &input[i + 1..i + 1 + end];
            if !inner.trim().is_empty() {
                let _ = write!(
                    out,
                    "#emph[{}]",
                    format_inline_typst_ctx(inner, doc_dir, resolver)
                );
            }
            i += end + 2;
            continue;
        }

        if bytes[i] == b'['
            && let Some(close_bracket) = input[i + 1..].find("](")
            && let Some(close_paren) = input[i + 1 + close_bracket + 2..].find(')')
        {
            let label = &input[i + 1..i + 1 + close_bracket];
            let url_start = i + 1 + close_bracket + 2;
            let url = strip_markdown_target_title(&input[url_start..url_start + close_paren]);
            let safe_url = url.replace('\\', "\\\\").replace('"', "\\\"");
            let _ = write!(
                out,
                "#link(\"{safe_url}\")[{}]",
                format_inline_typst_ctx(label, doc_dir, resolver)
            );
            i = url_start + close_paren + 1;
            continue;
        }

        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        match ch {
            '#' | '$' | '@' | '<' | '>' | '\\' | '*' | '_' | '[' | ']' | '`' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
        i += ch.len_utf8();
    }

    out
}

fn try_consume_inline_html(
    rest: &str,
    out: &mut String,
    doc_dir: Option<&Path>,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> Option<usize> {
    let close_gt = rest.find('>')?;
    let tag = &rest[..=close_gt];
    let lower = tag.to_ascii_lowercase();

    if lower == "<br>" || lower == "<br/>" || lower == "<br />" {
        out.push_str("#linebreak() ");
        return Some(close_gt + 1);
    }

    if lower.starts_with("<img ")
        && let Some(src) = extract_attr(tag, "src")
    {
        let width = extract_attr(tag, "width").map(|w| normalize_typst_length(&w));
        emit_typst_image(out, &src, width.as_deref(), doc_dir, resolver);
        return Some(close_gt + 1);
    }

    if (lower.starts_with("<div") && lower.contains("align=\"center\""))
        || (lower.starts_with("<p") && lower.contains("align=\"center\""))
        || lower == "<center>"
    {
        let close_tag = if lower.starts_with("<div") {
            "</div>"
        } else if lower.starts_with("<p") {
            "</p>"
        } else {
            "</center>"
        };
        if let Some(end_idx) = rest[close_gt + 1..].to_ascii_lowercase().find(close_tag) {
            let inner = &rest[close_gt + 1..close_gt + 1 + end_idx];
            let rendered = format_inline_typst_ctx(inner, doc_dir, resolver);
            let _ = write!(out, "#align(center)[{rendered}]");
            return Some(close_gt + 1 + end_idx + close_tag.len());
        }
        return Some(close_gt + 1);
    }

    let paired_tags = [
        ("<b>", "</b>", "#strong["),
        ("<strong>", "</strong>", "#strong["),
        ("<i>", "</i>", "#emph["),
        ("<em>", "</em>", "#emph["),
        ("<u>", "</u>", "#underline["),
        ("<sup>", "</sup>", "#super["),
        ("<sub>", "</sub>", "#sub["),
    ];
    for (open, close, typst_prefix) in paired_tags {
        if lower == open
            && let Some(end_idx) = rest[close_gt + 1..].to_ascii_lowercase().find(close)
        {
            let inner = &rest[close_gt + 1..close_gt + 1 + end_idx];
            let rendered = format_inline_typst_ctx(inner, doc_dir, resolver);
            let _ = write!(out, "{typst_prefix}{rendered}]");
            return Some(close_gt + 1 + end_idx + close.len());
        }
    }

    if lower == "<code>"
        && let Some(end_idx) = rest[close_gt + 1..].to_ascii_lowercase().find("</code>")
    {
        let inner = &rest[close_gt + 1..close_gt + 1 + end_idx];
        out.push('`');
        out.push_str(inner);
        out.push('`');
        return Some(close_gt + 1 + end_idx + "</code>".len());
    }

    if lower.starts_with("<a ")
        && let Some(href) = extract_attr(tag, "href")
        && let Some(end_idx) = rest[close_gt + 1..].to_ascii_lowercase().find("</a>")
    {
        let inner = &rest[close_gt + 1..close_gt + 1 + end_idx];
        let safe_url = href.replace('\\', "\\\\").replace('"', "\\\"");
        let rendered = format_inline_typst_ctx(inner, doc_dir, resolver);
        let _ = write!(out, "#link(\"{safe_url}\")[{rendered}]");
        return Some(close_gt + 1 + end_idx + "</a>".len());
    }

    if matches!(
        lower.as_str(),
        "<div>" | "</div>" | "<p>" | "</p>" | "<span>" | "</span>" | "</center>"
    ) {
        return Some(close_gt + 1);
    }

    None
}
