//! Presentation/application state for the Agent bounded context.

use crate::agent::panel::{
    AgentChatEntry, AgentThread,
};
use crate::authoring::file_tree::FileTree;
use crate::shell::FolioShell;
use crate::vcs::ActiveDiff;
use folio_agent::application::migration::inspect_workspace_structure;
use folio_agent::application::runtime::{AgentEvent, AgentTurnRequest, run_agent_turn};
use folio_agent::infrastructure::acp::{AcpSessionHandle, AcpSessionOptions};
use folio_agent::infrastructure::skills::{
    discover_skills, scaffold_builtin_skill, scaffold_migration_skill,
};
use folio_agent::infrastructure::threads::{
    PersistedThread, ThreadKind, detect_external_agents, now_epoch_secs, probe_cli_version,
};
use folio_agent::infrastructure::tools::{AgentMode, restore_checkpoint};
use folio_extensions::infrastructure::acp_registry::resolve_installed_acp_command;
use folio_kernel::DocumentId;
use gpui_kit::component::diff::DiffFile;
use gpui_kit::gpui::{ClickEvent, Context, Window};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::voice_mentions::build_simple_unified_diff;

impl FolioShell {
    pub(crate) fn toggle_agent_panel(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.agent_panel.open = !self.agent_panel.open;
        if self.agent_panel.open
            && let Some(ws) = &self.workspace
        {
            self.agent_panel.skills = discover_skills(ws.root());
            self.refresh_external_agents(cx);
        }
        cx.notify();
    }

    pub(crate) fn refresh_external_agents(&mut self, cx: &mut Context<Self>) {
        self.agent_panel.external_agents =
            detect_external_agents(&self.config.agent.external_agents);
        let probes: Vec<(String, PathBuf)> = self
            .agent_panel
            .external_agents
            .iter()
            .filter_map(|a| {
                a.resolved_path
                    .as_ref()
                    .map(|p| (a.command.clone(), p.clone()))
            })
            .collect();
        if probes.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let results = cx
                .background_executor()
                .spawn(async move {
                    probes
                        .into_iter()
                        .filter_map(|(cmd, path)| probe_cli_version(&path).map(|v| (cmd, v)))
                        .collect::<Vec<(String, String)>>()
                })
                .await;
            if results.is_empty() {
                return;
            }
            let _ = this.update(cx, |shell, cx| {
                for (cmd, ver) in results {
                    if let Some(agent) = shell
                        .agent_panel
                        .external_agents
                        .iter_mut()
                        .find(|a| a.command == cmd)
                    {
                        agent.version = Some(ver);
                    }
                }
                cx.notify();
            });
        })
        .detach();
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

    pub(crate) fn send_diagnostics_to_active_agent(
        &mut self,
        diagnostics_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let trimmed = diagnostics_text.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(ws) = &mut self.workspace {
            let _ = scaffold_builtin_skill(ws.root(), "folio-fix-diagnostics");
            let _ = ws.refresh_index();
            self.agent_panel.skills = discover_skills(ws.root());
        }
        let prompt = format!(
            "Use the folio-fix-diagnostics skill (.agents/skills/folio-fix-diagnostics/SKILL.md) to fix the following error(s)/warning(s):\n\n{trimmed}"
        );

        self.agent_panel.open = true;
        self.agent_panel.active_skill = Some("folio-fix-diagnostics".to_owned());

        let active_thread = self.agent_panel.current_thread().cloned();
        if let Some(active) = active_thread
            && matches!(
                active.kind,
                ThreadKind::ExternalAgent { .. } | ThreadKind::Terminal
            )
        {
            if let Some(session) = self.pty_sessions.get_mut(&active.id) {
                let bracketed = format!("\x1b[200~{prompt}\x1b[201~");
                session.write_bytes(bracketed.as_bytes());
                session.focus_handle.focus(window, cx);
            }
            cx.write_to_clipboard(gpui_kit::gpui::ClipboardItem::new_string(prompt));
            cx.notify();
            return;
        }

        self.agent_prompt_input.update(cx, |state, cx| {
            state.set_value(prompt, window, cx);
        });
        cx.notify();
    }

    pub(crate) fn toggle_migration_menu(
        &mut self,
        _: &ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.migration_menu_open = !self.migration_menu_open;
        cx.notify();
    }

    pub(crate) fn start_agent_migration_with(
        &mut self,
        kind: &ThreadKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ws_root = if let Some(ws) = &mut self.workspace {
            let _ = scaffold_migration_skill(ws.root());
            let _ = ws.refresh_index();
            self.agent_panel.skills = discover_skills(ws.root());
            ws.root().to_path_buf()
        } else {
            PathBuf::new()
        };
        self.migration_banner_visible = false;
        self.migration_menu_open = false;
        self.agent_panel.open = true;

        let title = match kind {
            ThreadKind::FolioAgent => "Migrate project to Folio".to_owned(),
            ThreadKind::Terminal => "Migrate (Terminal CLI)".to_owned(),
            ThreadKind::ExternalAgent { name, .. } | ThreadKind::AcpAgent { name, .. } => {
                format!("Migrate ({name})")
            }
        };
        let thread = AgentThread::with_kind(ws_root.clone(), title.clone(), kind.clone());
        let thread_id = thread.id.clone();
        self.agent_panel.threads.push(thread);
        self.agent_panel.active_thread = self.agent_panel.threads.len().saturating_sub(1);
        self.agent_panel.new_thread_menu_open = false;
        self.agent_panel.threads_open = false;

        let migration_prompt = "Use the folio-project-migration skill (.agents/skills/folio-project-migration/SKILL.md) to audit this workspace, ask me which engine/structure I want to use, and restructure it without losing content or assets.";

        self.ensure_pty_session_for_thread_with_prompt(
            &thread_id,
            &title,
            kind,
            ws_root.clone(),
            Some(migration_prompt),
            Some(window),
            cx,
        );
        if let ThreadKind::AcpAgent { id, name } = kind {
            self.ensure_acp_session_for_thread(&thread_id, id, name, ws_root, cx);
        }

        if matches!(kind, ThreadKind::FolioAgent | ThreadKind::AcpAgent { .. }) {
            self.agent_panel.active_skill = Some("folio-project-migration".to_owned());
            self.agent_prompt_input.update(cx, |state, cx| {
                state.set_value(migration_prompt, window, cx);
            });
        }
        self.persist_active_agent_thread();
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
