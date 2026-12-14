//! Folio desktop application entry point.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

/// Minimal root view for verifying the initial `gpui-kit` bootstrap.
struct ShellBootstrap;

impl Render for ShellBootstrap {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
    }
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
                cx.new(|_| ShellBootstrap)
            })
            .detach_and_log_err(cx);
        });
}
