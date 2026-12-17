//! Presentation views for the Settings bounded context.

use crate::extensions::syntax_theme::apply_folio_highlight_theme;
use crate::extensions::themes::{parse_swatch_color, theme_preview_colors, user_themes_dir};
use crate::shell::settings::FontPickerTarget;
use crate::settings_view::{
    AppearanceSubSection, render_stepper_control, render_zed_section_header, render_zed_setting_row,
};
use crate::shell::FolioShell;
use folio_authoring::typst::available_font_families;
use folio_settings::config::ThemePreference;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, Theme, ThemeMode, ThemeRegistry};
use gpui_kit::gpui::{
    App, ClickEvent, Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    point, px,
};

impl FolioShell {
    pub(crate) fn render_zed_select_trigger(
        id: &'static str,
        label: impl Into<SharedString>,
        is_open: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> impl IntoElement {
        div()
            .id(id)
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .min_w(px(140.0))
            .max_w(px(210.0))
            .px_2p5()
            .py_1()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(if is_open {
                cx.theme().primary
            } else {
                cx.theme().border
            })
            .bg(cx.theme().secondary)
            .text_xs()
            .text_color(cx.theme().foreground)
            .cursor_pointer()
            .hover(|s| {
                s.border_color(cx.theme().primary.opacity(0.65))
                    .bg(cx.theme().accent.opacity(0.4))
            })
            .on_click(on_click)
            .child(div().truncate().child(label.into()))
            .child(
                Icon::new(LucideIcon::ChevronsUpDown)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            )
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_font_picker_modal(
        &self,
        target: FontPickerTarget,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let query = self.font_filter_query.trim().to_lowercase();
        let active_family = match target {
            FontPickerTarget::UiSettings => self.config.general.ui_font_family.as_deref(),
            FontPickerTarget::EditorSettings => self.config.editor.font_family.as_deref(),
            FontPickerTarget::AgentUiSettings => self.config.agent.ui_font_family.as_deref(),
            FontPickerTarget::PreviewSettings => self.config.preview.font_family.as_deref(),
            FontPickerTarget::PreviewCodeSettings => {
                self.config.preview.code_font_family.as_deref()
            }
            FontPickerTarget::PdfStudio => self.pdf_studio.config.font_family.as_deref(),
        };
        let default_label = self.t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION));

        let mut list = div().v_flex().gap_0p5().w_full();
        if query.is_empty() || default_label.to_lowercase().contains(&query) {
            let selected = active_family.is_none();
            list = list.child(
                div()
                    .id("font-choice-default")
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .bg(if selected {
                        cx.theme().secondary
                    } else {
                        cx.theme().popover
                    })
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .child(default_label)
                    .children(selected.then(|| Icon::new(IconName::Check).xsmall()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.apply_font_choice(None, cx);
                    })),
            );
        }

