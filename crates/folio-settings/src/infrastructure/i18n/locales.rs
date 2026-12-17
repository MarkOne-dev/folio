//! Built-in baseline locale catalogs and well-known semantic keys.

use super::{InMemoryCatalog, LocaleId};

/// Built-in semantic localization keys shared across Folio crates.
pub mod keys {
    use crate::i18n::MessageKey;

    /// Application display name.
    pub const APP_NAME: MessageKey = MessageKey::from_static("app.name");
    /// Diagnostic count summary (pluralized with `count`).
    pub const DIAGNOSTICS_SUMMARY: MessageKey = MessageKey::from_static("diagnostics.summary");
    /// Broken internal link diagnostic message (`target`).
    pub const VALIDATOR_BROKEN_LINK: MessageKey =
        MessageKey::from_static("validator.broken_link.message");
    /// Missing asset diagnostic message (`path`).
    pub const VALIDATOR_MISSING_ASSET: MessageKey =
        MessageKey::from_static("validator.missing_asset.message");
    /// Engine compilation failure message (`engine`, `reason`).
    pub const ENGINE_COMPILE_FAILED: MessageKey =
        MessageKey::from_static("engine.compile_failed.message");
    /// Sidebar section heading for workspace files.
    pub const SHELL_EXPLORER_TITLE: MessageKey = MessageKey::from_static("shell.explorer.title");
    /// Sidebar empty state text when no workspace is open.
    pub const SHELL_EXPLORER_EMPTY: MessageKey = MessageKey::from_static("shell.explorer.empty");
    /// Main empty state headline when no folder is open.
    pub const SHELL_EMPTY_TITLE: MessageKey = MessageKey::from_static("shell.empty.title");
    /// Main empty state supporting description.
    pub const SHELL_EMPTY_DESCRIPTION: MessageKey =
        MessageKey::from_static("shell.empty.description");
    /// Primary action to open a workspace folder.
    pub const SHELL_ACTION_OPEN_FOLDER: MessageKey =
        MessageKey::from_static("shell.action.open_folder");
    /// Tooltip or label for toggling the explorer sidebar.
    pub const SHELL_ACTION_TOGGLE_SIDEBAR: MessageKey =
        MessageKey::from_static("shell.action.toggle_sidebar");
    /// Tooltip or label for switching between light and dark theme.
    pub const SHELL_ACTION_TOGGLE_THEME: MessageKey =
        MessageKey::from_static("shell.action.toggle_theme");
    /// Label indicating dark mode action.
    pub const SHELL_THEME_DARK: MessageKey = MessageKey::from_static("shell.theme.dark");
    /// Label indicating light mode action.
    pub const SHELL_THEME_LIGHT: MessageKey = MessageKey::from_static("shell.theme.light");
    /// Tooltip or label for switching the interface language.
    pub const SHELL_ACTION_SWITCH_LOCALE: MessageKey =
        MessageKey::from_static("shell.action.switch_locale");
    /// Status bar label when no repository branch is active.
    pub const SHELL_STATUS_NO_BRANCH: MessageKey =
        MessageKey::from_static("shell.status.no_branch");
    /// Status bar label when no document is active.
    pub const SHELL_STATUS_READY: MessageKey = MessageKey::from_static("shell.status.ready");
    /// Sidebar message when a workspace has no supported documentation files.
    pub const EXPLORER_NO_DOCUMENTS: MessageKey = MessageKey::from_static("explorer.no_documents");
    /// Tooltip or label for saving the active document.
    pub const EDITOR_ACTION_SAVE: MessageKey = MessageKey::from_static("editor.action.save");
    /// Tooltip for splitting the current editor pane to the right.
    pub const EDITOR_ACTION_SPLIT_RIGHT: MessageKey =
        MessageKey::from_static("editor.action.split_right");
    /// Tooltip for splitting the current editor pane downward.
    pub const EDITOR_ACTION_SPLIT_DOWN: MessageKey =
        MessageKey::from_static("editor.action.split_down");
    /// Tooltip for opening a preview tab for the active document.
    pub const EDITOR_ACTION_OPEN_PREVIEW_TAB: MessageKey =
        MessageKey::from_static("editor.action.open_preview_tab");
    /// Tab label prefix for an independent preview tab (`name`).
    pub const PREVIEW_TAB_TITLE: MessageKey = MessageKey::from_static("preview.tab_title");
    /// Status indicator when active document has unsaved edits.
    pub const EDITOR_UNSAVED: MessageKey = MessageKey::from_static("editor.unsaved");
    /// Status indicator when active document is saved.
    pub const EDITOR_SAVED: MessageKey = MessageKey::from_static("editor.saved");
    /// Placeholder title when a workspace is open but no file tab is active.
    pub const EDITOR_NO_FILE_OPEN: MessageKey = MessageKey::from_static("editor.no_file_open");
    /// Placeholder description guiding the user to pick a file from the explorer.
    pub const EDITOR_SELECT_FILE_HINT: MessageKey =
        MessageKey::from_static("editor.select_file_hint");
    /// Error label when saving a document fails (`reason`).
    pub const EDITOR_SAVE_FAILED: MessageKey = MessageKey::from_static("editor.save_failed");
    /// Header title for the live preview pane.
    pub const PREVIEW_TITLE: MessageKey = MessageKey::from_static("preview.title");
    /// Tooltip for toggling the live preview pane.
    pub const PREVIEW_ACTION_TOGGLE: MessageKey = MessageKey::from_static("preview.action.toggle");
    /// Placeholder shown while the active document compiles.
    pub const PREVIEW_COMPILING: MessageKey = MessageKey::from_static("preview.compiling");
    /// Placeholder shown when no preview pages have been rendered yet.
    pub const PREVIEW_EMPTY: MessageKey = MessageKey::from_static("preview.empty");
    /// Message shown when no preview engine supports the active format.
    pub const PREVIEW_UNSUPPORTED: MessageKey = MessageKey::from_static("preview.unsupported");
    /// Header title for the collapsible diagnostics panel.
    pub const DIAGNOSTICS_TITLE: MessageKey = MessageKey::from_static("diagnostics.title");
    /// Empty state message inside the diagnostics panel.
    pub const DIAGNOSTICS_EMPTY: MessageKey = MessageKey::from_static("diagnostics.empty");
    /// Tooltip for toggling the diagnostics panel.
    pub const DIAGNOSTICS_ACTION_TOGGLE: MessageKey =
        MessageKey::from_static("diagnostics.action.toggle");
    /// Placeholder text inside the command palette search input.
    pub const COMMAND_PALETTE_PLACEHOLDER: MessageKey =
        MessageKey::from_static("command_palette.placeholder");
    /// Tooltip for opening the command palette.
    pub const COMMAND_PALETTE_OPEN: MessageKey = MessageKey::from_static("command_palette.open");
    /// Message shown when a command palette filter matches nothing.
    pub const COMMAND_PALETTE_EMPTY: MessageKey = MessageKey::from_static("command_palette.empty");
    /// Sidebar section heading for Git source control.
    pub const GIT_TITLE: MessageKey = MessageKey::from_static("git.title");
    /// Message shown when a Git repository has no uncommitted changes.
    pub const GIT_CLEAN: MessageKey = MessageKey::from_static("git.clean");
    /// Tooltip for refreshing Git repository status.
    pub const GIT_ACTION_REFRESH: MessageKey = MessageKey::from_static("git.action.refresh");
    /// Tooltip for staging a file.
    pub const GIT_ACTION_STAGE: MessageKey = MessageKey::from_static("git.action.stage");
    /// Tooltip for unstaging a file.
    pub const GIT_ACTION_UNSTAGE: MessageKey = MessageKey::from_static("git.action.unstage");
    /// Button label for committing staged changes.
    pub const GIT_ACTION_COMMIT: MessageKey = MessageKey::from_static("git.action.commit");
    /// Tooltip for switching between Explorer and Source Control sidebar views.
    pub const GIT_ACTION_TOGGLE_VIEW: MessageKey =
        MessageKey::from_static("git.action.toggle_view");
    /// Placeholder for the Git commit message input.
    pub const GIT_COMMIT_PLACEHOLDER: MessageKey =
        MessageKey::from_static("git.commit.placeholder");
    /// Heading for the staged changes section.
    pub const GIT_SECTION_STAGED: MessageKey = MessageKey::from_static("git.section.staged");
    /// Heading for the unstaged changes section.
    pub const GIT_SECTION_CHANGES: MessageKey = MessageKey::from_static("git.section.changes");
    /// Message shown when no diff is available for the selected file.
    pub const GIT_DIFF_EMPTY: MessageKey = MessageKey::from_static("git.diff.empty");
    /// Settings view title and tooltip.
    pub const SETTINGS_TITLE: MessageKey = MessageKey::from_static("settings.title");
    /// Settings category: General.
    pub const SETTINGS_CAT_GENERAL: MessageKey = MessageKey::from_static("settings.cat.general");
    /// Settings category: Editor.
    pub const SETTINGS_CAT_EDITOR: MessageKey = MessageKey::from_static("settings.cat.editor");
    /// Settings category: Preview.
    pub const SETTINGS_CAT_PREVIEW: MessageKey = MessageKey::from_static("settings.cat.preview");
    /// Settings category: Analyzer.
    pub const SETTINGS_CAT_ANALYZER: MessageKey = MessageKey::from_static("settings.cat.analyzer");
    /// Settings category: Git.
    pub const SETTINGS_CAT_GIT: MessageKey = MessageKey::from_static("settings.cat.git");
    /// Setting label: soft wrap.
    pub const SETTINGS_EDITOR_SOFT_WRAP: MessageKey =
        MessageKey::from_static("settings.editor.soft_wrap");
    /// Setting label: auto save.
    pub const SETTINGS_EDITOR_AUTO_SAVE: MessageKey =
        MessageKey::from_static("settings.editor.auto_save");
    /// Setting option: auto save off.
    pub const SETTINGS_EDITOR_AUTO_SAVE_OFF: MessageKey =
        MessageKey::from_static("settings.editor.auto_save.off");
    /// Setting option: auto save after delay.
    pub const SETTINGS_EDITOR_AUTO_SAVE_AFTER_DELAY: MessageKey =
        MessageKey::from_static("settings.editor.auto_save.after_delay");
    /// Setting option: auto save on focus change.
    pub const SETTINGS_EDITOR_AUTO_SAVE_ON_FOCUS_CHANGE: MessageKey =
        MessageKey::from_static("settings.editor.auto_save.on_focus_change");
    /// Setting option: auto save on window change.
    pub const SETTINGS_EDITOR_AUTO_SAVE_ON_WINDOW_CHANGE: MessageKey =
        MessageKey::from_static("settings.editor.auto_save.on_window_change");
    /// Setting label: auto save delay.
    pub const SETTINGS_EDITOR_AUTO_SAVE_DELAY: MessageKey =
        MessageKey::from_static("settings.editor.auto_save_delay");
    /// Setting label: preview open by default.
    pub const SETTINGS_PREVIEW_OPEN_DEFAULT: MessageKey =
        MessageKey::from_static("settings.preview.open_default");
    /// Setting label: preview auto compile.
    pub const SETTINGS_PREVIEW_AUTO_COMPILE: MessageKey =
        MessageKey::from_static("settings.preview.auto_compile");
    /// Setting label: analyzer broken link rule.
    pub const SETTINGS_ANALYZER_BROKEN_LINK: MessageKey =
        MessageKey::from_static("settings.analyzer.broken_link");
    /// Setting label: analyzer missing asset rule.
    pub const SETTINGS_ANALYZER_MISSING_ASSET: MessageKey =
        MessageKey::from_static("settings.analyzer.missing_asset");
    /// Setting label: git badges in file tree.
    pub const SETTINGS_GIT_TREE_BADGES: MessageKey =
        MessageKey::from_static("settings.git.tree_badges");
    /// Setting label: git auto refresh on save.
    pub const SETTINGS_GIT_AUTO_REFRESH: MessageKey =
        MessageKey::from_static("settings.git.auto_refresh");
    /// Settings category label: Terminal.
    pub const SETTINGS_CAT_TERMINAL: MessageKey = MessageKey::from_static("settings.cat.terminal");
    /// Setting label: preview synchronized scroll.
    pub const SETTINGS_PREVIEW_SYNC_SCROLL: MessageKey =
        MessageKey::from_static("settings.preview.sync_scroll");
    /// Setting label: render raw `{=typst}` blocks inside Markdown.
    pub const SETTINGS_PREVIEW_TYPST_BLOCKS: MessageKey =
        MessageKey::from_static("settings.preview.typst_blocks");
    /// Setting label: render raw `{=html}` blocks inside Markdown.
    pub const SETTINGS_PREVIEW_HTML_BLOCKS: MessageKey =
        MessageKey::from_static("settings.preview.html_blocks");
    /// Setting label: download remote images in Markdown preview.
    pub const SETTINGS_PREVIEW_REMOTE_IMAGES: MessageKey =
        MessageKey::from_static("settings.preview.remote_images");
    /// Setting label: strip Pandoc image attributes in Markdown preview.
    pub const SETTINGS_PREVIEW_STRIP_PANDOC_ATTRS: MessageKey =
        MessageKey::from_static("settings.preview.strip_pandoc_attrs");
    /// Setting label: preview placement mode (follow focus vs independent tabs).
    pub const SETTINGS_PREVIEW_MODE: MessageKey = MessageKey::from_static("settings.preview.mode");
    /// Setting option: preview follows the focused pane.
    pub const SETTINGS_PREVIEW_MODE_FOLLOW_FOCUS: MessageKey =
        MessageKey::from_static("settings.preview.mode_follow_focus");
    /// Setting option: preview opens as independent draggable tabs.
    pub const SETTINGS_PREVIEW_MODE_INDEPENDENT_TABS: MessageKey =
        MessageKey::from_static("settings.preview.mode_independent_tabs");
    /// Setting label: preview debounce interval in milliseconds.
    pub const SETTINGS_PREVIEW_DEBOUNCE: MessageKey =
        MessageKey::from_static("settings.preview.debounce");
    /// Setting label: analyzer format mismatch rule.
    pub const SETTINGS_ANALYZER_FORMAT_MISMATCH: MessageKey =
        MessageKey::from_static("settings.analyzer.format_mismatch");
    /// Setting label: analyzer unclosed block rule.
    pub const SETTINGS_ANALYZER_UNCLOSED_BLOCK: MessageKey =
        MessageKey::from_static("settings.analyzer.unclosed_block");
    /// Setting label: analyzer non-portable path rule.
    pub const SETTINGS_ANALYZER_NON_PORTABLE_PATH: MessageKey =
        MessageKey::from_static("settings.analyzer.non_portable_path");
    /// Setting label: fetch remote Git author avatars.
    pub const SETTINGS_GIT_REMOTE_AVATARS: MessageKey =
        MessageKey::from_static("settings.git.remote_avatars");
    /// Setting label: default Git diff layout mode.
    pub const SETTINGS_GIT_DEFAULT_DIFF_MODE: MessageKey =
        MessageKey::from_static("settings.git.default_diff_mode");
    /// Setting label: large diff auto-parse threshold in KB.
    pub const SETTINGS_GIT_LARGE_PATCH_LIMIT: MessageKey =
        MessageKey::from_static("settings.git.large_patch_limit");
    /// Setting label: terminal max output lines per command.
    pub const SETTINGS_TERMINAL_MAX_LINES: MessageKey =
        MessageKey::from_static("settings.terminal.max_lines");
    /// Setting label: terminal max history entries.
    pub const SETTINGS_TERMINAL_MAX_ENTRIES: MessageKey =
        MessageKey::from_static("settings.terminal.max_entries");
    /// App menu item: open global TOML settings file.
    pub const MENU_OPEN_SETTINGS_FILE: MessageKey =
        MessageKey::from_static("menu.open_settings_file");
    /// App menu item: quit the application.
    pub const MENU_QUIT: MessageKey = MessageKey::from_static("menu.quit");
    /// Action / modal title: create a new Docs-as-Code project.
    pub const PROJECT_NEW_TITLE: MessageKey = MessageKey::from_static("project.new.title");
    /// Field label: project folder name.
    pub const PROJECT_NEW_NAME: MessageKey = MessageKey::from_static("project.new.name");
    /// Placeholder inside the project name input.
    pub const PROJECT_NEW_NAME_PLACEHOLDER: MessageKey =
        MessageKey::from_static("project.new.name_placeholder");
    /// Field label: destination parent directory.
    pub const PROJECT_NEW_LOCATION: MessageKey = MessageKey::from_static("project.new.location");
    /// Button label: browse for destination directory.
    pub const PROJECT_NEW_BROWSE: MessageKey = MessageKey::from_static("project.new.browse");
    /// Section label: template cards grid.
    pub const PROJECT_NEW_TEMPLATE: MessageKey = MessageKey::from_static("project.new.template");
    /// Section label: live preview tree box.
    pub const PROJECT_NEW_PREVIEW: MessageKey = MessageKey::from_static("project.new.preview");
    /// Switch label: run `git init` in the new project.
    pub const PROJECT_NEW_INIT_GIT: MessageKey = MessageKey::from_static("project.new.init_git");
    /// Primary submit button: create the project.
    pub const PROJECT_NEW_CREATE: MessageKey = MessageKey::from_static("project.new.create");
    /// Cancel button inside the New Project modal.
    pub const PROJECT_NEW_CANCEL: MessageKey = MessageKey::from_static("project.new.cancel");
    /// Source control tab label: Changes.
    pub const GIT_TAB_CHANGES: MessageKey = MessageKey::from_static("git.tab.changes");
    /// Source control tab label: Commit History (commits only).
    pub const GIT_TAB_HISTORY: MessageKey = MessageKey::from_static("git.tab.history");
    /// Source control tab label: Branch Graph / Tree.
    pub const GIT_TAB_GRAPH: MessageKey = MessageKey::from_static("git.tab.graph");
    /// Empty state shown when the repository has no commits yet.
    pub const GIT_HISTORY_EMPTY: MessageKey = MessageKey::from_static("git.history.empty");
    /// Label above the changed files list inside Commit Detail.
    pub const GIT_COMMIT_FILES: MessageKey = MessageKey::from_static("git.commit.files");
    /// Button label showing all changed files in a commit diff.
    pub const GIT_COMMIT_ALL_FILES: MessageKey = MessageKey::from_static("git.commit.all_files");
    /// Tooltip for copying the full commit hash.
    pub const GIT_COMMIT_COPY_HASH: MessageKey = MessageKey::from_static("git.commit.copy_hash");
    /// Diff viewer mode toggle label: Unified.
    pub const GIT_DIFF_MODE_UNIFIED: MessageKey = MessageKey::from_static("git.diff.mode.unified");
    /// Diff viewer mode toggle label: Split.
    pub const GIT_DIFF_MODE_SPLIT: MessageKey = MessageKey::from_static("git.diff.mode.split");
    /// Status message while a commit diff is loading in the background.
    pub const GIT_DIFF_LOADING: MessageKey = MessageKey::from_static("git.diff.loading");
    /// Warning shown when a patch exceeds the auto-parse size limit.
    pub const GIT_DIFF_LARGE_WARNING: MessageKey =
        MessageKey::from_static("git.diff.large_warning");
    /// Button label allowing the user to load a skipped large diff.
    pub const GIT_DIFF_LOAD_ANYWAY: MessageKey = MessageKey::from_static("git.diff.load_anyway");
    /// Integrated terminal panel title.
    pub const TERMINAL_TITLE: MessageKey = MessageKey::from_static("terminal.title");
    /// Placeholder inside the terminal command input.
    pub const TERMINAL_PLACEHOLDER: MessageKey = MessageKey::from_static("terminal.placeholder");
    /// Action tooltip to toggle the integrated terminal panel.
    pub const TERMINAL_ACTION_TOGGLE: MessageKey =
        MessageKey::from_static("terminal.action.toggle");
    /// Action tooltip to clear terminal output.
    pub const TERMINAL_ACTION_CLEAR: MessageKey = MessageKey::from_static("terminal.action.clear");
    /// Action tooltip to stop a running command.
    pub const TERMINAL_ACTION_STOP: MessageKey = MessageKey::from_static("terminal.action.stop");
    /// Empty state hint when no commands have been run yet.
    pub const TERMINAL_EMPTY: MessageKey = MessageKey::from_static("terminal.empty");
    /// Status label while a command is executing.
    pub const TERMINAL_RUNNING: MessageKey = MessageKey::from_static("terminal.running");
    /// Diagnostic warning when Typst directives appear raw inside a Markdown file.
    pub const VALIDATOR_TYPST_IN_MARKDOWN: MessageKey =
        MessageKey::from_static("validator.typst_in_markdown");
    /// Diagnostic warning when Markdown syntax appears inside a Typst file.
    pub const VALIDATOR_MARKDOWN_IN_TYPST: MessageKey =
        MessageKey::from_static("validator.markdown_in_typst");
    /// Diagnostic warning when a raw fence or centered HTML block is unclosed.
    pub const VALIDATOR_UNCLOSED_BLOCK: MessageKey =
        MessageKey::from_static("validator.unclosed_block");
    /// Diagnostic warning when a path uses non-portable backslashes.
    pub const VALIDATOR_NON_PORTABLE_PATH: MessageKey =
        MessageKey::from_static("validator.non_portable_path");
    /// Placeholder inside the branch switcher search input.
    pub const GIT_BRANCH_PLACEHOLDER: MessageKey =
        MessageKey::from_static("git.branch.placeholder");
    /// Action label to create and switch to a new branch (`name`).
    pub const GIT_BRANCH_CREATE: MessageKey = MessageKey::from_static("git.branch.create");
    /// Empty state when no local branches match the filter.
    pub const GIT_BRANCH_EMPTY: MessageKey = MessageKey::from_static("git.branch.empty");
    /// Tooltip for the clickable branch indicator in the status bar.
    pub const GIT_BRANCH_SWITCH: MessageKey = MessageKey::from_static("git.branch.switch");
    /// Sidebar heading for project-wide text search.
    pub const SEARCH_TITLE: MessageKey = MessageKey::from_static("search.title");
    /// Placeholder inside the project search input.
    pub const SEARCH_PLACEHOLDER: MessageKey = MessageKey::from_static("search.placeholder");
    /// Prompt shown before the user enters a search query.
    pub const SEARCH_EMPTY: MessageKey = MessageKey::from_static("search.empty");
    /// Message shown when a search query matches no lines.
    pub const SEARCH_NO_RESULTS: MessageKey = MessageKey::from_static("search.no_results");
    /// Placeholder inside the compact in-file find bar.
    pub const EDITOR_FIND_PLACEHOLDER: MessageKey =
        MessageKey::from_static("editor.find.placeholder");
    /// Tooltip for opening the in-file find bar in the editor header.
    pub const EDITOR_FIND_TOOLTIP: MessageKey = MessageKey::from_static("editor.find.tooltip");
    /// Label describing unstaged working-tree diff header.
    pub const GIT_DIFF_WORKING_TREE: MessageKey = MessageKey::from_static("git.diff.working_tree");
    /// Label describing staged index diff header.
    pub const GIT_DIFF_STAGED: MessageKey = MessageKey::from_static("git.diff.staged");
    /// Title for the PDF Studio / multi-file PDF export view.
    pub const PDF_STUDIO_TITLE: MessageKey = MessageKey::from_static("pdf.studio.title");
    /// Action label to open PDF Studio from menus or command palette.
    pub const PDF_ACTION_OPEN: MessageKey = MessageKey::from_static("pdf.action.open");
    /// Button label to export the compiled PDF file.
    pub const PDF_ACTION_EXPORT: MessageKey = MessageKey::from_static("pdf.action.export");
    /// Section heading for ordered input files.
    pub const PDF_FILES_HEADING: MessageKey = MessageKey::from_static("pdf.files.heading");
    /// Section heading for paper and layout options.
    pub const PDF_LAYOUT_HEADING: MessageKey = MessageKey::from_static("pdf.layout.heading");
    /// Option label: paper size.
    pub const PDF_OPTION_PAPER: MessageKey = MessageKey::from_static("pdf.option.paper");
    /// Option label: page orientation.
    pub const PDF_OPTION_ORIENTATION: MessageKey =
        MessageKey::from_static("pdf.option.orientation");
    /// Option label: page margins.
    pub const PDF_OPTION_MARGINS: MessageKey = MessageKey::from_static("pdf.option.margins");
    /// Option label: page break between files.
    pub const PDF_OPTION_PAGE_BREAK: MessageKey = MessageKey::from_static("pdf.option.page_break");
    /// Option label: footer page numbers.
    pub const PDF_OPTION_PAGE_NUMBERS: MessageKey =
        MessageKey::from_static("pdf.option.page_numbers");
    /// Option label: automatic table of contents.
    pub const PDF_OPTION_TOC: MessageKey = MessageKey::from_static("pdf.option.toc");
    /// Empty state when no files are selected for PDF export.
    pub const PDF_EMPTY_SELECTION: MessageKey = MessageKey::from_static("pdf.empty_selection");
    /// Page counter label (`current` / `total`).
    pub const PDF_PAGE_COUNTER: MessageKey = MessageKey::from_static("pdf.page_counter");
    /// Status message after successful PDF export (`path`).
    pub const PDF_EXPORT_SUCCESS: MessageKey = MessageKey::from_static("pdf.export_success");
    /// Option label: font family.
    pub const PDF_OPTION_FONT_FAMILY: MessageKey =
        MessageKey::from_static("pdf.option.font_family");
    /// Option label: font size.
    pub const PDF_OPTION_FONT_SIZE: MessageKey = MessageKey::from_static("pdf.option.font_size");
    /// Setting label: live preview font family.
    pub const SETTINGS_PREVIEW_FONT_FAMILY: MessageKey =
        MessageKey::from_static("settings.preview.font_family");
    /// Setting label: live preview font size.
    pub const SETTINGS_PREVIEW_FONT_SIZE: MessageKey =
        MessageKey::from_static("settings.preview.font_size");
    /// Font option label for using the default font.
    pub const FONT_DEFAULT_OPTION: MessageKey = MessageKey::from_static("font.default_option");
    /// Label for the active PDF engine selector.
    pub const PDF_ENGINE_LABEL: MessageKey = MessageKey::from_static("pdf.engine.label");
    /// Guidance shown when workspace has no `.typ` files for Typst PDF compilation.
    pub const PDF_NO_TYPST_FILES: MessageKey = MessageKey::from_static("pdf.no_typst_files");
    /// Action button to scaffold a starter `main.typ` file.
    pub const PDF_ACTION_CREATE_MAIN_TYP: MessageKey =
        MessageKey::from_static("pdf.action.create_main_typ");
    /// Collapsible section title: Page setup.
    pub const PDF_SECTION_PAGE: MessageKey = MessageKey::from_static("pdf.section.page");
    /// Collapsible section title: Typography.
    pub const PDF_SECTION_TYPOGRAPHY: MessageKey =
        MessageKey::from_static("pdf.section.typography");
    /// Collapsible section title: Colors.
    pub const PDF_SECTION_COLORS: MessageKey = MessageKey::from_static("pdf.section.colors");
    /// Collapsible section title: Design & blocks.
    pub const PDF_SECTION_DESIGN: MessageKey = MessageKey::from_static("pdf.section.design");
    /// Option label: paragraph line leading.
    pub const PDF_OPTION_LEADING: MessageKey = MessageKey::from_static("pdf.option.leading");
    /// Option label: justify paragraphs.
    pub const PDF_OPTION_JUSTIFY: MessageKey = MessageKey::from_static("pdf.option.justify");
    /// Option label: accent color.
    pub const PDF_OPTION_ACCENT_COLOR: MessageKey =
        MessageKey::from_static("pdf.option.accent_color");
    /// Option label: body text color.
    pub const PDF_OPTION_TEXT_COLOR: MessageKey = MessageKey::from_static("pdf.option.text_color");
    /// Option label: heading visual preset.
    pub const PDF_OPTION_HEADING_STYLE: MessageKey =
        MessageKey::from_static("pdf.option.heading_style");
    /// Option label: callout/box visual preset.
    pub const PDF_OPTION_CALLOUT_STYLE: MessageKey =
        MessageKey::from_static("pdf.option.callout_style");
    /// Option label: running header.
    pub const PDF_OPTION_HEADER: MessageKey = MessageKey::from_static("pdf.option.header");
    /// Color popover section: Swatches.
    pub const PDF_COLOR_SWATCHES: MessageKey = MessageKey::from_static("pdf.color.swatches");
    /// Agent panel title.
    pub const AGENT_PANEL_TITLE: MessageKey = MessageKey::from_static("agent.panel.title");
    /// Agent new thread button.
    pub const AGENT_NEW_THREAD: MessageKey = MessageKey::from_static("agent.new_thread");
    /// Agent prompt placeholder.
    pub const AGENT_PROMPT_PLACEHOLDER: MessageKey =
        MessageKey::from_static("agent.prompt.placeholder");
    /// Agent send button.
    pub const AGENT_SEND: MessageKey = MessageKey::from_static("agent.send");
    /// Agent restore checkpoint button.
    pub const AGENT_RESTORE_CHECKPOINT: MessageKey =
        MessageKey::from_static("agent.restore_checkpoint");
    /// Non-compliant project banner message.
    pub const AGENT_MIGRATION_BANNER: MessageKey =
        MessageKey::from_static("agent.migration.banner");
    /// Non-compliant project banner CTA button.
    pub const AGENT_MIGRATION_CTA: MessageKey = MessageKey::from_static("agent.migration.cta");
    /// Settings category: Agent.
    pub const SETTINGS_CAT_AGENT: MessageKey = MessageKey::from_static("settings.cat.agent");
    /// Settings label: Agent provider.
    pub const SETTINGS_AGENT_PROVIDER: MessageKey =
        MessageKey::from_static("settings.agent.provider");
}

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
}

