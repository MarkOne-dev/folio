//! Settings categories and reusable Zed-style section/row components for Folio.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    App, ClickEvent, ElementId, FontWeight, IntoElement, ParentElement as _, SharedString,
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
    /// Agent Skills & `skills.sh` directory.
    Skills,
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

impl SettingsCategory {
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
            Self::Skills => LucideIcon::BookOpen,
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
