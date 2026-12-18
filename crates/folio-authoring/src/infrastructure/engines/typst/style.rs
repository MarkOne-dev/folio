//! Bidirectional synchronization between PDF Studio settings and Typst `style.typ` templates.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use super::{
    CalloutStyle, HeadingStyle, MarginPreset, PageOrientation, PaperSize, PdfBundleConfig,
};

const CANDIDATE_STYLE_PATHS: [&str; 2] = ["templates/style.typ", "typst/templates/style.typ"];
const CANDIDATE_ENTRY_PATHS: [&str; 2] = ["main.typ", "typst/main.typ"];

/// Parsed structure of a managed Typst entry file (`main.typ` or `typst/main.typ`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedEntryTyp {
    /// Ordered workspace-relative paths referenced by `#include "..."`.
    pub includes: Vec<PathBuf>,
    /// Whether `#outline(...)` is present in the entry file.
    pub include_toc: bool,
    /// `0`-based index within `includes` where `#outline(...)` appears (e.g. `0` = before first include).
    pub toc_position: usize,
}

/// Finds the workspace-relative path to the managed Typst entry file (`main.typ` or `typst/main.typ`).
#[must_use]
pub fn discover_entry_typ(workspace_root: &Path) -> Option<PathBuf> {
    for rel in CANDIDATE_ENTRY_PATHS {
        let candidate = PathBuf::from(rel);
        if workspace_root.join(&candidate).is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Parses `#include "..."` and `#outline(...)` order from `entry_src`.
///
/// Paths in `#include` are resolved relative to `entry_rel.parent()`.
#[must_use]
pub fn parse_entry_typ(entry_src: &str, entry_rel: &Path) -> ParsedEntryTyp {
    let entry_dir = entry_rel.parent().unwrap_or_else(|| Path::new(""));
    let mut parsed = ParsedEntryTyp::default();

    for line in entry_src.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") {
            continue;
        }
        if trimmed.starts_with("#outline") || trimmed.starts_with("outline(") {
            if !parsed.include_toc {
                parsed.include_toc = true;
                parsed.toc_position = parsed.includes.len();
            }
            continue;
        }
        if let Some(rel_str) = parse_include_line(trimmed) {
            let joined = if entry_dir.as_os_str().is_empty() {
                PathBuf::from(rel_str)
            } else {
                entry_dir.join(rel_str)
            };
            let normalized = normalize_rel_path(&joined);
            if !normalized.as_os_str().is_empty() && !parsed.includes.contains(&normalized) {
                parsed.includes.push(normalized);
            }
        }
    }

    parsed
}

/// Rewrites the `#outline(...)` and `#include "..."` assembly section of `entry_src`,
/// preserving the preamble (`#import`, `#show`, etc.) above it.
#[must_use]
pub fn update_entry_typ(
    entry_src: &str,
    entry_rel: &Path,
    ordered_includes: &[PathBuf],
    include_toc: bool,
    toc_position: usize,
    page_break_between_files: bool,
) -> String {
    let entry_dir = entry_rel.parent().unwrap_or_else(|| Path::new(""));
    let mut preamble_lines: Vec<&str> = Vec::new();
    for line in entry_src.lines() {
        let trimmed = line.trim();
        if parse_include_line(trimmed).is_some()
            || trimmed.starts_with("#outline")
            || trimmed.starts_with("#pagebreak")
        {
            break;
        }
        preamble_lines.push(line);
    }

    while preamble_lines
        .last()
        .is_some_and(|line| line.trim().is_empty())
    {
        preamble_lines.pop();
    }

    let mut out = preamble_lines.join("\n");
    if !out.is_empty() {
        out.push_str("\n\n");
    }

    let toc_idx = toc_position.min(ordered_includes.len());
    let mut emitted_any = false;

    for (idx, inc) in ordered_includes.iter().enumerate() {
        if include_toc && idx == toc_idx {
            if emitted_any && page_break_between_files {
                out.push_str("#pagebreak(weak: true)\n");
            }
            out.push_str("#outline(indent: auto)\n");
            emitted_any = true;
        }
        if emitted_any && page_break_between_files {
            out.push_str("#pagebreak(weak: true)\n");
        }
        let rel = inc.strip_prefix(entry_dir).unwrap_or(inc);
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let _ = writeln!(out, "#include \"{rel_str}\"");
        emitted_any = true;
    }

    if include_toc && toc_idx >= ordered_includes.len() {
        if emitted_any && page_break_between_files {
            out.push_str("#pagebreak(weak: true)\n");
        }
        out.push_str("#outline(indent: auto)\n");
    }

    out
}

