//! Live preview state and rendering helpers for Markdown and Typst documents.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use folio_authoring::engines::pdf_rasterizer::TempPdfFile;
use folio_kernel::{DocumentId, PreviewPage, RenderedContent};
use gpui_kit::gpui::{UniformListScrollHandle, uniform_list};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::text::{MarkdownExtensions, TextView};

use super::markdown_plugins::folio_markdown_extensions;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _};
use gpui_kit::{
    App, ClickEvent, ClipboardItem, Entity, FontWeight, Image, ImageFormat, ImageSource,
    InteractiveElement as _, IntoElement, ParentElement as _, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, img, px,
};

/// A single rendered preview page with its intrinsic typographic dimensions.
#[derive(Clone)]
pub struct PreviewRenderedPage {
    /// Cached SVG image handle for GPUI rendering.
    pub image: Arc<Image>,
    /// Page width in typographic points.
    pub width_pt: f32,
    /// Page height in typographic points.
    pub height_pt: f32,
}

/// Current content displayed inside the preview pane.
#[derive(Clone, Default)]
pub enum PreviewContent {
    /// No document is active or no preview has been generated yet.
    #[default]
    Empty,
    /// A document compilation is currently running in the background.
    Compiling,
    /// Live Markdown source pre-parsed into segments (with Pandoc image attrs stripped).
    Markdown(Arc<[MarkdownSegment]>),
    /// Compiled SVG/PNG pages produced by a document engine.
    Pages(Vec<PreviewRenderedPage>),
    /// Compiled PDF retained on disk for lazy on-demand single-page rasterization.
    LazyPdf {
        /// Owning document identifier.
        doc_id: DocumentId,
        /// Temporary compiled PDF handle cleaned up on drop.
        pdf: Arc<TempPdfFile>,
        /// Total number of pages in the PDF.
        page_count: usize,
        /// Page width in typographic points.
        width_pt: f32,
        /// Page height in typographic points.
        height_pt: f32,
    },
    /// No registered preview engine supports the active format.
    Unsupported,
    /// Required external compiler toolchain is not installed.
    MissingEngine {
        /// Engine identifier (e.g. `"typst"`).
        engine_id: String,
        /// Human-readable engine name (e.g. `"Typst"`).
        engine_name: String,
    },
    /// Preview compilation or loading failed with a specific reason.
    Error {
        /// Short error headline.
        summary: String,
        /// Detailed diagnostic or engine error message.
        detail: String,
    },
}

impl PreviewContent {
    /// Converts engine preview pages into GPU-cacheable SVG [`Image`] handles.
    #[must_use]
    pub fn from_pages(pages: &[PreviewPage]) -> Self {
        let rendered: Vec<PreviewRenderedPage> = pages
            .iter()
            .filter_map(|page| match page.content() {
                RenderedContent::Svg(svg) => {
                    #[expect(clippy::cast_possible_truncation)]
                    let w = page.width_pt() as f32;
                    #[expect(clippy::cast_possible_truncation)]
                    let h = page.height_pt() as f32;
                    Some(PreviewRenderedPage {
                        image: Arc::new(Image::from_bytes(
                            ImageFormat::Svg,
                            svg.as_bytes().to_vec(),
                        )),
                        width_pt: if w > 1.0 { w } else { 595.28 },
                        height_pt: if h > 1.0 { h } else { 841.89 },
                    })
                }
                RenderedContent::Rgba { .. } => None,
            })
            .collect();
        if rendered.is_empty() {
            Self::Error {
                summary: "No pages were rendered".to_owned(),
                detail: "The engine finished without producing any preview pages. Check your document content or Diagnostics.".to_owned(),
            }
        } else {
            Self::Pages(rendered)
        }
    }
}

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

