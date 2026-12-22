//! Presentation views for the Agent bounded context.

mod acp_card;

use crate::agent::AgentSettingsTab;
use crate::shell::settings::views::render_action_row;
use crate::shell::FolioShell;
use folio_agent::infrastructure::provider::AgentProviderKind;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::gpui::{
    Context, FontWeight, IntoElement,
    ParentElement as _, Styled as _, div, px,
};

impl FolioShell {
    pub(crate) fn render_agent_settings_tabbed(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected_idx = match self.agent_settings_tab {
            AgentSettingsTab::General => 0,
            AgentSettingsTab::Providers => 1,
            AgentSettingsTab::AcpRegistry => 2,
        };
        let tab_bar = TabBar::new("agent-settings-tabs")
            .pill()
            .selected_index(selected_idx)
            .on_click(cx.listener(|this, idx: &usize, _, cx| {
                this.agent_settings_tab = match *idx {
                    0 => AgentSettingsTab::General,
                    1 => AgentSettingsTab::Providers,
                    _ => AgentSettingsTab::AcpRegistry,
                };
                cx.notify();
            }))
            .child(Tab::new().label("General"))
            .child(Tab::new().label("LLM Providers"))
            .child(Tab::new().label(format!(
                "ACP Registry ({})",
                self.agent_panel.acp_registry.len()
            )));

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

        let active_provider_idx = AgentProviderKind::ALL
            .iter()
            .position(|p| *p == active_provider)
            .unwrap_or(0);
        let mut provider_pills = TabBar::new("agent-provider-tabs")
            .pill()
            .selected_index(active_provider_idx)
            .on_click(cx.listener(|this, idx: &usize, _, cx| {
                if let Some(prov) = AgentProviderKind::ALL.get(*idx) {
                    prov.id().clone_into(&mut this.config.agent.provider);
                    prov.default_model()
                        .clone_into(&mut this.config.agent.model);
                    this.agent_connection_status = None;
                    this.persist_config();
                    cx.notify();
                }
            }));
        for provider in AgentProviderKind::ALL {
            provider_pills = provider_pills.child(Tab::new().label(provider.display_name()));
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

}
