use super::PreviewImageContext;
use gpui_kit::component::text::{MarkdownExtensions, TextView};
use gpui_kit::{Image, ImageSource, SharedString};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Resolves a Markdown image URI to a GPUI [`ImageSource`].
///
/// Supports:
/// - Cached remote `http://` / `https://` images
/// - `file://` URIs
/// - Paths relative to the active document's directory or workspace root
#[must_use]
pub fn resolve_markdown_image_path(
    uri: &str,
    doc_dir: Option<&Path>,
    workspace_root: Option<&Path>,
) -> Option<PathBuf> {
    let trimmed = uri.trim();
    if trimmed.is_empty() || trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("file://") {
        return Some(PathBuf::from(rest));
    }

    let raw = Path::new(trimmed);
    if raw.is_absolute() {
        if raw.exists() {
            return Some(raw.to_path_buf());
        }
        if let Some(root) = workspace_root {
            let ws_rel = root.join(trimmed.trim_start_matches('/'));
            if ws_rel.exists() {
                return Some(ws_rel);
            }
        }
        return Some(raw.to_path_buf());
    }

    if let Some(dir) = doc_dir {
        let candidate = dir.join(raw);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    if let Some(root) = workspace_root {
        let candidate = root.join(raw);
        if candidate.exists() {
            return Some(candidate);
        }
    }

    doc_dir
        .map(|d| d.join(raw))
        .or_else(|| workspace_root.map(|r| r.join(raw)))
        .or_else(|| Some(raw.to_path_buf()))
}

/// Extracts `http://` and `https://` image URLs referenced in Markdown (`![alt](url)`).
#[must_use]
pub fn extract_remote_image_urls(markdown: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut rest = markdown;
    while let Some(idx) = rest.find("![") {
        rest = &rest[idx + 2..];
        let Some(close_bracket) = rest.find("](") else {
            break;
        };
        rest = &rest[close_bracket + 2..];
        let Some(close_paren) = rest.find(')') else {
            break;
        };
        let target = rest[..close_paren].trim();
        let url = target
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_matches(['<', '>']);
        if (url.starts_with("https://") || url.starts_with("http://"))
            && !urls.iter().any(|existing| existing == url)
        {
            urls.push(url.to_owned());
        }
        rest = &rest[close_paren + 1..];
    }
    urls
}

/// Parsed segment of a hybrid Markdown document containing optional `{=typst}` or `{=html}` blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkdownSegment {
    /// Standard Markdown content rendered with `TextView::markdown`.
    Markdown(String),
    /// Markdown content wrapped in `<div align="center">` / `<center>`.
    CenteredMarkdown(String),
    /// Standalone image inside a centered block, optionally with explicit pixel width.
    CenteredImage {
        /// Resolved image source URI or relative path.
        src: String,
        /// Optional width in pixels parsed from HTML `width="150px"` or Pandoc attrs.
        width_px: Option<u32>,
    },
    /// Raw Pandoc/Quarto `{=typst}` block compiled into an inline SVG.
    TypstBlock {
        /// Stable hash key used for caching compiled SVGs.
        key: String,
        /// Inner Typst source code inside the fenced block.
        source: String,
    },
    /// Raw Pandoc/Quarto `{=html}` block rendered with `TextView::html`.
    HtmlBlock(String),
}

/// Cached compilation result for a single embedded `{=typst}` block.
#[derive(Clone)]
pub enum TypstBlockRender {
    /// Compilation is running in the background.
    Loading,
    /// Compiled SVG ready to display inline.
    Rendered(Arc<Image>),
    /// Compilation error message displayed inline without breaking the rest of the preview.
    Error(SharedString),
}

/// Strips Pandoc/Quarto attribute blocks (`{width=65%}`, `{#fig-1 .center}`)
/// immediately following Markdown images (`![alt](path){...}`) for clean preview rendering.
#[must_use]
pub fn strip_pandoc_image_attrs(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut in_code_fence = false;

    for line in markdown.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_code_fence = !in_code_fence;
            out.push_str(line);
            continue;
        }
        if in_code_fence || !line.contains("![") {
            out.push_str(line);
            continue;
        }

        let mut rest = line;
        while let Some(img_start) = rest.find("![") {
            out.push_str(&rest[..img_start]);
            rest = &rest[img_start..];
            if let Some(mid) = rest.find("](")
                && let Some(rel_close) = rest[mid + 2..].find(')')
            {
                let after_paren = mid + 2 + rel_close + 1;
                out.push_str(&rest[..after_paren]);
                rest = &rest[after_paren..];
                if rest.starts_with('{')
                    && let Some(attr_end) = rest.find('}')
                {
                    rest = &rest[attr_end + 1..];
                }
            } else {
                out.push_str("![");
                rest = &rest[2..];
            }
        }
        out.push_str(rest);
    }
    out
}

