//! Presentation/application state for the Agent bounded context.

use crate::agent::panel::{
    AgentChatEntry, AgentPanelCallbacks, AgentThread, MentionItemKind, filtered_mention_items,
    filtered_slash_commands,
};
use crate::authoring::file_tree::FileTree;
use crate::settings_view::SettingsCategory;
use crate::shell::FolioShell;
use crate::vcs::ActiveDiff;
use folio_agent::application::migration::inspect_workspace_structure;
use folio_agent::application::runtime::{AgentEvent, AgentTurnRequest, run_agent_turn};
use folio_agent::infrastructure::acp::{AcpSessionHandle, AcpSessionOptions};
use folio_agent::infrastructure::provider::{
    AgentProviderKind, ProviderRequestConfig, discover_provider_models,
};
use folio_agent::infrastructure::skills::{discover_skills, scaffold_migration_skill};
use folio_agent::infrastructure::threads::{
    PersistedThread, ThreadKind, detect_external_agents, now_epoch_secs,
};
use folio_agent::infrastructure::tools::{AgentMode, restore_checkpoint};
use folio_extensions::infrastructure::acp_registry::{
    AcpCompatibility, AcpRegistryAgent, cache_acp_registry_icons, fetch_acp_registry,
    fetch_antigravity_usage, install_acp_agent, remove_acp_agent, resolve_installed_acp_command,
};
use folio_kernel::DocumentId;
use gpui_kit::component::diff::DiffFile;
use gpui_kit::gpui::{ClickEvent, Context, KeyDownEvent, Keystroke, Window};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentSettingsTab {
    General,
    Providers,
    AcpRegistry,
}

impl FolioShell {
    pub(crate) fn toggle_agent_panel(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.agent_panel.open = !self.agent_panel.open;
        if self.agent_panel.open
            && let Some(ws) = &self.workspace
        {
            self.agent_panel.skills = discover_skills(ws.root());
            self.agent_panel.external_agents =
                detect_external_agents(&self.config.agent.external_agents);
        }
        cx.notify();
    }

