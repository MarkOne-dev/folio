//! Presentation/application state for the Agent bounded context.

use crate::agent::panel::{
    AgentChatEntry, AgentThread,
};
use crate::agent::state::SkillDetailState;
use crate::authoring::file_tree::FileTree;
use crate::shell::FolioShell;
use crate::vcs::ActiveDiff;
use folio_agent::infrastructure::skills::{
    FOLIO_SKILLS_REPO, SkillsShSearchItem, discover_skills, fetch_full_skill_markdown,
    fetch_popular_skills_sh, hydrate_skills_sh_descriptions_batch, install_remote_skill,
    install_skill_from_repo, remove_workspace_skill, save_cached_descriptions,
    scaffold_migration_skill, search_skills_sh, sync_remote_skills_manifest,
};
use folio_agent::infrastructure::threads::{
    PersistedThread, ThreadKind, detect_external_agents, now_epoch_secs, probe_cli_version,
};
use folio_agent::infrastructure::tools::{AgentMode, restore_checkpoint};
use folio_kernel::DocumentId;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::diff::DiffFile;
use gpui_kit::gpui::{ClickEvent, Context, Window, px};
use std::path::{Path, PathBuf};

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

    pub(crate) fn refresh_remote_skills_catalog(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let (manifest_res, popular) = cx
                .background_executor()
                .spawn(async move {
                    let m = sync_remote_skills_manifest();
                    let p = fetch_popular_skills_sh();
                    (m, p)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if manifest_res.is_ok() {
                    let root = shell
                        .workspace
                        .as_ref()
                        .map_or_else(PathBuf::new, |ws| ws.root().to_path_buf());
                    shell.agent_panel.skills = discover_skills(&root);
                }
                if shell.skills_sh_results.is_empty() && !popular.is_empty() {
                    shell.skills_sh_results = popular;
                }
                shell.hydrate_skills_sh_descriptions(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn hydrate_skills_sh_descriptions(&self, cx: &mut Context<Self>) {
        let missing: Vec<SkillsShSearchItem> = self
            .skills_sh_results
            .iter()
            .filter(|item| !self.skills_sh_descriptions.contains_key(&item.id))
            .take(12)
            .cloned()
            .collect();
        if missing.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move { hydrate_skills_sh_descriptions_batch(&missing, 12) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                for (id, desc) in fetched {
                    shell.skills_sh_descriptions.insert(id, desc);
                }
                save_cached_descriptions(&shell.skills_sh_descriptions);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn install_folio_remote_skill(&mut self, skill_name: &str, cx: &mut Context<Self>) {
        let Some(ws) = &mut self.workspace else {
            self.skills_sh_status = Some("Open a workspace before installing a skill.".to_owned());
            cx.notify();
            return;
        };
        match install_remote_skill(ws.root(), skill_name) {
            Ok(_) => {
                let _ = ws.refresh_index();
                self.agent_panel.skills = discover_skills(ws.root());
                self.skills_sh_status = Some(format!("Installed {skill_name} into .agents/skills/"));
            }
            Err(err) => {
                self.skills_sh_status = Some(format!("Install failed for {skill_name}: {err}"));
            }
        }
        cx.notify();
    }

    pub(crate) fn open_skill_detail(
        &mut self,
        key: String,
        source_repo: Option<String>,
        skill_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.expanded_skill_id = Some(key.clone());
        cx.notify();

        let shell_weak = cx.entity().downgrade();
        let on_close_weak = shell_weak.clone();
        window.open_sheet(cx, move |sheet, _window, cx| {
            let sheet = sheet
                .size(px(580.0))
                .overlay_closable(true)
                .on_close({
                    let on_close_weak = on_close_weak.clone();
                    move |_, _, cx| {
                        let _ = on_close_weak.update(cx, |shell, cx| {
                            shell.expanded_skill_id = None;
                            cx.notify();
                        });
                    }
                });
            if let Some(shell_entity) = shell_weak.upgrade() {
                Self::populate_skill_detail_sheet(sheet, &shell_entity, cx)
            } else {
                sheet.title("Skill Details")
            }
        });

        let has_local_body = self.agent_panel.skills.iter().any(|s| {
            (key == format!("local:installed:{}", s.name) || key == format!("local:folio:{}", s.name))
                && !s.body.trim().is_empty()
        });
        if has_local_body {
            return;
        }

        if matches!(
            self.expanded_skill_bodies.get(&key),
            Some(SkillDetailState::Loaded(_) | SkillDetailState::Loading)
        ) {
            return;
        }

        self.expanded_skill_bodies
            .insert(key.clone(), SkillDetailState::Loading);
        cx.notify();

        let repo = source_repo.unwrap_or_else(|| FOLIO_SKILLS_REPO.to_owned());
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { fetch_full_skill_markdown(&repo, &skill_id) })
                .await;
            let state = match res {
                Ok(markdown) => SkillDetailState::Loaded(markdown),
                Err(err) => SkillDetailState::Unavailable(err.to_string()),
            };
            let _ = this.update(cx, |shell, cx| {
                shell.expanded_skill_bodies.insert(key, state);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn search_skills_sh_catalog(&mut self, cx: &mut Context<Self>) {
        let query = self.skills_sh_query_input.read(cx).value().trim().to_owned();
        if query.is_empty() {
            self.skills_sh_results.clear();
            self.skills_sh_status = None;
            cx.notify();
            return;
        }
        self.skills_settings_tab = crate::agent::state::SkillsSettingsTab::SkillsSh;
        self.skills_sh_searching = true;
        self.skills_sh_status = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { search_skills_sh(&query, 24) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.skills_sh_searching = false;
                match res {
                    Ok(items) => {
                        if items.is_empty() {
                            shell.skills_sh_status = Some("No skills found on skills.sh.".to_owned());
                        }
                        shell.skills_sh_results = items;
                        shell.hydrate_skills_sh_descriptions(cx);
                    }
                    Err(err) => {
                        shell.skills_sh_status = Some(format!("skills.sh search failed: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn install_skills_sh_entry(
        &mut self,
        item: SkillsShSearchItem,
        cx: &mut Context<Self>,
    ) {
        let Some(ws_root) = self.workspace.as_ref().map(|w| w.root().to_path_buf()) else {
            self.skills_sh_status = Some("Open a workspace before installing a skill.".to_owned());
            cx.notify();
            return;
        };
        let key = item.id.clone();
        if self.skills_sh_installing.contains(&key) {
            return;
        }
        self.skills_sh_installing.insert(key.clone());
        self.skills_sh_status = Some(format!("Installing {}…", item.name));
        cx.notify();

        cx.spawn(async move |this, cx| {
            let source = item.source.clone();
            let skill_id = item.skill_id.clone();
            let skill_id_for_install = skill_id.clone();
            let name = item.name.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    install_skill_from_repo(&ws_root, &source, &skill_id_for_install)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.skills_sh_installing.remove(&key);
                match res {
                    Ok(_) => {
                        if let Some(ws) = &mut shell.workspace {
                            let _ = ws.refresh_index();
                            shell.agent_panel.skills = discover_skills(ws.root());
                        }
                        shell.skills_sh_status = Some(format!("Installed {name} into .agents/skills/"));
                    }
                    Err(err) => {
                        shell.skills_sh_status = Some(format!("Install failed for {name}: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn uninstall_workspace_skill(
        &mut self,
        skill_name: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        if let Err(err) = remove_workspace_skill(ws.root(), skill_name) {
            self.skills_sh_status = Some(format!("Remove failed: {err}"));
            cx.notify();
            return;
        }
        let _ = ws.refresh_index();
        self.agent_panel.skills = discover_skills(ws.root());
        if self.agent_panel.active_skill.as_deref() == Some(skill_name) {
            self.agent_panel.active_skill = None;
        }
        self.skills_sh_status = Some(format!("Removed {skill_name} from workspace."));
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
            self.external_agent_snapshot = Some(
                folio_agent::application::guardrails::WorkspaceGuardSnapshot::capture(ws.root()),
            );
            if let Err(err) = install_remote_skill(ws.root(), "folio-fix-diagnostics") {
                self.status_error = Some(format!("Could not install folio-fix-diagnostics: {err}"));
            }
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
    }

    fn dispatch_prompt_to_active_agent(
        &mut self,
        prompt: String,
        active_skill: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ws_root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) {
            self.external_agent_snapshot = Some(
                folio_agent::application::guardrails::WorkspaceGuardSnapshot::capture(&ws_root),
            );
        }
        self.agent_panel.open = true;
        if let Some(skill) = active_skill {
            self.agent_panel.active_skill = Some(skill);
        }

        if let Some(active) = self.agent_panel.current_thread().cloned()
            && matches!(
                active.kind,
                ThreadKind::ExternalAgent { .. } | ThreadKind::Terminal
            )
            && let Some(session) = self.pty_sessions.get_mut(&active.id)
        {
            let bracketed = format!("\x1b[200~{prompt}\x1b[201~");
            session.write_bytes(bracketed.as_bytes());
            session.focus_handle.focus(window, cx);
            cx.write_to_clipboard(gpui_kit::gpui::ClipboardItem::new_string(prompt));
            cx.notify();
            return;
        }

        self.agent_prompt_input.update(cx, |state, cx| {
            state.set_value(prompt, window, cx);
        });
        cx.notify();
    }

    pub(crate) fn send_structure_repair_to_active_agent(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ws_root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) else {
            return;
        };
        let prompt = folio_agent::application::guardrails::build_structure_repair_prompt(&ws_root);
        self.dispatch_prompt_to_active_agent(
            prompt,
            Some("folio-project-migration".to_owned()),
            window,
            cx,
        );
    }

    pub(crate) fn adapt_skill_to_folio(
        &mut self,
        skill_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ws_root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) else {
            return;
        };
        let prompt =
            folio_agent::application::guardrails::build_adapt_skill_prompt(&ws_root, skill_name);
        self.dispatch_prompt_to_active_agent(
            prompt,
            Some(skill_name.to_owned()),
            window,
            cx,
        );
    }

    pub(crate) fn revert_external_agent_snapshot(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = self.external_agent_snapshot.take() else {
            return;
        };
        match snapshot.restore() {
            Ok(_) => {
                if let Some(ws) = &mut self.workspace {
                    let _ = ws.refresh_index();
                    let entries = ws
                        .entries()
                        .map(|entry| (entry.id().clone(), entry.relative_path().to_path_buf()))
                        .chain(
                            ws.asset_paths()
                                .map(|path| (DocumentId::from_path(path), path.clone())),
                        );
                    self.file_tree = FileTree::from_entries(entries);
                    let report =
                        folio_agent::application::migration::inspect_workspace_structure(ws.root());
                    self.migration_banner_visible = !report.is_folio_compliant;
                }
            }
            Err(err) => {
                self.status_error = Some(format!("Could not revert workspace snapshot: {err}"));
            }
        }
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