fn parse_include_line(trimmed: &str) -> Option<&str> {
    let rest = trimmed
        .strip_prefix("#include")
        .or_else(|| trimmed.strip_prefix("include"))?
        .trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn normalize_rel_path(path: &Path) -> PathBuf {
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for comp in path.components() {
        match comp {
            std::path::Component::Normal(s) => parts.push(s.to_os_string()),
            std::path::Component::ParentDir => {
                parts.pop();
            }
            std::path::Component::CurDir
            | std::path::Component::RootDir
            | std::path::Component::Prefix(_) => {}
        }
    }
    parts.into_iter().collect()
}

/// Capabilities detected inside a project's `style.typ` template.
#[expect(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StyleCapabilities {
    /// Whether `set page(...)` is present.
    pub has_page: bool,
    /// Whether `set text(...)` is present.
    pub has_text: bool,
    /// Whether `set par(...)` is present.
    pub has_par: bool,
    /// Whether Folio theme metadata (`// folio-theme:`) is present.
    pub has_theme: bool,
}

impl StyleCapabilities {
    /// All layout capabilities enabled (used when no custom `style.typ` restricts them).
    #[must_use]
    pub const fn all() -> Self {
        Self {
            has_page: true,
            has_text: true,
            has_par: true,
            has_theme: true,
        }
    }
}

/// Inspects `style.typ` to determine which layout sections/rules it declares.
#[must_use]
pub fn inspect_style_typ(src: &str) -> StyleCapabilities {
    StyleCapabilities {
        has_page: find_set_call(src, "page").is_some(),
        has_text: find_set_call(src, "text").is_some(),
        has_par: find_set_call(src, "par").is_some(),
        has_theme: src
            .lines()
            .any(|line| line.trim().starts_with("// folio-theme:")),
    }
}

