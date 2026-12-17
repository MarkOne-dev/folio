//! Presentation views for the Agent bounded context.

use crate::agent::AgentSettingsTab;
use crate::agent::panel::{
    AgentPanelLabels, AgentThread, render_agent_panel, render_threads_sidebar_panel,
};
use crate::icons::FolioIcon;
use crate::settings_view::{render_action_row, render_toggle_row};
use crate::shell::FolioShell;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::threads::{ThreadKind, detect_external_agents};
use folio_authoring::workspace::Workspace;
use folio_extensions::infrastructure::acp_registry::{AcpCompatibility, AcpRegistryAgent};
use folio_settings::config::{DockSide, ExternalAgentConfig, McpServerConfig};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    AnyElement, Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window, div, px,
};
use std::path::PathBuf;

impl FolioShell {
    pub(crate) fn render_migration_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_3()
            .py_1p5()
            .bg(cx.theme().secondary)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .child(Icon::new(LucideIcon::Sparkles).xsmall())
                    .child(self.t(&LocalizedMessage::new(keys::AGENT_MIGRATION_BANNER))),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Button::new("migration-banner-cta")
                            .primary()
                            .xsmall()
                            .label(self.t(&LocalizedMessage::new(keys::AGENT_MIGRATION_CTA)))
                            .on_click(cx.listener(Self::start_agent_migration)),
                    )
                    .child(
                        Button::new("migration-banner-dismiss")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.migration_banner_visible = false;
                                cx.notify();
                            })),
                    ),
            )
    }

    pub(crate) fn render_agent_dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let model_badge: SharedString = if self.config.agent.model.trim().is_empty() {
            self.config.agent.provider.clone().into()
        } else {
            self.config.agent.model.clone().into()
        };
        let labels = AgentPanelLabels {
            title: self.t(&LocalizedMessage::new(keys::AGENT_PANEL_TITLE)),
            send: self.t(&LocalizedMessage::new(keys::AGENT_SEND)),
            restore_checkpoint: self.t(&LocalizedMessage::new(keys::AGENT_RESTORE_CHECKPOINT)),
            model_badge,
        };
        let workspace_files: Vec<PathBuf> = self
            .workspace
            .as_ref()
            .map(|ws| {
                ws.entries()
                    .map(|e| e.relative_path().to_path_buf())
                    .collect()
            })
            .unwrap_or_default();

        let pty_terminal = if let Some(active) = self.agent_panel.current_thread().cloned()
            && matches!(
                active.kind,
                ThreadKind::Terminal | ThreadKind::ExternalAgent { .. }
            ) {
            self.ensure_pty_session_for_thread(
                &active.id,
                &active.title,
                &active.kind,
                active.workspace_root.clone(),
                None,
                cx,
            );
            self.render_pty_session_element(&active.id, window, cx)
        } else {
            None
        };

        let active_ws = self
            .workspace
            .as_ref()
            .map(folio_authoring::workspace::Workspace::root);

        let active_provider = AgentProviderKind::from_id(&self.config.agent.provider);
        let active_model = if self.config.agent.model.trim().is_empty() {
            active_provider.default_model().to_owned()
        } else {
            self.config.agent.model.clone()
        };
        let configured_providers = self.configured_agent_providers();
        let callbacks = Self::build_agent_panel_callbacks(cx);

        let mut panel_wrap = div().size_full().child(render_agent_panel(
            &self.agent_panel,
            &labels,
            &self.agent_prompt_input,
            &workspace_files,
            active_ws,
            active_provider,
            &active_model,
            &configured_providers,
            pty_terminal,
            callbacks,
            cx,
        ));
        if let Some(ref family) = self.config.agent.ui_font_family {
            panel_wrap = panel_wrap.font_family(family.clone());
        }
        if let Some(size_px) = self.config.agent.ui_font_size_px {
            panel_wrap = panel_wrap.text_size(px(f32::from(size_px)));
        }
        panel_wrap
    }

    pub(crate) fn render_threads_dock(&self, cx: &mut Context<Self>) -> AnyElement {
        let active_ws = self.workspace.as_ref().map(Workspace::root);
        let entity = cx.entity();
        let ent_sel = entity.clone();
        let ent_new_in_ws = entity.clone();
        let ent_resume_acp = entity;
        render_threads_sidebar_panel(
            &self.agent_panel,
            active_ws,
            Box::new(move |id: String, win, app| {
                ent_sel.update(app, |this, cx| {
                    this.agent_panel.open = true;
                    this.select_persisted_agent_thread(&id, win, cx);
                });
            }),
            Box::new(move |ws_path: PathBuf, _, app| {
                ent_new_in_ws.update(app, |this, cx| {
                    let thread =
                        AgentThread::with_kind(ws_path, "New thread", ThreadKind::FolioAgent);
                    this.agent_panel.threads.push(thread);
                    this.agent_panel.active_thread = this.agent_panel.threads.len() - 1;
                    this.agent_panel.open = true;
                    this.agent_panel.new_thread_menu_open = false;
                    this.persist_active_agent_thread();
                    cx.notify();
                });
            }),
            Box::new(move |summary, _, app| {
                ent_resume_acp.update(app, |this, cx| {
                    let active_kind = this.agent_panel.current_thread().map_or_else(
                        || ThreadKind::AcpAgent {
                            id: "antigravity-acp".to_owned(),
                            name: "Google Antigravity".to_owned(),
                        },
                        |t| t.kind.clone(),
                    );
                    let ws_root = summary
                        .cwd
                        .as_deref()
                        .map(PathBuf::from)
                        .or_else(|| this.workspace.as_ref().map(|w| w.root().to_path_buf()))
                        .unwrap_or_default();
                    let title = summary
                        .title
                        .as_deref()
                        .filter(|t| !t.trim().is_empty())
                        .unwrap_or(&summary.session_id)
                        .to_owned();
                    let mut thread =
                        AgentThread::with_kind(ws_root.clone(), title, active_kind.clone());
                    thread.acp_session_id = Some(summary.session_id);
                    let thread_id = thread.id.clone();
                    this.agent_panel.threads.push(thread);
                    this.agent_panel.active_thread =
                        this.agent_panel.threads.len().saturating_sub(1);
                    this.agent_panel.open = true;
                    if let ThreadKind::AcpAgent { id, name } = active_kind {
                        this.ensure_acp_session_for_thread(&thread_id, &id, &name, ws_root, cx);
                    }
                    this.persist_active_agent_thread();
                    cx.notify();
                });
            }),
            Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.open = true;
                this.agent_panel.new_thread_menu_open = true;
                this.agent_panel.settings_menu_open = false;
                cx.notify();
            })),
            cx,
        )
    }

    pub(crate) fn render_agent_settings_tabbed(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_general = self.agent_settings_tab == AgentSettingsTab::General;
        let is_providers = self.agent_settings_tab == AgentSettingsTab::Providers;
        let is_acp = self.agent_settings_tab == AgentSettingsTab::AcpRegistry;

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
            );

        let content = match self.agent_settings_tab {
            AgentSettingsTab::General => self.render_acp_options_card(cx).into_any_element(),
            AgentSettingsTab::Providers => {
                self.render_llm_providers_settings(cx).into_any_element()
            }
            AgentSettingsTab::AcpRegistry => {
                self.render_acp_registry_settings(cx).into_any_element()
            }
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
                        .bg(cx.theme().success.opacity(0.14))
                        .text_size(px(10.0))
                        .text_color(cx.theme().success)
                        .child("● Installed"),
                )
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

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_acp_registry_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let total_count = self.agent_panel.acp_registry.len();
        let installed_count = self.agent_panel.installed_acp_ids.len();
        let needle = self.acp_registry_filter.trim().to_ascii_lowercase();
        let filtered: Vec<&AcpRegistryAgent> = self
            .agent_panel
            .acp_registry
            .iter()
            .filter(|a| {
                let installed = self.agent_panel.installed_acp_ids.contains(&a.id);
                let matches_tab = match self.acp_registry_only_installed {
                    None => true,
                    Some(want) => installed == want,
                };
                let matches_query = needle.is_empty()
                    || a.name.to_ascii_lowercase().contains(&needle)
                    || a.id.to_ascii_lowercase().contains(&needle)
                    || a.description.to_ascii_lowercase().contains(&needle);
                matches_tab && matches_query
            })
            .take(50)
            .collect();

        let mut list = div().w_full().v_flex().gap_2();

        if filtered.is_empty() {
            list = list.child(
                div()
                    .w_full()
                    .p_6()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No matching ACP agents found. Click Refresh to sync the official registry."),
            );
        } else {
            for (idx, agent) in filtered.into_iter().enumerate() {
                list = list.child(self.render_acp_agent_card(idx, agent, cx));
            }
        }

        let refresh_btn = if self.acp_refreshing {
            Button::new("acp-registry-refresh")
                .outline()
                .xsmall()
                .loading(true)
                .label("Refreshing…")
        } else {
            Button::new("acp-registry-refresh")
                .outline()
                .xsmall()
                .icon(LucideIcon::RefreshCw)
                .label("Refresh")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.acp_refreshing = true;
                    this.acp_registry_status = Some("Syncing registry…".to_owned());
                    this.ensure_lsp_animation_ticker(cx);
                    Self::refresh_acp_registry(cx);
                    cx.notify();
                }))
        };

        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{total_count} official ACP agents · {installed_count} installed"
                            )),
                    )
                    .child(refresh_btn),
            )
            .children(self.acp_registry_status.as_ref().map(|status| {
                let is_busy = self.acp_refreshing || !self.installing_acp_ids.is_empty();
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2p5()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().primary.opacity(0.08))
                    .text_xs()
                    .text_color(cx.theme().primary)
                    .children(is_busy.then(|| Spinner::new().xsmall().color(cx.theme().primary)))
                    .child(status.clone())
            }))
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.acp_registry_filter_input).small()),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                if self.acp_registry_only_installed.is_none() {
                                    Button::new("acp-filter-all").primary()
                                } else {
                                    Button::new("acp-filter-all").outline()
                                }
                                .small()
                                .label("All")
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.acp_registry_only_installed = None;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                if self.acp_registry_only_installed == Some(true) {
                                    Button::new("acp-filter-installed").primary()
                                } else {
                                    Button::new("acp-filter-installed").outline()
                                }
                                .small()
                                .label("Installed")
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.acp_registry_only_installed = Some(true);
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                if self.acp_registry_only_installed == Some(false) {
                                    Button::new("acp-filter-available").primary()
                                } else {
                                    Button::new("acp-filter-available").outline()
                                }
                                .small()
                                .label("Not Installed")
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.acp_registry_only_installed = Some(false);
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            )
            .child(list)
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_acp_options_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut mcp_rows = div().w_full().v_flex().gap_1();
        for (idx, srv) in self.config.agent.mcp_servers.iter().enumerate() {
            let target = srv.url.as_deref().or(srv.command.as_deref()).unwrap_or("");
            mcp_rows = mcp_rows.child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(srv.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(target.to_owned()),
                            ),
                    )
                    .child(
                        Button::new(ElementId::Name(format!("acp-mcp-del-{idx}").into()))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if idx < this.config.agent.mcp_servers.len() {
                                    this.config.agent.mcp_servers.remove(idx);
                                    this.persist_config();
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }

        let mut dir_rows = div().w_full().v_flex().gap_1();
        for (idx, dir) in self.config.agent.additional_directories.iter().enumerate() {
            dir_rows = dir_rows.child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(dir.clone()),
                    )
                    .child(
                        Button::new(ElementId::Name(format!("acp-dir-del-{idx}").into()))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if idx < this.config.agent.additional_directories.len() {
                                    this.config.agent.additional_directories.remove(idx);
                                    this.persist_config();
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }

        div()
            .w_full()
            .v_flex()
            .gap_2p5()
            .p_3()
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
                    .gap_2()
                    .child(
                        div()
                            .v_flex()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child("Agent Dock Position"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Explorer, Terminal, Diagnostics & Git dock on the opposite side"),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("agent-dock-side-left")
                                    .xsmall()
                                    .outline()
                                    .selected(self.config.agent.dock_side == DockSide::Left)
                                    .label("Left")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.agent.dock_side = DockSide::Left;
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("agent-dock-side-right")
                                    .xsmall()
                                    .outline()
                                    .selected(self.config.agent.dock_side == DockSide::Right)
                                    .label("Right")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.agent.dock_side = DockSide::Right;
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child(render_toggle_row(
                "acp-auto-review-toggle",
                "Antigravity Auto-Review".into(),
                self.config.agent.auto_review,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.agent.auto_review = *checked;
                    this.persist_config();
                    cx.notify();
                }),
                cx,
            ))
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child(
                div()
                    .w_full()
                    .v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child("Additional Directories"),
                            )
                            .child(
                                Button::new("acp-add-extra-dir")
                                    .outline()
                                    .xsmall()
                                    .icon(IconName::Plus)
                                    .label("Add Folder")
                                    .on_click(cx.listener(|_this, _, _, cx| {
                                        Self::pick_acp_additional_directory(cx);
                                    })),
                            ),
                    )
                    .child(dir_rows),
            )
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child(
                div()
                    .w_full()
                    .v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child("MCP Servers"),
                    )
                    .child(mcp_rows)
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .w(px(140.0))
                                    .child(Input::new(&self.acp_mcp_name_input)),
                            )
                            .child(div().flex_1().child(Input::new(&self.acp_mcp_target_input)))
                            .child(
                                Button::new("acp-add-mcp-btn")
                                    .primary()
                                    .small()
                                    .icon(IconName::Plus)
                                    .label("Add")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let name = this
                                            .acp_mcp_name_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        let target = this
                                            .acp_mcp_target_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        if name.is_empty() || target.is_empty() {
                                            return;
                                        }
                                        let entry = if target.starts_with("http://")
                                            || target.starts_with("https://")
                                        {
                                            McpServerConfig {
                                                name,
                                                url: Some(target),
                                                command: None,
                                                args: Vec::new(),
                                            }
                                        } else {
                                            let mut parts = target.split_whitespace();
                                            let cmd = parts.next().unwrap_or("").to_owned();
                                            let args = parts.map(str::to_owned).collect();
                                            McpServerConfig {
                                                name,
                                                url: None,
                                                command: Some(cmd),
                                                args,
                                            }
                                        };
                                        this.config.agent.mcp_servers.push(entry);
                                        this.acp_mcp_name_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        this.acp_mcp_target_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child({
                let mut cli_rows = div().w_full().v_flex().gap_1();
                for (idx, ext) in self.config.agent.external_agents.iter().enumerate() {
                    cli_rows = cli_rows.child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px_2()
                            .py_1()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().background)
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(cx.theme().foreground)
                                            .child(ext.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .truncate()
                                            .child(ext.command.clone()),
                                    ),
                            )
                            .child(
                                Button::new(ElementId::Name(format!("cli-agent-del-{idx}").into()))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if idx < this.config.agent.external_agents.len() {
                                            this.config.agent.external_agents.remove(idx);
                                            this.agent_panel.external_agents =
                                                detect_external_agents(
                                                    &this.config.agent.external_agents,
                                                );
                                            this.persist_config();
                                            cx.notify();
                                        }
                                    })),
                            ),
                    );
                }
                div()
                    .w_full()
                    .v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child("Custom CLI Agents"),
                    )
                    .child(cli_rows)
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .w(px(140.0))
                                    .child(Input::new(&self.custom_cli_name_input)),
                            )
                            .child(div().flex_1().child(Input::new(&self.custom_cli_cmd_input)))
                            .child(
                                Button::new("acp-add-cli-btn")
                                    .primary()
                                    .small()
                                    .icon(IconName::Plus)
                                    .label("Add")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let name = this
                                            .custom_cli_name_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        let command = this
                                            .custom_cli_cmd_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        if name.is_empty() || command.is_empty() {
                                            return;
                                        }
                                        this.config.agent.external_agents.push(
                                            ExternalAgentConfig {
                                                name,
                                                command,
                                                args: Vec::new(),
                                            },
                                        );
                                        this.agent_panel.external_agents = detect_external_agents(
                                            &this.config.agent.external_agents,
                                        );
                                        this.custom_cli_name_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        this.custom_cli_cmd_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            ),
                    )
            })
    }

}
