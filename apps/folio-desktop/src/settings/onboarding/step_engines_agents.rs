//! Onboarding Steps 2 & 3: Document Engines and ACP Agents / AI assistance.

use crate::shell::FolioShell;
use crate::shell::settings::views::{render_zed_section_header, render_zed_setting_row};
use folio_settings::config::AutoSaveMode;
use folio_settings::i18n::locales::keys;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::gpui::{
    AnyElement, App, ClickEvent, Context, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div,
};

impl FolioShell {
    pub(super) fn render_onboarding_step_engines(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(render_zed_section_header(
                &self.tr(keys::ONBOARDING_SECTION_ENGINES),
                cx,
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.tr(keys::ONBOARDING_ENGINES_DESC)),
            )
            .child(self.render_engines_settings(cx))
            .child(render_zed_section_header(
                if self.locale == crate::shell::UiLocale::Spanish {
                    "Servidores de Lenguaje (LSP)"
                } else {
                    "Language Servers (LSP)"
                },
                cx,
            ))
            .child(self.render_languages_lsp_settings(cx))
            .into_any_element()
    }

    pub(super) fn render_onboarding_step_agents(&self, cx: &mut Context<Self>) -> AnyElement {
        let edit_pred_on = self.config.editor.edit_prediction_enabled;
        let auto_save_on = self.config.editor.auto_save_mode != AutoSaveMode::Off;
        let on_label = self.tr(keys::ONBOARDING_TOGGLE_ON);
        let off_label = self.tr(keys::ONBOARDING_TOGGLE_OFF);

        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(render_zed_section_header(
                &self.tr(keys::ONBOARDING_SECTION_ASSISTANCE),
                cx,
            ))
            .child(Self::render_onboarding_toggle_row(
                "onboard-toggle-pred",
                self.tr(keys::ONBOARDING_PRED_LABEL),
                self.tr(keys::ONBOARDING_PRED_DESC),
                edit_pred_on,
                if edit_pred_on {
                    on_label.clone()
                } else {
                    off_label.clone()
                },
                cx.listener(|this, _, _, cx| {
                    this.config.editor.edit_prediction_enabled =
                        !this.config.editor.edit_prediction_enabled;
                    this.persist_config();
                    cx.notify();
                }),
                cx,
            ))
            .child(Self::render_onboarding_toggle_row(
                "onboard-toggle-autosave",
                self.tr(keys::ONBOARDING_AUTOSAVE_LABEL),
                self.tr(keys::ONBOARDING_AUTOSAVE_DESC),
                auto_save_on,
                if auto_save_on { on_label } else { off_label },
                cx.listener(|this, _, _, cx| {
                    this.config.editor.auto_save_mode =
                        if this.config.editor.auto_save_mode == AutoSaveMode::Off {
                            AutoSaveMode::AfterDelay
                        } else {
                            AutoSaveMode::Off
                        };
                    this.config.editor.auto_save =
                        this.config.editor.auto_save_mode != AutoSaveMode::Off;
                    this.persist_config();
                    cx.notify();
                }),
                cx,
            ))
            .child(render_zed_section_header(
                &self.tr(keys::ONBOARDING_SECTION_ACP),
                cx,
            ))
            .child(self.render_acp_registry_settings(cx))
            .child(render_zed_section_header(
                if self.locale == crate::shell::UiLocale::Spanish {
                    "Skills de Agente (skills.sh)"
                } else {
                    "Agent Skills (skills.sh)"
                },
                cx,
            ))
            .child(self.render_skills_settings(cx))
            .into_any_element()
    }

    fn render_onboarding_toggle_row(
        id: &'static str,
        title: SharedString,
        subtitle: SharedString,
        enabled: bool,
        state_label: SharedString,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        render_zed_setting_row(
            id,
            title,
            subtitle,
            false,
            None,
            Button::new(id)
                .outline()
                .xsmall()
                .selected(enabled)
                .label(state_label)
                .on_click(on_click),
            cx,
        )
        .into_any_element()
    }
}
