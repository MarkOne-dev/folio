use crate::extensions::syntax_theme::apply_folio_highlight_theme;
use crate::shell::settings::views::SettingsCategory;
use crate::shell::FolioShell;
use folio_settings::config::FolioConfig;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::setting::{
    SelectIndex, SettingPage, Settings,
};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, Theme, ThemeMode};
use gpui_kit::{FontWeight, IntoElement, ParentElement as _, Styled as _, div, px};


mod editor_preview;
mod general_appearance;
mod tools_agent;

impl FolioShell {
    pub(super) fn settings_category_index(&self) -> usize {
        match self.settings_category {
            SettingsCategory::General => 0,
            SettingsCategory::Appearance => 1,
            SettingsCategory::Editor => 2,
            SettingsCategory::Preview => 3,
            SettingsCategory::Analyzer => 4,
            SettingsCategory::Languages => 6,
            SettingsCategory::Git => 7,
            SettingsCategory::Terminal => 8,
            SettingsCategory::Agent => 9,
            SettingsCategory::Skills => 10,
            SettingsCategory::Keybindings => 11,
        }
    }

    fn build_settings_pages(&self, cx: &mut gpui_kit::Context<Self>) -> Vec<SettingPage> {
        let (general_page, appearance_page) = self.build_general_and_appearance_pages(cx);
        let (editor_page, preview_page, analyzer_page, engines_page, lsp_page) =
            self.build_editor_and_preview_pages(cx);
        let (git_page, terminal_page, agent_page, skills_page, keybindings_page) =
            self.build_tools_and_agent_pages(cx);

        vec![
            general_page,
            appearance_page,
            editor_page,
            preview_page,
            analyzer_page,
            engines_page,
            lsp_page,
            git_page,
            terminal_page,
            agent_page,
            skills_page,
            keybindings_page,
        ]
    }

    pub(crate) fn render_settings_view(
        &self,
        cx: &mut gpui_kit::Context<Self>,
    ) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::SETTINGS_TITLE));
        let pages = self.build_settings_pages(cx);
        let default_index = SelectIndex {
            page_ix: self.settings_category_index(),
            group_ix: None,
        };

        div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .v_flex()
            .bg(cx.theme().background)
            .child(
                div()
                    .w_full()
                    .h(px(40.0))
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().primary.opacity(0.14))
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().primary)
                                    .child("User"),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("settings-edit-toml")
                                    .outline()
                                    .xsmall()
                                    .label("Edit in settings.toml")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Ok(path) = FolioConfig::default_path() {
                                            this.settings_open = false;
                                            this.open_document_path(&path, window, cx);
                                        }
                                    })),
                            )
                            .child(
                                Button::new("settings-reset-defaults")
                                    .ghost()
                                    .xsmall()
                                    .icon(LucideIcon::RefreshCw)
                                    .label("Reset defaults")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.config = FolioConfig::default();
                                        let mode = cx.theme().mode;
                                        Theme::change(mode, Some(window), cx);
                                        apply_folio_highlight_theme(cx, mode == ThemeMode::Dark);
                                        this.apply_ui_typography_to_theme(cx);
                                        window.set_rem_size(px(f32::from(
                                            this.config.general.ui_font_size_px,
                                        )));
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("settings-close-button")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(Self::close_settings)),
                            ),
                    ),
            )
            .child(
                div().flex_1().min_h_0().w_full().overflow_hidden().child(
                    Settings::new("folio-settings")
                        .pages(pages)
                        .default_selected_index(default_index)
                        .sidebar_width(px(230.0)),
                ),
            )
    }
}
