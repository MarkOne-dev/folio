use super::markdown::build_markdown_text_view;
use super::{
    MarkdownSegment, PreviewContent, PreviewImageContext, TypstBlockRender, is_centered_html,
    resolve_markdown_image_path,
};
use crate::authoring::markdown_plugins::folio_markdown_extensions;
use folio_kernel::DocumentId;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _};
use gpui_kit::gpui::uniform_list;
use gpui_kit::{
    App, ClipboardItem, FontWeight, ImageSource, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div, img, px,
};
use std::sync::Arc;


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

    let mode_toggle = image_ctx.is_markdown_doc.then(|| {
        let on_md = image_ctx.on_select_markdown_mode.clone();
        let on_eng = image_ctx.on_select_engine_mode.clone();
        div()
            .h_flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("preview-mode-markdown")
                    .outline()
                    .xsmall()
                    .selected(!image_ctx.markdown_engine_preview)
                    .label("Markdown")
                    .on_click(move |ev, win, app| {
                        if let Some(cb) = &on_md {
                            cb(ev, win, app);
                        }
                    }),
            )
            .child(
                Button::new("preview-mode-typst")
                    .outline()
                    .xsmall()
                    .selected(image_ctx.markdown_engine_preview)
                    .label("Typst")
                    .on_click(move |ev, win, app| {
                        if let Some(cb) = &on_eng {
                            cb(ev, win, app);
                        }
                    }),
            )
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
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(title)
                        .children(mode_toggle),
                )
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
