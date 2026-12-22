//! Presentation views for the VCS bounded context.

use crate::shell::FolioShell;
use crate::vcs::panel::render_uncommitted_graph_lane;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::Diff;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};

impl FolioShell {
    pub(super) fn render_uncommitted_graph_section(
        &self,
        lane_width: f32,
        row_height: f32,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::gpui::AnyElement> {
        let status = self.git_status.as_ref().filter(|s| !s.is_clean())?;
        let entries = status.entries();
        let staged_count = entries.iter().filter(|e| e.staged().is_some()).count();
        let unstaged_count = entries.iter().filter(|e| e.unstaged().is_some()).count();
        let is_selected = self.uncommitted_view_open;

        Some(
            div()
                .id(if wide {
                    "full-git-uncommitted-row"
                } else {
                    "sidebar-git-uncommitted-row"
                })
                .w_full()
                .h(px(row_height))
                .h_flex()
                .items_center()
                .gap_2()
                .px(if wide { px(16.0) } else { px(4.0) })
                .rounded(cx.theme().radius)
                .bg(if is_selected {
                    cx.theme().secondary
                } else {
                    cx.theme().background.opacity(0.0)
                })
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary.opacity(0.6)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_uncommitted_view(cx);
                }))
                .child(if wide {
                    div()
                        .min_w(px(120.0))
                        .h_flex()
                        .items_center()
                        .child(render_uncommitted_graph_lane(row_height, lane_width, cx))
                        .into_any_element()
                } else {
                    render_uncommitted_graph_lane(row_height, lane_width, cx).into_any_element()
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().warning)
                                .truncate()
                                .child(format!("Uncommitted Changes ({})", entries.len())),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .children((staged_count > 0).then(|| {
                                    div()
                                        .px_1()
                                        .rounded(cx.theme().radius)
                                        .bg(cx.theme().success.opacity(0.15))
                                        .text_size(px(10.0))
                                        .text_color(cx.theme().success)
                                        .child(format!("S:{staged_count}"))
                                }))
                                .children((unstaged_count > 0).then(|| {
                                    div()
                                        .px_1()
                                        .rounded(cx.theme().radius)
                                        .bg(cx.theme().warning.opacity(0.15))
                                        .text_size(px(10.0))
                                        .text_color(cx.theme().warning)
                                        .child(format!("M:{unstaged_count}"))
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Renders a Zed-style Working Tree / Staging Details view matching Commit Detail's layout.
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_uncommitted_detail_view(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let entries = self
            .git_status
            .as_ref()
            .map_or(&[][..], folio_vcs::RepoStatus::entries);
        let staged: Vec<_> = entries
            .iter()
            .filter_map(|e| e.staged().map(|s| (e.path().to_path_buf(), s)))
            .collect();
        let unstaged: Vec<_> = entries
            .iter()
            .filter_map(|e| e.unstaged().map(|s| (e.path().to_path_buf(), s)))
            .collect();
        let staged_count = staged.len();
        let unstaged_count = unstaged.len();

        let current_mode = self.diff_state.read(cx).mode();
        let header = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_4()
            .py_2p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().title_bar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(LucideIcon::GitBranch).small())
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child("Uncommitted Changes"),
                            )
                            .children(self.git_branch.as_ref().map(|b| {
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().primary.opacity(0.15))
                                    .text_xs()
                                    .text_color(cx.theme().primary)
                                    .child(SharedString::from(b.clone()))
                            })),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("Staged: {staged_count}"))
                            .child("·")
                            .child(format!("Unstaged: {unstaged_count}")),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("uncommitted-mode-unified")
                            .ghost()
                            .xsmall()
                            .selected(current_mode == gpui_kit::component::diff::DiffMode::Unified)
                            .label("Unified")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_diff_mode(
                                    gpui_kit::component::diff::DiffMode::Unified,
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new("uncommitted-mode-split")
                            .ghost()
                            .xsmall()
                            .selected(current_mode == gpui_kit::component::diff::DiffMode::Split)
                            .label("Split")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_diff_mode(gpui_kit::component::diff::DiffMode::Split, cx);
                            })),
                    )
                    .child(
                        Button::new("uncommitted-close")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.uncommitted_view_open = false;
                                this.active_diff = None;
                                cx.notify();
                            })),
                    ),
            );

        let mut files_col = div()
            .id("uncommitted-detail-files-scroll")
            .w(px(280.0))
            .h_full()
            .v_flex()
            .gap_2()
            .p_2()
            .border_r_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .overflow_y_scroll();

        if !staged.is_empty() {
            let heading = self.t(&LocalizedMessage::new(keys::GIT_SECTION_STAGED));
            files_col = files_col.child(self.render_git_section(&heading, staged, true, cx));
        }
        if !unstaged.is_empty() {
            let heading = self.t(&LocalizedMessage::new(keys::GIT_SECTION_CHANGES));
            files_col = files_col.child(self.render_git_section(&heading, unstaged, false, cx));
        }
        if staged_count == 0 && unstaged_count == 0 {
            files_col = files_col.child(
                div()
                    .p_2()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.t(&LocalizedMessage::new(keys::GIT_CLEAN))),
            );
        }

        let diff_area = if let Some(active) = &self.active_diff {
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .v_flex()
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_1p5()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().secondary.opacity(0.35))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(active.label.clone()),
                        )
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded(cx.theme().radius)
                                .bg(if active.staged {
                                    cx.theme().success.opacity(0.15)
                                } else {
                                    cx.theme().warning.opacity(0.15)
                                })
                                .text_size(px(10.0))
                                .text_color(if active.staged {
                                    cx.theme().success
                                } else {
                                    cx.theme().warning
                                })
                                .child(if active.staged { "Staged" } else { "Unstaged" }),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .p_2()
                        .child(Diff::new(&self.diff_state)),
                )
                .into_any_element()
        } else {
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Select a staged or modified file to inspect its diff.")
                .into_any_element()
        };

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().background)
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .h_flex()
                    .child(files_col)
                    .child(diff_area),
            )
    }

}
