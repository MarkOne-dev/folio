//! Settings categories and reusable card/row components for Folio.

use folio_i18n::MessageKey;
use folio_i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    App, ClickEvent, Div, ElementId, FontWeight, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, px,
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
    /// Keyboard shortcuts reference.
    Keybindings,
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
        Self::Keybindings,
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
            Self::Keybindings => "settings-cat:keybindings",
        }
    }

    /// Semantic localization key for this category's label.
    #[must_use]
    pub const fn label_key(self) -> MessageKey {
        match self {
            Self::General | Self::Keybindings => keys::SETTINGS_CAT_GENERAL,
            Self::Editor => keys::SETTINGS_CAT_EDITOR,
            Self::Preview => keys::SETTINGS_CAT_PREVIEW,
            Self::Analyzer => keys::SETTINGS_CAT_ANALYZER,
            Self::Git => keys::SETTINGS_CAT_GIT,
            Self::Terminal => keys::SETTINGS_CAT_TERMINAL,
            Self::Agent => keys::SETTINGS_CAT_AGENT,
        }
    }

    /// Icon rendered next to this category in the Settings sidebar.
    #[must_use]
    pub const fn icon(self) -> LucideIcon {
        match self {
            Self::General => LucideIcon::Settings,
            Self::Editor => LucideIcon::FileText,
            Self::Preview => LucideIcon::Eye,
            Self::Analyzer => LucideIcon::Bug,
            Self::Git => LucideIcon::GitBranch,
            Self::Terminal => LucideIcon::Terminal,
            Self::Agent => LucideIcon::Sparkles,
            Self::Keybindings => LucideIcon::Command,
        }
    }
}

/// Renders a rounded settings section card matching the Agent settings style.
pub fn render_settings_card(title: &str, subtitle: &str, cx: &App) -> Div {
    div()
        .w_full()
        .v_flex()
        .gap_1()
        .p_3p5()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .child(
            div()
                .pb_1p5()
                .v_flex()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(title.to_owned()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(subtitle.to_owned()),
                ),
        )
}

/// Renders a compact `- value +` numeric stepper control.
pub fn render_stepper_control(
    id: &'static str,
    value_label: String,
    on_dec: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_inc: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    div()
        .h_flex()
        .items_center()
        .gap_1()
        .child(
            Button::new(ElementId::Name(format!("{id}-dec").into()))
                .outline()
                .xsmall()
                .label("-")
                .on_click(on_dec),
        )
        .child(
            div()
                .min_w(px(58.0))
                .text_center()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().foreground)
                .child(value_label),
        )
        .child(
            Button::new(ElementId::Name(format!("{id}-inc").into()))
                .outline()
                .xsmall()
                .label("+")
                .on_click(on_inc),
        )
}

/// Renders a single setting row with a label on the left and a [`Switch`] on the right.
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
        .py_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .child(
            Switch::new(ElementId::Name(id.into()))
                .checked(checked)
                .on_click(on_toggle),
        )
}

/// Renders a single setting row with a label on the left and an action control on the right.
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
        .py_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .child(control)
}
