//! Fontsource font directory, on-demand live `.ttf` preview, and `~/.folio/fonts` installer
//! styled to match Folio's Engines & LSP registry cards.

use std::borrow::Cow;

use crate::shell::FolioShell;
use folio_extensions::infrastructure::font_registry::{
    FontCatalogEntry, fetch_font_preview_ttf, fetch_fontsource_catalog, folio_fonts_dir,
    install_fontsource_family, list_installed_folio_fonts, uninstall_fontsource_family,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::input::Input;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px,
};

impl FolioShell {
    pub(crate) fn refresh_font_catalog(&mut self, cx: &mut Context<Self>) {
        if self.font_catalog_refreshing {
            return;
        }
        self.font_catalog_refreshing = true;
        self.font_catalog_status = Some("Loading Fontsource catalog…".to_owned());
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { fetch_fontsource_catalog() });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |shell, cx| {
                shell.font_catalog_refreshing = false;
                match res {
                    Ok(entries) => {
                        let count = entries.len();
                        shell.font_catalog = entries;
                        shell.font_catalog_status =
                            Some(format!("Loaded {count} fonts from Fontsource."));
                    }
                    Err(err) => {
                        shell.font_catalog_status = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn preview_font_entry(
        &mut self,
        entry: &FontCatalogEntry,
        cx: &mut Context<Self>,
    ) {
        let font_id = entry.id.clone();
        self.selected_preview_font_id = Some(font_id.clone());
        if self.preview_loaded_font_ids.contains(&font_id)
            || self.preview_loading_font_id.as_deref() == Some(font_id.as_str())
        {
            cx.notify();
            return;
        }

        self.preview_loading_font_id = Some(font_id.clone());
        cx.notify();

        let id_bg = font_id.clone();
        let subset_bg = entry.def_subset.clone();
        let task = cx
            .background_executor()
            .spawn(async move { fetch_font_preview_ttf(&id_bg, &subset_bg) });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |shell, cx| {
                if shell.preview_loading_font_id.as_deref() == Some(font_id.as_str()) {
                    shell.preview_loading_font_id = None;
                }
                match res {
                    Ok(bytes) => {
                        let _ = cx.text_system().add_fonts(vec![Cow::Owned(bytes)]);
                        shell.preview_loaded_font_ids.insert(font_id);
                    }
                    Err(err) => {
                        shell.font_catalog_status = Some(format!("Preview error: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn install_font_entry(&mut self, font_id: String, cx: &mut Context<Self>) {
        if self.installing_font_ids.contains(&font_id) {
            return;
        }
        self.installing_font_ids.insert(font_id.clone());
        self.font_catalog_status = Some(format!("Installing '{font_id}' to ~/.folio/fonts…"));
        cx.notify();

        let id_bg = font_id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { install_fontsource_family(&id_bg) });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |shell, cx| {
                shell.installing_font_ids.remove(&font_id);
                match res {
                    Ok(paths) => {
                        shell.installed_font_ids = list_installed_folio_fonts();
                        shell.font_catalog_status = Some(format!(
                            "Installed '{}' ({} font files).",
                            font_id,
                            paths.len()
                        ));
                        if shell.pdf_studio.open {
                            shell.recompile_pdf_studio(cx);
                        }
                    }
                    Err(err) => {
                        shell.font_catalog_status = Some(format!("Install failed: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn uninstall_font_entry(&mut self, font_id: &str, cx: &mut Context<Self>) {
        match uninstall_fontsource_family(font_id) {
            Ok(()) => {
                self.installed_font_ids = list_installed_folio_fonts();
                self.font_catalog_status = Some(format!("Removed '{font_id}' from ~/.folio/fonts."));
                if self.pdf_studio.open {
                    self.recompile_pdf_studio(cx);
                }
            }
            Err(err) => {
                self.font_catalog_status = Some(format!("Uninstall failed: {err}"));
            }
        }
        cx.notify();
    }

    #[expect(clippy::too_many_lines)]
    fn render_font_card(&self, entry: &FontCatalogEntry, cx: &mut Context<Self>) -> impl IntoElement {
        let id = entry.id.clone();
        let is_installed = self.installed_font_ids.contains(&id);
        let is_installing = self.installing_font_ids.contains(&id);
        let is_selected = self.selected_preview_font_id.as_deref() == Some(id.as_str());
        let is_loading_preview = self.preview_loading_font_id.as_deref() == Some(id.as_str());
        let is_preview_ready = self.preview_loaded_font_ids.contains(&id);

        let (border_color, card_bg) = if is_installing || is_selected {
            (
                cx.theme().primary.opacity(0.60),
                cx.theme().primary.opacity(0.06),
            )
        } else {
            (cx.theme().border, cx.theme().secondary.opacity(0.65))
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
                    .child(entry.family.clone()),
            );

        if !entry.category.is_empty() {
            title_row = title_row.child(Tag::secondary().outline().xsmall().child(entry.category.clone()));
        }
        if !entry.license.is_empty() {
            title_row = title_row.child(Tag::secondary().outline().xsmall().child(entry.license.clone()));
        }
        title_row = title_row.child(
            Tag::secondary()
                .outline()
                .xsmall()
                .child(format!("{} weights", entry.weights.len())),
        );
        if is_installed {
            title_row = title_row.child(Tag::secondary().outline().xsmall().child("Installed"));
        }

        let entry_for_click = entry.clone();
        let entry_for_hover = entry.clone();
        let family_hover = entry.family.clone();
        let category_hover = entry.category.clone();
        let license_hover = entry.license.clone();
        let weights_count = entry.weights.len();

        let title_trigger = div()
            .id(ElementId::Name(format!("font-title-{id}").into()))
            .w_full()
            .min_w_0()
            .py_0p5()
            .child(title_row);

        let title_with_hover = HoverCard::new(ElementId::Name(format!("font-hover-{id}").into()))
            .trigger(title_trigger)
            .content(move |_, _, cx| {
                let mut sample_box = div()
                    .w(px(320.0))
                    .v_flex()
                    .gap_1p5()
                    .p_1()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(family_hover.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!(
                                        "{category_hover} · {license_hover} · {weights_count}w"
                                    )),
                            ),
                    );

                let mut specimen = div()
                    .w_full()
                    .p_2()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .v_flex()
                    .gap_1();

                if is_preview_ready {
                    specimen = specimen.font_family(family_hover.clone()).child(
                        div()
                            .text_base()
                            .text_color(cx.theme().foreground)
                            .child("The quick brown fox jumps over the lazy dog"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz 0123456789"),
                    );
                } else if is_loading_preview {
                    specimen = specimen.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Loading live font preview…"),
                    );
                } else {
                    specimen = specimen.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Fetching typeface…"),
                    );
                }

                sample_box = sample_box.child(specimen);
                sample_box
            });

        let mut actions = div().flex_shrink_0().h_flex().items_center().gap_1p5();

        if is_installed {
            let id_rm = id.clone();
            actions = actions.child(
                Button::new(ElementId::Name(format!("font-rm-{id}").into()))
                    .outline()
                    .xsmall()
                    .icon(LucideIcon::Trash)
                    .label("Uninstall")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.uninstall_font_entry(&id_rm, cx);
                    })),
            );
        } else if is_installing {
            actions = actions.child(
                Button::new(ElementId::Name(format!("font-inst-{id}").into()))
                    .primary()
                    .xsmall()
                    .loading(true)
                    .label("Installing…"),
            );
        } else {
            let id_inst = id.clone();
            actions = actions.child(
                Button::new(ElementId::Name(format!("font-inst-{id}").into()))
                    .primary()
                    .xsmall()
                    .icon(LucideIcon::Download)
                    .label("Install")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.install_font_entry(id_inst.clone(), cx);
                    })),
            );
        }

        div()
            .id(ElementId::Name(format!("font-card-{id}").into()))
            .w_full()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(border_color)
            .bg(card_bg)
            .cursor_pointer()
            .hover(|s| {
                s.bg(cx.theme().secondary)
                    .border_color(cx.theme().primary.opacity(0.45))
            })
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.preview_font_entry(&entry_for_hover, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.preview_font_entry(&entry_for_click, cx);
            }))
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(div().flex_1().min_w_0().child(title_with_hover))
                    .child(actions),
            )
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_font_directory_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let total = self.font_catalog.len();
        let installed_count = self.installed_font_ids.len();
        let query = self.font_catalog_filter.trim().to_ascii_lowercase();
        let cat_filter = self.font_category_filter.as_deref();

        let filtered: Vec<&FontCatalogEntry> = self
            .font_catalog
            .iter()
            .filter(|entry| {
                let is_installed = self.installed_font_ids.contains(&entry.id);
                let matches_tab = match self.font_only_installed {
                    None => true,
                    Some(want) => is_installed == want,
                };
                let matches_cat = cat_filter
                    .is_none_or(|cat| entry.category.eq_ignore_ascii_case(cat));
                let matches_query = query.is_empty()
                    || entry.family.to_ascii_lowercase().contains(&query)
                    || entry.id.to_ascii_lowercase().contains(&query)
                    || entry.category.to_ascii_lowercase().contains(&query);
                matches_tab && matches_cat && matches_query
            })
            .take(30)
            .collect();

        let refresh_btn = if self.font_catalog_refreshing {
            Button::new("font-catalog-refresh")
                .outline()
                .xsmall()
                .loading(true)
                .label("Refreshing…")
        } else {
            Button::new("font-catalog-refresh")
                .outline()
                .xsmall()
                .icon(LucideIcon::RefreshCw)
                .label(if self.font_catalog.is_empty() {
                    "Load Catalog"
                } else {
                    "Refresh"
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_font_catalog(cx);
                }))
        };

