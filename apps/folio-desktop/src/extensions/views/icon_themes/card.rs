//! Presentation views for the Extensions bounded context.

use crate::shell::FolioShell;
use folio_extensions::infrastructure::icon_theme_registry::ZedIconThemeExtension;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Styled as _, div, px,
};

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_icon_theme_card(
        &self,
        idx: usize,
        ext: &ZedIconThemeExtension,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_installed = self.installed_icon_theme_ids.contains(&ext.id);
        let is_installing = self.installing_icon_theme_ids.contains(&ext.id);
        let is_active = self.config.general.icon_theme.as_deref() == Some(ext.id.as_str());
        let reaction = self.icon_theme_recent_reactions.get(&ext.id);

        let (border_color, card_bg) = if is_installing {
            (
                cx.theme().primary.opacity(0.60),
                cx.theme().primary.opacity(0.05),
            )
        } else if let Some((ok, _, ts)) = reaction {
            let elapsed = ts.elapsed().as_secs_f32();
            let fade = (1.0 - (elapsed / 2.4)).clamp(0.15, 1.0);
            if *ok {
                (
                    cx.theme().success.opacity(0.8 * fade),
                    cx.theme().success.opacity(0.08 * fade),
                )
            } else {
                (
                    cx.theme().danger.opacity(0.85 * fade),
                    cx.theme().danger.opacity(0.08 * fade),
                )
            }
        } else if is_active {
            (cx.theme().primary, cx.theme().primary.opacity(0.08))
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

        if !ext.version.trim().is_empty() {
            let ver = if ext.version.starts_with('v') {
                ext.version.clone()
            } else {
                format!("v{}", ext.version)
            };
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(ver),
            );
        }

        if ext.download_count > 0 {
            let dl_label = if ext.download_count >= 1000 {
                format!("{}k downloads", ext.download_count / 1000)
            } else {
                format!("{} downloads", ext.download_count)
            };
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(dl_label),
            );
        }

        let mut meta_row = div().h_flex().items_center().gap_2().flex_wrap();
        if !ext.authors.is_empty() {
            meta_row = meta_row.child(
                div()
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(ext.authors.join(", ")),
            );
        }
        if !ext.repository.trim().is_empty() {
            let repo_url = ext.repository.clone();
            meta_row = meta_row.child(
                Button::new(ElementId::Name(format!("icon-theme-repo-{idx}").into()))
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::GitBranch)
                    .label("Repo")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.open_url(&repo_url);
                    })),
            );
        }
        if let Some((ok, Some(note), _)) = reaction {
            meta_row = meta_row.child(
                div()
                    .text_size(px(10.0))
                    .text_color(if *ok {
                        cx.theme().success
                    } else {
                        cx.theme().danger
                    })
                    .child(note.clone()),
            );
        }

        let ext_clone = ext.clone();
        let id_use = ext.id.clone();
        let id_remove = ext.id.clone();
        let action_el = if is_installing {
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .px_2p5()
                .py_1()
                .rounded(cx.theme().radius)
                .bg(cx.theme().primary.opacity(0.14))
                .text_xs()
                .text_color(cx.theme().primary)
                .child(Spinner::new().xsmall().color(cx.theme().primary))
                .child("Installing…")
                .into_any_element()
        } else if is_installed {
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .child(if is_active {
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().primary.opacity(0.16))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().primary)
                        .child("● Active")
                        .into_any_element()
                } else {
                    Button::new(ElementId::Name(format!("icon-theme-use-{idx}").into()))
                        .primary()
                        .xsmall()
                        .label("Use")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_icon_theme(Some(id_use.clone()), None, cx);
                        }))
                        .into_any_element()
                })
                .child(
                    Button::new(ElementId::Name(format!("icon-theme-remove-{idx}").into()))
                        .outline()
                        .xsmall()
                        .label("Remove")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.uninstall_icon_theme(&id_remove, cx);
                        })),
                )
                .into_any_element()
        } else {
            Button::new(ElementId::Name(format!("icon-theme-install-{idx}").into()))
                .primary()
                .xsmall()
                .label("Install")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.install_icon_theme(ext_clone.clone(), true, cx);
                }))
                .into_any_element()
        };

        div()
            .id(ElementId::Name(format!("icon-theme-card-{idx}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(border_color)
            .bg(card_bg)
            .hover(|s| {
                s.bg(cx.theme().accent.opacity(0.32))
                    .border_color(cx.theme().primary.opacity(0.45))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .gap_1()
                    .child(title_row)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(ext.description.clone()),
                    )
                    .child(meta_row),
            )
            .child(action_el)
    }

}
