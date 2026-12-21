//! Engine / SDK selector & download progress UI for the New Project modal.

use std::rc::Rc;

use folio_extensions::infrastructure::engine_registry::{
    EngineInstallProgress, EngineInstallStage, system_install_command,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::{Progress, ProgressCircle};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::{EngineActionCb, EngineVersionCb, RequiredEngineStatus};

fn modal_progress_metrics(prog: Option<EngineInstallProgress>) -> (f32, bool) {
    let Some(p) = prog else {
        return (0.0, true);
    };
    match (p.stage, p.total_bytes) {
        (EngineInstallStage::Downloading, Some(total)) if total > 0 => {
            #[expect(clippy::cast_precision_loss)]
            let pct = ((p.downloaded_bytes as f32 / total as f32) * 100.0).clamp(0.0, 100.0);
            (pct, false)
        }
        (EngineInstallStage::Extracting, _) => (100.0, true),
        _ => (0.0, true),
    }
}

fn format_modal_progress_label(prog: Option<EngineInstallProgress>) -> String {
    let Some(p) = prog else {
        return "Starting installation…".to_owned();
    };
    match p.stage {
        EngineInstallStage::Downloading => {
            #[expect(clippy::cast_precision_loss)]
            let dl_mb = p.downloaded_bytes as f64 / (1024.0 * 1024.0);
            if let Some(total) = p.total_bytes.filter(|&t| t > 0) {
                #[expect(clippy::cast_precision_loss)]
                let tot_mb = total as f64 / (1024.0 * 1024.0);
                #[expect(clippy::cast_precision_loss)]
                let pct = ((p.downloaded_bytes as f64 / total as f64) * 100.0).clamp(0.0, 100.0);
                format!("Downloading… {pct:.0}% ({dl_mb:.1} / {tot_mb:.1} MB)")
            } else if p.downloaded_bytes > 0 {
                format!("Downloading… {dl_mb:.1} MB")
            } else {
                "Downloading…".to_owned()
            }
        }
        EngineInstallStage::Extracting => "Extracting archive…".to_owned(),
        EngineInstallStage::Verifying => "Verifying binary…".to_owned(),
    }
}

#[expect(clippy::too_many_lines, clippy::too_many_arguments)]
pub(super) fn render_required_engines_section(
    required_engines: &[RequiredEngineStatus<'_>],
    on_toggle_dropdown: &Rc<EngineActionCb>,
    on_select_version: &Rc<EngineVersionCb>,
    on_install_engine: &Rc<EngineActionCb>,
    on_install_version: &Rc<EngineVersionCb>,
    on_browse_engine: &Rc<EngineActionCb>,
    on_install_system: &Rc<EngineActionCb>,
    cx: &App,
) -> Option<impl IntoElement> {
    if required_engines.is_empty() {
        return None;
    }
    let state_engines = required_engines;
    Some({
            let mut col = div().w_full().v_flex().gap_1p5();
            for eng in state_engines {
                let is_ready = eng.active_version.is_some();
                let eng_id_toggle = eng.engine_id.to_owned();
                let eng_id_install = eng.engine_id.to_owned();
                let eng_id_dl = eng.engine_id.to_owned();
                let eng_id_browse = eng.engine_id.to_owned();
                let toggle_cb = Rc::clone(on_toggle_dropdown);
                let install_cb = Rc::clone(on_install_engine);
                let dl_cb = Rc::clone(on_install_engine);
                let browse_cb = Rc::clone(on_browse_engine);

                let selector_row = div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id(ElementId::Name(
                                format!("new-proj-eng-dd-{}", eng.engine_id).into(),
                            ))
                            .flex_1()
                            .min_w_0()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px_2p5()
                            .py_1p5()
                            .rounded(cx.theme().radius)
                            .border_1()
                            .border_color(if is_ready {
                                cx.theme().border
                            } else {
                                cx.theme().warning
                            })
                            .bg(cx.theme().background)
                            .cursor_pointer()
                            .hover(|s| s.bg(cx.theme().secondary))
                            .on_click(move |_, win, app| {
                                toggle_cb(eng_id_toggle.clone(), win, app);
                            })
                            .child(
                                div()
                                    .text_xs()
                                    .truncate()
                                    .text_color(if is_ready {
                                        cx.theme().foreground
                                    } else {
                                        cx.theme().warning
                                    })
                                    .child(if let Some(ver) = &eng.active_version {
                                        format!("{} · {ver}", eng.engine_id)
                                    } else {
                                        format!("{} · No SDK installed", eng.engine_id)
                                    }),
                            )
                            .child(
                                Icon::new(if eng.dropdown_open {
                                    IconName::ChevronUp
                                } else {
                                    IconName::ChevronDown
                                })
                                .xsmall()
                                .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .children((!is_ready || eng.installing).then(|| {
                        let (pct, indeterminate) = modal_progress_metrics(eng.install_progress);
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .children(eng.installing.then(|| {
                                ProgressCircle::new(ElementId::Name(
                                    format!("new-proj-eng-circle-{}", eng.engine_id).into(),
                                ))
                                .xsmall()
                                .loading(indeterminate)
                                .value(pct)
                                .color(cx.theme().primary)
                            }))
                            .child(
                                Button::new(ElementId::Name(
                                    format!("new-project-install-{}", eng.engine_id).into(),
                                ))
                                .primary()
                                .xsmall()
                                .label(if eng.installing {
                                    "Installing…".to_owned()
                                } else {
                                    format!("Download {}", eng.engine_id)
                                })
                                .on_click(move |_, win, app| {
                                    install_cb(eng_id_install.clone(), win, app);
                                }),
                            )
                            .children((!eng.installing)
                                .then(|| system_install_command(eng.engine_id))
                                .flatten()
                                .map(|sys| {
                                    let eng_id_sys = eng.engine_id.to_owned();
                                    let sys_cb = Rc::clone(on_install_system);
                                    Button::new(ElementId::Name(
                                        format!("new-project-sys-{}", eng.engine_id).into(),
                                    ))
                                    .outline()
                                    .xsmall()
                                    .icon(LucideIcon::Terminal)
                                    .label(sys.manager)
                                    .tooltip(sys.install_command)
                                    .on_click(move |_, win, app| {
                                        sys_cb(eng_id_sys.clone(), win, app);
                                    })
                                }))
                    }));

                let dropdown_menu = eng.dropdown_open.then(|| {
                    let mut menu = div()
                        .w_full()
                        .v_flex()
                        .gap_0p5()
                        .p_1()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background);

                    for ver in &eng.installed_versions {
                        let e_id = eng.engine_id.to_owned();
                        let v_owned = ver.clone();
                        let sel_cb = Rc::clone(on_select_version);
                        let is_sel = eng
                            .active_version
                            .as_deref()
                            .is_some_and(|a| a.starts_with(ver.as_str()));
                        menu = menu.child(
                            div()
                                .id(ElementId::Name(
                                    format!("new-proj-eng-ver-{}-{ver}", eng.engine_id).into(),
                                ))
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .px_2()
                                .py_1()
                                .rounded(cx.theme().radius)
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .cursor_pointer()
                                .hover(|s| s.bg(cx.theme().secondary))
                                .on_click(move |_, win, app| {
                                    sel_cb(e_id.clone(), v_owned.clone(), win, app);
                                })
                                .child(ver.clone())
                                .children(is_sel.then(|| {
                                    Icon::new(IconName::Check)
                                        .xsmall()
                                        .text_color(cx.theme().primary)
                                })),
                        );
                    }

                    let downloadable: Vec<&String> = eng
                        .available_versions
                        .iter()
                        .filter(|v| !eng.installed_versions.contains(*v))
                        .collect();
                    if downloadable.is_empty() {
                        menu = menu.child(
                            div()
                                .id(ElementId::Name(
                                    format!("new-proj-eng-dl-{}", eng.engine_id).into(),
                                ))
                                .w_full()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .px_2()
                                .py_1()
                                .rounded(cx.theme().radius)
                                .text_xs()
                                .text_color(cx.theme().primary)
                                .cursor_pointer()
                                .hover(|s| s.bg(cx.theme().secondary))
                                .on_click(move |_, win, app| {
                                    dl_cb(eng_id_dl.clone(), win, app);
                                })
                                .child(Icon::new(LucideIcon::Download).xsmall())
                                .child(format!("Download latest {}…", eng.engine_id)),
                        );
                    } else {
                        for ver in downloadable {
                            let e_id = eng.engine_id.to_owned();
                            let v_owned = ver.clone();
                            let iv_cb = Rc::clone(on_install_version);
                            menu = menu.child(
                                div()
                                    .id(ElementId::Name(
                                        format!("new-proj-eng-dl-{}-{ver}", eng.engine_id).into(),
                                    ))
                                    .w_full()
                                    .h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .px_2()
                                    .py_1()
                                    .rounded(cx.theme().radius)
                                    .text_xs()
                                    .text_color(cx.theme().primary)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(cx.theme().secondary))
                                    .on_click(move |_, win, app| {
                                        iv_cb(e_id.clone(), v_owned.clone(), win, app);
                                    })
                                    .child(Icon::new(LucideIcon::Download).xsmall())
                                    .child(format!("Download {} {ver}", eng.engine_id)),
                            );
                        }
                    }
                    menu = menu.child(
                            div()
                                .id(ElementId::Name(
                                    format!("new-proj-eng-disk-{}", eng.engine_id).into(),
                                ))
                                .w_full()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .px_2()
                                .py_1()
                                .rounded(cx.theme().radius)
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .cursor_pointer()
                                .hover(|s| s.bg(cx.theme().secondary))
                                .on_click(move |_, win, app| {
                                    browse_cb(eng_id_browse.clone(), win, app);
                                })
                                .child(Icon::new(LucideIcon::FolderOpen).xsmall())
                                .child("Add from disk…"),
                        );

                    menu
                });

                col = col.child(
                    div()
                        .w_full()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("Engine / SDK ({})", eng.engine_id)),
                        )
                        .child(selector_row)
                        .children(eng.installing.then(|| {
                            let (pct, indeterminate) =
                                modal_progress_metrics(eng.install_progress);
                            let status_label = format_modal_progress_label(eng.install_progress);
                            div()
                                .w_full()
                                .v_flex()
                                .gap_1()
                                .child(
                                    Progress::new(ElementId::Name(
                                        format!("new-proj-eng-bar-{}", eng.engine_id).into(),
                                    ))
                                    .xsmall()
                                    .loading(indeterminate)
                                    .value(pct)
                                    .color(cx.theme().primary),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(status_label),
                                )
                        }))
                        .children(dropdown_menu),
                );
            }
            col
    })
}
