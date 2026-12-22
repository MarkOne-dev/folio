//! Presentation views for Zed themes catalog and theme cards.

use crate::shell::FolioShell;
use folio_extensions::infrastructure::theme_registry::ZedThemeExtension;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Styled as _, div, px,
};

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_zed_theme_catalog(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let total = self.theme_registry.len();
        let installed_count = self.installed_theme_ids.len();
        let needle = self.theme_filter.trim().to_ascii_lowercase();
        let filtered: Vec<&ZedThemeExtension> = self
            .theme_registry
            .iter()
            .filter(|ext| {
                let is_installed = self.installed_theme_ids.contains(&ext.id);
                let matches_tab = match self.theme_only_installed {
                    None => true,
                    Some(want) => is_installed == want,
                };
                let matches_query = needle.is_empty()
                    || ext.name.to_ascii_lowercase().contains(&needle)
                    || ext.id.to_ascii_lowercase().contains(&needle)
                    || ext.description.to_ascii_lowercase().contains(&needle)
                    || ext
                        .authors
                        .iter()
                        .any(|a| a.to_ascii_lowercase().contains(&needle));
                matches_tab && matches_query
            })
            .take(50)
            .collect();

        let refresh_btn = if self.theme_refreshing {
            Button::new("zed-theme-registry-refresh")
                .outline()
                .xsmall()
                .loading(true)
                .label("Refreshing…")
        } else {
            Button::new("zed-theme-registry-refresh")
                .outline()
                .xsmall()
                .icon(LucideIcon::RefreshCw)
                .label("Refresh")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_theme_registry(cx);
                }))
        };

        let mut list = div().w_full().v_flex().gap_2();
        if filtered.is_empty() {
            if self.theme_refreshing {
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
                        .child("No Zed themes cached yet. Click Refresh to load themes from zed.dev."),
                );
            }
        } else {
            for (idx, ext) in filtered.into_iter().enumerate() {
                list = list.child(self.render_zed_theme_card(idx, ext, cx));
            }
        }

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
                                "{total} Zed theme packs · {installed_count} installed"
                            )),
                    )
                    .child(refresh_btn),
            )
            .children(self.theme_registry_status.as_ref().map(|msg| {
                let is_busy = self.theme_refreshing || !self.installing_theme_ids.is_empty();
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
                        ProgressCircle::new("zed-theme-status-progress")
                            .xsmall()
                            .loading(true)
                            .color(cx.theme().primary)
                    }))
                    .child(msg.clone())
            }))
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.theme_filter_input)))
                    .child(
                        Button::new("zed-theme-filter-all")
                            .outline()
                            .xsmall()
                            .selected(self.theme_only_installed.is_none())
                            .label("All")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.theme_only_installed = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("zed-theme-filter-installed")
                            .outline()
                            .xsmall()
                            .selected(self.theme_only_installed == Some(true))
                            .label("Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.theme_only_installed = Some(true);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("zed-theme-filter-missing")
                            .outline()
                            .xsmall()
                            .selected(self.theme_only_installed == Some(false))
                            .label("Not Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.theme_only_installed = Some(false);
                                cx.notify();
                            })),
                    ),
            )
            .child(list)
    }

    #[expect(clippy::too_many_lines)]
    fn render_zed_theme_card(
        &self,
        idx: usize,
        ext: &ZedThemeExtension,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_installed = self.installed_theme_ids.contains(&ext.id);
        let is_installing = self.installing_theme_ids.contains(&ext.id);
        let author = ext.authors.first().cloned().unwrap_or_default();

        let (border_color, card_bg) = if is_installing {
            (
                cx.theme().primary.opacity(0.60),
                cx.theme().primary.opacity(0.05),
            )
        } else {
            (cx.theme().border, cx.theme().secondary)
        };

        let mut title_row = div()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h_flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(ext.name.clone()),
            );

        if !ext.version.is_empty() {
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("v{}", ext.version)),
            );
        }

        title_row = title_row.child(
            div()
                .flex_shrink_0()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().primary.opacity(0.12))
                .text_size(px(10.0))
                .text_color(cx.theme().primary)
                .child("zed.dev"),
        );

        let ext_clone = ext.clone();
        let rm_id = ext.id.clone();

        let action_btn = if is_installing {
            Button::new(ElementId::Name(format!("zed-theme-inst-{idx}").into()))
                .outline()
                .xsmall()
                .loading(true)
                .label("Installing…")
        } else if is_installed {
            Button::new(ElementId::Name(format!("zed-theme-rm-{idx}").into()))
                .outline()
                .xsmall()
                .label("Uninstall")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.uninstall_zed_theme(&rm_id, cx);
                }))
        } else {
            Button::new(ElementId::Name(format!("zed-theme-get-{idx}").into()))
                .primary()
                .xsmall()
                .label("Install")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.install_zed_theme(ext_clone.clone(), cx);
                }))
        };

        div()
            .id(ElementId::Name(format!("zed-theme-card-{idx}").into()))
            .w_full()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(border_color)
            .bg(card_bg)
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .gap_1()
                    .child(title_row)
                    .children((!ext.description.is_empty()).then(|| {
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(ext.description.clone())
                    }))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(10.0))
                            .text_color(cx.theme().muted_foreground)
                            .children((!author.is_empty()).then(|| div().child(author)))
                            .child(div().child(format!("↓ {}", ext.download_count))),
                    ),
            )
            .child(action_btn)
    }
}
