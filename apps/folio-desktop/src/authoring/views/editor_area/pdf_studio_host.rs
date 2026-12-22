use crate::authoring::pdf_studio::{
    DraggedPdfEntry, PdfColorTarget, PdfLayoutCallbacks, PdfLayoutSection, PdfStudioLabels,
    PdfStudioTab,
    render_pdf_studio,
};
use crate::shell::FolioShell;
use crate::shell::settings::FontPickerTarget;
use folio_authoring::typst::{
    CalloutStyle, HeadingStyle, MarginPreset, PageOrientation, PaperSize,
};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::gpui::{ClickEvent, Context, IntoElement, SharedString, Window};

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(super) fn render_pdf_studio_host(&self, _window: &Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
            let total = self.pdf_studio.page_count;
            let page_count_label = if total == 0 {
                SharedString::default()
            } else {
                self.t(&LocalizedMessage::new(keys::PDF_PAGE_COUNTER)
                    .with_arg("current", "1")
                    .with_arg("total", total.to_string()))
            };
            let labels = PdfStudioLabels {
                title: self.t(&LocalizedMessage::new(keys::PDF_STUDIO_TITLE)),
                files_heading: self.t(&LocalizedMessage::new(keys::PDF_FILES_HEADING)),
                layout_heading: self.t(&LocalizedMessage::new(keys::PDF_LAYOUT_HEADING)),
                paper_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_PAPER)),
                orientation_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_ORIENTATION)),
                margins_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_MARGINS)),
                font_family_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_FONT_FAMILY)),
                font_size_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_FONT_SIZE)),
                font_family_value: self
                    .pdf_studio
                    .config
                    .font_family
                    .clone()
                    .unwrap_or_else(|| {
                        self.t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION))
                            .to_string()
                    })
                    .into(),
                page_break_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_PAGE_BREAK)),
                page_numbers_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_PAGE_NUMBERS)),
                toc_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_TOC)),
                empty_selection: self.t(&LocalizedMessage::new(keys::PDF_EMPTY_SELECTION)),
                compiling_label: self.t(&LocalizedMessage::new(keys::PREVIEW_COMPILING)),
                export_label: self.t(&LocalizedMessage::new(keys::PDF_ACTION_EXPORT)),
                page_count_label,
                engine_label: self.t(&LocalizedMessage::new(keys::PDF_ENGINE_LABEL)),
                no_typst_files_hint: self.t(&LocalizedMessage::new(keys::PDF_NO_TYPST_FILES)),
                create_main_typ_label: self
                    .t(&LocalizedMessage::new(keys::PDF_ACTION_CREATE_MAIN_TYP)),
                section_page: self.t(&LocalizedMessage::new(keys::PDF_SECTION_PAGE)),
                section_typography: self.t(&LocalizedMessage::new(keys::PDF_SECTION_TYPOGRAPHY)),
                section_colors: self.t(&LocalizedMessage::new(keys::PDF_SECTION_COLORS)),
                section_design: self.t(&LocalizedMessage::new(keys::PDF_SECTION_DESIGN)),
                leading_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_LEADING)),
                justify_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_JUSTIFY)),
                accent_color_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_ACCENT_COLOR)),
                text_color_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_TEXT_COLOR)),
                heading_style_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_HEADING_STYLE)),
                callout_style_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_CALLOUT_STYLE)),
                header_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_HEADER)),
                swatches_label: self.t(&LocalizedMessage::new(keys::PDF_COLOR_SWATCHES)),
            };
            let entity = cx.entity();
            let entity_for_tab = entity.clone();
            let entity_for_pages = entity.clone();
            let ent_sec = entity.clone();
            let ent_color_open = entity.clone();
            let ent_color_close = entity.clone();
            let ent_color_hex = entity.clone();
            let ent_heading = entity.clone();
            let ent_callout = entity.clone();
            let layout_callbacks = PdfLayoutCallbacks {
                toggle_section: Box::new(move |sec: PdfLayoutSection, _, app| {
                    ent_sec.update(app, |this, cx| {
                        match sec {
                            PdfLayoutSection::Page => {
                                this.pdf_studio.sections.page = !this.pdf_studio.sections.page;
                            }
                            PdfLayoutSection::Typography => {
                                this.pdf_studio.sections.typography =
                                    !this.pdf_studio.sections.typography;
                            }
                            PdfLayoutSection::Colors => {
                                this.pdf_studio.sections.colors = !this.pdf_studio.sections.colors;
                            }
                            PdfLayoutSection::Design => {
                                this.pdf_studio.sections.design = !this.pdf_studio.sections.design;
                            }
                        }
                        cx.notify();
                    });
                }),
                cycle_leading: Box::new(cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.leading_hundredths =
                        match this.pdf_studio.config.leading_hundredths {
                            0..=55 => 65,
                            56..=75 => 85,
                            76..=95 => 105,
                            _ => 50,
                        };
                    this.recompile_pdf_studio(cx);
                })),
                toggle_justify: Box::new(cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.justify = *checked;
                    this.recompile_pdf_studio(cx);
                })),
                toggle_header: Box::new(cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.show_header = *checked;
                    this.recompile_pdf_studio(cx);
                })),
                open_color_picker: Box::new(move |target: PdfColorTarget, win, app| {
                    ent_color_open.update(app, |this, cx| {
                        if this.pdf_studio.color_picker_target == Some(target) {
                            this.pdf_studio.color_picker_target = None;
                        } else {
                            this.pdf_studio.color_picker_target = Some(target);
                            let hex = match target {
                                PdfColorTarget::Accent => {
                                    this.pdf_studio.config.accent_color.clone()
                                }
                                PdfColorTarget::Text => this.pdf_studio.config.text_color.clone(),
                            };
                            this.syncing_color_hex = true;
                            this.pdf_color_hex_input.update(cx, |state, cx| {
                                state.set_value(&hex, win, cx);
                            });
                            this.syncing_color_hex = false;
                        }
                        cx.notify();
                    });
                }),
                close_color_picker: Box::new(move |_, _, app| {
                    ent_color_close.update(app, |this, cx| {
                        this.pdf_studio.color_picker_target = None;
                        cx.notify();
                    });
                }),
                select_hex_color: Box::new(move |hex: String, win, app| {
                    ent_color_hex.update(app, |this, cx| {
                        match this.pdf_studio.color_picker_target {
                            Some(PdfColorTarget::Accent) => {
                                this.pdf_studio.config.accent_color.clone_from(&hex);
                            }
                            Some(PdfColorTarget::Text) => {
                                this.pdf_studio.config.text_color.clone_from(&hex);
                            }
                            None => {}
                        }
                        this.syncing_color_hex = true;
                        this.pdf_color_hex_input.update(cx, |state, cx| {
                            state.set_value(&hex, win, cx);
                        });
                        this.syncing_color_hex = false;
                        this.recompile_pdf_studio(cx);
                    });
                }),
                select_heading_style: Box::new(move |style: HeadingStyle, _, app| {
                    ent_heading.update(app, |this, cx| {
                        this.pdf_studio.config.heading_style = style;
                        this.recompile_pdf_studio(cx);
                    });
                }),
                select_callout_style: Box::new(move |style: CalloutStyle, _, app| {
                    ent_callout.update(app, |this, cx| {
                        this.pdf_studio.config.callout_style = style;
                        this.recompile_pdf_studio(cx);
                    });
                }),
                apply_preset: Box::new({
                    let ent_preset = cx.entity();
                    move |preset: &'static str, _, app| {
                        ent_preset.update(app, |this, cx| {
                            this.apply_pdf_preset(preset, cx);
                        });
                    }
                }),
                toggle_design_lib: Box::new({
                    let ent_design = cx.entity();
                    move |pkg_id: String, _, app| {
                        ent_design.update(app, |this, cx| {
                            this.toggle_design_library(&pkg_id, cx);
                        });
                    }
                }),
                refresh_design_catalog: Box::new({
                    let ent_refresh = cx.entity();
                    move |_, _, app| {
                        ent_refresh.update(app, |this, cx| {
                            this.refresh_design_catalog(cx);
                        });
                    }
                }),
                set_design_category: Box::new({
                    let ent_cat = cx.entity();
                    move |cat: Option<String>, _, app| {
                        ent_cat.update(app, |this, cx| {
                            this.pdf_studio.design_only_active = false;
                            this.pdf_studio.design_category_filter = cat;
                            cx.notify();
                        });
                    }
                }),
                toggle_design_only_active: Box::new({
                    let ent_act = cx.entity();
                    move |_, _, app| {
                        ent_act.update(app, |this, cx| {
                            this.pdf_studio.design_only_active =
                                !this.pdf_studio.design_only_active;
                            if this.pdf_studio.design_only_active {
                                this.pdf_studio.design_category_filter = None;
                            }
                            cx.notify();
                        });
                    }
                }),
                ensure_design_preview: Box::new({
                    let ent_prev = cx.entity();
                    move |pkg_id: String, _, app| {
                        ent_prev.update(app, |this, cx| {
                            this.ensure_design_preview(&pkg_id, cx);
                        });
                    }
                }),
                set_hovered_design: Box::new({
                    let ent_hover = cx.entity();
                    move |(pkg_id, pos), _, app| {
                        ent_hover.update(app, |this, cx| {
                            match pos {
                                Some(cursor) => {
                                    this.pdf_studio.hovered_design = Some((pkg_id, cursor));
                                    cx.notify();
                                }
                                None if this
                                    .pdf_studio
                                    .hovered_design
                                    .as_ref()
                                    .is_some_and(|(id, _)| id == &pkg_id) =>
                                {
                                    this.pdf_studio.hovered_design = None;
                                    cx.notify();
                                }
                                None => {}
                            }
                        });
                    }
                }),
                insert_design_sample: Box::new({
                    let ent_ins = cx.entity();
                    move |pkg_id: String, win, app| {
                        ent_ins.update(app, |this, cx| {
                            this.insert_design_sample(&pkg_id, win, cx);
                        });
                    }
                }),
                toggle_outline: Box::new({
                    let ent = cx.entity();
                    move |_, _, app| {
                        ent.update(app, |this, cx| {
                            this.toggle_pdf_outline(cx);
                        });
                    }
                }),
                jump_to_page: Box::new({
                    let ent = cx.entity();
                    move |page_0: usize, _, app| {
                        ent.update(app, |this, cx| {
                            this.jump_to_pdf_page(page_0, cx);
                        });
                    }
                }),
                copy_selection: Box::new({
                    let ent = cx.entity();
                    move |_, _, app| {
                        ent.update(app, |this, cx| {
                            this.copy_pdf_selection(cx);
                        });
                    }
                }),
                begin_selection: Box::new({
                    let ent = cx.entity();
                    move |page_0, pos, _, app| {
                        ent.update(app, |this, cx| {
                            this.begin_pdf_text_selection(page_0, pos, cx);
                        });
                    }
                }),
                update_selection: Box::new({
                    let ent = cx.entity();
                    move |pos, _, app| {
                        ent.update(app, |this, cx| {
                            this.update_pdf_text_selection(pos, cx);
                        });
                    }
                }),
                end_selection: Box::new({
                    let ent = cx.entity();
                    move |_, app| {
                        ent.update(app, |this, cx| {
                            this.end_pdf_text_selection(cx);
                        });
                    }
                }),
            };
            render_pdf_studio(
                &self.pdf_studio,
                &labels,
                cx.listener(Self::close_pdf_studio),
                cx.listener(Self::export_pdf_studio),
                move |tab: PdfStudioTab, _, app| {
                    entity_for_tab.update(app, |this, cx| {
                        this.pdf_studio.active_tab = tab;
                        cx.notify();
                    });
                },
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.paper = match this.pdf_studio.config.paper {
                        PaperSize::A4 => PaperSize::Letter,
                        PaperSize::Letter => PaperSize::Legal,
                        PaperSize::Legal => PaperSize::A4,
                    };
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.orientation = match this.pdf_studio.config.orientation {
                        PageOrientation::Portrait => PageOrientation::Landscape,
                        PageOrientation::Landscape => PageOrientation::Portrait,
                    };
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.margin = match this.pdf_studio.config.margin {
                        MarginPreset::Normal => MarginPreset::Narrow,
                        MarginPreset::Narrow => MarginPreset::Wide,
                        MarginPreset::Wide => MarginPreset::Normal,
                    };
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, ev: &ClickEvent, window, cx| {
                    this.open_font_picker(FontPickerTarget::PdfStudio, ev.position(), window, cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.font_size_tenths =
                        match this.pdf_studio.config.font_size_tenths {
                            95 => 100,
                            100 => 105,
                            105 => 110,
                            110 => 120,
                            _ => 95,
                        };
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.zoom_pct = this.pdf_studio.zoom_pct.saturating_sub(25).max(50);
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.zoom_pct = 100;
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.zoom_pct = (this.pdf_studio.zoom_pct + 25).min(200);
                    cx.notify();
                }),
                cx.listener(|this, ev, win, cx| {
                    let first_rel = this
                        .pdf_studio
                        .entries
                        .iter()
                        .find(|e| e.included && !e.is_toc)
                        .map(|e| e.relative_path.clone());
                    this.close_pdf_studio(ev, win, cx);
                    if let Some(rel) = first_rel {
                        this.open_document_path(&rel, win, cx);
                    }
                }),
                cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.page_break_between_files = *checked;
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.show_page_numbers = *checked;
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.include_toc = *checked;
                    for entry in &mut this.pdf_studio.entries {
                        if entry.is_toc {
                            entry.included = *checked;
                        }
                    }
                    this.recompile_pdf_studio(cx);
                }),
                move |range: std::ops::Range<usize>, app| {
                    entity_for_pages.update(app, |this, cx| {
                        this.request_pdf_pages(range, cx);
                    });
                },
                cx.listener(Self::create_main_typ_for_pdf_studio),
                &self.pdf_color_hex_input,
                &self.design_filter_input,
                layout_callbacks,
                cx,
                move |idx| {
                    let ent_toggle = entity.clone();
                    let ent_drop = entity.clone();
                    (
                        Box::new(move |_: &ClickEvent, _, app| {
                            ent_toggle.update(app, |this, cx| {
                                if let Some(entry) = this.pdf_studio.entries.get_mut(idx) {
                                    entry.included = !entry.included;
                                    let val = entry.included;
                                    if entry.is_toc {
                                        this.pdf_studio.config.include_toc = val;
                                    }
                                    this.recompile_pdf_studio(cx);
                                }
                            });
                        }),
                        Box::new(move |drag: &DraggedPdfEntry, _, app| {
                            let from = drag.source_idx;
                            ent_drop.update(app, |this, cx| {
                                let len = this.pdf_studio.entries.len();
                                if from < len && idx < len && from != idx {
                                    let item = this.pdf_studio.entries.remove(from);
                                    this.pdf_studio.entries.insert(idx, item);
                                    this.recompile_pdf_studio(cx);
                                }
                            });
                        }),
                    )
                },
            )
            .into_any_element()
    }
}
