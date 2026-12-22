//! Presentation views for the Intelligence bounded context.

mod card;

use crate::shell::FolioShell;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::gpui::{
    Context, FontWeight, IntoElement, ParentElement as _,
    Styled as _, div, px,
};

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_languages_lsp_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let needle = self.lsp_filter.trim().to_ascii_lowercase();
        let total = self.lsp_registry.len();
        let installed_count = self.installed_lsp_names.len();

        let mut list = div().w_full().v_flex().gap_2();
        if total == 0 {
            if self.lsp_refreshing {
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
                                    .child(Skeleton::new().w(px(180.0)).h(px(14.0)).rounded(cx.theme().radius))
                                    .child(Skeleton::new().secondary().w_3_4().h(px(11.0)).rounded(cx.theme().radius)),
                            )
                            .child(Skeleton::new().w(px(64.0)).h(px(24.0)).rounded(cx.theme().radius)),
                    );
                }
            } else {
                list = list.child(
                    div()
                        .p_4()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            "Click Refresh to fetch Language Servers from mason-org/mason-registry.",
                        ),
                );
            }
        } else {
            for (idx, pkg) in self
                .lsp_registry
                .iter()
                .filter(|pkg| {
                    let is_inst = self.installed_lsp_names.contains(&pkg.name);
                    if let Some(only) = self.lsp_only_installed
                        && is_inst != only
                    {
                        return false;
                    }
                    needle.is_empty()
                        || pkg.name.to_ascii_lowercase().contains(&needle)
                        || pkg.description.to_ascii_lowercase().contains(&needle)
                        || pkg
                            .languages
                            .iter()
                            .any(|l| l.to_ascii_lowercase().contains(&needle))
                })
                .take(60)
                .enumerate()
            {
                list = list.child(self.render_lsp_package_card(idx, pkg, cx));
            }
        }

        let refresh_btn = if self.lsp_refreshing {
            Button::new("lsp-registry-refresh")
                .outline()
                .xsmall()
                .loading(true)
                .label("Refreshing…")
        } else {
            Button::new("lsp-registry-refresh")
                .outline()
                .xsmall()
                .icon(LucideIcon::RefreshCw)
                .label("Refresh")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_lsp_registry(cx);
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
                                "{total} language servers · {installed_count} installed"
                            )),
                    )
                    .child(refresh_btn),
            )
            .children(self.lsp_registry_status.as_ref().map(|msg| {
                let is_busy = self.lsp_refreshing || !self.installing_lsp_names.is_empty();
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
                        ProgressCircle::new("lsp-status-progress")
                            .xsmall()
                            .loading(true)
                            .color(cx.theme().primary)
                    }))
                    .child(msg.clone())
            }))
            .child(
                div()
                    .w_full()
                    .px_3()
                    .py_2()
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
                            .v_flex()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().foreground)
                                    .child("Suggest missing LSP when opening files"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Show a bottom-right install notification for unsupported file extensions."),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .children(
                                (!self.config.general.ignored_lsp_suggestions.is_empty()).then(|| {
                                    let count = self.config.general.ignored_lsp_suggestions.len();
                                    Button::new("lsp-reset-ignored")
                                        .ghost()
                                        .xsmall()
                                        .label(format!("Reset ignored ({count})"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.config.general.ignored_lsp_suggestions.clear();
                                            this.prompted_lsp_suggestions.clear();
                                            this.persist_config();
                                            cx.notify();
                                        }))
                                }),
                            )
                            .child(
                                Switch::new("lsp-suggest-missing-switch")
                                    .small()
                                    .checked(self.config.general.suggest_missing_lsp)
                                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                        this.config.general.suggest_missing_lsp = *checked;
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.lsp_filter_input)))
                    .child(
                        Button::new("lsp-filter-all")
                            .outline()
                            .xsmall()
                            .selected(self.lsp_only_installed.is_none())
                            .label("All")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.lsp_only_installed = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("lsp-filter-installed")
                            .outline()
                            .xsmall()
                            .selected(self.lsp_only_installed == Some(true))
                            .label("Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.lsp_only_installed = Some(true);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("lsp-filter-missing")
                            .outline()
                            .xsmall()
                            .selected(self.lsp_only_installed == Some(false))
                            .label("Not Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.lsp_only_installed = Some(false);
                                cx.notify();
                            })),
                    ),
            )
            .child(list)
    }
}
