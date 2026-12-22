//! Presentation views for the Authoring bounded context.

mod tab_bar;

use crate::authoring::pane_tree::{DropPlacement, PaneNode, PaneTab, SplitAxis};
use crate::authoring::preview::{PreviewContent, render_preview_pane};
use crate::authoring::DraggedTab;
use crate::shell::FolioShell;
use folio_kernel::DocumentId;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Editor;
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::gpui::{
    Bounds, Context,
    DragMoveEvent, ElementId, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    ObjectFit, ParentElement as _, Pixels, Point, SharedString,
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
                            let inline_blame = (is_focused && self.config.general.inline_blame_enabled)
                                .then(|| {
                                    use gpui_kit::component::input::RopeExt as _;

                                    let editor_ref = pe.editor.read(cx);
                                    let cursor_pos = editor_ref.cursor_position();
                                    let cursor_line_1 = cursor_pos.line.saturating_add(1);
                                    let blame = self.active_blame.as_ref().filter(|b| {
                                        b.doc_id == doc_id.as_str() && b.line_1 == cursor_line_1
                                    })?;
                                    let end_off =
                                        editor_ref.text().line_end_offset(cursor_pos.line as usize);
                                    let end_bounds =
                                        editor_ref.range_to_bounds(&(end_off..end_off))?;
                                    let input_bounds = editor_ref.input_bounds();
                                    let line_h = editor_ref.line_height().unwrap_or(px(20.0));
                                    let anchor_x = end_bounds.origin.x + px(30.0);
                                    let anchor_y = end_bounds.origin.y;
                                    let avail_w = input_bounds.right() - anchor_x - px(16.0);
                                    if anchor_y < input_bounds.top()
                                        || anchor_y + line_h > input_bounds.bottom()
                                        || avail_w < px(110.0)
                                    {
                                        return None;
                                    }
                                    let blame_font_px =
                                        f32::from(self.config.editor.font_size_px).max(11.0);
                                    let blame_font = self
                                        .config
                                        .editor
                                        .font_family
                                        .as_deref()
                                        .map_or_else(
                                            || cx.theme().mono_font_family.clone(),
                                            |f| SharedString::from(f.to_owned()),
                                        );
                                    let blame_el = div()
                                        .max_w(avail_w)
                                        .h(line_h)
                                        .h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .font_family(blame_font)
                                        .text_size(px(blame_font_px))
                                        .line_height(line_h)
                                        .text_color(cx.theme().muted_foreground.opacity(0.85))
                                        .child(
                                            Icon::new(LucideIcon::GitBranch).size(px(13.0)),
                                        )
                                        .child(
                                            div()
                                                .h(line_h)
                                                .line_height(line_h)
                                                .truncate()
                                                .child(SharedString::from(format!(
                                                    "{}, {}",
                                                    blame.author, blame.relative_time
                                                ))),
                                        );
                                    Some(
                                        gpui_kit::anchored()
                                            .position(gpui_kit::point(anchor_x, anchor_y))
                                            .anchor(gpui_kit::Anchor::TopLeft)
                                            .child(blame_el),
                                    )
                                })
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
                                .children(inline_blame)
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
                    .when(has_splits, |el| el.border_1().border_color(cx.theme().border))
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
