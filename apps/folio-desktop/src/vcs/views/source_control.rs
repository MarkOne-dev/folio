//! Presentation views for the VCS bounded context.

use crate::shell::FolioShell;
use crate::vcs::panel::{ActiveDiff, GitSidebarTab};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use folio_vcs::BranchInfo;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::Diff;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};

impl FolioShell {
    pub(crate) fn render_git_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let changes_active = self.git_tab == GitSidebarTab::Changes;
        let history_active = self.git_tab == GitSidebarTab::History;
        let graph_active = self.git_tab == GitSidebarTab::Graph;
        let charts_active = self.git_tab == GitSidebarTab::Charts;
        let changes_label = self.t(&LocalizedMessage::new(keys::GIT_TAB_CHANGES));
        let history_label = self.t(&LocalizedMessage::new(keys::GIT_TAB_HISTORY));
        let graph_label = self.t(&LocalizedMessage::new(keys::GIT_TAB_GRAPH));

        div()
            .w_full()
            .h_flex()
            .gap_1()
            .child(
                Button::new("git-tab-changes")
                    .ghost()
                    .xsmall()
                    .selected(changes_active)
                    .label(changes_label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.git_tab = GitSidebarTab::Changes;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("git-tab-history")
                    .ghost()
                    .xsmall()
                    .selected(history_active)
                    .label(history_label)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.git_tab = GitSidebarTab::History;
                        this.refresh_git_status(window, cx);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("git-tab-graph")
                    .ghost()
                    .xsmall()
                    .selected(graph_active)
                    .label(graph_label)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.git_tab = GitSidebarTab::Graph;
                        this.refresh_git_status(window, cx);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("git-tab-charts")
                    .ghost()
                    .xsmall()
                    .selected(charts_active)
                    .label("Charts")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.git_tab = GitSidebarTab::Charts;
                        this.refresh_git_status(window, cx);
                        this.refresh_repo_insights(cx);
                        cx.notify();
                    })),
            )
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_source_control(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::GIT_TITLE));
        let commit_label = self.t(&LocalizedMessage::new(keys::GIT_ACTION_COMMIT));
        let refresh_tooltip = self.t(&LocalizedMessage::new(keys::GIT_ACTION_REFRESH));
        let tabs = self.render_git_tabs(cx);

        let body = match self.git_tab {
            GitSidebarTab::History => self.render_git_history_list(cx).into_any_element(),
            GitSidebarTab::Graph => self.render_git_graph_list(cx).into_any_element(),
            GitSidebarTab::Charts => self.render_git_charts_tab(cx).into_any_element(),
            GitSidebarTab::Changes => match &self.git_status {
                None => div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.t(&LocalizedMessage::new(keys::SHELL_STATUS_NO_BRANCH)))
                    .into_any_element(),
                Some(status) if status.is_clean() => div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.t(&LocalizedMessage::new(keys::GIT_CLEAN)))
                    .into_any_element(),
                Some(status) => {
                    let mut list = div().v_flex().gap_2().w_full();
                    let staged: Vec<_> = status
                        .entries()
                        .iter()
                        .filter_map(|e| e.staged().map(|s| (e.path().to_path_buf(), s)))
                        .collect();
                    let unstaged: Vec<_> = status
                        .entries()
                        .iter()
                        .filter_map(|e| e.unstaged().map(|s| (e.path().to_path_buf(), s)))
                        .collect();

                    if !staged.is_empty() {
                        let heading = self.t(&LocalizedMessage::new(keys::GIT_SECTION_STAGED));
                        list = list.child(self.render_git_section(&heading, staged, true, cx));
                    }
                    if !unstaged.is_empty() {
                        let heading = self.t(&LocalizedMessage::new(keys::GIT_SECTION_CHANGES));
                        list = list.child(self.render_git_section(&heading, unstaged, false, cx));
                    }
                    list.into_any_element()
                }
            },
        };

        let commit_box = (self.git_tab == GitSidebarTab::Changes).then(|| {
            div()
                .v_flex()
                .gap_2()
                .child(Input::new(&self.commit_input))
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div().flex_1().child(
                                Button::new("git-commit-button")
                                    .primary()
                                    .small()
                                    .w_full()
                                    .label(commit_label)
                                    .on_click(cx.listener(Self::commit_git_changes)),
                            ),
                        )
                        .children(self.git_can_uncommit.then(|| {
                            Button::new("git-uncommit-button")
                                .outline()
                                .small()
                                .label("Uncommit")
                                .tooltip("Soft reset last commit (git reset --soft HEAD^)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.uncommit_last_git_commit(window, cx);
                                }))
                        })),
                )
        });

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .px_3()
            .py_3()
            .gap_3()
            .overflow_hidden()
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().muted_foreground)
                            .child(title),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_0p5()
                            .child(
                                Button::new("git-toggle-tree-view")
                                    .ghost()
                                    .xsmall()
                                    .selected(self.git_tree_view)
                                    .icon(LucideIcon::FolderTree)
                                    .tooltip(if self.git_tree_view {
                                        "Switch to Flat list"
                                    } else {
                                        "Switch to Tree view"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.git_tree_view = !this.git_tree_view;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("git-pull-action")
                                    .ghost()
                                    .xsmall()
                                    .icon(LucideIcon::ArrowDown)
                                    .tooltip("Git Pull")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.pull_git_changes(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("git-push-action")
                                    .ghost()
                                    .xsmall()
                                    .icon(LucideIcon::ArrowUp)
                                    .tooltip("Git Push")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.push_git_changes(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("git-refresh-status")
                                    .ghost()
                                    .xsmall()
                                    .loading(self.git_refreshing)
                                    .icon(LucideIcon::RefreshCw)
                                    .tooltip(refresh_tooltip)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.refresh_git_status(window, cx);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(tabs)
            .children(commit_box)
            .child(
                div()
                    .id("git-status-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_diff_pane(&self, active: &ActiveDiff, cx: &mut Context<Self>) -> impl IntoElement {
        let label = active.label.clone();
        let diff_kind = if active.staged {
            self.t(&LocalizedMessage::new(keys::GIT_DIFF_STAGED))
        } else {
            self.t(&LocalizedMessage::new(keys::GIT_DIFF_WORKING_TREE))
        };
        let last_commit_meta: Option<SharedString> = self.commit_graph.first().map(|row| {
            SharedString::from(format!(
                "{} · {} · {}",
                row.commit.author_name, row.commit.relative_date, row.commit.short_hash
            ))
        });
        let has_files = !self.diff_state.read(cx).files().is_empty();
        let body = if has_files {
            div()
                .size_full()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .child(
                    Diff::new(&self.diff_state)
                        .size_full()
                        .soft_wrap(true)
                        .sticky_header(false),
                )
                .into_any_element()
        } else {
            div()
                .size_full()
                .v_flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::GIT_DIFF_EMPTY)))
                .into_any_element()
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
                    .h(px(36.0))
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
                            .gap_2()
                            .child(Icon::new(LucideIcon::GitBranch).xsmall())
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().foreground)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().secondary)
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(diff_kind),
                            )
                            .children(last_commit_meta.map(|meta| {
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(meta)
                            })),
                    )
                    .child(
                        Button::new("git-diff-close")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(Self::close_git_diff)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .w_full()
                    .overflow_hidden()
                    .child(body),
            )
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_branch_switcher(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.branch_query.trim().to_owned();
        let query_lower = query.to_lowercase();
        let empty_label = self.t(&LocalizedMessage::new(keys::GIT_BRANCH_EMPTY));

        let matches: Vec<BranchInfo> = self
            .branches
            .iter()
            .filter(|b| query_lower.is_empty() || b.name.to_lowercase().contains(&query_lower))
            .cloned()
            .collect();
        let exact_exists = self.branches.iter().any(|b| b.name == query);

        let mut list = div().v_flex().gap_1().w_full().py_1();
        if !query.is_empty() && !exact_exists {
            let create_name = query.clone();
            let create_label = self
                .t(&LocalizedMessage::new(keys::GIT_BRANCH_CREATE).with_arg("name", query.clone()));
            list = list.child(
                div()
                    .id("branch-create-new")
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .text_sm()
                    .text_color(cx.theme().primary)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .child(Icon::new(IconName::Plus).xsmall())
                    .child(create_label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.create_new_branch(&create_name, window, cx);
                    })),
            );
        }

        if matches.is_empty() && query.is_empty() {
            list = list.child(
                div()
                    .px_3()
                    .py_3()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(empty_label),
            );
        } else {
            for branch in matches {
                let name = branch.name.clone();
                let row_id = ElementId::Name(format!("branch-item:{name}").into());
                list = list.child(
                    div()
                        .id(row_id)
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_2()
                        .rounded(cx.theme().radius)
                        .text_sm()
                        .text_color(cx.theme().foreground)
                        .cursor_pointer()
                        .hover(|style| style.bg(cx.theme().secondary))
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .min_w_0()
                                .flex_1()
                                .child(Icon::new(LucideIcon::GitBranch).xsmall())
                                .child(
                                    div()
                                        .truncate()
                                        .text_color(if branch.is_remote {
                                            cx.theme().muted_foreground
                                        } else {
                                            cx.theme().foreground
                                        })
                                        .child(SharedString::from(branch.name)),
                                ),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .children(branch.is_remote.then(|| {
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Remote")
                                }))
                                .children(
                                    branch
                                        .is_current
                                        .then(|| Icon::new(IconName::Check).xsmall()),
                                ),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.switch_to_branch(&name, window, cx);
                        })),
                );
            }
        }

        div()
            .id("branch-switcher-backdrop")
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .on_key_down(cx.listener(Self::on_branch_key_down))
            .on_click(cx.listener(Self::close_branch_switcher))
            .child(
                div()
                    .id("branch-switcher-surface")
                    .absolute()
                    .top(px(36.0))
                    .left(px(140.0))
                    .w(px(320.0))
                    .v_flex()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(cx.theme().radius_lg)
                    .shadow_lg()
                    .overflow_hidden()
                    .p_2()
                    .gap_1()
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(Input::new(&self.branch_input))
                    .child(list),
            )
    }
}
