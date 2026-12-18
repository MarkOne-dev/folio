//! Presentation/application state for the Agent bounded context.

use crate::shell::FolioShell;
use folio_agent::infrastructure::provider::{
    AgentProviderKind, ProviderRequestConfig, discover_provider_models,
};
use folio_extensions::infrastructure::acp_registry::{
    AcpCompatibility, AcpRegistryAgent, cache_acp_registry_icons, fetch_acp_registry,
    fetch_antigravity_usage, install_acp_agent, installed_acp_version, remove_acp_agent,
    resolve_installed_acp_command,
};
use gpui_kit::gpui::Context;
use std::collections::BTreeSet;

impl FolioShell {
    pub(crate) fn configured_agent_providers(&self) -> Vec<AgentProviderKind> {
        let has_env = |kind: AgentProviderKind| -> bool {
            kind.env_var_name()
                .and_then(|v| std::env::var(v).ok())
                .is_some_and(|s| !s.trim().is_empty())
        };
        let mut out = Vec::new();
        if self
            .config
            .agent
            .gemini_api_key
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || has_env(AgentProviderKind::Gemini)
        {
            out.push(AgentProviderKind::Gemini);
        }
        if self
            .config
            .agent
            .openai_api_key
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || has_env(AgentProviderKind::OpenAi)
        {
            out.push(AgentProviderKind::OpenAi);
        }
        if self
            .config
            .agent
            .anthropic_api_key
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || has_env(AgentProviderKind::Anthropic)
        {
            out.push(AgentProviderKind::Anthropic);
        }
        if self
            .config
            .agent
            .openrouter_api_key
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || has_env(AgentProviderKind::OpenRouter)
        {
            out.push(AgentProviderKind::OpenRouter);
        }
        if self.config.agent.provider == AgentProviderKind::Ollama.id()
            || !self.agent_panel.discovered_models.is_empty()
        {
            out.push(AgentProviderKind::Ollama);
        }
        out
    }

