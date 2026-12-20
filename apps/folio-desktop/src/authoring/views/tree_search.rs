//! Presentation views for the Authoring bounded context.

use crate::authoring::file_tree::VisibleTreeRow;
use crate::icons::icon_theme_svg_element;
use crate::shell::FolioShell;
use crate::vcs::panel::status_letter;
use folio_authoring::workspace::is_image_asset_path;
use folio_kernel::DocumentId;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use folio_vcs::domain::FileStatus;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::gpui::{
    Animation, AnimationExt as _, Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Transformation, div, ease_in_out, percentage, px,
};
use std::path::PathBuf;

impl FolioShell {
    pub(crate) fn render_tree_dir_row(
        &self,
        name: String,
        path: PathBuf,
        depth: usize,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let indent = px(f32::from(u16::try_from(depth).unwrap_or(8)) * 12.0);
        let folder_icon = if expanded {
            LucideIcon::FolderOpen
        } else {
            LucideIcon::Folder
        };
        let chevron_id =
            ElementId::Name(format!("tree-chev-{}-{expanded}", path.to_string_lossy()).into());
        let chevron_el = self
            .active_icon_theme
            .as_ref()
            .and_then(|theme| theme.chevron_icon_asset(expanded))
            .map_or_else(
                || {
                    Icon::new(LucideIcon::ChevronRight)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground)
                        .with_animation(
                            chevron_id,
                            Animation::new(std::time::Duration::from_millis(150))
                                .with_easing(ease_in_out),
                            move |this, delta| {
                                let turn = if expanded {
                                    0.25 * delta
                                } else {
                                    0.25 * (1.0 - delta)
                                };
                                this.transform(Transformation::rotate(percentage(turn)))
                            },
                        )
                        .into_any_element()
                },
                |asset| icon_theme_svg_element(&asset, 16.0, cx),
            );
        let folder_el = self
            .active_icon_theme
            .as_ref()
            .and_then(|theme| theme.directory_icon_asset(&name, expanded))
            .map_or_else(
                || {
                    Icon::new(folder_icon)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground)
                        .into_any_element()
                },
                |asset| icon_theme_svg_element(&asset, 16.0, cx),
            );
        let element_id = ElementId::Name(format!("tree-dir:{}", path.display()).into());
        let toggle_path = path;

        div()
            .id(element_id)
            .w_full()
            .h_flex()
            .items_center()
            .gap_1()
            .pl(indent + px(6.0))
            .pr_2()
            .py_1()
            .rounded(cx.theme().radius)
            .text_sm()
            .text_color(cx.theme().foreground)
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().secondary))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_dir(&toggle_path, cx);
            }))
            .child(chevron_el)
            .child(folder_el)
            .child(div().truncate().child(SharedString::from(name)))
    }

    pub(crate) fn render_tree_file_row(
        &self,
        name: String,
        id: &DocumentId,
        relative_path: PathBuf,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_active = self.active_doc().as_ref() == Some(id);
        let background_color = if is_active {
            cx.theme().primary.opacity(0.16)
        } else {
            cx.theme().sidebar
        };
        let text_color = if is_active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let indent = px(f32::from(u16::try_from(depth).unwrap_or(8)) * 12.0 + 18.0);
        let git_badge = self
            .config
            .git
            .show_tree_badges
            .then(|| self.git_status_for_path(&relative_path))
            .flatten()
            .map(|st| {
                let color = match st {
                    FileStatus::Added | FileStatus::Untracked => cx.theme().success,
                    FileStatus::Deleted | FileStatus::Conflicted => cx.theme().danger,
                    FileStatus::Modified | FileStatus::Renamed => cx.theme().warning,
                };
                (status_letter(st), color)
            });
        let is_image = is_image_asset_path(&relative_path);
        let file_icon = if is_image {
            LucideIcon::Image
        } else {
            LucideIcon::FileText
        };
        let file_icon_el = self
            .active_icon_theme
            .as_ref()
            .and_then(|theme| theme.file_icon_asset(&name))
            .map_or_else(
                || Icon::new(file_icon).xsmall().into_any_element(),
                |asset| icon_theme_svg_element(&asset, 16.0, cx),
            );
        let element_id = ElementId::Name(format!("tree-file:{id}").into());

        div()
            .id(element_id)
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .pl(indent)
            .pr_2()
            .py_1()
            .rounded(cx.theme().radius)
            .bg(background_color)
            .when(is_active, |el| {
                el.border_l_2()
                    .border_color(cx.theme().primary)
                    .font_weight(FontWeight::MEDIUM)
            })
            .text_sm()
            .text_color(text_color)
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().secondary))
            .on_click(cx.listener(move |this, _, window, cx| {
                if is_image {
                    this.open_image_path(&relative_path, window, cx);
                } else {
                    this.open_document_path(&relative_path, window, cx);
                }
            }))
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .flex_1()
                    .child(file_icon_el)
                    .child(div().truncate().child(SharedString::from(name))),
            )
            .children(git_badge.map(|(letter, color)| {
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color)
                    .child(letter)
            }))
    }

    pub(crate) fn render_tree_row(&self, row: VisibleTreeRow, cx: &mut Context<Self>) -> impl IntoElement {
        match row {
            VisibleTreeRow::Directory {
                name,
                path,
                depth,
                expanded,
            } => self
                .render_tree_dir_row(name, path, depth, expanded, cx)
                .into_any_element(),
            VisibleTreeRow::File {
                name,
                id,
                relative_path,
                depth,
            } => self
                .render_tree_file_row(name, &id, relative_path, depth, cx)
                .into_any_element(),
        }
    }

    pub(crate) fn render_search_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::SEARCH_TITLE));
        let content = if self.search_query.trim().is_empty() {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::SEARCH_EMPTY)))
                .into_any_element()
        } else if self.search_results.is_empty() {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::SEARCH_NO_RESULTS)))
                .into_any_element()
        } else {
            let mut list = div().v_flex().gap_1().w_full();
            for item in &self.search_results {
                let rel = item.relative_path.clone();
                let header: SharedString =
                    format!("{}:{}", item.id.as_str(), item.line_number).into();
                let snippet: SharedString = item.snippet.clone().into();
                let row_id =
                    ElementId::Name(format!("search-hit:{}:{}", item.id, item.line_number).into());

                list = list.child(
                    div()
                        .id(row_id)
                        .w_full()
                        .v_flex()
                        .gap_0p5()
                        .px_2()
                        .py_1()
                        .rounded(cx.theme().radius)
                        .cursor_pointer()
                        .hover(|style| style.bg(cx.theme().secondary))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_document_path(&rel, window, cx);
                        }))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(header),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(snippet),
                        ),
                );
            }
            list.into_any_element()
        };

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
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child(title),
            )
            .child(Input::new(&self.search_input))
            .child(
                div()
                    .id("search-results-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(content),
            )
    }

}