fn typst_block_key(source: &str) -> String {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Shared click callback type used by preview header controls.
pub type PreviewClickCb = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Shared callback type for requesting lazy PDF page rasterizations.
pub type PreviewPdfPageRequestCb = Rc<dyn Fn(DocumentId, std::ops::Range<usize>, &mut App) + 'static>;

/// Shared callback type for sending a preview compiler error to the active AI agent.
pub type PreviewSendErrorCb = Rc<dyn Fn(String, &mut Window, &mut App) + 'static>;

/// Context passed into the Markdown preview pane for resolving local and remote images.
#[derive(Clone, Default)]
pub struct PreviewImageContext {
    /// Directory containing the active Markdown file.
    pub doc_dir: Option<PathBuf>,
    /// Root directory of the open workspace.
    pub workspace_root: Option<PathBuf>,
    /// Pre-fetched remote images keyed by URL.
    pub remote_images: Arc<HashMap<String, Arc<Image>>>,
    /// Cached SVG renders for embedded `{=typst}` blocks keyed by block hash.
    pub typst_blocks: Arc<HashMap<String, TypstBlockRender>>,
    /// Shared scroll handle used for bidirectional scroll sync with the editor.
    pub scroll_handle: ScrollHandle,
    /// Optional font family override for live Markdown preview.
    pub font_family: Option<String>,
    /// Base font size in logical pixels for live Markdown preview.
    pub font_size_px: u16,
    /// Zoom percentage (`25..=250`, `100` by default) for page-based preview.
    pub zoom_pct: u16,
    /// Manual zoom percentage input entity for typing a custom zoom level.
    pub zoom_input: Option<Entity<InputState>>,
    /// Click handler to zoom out (`-25%`).
    pub on_zoom_out: Option<PreviewClickCb>,
    /// Click handler to zoom in (`+25%`).
    pub on_zoom_in: Option<PreviewClickCb>,
    /// Click handler to reset zoom to `100%`.
    pub on_zoom_reset: Option<PreviewClickCb>,
    /// Virtualized scroll handle for lazy PDF previews.
    pub pdf_scroll_handle: UniformListScrollHandle,
    /// Cached rasterized pages for lazy PDF previews keyed by `(DocumentId, page_index)`.
    pub lazy_pdf_pages: Arc<HashMap<(DocumentId, usize), Arc<Image>>>,
    /// Callback to request on-demand rasterization of visible PDF pages.
    pub on_request_pdf_pages: Option<PreviewPdfPageRequestCb>,
    /// Callback to send a preview compiler error to the active AI agent.
    pub on_send_error_to_agent: Option<PreviewSendErrorCb>,
}

/// Renders the preview pane header and body using semantic theme tokens.
fn build_markdown_text_view(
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

// Declarative view layout for Markdown, hybrid Typst blocks, and Typst SVG pages.
#[expect(clippy::too_many_lines)]
pub fn render_preview_pane(
    content: &PreviewContent,
    image_ctx: &PreviewImageContext,
    title: SharedString,
    compiling_label: SharedString,
    empty_label: SharedString,
    unsupported_label: SharedString,
    cx: &App,
) -> impl IntoElement {
    let body = match content {
        PreviewContent::Empty => centered_message(empty_label, cx).into_any_element(),
        PreviewContent::Compiling => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .child(Spinner::new().small().color(cx.theme().primary))
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(compiling_label),
            )
            .into_any_element(),
        PreviewContent::Unsupported => centered_message(unsupported_label, cx).into_any_element(),
        PreviewContent::MissingEngine {
            engine_id,
            engine_name,
        } => centered_message(
            SharedString::from(format!(
                "{engine_name} engine ({engine_id}) is not installed. Install it in Settings → Engines (or New Project)."
            )),
            cx,
        )
        .into_any_element(),
        PreviewContent::Error { summary, detail } => {
            let full_error = format!("{summary}\n\n{detail}");
            let copy_error = full_error.clone();
            let send_cb = image_ctx.on_send_error_to_agent.clone();
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p_6()
                .child(
                    div()
                        .w_full()
                        .max_w(px(540.0))
                        .p_4()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(cx.theme().danger.opacity(0.45))
                        .bg(cx.theme().danger.opacity(0.08))
                        .v_flex()
                        .gap_2()
                        .child(
                            div()
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            Icon::new(LucideIcon::TriangleAlert)
                                                .small()
                                                .text_color(cx.theme().danger),
                                        )
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(cx.theme().foreground)
                                                .child(summary.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            Button::new("preview-error-copy")
                                                .ghost()
                                                .xsmall()
                                                .icon(Icon::new(LucideIcon::Copy).xsmall())
                                                .label("Copy")
                                                .on_click(move |_, _, cx| {
                                                    cx.write_to_clipboard(
                                                        ClipboardItem::new_string(
                                                            copy_error.clone(),
                                                        ),
                                                    );
                                                }),
                                        )
                                        .child(
                                            Button::new("preview-error-send-agent")
                                                .ghost()
                                                .xsmall()
                                                .icon(Icon::new(LucideIcon::Sparkles).xsmall())
                                                .label("Send to Agent")
                                                .on_click(move |_, window, cx| {
                                                    if let Some(cb) = &send_cb {
                                                        cb(full_error.clone(), window, cx);
                                                    }
                                                }),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .p_2p5()
                                .rounded(cx.theme().radius)
                                .border_1()
                                .border_color(cx.theme().border)
                                .bg(cx.theme().background.opacity(0.7))
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(detail.clone()),
                        ),
                )
                .into_any_element()
        }
        PreviewContent::Markdown(segments) => {
            let mut stack = div()
                .id("preview-markdown-scroll")
                .track_scroll(&image_ctx.scroll_handle)
                .size_full()
                .v_flex()
                .gap_3()
                .overflow_y_scroll()
                .px_6()
                .py_5();
            if let Some(family) = image_ctx.font_family.as_deref().filter(|s| !s.is_empty()) {
                stack = stack.font_family(SharedString::from(family.to_owned()));
            }
            if image_ctx.font_size_px > 0 {
                stack = stack.text_size(px(f32::from(image_ctx.font_size_px)));
            }
            let extensions = folio_markdown_extensions();

            for (index, segment) in segments.iter().enumerate() {
                match segment {
                    MarkdownSegment::Markdown(md) => {
                        let view_id = SharedString::from(format!("preview-markdown-view-{index}"));
                        stack = stack.child(build_markdown_text_view(
                            view_id,
                            md,
                            image_ctx,
                            extensions.clone(),
                        ));
                    }
                    MarkdownSegment::CenteredMarkdown(md) => {
                        let view_id = SharedString::from(format!("preview-md-center-{index}"));
                        stack = stack.child(
                            div().w_full().v_flex().items_center().text_center().child(
                                build_markdown_text_view(
                                    view_id,
                                    md,
                                    image_ctx,
                                    extensions.clone(),
                                ),
                            ),
                        );
                    }
                    MarkdownSegment::CenteredImage { src, width_px } => {
                        let source = if let Some(cached) = image_ctx.remote_images.get(src) {
                            ImageSource::Image(Arc::clone(cached))
                        } else if let Some(local_path) = resolve_markdown_image_path(
                            src,
                            image_ctx.doc_dir.as_deref(),
                            image_ctx.workspace_root.as_deref(),
                        ) {
                            ImageSource::from(local_path)
                        } else {
                            ImageSource::from(SharedString::from(src.clone()))
                        };
                        let mut image_el = img(source);
                        if let Some(w) = width_px {
                            #[expect(clippy::cast_precision_loss)]
                            let w_f32 = *w as f32;
                            image_el = image_el.w(px(w_f32));
                        } else {
                            image_el = image_el.max_w(px(720.0));
                        }
                        stack = stack.child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .py_1()
                                .child(image_el),
                        );
                    }
                    MarkdownSegment::TypstBlock { key, .. } => {
                        let block_el = match image_ctx.typst_blocks.get(key) {
                            Some(TypstBlockRender::Rendered(svg_img)) => div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    img(ImageSource::Image(Arc::clone(svg_img)))
                                        .w_full()
                                        .max_w(px(720.0)),
                                )
                                .into_any_element(),
                            Some(TypstBlockRender::Error(err)) => div()
                                .w_full()
                                .px_3()
                                .py_2()
                                .rounded(cx.theme().radius)
                                .border_1()
                                .border_color(cx.theme().danger)
                                .bg(cx.theme().danger.opacity(0.1))
                                .text_xs()
                                .text_color(cx.theme().danger)
                                .child(err.clone())
                                .into_any_element(),
                            Some(TypstBlockRender::Loading) | None => div()
                                .w_full()
                                .py_2()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(compiling_label.clone())
                                .into_any_element(),
                        };
                        stack = stack.child(block_el);
                    }
                    MarkdownSegment::HtmlBlock(html) => {
                        let doc_dir = image_ctx.doc_dir.clone();
                        let ws_root = image_ctx.workspace_root.clone();
                        let remote = Arc::clone(&image_ctx.remote_images);
                        let centered = is_centered_html(html);
                        let view_id = SharedString::from(format!("preview-html-view-{index}"));
                        let view = TextView::html(view_id, SharedString::from(html.clone()))
                            .image_source(move |uri| {
                                let raw = uri.as_ref();
                                if let Some(cached) = remote.get(raw) {
                                    return ImageSource::Image(Arc::clone(cached));
                                }
                                if let Some(local_path) = resolve_markdown_image_path(
                                    raw,
                                    doc_dir.as_deref(),
                                    ws_root.as_deref(),
                                ) {
                                    return ImageSource::from(local_path);
                                }
                                ImageSource::from(uri.clone())
                            });
                        let el = if centered {
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(view)
                                .into_any_element()
                        } else {
                            div().w_full().child(view).into_any_element()
                        };
                        stack = stack.child(el);
                    }
                }
            }

            stack.into_any_element()
        }
        PreviewContent::LazyPdf {
            doc_id,
            page_count,
            width_pt,
            height_pt,
            ..
        } => render_lazy_pdf_preview(
            doc_id,
            *page_count,
            *width_pt,
            *height_pt,
            image_ctx,
            empty_label,
            cx,
        )
        .into_any_element(),
        PreviewContent::Pages(pages) => {
            if pages.is_empty() {
                centered_message(empty_label, cx).into_any_element()
            } else {
                let mut stack = div()
                    .id("preview-typst-scroll")
                    .track_scroll(&image_ctx.scroll_handle)
                    .size_full()
                    .v_flex()
                    .items_center()
                    .gap_4()
                    .p_6()
                    .overflow_scroll()
                    .bg(cx.theme().muted);

                let zoom_pct = if image_ctx.zoom_pct == 0 {
                    100
                } else {
                    image_ctx.zoom_pct.clamp(25, 250)
                };
                let zoom_factor = f32::from(zoom_pct) / 100.0;
                let total = pages.len();
                for (index, page) in pages.iter().enumerate() {
                    let page_id = format!("preview-page-{index}");
                    let scale = (640.0_f32 / page.width_pt.max(1.0)) * zoom_factor;
                    let card_w = page.width_pt * scale;
                    let card_h = page.height_pt * scale;
                    stack = stack.child(
                        div()
                            .id(gpui_kit::ElementId::Name(page_id.into()))
                            .flex_shrink_0()
                            .v_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(card_w))
                                    .h(px(card_h))
                                    .bg(gpui_kit::rgb(0x00FF_FFFF))
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .rounded(cx.theme().radius)
                                    .shadow_sm()
                                    .overflow_hidden()
                                    .child(
                                        img(ImageSource::Image(Arc::clone(&page.image)))
                                            .size_full(),
                                    ),
                            )
                            .children((total > 1).then(|| {
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().secondary)
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("{} / {total}", index + 1))
                            })),
                    );
                }

                stack.into_any_element()
            }
        }
    };

    let zoom_pct = if image_ctx.zoom_pct == 0 {
        100
    } else {
        image_ctx.zoom_pct.clamp(25, 250)
    };
    let show_zoom = matches!(
        content,
        PreviewContent::Pages(_) | PreviewContent::LazyPdf { .. }
    );
    let zoom_controls = show_zoom.then(|| {
        let on_out = image_ctx.on_zoom_out.clone();
        let on_in = image_ctx.on_zoom_in.clone();
        let on_reset = image_ctx.on_zoom_reset.clone();
        div()
            .h_flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("preview-zoom-out")
                    .ghost()
                    .xsmall()
                    .disabled(zoom_pct <= 25)
                    .icon(LucideIcon::ZoomOut)
                    .on_click(move |ev, win, app| {
                        if let Some(cb) = &on_out {
                            cb(ev, win, app);
                        }
                    }),
            )
            .children(image_ctx.zoom_input.as_ref().map(|input| {
                div()
                    .h_flex()
                    .items_center()
                    .gap_0p5()
                    .child(div().w(px(50.0)).child(Input::new(input).xsmall()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("%"),
                    )
            }))
            .child(
                Button::new("preview-zoom-in")
                    .ghost()
                    .xsmall()
                    .disabled(zoom_pct >= 250)
                    .icon(LucideIcon::ZoomIn)
                    .on_click(move |ev, win, app| {
                        if let Some(cb) = &on_in {
                            cb(ev, win, app);
                        }
                    }),
            )
            .children((zoom_pct != 100).then(|| {
                Button::new("preview-zoom-reset")
                    .ghost()
                    .xsmall()
                    .label("100%")
                    .on_click(move |ev, win, app| {
                        if let Some(cb) = &on_reset {
                            cb(ev, win, app);
                        }
                    })
            }))
    });

    div()
        .size_full()
        .v_flex()
        .bg(cx.theme().background)
        .border_l_1()
        .border_color(cx.theme().border)
        .overflow_hidden()
        .child(
            div()
                .w_full()
                .h(px(36.0))
                .h_flex()
                .items_center()
                .justify_between()
                .px_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child(title)
                .children(zoom_controls),
        )
        .child(div().flex_1().min_h_0().w_full().child(body))
}

