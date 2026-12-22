//! Presentation views for the Settings bounded context.

use crate::extensions::syntax_theme::apply_folio_highlight_theme;
use crate::shell::settings::FontPickerTarget;
use crate::shell::settings::views::{
    AppearanceSubSection, render_stepper_control, render_zed_section_header, render_zed_setting_row,
};
use crate::shell::FolioShell;
use folio_settings::config::{ThemePreference, WindowControlsLayout};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Theme, ThemeMode};
use gpui_kit::gpui::{
    ClickEvent, Context, IntoElement,
    ParentElement as _, SharedString, Styled as _, div, px,
};

impl FolioShell {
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
                .child(render_zed_setting_row(
                    "app-window-controls",
                    "Window Controls".into(),
                    "Position of minimize, maximize, and close buttons on Windows and Linux (macOS uses native traffic lights).".into(),
                    self.config.general.window_controls_layout != WindowControlsLayout::Auto,
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.general.window_controls_layout = WindowControlsLayout::Auto;
                        this.persist_config();
                        cx.notify();
                    }))),
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .children([
                            ("Auto", WindowControlsLayout::Auto),
                            ("Right", WindowControlsLayout::Right),
                            ("Left", WindowControlsLayout::Left),
                            ("Off", WindowControlsLayout::Off),
                        ]
                        .into_iter()
                        .enumerate()
                        .map(|(ix, (label, layout))| {
                            let active = self.config.general.window_controls_layout == layout;
                            Button::new(("app-window-controls", ix))
                                .outline()
                                .xsmall()
                                .selected(active)
                                .label(label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.config.general.window_controls_layout = layout;
                                    this.persist_config();
                                    cx.notify();
                                }))
                        })),
                    cx,
                ))
                .child(self.render_theme_gallery(cx))
                .child(render_zed_section_header("Zed Themes Catalog (zed.dev)", cx))
                .child(self.render_zed_theme_catalog(cx));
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
