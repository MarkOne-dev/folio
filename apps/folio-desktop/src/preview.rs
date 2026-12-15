//! Live preview state and rendering helpers for Markdown and Typst documents.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use folio_core::{PreviewPage, RenderedContent};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::text::TextView;
use gpui_kit::{
    App, FontWeight, Image, ImageFormat, ImageSource, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div, img, px,
};

/// Current content displayed inside the preview pane.
#[derive(Clone, Default)]
pub enum PreviewContent {
    /// No document is active or no preview has been generated yet.
    #[default]
    Empty,
    /// A document compilation is currently running in the background.
    Compiling,
    /// Live Markdown source rendered natively via `TextView::markdown`.
    Markdown(SharedString),
    /// Compiled SVG pages produced by a document engine such as Typst.
    Pages(Vec<Arc<Image>>),
    /// No registered preview engine supports the active format.
    Unsupported,
}

impl PreviewContent {
    /// Converts engine preview pages into GPU-cacheable SVG [`Image`] handles.
    #[must_use]
    pub fn from_pages(pages: &[PreviewPage]) -> Self {
        let images = pages
            .iter()
            .filter_map(|page| match page.content() {
                RenderedContent::Svg(svg) => Some(Arc::new(Image::from_bytes(
                    ImageFormat::Svg,
                    svg.as_bytes().to_vec(),
                ))),
                RenderedContent::Rgba { .. } => None,
            })
            .collect();
        Self::Pages(images)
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

/// Context passed into the Markdown preview pane for resolving local and remote images.
#[derive(Clone, Default)]
pub struct PreviewImageContext {
    /// Directory containing the active Markdown file.
    pub doc_dir: Option<PathBuf>,
    /// Root directory of the open workspace.
    pub workspace_root: Option<PathBuf>,
    /// Pre-fetched remote images keyed by URL.
    pub remote_images: Arc<HashMap<String, Arc<Image>>>,
}

/// Renders the preview pane header and body using semantic theme tokens.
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
        PreviewContent::Compiling => centered_message(compiling_label, cx).into_any_element(),
        PreviewContent::Unsupported => centered_message(unsupported_label, cx).into_any_element(),
        PreviewContent::Markdown(source) => {
            let doc_dir = image_ctx.doc_dir.clone();
            let ws_root = image_ctx.workspace_root.clone();
            let remote = Arc::clone(&image_ctx.remote_images);
            div()
                .id("preview-markdown-scroll")
                .size_full()
                .overflow_y_scroll()
                .px_6()
                .py_5()
                .child(
                    TextView::markdown("preview-markdown-view", source.clone()).image_source(
                        move |uri| {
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
                        },
                    ),
                )
                .into_any_element()
        }
        PreviewContent::Pages(pages) => {
            if pages.is_empty() {
                centered_message(empty_label, cx).into_any_element()
            } else {
                let mut stack = div()
                    .id("preview-typst-scroll")
                    .size_full()
                    .v_flex()
                    .items_center()
                    .gap_4()
                    .p_6()
                    .overflow_y_scroll()
                    .bg(cx.theme().muted);

                for (index, image) in pages.iter().enumerate() {
                    let page_id = format!("preview-page-{index}");
                    stack = stack.child(
                        div()
                            .id(gpui_kit::ElementId::Name(page_id.into()))
                            .w_full()
                            .max_w(px(720.0))
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .rounded(cx.theme().radius)
                            .overflow_hidden()
                            .child(img(ImageSource::Image(Arc::clone(image))).w_full()),
                    );
                }

                stack.into_any_element()
            }
        }
    };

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
                .px_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child(title),
        )
        .child(div().flex_1().min_h_0().w_full().child(body))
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
