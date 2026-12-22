//! Presentation/application state for the Authoring bounded context.

use crate::authoring::pane_tree::{DropPlacement, PaneId, PaneTab, SplitAxis};
use crate::authoring::preview::PreviewContent;
use crate::shell::FolioShell;
use folio_kernel::DocumentId;
use folio_settings::config::AutoSaveMode;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::component::input::{EditorState, InputEvent};
use gpui_kit::gpui::{
    Action, AppContext as _, ClickEvent, Context, Focusable as _, Window,
};
use std::collections::BTreeSet;
use std::path::Path;

use super::{DraggedTab, PaneEditor, editor_language_for};

impl FolioShell {
    pub(crate) fn open_document_path(
        &mut self,
        relative_path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let Ok(doc_id) = workspace.open_document(relative_path) else {
            return;
        };
        self.active_diff = None;
        self.selected_commit = None;
        self.settings_open = false;
        self.status_error = None;
        let pane_id = self.pane_tree.open_tab(PaneTab::Document(doc_id));
        self.sync_pane_editors(window, cx);
        self.maybe_suggest_missing_lsp(relative_path, window, cx);
        if let Some(tab) = self.pane_tree.active_tab_of(pane_id).cloned() {
            self.activate_pane_tab(pane_id, &tab, window, cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn open_image_path(
        &mut self,
        relative_path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if !workspace.root().join(relative_path).is_file() {
            return;
        }
        self.active_diff = None;
        self.selected_commit = None;
        self.settings_open = false;
        self.status_error = None;
        let image_id = DocumentId::from_path(relative_path);
        self.pane_tree.open_tab(PaneTab::Image(image_id));
        self.sync_pane_editors(window, cx);
        cx.notify();
    }

    pub(crate) fn activate_pane_tab(
        &mut self,
        pane_id: PaneId,
        tab: &PaneTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.config.editor.effective_auto_save_mode(),
            AutoSaveMode::OnFocusChange | AutoSaveMode::AfterDelay
        ) {
            self.save_all_dirty_buffers(cx);
        }
        self.active_diff = None;
        self.selected_commit = None;
        self.settings_open = false;
        self.status_error = None;
        self.pane_tree.activate_tab(pane_id, tab);
        self.sync_pane_editors(window, cx);
        if matches!(tab, PaneTab::Document(_))
            && let Some(pe) = self.pane_editors.get(&pane_id)
        {
            pe.editor.read(cx).focus_handle(cx).focus(window, cx);
        }
        if !tab.is_image() {
            self.refresh_preview_for_doc(tab.document_id(), cx);
        }
        cx.notify();
    }

    /// Focuses the active pane's code editor and dispatches an input action (e.g. Undo/Redo).
    pub(crate) fn dispatch_active_editor_action<A: Action>(
        &mut self,
        action: A,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_open || self.pdf_studio.open || self.onboarding_open {
            return;
        }
        if let Some(pane_id) = self.pane_tree.focused()
            && let Some(pe) = self.pane_editors.get(&pane_id)
        {
            pe.editor.read(cx).focus_handle(cx).focus(window, cx);
            window.dispatch_action(Box::new(action), cx);
        }
    }

    pub(crate) fn close_pane_tab(
        &mut self,
        pane_id: PaneId,
        tab: &PaneTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if tab.is_terminal() {
            self.pty_sessions.remove(tab.document_id().as_str());
        }
        self.pane_tree.close_tab(pane_id, tab);
        self.sync_pane_editors(window, cx);
        if let Some(active) = self.active_doc() {
            self.refresh_preview_for_doc(&active, cx);
        } else {
            self.preview = PreviewContent::Empty;
            self.diagnostics.clear();
        }
        cx.notify();
    }

    pub(crate) fn handle_tab_drop(
        &mut self,
        drag: DraggedTab,
        target_pane: PaneId,
        placement: DropPlacement,
        insert_index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drag_split_target = None;
        let new_pane = self.pane_tree.drop_tab(
            drag.source_pane,
            drag.tab,
            target_pane,
            placement,
            insert_index,
        );
        self.sync_pane_editors(window, cx);
        if let Some(tab) = self.pane_tree.active_tab_of(new_pane).cloned() {
            self.refresh_preview_for_doc(tab.document_id(), cx);
        }
        cx.notify();
    }

    pub(crate) fn split_pane_action(
        &mut self,
        pane_id: PaneId,
        axis: SplitAxis,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(new_pane) = self.pane_tree.split_active(pane_id, axis) {
            self.sync_pane_editors(window, cx);
            if let Some(tab) = self.pane_tree.active_tab_of(new_pane).cloned() {
                self.refresh_preview_for_doc(tab.document_id(), cx);
            }
            cx.notify();
        }
    }

    pub(crate) fn open_preview_tab_for_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc_id) = self.active_doc() else {
            return;
        };
        let preview_tab = PaneTab::Preview(doc_id.clone());
        let focused = self.pane_tree.focused();
        let opened_pane = self.pane_tree.open_tab(preview_tab.clone());
        if Some(opened_pane) == focused {
            // Place the preview side-by-side when opened from the same code pane.
            let _ = self.pane_tree.drop_tab(
                opened_pane,
                preview_tab,
                opened_pane,
                DropPlacement::Right,
                None,
            );
        }
        self.sync_pane_editors(window, cx);
        self.refresh_preview_for_doc(&doc_id, cx);
        cx.notify();
    }

