use super::super::{
    AutoSaveMode, DiffMode, FolioConfig, FolioShell, LocalePreference, LocalizedMessage,
    PreviewModePreference, SettingsCategory, ThemeMode, ThemePreference, UiLocale,
    apply_folio_highlight_theme, available_font_families, keys,
};
use folio_settings::config::DiffModePreference;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::setting::{
    NumberFieldOptions, SelectIndex, SettingField, SettingGroup, SettingItem, SettingPage, Settings,
};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, Theme};
use gpui_kit::{FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div, px};

use super::{bind_dropdown_ctx, bind_number, bind_switch, custom_item};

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
    pub(super) fn settings_category_index(&self) -> usize {
        match self.settings_category {
            SettingsCategory::General => 0,
            SettingsCategory::Appearance => 1,
            SettingsCategory::Editor => 2,
            SettingsCategory::Preview => 3,
            SettingsCategory::Analyzer => 4,
            SettingsCategory::Languages => 5,
            SettingsCategory::Git => 6,
            SettingsCategory::Terminal => 7,
            SettingsCategory::Agent => 8,
            SettingsCategory::Keybindings => 9,
        }
    }

    #[expect(clippy::too_many_lines)]
    fn build_settings_pages(&self, cx: &mut gpui_kit::Context<Self>) -> Vec<SettingPage> {
        let shell = cx.entity();
        let fonts = available_font_families();
        let default_font_label = self
            .t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION))
            .to_string();
        let std_font_opts = font_options(&default_font_label, fonts);
        let agent_font_opts = font_options("Inherits UI Font", fonts);
        let preview_code_font_opts = font_options("Inherits Buffer Font", fonts);
        let term_font_opts = font_options("System Mono", fonts);

        let weight_opts_300_700: Vec<(SharedString, SharedString)> =
            ["300", "400", "500", "600", "700"]
                .into_iter()
                .map(|w| (SharedString::from(w), SharedString::from(w)))
                .collect();
        let weight_opts_100_900: Vec<(SharedString, SharedString)> = (1..=9)
            .map(|i| {
                let s: SharedString = format!("{}", i * 100).into();
                (s.clone(), s)
            })
            .collect();

        let shell_opts = {
            let mut opts = vec![(
                SharedString::from(""),
                SharedString::from("System ($SHELL)"),
            )];
            for candidate in ["/bin/bash", "/bin/zsh", "/usr/bin/fish", "/bin/sh"] {
                if std::path::Path::new(candidate).exists() {
                    let s = SharedString::from(candidate);
                    opts.push((s.clone(), s));
                }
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
            ]);

        let editor_page =
            SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_EDITOR)))
                .icon(Icon::new(SettingsCategory::Editor.icon()))
                .groups([
                    SettingGroup::new()
                        .title("Typography & Display")
                        .description("Editor wrapping, line numbers, and indentation")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_EDITOR_SOFT_WRAP)),
                                bind_switch(
                                    &shell,
                                    |this| this.config.editor.soft_wrap,
                                    |this, checked, _| this.config.editor.soft_wrap = checked,
                                )
                                .default_value(true),
                            )
                            .keywords(["wrap", "soft wrap"]),
                            SettingItem::new(
                                "Show line numbers",
                                bind_switch(
                                    &shell,
                                    |this| this.config.editor.show_line_numbers,
                                    |this, checked, _| {
                                        this.config.editor.show_line_numbers = checked;
                                    },
                                )
                                .default_value(true),
                            )
                            .keywords(["line numbers", "gutter"]),
                            SettingItem::new(
                                "Tab size",
                                bind_dropdown_ctx(
                                    &shell,
                                    vec![
                                        (SharedString::from("2"), SharedString::from("2 spaces")),
                                        (SharedString::from("4"), SharedString::from("4 spaces")),
                                        (SharedString::from("8"), SharedString::from("8 spaces")),
                                    ],
                                    false,
                                    |this| format!("{}", this.config.editor.tab_size).into(),
                                    |this, val, _| {
                                        if let Ok(t) = val.parse::<u8>() {
                                            this.config.editor.tab_size = t;
                                        }
                                    },
                                )
                                .default_value("4"),
                            )
                            .keywords(["tab", "indent", "spaces"]),
                        ]),
                    SettingGroup::new()
                        .title("Auto Save")
                        .description("Automatically persist modified buffers")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_EDITOR_AUTO_SAVE)),
                                bind_dropdown_ctx(
                                    &shell,
                                    vec![
                                        (SharedString::from("off"), SharedString::from("Off")),
                                        (
                                            SharedString::from("delay"),
                                            SharedString::from("After Delay"),
                                        ),
                                        (
                                            SharedString::from("focus"),
                                            SharedString::from("On Focus Change"),
                                        ),
                                        (
                                            SharedString::from("window"),
                                            SharedString::from("On Window Change"),
                                        ),
                                    ],
                                    false,
                                    |this| match this.config.editor.effective_auto_save_mode() {
                                        AutoSaveMode::Off => "off".into(),
                                        AutoSaveMode::AfterDelay => "delay".into(),
                                        AutoSaveMode::OnFocusChange => "focus".into(),
                                        AutoSaveMode::OnWindowChange => "window".into(),
                                    },
                                    |this, val, _| {
                                        this.config.editor.auto_save_mode = match val.as_ref() {
                                            "delay" => AutoSaveMode::AfterDelay,
                                            "focus" => AutoSaveMode::OnFocusChange,
                                            "window" => AutoSaveMode::OnWindowChange,
                                            _ => AutoSaveMode::Off,
                                        };
                                    },
                                )
                                .default_value("off"),
                            )
                            .keywords(["auto save", "save"]),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_EDITOR_AUTO_SAVE_DELAY,
                                )),
                                bind_number(
                                    &shell,
                                    NumberFieldOptions {
                                        min: 250.0,
                                        max: 10_000.0,
                                        step: 250.0,
                                    },
                                    |this| f64::from(this.config.editor.auto_save_delay_ms),
                                    |this, val| {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            clippy::cast_sign_loss
                                        )]
                                        {
                                            this.config.editor.auto_save_delay_ms =
                                                (val.round() as u32).clamp(250, 10_000);
                                        }
                                    },
                                )
                                .default_value(1000.0),
                            )
                            .keywords(["auto save", "delay", "ms"]),
                        ]),
                ]);

        let preview_page =
            SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_PREVIEW)))
                .icon(Icon::new(SettingsCategory::Preview.icon()))
                .groups([
                    SettingGroup::new()
                        .title("Behavior & Compilation")
                        .description("Preview pane placement, live compilation, and scroll sync")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_MODE)),
                                bind_dropdown_ctx(
                                    &shell,
                                    vec![
                                        (
                                            SharedString::from("follow"),
                                            self.t(&LocalizedMessage::new(
                                                keys::SETTINGS_PREVIEW_MODE_FOLLOW_FOCUS,
                                            )),
                                        ),
                                        (
                                            SharedString::from("tabs"),
                                            self.t(&LocalizedMessage::new(
                                                keys::SETTINGS_PREVIEW_MODE_INDEPENDENT_TABS,
                                            )),
                                        ),
                                    ],
                                    false,
                                    |this| {
                                        if this.config.preview.mode
                                            == PreviewModePreference::FollowFocus
                                        {
                                            "follow".into()
                                        } else {
                                            "tabs".into()
                                        }
                                    },
                                    |this, val, _| {
                                        this.config.preview.mode = if val.as_ref() == "tabs" {
                                            PreviewModePreference::IndependentTabs
                                        } else {
                                            PreviewModePreference::FollowFocus
                                        };
                                        if this.config.preview.mode
                                            == PreviewModePreference::FollowFocus
                                        {
                                            this.pane_tree.remove_preview_tabs();
                                        }
                                    },
                                )
                                .default_value("follow"),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_OPEN_DEFAULT)),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.open_by_default,
                                    |this, checked, _| {
                                        this.config.preview.open_by_default = checked;
                                        this.preview_open = checked;
                                    },
                                ),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_AUTO_COMPILE)),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.auto_compile,
                                    |this, checked, _| this.config.preview.auto_compile = checked,
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_DEBOUNCE)),
                                bind_number(
                                    &shell,
                                    NumberFieldOptions {
                                        min: 25.0,
                                        max: 1000.0,
                                        step: 25.0,
                                    },
                                    |this| f64::from(this.config.preview.debounce_ms),
                                    |this, val| {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            clippy::cast_sign_loss
                                        )]
                                        {
                                            this.config.preview.debounce_ms =
                                                (val.round() as u32).clamp(25, 1000);
                                        }
                                    },
                                )
                                .default_value(200.0),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_SYNC_SCROLL)),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.sync_scroll,
                                    |this, checked, _| this.config.preview.sync_scroll = checked,
                                )
                                .default_value(true),
                            ),
                        ]),
                    SettingGroup::new()
                        .title("Content & Typography")
                        .description("Markdown & Typst rendering options")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_TYPST_BLOCKS)),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.render_typst_blocks,
                                    |this, checked, cx| {
                                        this.config.preview.render_typst_blocks = checked;
                                        this.refresh_preview_for_active(cx);
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_HTML_BLOCKS)),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.render_html_blocks,
                                    |this, checked, _| {
                                        this.config.preview.render_html_blocks = checked;
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_PREVIEW_REMOTE_IMAGES,
                                )),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.fetch_remote_images,
                                    |this, checked, _| {
                                        this.config.preview.fetch_remote_images = checked;
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_PREVIEW_STRIP_PANDOC_ATTRS,
                                )),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.strip_pandoc_image_attrs,
                                    |this, checked, _| {
                                        this.config.preview.strip_pandoc_image_attrs = checked;
                                    },
                                )
                                .default_value(true),
                            ),
                        ]),
                ]);

        let analyzer_page =
            SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_ANALYZER)))
                .icon(Icon::new(SettingsCategory::Analyzer.icon()))
                .group(
                    SettingGroup::new()
                        .title("Cross-Document Analyzer")
                        .description("Toggle real-time diagnostic rules across your workspace")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_ANALYZER_BROKEN_LINK)),
                                bind_switch(
                                    &shell,
                                    |this| this.config.analyzer.broken_link_rule,
                                    |this, checked, cx| {
                                        this.config.analyzer.broken_link_rule = checked;
                                        this.refresh_preview_for_active(cx);
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_ANALYZER_MISSING_ASSET,
                                )),
                                bind_switch(
                                    &shell,
                                    |this| this.config.analyzer.missing_asset_rule,
                                    |this, checked, cx| {
                                        this.config.analyzer.missing_asset_rule = checked;
                                        this.refresh_preview_for_active(cx);
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_ANALYZER_FORMAT_MISMATCH,
                                )),
                                bind_switch(
                                    &shell,
                                    |this| this.config.analyzer.format_mismatch_rule,
                                    |this, checked, cx| {
                                        this.config.analyzer.format_mismatch_rule = checked;
                                        this.refresh_preview_for_active(cx);
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_ANALYZER_UNCLOSED_BLOCK,
                                )),
                                bind_switch(
                                    &shell,
                                    |this| this.config.analyzer.unclosed_block_rule,
                                    |this, checked, cx| {
                                        this.config.analyzer.unclosed_block_rule = checked;
                                        this.refresh_preview_for_active(cx);
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_ANALYZER_NON_PORTABLE_PATH,
                                )),
                                bind_switch(
                                    &shell,
                                    |this| this.config.analyzer.non_portable_path_rule,
                                    |this, checked, cx| {
                                        this.config.analyzer.non_portable_path_rule = checked;
                                        this.refresh_preview_for_active(cx);
                                    },
                                )
                                .default_value(true),
                            ),
                        ]),
                );

        let languages_page = SettingPage::new("Languages & LSP")
            .icon(Icon::new(SettingsCategory::Languages.icon()))
            .group(
                SettingGroup::new().item(
                    custom_item(&shell, |this, cx| {
                        this.render_languages_lsp_settings(cx).into_any_element()
                    })
                    .keywords(["lsp", "language", "server", "tinymist", "typst", "rust"]),
                ),
            );

        let git_page = SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_GIT)))
            .icon(Icon::new(SettingsCategory::Git.icon()))
            .group(
                SettingGroup::new()
                    .title("Repository & Diffs")
                    .description("Status badges, background refresh, avatars, and diff layout")
                    .items([
                        SettingItem::new(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_TREE_BADGES)),
                            bind_switch(
                                &shell,
                                |this| this.config.git.show_tree_badges,
                                |this, checked, _| this.config.git.show_tree_badges = checked,
                            )
                            .default_value(true),
                        ),
                        SettingItem::new(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_AUTO_REFRESH)),
                            bind_switch(
                                &shell,
                                |this| this.config.git.auto_refresh_on_save,
                                |this, checked, _| this.config.git.auto_refresh_on_save = checked,
                            )
                            .default_value(true),
                        ),
                        SettingItem::new(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_REMOTE_AVATARS)),
                            bind_switch(
                                &shell,
                                |this| this.config.git.fetch_remote_avatars,
                                |this, checked, _| this.config.git.fetch_remote_avatars = checked,
                            )
                            .default_value(true),
                        ),
                        SettingItem::new(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_DEFAULT_DIFF_MODE)),
                            bind_dropdown_ctx(
                                &shell,
                                vec![
                                    (
                                        SharedString::from("unified"),
                                        self.t(&LocalizedMessage::new(keys::GIT_DIFF_MODE_UNIFIED)),
                                    ),
                                    (
                                        SharedString::from("split"),
                                        self.t(&LocalizedMessage::new(keys::GIT_DIFF_MODE_SPLIT)),
                                    ),
                                ],
                                false,
                                |this| {
                                    if this.config.git.default_diff_mode
                                        == DiffModePreference::Unified
                                    {
                                        "unified".into()
                                    } else {
                                        "split".into()
                                    }
                                },
                                |this, val, cx| {
                                    let unified = val.as_ref() != "split";
                                    this.config.git.default_diff_mode = if unified {
                                        DiffModePreference::Unified
                                    } else {
                                        DiffModePreference::Split
                                    };
                                    this.diff_state.update(cx, |s, cx| {
                                        s.set_mode(
                                            if unified {
                                                DiffMode::Unified
                                            } else {
                                                DiffMode::Split
                                            },
                                            cx,
                                        );
                                    });
                                },
                            )
                            .default_value("unified"),
                        ),
                        SettingItem::new(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_LARGE_PATCH_LIMIT)),
                            bind_number(
                                &shell,
                                NumberFieldOptions {
                                    min: 128.0,
                                    max: 2048.0,
                                    step: 128.0,
                                },
                                |this| f64::from(this.config.git.large_patch_limit_kb),
                                |this, val| {
                                    #[expect(
                                        clippy::cast_possible_truncation,
                                        clippy::cast_sign_loss
                                    )]
                                    {
                                        this.config.git.large_patch_limit_kb =
                                            (val.round() as u32).clamp(128, 2048);
                                    }
                                },
                            )
                            .default_value(512.0),
                        ),
                    ]),
            );

        let terminal_page =
            SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_TERMINAL)))
                .icon(Icon::new(SettingsCategory::Terminal.icon()))
                .group(
                    SettingGroup::new()
                        .title("Terminal & Scrollback")
                        .description("Shell executable, typography, and output retention limits")
                        .items([
                            SettingItem::new(
                                "Default shell",
                                bind_dropdown_ctx(
                                    &shell,
                                    shell_opts,
                                    false,
                                    |this| {
                                        this.config
                                            .terminal
                                            .default_shell
                                            .clone()
                                            .unwrap_or_default()
                                            .into()
                                    },
                                    |this, val, _| {
                                        this.config.terminal.default_shell =
                                            (!val.is_empty()).then(|| val.to_string());
                                    },
                                )
                                .default_value(""),
                            )
                            .keywords(["shell", "bash", "zsh", "fish", "terminal"]),
                            SettingItem::new(
                                "Font family",
                                bind_dropdown_ctx(
                                    &shell,
                                    term_font_opts,
                                    true,
                                    |this| {
                                        this.config
                                            .terminal
                                            .font_family
                                            .clone()
                                            .unwrap_or_default()
                                            .into()
                                    },
                                    |this, val, _| {
                                        this.config.terminal.font_family =
                                            (!val.is_empty()).then(|| val.to_string());
                                    },
                                )
                                .default_value(""),
                            )
                            .keywords(["terminal", "font", "family"]),
                            SettingItem::new(
                                "Font weight",
                                bind_dropdown_ctx(
                                    &shell,
                                    weight_opts_100_900,
                                    false,
                                    |this| format!("{}", this.config.terminal.font_weight).into(),
                                    |this, val, _| {
                                        if let Ok(w) = val.parse::<u16>() {
                                            this.config.terminal.font_weight = w.clamp(100, 900);
                                        }
                                    },
                                )
                                .default_value("400"),
                            ),
                            SettingItem::new(
                                "Font size",
                                bind_number(
                                    &shell,
                                    NumberFieldOptions {
                                        min: 10.0,
                                        max: 22.0,
                                        step: 1.0,
                                    },
                                    |this| f64::from(this.config.terminal.font_size_px),
                                    |this, val| {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            clippy::cast_sign_loss
                                        )]
                                        {
                                            this.config.terminal.font_size_px =
                                                (val.round() as u16).clamp(10, 22);
                                        }
                                    },
                                )
                                .default_value(13.0),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_TERMINAL_MAX_LINES)),
                                bind_number(
                                    &shell,
                                    NumberFieldOptions {
                                        min: 250.0,
                                        max: 5000.0,
                                        step: 250.0,
                                    },
                                    |this| {
                                        f64::from(
                                            u32::try_from(this.config.terminal.max_output_lines)
                                                .unwrap_or(1000),
                                        )
                                    },
                                    |this, val| {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            clippy::cast_sign_loss
                                        )]
                                        {
                                            this.config.terminal.max_output_lines =
                                                (val.round() as usize).clamp(250, 5000);
                                        }
                                    },
                                )
                                .default_value(1000.0),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_TERMINAL_MAX_ENTRIES)),
                                bind_number(
                                    &shell,
                                    NumberFieldOptions {
                                        min: 50.0,
                                        max: 1000.0,
                                        step: 50.0,
                                    },
                                    |this| {
                                        f64::from(
                                            u32::try_from(this.config.terminal.max_entries)
                                                .unwrap_or(200),
                                        )
                                    },
                                    |this, val| {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            clippy::cast_sign_loss
                                        )]
                                        {
                                            this.config.terminal.max_entries =
                                                (val.round() as usize).clamp(50, 1000);
                                        }
                                    },
                                )
                                .default_value(200.0),
                            ),
                        ]),
                );

        let agent_page = SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_AGENT)))
            .icon(Icon::new(SettingsCategory::Agent.icon()))
            .group(
                SettingGroup::new().item(
                    custom_item(&shell, |this, cx| {
                        this.render_agent_settings_tabbed(cx).into_any_element()
                    })
                    .keywords(["agent", "acp", "llm", "mcp", "claude", "gemini", "codex"]),
                ),
            );

        let shortcuts = [
            ("Save active document", "Ctrl + S"),
            ("Command Palette", "Ctrl + Shift + P"),
            ("Find in project", "Ctrl + Shift + F"),
            ("Toggle file explorer", "Ctrl + B"),
            ("Toggle integrated terminal", "Ctrl + J"),
            ("Toggle Agent panel", "Ctrl + Shift + A"),
            ("Mention files, skills, or context", "@"),
            ("Run or insert slash command", "/"),
            ("Send / confirm selection", "Enter / Tab"),
            ("Insert newline in Agent prompt", "Shift + Enter"),
        ];
        let keybindings_page = SettingPage::new("Keybindings")
            .icon(Icon::new(SettingsCategory::Keybindings.icon()))
            .group(
                SettingGroup::new()
                    .title("Keyboard Shortcuts")
                    .description("Core navigation, editing, and Agent Panel bindings")
                    .items(shortcuts.into_iter().map(|(desc, keys_label)| {
                        SettingItem::render(move |_, _, cx| {
                            div()
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .py_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().foreground)
                                        .child(desc),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded(cx.theme().radius)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .bg(cx.theme().background)
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(cx.theme().foreground)
                                        .child(keys_label),
                                )
                        })
                        .keywords([desc, keys_label])
                    })),
            );

        vec![
            general_page,
            appearance_page,
            editor_page,
            preview_page,
            analyzer_page,
            languages_page,
            git_page,
            terminal_page,
            agent_page,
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
