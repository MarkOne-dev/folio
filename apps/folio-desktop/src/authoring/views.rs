//! Presentation views for the Authoring bounded context.

use crate::authoring::file_tree::VisibleTreeRow;
use crate::authoring::pane_tree::{DropPlacement, PaneId, PaneNode, PaneTab, SplitAxis};
use crate::authoring::pdf_studio::{
    DraggedPdfEntry, PdfColorTarget, PdfLayoutCallbacks, PdfLayoutSection, PdfStudioLabels,
    PdfStudioTab, render_pdf_studio,
};
use crate::authoring::preview::{PreviewContent, PreviewImageContext, render_preview_pane};
use crate::authoring::{DragTabPreview, DraggedTab};
use crate::avatars::{AvatarEntry, normalize_email};
use crate::icons::icon_theme_svg_element;
use crate::shell::FolioShell;
use crate::shell::settings::FontPickerTarget;
use crate::vcs::CommitDiffStatus;
use crate::vcs::panel::{CommitDetailActions, CommitDetailLabels, render_commit_detail, status_letter};
use folio_authoring::typst::{
    CalloutStyle, HeadingStyle, MarginPreset, PageOrientation, PaperSize,
};
use folio_authoring::workspace::is_image_asset_path;
use folio_kernel::DocumentId;
use folio_settings::config::PreviewModePreference;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use folio_vcs::domain::FileStatus;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::DiffMode;
use gpui_kit::component::input::{Editor, Input};
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    Animation, AnimationExt as _, App, AppContext as _, Bounds, ClickEvent, Context,
    DragMoveEvent, ElementId, FontWeight, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Transformation, Window, div, ease_in_out, img, percentage, px, relative,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
            cx.theme().secondary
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

    pub(crate) fn render_empty_canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::SHELL_EMPTY_TITLE));
        let description = self.t(&LocalizedMessage::new(keys::SHELL_EMPTY_DESCRIPTION));
        let open_label = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_OPEN_FOLDER));
        let new_project_label = self.t(&LocalizedMessage::new(keys::PROJECT_NEW_TITLE));

        div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().background)
            .px_8()
            .child(
                div()
                    .v_flex()
                    .items_center()
                    .max_w(px(440.0))
                    .gap_4()
                    .child(
                        Icon::new(IconName::FolderOpen)
                            .large()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        div()
                            .v_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_center()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(description),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("shell-new-project")
                                    .primary()
                                    .icon(IconName::Plus)
                                    .label(new_project_label)
                                    .on_click(cx.listener(Self::open_new_project_modal)),
                            )
                            .child(
                                Button::new("shell-open-folder")
                                    .outline()
                                    .icon(IconName::FolderOpen)
                                    .label(open_label)
                                    .on_click(cx.listener(Self::prompt_open_folder)),
                            ),
                    ),
            )
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_pane_tab_bar(
        &self,
        pane_id: PaneId,
        tabs: &[PaneTab],
        active: Option<&PaneTab>,
        is_focused: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut tab_bar = TabBar::new(ElementId::Name(format!("pane-tabs-{}", pane_id.0).into()));
        let total_tabs = tabs.len();
        for (idx, tab) in tabs.iter().enumerate() {
            let doc_id = tab.document_id();
            let file_name = Path::new(doc_id.as_str()).file_name().map_or_else(
                || doc_id.as_str().to_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
            let is_preview = tab.is_preview();
            let is_dirty = tab.is_document()
                && self
                    .workspace
                    .as_ref()
                    .and_then(|ws| ws.buffer(doc_id))
                    .is_some_and(folio_authoring::workspace::DocumentBuffer::is_dirty);

            let tab_icon_asset = if is_preview {
                None
            } else {
                self.active_icon_theme
                    .as_ref()
                    .and_then(|theme| theme.file_icon_asset(&file_name))
            };
            let is_terminal = tab.is_terminal();
            let display: SharedString = if is_terminal {
                self.pty_sessions
                    .get(doc_id.as_str())
                    .map_or_else(|| "Terminal".into(), |s| s.title.clone().into())
            } else if is_preview {
                self.t(&LocalizedMessage::new(keys::PREVIEW_TAB_TITLE).with_arg("name", file_name))
            } else if is_dirty {
                format!("{file_name} •").into()
            } else {
                file_name.into()
            };

            let is_active = active == Some(tab);
            let select_tab = tab.clone();
            let close_tab = tab.clone();
            let drag_payload = DraggedTab {
                source_pane: pane_id,
                tab: tab.clone(),
                label: display.clone(),
                icon_asset: tab_icon_asset.clone(),
            };
            let close_elem_id = ElementId::Name(
                format!("tab-close:{}:{}:{}", pane_id.0, is_preview, doc_id).into(),
            );

            let mut tab_item = Tab::new().label(display).selected(is_active);
            if is_terminal {
                tab_item = tab_item.prefix(
                    div().pr_1().h_flex().items_center().child(
                        Icon::new(LucideIcon::Terminal)
                            .xsmall()
                            .text_color(cx.theme().primary),
                    ),
                );
            } else if let Some(asset) = tab_icon_asset {
                tab_item = tab_item.prefix(
                    div()
                        .pr_1()
                        .h_flex()
                        .items_center()
                        .child(icon_theme_svg_element(&asset, 16.0, cx)),
                );
            }
            let tab_item = tab_item
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate_pane_tab(pane_id, &select_tab, window, cx);
                }))
                .on_drag(drag_payload, move |drag, _, _, cx| {
                    let label = drag.label.clone();
                    let is_preview = drag.tab.is_preview();
                    let is_image = drag.tab.is_image();
                    let icon_asset = drag.icon_asset.clone();
                    cx.new(move |_| DragTabPreview {
                        label,
                        is_preview,
                        is_image,
                        icon_asset,
                    })
                })
                .drag_over::<DraggedTab>(|this, _, _, cx| {
                    this.border_l_2().border_color(cx.theme().drag_border)
                })
                .on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
                    this.handle_tab_drop(
                        drag.clone(),
                        pane_id,
                        DropPlacement::Center,
                        Some(idx),
                        window,
                        cx,
                    );
                }))
                .suffix(
                    Button::new(close_elem_id)
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.close_pane_tab(pane_id, &close_tab, window, cx);
                        })),
                );

            tab_bar = tab_bar.child(tab_item);
        }

        let empty_drop_id = ElementId::Name(format!("pane-tab-tail-{}", pane_id.0).into());
        tab_bar = tab_bar.last_empty_space(
            div()
                .id(empty_drop_id)
                .self_stretch()
                .flex_grow(1.0)
                .min_w_12()
                .drag_over::<DraggedTab>(|this, _, _, cx| this.bg(cx.theme().tokens.drop_target))
                .on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
                    this.handle_tab_drop(
                        drag.clone(),
                        pane_id,
                        DropPlacement::Center,
                        Some(total_tabs),
                        window,
                        cx,
                    );
                })),
        );

        let save_label = self.t(&LocalizedMessage::new(keys::EDITOR_ACTION_SAVE));
        let find_tooltip = self.t(&LocalizedMessage::new(keys::EDITOR_FIND_TOOLTIP));
        let split_right_tooltip = self.t(&LocalizedMessage::new(keys::EDITOR_ACTION_SPLIT_RIGHT));
        let split_down_tooltip = self.t(&LocalizedMessage::new(keys::EDITOR_ACTION_SPLIT_DOWN));
        let open_preview_tooltip =
            self.t(&LocalizedMessage::new(keys::EDITOR_ACTION_OPEN_PREVIEW_TAB));
        let is_dirty = self.active_is_dirty();
        let can_open_preview_tab = self.config.preview.mode
            == PreviewModePreference::IndependentTabs
            && active.is_some_and(PaneTab::is_document);
        let active_is_document = active.is_some_and(PaneTab::is_document);

        let mut bar = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(cx.theme().border)
            .pr_2()
            .gap_1()
            .child(div().flex_1().min_w_0().child(tab_bar));

        if can_open_preview_tab {
            bar = bar.child(
                Button::new(ElementId::Name(
                    format!("pane-open-preview-{}", pane_id.0).into(),
                ))
                .ghost()
                .xsmall()
                .icon(LucideIcon::Eye)
                .tooltip(open_preview_tooltip)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.pane_tree.focus(pane_id);
                    this.open_preview_tab_for_focused(window, cx);
                })),
            );
        }

        bar = bar
            .child(
                Button::new(ElementId::Name(
                    format!("pane-split-right-{}", pane_id.0).into(),
                ))
                .ghost()
                .xsmall()
                .icon(LucideIcon::Columns2)
                .tooltip(split_right_tooltip)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.split_pane_action(pane_id, SplitAxis::Horizontal, window, cx);
                })),
            )
            .child(
                Button::new(ElementId::Name(
                    format!("pane-split-down-{}", pane_id.0).into(),
                ))
                .ghost()
                .xsmall()
                .icon(LucideIcon::Rows2)
                .tooltip(split_down_tooltip)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.split_pane_action(pane_id, SplitAxis::Vertical, window, cx);
                })),
            );

        if is_focused && active_is_document {
            bar = bar
                .child(
                    Button::new("editor-find-button")
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::Search)
                        .tooltip(find_tooltip)
                        .on_click(cx.listener(Self::toggle_file_find)),
                )
                .child(
                    Button::new("editor-save-button")
                        .ghost()
                        .xsmall()
                        .disabled(!is_dirty)
                        .label(save_label)
                        .on_click(cx.listener(Self::save_active_document)),
                );
        }

        bar
    }

    pub(crate) fn compute_drop_placement(bounds: Bounds<Pixels>, position: Point<Pixels>) -> DropPlacement {
        const DROP_TARGET_SIZE: f32 = 0.2;
        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        if width <= 0.0 || height <= 0.0 {
            return DropPlacement::Center;
        }
        let edge_size = width.min(height) * DROP_TARGET_SIZE;
        let rel_x = f32::from(position.x - bounds.left());
        let rel_y = f32::from(position.y - bounds.top());

        if rel_x < edge_size
            || rel_x > width - edge_size
            || rel_y < edge_size
            || rel_y > height - edge_size
        {
            let candidates = [
                (DropPlacement::Left, rel_x),
                (DropPlacement::Right, width - rel_x),
                (DropPlacement::Top, rel_y),
                (DropPlacement::Bottom, height - rel_y),
            ];
            candidates
                .into_iter()
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(DropPlacement::Center, |(placement, _)| placement)
        } else {
            DropPlacement::Center
        }
    }

    pub(crate) fn render_image_viewer_pane(
        &self,
        doc_id: &DocumentId,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let rel_path = doc_id.as_str().to_owned();
        let full_path = self
            .workspace
            .as_ref()
            .map(|ws| ws.root().join(doc_id.as_str()));

        let size_label = full_path
            .as_ref()
            .and_then(|path| std::fs::metadata(path).ok())
            .map(|meta| {
                let bytes = meta.len();
                if bytes >= 1024 * 1024 {
                    #[expect(clippy::cast_precision_loss)]
                    let mb = bytes as f64 / (1024.0 * 1024.0);
                    format!("{mb:.1} MB")
                } else if bytes >= 1024 {
                    format!("{} KB", bytes / 1024)
                } else {
                    format!("{bytes} B")
                }
            });

        let meta_text: SharedString = match size_label {
            Some(sz) => format!("{rel_path}  ·  {sz}").into(),
            None => rel_path.into(),
        };

        div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .gap_3()
            .p_6()
            .bg(cx.theme().background)
            .children(full_path.map(|path| {
                img(path)
                    .max_w(relative(0.9))
                    .max_h(relative(0.85))
                    .object_fit(ObjectFit::Contain)
                    .rounded(cx.theme().radius)
            }))
            .child(
                div()
                    .px_3()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().secondary)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(meta_text),
            )
    }

    pub(crate) fn render_drop_target_overlay(
        placement: DropPlacement,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let base = div()
            .absolute()
            .bg(cx.theme().tokens.drop_target)
            .border_2()
            .border_color(cx.theme().drag_border)
            .rounded(cx.theme().radius);

        match placement {
            DropPlacement::Left => base.top_0().left_0().w(relative(0.5)).h_full(),
            DropPlacement::Right => base.top_0().right_0().w(relative(0.5)).h_full(),
            DropPlacement::Top => base.top_0().left_0().w_full().h(relative(0.5)),
            DropPlacement::Bottom => base.bottom_0().left_0().w_full().h(relative(0.5)),
            DropPlacement::Center => base.top_0().left_0().size_full(),
        }
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_pane_node(
        &self,
        node: &PaneNode,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        match node {
            PaneNode::Split { id, axis, children } => {
                let split_id =
                    ElementId::Name(format!("pane-split-{}-{}", id.0, children.len()).into());
                match axis {
                    SplitAxis::Horizontal => {
                        let mut group = h_resizable(split_id);
                        for child in children {
                            group = group.child(
                                resizable_panel().child(self.render_pane_node(child, window, cx)),
                            );
                        }
                        group.into_any_element()
                    }
                    SplitAxis::Vertical => {
                        let mut group = v_resizable(split_id);
                        for child in children {
                            group = group.child(
                                resizable_panel().child(self.render_pane_node(child, window, cx)),
                            );
                        }
                        group.into_any_element()
                    }
                }
            }
            PaneNode::Leaf { id, tabs, active } => {
                let pane_id = *id;
                let is_focused = self.pane_tree.focused() == Some(pane_id);
                let has_drag = cx.has_active_drag();

                let body = match active {
                    Some(PaneTab::Document(_)) => {
                        if let Some(pe) = self.pane_editors.get(&pane_id) {
                            let mut editor_el = Editor::new(&pe.editor)
                                .bordered(false)
                                .h(relative(1.0))
                                .text_size(px(f32::from(self.config.editor.font_size_px)));
                            if let Some(ref family) = self.config.editor.font_family {
                                editor_el = editor_el.font_family(family.clone());
                            }
                            editor_el.into_any_element()
                        } else {
                            div().size_full().into_any_element()
                        }
                    }
                    Some(PaneTab::Preview(doc_id)) => {
                        let content = self
                            .doc_previews
                            .get(doc_id)
                            .unwrap_or(&PreviewContent::Empty);
                        let workspace_root =
                            self.workspace.as_ref().map(|ws| ws.root().to_path_buf());
                        let doc_dir = self
                            .workspace
                            .as_ref()
                            .and_then(|ws| ws.buffer(doc_id))
                            .and_then(|buf| buf.path().parent().map(Path::to_path_buf))
                            .and_then(|rel| workspace_root.as_ref().map(|root| root.join(rel)));
                        let scroll_handle = self
                            .pane_preview_scrolls
                            .get(&pane_id)
                            .cloned()
                            .unwrap_or_default();
                        let image_ctx = PreviewImageContext {
                            doc_dir,
                            workspace_root,
                            remote_images: Arc::clone(&self.markdown_remote_images),
                            typst_blocks: Arc::clone(&self.typst_block_cache),
                            scroll_handle,
                            font_family: self.config.preview.font_family.clone(),
                            font_size_px: self.config.preview.font_size_px,
                        };
                        render_preview_pane(
                            content,
                            &image_ctx,
                            self.t(&LocalizedMessage::new(keys::PREVIEW_TITLE)),
                            self.t(&LocalizedMessage::new(keys::PREVIEW_COMPILING)),
                            self.t(&LocalizedMessage::new(keys::PREVIEW_EMPTY)),
                            self.t(&LocalizedMessage::new(keys::PREVIEW_UNSUPPORTED)),
                            cx,
                        )
                        .into_any_element()
                    }
                    Some(PaneTab::Image(doc_id)) => {
                        self.render_image_viewer_pane(doc_id, cx).into_any_element()
                    }
                    Some(PaneTab::Terminal(doc_id)) => self
                        .render_pty_session_element_with_header(doc_id.as_str(), false, window, cx)
                        .unwrap_or_else(|| div().size_full().into_any_element()),
                    None => div().size_full().into_any_element(),
                };

                div()
                    .id(ElementId::Name(format!("pane-leaf-{}", pane_id.0).into()))
                    .size_full()
                    .relative()
                    .v_flex()
                    .overflow_hidden()
                    .bg(cx.theme().background)
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if this.pane_tree.focused() != Some(pane_id) {
                                this.pane_tree.focus(pane_id);
                                this.refresh_preview_for_active(cx);
                                cx.notify();
                            }
                        }),
                    )
                    .child(self.render_pane_tab_bar(pane_id, tabs, active.as_ref(), is_focused, cx))
                    .child(
                        div()
                            .id(ElementId::Name(format!("pane-body-{}", pane_id.0).into()))
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .relative()
                            .overflow_hidden()
                            .on_drag_move(cx.listener(
                                move |this, event: &DragMoveEvent<DraggedTab>, _, cx| {
                                    if event.bounds.contains(&event.event.position) {
                                        let placement = Self::compute_drop_placement(
                                            event.bounds,
                                            event.event.position,
                                        );
                                        let next = Some((pane_id, placement));
                                        if this.drag_split_target != next {
                                            this.drag_split_target = next;
                                            cx.notify();
                                        }
                                    }
                                },
                            ))
                            .on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
                                let placement = this
                                    .drag_split_target
                                    .and_then(|(id, dir)| (id == pane_id).then_some(dir))
                                    .unwrap_or(DropPlacement::Center);
                                this.handle_tab_drop(
                                    drag.clone(),
                                    pane_id,
                                    placement,
                                    None,
                                    window,
                                    cx,
                                );
                            }))
                            .child(body)
                            .children(
                                has_drag
                                    .then_some(self.drag_split_target)
                                    .flatten()
                                    .and_then(|(target_id, placement)| {
                                        (target_id == pane_id).then(|| {
                                            Self::render_drop_target_overlay(placement, cx)
                                        })
                                    }),
                            ),
                    )
                    .children(
                        (is_focused && self.file_find_open).then(|| self.render_file_find_bar(cx)),
                    )
                    .into_any_element()
            }
        }
    }

    pub(crate) fn render_file_find_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let match_count = self.count_file_find_matches();
        let has_query = !self.file_find_query.trim().is_empty();

        div()
            .id("editor-find-popover")
            .absolute()
            .top(px(40.0))
            .right(px(12.0))
            .w(px(280.0))
            .h_flex()
            .items_center()
            .gap_1()
            .p_1p5()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius_lg)
            .shadow_lg()
            .on_key_down(cx.listener(Self::on_file_find_key_down))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.file_find_input)),
            )
            .children(has_query.then(|| {
                div()
                    .text_xs()
                    .text_color(if match_count > 0 {
                        cx.theme().muted_foreground
                    } else {
                        cx.theme().danger
                    })
                    .px_1()
                    .child(match_count.to_string())
            }))
            .child(
                Button::new("editor-find-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .on_click(cx.listener(Self::close_file_find)),
            )
    }

    // Declarative dispatch for settings, commit detail, active diff, or editor pane.
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_editor_area(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.settings_open {
            return self.render_settings_view(cx).into_any_element();
        }
        if self.pdf_studio.open {
            let total = self.pdf_studio.page_count;
            let page_count_label = if total == 0 {
                SharedString::default()
            } else {
                self.t(&LocalizedMessage::new(keys::PDF_PAGE_COUNTER)
                    .with_arg("current", "1")
                    .with_arg("total", total.to_string()))
            };
            let labels = PdfStudioLabels {
                title: self.t(&LocalizedMessage::new(keys::PDF_STUDIO_TITLE)),
                files_heading: self.t(&LocalizedMessage::new(keys::PDF_FILES_HEADING)),
                layout_heading: self.t(&LocalizedMessage::new(keys::PDF_LAYOUT_HEADING)),
                paper_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_PAPER)),
                orientation_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_ORIENTATION)),
                margins_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_MARGINS)),
                font_family_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_FONT_FAMILY)),
                font_size_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_FONT_SIZE)),
                font_family_value: self
                    .pdf_studio
                    .config
                    .font_family
                    .clone()
                    .unwrap_or_else(|| {
                        self.t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION))
                            .to_string()
                    })
                    .into(),
                page_break_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_PAGE_BREAK)),
                page_numbers_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_PAGE_NUMBERS)),
                toc_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_TOC)),
                empty_selection: self.t(&LocalizedMessage::new(keys::PDF_EMPTY_SELECTION)),
                compiling_label: self.t(&LocalizedMessage::new(keys::PREVIEW_COMPILING)),
                export_label: self.t(&LocalizedMessage::new(keys::PDF_ACTION_EXPORT)),
                page_count_label,
                engine_label: self.t(&LocalizedMessage::new(keys::PDF_ENGINE_LABEL)),
                no_typst_files_hint: self.t(&LocalizedMessage::new(keys::PDF_NO_TYPST_FILES)),
                create_main_typ_label: self
                    .t(&LocalizedMessage::new(keys::PDF_ACTION_CREATE_MAIN_TYP)),
                section_page: self.t(&LocalizedMessage::new(keys::PDF_SECTION_PAGE)),
                section_typography: self.t(&LocalizedMessage::new(keys::PDF_SECTION_TYPOGRAPHY)),
                section_colors: self.t(&LocalizedMessage::new(keys::PDF_SECTION_COLORS)),
                section_design: self.t(&LocalizedMessage::new(keys::PDF_SECTION_DESIGN)),
                leading_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_LEADING)),
                justify_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_JUSTIFY)),
                accent_color_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_ACCENT_COLOR)),
                text_color_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_TEXT_COLOR)),
                heading_style_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_HEADING_STYLE)),
                callout_style_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_CALLOUT_STYLE)),
                header_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_HEADER)),
                swatches_label: self.t(&LocalizedMessage::new(keys::PDF_COLOR_SWATCHES)),
            };
            let entity = cx.entity();
            let entity_for_tab = entity.clone();
            let entity_for_pages = entity.clone();
            let ent_sec = entity.clone();
            let ent_color_open = entity.clone();
            let ent_color_close = entity.clone();
            let ent_color_hex = entity.clone();
            let ent_heading = entity.clone();
            let ent_callout = entity.clone();
            let layout_callbacks = PdfLayoutCallbacks {
                toggle_section: Box::new(move |sec: PdfLayoutSection, _, app| {
                    ent_sec.update(app, |this, cx| {
                        match sec {
                            PdfLayoutSection::Page => {
                                this.pdf_studio.sections.page = !this.pdf_studio.sections.page;
                            }
                            PdfLayoutSection::Typography => {
                                this.pdf_studio.sections.typography =
                                    !this.pdf_studio.sections.typography;
                            }
                            PdfLayoutSection::Colors => {
                                this.pdf_studio.sections.colors = !this.pdf_studio.sections.colors;
                            }
                            PdfLayoutSection::Design => {
                                this.pdf_studio.sections.design = !this.pdf_studio.sections.design;
                            }
                        }
                        cx.notify();
                    });
                }),
                cycle_leading: Box::new(cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.leading_hundredths =
                        match this.pdf_studio.config.leading_hundredths {
                            0..=55 => 65,
                            56..=75 => 85,
                            76..=95 => 105,
                            _ => 50,
                        };
                    this.recompile_pdf_studio(cx);
                })),
                toggle_justify: Box::new(cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.justify = *checked;
                    this.recompile_pdf_studio(cx);
                })),
                toggle_header: Box::new(cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.show_header = *checked;
                    this.recompile_pdf_studio(cx);
                })),
                open_color_picker: Box::new(move |target: PdfColorTarget, win, app| {
                    ent_color_open.update(app, |this, cx| {
                        if this.pdf_studio.color_picker_target == Some(target) {
                            this.pdf_studio.color_picker_target = None;
                        } else {
                            this.pdf_studio.color_picker_target = Some(target);
                            let hex = match target {
                                PdfColorTarget::Accent => {
                                    this.pdf_studio.config.accent_color.clone()
                                }
                                PdfColorTarget::Text => this.pdf_studio.config.text_color.clone(),
                            };
                            this.syncing_color_hex = true;
                            this.pdf_color_hex_input.update(cx, |state, cx| {
                                state.set_value(&hex, win, cx);
                            });
                            this.syncing_color_hex = false;
                        }
                        cx.notify();
                    });
                }),
                close_color_picker: Box::new(move |_, _, app| {
                    ent_color_close.update(app, |this, cx| {
                        this.pdf_studio.color_picker_target = None;
                        cx.notify();
                    });
                }),
                select_hex_color: Box::new(move |hex: String, win, app| {
                    ent_color_hex.update(app, |this, cx| {
                        match this.pdf_studio.color_picker_target {
                            Some(PdfColorTarget::Accent) => {
                                this.pdf_studio.config.accent_color.clone_from(&hex);
                            }
                            Some(PdfColorTarget::Text) => {
                                this.pdf_studio.config.text_color.clone_from(&hex);
                            }
                            None => {}
                        }
                        this.syncing_color_hex = true;
                        this.pdf_color_hex_input.update(cx, |state, cx| {
                            state.set_value(&hex, win, cx);
                        });
                        this.syncing_color_hex = false;
                        this.recompile_pdf_studio(cx);
                    });
                }),
                select_heading_style: Box::new(move |style: HeadingStyle, _, app| {
                    ent_heading.update(app, |this, cx| {
                        this.pdf_studio.config.heading_style = style;
                        this.recompile_pdf_studio(cx);
                    });
                }),
                select_callout_style: Box::new(move |style: CalloutStyle, _, app| {
                    ent_callout.update(app, |this, cx| {
                        this.pdf_studio.config.callout_style = style;
                        this.recompile_pdf_studio(cx);
                    });
                }),
            };
            return render_pdf_studio(
                &self.pdf_studio,
                &labels,
                cx.listener(Self::close_pdf_studio),
                cx.listener(Self::export_pdf_studio),
                move |tab: PdfStudioTab, _, app| {
                    entity_for_tab.update(app, |this, cx| {
                        this.pdf_studio.active_tab = tab;
                        cx.notify();
                    });
                },
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.paper = match this.pdf_studio.config.paper {
                        PaperSize::A4 => PaperSize::Letter,
                        PaperSize::Letter => PaperSize::Legal,
                        PaperSize::Legal => PaperSize::A4,
                    };
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.orientation = match this.pdf_studio.config.orientation {
                        PageOrientation::Portrait => PageOrientation::Landscape,
                        PageOrientation::Landscape => PageOrientation::Portrait,
                    };
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.margin = match this.pdf_studio.config.margin {
                        MarginPreset::Normal => MarginPreset::Narrow,
                        MarginPreset::Narrow => MarginPreset::Wide,
                        MarginPreset::Wide => MarginPreset::Normal,
                    };
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, ev: &ClickEvent, window, cx| {
                    this.open_font_picker(FontPickerTarget::PdfStudio, ev.position(), window, cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.font_size_tenths =
                        match this.pdf_studio.config.font_size_tenths {
                            95 => 100,
                            100 => 105,
                            105 => 110,
                            110 => 120,
                            _ => 95,
                        };
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.zoom_pct = this.pdf_studio.zoom_pct.saturating_sub(25).max(75);
                    this.pdf_studio.clear_page_cache();
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.zoom_pct = (this.pdf_studio.zoom_pct + 25).min(150);
                    this.pdf_studio.clear_page_cache();
                    cx.notify();
                }),
                cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.page_break_between_files = *checked;
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.show_page_numbers = *checked;
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.include_toc = *checked;
                    for entry in &mut this.pdf_studio.entries {
                        if entry.is_toc {
                            entry.included = *checked;
                        }
                    }
                    this.recompile_pdf_studio(cx);
                }),
                move |range: std::ops::Range<usize>, app| {
                    entity_for_pages.update(app, |this, cx| {
                        this.request_pdf_pages(range, cx);
                    });
                },
                cx.listener(Self::create_main_typ_for_pdf_studio),
                &self.pdf_color_hex_input,
                layout_callbacks,
                cx,
                move |idx| {
                    let ent_toggle = entity.clone();
                    let ent_drop = entity.clone();
                    (
                        Box::new(move |_: &ClickEvent, _, app| {
                            ent_toggle.update(app, |this, cx| {
                                if let Some(entry) = this.pdf_studio.entries.get_mut(idx) {
                                    entry.included = !entry.included;
                                    let val = entry.included;
                                    if entry.is_toc {
                                        this.pdf_studio.config.include_toc = val;
                                    }
                                    this.recompile_pdf_studio(cx);
                                }
                            });
                        }),
                        Box::new(move |drag: &DraggedPdfEntry, _, app| {
                            let from = drag.source_idx;
                            ent_drop.update(app, |this, cx| {
                                let len = this.pdf_studio.entries.len();
                                if from < len && idx < len && from != idx {
                                    let item = this.pdf_studio.entries.remove(from);
                                    this.pdf_studio.entries.insert(idx, item);
                                    this.recompile_pdf_studio(cx);
                                }
                            });
                        }),
                    )
                },
            )
            .into_any_element();
        }
        if let Some(detail) = self.selected_commit.clone() {
            let large_diff_warning = match &self.commit_diff_status {
                CommitDiffStatus::LargeSkipped { size_label } => self
                    .t(&LocalizedMessage::new(keys::GIT_DIFF_LARGE_WARNING)
                        .with_arg("size", size_label.to_string())),
                _ => SharedString::default(),
            };
            let labels = CommitDetailLabels {
                files_heading: self.t(&LocalizedMessage::new(keys::GIT_COMMIT_FILES)),
                all_files: self.t(&LocalizedMessage::new(keys::GIT_COMMIT_ALL_FILES)),
                copy_hash_tooltip: self.t(&LocalizedMessage::new(keys::GIT_COMMIT_COPY_HASH)),
                mode_unified: self.t(&LocalizedMessage::new(keys::GIT_DIFF_MODE_UNIFIED)),
                mode_split: self.t(&LocalizedMessage::new(keys::GIT_DIFF_MODE_SPLIT)),
                empty_diff: self.t(&LocalizedMessage::new(keys::GIT_DIFF_EMPTY)),
                loading_diff: self.t(&LocalizedMessage::new(keys::GIT_DIFF_LOADING)),
                large_diff_warning,
                load_anyway: self.t(&LocalizedMessage::new(keys::GIT_DIFF_LOAD_ANYWAY)),
            };
            let selected_file = self.selected_commit_file.as_deref();
            let this_for_file = cx.entity();
            let this_for_mode = cx.entity();
            let actions = CommitDetailActions {
                select_file: move |file: Option<String>, _: &mut Window, cx: &mut App| {
                    this_for_file.update(cx, |this, cx| {
                        this.select_commit_file(file, cx);
                    });
                },
                set_mode: move |mode: DiffMode, _: &mut Window, cx: &mut App| {
                    this_for_mode.update(cx, |this, cx| {
                        this.set_diff_mode(mode, cx);
                    });
                },
                toggle_collapse: cx.listener(Self::toggle_commit_files_collapsed),
                load_large: cx.listener(Self::load_large_commit_diff),
                close: cx.listener(Self::close_commit_detail),
            };
            let author_avatar = self
                .avatar_cache
                .get(&normalize_email(&detail.summary.author_email))
                .and_then(|entry| match entry {
                    AvatarEntry::Loaded(img) => Some(Arc::clone(img)),
                    AvatarEntry::Loading | AvatarEntry::Missing => None,
                });
            return render_commit_detail(
                &detail,
                author_avatar,
                selected_file,
                self.commit_files_collapsed,
                &self.commit_diff_status,
                &self.diff_state,
                &labels,
                actions,
                cx,
            )
            .into_any_element();
        }
        if let Some(active_diff) = self.active_diff.clone() {
            return self.render_diff_pane(&active_diff, cx).into_any_element();
        }
        if self.workspace.is_none() {
            return self.render_empty_canvas(cx).into_any_element();
        }

        let Some(root) = self.pane_tree.root() else {
            let title = self.t(&LocalizedMessage::new(keys::EDITOR_NO_FILE_OPEN));
            let hint = self.t(&LocalizedMessage::new(keys::EDITOR_SELECT_FILE_HINT));
            return div()
                .size_full()
                .v_flex()
                .items_center()
                .justify_center()
                .gap_2()
                .bg(cx.theme().background)
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().foreground)
                        .child(title),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(hint),
                )
                .into_any_element();
        };

        let editor_pane = self.render_pane_node(root, window, cx);
        let focused_is_image = self
            .pane_tree
            .focused()
            .and_then(|id| self.pane_tree.active_tab_of(id))
            .is_some_and(PaneTab::is_image);

        if self.config.preview.mode == PreviewModePreference::FollowFocus
            && self.preview_open
            && !focused_is_image
        {
            let workspace_root = self.workspace.as_ref().map(|ws| ws.root().to_path_buf());
            let active_doc = self.active_doc();
            let doc_dir = self
                .workspace
                .as_ref()
                .zip(active_doc.as_ref())
                .and_then(|(ws, id)| ws.buffer(id))
                .and_then(|buf| buf.path().parent().map(Path::to_path_buf))
                .and_then(|rel| workspace_root.as_ref().map(|root| root.join(rel)));
            let remote_images = Arc::clone(&self.markdown_remote_images);
            let image_ctx = PreviewImageContext {
                doc_dir,
                workspace_root,
                remote_images,
                typst_blocks: Arc::clone(&self.typst_block_cache),
                scroll_handle: self.preview_scroll.clone(),
                font_family: self.config.preview.font_family.clone(),
                font_size_px: self.config.preview.font_size_px,
            };
            let preview_pane = render_preview_pane(
                &self.preview,
                &image_ctx,
                self.t(&LocalizedMessage::new(keys::PREVIEW_TITLE)),
                self.t(&LocalizedMessage::new(keys::PREVIEW_COMPILING)),
                self.t(&LocalizedMessage::new(keys::PREVIEW_EMPTY)),
                self.t(&LocalizedMessage::new(keys::PREVIEW_UNSUPPORTED)),
                cx,
            );
            h_resizable("editor-preview-split")
                .child(resizable_panel().child(editor_pane))
                .child(
                    resizable_panel()
                        .size_range(px(260.0)..px(960.0))
                        .child(preview_pane),
                )
                .into_any_element()
        } else {
            editor_pane
        }
    }

}
