//! Onboarding Step 4: Configuration summary and quick-start project actions.

use crate::shell::settings::views::render_zed_section_header;
use crate::shell::{FolioShell, UiLocale};
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, ThemeMode};
use gpui_kit::gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

impl FolioShell {
    pub(super) fn render_onboarding_step_start(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .v_flex()
            .gap_4()
            .child(render_zed_section_header(
                &self.tr(keys::ONBOARDING_SECTION_READY),
                cx,
            ))
            .child(self.render_onboarding_summary_bar(cx))
            .child(
                div()
                    .w_full()
                    .p_3()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary.opacity(0.25))
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(LucideIcon::ShieldAlert).xsmall())
                    .child(if self.locale == UiLocale::Spanish {
                        "Seguridad por defecto: los proyectos nuevos se abren en Restricted Mode hasta que confíes en la carpeta."
                    } else {
                        "Secure by default: new projects open in Restricted Mode until you trust the folder."
                    }),
            )
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .gap_4()
                    .child(Self::render_onboarding_action_card(
                        "onboard-start-new-project",
                        LucideIcon::FilePlus,
                        self.tr(keys::ONBOARDING_NEW_PROJECT_TITLE),
                        self.tr(keys::ONBOARDING_NEW_PROJECT_DESC),
                        cx.listener(|this, ev, window, cx| {
                            this.complete_onboarding(window, cx);
                            this.open_new_project_modal(ev, window, cx);
                        }),
                        cx,
                    ))
                    .child(Self::render_onboarding_action_card(
                        "onboard-start-open-folder",
                        LucideIcon::FolderOpen,
                        self.tr(keys::ONBOARDING_OPEN_FOLDER_TITLE),
                        self.tr(keys::ONBOARDING_OPEN_FOLDER_DESC),
                        cx.listener(|this, ev, window, cx| {
                            this.complete_onboarding(window, cx);
                            this.prompt_open_folder(ev, window, cx);
                        }),
                        cx,
                    )),
            )
            .into_any_element()
    }

    fn render_onboarding_summary_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let installed_engines = self
            .engine_catalog
            .iter()
            .filter(|p| {
                self.engine_resolved_cache
                    .get(&p.id)
                    .is_some_and(Option::is_some)
            })
            .count();
        let installed_acps = self.agent_panel.installed_acp_ids.len();
        let installed_lsps = self.installed_lsp_names.len();
        let installed_skills = self.agent_panel.skills.len();
        let theme_name = self
            .config
            .general
            .theme_name
            .as_deref()
            .unwrap_or_else(|| {
                if cx.theme().mode == ThemeMode::Dark {
                    "Default Dark"
                } else {
                    "Default Light"
                }
            });
        let lang_name = if self.locale == UiLocale::Spanish {
            "Español"
        } else {
            "English"
        };

        div()
            .w_full()
            .p_4()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.35))
            .h_flex()
            .flex_wrap()
            .gap_6()
            .child(Self::render_summary_stat(
                self.tr(keys::ONBOARDING_STAT_LANGUAGE),
                lang_name.into(),
                cx,
            ))
            .child(Self::render_summary_stat(
                self.tr(keys::ONBOARDING_STAT_THEME),
                theme_name.to_owned().into(),
                cx,
            ))
            .child(Self::render_summary_stat(
                self.tr(keys::ONBOARDING_STAT_ENGINES),
                installed_engines.to_string().into(),
                cx,
            ))
            .child(Self::render_summary_stat(
                self.tr(keys::ONBOARDING_STAT_ACP),
                installed_acps.to_string().into(),
                cx,
            ))
            .child(Self::render_summary_stat(
                "LSP".into(),
                installed_lsps.to_string().into(),
                cx,
            ))
            .child(Self::render_summary_stat(
                "Skills".into(),
                installed_skills.to_string().into(),
                cx,
            ))
            .into_any_element()
    }

    fn render_onboarding_action_card(
        id: &'static str,
        icon: LucideIcon,
        title: SharedString,
        subtitle: SharedString,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(id)
            .flex_1()
            .p_5()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.45))
            .cursor_pointer()
            .hover(|s| {
                s.border_color(cx.theme().primary.opacity(0.75))
                    .bg(cx.theme().accent.opacity(0.35))
            })
            .v_flex()
            .gap_2()
            .child(Icon::new(icon).small().text_color(cx.theme().primary))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(title),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(subtitle),
            )
            .on_click(on_click)
            .into_any_element()
    }

    fn render_summary_stat(
        label: SharedString,
        value: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .v_flex()
            .gap_0p5()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(label),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(value),
            )
            .into_any_element()
    }
}