    pub(crate) fn sync_pane_editors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let valid_ids: BTreeSet<PaneId> = self.pane_tree.pane_ids().into_iter().collect();
        self.pane_editors.retain(|id, _| valid_ids.contains(id));
        self.pane_preview_scrolls
            .retain(|id, _| valid_ids.contains(id));

        for pane_id in valid_ids {
            let active_doc = self
                .pane_tree
                .active_tab_of(pane_id)
                .filter(|tab| tab.is_document())
                .map(|tab| tab.document_id().clone());

            let Some(doc_id) = active_doc else {
                continue;
            };

            let soft_wrap = self.config.editor.soft_wrap;
            self.pane_editors.entry(pane_id).or_insert_with(|| {
                let editor = cx.new(|cx| {
                    EditorState::new(window, cx)
                        .soft_wrap(soft_wrap)
                        .searchable(true)
                });
                let sub = cx.subscribe_in(
                    &editor,
                    window,
                    move |this, entity, event: &InputEvent, window, cx| {
                        if matches!(event, InputEvent::Change) && !this.syncing_editor {
                            if let Some(doc_id) = this
                                .pane_editors
                                .get(&pane_id)
                                .and_then(|pe| pe.doc_id.as_ref())
                                .map(|id| id.as_str().to_owned())
                            {
                                this.invalidate_blame_for_doc(&doc_id);
                            }
                            let text = entity.read(cx).value().to_string();
                            this.on_editor_changed(pane_id, &text, window, cx);
                        }
                    },
                );
                let blame_sub = cx.observe(&editor, move |this, _entity, cx| {
                    this.schedule_blame_refresh(pane_id, cx);
                });
                PaneEditor {
                    doc_id: None,
                    editor,
                    _sub: sub,
                    _blame_sub: blame_sub,
                    overview_decos: None,
                }
            });

            let needs_load = self
                .pane_editors
                .get(&pane_id)
                .is_some_and(|pe| pe.doc_id.as_ref() != Some(&doc_id));
            if needs_load
                && let Some(workspace) = &self.workspace
                && let Some(buffer) = workspace.buffer(&doc_id)
            {
                let text = buffer.text();
                let format = buffer.format().clone();
                let doc_path = buffer.path().to_path_buf();
                if let Some(pe) = self.pane_editors.get_mut(&pane_id) {
                    self.syncing_editor = true;
                    let text_clone = text.clone();
                    pe.editor.update(cx, |state, cx| {
                        let lsp = state.lsp_mut();
                        lsp.completion_provider = None;
                        lsp.hover_provider = None;
                        lsp.definition_provider = None;
                        lsp.semantic_tokens_provider = None;
                        let lang = editor_language_for(&format, Some(&doc_path));
                        state.set_value(text, window, cx);
                        state.set_highlighter(lang, cx);
                    });
                    pe.doc_id = Some(doc_id.clone());
                    self.syncing_editor = false;
                    let abs_path = self
                        .workspace
                        .as_ref()
                        .map(|ws| ws.root().join(doc_id.as_str()));
                    if let Some(path) = abs_path {
                        self.notify_lsp_document(&path, &text_clone, false, cx);
                    }
                    self.sync_all_editor_diagnostics(cx);
                }
            }
        }
    }

    pub(crate) fn toggle_auto_save(&mut self, cx: &mut Context<Self>) {
        let next = if self.config.editor.effective_auto_save_mode() == AutoSaveMode::Off {
            AutoSaveMode::AfterDelay
        } else {
            AutoSaveMode::Off
        };
        self.set_auto_save_mode(next, cx);
    }

    pub(crate) fn set_auto_save_mode(&mut self, next: AutoSaveMode, cx: &mut Context<Self>) {
        self.config.editor.auto_save_mode = next;
        self.config.editor.auto_save = next != AutoSaveMode::Off;
        if next == AutoSaveMode::Off {
            self.autosave_task = None;
        } else {
            self.save_all_dirty_buffers(cx);
        }
        self.persist_config();
        cx.notify();
    }

    pub(crate) fn save_all_dirty_buffers(&mut self, cx: &mut Context<Self>) {
        self.autosave_task = None;
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let dirty_ids = workspace.dirty_document_ids();
        if dirty_ids.is_empty() {
            return;
        }
        let mut saved_any = false;
        let mut first_error = None;
        for doc_id in dirty_ids {
            match workspace.save_document(&doc_id) {
                Ok(()) => saved_any = true,
                Err(err) if first_error.is_none() => first_error = Some(err.to_string()),
                Err(_) => {}
            }
        }
        if let Some(reason) = first_error {
            self.status_error = Some(
                self.t(&LocalizedMessage::new(keys::EDITOR_SAVE_FAILED).with_arg("reason", reason))
                    .to_string(),
            );
        } else if saved_any {
            self.status_error = None;
        }
        if saved_any && self.config.git.auto_refresh_on_save {
            self.refresh_git_data(cx);
            self.persist_active_agent_thread();
        }
        cx.notify();
    }

    pub(crate) fn save_active_document(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let active = self.active_doc();
        let (Some(workspace), Some(doc_id)) = (&mut self.workspace, &active) else {
            return;
        };
        match workspace.save_document(doc_id) {
            Ok(()) => {
                self.status_error = None;
                let abs_path = workspace.root().join(doc_id.as_str());
                let text = workspace
                    .buffer(doc_id)
                    .map(folio_authoring::workspace::DocumentBuffer::text)
                    .unwrap_or_default();
                self.notify_lsp_document(&abs_path, &text, true, cx);
            }
            Err(err) => {
                self.status_error = Some(
                    self.t(&LocalizedMessage::new(keys::EDITOR_SAVE_FAILED)
                        .with_arg("reason", err.to_string()))
                        .to_string(),
                );
            }
        }
        cx.notify();
    }

    pub(crate) fn active_is_dirty(&self) -> bool {
        let active = self.active_doc();
        self.workspace
            .as_ref()
            .zip(active.as_ref())
            .and_then(|(ws, id)| ws.buffer(id))
            .is_some_and(folio_authoring::workspace::DocumentBuffer::is_dirty)
    }

    pub(crate) fn active_format_label(&self) -> Option<String> {
        let active = self.active_doc();
        self.workspace
            .as_ref()
            .zip(active.as_ref())
            .and_then(|(ws, id)| ws.buffer(id))
            .map(|buf| buf.format().as_str().to_owned())
    }

}
