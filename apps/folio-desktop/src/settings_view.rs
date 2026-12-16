//! Settings categories and reusable toggle row components for Folio.

use folio_i18n::MessageKey;
use folio_i18n::locales::keys;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    App, ElementId, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div,
};

/// Categories displayed in the left column of the Settings view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SettingsCategory {
    /// Appearance and interface language.
    #[default]
    General,
    /// Editor behavior.
    Editor,
    /// Live preview pane settings.
    Preview,
    /// Cross-document analyzer rules.
    Analyzer,
    /// Version control integration settings.
    Git,
    /// Integrated terminal panel settings.
    Terminal,
    /// AI Agent provider and model settings.
    Agent,
}

impl SettingsCategory {
    /// All categories in display order.
    pub const ALL: &'static [Self] = &[
        Self::General,
        Self::Editor,
        Self::Preview,
        Self::Analyzer,
        Self::Git,
        Self::Terminal,
        Self::Agent,
    ];

    /// Stable identifier used for `ElementId`s.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::General => "settings-cat:general",
            Self::Editor => "settings-cat:editor",
            Self::Preview => "settings-cat:preview",
            Self::Analyzer => "settings-cat:analyzer",
            Self::Git => "settings-cat:git",
            Self::Terminal => "settings-cat:terminal",
            Self::Agent => "settings-cat:agent",
        }
    }

    /// Semantic localization key for this category's label.
    #[must_use]
    pub const fn label_key(self) -> MessageKey {
        match self {
            Self::General => keys::SETTINGS_CAT_GENERAL,
            Self::Editor => keys::SETTINGS_CAT_EDITOR,
            Self::Preview => keys::SETTINGS_CAT_PREVIEW,
            Self::Analyzer => keys::SETTINGS_CAT_ANALYZER,
            Self::Git => keys::SETTINGS_CAT_GIT,
            Self::Terminal => keys::SETTINGS_CAT_TERMINAL,
            Self::Agent => keys::SETTINGS_CAT_AGENT,
        }
    }
}

/// Renders a single flat setting row with a label on the left and a [`Switch`] on the right.
pub fn render_toggle_row(
    id: &'static str,
    label: SharedString,
    checked: bool,
    on_toggle: impl Fn(&bool, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    div()
        .w_full()
        .h_flex()
        .items_center()
        .justify_between()
        .gap_4()
        .py_3()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .child(
            Switch::new(ElementId::Name(id.into()))
                .checked(checked)
                .on_click(on_toggle),
        )
}

/// Renders a single flat setting row with a label on the left and an action control on the right.
pub fn render_action_row(
    label: SharedString,
    control: impl IntoElement,
    cx: &App,
) -> impl IntoElement {
    div()
        .w_full()
        .h_flex()
        .items_center()
        .justify_between()
        .gap_4()
        .py_3()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .child(control)
}
