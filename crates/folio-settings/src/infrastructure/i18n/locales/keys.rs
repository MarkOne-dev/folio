//! Built-in semantic localization keys shared across Folio crates.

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
/// Setting label: AI edit prediction.
pub const SETTINGS_EDITOR_EDIT_PREDICTION: MessageKey =
    MessageKey::from_static("settings.editor.edit_prediction");
/// Setting label: edit prediction provider.
pub const SETTINGS_EDITOR_EDIT_PREDICTION_PROVIDER: MessageKey =
    MessageKey::from_static("settings.editor.edit_prediction_provider");
/// Setting label: edit prediction delay.
pub const SETTINGS_EDITOR_EDIT_PREDICTION_DELAY: MessageKey =
    MessageKey::from_static("settings.editor.edit_prediction_delay");
/// Onboarding splash status message.
pub const ONBOARDING_SPLASH_PREPARING: MessageKey =
    MessageKey::from_static("onboarding.splash.preparing");
/// Onboarding brand header title.
pub const ONBOARDING_WELCOME_TITLE: MessageKey =
    MessageKey::from_static("onboarding.welcome.title");
/// Onboarding brand header subtitle.
pub const ONBOARDING_WELCOME_SUBTITLE: MessageKey =
    MessageKey::from_static("onboarding.welcome.subtitle");
/// Onboarding skip button label.
pub const ONBOARDING_SKIP: MessageKey = MessageKey::from_static("onboarding.skip");
/// Onboarding step counter (`Step {current} of {total}`).
pub const ONBOARDING_STEP_COUNTER: MessageKey =
    MessageKey::from_static("onboarding.step_counter");
/// Onboarding back button.
pub const ONBOARDING_BACK: MessageKey = MessageKey::from_static("onboarding.back");
/// Onboarding next button.
pub const ONBOARDING_NEXT: MessageKey = MessageKey::from_static("onboarding.next");
/// Onboarding finish button.
pub const ONBOARDING_FINISH: MessageKey = MessageKey::from_static("onboarding.finish");
/// Onboarding step 1 title.
pub const ONBOARDING_STEP1_TITLE: MessageKey = MessageKey::from_static("onboarding.step1.title");
/// Onboarding step 1 subtitle.
pub const ONBOARDING_STEP1_SUBTITLE: MessageKey =
    MessageKey::from_static("onboarding.step1.subtitle");
/// Onboarding step 2 title.
pub const ONBOARDING_STEP2_TITLE: MessageKey = MessageKey::from_static("onboarding.step2.title");
/// Onboarding step 2 subtitle.
pub const ONBOARDING_STEP2_SUBTITLE: MessageKey =
    MessageKey::from_static("onboarding.step2.subtitle");
/// Onboarding step 3 title.
pub const ONBOARDING_STEP3_TITLE: MessageKey = MessageKey::from_static("onboarding.step3.title");
/// Onboarding step 3 subtitle.
pub const ONBOARDING_STEP3_SUBTITLE: MessageKey =
    MessageKey::from_static("onboarding.step3.subtitle");
/// Onboarding step 4 title.
pub const ONBOARDING_STEP4_TITLE: MessageKey = MessageKey::from_static("onboarding.step4.title");
/// Onboarding step 4 subtitle.
pub const ONBOARDING_STEP4_SUBTITLE: MessageKey =
    MessageKey::from_static("onboarding.step4.subtitle");
/// Onboarding language section header.
pub const ONBOARDING_SECTION_LANGUAGE: MessageKey =
    MessageKey::from_static("onboarding.section.language");
/// Onboarding interface language row label.
pub const ONBOARDING_LANG_LABEL: MessageKey = MessageKey::from_static("onboarding.lang.label");
/// Onboarding interface language row description.
pub const ONBOARDING_LANG_DESC: MessageKey = MessageKey::from_static("onboarding.lang.desc");
/// Onboarding appearance section header.
pub const ONBOARDING_SECTION_APPEARANCE: MessageKey =
    MessageKey::from_static("onboarding.section.appearance");
/// Onboarding theme mode row label.
pub const ONBOARDING_THEME_MODE_LABEL: MessageKey =
    MessageKey::from_static("onboarding.theme_mode.label");
/// Onboarding theme mode row description.
pub const ONBOARDING_THEME_MODE_DESC: MessageKey =
    MessageKey::from_static("onboarding.theme_mode.desc");
/// Onboarding dark theme button label.
pub const ONBOARDING_THEME_DARK: MessageKey = MessageKey::from_static("onboarding.theme.dark");
/// Onboarding light theme button label.
pub const ONBOARDING_THEME_LIGHT: MessageKey = MessageKey::from_static("onboarding.theme.light");
/// Onboarding theme catalog section header.
pub const ONBOARDING_SECTION_THEME_CATALOG: MessageKey =
    MessageKey::from_static("onboarding.section.theme_catalog");
/// Onboarding document engines section header.
pub const ONBOARDING_SECTION_ENGINES: MessageKey =
    MessageKey::from_static("onboarding.section.engines");
/// Onboarding document engines section description.
pub const ONBOARDING_ENGINES_DESC: MessageKey =
    MessageKey::from_static("onboarding.engines.desc");