/// Finds the workspace-relative path to the active Typst style template, if one exists.
#[must_use]
pub fn discover_style_template(workspace_root: &Path, configured: Option<&str>) -> Option<PathBuf> {
    if let Some(rel) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        let candidate = PathBuf::from(rel);
        if workspace_root.join(&candidate).is_file() {
            return Some(candidate);
        }
    }
    for rel in CANDIDATE_STYLE_PATHS {
        let candidate = PathBuf::from(rel);
        if workspace_root.join(&candidate).is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Wraps a standalone Typst chapter/file with the project's `style.typ` template
/// if it does not already import a style or declare page setup.
#[must_use]
pub fn wrap_chapter_with_style(
    doc_rel: &Path,
    source: &str,
    style_rel: &Path,
    style_src: &str,
) -> String {
    if doc_rel == style_rel {
        return source.to_owned();
    }
    let has_own_layout = source.lines().any(|line| {
        let t = line.trim_start();
        t.starts_with("#import") || t.starts_with("#show:") || t.starts_with("#set page(")
    });
    if has_own_layout {
        return source.to_owned();
    }

    let style_posix = style_rel
        .to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_owned();
    if style_src.contains("let project(") {
        format!("#import \"/{style_posix}\": project\n#show: project.with()\n\n{source}")
    } else if style_src.trim().is_empty() {
        source.to_owned()
    } else {
        format!("{style_src}\n\n{source}")
    }
}

/// Parses `set page(...)` and `set text(...)` directives from `style.typ` into `config`.
///
/// Returns `true` if at least one directive was recognized.
pub fn parse_style_typ(src: &str, config: &mut PdfBundleConfig) -> bool {
    let mut found = false;

    if let Some((_, _, args)) = find_set_call(src, "page") {
        found = true;
        parse_style_page_args(args, config);
    }

    if let Some((_, _, args)) = find_set_call(src, "text") {
        found = true;
        parse_style_text_args(args, config);
    }

    if let Some((_, _, args)) = find_set_call(src, "par") {
        found = true;
        for (key, val) in split_top_level_args(args) {
            match key.as_deref() {
                Some("leading") => {
                    if let Some(hundredths) = parse_em_hundredths(&val) {
                        config.leading_hundredths = hundredths;
                    }
                }
                Some("justify") => config.justify = val.trim() == "true",
                _ => {}
            }
        }
    }

    for line in src.lines() {
        if let Some(meta) = line.trim().strip_prefix("// folio-theme:") {
            found = true;
            for pair in meta.split(',') {
                if let Some((k, v)) = pair.trim().split_once('=') {
                    match k.trim() {
                        "accent" => {
                            if let Some(hex) = normalize_hex_literal(v.trim()) {
                                config.accent_color = hex;
                            }
                        }
                        "heading" => config.heading_style = HeadingStyle::parse(v),
                        "callout" => config.callout_style = CalloutStyle::parse(v),
                        _ => {}
                    }
                }
            }
        }
    }

    found
}

fn parse_style_page_args(args: &str, config: &mut PdfBundleConfig) {
    let parsed = split_top_level_args(args);
    let mut saw_flipped = false;
    for (key, val) in &parsed {
        match key.as_deref() {
            Some("paper") => {
                if let Some(paper) = unquote_typst_string(val) {
                    config.paper = match paper.to_ascii_lowercase().as_str() {
                        "us-letter" | "letter" => PaperSize::Letter,
                        "us-legal" | "legal" => PaperSize::Legal,
                        _ => PaperSize::A4,
                    };
                }
            }
            Some("flipped") => {
                saw_flipped = true;
                config.orientation = if val.trim() == "true" {
                    PageOrientation::Landscape
                } else {
                    PageOrientation::Portrait
                };
            }
            Some("margin") => {
                if let Some(preset) = parse_margin_preset(val) {
                    config.margin = preset;
                }
            }
            Some("numbering") => config.show_page_numbers = val.trim() != "none",
            Some("header") => config.show_header = val.trim() != "none",
            _ => {}
        }
    }
    if !saw_flipped {
        config.orientation = PageOrientation::Portrait;
    }
}

fn parse_style_text_args(args: &str, config: &mut PdfBundleConfig) {
    let parsed = split_top_level_args(args);
    let mut saw_font = false;
    for (key, val) in &parsed {
        match key.as_deref() {
            Some("font") => {
                saw_font = true;
                config.font_family = parse_font_family(val);
            }
            Some("size") => {
                if let Some(tenths) = parse_pt_tenths(val) {
                    config.font_size_tenths = tenths;
                }
            }
            Some("fill") => {
                if let Some(hex) = parse_rgb_hex(val) {
                    config.text_color = hex;
                }
            }
            _ => {}
        }
    }
    if !saw_font {
        config.font_family = None;
    }
}

/// Updates existing directives in `src` to match `config` without injecting missing sections.
#[must_use]
pub fn update_style_typ(src: &str, config: &PdfBundleConfig) -> String {
    let mut out = src.to_owned();

    if let Some((start, end, args)) = find_set_call(&out, "page") {
        let page_args_updates = build_page_args(config);
        let updated = rewrite_arg_list(args, &page_args_updates, &["flipped", "header"]);
        out.replace_range(start..end, &updated);
    }

    if let Some((start, end, args)) = find_set_call(&out, "text") {
        let include_fill = split_top_level_args(args)
            .iter()
            .any(|(k, _)| k.as_deref() == Some("fill"))
            || inspect_style_typ(&out).has_theme;
        let text_args_updates = build_text_args(config, include_fill);
        let updated = rewrite_arg_list(args, &text_args_updates, &["font"]);
        out.replace_range(start..end, &updated);
    }

    if let Some((start, end, args)) = find_set_call(&out, "par") {
        let par_args_updates = build_par_args(config);
        let updated = rewrite_arg_list(args, &par_args_updates, &[]);
        out.replace_range(start..end, &updated);
    }

    if inspect_style_typ(&out).has_theme {
        out = upsert_theme_block(&out, config);
    }
    out
}

/// Explicitly enables Folio's full typography, color, heading, and callout theme in `src`.
#[must_use]
pub fn enable_folio_theme_in_style_typ(src: &str, config: &PdfBundleConfig) -> String {
    let mut out = update_style_typ(src, config);
    if find_set_call(&out, "par").is_none() {
        let line = format!(
            "set par({})",
            rewrite_arg_list("", &build_par_args(config), &[])
        );
        out = insert_directive(&out, &line);
    }
    if let Some((start, end, args)) = find_set_call(&out, "text") {
        let text_args_updates = build_text_args(config, true);
        let updated = rewrite_arg_list(args, &text_args_updates, &["font"]);
        out.replace_range(start..end, &updated);
    }
    upsert_theme_block(&out, config)
}

fn build_page_args(config: &PdfBundleConfig) -> Vec<(&'static str, Option<String>)> {
    let flipped = (config.orientation == PageOrientation::Landscape).then(|| "true".to_owned());
    let numbering = if config.show_page_numbers {
        "\"1 / 1\""
    } else {
        "none"
    };
    let header = config
        .show_header
        .then(|| "align(right)[#text(size: 8.5pt, fill: luma(130))[Folio Document]]".to_owned());
    vec![
        ("paper", Some(format!("\"{}\"", config.paper.typst_name()))),
        ("flipped", flipped),
        ("margin", Some(config.margin.typst_margin().to_owned())),
        ("numbering", Some(numbering.to_owned())),
        ("header", header),
    ]
}

fn build_text_args(
    config: &PdfBundleConfig,
    include_fill: bool,
) -> Vec<(&'static str, Option<String>)> {
    let font = config
        .font_family
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|family| {
            let escaped = family.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{escaped}\"")
        });
    let size_tenths = config.font_size_tenths.clamp(70, 200);
    let size = if size_tenths % 10 == 0 {
        format!("{}pt", size_tenths / 10)
    } else {
        format!("{}.{}pt", size_tenths / 10, size_tenths % 10)
    };
    let mut args = vec![("font", font), ("size", Some(size))];
    if include_fill {
        let fill =
            normalize_hex_literal(&config.text_color).unwrap_or_else(|| "#18181B".to_owned());
        args.push(("fill", Some(format!("rgb(\"{fill}\")"))));
    }
    args
}

