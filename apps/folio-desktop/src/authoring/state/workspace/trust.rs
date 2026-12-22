//! Presentation/application state for the Authoring bounded context.

use crate::shell::FolioShell;
use folio_agent::application::migration::inspect_workspace_structure;
use folio_agent::infrastructure::hooks::ensure_workspace_cli_hooks_for_agents;
use folio_agent::infrastructure::skills::{discover_skills, ensure_essential_folio_skills};
use folio_agent::infrastructure::threads::detect_external_agents;
use gpui_kit::gpui::Context;
use std::path::Path;


impl FolioShell {
    pub(crate) fn is_workspace_trusted(&self, root: &Path) -> bool {
        self.config.general.trust_all_workspaces || self.trusted_workspaces.is_trusted(root)
    }

    #[must_use]
    pub(crate) fn is_active_workspace_trusted(&self) -> bool {
        self.workspace
            .as_ref()
            .is_some_and(|ws| self.is_workspace_trusted(ws.root()))
    }

    pub(crate) fn open_workspace_trust_modal(&mut self, cx: &mut Context<Self>) {
        self.workspace_trust_modal_open = true;
        cx.notify();
    }

    pub(crate) fn close_workspace_trust_modal(&mut self, cx: &mut Context<Self>) {
        self.workspace_trust_modal_open = false;
        cx.notify();
    }

    fn trust_path_and_activate(&mut self, trust_root: &Path, cx: &mut Context<Self>) {
        let Some(ws_root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) else {
            return;
        };
        self.trusted_workspaces.trust(trust_root);
        self.trusted_workspaces.save_default();
        self.trust_banner_dismissed = true;
        self.workspace_trust_modal_open = false;
        let report = inspect_workspace_structure(&ws_root);
        if report.is_folio_compliant {
            let custom_agents = self.config.agent.external_agents.clone();
            Self::provision_workspace_guardrails(ws_root.clone(), custom_agents, cx);
        }
        let open_docs: Vec<(std::path::PathBuf, String)> = self
            .workspace
            .as_ref()
            .map(|ws| {
                self.pane_editors
                    .values()
                    .filter_map(|pe| {
                        let doc_id = pe.doc_id.as_ref()?;
                        let text = ws.buffer(doc_id)?.text();
                        Some((ws_root.join(doc_id.as_str()), text))
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (abs_path, text) in open_docs {
            self.notify_lsp_document(&abs_path, &text, false, cx);
        }
        cx.notify();
    }

    pub(crate) fn trust_active_workspace(&mut self, cx: &mut Context<Self>) {
        let Some(ws_root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) else {
            return;
        };
        self.trust_path_and_activate(&ws_root, cx);
    }

    pub(crate) fn trust_active_workspace_parent(&mut self, cx: &mut Context<Self>) {
        let Some(parent) = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.root().parent().map(Path::to_path_buf))
        else {
            return;
        };
        self.trust_path_and_activate(&parent, cx);
    }

    pub(crate) fn revoke_active_workspace_trust(&mut self, cx: &mut Context<Self>) {
        let Some(ws_root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) else {
            return;
        };
        self.trusted_workspaces.untrust(&ws_root);
        self.trusted_workspaces.save_default();
        self.lsp_clients.clear();
        self.lsp_doc_versions.clear();
        self.trust_banner_dismissed = false;
        self.workspace_trust_modal_open = false;
        cx.notify();
    }

    pub(crate) fn clear_all_trusted_workspaces(&mut self, cx: &mut Context<Self>) {
        self.trusted_workspaces.clear();
        self.trusted_workspaces.save_default();
        self.lsp_clients.clear();
        self.lsp_doc_versions.clear();
        self.trust_banner_dismissed = false;
        self.workspace_trust_modal_open = false;
        cx.notify();
    }

    pub(super) fn provision_workspace_guardrails(
        ws_root: std::path::PathBuf,
        custom_agents: Vec<folio_settings::infrastructure::config::ExternalAgentConfig>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let installed = cx
                .background_executor()
                .spawn(async move {
                    let installed_cmds: Vec<String> = detect_external_agents(&custom_agents)
                        .into_iter()
                        .filter(|a| a.installed)
                        .map(|a| a.command)
                        .collect();
                    let _ = ensure_workspace_cli_hooks_for_agents(&ws_root, &installed_cmds);
                    let added = ensure_essential_folio_skills(&ws_root);
                    (ws_root, added)
                })
                .await;
            if !installed.1.is_empty() {
                let _ = this.update(cx, |shell, cx| {
                    shell.agent_panel.skills = discover_skills(&installed.0);
                    cx.notify();
                });
            }
        })
        .detach();
    }

}
