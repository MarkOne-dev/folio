//! Presentation views for the Agent bounded context.

use crate::shell::settings::views::render_toggle_row;
use crate::shell::FolioShell;
use folio_agent::infrastructure::threads::detect_external_agents;
use folio_extensions::infrastructure::acp_registry::AcpRegistryAgent;
use folio_settings::config::{DockSide, ExternalAgentConfig, McpServerConfig};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, IntoElement,
    ParentElement as _, Styled as _, div, px,
};

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_acp_registry_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let total_count = self.agent_panel.acp_registry.len();
        let installed_count = self.agent_panel.installed_acp_ids.len();
        let needle = self.acp_registry_filter.trim().to_ascii_lowercase();
        let filtered: Vec<&AcpRegistryAgent> = self
            .agent_panel
            .acp_registry
            .iter()
            .filter(|a| {
                let installed = self.agent_panel.installed_acp_ids.contains(&a.id);
                let matches_tab = match self.acp_registry_only_installed {
                    None => true,
                    Some(want) => installed == want,
                };
                let matches_query = needle.is_empty()
                    || a.name.to_ascii_lowercase().contains(&needle)
                    || a.id.to_ascii_lowercase().contains(&needle)
                    || a.description.to_ascii_lowercase().contains(&needle);
                matches_tab && matches_query
            })
            .take(50)
            .collect();

        let mut list = div().w_full().v_flex().gap_2();

        if filtered.is_empty() {
            if self.acp_refreshing {
                for _ in 0..4 {
                    list = list.child(
                        div()
                            .w_full()
                            .p_3()
                            .rounded(cx.theme().radius_lg)
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().secondary)
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .v_flex()
                                    .gap_2()
                                    .child(Skeleton::new().w(px(160.0)).h(px(14.0)).rounded(cx.theme().radius))
                                    .child(Skeleton::new().secondary().w_3_4().h(px(11.0)).rounded(cx.theme().radius)),
                            )
                            .child(Skeleton::new().w(px(64.0)).h(px(24.0)).rounded(cx.theme().radius)),
                    );
                }
            } else {
                list = list.child(
                    div()
                        .w_full()
                        .p_6()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(cx.theme().border)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("No matching ACP agents found. Click Refresh to sync the official registry."),
                );
            }
        } else {
            for (idx, agent) in filtered.into_iter().enumerate() {
                list = list.child(self.render_acp_agent_card(idx, agent, cx));
            }
        }

        let refresh_btn = if self.acp_refreshing {
            Button::new("acp-registry-refresh")
                .outline()
                .xsmall()
                .loading(true)
                .label("Refreshing…")
        } else {
            Button::new("acp-registry-refresh")
                .outline()
                .xsmall()
                .icon(LucideIcon::RefreshCw)
                .label("Refresh")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.acp_refreshing = true;
                    this.acp_registry_status = Some("Syncing registry…".to_owned());
                    this.ensure_lsp_animation_ticker(cx);
                    Self::refresh_acp_registry(cx);
                    cx.notify();
                }))
        };

        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{total_count} official ACP agents · {installed_count} installed"
                            )),
                    )
                    .child(refresh_btn),
            )
            .children(self.acp_registry_status.as_ref().map(|status| {
                let is_busy = self.acp_refreshing || !self.installing_acp_ids.is_empty();
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2p5()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().primary.opacity(0.08))
                    .text_xs()
                    .text_color(cx.theme().primary)
                    .children(is_busy.then(|| {
                        ProgressCircle::new("acp-status-progress")
                            .xsmall()
                            .loading(true)
                            .color(cx.theme().primary)
                    }))
                    .child(status.clone())
            }))
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.acp_registry_filter_input).small()),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                if self.acp_registry_only_installed.is_none() {
                                    Button::new("acp-filter-all").primary()
                                } else {
                                    Button::new("acp-filter-all").outline()
                                }
                                .small()
                                .label("All")
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.acp_registry_only_installed = None;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                if self.acp_registry_only_installed == Some(true) {
                                    Button::new("acp-filter-installed").primary()
                                } else {
                                    Button::new("acp-filter-installed").outline()
                                }
                                .small()
                                .label("Installed")
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.acp_registry_only_installed = Some(true);
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                if self.acp_registry_only_installed == Some(false) {
                                    Button::new("acp-filter-available").primary()
                                } else {
                                    Button::new("acp-filter-available").outline()
                                }
                                .small()
                                .label("Not Installed")
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.acp_registry_only_installed = Some(false);
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            )
            .child(list)
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_acp_options_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut mcp_rows = div().w_full().v_flex().gap_1();
        for (idx, srv) in self.config.agent.mcp_servers.iter().enumerate() {
            let target = srv.url.as_deref().or(srv.command.as_deref()).unwrap_or("");
            mcp_rows = mcp_rows.child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(srv.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(target.to_owned()),
                            ),
                    )
                    .child(
                        Button::new(ElementId::Name(format!("acp-mcp-del-{idx}").into()))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if idx < this.config.agent.mcp_servers.len() {
                                    this.config.agent.mcp_servers.remove(idx);
                                    this.persist_config();
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }

        let mut dir_rows = div().w_full().v_flex().gap_1();
        for (idx, dir) in self.config.agent.additional_directories.iter().enumerate() {
            dir_rows = dir_rows.child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(dir.clone()),
                    )
                    .child(
                        Button::new(ElementId::Name(format!("acp-dir-del-{idx}").into()))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if idx < this.config.agent.additional_directories.len() {
                                    this.config.agent.additional_directories.remove(idx);
                                    this.persist_config();
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }

        div()
            .w_full()
            .v_flex()
            .gap_2p5()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .v_flex()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child("Agent Dock Position"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Explorer, Terminal, Diagnostics & Git dock on the opposite side"),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("agent-dock-side-left")
                                    .xsmall()
                                    .outline()
                                    .selected(self.config.agent.dock_side == DockSide::Left)
                                    .label("Left")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.agent.dock_side = DockSide::Left;
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("agent-dock-side-right")
                                    .xsmall()
                                    .outline()
                                    .selected(self.config.agent.dock_side == DockSide::Right)
                                    .label("Right")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.agent.dock_side = DockSide::Right;
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child(render_toggle_row(
                "acp-auto-review-toggle",
                "Antigravity Auto-Review".into(),
                self.config.agent.auto_review,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.agent.auto_review = *checked;
                    this.persist_config();
                    cx.notify();
                }),
                cx,
            ))
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child(
                div()
                    .w_full()
                    .v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child("Additional Directories"),
                            )
                            .child(
                                Button::new("acp-add-extra-dir")
                                    .outline()
                                    .xsmall()
                                    .icon(IconName::Plus)
                                    .label("Add Folder")
                                    .on_click(cx.listener(|_this, _, _, cx| {
                                        Self::pick_acp_additional_directory(cx);
                                    })),
                            ),
                    )
                    .child(dir_rows),
            )
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child(
                div()
                    .w_full()
                    .v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child("MCP Servers"),
                    )
                    .child(mcp_rows)
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .w(px(140.0))
                                    .child(Input::new(&self.acp_mcp_name_input)),
                            )
                            .child(div().flex_1().child(Input::new(&self.acp_mcp_target_input)))
                            .child(
                                Button::new("acp-add-mcp-btn")
                                    .primary()
                                    .small()
                                    .icon(IconName::Plus)
                                    .label("Add")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let name = this
                                            .acp_mcp_name_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        let target = this
                                            .acp_mcp_target_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        if name.is_empty() || target.is_empty() {
                                            return;
                                        }
                                        let entry = if target.starts_with("http://")
                                            || target.starts_with("https://")
                                        {
                                            McpServerConfig {
                                                name,
                                                url: Some(target),
                                                command: None,
                                                args: Vec::new(),
                                            }
                                        } else {
                                            let mut parts = target.split_whitespace();
                                            let cmd = parts.next().unwrap_or("").to_owned();
                                            let args = parts.map(str::to_owned).collect();
                                            McpServerConfig {
                                                name,
                                                url: None,
                                                command: Some(cmd),
                                                args,
                                            }
                                        };
                                        this.config.agent.mcp_servers.push(entry);
                                        this.acp_mcp_name_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        this.acp_mcp_target_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child({
                let mut cli_rows = div().w_full().v_flex().gap_1();
                for (idx, ext) in self.config.agent.external_agents.iter().enumerate() {
                    cli_rows = cli_rows.child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px_2()
                            .py_1()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().background)
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(cx.theme().foreground)
                                            .child(ext.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .truncate()
                                            .child(ext.command.clone()),
                                    ),
                            )
                            .child(
                                Button::new(ElementId::Name(format!("cli-agent-del-{idx}").into()))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if idx < this.config.agent.external_agents.len() {
                                            this.config.agent.external_agents.remove(idx);
                                            this.agent_panel.external_agents =
                                                detect_external_agents(
                                                    &this.config.agent.external_agents,
                                                );
                                            this.persist_config();
                                            cx.notify();
                                        }
                                    })),
                            ),
                    );
                }
                div()
                    .w_full()
                    .v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child("Custom CLI Agents"),
                    )
                    .child(cli_rows)
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .w(px(140.0))
                                    .child(Input::new(&self.custom_cli_name_input)),
                            )
                            .child(div().flex_1().child(Input::new(&self.custom_cli_cmd_input)))
                            .child(
                                Button::new("acp-add-cli-btn")
                                    .primary()
                                    .small()
                                    .icon(IconName::Plus)
                                    .label("Add")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let name = this
                                            .custom_cli_name_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        let command = this
                                            .custom_cli_cmd_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        if name.is_empty() || command.is_empty() {
                                            return;
                                        }
                                        this.config.agent.external_agents.push(
                                            ExternalAgentConfig {
                                                name,
                                                command,
                                                args: Vec::new(),
                                                prompt_flag: None,
                                            },
                                        );
                                        this.agent_panel.external_agents = detect_external_agents(
                                            &this.config.agent.external_agents,
                                        );
                                        this.custom_cli_name_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        this.custom_cli_cmd_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            ),
                    )
            })
    }

}
