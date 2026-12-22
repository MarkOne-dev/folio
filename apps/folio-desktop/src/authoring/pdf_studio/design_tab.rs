//! Design tab for PDF Studio: Headings, Callout presets, and Folio Designs catalog.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use folio_authoring::typst::{CalloutStyle, HeadingStyle};
use folio_extensions::infrastructure::design_registry::DesignLibraryPackage;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::gpui::{
    Animation, AnimationExt as _, StatefulInteractiveElement as _, anchored, point,
};
use gpui_kit::{
    Anchor, AnyElement, App, Context, ElementId, Entity, FontWeight, ImageSource,
    InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, Pixels, Point,
    SharedString, Styled as _, StyledImage as _, div, img, px,
};

use super::layout_section::{
    hex_to_hsla, render_callout_preset_cards, render_heading_preset_cards,
};
use super::model::{
    DesignPreviewEntry, HoveredDesignUpdate, PdfActionCb, PdfClickCb, PdfStudioLabels,
    PdfStudioState,
};

/// Renders the `Design` tab inside PDF Studio's left sidebar.
#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn render_design_tab<V: 'static>(
    state: &PdfStudioState,
    labels: &PdfStudioLabels,
    design_filter_input: &Entity<InputState>,
    on_heading: &Rc<PdfActionCb<HeadingStyle>>,
    on_callout: &Rc<PdfActionCb<CalloutStyle>>,
    on_toggle_lib: &Rc<PdfActionCb<String>>,
    on_refresh_catalog: PdfClickCb,
    on_set_category: &Rc<PdfActionCb<Option<String>>>,
    on_toggle_active: PdfClickCb,
    on_ensure_preview: &Rc<PdfActionCb<String>>,
    on_set_hovered: &Rc<PdfActionCb<HoveredDesignUpdate>>,
    on_insert_sample: &Rc<PdfActionCb<String>>,
    cx: &Context<V>,
) -> AnyElement {
    let accent_hsla = hex_to_hsla(&state.config.accent_color);
    let needle = state.design_filter.trim().to_ascii_lowercase();

    let engine_pkgs: Vec<&DesignLibraryPackage> = state
        .design_catalog
        .iter()
        .filter(|pkg| pkg.engine.eq_ignore_ascii_case(&state.active_engine))
        .collect();
    let total = engine_pkgs.len();
    let active_count = engine_pkgs
        .iter()
        .filter(|pkg| state.active_design_libs.contains(&pkg.id))
        .count();

    let categories: Vec<String> = engine_pkgs
        .iter()
        .map(|p| p.category.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let filtered: Vec<&DesignLibraryPackage> = engine_pkgs
        .into_iter()
        .filter(|pkg| {
            let is_active = state.active_design_libs.contains(&pkg.id);
            let matches_active = !state.design_only_active || is_active;
            let matches_cat = state
                .design_category_filter
                .as_deref()
                .is_none_or(|cat| pkg.category.eq_ignore_ascii_case(cat));
            let matches_query = needle.is_empty()
                || pkg.name.to_ascii_lowercase().contains(&needle)
                || pkg.id.to_ascii_lowercase().contains(&needle)
                || pkg.category.to_ascii_lowercase().contains(&needle)
                || pkg.style.to_ascii_lowercase().contains(&needle);
            matches_active && matches_cat && matches_query
        })
        .take(50)
        .collect();

    let refresh_btn = if state.design_refreshing {
        Button::new("pdf-design-refresh")
            .outline()
            .xsmall()
            .loading(true)
            .label("Syncing…")
    } else {
        Button::new("pdf-design-refresh")
            .outline()
            .xsmall()
            .icon(LucideIcon::RefreshCw)
            .label("Refresh")
            .on_click(on_refresh_catalog)
    };

    let mut cat_row = div()
        .w_full()
        .h_flex()
        .flex_wrap()
        .gap_1()
        .child({
            let selected =
                !state.design_only_active && state.design_category_filter.is_none();
            let cb = Rc::clone(on_set_category);
            Button::new("pdf-dcat-all")
                .outline()
                .xsmall()
                .selected(selected)
                .label("All")
                .on_click(move |_, win, app| {
                    cb(None, win, app);
                })
        });
    for cat in &categories {
        let selected = !state.design_only_active
            && state.design_category_filter.as_deref() == Some(cat.as_str());
        let cb = Rc::clone(on_set_category);
        let cat_owned = cat.clone();
        cat_row = cat_row.child(
            Button::new(ElementId::Name(format!("pdf-dcat-{cat}").into()))
                .outline()
                .xsmall()
                .selected(selected)
                .label(cat.clone())
                .on_click(move |_, win, app| {
                    cb(Some(cat_owned.clone()), win, app);
                }),
        );
    }

    let mut list = div().w_full().v_flex().gap_1p5();
    if filtered.is_empty() {
        list = list.child(
            div()
                .w_full()
                .p_3()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("No matching Folio Designs presets. Click Refresh to sync from GitHub."),
        );
    } else {
        for pkg in filtered {
            list = list.child(render_design_pkg_card(
                state,
                pkg,
                on_toggle_lib,
                on_ensure_preview,
                on_set_hovered,
                on_insert_sample,
                cx,
            ));
        }
    }

    div()
        .w_full()
        .v_flex()
        .gap_3()
        .child(render_heading_preset_cards(
            labels.heading_style_label.clone(),
            state.config.heading_style,
            accent_hsla,
            on_heading,
            cx,
        ))
        .child(render_callout_preset_cards(
            labels.callout_style_label.clone(),
            state.config.callout_style,
            accent_hsla,
            on_callout,
            cx,
        ))
        .child(
            div()
                .w_full()
                .pt_2()
                .border_t_1()
                .border_color(cx.theme().border)
                .v_flex()
                .gap_2()
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .v_flex()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .child("Folio Designs"),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("{total} presets · {active_count} active")),
                                ),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .children(state.design_refreshing.then(|| {
                                    ProgressCircle::new("pdf-design-sync-circle")
                                        .xsmall()
                                        .loading(true)
                                        .color(cx.theme().primary)
                                }))
                                .child(refresh_btn),
                        ),
                )
                .child(Input::new(design_filter_input).small())
                .child({
                    let engine_label = if state.active_engine.eq_ignore_ascii_case("latex") {
                        "LaTeX"
                    } else {
                        "Typst"
                    };
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(cx.theme().secondary)
                                .text_size(px(10.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("Engine: {engine_label}")),
                        )
                        .child(
                            Button::new("pdf-dcat-active")
                                .outline()
                                .xsmall()
                                .selected(state.design_only_active)
                                .label("Active")
                                .on_click(on_toggle_active),
                        )
                })
                .child(cat_row)
                .child(list),
        )
        .into_any_element()
}

