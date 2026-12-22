//! Presentation views for the Agent bounded context.

mod options_card;

use crate::shell::FolioShell;
use folio_extensions::infrastructure::acp_registry::AcpRegistryAgent;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::gpui::{
    Context, IntoElement,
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

}
