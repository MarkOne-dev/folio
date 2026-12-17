//! Presentation views for the Agent bounded context.

use crate::agent::panel::{
    AgentPanelLabels, AgentThread, agent_feed_sync_signature, render_agent_panel,
    render_threads_sidebar_panel,
};
use crate::shell::FolioShell;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::threads::ThreadKind;
use folio_authoring::workspace::Workspace;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    AnyElement, Context, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window, div, px,
};
use std::path::PathBuf;

impl FolioShell {
    pub(crate) fn render_migration_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_3()
            .py_1p5()
            .bg(cx.theme().secondary)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .child(Icon::new(LucideIcon::Sparkles).xsmall())
                    .child(self.t(&LocalizedMessage::new(keys::AGENT_MIGRATION_BANNER))),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Button::new("migration-banner-cta")
                            .primary()
                            .xsmall()
                            .label(self.t(&LocalizedMessage::new(keys::AGENT_MIGRATION_CTA)))
                            .on_click(cx.listener(Self::start_agent_migration)),
                    )
                    .child(
                        Button::new("migration-banner-dismiss")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.migration_banner_visible = false;
                                cx.notify();
                            })),
                    ),
            )
    }

    pub(crate) fn render_agent_dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let model_badge: SharedString = if self.config.agent.model.trim().is_empty() {
            self.config.agent.provider.clone().into()
        } else {
            self.config.agent.model.clone().into()
        };
        let labels = AgentPanelLabels {
            title: self.t(&LocalizedMessage::new(keys::AGENT_PANEL_TITLE)),
            send: self.t(&LocalizedMessage::new(keys::AGENT_SEND)),
            restore_checkpoint: self.t(&LocalizedMessage::new(keys::AGENT_RESTORE_CHECKPOINT)),
            model_badge,
        };
        let workspace_files: Vec<PathBuf> = self
            .workspace
            .as_ref()
            .map(|ws| {
                ws.entries()
                    .map(|e| e.relative_path().to_path_buf())
                    .collect()
            })
            .unwrap_or_default();

        let pty_terminal = if let Some(active) = self.agent_panel.current_thread().cloned()
            && matches!(
                active.kind,
                ThreadKind::Terminal | ThreadKind::ExternalAgent { .. }
            ) {
            self.ensure_pty_session_for_thread(
                &active.id,
                &active.title,
                &active.kind,
                active.workspace_root.clone(),
                None,
                cx,
            );
            self.render_pty_session_element(&active.id, window, cx)
        } else {
            None
        };

        let active_ws = self
            .workspace
            .as_ref()
            .map(folio_authoring::workspace::Workspace::root);

        let active_provider = AgentProviderKind::from_id(&self.config.agent.provider);
        let active_model = if self.config.agent.model.trim().is_empty() {
            active_provider.default_model().to_owned()
        } else {
            self.config.agent.model.clone()
        };
        let configured_providers = self.configured_agent_providers();
        let (thread_id, row_count, tail_sig) = agent_feed_sync_signature(&self.agent_panel);
        let (prev_thread_id, prev_count, prev_tail_sig) = &self.agent_scroller_sync;
        if &thread_id != prev_thread_id || row_count < *prev_count {
            self.agent_scroller
                .update(cx, |scroller, cx| scroller.reset(row_count, cx));
        } else if row_count > *prev_count {
            let delta = row_count - *prev_count;
            self.agent_scroller
                .update(cx, |scroller, cx| {
                    scroller.append(delta, cx);
                });
        } else if row_count > 0 && tail_sig != *prev_tail_sig {
            self.agent_scroller.update(cx, |scroller, cx| {
                scroller.remeasure_items(row_count - 1..row_count, cx);
            });
        }
        self.agent_scroller_sync = (thread_id, row_count, tail_sig);

        let callbacks = Self::build_agent_panel_callbacks(cx);

        let mut panel_wrap = div().size_full().child(render_agent_panel(
            &self.agent_panel,
            &labels,
            &self.agent_prompt_input,
            &self.agent_scroller,
            &workspace_files,
            active_ws,
            active_provider,
            &active_model,
            &configured_providers,
            pty_terminal,
            callbacks,
            cx,
        ));
        if let Some(ref family) = self.config.agent.ui_font_family {
            panel_wrap = panel_wrap.font_family(family.clone());
        }
        if let Some(size_px) = self.config.agent.ui_font_size_px {
            panel_wrap = panel_wrap.text_size(px(f32::from(size_px)));
        }
        panel_wrap
    }

    pub(crate) fn render_threads_dock(&self, cx: &mut Context<Self>) -> AnyElement {
        let active_ws = self.workspace.as_ref().map(Workspace::root);
        let entity = cx.entity();
        let ent_sel = entity.clone();
        let ent_new_in_ws = entity.clone();
        let ent_resume_acp = entity;
        render_threads_sidebar_panel(
            &self.agent_panel,
            active_ws,
            Box::new(move |id: String, win, app| {
                ent_sel.update(app, |this, cx| {
                    this.agent_panel.open = true;
                    this.select_persisted_agent_thread(&id, win, cx);
                });
            }),
            Box::new(move |ws_path: PathBuf, _, app| {
                ent_new_in_ws.update(app, |this, cx| {
                    let thread =
                        AgentThread::with_kind(ws_path, "New thread", ThreadKind::FolioAgent);
                    this.agent_panel.threads.push(thread);
                    this.agent_panel.active_thread = this.agent_panel.threads.len() - 1;
                    this.agent_panel.open = true;
                    this.agent_panel.new_thread_menu_open = false;
                    this.persist_active_agent_thread();
                    cx.notify();
                });
            }),
            Box::new(move |summary, _, app| {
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
                    this.agent_panel.open = true;
                    if let ThreadKind::AcpAgent { id, name } = active_kind {
                        this.ensure_acp_session_for_thread(&thread_id, &id, &name, ws_root, cx);
                    }
                    this.persist_active_agent_thread();
                    cx.notify();
                });
            }),
            Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.open = true;
                this.agent_panel.new_thread_menu_open = true;
                this.agent_panel.settings_menu_open = false;
                cx.notify();
            })),
            cx,
        )
    }

}