        let mut list = div().w_full().v_flex().gap_2();
        if self.font_catalog_refreshing && self.font_catalog.is_empty() {
            for i in 0..4 {
                list = list.child(
                    div()
                        .id(ElementId::Name(format!("font-skeleton-{i}").into()))
                        .w_full()
                        .p_3()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().secondary)
                        .v_flex()
                        .gap_2()
                        .child(Skeleton::new().w(px(160.0)).h(px(14.0)))
                        .child(Skeleton::new().w_full().h(px(28.0))),
                );
            }
        } else if self.font_catalog.is_empty() {
            list = list.child(
                div()
                    .w_full()
                    .p_3()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Click \"Load Catalog\" to browse 2,300+ open-source fonts from Fontsource with live preview."),
            );
        } else if filtered.is_empty() {
            list = list.child(
                div()
                    .w_full()
                    .p_3()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No fonts match your current filter."),
            );
        } else {
            for entry in filtered {
                list = list.child(self.render_font_card(entry, cx));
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
                                "{total} Fontsource fonts · {installed_count} installed"
                            )),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("font-open-folder")
                                    .outline()
                                    .xsmall()
                                    .icon(LucideIcon::FolderOpen)
                                    .label("Folder")
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        let dir = folio_fonts_dir();
                                        let _ = std::fs::create_dir_all(&dir);
                                        cx.open_url(&folio_kernel::path_to_file_uri(&dir));
                                    })),
                            )
                            .child(refresh_btn),
                    ),
            )
            .children(self.font_catalog_status.as_ref().map(|msg| {
                let is_busy = self.font_catalog_refreshing
                    || !self.installing_font_ids.is_empty()
                    || self.preview_loading_font_id.is_some();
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
                        ProgressCircle::new("font-status-progress")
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
                    .child(div().flex_1().child(Input::new(&self.font_catalog_filter_input)))
                    .child(
                        Button::new("font-filter-all")
                            .outline()
                            .xsmall()
                            .selected(self.font_only_installed.is_none())
                            .label("All")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.font_only_installed = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("font-filter-installed")
                            .outline()
                            .xsmall()
                            .selected(self.font_only_installed == Some(true))
                            .label("Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.font_only_installed = Some(true);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("font-filter-missing")
                            .outline()
                            .xsmall()
                            .selected(self.font_only_installed == Some(false))
                            .label("Not Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.font_only_installed = Some(false);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .children(["All", "sans-serif", "serif", "monospace"].into_iter().map(
                        |cat| {
                            let target = (cat != "All").then(|| cat.to_owned());
                            let active = self.font_category_filter.as_deref() == target.as_deref();
                            Button::new(ElementId::Name(format!("font-cat-{cat}").into()))
                                .outline()
                                .xsmall()
                                .selected(active)
                                .label(cat)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.font_category_filter.clone_from(&target);
                                    cx.notify();
                                }))
                        },
                    )),
            )
            .child(list)
    }
}