#[expect(clippy::too_many_lines)]
fn render_design_pkg_card(
    state: &PdfStudioState,
    pkg: &DesignLibraryPackage,
    on_toggle: &Rc<PdfActionCb<String>>,
    on_ensure_preview: &Rc<PdfActionCb<String>>,
    on_set_hovered: &Rc<PdfActionCb<HoveredDesignUpdate>>,
    on_insert_sample: &Rc<PdfActionCb<String>>,
    cx: &App,
) -> impl IntoElement {
    let is_active = state.active_design_libs.contains(&pkg.id);
    let id_click = pkg.id.clone();
    let id_insert = pkg.id.clone();
    let id_prev = pkg.id.clone();
    let id_hover = pkg.id.clone();
    let cb = Rc::clone(on_toggle);
    let ins_cb = Rc::clone(on_insert_sample);
    let prev_cb = Rc::clone(on_ensure_preview);
    let hover_cb = Rc::clone(on_set_hovered);

    div()
        .id(ElementId::Name(
            format!("pdf-design-lib-{}-{}", pkg.engine, pkg.id).into(),
        ))
        .w_full()
        .p_2()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(if is_active {
            cx.theme().primary.opacity(0.6)
        } else {
            cx.theme().border
        })
        .bg(if is_active {
            cx.theme().primary.opacity(0.06)
        } else {
            cx.theme().background
        })
        .v_flex()
        .gap_1()
        .on_hover(move |hovered, win, app| {
            if *hovered {
                prev_cb(id_prev.clone(), win, app);
                hover_cb((id_hover.clone(), Some(win.mouse_position())), win, app);
            } else {
                hover_cb((id_hover.clone(), None), win, app);
            }
        })
        .child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_1p5()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .min_w_0()
                        .overflow_hidden()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(SharedString::from(pkg.name.clone())),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .px_1()
                                .py_0p5()
                                .rounded(cx.theme().radius)
                                .bg(cx.theme().primary.opacity(0.12))
                                .text_size(px(9.0))
                                .text_color(cx.theme().primary)
                                .child(SharedString::from(pkg.engine.clone())),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .px_1()
                                .py_0p5()
                                .rounded(cx.theme().radius)
                                .bg(cx.theme().secondary)
                                .text_size(px(9.0))
                                .text_color(cx.theme().muted_foreground)
                                .child(SharedString::from(pkg.category.clone())),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .children((is_active && !pkg.is_slot()).then(|| {
                            Button::new(ElementId::Name(
                                format!("pdf-design-ins-{}-{}", pkg.engine, pkg.id).into(),
                            ))
                            .outline()
                            .xsmall()
                            .label("Insert")
                            .on_click(move |_, win, app| {
                                ins_cb(id_insert.clone(), win, app);
                            })
                        }))
                        .child(
                            if is_active {
                                Button::new(ElementId::Name(
                                    format!("pdf-design-btn-{}-{}", pkg.engine, pkg.id).into(),
                                ))
                                .primary()
                                .xsmall()
                                .label("Active")
                            } else {
                                Button::new(ElementId::Name(
                                    format!("pdf-design-btn-{}-{}", pkg.engine, pkg.id).into(),
                                ))
                                .outline()
                                .xsmall()
                                .label("Add")
                            }
                            .on_click(move |_, win, app| {
                                cb(id_click.clone(), win, app);
                            }),
                        ),
                ),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .text_size(px(10.0))
                .text_color(cx.theme().muted_foreground)
                .children((!pkg.style.is_empty()).then(|| div().child(pkg.style.clone())))
                .child(div().child(if pkg.is_slot() { "slot" } else { "component" }))
                .children(
                    pkg.recommended_font
                        .as_ref()
                        .map(|f| div().truncate().child(format!("Font: {f}"))),
                ),
        )
}