    pub(crate) fn refresh_agent_discovered_models(&mut self, cx: &mut Context<Self>) {
        let cfg = self.resolve_agent_provider_config();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(discover_provider_models(&cfg));
        });
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { rx.recv() })
                .await;
            if let Ok(res) = result {
                let _ = this.update(cx, |shell, cx| {
                    match res {
                        Ok(models) => {
                            let count = models.len();
                            shell.agent_panel.discovered_models = models;
                            shell.agent_connection_status =
                                Some(format!("Connected ({count} models)"));
                        }
                        Err(err) => {
                            shell.agent_connection_status = Some(format!("Error: {err}"));
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(crate) fn refresh_acp_usage(&mut self, agent_id: &str, cx: &mut Context<Self>) {
        if agent_id != "antigravity-acp" {
            return;
        }
        let Some(agent) = self
            .agent_panel
            .acp_registry
            .iter()
            .find(|a| a.id == agent_id)
            .cloned()
        else {
            return;
        };
        let Some(cmd) = resolve_installed_acp_command(&agent) else {
            return;
        };
        self.agent_panel.acp_quota_loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(fetch_antigravity_usage(&cmd.program));
        });
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { rx.recv() })
                .await;
            if let Ok(snapshot) = result {
                let _ = this.update(cx, |shell, cx| {
                    shell.agent_panel.acp_quota_loading = false;
                    if let Some(snap) = snapshot {
                        shell.agent_panel.acp_quota = Some(snap);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(crate) fn refresh_acp_registry(cx: &mut Context<Self>) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let res = fetch_acp_registry().map(|manifest| {
                cache_acp_registry_icons(&manifest.agents);
                let versions: std::collections::BTreeMap<String, String> = manifest
                    .agents
                    .iter()
                    .filter_map(|a| installed_acp_version(a).map(|v| (a.id.clone(), v)))
                    .collect();
                let installed: BTreeSet<String> = versions.keys().cloned().collect();
                (manifest.agents, installed, versions)
            });
            let _ = tx.send(res);
        });
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { rx.recv() })
                .await;
            if let Ok(res) = result {
                let _ = this.update(cx, |shell, cx| {
                    shell.acp_refreshing = false;
                    match res {
                        Ok((agents, installed, versions)) => {
                            shell.agent_panel.acp_registry = agents;
                            shell.agent_panel.installed_acp_ids = installed;
                            shell.agent_panel.installed_acp_versions = versions;
                            shell.acp_registry_status = None;
                        }
                        Err(err) => {
                            shell.acp_registry_status = Some(err.to_string());
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(crate) fn install_acp_registry_agent(&mut self, agent: AcpRegistryAgent, cx: &mut Context<Self>) {
        let agent_id = agent.id.clone();
        if self.installing_acp_ids.contains(&agent_id) {
            return;
        }
        match agent.check_compatibility() {
            AcpCompatibility::Supported => {}
            AcpCompatibility::UnsupportedPlatform { reason } => {
                self.acp_registry_status = Some(format!("{}: {reason}", agent.name));
                self.acp_recent_reactions
                    .insert(agent_id, (false, Some(reason), std::time::Instant::now()));
                self.ensure_lsp_animation_ticker(cx);
                cx.notify();
                return;
            }
            AcpCompatibility::MissingTool { tool } => {
                let reason = format!("Requires `{tool}` on PATH");
                self.acp_registry_status = Some(format!("{}: {reason}", agent.name));
                self.acp_recent_reactions
                    .insert(agent_id, (false, Some(reason), std::time::Instant::now()));
                self.ensure_lsp_animation_ticker(cx);
                cx.notify();
                return;
            }
        }
        self.installing_acp_ids.insert(agent_id.clone());
        self.acp_registry_status = Some(format!("Installing {}…", agent.name));
        self.ensure_lsp_animation_ticker(cx);
        let agent_name = agent.name.clone();
        let agent_ver = agent.version.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(install_acp_agent(&agent));
        });
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { rx.recv() })
                .await;
            if let Ok(res) = result {
                let _ = this.update(cx, |shell, cx| {
                    shell.installing_acp_ids.remove(&agent_id);
                    match res {
                        Ok(_) => {
                            shell.agent_panel.installed_acp_ids.insert(agent_id.clone());
                            if !agent_ver.is_empty() {
                                shell
                                    .agent_panel
                                    .installed_acp_versions
                                    .insert(agent_id.clone(), agent_ver.clone());
                            }
                            shell.acp_registry_status = Some(format!("Installed {agent_name}"));
                            shell
                                .acp_recent_reactions
                                .insert(agent_id, (true, None, std::time::Instant::now()));
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            shell.acp_registry_status = Some(format!("Install error: {msg}"));
                            shell
                                .acp_recent_reactions
                                .insert(agent_id, (false, Some(msg), std::time::Instant::now()));
                        }
                    }
                    shell.ensure_lsp_animation_ticker(cx);
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn remove_acp_registry_agent(&mut self, id: &str, cx: &mut Context<Self>) {
        let _ = remove_acp_agent(id);
        self.agent_panel.installed_acp_ids.remove(id);
        self.agent_panel.installed_acp_versions.remove(id);
        self.acp_registry_status = Some(format!("Removed {id}"));
        self.acp_recent_reactions.insert(
            id.to_owned(),
            (true, Some("Removed".to_owned()), std::time::Instant::now()),
        );
        self.ensure_lsp_animation_ticker(cx);
        cx.notify();
    }

    pub(crate) fn pick_acp_additional_directory(cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |shell, cx| {
                    let s = dir.to_string_lossy().into_owned();
                    if !shell.config.agent.additional_directories.contains(&s) {
                        shell.config.agent.additional_directories.push(s);
                        shell.persist_config();
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub(crate) fn resolve_agent_provider_config(&self) -> ProviderRequestConfig {
        let kind = AgentProviderKind::from_id(&self.config.agent.provider);
        let explicit_key = match kind {
            AgentProviderKind::Gemini => self
                .config
                .agent
                .gemini_api_key
                .clone()
                .or_else(|| self.config.agent.api_key.clone()),
            AgentProviderKind::OpenAi => self
                .config
                .agent
                .openai_api_key
                .clone()
                .or_else(|| self.config.agent.api_key.clone()),
            AgentProviderKind::Anthropic => self
                .config
                .agent
                .anthropic_api_key
                .clone()
                .or_else(|| self.config.agent.api_key.clone()),
            AgentProviderKind::OpenRouter => self
                .config
                .agent
                .openrouter_api_key
                .clone()
                .or_else(|| self.config.agent.api_key.clone()),
            AgentProviderKind::Ollama => None,
        };
        ProviderRequestConfig {
            kind,
            model: self.config.agent.model.clone(),
            api_key: explicit_key,
            base_url: self.config.agent.base_url.clone(),
        }
    }

}
