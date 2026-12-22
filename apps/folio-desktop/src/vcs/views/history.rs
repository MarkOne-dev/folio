//! Presentation views for the VCS bounded context.

use crate::avatars::{AvatarEntry, normalize_email};
use crate::shell::FolioShell;
use crate::vcs::panel::{lane_color, status_letter};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use folio_vcs::FileStatus;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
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

        let list_only = div().v_flex().gap_1().w_full();
        let mut list = list_only;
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

}