fn build_par_args(config: &PdfBundleConfig) -> Vec<(&'static str, Option<String>)> {
    let leading = f32::from(config.leading_hundredths.clamp(40, 150)) / 100.0;
    vec![
        ("leading", Some(format!("{leading:.2}em"))),
        ("justify", Some(config.justify.to_string())),
    ]
}

fn upsert_theme_block(src: &str, config: &PdfBundleConfig) -> String {
    const START_MARKER: &str = "// folio:theme:start";
    const END_MARKER: &str = "// folio:theme:end";

    let accent =
        normalize_hex_literal(&config.accent_color).unwrap_or_else(|| "#2563EB".to_owned());
    let heading_rule = match config.heading_style {
        HeadingStyle::Clean => "set heading(numbering: none)".to_owned(),
        HeadingStyle::Numbered => format!(
            "set heading(numbering: \"1.1\")\n  show heading: it => block(below: 0.7em)[#text(fill: rgb(\"{accent}\"))[#it]]"
        ),
        HeadingStyle::Underlined => format!(
            "set heading(numbering: \"1.1\")\n  show heading.where(level: 1): it => block(below: 0.8em)[#text(fill: rgb(\"{accent}\"))[#it]#v(-0.4em)#line(length: 100%, stroke: 0.75pt + rgb(\"{accent}\"))]"
        ),
        HeadingStyle::Editorial => format!(
            "set heading(numbering: none)\n  show heading.where(level: 1): it => block(below: 0.9em)[#text(tracking: 0.06em, fill: rgb(\"{accent}\"))[#upper(it.body)]]"
        ),
    };
    let callout_body = match config.callout_style {
        CalloutStyle::LeftBar => format!(
            "block(width: 100%, inset: (left: 10pt, y: 8pt, right: 8pt), stroke: (left: 2.5pt + rgb(\"{accent}\")))[#if title != none [*#title*\\ ] #body]"
        ),
        CalloutStyle::SoftTint => format!(
            "block(width: 100%, inset: 10pt, radius: 4pt, fill: rgb(\"{accent}\").lighten(90%))[#if title != none [#text(weight: \"bold\", fill: rgb(\"{accent}\"))[#title]\\ ] #body]"
        ),
        CalloutStyle::Bordered => format!(
            "block(width: 100%, inset: 10pt, radius: 4pt, stroke: 0.8pt + rgb(\"{accent}\"))[#if title != none [*#title*\\ ] #body]"
        ),
        CalloutStyle::ClassicRule => format!(
            "block(width: 100%, inset: (y: 8pt), stroke: (top: 1pt + rgb(\"{accent}\"), bottom: 1pt + rgb(\"{accent}\")))[#if title != none [*#title*\\ ] #body]"
        ),
    };

    let block = format!(
        "  {START_MARKER}\n  // folio-theme: accent={accent}, heading={}, callout={}\n  {heading_rule}\n  {END_MARKER}",
        config.heading_style.as_str(),
        config.callout_style.as_str(),
    );
    let callout_def = format!("#let callout(title: none, body) = {callout_body}");

    let mut out = if let (Some(s), Some(e)) = (src.find(START_MARKER), src.find(END_MARKER)) {
        let line_start = src[..s].rfind('\n').map_or(0, |p| p + 1);
        let block_end = e + END_MARKER.len();
        let mut next = String::with_capacity(src.len() + block.len());
        next.push_str(&src[..line_start]);
        next.push_str(&block);
        next.push_str(&src[block_end..]);
        next
    } else {
        insert_directive(src, block.trim_start())
    };

    if let Some(pos) = out.find("#let callout(") {
        let line_end = out[pos..].find('\n').map_or(out.len(), |off| pos + off);
        out.replace_range(pos..line_end, &callout_def);
    } else {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&callout_def);
        out.push('\n');
    }

    out
}

