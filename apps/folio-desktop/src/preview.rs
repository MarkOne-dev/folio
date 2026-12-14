//! Live preview state and rendering helpers for Markdown and Typst documents.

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

/// Renders the preview pane header and body using semantic theme tokens.
pub fn render_preview_pane(
    content: &PreviewContent,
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
        PreviewContent::Markdown(source) => div()
            .id("preview-markdown-scroll")
            .size_full()
            .overflow_y_scroll()
            .px_6()
            .py_5()
            .child(TextView::markdown("preview-markdown-view", source.clone()))
            .into_any_element(),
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