pub(super) fn render_design_hover_popover(
    state: &PdfStudioState,
    pkg: &DesignLibraryPackage,
    cursor_pos: Point<Pixels>,
    cx: &App,
) -> AnyElement {
    let preview_entry = state.design_previews.get(&pkg.id);
    let pkg_import = pkg.import_statement();
    let card = div()
        .p_2p5()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .child(render_design_hover_content(
            preview_entry,
            &pkg.name,
            &pkg.version,
            &pkg_import,
            pkg.recommended_font.as_deref(),
            cx,
        ))
        .with_animation(
            ElementId::Name(format!("pdf-design-hover-anim-{}-{}", pkg.engine, pkg.id).into()),
            Animation::new(Duration::from_millis(140)).with_easing(|t| 1.0 - (1.0 - t).powi(3)),
            |this, delta| this.opacity(0.15 + 0.85 * delta).ml(px(6.0 * (1.0 - delta))),
        );

    anchored()
        .position(cursor_pos)
        .anchor(Anchor::TopLeft)
        .offset(point(px(18.0), px(-24.0)))
        .child(card)
        .into_any_element()
}

fn render_design_hover_content(
    preview_entry: Option<&DesignPreviewEntry>,
    pkg_name: &str,
    pkg_ver: &str,
    pkg_import: &str,
    recommended_font: Option<&str>,
    cx: &App,
) -> AnyElement {
    let preview_body = match preview_entry {
        Some(DesignPreviewEntry::Ready(image)) => div()
            .w(px(260.0))
            .max_h(px(210.0))
            .p_1p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(gpui_kit::white())
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .child(
                img(ImageSource::Image(Arc::clone(image)))
                    .w(px(248.0))
                    .max_h(px(196.0))
                    .object_fit(ObjectFit::Contain),
            )
            .into_any_element(),
        Some(DesignPreviewEntry::Loading) | None => div()
            .w(px(260.0))
            .v_flex()
            .gap_1p5()
            .child(
                Skeleton::new()
                    .w(px(260.0))
                    .h(px(120.0))
                    .rounded(cx.theme().radius),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child("Loading preview…"),
            )
            .into_any_element(),
        Some(DesignPreviewEntry::Unavailable) => div()
            .w(px(260.0))
            .p_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .text_size(px(10.0))
            .text_color(cx.theme().muted_foreground)
            .child("Preview image unavailable.")
            .into_any_element(),
    };

    div()
        .w(px(268.0))
        .v_flex()
        .gap_1p5()
        .child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().popover_foreground)
                        .child(SharedString::from(pkg_name.to_owned())),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("v{pkg_ver}")),
                ),
        )
        .child(preview_body)
        .children(recommended_font.map(|f| {
            div()
                .text_size(px(10.0))
                .text_color(cx.theme().muted_foreground)
                .child(format!("Recommended font: {f}"))
        }))
        .child(
            div()
                .w_full()
                .p_1p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .text_size(px(10.0))
                .text_color(cx.theme().foreground)
                .child(SharedString::from(pkg_import.to_owned())),
        )
        .into_any_element()
}
