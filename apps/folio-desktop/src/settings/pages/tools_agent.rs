use crate::shell::settings::views::SettingsCategory;
use crate::shell::FolioShell;
use crate::shell::settings::{bind_dropdown_ctx, bind_number, bind_switch, custom_item};
use folio_authoring::typst::available_font_families;
use folio_settings::config::DiffModePreference;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::diff::DiffMode;
use gpui_kit::component::setting::{
    NumberFieldOptions, SettingGroup, SettingItem, SettingPage,
};
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::{FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div};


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
    pub(super) fn build_tools_and_agent_pages(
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
        let term_font_opts = font_options("System Mono", fonts);

        let _weight_opts_300_700: Vec<(SharedString, SharedString)> =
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
            for candidate in folio_terminal::infrastructure::available_shells() {
                let s = SharedString::from(candidate);
                opts.push((s.clone(), s));
            }
            opts
        };

        let _s_theme_r = shell.clone();
        let _s_theme_w = shell.clone();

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
                            "Inline Git Blame",
                            bind_switch(
                                &shell,
                                |this| this.config.general.inline_blame_enabled,
                                |this, checked, _| {
                                    this.config.general.inline_blame_enabled = checked;
                                    if !checked {
                                        this.active_blame = None;
                                        this.blame_target = None;
                                    }
                                },
                            )
                            .default_value(true),
                        )
                        .description("Show author and relative commit age on the active cursor line and status bar"),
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

        let skills_page = SettingPage::new("Skills")
            .icon(Icon::new(SettingsCategory::Skills.icon()))
            .group(
                SettingGroup::new().item(
                    custom_item(&shell, |this, cx| {
                        this.render_skills_settings(cx).into_any_element()
                    })
                    .keywords(["skills", "skills.sh", "folio-skills", "typst", "latex"]),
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
        (git_page, terminal_page, agent_page, skills_page, keybindings_page)
    }
}
