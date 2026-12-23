//! Skills catalog, detail sheet, guardrails delegation, and snapshot rollback handlers.

use crate::agent::state::SkillDetailState;
use crate::authoring::file_tree::FileTree;
use crate::shell::FolioShell;
use folio_agent::application::guardrails::{
    WorkspaceGuardSnapshot, build_adapt_skill_prompt_for_locale, build_structure_repair_prompt,
};
use folio_agent::application::migration::inspect_workspace_structure;
use folio_agent::infrastructure::skills::{
    FOLIO_SKILLS_REPO, SkillsShSearchItem, discover_skills, fetch_full_skill_markdown,
    fetch_popular_skills_sh, hydrate_skills_sh_descriptions_batch, install_remote_skill,
    install_skill_from_repo, remove_workspace_skill, save_cached_descriptions, search_skills_sh,
    sync_remote_skills_manifest,
};
use folio_agent::infrastructure::threads::ThreadKind;
use gpui_kit::component::WindowExt as _;
use gpui_kit::gpui::{ClipboardItem, Context, Window, px};
use std::path::PathBuf;

impl FolioShell {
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
                shell.skills_sh_searching = false;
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
                            shell.skills_sh_status =
                                Some("No skills found on skills.sh.".to_owned());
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
        self.skills_install_progress
            .insert(key.clone(), (20.0, format!("Fetching {}…", item.name)));
        self.skills_sh_status = Some(format!("Installing {}…", item.name));
        cx.notify();

        let key_tick = key.clone();
        let name_tick = item.name.clone();
        cx.spawn(async move |this, cx| {
            for (pct, label) in [
                (50.0, format!("Downloading {name_tick}…")),
                (85.0, format!("Writing .agents/skills/{name_tick}…")),
            ] {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(450))
                    .await;
                let keep_going = this
                    .update(cx, |shell, cx| {
                        if !shell.skills_sh_installing.contains(&key_tick) {
                            return false;
                        }
                        shell
                            .skills_install_progress
                            .insert(key_tick.clone(), (pct, label));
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

        cx.spawn(async move |this, cx| {
            let source = item.source.clone();
            let skill_id_for_install = item.skill_id.clone();
            let name = item.name.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    install_skill_from_repo(&ws_root, &source, &skill_id_for_install)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.skills_sh_installing.remove(&key);
                shell.skills_install_progress.remove(&key);
                match res {
                    Ok(_) => {
                        if let Some(ws) = &mut shell.workspace {
                            let _ = ws.refresh_index();
                            shell.agent_panel.skills = discover_skills(ws.root());
                        }
                        shell.skills_sh_status =
                            Some(format!("Installed {name} into .agents/skills/"));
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

    pub(crate) fn dispatch_prompt_to_active_agent(
        &mut self,
        prompt: String,
        active_skill: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ws_root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) {
            self.external_agent_snapshot = Some(WorkspaceGuardSnapshot::capture(&ws_root));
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
            cx.write_to_clipboard(ClipboardItem::new_string(prompt));
            cx.notify();
            return;
        }

        self.agent_prompt_input.update(cx, |state, cx| {
            state.set_value(prompt, window, cx);
        });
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
            if let Err(err) = install_remote_skill(ws.root(), "folio-fix-diagnostics") {
                self.status_error = Some(format!("Could not install folio-fix-diagnostics: {err}"));
            }
            let _ = ws.refresh_index();
            self.agent_panel.skills = discover_skills(ws.root());
        }
        let prompt = format!(
            "Use the folio-fix-diagnostics skill (.agents/skills/folio-fix-diagnostics/SKILL.md) to fix the following error(s)/warning(s):\n\n{trimmed}"
        );
        self.dispatch_prompt_to_active_agent(
            prompt,
            Some("folio-fix-diagnostics".to_owned()),
            window,
            cx,
        );
    }

    pub(crate) fn send_structure_repair_to_active_agent(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ws_root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) else {
            return;
        };
        let prompt = build_structure_repair_prompt(&ws_root);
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
        let prompt = build_adapt_skill_prompt_for_locale(
            &ws_root,
            skill_name,
            self.adapt_prompt_locale,
        );
        self.dispatch_prompt_to_active_agent(prompt, Some(skill_name.to_owned()), window, cx);
    }

    pub(crate) fn revert_external_agent_snapshot(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = self.external_agent_snapshot.take() else {
            return;
        };
        match snapshot.restore() {
            Ok(_) => {
                if let Some(ws) = &mut self.workspace {
                    let _ = ws.refresh_index();
                    self.file_tree = FileTree::from_workspace(ws);
                    let report = inspect_workspace_structure(ws.root());
                    self.migration_banner_visible = !report.is_folio_compliant;
                    self.sync_explorer_tree(cx);
                }
            }
            Err(err) => {
                self.status_error = Some(format!("Could not revert workspace snapshot: {err}"));
            }
        }
        cx.notify();
    }
}