fn normalize_hex_literal(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let digits = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if (digits.len() == 6 || digits.len() == 8) && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("#{}", digits.to_ascii_uppercase()))
    } else {
        None
    }
}

fn parse_rgb_hex(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let inner = trimmed.strip_prefix("rgb(")?.strip_suffix(')')?.trim();
    let unquoted = unquote_typst_string(inner)?;
    normalize_hex_literal(&unquoted)
}

fn parse_em_hundredths(raw: &str) -> Option<u16> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let val = trimmed.strip_suffix("em")?.trim().parse::<f32>().ok()?;
    let hundredths = (val * 100.0).round();
    if !hundredths.is_finite() {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some((hundredths as i32).clamp(40, 150) as u16)
}

/// Finds the inner argument slice `(args_start, args_end, args_str)` of `set <target>(...)`.
fn find_set_call<'a>(src: &'a str, target: &str) -> Option<(usize, usize, &'a str)> {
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
                if bytes.get(open_paren) == Some(&b'(') {
                    if let Some(close_paren) = find_matching_paren(src, open_paren) {
                        return Some((
                            open_paren + 1,
                            close_paren,
                            &src[open_paren + 1..close_paren],
                        ));
                    }
                }
            }
        }
        idx = pos + 3;
    }
    None
}

