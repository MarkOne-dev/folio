//! Individual Document Engine card component.

use super::views::{format_install_progress, progress_metrics};
use crate::icons::FolioIcon;
use crate::shell::FolioShell;
use folio_extensions::infrastructure::engine_registry::{
    EngineRegistryPackage, EngineToolchainSource, system_install_command,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::marker::{Marker, MarkerContent, MarkerLoadingStyle};
use gpui_kit::component::progress::{Progress, ProgressCircle};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Styled as _, div, px,
};

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(super) fn render_engine_card(
        &self,
        pkg: &EngineRegistryPackage,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let resolved = self
            .engine_resolved_cache
            .get(&pkg.id)
            .and_then(|r| r.as_ref());
        let installed_versions = self
            .engine_installed_versions_cache
            .get(&pkg.id)
            .map_or(&[][..], Vec::as_slice);
        let is_installing = self.engine_installing.contains(&pkg.id);
        let latest_ver = pkg.releases.first().map(|r| r.version.clone());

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
                    .child(pkg.name.clone()),
            );

        if let Some(ver) = resolved
            .as_ref()
            .map(|r| r.version.clone())
            .or_else(|| latest_ver.clone())
        {
            title_row = title_row.child(Tag::secondary().outline().xsmall().child(ver));
        }

        title_row = title_row.child(
            Tag::secondary()
                .outline()
                .xsmall()
                .child(pkg.source.clone()),
        );

        for ext in pkg.extensions.iter().take(3) {
            title_row = title_row.child(
                Tag::secondary()
                    .outline()
                    .xsmall()
                    .child(format!(".{ext}")),
            );
        }

        let mut os_icons = div().h_flex().items_center().gap_1();
        if pkg.platforms.linux {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::Linux)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if pkg.platforms.macos {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::MacOs)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if pkg.platforms.windows {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::Windows)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }

        let origin_tag = match resolved.as_ref().map(|r| r.source) {
            Some(EngineToolchainSource::Managed) => Some(
                Tag::success()
                    .outline()
                    .rounded_full()
                    .xsmall()
                    .child("Installed · Folio"),
            ),
            Some(EngineToolchainSource::CustomPath) => Some(
                Tag::info()
                    .outline()
                    .rounded_full()
                    .xsmall()
                    .child("Custom"),
            ),
            Some(EngineToolchainSource::SystemPath) => Some(
                Tag::success()
                    .outline()
                    .rounded_full()
                    .xsmall()
                    .child("Installed · PATH"),
            ),
            None => None,
        };

        let mut meta_row = div()
            .h_flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .child(os_icons)
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(pkg.repo.clone()),
            );

        if let Some(tag) = origin_tag {
            meta_row = meta_row.child(tag);
        }

        let is_system_installed =
            resolved.is_some_and(|r| r.source == EngineToolchainSource::SystemPath);
        let is_custom_path =
            resolved.is_some_and(|r| r.source == EngineToolchainSource::CustomPath);
        let id_install = pkg.id.clone();
        let id_browse = pkg.id.clone();
        let id_clear = pkg.id.clone();

        let mut card = div()
            .id(ElementId::Name(format!("engine-card-{}", pkg.id).into()))
            .w_full()
            .v_flex()
            .gap_2()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(border_color)
            .bg(card_bg)
            .child(
                div()
                    .w_full()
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
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(pkg.description.clone()),
                            )
                            .child(meta_row),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .children(is_installing.then(|| {
                                let prog = self.engine_install_progress.get(&pkg.id);
                                let (pct, indeterminate) = progress_metrics(prog);
                                ProgressCircle::new(ElementId::Name(
                                    format!("engine-circle-{}", pkg.id).into(),
                                ))
                                .xsmall()
                                .loading(indeterminate)
                                .value(pct)
                                .color(cx.theme().primary)
                            }))
                            .child(
                                Button::new(ElementId::Name(
                                    format!("engine-install-{}", pkg.id).into(),
                                ))
                                .primary()
                                .xsmall()
                                .label(if is_installing {
                                    "Installing…".to_owned()
                                } else if let Some(ver) = &latest_ver {
                                    format!("Install {ver}")
                                } else {
                                    "Install Latest".to_owned()
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.install_engine_toolchain_action(
                                        id_install.clone(),
                                        None,
                                        cx,
                                    );
                                })),
                            )
                            .children(system_install_command(&pkg.id).map(|sys| {
                                let pkg_id_sys = pkg.id.clone();
                                let (sys_cmd, hover_title) = if is_system_installed {
                                    (
                                        sys.uninstall_command,
                                        format!("Uninstall via {} ({})", sys.os_label, sys.manager),
                                    )
                                } else {
                                    (
                                        sys.install_command,
                                        format!("Install via {} ({})", sys.os_label, sys.manager),
                                    )
                                };
                                let btn_base = Button::new(ElementId::Name(
                                    format!("engine-sys-pkg-{pkg_id_sys}").into(),
                                ));
                                let btn = if is_system_installed {
                                    btn_base
                                        .danger()
                                        .outline()
                                        .xsmall()
                                        .icon(LucideIcon::Trash)
                                        .label(sys.manager)
                                } else {
                                    btn_base
                                        .outline()
                                        .xsmall()
                                        .icon(LucideIcon::Terminal)
                                        .label(sys.manager)
                                };
                                let hover_cmd = sys_cmd.clone();
                                let btn = btn.on_click(cx.listener(move |this, _, window, cx| {
                                    folio_extensions::infrastructure::engine_registry::invalidate_system_engine_cache();
                                    this.settings_open = false;
                                    this.run_command_in_bottom_terminal(&sys_cmd, window, cx);
                                }));
                                HoverCard::new(ElementId::Name(
                                    format!("engine-sys-hover-{pkg_id_sys}").into(),
                                ))
                                .trigger(btn)
                                .content(move |_, _, cx| {
                                    div()
                                        .v_flex()
                                        .gap_1()
                                        .p_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(cx.theme().foreground)
                                                .child(hover_title.clone()),
                                        )
                                        .child(
                                            div()
                                                .px_2()
                                                .py_1()
                                                .rounded(cx.theme().radius)
                                                .bg(cx.theme().muted)
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(hover_cmd.clone()),
                                        )
                                        .into_any_element()
                                })
                            }))
                            .child(
                                Button::new(ElementId::Name(
                                    format!("engine-browse-{}", pkg.id).into(),
                                ))
                                .outline()
                                .xsmall()
                                .icon(LucideIcon::FolderOpen)
                                .label("Locate…")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.browse_custom_engine_binary(
                                        id_browse.clone(),
                                        cx,
                                    );
                                })),
                            )
                            .children(is_custom_path.then(|| {
                                Button::new(ElementId::Name(
                                    format!("engine-clear-{}", pkg.id).into(),
                                ))
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .label("Clear")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.clear_custom_engine_binary(&id_clear, cx);
                                }))
                            })),
                    ),
            );

        if is_installing {
            let prog = self.engine_install_progress.get(&pkg.id);
            let (pct, indeterminate) = progress_metrics(prog);
            let stage_label = format_install_progress(prog);
            card = card.child(
                div()
                    .w_full()
                    .v_flex()
                    .gap_1()
                    .child(
                        Progress::new(ElementId::Name(
                            format!("engine-progress-{}", pkg.id).into(),
                        ))
                        .xsmall()
                        .loading(indeterminate)
                        .value(pct)
                        .color(cx.theme().primary),
                    )
                    .child(
                        Marker::new()
                            .id(ElementId::Name(
                                format!("engine-marker-{}", pkg.id).into(),
                            ))
                            .loading(true)
                            .with_loading_style(MarkerLoadingStyle::Shimmer)
                            .content(MarkerContent::new().text(stage_label)),
                    ),
            );
        }

        if let Some(res) = resolved {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(format!("Binary: {}", res.binary_path.display())),
            );
        }

        if !installed_versions.is_empty() {
            let mut chips = div().w_full().h_flex().flex_wrap().gap_1p5();
            for man in installed_versions {
                let id_rm = pkg.id.clone();
                let ver_rm = man.version.clone();
                let ver_label = man.version.clone();
                let is_active = resolved.is_some_and(|r| r.version == man.version);
                chips = chips.child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .px_1p5()
                        .py_0p5()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(if is_active {
                            cx.theme().primary
                        } else {
                            cx.theme().border
                        })
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .child(ver_label)
                        .child(
                            Button::new(ElementId::Name(
                                format!("engine-rm-{}-{}", pkg.id, man.version).into(),
                            ))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.uninstall_engine_version_action(
                                    &id_rm,
                                    &ver_rm,
                                    cx,
                                );
                            })),
                        ),
                );
            }
            card = card.child(chips);
        }

        card
    }
}