fn render_lazy_pdf_preview(
    doc_id: &DocumentId,
    page_count: usize,
    width_pt: f32,
    height_pt: f32,
    image_ctx: &PreviewImageContext,
    empty_label: SharedString,
    cx: &App,
) -> impl IntoElement {
    if page_count == 0 {
        return centered_message(empty_label, cx).into_any_element();
    }
    let zoom_pct = if image_ctx.zoom_pct == 0 {
        100
    } else {
        image_ctx.zoom_pct.clamp(25, 250)
    };
    let zoom_factor = f32::from(zoom_pct) / 100.0;
    let scale = (640.0_f32 / width_pt.max(1.0)) * zoom_factor;
    let card_w = width_pt * scale;
    let card_h = height_pt * scale;

    let doc_id = doc_id.clone();
    let pages_cache = Arc::clone(&image_ctx.lazy_pdf_pages);
    let request_cb = image_ctx.on_request_pdf_pages.clone();

    div()
        .size_full()
        .bg(cx.theme().muted)
        .child(
            uniform_list(
                "preview-lazy-pdf-list",
                page_count,
                move |range, _window, cx| {
                    if let Some(ref cb) = request_cb {
                        cb(doc_id.clone(), range.clone(), cx);
                    }
                    range
                        .map(|idx| {
                            let page_num = idx + 1;
                            let cached_img = pages_cache.get(&(doc_id.clone(), idx));
                            let inner = if let Some(image) = cached_img {
                                img(ImageSource::Image(Arc::clone(image)))
                                    .size_full()
                                    .into_any_element()
                            } else {
                                div()
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(Spinner::new().small().color(cx.theme().primary))
                                    .into_any_element()
                            };

                            div()
                                .w_full()
                                .pb_4()
                                .pt_3()
                                .v_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(card_w))
                                        .h(px(card_h))
                                        .bg(gpui_kit::rgb(0x00FF_FFFF))
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .rounded(cx.theme().radius)
                                        .shadow_sm()
                                        .overflow_hidden()
                                        .child(inner),
                                )
                                .children((page_count > 1).then(|| {
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded(cx.theme().radius)
                                        .bg(cx.theme().secondary)
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("{page_num} / {page_count}"))
                                }))
                        })
                        .collect()
                },
            )
            .size_full()
            .track_scroll(&image_ctx.pdf_scroll_handle),
        )
        .into_any_element()
}

