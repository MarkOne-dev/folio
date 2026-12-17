//! Settings categories and reusable Zed-style section/row components for Folio.

use folio_i18n::MessageKey;
use folio_i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    App, ClickEvent, Div, ElementId, FontWeight, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, px,
};

/// Categories displayed in the left column of the Settings view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SettingsCategory {
    /// General startup & language settings.
    #[default]
    General,
    /// Theme, Buffer Font, UI Font, Agent Font, and Markdown Preview Font.
    Appearance,
    /// Editor behavior.
    Editor,
    /// Live preview pane settings.
    Preview,
    /// Cross-document analyzer rules.
    Analyzer,
    /// Language servers (LSP) registry and installation.
    Languages,
    /// Version control integration settings.
    Git,
    /// Integrated terminal panel settings.
    Terminal,
    /// AI Agent provider and model settings.
    Agent,
    /// Keyboard shortcuts reference.
    Keybindings,
}

/// Sub-sections under `Appearance` (matching Zed's expandable Appearance tree).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AppearanceSubSection {
    /// Show all appearance subsections.
    #[default]
    All,
    /// Theme selection.
    Theme,
    /// Zed Icon Themes selection & installer.
    IconThemes,
    /// Editor buffer font settings.
    BufferFont,
    /// Interface UI font settings.
    UiFont,
    /// Agent Panel font settings.
    AgentFont,
    /// Markdown preview font settings.
    PreviewFont,
}

impl AppearanceSubSection {
    /// Ordered sub-items displayed under `Appearance` in the Settings sidebar.
    #[expect(dead_code)]
    pub const ITEMS: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Theme, "settings-app:theme", "Theme"),
        (Self::IconThemes, "settings-app:icon-themes", "Icon Themes"),
        (Self::BufferFont, "settings-app:buffer", "Buffer Font"),
        (Self::UiFont, "settings-app:ui", "UI Font"),
        (Self::AgentFont, "settings-app:agent", "Agent Panel Font"),
        (
            Self::PreviewFont,
            "settings-app:preview",
            "Markdown Preview Font",
        ),
    ];
}

impl SettingsCategory {
    /// All categories in display order.
    #[expect(dead_code)]
    pub const ALL: &'static [Self] = &[
        Self::General,
        Self::Appearance,
        Self::Editor,
        Self::Preview,
        Self::Analyzer,
        Self::Languages,
        Self::Git,
        Self::Terminal,
        Self::Agent,
        Self::Keybindings,
    ];

    /// Stable identifier used for `ElementId`s.
    #[expect(dead_code)]
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::General => "settings-cat:general",
            Self::Appearance => "settings-cat:appearance",
            Self::Editor => "settings-cat:editor",
            Self::Preview => "settings-cat:preview",
            Self::Analyzer => "settings-cat:analyzer",
            Self::Languages => "settings-cat:languages",
            Self::Git => "settings-cat:git",
            Self::Terminal => "settings-cat:terminal",
            Self::Agent => "settings-cat:agent",
            Self::Keybindings => "settings-cat:keybindings",
        }
    }

    /// Semantic localization key for this category's label.
    #[expect(dead_code)]
    #[must_use]
    pub const fn label_key(self) -> MessageKey {
        match self {
            Self::General | Self::Appearance | Self::Languages | Self::Keybindings => {
                keys::SETTINGS_CAT_GENERAL
            }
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
            Self::Appearance => LucideIcon::Palette,
            Self::Editor => LucideIcon::FileText,
            Self::Preview => LucideIcon::Eye,
            Self::Analyzer => LucideIcon::Bug,
            Self::Languages => LucideIcon::Globe,
            Self::Git => LucideIcon::GitBranch,
            Self::Terminal => LucideIcon::Terminal,
            Self::Agent => LucideIcon::Sparkles,
            Self::Keybindings => LucideIcon::Command,
        }
    }
}

/// Renders a Zed-style subtle monospace section header (e.g. `Buffer Font`, `UI Font`).
pub fn render_zed_section_header(title: &str, cx: &App) -> impl IntoElement {
    div()
        .w_full()
        .pt_3()
        .pb_1()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().muted_foreground)
        .child(title.to_owned())
}

/// Callback invoked when resetting an individual setting row to its default value.
pub type ResetRowCb = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Renders a clean Zed-style setting row with title, optional `↺` reset button, subtitle, and right control.
pub fn render_zed_setting_row(
    id: &'static str,
    title: SharedString,
    subtitle: SharedString,
    is_modified: bool,
    on_reset: Option<ResetRowCb>,
    control: impl IntoElement,
    cx: &App,
) -> impl IntoElement {
    let mut title_row = div().h_flex().items_center().gap_1p5().child(
        div()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(cx.theme().foreground)
            .child(title),
    );
    if is_modified && let Some(reset_cb) = on_reset {
        title_row = title_row.child(
            Button::new(ElementId::Name(format!("{id}-reset").into()))
                .ghost()
                .xsmall()
                .icon(LucideIcon::Undo2)
                .tooltip("Reset to default")
                .on_click(move |ev, win, app| reset_cb(ev, win, app)),
        );
    }

    div()
        .w_full()
        .h_flex()
        .items_center()
        .justify_between()
        .gap_4()
        .py_2p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .v_flex()
                .gap_0p5()
                .child(title_row)
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(subtitle),
                ),
        )
        .child(div().flex_shrink_0().child(control))
}

/// Renders a rounded settings section card matching the Agent settings style.
#[expect(dead_code)]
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
