//! Folio desktop application entry point.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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
mod updater;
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

            open_folio_window(None, cx);
        });
}

/// Opens a new Folio window, optionally loading an initial workspace folder.
pub(crate) fn open_folio_window(
    initial_workspace: Option<std::path::PathBuf>,
    cx: &mut gpui_kit::App,
) {
    let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(960.0), px(600.0))),
        app_id: Some("folio-desktop".to_owned()),
        ..gpui_kit::component::TitleBar::window_options()
    };

    gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| {
            let mut shell = FolioShell::new(window, cx);
            if let Some(root) = initial_workspace {
                shell.load_workspace(&root, window, cx);
            }
            shell
        })
    })
    .detach_and_log_err(cx);
}
