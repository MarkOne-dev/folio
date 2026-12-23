//! Presentation views for the Settings bounded context.

use crate::extensions::themes::{parse_swatch_color, theme_preview_colors, user_themes_dir};
use crate::shell::FolioShell;
use folio_settings::config::ThemePreference;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, ThemeMode, ThemeRegistry};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px,
};

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_theme_gallery(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let saved_theme_name = self.config.general.theme_name.clone();
        let preview_theme_name = self.pending_theme_preview.clone();
        let all_themes: Vec<_> = ThemeRegistry::global(cx)
            .sorted_themes()
            .into_iter()
            .filter(|cfg| self.theme_mode_filter.is_none_or(|want| cfg.mode == want))
            .cloned()
            .collect();

        let mut theme_cards = div()
            .id("theme-cards-grid")
            .w_full()
            .h_flex()
            .flex_wrap()
            .gap_2();
        for (idx, cfg) in all_themes.into_iter().enumerate() {
            let saved_mode = match self.config.general.theme {
                ThemePreference::Light => ThemeMode::Light,
                ThemePreference::Dark => ThemeMode::Dark,
            };
            let is_saved = saved_theme_name
                .as_deref()
                .is_some_and(|n| n == cfg.name.as_ref())
                || (saved_theme_name.is_none() && cfg.is_default && cfg.mode == saved_mode);
            let is_previewing = preview_theme_name
                .as_deref()
                .is_some_and(|n| n == cfg.name.as_ref());
            let (bg_hex, surf_hex, pri_hex, fg_hex) = theme_preview_colors(&cfg, cx);
            let sw_bg = parse_swatch_color(&bg_hex).unwrap_or_else(|| cx.theme().background);
            let sw_surf = parse_swatch_color(&surf_hex).unwrap_or_else(|| cx.theme().secondary);
            let sw_pri = parse_swatch_color(&pri_hex).unwrap_or_else(|| cx.theme().primary);
            let sw_text = parse_swatch_color(&fg_hex).unwrap_or_else(|| cx.theme().foreground);
            let click_name = cfg.name.to_string();
            let mode_label = if cfg.mode == ThemeMode::Dark {
                "Dark"
            } else {
                "Light"
            };

            theme_cards = theme_cards.child(
                div()
                    .id(ElementId::Name(format!("theme-card-{idx}").into()))
                    .w(px(210.0))
                    .p_2p5()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(if is_previewing || is_saved {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .bg(if is_previewing || is_saved {
                        cx.theme().primary.opacity(0.08)
                    } else {
                        cx.theme().secondary
                    })
                    .cursor_pointer()
                    .hover(|s| {
                        s.border_color(cx.theme().primary.opacity(0.65))
                            .bg(cx.theme().accent.opacity(0.35))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pending_theme_locked = true;
                        this.preview_theme_live(Some(&click_name), window, cx);
                    }))
                    .v_flex()
                    .gap_2()
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(cfg.name.clone()),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().background)
                                    .text_size(px(10.0))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(mode_label),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .size(px(14.0))
                                            .rounded_full()
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .bg(sw_bg),
                                    )
                                    .child(
                                        div()
                                            .size(px(14.0))
                                            .rounded_full()
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .bg(sw_surf),
                                    )
                                    .child(
                                        div()
                                            .size(px(14.0))
                                            .rounded_full()
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .bg(sw_pri),
                                    )
                                    .child(
                                        div()
                                            .size(px(14.0))
                                            .rounded_full()
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .bg(sw_text),
                                    ),
                            )
                            .children(if is_previewing && !is_saved {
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
                    ),
            );
        }

        let theme_toolbar = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .py_1p5()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("theme-filter-all")
                            .outline()
                            .xsmall()
                            .selected(self.theme_mode_filter.is_none())
                            .label("All")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.theme_mode_filter = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("theme-filter-dark")
                            .outline()
                            .xsmall()
                            .selected(self.theme_mode_filter == Some(ThemeMode::Dark))
                            .label("Dark")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.theme_mode_filter = Some(ThemeMode::Dark);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("theme-filter-light")
                            .outline()
                            .xsmall()
                            .selected(self.theme_mode_filter == Some(ThemeMode::Light))
                            .label("Light")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.theme_mode_filter = Some(ThemeMode::Light);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                Button::new("theme-open-folder")
                    .outline()
                    .xsmall()
                    .icon(LucideIcon::FolderOpen)
                    .label("Open Themes Folder")
                    .on_click(cx.listener(|_, _, _, cx| {
                        let dir = user_themes_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        cx.open_url(&folio_kernel::path_to_file_uri(&dir));
                    })),
            );

        div()
            .w_full()
            .v_flex()
            .gap_1p5()
            .child(theme_toolbar)
            .children(self.pending_theme_preview.as_ref().map(|preview_name| {
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .my_1()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().primary.opacity(0.65))
                    .bg(cx.theme().primary.opacity(0.1))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(format!("Previewing theme: {preview_name}")),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("theme-preview-cancel")
                                    .outline()
                                    .xsmall()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.revert_theme_preview(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("theme-preview-confirm")
                                    .primary()
                                    .xsmall()
                                    .label("Confirm & Save")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_theme_preview(window, cx);
                                    })),
                            ),
                    )
            }))
            .child(theme_cards)
    }

}