/// Converts standalone HTML `<img src="..." alt="...">` tags outside code fences
/// into standard Markdown image syntax so the image resolver handles relative paths cleanly.
#[must_use]
pub fn normalize_html_images(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut in_code_fence = false;

    for line in markdown.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_code_fence = !in_code_fence;
            out.push_str(line);
            continue;
        }
        if in_code_fence || !line.to_ascii_lowercase().contains("<img ") {
            out.push_str(line);
            continue;
        }

        let lower = line.to_ascii_lowercase();
        let mut cursor = 0;
        while let Some(rel_start) = lower[cursor..].find("<img ") {
            let start = cursor + rel_start;
            out.push_str(&line[cursor..start]);
            if let Some(rel_end) = line[start..].find('>') {
                let tag = &line[start..=start + rel_end];
                if let Some(src) = extract_html_attr(tag, "src") {
                    let alt = extract_html_attr(tag, "alt").unwrap_or_default();
                    out.push_str("![");
                    out.push_str(&alt);
                    out.push_str("](");
                    out.push_str(&src);
                    out.push(')');
                    cursor = start + rel_end + 1;
                    continue;
                }
            }
            out.push_str("<img ");
            cursor = start + 5;
        }
        out.push_str(&line[cursor..]);
    }
    out
}

fn extract_html_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{name}=");
    let pos = lower.find(&needle)?;
    let rest = tag[pos + needle.len()..].trim_start();
    let first = rest.chars().next()?;
    if first == '"' || first == '\'' {
        let end = rest[1..].find(first)?;
        Some(rest[1..=end].to_owned())
    } else {
        let end = rest.find([' ', '>', '/']).unwrap_or(rest.len());
        Some(rest[..end].to_owned())
    }
}

fn parse_px_width(raw: &str) -> Option<u32> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let num = trimmed.strip_suffix("px").unwrap_or(&trimmed);
    num.parse::<u32>().ok().filter(|w| *w > 0 && *w <= 2000)
}

fn parse_standalone_image_line(trimmed: &str) -> Option<(String, Option<u32>)> {
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("<img ") && trimmed.ends_with('>') {
        let src = extract_html_attr(trimmed, "src")?;
        let width_px = extract_html_attr(trimmed, "width").and_then(|w| parse_px_width(&w));
        return Some((src, width_px));
    }
    if trimmed.starts_with("![")
        && let Some(mid) = trimmed.find("](")
        && let Some(close_rel) = trimmed[mid + 2..].find(')')
    {
        let after_paren = mid + 2 + close_rel + 1;
        let rest = trimmed[after_paren..].trim();
        let src = trimmed[mid + 2..mid + 2 + close_rel].trim().to_owned();
        if rest.is_empty() {
            return Some((src, None));
        }
        if rest.starts_with('{') && rest.ends_with('}') {
            let inner = &rest[1..rest.len() - 1];
            let width_px = extract_html_attr(inner, "width").and_then(|w| parse_px_width(&w));
            return Some((src, width_px));
        }
    }
    None
}

fn is_center_open_tag(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    (lower.starts_with("<div") && is_centered_html(&lower) && lower.ends_with('>'))
        || lower == "<center>"
        || (lower.starts_with("<p") && is_centered_html(&lower) && lower.ends_with('>'))
}

fn is_center_close_tag(trimmed: &str) -> bool {
    matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "</div>" | "</center>" | "</p>"
    )
}

