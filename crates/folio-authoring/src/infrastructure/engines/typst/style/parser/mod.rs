//! Parsing and rewriting `set page/text/par` and `// folio-theme:` blocks in `style.typ`.

use crate::infrastructure::engines::typst::{
    CalloutStyle, HeadingStyle, PageOrientation, PaperSize, PdfBundleConfig,
};

mod syntax;
use syntax::{
    find_set_call, insert_directive, normalize_hex_literal, parse_em_hundredths,
    parse_font_family, parse_margin_preset, parse_pt_tenths, parse_rgb_hex, rewrite_arg_list,
    split_top_level_args, unquote_typst_string,
};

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