        let matches = available_font_families()
            .iter()
            .filter(|fam| query.is_empty() || fam.to_lowercase().contains(&query))
            .take(80);
        for (idx, fam) in matches.enumerate() {
            let selected = active_family == Some(fam.as_str());
            let choice = fam.clone();
            list = list.child(
                div()
                    .id(ElementId::Name(format!("font-choice-{idx}").into()))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .bg(if selected {
                        cx.theme().secondary
                    } else {
                        cx.theme().popover
                    })
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .child(div().truncate().child(SharedString::from(fam.clone())))
                    .children(selected.then(|| Icon::new(IconName::Check).xsmall()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_font_choice(Some(choice.clone()), cx);
                    })),
            );
        }

        let viewport = window.viewport_size();
        let drop_w = 270.0;
        let drop_h = 310.0;
        let anchor = self
            .font_picker_anchor
            .unwrap_or_else(|| point(px(f32::from(viewport.width) * 0.5), px(120.0)));
        let left = (f32::from(anchor.x) - drop_w + 28.0)
            .clamp(12.0, (f32::from(viewport.width) - drop_w - 12.0).max(12.0));
        let top = (f32::from(anchor.y) + 14.0)
            .clamp(12.0, (f32::from(viewport.height) - drop_h - 12.0).max(12.0));

        div()
            .id("font-picker-backdrop")
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .on_click(cx.listener(Self::close_font_picker))
            .child(
                div()
                    .id("font-picker-dialog")
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(drop_w))
                    .v_flex()
                    .gap_1p5()
                    .p_2()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(cx.theme().radius_lg)
                    .shadow_lg()
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(Input::new(&self.font_filter_input).small())
                    .child(
                        div()
                            .w_full()
                            .h(px(240.0))
                            .overflow_y_scrollbar()
                            .child(list),
                    ),
            )
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_appearance_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let sub = self.appearance_sub;
        let show = |target: AppearanceSubSection| sub == AppearanceSubSection::All || sub == target;
        let is_dark = cx.theme().mode.is_dark();
        let default_label = self.t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION));
        let buf_family: SharedString = self
            .config
            .editor
            .font_family
            .clone()
            .unwrap_or_else(|| default_label.to_string())
            .into();
        let ui_family: SharedString = self
            .config
            .general
            .ui_font_family
            .clone()
            .unwrap_or_else(|| default_label.to_string())
            .into();
        let agent_family: SharedString = self
            .config
            .agent
            .ui_font_family
            .clone()
            .unwrap_or_else(|| "Inherits UI Font".to_owned())
            .into();
        let preview_family: SharedString = self
            .config
            .preview
            .font_family
            .clone()
            .unwrap_or_else(|| default_label.to_string())
            .into();
        let preview_code_family: SharedString = self
            .config
            .preview
            .code_font_family
            .clone()
            .unwrap_or_else(|| "Inherits Buffer Font".to_owned())
            .into();
        let agent_size_label = self.config.agent.ui_font_size_px.map_or_else(
            || format!("{} (UI)", self.config.general.ui_font_size_px),
            |s| format!("{s}.00"),
        );

        let mut col = div().w_full().v_flex().gap_1();

        if show(AppearanceSubSection::Theme) {
            let saved_theme_name = self.config.general.theme_name.clone();
            let preview_theme_name = self.pending_theme_preview.clone();
            let all_themes: Vec<_> = ThemeRegistry::global(cx)
                .sorted_themes()
                .into_iter()
                .filter(|cfg| self.theme_mode_filter.is_none_or(|want| cfg.mode == want))
                .cloned()
                .collect();

            let mut theme_cards = div()
                .id("theme-cards-grid")
                .w_full()
                .h_flex()
                .flex_wrap()
                .gap_2();
            for (idx, cfg) in all_themes.into_iter().enumerate() {
                let saved_mode = match self.config.general.theme {
                    ThemePreference::Light => ThemeMode::Light,
                    ThemePreference::Dark => ThemeMode::Dark,
                };
                let is_saved = saved_theme_name
                    .as_deref()
                    .is_some_and(|n| n == cfg.name.as_ref())
                    || (saved_theme_name.is_none() && cfg.is_default && cfg.mode == saved_mode);
                let is_previewing = preview_theme_name
                    .as_deref()
                    .is_some_and(|n| n == cfg.name.as_ref());
                let (bg_hex, surf_hex, pri_hex, fg_hex) = theme_preview_colors(&cfg, cx);
                let sw_bg = parse_swatch_color(&bg_hex).unwrap_or_else(|| cx.theme().background);
                let sw_surf = parse_swatch_color(&surf_hex).unwrap_or_else(|| cx.theme().secondary);
                let sw_pri = parse_swatch_color(&pri_hex).unwrap_or_else(|| cx.theme().primary);
                let sw_text = parse_swatch_color(&fg_hex).unwrap_or_else(|| cx.theme().foreground);
                let click_name = cfg.name.to_string();
                let mode_label = if cfg.mode == ThemeMode::Dark {
                    "Dark"
                } else {
                    "Light"
                };

                theme_cards = theme_cards.child(
                    div()
                        .id(ElementId::Name(format!("theme-card-{idx}").into()))
                        .w(px(210.0))
                        .p_2p5()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(if is_previewing || is_saved {
                            cx.theme().primary
                        } else {
                            cx.theme().border
                        })
                        .bg(if is_previewing || is_saved {
                            cx.theme().primary.opacity(0.08)
                        } else {
                            cx.theme().secondary
                        })
                        .cursor_pointer()
                        .hover(|s| {
                            s.border_color(cx.theme().primary.opacity(0.65))
                                .bg(cx.theme().accent.opacity(0.35))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.pending_theme_locked = true;
                            this.preview_theme_live(Some(&click_name), window, cx);
                        }))
                        .v_flex()
                        .gap_2()
                        .child(
                            div()
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(cfg.name.clone()),
                                )
                                .child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded(cx.theme().radius)
                                        .bg(cx.theme().background)
                                        .text_size(px(10.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(mode_label),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            div()
                                                .size(px(14.0))
                                                .rounded_full()
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .bg(sw_bg),
                                        )
                                        .child(
                                            div()
                                                .size(px(14.0))
                                                .rounded_full()
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .bg(sw_surf),
                                        )
                                        .child(
                                            div()
                                                .size(px(14.0))
                                                .rounded_full()
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .bg(sw_pri),
                                        )
                                        .child(
                                            div()
                                                .size(px(14.0))
                                                .rounded_full()
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .bg(sw_text),
                                        ),
                                )
                                .children(if is_previewing && !is_saved {
                                    Some(
                                        div()
                                            .text_size(px(10.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(cx.theme().warning)
                                            .child("● Preview"),
                                    )
                                } else if is_saved {
                                    Some(
                                        div()
                                            .text_size(px(10.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(cx.theme().primary)
                                            .child("● Active"),
                                    )
                                } else {
                                    None
                                }),
                        ),
                );
            }

            let theme_toolbar = div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .py_1p5()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("theme-filter-all")
                                .outline()
                                .xsmall()
                                .selected(self.theme_mode_filter.is_none())
                                .label("All")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.theme_mode_filter = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("theme-filter-dark")
                                .outline()
                                .xsmall()
                                .selected(self.theme_mode_filter == Some(ThemeMode::Dark))
                                .label("Dark")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.theme_mode_filter = Some(ThemeMode::Dark);
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("theme-filter-light")
                                .outline()
                                .xsmall()
                                .selected(self.theme_mode_filter == Some(ThemeMode::Light))
                                .label("Light")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.theme_mode_filter = Some(ThemeMode::Light);
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    Button::new("theme-open-folder")
                        .outline()
                        .xsmall()
                        .icon(LucideIcon::FolderOpen)
                        .label("Open Themes Folder")
                        .on_click(cx.listener(|_, _, _, cx| {
                            let dir = user_themes_dir();
                            let _ = std::fs::create_dir_all(&dir);
                            cx.open_url(&format!("file://{}", dir.display()));
                        })),
                );

            col = col
                .child(render_zed_section_header("Theme", cx))
                .child(render_zed_setting_row(
                    "app-theme",
                    "Theme Mode".into(),
                    "Quickly switch between dark and light mode or pick a theme below".into(),
                    self.config.general.theme != ThemePreference::Dark
                        || self.config.general.theme_name.is_some(),
                    Some(Box::new(cx.listener(|this, _, window, cx| {
                        this.select_theme(None, window, cx);
                    }))),
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("app-theme-dark")
                                .outline()
                                .xsmall()
                                .selected(is_dark)
                                .label("Dark")
                                .on_click(cx.listener(|this, ev, window, cx| {
                                    if !cx.theme().mode.is_dark() {
                                        this.toggle_theme(ev, window, cx);
                                    }
                                })),
                        )
                        .child(
                            Button::new("app-theme-light")
                                .outline()
                                .xsmall()
                                .selected(!is_dark)
                                .label("Light")
                                .on_click(cx.listener(|this, ev, window, cx| {
                                    if cx.theme().mode.is_dark() {
                                        this.toggle_theme(ev, window, cx);
                                    }
                                })),
                        ),
                    cx,
                ))
                .child(theme_toolbar)
                .children(self.pending_theme_preview.as_ref().map(|preview_name| {
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .my_1()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(cx.theme().primary.opacity(0.65))
                        .bg(cx.theme().primary.opacity(0.1))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child(format!("Previewing theme: {preview_name}")),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("theme-preview-cancel")
                                        .outline()
                                        .xsmall()
                                        .label("Cancel")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.revert_theme_preview(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("theme-preview-confirm")
                                        .primary()
                                        .xsmall()
                                        .label("Confirm & Save")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.confirm_theme_preview(window, cx);
                                        })),
                                ),
                        )
                }))
                .child(theme_cards);
        }

        if show(AppearanceSubSection::IconThemes) {
            col = col
                .child(render_zed_section_header("Icon Themes", cx))
                .child(self.render_icon_themes_settings(cx));
        }

        if show(AppearanceSubSection::BufferFont) {
            col = col
                .child(render_zed_section_header("Buffer Font", cx))
                .child(render_zed_setting_row(
                    "app-buf-family",
                    "Font Family".into(),
                    "Font family for editor text.".into(),
                    self.config.editor.font_family.is_some(),
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.editor.font_family = None;
                        this.persist_config();
                        cx.notify();
                    }))),
                    Self::render_zed_select_trigger(
                        "app-buf-family-btn",
                        buf_family,
                        self.font_picker_target == Some(FontPickerTarget::EditorSettings),
                        cx.listener(|this, ev: &ClickEvent, window, cx| {
                            this.open_font_picker(
                                FontPickerTarget::EditorSettings,
                                ev.position(),
                                window,
                                cx,
                            );
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-buf-size",
                    "Font Size".into(),
                    "Font size for editor text.".into(),
                    self.config.editor.font_size_px != 14,
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.editor.font_size_px = 14;
                        this.persist_config();
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-buf-size-step",
                        format!("{}.00", self.config.editor.font_size_px),
                        cx.listener(|this, _, _, cx| {
                            this.config.editor.font_size_px =
                                this.config.editor.font_size_px.saturating_sub(1).max(10);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.editor.font_size_px =
                                (this.config.editor.font_size_px + 1).min(28);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-buf-weight",
                    "Font Weight".into(),
                    "Font weight for editor text (100-900).".into(),
                    self.config.editor.font_weight != 400,
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.editor.font_weight = 400;
                        this.persist_config();
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-buf-weight-step",
                        self.config.editor.font_weight.to_string(),
                        cx.listener(|this, _, _, cx| {
                            this.config.editor.font_weight =
                                this.config.editor.font_weight.saturating_sub(100).max(100);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.editor.font_weight =
                                (this.config.editor.font_weight + 100).min(900);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-buf-lh",
                    "Line Height".into(),
                    "Line height for editor text.".into(),
                    self.config.editor.line_height != "comfortable",
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        "comfortable".clone_into(&mut this.config.editor.line_height);
                        this.persist_config();
                        cx.notify();
                    }))),
                    Button::new("app-buf-lh-btn")
                        .outline()
                        .xsmall()
                        .label(match self.config.editor.line_height.as_str() {
                            "compact" => "Compact",
                            "spacious" => "Spacious",
                            _ => "Comfortable",
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = match this.config.editor.line_height.as_str() {
                                "compact" => "comfortable",
                                "comfortable" => "spacious",
                                _ => "compact",
                            };
                            next.clone_into(&mut this.config.editor.line_height);
                            this.persist_config();
                            cx.notify();
                        })),
                    cx,
                ));
        }

        if show(AppearanceSubSection::UiFont) {
            col = col
                .child(render_zed_section_header("UI Font", cx))
                .child(render_zed_setting_row(
                    "app-ui-family",
                    "Font Family".into(),
                    "Font family for UI elements.".into(),
                    self.config.general.ui_font_family.is_some(),
                    Some(Box::new(cx.listener(|this, _, window, cx| {
                        this.config.general.ui_font_family = None;
                        let mode = cx.theme().mode;
                        Theme::change(mode, Some(window), cx);
                        apply_folio_highlight_theme(cx, mode == ThemeMode::Dark);
                        this.apply_ui_typography_to_theme(cx);
                        this.persist_config();
                        cx.notify();
                    }))),
                    Self::render_zed_select_trigger(
                        "app-ui-family-btn",
                        ui_family,
                        self.font_picker_target == Some(FontPickerTarget::UiSettings),
                        cx.listener(|this, ev: &ClickEvent, window, cx| {
                            this.open_font_picker(
                                FontPickerTarget::UiSettings,
                                ev.position(),
                                window,
                                cx,
                            );
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-ui-size",
                    "Font Size".into(),
                    "Font size for UI elements.".into(),
                    self.config.general.ui_font_size_px != 16,
                    Some(Box::new(cx.listener(|this, _, window, cx| {
                        this.config.general.ui_font_size_px = 16;
                        this.apply_ui_typography_to_theme(cx);
                        window.set_rem_size(px(16.0));
                        this.persist_config();
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-ui-size-step",
                        format!("{}.00", self.config.general.ui_font_size_px),
                        cx.listener(|this, _, window, cx| {
                            this.config.general.ui_font_size_px = this
                                .config
                                .general
                                .ui_font_size_px
                                .saturating_sub(1)
                                .max(11);
                            this.apply_ui_typography_to_theme(cx);
                            window.set_rem_size(px(f32::from(this.config.general.ui_font_size_px)));
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, window, cx| {
                            this.config.general.ui_font_size_px =
                                (this.config.general.ui_font_size_px + 1).min(24);
                            this.apply_ui_typography_to_theme(cx);
                            window.set_rem_size(px(f32::from(this.config.general.ui_font_size_px)));
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-ui-weight",
                    "Font Weight".into(),
                    "Font weight for UI elements (100-900).".into(),
                    self.config.general.ui_font_weight != 400,
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.general.ui_font_weight = 400;
                        this.persist_config();
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-ui-weight-step",
                        self.config.general.ui_font_weight.to_string(),
                        cx.listener(|this, _, _, cx| {
                            this.config.general.ui_font_weight = this
                                .config
                                .general
                                .ui_font_weight
                                .saturating_sub(100)
                                .max(100);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.general.ui_font_weight =
                                (this.config.general.ui_font_weight + 100).min(900);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ));
        }

        if show(AppearanceSubSection::AgentFont) {
            col = col
                .child(render_zed_section_header("Agent Panel Font", cx))
                .child(render_zed_setting_row(
                    "app-agent-family",
                    "Font Family".into(),
                    "Font family for the Agent Panel. Falls back to the UI font family.".into(),
                    self.config.agent.ui_font_family.is_some(),
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.agent.ui_font_family = None;
                        this.persist_config();
                        cx.notify();
                    }))),
                    Self::render_zed_select_trigger(
                        "app-agent-family-btn",
                        agent_family,
                        self.font_picker_target == Some(FontPickerTarget::AgentUiSettings),
                        cx.listener(|this, ev: &ClickEvent, window, cx| {
                            this.open_font_picker(
                                FontPickerTarget::AgentUiSettings,
                                ev.position(),
                                window,
                                cx,
                            );
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-agent-size",
                    "Font Size".into(),
                    "Font size for the Agent Panel. Falls back to the UI font size.".into(),
                    self.config.agent.ui_font_size_px.is_some(),
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.agent.ui_font_size_px = None;
                        this.persist_config();
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-agent-size-step",
                        agent_size_label,
                        cx.listener(|this, _, _, cx| {
                            let cur = this
                                .config
                                .agent
                                .ui_font_size_px
                                .unwrap_or(this.config.general.ui_font_size_px);
                            this.config.agent.ui_font_size_px = Some(cur.saturating_sub(1).max(11));
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            let cur = this
                                .config
                                .agent
                                .ui_font_size_px
                                .unwrap_or(this.config.general.ui_font_size_px);
                            this.config.agent.ui_font_size_px = Some((cur + 1).min(24));
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ));
        }

        if show(AppearanceSubSection::PreviewFont) {
            col = col
                .child(render_zed_section_header("Markdown Preview Font", cx))
                .child(render_zed_setting_row(
                    "app-prev-family",
                    "Font Family".into(),
                    "Font family for the markdown preview. Falls back to the UI font family."
                        .into(),
                    self.config.preview.font_family.is_some(),
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.preview.font_family = None;
                        this.persist_config();
                        this.refresh_preview_for_active(cx);
                        cx.notify();
                    }))),
                    Self::render_zed_select_trigger(
                        "app-prev-family-btn",
                        preview_family,
                        self.font_picker_target == Some(FontPickerTarget::PreviewSettings),
                        cx.listener(|this, ev: &ClickEvent, window, cx| {
                            this.open_font_picker(
                                FontPickerTarget::PreviewSettings,
                                ev.position(),
                                window,
                                cx,
                            );
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-prev-code-family",
                    "Code Font Family".into(),
                    "Font family for code blocks in the markdown preview. Falls back to the editor font family.".into(),
                    self.config.preview.code_font_family.is_some(),
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.preview.code_font_family = None;
                        this.persist_config();
                        this.refresh_preview_for_active(cx);
                        cx.notify();
                    }))),
                    Self::render_zed_select_trigger(
                        "app-prev-code-family-btn",
                        preview_code_family,
                        self.font_picker_target == Some(FontPickerTarget::PreviewCodeSettings),
                        cx.listener(|this, ev: &ClickEvent, window, cx| {
                            this.open_font_picker(
                                FontPickerTarget::PreviewCodeSettings,
                                ev.position(),
                                window,
                                cx,
                            );
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-prev-size",
                    "Font Size".into(),
                    "Font size for the markdown preview.".into(),
                    self.config.preview.font_size_px != 15,
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.preview.font_size_px = 15;
                        this.persist_config();
                        this.refresh_preview_for_active(cx);
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-prev-size-step",
                        format!("{}.00", self.config.preview.font_size_px),
                        cx.listener(|this, _, _, cx| {
                            this.config.preview.font_size_px =
                                this.config.preview.font_size_px.saturating_sub(1).max(11);
                            this.persist_config();
                            this.refresh_preview_for_active(cx);
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.preview.font_size_px =
                                (this.config.preview.font_size_px + 1).min(24);
                            this.persist_config();
                            this.refresh_preview_for_active(cx);
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-prev-heading-weight",
                    "Heading Font Weight".into(),
                    "Font weight for headings in the markdown preview, in CSS units from 100 to 900.".into(),
                    self.config.preview.heading_font_weight != 600,
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.preview.heading_font_weight = 600;
                        this.persist_config();
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-prev-heading-weight-step",
                        self.config.preview.heading_font_weight.to_string(),
                        cx.listener(|this, _, _, cx| {
                            this.config.preview.heading_font_weight = this
                                .config
                                .preview
                                .heading_font_weight
                                .saturating_sub(100)
                                .max(100);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.preview.heading_font_weight =
                                (this.config.preview.heading_font_weight + 100).min(900);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ));
        }

        col
    }
}