/// Returns the baseline Spanish (`es`) catalog.
// Static locale catalog table; kept flat for readability.
#[expect(clippy::too_many_lines)]
#[must_use]
pub fn spanish() -> InMemoryCatalog {
    InMemoryCatalog::new(LocaleId::from_static("es"))
        .with_message(keys::APP_NAME, "Folio")
        .with_plural(
            keys::DIAGNOSTICS_SUMMARY,
            "Se encontró {count} problema",
            "Se encontraron {count} problemas",
        )
        .with_message(
            keys::VALIDATOR_BROKEN_LINK,
            "Enlace interno roto hacia '{target}'",
        )
        .with_message(
            keys::VALIDATOR_MISSING_ASSET,
            "No se encontró el recurso referenciado '{path}'",
        )
        .with_message(
            keys::ENGINE_COMPILE_FAILED,
            "Error al compilar con {engine}: {reason}",
        )
        .with_message(keys::SHELL_EXPLORER_TITLE, "Explorador")
        .with_message(keys::SHELL_EXPLORER_EMPTY, "Ninguna carpeta abierta")
        .with_message(keys::SHELL_EMPTY_TITLE, "Abre un espacio de documentación")
        .with_message(
            keys::SHELL_EMPTY_DESCRIPTION,
            "Redacta, estructura, valida y versiona documentación técnica con rigor de código.",
        )
        .with_message(keys::SHELL_ACTION_OPEN_FOLDER, "Abrir carpeta…")
        .with_message(
            keys::SHELL_ACTION_TOGGLE_SIDEBAR,
            "Mostrar u ocultar barra lateral",
        )
        .with_message(keys::SHELL_ACTION_TOGGLE_THEME, "Cambiar tema")
        .with_message(keys::SHELL_THEME_DARK, "Oscuro")
        .with_message(keys::SHELL_THEME_LIGHT, "Claro")
        .with_message(keys::SHELL_ACTION_SWITCH_LOCALE, "Idioma")
        .with_message(keys::SHELL_STATUS_NO_BRANCH, "Sin repositorio")
        .with_message(keys::SHELL_STATUS_READY, "Listo")
        .with_message(
            keys::EXPLORER_NO_DOCUMENTS,
            "No se encontraron documentos compatibles",
        )
        .with_message(keys::EDITOR_ACTION_SAVE, "Guardar")
        .with_message(keys::EDITOR_ACTION_SPLIT_RIGHT, "Dividir a la derecha")
        .with_message(keys::EDITOR_ACTION_SPLIT_DOWN, "Dividir abajo")
        .with_message(
            keys::EDITOR_ACTION_OPEN_PREVIEW_TAB,
            "Abrir pestaña de vista previa",
        )
        .with_message(keys::PREVIEW_TAB_TITLE, "Vista previa: {name}")
        .with_message(keys::EDITOR_UNSAVED, "Sin guardar")
        .with_message(keys::EDITOR_SAVED, "Guardado")
        .with_message(
            keys::EDITOR_NO_FILE_OPEN,
            "Selecciona un documento para editar",
        )
        .with_message(
            keys::EDITOR_SELECT_FILE_HINT,
            "Elige un archivo en la barra lateral Explorador para abrirlo aquí.",
        )
        .with_message(
            keys::EDITOR_SAVE_FAILED,
            "No se pudo guardar el archivo: {reason}",
        )
        .with_message(keys::PREVIEW_TITLE, "Vista previa")
        .with_message(
            keys::PREVIEW_ACTION_TOGGLE,
            "Mostrar u ocultar vista previa",
        )
        .with_message(keys::PREVIEW_COMPILING, "Compilando…")
        .with_message(keys::PREVIEW_EMPTY, "Sin vista previa disponible")
        .with_message(
            keys::PREVIEW_UNSUPPORTED,
            "La vista previa aún no está disponible para este formato.",
        )
        .with_message(keys::DIAGNOSTICS_TITLE, "Diagnósticos")
        .with_message(keys::DIAGNOSTICS_EMPTY, "No se detectaron problemas")
        .with_message(
            keys::DIAGNOSTICS_ACTION_TOGGLE,
            "Mostrar u ocultar diagnósticos",
        )
        .with_message(keys::COMMAND_PALETTE_PLACEHOLDER, "Escribe un comando…")
        .with_message(keys::COMMAND_PALETTE_OPEN, "Comandos")
        .with_message(keys::COMMAND_PALETTE_EMPTY, "No hay comandos que coincidan")
        .with_message(keys::GIT_TITLE, "Control de código")
        .with_message(keys::GIT_CLEAN, "Árbol de trabajo limpio")
        .with_message(keys::GIT_ACTION_REFRESH, "Actualizar estado")
        .with_message(keys::GIT_ACTION_STAGE, "Preparar archivo")
        .with_message(keys::GIT_ACTION_UNSTAGE, "Quitar de preparados")
        .with_message(keys::GIT_ACTION_COMMIT, "Confirmar")
        .with_message(
            keys::GIT_ACTION_TOGGLE_VIEW,
            "Mostrar u ocultar control de código",
        )
        .with_message(keys::GIT_COMMIT_PLACEHOLDER, "Mensaje de commit…")
        .with_message(keys::GIT_SECTION_STAGED, "Preparados")
        .with_message(keys::GIT_SECTION_CHANGES, "Cambios")
        .with_message(keys::GIT_DIFF_EMPTY, "Sin vista previa de diferencias")
        .with_message(keys::SETTINGS_TITLE, "Ajustes")
        .with_message(keys::SETTINGS_CAT_GENERAL, "General")
        .with_message(keys::SETTINGS_CAT_EDITOR, "Editor")
        .with_message(keys::SETTINGS_CAT_PREVIEW, "Vista previa")
        .with_message(keys::SETTINGS_CAT_ANALYZER, "Analizador")
        .with_message(keys::SETTINGS_CAT_GIT, "Git")
        .with_message(keys::SETTINGS_EDITOR_SOFT_WRAP, "Ajustar líneas largas")
        .with_message(keys::SETTINGS_EDITOR_AUTO_SAVE, "Autoguardado")
        .with_message(keys::SETTINGS_EDITOR_AUTO_SAVE_OFF, "Desactivado")
        .with_message(
            keys::SETTINGS_EDITOR_AUTO_SAVE_AFTER_DELAY,
            "Tras una pausa",
        )
        .with_message(
            keys::SETTINGS_EDITOR_AUTO_SAVE_ON_FOCUS_CHANGE,
            "Al cambiar de pestaña",
        )
        .with_message(
            keys::SETTINGS_EDITOR_AUTO_SAVE_ON_WINDOW_CHANGE,
            "Al cambiar de ventana",
        )
        .with_message(
            keys::SETTINGS_EDITOR_AUTO_SAVE_DELAY,
            "Retardo de autoguardado",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_OPEN_DEFAULT,
            "Mostrar vista previa dividida por defecto",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_AUTO_COMPILE,
            "Compilar automáticamente al editar",
        )
        .with_message(keys::SETTINGS_ANALYZER_BROKEN_LINK, "Validar enlaces rotos")
        .with_message(
            keys::SETTINGS_ANALYZER_MISSING_ASSET,
            "Validar recursos faltantes",
        )
        .with_message(
            keys::SETTINGS_GIT_TREE_BADGES,
            "Mostrar badges de Git en el Explorador",
        )
        .with_message(
            keys::SETTINGS_GIT_AUTO_REFRESH,
            "Actualizar estado Git al guardar",
        )
        .with_message(keys::SETTINGS_CAT_TERMINAL, "Terminal")
        .with_message(
            keys::SETTINGS_PREVIEW_SYNC_SCROLL,
            "Sincronizar scroll entre editor y preview",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_TYPST_BLOCKS,
            "Renderizar bloques {=typst} en Markdown",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_HTML_BLOCKS,
            "Renderizar bloques {=html} en Markdown",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_REMOTE_IMAGES,
            "Descargar imágenes remotas en Markdown",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_STRIP_PANDOC_ATTRS,
            "Ocultar atributos Pandoc ({width=...})",
        )
        .with_message(keys::SETTINGS_PREVIEW_MODE, "Modo de vista previa")
        .with_message(
            keys::SETTINGS_PREVIEW_MODE_FOLLOW_FOCUS,
            "Seguir al panel activo",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_MODE_INDEPENDENT_TABS,
            "Pestañas independientes",
        )
        .with_message(keys::SETTINGS_PREVIEW_DEBOUNCE, "Retraso de compilación")
        .with_message(
            keys::SETTINGS_ANALYZER_FORMAT_MISMATCH,
            "Avisar sobre sintaxis mezclada Markdown/Typst",
        )
        .with_message(
            keys::SETTINGS_ANALYZER_UNCLOSED_BLOCK,
            "Avisar sobre bloques o divs sin cerrar",
        )
        .with_message(
            keys::SETTINGS_ANALYZER_NON_PORTABLE_PATH,
            "Avisar sobre rutas con '\\' no portables",
        )
        .with_message(
            keys::SETTINGS_GIT_REMOTE_AVATARS,
            "Descargar avatares remotos (GitHub/Gravatar)",
        )
        .with_message(
            keys::SETTINGS_GIT_DEFAULT_DIFF_MODE,
            "Diseño de diff por defecto",
        )
        .with_message(
            keys::SETTINGS_GIT_LARGE_PATCH_LIMIT,
            "Límite automático para diffs grandes",
        )
        .with_message(
            keys::SETTINGS_TERMINAL_MAX_LINES,
            "Máx. líneas de salida por comando",
        )
        .with_message(
            keys::SETTINGS_TERMINAL_MAX_ENTRIES,
            "Máx. entradas en historial",
        )
        .with_message(keys::MENU_OPEN_SETTINGS_FILE, "Abrir settings.toml")
        .with_message(keys::MENU_QUIT, "Salir de Folio")
        .with_message(keys::PROJECT_NEW_TITLE, "Nuevo proyecto")
        .with_message(keys::PROJECT_NEW_NAME, "Nombre del proyecto")
        .with_message(keys::PROJECT_NEW_NAME_PLACEHOLDER, "mi-proyecto-docs")
        .with_message(keys::PROJECT_NEW_LOCATION, "Ubicación")
        .with_message(keys::PROJECT_NEW_BROWSE, "Examinar…")
        .with_message(keys::PROJECT_NEW_TEMPLATE, "Plantilla")
        .with_message(keys::PROJECT_NEW_PREVIEW, "Vista previa de estructura")
        .with_message(keys::PROJECT_NEW_INIT_GIT, "Inicializar repositorio Git")
        .with_message(keys::PROJECT_NEW_CREATE, "Crear proyecto")
        .with_message(keys::PROJECT_NEW_CANCEL, "Cancelar")
        .with_message(keys::GIT_TAB_CHANGES, "Cambios")
        .with_message(keys::GIT_TAB_HISTORY, "Historial")
        .with_message(keys::GIT_TAB_GRAPH, "Árbol")
        .with_message(keys::GIT_HISTORY_EMPTY, "Aún no hay commits")
        .with_message(keys::GIT_COMMIT_FILES, "Archivos modificados")
        .with_message(keys::GIT_COMMIT_ALL_FILES, "Todos")
        .with_message(keys::GIT_COMMIT_COPY_HASH, "Copiar hash completo")
        .with_message(keys::GIT_DIFF_MODE_UNIFIED, "Unificado")
        .with_message(keys::GIT_DIFF_MODE_SPLIT, "Dividido")
        .with_message(keys::GIT_DIFF_LOADING, "Cargando diff…")
        .with_message(
            keys::GIT_DIFF_LARGE_WARNING,
            "Diff grande ({size}) — omitido por rendimiento",
        )
        .with_message(keys::GIT_DIFF_LOAD_ANYWAY, "Cargar diff")
        .with_message(keys::TERMINAL_TITLE, "Terminal")
        .with_message(keys::TERMINAL_PLACEHOLDER, "Ejecuta un comando…")
        .with_message(keys::TERMINAL_ACTION_TOGGLE, "Mostrar/ocultar terminal")
        .with_message(keys::TERMINAL_ACTION_CLEAR, "Limpiar terminal")
        .with_message(keys::TERMINAL_ACTION_STOP, "Detener comando")
        .with_message(
            keys::TERMINAL_EMPTY,
            "Escribe un comando abajo y pulsa Enter.",
        )
        .with_message(keys::TERMINAL_RUNNING, "Ejecutando…")
        .with_message(
            keys::VALIDATOR_TYPST_IN_MARKDOWN,
            "Directiva Typst suelta en Markdown; usa .typ o envuélvela en ```{=typst}",
        )
        .with_message(
            keys::VALIDATOR_MARKDOWN_IN_TYPST,
            "Sintaxis Markdown en archivo .typ; usa sintaxis nativa de Typst",
        )
        .with_message(
            keys::VALIDATOR_UNCLOSED_BLOCK,
            "Bloque '{block}' sin cerrar",
        )
        .with_message(
            keys::VALIDATOR_NON_PORTABLE_PATH,
            "Barra invertida no portable en '{path}'; usa '/'",
        )
        .with_message(keys::GIT_BRANCH_PLACEHOLDER, "Cambiar o crear rama…")
        .with_message(keys::GIT_BRANCH_CREATE, "Crear rama '{name}'")
        .with_message(keys::GIT_BRANCH_EMPTY, "No hay ramas que coincidan")
        .with_message(keys::GIT_BRANCH_SWITCH, "Cambiar de rama")
        .with_message(keys::SEARCH_TITLE, "Buscar")
        .with_message(keys::SEARCH_PLACEHOLDER, "Buscar en los archivos…")
        .with_message(keys::SEARCH_EMPTY, "Escribe para buscar en el proyecto")
        .with_message(keys::SEARCH_NO_RESULTS, "Sin coincidencias")
        .with_message(keys::EDITOR_FIND_PLACEHOLDER, "Buscar en el archivo…")
        .with_message(keys::EDITOR_FIND_TOOLTIP, "Buscar en el archivo")
        .with_message(
            keys::GIT_DIFF_WORKING_TREE,
            "Cambios en el árbol de trabajo",
        )
        .with_message(keys::GIT_DIFF_STAGED, "Cambios preparados")
        .with_message(keys::PDF_STUDIO_TITLE, "Estudio PDF")
        .with_message(keys::PDF_ACTION_OPEN, "Exportar PDF…")
        .with_message(keys::PDF_ACTION_EXPORT, "Exportar PDF…")
        .with_message(keys::PDF_FILES_HEADING, "Orden de documentos")
        .with_message(keys::PDF_LAYOUT_HEADING, "Diseño de página")
        .with_message(keys::PDF_OPTION_PAPER, "Tamaño de hoja")
        .with_message(keys::PDF_OPTION_ORIENTATION, "Orientación")
        .with_message(keys::PDF_OPTION_MARGINS, "Márgenes")
        .with_message(
            keys::PDF_OPTION_PAGE_BREAK,
            "Salto de página entre archivos",
        )
        .with_message(keys::PDF_OPTION_PAGE_NUMBERS, "Numeración de páginas")
        .with_message(keys::PDF_OPTION_TOC, "Tabla de contenido")
        .with_message(
            keys::PDF_EMPTY_SELECTION,
            "Selecciona al menos un documento a la izquierda para previsualizar las hojas.",
        )
        .with_message(keys::PDF_PAGE_COUNTER, "Página {current} de {total}")
        .with_message(keys::PDF_EXPORT_SUCCESS, "PDF exportado en {path}")
        .with_message(keys::PDF_OPTION_FONT_FAMILY, "Fuente")
        .with_message(keys::PDF_OPTION_FONT_SIZE, "Tamaño de letra")
        .with_message(
            keys::SETTINGS_PREVIEW_FONT_FAMILY,
            "Fuente del renderizador",
        )
        .with_message(keys::SETTINGS_PREVIEW_FONT_SIZE, "Tamaño del renderizador")
        .with_message(keys::FONT_DEFAULT_OPTION, "Por defecto")
        .with_message(keys::PDF_ENGINE_LABEL, "Motor")
        .with_message(
            keys::PDF_NO_TYPST_FILES,
            "Typst compila archivos .typ. Los archivos Markdown (.md) son para lectura y vista previa en vivo.",
        )
        .with_message(keys::PDF_ACTION_CREATE_MAIN_TYP, "Crear main.typ")
        .with_message(keys::PDF_SECTION_PAGE, "Página")
        .with_message(keys::PDF_SECTION_TYPOGRAPHY, "Tipografía")
        .with_message(keys::PDF_SECTION_COLORS, "Colores")
        .with_message(keys::PDF_SECTION_DESIGN, "Diseño y bloques")
        .with_message(keys::PDF_OPTION_LEADING, "Interlineado")
        .with_message(keys::PDF_OPTION_JUSTIFY, "Texto justificado")
        .with_message(keys::PDF_OPTION_ACCENT_COLOR, "Acento")
        .with_message(keys::PDF_OPTION_TEXT_COLOR, "Texto base")
        .with_message(keys::PDF_OPTION_HEADING_STYLE, "Títulos")
        .with_message(keys::PDF_OPTION_CALLOUT_STYLE, "Cuadros")
        .with_message(keys::PDF_OPTION_HEADER, "Encabezado")
        .with_message(keys::PDF_COLOR_SWATCHES, "Paleta")
        .with_message(keys::AGENT_PANEL_TITLE, "Agente")
        .with_message(keys::AGENT_NEW_THREAD, "Nuevo hilo")
        .with_message(
            keys::AGENT_PROMPT_PLACEHOLDER,
            "Pregunta al agente o escribe @ para adjuntar archivos…",
        )
        .with_message(keys::AGENT_SEND, "Enviar")
        .with_message(keys::AGENT_RESTORE_CHECKPOINT, "Restaurar checkpoint")
        .with_message(
            keys::AGENT_MIGRATION_BANNER,
            "Este proyecto aún no sigue la estructura Docs-as-Code de Folio.",
        )
        .with_message(keys::AGENT_MIGRATION_CTA, "Migrar con Agente")
        .with_message(keys::SETTINGS_CAT_AGENT, "Agente")
        .with_message(keys::SETTINGS_AGENT_PROVIDER, "Proveedor")
}