fn centered_message(text: SharedString, cx: &App) -> impl IntoElement {
    div()
        .size_full()
        .v_flex()
        .items_center()
        .justify_center()
        .px_6()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_remote_image_urls_should_find_unique_http_urls() {
        let md = "![a](https://example.com/a.png)\n![b](./local.png)\n![c](https://example.com/a.png \"title\")\n![d](http://example.com/d.jpg)";
        let urls = extract_remote_image_urls(md);
        assert_eq!(
            urls,
            vec![
                "https://example.com/a.png".to_owned(),
                "http://example.com/d.jpg".to_owned()
            ]
        );
    }

    #[test]
    fn strip_pandoc_image_attrs_should_remove_attrs_outside_code_fences() {
        let md = "![Logo](a.png){width=65%}\n```md\n![Keep](b.png){width=50%}\n```\n";
        let cleaned = strip_pandoc_image_attrs(md);
        assert_eq!(
            cleaned,
            "![Logo](a.png)\n```md\n![Keep](b.png){width=50%}\n```\n"
        );
    }

    #[test]
    fn parse_markdown_segments_should_center_div_and_convert_html_img() {
        let md = "<div align=\"center\">\n\n<img src=\"../assets/logo.png\" alt=\"UPC Logo\" width=\"150px\">\n\n# UPC\n</div>\n";
        let segs = parse_markdown_segments(md);
        assert_eq!(segs.len(), 2);
        assert!(matches!(
            &segs[0],
            MarkdownSegment::CenteredImage { src, width_px }
                if src == "../assets/logo.png" && *width_px == Some(150)
        ));
        match &segs[1] {
            MarkdownSegment::CenteredMarkdown(text) => {
                assert!(text.contains("# UPC"));
            }
            _ => panic!("expected CenteredMarkdown segment"),
        }
    }

    #[test]
    fn parse_markdown_segments_should_split_raw_html_and_detect_centering() {
        let md = "Intro\n\n```{=html}\n<p align=\"center\"><img src=\"a.png\" /></p>\n```\n";
        let segs = parse_markdown_segments(md);
        assert_eq!(segs.len(), 2);
        assert!(matches!(&segs[1], MarkdownSegment::HtmlBlock(h) if is_centered_html(h)));
        assert!(!is_centered_html("<p>plain</p>"));
    }

    #[test]
    fn parse_markdown_segments_should_split_raw_typst_blocks_only() {
        let md = "# Title\n\n```{=typst}\n#align(center)[Hi]\n```\n\n```typst\n#let x = 1\n```\n";
        let segs = parse_markdown_segments(md);
        assert_eq!(segs.len(), 3);
        assert!(matches!(segs[0], MarkdownSegment::Markdown(_)));
        assert!(matches!(segs[1], MarkdownSegment::TypstBlock { .. }));
        assert!(matches!(segs[2], MarkdownSegment::Markdown(_)));
    }

    #[test]
    fn parse_markdown_segments_should_preserve_unclosed_fence_as_markdown() {
        let md = "Intro\n```{=typst}\n#image(\"a.png\")";
        let segs = parse_markdown_segments(md);
        assert_eq!(segs.len(), 2);
        assert!(matches!(segs[1], MarkdownSegment::Markdown(_)));
    }

    #[test]
    fn resolve_markdown_image_path_should_handle_file_uri_and_relative_paths() {
        assert_eq!(
            resolve_markdown_image_path("https://example.com/x.png", None, None),
            None
        );
        assert_eq!(
            resolve_markdown_image_path("file:///tmp/photo.png", None, None),
            Some(PathBuf::from("/tmp/photo.png"))
        );
        assert_eq!(
            resolve_markdown_image_path("img/pic.png", Some(Path::new("/docs/guide")), None),
            Some(PathBuf::from("/docs/guide/img/pic.png"))
        );
    }
}