    pub(crate) fn persist_active_agent_thread(&mut self) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let ws_root = ws.root().to_path_buf();
        let thread = self.agent_panel.current_thread_mut();
        if thread.workspace_root.as_os_str().is_empty() {
            thread.workspace_root.clone_from(&ws_root);
        }
        let messages: Vec<(bool, String)> = thread
            .entries
            .iter()
            .filter_map(|e| match e {
                AgentChatEntry::User { text, .. } => Some((true, text.clone())),
                AgentChatEntry::Assistant(text) => Some((false, text.clone())),
                _ => None,
            })
            .collect();
        let persisted = PersistedThread {
            id: thread.id.clone(),
            workspace_root: thread.workspace_root.clone(),
            title: thread.title.clone(),
            kind: thread.kind.clone(),
            updated_epoch_secs: now_epoch_secs(),
            acp_session_id: thread.acp_session_id.clone(),
            messages,
        };
        self.agent_panel.thread_store.upsert_thread(persisted);
    }

    pub(crate) fn start_new_agent_thread_kind(
        &mut self,
        kind: &ThreadKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ws_root = self
            .workspace
            .as_ref()
            .map(|ws| ws.root().to_path_buf())
            .unwrap_or_default();
        let title = match kind {
            ThreadKind::FolioAgent => "New thread".to_owned(),
            ThreadKind::Terminal => "Terminal".to_owned(),
            ThreadKind::ExternalAgent { name, .. } | ThreadKind::AcpAgent { name, .. } => {
                name.clone()
            }
        };
        let thread = AgentThread::with_kind(ws_root.clone(), title.clone(), kind.clone());
        let thread_id = thread.id.clone();
        self.agent_panel.threads.push(thread);
        self.agent_panel.active_thread = self.agent_panel.threads.len().saturating_sub(1);
        self.agent_panel.new_thread_menu_open = false;
        self.agent_panel.threads_open = false;
        self.ensure_pty_session_for_thread(
            &thread_id,
            &title,
            kind,
            ws_root.clone(),
            Some(window),
            cx,
        );
        if let ThreadKind::AcpAgent { id, name } = kind {
            self.ensure_acp_session_for_thread(&thread_id, id, name, ws_root, cx);
        }
        self.persist_active_agent_thread();
        cx.notify();
    }

    pub(crate) fn start_agent_migration(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ws) = &mut self.workspace {
            let _ = scaffold_migration_skill(ws.root());
            let _ = ws.refresh_index();
            self.agent_panel.skills = discover_skills(ws.root());
        }
        self.migration_banner_visible = false;
        self.agent_panel.open = true;
        self.agent_panel.active_skill = Some("folio-project-migration".to_owned());
        self.agent_panel
            .threads
            .push(AgentThread::new("Migrate project to Folio"));
        self.agent_panel.active_thread = self.agent_panel.threads.len().saturating_sub(1);
        self.agent_prompt_input.update(cx, |state, cx| {
            state.set_value(
                "Analyze this workspace and restructure it into Folio's Docs-as-Code layout without losing content or assets.",
                window,
                cx,
            );
        });
        cx.notify();
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn send_agent_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.agent_panel.running {
            return;
        }
        let prompt = self.agent_prompt_input.read(cx).value().trim().to_owned();
        if prompt.is_empty() && self.agent_panel.attached_files.is_empty() {
            return;
        }
        if let Some(player) = self.voice_player.take() {
            player.stop();
        }
        self.agent_panel.playing_audio_path = None;
        let ws_root = self.workspace.as_ref().map_or_else(
            || std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            |ws| ws.root().to_path_buf(),
        );

        self.agent_prompt_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.agent_panel.mention_query = None;
        self.agent_panel.slash_query = None;

        if let Some(cmd_name) = prompt.strip_prefix('/')
            && !cmd_name.contains(char::is_whitespace)
            && self.try_handle_local_slash_command(cmd_name, window, cx)
        {
            return;
        }

        let attached_files = std::mem::take(&mut self.agent_panel.attached_files);
        let active_skill = self.agent_panel.active_skill.as_ref().and_then(|name| {
            self.agent_panel
                .skills
                .iter()
                .find(|s| &s.name == name)
                .cloned()
        });

        let prior_messages: Vec<(bool, String)> = self
            .agent_panel
            .current_thread()
            .map(|t| {
                t.entries
                    .iter()
                    .filter_map(|e| match e {
                        AgentChatEntry::User { text, .. } => Some((true, text.clone())),
                        AgentChatEntry::Assistant(text) => Some((false, text.clone())),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();

        {
            let thread = self.agent_panel.current_thread_mut();
            if thread.entries.is_empty() {
                let short: String = prompt.chars().take(34).collect();
                thread.title = short;
            }
            thread.entries.push(AgentChatEntry::User {
                text: prompt.clone(),
                files: attached_files.clone(),
            });
        }

        let thread_kind = self
            .agent_panel
            .current_thread()
            .map(|t| t.kind.clone())
            .unwrap_or_default();

        if let ThreadKind::AcpAgent { id, name } = &thread_kind {
            let thread_id = self
                .agent_panel
                .current_thread()
                .map(|t| t.id.clone())
                .unwrap_or_default();
            self.ensure_acp_session_for_thread(&thread_id, id, name, ws_root, cx);
            if let Some(session) = self.acp_sessions.get(&thread_id) {
                self.agent_panel.running = true;
                self.agent_panel.pulse_tick = 0;
                self.agent_panel.turn_started_epoch = Some(now_epoch_secs());
                self.agent_cancel = Some(Arc::clone(&session.cancelled));
                session.send_prompt_with_attachments(prompt, attached_files);
            }
            cx.notify();
            return;
        }

        if !matches!(thread_kind, ThreadKind::FolioAgent) {
            return;
        }

        let extra_context = self.build_agent_extra_context(cx);
        self.agent_panel.attach_diagnostics = false;
        self.agent_panel.attach_selection = false;
        self.agent_panel.attach_git = false;
        self.agent_panel.model_picker_open = false;

        let req = AgentTurnRequest {
            workspace_root: ws_root,
            provider: self.resolve_agent_provider_config(),
            mode: self.agent_panel.mode,
            prior_messages,
            prompt,
            attached_files,
            extra_context,
            active_skill,
            available_skills: self.agent_panel.skills.clone(),
        };

        let (event_tx, event_rx) = std::sync::mpsc::channel();
        let (perm_tx, perm_rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.agent_event_rx = Some(event_rx);
        self.agent_perm_tx = Some(perm_tx);
        self.agent_cancel = Some(Arc::clone(&cancel));
        self.agent_panel.running = true;
        self.agent_panel.pulse_tick = 0;
        self.agent_panel.turn_started_epoch = Some(now_epoch_secs());

        std::thread::spawn(move || {
            run_agent_turn(&req, &event_tx, &perm_rx, &cancel);
        });

        self.agent_poll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(80))
                    .await;
                let keep_going = this.update(cx, Self::poll_agent_events).unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
        cx.notify();
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn poll_agent_events(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(rx) = &self.agent_event_rx else {
            return false;
        };
        let events: Vec<AgentEvent> = rx.try_iter().collect();
        if events.is_empty() {
            if self.agent_panel.running {
                self.agent_panel.pulse_tick = self.agent_panel.pulse_tick.wrapping_add(1);
                cx.notify();
            }
            return self.agent_panel.running || !self.acp_sessions.is_empty();
        }

        let mut finished = false;
        for ev in events {
            match ev {
                AgentEvent::AcpReady {
                    session_id,
                    models,
                    current_model_id,
                    modes,
                    current_mode_id,
                    config_options,
                    tier,
                    capabilities,
                } => {
                    let thread = self.agent_panel.current_thread_mut();
                    thread.acp_connecting = false;
                    thread.acp_auth_prompt = None;
                    thread.acp_session_id = Some(session_id);
                    thread.acp_models = models;
                    thread.acp_current_model = current_model_id;
                    thread.acp_modes = modes;
                    thread.acp_current_mode = current_mode_id;
                    thread.acp_config_options = config_options;
                    thread.acp_tier = tier;
                    thread.acp_capabilities = capabilities;
                    self.agent_panel.running = false;
                    self.persist_active_agent_thread();
                }
                AgentEvent::AcpForked { session_id } => {
                    let thread = self.agent_panel.current_thread_mut();
                    thread.acp_session_id = Some(session_id.clone());
                    thread.entries.push(AgentChatEntry::Assistant(format!(
                        "Forked into new ACP session `{session_id}`."
                    )));
                    self.persist_active_agent_thread();
                }
                AgentEvent::AcpPlanUpdated(entries) => {
                    self.agent_panel.current_thread_mut().acp_plan = entries;
                }
                AgentEvent::AcpModeUpdated(mode_id) => {
                    self.agent_panel.current_thread_mut().acp_current_mode = Some(mode_id);
                }
                AgentEvent::AcpConfigOptionsUpdated(opts) => {
                    self.agent_panel.current_thread_mut().acp_config_options = opts;
                }
                AgentEvent::AcpUserDelta(delta) => {
                    let entries = &mut self.agent_panel.current_thread_mut().entries;
                    if let Some(AgentChatEntry::User { text: existing, .. }) = entries.last_mut() {
                        existing.push_str(&delta);
                    } else {
                        entries.push(AgentChatEntry::User {
                            text: delta,
                            files: Vec::new(),
                        });
                    }
                }
                AgentEvent::AcpSessionTitleUpdated(title) => {
                    self.agent_panel.current_thread_mut().title = title;
                }
                AgentEvent::AcpSessionsListed(sessions) => {
                    self.agent_panel.acp_remote_sessions = sessions;
                }
                AgentEvent::AcpAuthRequired {
                    agent_name,
                    methods,
                } => {
                    let thread = self.agent_panel.current_thread_mut();
                    thread.acp_connecting = false;
                    thread.acp_auth_prompt = Some((agent_name, methods));
                    self.agent_panel.running = false;
                }
                AgentEvent::AssistantDelta(delta) => {
                    let entries = &mut self.agent_panel.current_thread_mut().entries;
                    if let Some(AgentChatEntry::Assistant(existing)) = entries.last_mut() {
                        existing.push_str(&delta);
                    } else {
                        entries.push(AgentChatEntry::Assistant(delta));
                    }
                }
                AgentEvent::ThoughtDelta(delta) => {
                    let entries = &mut self.agent_panel.current_thread_mut().entries;
                    if let Some(AgentChatEntry::Thought { text, .. }) = entries.last_mut() {
                        text.push_str(&delta);
                    } else {
                        entries.push(AgentChatEntry::Thought {
                            text: delta,
                            collapsed: true,
                        });
                    }
                }
                AgentEvent::AcpCommandsUpdated(cmds) => {
                    self.agent_panel.current_thread_mut().acp_commands = cmds;
                }
                AgentEvent::TokenUsage {
                    input_tokens,
                    output_tokens,
                } => {
                    let thread = self.agent_panel.current_thread_mut();
                    thread.input_tokens = thread.input_tokens.saturating_add(input_tokens);
                    thread.output_tokens = thread.output_tokens.saturating_add(output_tokens);
                }
                AgentEvent::ToolStarted { id, name, summary } => {
                    self.agent_panel
                        .current_thread_mut()
                        .entries
                        .push(AgentChatEntry::ToolCall {
                            id,
                            name,
                            summary,
                            ok: None,
                            output: String::new(),
                            expanded: false,
                            diff: None,
                        });
                }
                AgentEvent::ToolFinished {
                    id,
                    ok,
                    output,
                    file_diff,
                    ..
                } => {
                    self.agent_panel.pending_permission = None;
                    for entry in self
                        .agent_panel
                        .current_thread_mut()
                        .entries
                        .iter_mut()
                        .rev()
                    {
                        if let AgentChatEntry::ToolCall {
                            id: cid,
                            ok: cok,
                            output: cout,
                            diff: cdiff,
                            ..
                        } = entry
                            && cid == &id
                        {
                            *cok = Some(ok);
                            *cout = output;
                            *cdiff = file_diff;
                            break;
                        }
                    }
                }
                AgentEvent::PermissionRequired { id, command } => {
                    self.agent_panel.pending_permission = Some((id, command));
                }
                AgentEvent::CheckpointUpdated(cp) => {
                    self.agent_panel.current_thread_mut().checkpoint = Some(cp);
                }
                AgentEvent::TurnFinished => {
                    let worked = self
                        .agent_panel
                        .turn_started_epoch
                        .map(|s| now_epoch_secs().saturating_sub(s));
                    self.agent_panel.current_thread_mut().last_worked_secs = worked;
                    self.agent_panel.running = false;
                    self.agent_panel.turn_started_epoch = None;
                    self.agent_panel.pending_permission = None;
                    finished = true;
                }
                AgentEvent::Error(err) => {
                    self.agent_panel.running = false;
                    self.agent_panel.turn_started_epoch = None;
                    self.agent_panel.pending_permission = None;
                    let thread = self.agent_panel.current_thread_mut();
                    thread.acp_connecting = false;
                    thread.entries.push(AgentChatEntry::Error(err));
                    finished = true;
                }
            }
        }

        if finished && let Some(ws) = &mut self.workspace {
            let _ = ws.refresh_index();
            let entries = ws
                .entries()
                .map(|entry| (entry.id().clone(), entry.relative_path().to_path_buf()))
                .chain(
                    ws.asset_paths()
                        .map(|path| (DocumentId::from_path(path), path.clone())),
                );
            self.file_tree = FileTree::from_entries(entries);
            let report = inspect_workspace_structure(ws.root());
            if report.is_folio_compliant {
                self.migration_banner_visible = false;
            }
            self.refresh_git_data(cx);
            self.persist_active_agent_thread();
        }

        cx.notify();
        let acp_active = !self.acp_sessions.is_empty();
        !finished || acp_active
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn ensure_acp_session_for_thread(
        &mut self,
        thread_id: &str,
        agent_id: &str,
        agent_name: &str,
        ws_root: PathBuf,
        cx: &mut Context<Self>,
    ) {
        if self.acp_sessions.contains_key(thread_id) {
            return;
        }
        let Some(agent) = self
            .agent_panel
            .acp_registry
            .iter()
            .find(|a| a.id == agent_id)
            .cloned()
        else {
            self.agent_panel
                .current_thread_mut()
                .entries
                .push(AgentChatEntry::Error(format!(
                    "ACP agent '{agent_id}' not found in registry."
                )));
            return;
        };
        let Some(cmd) = resolve_installed_acp_command(&agent) else {
            self.agent_panel
                .current_thread_mut()
                .entries
                .push(AgentChatEntry::Error(format!(
                    "ACP agent '{}' is not installed. Install it in Settings → Agent.",
                    agent.name
                )));
            return;
        };

        let cwd = if ws_root.as_os_str().is_empty() {
            std::env::current_dir()
                .or_else(|_| dirs::home_dir().ok_or(()))
                .unwrap_or_else(|()| PathBuf::from("."))
        } else {
            ws_root
        };

        let resume_session_id = self
            .agent_panel
            .threads
            .iter_mut()
            .find(|t| t.id == thread_id)
            .and_then(|thread| {
                thread.acp_connecting = true;
                thread.acp_auth_prompt = None;
                thread.acp_session_id.clone()
            });

        let (event_tx, event_rx) = std::sync::mpsc::channel();
        let (perm_tx, perm_rx) = std::sync::mpsc::channel();
        self.agent_event_rx = Some(event_rx);
        self.agent_perm_tx = Some(perm_tx);

        let mcp_servers: Vec<serde_json::Value> = self
            .config
            .agent
            .mcp_servers
            .iter()
            .filter_map(|srv| {
                if let Some(url) = &srv.url {
                    Some(serde_json::json!({ "type": "http", "name": srv.name, "url": url }))
                } else {
                    srv.command.as_ref().map(|cmd| {
                        serde_json::json!({
                            "name": srv.name,
                            "command": cmd,
                            "args": srv.args,
                            "env": []
                        })
                    })
                }
            })
            .collect();
        let additional_directories: Vec<PathBuf> = self
            .config
            .agent
            .additional_directories
            .iter()
            .map(PathBuf::from)
            .collect();
        let options = AcpSessionOptions {
            resume_session_id,
            system_prompt_append: Some(
                "You are running inside Folio IDE. Respect the Folio workspace layout (src/, assets/, typst/, templates/, folio.toml) and verify Typst builds when editing .typ files."
                    .to_owned(),
            ),
            additional_directories,
            mcp_servers,
            auto_review: self.config.agent.auto_review,
        };
        let handle =
            AcpSessionHandle::spawn_with_options(cmd, &cwd, agent_name, options, event_tx, perm_rx);
        self.agent_cancel = Some(Arc::clone(&handle.cancelled));
        self.acp_sessions.insert(thread_id.to_owned(), handle);

        self.agent_poll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(80))
                    .await;
                let keep_going = this.update(cx, Self::poll_agent_events).unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
    }

    pub(crate) fn restore_agent_checkpoint(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let Some(cp) = self.agent_panel.current_thread_mut().checkpoint.take() else {
            return;
        };
        if restore_checkpoint(ws.root(), &cp).is_ok() {
            let _ = ws.refresh_index();
            let entries = ws
                .entries()
                .map(|entry| (entry.id().clone(), entry.relative_path().to_path_buf()))
                .chain(
                    ws.asset_paths()
                        .map(|path| (DocumentId::from_path(path), path.clone())),
                );
            self.file_tree = FileTree::from_entries(entries);
            self.refresh_git_data(cx);
            self.persist_active_agent_thread();
        }
        cx.notify();
    }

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

    #[expect(clippy::too_many_lines)]
    pub(crate) fn build_agent_panel_callbacks(cx: &mut Context<Self>) -> AgentPanelCallbacks {
        let entity = cx.entity();
        let ent_sel = entity.clone();
        let ent_kind = entity.clone();
        let ent_perm = entity.clone();
        let ent_skill = entity.clone();
        let ent_attach = entity.clone();
        let ent_remove = entity.clone();
        let ent_pick_model = entity.clone();
        let ent_diff = entity.clone();
        let ent_auth_acp = entity.clone();
        let ent_acp_model = entity.clone();
        let ent_acp_mode = entity.clone();
        let ent_expand = entity.clone();
        let ent_slash = entity.clone();
        let ent_copy = entity.clone();
        let ent_work_group = entity.clone();
        let ent_acp_cfg = entity.clone();
        let ent_hover_model = entity.clone();
        let ent_hover_usage = entity.clone();
        let ent_resume_acp = entity.clone();
        let ent_preview_img = entity.clone();
        let ent_voice_play = entity;

        AgentPanelCallbacks {
            close: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.open = false;
                this.agent_panel.new_thread_menu_open = false;
                this.agent_panel.settings_menu_open = false;
                cx.notify();
            })),
            open_settings: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.new_thread_menu_open = false;
                this.agent_panel.settings_menu_open = false;
                this.settings_category = SettingsCategory::Agent;
                this.agent_settings_tab = AgentSettingsTab::AcpRegistry;
                this.settings_open = true;
                cx.notify();
            })),
            toggle_threads: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.threads_open = !this.agent_panel.threads_open;
                this.agent_panel.new_thread_menu_open = false;
                this.agent_panel.settings_menu_open = false;
                cx.notify();
            })),
            toggle_new_menu: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.new_thread_menu_open = !this.agent_panel.new_thread_menu_open;
                this.agent_panel.settings_menu_open = false;
                cx.notify();
            })),
            start_thread_kind: Box::new(move |kind: ThreadKind, win, app| {
                ent_kind.update(app, |this, cx| {
                    this.start_new_agent_thread_kind(&kind, win, cx);
                });
            }),
            select_persisted_thread: Box::new(move |id: String, win, app| {
                ent_sel.update(app, |this, cx| {
                    this.select_persisted_agent_thread(&id, win, cx);
                });
            }),
            send_or_stop: Box::new(cx.listener(|this, _, window, cx| {
                if this.agent_panel.running {
                    let tid = this
                        .agent_panel
                        .current_thread()
                        .map(|t| t.id.clone())
                        .unwrap_or_default();
                    if let Some(session) = this.acp_sessions.get(&tid) {
                        session.cancel();
                    } else if let Some(cancel) = &this.agent_cancel {
                        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                } else {
                    this.send_agent_prompt(window, cx);
                }
            })),
            restore_checkpoint: Box::new(cx.listener(Self::restore_agent_checkpoint)),
            respond_permission: Box::new(move |allowed: bool, _, app| {
                ent_perm.update(app, |this, cx| {
                    if let Some(tx) = &this.agent_perm_tx {
                        let _ = tx.send(allowed);
                    }
                    this.agent_panel.pending_permission = None;
                    cx.notify();
                });
            }),
            toggle_skill: Box::new(move |name: String, _, app| {
                ent_skill.update(app, |this, cx| {
                    if this.agent_panel.active_skill.as_deref() == Some(name.as_str()) {
                        this.agent_panel.active_skill = None;
                    } else {
                        this.agent_panel.active_skill = Some(name);
                    }
                    cx.notify();
                });
            }),
            attach_file: Box::new(move |path: PathBuf, window, app| {
                ent_attach.update(app, |this, cx| {
                    if !this.agent_panel.attached_files.contains(&path) {
                        this.agent_panel.attached_files.push(path);
                    }
                    this.agent_panel.mention_query = None;
                    let current = this.agent_prompt_input.read(cx).value().to_string();
                    if let Some(at_pos) = current.rfind('@') {
                        let trimmed = current[..at_pos].to_owned();
                        this.agent_prompt_input.update(cx, |state, cx| {
                            state.set_value(&trimmed, window, cx);
                        });
                    }
                    cx.notify();
                });
            }),
            remove_attached_file: Box::new(move |idx: usize, _, app| {
                ent_remove.update(app, |this, cx| {
                    if idx < this.agent_panel.attached_files.len() {
                        this.agent_panel.attached_files.remove(idx);
                        cx.notify();
                    }
                });
            }),
            toggle_mode: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.mode = match this.agent_panel.mode {
                    AgentMode::Write => AgentMode::Ask,
                    AgentMode::Ask => AgentMode::Write,
                };
                cx.notify();
            })),
            toggle_model_picker: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.model_picker_open = !this.agent_panel.model_picker_open;
                this.agent_panel.mode_picker_open = false;
                this.agent_panel.hovered_acp_model_id = None;
                this.agent_panel.hovered_usage = false;
                if this.agent_panel.model_picker_open {
                    if let Some(ThreadKind::AcpAgent { id, .. }) =
                        this.agent_panel.current_thread().map(|t| t.kind.clone())
                    {
                        this.refresh_acp_usage(&id, cx);
                    } else if matches!(
                        AgentProviderKind::from_id(&this.config.agent.provider),
                        AgentProviderKind::Ollama
                    ) {
                        this.refresh_agent_discovered_models(cx);
                    }
                }
                cx.notify();
            })),
            select_provider_model: Box::new(move |provider, model, _, app| {
                ent_pick_model.update(app, |this, cx| {
                    provider.id().clone_into(&mut this.config.agent.provider);
                    this.config.agent.model = model;
                    this.agent_panel.model_picker_open = false;
                    this.agent_panel.discovered_models.clear();
                    this.persist_config();
                    cx.notify();
                });
            }),
            toggle_diagnostics_ctx: Box::new(cx.listener(|this, _, window, cx| {
                this.agent_panel.attach_diagnostics = !this.agent_panel.attach_diagnostics;
                this.agent_panel.mention_query = None;
                let current = this.agent_prompt_input.read(cx).value().to_string();
                if let Some(at_pos) = current.rfind('@') {
                    let trimmed = current[..at_pos].to_owned();
                    this.agent_prompt_input.update(cx, |state, cx| {
                        state.set_value(&trimmed, window, cx);
                    });
                }
                cx.notify();
            })),
            toggle_selection_ctx: Box::new(cx.listener(|this, _, window, cx| {
                this.agent_panel.attach_selection = !this.agent_panel.attach_selection;
                this.agent_panel.mention_query = None;
                let current = this.agent_prompt_input.read(cx).value().to_string();
                if let Some(at_pos) = current.rfind('@') {
                    let trimmed = current[..at_pos].to_owned();
                    this.agent_prompt_input.update(cx, |state, cx| {
                        state.set_value(&trimmed, window, cx);
                    });
                }
                cx.notify();
            })),
            open_tool_diff: Box::new(move |rel, before, after, _, app| {
                ent_diff.update(app, |this, cx| {
                    this.open_agent_tool_diff(&rel, &before, &after, cx);
                });
            }),
            compact_thread: Box::new(cx.listener(|this, _, _, cx| {
                this.compact_active_agent_thread(cx);
            })),
            authenticate_acp: Box::new(move |method_id: String, _, app| {
                ent_auth_acp.update(app, |this, cx| {
                    let tid = this
                        .agent_panel
                        .current_thread()
                        .map(|t| t.id.clone())
                        .unwrap_or_default();
                    if let Some(session) = this.acp_sessions.get(&tid) {
                        let thread = this.agent_panel.current_thread_mut();
                        thread.acp_connecting = true;
                        thread.acp_auth_prompt = None;
                        session.authenticate(method_id);
                        cx.notify();
                    }
                });
            }),
            login_acp_terminal: Box::new(cx.listener(|this, _, win, cx| {
                this.start_new_agent_thread_kind(&ThreadKind::Terminal, win, cx);
            })),
            select_acp_model: Box::new(move |model_id: String, _, app| {
                ent_acp_model.update(app, |this, cx| {
                    let tid = this
                        .agent_panel
                        .current_thread()
                        .map(|t| t.id.clone())
                        .unwrap_or_default();
                    if let Some(session) = this.acp_sessions.get(&tid) {
                        session.set_model(model_id.clone());
                    }
                    this.agent_panel.current_thread_mut().acp_current_model = Some(model_id);
                    this.agent_panel.model_picker_open = false;
                    cx.notify();
                });
            }),
            toggle_mode_picker: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.mode_picker_open = !this.agent_panel.mode_picker_open;
                if this.agent_panel.mode_picker_open {
                    this.agent_panel.model_picker_open = false;
                    this.agent_panel.mention_query = None;
                    this.agent_panel.slash_query = None;
                }
                cx.notify();
            })),
            select_acp_mode: Box::new(move |mode_id: String, _, app| {
                ent_acp_mode.update(app, |this, cx| {
                    let tid = this
                        .agent_panel
                        .current_thread()
                        .map(|t| t.id.clone())
                        .unwrap_or_default();
                    if let Some(session) = this.acp_sessions.get(&tid) {
                        session.set_mode(mode_id.clone());
                    }
                    this.agent_panel.current_thread_mut().acp_current_mode = Some(mode_id);
                    this.agent_panel.mode_picker_open = false;
                    cx.notify();
                });
            }),
            toggle_entry_expand: Box::new(move |idx: usize, _, app| {
                ent_expand.update(app, |this, cx| {
                    if let Some(entry) = this.agent_panel.current_thread_mut().entries.get_mut(idx)
                    {
                        match entry {
                            AgentChatEntry::Thought { collapsed, .. } => *collapsed = !*collapsed,
                            AgentChatEntry::ToolCall { expanded, .. } => *expanded = !*expanded,
                            _ => {}
                        }
                        cx.notify();
                    }
                });
            }),
            toggle_git_ctx: Box::new(cx.listener(|this, _, window, cx| {
                this.agent_panel.attach_git = !this.agent_panel.attach_git;
                this.agent_panel.mention_query = None;
                let current = this.agent_prompt_input.read(cx).value().to_string();
                if let Some(at_pos) = current.rfind('@') {
                    let trimmed = current[..at_pos].to_owned();
                    this.agent_prompt_input.update(cx, |state, cx| {
                        state.set_value(&trimmed, window, cx);
                    });
                }
                cx.notify();
            })),
            run_slash_command: Box::new(move |cmd_name: String, window, app| {
                ent_slash.update(app, |this, cx| {
                    this.agent_panel.slash_query = None;
                    if this.try_handle_local_slash_command(&cmd_name, window, cx) {
                        this.agent_prompt_input.update(cx, |state, cx| {
                            state.set_value("", window, cx);
                        });
                    } else {
                        this.agent_prompt_input.update(cx, |state, cx| {
                            state.set_value(format!("/{cmd_name} "), window, cx);
                        });
                    }
                    cx.notify();
                });
            }),
            copy_text: Box::new(move |text: String, _, app| {
                ent_copy.update(app, |_, cx| {
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                });
            }),
            toggle_work_group: Box::new(move |group_start: usize, _, app| {
                ent_work_group.update(app, |this, cx| {
                    let set = &mut this.agent_panel.current_thread_mut().expanded_work_groups;
                    if !set.remove(&group_start) {
                        set.insert(group_start);
                    }
                    cx.notify();
                });
            }),
            toggle_attach_menu: Box::new(cx.listener(|this, _, _, cx| {
                if this.agent_panel.mention_query.is_some() {
                    this.agent_panel.mention_query = None;
                } else {
                    this.agent_panel.mention_query = Some(String::new());
                    this.agent_panel.mention_selected_idx = 0;
                }
                this.agent_panel.slash_query = None;
                this.agent_panel.model_picker_open = false;
                this.agent_panel.mode_picker_open = false;
                cx.notify();
            })),
            set_acp_config_option: Box::new(move |config_id: String, value: String, _, app| {
                ent_acp_cfg.update(app, |this, cx| {
                    let tid = this
                        .agent_panel
                        .current_thread()
                        .map(|t| t.id.clone())
                        .unwrap_or_default();
                    if let Some(session) = this.acp_sessions.get(&tid) {
                        session.set_config_option(config_id.clone(), value.clone());
                    }
                    let thread = this.agent_panel.current_thread_mut();
                    if let Some(opt) = thread
                        .acp_config_options
                        .iter_mut()
                        .find(|o| o.id == config_id)
                    {
                        opt.current_value = value;
                    }
                    if config_id == "model" || config_id == "thought_level" {
                        this.agent_panel.model_picker_open = false;
                        this.agent_panel.hovered_acp_model_id = None;
                        this.agent_panel.hovered_usage = false;
                    } else if config_id == "mode" {
                        this.agent_panel.mode_picker_open = false;
                    }
                    cx.notify();
                });
            }),
            hover_acp_model: Box::new(move |model_id: Option<String>, _, app| {
                ent_hover_model.update(app, |this, cx| {
                    if this.agent_panel.hovered_acp_model_id != model_id
                        || (model_id.is_some() && this.agent_panel.hovered_usage)
                    {
                        this.agent_panel.hovered_acp_model_id = model_id;
                        if this.agent_panel.hovered_acp_model_id.is_some() {
                            this.agent_panel.hovered_usage = false;
                        }
                        cx.notify();
                    }
                });
            }),
            hover_usage: Box::new(move |hovered: bool, _, app| {
                ent_hover_usage.update(app, |this, cx| {
                    if this.agent_panel.hovered_usage != hovered
                        || (hovered && this.agent_panel.hovered_acp_model_id.is_some())
                    {
                        this.agent_panel.hovered_usage = hovered;
                        if hovered {
                            this.agent_panel.hovered_acp_model_id = None;
                        }
                        cx.notify();
                    }
                });
            }),
            toggle_settings_menu: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.settings_menu_open = !this.agent_panel.settings_menu_open;
                this.agent_panel.new_thread_menu_open = false;
                cx.notify();
            })),
            logout_acp: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.settings_menu_open = false;
                this.agent_panel.model_picker_open = false;
                let tid = this
                    .agent_panel
                    .current_thread()
                    .map(|t| t.id.clone())
                    .unwrap_or_default();
                if let Some(session) = this.acp_sessions.get(&tid) {
                    let thread = this.agent_panel.current_thread_mut();
                    thread.acp_connecting = true;
                    thread.acp_session_id = None;
                    thread.acp_models.clear();
                    thread.acp_current_model = None;
                    thread.acp_config_options.clear();
                    thread.acp_tier = None;
                    session.logout();
                    cx.notify();
                }
            })),
            fork_acp_session: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.settings_menu_open = false;
                let tid = this
                    .agent_panel
                    .current_thread()
                    .map(|t| t.id.clone())
                    .unwrap_or_default();
                if let Some(session) = this.acp_sessions.get(&tid) {
                    session.fork();
                    cx.notify();
                }
            })),
            open_external_url: Box::new(|url: String, _, app| {
                app.open_url(&url);
            }),
            toggle_plan_expand: Box::new(cx.listener(|this, _, _, cx| {
                let thread = this.agent_panel.current_thread_mut();
                thread.plan_expanded = !thread.plan_expanded;
                cx.notify();
            })),
            resume_acp_session: Box::new(move |summary, _, app| {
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
                    this.agent_panel.threads_open = false;
                    if let ThreadKind::AcpAgent { id, name } = active_kind {
                        this.ensure_acp_session_for_thread(&thread_id, &id, &name, ws_root, cx);
                    }
                    this.persist_active_agent_thread();
                    cx.notify();
                });
            }),
            toggle_voice_recording: Box::new(cx.listener(|this, _, _, cx| {
                this.toggle_agent_voice_recording(cx);
            })),
            discard_voice_recording: Box::new(cx.listener(|this, _, _, cx| {
                this.discard_agent_voice_recording(cx);
            })),
            composer_key_down: Box::new(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if this.try_paste_clipboard_attachments(&ev.keystroke, cx) {
                    cx.stop_propagation();
                }
            })),
            preview_attached_image: Box::new(move |path: PathBuf, _, app| {
                ent_preview_img.update(app, |this, cx| {
                    this.preview_image_path = Some(path);
                    cx.notify();
                });
            }),
            toggle_voice_playback: Box::new(move |path: PathBuf, _, app| {
                ent_voice_play.update(app, |this, cx| {
                    this.toggle_agent_voice_playback(path, cx);
                });
            }),
            cycle_voice_device: Box::new(cx.listener(|this, _, _, cx| {
                this.cycle_agent_voice_device(cx);
            })),
        }
    }

    pub(crate) fn try_handle_local_slash_command(
        &mut self,
        cmd_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match cmd_name.trim().to_ascii_lowercase().as_str() {
            "compact" => {
                self.compact_active_agent_thread(cx);
                true
            }
            "clear" => {
                self.agent_panel.current_thread_mut().entries.clear();
                cx.notify();
                true
            }
            "new" => {
                let kind = self
                    .agent_panel
                    .current_thread()
                    .map(|t| t.kind.clone())
                    .unwrap_or_default();
                self.start_new_agent_thread_kind(&kind, window, cx);
                true
            }
            "write" => {
                self.agent_panel.mode = AgentMode::Write;
                cx.notify();
                true
            }
            "ask" => {
                self.agent_panel.mode = AgentMode::Ask;
                cx.notify();
                true
            }
            _ => false,
        }
    }

    pub(crate) fn build_agent_extra_context(&self, cx: &Context<Self>) -> Option<String> {
        let mut sections = Vec::new();
        if self.agent_panel.attach_diagnostics {
            let unified = self.unified_diagnostics();
            if unified.is_empty() {
                sections.push("### Attached @diagnostics\nNo compiler diagnostics.".to_owned());
            } else {
                use std::fmt::Write as _;
                let mut text = String::from("### Attached @diagnostics\n");
                for d in unified.iter().take(20) {
                    let _ = writeln!(
                        text,
                        "- {}:{}:{} [{:?} / {}] ({:?}): {}",
                        d.doc_id,
                        d.start_line,
                        d.start_col,
                        d.source,
                        d.code,
                        d.severity,
                        d.message
                    );
                }
                sections.push(text);
            }
        }
        if self.agent_panel.attach_selection
            && let Some(editor) = self.focused_editor()
        {
            let content = editor.read(cx).value().to_string();
            let excerpt: String = content.chars().take(2500).collect();
            let label = self
                .active_doc()
                .map_or_else(|| "active editor".to_owned(), |d| d.as_str().to_owned());
            sections.push(format!(
                "### Attached @selection ({label})\n```\n{excerpt}\n```"
            ));
        }
        if self.agent_panel.attach_git
            && let Some(ws) = &self.workspace
            && let Ok(out) = std::process::Command::new("git")
                .arg("diff")
                .current_dir(ws.root())
                .output()
        {
            let diff_text = String::from_utf8_lossy(&out.stdout);
            let excerpt: String = diff_text.chars().take(3500).collect();
            if !excerpt.trim().is_empty() {
                sections.push(format!("### Attached @git diff\n```diff\n{excerpt}\n```"));
            }
        }
        if sections.is_empty() {
            None
        } else {
            Some(sections.join("\n\n"))
        }
    }

    pub(crate) fn open_agent_tool_diff(
        &mut self,
        rel: &Path,
        before: &str,
        after: &str,
        cx: &mut Context<Self>,
    ) {
        let patch = build_simple_unified_diff(rel, before, after);
        let files = DiffFile::parse(&patch).unwrap_or_default();
        self.diff_state.update(cx, |state, cx| {
            state.set_files(files, cx);
        });
        self.selected_commit = None;
        self.settings_open = false;
        self.active_diff = Some(ActiveDiff {
            path: rel.to_path_buf(),
            staged: false,
            label: format!("Agent edit: {}", rel.display()).into(),
        });
        cx.notify();
    }

    pub(crate) fn compact_active_agent_thread(&mut self, cx: &mut Context<Self>) {
        use std::fmt::Write as _;
        let thread = self.agent_panel.current_thread_mut();
        if thread.entries.len() <= 2 {
            return;
        }
        let mut summary = String::from("Compacted thread summary:\n");
        for entry in &thread.entries {
            match entry {
                AgentChatEntry::User { text, .. } => {
                    let short: String = text.chars().take(120).collect();
                    let _ = writeln!(summary, "- User: {short}");
                }
                AgentChatEntry::Assistant(text) => {
                    let short: String = text.chars().take(160).collect();
                    let _ = writeln!(summary, "- Assistant: {short}");
                }
                AgentChatEntry::ToolCall {
                    name, summary: s, ..
                } => {
                    let _ = writeln!(summary, "- Tool {name}: {s}");
                }
                AgentChatEntry::Thought { .. } | AgentChatEntry::Error(_) => {}
            }
        }
        thread.entries = vec![AgentChatEntry::Assistant(summary)];
        thread.input_tokens = 0;
        thread.output_tokens = 0;
        cx.notify();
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
                let installed: BTreeSet<String> = manifest
                    .agents
                    .iter()
                    .filter(|a| resolve_installed_acp_command(a).is_some())
                    .map(|a| a.id.clone())
                    .collect();
                (manifest.agents, installed)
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
                        Ok((agents, installed)) => {
                            shell.agent_panel.acp_registry = agents;
                            shell.agent_panel.installed_acp_ids = installed;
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

    pub(crate) fn toggle_agent_voice_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(recorder) = self.voice_recorder.take() {
            let wav_path = recorder.stop_and_save();
            self.agent_panel.voice_recording = false;
            self.agent_panel.voice_started_epoch = None;
            self.agent_panel.voice_levels = [0.15; 7];
            if wav_path.is_file() && !self.agent_panel.attached_files.contains(&wav_path) {
                self.agent_panel.attached_files.push(wav_path);
            }
            cx.notify();
            return;
        }

        let devices = crate::agent::audio::list_input_devices();
        if self.agent_panel.selected_voice_device.is_none()
            && let Some(usb_mic) = devices.iter().find(|d| {
                let l = d.to_ascii_lowercase();
                l.contains("fifine")
                    || l.contains("omkara")
                    || l.contains("yeti")
                    || l.contains("rode")
            })
        {
            self.agent_panel.selected_voice_device = Some(usb_mic.clone());
        }
        self.agent_panel.voice_input_devices = devices;

        let wav_path = std::env::temp_dir().join(format!("folio-voice-{}.wav", now_epoch_secs()));
        match crate::agent::audio::VoiceRecorderHandle::start(
            wav_path,
            self.agent_panel.selected_voice_device.as_deref(),
        ) {
            Ok(recorder) => {
                self.voice_recorder = Some(recorder);
                self.agent_panel.voice_recording = true;
                self.agent_panel.voice_started_epoch = Some(now_epoch_secs());
                self.agent_panel.voice_levels = [0.12; 7];
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(33))
                            .await;
                        let keep_going = this
                            .update(cx, |shell, cx| {
                                let Some(ref rec) = shell.voice_recorder else {
                                    return false;
                                };
                                if !shell.agent_panel.voice_recording {
                                    return false;
                                }
                                let rms = (rec.rms_level() * 5.5).clamp(0.06, 1.0);
                                let prev = shell.agent_panel.voice_levels;
                                for i in 0..6 {
                                    shell.agent_panel.voice_levels[i] =
                                        prev[i] * 0.45 + prev[i + 1] * 0.55;
                                }
                                shell.agent_panel.voice_levels[6] = prev[6] * 0.35 + rms * 0.65;
                                cx.notify();
                                true
                            })
                            .unwrap_or(false);
                        if !keep_going {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(err) => {
                self.agent_panel
                    .current_thread_mut()
                    .entries
                    .push(AgentChatEntry::Error(format!(
                        "Voice recording unavailable: {err}"
                    )));
            }
        }
        cx.notify();
    }

    pub(crate) fn cycle_agent_voice_device(&mut self, cx: &mut Context<Self>) {
        let devices = crate::agent::audio::list_input_devices();
        if devices.is_empty() {
            return;
        }
        let next = match self.agent_panel.selected_voice_device.as_deref() {
            Some(cur) => {
                let idx = devices.iter().position(|d| d == cur).unwrap_or(0);
                devices[(idx + 1) % devices.len()].clone()
            }
            None => devices[0].clone(),
        };
        self.agent_panel.selected_voice_device = Some(next);
        self.agent_panel.voice_input_devices = devices;
        if let Some(old) = self.voice_recorder.take() {
            old.discard();
            self.agent_panel.voice_recording = false;
            self.toggle_agent_voice_recording(cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn discard_agent_voice_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(recorder) = self.voice_recorder.take() {
            recorder.discard();
        }
        self.agent_panel.voice_recording = false;
        self.agent_panel.voice_started_epoch = None;
        self.agent_panel.voice_levels = [0.15; 7];
        cx.notify();
    }

    pub(crate) fn toggle_agent_voice_playback(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let was_same = self.agent_panel.playing_audio_path.as_ref() == Some(&path);
        if let Some(player) = self.voice_player.take() {
            player.stop();
        }
        self.agent_panel.playing_audio_path = None;
        if was_same {
            cx.notify();
            return;
        }

        if let Ok(player) = crate::agent::audio::VoicePlayerHandle::play(&path) {
            self.voice_player = Some(player);
            self.agent_panel.playing_audio_path = Some(path);
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(90))
                        .await;
                    let keep_going = this
                        .update(cx, |shell, cx| {
                            if let Some(ref player) = shell.voice_player
                                && !player.is_finished()
                            {
                                shell.agent_panel.voice_anim_tick =
                                    shell.agent_panel.voice_anim_tick.wrapping_add(1);
                                cx.notify();
                                return true;
                            }
                            shell.voice_player = None;
                            shell.agent_panel.playing_audio_path = None;
                            cx.notify();
                            false
                        })
                        .unwrap_or(false);
                    if !keep_going {
                        break;
                    }
                }
            })
            .detach();
        }
        cx.notify();
    }

    pub(crate) fn agent_workspace_files(&self) -> Vec<PathBuf> {
        self.workspace
            .as_ref()
            .map(|ws| {
                ws.entries()
                    .map(|e| e.relative_path().to_path_buf())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(crate) fn clear_at_mention_suffix(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.agent_prompt_input.read(cx).value().to_string();
        if let Some(at_pos) = current.rfind('@') {
            let trimmed = current[..at_pos].to_owned();
            self.agent_prompt_input.update(cx, |state, cx| {
                state.set_value(&trimmed, window, cx);
            });
        }
    }

    pub(crate) fn move_popover_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let step = |cur: usize, len: usize| -> usize {
            let cur = cur.min(len - 1);
            if delta >= 0 {
                (cur + delta.unsigned_abs()) % len
            } else {
                (cur + len - (delta.unsigned_abs() % len)) % len
            }
        };
        if let Some(query) = self.agent_panel.mention_query.as_deref() {
            let files = self.agent_workspace_files();
            let len = filtered_mention_items(query, &files, &self.agent_panel.skills).len();
            if len > 0 {
                self.agent_panel.mention_selected_idx =
                    step(self.agent_panel.mention_selected_idx, len);
                cx.notify();
            }
        } else if let Some(query) = self.agent_panel.slash_query.as_deref() {
            let acp_cmds = self
                .agent_panel
                .current_thread()
                .map_or(&[][..], |t| t.acp_commands.as_slice());
            let len = filtered_slash_commands(query, acp_cmds).len();
            if len > 0 {
                self.agent_panel.slash_selected_idx =
                    step(self.agent_panel.slash_selected_idx, len);
                cx.notify();
            }
        }
    }

    pub(crate) fn confirm_mention_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(query) = self.agent_panel.mention_query.clone() else {
            return false;
        };
        let files = self.agent_workspace_files();
        let items = filtered_mention_items(&query, &files, &self.agent_panel.skills);
        let Some(item) = items
            .get(
                self.agent_panel
                    .mention_selected_idx
                    .min(items.len().saturating_sub(1)),
            )
            .cloned()
        else {
            return false;
        };

        match item.kind {
            MentionItemKind::Diagnostics => {
                self.agent_panel.attach_diagnostics = !self.agent_panel.attach_diagnostics;
            }
            MentionItemKind::Selection => {
                self.agent_panel.attach_selection = !self.agent_panel.attach_selection;
            }
            MentionItemKind::Git => {
                self.agent_panel.attach_git = !self.agent_panel.attach_git;
            }
            MentionItemKind::Skill(name) => {
                self.agent_panel.active_skill =
                    if self.agent_panel.active_skill.as_deref() == Some(name.as_str()) {
                        None
                    } else {
                        Some(name)
                    };
            }
            MentionItemKind::File(path) => {
                if !self.agent_panel.attached_files.contains(&path) {
                    self.agent_panel.attached_files.push(path);
                }
            }
        }
        self.agent_panel.mention_query = None;
        self.agent_panel.mention_selected_idx = 0;
        self.clear_at_mention_suffix(window, cx);
        cx.notify();
        true
    }

    pub(crate) fn confirm_slash_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(query) = self.agent_panel.slash_query.clone() else {
            return false;
        };
        let cmd_name = {
            let acp_cmds = self
                .agent_panel
                .current_thread()
                .map_or(&[][..], |t| t.acp_commands.as_slice());
            let items = filtered_slash_commands(&query, acp_cmds);
            let Some((name, _, _)) = items.get(
                self.agent_panel
                    .slash_selected_idx
                    .min(items.len().saturating_sub(1)),
            ) else {
                return false;
            };
            (*name).to_owned()
        };

        self.agent_panel.slash_query = None;
        self.agent_panel.slash_selected_idx = 0;
        if self.try_handle_local_slash_command(&cmd_name, window, cx) {
            self.agent_prompt_input.update(cx, |state, cx| {
                state.set_value("", window, cx);
            });
        } else {
            self.agent_prompt_input.update(cx, |state, cx| {
                state.set_value(format!("/{cmd_name} "), window, cx);
            });
        }
        cx.notify();
        true
    }

    pub(crate) fn try_paste_clipboard_attachments(
        &mut self,
        keystroke: &Keystroke,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_paste = keystroke.key.eq_ignore_ascii_case("v")
            && (keystroke.modifiers.control || keystroke.modifiers.platform)
            && !keystroke.modifiers.alt;
        if !is_paste {
            return false;
        }
        let mut attached_any = false;
        if let Some(item) = cx.read_from_clipboard() {
            for (idx, entry) in item.entries().iter().enumerate() {
                match entry {
                    gpui_kit::ClipboardEntry::Image(img) => {
                        let ext = match img.format() {
                            gpui_kit::ImageFormat::Jpeg => "jpg",
                            gpui_kit::ImageFormat::Webp => "webp",
                            gpui_kit::ImageFormat::Gif => "gif",
                            _ => "png",
                        };
                        let path = std::env::temp_dir()
                            .join(format!("folio-paste-{}-{idx}.{ext}", now_epoch_secs()));
                        if std::fs::write(&path, img.bytes()).is_ok() {
                            self.agent_panel.attached_files.push(path);
                            attached_any = true;
                        }
                    }
                    gpui_kit::ClipboardEntry::ExternalPaths(ext_paths) => {
                        for p in ext_paths.paths() {
                            if p.is_file() && !self.agent_panel.attached_files.contains(p) {
                                self.agent_panel.attached_files.push(p.clone());
                                attached_any = true;
                            }
                        }
                    }
                    gpui_kit::ClipboardEntry::String(_) => {}
                }
            }
        }
        if !attached_any {
            for path in read_platform_clipboard_attachments() {
                if !self.agent_panel.attached_files.contains(&path) {
                    self.agent_panel.attached_files.push(path);
                    attached_any = true;
                }
            }
        }
        if attached_any {
            cx.notify();
        }
        attached_any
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

    pub(crate) fn select_persisted_agent_thread(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pos) = self.agent_panel.threads.iter().position(|t| t.id == id) {
            self.agent_panel.active_thread = pos;
        } else if let Some(saved) = self
            .agent_panel
            .thread_store
            .threads
            .iter()
            .find(|t| t.id == id)
            .cloned()
        {
            let mut thread = AgentThread::with_kind(saved.workspace_root, saved.title, saved.kind);
            thread.id = saved.id;
            thread.acp_session_id = saved.acp_session_id;
            for (is_user, text) in saved.messages {
                if is_user {
                    thread.entries.push(AgentChatEntry::User {
                        text,
                        files: Vec::new(),
                    });
                } else {
                    thread.entries.push(AgentChatEntry::Assistant(text));
                }
            }
            self.agent_panel.threads.push(thread);
            self.agent_panel.active_thread = self.agent_panel.threads.len().saturating_sub(1);
        }
        if let Some(active) = self.agent_panel.current_thread().cloned() {
            self.ensure_pty_session_for_thread(
                &active.id,
                &active.title,
                &active.kind,
                active.workspace_root.clone(),
                Some(window),
                cx,
            );
            if let ThreadKind::AcpAgent { id, name } = active.kind {
                self.ensure_acp_session_for_thread(
                    &active.id,
                    &id,
                    &name,
                    active.workspace_root,
                    cx,
                );
            }
        }
        self.agent_panel.threads_open = false;
        cx.notify();
    }

}

