//! Design tab for PDF Studio: Headings, Callout presets, and full Typst Universe catalog.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use folio_authoring::typst::{CalloutStyle, HeadingStyle};
use folio_extensions::infrastructure::design_registry::{
    DesignLibraryPackage, DesignPackageCategory,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::{
    Anchor, AnyElement, App, Context, ElementId, Entity, FontWeight, ImageSource,
    InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, SharedString, Styled as _,
    StyledImage as _, div, img, px,
};

use super::layout_section::{
    hex_to_hsla, render_callout_preset_cards, render_heading_preset_cards,
};
use super::model::{
    DesignPreviewEntry, PdfActionCb, PdfClickCb, PdfStudioLabels, PdfStudioState,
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
    on_set_category: &Rc<PdfActionCb<Option<DesignPackageCategory>>>,
    on_toggle_active: PdfClickCb,
    on_ensure_preview: &Rc<PdfActionCb<String>>,
    cx: &Context<V>,
) -> AnyElement {
    let accent_hsla = hex_to_hsla(&state.config.accent_color);
    let total = state.design_catalog.len();
    let active_count = state.active_design_libs.len();
    let needle = state.design_filter.trim().to_ascii_lowercase();

    let filtered: Vec<&DesignLibraryPackage> = state
        .design_catalog
        .iter()
        .filter(|pkg| {
            let is_active = state.active_design_libs.contains(&pkg.id);
            let matches_active = !state.design_only_active || is_active;
            let matches_cat = state
                .design_category_filter
                .is_none_or(|cat| pkg.category == cat);
            let matches_query = needle.is_empty()
                || pkg.name.to_ascii_lowercase().contains(&needle)
                || pkg.id.to_ascii_lowercase().contains(&needle)
                || pkg.description.to_ascii_lowercase().contains(&needle);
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

    let cat_pill = |id: &'static str, label: &'static str, cat: Option<DesignPackageCategory>| {
        let selected = !state.design_only_active && state.design_category_filter == cat;
        let cb = Rc::clone(on_set_category);
        Button::new(id)
            .outline()
            .xsmall()
            .selected(selected)
            .label(label)
            .on_click(move |_, win, app| {
                cb(cat, win, app);
            })
    };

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
                .child("No matching Typst Universe packages. Click Refresh to sync index."),
        );
    } else {
        for pkg in filtered {
            list = list.child(render_design_pkg_card(
                state,
                pkg,
                on_toggle_lib,
                on_ensure_preview,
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
                                        .child("Typst Universe"),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("{total} packages · {active_count} active")),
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
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .flex_wrap()
                        .gap_1()
                        .child(cat_pill("pdf-dcat-all", "All", None))
                        .child(
                            Button::new("pdf-dcat-active")
                                .outline()
                                .xsmall()
                                .selected(state.design_only_active)
                                .label("Active")
                                .on_click(on_toggle_active),
                        )
                        .child(cat_pill(
                            "pdf-dcat-boxes",
                            "Boxes",
                            Some(DesignPackageCategory::Callouts),
                        ))
                        .child(cat_pill(
                            "pdf-dcat-code",
                            "Code",
                            Some(DesignPackageCategory::CodeBlocks),
                        ))
                        .child(cat_pill(
                            "pdf-dcat-diagrams",
                            "Diagrams",
                            Some(DesignPackageCategory::Diagrams),
                        ))
                        .child(cat_pill(
                            "pdf-dcat-tables",
                            "Tables",
                            Some(DesignPackageCategory::Tables),
                        )),
                )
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
    cx: &App,
) -> impl IntoElement {
    let is_active = state.active_design_libs.contains(&pkg.id);
    let id_click = pkg.id.clone();
    let id_prev = pkg.id.clone();
    let cb = Rc::clone(on_toggle);
    let prev_cb = Rc::clone(on_ensure_preview);
    let preview_entry = state.design_previews.get(&pkg.id).cloned();
    let pkg_name = pkg.name.clone();
    let pkg_ver = pkg.version.clone();
    let pkg_import = pkg.style_snippet.clone();

    let card = div()
        .id(ElementId::Name(format!("pdf-design-lib-{}", pkg.id).into()))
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
                                .bg(cx.theme().secondary)
                                .text_size(px(9.0))
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("v{}", pkg.version)),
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
                                .child(pkg.category.label()),
                        ),
                )
                .child(
                    if is_active {
                        Button::new(ElementId::Name(
                            format!("pdf-design-btn-{}", pkg.id).into(),
                        ))
                        .primary()
                        .xsmall()
                        .label("Active")
                    } else {
                        Button::new(ElementId::Name(
                            format!("pdf-design-btn-{}", pkg.id).into(),
                        ))
                        .outline()
                        .xsmall()
                        .label("Add")
                    }
                    .on_click(move |_, win, app| {
                        cb(id_click.clone(), win, app);
                    }),
                ),
        )
        .child(
            div()
                .text_size(px(10.0))
                .text_color(cx.theme().muted_foreground)
                .child(SharedString::from(pkg.description.clone())),
        );

    HoverCard::new(ElementId::Name(format!("pdf-design-hover-{}", pkg.id).into()))
        .anchor(Anchor::TopRight)
        .open_delay(Duration::from_millis(250))
        .close_delay(Duration::from_millis(120))
        .on_open_change(move |open, win, app| {
            if *open {
                prev_cb(id_prev.clone(), win, app);
            }
        })
        .trigger(card)
        .content(move |_, _, cx| {
            render_design_hover_content(preview_entry.as_ref(), &pkg_name, &pkg_ver, &pkg_import, cx)
        })
}

fn render_design_hover_content(
    preview_entry: Option<&DesignPreviewEntry>,
    pkg_name: &str,
    pkg_ver: &str,
    pkg_import: &str,
    cx: &App,
) -> AnyElement {
    let preview_body = match preview_entry {
        Some(DesignPreviewEntry::Ready(image)) => div()
            .w(px(236.0))
            .max_h(px(190.0))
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
                    .w(px(224.0))
                    .max_h(px(176.0))
                    .object_fit(ObjectFit::Contain),
            )
            .into_any_element(),
        Some(DesignPreviewEntry::Loading) | None => div()
            .w(px(236.0))
            .v_flex()
            .gap_1p5()
            .child(
                Skeleton::new()
                    .w(px(236.0))
                    .h(px(110.0))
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
            .w(px(236.0))
            .p_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .text_size(px(10.0))
            .text_color(cx.theme().muted_foreground)
            .child("No visual thumbnail published for this package.")
            .into_any_element(),
    };

    div()
        .w(px(244.0))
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
