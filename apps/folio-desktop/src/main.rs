//! Folio desktop application entry point.

mod agent;
mod animated_logo;
mod authoring;
mod avatars;
mod command_palette;
mod extensions;
mod icons;
mod intelligence;
mod keybindings;
mod shell;
mod terminal;
mod vcs;

use gpui_kit::{AppContext as _, Bounds, TaskExt as _, WindowBounds, WindowOptions, px, size};
use shell::FolioShell;

fn main() {
    gpui_kit::application()
        .with_assets(icons::FolioAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            keybindings::register_default_keybindings(cx);
            extensions::syntax_theme::register_extra_languages();

            let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(960.0), px(600.0))),
                titlebar: Some(gpui_kit::component::TitleBar::title_bar_options()),
                ..WindowOptions::default()
            };

            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| FolioShell::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
