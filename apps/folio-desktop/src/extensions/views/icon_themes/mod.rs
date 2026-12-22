//! Presentation views for the Extensions bounded context.

mod card;

use crate::icons::icon_theme_svg_element;
use crate::shell::FolioShell;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_icon_themes_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let needle = self.icon_theme_filter.trim().to_ascii_lowercase();
        let total = self.icon_theme_registry.len();
        let installed_count = self.installed_icon_theme_ids.len();

        let mut list = div().w_full().v_flex().gap_2();
        if total == 0 {
            if self.icon_theme_refreshing {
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
                                    .child(Skeleton::new().w(px(170.0)).h(px(14.0)).rounded(cx.theme().radius))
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
                        .child("Click Refresh to fetch Zed Icon Themes from api.zed.dev/extensions."),
                );
            }
        } else {
            for (idx, ext) in self
                .icon_theme_registry
                .iter()
                .filter(|ext| {
                    let is_inst = self.installed_icon_theme_ids.contains(&ext.id);
                    if let Some(only) = self.icon_theme_only_installed
                        && is_inst != only
                    {
                        return false;
                    }
                    needle.is_empty()
                        || ext.name.to_ascii_lowercase().contains(&needle)
                        || ext.id.to_ascii_lowercase().contains(&needle)
                        || ext.description.to_ascii_lowercase().contains(&needle)
                })
                .take(40)
                .enumerate()
            {
                list = list.child(self.render_icon_theme_card(idx, ext, cx));
            }
        }

        let refresh_btn = if self.icon_theme_refreshing {
            Button::new("icon-theme-refresh")
                .outline()
                .xsmall()
                .loading(true)
                .label("Refreshing…")
        } else {
            Button::new("icon-theme-refresh")
                .outline()
                .xsmall()
                .icon(LucideIcon::RefreshCw)
                .label("Refresh")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_icon_theme_registry(cx);
                }))
        };

        let variants = &self.installed_icon_variants;
        let saved_ext = self.config.general.icon_theme.as_deref();
        let saved_variant = self.config.general.icon_theme_variant.as_deref();
        let active_resolved_name = self
            .active_icon_theme
            .as_ref()
            .map(|t| t.theme.name.as_str());

        let mut variant_cards = div()
            .id("icon-theme-variants-grid")
            .w_full()
            .v_flex()
            .gap_1();

        let is_default_saved = saved_ext.is_none();
        let is_default_preview = self
            .pending_icon_theme_preview
            .as_ref()
            .is_some_and(|(e, _)| e.is_none());
        variant_cards = variant_cards.child(
            div()
                .id("icon-variant-default")
                .w_full()
                .px_3()
                .py_2()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(if is_default_preview || is_default_saved {
                    cx.theme().primary
                } else {
                    cx.theme().border
                })
                .bg(if is_default_preview || is_default_saved {
                    cx.theme().primary.opacity(0.08)
                } else {
                    cx.theme().secondary
                })
                .cursor_pointer()
                .hover(|s| {
                    s.border_color(cx.theme().primary.opacity(0.65))
                        .bg(cx.theme().accent.opacity(0.35))
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.pending_icon_theme_locked = true;
                    this.preview_icon_theme_live(None, None, cx);
                }))
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(LucideIcon::Folder)
                                .xsmall()
                                .text_color(cx.theme().muted_foreground),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child("Default (Lucide)"),
                        ),
                )
                .children(if is_default_preview && !is_default_saved {
                    Some(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().warning)
                            .child("● Preview"),
                    )
                } else if is_default_saved {
                    Some(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().primary)
                            .child("● Active"),
                    )
                } else {
                    None
                }),
        );

        for (vidx, var) in variants.iter().enumerate() {
            let is_saved = saved_ext == Some(var.extension_id.as_str())
                && (saved_variant == Some(var.name.as_str())
                    || (saved_variant.is_none()
                        && active_resolved_name == Some(var.name.as_str())));
            let is_preview = self
                .pending_icon_theme_preview
                .as_ref()
                .is_some_and(|(e, v)| {
                    e.as_deref() == Some(var.extension_id.as_str())
                        && v.as_deref() == Some(var.name.as_str())
                });
            let click_ext = var.extension_id.clone();
            let click_var = var.name.clone();
            let sample_icon = var.sample_folder_asset.as_deref().map_or_else(
                || {
                    Icon::new(LucideIcon::Folder)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground)
                        .into_any_element()
                },
                |asset| icon_theme_svg_element(asset, 16.0, cx),
            );

            variant_cards = variant_cards.child(
                div()
                    .id(ElementId::Name(format!("icon-variant-{vidx}").into()))
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(if is_preview || is_saved {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .bg(if is_preview || is_saved {
                        cx.theme().primary.opacity(0.08)
                    } else {
                        cx.theme().secondary
                    })
                    .cursor_pointer()
                    .hover(|s| {
                        s.border_color(cx.theme().primary.opacity(0.65))
                            .bg(cx.theme().accent.opacity(0.35))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pending_icon_theme_locked = true;
                        this.preview_icon_theme_live(Some(&click_ext), Some(&click_var), cx);
                    }))
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(sample_icon)
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(var.name.clone()),
                            )
                            .children((!var.appearance.is_empty()).then(|| {
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().background)
                                    .text_size(px(10.0))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(var.appearance.clone())
                            }))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(var.extension_id.clone()),
                            ),
                    )
                    .children(if is_preview && !is_saved {
                        Some(
                            div()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().warning)
                                .child("● Preview"),
                        )
                    } else if is_saved {
                        Some(
                            div()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().primary)
                                .child("● Active"),
                        )
                    } else {
                        None
                    }),
            );
        }

        div()
            .w_full()
            .v_flex()
            .gap_2p5()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(format!(
                        "Active Icon Theme ({} variants installed)",
                        variants.len()
                    )),
            )
            .children(self.pending_icon_theme_preview.as_ref().map(|(e, v)| {
                let label = match (e.as_deref(), v.as_deref()) {
                    (_, Some(name)) => name.to_owned(),
                    (Some(id), None) => id.to_owned(),
                    (None, None) => "Default (Lucide)".to_owned(),
                };
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().primary.opacity(0.65))
                    .bg(cx.theme().primary.opacity(0.1))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(format!("Previewing icon theme: {label}")),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("icon-theme-preview-cancel")
                                    .outline()
                                    .xsmall()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.revert_icon_theme_preview(cx);
                                    })),
                            )
                            .child(
                                Button::new("icon-theme-preview-confirm")
                                    .primary()
                                    .xsmall()
                                    .label("Confirm & Save")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_icon_theme_preview(cx);
                                    })),
                            ),
                    )
            }))
            .child(variant_cards)
            .child(
                div()
                    .pt_2()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{total} icon theme packs · {installed_count} installed"
                            )),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .children(self.config.general.icon_theme.is_some().then(|| {
                                Button::new("icon-theme-reset-default")
                                    .outline()
                                    .xsmall()
                                    .label("Use Default Icons")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.select_icon_theme(None, None, cx);
                                    }))
                            }))
                            .child(refresh_btn),
                    ),
            )
            .children(self.icon_theme_status.as_ref().map(|msg| {
                let is_busy =
                    self.icon_theme_refreshing || !self.installing_icon_theme_ids.is_empty();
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
                        ProgressCircle::new("icon-theme-status-progress")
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
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.icon_theme_filter_input)),
                    )
                    .child(
                        Button::new("icon-theme-filter-all")
                            .outline()
                            .xsmall()
                            .selected(self.icon_theme_only_installed.is_none())
                            .label("All")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.icon_theme_only_installed = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("icon-theme-filter-installed")
                            .outline()
                            .xsmall()
                            .selected(self.icon_theme_only_installed == Some(true))
                            .label("Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.icon_theme_only_installed = Some(true);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("icon-theme-filter-available")
                            .outline()
                            .xsmall()
                            .selected(self.icon_theme_only_installed == Some(false))
                            .label("Not Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.icon_theme_only_installed = Some(false);
                                cx.notify();
                            })),
                    ),
            )
            .child(list)
    }
}
