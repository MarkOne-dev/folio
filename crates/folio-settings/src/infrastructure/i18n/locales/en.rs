//! Default English (`en`) baseline locale catalog.

use super::super::{InMemoryCatalog, LocaleId};
use super::keys;

/// Returns the default English (`en`) baseline catalog.
// Static locale catalog table; kept flat for readability.
#[expect(clippy::too_many_lines)]
#[must_use]
pub fn english() -> InMemoryCatalog {
    InMemoryCatalog::new(LocaleId::from_static("en"))
        .with_message(keys::APP_NAME, "Folio")
        .with_plural(
            keys::DIAGNOSTICS_SUMMARY,
            "{count} issue found",
            "{count} issues found",
        )
        .with_message(
            keys::VALIDATOR_BROKEN_LINK,
            "Broken internal link to '{target}'",
        )
        .with_message(
            keys::VALIDATOR_MISSING_ASSET,
            "Referenced asset '{path}' was not found",
        )
        .with_message(
            keys::ENGINE_COMPILE_FAILED,
            "{engine} compilation failed: {reason}",
        )
        .with_message(keys::SHELL_EXPLORER_TITLE, "Explorer")
        .with_message(keys::SHELL_EXPLORER_EMPTY, "No folder opened")
        .with_message(keys::SHELL_EMPTY_TITLE, "Open a documentation workspace")
        .with_message(
            keys::SHELL_EMPTY_DESCRIPTION,
            "Write, structure, validate, and version technical docs with code-level rigor.",
        )
        .with_message(keys::SHELL_ACTION_OPEN_FOLDER, "Open Folder…")
        .with_message(keys::SHELL_ACTION_TOGGLE_SIDEBAR, "Toggle sidebar")
        .with_message(keys::SHELL_ACTION_TOGGLE_THEME, "Switch theme")
        .with_message(keys::SHELL_THEME_DARK, "Dark")
        .with_message(keys::SHELL_THEME_LIGHT, "Light")
        .with_message(keys::SHELL_ACTION_SWITCH_LOCALE, "Language")
        .with_message(keys::SHELL_STATUS_NO_BRANCH, "No repository")
        .with_message(keys::SHELL_STATUS_READY, "Ready")
        .with_message(keys::EXPLORER_NO_DOCUMENTS, "No supported documents found")
        .with_message(keys::EDITOR_ACTION_SAVE, "Save")
        .with_message(keys::EDITOR_ACTION_SPLIT_RIGHT, "Split Right")
        .with_message(keys::EDITOR_ACTION_SPLIT_DOWN, "Split Down")
        .with_message(keys::EDITOR_ACTION_OPEN_PREVIEW_TAB, "Open Preview Tab")
        .with_message(keys::PREVIEW_TAB_TITLE, "Preview: {name}")
        .with_message(keys::EDITOR_UNSAVED, "Unsaved")
        .with_message(keys::EDITOR_SAVED, "Saved")
        .with_message(keys::EDITOR_NO_FILE_OPEN, "Select a document to edit")
        .with_message(
            keys::EDITOR_SELECT_FILE_HINT,
            "Choose a file from the Explorer sidebar to open it here.",
        )
        .with_message(keys::EDITOR_SAVE_FAILED, "Could not save file: {reason}")
        .with_message(keys::PREVIEW_TITLE, "Preview")
        .with_message(keys::PREVIEW_ACTION_TOGGLE, "Toggle preview")
        .with_message(keys::PREVIEW_COMPILING, "Compiling…")
        .with_message(keys::PREVIEW_EMPTY, "No preview available")
        .with_message(
            keys::PREVIEW_UNSUPPORTED,
            "Preview is not available for this format yet.",
        )
        .with_message(keys::DIAGNOSTICS_TITLE, "Diagnostics")
        .with_message(keys::DIAGNOSTICS_EMPTY, "No issues detected")
        .with_message(keys::DIAGNOSTICS_ACTION_TOGGLE, "Toggle diagnostics")
        .with_message(keys::COMMAND_PALETTE_PLACEHOLDER, "Type a command…")
        .with_message(keys::COMMAND_PALETTE_OPEN, "Commands")
        .with_message(keys::COMMAND_PALETTE_EMPTY, "No matching commands")
        .with_message(keys::GIT_TITLE, "Source Control")
        .with_message(keys::GIT_CLEAN, "Working tree clean")
        .with_message(keys::GIT_ACTION_REFRESH, "Refresh status")
        .with_message(keys::GIT_ACTION_STAGE, "Stage file")
        .with_message(keys::GIT_ACTION_UNSTAGE, "Unstage file")
        .with_message(keys::GIT_ACTION_COMMIT, "Commit")
        .with_message(keys::GIT_ACTION_TOGGLE_VIEW, "Toggle source control")
        .with_message(keys::GIT_COMMIT_PLACEHOLDER, "Commit message…")
        .with_message(keys::GIT_SECTION_STAGED, "Staged")
        .with_message(keys::GIT_SECTION_CHANGES, "Changes")
        .with_message(keys::GIT_DIFF_EMPTY, "No diff preview available")
        .with_message(keys::SETTINGS_TITLE, "Settings")
        .with_message(keys::SETTINGS_CAT_GENERAL, "General")
        .with_message(keys::SETTINGS_CAT_EDITOR, "Editor")
        .with_message(keys::SETTINGS_CAT_PREVIEW, "Preview")
        .with_message(keys::SETTINGS_CAT_ANALYZER, "Analyzer")
        .with_message(keys::SETTINGS_CAT_GIT, "Git")
        .with_message(keys::SETTINGS_EDITOR_SOFT_WRAP, "Soft wrap long lines")
        .with_message(keys::SETTINGS_EDITOR_AUTO_SAVE, "Auto save")
        .with_message(keys::SETTINGS_EDITOR_AUTO_SAVE_OFF, "Off")
        .with_message(keys::SETTINGS_EDITOR_AUTO_SAVE_AFTER_DELAY, "After delay")
        .with_message(
            keys::SETTINGS_EDITOR_AUTO_SAVE_ON_FOCUS_CHANGE,
            "On focus change",
        )
        .with_message(
            keys::SETTINGS_EDITOR_AUTO_SAVE_ON_WINDOW_CHANGE,
            "On window change",
        )
        .with_message(keys::SETTINGS_EDITOR_AUTO_SAVE_DELAY, "Auto save delay")
        .with_message(
            keys::SETTINGS_PREVIEW_OPEN_DEFAULT,
            "Show split preview by default",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_AUTO_COMPILE,
            "Compile automatically while editing",
        )
        .with_message(keys::SETTINGS_ANALYZER_BROKEN_LINK, "Check broken links")
        .with_message(
            keys::SETTINGS_ANALYZER_MISSING_ASSET,
            "Check missing assets",
        )
        .with_message(
            keys::SETTINGS_GIT_TREE_BADGES,
            "Show Git status badges in Explorer",
        )
        .with_message(
            keys::SETTINGS_GIT_AUTO_REFRESH,
            "Refresh Git status on save",
        )
        .with_message(keys::SETTINGS_CAT_TERMINAL, "Terminal")
        .with_message(
            keys::SETTINGS_PREVIEW_SYNC_SCROLL,
            "Synchronize scroll between editor and preview",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_TYPST_BLOCKS,
            "Render {=typst} blocks inside Markdown",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_HTML_BLOCKS,
            "Render {=html} blocks inside Markdown",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_REMOTE_IMAGES,
            "Download remote images in Markdown preview",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_STRIP_PANDOC_ATTRS,
            "Hide Pandoc image attributes ({width=...})",
        )
        .with_message(keys::SETTINGS_PREVIEW_MODE, "Preview layout mode")
        .with_message(
            keys::SETTINGS_PREVIEW_MODE_FOLLOW_FOCUS,
            "Follow focused pane",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_MODE_INDEPENDENT_TABS,
            "Independent tabs",
        )
        .with_message(keys::SETTINGS_PREVIEW_DEBOUNCE, "Compile debounce delay")
        .with_message(
            keys::SETTINGS_ANALYZER_FORMAT_MISMATCH,
            "Warn on mixed Markdown/Typst syntax",
        )
        .with_message(
            keys::SETTINGS_ANALYZER_UNCLOSED_BLOCK,
            "Warn on unclosed raw fences or centered blocks",
        )
        .with_message(
            keys::SETTINGS_ANALYZER_NON_PORTABLE_PATH,
            "Warn on backslash paths ('\\')",
        )
        .with_message(
            keys::SETTINGS_GIT_REMOTE_AVATARS,
            "Fetch remote author avatars (GitHub/Gravatar)",
        )
        .with_message(keys::SETTINGS_GIT_DEFAULT_DIFF_MODE, "Default diff layout")
        .with_message(
            keys::SETTINGS_GIT_LARGE_PATCH_LIMIT,
            "Large diff auto-parse limit",
        )
        .with_message(
            keys::SETTINGS_TERMINAL_MAX_LINES,
            "Max output lines per command",
        )
        .with_message(
            keys::SETTINGS_TERMINAL_MAX_ENTRIES,
            "Max scrollback entries",
        )
        .with_message(keys::MENU_OPEN_SETTINGS_FILE, "Open Settings File")
        .with_message(keys::MENU_QUIT, "Quit Folio")
        .with_message(keys::PROJECT_NEW_TITLE, "New Project")
        .with_message(keys::PROJECT_NEW_NAME, "Project name")
        .with_message(keys::PROJECT_NEW_NAME_PLACEHOLDER, "my-docs-project")
        .with_message(keys::PROJECT_NEW_LOCATION, "Location")
        .with_message(keys::PROJECT_NEW_BROWSE, "Browse…")
        .with_message(keys::PROJECT_NEW_TEMPLATE, "Template")
        .with_message(keys::PROJECT_NEW_PREVIEW, "Structure preview")
        .with_message(keys::PROJECT_NEW_INIT_GIT, "Initialize Git repository")
        .with_message(keys::PROJECT_NEW_CREATE, "Create Project")
        .with_message(keys::PROJECT_NEW_CANCEL, "Cancel")
        .with_message(keys::GIT_TAB_CHANGES, "Changes")
        .with_message(keys::GIT_TAB_HISTORY, "History")
        .with_message(keys::GIT_TAB_GRAPH, "Graph")
        .with_message(keys::GIT_HISTORY_EMPTY, "No commits yet")
        .with_message(keys::GIT_COMMIT_FILES, "Files changed")
        .with_message(keys::GIT_COMMIT_ALL_FILES, "All files")
        .with_message(keys::GIT_COMMIT_COPY_HASH, "Copy full hash")
        .with_message(keys::GIT_DIFF_MODE_UNIFIED, "Unified")
        .with_message(keys::GIT_DIFF_MODE_SPLIT, "Split")
        .with_message(keys::GIT_DIFF_LOADING, "Loading diff…")
        .with_message(
            keys::GIT_DIFF_LARGE_WARNING,
            "Large diff ({size}) — skipped for performance",
        )
        .with_message(keys::GIT_DIFF_LOAD_ANYWAY, "Load diff")
        .with_message(keys::TERMINAL_TITLE, "Terminal")
        .with_message(keys::TERMINAL_PLACEHOLDER, "Run a command…")
        .with_message(keys::TERMINAL_ACTION_TOGGLE, "Toggle Terminal")
        .with_message(keys::TERMINAL_ACTION_CLEAR, "Clear Terminal")
        .with_message(keys::TERMINAL_ACTION_STOP, "Stop Command")
        .with_message(
            keys::TERMINAL_EMPTY,
            "Type a shell command below and press Enter.",
        )
        .with_message(keys::TERMINAL_RUNNING, "Running…")
        .with_message(
            keys::VALIDATOR_TYPST_IN_MARKDOWN,
            "Raw Typst directive in Markdown; use .typ or wrap in ```{=typst}",
        )
        .with_message(
            keys::VALIDATOR_MARKDOWN_IN_TYPST,
            "Markdown syntax in .typ file; use native Typst syntax instead",
        )
        .with_message(keys::VALIDATOR_UNCLOSED_BLOCK, "Unclosed block '{block}'")
        .with_message(
            keys::VALIDATOR_NON_PORTABLE_PATH,
            "Non-portable backslash in path '{path}'; use '/' instead",
        )
        .with_message(keys::GIT_BRANCH_PLACEHOLDER, "Switch or create branch…")
        .with_message(keys::GIT_BRANCH_CREATE, "Create branch '{name}'")
        .with_message(keys::GIT_BRANCH_EMPTY, "No matching branches")
        .with_message(keys::GIT_BRANCH_SWITCH, "Switch branch")
        .with_message(keys::SEARCH_TITLE, "Search")
        .with_message(keys::SEARCH_PLACEHOLDER, "Search across files…")
        .with_message(keys::SEARCH_EMPTY, "Type to search in project")
        .with_message(keys::SEARCH_NO_RESULTS, "No matches found")
        .with_message(keys::EDITOR_FIND_PLACEHOLDER, "Find in file…")
        .with_message(keys::EDITOR_FIND_TOOLTIP, "Find in file")
        .with_message(keys::GIT_DIFF_WORKING_TREE, "Working tree changes")
        .with_message(keys::GIT_DIFF_STAGED, "Staged changes")
        .with_message(keys::PDF_STUDIO_TITLE, "PDF Studio")
        .with_message(keys::PDF_ACTION_OPEN, "Export PDF…")
        .with_message(keys::PDF_ACTION_EXPORT, "Export PDF…")
        .with_message(keys::PDF_FILES_HEADING, "Document order")
        .with_message(keys::PDF_LAYOUT_HEADING, "Page layout")
        .with_message(keys::PDF_OPTION_PAPER, "Paper size")
        .with_message(keys::PDF_OPTION_ORIENTATION, "Orientation")
        .with_message(keys::PDF_OPTION_MARGINS, "Margins")
        .with_message(keys::PDF_OPTION_PAGE_BREAK, "Page break between files")
        .with_message(keys::PDF_OPTION_PAGE_NUMBERS, "Page numbers")
        .with_message(keys::PDF_OPTION_TOC, "Table of contents")
        .with_message(
            keys::PDF_EMPTY_SELECTION,
            "Select at least one document on the left to preview PDF pages.",
        )
        .with_message(keys::PDF_PAGE_COUNTER, "Page {current} of {total}")
        .with_message(keys::PDF_EXPORT_SUCCESS, "Exported PDF to {path}")
        .with_message(keys::PDF_OPTION_FONT_FAMILY, "Font family")
        .with_message(keys::PDF_OPTION_FONT_SIZE, "Font size")
        .with_message(keys::SETTINGS_PREVIEW_FONT_FAMILY, "Renderer font family")
        .with_message(keys::SETTINGS_PREVIEW_FONT_SIZE, "Renderer font size")
        .with_message(keys::FONT_DEFAULT_OPTION, "Default")
        .with_message(keys::PDF_ENGINE_LABEL, "Engine")
        .with_message(
            keys::PDF_NO_TYPST_FILES,
            "Typst compiles .typ source files. Markdown (.md) is for repository reading and live preview.",
        )
        .with_message(keys::PDF_ACTION_CREATE_MAIN_TYP, "Create main.typ")
        .with_message(keys::PDF_SECTION_PAGE, "Page")
        .with_message(keys::PDF_SECTION_TYPOGRAPHY, "Typography")
        .with_message(keys::PDF_SECTION_COLORS, "Colors")
        .with_message(keys::PDF_SECTION_DESIGN, "Design & Blocks")
        .with_message(keys::PDF_OPTION_LEADING, "Line spacing")
        .with_message(keys::PDF_OPTION_JUSTIFY, "Justify text")
        .with_message(keys::PDF_OPTION_ACCENT_COLOR, "Accent")
        .with_message(keys::PDF_OPTION_TEXT_COLOR, "Body text")
        .with_message(keys::PDF_OPTION_HEADING_STYLE, "Headings")
        .with_message(keys::PDF_OPTION_CALLOUT_STYLE, "Callout boxes")
        .with_message(keys::PDF_OPTION_HEADER, "Running header")
        .with_message(keys::PDF_COLOR_SWATCHES, "Swatches")
        .with_message(keys::AGENT_PANEL_TITLE, "Agent")
        .with_message(keys::AGENT_NEW_THREAD, "New thread")
        .with_message(
            keys::AGENT_PROMPT_PLACEHOLDER,
            "Ask Agent, type @ to attach files…",
        )
        .with_message(keys::AGENT_SEND, "Send")
        .with_message(keys::AGENT_RESTORE_CHECKPOINT, "Restore checkpoint")
        .with_message(
            keys::AGENT_MIGRATION_BANNER,
            "This folder doesn't follow Folio's Docs-as-Code structure yet.",
        )
        .with_message(keys::AGENT_MIGRATION_CTA, "Migrate with Agent")
        .with_message(keys::SETTINGS_CAT_AGENT, "Agent")
        .with_message(keys::SETTINGS_AGENT_PROVIDER, "Provider")
        .with_message(
            keys::SETTINGS_EDITOR_EDIT_PREDICTION,
            "AI edit prediction (Tab to accept)",
        )
        .with_message(
            keys::SETTINGS_EDITOR_EDIT_PREDICTION_PROVIDER,
            "Edit prediction provider",
        )
        .with_message(
            keys::SETTINGS_EDITOR_EDIT_PREDICTION_DELAY,
            "Edit prediction delay",
        )
        .with_message(keys::ONBOARDING_SPLASH_PREPARING, "Preparing your workspace…")
        .with_message(keys::ONBOARDING_WELCOME_TITLE, "Welcome to Folio")
        .with_message(keys::ONBOARDING_WELCOME_SUBTITLE, "Docs-as-Code Setup")
        .with_message(keys::ONBOARDING_SKIP, "Skip setup")
        .with_message(keys::ONBOARDING_STEP_COUNTER, "Step {current} of {total}")
        .with_message(keys::ONBOARDING_BACK, "Back")
        .with_message(keys::ONBOARDING_NEXT, "Next")
        .with_message(keys::ONBOARDING_FINISH, "Finish & Start")
        .with_message(keys::ONBOARDING_STEP1_TITLE, "Language & Theme")
        .with_message(keys::ONBOARDING_STEP1_SUBTITLE, "Choose locale and theme")
        .with_message(keys::ONBOARDING_STEP2_TITLE, "Document Engines")
        .with_message(keys::ONBOARDING_STEP2_SUBTITLE, "Compilation & PDF export")
        .with_message(keys::ONBOARDING_STEP3_TITLE, "ACP Agents & AI")
        .with_message(keys::ONBOARDING_STEP3_SUBTITLE, "ACP registry & prediction")
        .with_message(keys::ONBOARDING_STEP4_TITLE, "Get Started")
        .with_message(keys::ONBOARDING_STEP4_SUBTITLE, "Create or open a project")
        .with_message(keys::ONBOARDING_SECTION_LANGUAGE, "Language")
        .with_message(keys::ONBOARDING_LANG_LABEL, "Interface Language")
        .with_message(
            keys::ONBOARDING_LANG_DESC,
            "Choose the display language for menus, panels, and settings.",
        )
        .with_message(keys::ONBOARDING_SECTION_APPEARANCE, "Appearance & Theme")
        .with_message(keys::ONBOARDING_THEME_MODE_LABEL, "Theme Mode")
        .with_message(
            keys::ONBOARDING_THEME_MODE_DESC,
            "Quickly switch between dark and light mode or pick a theme below.",
        )
        .with_message(keys::ONBOARDING_THEME_DARK, "Dark")
        .with_message(keys::ONBOARDING_THEME_LIGHT, "Light")
        .with_message(
            keys::ONBOARDING_SECTION_THEME_CATALOG,
            "Install New Themes (zed.dev)",
        )
        .with_message(keys::ONBOARDING_SECTION_ENGINES, "Document Engines")
        .with_message(
            keys::ONBOARDING_ENGINES_DESC,
            "Install or manage the engines used to compile PDFs and live previews.",
        )
        .with_message(
            keys::ONBOARDING_SECTION_ASSISTANCE,
            "Editing Assistance & Saving",
        )
        .with_message(keys::ONBOARDING_PRED_LABEL, "Edit Prediction (Tab)")
        .with_message(
            keys::ONBOARDING_PRED_DESC,
            "Inline ghost suggestions while typing (configure provider or Ollama in Settings)",
        )
        .with_message(keys::ONBOARDING_AUTOSAVE_LABEL, "Real-time Auto-save")
        .with_message(
            keys::ONBOARDING_AUTOSAVE_DESC,
            "Keeps disk in sync for PDF Studio and live preview",
        )
        .with_message(keys::ONBOARDING_SECTION_ACP, "Official ACP Agent Registry")
        .with_message(keys::ONBOARDING_TOGGLE_ON, "On")
        .with_message(keys::ONBOARDING_TOGGLE_OFF, "Off")
        .with_message(keys::ONBOARDING_SECTION_READY, "Ready to start")
        .with_message(keys::ONBOARDING_STAT_LANGUAGE, "Language")
        .with_message(keys::ONBOARDING_STAT_THEME, "Theme")
        .with_message(keys::ONBOARDING_STAT_ENGINES, "Engines")
        .with_message(keys::ONBOARDING_STAT_ACP, "ACP Agents")
        .with_message(keys::ONBOARDING_NEW_PROJECT_TITLE, "New Project")
        .with_message(
            keys::ONBOARDING_NEW_PROJECT_DESC,
            "Scaffold an academic paper, thesis, or report with templates and presets.",
        )
        .with_message(keys::ONBOARDING_OPEN_FOLDER_TITLE, "Open Folder")
        .with_message(
            keys::ONBOARDING_OPEN_FOLDER_DESC,
            "Open an existing document folder or Git repository.",
        )
        .with_message(keys::HOME_NAV_PROJECTS, "Projects")
        .with_message(keys::HOME_NAV_STYLES, "Styles")
        .with_message(keys::HOME_NAV_AGENTS, "Agents & Models")
        .with_message(keys::HOME_NAV_WHATS_NEW, "What's New")
        .with_message(keys::HOME_NAV_SETTINGS, "Settings")
        .with_message(keys::HOME_HERO_TITLE, "What are you writing?")
        .with_message(
            keys::HOME_HERO_SUBTITLE,
            "Tell your agent the idea or start from a ready-made format.",
        )
        .with_message(
            keys::HOME_COMPOSER_PLACEHOLDER,
            "Describe the document you need",
        )
        .with_message(keys::HOME_QUICK_OPEN_FOLDER, "Open a folder")
        .with_message(
            keys::HOME_QUICK_OPEN_FOLDER_DESC,
            "Continue a project already on your computer",
        )
        .with_message(keys::HOME_QUICK_NEW_PROJECT, "New custom project")
        .with_message(
            keys::HOME_QUICK_NEW_PROJECT_DESC,
            "Choose style pack, language, and chapter structure",
        )
        .with_message(
            keys::HOME_TYPST_INCLUDED,
            "Folio already includes the Typst engine. No TeX Live, Docker, or Poppler needed.",
        )
        .with_message(keys::HOME_PROJECTS_EMPTY, "No recent projects yet")
}
