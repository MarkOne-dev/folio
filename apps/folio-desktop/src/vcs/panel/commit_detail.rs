//! Helper types, visual branch graph lanes, and Commit Detail view for Source Control.

use std::sync::Arc;

use folio_vcs::CommitDetail;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::{Diff, DiffMode, DiffState};
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::{
    App, ClickEvent, ClipboardItem, ElementId, Entity, FontWeight, Image,
    ImageSource, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, img, px,
};

use super::graph::{CommitDetailActions, CommitDetailLabels, CommitDiffStatus, lane_color};

/// Renders a Zed-style Commit Detail view with compact header, file stats sidebar, and `Diff`.
#[expect(clippy::too_many_lines, clippy::too_many_arguments)]
pub fn render_commit_detail<F, M, T, L, C>(
    detail: &CommitDetail,
    author_avatar: Option<Arc<Image>>,
    selected_file: Option<&str>,
    files_collapsed: bool,
    diff_status: &CommitDiffStatus,
    diff_state: &Entity<DiffState>,
    labels: &CommitDetailLabels,
    actions: CommitDetailActions<F, M, T, L, C>,
    cx: &App,
) -> impl IntoElement
where
    F: Fn(Option<String>, &mut Window, &mut App) + 'static,
    M: Fn(DiffMode, &mut Window, &mut App) + 'static,
    T: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    L: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let CommitDetailActions {
        select_file: on_select_file,
        set_mode: on_set_mode,
        toggle_collapse: on_toggle_collapse,
        load_large: on_load_large,
        close: on_close,
    } = actions;
    let summary = &detail.summary;
    let initials = summary.author_initials();
    let avatar_bg = lane_color(summary.author_email.len(), cx);
    let full_hash = summary.hash.clone();
    let diff_read = diff_state.read(cx);
    let has_diff = !diff_read.files().is_empty();
    let current_mode = diff_read.mode();

    let on_select_file = std::rc::Rc::new(on_select_file);
    let on_set_mode = std::rc::Rc::new(on_set_mode);
    let on_set_unified = std::rc::Rc::clone(&on_set_mode);
    let on_set_split = on_set_mode;
    let on_select_all = std::rc::Rc::clone(&on_select_file);

    let mut refs_row = div().h_flex().items_center().gap_1().flex_wrap();
    for ref_label in &summary.refs {
        refs_row = refs_row.child(
            div()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(SharedString::from(ref_label.clone())),
        );
    }

    let mut files_list = div().v_flex().w_full().min_w_0().gap_0p5();
    for stat in &detail.file_stats {
        let is_active = selected_file == Some(stat.path.as_str());
        let path_for_click = stat.path.clone();
        let on_pick = std::rc::Rc::clone(&on_select_file);
        let row_bg = if is_active {
            cx.theme().secondary
        } else {
            cx.theme().sidebar
        };
        let row_id = ElementId::Name(format!("commit-file:{}", stat.path).into());

        let stats_badge = match (stat.additions, stat.deletions) {
            (Some(add), Some(del)) => div()
                .h_flex()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .text_xs()
                .children((add > 0).then(|| {
                    div()
                        .text_color(cx.theme().success)
                        .child(SharedString::from(format!("+{add}")))
                }))
                .children((del > 0).then(|| {
                    div()
                        .text_color(cx.theme().danger)
                        .child(SharedString::from(format!("-{del}")))
                }))
                .into_any_element(),
            _ => div()
                .flex_shrink_0()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("bin")
                .into_any_element(),
        };

        files_list = files_list.child(
            div()
                .id(row_id)
                .w_full()
                .min_w_0()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(cx.theme().radius)
                .bg(row_bg)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .on_click(move |_, window, cx| {
                    on_pick(Some(path_for_click.clone()), window, cx);
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(if is_active {
                            cx.theme().foreground
                        } else {
                            cx.theme().muted_foreground
                        })
                        .truncate()
                        .child(SharedString::from(stat.path.clone())),
                )
                .child(stats_badge),
        );
    }

    let diff_body = match diff_status {
        CommitDiffStatus::Loading => div()
            .size_full()
            .p_4()
            .v_flex()
            .gap_2p5()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(labels.loading_diff.clone()),
            )
            .child(Skeleton::new().w_1_2().h(px(16.0)).rounded(cx.theme().radius))
            .child(Skeleton::new().secondary().w_full().h(px(12.0)).rounded(cx.theme().radius))
            .child(Skeleton::new().w_4_5().h(px(12.0)).rounded(cx.theme().radius))
            .child(Skeleton::new().secondary().w_full().h(px(12.0)).rounded(cx.theme().radius))
            .child(Skeleton::new().w_3_4().h(px(12.0)).rounded(cx.theme().radius))
            .into_any_element(),
        CommitDiffStatus::LargeSkipped { .. } => div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(labels.large_diff_warning.clone()),
            )
            .child(
                Button::new("commit-load-large-diff")
                    .primary()
                    .small()
                    .label(labels.load_anyway.clone())
                    .on_click(on_load_large),
            )
            .into_any_element(),
        CommitDiffStatus::Ready if has_diff => div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .child(
                Diff::new(diff_state)
                    .size_full()
                    .soft_wrap(true)
                    .sticky_header(false),
            )
            .into_any_element(),
        CommitDiffStatus::Ready => div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(labels.empty_diff.clone())
            .into_any_element(),
    };

    let total_additions: usize = detail.file_stats.iter().filter_map(|s| s.additions).sum();
    let total_deletions: usize = detail.file_stats.iter().filter_map(|s| s.deletions).sum();
    let collapse_icon = if files_collapsed {
        LucideIcon::ChevronsUpDown
    } else {
        LucideIcon::ChevronsDownUp
    };

    div()
        .size_full()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .v_flex()
        .bg(cx.theme().background)
        .child(
            div()
                .w_full()
                .h(px(32.0))
                .flex_shrink_0()
                .h_flex()
                .items_center()
                .justify_between()
                .px_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("commit-toggle-collapse")
                                .ghost()
                                .xsmall()
                                .icon(collapse_icon)
                                .tooltip(labels.files_heading.clone())
                                .on_click(on_toggle_collapse),
                        )
                        .child(
                            Button::new("commit-mode-unified")
                                .ghost()
                                .xsmall()
                                .selected(current_mode == DiffMode::Unified)
                                .icon(LucideIcon::Rows2)
                                .tooltip(labels.mode_unified.clone())
                                .on_click(move |_, window, cx| {
                                    on_set_unified(DiffMode::Unified, window, cx);
                                }),
                        )
                        .child(
                            Button::new("commit-mode-split")
                                .ghost()
                                .xsmall()
                                .selected(current_mode == DiffMode::Split)
                                .icon(LucideIcon::Columns2)
                                .tooltip(labels.mode_split.clone())
                                .on_click(move |_, window, cx| {
                                    on_set_split(DiffMode::Split, window, cx);
                                }),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .children((total_additions > 0).then(|| {
                            div()
                                .text_color(cx.theme().success)
                                .child(SharedString::from(format!("+{total_additions}")))
                        }))
                        .children((total_deletions > 0).then(|| {
                            div()
                                .text_color(cx.theme().danger)
                                .child(SharedString::from(format!("-{total_deletions}")))
                        }))
                        .child(
                            Button::new("commit-detail-close")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .on_click(on_close),
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .v_flex()
                .gap_2p5()
                .px_4()
                .py_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_3()
                                .min_w_0()
                                .child(if let Some(avatar) = author_avatar {
                                    img(ImageSource::Image(avatar))
                                        .w(px(36.0))
                                        .h(px(36.0))
                                        .flex_shrink_0()
                                        .rounded_full()
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .into_any_element()
                                } else {
                                    div()
                                        .w(px(36.0))
                                        .h(px(36.0))
                                        .flex_shrink_0()
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(avatar_bg.opacity(0.2))
                                        .border_1()
                                        .border_color(avatar_bg)
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .child(initials)
                                        .into_any_element()
                                })
                                .child(
                                    div()
                                        .v_flex()
                                        .gap_0p5()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(cx.theme().foreground)
                                                .truncate()
                                                .child(SharedString::from(
                                                    summary.author_name.clone(),
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .truncate()
                                                .child(SharedString::from(format!(
                                                    "{} · {}",
                                                    summary.relative_date, summary.author_email
                                                ))),
                                        ),
                                ),
                        )
                        .child(
                            Button::new("commit-copy-hash")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Copy)
                                .label(SharedString::from(summary.short_hash.clone()))
                                .tooltip(labels.copy_hash_tooltip.clone())
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        full_hash.clone(),
                                    ));
                                }),
                        ),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .pl(px(48.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().foreground)
                                .child(SharedString::from(summary.subject.clone())),
                        )
                        .children((!detail.body.is_empty()).then(|| {
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(SharedString::from(detail.body.clone()))
                        }))
                        .children((!summary.refs.is_empty()).then_some(refs_row)),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .w_full()
                .h_flex()
                .overflow_hidden()
                .children(
                    (!detail.file_stats.is_empty() && !files_collapsed).then(|| {
                        div()
                            .w(px(230.0))
                            .h_full()
                            .min_h_0()
                            .flex_shrink_0()
                            .v_flex()
                            .gap_1()
                            .p_2()
                            .bg(cx.theme().sidebar)
                            .border_r_1()
                            .border_color(cx.theme().border)
                            .overflow_hidden()
                            .child(
                                div()
                                    .w_full()
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .px_1()
                                    .pb_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(cx.theme().muted_foreground)
                                            .child(SharedString::from(format!(
                                                "{} ({})",
                                                labels.files_heading,
                                                detail.file_stats.len()
                                            ))),
                                    )
                                    .children(selected_file.is_some().then(|| {
                                        Button::new("commit-files-all")
                                            .ghost()
                                            .xsmall()
                                            .label(labels.all_files.clone())
                                            .on_click(move |_, window, cx| {
                                                on_select_all(None, window, cx);
                                            })
                                    })),
                            )
                            .child(
                                div()
                                    .id("commit-files-scroll")
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .overflow_y_scroll()
                                    .child(files_list),
                            )
                    }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .child(diff_body),
                ),
        )
}