fn find_matching_paren(src: &str, open_idx: usize) -> Option<usize> {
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

fn split_top_level_args(args: &str) -> Vec<(Option<String>, String)> {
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

fn push_arg(out: &mut Vec<(Option<String>, String)>, raw: &str) {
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

fn rewrite_arg_list(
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

fn insert_directive(src: &str, directive: &str) -> String {
    if let Some(project_pos) = src.find("#let project") {
        if let Some(rel_brace) = src[project_pos..].find('{') {
            let insert_at = project_pos + rel_brace + 1;
            let mut out = String::with_capacity(src.len() + directive.len() + 6);
            out.push_str(&src[..insert_at]);
            out.push_str("\n  ");
            out.push_str(directive);
            out.push_str(&src[insert_at..]);
            return out;
        }
    }
    format!("#{directive}\n{src}")
}

fn unquote_typst_string(raw: &str) -> Option<String> {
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

fn parse_font_family(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if let Some(single) = unquote_typst_string(trimmed) {
        return (!single.is_empty()).then_some(single);
    }
    if trimmed.starts_with('(') && trimmed.ends_with(')') {
        let inner = &trimmed[1..trimmed.len() - 1];
        for item in inner.split(',') {
            if let Some(first) = unquote_typst_string(item) {
                if !first.is_empty() {
                    return Some(first);
                }
            }
        }
    }
    None
}

fn parse_margin_preset(raw: &str) -> Option<MarginPreset> {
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

/// Parses active `// folio-slot:<cat>:start:<id>`, `// folio-design:<id>:start`,
/// or `#import "presets/<id>.typ"` blocks in `style_src`.
#[must_use]
pub fn parse_active_design_libraries(style_src: &str) -> BTreeSet<String> {
    let mut active = BTreeSet::new();
    for line in style_src.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("// folio-slot:")
            && let Some((_, id)) = rest.split_once(":start:")
        {
            active.insert(id.trim().to_owned());
        } else if let Some(rest) = trimmed.strip_prefix("// folio-design:")
            && let Some(id) = rest.strip_suffix(":start")
        {
            active.insert(id.trim().to_owned());
        } else if let Some(rest) = trimmed
            .strip_prefix("#import \"presets/")
            .or_else(|| trimmed.strip_prefix("import \"presets/"))
            && let Some((id, _)) = rest.split_once(".typ\"")
        {
            active.insert(id.trim().to_owned());
        }
    }
    active
}

/// Removes any `// folio-design:<id>:start` or `// folio-slot:<cat>:start:<id>` blocks
/// whose `presets/<id>.typ` file does not exist inside `style_dir`.
#[must_use]
pub fn prune_missing_preset_imports(style_src: &str, style_dir: &Path) -> String {
    let mut out = Vec::new();
    let mut skip_until: Option<String> = None;

    for line in style_src.lines() {
        let trimmed = line.trim();
        if let Some(end_marker) = &skip_until {
            if trimmed == end_marker {
                skip_until = None;
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("// folio-design:")
            && let Some(id) = rest.strip_suffix(":start")
        {
            let id = id.trim();
            if !style_dir.join("presets").join(format!("{id}.typ")).is_file() {
                skip_until = Some(format!("// folio-design:{id}:end"));
                continue;
            }
        } else if let Some(rest) = trimmed.strip_prefix("// folio-slot:")
            && let Some((cat, id)) = rest.split_once(":start:")
        {
            let id = id.trim();
            if !style_dir.join("presets").join(format!("{id}.typ")).is_file() {
                skip_until = Some(format!("// folio-slot:{}:end", cat.trim()));
                continue;
            }
        }
        out.push(line);
    }

    let mut joined = out.join("\n");
    if style_src.ends_with('\n') && !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

/// Applies or removes an exclusive global design slot for `category` inside `style_src`.
///
/// Replaces any previous preset in the same `category` slot and returns `(updated_src, replaced_pkg_id)`.
#[must_use]
pub fn apply_design_slot_in_style(
    style_src: &str,
    category: &str,
    pkg_id: &str,
    apply_fn: &str,
    theme: &str,
    accent_hex: &str,
    enable: bool,
) -> (String, Option<String>) {
    let slot_prefix = format!("// folio-slot:{category}:start:");
    let end_marker = format!("// folio-slot:{category}:end");
    let legacy_start = format!("// folio-design:{pkg_id}:start");
    let legacy_end = format!("// folio-design:{pkg_id}:end");
    let mut replaced_id: Option<String> = None;

    let mut cleaned = Vec::new();
    let mut skip_end: Option<String> = None;
    for line in style_src.lines() {
        let trimmed = line.trim();
        if let Some(marker) = &skip_end {
            if trimmed == marker {
                skip_end = None;
            }
            continue;
        }
        if let Some(prev_id) = trimmed.strip_prefix(&slot_prefix) {
            let prev = prev_id.trim();
            if !prev.is_empty() && prev != pkg_id {
                replaced_id = Some(prev.to_owned());
            }
            skip_end = Some(end_marker.clone());
            continue;
        }
        if trimmed == legacy_start {
            skip_end = Some(legacy_end.clone());
            continue;
        }
        cleaned.push(line);
    }

    let mut out = if enable {
        let safe_cat: String = category
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let alias = format!("_slot_{safe_cat}");
        let block = format!(
            "  {slot_prefix}{pkg_id}\n  import \"presets/{pkg_id}.typ\" as {alias}\n  show: {alias}.{apply_fn}.with(theme: \"{theme}\", accent: rgb(\"{accent_hex}\"))\n  {end_marker}"
        );
        if let Some(body_idx) = cleaned.iter().rposition(|l| l.trim() == "body") {
            let mut result_lines: Vec<String> =
                cleaned[..body_idx].iter().map(|s| (*s).to_owned()).collect();
            result_lines.push(block);
            result_lines.extend(cleaned[body_idx..].iter().map(|s| (*s).to_owned()));
            result_lines.join("\n")
        } else {
            let top_block = format!(
                "{slot_prefix}{pkg_id}\n#import \"presets/{pkg_id}.typ\" as {alias}\n#show: {alias}.{apply_fn}.with(theme: \"{theme}\", accent: rgb(\"{accent_hex}\"))\n{end_marker}\n"
            );
            let rest = cleaned.join("\n");
            format!("{top_block}{rest}")
        }
    } else {
        cleaned.join("\n")
    };

    if style_src.ends_with('\n') && !out.ends_with('\n') {
        out.push('\n');
    }
    (out, replaced_id)
}

/// Inserts or removes an idempotent `// folio-design:<id>:start` block in `style_src`.
#[must_use]
pub fn toggle_design_library_in_style(
    style_src: &str,
    id: &str,
    snippet: &str,
    enable: bool,
) -> String {
    let start_marker = format!("// folio-design:{id}:start");
    let end_marker = format!("// folio-design:{id}:end");

    let mut cleaned = Vec::new();
    let mut skipping = false;
    for line in style_src.lines() {
        let trimmed = line.trim();
        if trimmed == start_marker {
            skipping = true;
            continue;
        }
        if skipping {
            if trimmed == end_marker {
                skipping = false;
            }
            continue;
        }
        cleaned.push(line);
    }

    let mut out = if enable {
        let mut prefix = format!("{start_marker}\n{snippet}\n{end_marker}\n");
        let body = cleaned.join("\n");
        if !body.is_empty() {
            prefix.push_str(&body);
        }
        prefix
    } else {
        cleaned.join("\n")
    };

    if style_src.ends_with('\n') && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn parse_pt_tenths(raw: &str) -> Option<u16> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let val = trimmed.strip_suffix("pt")?.trim().parse::<f32>().ok()?;
    let tenths = (val * 10.0).round();
    if !tenths.is_finite() {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some((tenths as i32).clamp(70, 200) as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_style_typ_preserving_project_wrapper() {
        let src = concat!(
            "#let project(title: \"\", body) = {\n",
            "  set page(paper: \"a4\", margin: 2.2cm, numbering: \"1 / 1\")\n",
            "  set text(size: 11pt)\n",
            "  align(center)[#text(size: 20pt, weight: \"bold\")[#title]]\n",
            "  v(1em)\n",
            "  body\n",
            "}\n",
        );

        let mut cfg = PdfBundleConfig::default();
        assert!(parse_style_typ(src, &mut cfg));
        assert_eq!(cfg.paper, PaperSize::A4);
        assert_eq!(cfg.margin, MarginPreset::Normal);
        assert_eq!(cfg.font_size_tenths, 110);
        assert!(cfg.show_page_numbers);

        cfg.paper = PaperSize::Letter;
        cfg.orientation = PageOrientation::Landscape;
        cfg.margin = MarginPreset::Narrow;
        cfg.show_page_numbers = false;
        cfg.font_family = Some("Inter".to_owned());
        cfg.font_size_tenths = 105;

        let updated = update_style_typ(src, &cfg);
        assert!(updated.contains("paper: \"us-letter\""));
        assert!(updated.contains("flipped: true"));
        assert!(updated.contains("margin: 1.4cm"));
        assert!(updated.contains("numbering: none"));
        assert!(updated.contains("font: \"Inter\""));
        assert!(updated.contains("size: 10.5pt"));
        // Does not inject par or theme block into a minimal style.typ without them.
        assert!(!updated.contains("folio-theme:"));
        assert!(!updated.contains("set par("));
        // Preserves title heading rule untouched.
        assert!(updated.contains("#text(size: 20pt, weight: \"bold\")[#title]"));

        let themed = enable_folio_theme_in_style_typ(&updated, &cfg);
        assert!(themed.contains("folio-theme: accent=#2563EB"));
        assert!(themed.contains("set par(leading: 0.65em, justify: false)"));
        assert!(themed.contains("#let callout("));

        let mut reparsed = PdfBundleConfig::default();
        assert!(parse_style_typ(&updated, &mut reparsed));
        assert_eq!(reparsed.paper, PaperSize::Letter);
        assert_eq!(reparsed.orientation, PageOrientation::Landscape);
        assert_eq!(reparsed.margin, MarginPreset::Narrow);
        assert!(!reparsed.show_page_numbers);
        assert_eq!(reparsed.font_family.as_deref(), Some("Inter"));
        assert_eq!(reparsed.font_size_tenths, 105);
    }

    #[test]
    fn toggle_design_library_is_idempotent() {
        let base = "#let project(title: \"\", body) = {\n  body\n}\n";
        let with_codly = toggle_design_library_in_style(
            base,
            "codly",
            "#import \"@preview/codly:1.3.0\": *\n#show: codly-init.with()",
            true,
        );
        assert!(parse_active_design_libraries(&with_codly).contains("codly"));
        assert!(with_codly.contains("#let project"));

        let removed = toggle_design_library_in_style(&with_codly, "codly", "", false);
        assert!(!parse_active_design_libraries(&removed).contains("codly"));
        assert_eq!(removed, base);
    }

    #[test]
    fn slot_replaces_previous_preset_in_same_category() {
        let base = "#let project(title: \"\", body) = {\n  set text(size: 11pt)\n  body\n}\n";
        let (step1, rep1) = apply_design_slot_in_style(
            base,
            "tables",
            "academic-table",
            "apply",
            "light",
            "#2563EB",
            true,
        );
        assert!(rep1.is_none());
        assert!(parse_active_design_libraries(&step1).contains("academic-table"));
        assert!(step1.contains("  import \"presets/academic-table.typ\" as _slot_tables"));
        assert!(step1.contains("  show: _slot_tables.apply.with("));
        assert!(!step1.contains("#import"));
        assert!(!step1.contains("#show:"));

        let (step2, rep2) = apply_design_slot_in_style(
            &step1,
            "tables",
            "minimal-table",
            "apply",
            "light",
            "#2563EB",
            true,
        );
        assert_eq!(rep2.as_deref(), Some("academic-table"));
        let active = parse_active_design_libraries(&step2);
        assert!(active.contains("minimal-table"));
        assert!(!active.contains("academic-table"));
    }

    #[test]
    fn roundtrips_entry_typ_preserving_preamble() {
        let entry_rel = Path::new("typst/main.typ");
        let src = concat!(
            "#import \"templates/style.typ\": project\n\n",
            "#show: project.with(title: \"Demo\")\n\n",
            "#include \"chapters/01-intro.typ\"\n",
        );

        let parsed = parse_entry_typ(src, entry_rel);
        assert_eq!(
            parsed.includes,
            vec![PathBuf::from("typst/chapters/01-intro.typ")]
        );
        assert!(!parsed.include_toc);

        let updated = update_entry_typ(
            src,
            entry_rel,
            &[
                PathBuf::from("typst/chapters/02-design.typ"),
                PathBuf::from("typst/chapters/01-intro.typ"),
            ],
            true,
            1,
            true,
        );
        assert!(updated.contains("#import \"templates/style.typ\": project"));
        assert!(updated.contains("#show: project.with(title: \"Demo\")"));
        assert!(updated.contains("#include \"chapters/02-design.typ\"\n#pagebreak(weak: true)\n#outline(indent: auto)\n#pagebreak(weak: true)\n#include \"chapters/01-intro.typ\""));

        let reparsed = parse_entry_typ(&updated, entry_rel);
        assert_eq!(
            reparsed.includes,
            vec![
                PathBuf::from("typst/chapters/02-design.typ"),
                PathBuf::from("typst/chapters/01-intro.typ"),
            ]
        );
        assert!(reparsed.include_toc);
        assert_eq!(reparsed.toc_position, 1);
    }

    #[test]
    fn wrap_chapter_with_style_applies_project_wrapper_when_absent() {
        let style_rel = Path::new("typst/templates/style.typ");
        let chapter_rel = Path::new("typst/chapters/01-intro.typ");
        let style_src = "#let project(body) = {\n  set page(paper: \"a4\")\n  body\n}\n";
        let wrapped = wrap_chapter_with_style(chapter_rel, "= Intro\nHello", style_rel, style_src);
        assert!(wrapped.starts_with("#import \"/typst/templates/style.typ\": project\n#show: project.with()\n\n= Intro"));

        // Does not double-wrap when file already imports a style.
        let already = "#import \"../templates/style.typ\": project\n= Intro";
        assert_eq!(
            wrap_chapter_with_style(chapter_rel, already, style_rel, style_src),
            already
        );
    }
}
