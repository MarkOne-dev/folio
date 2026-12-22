use folio_agent::infrastructure::threads::ThreadKind;
use crate::shell::FolioShell;
use gpui_kit::{Context, Window};

impl FolioShell {
    pub(super) fn handle_cancel_acp_connect(&mut self, cx: &mut Context<Self>) {
        let thread_snap = self.agent_panel.current_thread().cloned();
        if let Some(t) = thread_snap {
            if let Some(handle) = self.acp_sessions.remove(&t.id) {
                handle.abort();
            }
            let thread_mut = self.agent_panel.current_thread_mut();
            thread_mut.acp_connecting = false;
            self.agent_panel.running = false;
            if let ThreadKind::AcpAgent { id, name } = &t.kind {
                self.ensure_acp_session_for_thread(&t.id, id, name, t.workspace_root.clone(), cx);
            }
            cx.notify();
        }
    }

    pub(super) fn handle_trust_acp_workspace_terminal(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.trust_active_workspace(cx);
        let active_thread = self.agent_panel.current_thread().cloned();
        if let Some(t) = active_thread
            && let ThreadKind::AcpAgent { id, name } = &t.kind
            && let Some(resolved) = self
                .agent_panel
                .acp_registry
                .iter()
                .find(|a| a.id == *id)
                .and_then(folio_extensions::infrastructure::acp_registry::resolve_installed_acp_command)
        {
            let program = resolved.program.to_string_lossy().into_owned();
            let cmd = folio_agent::infrastructure::threads::build_cli_launch_command(&program, &[], None, None);
            self.launch_terminal_auth_command(&format!("Trust ({name})"), cmd, win, cx);
            return;
        }
        self.start_new_agent_thread_kind(&ThreadKind::Terminal, win, cx);
    }

    pub(super) fn handle_select_acp_model(&mut self, model_id: String, cx: &mut Context<Self>) {
        let thread_snap = self.agent_panel.current_thread();
        let tid = thread_snap.map(|t| t.id.clone()).unwrap_or_default();
        let config_model_id = thread_snap.and_then(|t| {
            t.acp_models.is_empty().then(|| {
                t.acp_config_options
                    .iter()
                    .find(|o| o.id == "model" || o.category.as_deref() == Some("model"))
                    .map(|o| o.id.clone())
            })?
        });
        if let Some(session) = self.acp_sessions.get(&tid) {
            if let Some(cfg_id) = config_model_id {
                session.set_config_option(cfg_id, model_id.clone());
            } else {
                session.set_model(model_id.clone());
            }
        }
        let thread_mut = self.agent_panel.current_thread_mut();
        if let Some(cfg_opt) = thread_mut
            .acp_config_options
            .iter_mut()
            .find(|o| o.id == "model" || o.category.as_deref() == Some("model"))
        {
            cfg_opt.current_value.clone_from(&model_id);
        }
        thread_mut.acp_current_model = Some(model_id);
        self.agent_panel.model_picker_open = false;
        cx.notify();
    }

    pub(super) fn handle_select_acp_mode(&mut self, mode_id: String, cx: &mut Context<Self>) {
        let tid = self.agent_panel.current_thread().map(|t| t.id.clone()).unwrap_or_default();
        if let Some(session) = self.acp_sessions.get(&tid) {
            session.set_mode(mode_id.clone());
        }
        self.agent_panel.current_thread_mut().acp_current_mode = Some(mode_id);
        self.agent_panel.mode_picker_open = false;
        cx.notify();
    }
}
