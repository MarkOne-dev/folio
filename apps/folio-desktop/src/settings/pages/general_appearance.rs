use crate::extensions::syntax_theme::apply_folio_highlight_theme;
use crate::shell::settings::views::SettingsCategory;
use crate::shell::FolioShell;
use crate::shell::settings::{UiLocale, bind_dropdown_ctx, bind_number, bind_switch, custom_item};
use folio_authoring::typst::available_font_families;
use folio_settings::config::{
    LocalePreference,
    ThemePreference,
};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::component::setting::{
    NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage,
};
use gpui_kit::component::{Icon, Theme, ThemeMode};
use gpui_kit::{IntoElement, SharedString};


fn font_options(default_label: &str, families: &[String]) -> Vec<(SharedString, SharedString)> {
    let mut opts = vec![(
        SharedString::from(""),
        SharedString::from(default_label.to_owned()),
    )];
    for fam in families {
        let s = SharedString::from(fam.clone());
        opts.push((s.clone(), s));
    }
    opts
}


impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(super) fn build_general_and_appearance_pages(&self, cx: &mut gpui_kit::Context<Self>) -> (SettingPage, SettingPage) {
        let shell = cx.entity();
        let fonts = available_font_families();
        let default_font_label = self
            .t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION))
            .to_string();
        let std_font_opts = font_options(&default_font_label, fonts);
        let agent_font_opts = font_options("Inherits UI Font", fonts);
        let preview_code_font_opts = font_options("Inherits Buffer Font", fonts);
        let _term_font_opts = font_options("System Mono", fonts);

        let weight_opts_300_700: Vec<(SharedString, SharedString)> =
            ["300", "400", "500", "600", "700"]
                .into_iter()
                .map(|w| (SharedString::from(w), SharedString::from(w)))
                .collect();
        let _weight_opts_100_900: Vec<(SharedString, SharedString)> = (1..=9)
            .map(|i| {
                let s: SharedString = format!("{}", i * 100).into();
                (s.clone(), s)
            })
            .collect();

        let _shell_opts = {
            let mut opts = vec![(
                SharedString::from(""),
                SharedString::from("System ($SHELL)"),
            )];
            for candidate in folio_terminal::infrastructure::available_shells() {
                let s = SharedString::from(candidate);
                opts.push((s.clone(), s));
            }
            opts
        };

        let s_theme_r = shell.clone();
        let s_theme_w = shell.clone();

        let general_page =
            SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_GENERAL)))
                .icon(Icon::new(SettingsCategory::General.icon()))
                .group(
                    SettingGroup::new()
                        .title("Startup & Language")
                        .description(
                            "Interface language, theme mode, and workspace restore behavior",
                        )
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SHELL_ACTION_SWITCH_LOCALE)),
                                bind_dropdown_ctx(
                                    &shell,
                                    vec![
                                        (SharedString::from("en"), SharedString::from("English")),
                                        (SharedString::from("es"), SharedString::from("Español")),
                                    ],
                                    false,
                                    |this| {
                                        if this.locale == UiLocale::Spanish {
                                            "es".into()
                                        } else {
                                            "en".into()
                                        }
                                    },
                                    |this, val, _| {
                                        this.locale = if val.as_ref() == "es" {
                                            UiLocale::Spanish
                                        } else {
                                            UiLocale::English
                                        };
                                        this.active_catalog = this.locale.catalog();
                                        this.config.general.locale = match this.locale {
                                            UiLocale::English => LocalePreference::En,
                                            UiLocale::Spanish => LocalePreference::Es,
                                        };
                                    },
                                )
                                .default_value("en"),
                            )
                            .keywords(["language", "locale", "idioma", "english", "spanish"]),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SHELL_ACTION_TOGGLE_THEME)),
                                SettingField::dropdown(
                                    vec![
                                        (SharedString::from("dark"), SharedString::from("Dark")),
                                        (SharedString::from("light"), SharedString::from("Light")),
                                    ],
                                    move |cx| {
                                        if s_theme_r.read(cx).config.general.theme
                                            == ThemePreference::Light
                                        {
                                            "light".into()
                                        } else {
                                            "dark".into()
                                        }
                                    },
                                    move |val, cx| {
                                        let want_dark = val.as_ref() != "light";
                                        let mode = if want_dark {
                                            ThemeMode::Dark
                                        } else {
                                            ThemeMode::Light
                                        };
                                        Theme::change(mode, None, cx);
                                        apply_folio_highlight_theme(cx, want_dark);
                                        s_theme_w.update(cx, |this, cx| {
                                            this.config.general.theme = if want_dark {
                                                ThemePreference::Dark
                                            } else {
                                                ThemePreference::Light
                                            };
                                            this.config.general.theme_name = None;
                                            this.reload_active_icon_theme_for_appearance(cx);
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value("dark"),
                            )
                            .keywords(["theme", "dark", "light", "mode"]),
                            SettingItem::new(
                                "Restore last workspace on launch",
                                bind_switch(
                                    &shell,
                                    |this| this.config.general.restore_last_workspace,
                                    |this, checked, _| {
                                        this.config.general.restore_last_workspace = checked;
                                    },
                                )
                                .default_value(true),
                            )
                            .description("Automatically reopen the last folder when Folio starts.")
                            .keywords([
                                "workspace",
                                "startup",
                                "restore",
                            ]),
                            SettingItem::new(
                                "Check for updates automatically",
                                bind_switch(
                                    &shell,
                                    |this| this.config.general.auto_update_enabled,
                                    |this, checked, _| {
                                        this.config.general.auto_update_enabled = checked;
                                    },
                                )
                                .default_value(true),
                            )
                            .description("Automatically check GitHub Releases for newer Folio versions.")
                            .keywords([
                                "update",
                                "updates",
                                "release",
                                "version",
                            ]),
                        ]),
                );

        let appearance_page = SettingPage::new("Appearance")
            .icon(Icon::new(SettingsCategory::Appearance.icon()))
            .default_open(true)
            .groups([
                SettingGroup::new().title("Theme").item(
                    custom_item(&shell, |this, cx| {
                        this.render_appearance_settings(cx).into_any_element()
                    })
                    .keywords(["theme", "dark", "light", "color", "palette"]),
                ),
                SettingGroup::new().title("Icon Themes").item(
                    custom_item(&shell, |this, cx| {
                        this.render_icon_themes_settings(cx).into_any_element()
                    })
                    .keywords([
                        "icon",
                        "icons",
                        "catppuccin",
                        "vscode",
                        "material",
                    ]),
                ),
                SettingGroup::new()
                    .title("Buffer Font")
                    .description("Typography for the code and document editor.")
                    .items([
                        SettingItem::new(
                            "Font Family",
                            bind_dropdown_ctx(
                                &shell,
                                std_font_opts.clone(),
                                true,
                                |this| {
                                    this.config
                                        .editor
                                        .font_family
                                        .clone()
                                        .unwrap_or_default()
                                        .into()
                                },
                                |this, val, _| {
                                    this.config.editor.font_family =
                                        (!val.is_empty()).then(|| val.to_string());
                                },
                            )
                            .default_value(""),
                        )
                        .keywords(["buffer", "editor", "font", "family"]),
                        SettingItem::new(
                            "Font Size",
                            bind_number(
                                &shell,
                                NumberFieldOptions {
                                    min: 11.0,
                                    max: 24.0,
                                    step: 1.0,
                                },
                                |this| f64::from(this.config.editor.font_size_px),
                                |this, val| {
                                    #[expect(
                                        clippy::cast_possible_truncation,
                                        clippy::cast_sign_loss
                                    )]
                                    {
                                        this.config.editor.font_size_px =
                                            (val.round() as u16).clamp(11, 24);
                                    }
                                },
                            )
                            .default_value(14.0),
                        )
                        .keywords(["buffer", "editor", "font", "size"]),
                        SettingItem::new(
                            "Font Weight",
                            bind_dropdown_ctx(
                                &shell,
                                weight_opts_300_700,
                                false,
                                |this| format!("{}", this.config.editor.font_weight).into(),
                                |this, val, _| {
                                    if let Ok(w) = val.parse::<u16>() {
                                        this.config.editor.font_weight = w.clamp(300, 700);
                                    }
                                },
                            )
                            .default_value("400"),
                        )
                        .keywords(["buffer", "editor", "font", "weight"]),
                    ]),
                SettingGroup::new()
                    .title("UI Font")
                    .description("Typography and scaling for menus, sidebars, and panels.")
                    .items([
                        SettingItem::new(
                            "Font Family",
                            bind_dropdown_ctx(
                                &shell,
                                std_font_opts.clone(),
                                true,
                                |this| {
                                    this.config
                                        .general
                                        .ui_font_family
                                        .clone()
                                        .unwrap_or_default()
                                        .into()
                                },
                                |this, val, cx| {
                                    this.config.general.ui_font_family =
                                        (!val.is_empty()).then(|| val.to_string());
                                    this.apply_ui_typography_to_theme(cx);
                                },
                            )
                            .default_value(""),
                        )
                        .keywords(["ui", "interface", "font", "family"]),
                        SettingItem::new(
                            "Font Size",
                            bind_number(
                                &shell,
                                NumberFieldOptions {
                                    min: 11.0,
                                    max: 24.0,
                                    step: 1.0,
                                },
                                |this| f64::from(this.config.general.ui_font_size_px),
                                |this, val| {
                                    #[expect(
                                        clippy::cast_possible_truncation,
                                        clippy::cast_sign_loss
                                    )]
                                    {
                                        this.config.general.ui_font_size_px =
                                            (val.round() as u16).clamp(11, 24);
                                    }
                                },
                            )
                            .default_value(14.0),
                        )
                        .description("Scales UI rem units across the window.")
                        .keywords([
                            "ui",
                            "interface",
                            "font",
                            "size",
                            "rem",
                        ]),
                    ]),
                SettingGroup::new()
                    .title("Agent Panel Font")
                    .description("Typography for the AI Agent panel.")
                    .items([
                        SettingItem::new(
                            "Font Family",
                            bind_dropdown_ctx(
                                &shell,
                                agent_font_opts,
                                true,
                                |this| {
                                    this.config
                                        .agent
                                        .ui_font_family
                                        .clone()
                                        .unwrap_or_default()
                                        .into()
                                },
                                |this, val, _| {
                                    this.config.agent.ui_font_family =
                                        (!val.is_empty()).then(|| val.to_string());
                                },
                            )
                            .default_value(""),
                        )
                        .keywords(["agent", "font", "family"]),
                        SettingItem::new(
                            "Font Size",
                            bind_number(
                                &shell,
                                NumberFieldOptions {
                                    min: 10.0,
                                    max: 24.0,
                                    step: 1.0,
                                },
                                |this| {
                                    f64::from(
                                        this.config
                                            .agent
                                            .ui_font_size_px
                                            .unwrap_or(this.config.general.ui_font_size_px),
                                    )
                                },
                                |this, val| {
                                    #[expect(
                                        clippy::cast_possible_truncation,
                                        clippy::cast_sign_loss
                                    )]
                                    {
                                        this.config.agent.ui_font_size_px =
                                            Some((val.round() as u16).clamp(10, 24));
                                    }
                                },
                            )
                            .default_value(14.0),
                        )
                        .keywords(["agent", "font", "size"]),
                    ]),
                SettingGroup::new()
                    .title("Markdown Preview Font")
                    .description("Typography for rendered Markdown preview prose and code blocks.")
                    .items([
                        SettingItem::new(
                            "Font Family",
                            bind_dropdown_ctx(
                                &shell,
                                std_font_opts,
                                true,
                                |this| {
                                    this.config
                                        .preview
                                        .font_family
                                        .clone()
                                        .unwrap_or_default()
                                        .into()
                                },
                                |this, val, _| {
                                    this.config.preview.font_family =
                                        (!val.is_empty()).then(|| val.to_string());
                                },
                            )
                            .default_value(""),
                        )
                        .keywords(["preview", "markdown", "font", "family"]),
                        SettingItem::new(
                            "Code Font Family",
                            bind_dropdown_ctx(
                                &shell,
                                preview_code_font_opts,
                                true,
                                |this| {
                                    this.config
                                        .preview
                                        .code_font_family
                                        .clone()
                                        .unwrap_or_default()
                                        .into()
                                },
                                |this, val, _| {
                                    this.config.preview.code_font_family =
                                        (!val.is_empty()).then(|| val.to_string());
                                },
                            )
                            .default_value(""),
                        )
                        .keywords(["preview", "code", "font", "family"]),
                        SettingItem::new(
                            "Font Size",
                            bind_number(
                                &shell,
                                NumberFieldOptions {
                                    min: 11.0,
                                    max: 24.0,
                                    step: 1.0,
                                },
                                |this| f64::from(this.config.preview.font_size_px),
                                |this, val| {
                                    #[expect(
                                        clippy::cast_possible_truncation,
                                        clippy::cast_sign_loss
                                    )]
                                    {
                                        this.config.preview.font_size_px =
                                            (val.round() as u16).clamp(11, 24);
                                    }
                                },
                            )
                            .default_value(14.0),
                        )
                        .keywords(["preview", "markdown", "font", "size"]),
                    ]),
                SettingGroup::new()
                    .title("Font Directory (Fontsource)")
                    .description("Browse, preview live, and install open-source fonts to ~/.folio/fonts for Typst and the editor.")
                    .item(
                        custom_item(&shell, |this, cx| {
                            this.render_font_directory_section(cx).into_any_element()
                        })
                        .keywords([
                            "font",
                            "fonts",
                            "fontsource",
                            "install",
                            "typst",
                            "typography",
                        ]),
                    ),
            ]);

        (general_page, appearance_page)
    }
}
