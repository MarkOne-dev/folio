//! Presentation views for the Settings bounded context.

use crate::shell::settings::FontPickerTarget;
use crate::shell::FolioShell;
use folio_authoring::typst::available_font_families;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    App, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    point, px,
};

impl FolioShell {
    pub(crate) fn render_zed_select_trigger(
        id: &'static str,
        label: impl Into<SharedString>,
        is_open: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> impl IntoElement {
        div()
            .id(id)
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .min_w(px(140.0))
            .max_w(px(210.0))
            .px_2p5()
            .py_1()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(if is_open {
                cx.theme().primary
            } else {
                cx.theme().border
            })
            .bg(cx.theme().secondary)
            .text_xs()
            .text_color(cx.theme().foreground)
            .cursor_pointer()
            .hover(|s| {
                s.border_color(cx.theme().primary.opacity(0.65))
                    .bg(cx.theme().accent.opacity(0.4))
            })
            .on_click(on_click)
            .child(div().truncate().child(label.into()))
            .child(
                Icon::new(LucideIcon::ChevronsUpDown)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            )
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_font_picker_modal(
        &self,
        target: FontPickerTarget,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let query = self.font_filter_query.trim().to_lowercase();
        let active_family = match target {
            FontPickerTarget::UiSettings => self.config.general.ui_font_family.as_deref(),
            FontPickerTarget::EditorSettings => self.config.editor.font_family.as_deref(),
            FontPickerTarget::AgentUiSettings => self.config.agent.ui_font_family.as_deref(),
            FontPickerTarget::PreviewSettings => self.config.preview.font_family.as_deref(),
            FontPickerTarget::PreviewCodeSettings => {
                self.config.preview.code_font_family.as_deref()
            }
            FontPickerTarget::PdfStudio => self.pdf_studio.config.font_family.as_deref(),
        };
        let default_label = self.t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION));

        let mut list = div().v_flex().gap_0p5().w_full();
        if query.is_empty() || default_label.to_lowercase().contains(&query) {
            let selected = active_family.is_none();
            list = list.child(
                div()
                    .id("font-choice-default")
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .bg(if selected {
                        cx.theme().secondary
                    } else {
                        cx.theme().popover
                    })
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .child(default_label)
                    .children(selected.then(|| Icon::new(IconName::Check).xsmall()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.apply_font_choice(None, cx);
                    })),
            );
        }

        let matches = available_font_families()
            .iter()
            .filter(|fam| query.is_empty() || fam.to_lowercase().contains(&query))
            .take(80);
        for (idx, fam) in matches.enumerate() {
            let selected = active_family == Some(fam.as_str());
            let choice = fam.clone();
            list = list.child(
                div()
                    .id(ElementId::Name(format!("font-choice-{idx}").into()))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .bg(if selected {
                        cx.theme().secondary
                    } else {
                        cx.theme().popover
                    })
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .child(div().truncate().child(SharedString::from(fam.clone())))
                    .children(selected.then(|| Icon::new(IconName::Check).xsmall()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_font_choice(Some(choice.clone()), cx);
                    })),
            );
        }

        let viewport = window.viewport_size();
        let drop_w = 270.0;
        let drop_h = 310.0;
        let anchor = self
            .font_picker_anchor
            .unwrap_or_else(|| point(px(f32::from(viewport.width) * 0.5), px(120.0)));
        let left = (f32::from(anchor.x) - drop_w + 28.0)
            .clamp(12.0, (f32::from(viewport.width) - drop_w - 12.0).max(12.0));
        let top = (f32::from(anchor.y) + 14.0)
            .clamp(12.0, (f32::from(viewport.height) - drop_h - 12.0).max(12.0));

        div()
            .id("font-picker-backdrop")
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .on_click(cx.listener(Self::close_font_picker))
            .child(
                div()
                    .id("font-picker-dialog")
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(drop_w))
                    .v_flex()
                    .gap_1p5()
                    .p_2()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(cx.theme().radius_lg)
                    .shadow_lg()
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(Input::new(&self.font_filter_input).small())
                    .child(
                        div()
                            .w_full()
                            .h(px(240.0))
                            .overflow_y_scrollbar()
                            .child(list),
                    ),
            )
    }

}
