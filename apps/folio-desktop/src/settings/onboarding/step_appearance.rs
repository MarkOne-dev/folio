//! Onboarding Step 1: Interface language, Dark/Light mode, theme gallery, and Zed theme catalog.

use crate::shell::settings::views::{render_zed_section_header, render_zed_setting_row};
use crate::shell::{FolioShell, UiLocale};
use folio_settings::config::{LocalePreference, ThemePreference};
use folio_settings::i18n::locales::keys;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::gpui::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div};

impl FolioShell {
    pub(super) fn render_onboarding_step_appearance(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .v_flex()
            .gap_2()
            .child(render_zed_section_header(
                &self.tr(keys::ONBOARDING_SECTION_LANGUAGE),
                cx,
            ))
            .child(self.render_onboarding_language_row(cx))
            .child(render_zed_section_header(
                &self.tr(keys::ONBOARDING_SECTION_APPEARANCE),
                cx,
            ))
            .child(self.render_onboarding_theme_mode_row(cx))
            .child(self.render_theme_gallery(cx))
            .child(render_zed_section_header(
                &self.tr(keys::ONBOARDING_SECTION_THEME_CATALOG),
                cx,
            ))
            .child(self.render_zed_theme_catalog(cx))
            .into_any_element()
    }

    fn render_onboarding_language_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_es = self.locale == UiLocale::Spanish;
        render_zed_setting_row(
            "onboard-lang",
            self.tr(keys::ONBOARDING_LANG_LABEL),
            self.tr(keys::ONBOARDING_LANG_DESC),
            false,
            None,
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new("onboard-lang-en")
                        .outline()
                        .xsmall()
                        .selected(!is_es)
                        .label("English")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.locale = UiLocale::English;
                            this.active_catalog = this.locale.catalog();
                            this.config.general.locale = LocalePreference::En;
                            this.persist_config();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("onboard-lang-es")
                        .outline()
                        .xsmall()
                        .selected(is_es)
                        .label("Español")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.locale = UiLocale::Spanish;
                            this.active_catalog = this.locale.catalog();
                            this.config.general.locale = LocalePreference::Es;
                            this.persist_config();
                            cx.notify();
                        })),
                ),
            cx,
        )
        .into_any_element()
    }

    fn render_onboarding_theme_mode_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_dark = cx.theme().mode.is_dark();
        render_zed_setting_row(
            "onboard-theme-mode",
            self.tr(keys::ONBOARDING_THEME_MODE_LABEL),
            self.tr(keys::ONBOARDING_THEME_MODE_DESC),
            self.config.general.theme != ThemePreference::Dark
                || self.config.general.theme_name.is_some(),
            Some(Box::new(cx.listener(|this, _, window, cx| {
                this.select_theme(None, window, cx);
            }))),
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new("onboard-theme-dark")
                        .outline()
                        .xsmall()
                        .selected(is_dark)
                        .label(self.tr(keys::ONBOARDING_THEME_DARK))
                        .on_click(cx.listener(|this, ev, window, cx| {
                            if !cx.theme().mode.is_dark() {
                                this.toggle_theme(ev, window, cx);
                            }
                        })),
                )
                .child(
                    Button::new("onboard-theme-light")
                        .outline()
                        .xsmall()
                        .selected(!is_dark)
                        .label(self.tr(keys::ONBOARDING_THEME_LIGHT))
                        .on_click(cx.listener(|this, ev, window, cx| {
                            if cx.theme().mode.is_dark() {
                                this.toggle_theme(ev, window, cx);
                            }
                        })),
                ),
            cx,
        )
        .into_any_element()
    }
}