/// Onboarding editing assistance section header.
pub const ONBOARDING_SECTION_ASSISTANCE: MessageKey =
    MessageKey::from_static("onboarding.section.assistance");
/// Onboarding edit prediction toggle label.
pub const ONBOARDING_PRED_LABEL: MessageKey = MessageKey::from_static("onboarding.pred.label");
/// Onboarding edit prediction toggle description.
pub const ONBOARDING_PRED_DESC: MessageKey = MessageKey::from_static("onboarding.pred.desc");
/// Onboarding auto-save toggle label.
pub const ONBOARDING_AUTOSAVE_LABEL: MessageKey =
    MessageKey::from_static("onboarding.autosave.label");
/// Onboarding auto-save toggle description.
pub const ONBOARDING_AUTOSAVE_DESC: MessageKey =
    MessageKey::from_static("onboarding.autosave.desc");
/// Onboarding ACP registry section header.
pub const ONBOARDING_SECTION_ACP: MessageKey = MessageKey::from_static("onboarding.section.acp");
/// Onboarding toggle active label.
pub const ONBOARDING_TOGGLE_ON: MessageKey = MessageKey::from_static("onboarding.toggle.on");
/// Onboarding toggle inactive label.
pub const ONBOARDING_TOGGLE_OFF: MessageKey = MessageKey::from_static("onboarding.toggle.off");
/// Onboarding start step section header.
pub const ONBOARDING_SECTION_READY: MessageKey =
    MessageKey::from_static("onboarding.section.ready");
/// Onboarding summary stat: language.
pub const ONBOARDING_STAT_LANGUAGE: MessageKey =
    MessageKey::from_static("onboarding.stat.language");
/// Onboarding summary stat: theme.
pub const ONBOARDING_STAT_THEME: MessageKey = MessageKey::from_static("onboarding.stat.theme");
/// Onboarding summary stat: engines.
pub const ONBOARDING_STAT_ENGINES: MessageKey =
    MessageKey::from_static("onboarding.stat.engines");
/// Onboarding summary stat: ACP agents.
pub const ONBOARDING_STAT_ACP: MessageKey = MessageKey::from_static("onboarding.stat.acp");
/// Onboarding quick-start new project card title.
pub const ONBOARDING_NEW_PROJECT_TITLE: MessageKey =
    MessageKey::from_static("onboarding.new_project.title");
/// Onboarding quick-start new project card description.
pub const ONBOARDING_NEW_PROJECT_DESC: MessageKey =
    MessageKey::from_static("onboarding.new_project.desc");
/// Onboarding quick-start open folder card title.
pub const ONBOARDING_OPEN_FOLDER_TITLE: MessageKey =
    MessageKey::from_static("onboarding.open_folder.title");
/// Onboarding quick-start open folder card description.
pub const ONBOARDING_OPEN_FOLDER_DESC: MessageKey =
    MessageKey::from_static("onboarding.open_folder.desc");
/// Home sidebar navigation: Projects.
pub const HOME_NAV_PROJECTS: MessageKey = MessageKey::from_static("home.nav.projects");
/// Home sidebar navigation: Styles.
pub const HOME_NAV_STYLES: MessageKey = MessageKey::from_static("home.nav.styles");
/// Home sidebar navigation: Agents and models.
pub const HOME_NAV_AGENTS: MessageKey = MessageKey::from_static("home.nav.agents");
/// Home sidebar footer: What's new.
pub const HOME_NAV_WHATS_NEW: MessageKey = MessageKey::from_static("home.nav.whats_new");
/// Home sidebar footer: Settings.
pub const HOME_NAV_SETTINGS: MessageKey = MessageKey::from_static("home.nav.settings");
/// Home hero heading.
pub const HOME_HERO_TITLE: MessageKey = MessageKey::from_static("home.hero.title");
/// Home hero subtitle.
pub const HOME_HERO_SUBTITLE: MessageKey = MessageKey::from_static("home.hero.subtitle");
/// Home composer placeholder.
pub const HOME_COMPOSER_PLACEHOLDER: MessageKey =
    MessageKey::from_static("home.composer.placeholder");
/// Home quick action: open folder title.
pub const HOME_QUICK_OPEN_FOLDER: MessageKey =
    MessageKey::from_static("home.quick.open_folder");
/// Home quick action: open folder description.
pub const HOME_QUICK_OPEN_FOLDER_DESC: MessageKey =
    MessageKey::from_static("home.quick.open_folder.desc");
/// Home quick action: new custom project title.
pub const HOME_QUICK_NEW_PROJECT: MessageKey =
    MessageKey::from_static("home.quick.new_project");
/// Home quick action: new custom project description.
pub const HOME_QUICK_NEW_PROJECT_DESC: MessageKey =
    MessageKey::from_static("home.quick.new_project.desc");
/// Home footer trust note about bundled Typst.
pub const HOME_TYPST_INCLUDED: MessageKey = MessageKey::from_static("home.typst_included");
/// Home projects list empty hint.
pub const HOME_PROJECTS_EMPTY: MessageKey = MessageKey::from_static("home.projects.empty");
