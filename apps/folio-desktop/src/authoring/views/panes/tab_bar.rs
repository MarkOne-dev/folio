//! Presentation views for the Authoring bounded context.

use crate::authoring::pane_tree::{DropPlacement, PaneId, PaneTab, SplitAxis};
use crate::authoring::{DragTabPreview, DraggedTab};
use crate::icons::icon_theme_svg_element;
use crate::shell::FolioShell;
use folio_settings::config::PreviewModePreference;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    AppContext as _, Context, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, div,
};
use std::path::Path;

impl FolioShell {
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
                        .bg(cx.theme().secondary)
                        .border_t_2()
                        .border_color(cx.theme().primary)
                        .font_weight(FontWeight::SEMIBOLD);
                } else {
                    tab_item = tab_item
                        .bg(cx.theme().secondary.opacity(0.45))
                        .border_t_2()
                        .border_color(cx.theme().border);
                }
            } else {
                tab_item = tab_item.opacity(0.5);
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
                bar = bar.bg(cx.theme().background);
            } else {
                bar = bar.bg(cx.theme().sidebar).opacity(0.6);
            }
        }
        bar
    }

}
