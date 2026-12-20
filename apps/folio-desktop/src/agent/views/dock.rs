//! Presentation views for the Agent bounded context.

use crate::agent::AgentSettingsTab;
use crate::agent::panel::{
    AgentPanelLabels, AgentThread, agent_feed_sync_signature, render_agent_panel,
    render_threads_sidebar_panel,
};
use crate::shell::FolioShell;
use crate::shell::settings::views::SettingsCategory;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::skills::{
    SkillContextSignals, SkillOrigin, discover_skills, install_remote_skill,
    suggest_contextual_skills,
};
use folio_agent::infrastructure::threads::ThreadKind;
use folio_authoring::workspace::Workspace;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    AnyElement, Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_kit::prelude::FluentBuilder as _;
use std::path::PathBuf;

impl FolioShell {
    fn render_migration_menu_item(
        id: impl Into<SharedString>,
        icon: AnyElement,
        label: impl Into<SharedString>,
        badge: Option<&str>,
        kind: ThreadKind,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(ElementId::Name(id.into()))
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded(cx.theme().radius)
            .text_xs()
            .text_color(cx.theme().popover_foreground)
            .cursor_pointer()
            .hover(|s| s.bg(cx.theme().secondary))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.start_agent_migration_with(&kind, window, cx);
            }))
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(icon)
                    .child(label.into()),
            )
            .when_some(badge, |el, b| {
                el.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().primary)
                        .child(b.to_owned()),
                )
            })
            .into_any_element()
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_migration_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut menu = div()
            .id("migration-agent-menu")
            .absolute()
            .top(px(34.0))
            .right(px(8.0))
            .w(px(288.0))
            .v_flex()
            .gap_0p5()
            .p_1p5()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .shadow_lg()
            .child(Self::render_migration_menu_item(
                "migration-opt-folio",
                Icon::new(LucideIcon::Sparkles).xsmall().into_any_element(),
                "Folio Agent",
                Some("Built-in"),
                ThreadKind::FolioAgent,
                cx,
            ))
            .child(Self::render_migration_menu_item(
                "migration-opt-terminal",
                Icon::new(LucideIcon::Terminal).xsmall().into_any_element(),
                "Terminal (CLI)",
                Some("Shell"),
                ThreadKind::Terminal,
                cx,
            ));

        let installed_acp: Vec<_> = self
            .agent_panel
            .acp_registry
            .iter()
            .filter(|a| self.agent_panel.installed_acp_ids.contains(&a.id))
            .collect();
        if !installed_acp.is_empty() {
            menu = menu
                .child(div().w_full().h(px(1.0)).my_1().bg(cx.theme().border))
                .child(
                    div()
                        .px_2()
                        .py_0p5()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("ACP Agents"),
                );
            for (idx, agent) in installed_acp.iter().enumerate() {
                menu = menu.child(Self::render_migration_menu_item(
                    format!("migration-opt-acp-{idx}"),
                    crate::icons::acp_agent_icon_element(&agent.id, 14.0, cx),
                    agent.name.clone(),
                    Some("ACP"),
                    ThreadKind::AcpAgent {
                        id: agent.id.clone(),
                        name: agent.name.clone(),
                    },
                    cx,
                ));
            }
        }

        let installed_cli: Vec<_> = self
            .agent_panel
            .external_agents
            .iter()
            .filter(|a| a.installed)
            .collect();
        if !installed_cli.is_empty() {
            menu = menu
                .child(div().w_full().h(px(1.0)).my_1().bg(cx.theme().border))
                .child(
                    div()
                        .px_2()
                        .py_0p5()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("CLI Agents"),
                );
            for (idx, cli) in installed_cli.iter().enumerate() {
                let has_acp = cli
                    .acp_agent_id
                    .as_ref()
                    .is_some_and(|id| self.agent_panel.installed_acp_ids.contains(id));
                let badge = match (has_acp, cli.version.as_deref()) {
                    (true, Some(ver)) => format!("ACP · {ver}"),
                    (true, None) => "ACP".to_owned(),
                    (false, Some(ver)) => format!("CLI · {ver}"),
                    (false, None) => "CLI".to_owned(),
                };
                let kind = if has_acp && let Some(acp_id) = &cli.acp_agent_id {
                    ThreadKind::AcpAgent {
                        id: acp_id.clone(),
                        name: cli.name.clone(),
                    }
                } else {
                    ThreadKind::ExternalAgent {
                        name: cli.name.clone(),
                        command: cli.command.clone(),
                    }
                };
                menu = menu.child(Self::render_migration_menu_item(
                    format!("migration-opt-cli-{idx}"),
                    Icon::new(LucideIcon::Terminal).xsmall().into_any_element(),
                    format!("{} ({})", cli.name, cli.command),
                    Some(badge.as_str()),
                    kind,
                    cx,
                ));
            }
        }

        if installed_acp.is_empty() && installed_cli.is_empty() {
            menu = menu
                .child(div().w_full().h(px(1.0)).my_1().bg(cx.theme().border))
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("No external CLI or ACP agents detected"),
                );
        }

        menu = menu
            .child(div().w_full().h(px(1.0)).my_1().bg(cx.theme().border))
            .child(
                div()
                    .id("migration-opt-configure-agents")
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().secondary).text_color(cx.theme().foreground))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.migration_menu_open = false;
                        this.settings_category = SettingsCategory::Agent;
                        this.agent_settings_tab = AgentSettingsTab::AcpRegistry;
                        this.settings_open = true;
                        cx.notify();
                    }))
                    .child(Icon::new(LucideIcon::Settings2).xsmall())
                    .child("Configure / Install ACP & CLI Agents…"),
            );

        menu.into_any_element()
    }

    pub(crate) fn render_workspace_trust_banner(cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_3()
            .py_1p5()
            .bg(cx.theme().warning.opacity(0.12))
            .border_b_1()
            .border_color(cx.theme().warning.opacity(0.35))
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .child(Icon::new(LucideIcon::ShieldAlert).xsmall())
                    .child("Restricted Mode: LSP servers, external MCP servers, and local CLI hooks are disabled."),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Button::new("trust-workspace-options")
                            .outline()
                            .xsmall()
                            .label("Manage…")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_workspace_trust_modal(cx);
                            })),
                    )
                    .child(
                        Button::new("trust-workspace-btn")
                            .primary()
                            .xsmall()
                            .icon(Icon::new(LucideIcon::ShieldCheck).xsmall())
                            .label("Trust Workspace")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.trust_active_workspace(cx);
                            })),
                    )
                    .child(
                        Button::new("trust-workspace-dismiss")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.trust_banner_dismissed = true;
                                cx.notify();
                            })),
                    ),
            )
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_workspace_trust_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ws_root = self
            .workspace
            .as_ref()
            .map(|ws| ws.root().to_path_buf());
        let ws_display = ws_root
            .as_ref()
            .map_or_else(|| "No active workspace".to_owned(), |p| p.display().to_string());
        let parent_name = ws_root
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        let is_trusted = self.is_active_workspace_trusted();
        let has_any_trusted = !self.trusted_workspaces.trusted_roots.is_empty();

        let mut actions = div().w_full().h_flex().flex_wrap().justify_end().gap_2();
        if is_trusted {
            if !self.config.general.trust_all_workspaces {
                actions = actions.child(
                    Button::new("trust-modal-revoke")
                        .outline()
                        .xsmall()
                        .label("Revoke Trust")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.revoke_active_workspace_trust(cx);
                        })),
                );
            }
            if has_any_trusted {
                actions = actions.child(
                    Button::new("trust-modal-clear-all")
                        .ghost()
                        .xsmall()
                        .label("Clear All Trusted")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.clear_all_trusted_workspaces(cx);
                        })),
                );
            }
            actions = actions.child(
                Button::new("trust-modal-close")
                    .primary()
                    .xsmall()
                    .label("Done")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_workspace_trust_modal(cx);
                    })),
            );
        } else {
            actions = actions.child(
                Button::new("trust-modal-stay-restricted")
                    .ghost()
                    .xsmall()
                    .label("Stay in Restricted Mode")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_workspace_trust_modal(cx);
                    })),
            );
            if let Some(parent_label) = parent_name {
                actions = actions.child(
                    Button::new("trust-modal-trust-parent")
                        .outline()
                        .xsmall()
                        .label(format!("Trust all in \"{parent_label}\""))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.trust_active_workspace_parent(cx);
                        })),
                );
            }
            actions = actions.child(
                Button::new("trust-modal-trust")
                    .primary()
                    .xsmall()
                    .icon(Icon::new(LucideIcon::ShieldCheck).xsmall())
                    .label("Trust Workspace")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.trust_active_workspace(cx);
                    })),
            );
        }

        div()
            .id("workspace-trust-modal-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::gpui::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_workspace_trust_modal(cx);
            }))
            .child(
                div()
                    .id("workspace-trust-modal-card")
                    .w(px(480.0))
                    .max_w_full()
                    .v_flex()
                    .gap_3()
                    .p_4()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .text_color(cx.theme().popover_foreground)
                    .shadow_lg()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .text_sm()
                                    .font_weight(gpui_kit::gpui::FontWeight::SEMIBOLD)
                                    .child(Icon::new(if is_trusted {
                                        LucideIcon::ShieldCheck
                                    } else {
                                        LucideIcon::ShieldAlert
                                    }).small())
                                    .child(if is_trusted {
                                        "Trusted Workspace"
                                    } else {
                                        "Workspace Trust & Restricted Mode"
                                    }),
                            )
                            .child(
                                Button::new("trust-modal-x")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_workspace_trust_modal(cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .px_2p5()
                            .py_1p5()
                            .rounded(cx.theme().radius)
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(ws_display),
                    )
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("In Restricted Mode, Folio blocks automatic execution of:")
                            .child("• Language Servers (LSPs) in this workspace")
                            .child("• External MCP servers passed to ACP agents")
                            .child("• Workspace CLI hooks (.folio/hooks/) and auto-provisioned skills"),
                    )
                    .child(actions),
            )
    }

    pub(crate) fn render_migration_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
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
                    .when(self.external_agent_snapshot.is_some(), |el| {
                        el.child(
                            Button::new("migration-banner-revert")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(LucideIcon::RotateCcw).xsmall())
                                .label("Revert")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.revert_external_agent_snapshot(cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("migration-banner-fix-agent")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(LucideIcon::Wrench).xsmall())
                            .label("Fix with Agent")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.send_structure_repair_to_active_agent(window, cx);
                            })),
                    )
                    .child(
                        Button::new("migration-banner-cta")
                            .primary()
                            .xsmall()
                            .icon(IconName::ChevronDown)
                            .label(self.t(&LocalizedMessage::new(keys::AGENT_MIGRATION_CTA)))
                            .on_click(cx.listener(Self::toggle_migration_menu)),
                    )
                    .child(
                        Button::new("migration-banner-dismiss")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.migration_banner_visible = false;
                                this.migration_menu_open = false;
                                cx.notify();
                            })),
                    ),
            )
    }

    #[expect(clippy::too_many_lines)]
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
            self.render_pty_session_element_with_header(&active.id, false, window, cx)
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
        let suggestion_bar = self
            .workspace
            .is_some()
            .then(|| self.render_contextual_skill_bar(&workspace_files, cx));

        let skills_popover = self
            .skills_drawer_open
            .then(|| self.render_skills_drawer(cx));

        let body_el = if self.agent_panel.threads_open {
            self.render_threads_dock(cx)
        } else {
            render_agent_panel(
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
            )
        };

        let mut panel_wrap = div()
            .relative()
            .size_full()
            .v_flex()
            .when_some(suggestion_bar, gpui_kit::gpui::ParentElement::child)
            .child(div().flex_1().min_h_0().w_full().child(body_el))
            .when_some(skills_popover, gpui_kit::gpui::ParentElement::child);
        if let Some(ref family) = self.config.agent.ui_font_family {
            panel_wrap = panel_wrap.font_family(family.clone());
        }
        if let Some(size_px) = self.config.agent.ui_font_size_px {
            panel_wrap = panel_wrap.text_size(px(f32::from(size_px)));
        }
        panel_wrap
    }

    fn build_skill_context_signals(&self, workspace_files: &[PathBuf]) -> SkillContextSignals {
        let has_bib_files = workspace_files.iter().any(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("bib"))
        });
        let active_is_style_file = self.active_doc().is_some_and(|doc| {
            let name = std::path::Path::new(doc.as_str())
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            matches!(
                name,
                "style.typ" | "preamble.tex" | "_quarto.yml" | "style.css"
            )
        });
        SkillContextSignals {
            is_folio_compliant: !self.migration_banner_visible,
            diagnostic_error_count: self.diagnostics.len(),
            has_bib_files,
            active_is_style_file,
        }
    }

    fn render_contextual_skill_bar(
        &self,
        workspace_files: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let signals = self.build_skill_context_signals(workspace_files);
        let suggestions = suggest_contextual_skills(&signals);

        let mut chips = div()
            .flex_1()
            .min_w_0()
            .h_flex()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(LucideIcon::Sparkles).xsmall())
                    .child("Suggested:"),
            );

        for (idx, suggestion) in suggestions.into_iter().enumerate() {
            let skill_name = suggestion.skill_name;
            let prompt = suggestion.prompt;
            chips = chips.child(
                Button::new(ElementId::Name(format!("ctx-skill-chip-{idx}").into()))
                    .outline()
                    .xsmall()
                    .label(suggestion.label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(ws) = &mut this.workspace {
                            if let Err(err) = install_remote_skill(ws.root(), &skill_name) {
                                this.status_error =
                                    Some(format!("Failed to install {skill_name}: {err}"));
                            }
                            let _ = ws.refresh_index();
                            this.agent_panel.skills = discover_skills(ws.root());
                        }
                        this.agent_panel.active_skill = Some(skill_name.clone());
                        this.agent_prompt_input.update(cx, |state, cx| {
                            state.set_value(prompt.clone(), window, cx);
                        });
                        cx.notify();
                    })),
            );
        }

        div()
            .w_full()
            .h_flex()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .px_2p5()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.45))
            .child(chips)
            .into_any_element()
    }

    #[expect(clippy::too_many_lines)]
    fn render_skills_drawer(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut list = div()
            .id("workspace-skills-popover-list")
            .w_full()
            .max_h(px(260.0))
            .overflow_y_scroll()
            .v_flex()
            .gap_1p5();

        for (idx, skill) in self.agent_panel.skills.iter().enumerate() {
            let is_active = self.agent_panel.active_skill.as_deref() == Some(skill.name.as_str());
            let scope = skill.origin.label();
            let skill_name = skill.name.clone();
            let is_remote = skill.origin == SkillOrigin::RemoteCatalog;
            list = list.child(
                div()
                    .id(ElementId::Name(format!("ws-skill-row-{idx}").into()))
                    .w_full()
                    .v_flex()
                    .gap_1()
                    .px_2p5()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(if is_active { cx.theme().primary } else { cx.theme().border })
                    .bg(if is_active { cx.theme().secondary } else { cx.theme().background })
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().secondary))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if is_remote
                            && let Some(ws) = &mut this.workspace
                        {
                            if let Err(err) = install_remote_skill(ws.root(), &skill_name) {
                                this.status_error =
                                    Some(format!("Failed to install {skill_name}: {err}"));
                            }
                            let _ = ws.refresh_index();
                            this.agent_panel.skills = discover_skills(ws.root());
                        }
                        this.agent_panel.active_skill =
                            if this.agent_panel.active_skill.as_deref() == Some(skill_name.as_str())
                            {
                                None
                            } else {
                                Some(skill_name.clone())
                            };
                        this.skills_drawer_open = false;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(skill.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().primary)
                                    .child(scope),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(skill.description.clone()),
                    ),
            );
        }

        div()
            .id("workspace-skills-popover")
            .absolute()
            .bottom(px(88.0))
            .left(px(8.0))
            .right(px(8.0))
            .v_flex()
            .gap_2()
            .p_2p5()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .shadow_lg()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child("Workspace & Built-in Skills"),
                    )
                    .child(
                        Button::new("ws-skills-open-settings")
                            .ghost()
                            .xsmall()
                            .label("Manage…")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.skills_drawer_open = false;
                                this.settings_category = SettingsCategory::Skills;
                                this.settings_open = true;
                                cx.notify();
                            })),
                    ),
            )
            .child(list)
            .into_any_element()
    }

    pub(crate) fn render_threads_dock(&self, cx: &mut Context<Self>) -> AnyElement {
        let active_ws = self.workspace.as_ref().map(Workspace::root);
        let entity = cx.entity();
        let ent_sel = entity.clone();
        let ent_remove = entity.clone();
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
            Box::new(move |id: String, _, app| {
                ent_remove.update(app, |this, cx| {
                    this.delete_agent_thread(&id, cx);
                });
            }),
            Box::new(move |ws_path: PathBuf, _, app| {
                ent_new_in_ws.update(app, |this, cx| {
                    let thread =
                        AgentThread::with_kind(ws_path, "New thread", ThreadKind::FolioAgent);
                    this.agent_panel.threads.push(thread);
                    this.agent_panel.active_thread = this.agent_panel.threads.len() - 1;
                    this.agent_panel.open = true;
                    this.agent_panel.threads_open = false;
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
                    this.agent_panel.threads_open = false;
                    if let ThreadKind::AcpAgent { id, name } = active_kind {
                        this.ensure_acp_session_for_thread(&thread_id, &id, &name, ws_root, cx);
                    }
                    this.persist_active_agent_thread();
                    cx.notify();
                });
            }),
            Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.open = true;
                this.agent_panel.threads_open = false;
                this.agent_panel.new_thread_menu_open = true;
                this.agent_panel.settings_menu_open = false;
                cx.notify();
            })),
            Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.threads_open = false;
                cx.notify();
            })),
            cx,
        )
    }

}
