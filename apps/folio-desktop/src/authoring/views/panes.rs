//! Presentation views for the Authoring bounded context.

use crate::authoring::pane_tree::{DropPlacement, PaneId, PaneNode, PaneTab, SplitAxis};
use crate::authoring::preview::{PreviewContent, render_preview_pane};
use crate::authoring::{DragTabPreview, DraggedTab};
use crate::icons::icon_theme_svg_element;
use crate::shell::FolioShell;
use folio_kernel::DocumentId;
use folio_settings::config::PreviewModePreference;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Editor;
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::gpui::{
    AppContext as _, Bounds, Context,
    DragMoveEvent, ElementId, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    ObjectFit, ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, Window, div, img, px, relative,
};
use std::path::Path;

impl FolioShell {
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
            let has_splits = self.pane_tree.pane_ids().len() > 1;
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

            let mut tab_item = Tab::new()
                .label(display)
                .selected(is_active && (is_focused || !has_splits));
            if is_active {
                if is_focused || !has_splits {
                    tab_item = tab_item
                        .bg(cx.theme().primary.opacity(0.16))
                        .border_b_2()
                        .border_color(cx.theme().primary)
                        .text_color(cx.theme().foreground)
                        .font_weight(FontWeight::MEDIUM);
                } else {
                    tab_item = tab_item
                        .bg(cx.theme().secondary.opacity(0.5))
                        .border_b_2()
                        .border_color(cx.theme().border);
                }
            } else {
                tab_item = tab_item.text_color(cx.theme().muted_foreground);
            }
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

        let has_splits = self.pane_tree.pane_ids().len() > 1;
        if has_splits {
            if is_focused {
                bar = bar
                    .bg(cx.theme().background)
                    .border_t_2()
                    .border_color(cx.theme().primary);
            } else {
                bar = bar.bg(cx.theme().sidebar).opacity(0.5);
            }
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

    fn render_edit_prediction_card(
        &self,
        doc_id: &DocumentId,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let suggestion = self
            .edit_prediction_suggestion
            .as_ref()
            .filter(|s| s.file_path == doc_id.as_str());
        if !self.edit_prediction_loading && suggestion.is_none() {
            return None;
        }
        let body = if let Some(sug) = suggestion {
            let preview: String = sug.text.lines().take(6).collect::<Vec<_>>().join("\n");
            div()
                .w_full()
                .max_h(px(120.0))
                .overflow_hidden()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().muted)
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(SharedString::from(preview))
                .into_any_element()
        } else {
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(Spinner::new().xsmall().color(cx.theme().primary))
                .child("Predicting next edit…")
                .into_any_element()
        };

        let mut card = div()
            .id("edit-prediction-card")
            .occlude()
            .absolute()
            .bottom_3()
            .right_4()
            .w(px(360.0))
            .max_w(px(460.0))
            .p_2p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .shadow_lg()
            .v_flex()
            .gap_2()
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(
                                Icon::new(LucideIcon::Sparkles)
                                    .size_3p5()
                                    .text_color(cx.theme().primary),
                            )
                            .child("Edit Prediction"),
                    )
                    .children(suggestion.map(|_| {
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("edit-pred-accept")
                                    .primary()
                                    .xsmall()
                                    .label("Tab · Accept")
                                    .on_click(cx.listener(|this, _, win, cx| {
                                        this.accept_edit_prediction(win, cx);
                                    })),
                            )
                            .child(
                                Button::new("edit-pred-dismiss")
                                    .ghost()
                                    .xsmall()
                                    .label("Esc")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.dismiss_edit_prediction(cx);
                                    })),
                            )
                    })),
            )
            .child(body);
        if let Some(ref font) = self.config.editor.font_family {
            card = card.font_family(font.clone());
        }
        Some(card.into_any_element())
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
                    Some(PaneTab::Document(doc_id)) => {
                        if let Some(pe) = self.pane_editors.get(&pane_id) {
                            let mut editor_el = Editor::new(&pe.editor)
                                .bordered(false)
                                .h(relative(1.0))
                                .text_size(px(f32::from(self.config.editor.font_size_px)));
                            if let Some(ref family) = self.config.editor.font_family {
                                editor_el = editor_el.font_family(family.clone());
                            }
                            let prediction_card = is_focused
                                .then(|| self.render_edit_prediction_card(doc_id, cx))
                                .flatten();
                            div()
                                .relative()
                                .size_full()
                                .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                                    if ev.keystroke.modifiers.alt && ev.keystroke.key == "\\" {
                                        this.trigger_edit_prediction_manual(cx);
                                        cx.stop_propagation();
                                        return;
                                    }
                                    if this.edit_prediction_suggestion.is_some() {
                                        if ev.keystroke.key.eq_ignore_ascii_case("tab")
                                            && !ev.keystroke.modifiers.shift
                                            && !ev.keystroke.modifiers.control
                                            && !ev.keystroke.modifiers.alt
                                        {
                                            if this.accept_edit_prediction(window, cx) {
                                                cx.stop_propagation();
                                            }
                                        } else if ev.keystroke.key.eq_ignore_ascii_case("escape")
                                            && this.dismiss_edit_prediction(cx)
                                        {
                                            cx.stop_propagation();
                                        }
                                    }
                                }))
                                .child(editor_el)
                                .children(prediction_card)
                                .into_any_element()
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
                        let image_ctx = self.build_preview_image_context(
                            doc_dir,
                            workspace_root,
                            scroll_handle,
                            cx,
                        );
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

                let has_splits = self.pane_tree.pane_ids().len() > 1;
                div()
                    .id(ElementId::Name(format!("pane-leaf-{}", pane_id.0).into()))
                    .size_full()
                    .relative()
                    .v_flex()
                    .overflow_hidden()
                    .bg(if has_splits && !is_focused {
                        cx.theme().sidebar
                    } else {
                        cx.theme().background
                    })
                    .when(has_splits, |el| {
                        if is_focused {
                            el.border_2().border_color(cx.theme().primary)
                        } else {
                            el.border_1().border_color(cx.theme().border)
                        }
                    })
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
                            .when(has_splits && !is_focused, |el| el.opacity(0.72))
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
                    .into_any_element()
            }
        }
    }

}
