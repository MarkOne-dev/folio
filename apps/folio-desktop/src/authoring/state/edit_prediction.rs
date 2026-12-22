//! Inline AI edit prediction orchestration for active editor panes.

use crate::authoring::pane_tree::PaneId;
use crate::shell::FolioShell;
use folio_agent::infrastructure::edit_prediction::{
    EditPredictionContext, EditPredictionSuggestion, predict_edit,
};
use folio_agent::infrastructure::provider::{
    AgentProviderKind, ProviderRequestConfig, discover_provider_models,
};
use folio_kernel::DocumentId;
use gpui_kit::gpui::{Context, Window};

impl FolioShell {
    /// Clears any pending suggestion and schedules a debounced edit prediction if enabled.
    pub(crate) fn schedule_edit_prediction(
        &mut self,
        doc_id: &DocumentId,
        pane_id: PaneId,
        cx: &mut Context<Self>,
    ) {
        self.edit_prediction_generation = self.edit_prediction_generation.wrapping_add(1);
        self.edit_prediction_suggestion = None;
        self.edit_prediction_loading = false;
        self.edit_prediction_task = None;

        if !self.config.editor.edit_prediction_enabled {
            return;
        }

        let generation = self.edit_prediction_generation;
        let delay_ms = u64::from(self.config.editor.edit_prediction_delay_ms.clamp(150, 3000));
        let target_doc = doc_id.clone();

        self.edit_prediction_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(delay_ms))
                .await;
            let _ = this.update(cx, |shell, cx| {
                if shell.edit_prediction_generation == generation {
                    shell.request_edit_prediction_now(&target_doc, pane_id, generation, cx);
                }
            });
        }));
    }

    /// Triggers an on-demand edit prediction for the focused editor pane (`Alt+\`).
    pub(crate) fn trigger_edit_prediction_manual(&mut self, cx: &mut Context<Self>) {
        let Some(doc_id) = self.active_doc() else {
            return;
        };
        let Some(pane_id) = self.pane_tree.focused() else {
            return;
        };
        self.edit_prediction_generation = self.edit_prediction_generation.wrapping_add(1);
        let generation = self.edit_prediction_generation;
        self.edit_prediction_suggestion = None;
        self.edit_prediction_task = None;
        self.request_edit_prediction_now(&doc_id, pane_id, generation, cx);
    }

    pub(crate) fn refresh_edit_prediction_models(&mut self, cx: &mut Context<Self>) {
        if self.configured_agent_providers().is_empty() {
            self.edit_prediction_discovered_models.clear();
            cx.notify();
            return;
        }
        let cfg = self.resolve_edit_prediction_provider();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(discover_provider_models(&cfg));
        });
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { rx.recv() })
                .await;
            if let Ok(Ok(models)) = result {
                let _ = this.update(cx, |shell, cx| {
                    shell.edit_prediction_discovered_models = models;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(crate) fn resolve_edit_prediction_provider(&self) -> ProviderRequestConfig {
        let mut cfg = self.resolve_agent_provider_config();
        if let Some(provider_id) = self
            .config
            .editor
            .edit_prediction_provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let kind = AgentProviderKind::from_id(provider_id);
            cfg.kind = kind;
            kind.default_model().clone_into(&mut cfg.model);
            cfg.api_key = match kind {
                AgentProviderKind::Gemini => self.config.agent.gemini_api_key.clone(),
                AgentProviderKind::OpenAi => self.config.agent.openai_api_key.clone(),
                AgentProviderKind::Anthropic => self.config.agent.anthropic_api_key.clone(),
                AgentProviderKind::OpenRouter => self.config.agent.openrouter_api_key.clone(),
                AgentProviderKind::Ollama => None,
            };
        }
        if let Some(model) = self
            .config
            .editor
            .edit_prediction_model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            model.clone_into(&mut cfg.model);
        }
        cfg
    }

    fn request_edit_prediction_now(
        &mut self,
        doc_id: &DocumentId,
        pane_id: PaneId,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let Some(buffer) = ws.buffer(doc_id) else {
            return;
        };
        let Some(pe) = self.pane_editors.get(&pane_id) else {
            return;
        };
        if pe.doc_id.as_ref() != Some(doc_id) {
            return;
        }

        let text = buffer.text();
        let revision = buffer.revision();
        let cursor_offset = pe.editor.read(cx).cursor();
        let language = super::editor_language_for(buffer.format(), Some(buffer.path()));
        let pred_ctx = EditPredictionContext::from_text_and_offset(
            doc_id.as_str(),
            language,
            &text,
            cursor_offset,
            revision,
        );
        let cfg = self.resolve_edit_prediction_provider();
        let target_doc = doc_id.clone();

        self.edit_prediction_loading = true;
        cx.notify();

        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(predict_edit(&cfg, &pred_ctx));
        });

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { rx.recv() })
                .await;
            if let Ok(outcome) = res {
                let _ = this.update(cx, |shell, cx| {
                    if shell.edit_prediction_generation != generation {
                        return;
                    }
                    shell.edit_prediction_loading = false;
                    let still_same_rev = shell
                        .workspace
                        .as_ref()
                        .and_then(|w| w.buffer(&target_doc))
                        .is_some_and(|b| b.revision() == revision);
                    if !still_same_rev {
                        cx.notify();
                        return;
                    }
                    if let Ok(Some(suggestion)) = outcome {
                        shell.edit_prediction_suggestion = Some(suggestion);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Accepts the active edit prediction by inserting its text at the focused editor's cursor.
    pub(crate) fn accept_edit_prediction(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(suggestion): Option<EditPredictionSuggestion> =
            self.edit_prediction_suggestion.take()
        else {
            return false;
        };
        self.edit_prediction_loading = false;
        self.edit_prediction_generation = self.edit_prediction_generation.wrapping_add(1);

        let Some(pane_id) = self.pane_tree.focused() else {
            return false;
        };
        let Some(pe) = self.pane_editors.get(&pane_id) else {
            return false;
        };
        let editor = pe.editor.clone();
        editor.update(cx, |state, cx| {
            state.insert(&suggestion.text, window, cx);
        });
        cx.notify();
        true
    }

    /// Dismisses the active edit prediction without modifying the document.
    pub(crate) fn dismiss_edit_prediction(&mut self, cx: &mut Context<Self>) -> bool {
        if self.edit_prediction_suggestion.is_none() && !self.edit_prediction_loading {
            return false;
        }
        self.edit_prediction_suggestion = None;
        self.edit_prediction_loading = false;
        self.edit_prediction_generation = self.edit_prediction_generation.wrapping_add(1);
        cx.notify();
        true
    }
}
