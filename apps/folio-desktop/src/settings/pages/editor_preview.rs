use crate::shell::settings::views::SettingsCategory;
use crate::shell::FolioShell;
use crate::shell::settings::{bind_dropdown_ctx, bind_number, bind_switch, custom_item};
use folio_authoring::typst::available_font_families;
use folio_settings::config::{
    AutoSaveMode, PreviewModePreference,
};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::component::setting::{
    NumberFieldOptions, SettingGroup, SettingItem, SettingPage,
};
use gpui_kit::component::Icon;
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
    pub(super) fn build_editor_and_preview_pages(
        &self,
        cx: &mut gpui_kit::Context<Self>,
    ) -> (SettingPage, SettingPage, SettingPage, SettingPage, SettingPage) {
        let shell = cx.entity();
        let fonts = available_font_families();
        let default_font_label = self
            .t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION))
            .to_string();
        let _std_font_opts = font_options(&default_font_label, fonts);
        let _agent_font_opts = font_options("Inherits UI Font", fonts);
        let _preview_code_font_opts = font_options("Inherits Buffer Font", fonts);
        let _term_font_opts = font_options("System Mono", fonts);

        let _weight_opts_300_700: Vec<(SharedString, SharedString)> =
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

        let _s_theme_r = shell.clone();
        let _s_theme_w = shell.clone();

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
                    SettingGroup::new()
                        .title("Edit Prediction")
                        .description("Optional AI inline suggestions while writing (Alt+\\ on demand)")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_EDITOR_EDIT_PREDICTION,
                                )),
                                bind_switch(
                                    &shell,
                                    |this| this.config.editor.edit_prediction_enabled,
                                    |this, val, cx| {
                                        this.config.editor.edit_prediction_enabled = val;
                                        if val {
                                            this.refresh_edit_prediction_models(cx);
                                        } else {
                                            this.edit_prediction_suggestion = None;
                                            this.edit_prediction_loading = false;
                                        }
                                    },
                                )
                                .default_value(false),
                            )
                            .keywords(["prediction", "autocomplete", "ai", "tab"]),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_EDITOR_EDIT_PREDICTION_PROVIDER,
                                )),
                                bind_dropdown_ctx(
                                    &shell,
                                    {
                                        let configured = self.configured_agent_providers();
                                        if configured.is_empty() {
                                            vec![(
                                                SharedString::from("none"),
                                                SharedString::from(
                                                    "Not configured (set up in Settings → Agent)",
                                                ),
                                            )]
                                        } else {
                                            let mut opts = vec![(
                                                SharedString::from("agent"),
                                                SharedString::from("Use Agent Provider"),
                                            )];
                                            for kind in configured {
                                                opts.push((
                                                    SharedString::from(kind.id()),
                                                    SharedString::from(kind.display_name()),
                                                ));
                                            }
                                            opts
                                        }
                                    },
                                    false,
                                    |this| {
                                        if this.configured_agent_providers().is_empty() {
                                            SharedString::from("none")
                                        } else {
                                            SharedString::from(
                                                this.config
                                                    .editor
                                                    .edit_prediction_provider
                                                    .clone()
                                                    .unwrap_or_else(|| "agent".to_owned()),
                                            )
                                        }
                                    },
                                    |this, val, cx| {
                                        if val.as_ref() == "none" {
                                            return;
                                        }
                                        this.config.editor.edit_prediction_provider =
                                            if val.as_ref() == "agent" {
                                                None
                                            } else {
                                                Some(val.to_string())
                                            };
                                        this.config.editor.edit_prediction_model = None;
                                        this.edit_prediction_discovered_models.clear();
                                        this.refresh_edit_prediction_models(cx);
                                    },
                                )
                                .default_value("agent"),
                            )
                            .keywords(["prediction", "provider", "ollama", "gemini"]),
                            SettingItem::new(
                                "Edit prediction model",
                                bind_dropdown_ctx(
                                    &shell,
                                    {
                                        let configured = self.configured_agent_providers();
                                        if configured.is_empty() {
                                            vec![(
                                                SharedString::from(""),
                                                SharedString::from("No provider configured"),
                                            )]
                                        } else {
                                            let models = if self
                                                .edit_prediction_discovered_models
                                                .is_empty()
                                            {
                                                &self.agent_panel.discovered_models
                                            } else {
                                                &self.edit_prediction_discovered_models
                                            };
                                            let mut opts = vec![(
                                                SharedString::from(""),
                                                SharedString::from("Provider default"),
                                            )];
                                            for m in models {
                                                let s = SharedString::from(m.clone());
                                                opts.push((s.clone(), s));
                                            }
                                            if let Some(cur) = self
                                                .config
                                                .editor
                                                .edit_prediction_model
                                                .as_deref()
                                                .filter(|s| {
                                                    !s.is_empty()
                                                        && !models.iter().any(|m| m == s)
                                                })
                                            {
                                                let s = SharedString::from(cur.to_owned());
                                                opts.push((s.clone(), s));
                                            }
                                            opts
                                        }
                                    },
                                    false,
                                    |this| {
                                        SharedString::from(
                                            this.config
                                                .editor
                                                .edit_prediction_model
                                                .clone()
                                                .unwrap_or_default(),
                                        )
                                    },
                                    |this, val, _| {
                                        this.config.editor.edit_prediction_model =
                                            (!val.is_empty()).then(|| val.to_string());
                                    },
                                )
                                .default_value(""),
                            )
                            .keywords(["prediction", "model"]),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_EDITOR_EDIT_PREDICTION_DELAY,
                                )),
                                bind_number(
                                    &shell,
                                    NumberFieldOptions {
                                        min: 150.0,
                                        max: 3000.0,
                                        step: 50.0,
                                    },
                                    |this| f64::from(this.config.editor.edit_prediction_delay_ms),
                                    |this, val| {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            clippy::cast_sign_loss
                                        )]
                                        {
                                            this.config.editor.edit_prediction_delay_ms =
                                                (val.round() as u32).clamp(150, 3000);
                                        }
                                    },
                                )
                                .default_value(450.0),
                            )
                            .keywords(["prediction", "delay", "debounce", "ms"]),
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

        let engines_page = SettingPage::new("Engines")
            .icon(Icon::new(SettingsCategory::Languages.icon()))
            .groups([SettingGroup::new().item(
                custom_item(&shell, |this, cx| {
                    this.render_engines_settings(cx).into_any_element()
                })
                .keywords([
                    "engine", "toolchain", "typst", "tectonic", "latex", "pandoc", "quarto",
                    "mdbook", "zola", "hugo", "aqua", "sdk",
                ]),
            )]);

        let lsp_page = SettingPage::new("Language Servers (LSP)")
            .icon(Icon::new(SettingsCategory::Languages.icon()))
            .groups([SettingGroup::new().item(
                custom_item(&shell, |this, cx| {
                    this.render_languages_lsp_settings(cx).into_any_element()
                })
                .keywords(["lsp", "language", "server", "tinymist", "typst", "rust"]),
            )]);

        (editor_page, preview_page, analyzer_page, engines_page, lsp_page)
    }
}
