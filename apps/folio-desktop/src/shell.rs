//! Minimalist, theme-aware desktop App Shell for Folio.

use folio_i18n::locales::{self, keys};
use folio_i18n::{InMemoryCatalog, LocalizedMessage, Translator};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, Theme, ThemeMode, TitleBar,
};
use gpui_kit::{
    ClickEvent, Context, FontWeight, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Window, div, px,
};

/// Active UI language supported by the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UiLocale {
    English,
    Spanish,
}

impl UiLocale {
    const fn toggle(self) -> Self {
        match self {
            Self::English => Self::Spanish,
            Self::Spanish => Self::English,
        }
    }

    const fn short_code(self) -> &'static str {
        match self {
            Self::English => "EN",
            Self::Spanish => "ES",
        }
    }

    fn catalog(self) -> InMemoryCatalog {
        match self {
            Self::English => locales::english(),
            Self::Spanish => locales::spanish(),
        }
    }
}

/// Top-level desktop workspace shell.
pub struct FolioShell {
    sidebar_open: bool,
    locale: UiLocale,
    english_catalog: InMemoryCatalog,
    active_catalog: InMemoryCatalog,
}

impl FolioShell {
    /// Creates a new shell initialized in English with the explorer sidebar open.
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        let locale = UiLocale::English;
        Self {
            sidebar_open: true,
            locale,
            english_catalog: locales::english(),
            active_catalog: locale.catalog(),
        }
    }

    fn t(&self, message: &LocalizedMessage) -> SharedString {
        let fallback = (self.locale != UiLocale::English).then_some(&self.english_catalog as _);
        Translator::new(&self.active_catalog, fallback)
            .format(message)
            .into()
    }

    fn toggle_sidebar(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    fn toggle_locale(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.locale = self.locale.toggle();
        self.active_catalog = self.locale.catalog();
        cx.notify();
    }

    // Required signature for `Context::listener`.
    #[expect(clippy::unused_self)]
    fn toggle_theme(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let next = if cx.theme().mode.is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        Theme::change(next, Some(window), cx);
        cx.notify();
    }

    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let app_name = self.t(&LocalizedMessage::new(keys::APP_NAME));
        let sidebar_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_TOGGLE_SIDEBAR));
        let theme_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_TOGGLE_THEME));
        let theme_icon = if cx.theme().mode.is_dark() {
            IconName::Sun
        } else {
            IconName::Moon
        };

        TitleBar::new().child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("shell-toggle-sidebar")
                                .ghost()
                                .xsmall()
                                .icon(IconName::PanelLeft)
                                .tooltip(sidebar_tooltip)
                                .on_click(cx.listener(Self::toggle_sidebar)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child(app_name),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("shell-toggle-locale")
                                .ghost()
                                .xsmall()
                                .label(self.locale.short_code())
                                .tooltip(
                                    self.t(&LocalizedMessage::new(
                                        keys::SHELL_ACTION_SWITCH_LOCALE,
                                    )),
                                )
                                .on_click(cx.listener(Self::toggle_locale)),
                        )
                        .child(
                            Button::new("shell-toggle-theme")
                                .ghost()
                                .xsmall()
                                .icon(theme_icon)
                                .tooltip(theme_tooltip)
                                .on_click(cx.listener(Self::toggle_theme)),
                        ),
                ),
        )
    }

    fn render_sidebar(&self, cx: &Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_TITLE));
        let empty = self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_EMPTY));

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .px_3()
            .py_3()
            .gap_3()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child(title),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(empty),
            )
    }

    fn render_empty_canvas(&self, cx: &Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::SHELL_EMPTY_TITLE));
        let description = self.t(&LocalizedMessage::new(keys::SHELL_EMPTY_DESCRIPTION));
        let open_label = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_OPEN_FOLDER));

        div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().background)
            .px_8()
            .child(
                div()
                    .v_flex()
                    .items_center()
                    .max_w(px(440.0))
                    .gap_4()
                    .child(
                        Icon::new(IconName::FolderOpen)
                            .large()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        div()
                            .v_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_center()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(description),
                            ),
                    )
                    .child(
                        Button::new("shell-open-folder")
                            .primary()
                            .icon(IconName::FolderOpen)
                            .label(open_label),
                    ),
            )
    }

    fn render_status_bar(&self, cx: &Context<Self>) -> impl IntoElement {
        let branch = self.t(&LocalizedMessage::new(keys::SHELL_STATUS_NO_BRANCH));
        let ready = self.t(&LocalizedMessage::new(keys::SHELL_STATUS_READY));
        let diagnostics = self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_SUMMARY)
            .with_arg("count", 0_i64)
            .with_plural_count(0));

        div()
            .w_full()
            .h(px(26.0))
            .h_flex()
            .items_center()
            .justify_between()
            .px_3()
            .bg(cx.theme().sidebar)
            .border_t_1()
            .border_color(cx.theme().border)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(Icon::new(LucideIcon::GitBranch).xsmall())
                            .child(branch),
                    )
                    .child(ready),
            )
            .child(diagnostics)
    }
}

impl Render for FolioShell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let workspace = if self.sidebar_open {
            h_resizable("shell-workspace-split")
                .child(
                    resizable_panel()
                        .size(px(240.0))
                        .size_range(px(180.0)..px(420.0))
                        .child(self.render_sidebar(cx)),
                )
                .child(resizable_panel().child(self.render_empty_canvas(cx)))
                .into_any_element()
        } else {
            self.render_empty_canvas(cx).into_any_element()
        };

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_title_bar(cx))
            .child(div().flex_1().min_h_0().overflow_hidden().child(workspace))
            .child(self.render_status_bar(cx))
    }
}
