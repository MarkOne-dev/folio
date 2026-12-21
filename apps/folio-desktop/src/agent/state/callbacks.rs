//! Presentation/application state for the Agent bounded context.

use crate::agent::AgentSettingsTab;
use crate::agent::panel::{
    AgentChatEntry, AgentPanelCallbacks, AgentThread,
};
use crate::shell::settings::views::SettingsCategory;
use crate::shell::FolioShell;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::threads::ThreadKind;
use folio_agent::infrastructure::tools::AgentMode;
use gpui_kit::gpui::{Context, KeyDownEvent};
use std::path::PathBuf;

impl FolioShell {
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
            toggle_skills_popover: Box::new(cx.listener(|this, _, _, cx| {
                this.skills_drawer_open = !this.skills_drawer_open;
                if this.skills_drawer_open
                    && let Some(ws) = &this.workspace
                {
                    this.agent_panel.skills =
                        folio_agent::infrastructure::skills::discover_skills(ws.root());
                }
                cx.notify();
            })),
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
            authenticate_acp: Box::new(move |method_id: String, win, app| {
                ent_auth_acp.update(app, |this, cx| {
                    let thread = this.agent_panel.current_thread().cloned();
                    let matched_method = thread.as_ref().and_then(|t| {
                        t.acp_auth_prompt
                            .as_ref()
                            .and_then(|(_, methods)| methods.iter().find(|m| m.id == method_id))
                            .cloned()
                    });
                    if let Some(method) = matched_method
                        && let Some(launch) = method.terminal_auth_command()
                    {
                        let fallback_cmd = thread.as_ref().and_then(|t| {
                            if let ThreadKind::AcpAgent { id, .. } = &t.kind {
                                this.agent_panel
                                    .acp_registry
                                    .iter()
                                    .find(|a| a.id == *id)
                                    .and_then(folio_extensions::infrastructure::acp_registry::resolve_installed_acp_command)
                                    .map(|r| r.program.to_string_lossy().into_owned())
                            } else {
                                None
                            }
                        });
                        if let Some(cmd) = launch.command.or(fallback_cmd) {
                            let mut parts: Vec<String> = launch
                                .env
                                .into_iter()
                                .map(|(k, v)| {
                                    format!("{k}='{}'", v.replace('\'', "'\"'\"'"))
                                })
                                .collect();
                            parts.push(
                                folio_agent::infrastructure::threads::build_cli_launch_command(
                                    &cmd,
                                    &launch.args,
                                    None,
                                    None,
                                ),
                            );
                            let full_cmd = parts.join(" ");
                            this.launch_terminal_auth_command(&method.name, full_cmd, win, cx);
                            return;
                        }
                    }

                    let tid = thread.map(|t| t.id).unwrap_or_default();
                    if let Some(session) = this.acp_sessions.get(&tid) {
                        let thread_mut = this.agent_panel.current_thread_mut();
                        thread_mut.acp_connecting = true;
                        thread_mut.acp_auth_prompt = None;
                        session.authenticate(method_id);
                        cx.notify();
                    }
                });
            }),
            login_acp_terminal: Box::new(cx.listener(|this, _, win, cx| {
                let active_thread = this.agent_panel.current_thread().cloned();
                if let Some(t) = active_thread
                    && let ThreadKind::AcpAgent { id, name } = &t.kind
                    && id == "cursor"
                    && let Some(resolved) = this
                        .agent_panel
                        .acp_registry
                        .iter()
                        .find(|a| a.id == *id)
                        .and_then(folio_extensions::infrastructure::acp_registry::resolve_installed_acp_command)
                {
                    let program = resolved.program.to_string_lossy().into_owned();
                    let cmd = folio_agent::infrastructure::threads::build_cli_launch_command(
                        &program,
                        &["login".to_owned()],
                        None,
                        None,
                    );
                    this.launch_terminal_auth_command(&format!("Login ({name})"), cmd, win, cx);
                    return;
                }
                this.start_new_agent_thread_kind(&ThreadKind::Terminal, win, cx);
            })),
            cancel_acp_connect: Box::new(cx.listener(|this, _, _, cx| {
                let thread_snap = this.agent_panel.current_thread().cloned();
                if let Some(t) = thread_snap {
                    if let Some(handle) = this.acp_sessions.remove(&t.id) {
                        handle.abort();
                    }
                    let thread_mut = this.agent_panel.current_thread_mut();
                    thread_mut.acp_connecting = false;
                    this.agent_panel.running = false;
                    if let ThreadKind::AcpAgent { id, name } = &t.kind {
                        this.ensure_acp_session_for_thread(
                            &t.id,
                            id,
                            name,
                            t.workspace_root.clone(),
                            cx,
                        );
                    }
                    cx.notify();
                }
            })),
            trust_acp_workspace_terminal: Box::new(cx.listener(|this, _, win, cx| {
                this.trust_active_workspace(cx);
                let active_thread = this.agent_panel.current_thread().cloned();
                if let Some(t) = active_thread
                    && let ThreadKind::AcpAgent { id, name } = &t.kind
                    && let Some(resolved) = this
                        .agent_panel
                        .acp_registry
                        .iter()
                        .find(|a| a.id == *id)
                        .and_then(folio_extensions::infrastructure::acp_registry::resolve_installed_acp_command)
                {
                    let program = resolved.program.to_string_lossy().into_owned();
                    let cmd = folio_agent::infrastructure::threads::build_cli_launch_command(
                        &program,
                        &[],
                        None,
                        None,
                    );
                    this.launch_terminal_auth_command(&format!("Trust ({name})"), cmd, win, cx);
                    return;
                }
                this.start_new_agent_thread_kind(&ThreadKind::Terminal, win, cx);
            })),
            select_acp_model: Box::new(move |model_id: String, _, app| {
                ent_acp_model.update(app, |this, cx| {
                    let thread_snap = this.agent_panel.current_thread();
                    let tid = thread_snap.map(|t| t.id.clone()).unwrap_or_default();
                    let config_model_id = thread_snap.and_then(|t| {
                        t.acp_models.is_empty().then(|| {
                            t.acp_config_options
                                .iter()
                                .find(|o| o.id == "model" || o.category.as_deref() == Some("model"))
                                .map(|o| o.id.clone())
                        })?
                    });
                    if let Some(session) = this.acp_sessions.get(&tid) {
                        if let Some(cfg_id) = config_model_id {
                            session.set_config_option(cfg_id, model_id.clone());
                        } else {
                            session.set_model(model_id.clone());
                        }
                    }
                    let thread_mut = this.agent_panel.current_thread_mut();
                    if let Some(cfg_opt) = thread_mut
                        .acp_config_options
                        .iter_mut()
                        .find(|o| o.id == "model" || o.category.as_deref() == Some("model"))
                    {
                        cfg_opt.current_value.clone_from(&model_id);
                    }
                    thread_mut.acp_current_model = Some(model_id);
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
            send_terminal_ctrl_c: Box::new(cx.listener(|this, _, _, cx| {
                if let Some(tid) = this.agent_panel.current_thread().map(|t| t.id.clone())
                    && let Some(s) = this.pty_sessions.get_mut(&tid)
                {
                    s.write_bytes(b"\x03");
                    cx.notify();
                }
            })),
            restart_terminal_thread: Box::new(cx.listener(|this, _, win, cx| {
                if let Some(tid) = this.agent_panel.current_thread().map(|t| t.id.clone()) {
                    this.restart_pty_session(&tid, win, cx);
                }
            })),
        }
    }

}
