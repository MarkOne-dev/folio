//! Presentation views for the Agent bounded context.

use crate::agent::AgentSettingsTab;
use crate::shell::FolioShell;
use crate::shell::settings::views::SettingsCategory;
use folio_agent::application::guardrails::{
    PromptLocale, build_structure_repair_prompt_for_locale,
};
use folio_agent::infrastructure::threads::ThreadKind;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, WindowExt as _};
use gpui_kit::gpui::{
    AnyElement, ClipboardItem, Context, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};
use gpui_kit::prelude::FluentBuilder as _;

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
                        Button::new("migration-banner-copy-prompt")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(LucideIcon::Copy).xsmall())
                            .label("Copy Prompt")
                            .on_click(cx.listener(|_, _, window, cx| {
                                let shell_entity = cx.entity();
                                open_migration_prompt_dialog(shell_entity, window, cx);
                            })),
                    )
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
}

fn migration_locale_btn(
    id: &'static str,
    label: &'static str,
    target: PromptLocale,
    active: PromptLocale,
    shell_entity: Entity<FolioShell>,
) -> impl IntoElement {
    let btn = Button::new(id).xsmall().label(label);
    let btn = if active == target {
        btn.primary()
    } else {
        btn.outline()
    };
    btn.on_click(move |_, window, cx| {
        shell_entity.update(cx, |shell, cx| {
            shell.adapt_prompt_locale = target;
            cx.notify();
        });
        window.refresh();
    })
}

#[expect(clippy::too_many_lines)]
fn open_migration_prompt_dialog(
    shell_for_dialog: Entity<FolioShell>,
    window: &mut gpui_kit::gpui::Window,
    cx: &mut gpui_kit::App,
) {
    window.open_dialog(cx, move |dialog, _, cx| {
        let shell = shell_for_dialog.clone();
        let this = shell.read(cx);
        let locale = this.adapt_prompt_locale;
        let ws_root = this
            .workspace
            .as_ref()
            .map_or_else(std::path::PathBuf::new, |w| w.root().to_path_buf());
        let prompt_text = build_structure_repair_prompt_for_locale(&ws_root, locale);
        let prompt_copy = prompt_text.clone();
        let prompt_send = prompt_text.clone();
        let shell_send = shell.clone();
        let english_btn = migration_locale_btn(
            "migration-dialog-en",
            "EN",
            PromptLocale::En,
            locale,
            shell.clone(),
        );
        let spanish_btn = migration_locale_btn(
            "migration-dialog-es",
            "ES",
            PromptLocale::Es,
            locale,
            shell,
        );
        let title = match locale {
            PromptLocale::En => "Migrate Project to Folio Architecture",
            PromptLocale::Es => "Migrar proyecto a la arquitectura de Folio",
        };
        let hint = match locale {
            PromptLocale::En => {
                "Copy this prompt into any external agent, or send it directly:"
            }
            PromptLocale::Es => {
                "Copia este prompt para pegarlo en cualquier agente, o envíalo directo:"
            }
        };
        let copy_label = match locale {
            PromptLocale::En => "Copy",
            PromptLocale::Es => "Copiar",
        };
        let send_label = match locale {
            PromptLocale::En => "Send to Agent",
            PromptLocale::Es => "Enviar al Agente",
        };

        dialog
            .w(px(560.0))
            .title(title)
            .child(
                div()
                    .v_flex()
                    .gap_2p5()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(hint),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(english_btn)
                                    .child(spanish_btn),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_h(px(280.0))
                            .overflow_y_scrollbar()
                            .p_3()
                            .rounded(cx.theme().radius)
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(prompt_text),
                    ),
            )
            .footer(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("migration-dialog-copy")
                            .outline()
                            .small()
                            .icon(Icon::new(LucideIcon::Copy).xsmall())
                            .label(copy_label)
                            .on_click(move |_, window, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    prompt_copy.clone(),
                                ));
                                window.close_dialog(cx);
                            }),
                    )
                    .child(
                        Button::new("migration-dialog-send")
                            .primary()
                            .small()
                            .icon(Icon::new(LucideIcon::Wrench).xsmall())
                            .label(send_label)
                            .on_click(move |_, window, cx| {
                                let prompt = prompt_send.clone();
                                shell_send.update(cx, |shell, cx| {
                                    shell.dispatch_prompt_to_active_agent(
                                        prompt,
                                        Some("folio-project-migration".to_owned()),
                                        window,
                                        cx,
                                    );
                                });
                                window.close_dialog(cx);
                            }),
                    ),
            )
    });
}
