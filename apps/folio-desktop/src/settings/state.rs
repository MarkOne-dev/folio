//! Presentation/application state for the Settings bounded context.

use crate::extensions::syntax_theme::apply_folio_highlight_theme;
use crate::shell::FolioShell;
use folio_settings::config::{FolioConfig, LocalePreference};
use folio_settings::i18n::locales::{self, keys};
use folio_settings::i18n::{InMemoryCatalog, LocalizedMessage};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::gpui::{ClickEvent, Context, Pixels, Point, Window, px};
use std::sync::Arc;

/// Active UI language supported by the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UiLocale {
    English,
    Spanish,
}

impl UiLocale {
    pub(crate) const fn toggle(self) -> Self {
        match self {
            Self::English => Self::Spanish,
            Self::Spanish => Self::English,
        }
    }

    pub(crate) const fn short_code(self) -> &'static str {
        match self {
            Self::English => "EN",
            Self::Spanish => "ES",
        }
    }

    pub(crate) fn catalog(self) -> InMemoryCatalog {
        match self {
            Self::English => locales::english(),
            Self::Spanish => locales::spanish(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FontPickerTarget {
    UiSettings,
    EditorSettings,
    AgentUiSettings,
    PreviewSettings,
    PreviewCodeSettings,
    PdfStudio,
}

impl FolioShell {
    pub(crate) fn persist_config(&self) {
        let _ = self.config.save_global();
    }

    pub(crate) fn toggle_settings(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_open && self.pending_theme_preview.is_some() {
            self.revert_theme_preview(window, cx);
        }
        if self.settings_open && self.pending_icon_theme_preview.is_some() {
            self.revert_icon_theme_preview(cx);
        }
        self.settings_open = !self.settings_open;
        if self.settings_open {
            self.active_diff = None;
            folio_extensions::infrastructure::engine_registry::invalidate_system_engine_cache();
            self.sync_active_engine_paths();
        }
        cx.notify();
    }

    pub(crate) fn open_font_picker(
        &mut self,
        target: FontPickerTarget,
        anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.font_picker_target = Some(target);
        self.font_picker_anchor = Some(anchor);
        self.font_filter_query.clear();
        let placeholder = self.t(&LocalizedMessage::new(keys::SEARCH_PLACEHOLDER));
        self.font_filter_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_placeholder(placeholder, window, cx);
        });
        cx.notify();
    }

    pub(crate) fn close_font_picker(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.font_picker_target = None;
        self.font_picker_anchor = None;
        cx.notify();
    }

    pub(crate) fn apply_ui_typography_to_theme(&self, cx: &mut Context<Self>) {
        let size = px(f32::from(self.config.general.ui_font_size_px.clamp(11, 24)));
        let theme = Theme::global_mut(cx);
        theme.font_size = size;
        if let Some(ref family) = self.config.general.ui_font_family {
            theme.font_family = family.clone().into();
        }
    }

    pub(crate) fn apply_font_choice(&mut self, family: Option<String>, cx: &mut Context<Self>) {
        let Some(target) = self.font_picker_target.take() else {
            return;
        };
        match target {
            FontPickerTarget::UiSettings => {
                self.config.general.ui_font_family = family;
                if self.config.general.ui_font_family.is_none() {
                    let mode = cx.theme().mode;
                    Theme::change(mode, None, cx);
                    apply_folio_highlight_theme(cx, mode == ThemeMode::Dark);
                }
                self.apply_ui_typography_to_theme(cx);
                self.persist_config();
            }
            FontPickerTarget::EditorSettings => {
                self.config.editor.font_family = family;
                self.persist_config();
            }
            FontPickerTarget::AgentUiSettings => {
                self.config.agent.ui_font_family = family;
                self.persist_config();
            }
            FontPickerTarget::PreviewSettings => {
                self.config.preview.font_family = family;
                Arc::make_mut(&mut self.typst_block_cache).clear();
                self.typst_block_lru.clear();
                self.persist_config();
                self.refresh_preview_for_active(cx);
            }
            FontPickerTarget::PreviewCodeSettings => {
                self.config.preview.code_font_family = family;
                self.persist_config();
                self.refresh_preview_for_active(cx);
            }
            FontPickerTarget::PdfStudio => {
                self.pdf_studio.config.font_family = family;
                self.recompile_pdf_studio(cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn close_settings(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = false;
        cx.notify();
    }

    pub(crate) fn toggle_locale(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.locale = self.locale.toggle();
        self.active_catalog = self.locale.catalog();
        self.config.general.locale = match self.locale {
            UiLocale::English => LocalePreference::En,
            UiLocale::Spanish => LocalePreference::Es,
        };
        self.persist_config();
        cx.notify();
    }

    pub(crate) fn open_global_settings_file(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.app_menu_open = false;
        let Ok(path) = FolioConfig::default_path() else {
            return;
        };
        if !path.exists() {
            let _ = self.config.save_global();
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        self.settings_open = false;
        self.selected_commit = None;
        self.active_diff = None;
        if let Some(editor) = self.focused_editor().cloned() {
            self.syncing_editor = true;
            editor.update(cx, |state, cx| {
                state.set_value(text, window, cx);
                state.set_highlighter("toml", cx);
            });
            self.syncing_editor = false;
        }
        cx.notify();
    }
}