pub(crate) fn extract_at_mention_query(input: &str) -> Option<String> {
    let pos = input.rfind('@')?;
    let before_ok = pos == 0 || input.as_bytes()[pos - 1].is_ascii_whitespace();
    if !before_ok {
        return None;
    }
    let query = &input[pos + 1..];
    if query.contains(char::is_whitespace) {
        return None;
    }
    Some(query.to_owned())
}

pub(crate) fn extract_slash_query(input: &str) -> Option<String> {
    let trimmed = input.trim_start();
    let rest = trimmed.strip_prefix('/')?;
    if rest.contains(char::is_whitespace) {
        return None;
    }
    Some(rest.to_owned())
}

pub(crate) fn build_simple_unified_diff(rel: &Path, before: &str, after: &str) -> String {
    use std::fmt::Write as _;

    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();
    let path_str = rel.to_string_lossy();
    let mut patch = format!(
        "diff --git a/{path_str} b/{path_str}\n--- a/{path_str}\n+++ b/{path_str}\n@@ -1,{} +1,{} @@\n",
        before_lines.len().max(1),
        after_lines.len().max(1)
    );
    for line in before_lines {
        let _ = writeln!(patch, "-{line}");
    }
    for line in after_lines {
        let _ = writeln!(patch, "+{line}");
    }
    patch
}

