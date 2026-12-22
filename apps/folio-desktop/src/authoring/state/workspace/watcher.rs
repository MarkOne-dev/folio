//! Presentation/application state for the Authoring bounded context.

use crate::authoring::file_tree::FileTree;
use crate::authoring::project_search::search_workspace;
use crate::shell::FolioShell;
use folio_agent::application::migration::inspect_workspace_structure;
use folio_authoring::typst::{
    inspect_style_typ, parse_style_typ,
};
use folio_authoring::workspace::WorkspaceEvent;
use folio_kernel::{
    DocumentId,
};
use gpui_kit::gpui::{
    Context, Window,
};
use std::collections::BTreeSet;
use std::path::Path;


impl FolioShell {
    pub(crate) fn poll_workspace_watcher(&mut self, cx: &mut Context<Self>) {
        let Some(watcher) = &self.workspace_watcher else {
            return;
        };
        let events: Vec<WorkspaceEvent> = watcher.events().try_iter().collect();
        if events.is_empty() {
            return;
        }

        let mut needs_tree_refresh = false;
        let mut changed_paths = BTreeSet::new();
        for event in events {
            match event {
                WorkspaceEvent::Created(p) | WorkspaceEvent::Removed(p) => {
                    needs_tree_refresh = true;
                    changed_paths.insert(p);
                }
                WorkspaceEvent::Modified(p) => {
                    changed_paths.insert(p);
                }
            }
        }

        let mut reloaded_docs = Vec::new();
        let mut pdf_needs_recompile = false;
        let mut newly_compliant_root = None;
        if let Some(ws) = &mut self.workspace {
            if needs_tree_refresh {
                let _ = ws.refresh_index();
                self.file_tree = FileTree::from_workspace(ws);
                let report = inspect_workspace_structure(ws.root());
                self.migration_banner_visible = !report.is_folio_compliant;
                if report.is_folio_compliant
                    && !ws.root().join(".folio/hooks/guard-structure.sh").exists()
                {
                    newly_compliant_root = Some(ws.root().to_path_buf());
                }
            }

            for rel in &changed_paths {
                if Self::workspace_file_violates_policy(ws.root(), rel) {
                    self.migration_banner_visible = true;
                }
                let doc_id = DocumentId::from_path(rel);
                if ws.reload_clean_buffer(&doc_id) {
                    reloaded_docs.push(doc_id.clone());
                    self.pending_editor_reloads.insert(doc_id);
                }
                let ext = rel
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase);
                let is_studio_input = matches!(
                    ext.as_deref(),
                    Some("typ" | "md" | "markdown" | "tex" | "bib" | "png" | "jpg" | "jpeg" | "svg")
                );
                if self.pdf_studio.open && is_studio_input {
                    pdf_needs_recompile = true;
                    if self.pdf_studio.style_template.as_deref() == Some(rel.as_path()) {
                        let style_src = ws
                            .buffer(&DocumentId::from_path(rel))
                            .map(folio_authoring::workspace::DocumentBuffer::text)
                            .or_else(|| std::fs::read_to_string(ws.root().join(rel)).ok());
                        if let Some(src) = style_src {
                            self.pdf_studio.style_caps = inspect_style_typ(&src);
                            parse_style_typ(&src, &mut self.pdf_studio.config);
                        }
                    }
                }
            }
        }

        if needs_tree_refresh {
            self.sync_explorer_tree(cx);
        }
        let has_preview_tab = self.pane_tree.pane_ids().into_iter().any(|pid| {
            self.pane_tree
                .active_tab_of(pid)
                .is_some_and(crate::authoring::pane_tree::PaneTab::is_preview)
        });
        for doc_id in &reloaded_docs {
            if self.preview_open || has_preview_tab {
                self.refresh_preview_for_doc(doc_id, cx);
            }
        }
        if reloaded_docs.is_empty() && (self.preview_open || has_preview_tab) {
            self.refresh_preview_for_active(cx);
        }
        if let Some(ws_root) = newly_compliant_root
            && self.is_workspace_trusted(&ws_root)
        {
            let custom_agents = self.config.agent.external_agents.clone();
            Self::provision_workspace_guardrails(ws_root, custom_agents, cx);
        }
        if pdf_needs_recompile {
            self.recompile_pdf_studio(cx);
        }
        self.refresh_git_data(cx);
        cx.notify();
    }

    fn workspace_file_violates_policy(ws_root: &Path, rel: &Path) -> bool {
        let abs = ws_root.join(rel);
        let Ok(content) = std::fs::read_to_string(&abs) else {
            return false;
        };
        match folio_agent::application::guardrails::validate_workspace_write(
            ws_root, rel, &content,
        ) {
            folio_agent::application::guardrails::WritePolicyVerdict::Deny(_) => true,
            folio_agent::application::guardrails::WritePolicyVerdict::Allow { warnings } => {
                !warnings.is_empty()
            }
        }
    }

    pub(crate) fn flush_pending_editor_reloads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_editor_reloads.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.pending_editor_reloads);
        let Some(ws) = &self.workspace else {
            return;
        };
        self.syncing_editor = true;
        for doc_id in pending {
            if let Some(text) = ws
                .buffer(&doc_id)
                .map(folio_authoring::workspace::DocumentBuffer::text)
            {
                for pe in self.pane_editors.values() {
                    if pe.doc_id.as_ref() == Some(&doc_id) {
                        pe.editor.update(cx, |state, cx| {
                            state.set_value(&text, window, cx);
                        });
                    }
                }
            }
        }
        self.syncing_editor = false;
    }

    pub(crate) fn sync_external_changes_on_focus(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.poll_workspace_watcher(cx);
        let reloaded_docs = if let Some(ws) = &mut self.workspace {
            let _ = ws.refresh_index();
            self.file_tree = FileTree::from_workspace(ws);
            ws.reload_all_clean_buffers()
        } else {
            Vec::new()
        };
        self.sync_explorer_tree(cx);
        for doc_id in &reloaded_docs {
            self.pending_editor_reloads.insert(doc_id.clone());
        }
        self.flush_pending_editor_reloads(window, cx);
        if !reloaded_docs.is_empty() {
            for doc_id in &reloaded_docs {
                if self.preview_open {
                    self.refresh_preview_for_doc(doc_id, cx);
                }
            }
            if self.pdf_studio.open {
                self.recompile_pdf_studio(cx);
            }
            self.refresh_git_data(cx);
        }
    }

    pub(crate) fn run_project_search(&mut self) {
        let Some(workspace) = &self.workspace else {
            self.search_results.clear();
            return;
        };
        self.search_results = search_workspace(workspace, &self.search_query, 100);
    }

}
