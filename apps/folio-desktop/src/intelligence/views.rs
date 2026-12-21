//! Presentation views for the Intelligence bounded context.

use crate::icons::FolioIcon;
use crate::shell::FolioShell;
use folio_extensions::infrastructure::lsp_registry::{LspCompatibility, LspRegistryPackage};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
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
            .child(
                div()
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
                    .child(meta_row),
            )
            .child(action_el)
    }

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
