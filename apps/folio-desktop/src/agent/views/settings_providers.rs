//! Presentation views for the Agent bounded context.

use crate::agent::AgentSettingsTab;
use crate::icons::FolioIcon;
use crate::shell::settings::views::render_action_row;
use crate::shell::FolioShell;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::threads::ThreadKind;
use folio_extensions::infrastructure::acp_registry::{AcpCompatibility, AcpRegistryAgent};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Styled as _, div, px,
};

impl FolioShell {
    pub(crate) fn render_agent_settings_tabbed(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_general = self.agent_settings_tab == AgentSettingsTab::General;
        let is_providers = self.agent_settings_tab == AgentSettingsTab::Providers;
        let is_acp = self.agent_settings_tab == AgentSettingsTab::AcpRegistry;
        let is_skills = self.agent_settings_tab == AgentSettingsTab::Skills;

        let tab_bar = div()
            .h_flex()
            .items_center()
            .gap_1()
            .p_1()
            .rounded(cx.theme().radius)
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                if is_general {
                    Button::new("agent-tab-general").primary()
                } else {
                    Button::new("agent-tab-general").ghost()
                }
                .xsmall()
                .label("General")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.agent_settings_tab = AgentSettingsTab::General;
                    cx.notify();
                })),
            )
            .child(
                if is_providers {
                    Button::new("agent-tab-providers").primary()
                } else {
                    Button::new("agent-tab-providers").ghost()
                }
                .xsmall()
                .label("LLM Providers")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.agent_settings_tab = AgentSettingsTab::Providers;
                    cx.notify();
                })),
            )
            .child(
                if is_acp {
                    Button::new("agent-tab-acp").primary()
                } else {
                    Button::new("agent-tab-acp").ghost()
                }
                .xsmall()
                .label(format!(
                    "ACP Registry ({})",
                    self.agent_panel.acp_registry.len()
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.agent_settings_tab = AgentSettingsTab::AcpRegistry;
                    cx.notify();
                })),
            )
            .child(
                if is_skills {
                    Button::new("agent-tab-skills").primary()
                } else {
                    Button::new("agent-tab-skills").ghost()
                }
                .xsmall()
                .label(format!("Skills ({})", self.agent_panel.skills.len()))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.agent_settings_tab = AgentSettingsTab::Skills;
                    if let Some(ws) = &this.workspace {
                        this.agent_panel.skills =
                            folio_agent::infrastructure::skills::discover_skills(ws.root());
                    }
                    cx.notify();
                })),
            );

        let content = match self.agent_settings_tab {
            AgentSettingsTab::General => self.render_acp_options_card(cx).into_any_element(),
            AgentSettingsTab::Providers => {
                self.render_llm_providers_settings(cx).into_any_element()
            }
            AgentSettingsTab::AcpRegistry => {
                self.render_acp_registry_settings(cx).into_any_element()
            }
            AgentSettingsTab::Skills => self.render_skills_settings(cx).into_any_element(),
        };

        div()
            .w_full()
            .v_flex()
            .gap_4()
            .child(tab_bar)
            .child(content)
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_llm_providers_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_provider = AgentProviderKind::from_id(&self.config.agent.provider);
        let active_model = if self.config.agent.model.trim().is_empty() {
            active_provider.default_model().to_owned()
        } else {
            self.config.agent.model.clone()
        };

        let mut provider_pills = div().w_full().h_flex().flex_wrap().gap_1p5();
        for (idx, provider) in AgentProviderKind::ALL.iter().enumerate() {
            let selected = *provider == active_provider;
            let prov = *provider;
            provider_pills = provider_pills.child(
                if selected {
                    Button::new(ElementId::Name(format!("agent-prov-pill-{idx}").into())).primary()
                } else {
                    Button::new(ElementId::Name(format!("agent-prov-pill-{idx}").into())).outline()
                }
                .small()
                .label(provider.display_name())
                .on_click(cx.listener(move |this, _, _, cx| {
                    prov.id().clone_into(&mut this.config.agent.provider);
                    prov.default_model()
                        .clone_into(&mut this.config.agent.model);
                    this.agent_connection_status = None;
                    this.persist_config();
                    cx.notify();
                })),
            );
        }

        let key_configured = match active_provider {
            AgentProviderKind::Gemini => self
                .config
                .agent
                .gemini_api_key
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            AgentProviderKind::OpenAi => self
                .config
                .agent
                .openai_api_key
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            AgentProviderKind::Anthropic => self
                .config
                .agent
                .anthropic_api_key
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            AgentProviderKind::OpenRouter => self
                .config
                .agent
                .openrouter_api_key
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            AgentProviderKind::Ollama => true,
        };
        let env_configured = active_provider
            .env_var_name()
            .and_then(|v| std::env::var(v).ok())
            .is_some_and(|s| !s.trim().is_empty());

        let (status_badge, status_color) = if active_provider == AgentProviderKind::Ollama {
            ("Local (no key needed)", cx.theme().success)
        } else if key_configured {
            ("Key saved", cx.theme().success)
        } else if env_configured {
            ("Using env var", cx.theme().primary)
        } else {
            ("Missing API key", cx.theme().warning)
        };

        let key_row = match active_provider {
            AgentProviderKind::Gemini => Some(render_action_row(
                "Gemini API Key".into(),
                div().w(px(280.0)).child(
                    Input::new(&self.agent_gemini_key_input)
                        .small()
                        .mask_toggle(),
                ),
                cx,
            )),
            AgentProviderKind::OpenAi => Some(render_action_row(
                "OpenAI API Key".into(),
                div().w(px(280.0)).child(
                    Input::new(&self.agent_openai_key_input)
                        .small()
                        .mask_toggle(),
                ),
                cx,
            )),
            AgentProviderKind::Anthropic => Some(render_action_row(
                "Anthropic API Key".into(),
                div().w(px(280.0)).child(
                    Input::new(&self.agent_anthropic_key_input)
                        .small()
                        .mask_toggle(),
                ),
                cx,
            )),
            AgentProviderKind::OpenRouter => Some(render_action_row(
                "OpenRouter API Key".into(),
                div().w(px(280.0)).child(
                    Input::new(&self.agent_openrouter_key_input)
                        .small()
                        .mask_toggle(),
                ),
                cx,
            )),
            AgentProviderKind::Ollama => None,
        };

        let card = div()
            .w_full()
            .v_flex()
            .gap_3()
            .p_4()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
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
                                    .child(active_provider.display_name()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().background)
                                    .text_color(status_color)
                                    .child(status_badge),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .children(self.agent_connection_status.as_ref().map(|status| {
                                div()
                                    .text_xs()
                                    .text_color(if status.starts_with("Error") {
                                        cx.theme().danger
                                    } else {
                                        cx.theme().success
                                    })
                                    .child(status.clone())
                            }))
                            .child(
                                Button::new("settings-agent-test-conn")
                                    .outline()
                                    .small()
                                    .label("Test & Discover")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.agent_connection_status = Some("Checking…".to_owned());
                                        this.refresh_agent_discovered_models(cx);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(render_action_row(
                "Default Model".into(),
                Button::new("settings-agent-model")
                    .outline()
                    .small()
                    .label(active_model)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let kind = AgentProviderKind::from_id(&this.config.agent.provider);
                        let presets = kind.preset_models();
                        let cur = this.config.agent.model.as_str();
                        let next_idx = presets
                            .iter()
                            .position(|m| *m == cur)
                            .map_or(0, |i| (i + 1) % presets.len());
                        presets[next_idx].clone_into(&mut this.config.agent.model);
                        this.persist_config();
                        cx.notify();
                    })),
                cx,
            ))
            .children(key_row)
            .children((active_provider == AgentProviderKind::Ollama).then(|| {
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Expects local Ollama server at http://localhost:11434. Click Test & Discover to load installed models.")
            }));

        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(provider_pills)
            .child(card)
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_acp_agent_card(
        &self,
        idx: usize,
        agent: &AcpRegistryAgent,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let installed = self.agent_panel.installed_acp_ids.contains(&agent.id);
        let installed_ver = self.agent_panel.installed_acp_versions.get(&agent.id);
        let update_available =
            installed_ver.is_some_and(|v| !agent.version.is_empty() && v != &agent.version);
        let is_installing = self.installing_acp_ids.contains(&agent.id);
        let compat = agent.check_compatibility();
        let reaction = self.acp_recent_reactions.get(&agent.id);

        let (border_color, card_bg) = if is_installing {
            (
                cx.theme().primary.opacity(0.60),
                cx.theme().primary.opacity(0.05),
            )
        } else if let Some((ok, _, ts)) = reaction {
            let elapsed = ts.elapsed().as_secs_f32();
            let fade = (1.0 - (elapsed / 2.4)).clamp(0.15, 1.0);
            if *ok {
                (
                    cx.theme().success.opacity(0.8 * fade),
                    cx.theme().success.opacity(0.08 * fade),
                )
            } else {
                (
                    cx.theme().danger.opacity(0.85 * fade),
                    cx.theme().danger.opacity(0.08 * fade),
                )
            }
        } else {
            (cx.theme().border, cx.theme().secondary)
        };

        let mut title_row = div()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h_flex()
            .items_center()
            .gap_1p5()
            .child(crate::icons::acp_agent_icon_element(&agent.id, 16.0, cx))
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(agent.name.clone()),
            );

        if !agent.version.trim().is_empty() {
            let ver = if agent.version.starts_with('v') {
                agent.version.clone()
            } else {
                format!("v{}", agent.version)
            };
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(ver),
            );
        }

        for ch in agent.distribution_channels() {
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().primary.opacity(0.12))
                    .text_size(px(10.0))
                    .text_color(cx.theme().primary)
                    .child(ch),
            );
        }

        if let Some(license) = agent.license.as_deref().filter(|l| !l.trim().is_empty()) {
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(license.to_owned()),
            );
        }

        let support = agent.platform_support();
        let mut meta_row = div().h_flex().items_center().gap_2().flex_wrap();
        let mut os_icons = div().h_flex().items_center().gap_1();
        if support.linux {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::Linux)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if support.macos {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::MacOs)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if support.windows {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::Windows)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        meta_row = meta_row.child(os_icons);

        let arch_label = match (support.x64, support.arm64, support.universal) {
            (_, _, true) => "Universal (x64 / arm64)",
            (true, true, false) => "x64 · arm64",
            (true, false, false) => "x64",
            (false, true, false) => "arm64",
            (false, false, false) => "Platform-specific",
        };
        meta_row = meta_row.child(
            div()
                .text_size(px(10.0))
                .text_color(cx.theme().muted_foreground)
                .child(arch_label),
        );

        if let Some(website) = agent.website.clone().filter(|u| !u.trim().is_empty()) {
            meta_row = meta_row.child(
                Button::new(ElementId::Name(format!("acp-web-{idx}").into()))
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::ExternalLink)
                    .label("Website")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.open_url(&website);
                    })),
            );
        }
        if let Some(repo) = agent.repository.clone().filter(|u| !u.trim().is_empty()) {
            meta_row = meta_row.child(
                Button::new(ElementId::Name(format!("acp-repo-{idx}").into()))
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::GitBranch)
                    .label("Repo")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.open_url(&repo);
                    })),
            );
        }

        if let Some((ok, Some(note), _)) = reaction {
            let color = if *ok {
                cx.theme().success
            } else {
                cx.theme().danger
            };
            meta_row = meta_row.child(
                div()
                    .text_size(px(10.0))
                    .text_color(color)
                    .child(note.clone()),
            );
        } else if !installed {
            match &compat {
                AcpCompatibility::Supported => {}
                AcpCompatibility::UnsupportedPlatform { reason } => {
                    meta_row = meta_row.child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().warning.opacity(0.14))
                            .text_size(px(10.0))
                            .text_color(cx.theme().warning)
                            .child(reason.clone()),
                    );
                }
                AcpCompatibility::MissingTool { tool } => {
                    meta_row = meta_row.child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().warning.opacity(0.14))
                            .text_size(px(10.0))
                            .text_color(cx.theme().warning)
                            .child(format!("Requires `{tool}` on PATH")),
                    );
                }
            }
        }

        let agent_owned = agent.clone();
        let id_remove = agent.id.clone();
        let kind_open = ThreadKind::AcpAgent {
            id: agent.id.clone(),
            name: agent.name.clone(),
        };

        let action_el = if is_installing {
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .px_2p5()
                .py_1()
                .rounded(cx.theme().radius)
                .bg(cx.theme().primary.opacity(0.14))
                .text_xs()
                .text_color(cx.theme().primary)
                .child(Spinner::new().xsmall().color(cx.theme().primary))
                .child("Installing…")
                .into_any_element()
        } else if installed {
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .px_1p5()
                        .py_0p5()
                        .rounded(cx.theme().radius)
                        .bg(if update_available {
                            cx.theme().warning.opacity(0.16)
                        } else {
                            cx.theme().success.opacity(0.14)
                        })
                        .text_size(px(10.0))
                        .text_color(if update_available {
                            cx.theme().warning
                        } else {
                            cx.theme().success
                        })
                        .child(if update_available {
                            format!(
                                "↑ v{} → v{}",
                                installed_ver.map_or("", String::as_str),
                                agent.version
                            )
                        } else {
                            "● Installed".to_owned()
                        }),
                )
                .children(update_available.then(|| {
                    let agent_up = agent_owned.clone();
                    Button::new(ElementId::Name(format!("acp-update-{idx}").into()))
                        .primary()
                        .xsmall()
                        .label("Update")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_acp_registry_agent(agent_up.clone(), cx);
                        }))
                }))
                .child(
                    Button::new(ElementId::Name(format!("acp-open-{idx}").into()))
                        .primary()
                        .xsmall()
                        .label("Open")
                        .on_click(cx.listener(move |this, _, win, cx| {
                            this.settings_open = false;
                            this.agent_panel.open = true;
                            this.start_new_agent_thread_kind(&kind_open, win, cx);
                        })),
                )
                .child(
                    Button::new(ElementId::Name(format!("acp-remove-{idx}").into()))
                        .outline()
                        .xsmall()
                        .label("Remove")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_acp_registry_agent(&id_remove, cx);
                        })),
                )
                .into_any_element()
        } else {
            match compat {
                AcpCompatibility::Supported => {
                    Button::new(ElementId::Name(format!("acp-install-{idx}").into()))
                        .primary()
                        .xsmall()
                        .label("Install")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_acp_registry_agent(agent_owned.clone(), cx);
                        }))
                        .into_any_element()
                }
                AcpCompatibility::UnsupportedPlatform { .. } => {
                    Button::new(ElementId::Name(format!("acp-incompatible-{idx}").into()))
                        .outline()
                        .xsmall()
                        .disabled(true)
                        .label("Incompatible")
                        .into_any_element()
                }
                AcpCompatibility::MissingTool { tool } => {
                    Button::new(ElementId::Name(format!("acp-missing-tool-{idx}").into()))
                        .outline()
                        .xsmall()
                        .disabled(true)
                        .label(format!("Needs {tool}"))
                        .into_any_element()
                }
            }
        };

        div()
            .id(ElementId::Name(format!("acp-reg-row-{idx}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(border_color)
            .bg(card_bg)
            .hover(|s| {
                s.bg(cx.theme().accent.opacity(0.32))
                    .border_color(cx.theme().primary.opacity(0.45))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .gap_1p5()
                    .child(title_row)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(agent.description.clone()),
                    )
                    .child(meta_row),
            )
            .child(action_el)
    }

}
