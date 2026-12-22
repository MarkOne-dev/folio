//! Minimalist, theme-aware desktop App Shell with workspace explorer, editor, and live preview.


use std::collections::HashMap;
use std::path::PathBuf;

use crate::icons::icon_theme_svg_element;
use crate::vcs::panel::status_letter;
use folio_authoring::workspace::is_image_asset_path;
use folio_kernel::DocumentId;
use folio_settings::i18n::locales::keys;
use folio_settings::i18n::LocalizedMessage;
use folio_vcs::domain::FileStatus;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::tree::tree;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div, px,
};



use super::{FolioShell, SidebarMode};

impl FolioShell {
    #[allow(dead_code)]
    pub(crate) fn render_dock_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let explorer_active = self.sidebar_open && self.sidebar_mode == SidebarMode::Explorer;
        let git_active = self.sidebar_open && self.sidebar_mode == SidebarMode::SourceControl;
        let changes = self.git_change_count();
        let explorer_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_TITLE));
        let git_tooltip = self.t(&LocalizedMessage::new(keys::GIT_TITLE));

        let explorer_color = if explorer_active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let git_color = if git_active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };

        let search_active = self.sidebar_open && self.sidebar_mode == SidebarMode::Search;
        let search_color = if search_active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let search_tooltip = self.t(&LocalizedMessage::new(keys::SEARCH_TITLE));
        let settings_color = if self.settings_open {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let settings_tooltip = self.t(&LocalizedMessage::new(keys::SETTINGS_TITLE));

        div()
            .w(px(38.0))
            .h_full()
            .v_flex()
            .items_center()
            .justify_between()
            .py_2()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .v_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("dock-rail-explorer")
                            .ghost()
                            .small()
                            .icon(Icon::new(LucideIcon::FolderTree).text_color(explorer_color))
                            .tooltip(explorer_tooltip)
                            .on_click(cx.listener(Self::show_explorer)),
                    )
                    .child(
                        Button::new("dock-rail-search")
                            .ghost()
                            .small()
                            .icon(Icon::new(LucideIcon::Search).text_color(search_color))
                            .tooltip(search_tooltip)
                            .on_click(cx.listener(Self::show_search)),
                    )
                    .child(
                        div()
                            .v_flex()
                            .items_center()
                            .child(
                                Button::new("dock-rail-git")
                                    .ghost()
                                    .small()
                                    .icon(Icon::new(LucideIcon::GitBranch).text_color(git_color))
                                    .tooltip(git_tooltip)
                                    .on_click(cx.listener(Self::toggle_git_view)),
                            )
                            .children((changes > 0).then(|| {
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().primary)
                                    .child(changes.to_string())
                            })),
                    ),
            )
            .child(
                Button::new("dock-rail-settings")
                    .ghost()
                    .small()
                    .icon(Icon::new(LucideIcon::Settings).text_color(settings_color))
                    .tooltip(settings_tooltip)
                    .on_click(cx.listener(Self::toggle_settings)),
            )
    }

    fn render_explorer_header(&self, title: SharedString, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .h_flex()
            .items_center()
            .justify_between()
            .px_2()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child(title),
            )
            .children(self.workspace.is_some().then(|| {
                div()
                    .h_flex()
                    .items_center()
                    .gap_0p5()
                    .child(
                        Button::new("explorer-new-file")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::FilePlus)
                            .tooltip("New File")
                            .on_click(cx.listener(|this, _, win, cx| {
                                this.open_explorer_prompt(
                                    crate::shell::ExplorerPromptKind::NewFile {
                                        parent_dir: std::path::PathBuf::new(),
                                    },
                                    "",
                                    "filename.md",
                                    win,
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new("explorer-new-folder")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::FolderPlus)
                            .tooltip("New Folder")
                            .on_click(cx.listener(|this, _, win, cx| {
                                this.open_explorer_prompt(
                                    crate::shell::ExplorerPromptKind::NewFolder {
                                        parent_dir: std::path::PathBuf::new(),
                                    },
                                    "",
                                    "folder-name",
                                    win,
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new("explorer-collapse-all")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::ChevronsDownUp)
                            .tooltip("Collapse All Folders")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.collapse_all_explorer_dirs(cx);
                            })),
                    )
            }))
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.sidebar_mode == SidebarMode::Search {
            return self.render_search_panel(cx).into_any_element();
        }
        if self.sidebar_mode == SidebarMode::SourceControl {
            return self.render_source_control(cx).into_any_element();
        }
        let title = self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_TITLE));
        let content = if self.workspace.is_none() {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_EMPTY)))
                .into_any_element()
        } else if self.file_tree.is_empty() {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::EXPLORER_NO_DOCUMENTS)))
                .into_any_element()
        } else {
            let shell_entity = cx.entity();
            let active_doc_id = self.active_doc();
            let icon_theme = self.active_icon_theme.clone();
            let show_tree_badges = self.config.git.show_tree_badges;
            let git_badges: HashMap<PathBuf, FileStatus> = self
                .git_status
                .as_ref()
                .map(|repo| {
                    repo.entries()
                        .iter()
                        .filter_map(|e| {
                            self.git_status_for_path(e.path())
                                .map(|st| (e.path().to_path_buf(), st))
                        })
                        .collect()
                })
                .unwrap_or_default();

            tree(&self.explorer_tree, move |ix, entry, _selected, _win, cx| {
                let item = entry.item();
                let is_folder = entry.is_folder();
                let expanded = entry.is_expanded();
                let name = item.label.to_string();
                let rel_path = item
                    .id
                    .as_ref()
                    .strip_prefix("dir:")
                    .or_else(|| item.id.as_ref().strip_prefix("file:"))
                    .map_or_else(|| PathBuf::from(&name), PathBuf::from);
                let doc_id = DocumentId::from_path(&rel_path);
                let is_active = !is_folder && active_doc_id.as_ref() == Some(&doc_id);
                let indent = px(f32::from(u16::try_from(entry.depth()).unwrap_or(8)) * 12.0);

                let chevron_el = if is_folder {
                    icon_theme
                        .as_ref()
                        .and_then(|theme| theme.chevron_icon_asset(expanded))
                        .map_or_else(
                            || {
                                Icon::new(if expanded {
                                    LucideIcon::ChevronDown
                                } else {
                                    LucideIcon::ChevronRight
                                })
                                .xsmall()
                                .text_color(cx.theme().muted_foreground)
                                .into_any_element()
                            },
                            |asset| icon_theme_svg_element(&asset, 14.0, cx),
                        )
                } else {
                    div().w(px(14.0)).into_any_element()
                };

                let icon_el = if is_folder {
                    icon_theme
                        .as_ref()
                        .and_then(|theme| theme.directory_icon_asset(&name, expanded))
                        .map_or_else(
                            || {
                                Icon::new(if expanded {
                                    LucideIcon::FolderOpen
                                } else {
                                    LucideIcon::Folder
                                })
                                .xsmall()
                                .text_color(cx.theme().muted_foreground)
                                .into_any_element()
                            },
                            |asset| icon_theme_svg_element(&asset, 15.0, cx),
                        )
                } else {
                    let is_image = is_image_asset_path(&rel_path);
                    icon_theme
                        .as_ref()
                        .and_then(|theme| theme.file_icon_asset(&name))
                        .map_or_else(
                            || {
                                Icon::new(if is_image {
                                    LucideIcon::Image
                                } else {
                                    LucideIcon::FileText
                                })
                                .xsmall()
                                .text_color(if is_active {
                                    cx.theme().foreground
                                } else {
                                    cx.theme().muted_foreground
                                })
                                .into_any_element()
                            },
                            |asset| icon_theme_svg_element(&asset, 15.0, cx),
                        )
                };

                let git_badge = (!is_folder && show_tree_badges)
                    .then(|| {
                        git_badges.get(&rel_path).copied().map(|st| {
                            let color = match st {
                                FileStatus::Added | FileStatus::Untracked => cx.theme().success,
                                FileStatus::Deleted | FileStatus::Conflicted => cx.theme().danger,
                                FileStatus::Modified | FileStatus::Renamed => cx.theme().warning,
                            };
                            (status_letter(st), color)
                        })
                    })
                    .flatten();

                let click_entity = shell_entity.clone();
                let click_path = rel_path.clone();
                let ctx_entity = shell_entity.clone();
                let ctx_path = rel_path;

                ListItem::new(ix)
                    .py_1()
                    .px_1p5()
                    .rounded(cx.theme().radius)
                    .selected(is_active)
                    .when(!is_folder, |el| {
                        el.on_click(move |_, win, app| {
                            click_entity.update(app, |this, cx| {
                                this.explorer_context_menu = None;
                                if is_image_asset_path(&click_path) {
                                    this.open_image_path(&click_path, win, cx);
                                } else {
                                    this.open_document_path(&click_path, win, cx);
                                }
                            });
                        })
                    })
                    .on_mouse_down(
                        gpui_kit::MouseButton::Right,
                        move |ev: &gpui_kit::MouseDownEvent, _, app| {
                            ctx_entity.update(app, |this, cx| {
                                this.explorer_context_menu =
                                    Some((ctx_path.clone(), is_folder, ev.position));
                                cx.notify();
                            });
                        },
                    )
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_1p5()
                            .pl(indent)
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .min_w_0()
                                    .flex_1()
                                    .child(chevron_el)
                                    .child(icon_el)
                                    .child(
                                        div()
                                            .text_sm()
                                            .when(is_active, |el| el.font_weight(FontWeight::SEMIBOLD))
                                            .text_color(if is_active || is_folder {
                                                cx.theme().foreground
                                            } else {
                                                cx.theme().muted_foreground
                                            })
                                            .truncate()
                                            .child(SharedString::from(name)),
                                    ),
                            )
                            .children(git_badge.map(|(letter, color)| {
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(color)
                                    .child(letter)
                            })),
                    )
            })
            .into_any_element()
        };

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .px_2()
            .py_3()
            .gap_2()
            .overflow_hidden()
            .child(self.render_explorer_header(title, cx))
            .children(self.explorer_prompt.as_ref().map(|p| self.render_explorer_prompt_bar(p, cx)))
            .child(div().flex_1().min_h_0().overflow_hidden().child(content))
            .into_any_element()
    }
}
