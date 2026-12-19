//! Presentation views for the VCS bounded context.

use crate::avatars::{AvatarEntry, normalize_email};
use crate::shell::FolioShell;
use crate::vcs::panel::{
    ActiveDiff, GitSidebarTab, lane_color, render_git_ref_badges, render_graph_lanes_sized,
    render_uncommitted_graph_lane, status_letter,
};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use folio_vcs::{BranchInfo, FileStatus};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::BarChart;
use gpui_kit::component::diff::Diff;
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    Anchor, Context, ElementId, FontWeight, ImageSource, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div, img, px,
};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_git_file_row(
        &self,
        path: std::path::PathBuf,
        status: FileStatus,
        staged: bool,
        display_name: Option<String>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let full_label: SharedString = path.to_string_lossy().into_owned().into();
        let label: SharedString = display_name
            .map_or_else(|| full_label.clone(), SharedString::from);
        let row_id = ElementId::Name(format!("git-row:{staged}:{full_label}").into());
        let check_id = ElementId::Name(format!("git-chk:{staged}:{full_label}").into());
        let action_id = ElementId::Name(format!("git-act:{staged}:{full_label}").into());
        let discard_id = ElementId::Name(format!("git-dsc:{staged}:{full_label}").into());
        let diff_path = path.clone();
        let chk_path = path.clone();
        let act_path = path.clone();
        let dsc_path = path;
        let untracked = status == FileStatus::Untracked;
        let badge_color = match status {
            FileStatus::Added | FileStatus::Untracked => cx.theme().success,
            FileStatus::Deleted | FileStatus::Conflicted => cx.theme().danger,
            FileStatus::Modified | FileStatus::Renamed => cx.theme().warning,
        };
        let (action_icon, action_tooltip) = if staged {
            (
                IconName::Minus,
                self.t(&LocalizedMessage::new(keys::GIT_ACTION_UNSTAGE)),
            )
        } else {
            (
                IconName::Plus,
                self.t(&LocalizedMessage::new(keys::GIT_ACTION_STAGE)),
            )
        };

        div()
            .id(row_id)
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_1p5()
            .px_1p5()
            .py_0p5()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().secondary))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_git_diff(&diff_path, staged, cx);
            }))
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .id(check_id)
                            .w(px(14.0))
                            .h(px(14.0))
                            .flex_shrink_0()
                            .rounded(px(3.0))
                            .border_1()
                            .border_color(if staged {
                                cx.theme().primary
                            } else {
                                cx.theme().border
                            })
                            .bg(if staged {
                                cx.theme().primary.opacity(0.2)
                            } else {
                                cx.theme().background
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                if staged {
                                    this.unstage_git_file(&chk_path, window, cx);
                                } else {
                                    this.stage_git_file(&chk_path, window, cx);
                                }
                            }))
                            .children(staged.then(|| {
                                Icon::new(IconName::Check)
                                    .xsmall()
                                    .text_color(cx.theme().primary)
                            })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(badge_color)
                            .child(status_letter(status)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(label),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_0p5()
                    .flex_shrink_0()
                    .children((!staged).then(|| {
                        Button::new(discard_id)
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::RotateCcw)
                            .tooltip("Discard changes")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.discard_git_file(&dsc_path, untracked, window, cx);
                            }))
                    }))
                    .child(
                        Button::new(action_id)
                            .ghost()
                            .xsmall()
                            .icon(action_icon)
                            .tooltip(action_tooltip)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                if staged {
                                    this.unstage_git_file(&act_path, window, cx);
                                } else {
                                    this.stage_git_file(&act_path, window, cx);
                                }
                            })),
                    ),
            )
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_git_section(
        &self,
        heading: &SharedString,
        items: Vec<(std::path::PathBuf, FileStatus)>,
        staged: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let count = items.len();
        let bulk_id = if staged {
            "git-unstage-all"
        } else {
            "git-stage-all"
        };
        let bulk_icon = if staged {
            IconName::Minus
        } else {
            IconName::Plus
        };
        let bulk_tooltip = if staged {
            "Unstage all changes"
        } else {
            "Stage all changes"
        };

        let mut group = div().v_flex().gap_1().child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{heading} ({count})")),
                )
                .child(
                    Button::new(bulk_id)
                        .ghost()
                        .xsmall()
                        .icon(bulk_icon)
                        .tooltip(bulk_tooltip)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if staged {
                                this.unstage_all_git_files(window, cx);
                            } else {
                                this.stage_all_git_files(window, cx);
                            }
                        })),
                ),
        );

        if !self.git_tree_view {
            for (path, st) in items {
                group = group.child(self.render_git_file_row(path, st, staged, None, cx));
            }
            return group;
        }

        let mut by_dir: BTreeMap<String, Vec<(std::path::PathBuf, FileStatus)>> = BTreeMap::new();
        for (path, st) in items {
            let dir_key = path
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_default();
            by_dir.entry(dir_key).or_default().push((path, st));
        }

        for (dir_key, dir_items) in by_dir {
            if dir_key.is_empty() {
                for (path, st) in dir_items {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned());
                    group = group.child(self.render_git_file_row(path, st, staged, name, cx));
                }
                continue;
            }

            let state_key = format!("{staged}:{dir_key}");
            let is_collapsed = self.git_collapsed_dirs.contains(&state_key);
            let dir_count = dir_items.len();
            let folder_id = ElementId::Name(format!("git-dir:{state_key}").into());
            let chevron = if is_collapsed {
                IconName::ChevronRight
            } else {
                IconName::ChevronDown
            };

            group = group.child(
                div()
                    .id(folder_id)
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .px_1()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().secondary.opacity(0.6)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.git_collapsed_dirs.remove(&state_key) {
                            this.git_collapsed_dirs.insert(state_key.clone());
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .min_w_0()
                            .flex_1()
                            .child(Icon::new(chevron).xsmall())
                            .child(
                                Icon::new(LucideIcon::Folder)
                                    .xsmall()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(dir_key),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{dir_count}")),
                    ),
            );

            if !is_collapsed {
                let mut nested = div().w_full().v_flex().pl_3();
                for (path, st) in dir_items {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned());
                    nested = nested.child(self.render_git_file_row(path, st, staged, name, cx));
                }
                group = group.child(nested);
            }
        }
        group
    }

    /// Renders the commits-only history list without branch tree lanes or ref badges.
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_git_history_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.commit_graph.is_empty() {
            return div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::GIT_HISTORY_EMPTY)))
                .into_any_element();
        }

        let mut list = div().v_flex().gap_1().w_full();
        if self.commit_graph.len() >= 2 {
            #[derive(Clone)]
            struct CommitBucket {
                label: SharedString,
                count: f64,
            }
            let mut buckets: Vec<CommitBucket> = Vec::new();
            for row in &self.commit_graph {
                let lbl: SharedString = row.commit.relative_date.clone().into();
                if let Some(existing) = buckets.iter_mut().find(|b| b.label == lbl) {
                    existing.count += 1.0;
                } else if buckets.len() < 7 {
                    buckets.push(CommitBucket {
                        label: lbl,
                        count: 1.0,
                    });
                }
            }
            buckets.reverse();
            let bar_color = cx.theme().primary;
            list = list.child(
                div()
                    .w_full()
                    .p_2()
                    .mb_1()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary.opacity(0.45))
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().muted_foreground)
                            .child("Recent Commit Activity"),
                    )
                    .child(
                        div().w_full().h(px(76.0)).child(
                            BarChart::new(buckets)
                                .id("git-commit-activity-chart")
                                .band(|b| b.label.clone())
                                .value(|b| b.count)
                                .appear(false)
                                .grid(false)
                                .fill(move |_, _, _, _| bar_color),
                        ),
                    ),
            );
        }
        for row in &self.commit_graph {
            let hash = row.commit.hash.clone();
            let short_hash: SharedString = row.commit.short_hash.clone().into();
            let is_selected = self
                .selected_commit
                .as_ref()
                .is_some_and(|d| d.summary.hash == hash);
            let bg = if is_selected {
                cx.theme().secondary
            } else {
                cx.theme().sidebar
            };
            let subject: SharedString = row.commit.subject.clone().into();
            let meta: SharedString = format!(
                "{} · {} · {}",
                short_hash, row.commit.author_name, row.commit.relative_date
            )
            .into();
            let row_id = ElementId::Name(format!("git-history-commit:{hash}").into());
            let author_avatar = self
                .avatar_cache
                .get(&normalize_email(&row.commit.author_email))
                .and_then(|entry| match entry {
                    AvatarEntry::Loaded(avatar) => Some(Arc::clone(avatar)),
                    AvatarEntry::Loading | AvatarEntry::Missing => None,
                });
            let avatar_bg = lane_color(row.commit.author_email.len(), cx);
            let initials = row.commit.author_initials();
            let avatar_el = if let Some(avatar) = author_avatar {
                img(ImageSource::Image(avatar))
                    .w(px(24.0))
                    .h(px(24.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .border_1()
                    .border_color(cx.theme().border)
                    .into_any_element()
            } else {
                div()
                    .w(px(24.0))
                    .h(px(24.0))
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
            };

            let full_hash = hash.clone();
            let full_subject = row.commit.subject.clone();
            let author_name = row.commit.author_name.clone();
            let rel_date = row.commit.relative_date.clone();
            let commit_row = div()
                .id(row_id)
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(cx.theme().radius)
                .bg(bg)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_commit(&hash, cx);
                }))
                .child(avatar_el)
                .child(
                    div()
                        .v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(subject),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(meta),
                        ),
                );
            list = list.child(
                HoverCard::new(ElementId::Name(
                    format!("git-history-hover:{full_hash}").into(),
                ))
                .anchor(Anchor::TopRight)
                .open_delay(Duration::from_millis(400))
                .close_delay(Duration::from_millis(150))
                .trigger(commit_row)
                .content(move |_, _, cx| {
                    div()
                        .v_flex()
                        .gap_1()
                        .max_w(px(280.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().popover_foreground)
                                .child(full_subject.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{author_name} · {rel_date}")),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(full_hash.clone()),
                        )
                }),
            );
        }

        list.into_any_element()
    }

    fn render_uncommitted_graph_section(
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

    /// Renders the visual branch graph tree with lanes and ref badges.
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_git_graph_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.commit_graph.is_empty() {
            return div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::GIT_HISTORY_EMPTY)))
                .into_any_element();
        }

        let mut list = div().v_flex().w_full().child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .pb_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{} commits", self.commit_graph.len())),
                )
                .child(
                    Button::new("open-full-git-graph")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Maximize)
                        .label("Open Graph")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.selected_commit = None;
                            this.active_diff = None;
                            this.git_graph_open = true;
                            cx.notify();
                        })),
                ),
        );
        if let Some(uncommitted) = self.render_uncommitted_graph_section(14.0, 32.0, false, cx) {
            list = list.child(uncommitted);
        }
        for row in &self.commit_graph {
            let hash = row.commit.hash.clone();
            let is_selected = self
                .selected_commit
                .as_ref()
                .is_some_and(|d| d.summary.hash == hash);
            let bg = if is_selected {
                cx.theme().secondary
            } else {
                cx.theme().sidebar
            };
            let row_h = if row.commit.refs.is_empty() {
                40.0
            } else {
                60.0
            };
            let lanes = render_graph_lanes_sized(row, row_h, 14.0, cx);
            let subject: SharedString = row.commit.subject.clone().into();
            let meta: SharedString =
                format!("{} · {}", row.commit.author_name, row.commit.relative_date).into();
            let row_id = ElementId::Name(format!("git-commit:{hash}").into());
            let refs_strip = render_git_ref_badges(&row.commit.refs, 2, cx);

            list = list.child(
                div()
                    .id(row_id)
                    .w_full()
                    .h(px(row_h))
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .bg(bg)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_commit(&hash, cx);
                    }))
                    .child(lanes)
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w_0()
                            .justify_center()
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(subject),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(meta),
                            )
                            .children((!row.commit.refs.is_empty()).then_some(refs_strip)),
                    ),
            );
        }

        list.into_any_element()
    }

    /// Renders a wide Zed-style Git Graph view in the center editor area.
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_full_git_graph_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let header = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().title_bar)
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
                            .child("Git Graph"),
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
                Button::new("close-full-git-graph")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.git_graph_open = false;
                        cx.notify();
                    })),
            );

        let col_header = div()
            .w_full()
            .h_flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.4))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().muted_foreground)
            .child(div().w(px(120.0)).child("Graph"))
            .child(div().flex_1().min_w_0().child("Commit / Refs"))
            .child(div().w(px(140.0)).child("Author"))
            .child(div().w(px(72.0)).child("Hash"))
            .child(div().w(px(90.0)).text_right().child("Date"));

        let mut rows_col = div()
            .id("full-git-graph-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .v_flex()
            .overflow_y_scroll();

        if let Some(uncommitted) = self.render_uncommitted_graph_section(16.0, 32.0, true, cx) {
            rows_col = rows_col.child(uncommitted);
        }

        for row in &self.commit_graph {
            let hash = row.commit.hash.clone();
            let short_hash: SharedString = row.commit.short_hash.clone().into();
            let subject: SharedString = row.commit.subject.clone().into();
            let author: SharedString = row.commit.author_name.clone().into();
            let date: SharedString = row.commit.relative_date.clone().into();
            let lanes = render_graph_lanes_sized(row, 32.0, 16.0, cx);
            let refs_strip = render_git_ref_badges(&row.commit.refs, 4, cx);
            let has_refs = !row.commit.refs.is_empty();

            rows_col = rows_col.child(
                div()
                    .id(ElementId::Name(format!("full-git-row:{hash}").into()))
                    .w_full()
                    .h(px(32.0))
                    .h_flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .border_b_1()
                    .border_color(cx.theme().border.opacity(0.4))
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().secondary.opacity(0.6)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_commit(&hash, cx);
                    }))
                    .child(div().min_w(px(120.0)).h_flex().items_center().child(lanes))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .children(has_refs.then_some(refs_strip))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(subject),
                            ),
                    )
                    .child(
                        div()
                            .w(px(140.0))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(author),
                    )
                    .child(
                        div()
                            .w(px(72.0))
                            .text_xs()
                            .text_color(cx.theme().primary)
                            .child(short_hash),
                    )
                    .child(
                        div()
                            .w(px(90.0))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .text_right()
                            .truncate()
                            .child(date),
                    ),
            );
        }

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().background)
            .child(header)
            .child(col_header)
            .child(rows_col)
    }

    pub(crate) fn render_git_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let changes_active = self.git_tab == GitSidebarTab::Changes;
        let history_active = self.git_tab == GitSidebarTab::History;
        let graph_active = self.git_tab == GitSidebarTab::Graph;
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
                                .child(Icon::new(LucideIcon::GitBranch).xsmall())
                                .child(SharedString::from(branch.name)),
                        )
                        .children(
                            branch
                                .is_current
                                .then(|| Icon::new(IconName::Check).xsmall()),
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
