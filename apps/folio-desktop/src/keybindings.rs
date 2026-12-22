//! Global IDE keyboard shortcuts and actions for Folio.

use gpui_kit::gpui::{App, KeyBinding, actions};

actions!(
    folio,
    [
        SaveActiveDocument,
        OpenCommandPalette,
        OpenRecentProjects,
        ToggleProjectSearch,
        FindInFile,
        CloseActiveTab,
        ToggleSidebar,
        OpenSettings,
        ToggleBottomTerminal,
        SplitPaneVertical,
        ToggleAgentPanel,
        TogglePreview,
        UndoActiveEditor,
        RedoActiveEditor,
        CopyPdfSelection,
    ]
);

/// Registers standard IDE keyboard shortcuts (Linux/Windows `ctrl-*` and macOS `cmd-*`).
pub fn register_default_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-s", SaveActiveDocument, None),
        KeyBinding::new("cmd-s", SaveActiveDocument, None),
        KeyBinding::new("ctrl-shift-p", OpenCommandPalette, None),
        KeyBinding::new("cmd-shift-p", OpenCommandPalette, None),
        KeyBinding::new("ctrl-p", OpenCommandPalette, None),
        KeyBinding::new("cmd-p", OpenCommandPalette, None),
        KeyBinding::new("ctrl-alt-o", OpenRecentProjects, None),
        KeyBinding::new("cmd-alt-o", OpenRecentProjects, None),
        KeyBinding::new("ctrl-shift-f", ToggleProjectSearch, None),
        KeyBinding::new("cmd-shift-f", ToggleProjectSearch, None),
        KeyBinding::new("ctrl-f", FindInFile, None),
        KeyBinding::new("cmd-f", FindInFile, None),
        KeyBinding::new("ctrl-w", CloseActiveTab, None),
        KeyBinding::new("cmd-w", CloseActiveTab, None),
        KeyBinding::new("ctrl-b", ToggleSidebar, None),
        KeyBinding::new("cmd-b", ToggleSidebar, None),
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("ctrl-`", ToggleBottomTerminal, None),
        KeyBinding::new("cmd-`", ToggleBottomTerminal, None),
        KeyBinding::new("ctrl-j", ToggleBottomTerminal, None),
        KeyBinding::new("cmd-j", ToggleBottomTerminal, None),
        KeyBinding::new("ctrl-\\", SplitPaneVertical, None),
        KeyBinding::new("cmd-\\", SplitPaneVertical, None),
        KeyBinding::new("ctrl-shift-a", ToggleAgentPanel, None),
        KeyBinding::new("cmd-shift-a", ToggleAgentPanel, None),
        KeyBinding::new("ctrl-shift-v", TogglePreview, None),
        KeyBinding::new("cmd-shift-v", TogglePreview, None),
        KeyBinding::new("ctrl-shift-z", gpui_kit::component::input::Redo, Some("Input")),
        KeyBinding::new("cmd-shift-z", gpui_kit::component::input::Redo, Some("Input")),
        KeyBinding::new("ctrl-z", UndoActiveEditor, None),
        KeyBinding::new("cmd-z", UndoActiveEditor, None),
        KeyBinding::new("ctrl-y", RedoActiveEditor, None),
        KeyBinding::new("cmd-y", RedoActiveEditor, None),
        KeyBinding::new("ctrl-shift-z", RedoActiveEditor, None),
        KeyBinding::new("cmd-shift-z", RedoActiveEditor, None),
        KeyBinding::new("ctrl-c", CopyPdfSelection, None),
        KeyBinding::new("cmd-c", CopyPdfSelection, None),
    ]);
}
