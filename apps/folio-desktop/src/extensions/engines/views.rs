//! Settings list view and progress formatting for Document Engines.

use crate::shell::FolioShell;
use folio_extensions::infrastructure::engine_registry::{
    EngineInstallProgress, EngineInstallStage, EngineRegistryPackage,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, div,
    px,
};

impl FolioShell {
    /// Renders the Document Engines toolchain manager inside Settings -> Engines & LSP,
    /// matching the LSP & ACP registry card layout.
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_engines_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let total = self.engine_catalog.len();
        let installed_count = self
            .engine_catalog
            .iter()
            .filter(|p| {
                self.engine_resolved_cache
                    .get(&p.id)
                    .is_some_and(Option::is_some)
            })
            .count();
        let needle = self.engine_filter.trim().to_ascii_lowercase();
        let filtered: Vec<&EngineRegistryPackage> = self
            .engine_catalog
            .iter()
            .filter(|pkg| {
                let is_installed = self
                    .engine_resolved_cache
                    .get(&pkg.id)
                    .is_some_and(Option::is_some);
                let matches_tab = match self.engine_only_installed {
                    None => true,
                    Some(want) => is_installed == want,
                };
                let matches_query = needle.is_empty()
                    || pkg.name.to_ascii_lowercase().contains(&needle)
                    || pkg.id.to_ascii_lowercase().contains(&needle)
                    || pkg.description.to_ascii_lowercase().contains(&needle)
                    || pkg.repo.to_ascii_lowercase().contains(&needle)
                    || pkg
                        .extensions
                        .iter()
                        .any(|e| e.to_ascii_lowercase().contains(&needle));
                matches_tab && matches_query
            })
            .take(50)
            .collect();

        let refresh_btn = if self.engine_refreshing {
            Button::new("engines-refresh-catalog")
                .outline()
                .xsmall()
                .loading(true)
                .label("Refreshing…")
        } else {
            Button::new("engines-refresh-catalog")
                .outline()
                .xsmall()
                .icon(LucideIcon::RefreshCw)
                .label("Refresh")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_engine_catalog(cx);
                }))
        };

        let mut list = div().w_full().v_flex().gap_2();
        if self.engine_refreshing && self.engine_catalog.iter().all(|p| p.releases.is_empty()) {
            for i in 0..4 {
                list = list.child(
                    div()
                        .id(ElementId::Name(format!("engine-skeleton-{i}").into()))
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
                                .child(
                                    Skeleton::new()
                                        .w(px(160.0))
                                        .h(px(14.0))
                                        .rounded(cx.theme().radius),
                                )
                                .child(
                                    Skeleton::new()
                                        .secondary()
                                        .w_3_4()
                                        .h(px(11.0))
                                        .rounded(cx.theme().radius),
                                ),
                        )
                        .child(
                            Skeleton::new()
                                .w(px(72.0))
                                .h(px(24.0))
                                .rounded(cx.theme().radius),
                        ),
                );
            }
        } else if filtered.is_empty() {
            list = list.child(
                div()
                    .w_full()
                    .p_6()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No matching document engines found. Click Refresh to sync from aqua-registry."),
            );
        } else {
            for pkg in filtered {
                list = list.child(self.render_engine_card(pkg, cx));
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
                                "{total} document engines · {installed_count} installed"
                            )),
                    )
                    .child(refresh_btn),
            )
            .children(self.engine_status.as_ref().map(|msg| {
                let is_busy = self.engine_refreshing || !self.engine_installing.is_empty();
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
                        ProgressCircle::new("engine-status-progress")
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
                    .child(div().flex_1().child(Input::new(&self.engine_filter_input)))
                    .child(
                        Button::new("engine-filter-all")
                            .outline()
                            .xsmall()
                            .selected(self.engine_only_installed.is_none())
                            .label("All")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.engine_only_installed = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("engine-filter-installed")
                            .outline()
                            .xsmall()
                            .selected(self.engine_only_installed == Some(true))
                            .label("Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.engine_only_installed = Some(true);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("engine-filter-missing")
                            .outline()
                            .xsmall()
                            .selected(self.engine_only_installed == Some(false))
                            .label("Not Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.engine_only_installed = Some(false);
                                cx.notify();
                            })),
                    ),
            )
            .child(list)
    }
}

pub(super) fn progress_metrics(prog: Option<&EngineInstallProgress>) -> (f32, bool) {
    let Some(p) = prog else {
        return (0.0, true);
    };
    match (p.stage, p.total_bytes) {
        (EngineInstallStage::Downloading, Some(total)) if total > 0 => {
            #[expect(clippy::cast_precision_loss)]
            let pct = ((p.downloaded_bytes as f32 / total as f32) * 100.0).clamp(0.0, 100.0);
            (pct, false)
        }
        _ => (0.0, true),
    }
}

#[expect(clippy::cast_precision_loss)]
pub(super) fn format_install_progress(prog: Option<&EngineInstallProgress>) -> String {
    let Some(p) = prog else {
        return "Connecting to GitHub Releases…".to_owned();
    };
    match p.stage {
        EngineInstallStage::Downloading => {
            let dl_mb = p.downloaded_bytes as f64 / (1024.0 * 1024.0);
            if let Some(total) = p.total_bytes.filter(|t| *t > 0) {
                let total_mb = total as f64 / (1024.0 * 1024.0);
                let pct = (p.downloaded_bytes as f64 / total as f64) * 100.0;
                format!("Downloading {pct:.0}% ({dl_mb:.1} / {total_mb:.1} MB)")
            } else {
                format!("Downloading ({dl_mb:.1} MB)…")
            }
        }
        EngineInstallStage::Extracting => "Extracting archive…".to_owned(),
        EngineInstallStage::Verifying => "Verifying binary…".to_owned(),
    }
}