#[cfg(target_os = "linux")]
pub(crate) fn read_platform_clipboard_attachments() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let types_out = std::process::Command::new("wl-paste")
        .arg("--list-types")
        .output();
    if let Ok(list) = types_out
        && list.status.success()
    {
        let types = String::from_utf8_lossy(&list.stdout);
        for (mime, ext) in [
            ("image/png", "png"),
            ("image/jpeg", "jpg"),
            ("image/webp", "webp"),
            ("image/gif", "gif"),
        ] {
            if types.lines().any(|l| l.trim() == mime)
                && let Ok(img) = std::process::Command::new("wl-paste")
                    .args(["--no-newline", "--type", mime])
                    .output()
                && img.status.success()
                && !img.stdout.is_empty()
            {
                let path =
                    std::env::temp_dir().join(format!("folio-paste-{}.{ext}", now_epoch_secs()));
                if std::fs::write(&path, &img.stdout).is_ok() {
                    out.push(path);
                    return out;
                }
            }
        }
        if types.lines().any(|l| l.trim() == "text/uri-list")
            && let Ok(uris) = std::process::Command::new("wl-paste")
                .args(["--no-newline", "--type", "text/uri-list"])
                .output()
            && uris.status.success()
        {
            for line in String::from_utf8_lossy(&uris.stdout).lines() {
                let trimmed = line.trim();
                if let Some(raw_path) = trimmed.strip_prefix("file://") {
                    let path = PathBuf::from(raw_path);
                    if path.is_file() {
                        out.push(path);
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }
    // X11 fallback via xclip if Wayland wl-paste wasn't available.
    for (mime, ext) in [("image/png", "png"), ("image/jpeg", "jpg")] {
        if let Ok(img) = std::process::Command::new("xclip")
            .args(["-selection", "clipboard", "-t", mime, "-o"])
            .output()
            && img.status.success()
            && !img.stdout.is_empty()
        {
            let path = std::env::temp_dir().join(format!("folio-paste-{}.{ext}", now_epoch_secs()));
            if std::fs::write(&path, &img.stdout).is_ok() {
                out.push(path);
                return out;
            }
        }
    }
    out
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn read_platform_clipboard_attachments() -> Vec<PathBuf> {
    // macOS and Windows populate GPUI's native ClipboardEntry::Image / ExternalPaths directly.
    Vec::new()
}
