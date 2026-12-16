//! Folio desktop application entry point.

mod agent_panel;
mod audio;
mod avatars;
mod command_palette;
mod diagnostics;
mod diagnostics_panel;
mod file_tree;
mod git_panel;
mod icons;
mod lsp_editor;
mod new_project_modal;
mod pane_tree;
mod pdf_studio;
mod preview;
mod project_search;
mod pty_terminal;
mod settings_view;
mod shell;
mod syntax_theme;
mod themes;

use gpui_kit::{AppContext as _, Bounds, TaskExt as _, WindowBounds, WindowOptions, px, size};
use shell::FolioShell;

fn main() {
    gpui_kit::application()
        .with_assets(icons::FolioAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            syntax_theme::register_extra_languages();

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
