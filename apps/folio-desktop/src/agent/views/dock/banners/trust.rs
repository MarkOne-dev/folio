//! Presentation views for the Agent bounded context.

use crate::shell::FolioShell;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    Context, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px,
};


impl FolioShell {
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

}