/// Splits Markdown text into alternating Markdown, raw `{=typst}`, and raw `{=html}` segments.
///
/// Regular ```` ```typst ```` and ```` ```html ```` code blocks remain inside `MarkdownSegment::Markdown`.
#[must_use]
pub fn parse_markdown_segments(source: &str) -> Vec<MarkdownSegment> {
    #[derive(Clone, Copy)]
    enum RawKind {
        Typst,
        Html,
    }

    let push_md = |segments: &mut Vec<MarkdownSegment>, buf: &mut String, centered: bool| {
        if buf.trim().is_empty() {
            buf.clear();
            return;
        }
        let cleaned = normalize_html_images(&strip_pandoc_image_attrs(&std::mem::take(buf)));
        if centered {
            segments.push(MarkdownSegment::CenteredMarkdown(cleaned));
        } else {
            segments.push(MarkdownSegment::Markdown(cleaned));
        }
    };

    let mut segments = Vec::new();
    let mut md_buf = String::new();
    let mut raw_buf = String::new();
    let mut active_fence: Option<(char, RawKind)> = None;
    let mut centered_depth: usize = 0;

    for line in source.split_inclusive('\n') {
        let trimmed = line.trim();
        if let Some((fence_char, kind)) = active_fence {
            let is_closing = trimmed.len() >= 3 && trimmed.chars().all(|c| c == fence_char);
            if is_closing {
                let inner = raw_buf.trim().to_owned();
                if !inner.is_empty() {
                    match kind {
                        RawKind::Typst => {
                            let key = typst_block_key(&inner);
                            segments.push(MarkdownSegment::TypstBlock { key, source: inner });
                        }
                        RawKind::Html => {
                            segments.push(MarkdownSegment::HtmlBlock(inner));
                        }
                    }
                }
                raw_buf.clear();
                active_fence = None;
            } else {
                raw_buf.push_str(line);
            }
            continue;
        }

        let open_kind = match trimmed {
            "```{=typst}" | "~~~{=typst}" => Some(RawKind::Typst),
            "```{=html}" | "~~~{=html}" => Some(RawKind::Html),
            _ => None,
        };
        if let Some(kind) = open_kind {
            push_md(&mut segments, &mut md_buf, centered_depth > 0);
            active_fence = trimmed.chars().next().map(|c| (c, kind));
            raw_buf.clear();
        } else if is_center_open_tag(trimmed) {
            push_md(&mut segments, &mut md_buf, centered_depth > 0);
            centered_depth = centered_depth.saturating_add(1);
        } else if centered_depth > 0 && is_center_close_tag(trimmed) {
            push_md(&mut segments, &mut md_buf, true);
            centered_depth = centered_depth.saturating_sub(1);
        } else if centered_depth > 0
            && let Some((src, width_px)) = parse_standalone_image_line(trimmed)
        {
            push_md(&mut segments, &mut md_buf, true);
            segments.push(MarkdownSegment::CenteredImage { src, width_px });
        } else {
            md_buf.push_str(line);
        }
    }

    if let Some((fence_char, kind)) = active_fence {
        // Keep unclosed fence as raw Markdown so typing in progress never hides content.
        let marker = if fence_char == '~' { "~~~" } else { "```" };
        let attr = match kind {
            RawKind::Typst => "{=typst}",
            RawKind::Html => "{=html}",
        };
        md_buf.push_str(marker);
        md_buf.push_str(attr);
        md_buf.push('\n');
        md_buf.push_str(&raw_buf);
    }
    push_md(&mut segments, &mut md_buf, centered_depth > 0);
    segments
}

/// Returns `true` when an HTML snippet requests horizontal center alignment.
#[must_use]
pub fn is_centered_html(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("align=\"center\"")
        || lower.contains("align='center'")
        || lower.contains("text-align: center")
        || lower.contains("text-align:center")
        || lower.contains("<center")
}

pub(super) fn typst_block_key(source: &str) -> String {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Renders the preview pane header and body using semantic theme tokens.
pub(super) fn build_markdown_text_view(
    view_id: SharedString,
    md: &str,
    image_ctx: &PreviewImageContext,
    extensions: MarkdownExtensions,
) -> TextView {
    let doc_dir = image_ctx.doc_dir.clone();
    let ws_root = image_ctx.workspace_root.clone();
    let remote = Arc::clone(&image_ctx.remote_images);
    TextView::markdown(view_id, SharedString::from(md.to_owned()))
        .markdown_extensions(extensions)
        .image_source(move |uri| {
            let raw = uri.as_ref();
            if let Some(cached) = remote.get(raw) {
                return ImageSource::Image(Arc::clone(cached));
            }
            if let Some(local_path) =
                resolve_markdown_image_path(raw, doc_dir.as_deref(), ws_root.as_deref())
            {
                return ImageSource::from(local_path);
            }
            ImageSource::from(uri.clone())
        })
}
