use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, ElementId, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::super::model::{
    DragPdfEntryPreview, DraggedPdfEntry, PdfStudioDrop, PdfStudioLabels, PdfStudioState,
};

#[expect(clippy::too_many_lines)]
pub(super) fn render_pdf_files_tab<F>(
    state: &PdfStudioState,
    labels: &PdfStudioLabels,
    make_row_handlers: F,
    cx: &App,
) -> AnyElement
where
    F: Fn(usize) -> (
        Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
        PdfStudioDrop,
    ),
{
            let mut file_list = div().v_flex().gap_1().w_full();
            let mut order_num = 0usize;
            for (idx, entry) in state.entries.iter().enumerate() {
                if entry.included && !entry.is_toc {
                    order_num += 1;
                }
                let (on_toggle, on_drop_row) = make_row_handlers(idx);
                let (file_name, sub_dir, drag_label) = if entry.is_toc {
                    (
                        labels.toc_label.to_string(),
                        Some("#outline()".to_owned()),
                        labels.toc_label.clone(),
                    )
                } else {
                    let rel = entry.relative_path.to_string_lossy().into_owned();
                    let name = entry
                        .relative_path
                        .file_name()
                        .map_or_else(|| rel.clone(), |n| n.to_string_lossy().into_owned());
                    let dir = entry
                        .relative_path
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .map(|p| p.to_string_lossy().into_owned());
                    (name.clone(), dir, name.into())
                };

                let badge = if entry.is_toc {
                    Icon::new(LucideIcon::ListTree)
                        .xsmall()
                        .text_color(if entry.included {
                            cx.theme().primary
                        } else {
                            cx.theme().muted_foreground
                        })
                        .into_any_element()
                } else {
                    let text = if entry.included {
                        format!("{order_num:02}")
                    } else {
                        "--".to_owned()
                    };
                    div()
                        .w(px(20.0))
                        .text_xs()
                        .font_weight(if entry.included {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if entry.included {
                            cx.theme().primary
                        } else {
                            cx.theme().muted_foreground
                        })
                        .child(text)
                        .into_any_element()
                };

                file_list =
                    file_list.child(
                        div()
                            .id(ElementId::Name(format!("pdf-entry-{idx}").into()))
                            .w_full()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .py_1p5()
                            .rounded(cx.theme().radius)
                            .border_1()
                            .border_color(if entry.included {
                                cx.theme().border
                            } else {
                                cx.theme().background
                            })
                            .bg(if entry.included {
                                cx.theme().secondary
                            } else {
                                cx.theme().background
                            })
                            .opacity(if entry.included { 1.0 } else { 0.45 })
                            .hover(|this| this.bg(cx.theme().list_hover))
                            .cursor_pointer()
                            .on_click(on_toggle)
                            .on_drag(
                                DraggedPdfEntry {
                                    source_idx: idx,
                                    label: drag_label,
                                },
                                move |drag, _, _, cx| {
                                    let label = drag.label.clone();
                                    cx.new(move |_| DragPdfEntryPreview { label })
                                },
                            )
                            .drag_over::<DraggedPdfEntry>(|this, _, _, cx| {
                                this.border_t_2().border_color(cx.theme().drag_border)
                            })
                            .on_drop(move |drag: &DraggedPdfEntry, win, app| {
                                on_drop_row(drag, win, app);
                            })
                            .child(div().w(px(3.0)).h(px(18.0)).rounded_full().bg(
                                if entry.included {
                                    cx.theme().primary
                                } else {
                                    cx.theme().background
                                },
                            ))
                            .child(
                                Icon::new(LucideIcon::GripVertical)
                                    .xsmall()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(badge)
                            .child(
                                div()
                                    .v_flex()
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(if entry.included {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(if entry.included {
                                                cx.theme().foreground
                                            } else {
                                                cx.theme().muted_foreground
                                            })
                                            .truncate()
                                            .child(file_name),
                                    )
                                    .children(sub_dir.map(|dir| {
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .truncate()
                                            .child(dir)
                                    })),
                            ),
                    );
            }
            file_list.into_any_element()
}
