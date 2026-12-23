//! Presentation views for the Intelligence bounded context.

use crate::icons::FolioIcon;
use crate::shell::FolioShell;
use folio_extensions::infrastructure::lsp_registry::{LspCompatibility, LspRegistryPackage};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Styled as _, div, px,
};

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_lsp_package_card(
        &self,
        idx: usize,
        pkg: &LspRegistryPackage,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_installed = self.installed_lsp_names.contains(&pkg.name);
        let installed_ver = self.installed_lsp_versions.get(&pkg.name);
        let latest_ver = pkg.version();
        let update_available = match (installed_ver, latest_ver.as_deref()) {
            (Some(inst), Some(lat)) => !lat.is_empty() && inst != lat,
            _ => false,
        };
        let is_installing = self.installing_lsp_names.contains(&pkg.name);
        let compat = pkg.check_compatibility();
        let reaction = self.lsp_recent_reactions.get(&pkg.name);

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
                    .child(pkg.name.clone()),
            );

        if let Some(ver) = pkg.version() {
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

        title_row = title_row.child(
            div()
                .flex_shrink_0()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().primary.opacity(0.12))
                .text_size(px(10.0))
                .text_color(cx.theme().primary)
                .child(pkg.source_ecosystem()),
        );

        for cat in pkg.categories.iter().filter(|c| *c != "LSP").take(2) {
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(cat.clone()),
            );
        }

        let langs_shown = pkg.languages.iter().take(3);
        for lang in langs_shown {
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().foreground.opacity(0.8))
                    .child(lang.clone()),
            );
        }
        if pkg.languages.len() > 3 {
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("+{}", pkg.languages.len() - 3)),
            );
        }

        let support = pkg.platform_support();
        let mut meta_row = div().h_flex().items_center().gap_2().flex_wrap();
        let mut os_icons = div().h_flex().items_center().gap_1();
        if support.linux {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::Linux)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if support.macos {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::MacOs)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if support.windows {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::Windows)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        meta_row = meta_row.child(os_icons);

        let arch_label = match (support.x64, support.arm64, support.universal) {
            (_, _, true) => "Universal (x64 / arm64)",
            (true, true, false) => "x64 · arm64",
            (true, false, false) => "x64",
            (false, true, false) => "arm64",
            (false, false, false) => "Platform-specific",
        };
        meta_row = meta_row.child(
            div()
                .text_size(px(10.0))
                .text_color(cx.theme().muted_foreground)
                .child(arch_label),
        );

        if let Some(homepage) = pkg.homepage.clone() {
            meta_row = meta_row.child(
                Button::new(ElementId::Name(format!("lsp-docs-{idx}").into()))
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::ExternalLink)
                    .label("Docs")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.open_url(&homepage);
                    })),
            );
        }

        if let Some((ok, Some(note), _)) = reaction {
            let color = if *ok {
                cx.theme().success
            } else {
                cx.theme().danger
            };
            meta_row = meta_row.child(
                div()
                    .text_size(px(10.0))
                    .text_color(color)
                    .child(note.clone()),
            );
        } else if !is_installed {
            match &compat {
                LspCompatibility::Supported => {}
                LspCompatibility::UnsupportedPlatform { reason } => {
                    meta_row = meta_row.child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().warning.opacity(0.14))
                            .text_size(px(10.0))
                            .text_color(cx.theme().warning)
                            .child(reason.clone()),
                    );
                }
                LspCompatibility::MissingTool { tool } => {
                    meta_row = meta_row.child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().warning.opacity(0.14))
                            .text_size(px(10.0))
                            .text_color(cx.theme().warning)
                            .child(format!("Requires `{tool}` on PATH")),
                    );
                }
            }
        }

        let pkg_clone = pkg.clone();
        let name_owned = pkg.name.clone();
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
                .gap_2()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .px_1p5()
                        .py_0p5()
                        .rounded(cx.theme().radius)
                        .bg(if update_available {
                            cx.theme().warning.opacity(0.16)
                        } else {
                            cx.theme().success.opacity(0.14)
                        })
                        .text_size(px(10.0))
                        .text_color(if update_available {
                            cx.theme().warning
                        } else {
                            cx.theme().success
                        })
                        .child(if update_available {
                            format!(
                                "↑ v{} → v{}",
                                installed_ver.map_or("", String::as_str),
                                latest_ver.as_deref().unwrap_or("")
                            )
                        } else {
                            "● Installed".to_owned()
                        }),
                )
                .children(update_available.then(|| {
                    let pkg_up = pkg_clone.clone();
                    Button::new(ElementId::Name(format!("lsp-update-{idx}").into()))
                        .primary()
                        .xsmall()
                        .label("Update")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_lsp_server(pkg_up.clone(), cx);
                        }))
                }))
                .child(
                    Button::new(ElementId::Name(format!("lsp-remove-{idx}").into()))
                        .outline()
                        .xsmall()
                        .label("Remove")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.uninstall_lsp_server(&name_owned, cx);
                        })),
                )
                .into_any_element()
        } else {
            match compat {
                LspCompatibility::Supported => {
                    Button::new(ElementId::Name(format!("lsp-install-{idx}").into()))
                        .primary()
                        .xsmall()
                        .label("Install")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_lsp_server(pkg_clone.clone(), cx);
                        }))
                        .into_any_element()
                }
                LspCompatibility::UnsupportedPlatform { .. } => {
                    Button::new(ElementId::Name(format!("lsp-incompatible-{idx}").into()))
                        .outline()
                        .xsmall()
                        .disabled(true)
                        .label("Incompatible")
                        .into_any_element()
                }
                LspCompatibility::MissingTool { tool } => {
                    Button::new(ElementId::Name(format!("lsp-missing-tool-{idx}").into()))
                        .outline()
                        .xsmall()
                        .disabled(true)
                        .label(format!("Needs {tool}"))
                        .into_any_element()
                }
            }
        };

        let mut left_col = div()
            .flex_1()
            .min_w_0()
            .v_flex()
            .gap_1p5()
            .child(title_row)
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(pkg.description.lines().next().unwrap_or("").to_owned()),
            )
            .child(meta_row);

        if is_installing {
            let (pct, stage) = self
                .lsp_install_progress
                .get(&pkg.name)
                .cloned()
                .unwrap_or_else(|| (15.0, format!("Installing {}…", pkg.name)));
            left_col = left_col.child(
                div()
                    .w_full()
                    .v_flex()
                    .gap_1()
                    .child(
                        Progress::new(ElementId::Name(format!("lsp-progress-{idx}").into()))
                            .xsmall()
                            .value(pct)
                            .color(cx.theme().primary),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(cx.theme().primary)
                            .child(format!("{stage} ({pct:.0}%)")),
                    ),
            );
        }

        div()
            .id(ElementId::Name(format!("lsp-card-{idx}").into()))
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
            .child(left_col)
            .child(action_el)
    }

}
