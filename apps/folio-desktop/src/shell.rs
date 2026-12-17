//! Minimalist, theme-aware desktop App Shell with workspace explorer, editor, and live preview.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use folio_agent::acp::{AcpSessionHandle, AcpSessionOptions};
use folio_agent::acp_registry::{
    AcpCompatibility, AcpRegistryAgent, cache_acp_registry_icons, fetch_acp_registry,
    fetch_antigravity_usage, install_acp_agent, remove_acp_agent, resolve_installed_acp_command,
};
use folio_agent::icon_theme_registry::{
    InstalledIconThemeVariant, LoadedIconTheme, ZedIconThemeExtension,
    discover_installed_icon_theme_ids, fetch_icon_theme_registry, install_icon_theme_package,
    list_installed_icon_theme_variants, load_cached_icon_theme_registry, load_installed_icon_theme,
    uninstall_icon_theme_package,
};
use folio_agent::lsp::{LspClientHandle, LspDiagnosticItem, LspEvent};
use folio_agent::lsp_registry::{
    LspCompatibility, LspRegistryPackage, discover_installed_lsp_names, fetch_lsp_registry,
    install_lsp_package, load_cached_lsp_registry, preferred_lsp_names_for_extension,
    resolve_lsp_command, uninstall_lsp_package,
};
use folio_agent::migration::inspect_workspace_structure;
use folio_agent::provider::{AgentProviderKind, ProviderRequestConfig, discover_provider_models};
use folio_agent::runtime::{AgentEvent, AgentTurnRequest, run_agent_turn};
use folio_agent::skills::{discover_skills, scaffold_migration_skill};
use folio_agent::threads::{PersistedThread, ThreadKind, detect_external_agents, now_epoch_secs};
use folio_agent::tools::{AgentMode, restore_checkpoint};
use folio_analyzer::default_analyzer;
use folio_config::{
    AutoSaveMode, DiffModePreference, DockSide, ExternalAgentConfig, FolioConfig, LocalePreference,
    McpServerConfig, PdfProjectConfig, PreviewModePreference, ThemePreference,
};
use folio_core::{
    Analyzer as _, Diagnostic, DocumentEngine as _, DocumentFormat, DocumentId, DocumentSnapshot,
    Severity, WorkspaceFileResolver,
};
use folio_engine_typst::{
    BundleInputFile, BundleItem, CalloutStyle, HeadingStyle, MarginPreset, PageOrientation,
    PaperSize, PdfBundleConfig, StyleCapabilities, TypstEngine, available_font_families,
    compile_bundle_items, discover_entry_typ, discover_style_template, export_bundle_items_pdf,
    inspect_style_typ, parse_entry_typ, parse_style_typ, update_entry_typ, update_style_typ,
};
use folio_i18n::locales::{self, keys};
use folio_i18n::{InMemoryCatalog, LocalizedMessage, Translator};
use folio_runtime::{
    EngineRegistry, FolioRuntimeHandle, RuntimeCommand, RuntimeEvent, spawn_runtime,
};
use folio_vcs::{
    BranchInfo, CommitDetail, FileStatus, GitCliProvider, GraphRow, RepoStatus, VcsProvider,
    layout_graph,
};
use folio_workspace::{
    TemplateRegistry, Workspace, WorkspaceEvent, WorkspaceWatcher, is_image_asset_path,
    scaffold_project,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::{Diff, DiffFile, DiffMode, DiffState};
use gpui_kit::component::input::{
    Editor, EditorState, Input, InputEvent, InputState, TextareaState,
};
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::setting::{
    NumberFieldOptions, SelectIndex, SettingField, SettingGroup, SettingItem, SettingPage, Settings,
};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, Theme, ThemeMode, ThemeRegistry, TitleBar,
};
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Bounds, ClickEvent, Context,
    DragMoveEvent, ElementId, Entity, Focusable as _, FontWeight, Image, ImageFormat, ImageSource,
    InteractiveElement as _, IntoElement, KeyDownEvent, Keystroke, KeystrokeEvent, ObjectFit,
    ParentElement as _, PathPromptOptions, Pixels, Point, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription, Task,
    Transformation, Window, div, ease_in_out, img, percentage, point, px, relative,
};

use crate::agent_panel::{
    AgentChatEntry, AgentPanelCallbacks, AgentPanelLabels, AgentPanelState, AgentThread,
    MentionItemKind, filtered_mention_items, filtered_slash_commands, render_agent_panel,
    render_threads_sidebar_panel,
};
use crate::avatars::{AvatarEntry, fetch_avatar_image, fetch_remote_image_cached, normalize_email};
use crate::command_palette::PaletteCommand;
use crate::diagnostics::{UnifiedDiagnostic, unify_diagnostics};
use crate::diagnostics_panel::{DiagnosticRow, render_diagnostics_panel};
use crate::file_tree::{FileTree, VisibleTreeRow};
use crate::git_panel::{
    ActiveDiff, CommitDetailActions, CommitDetailLabels, CommitDiffStatus, GitSidebarTab,
    lane_color, render_commit_detail, render_graph_lanes, status_letter,
};
use crate::icons::{FolioIcon, icon_theme_svg_element};
use crate::lsp_editor::{FolioLspEditorProvider, sync_unified_diagnostics_to_editor};
use crate::new_project_modal::{
    NewProjectActions, NewProjectLabels, NewProjectViewState, render_new_project_modal,
};
use crate::pane_tree::{DropPlacement, PaneId, PaneNode, PaneTab, PaneTree, SplitAxis};
use crate::pdf_studio::{
    DraggedPdfEntry, PDF_TOC_SENTINEL, PdfBundleEntry, PdfColorTarget, PdfLayoutCallbacks,
    PdfLayoutSection, PdfStudioLabels, PdfStudioState, PdfStudioTab, render_pdf_studio,
};
use crate::preview::{
    MarkdownSegment, PreviewContent, PreviewImageContext, TypstBlockRender,
    extract_remote_image_urls, parse_markdown_segments, render_preview_pane,
};
use crate::project_search::{SearchMatch, search_workspace};
use crate::pty_terminal::{PtyTerminalSession, TerminalFontStyle};
use crate::settings_view::{
    AppearanceSubSection, SettingsCategory, render_action_row, render_settings_card,
    render_stepper_control, render_toggle_row, render_zed_section_header, render_zed_setting_row,
};
use crate::syntax_theme::apply_folio_highlight_theme;
use crate::themes::{
    apply_named_or_mode_theme, init_theme_registry, parse_swatch_color, theme_preview_colors,
    user_themes_dir,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgentSettingsTab {
    General,
    Providers,
    AcpRegistry,
}

/// Active view shown inside the left sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarMode {
    Explorer,
    Search,
    SourceControl,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FontPickerTarget {
    UiSettings,
    EditorSettings,
    AgentUiSettings,
    PreviewSettings,
    PreviewCodeSettings,
    #[expect(dead_code)]
    TerminalSettings,
    PdfStudio,
}

#[derive(Debug, Clone, Copy)]
#[expect(dead_code)]
enum SettingsDropdown {
    Language(Point<Pixels>),
    Shell(Point<Pixels>),
}

struct PaneEditor {
    doc_id: Option<DocumentId>,
    editor: Entity<EditorState>,
    _sub: Subscription,
}

#[derive(Clone)]
struct DraggedTab {
    source_pane: PaneId,
    tab: PaneTab,
    label: SharedString,
    icon_asset: Option<String>,
}

struct DragTabPreview {
    label: SharedString,
    is_preview: bool,
    is_image: bool,
    icon_asset: Option<String>,
}

impl Render for DragTabPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let icon = if self.is_image {
            LucideIcon::Image
        } else if self.is_preview {
            LucideIcon::Eye
        } else {
            LucideIcon::FileText
        };
        let icon_el = self.icon_asset.as_deref().map_or_else(
            || Icon::new(icon).size_3().into_any_element(),
            |asset| icon_theme_svg_element(asset, 16.0, cx),
        );
        div()
            .px_3()
            .py_1()
            .h_flex()
            .items_center()
            .gap_1p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().drag_border)
            .bg(cx.theme().popover)
            .text_xs()
            .text_color(cx.theme().popover_foreground)
            .shadow_md()
            .child(icon_el)
            .child(self.label.clone())
    }
}

#[derive(Clone)]
struct BottomTerminalTab {
    id: String,
    title: String,
    splits: Vec<String>,
}

/// Top-level desktop workspace shell.
// Panel visibility toggles and editor sync guard are independent booleans.
#[expect(clippy::struct_excessive_bools)]
pub struct FolioShell {
    sidebar_open: bool,
    sidebar_mode: SidebarMode,
    preview_open: bool,
    diagnostics_open: bool,
    new_project_open: bool,
    template_registry: TemplateRegistry,
    new_project_name_input: Entity<InputState>,
    new_project_parent_dir: PathBuf,
    new_project_template_id: String,
    new_project_init_git: bool,
    new_project_error: Option<String>,
    terminal_open: bool,
    terminal_zoomed: bool,
    bottom_terminals: Vec<BottomTerminalTab>,
    active_bottom_terminal: usize,
    next_terminal_seq: usize,
    pdf_studio: PdfStudioState,
    agent_panel: AgentPanelState,
    pty_sessions: HashMap<String, PtyTerminalSession>,
    acp_sessions: HashMap<String, AcpSessionHandle>,
    agent_prompt_input: Entity<TextareaState>,
    _agent_prompt_sub: Subscription,
    _keystroke_sub: Subscription,
    agent_gemini_key_input: Entity<InputState>,
    _agent_gemini_key_sub: Subscription,
    agent_openai_key_input: Entity<InputState>,
    _agent_openai_key_sub: Subscription,
    agent_anthropic_key_input: Entity<InputState>,
    _agent_anthropic_key_sub: Subscription,
    agent_openrouter_key_input: Entity<InputState>,
    _agent_openrouter_key_sub: Subscription,
    agent_connection_status: Option<String>,
    acp_registry_filter_input: Entity<InputState>,
    _acp_filter_sub: Subscription,
    lsp_registry: Vec<LspRegistryPackage>,
    installed_lsp_names: BTreeSet<String>,
    lsp_filter_input: Entity<InputState>,
    lsp_filter: String,
    _lsp_filter_sub: Subscription,
    lsp_only_installed: Option<bool>,
    lsp_registry_status: Option<String>,
    lsp_refreshing: bool,
    installing_lsp_names: BTreeSet<String>,
    lsp_recent_reactions: HashMap<String, (bool, Option<String>, std::time::Instant)>,
    lsp_anim_task: Option<Task<()>>,
    icon_theme_registry: Vec<ZedIconThemeExtension>,
    installed_icon_theme_ids: BTreeSet<String>,
    installed_icon_variants: Vec<InstalledIconThemeVariant>,
    active_icon_theme: Option<LoadedIconTheme>,
    icon_theme_filter_input: Entity<InputState>,
    icon_theme_filter: String,
    _icon_theme_filter_sub: Subscription,
    icon_theme_only_installed: Option<bool>,
    icon_theme_refreshing: bool,
    installing_icon_theme_ids: BTreeSet<String>,
    icon_theme_recent_reactions: HashMap<String, (bool, Option<String>, std::time::Instant)>,
    icon_theme_status: Option<String>,
    pending_icon_theme_preview: Option<(Option<String>, Option<String>)>,
    pending_icon_theme_locked: bool,
    lsp_clients: HashMap<String, LspClientHandle>,
    lsp_event_tx: std::sync::mpsc::Sender<LspEvent>,
    lsp_event_rx: std::sync::mpsc::Receiver<LspEvent>,
    lsp_diagnostics: HashMap<PathBuf, Vec<(String, LspDiagnosticItem)>>,
    lsp_doc_versions: HashMap<PathBuf, i32>,
    acp_mcp_name_input: Entity<InputState>,
    acp_mcp_target_input: Entity<InputState>,
    custom_cli_name_input: Entity<InputState>,
    custom_cli_cmd_input: Entity<InputState>,
    voice_recorder: Option<crate::audio::VoiceRecorderHandle>,
    voice_player: Option<crate::audio::VoicePlayerHandle>,
    acp_registry_filter: String,
    acp_registry_only_installed: Option<bool>,
    acp_registry_status: Option<String>,
    acp_refreshing: bool,
    installing_acp_ids: BTreeSet<String>,
    acp_recent_reactions: HashMap<String, (bool, Option<String>, std::time::Instant)>,
    agent_settings_tab: AgentSettingsTab,
    agent_event_rx: Option<std::sync::mpsc::Receiver<AgentEvent>>,
    agent_perm_tx: Option<std::sync::mpsc::Sender<bool>>,
    agent_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    #[allow(dead_code)]
    agent_poll_task: Option<Task<()>>,
    migration_banner_visible: bool,
    pdf_color_hex_input: Entity<InputState>,
    _pdf_color_hex_sub: Subscription,
    syncing_color_hex: bool,
    font_picker_target: Option<FontPickerTarget>,
    font_picker_anchor: Option<Point<Pixels>>,
    settings_dropdown: Option<SettingsDropdown>,
    preview_image_path: Option<PathBuf>,
    font_filter_input: Entity<InputState>,
    font_filter_query: String,
    _font_filter_sub: Subscription,
    palette_open: bool,
    app_menu_open: bool,
    file_find_open: bool,
    file_find_input: Entity<InputState>,
    file_find_query: String,
    settings_open: bool,
    branch_switcher_open: bool,
    branch_input: Entity<InputState>,
    branch_query: String,
    branches: Vec<BranchInfo>,
    settings_category: SettingsCategory,
    #[expect(dead_code)]
    appearance_expanded: bool,
    appearance_sub: AppearanceSubSection,
    theme_mode_filter: Option<ThemeMode>,
    pending_theme_preview: Option<String>,
    pending_theme_locked: bool,
    #[expect(dead_code)]
    settings_filter_input: Entity<InputState>,
    settings_filter: String,
    _settings_filter_sub: Subscription,
    config: FolioConfig,
    palette_input: Entity<InputState>,
    palette_query: String,
    locale: UiLocale,
    english_catalog: InMemoryCatalog,
    active_catalog: InMemoryCatalog,
    workspace: Option<Workspace>,
    workspace_watcher: Option<WorkspaceWatcher>,
    #[allow(dead_code)]
    watcher_task: Option<Task<()>>,
    pending_editor_reloads: BTreeSet<DocumentId>,
    file_tree: FileTree,
    expanded_dirs: BTreeSet<PathBuf>,
    git_branch: Option<String>,
    git_status: Option<RepoStatus>,
    git_tab: GitSidebarTab,
    commit_graph: Vec<GraphRow>,
    selected_commit: Option<CommitDetail>,
    selected_commit_file: Option<String>,
    commit_files_collapsed: bool,
    commit_diff_status: CommitDiffStatus,
    commit_load_generation: u64,
    pending_large_patch: Option<String>,
    avatar_cache: HashMap<String, AvatarEntry>,
    markdown_image_cache: HashMap<String, AvatarEntry>,
    markdown_remote_images: Arc<HashMap<String, Arc<Image>>>,
    typst_block_cache: Arc<HashMap<String, TypstBlockRender>>,
    preview_debounce_task: Option<Task<()>>,
    autosave_task: Option<Task<()>>,
    was_window_active: bool,
    active_diff: Option<ActiveDiff>,
    diff_state: Entity<DiffState>,
    commit_input: Entity<InputState>,
    search_input: Entity<InputState>,
    search_query: String,
    search_results: Vec<SearchMatch>,
    pane_tree: PaneTree,
    pane_editors: HashMap<PaneId, PaneEditor>,
    pane_preview_scrolls: HashMap<PaneId, ScrollHandle>,
    doc_previews: HashMap<DocumentId, PreviewContent>,
    drag_split_target: Option<(PaneId, DropPlacement)>,
    syncing_editor: bool,
    preview: PreviewContent,
    preview_scroll: ScrollHandle,
    last_editor_scroll_ratio: f64,
    last_preview_scroll_ratio: f64,
    ignore_editor_sync_until: Option<std::time::Instant>,
    ignore_preview_sync_until: Option<std::time::Instant>,
    diagnostics: Vec<Diagnostic>,
    status_error: Option<String>,
    _tokio_runtime: Arc<tokio::runtime::Runtime>,
    runtime_handle: FolioRuntimeHandle,
    _palette_sub: Subscription,
    _branch_sub: Subscription,
    _search_sub: Subscription,
    _file_find_sub: Subscription,
}

impl FolioShell {
    /// Creates a new shell initialized from persisted user configuration.
    // Initializes all retained entities, subscriptions, and the background Tokio bridge.
    #[expect(clippy::too_many_lines)]
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let config = FolioConfig::load_global().unwrap_or_default();
        let locale = match config.general.locale {
            LocalePreference::En => UiLocale::English,
            LocalePreference::Es => UiLocale::Spanish,
        };
        let theme_mode = match config.general.theme {
            ThemePreference::Light => ThemeMode::Light,
            ThemePreference::Dark => ThemeMode::Dark,
        };
        init_theme_registry(config.general.theme_name.clone(), theme_mode, cx);
        apply_named_or_mode_theme(
            config.general.theme_name.as_deref(),
            theme_mode,
            Some(window),
            cx,
        );
        {
            let theme = Theme::global_mut(cx);
            theme.font_size = px(f32::from(config.general.ui_font_size_px.clamp(11, 24)));
            if let Some(ref family) = config.general.ui_font_family {
                theme.font_family = family.clone().into();
            }
        }
        window.set_rem_size(px(f32::from(config.general.ui_font_size_px.clamp(11, 24))));
        let palette_input = cx.new(|cx| InputState::new(window, cx));
        let palette_sub = cx.subscribe(&palette_input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.palette_query = input.read(cx).value().to_string();
                cx.notify();
            }
        });
        let diff_state = cx.new(|cx| DiffState::new(Vec::new(), cx));
        let commit_input = cx.new(|cx| InputState::new(window, cx));
        let branch_input = cx.new(|cx| InputState::new(window, cx));
        let branch_sub = cx.subscribe(&branch_input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.branch_query = input.read(cx).value().to_string();
                cx.notify();
            }
        });
        let search_input = cx.new(|cx| InputState::new(window, cx));
        let search_sub = cx.subscribe(&search_input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.search_query = input.read(cx).value().to_string();
                this.run_project_search();
                cx.notify();
            }
        });
        let file_find_input = cx.new(|cx| InputState::new(window, cx));
        let file_find_sub =
            cx.subscribe(&file_find_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.file_find_query = input.read(cx).value().to_string();
                    cx.notify();
                }
            });
        let new_project_name_input = cx.new(|cx| InputState::new(window, cx));
        let font_filter_input = cx.new(|cx| InputState::new(window, cx));
        let agent_prompt_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 7)
                .submit_on_enter(true)
                .placeholder("Ask anything, @ to mention, / for actions (Shift+Enter for newline)")
        });
        let keystroke_sub = cx.observe_keystrokes(|this, event: &KeystrokeEvent, window, cx| {
            if this.preview_image_path.is_some()
                && event.keystroke.key.eq_ignore_ascii_case("escape")
            {
                this.preview_image_path = None;
                cx.notify();
                return;
            }
            if this.agent_panel.open
                && this
                    .agent_prompt_input
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window)
            {
                if this.agent_panel.mention_query.is_some()
                    || this.agent_panel.slash_query.is_some()
                {
                    let key = event.keystroke.key.as_str();
                    if key.eq_ignore_ascii_case("escape") {
                        this.agent_panel.mention_query = None;
                        this.agent_panel.slash_query = None;
                        cx.notify();
                        return;
                    } else if key.eq_ignore_ascii_case("down") {
                        this.move_popover_selection(1, cx);
                        return;
                    } else if key.eq_ignore_ascii_case("up") {
                        this.move_popover_selection(-1, cx);
                        return;
                    } else if key.eq_ignore_ascii_case("tab") {
                        if this.agent_panel.mention_query.is_some() {
                            this.confirm_mention_selection(window, cx);
                        } else {
                            this.confirm_slash_selection(window, cx);
                        }
                        return;
                    }
                }
                this.try_paste_clipboard_attachments(&event.keystroke, cx);
            }
        });
        let agent_prompt_sub = cx.subscribe_in(
            &agent_prompt_input,
            window,
            |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { shift, .. } => {
                    if !shift {
                        if this.agent_panel.mention_query.is_some()
                            && this.confirm_mention_selection(window, cx)
                        {
                            return;
                        }
                        if this.agent_panel.slash_query.is_some()
                            && this.confirm_slash_selection(window, cx)
                        {
                            return;
                        }
                        this.send_agent_prompt(window, cx);
                    }
                }
                InputEvent::Change => {
                    let val = input.read(cx).value().to_string();
                    this.agent_panel.mention_query = extract_at_mention_query(&val);
                    this.agent_panel.mention_selected_idx = 0;
                    this.agent_panel.slash_query = extract_slash_query(&val);
                    this.agent_panel.slash_selected_idx = 0;
                    cx.notify();
                }
                _ => {}
            },
        );
        let init_gemini_key = config.agent.gemini_api_key.clone().unwrap_or_default();
        let agent_gemini_key_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("GEMINI_API_KEY")
                .masked(true)
                .default_value(init_gemini_key)
        });
        let agent_gemini_key_sub = cx.subscribe(
            &agent_gemini_key_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let val = input.read(cx).value().trim().to_owned();
                    this.config.agent.gemini_api_key = (!val.is_empty()).then_some(val);
                    this.persist_config();
                }
            },
        );
        let init_openai_key = config.agent.openai_api_key.clone().unwrap_or_default();
        let agent_openai_key_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("OPENAI_API_KEY")
                .masked(true)
                .default_value(init_openai_key)
        });
        let agent_openai_key_sub = cx.subscribe(
            &agent_openai_key_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let val = input.read(cx).value().trim().to_owned();
                    this.config.agent.openai_api_key = (!val.is_empty()).then_some(val);
                    this.persist_config();
                }
            },
        );
        let init_anthropic_key = config.agent.anthropic_api_key.clone().unwrap_or_default();
        let agent_anthropic_key_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("ANTHROPIC_API_KEY")
                .masked(true)
                .default_value(init_anthropic_key)
        });
        let agent_anthropic_key_sub = cx.subscribe(
            &agent_anthropic_key_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let val = input.read(cx).value().trim().to_owned();
                    this.config.agent.anthropic_api_key = (!val.is_empty()).then_some(val);
                    this.persist_config();
                }
            },
        );
        let init_openrouter_key = config.agent.openrouter_api_key.clone().unwrap_or_default();
        let agent_openrouter_key_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("OPENROUTER_API_KEY")
                .masked(true)
                .default_value(init_openrouter_key)
        });
        let agent_openrouter_key_sub = cx.subscribe(
            &agent_openrouter_key_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let val = input.read(cx).value().trim().to_owned();
                    this.config.agent.openrouter_api_key = (!val.is_empty()).then_some(val);
                    this.persist_config();
                }
            },
        );
        let settings_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search settings…"));
        let settings_filter_sub = cx.subscribe(
            &settings_filter_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.settings_filter = input.read(cx).value().to_string();
                    cx.notify();
                }
            },
        );
        let acp_registry_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search ACP agents…"));
        let acp_mcp_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Name (e.g. docs)"));
        let acp_mcp_target_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("https://... or command (e.g. npx ...)")
        });
        let custom_cli_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Name (e.g. Goose)"));
        let custom_cli_cmd_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Command (e.g. goose)"));
        let acp_filter_sub = cx.subscribe(
            &acp_registry_filter_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.acp_registry_filter = input.read(cx).value().to_string();
                    cx.notify();
                }
            },
        );
        let lsp_registry = load_cached_lsp_registry();
        let installed_lsp_names = discover_installed_lsp_names(&lsp_registry);
        let lsp_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search language servers…"));
        let lsp_filter_sub =
            cx.subscribe(&lsp_filter_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.lsp_filter = input.read(cx).value().to_string();
                    cx.notify();
                }
            });
        let icon_theme_registry = load_cached_icon_theme_registry();
        let installed_icon_theme_ids = discover_installed_icon_theme_ids();
        let installed_icon_variants = list_installed_icon_theme_variants();
        let active_icon_theme = config.general.icon_theme.as_deref().and_then(|id| {
            load_installed_icon_theme(
                id,
                config.general.icon_theme_variant.as_deref(),
                theme_mode == ThemeMode::Dark,
            )
        });
        let icon_theme_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search icon themes…"));
        let icon_theme_filter_sub = cx.subscribe(
            &icon_theme_filter_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.icon_theme_filter = input.read(cx).value().to_string();
                    cx.notify();
                }
            },
        );
        let (lsp_event_tx, lsp_event_rx) = std::sync::mpsc::channel();
        let font_filter_sub =
            cx.subscribe(&font_filter_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.font_filter_query = input.read(cx).value().to_string();
                    cx.notify();
                }
            });
        let pdf_color_hex_input = cx.new(|cx| InputState::new(window, cx));
        let pdf_color_hex_sub = cx.subscribe(
            &pdf_color_hex_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) && !this.syncing_color_hex {
                    let raw = input.read(cx).value().trim().to_owned();
                    let digits = raw.strip_prefix('#').unwrap_or(&raw);
                    if digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                        let normalized = format!("#{}", digits.to_ascii_uppercase());
                        match this.pdf_studio.color_picker_target {
                            Some(PdfColorTarget::Accent) => {
                                this.pdf_studio.config.accent_color = normalized;
                                this.recompile_pdf_studio(cx);
                            }
                            Some(PdfColorTarget::Text) => {
                                this.pdf_studio.config.text_color = normalized;
                                this.recompile_pdf_studio(cx);
                            }
                            None => {}
                        }
                    }
                }
            },
        );
        let new_project_parent_dir = std::env::current_dir()
            .or_else(|_| dirs::home_dir().ok_or(()))
            .unwrap_or_else(|()| PathBuf::from("."));

        let tokio_runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap_or_else(|err| panic!("failed to start tokio runtime: {err}")),
        );

        let engines = EngineRegistry::new().with_engine(TypstEngine::new());
        let analyzer = Arc::new(default_analyzer());
        let (runtime_handle, mut event_rx) = {
            let _guard = tokio_runtime.enter();
            spawn_runtime(engines, analyzer, 32)
        };

        cx.spawn_in(window, async move |this, cx| {
            loop {
                let (next_event, returned_rx) = cx
                    .background_executor()
                    .spawn(async move {
                        let event = event_rx.blocking_recv();
                        (event, event_rx)
                    })
                    .await;
                event_rx = returned_rx;

                let Some(event) = next_event else {
                    break;
                };
                if this
                    .update_in(cx, |shell, _, cx| {
                        shell.apply_runtime_event(event, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        let preview_scroll = ScrollHandle::new();
        let shell = Self {
            sidebar_open: true,
            sidebar_mode: SidebarMode::Explorer,
            preview_open: config.preview.open_by_default,
            diagnostics_open: false,
            new_project_open: false,
            template_registry: TemplateRegistry::with_defaults(),
            new_project_name_input,
            new_project_parent_dir,
            new_project_template_id: "typst".to_owned(),
            new_project_init_git: true,
            new_project_error: None,
            terminal_open: false,
            terminal_zoomed: false,
            bottom_terminals: Vec::new(),
            active_bottom_terminal: 0,
            next_terminal_seq: 0,
            pdf_studio: PdfStudioState::new(),
            agent_panel: AgentPanelState::default(),
            pty_sessions: HashMap::new(),
            acp_sessions: HashMap::new(),
            agent_prompt_input,
            _agent_prompt_sub: agent_prompt_sub,
            _keystroke_sub: keystroke_sub,
            agent_gemini_key_input,
            _agent_gemini_key_sub: agent_gemini_key_sub,
            agent_openai_key_input,
            _agent_openai_key_sub: agent_openai_key_sub,
            agent_anthropic_key_input,
            _agent_anthropic_key_sub: agent_anthropic_key_sub,
            agent_openrouter_key_input,
            _agent_openrouter_key_sub: agent_openrouter_key_sub,
            agent_connection_status: None,
            acp_registry_filter_input,
            _acp_filter_sub: acp_filter_sub,
            lsp_registry,
            installed_lsp_names,
            lsp_filter_input,
            lsp_filter: String::new(),
            _lsp_filter_sub: lsp_filter_sub,
            lsp_only_installed: None,
            lsp_registry_status: None,
            lsp_refreshing: false,
            installing_lsp_names: BTreeSet::new(),
            lsp_recent_reactions: HashMap::new(),
            lsp_anim_task: None,
            icon_theme_registry,
            installed_icon_theme_ids,
            installed_icon_variants,
            active_icon_theme,
            icon_theme_filter_input,
            icon_theme_filter: String::new(),
            _icon_theme_filter_sub: icon_theme_filter_sub,
            icon_theme_only_installed: None,
            icon_theme_refreshing: false,
            installing_icon_theme_ids: BTreeSet::new(),
            icon_theme_recent_reactions: HashMap::new(),
            icon_theme_status: None,
            pending_icon_theme_preview: None,
            pending_icon_theme_locked: false,
            lsp_clients: HashMap::new(),
            lsp_event_tx,
            lsp_event_rx,
            lsp_diagnostics: HashMap::new(),
            lsp_doc_versions: HashMap::new(),
            appearance_expanded: true,
            appearance_sub: AppearanceSubSection::Theme,
            theme_mode_filter: None,
            pending_theme_preview: None,
            pending_theme_locked: false,
            settings_filter_input,
            settings_filter: String::new(),
            _settings_filter_sub: settings_filter_sub,
            acp_mcp_name_input,
            acp_mcp_target_input,
            custom_cli_name_input,
            custom_cli_cmd_input,
            voice_recorder: None,
            voice_player: None,
            acp_registry_filter: String::new(),
            acp_registry_only_installed: None,
            acp_registry_status: None,
            acp_refreshing: false,
            installing_acp_ids: BTreeSet::new(),
            acp_recent_reactions: HashMap::new(),
            agent_settings_tab: AgentSettingsTab::Providers,
            agent_event_rx: None,
            agent_perm_tx: None,
            agent_cancel: None,
            agent_poll_task: None,
            migration_banner_visible: false,
            pdf_color_hex_input,
            _pdf_color_hex_sub: pdf_color_hex_sub,
            syncing_color_hex: false,
            font_picker_target: None,
            font_picker_anchor: None,
            settings_dropdown: None,
            preview_image_path: None,
            font_filter_input,
            font_filter_query: String::new(),
            _font_filter_sub: font_filter_sub,
            palette_open: false,
            app_menu_open: false,
            file_find_open: false,
            file_find_input,
            file_find_query: String::new(),
            settings_open: false,
            branch_switcher_open: false,
            branch_input,
            branch_query: String::new(),
            branches: Vec::new(),
            settings_category: SettingsCategory::General,
            config,
            palette_input,
            palette_query: String::new(),
            locale,
            english_catalog: locales::english(),
            active_catalog: locale.catalog(),
            workspace: None,
            workspace_watcher: None,
            watcher_task: None,
            pending_editor_reloads: BTreeSet::new(),
            file_tree: FileTree::default(),
            expanded_dirs: BTreeSet::new(),
            git_branch: None,
            git_status: None,
            git_tab: GitSidebarTab::Changes,
            commit_graph: Vec::new(),
            selected_commit: None,
            selected_commit_file: None,
            commit_files_collapsed: false,
            commit_diff_status: CommitDiffStatus::Ready,
            commit_load_generation: 0,
            pending_large_patch: None,
            avatar_cache: HashMap::new(),
            markdown_image_cache: HashMap::new(),
            markdown_remote_images: Arc::new(HashMap::new()),
            typst_block_cache: Arc::new(HashMap::new()),
            preview_debounce_task: None,
            autosave_task: None,
            was_window_active: true,
            active_diff: None,
            diff_state,
            commit_input,
            search_input,
            search_query: String::new(),
            search_results: Vec::new(),
            pane_tree: PaneTree::new(),
            pane_editors: HashMap::new(),
            pane_preview_scrolls: HashMap::new(),
            doc_previews: HashMap::new(),
            drag_split_target: None,
            syncing_editor: false,
            preview: PreviewContent::Empty,
            preview_scroll,
            last_editor_scroll_ratio: 0.0,
            last_preview_scroll_ratio: 0.0,
            ignore_editor_sync_until: None,
            ignore_preview_sync_until: None,
            diagnostics: Vec::new(),
            status_error: None,
            _tokio_runtime: tokio_runtime,
            runtime_handle,
            _palette_sub: palette_sub,
            _branch_sub: branch_sub,
            _search_sub: search_sub,
            _file_find_sub: file_find_sub,
        };
        Self::refresh_acp_registry(cx);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(30))
                    .await;
                let alive = this.update(cx, |shell, cx| {
                    shell.sync_preview_scroll(cx);
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        shell
    }

    fn t(&self, message: &LocalizedMessage) -> SharedString {
        let fallback = (self.locale != UiLocale::English).then_some(&self.english_catalog as _);
        Translator::new(&self.active_catalog, fallback)
            .format(message)
            .into()
    }

    fn active_doc(&self) -> Option<DocumentId> {
        self.pane_tree.active_document()
    }

    fn focused_editor(&self) -> Option<&Entity<EditorState>> {
        let focused = self.pane_tree.focused()?;
        let active_is_doc = self
            .pane_tree
            .active_tab_of(focused)
            .is_some_and(PaneTab::is_document);
        if active_is_doc {
            self.pane_editors.get(&focused).map(|pe| &pe.editor)
        } else {
            None
        }
    }

    fn apply_runtime_event(&mut self, event: RuntimeEvent, cx: &mut Context<Self>) {
        let active = self.active_doc();
        match event {
            RuntimeEvent::DocumentCompiled {
                document_id,
                compiled,
                diagnostics,
                ..
            } => {
                let content = PreviewContent::from_pages(compiled.pages());
                self.doc_previews
                    .insert(document_id.clone(), content.clone());
                if active.as_ref() == Some(&document_id) {
                    self.preview = content;
                    self.diagnostics = diagnostics;
                    self.sync_all_editor_diagnostics(cx);
                    cx.notify();
                } else {
                    cx.notify();
                }
            }
            RuntimeEvent::UnsupportedFormat { document_id, .. } => {
                self.doc_previews
                    .insert(document_id.clone(), PreviewContent::Unsupported);
                if active.as_ref() == Some(&document_id) {
                    self.preview = PreviewContent::Unsupported;
                }
                cx.notify();
            }
            RuntimeEvent::CompileFailed {
                document_id, error, ..
            } => {
                if active.as_ref() == Some(&document_id) {
                    self.status_error = Some(error);
                    cx.notify();
                }
            }
            RuntimeEvent::DocumentClosed { document_id } => {
                self.doc_previews.remove(&document_id);
                if active.as_ref() == Some(&document_id) {
                    self.diagnostics.clear();
                    self.preview = PreviewContent::Empty;
                    self.sync_all_editor_diagnostics(cx);
                    cx.notify();
                }
            }
        }
    }

    fn refresh_preview_for_active(&mut self, cx: &mut Context<Self>) {
        let Some(doc_id) = self.active_doc() else {
            self.preview = PreviewContent::Empty;
            self.diagnostics.clear();
            return;
        };
        self.refresh_preview_for_doc(&doc_id, cx);
    }

    fn refresh_preview_for_doc(&mut self, doc_id: &DocumentId, cx: &mut Context<Self>) {
        let is_active = self.active_doc().as_ref() == Some(doc_id);
        let Some(workspace) = &self.workspace else {
            if is_active {
                self.preview = PreviewContent::Empty;
                self.diagnostics.clear();
            }
            return;
        };
        let Some(snapshot) = workspace.snapshot(doc_id) else {
            if is_active {
                self.preview = PreviewContent::Empty;
            }
            return;
        };

        if snapshot.format() == &DocumentFormat::MARKDOWN {
            let text = snapshot.text().to_owned();
            let urls = extract_remote_image_urls(&text);
            let segments: Arc<[MarkdownSegment]> = parse_markdown_segments(&text).into();
            let preview_enabled = self.config.preview.fetch_remote_images;
            let typst_blocks_enabled = self.config.preview.render_typst_blocks;
            let blocks: Vec<(String, String)> = if typst_blocks_enabled {
                segments
                    .iter()
                    .filter_map(|seg| match seg {
                        MarkdownSegment::TypstBlock { key, source } => {
                            Some((key.clone(), source.clone()))
                        }
                        MarkdownSegment::Markdown(_)
                        | MarkdownSegment::CenteredMarkdown(_)
                        | MarkdownSegment::CenteredImage { .. }
                        | MarkdownSegment::HtmlBlock(_) => None,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let content = PreviewContent::Markdown(segments);
            self.doc_previews.insert(doc_id.clone(), content.clone());
            if is_active {
                self.preview = content;
            }
            let doc_dir = snapshot.path().parent().map(Path::to_path_buf);
            let resolver = build_typst_resolver(workspace, doc_dir);
            let analyzer_cfg = self.config.analyzer.clone();
            let diags = default_analyzer()
                .analyze(&snapshot, &resolver, &[])
                .into_iter()
                .filter(|d| match d.code().as_str() {
                    "folio.broken_link" => analyzer_cfg.broken_link_rule,
                    "folio.missing_asset" => analyzer_cfg.missing_asset_rule,
                    "folio.format_mismatch" => analyzer_cfg.format_mismatch_rule,
                    "folio.unclosed_block" => analyzer_cfg.unclosed_block_rule,
                    "folio.non_portable_path" => analyzer_cfg.non_portable_path_rule,
                    _ => true,
                })
                .collect();
            if is_active {
                self.diagnostics = diags;
                self.sync_all_editor_diagnostics(cx);
            }
            if preview_enabled {
                for url in urls {
                    self.ensure_markdown_image_loaded(&url, cx);
                }
            }
            for (key, source) in blocks {
                self.ensure_typst_block_compiled(key, &source, cx);
            }
            return;
        }

        if snapshot.format() == &DocumentFormat::TYPST {
            let existing_pages = self
                .doc_previews
                .get(doc_id)
                .is_some_and(|p| matches!(p, PreviewContent::Pages(_)));
            if !existing_pages {
                self.doc_previews
                    .insert(doc_id.clone(), PreviewContent::Compiling);
                if is_active {
                    self.preview = PreviewContent::Compiling;
                }
            }
            let doc_dir = snapshot.path().parent().map(Path::to_path_buf);
            let resolver: Arc<dyn WorkspaceFileResolver> =
                Arc::new(build_typst_resolver(workspace, doc_dir));
            let _ = self.runtime_handle.try_send(RuntimeCommand::Compile {
                document: snapshot,
                resolver,
            });
            return;
        }

        self.doc_previews
            .insert(doc_id.clone(), PreviewContent::Unsupported);
        if is_active {
            self.preview = PreviewContent::Unsupported;
        }
    }

    fn on_editor_changed(
        &mut self,
        pane_id: PaneId,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(doc_id) = self
            .pane_tree
            .active_tab_of(pane_id)
            .filter(|tab| tab.is_document())
            .map(|tab| tab.document_id().clone())
        else {
            return;
        };
        if let Some(workspace) = &mut self.workspace
            && let Some(buffer) = workspace.buffer_mut(&doc_id)
        {
            buffer.set_text(text);
            self.status_error = None;
            self.syncing_editor = true;
            for (other_pane, pe) in &self.pane_editors {
                if *other_pane != pane_id && pe.doc_id.as_ref() == Some(&doc_id) {
                    pe.editor.update(cx, |state, cx| {
                        state.set_value(text, window, cx);
                    });
                }
            }
            self.syncing_editor = false;
            let abs_path = self
                .workspace
                .as_ref()
                .map(|ws| ws.root().join(doc_id.as_str()));
            if let Some(path) = abs_path {
                self.notify_lsp_document(&path, text, false, cx);
            }
            if self.config.preview.auto_compile {
                let delay_ms = u64::from(self.config.preview.debounce_ms.clamp(20, 2000));
                let target_doc = doc_id.clone();
                self.preview_debounce_task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(delay_ms))
                        .await;
                    let _ = this.update(cx, |shell, cx| {
                        shell.refresh_preview_for_doc(&target_doc, cx);
                        cx.notify();
                    });
                }));
            }
            if self.config.editor.effective_auto_save_mode() == AutoSaveMode::AfterDelay {
                let delay_ms = u64::from(self.config.editor.auto_save_delay_ms.clamp(250, 10_000));
                self.autosave_task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(delay_ms))
                        .await;
                    let _ = this.update(cx, |shell, cx| {
                        shell.save_all_dirty_buffers(cx);
                    });
                }));
            }
            cx.notify();
        }
    }

    fn toggle_sidebar(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    fn toggle_preview(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.preview.mode == PreviewModePreference::IndependentTabs {
            self.open_preview_tab_for_focused(window, cx);
        } else {
            self.preview_open = !self.preview_open;
            cx.notify();
        }
    }

    fn toggle_app_menu(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.app_menu_open = !self.app_menu_open;
        if self.app_menu_open {
            self.branch_switcher_open = false;
            self.palette_open = false;
        }
        cx.notify();
    }

    fn close_app_menu(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.app_menu_open = false;
        cx.notify();
    }

    fn toggle_file_find(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.file_find_open = !self.file_find_open;
        if self.file_find_open {
            let placeholder = self.t(&LocalizedMessage::new(keys::EDITOR_FIND_PLACEHOLDER));
            self.file_find_input.update(cx, |state, cx| {
                state.set_placeholder(placeholder, window, cx);
                state.focus_handle(cx).focus(window, cx);
            });
        } else {
            self.file_find_query.clear();
        }
        cx.notify();
    }

    fn close_file_find(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.file_find_open = false;
        self.file_find_query.clear();
        cx.notify();
    }

    fn on_file_find_key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key.eq_ignore_ascii_case("escape") {
            self.file_find_open = false;
            self.file_find_query.clear();
            cx.notify();
        }
    }

    fn count_file_find_matches(&self) -> usize {
        let needle = self.file_find_query.trim().to_lowercase();
        if needle.is_empty() {
            return 0;
        }
        let active = self.active_doc();
        self.workspace
            .as_ref()
            .zip(active.as_ref())
            .and_then(|(ws, id)| ws.buffer(id))
            .map_or(0, |buf| buf.text().to_lowercase().matches(&needle).count())
    }

    fn sync_preview_scroll(&mut self, cx: &mut Context<Self>) {
        const EPSILON: f64 = 0.005;
        const ECHO_GUARD: std::time::Duration = std::time::Duration::from_millis(160);

        if !self.config.preview.sync_scroll
            || self.config.preview.mode != PreviewModePreference::FollowFocus
            || !self.preview_open
            || self.active_doc().is_none()
            || self.settings_open
        {
            return;
        }
        let Some(focused_editor) = self.focused_editor().cloned() else {
            return;
        };
        let (editor_y, editor_max) = {
            let state = focused_editor.read(cx);
            let viewport_h = state
                .visible_row_range()
                .zip(state.line_height())
                .map_or_else(
                    || f64::from(f32::from(self.preview_scroll.bounds().size.height)),
                    |(range, lh)| {
                        #[expect(clippy::cast_precision_loss)]
                        let rows = range.len() as f64;
                        rows * f64::from(f32::from(lh))
                    },
                );
            let content_h = state.content_height_f64();
            let max_scroll = (content_h - viewport_h).max(0.0);
            (-state.scroll_y_f64(), max_scroll)
        };
        let preview_y = f64::from(f32::from(-self.preview_scroll.offset().y));
        let preview_max = f64::from(f32::from(self.preview_scroll.max_offset().y)).max(0.0);

        if editor_max <= 1.0 && preview_max <= 1.0 {
            return;
        }

        let now = std::time::Instant::now();
        let editor_ratio = if editor_max > 1.0 {
            (editor_y / editor_max).clamp(0.0, 1.0)
        } else {
            self.last_editor_scroll_ratio
        };
        let preview_ratio = if preview_max > 1.0 {
            (preview_y / preview_max).clamp(0.0, 1.0)
        } else {
            self.last_preview_scroll_ratio
        };

        let editor_guarded = self
            .ignore_editor_sync_until
            .is_some_and(|until| now < until);
        let preview_guarded = self
            .ignore_preview_sync_until
            .is_some_and(|until| now < until);

        let editor_moved = (editor_ratio - self.last_editor_scroll_ratio).abs() > EPSILON;
        let preview_moved = (preview_ratio - self.last_preview_scroll_ratio).abs() > EPSILON;

        if preview_moved && !preview_guarded && editor_max > 1.0 {
            let target_y = -(preview_ratio * editor_max);
            focused_editor.update(cx, |state, cx| {
                state.set_scroll_y_f64(target_y, cx);
            });
            self.last_preview_scroll_ratio = preview_ratio;
            self.last_editor_scroll_ratio = preview_ratio;
            self.ignore_editor_sync_until = Some(now + ECHO_GUARD);
        } else if editor_moved && !editor_guarded && preview_max > 1.0 {
            let target_y = -(editor_ratio * preview_max);
            #[expect(clippy::cast_possible_truncation)]
            let target_px = px(target_y as f32);
            self.preview_scroll.set_offset(point(px(0.0), target_px));
            self.last_editor_scroll_ratio = editor_ratio;
            self.last_preview_scroll_ratio = editor_ratio;
            self.ignore_preview_sync_until = Some(now + ECHO_GUARD);
            cx.notify();
        } else {
            // Absorb stale/clamped echo while cooldown is active without bouncing back.
            if editor_guarded && editor_moved {
                self.last_editor_scroll_ratio = editor_ratio;
            }
            if preview_guarded && preview_moved {
                self.last_preview_scroll_ratio = preview_ratio;
            }
        }
    }

    fn open_new_project_modal(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.app_menu_open = false;
        self.new_project_open = true;
        self.new_project_error = None;
        let placeholder = self.t(&LocalizedMessage::new(keys::PROJECT_NEW_NAME_PLACEHOLDER));
        self.new_project_name_input.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx);
        });
        cx.notify();
    }

    fn close_new_project_modal(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.new_project_open = false;
        self.new_project_error = None;
        cx.notify();
    }

    fn on_new_project_key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape" {
            self.new_project_open = false;
            self.new_project_error = None;
            cx.notify();
        }
    }

    fn browse_new_project_dir(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.t(&LocalizedMessage::new(keys::PROJECT_NEW_LOCATION))),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |shell, cx| {
                    shell.new_project_parent_dir = dir;
                    shell.new_project_error = None;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn create_new_project(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_project_name_input.read(cx).value().to_string();
        let Some(template) = self.template_registry.find(&self.new_project_template_id) else {
            return;
        };
        match scaffold_project(
            &self.new_project_parent_dir,
            &name,
            template,
            self.new_project_init_git,
        ) {
            Ok(result) => {
                self.new_project_open = false;
                self.new_project_error = None;
                self.new_project_name_input.update(cx, |state, cx| {
                    state.set_value("", window, cx);
                });
                self.load_workspace(&result.root, window, cx);
                self.open_document_path(&result.entry_file, window, cx);
            }
            Err(err) => {
                self.new_project_error = Some(err.to_string());
                cx.notify();
            }
        }
    }

    fn toggle_terminal(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal_open = !self.terminal_open;
        if self.terminal_open {
            self.diagnostics_open = false;
            if self.bottom_terminals.is_empty() {
                self.spawn_bottom_terminal_tab(Some(window), cx);
            } else if let Some(tab) = self.bottom_terminals.get(self.active_bottom_terminal)
                && let Some(session) = self.pty_sessions.get(&tab.id)
            {
                session.focus_handle.focus(window, cx);
            }
        }
        cx.notify();
    }

    fn spawn_bottom_terminal_tab(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        self.next_terminal_seq += 1;
        let seq = self.next_terminal_seq;
        let id = format!("__bottom_terminal_{seq}__");
        let title = format!("Terminal {seq}");
        let ws_root = self
            .workspace
            .as_ref()
            .map(|ws| ws.root().to_path_buf())
            .unwrap_or_default();
        self.ensure_pty_session_for_thread(&id, &title, &ThreadKind::Terminal, ws_root, window, cx);
        self.bottom_terminals.push(BottomTerminalTab {
            id,
            title,
            splits: Vec::new(),
        });
        self.active_bottom_terminal = self.bottom_terminals.len().saturating_sub(1);
        self.terminal_open = true;
        self.diagnostics_open = false;
        cx.notify();
    }

    fn close_bottom_terminal_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.bottom_terminals.len() {
            return;
        }
        let removed = self.bottom_terminals.remove(idx);
        self.pty_sessions.remove(&removed.id);
        for split_id in removed.splits {
            self.pty_sessions.remove(&split_id);
        }
        if self.bottom_terminals.is_empty() {
            self.active_bottom_terminal = 0;
            self.terminal_open = false;
            self.terminal_zoomed = false;
        } else {
            self.active_bottom_terminal = self
                .active_bottom_terminal
                .min(self.bottom_terminals.len() - 1);
        }
        cx.notify();
    }

    fn split_active_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self
            .bottom_terminals
            .get(self.active_bottom_terminal)
            .cloned()
        else {
            return;
        };
        if tab.splits.len() >= 3 {
            for split_id in tab.splits {
                self.pty_sessions.remove(&split_id);
            }
            if let Some(entry) = self.bottom_terminals.get_mut(self.active_bottom_terminal) {
                entry.splits.clear();
            }
        } else {
            self.next_terminal_seq += 1;
            let split_id = format!("{}_split_{}", tab.id, self.next_terminal_seq);
            let split_title = format!("{} (Split)", tab.title);
            let ws_root = self
                .workspace
                .as_ref()
                .map(|ws| ws.root().to_path_buf())
                .unwrap_or_default();
            self.ensure_pty_session_for_thread(
                &split_id,
                &split_title,
                &ThreadKind::Terminal,
                ws_root,
                Some(window),
                cx,
            );
            if let Some(entry) = self.bottom_terminals.get_mut(self.active_bottom_terminal) {
                entry.splits.push(split_id);
            }
        }
        cx.notify();
    }

    fn open_center_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.next_terminal_seq += 1;
        let seq = self.next_terminal_seq;
        let id = format!("__center_terminal_{seq}__");
        let title = format!("Terminal {seq}");
        let ws_root = self
            .workspace
            .as_ref()
            .map(|ws| ws.root().to_path_buf())
            .unwrap_or_default();
        self.ensure_pty_session_for_thread(
            &id,
            &title,
            &ThreadKind::Terminal,
            ws_root,
            Some(window),
            cx,
        );
        self.pane_tree
            .open_tab(PaneTab::Terminal(DocumentId::new(id)));
        self.sync_pane_editors(window, cx);
        cx.notify();
    }

    #[expect(clippy::too_many_lines)]
    fn render_bottom_terminal_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let active_tab = self
            .bottom_terminals
            .get(self.active_bottom_terminal)
            .cloned()?;
        let has_split = !active_tab.splits.is_empty();

        let mut tabs_row = div().h_flex().items_center().gap_1().overflow_hidden();
        for (idx, tab) in self.bottom_terminals.iter().enumerate() {
            let is_active = idx == self.active_bottom_terminal;
            let tab_id = tab.id.clone();
            tabs_row = tabs_row.child(
                div()
                    .id(ElementId::Name(format!("bottom-term-tab-{idx}").into()))
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .px_2p5()
                    .py_1()
                    .rounded_t(cx.theme().radius)
                    .border_b_2()
                    .border_color(if is_active {
                        cx.theme().primary
                    } else {
                        cx.theme().background
                    })
                    .bg(if is_active {
                        cx.theme().secondary.opacity(0.28)
                    } else {
                        cx.theme().background
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().secondary.opacity(0.4)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active_bottom_terminal = idx;
                        if let Some(session) = this.pty_sessions.get(&tab_id) {
                            session.focus_handle.focus(window, cx);
                        }
                        cx.notify();
                    }))
                    .child(
                        Icon::new(LucideIcon::Terminal)
                            .xsmall()
                            .text_color(if is_active {
                                cx.theme().primary
                            } else {
                                cx.theme().muted_foreground
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if is_active {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_active {
                                cx.theme().foreground
                            } else {
                                cx.theme().muted_foreground
                            })
                            .child(tab.title.clone()),
                    )
                    .child(
                        Button::new(ElementId::Name(format!("bottom-term-close-{idx}").into()))
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::X)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_bottom_terminal_tab(idx, cx);
                            })),
                    ),
            );
        }

        let active_id_ctrlc = active_tab.id.clone();
        let active_id_restart = active_tab.id.clone();
        let header = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .pt_0p5()
            .border_t_1()
            .border_b_1()
            .border_color(cx.theme().border.opacity(0.55))
            .bg(cx.theme().background)
            .child(tabs_row)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_0p5()
                    .pb_0p5()
                    .child(
                        Button::new("bottom-term-ctrlc")
                            .ghost()
                            .xsmall()
                            .label("^C")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(s) = this.pty_sessions.get_mut(&active_id_ctrlc) {
                                    s.write_bytes(b"\x03");
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        Button::new("bottom-term-restart")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::RefreshCw)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.restart_pty_session(&active_id_restart, window, cx);
                            })),
                    )
                    .child(
                        Button::new("bottom-term-new")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::Plus)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.spawn_bottom_terminal_tab(Some(window), cx);
                            })),
                    )
                    .child(
                        Button::new("bottom-term-split-btn")
                            .ghost()
                            .xsmall()
                            .selected(has_split)
                            .icon(LucideIcon::Columns2)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.split_active_terminal(window, cx);
                            })),
                    )
                    .child(
                        Button::new("bottom-term-center-btn")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::PanelTop)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_center_terminal(window, cx);
                            })),
                    )
                    .child(
                        Button::new("bottom-term-zoom-btn")
                            .ghost()
                            .xsmall()
                            .selected(self.terminal_zoomed)
                            .icon(if self.terminal_zoomed {
                                LucideIcon::Minimize2
                            } else {
                                LucideIcon::Maximize2
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.terminal_zoomed = !this.terminal_zoomed;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("bottom-term-close-panel")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::X)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.terminal_open = false;
                                this.terminal_zoomed = false;
                                cx.notify();
                            })),
                    ),
            );

        let left_el =
            self.render_pty_session_element_with_header(&active_tab.id, false, window, cx)?;
        let body = if active_tab.splits.is_empty() {
            left_el
        } else {
            let mut split = h_resizable("bottom-term-split")
                .child(resizable_panel().child(div().size_full().overflow_hidden().child(left_el)));
            for split_id in &active_tab.splits {
                if let Some(el) =
                    self.render_pty_session_element_with_header(split_id, false, window, cx)
                {
                    split = split.child(
                        resizable_panel().child(div().size_full().overflow_hidden().child(el)),
                    );
                }
            }
            split.into_any_element()
        };

        Some(
            div()
                .size_full()
                .v_flex()
                .overflow_hidden()
                .child(header)
                .child(div().flex_1().min_h_0().overflow_hidden().child(body))
                .into_any_element(),
        )
    }

    fn toggle_diagnostics(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.diagnostics_open = !self.diagnostics_open;
        if self.diagnostics_open {
            self.terminal_open = false;
        }
        cx.notify();
    }

    fn open_branch_switcher(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let placeholder = self.t(&LocalizedMessage::new(keys::GIT_BRANCH_PLACEHOLDER));
        self.branches = GitCliProvider::new()
            .list_branches(workspace.root())
            .unwrap_or_default();
        self.branch_switcher_open = true;
        self.palette_open = false;
        self.branch_query.clear();
        self.branch_input.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx);
            state.set_value("", window, cx);
            state.focus_handle(cx).focus(window, cx);
        });
        cx.notify();
    }

    fn close_branch_switcher(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.branch_switcher_open = false;
        self.branch_query.clear();
        cx.notify();
    }

    fn on_branch_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key.eq_ignore_ascii_case("escape") {
            self.branch_switcher_open = false;
            self.branch_query.clear();
            cx.notify();
        }
    }

    fn switch_to_branch(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if GitCliProvider::new()
            .checkout_branch(workspace.root(), name)
            .is_ok()
        {
            self.branch_switcher_open = false;
            self.branch_query.clear();
            self.refresh_git_status(window, cx);
            cx.notify();
        }
    }

    fn create_new_branch(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if GitCliProvider::new()
            .create_branch(workspace.root(), name)
            .is_ok()
        {
            self.branch_switcher_open = false;
            self.branch_query.clear();
            self.refresh_git_status(window, cx);
            cx.notify();
        }
    }

    fn toggle_git_view(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar_open && self.sidebar_mode == SidebarMode::SourceControl {
            self.sidebar_mode = SidebarMode::Explorer;
        } else {
            self.sidebar_open = true;
            self.sidebar_mode = SidebarMode::SourceControl;
            self.refresh_git_status(window, cx);
        }
        cx.notify();
    }

    fn refresh_git_status(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = self.t(&LocalizedMessage::new(keys::GIT_COMMIT_PLACEHOLDER));
        self.commit_input.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx);
        });
        self.refresh_git_data(cx);
    }

    fn refresh_git_data(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            self.git_status = None;
            self.git_branch = None;
            self.commit_graph.clear();
            return;
        };
        let provider = GitCliProvider::new();
        let status = provider.status(workspace.root()).ok();
        self.git_branch = status
            .as_ref()
            .and_then(|s| s.branch().map(ToOwned::to_owned));
        self.git_status = status;
        let commits = provider
            .commit_log(workspace.root(), 100)
            .unwrap_or_default();
        self.commit_graph = layout_graph(commits);
        let authors: Vec<(String, String)> = self
            .commit_graph
            .iter()
            .take(40)
            .map(|row| {
                (
                    row.commit.author_name.clone(),
                    row.commit.author_email.clone(),
                )
            })
            .collect();
        for (name, email) in authors {
            self.ensure_avatar_loaded(&name, &email, cx);
        }
    }

    fn select_commit(&mut self, hash: &str, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let repo_root = workspace.root().to_path_buf();
        let hash = hash.to_owned();
        self.commit_load_generation = self.commit_load_generation.wrapping_add(1);
        let generation = self.commit_load_generation;
        self.commit_diff_status = CommitDiffStatus::Loading;
        self.pending_large_patch = None;
        self.active_diff = None;
        self.settings_open = false;
        self.selected_commit_file = None;
        self.diff_state.update(cx, |state, cx| {
            state.set_files(Vec::new(), cx);
        });
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { GitCliProvider::new().commit_metadata(&repo_root, &hash) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |shell, cx| {
                if shell.commit_load_generation != generation {
                    return;
                }
                let Ok(detail) = result else {
                    shell.commit_diff_status = CommitDiffStatus::Ready;
                    cx.notify();
                    return;
                };
                let first_file = detail.file_stats.first().map(|s| s.path.clone());
                let author_name = detail.summary.author_name.clone();
                let author_email = detail.summary.author_email.clone();
                shell.selected_commit = Some(detail);
                shell.ensure_avatar_loaded(&author_name, &author_email, cx);
                if let Some(first) = first_file {
                    shell.load_commit_patch_async(Some(first), false, cx);
                } else {
                    shell.commit_diff_status = CommitDiffStatus::Ready;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn select_commit_file(&mut self, file: Option<String>, cx: &mut Context<Self>) {
        self.load_commit_patch_async(file, false, cx);
    }

    fn load_large_commit_diff(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(patch) = self.pending_large_patch.take() else {
            return;
        };
        self.commit_diff_status = CommitDiffStatus::Loading;
        let generation = self.commit_load_generation;
        cx.notify();

        let parse_task = cx
            .background_executor()
            .spawn(async move { DiffFile::parse(&patch).unwrap_or_default() });
        cx.spawn(async move |this, cx| {
            let files = parse_task.await;
            let _ = this.update(cx, |shell, cx| {
                if shell.commit_load_generation != generation {
                    return;
                }
                shell.diff_state.update(cx, |state, cx| {
                    state.set_files(files, cx);
                });
                shell.commit_diff_status = CommitDiffStatus::Ready;
                cx.notify();
            });
        })
        .detach();
    }

    fn load_commit_patch_async(
        &mut self,
        file: Option<String>,
        allow_large: bool,
        cx: &mut Context<Self>,
    ) {
        let max_auto_patch_bytes = (self.config.git.large_patch_limit_kb.max(64) as usize) * 1024;

        let Some(detail) = self.selected_commit.clone() else {
            return;
        };
        let Some(workspace) = &self.workspace else {
            return;
        };
        let repo_root = workspace.root().to_path_buf();
        let hash = detail.summary.hash;
        self.commit_load_generation = self.commit_load_generation.wrapping_add(1);
        let generation = self.commit_load_generation;
        self.selected_commit_file.clone_from(&file);
        self.commit_diff_status = CommitDiffStatus::Loading;
        self.pending_large_patch = None;
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            let patch = if let Some(target) = file {
                GitCliProvider::new()
                    .commit_file_patch(&repo_root, &hash, &target)
                    .unwrap_or_default()
            } else {
                GitCliProvider::new()
                    .commit_detail(&repo_root, &hash)
                    .map(|d| d.patch)
                    .unwrap_or_default()
            };
            if !allow_large && patch.len() > max_auto_patch_bytes {
                return Err(patch);
            }
            Ok(DiffFile::parse(&patch).unwrap_or_default())
        });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |shell, cx| {
                if shell.commit_load_generation != generation {
                    return;
                }
                match result {
                    Ok(files) => {
                        shell.diff_state.update(cx, |state, cx| {
                            state.set_files(files, cx);
                        });
                        shell.commit_diff_status = CommitDiffStatus::Ready;
                    }
                    Err(large_patch) => {
                        let kb = large_patch.len() / 1024;
                        let size_label = SharedString::from(format!("{kb} KB"));
                        shell.pending_large_patch = Some(large_patch);
                        shell.diff_state.update(cx, |state, cx| {
                            state.set_files(Vec::new(), cx);
                        });
                        shell.commit_diff_status = CommitDiffStatus::LargeSkipped { size_label };
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ensure_typst_block_compiled(&mut self, key: String, source: &str, cx: &mut Context<Self>) {
        if self.typst_block_cache.contains_key(&key) {
            return;
        }
        let Some(workspace) = &self.workspace else {
            return;
        };
        let fg = cx.theme().foreground.to_rgb();
        let r = (fg.r.clamp(0.0, 1.0) * 255.0).round();
        let g = (fg.g.clamp(0.0, 1.0) * 255.0).round();
        let b = (fg.b.clamp(0.0, 1.0) * 255.0).round();
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let fg_hex = format!("#{:02x}{:02x}{:02x}", r as u8, g as u8, b as u8);

        let font_line = self
            .config
            .preview
            .font_family
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|family| {
                let escaped = family.replace('\\', "\\\\").replace('"', "\\\"");
                format!("font: \"{escaped}\", ")
            })
            .unwrap_or_default();
        let wrapped = format!(
            "#set page(width: 720pt, height: auto, margin: (x: 0pt, y: 4pt), fill: none)\n#set text({font_line}fill: rgb(\"{fg_hex}\"))\n{source}\n"
        );
        let active_doc = self.active_doc();
        let doc_dir = active_doc
            .as_ref()
            .and_then(|id| workspace.buffer(id))
            .and_then(|buf| buf.path().parent().map(Path::to_path_buf));
        let resolver = build_typst_resolver(workspace, doc_dir);
        let snapshot = DocumentSnapshot::new(
            DocumentId::new("__folio_inline__"),
            PathBuf::from("__folio_inline__.typ"),
            DocumentFormat::TYPST,
            0,
            wrapped,
        );

        Arc::make_mut(&mut self.typst_block_cache).insert(key.clone(), TypstBlockRender::Loading);

        let task = cx.background_executor().spawn(async move {
            let engine = TypstEngine::new();
            match engine.compile(&snapshot, &resolver) {
                Ok(compiled) => {
                    if let Some(page) = compiled.pages().first()
                        && let folio_core::RenderedContent::Svg(svg) = page.content()
                    {
                        Ok(Arc::new(gpui_kit::Image::from_bytes(
                            gpui_kit::ImageFormat::Svg,
                            svg.as_bytes().to_vec(),
                        )))
                    } else if let Some(first_diag) = compiled.diagnostics().first() {
                        Err(Ok(first_diag.message().clone()))
                    } else {
                        Err(Err("Typst produced no pages".to_owned()))
                    }
                }
                Err(err) => Err(Err(err.to_string())),
            }
        });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |shell, cx| {
                let entry = match result {
                    Ok(image) => TypstBlockRender::Rendered(image),
                    Err(Ok(msg)) => TypstBlockRender::Error(shell.t(&msg)),
                    Err(Err(text)) => TypstBlockRender::Error(SharedString::from(text)),
                };
                Arc::make_mut(&mut shell.typst_block_cache).insert(key, entry);
                cx.notify();
            });
        })
        .detach();
    }

    fn ensure_markdown_image_loaded(&mut self, url: &str, cx: &mut Context<Self>) {
        if self.markdown_image_cache.contains_key(url) {
            return;
        }
        let key = url.to_owned();
        self.markdown_image_cache
            .insert(key.clone(), AvatarEntry::Loading);
        let fetch_url = key.clone();
        let task = cx
            .background_executor()
            .spawn(async move { fetch_remote_image_cached(&fetch_url) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |shell, cx| {
                let entry = match result {
                    Some(img) => {
                        Arc::make_mut(&mut shell.markdown_remote_images)
                            .insert(key.clone(), Arc::clone(&img));
                        AvatarEntry::Loaded(img)
                    }
                    None => AvatarEntry::Missing,
                };
                shell.markdown_image_cache.insert(key, entry);
                cx.notify();
            });
        })
        .detach();
    }

    fn ensure_avatar_loaded(&mut self, author_name: &str, email: &str, cx: &mut Context<Self>) {
        if !self.config.git.fetch_remote_avatars {
            return;
        }
        let key = normalize_email(email);
        if key.is_empty() || self.avatar_cache.contains_key(&key) {
            return;
        }
        self.avatar_cache.insert(key.clone(), AvatarEntry::Loading);
        let name_owned = author_name.to_owned();
        let fetch_key = key.clone();
        let task = cx
            .background_executor()
            .spawn(async move { fetch_avatar_image(&name_owned, &fetch_key) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |shell, cx| {
                let entry = result.map_or(AvatarEntry::Missing, AvatarEntry::Loaded);
                shell.avatar_cache.insert(key, entry);
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_commit_files_collapsed(
        &mut self,
        _: &ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_files_collapsed = !self.commit_files_collapsed;
        cx.notify();
    }

    fn set_diff_mode(&mut self, mode: DiffMode, cx: &mut Context<Self>) {
        self.diff_state.update(cx, |state, cx| {
            state.set_mode(mode, cx);
        });
        cx.notify();
    }

    fn close_commit_detail(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.commit_load_generation = self.commit_load_generation.wrapping_add(1);
        self.selected_commit = None;
        self.selected_commit_file = None;
        self.commit_diff_status = CommitDiffStatus::Ready;
        self.pending_large_patch = None;
        cx.notify();
    }

    fn open_git_diff(&mut self, relative_path: &Path, staged: bool, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let diff = GitCliProvider::new()
            .diff_file(workspace.root(), relative_path, staged)
            .ok();
        let files = diff
            .as_ref()
            .and_then(|d| DiffFile::parse(d.patch()).ok())
            .unwrap_or_default();
        self.diff_state.update(cx, |state, cx| {
            state.set_files(files, cx);
        });
        self.selected_commit = None;
        self.settings_open = false;
        self.active_diff = Some(ActiveDiff {
            path: relative_path.to_path_buf(),
            staged,
            label: relative_path.to_string_lossy().into_owned().into(),
        });
        cx.notify();
    }

    fn close_git_diff(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.active_diff = None;
        cx.notify();
    }

    fn stage_git_file(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let _ = GitCliProvider::new().stage_file(workspace.root(), path);
        self.refresh_git_status(window, cx);
        cx.notify();
    }

    fn unstage_git_file(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let _ = GitCliProvider::new().unstage_file(workspace.root(), path);
        self.refresh_git_status(window, cx);
        cx.notify();
    }

    fn commit_git_changes(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let message = self.commit_input.read(cx).value().trim().to_owned();
        if message.is_empty() {
            return;
        }
        if GitCliProvider::new()
            .commit(workspace.root(), &message)
            .is_ok()
        {
            self.commit_input.update(cx, |state, cx| {
                state.set_value("", window, cx);
            });
            self.active_diff = None;
            self.refresh_git_status(window, cx);
            cx.notify();
        }
    }

    fn open_palette(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = self.t(&LocalizedMessage::new(keys::COMMAND_PALETTE_PLACEHOLDER));
        self.palette_open = true;
        self.palette_query.clear();
        self.palette_input.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx);
            state.set_value("", window, cx);
            state.focus_handle(cx).focus(window, cx);
        });
        cx.notify();
    }

    fn close_palette(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = false;
        self.palette_query.clear();
        cx.notify();
    }

    fn on_palette_key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key.eq_ignore_ascii_case("escape") {
            self.palette_open = false;
            self.palette_query.clear();
            cx.notify();
        }
    }

    fn execute_command(
        &mut self,
        command: PaletteCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette_open = false;
        self.palette_query.clear();
        let dummy = ClickEvent::default();
        match command {
            PaletteCommand::OpenFolder => self.prompt_open_folder(&dummy, window, cx),
            PaletteCommand::SaveDocument => self.save_active_document(&dummy, window, cx),
            PaletteCommand::ToggleSidebar => self.toggle_sidebar(&dummy, window, cx),
            PaletteCommand::TogglePreview => self.toggle_preview(&dummy, window, cx),
            PaletteCommand::ToggleDiagnostics => self.toggle_diagnostics(&dummy, window, cx),
            PaletteCommand::ToggleGitView => self.toggle_git_view(&dummy, window, cx),
            PaletteCommand::SwitchBranch => self.open_branch_switcher(&dummy, window, cx),
            PaletteCommand::ExportPdf => self.open_pdf_studio(&dummy, window, cx),
            PaletteCommand::OpenSettings => self.toggle_settings(&dummy, window, cx),
            PaletteCommand::ToggleTheme => self.toggle_theme(&dummy, window, cx),
            PaletteCommand::SwitchLocale => self.toggle_locale(&dummy, window, cx),
        }
    }

    fn persist_config(&self) {
        let _ = self.config.save_global();
    }

    fn toggle_settings(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_open && self.pending_theme_preview.is_some() {
            self.revert_theme_preview(window, cx);
        }
        if self.settings_open && self.pending_icon_theme_preview.is_some() {
            self.revert_icon_theme_preview(cx);
        }
        self.settings_open = !self.settings_open;
        if self.settings_open {
            self.active_diff = None;
        }
        cx.notify();
    }

    fn open_font_picker(
        &mut self,
        target: FontPickerTarget,
        anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_dropdown = None;
        self.font_picker_target = Some(target);
        self.font_picker_anchor = Some(anchor);
        self.font_filter_query.clear();
        let placeholder = self.t(&LocalizedMessage::new(keys::SEARCH_PLACEHOLDER));
        self.font_filter_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_placeholder(placeholder, window, cx);
        });
        cx.notify();
    }

    fn close_font_picker(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.font_picker_target = None;
        self.font_picker_anchor = None;
        cx.notify();
    }

    fn render_zed_select_trigger(
        id: &'static str,
        label: impl Into<SharedString>,
        is_open: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> impl IntoElement {
        div()
            .id(id)
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .min_w(px(140.0))
            .max_w(px(210.0))
            .px_2p5()
            .py_1()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(if is_open {
                cx.theme().primary
            } else {
                cx.theme().border
            })
            .bg(cx.theme().secondary)
            .text_xs()
            .text_color(cx.theme().foreground)
            .cursor_pointer()
            .hover(|s| {
                s.border_color(cx.theme().primary.opacity(0.65))
                    .bg(cx.theme().accent.opacity(0.4))
            })
            .on_click(on_click)
            .child(div().truncate().child(label.into()))
            .child(
                Icon::new(LucideIcon::ChevronsUpDown)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            )
    }

    #[expect(clippy::too_many_lines)]
    fn render_settings_dropdown(
        &self,
        dropdown: SettingsDropdown,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let viewport = window.viewport_size();
        let raw_anchor = match dropdown {
            SettingsDropdown::Language(p) | SettingsDropdown::Shell(p) => p,
        };
        let menu_w = 190.0;
        let menu_h = 150.0;
        let left = (f32::from(raw_anchor.x) - menu_w + 24.0)
            .clamp(12.0, (f32::from(viewport.width) - menu_w - 12.0).max(12.0));
        let top = (f32::from(raw_anchor.y) + 14.0)
            .clamp(12.0, (f32::from(viewport.height) - menu_h - 12.0).max(12.0));

        let mut list = div().w_full().v_flex().gap_0p5();
        match dropdown {
            SettingsDropdown::Language(_) => {
                let options = [
                    (UiLocale::Spanish, "Español"),
                    (UiLocale::English, "English"),
                ];
                for (idx, (loc, label)) in options.into_iter().enumerate() {
                    let selected = self.locale == loc;
                    list = list.child(
                        div()
                            .id(ElementId::Name(format!("settings-lang-opt-{idx}").into()))
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .px_2p5()
                            .py_1p5()
                            .rounded(cx.theme().radius)
                            .bg(if selected {
                                cx.theme().secondary
                            } else {
                                cx.theme().popover
                            })
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .cursor_pointer()
                            .hover(|s| s.bg(cx.theme().secondary))
                            .on_click(cx.listener(move |this, ev, win, cx| {
                                if this.locale != loc {
                                    this.toggle_locale(ev, win, cx);
                                }
                                this.settings_dropdown = None;
                                cx.notify();
                            }))
                            .child(label)
                            .children(selected.then(|| Icon::new(IconName::Check).xsmall())),
                    );
                }
            }
            SettingsDropdown::Shell(_) => {
                let options: &[(Option<&str>, &str)] = &[
                    (None, "System ($SHELL)"),
                    (Some("/bin/bash"), "/bin/bash"),
                    (Some("/bin/zsh"), "/bin/zsh"),
                    (Some("fish"), "fish"),
                ];
                for (idx, &(val, label)) in options.iter().enumerate() {
                    let selected = self.config.terminal.default_shell.as_deref() == val;
                    let owned = val.map(str::to_owned);
                    list = list.child(
                        div()
                            .id(ElementId::Name(format!("settings-shell-opt-{idx}").into()))
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .px_2p5()
                            .py_1p5()
                            .rounded(cx.theme().radius)
                            .bg(if selected {
                                cx.theme().secondary
                            } else {
                                cx.theme().popover
                            })
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .cursor_pointer()
                            .hover(|s| s.bg(cx.theme().secondary))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.config.terminal.default_shell.clone_from(&owned);
                                this.settings_dropdown = None;
                                this.persist_config();
                                cx.notify();
                            }))
                            .child(label)
                            .children(selected.then(|| Icon::new(IconName::Check).xsmall())),
                    );
                }
            }
        }

        div()
            .id("settings-dropdown-backdrop")
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings_dropdown = None;
                cx.notify();
            }))
            .child(
                div()
                    .id("settings-dropdown-menu")
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(menu_w))
                    .p_1p5()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(cx.theme().radius_lg)
                    .shadow_lg()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(list),
            )
    }

    fn apply_ui_typography_to_theme(&self, cx: &mut Context<Self>) {
        let size = px(f32::from(self.config.general.ui_font_size_px.clamp(11, 24)));
        let theme = Theme::global_mut(cx);
        theme.font_size = size;
        if let Some(ref family) = self.config.general.ui_font_family {
            theme.font_family = family.clone().into();
        }
    }

    fn apply_font_choice(&mut self, family: Option<String>, cx: &mut Context<Self>) {
        let Some(target) = self.font_picker_target.take() else {
            return;
        };
        match target {
            FontPickerTarget::UiSettings => {
                self.config.general.ui_font_family = family;
                if self.config.general.ui_font_family.is_none() {
                    let mode = cx.theme().mode;
                    Theme::change(mode, None, cx);
                    apply_folio_highlight_theme(cx, mode == ThemeMode::Dark);
                }
                self.apply_ui_typography_to_theme(cx);
                self.persist_config();
            }
            FontPickerTarget::EditorSettings => {
                self.config.editor.font_family = family;
                self.persist_config();
            }
            FontPickerTarget::AgentUiSettings => {
                self.config.agent.ui_font_family = family;
                self.persist_config();
            }
            FontPickerTarget::PreviewSettings => {
                self.config.preview.font_family = family;
                Arc::make_mut(&mut self.typst_block_cache).clear();
                self.persist_config();
                self.refresh_preview_for_active(cx);
            }
            FontPickerTarget::PreviewCodeSettings => {
                self.config.preview.code_font_family = family;
                self.persist_config();
                self.refresh_preview_for_active(cx);
            }
            FontPickerTarget::TerminalSettings => {
                self.config.terminal.font_family = family;
                self.persist_config();
            }
            FontPickerTarget::PdfStudio => {
                self.pdf_studio.config.font_family = family;
                self.recompile_pdf_studio(cx);
            }
        }
        cx.notify();
    }

    #[expect(clippy::too_many_lines)]
    fn render_font_picker_modal(
        &self,
        target: FontPickerTarget,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let query = self.font_filter_query.trim().to_lowercase();
        let active_family = match target {
            FontPickerTarget::UiSettings => self.config.general.ui_font_family.as_deref(),
            FontPickerTarget::EditorSettings => self.config.editor.font_family.as_deref(),
            FontPickerTarget::AgentUiSettings => self.config.agent.ui_font_family.as_deref(),
            FontPickerTarget::PreviewSettings => self.config.preview.font_family.as_deref(),
            FontPickerTarget::PreviewCodeSettings => {
                self.config.preview.code_font_family.as_deref()
            }
            FontPickerTarget::TerminalSettings => self.config.terminal.font_family.as_deref(),
            FontPickerTarget::PdfStudio => self.pdf_studio.config.font_family.as_deref(),
        };
        let default_label = self.t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION));

        let mut list = div().v_flex().gap_0p5().w_full();
        if query.is_empty() || default_label.to_lowercase().contains(&query) {
            let selected = active_family.is_none();
            list = list.child(
                div()
                    .id("font-choice-default")
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .bg(if selected {
                        cx.theme().secondary
                    } else {
                        cx.theme().popover
                    })
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .child(default_label)
                    .children(selected.then(|| Icon::new(IconName::Check).xsmall()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.apply_font_choice(None, cx);
                    })),
            );
        }

        let matches = available_font_families()
            .iter()
            .filter(|fam| query.is_empty() || fam.to_lowercase().contains(&query))
            .take(80);
        for (idx, fam) in matches.enumerate() {
            let selected = active_family == Some(fam.as_str());
            let choice = fam.clone();
            list = list.child(
                div()
                    .id(ElementId::Name(format!("font-choice-{idx}").into()))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .bg(if selected {
                        cx.theme().secondary
                    } else {
                        cx.theme().popover
                    })
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .child(div().truncate().child(SharedString::from(fam.clone())))
                    .children(selected.then(|| Icon::new(IconName::Check).xsmall()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_font_choice(Some(choice.clone()), cx);
                    })),
            );
        }

        let viewport = window.viewport_size();
        let drop_w = 270.0;
        let drop_h = 310.0;
        let anchor = self
            .font_picker_anchor
            .unwrap_or_else(|| point(px(f32::from(viewport.width) * 0.5), px(120.0)));
        let left = (f32::from(anchor.x) - drop_w + 28.0)
            .clamp(12.0, (f32::from(viewport.width) - drop_w - 12.0).max(12.0));
        let top = (f32::from(anchor.y) + 14.0)
            .clamp(12.0, (f32::from(viewport.height) - drop_h - 12.0).max(12.0));

        div()
            .id("font-picker-backdrop")
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .on_click(cx.listener(Self::close_font_picker))
            .child(
                div()
                    .id("font-picker-dialog")
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(drop_w))
                    .v_flex()
                    .gap_1p5()
                    .p_2()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(cx.theme().radius_lg)
                    .shadow_lg()
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(Input::new(&self.font_filter_input).small())
                    .child(
                        div()
                            .w_full()
                            .h(px(240.0))
                            .overflow_y_scrollbar()
                            .child(list),
                    ),
            )
    }

    fn close_settings(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = false;
        cx.notify();
    }

    fn open_pdf_studio(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let manifest = PdfProjectConfig::load_for_workspace(ws.root()).unwrap_or_default();
        let style_template = discover_style_template(ws.root(), manifest.style_template.as_deref());
        let (ordered, entry_typ, include_toc) =
            Self::build_pdf_studio_entries(ws, &manifest, style_template.as_ref());

        self.pdf_studio.entries = ordered;
        self.pdf_studio.style_template.clone_from(&style_template);
        self.pdf_studio.style_caps = style_template
            .as_deref()
            .and_then(|rel| {
                let id = DocumentId::from_path(rel);
                ws.buffer(&id)
                    .map(folio_workspace::DocumentBuffer::text)
                    .or_else(|| std::fs::read_to_string(ws.root().join(rel)).ok())
            })
            .map_or_else(StyleCapabilities::all, |src| inspect_style_typ(&src));
        self.pdf_studio.entry_typ = entry_typ;
        let mut config =
            Self::bundle_config_from_manifest(ws, &manifest, style_template.as_deref());
        config.include_toc = include_toc;
        self.pdf_studio.config = config;
        self.pdf_studio.open = true;
        self.pdf_studio.status_note = None;
        self.settings_open = false;
        self.app_menu_open = false;
        self.active_diff = None;
        self.selected_commit = None;
        self.recompile_pdf_studio(cx);
        cx.notify();
    }

    fn build_pdf_studio_entries(
        ws: &Workspace,
        manifest: &PdfProjectConfig,
        style_template: Option<&PathBuf>,
    ) -> (Vec<PdfBundleEntry>, Option<PathBuf>, bool) {
        let mut by_path: HashMap<PathBuf, bool> = HashMap::new();
        for entry in ws.entries() {
            if entry.format() == &DocumentFormat::TYPST {
                by_path.insert(entry.relative_path().to_path_buf(), false);
            }
        }

        let is_pandoc_template = |rel: &Path, is_md: bool| {
            !is_md
                && (rel
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .contains("template")
                    || std::fs::read_to_string(ws.root().join(rel))
                        .is_ok_and(|src| src.contains("$body$") || src.contains("$for(")))
        };

        by_path
            .retain(|rel, is_md| !is_pandoc_template(rel, *is_md) && style_template != Some(rel));

        let candidate_entry = discover_entry_typ(ws.root());
        let has_chapter_files = candidate_entry
            .as_ref()
            .is_some_and(|entry_rel| by_path.keys().any(|rel| rel != entry_rel));
        let entry_typ = candidate_entry.filter(|_| has_chapter_files);
        if let Some(entry_rel) = &entry_typ {
            by_path.remove(entry_rel);
        }

        let entry_parsed = entry_typ.as_ref().and_then(|entry_rel| {
            let entry_id = DocumentId::from_path(entry_rel);
            let src = ws
                .buffer(&entry_id)
                .map(folio_workspace::DocumentBuffer::text)
                .or_else(|| std::fs::read_to_string(ws.root().join(entry_rel)).ok())?;
            Some(parse_entry_typ(&src, entry_rel))
        });

        let has_entry_includes = entry_parsed
            .as_ref()
            .is_some_and(|parsed| !parsed.includes.is_empty());
        let has_saved_order = !manifest.files.is_empty() || has_entry_includes;

        let mut ordered = Vec::new();
        let mut toc_inserted = false;
        let mut include_toc = manifest.include_toc;
        if let Some(parsed) = &entry_parsed
            && !parsed.includes.is_empty()
        {
            include_toc = parsed.include_toc;
            toc_inserted = Self::push_entries_from_parsed(parsed, &mut by_path, &mut ordered);
        } else {
            for saved_rel in &manifest.files {
                if saved_rel == PDF_TOC_SENTINEL {
                    ordered.push(PdfBundleEntry {
                        relative_path: PathBuf::from(PDF_TOC_SENTINEL),
                        included: manifest.include_toc,
                        is_markdown: false,
                        is_toc: true,
                    });
                    toc_inserted = true;
                    continue;
                }
                let rel = PathBuf::from(saved_rel);
                if let Some(is_md) = by_path.remove(&rel) {
                    let included = !is_pandoc_template(&rel, is_md);
                    ordered.push(PdfBundleEntry {
                        relative_path: rel,
                        included,
                        is_markdown: is_md,
                        is_toc: false,
                    });
                }
            }
        }
        let mut remaining: Vec<_> = by_path.into_iter().collect();
        remaining.sort_by(|a, b| a.0.cmp(&b.0));
        for (rel, is_md) in remaining {
            let included = !has_saved_order && !is_pandoc_template(&rel, is_md);
            ordered.push(PdfBundleEntry {
                relative_path: rel,
                included,
                is_markdown: is_md,
                is_toc: false,
            });
        }
        if !toc_inserted {
            let pos = usize::from(!ordered.is_empty());
            ordered.insert(
                pos,
                PdfBundleEntry {
                    relative_path: PathBuf::from(PDF_TOC_SENTINEL),
                    included: include_toc,
                    is_markdown: false,
                    is_toc: true,
                },
            );
        }

        (ordered, entry_typ, include_toc)
    }

    fn push_entries_from_parsed(
        parsed: &folio_engine_typst::ParsedEntryTyp,
        by_path: &mut HashMap<PathBuf, bool>,
        ordered: &mut Vec<PdfBundleEntry>,
    ) -> bool {
        let mut toc_inserted = false;
        for (idx, inc_rel) in parsed.includes.iter().enumerate() {
            if parsed.include_toc && !toc_inserted && idx == parsed.toc_position {
                ordered.push(PdfBundleEntry {
                    relative_path: PathBuf::from(PDF_TOC_SENTINEL),
                    included: true,
                    is_markdown: false,
                    is_toc: true,
                });
                toc_inserted = true;
            }
            if let Some(is_md) = by_path.remove(inc_rel) {
                ordered.push(PdfBundleEntry {
                    relative_path: inc_rel.clone(),
                    included: true,
                    is_markdown: is_md,
                    is_toc: false,
                });
            }
        }
        if parsed.include_toc && !toc_inserted {
            ordered.push(PdfBundleEntry {
                relative_path: PathBuf::from(PDF_TOC_SENTINEL),
                included: true,
                is_markdown: false,
                is_toc: true,
            });
            toc_inserted = true;
        }
        toc_inserted
    }

    fn bundle_config_from_manifest(
        ws: &Workspace,
        manifest: &PdfProjectConfig,
        style_template: Option<&Path>,
    ) -> PdfBundleConfig {
        let mut config = PdfBundleConfig {
            paper: match manifest.paper.as_str() {
                "letter" => PaperSize::Letter,
                "legal" => PaperSize::Legal,
                _ => PaperSize::A4,
            },
            orientation: match manifest.orientation.as_str() {
                "landscape" => PageOrientation::Landscape,
                _ => PageOrientation::Portrait,
            },
            margin: match manifest.margin.as_str() {
                "narrow" => MarginPreset::Narrow,
                "wide" => MarginPreset::Wide,
                _ => MarginPreset::Normal,
            },
            page_break_between_files: manifest.page_break_between_files,
            show_page_numbers: manifest.show_page_numbers,
            include_toc: manifest.include_toc,
            font_family: manifest.font_family.clone(),
            font_size_tenths: manifest.font_size_tenths,
            leading_hundredths: manifest.leading_hundredths,
            justify: manifest.justify,
            accent_color: manifest.accent_color.clone(),
            text_color: manifest.text_color.clone(),
            heading_style: HeadingStyle::parse(&manifest.heading_style),
            callout_style: CalloutStyle::parse(&manifest.callout_style),
            show_header: manifest.show_header,
        };
        if let Some(style_rel) = style_template {
            let style_id = DocumentId::from_path(style_rel);
            let style_src = ws
                .buffer(&style_id)
                .map(folio_workspace::DocumentBuffer::text)
                .or_else(|| std::fs::read_to_string(ws.root().join(style_rel)).ok());
            if let Some(src) = style_src {
                parse_style_typ(&src, &mut config);
            }
        }
        config
    }

    fn close_pdf_studio(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.pdf_studio.open = false;
        let paths_to_sync: Vec<PathBuf> = [
            self.pdf_studio.style_template.clone(),
            self.pdf_studio.entry_typ.clone(),
        ]
        .into_iter()
        .flatten()
        .collect();
        if let Some(ws) = &self.workspace {
            self.syncing_editor = true;
            for rel in paths_to_sync {
                let doc_id = DocumentId::from_path(&rel);
                if let Some(text) = ws
                    .buffer(&doc_id)
                    .map(folio_workspace::DocumentBuffer::text)
                    .or_else(|| std::fs::read_to_string(ws.root().join(&rel)).ok())
                {
                    for pe in self.pane_editors.values() {
                        if pe.doc_id.as_ref() == Some(&doc_id) {
                            pe.editor.update(cx, |state, cx| {
                                state.set_value(&text, window, cx);
                            });
                        }
                    }
                }
            }
            self.syncing_editor = false;
        }
        cx.notify();
    }

    fn create_main_typ_for_pdf_studio(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let target_rel = if ws.root().join("typst").is_dir() {
            PathBuf::from("typst/main.typ")
        } else {
            PathBuf::from("main.typ")
        };
        let target_abs = ws.root().join(&target_rel);
        if !target_abs.exists() {
            if let Some(parent) = target_abs.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let title = ws.root().file_name().map_or_else(
                || "Document".to_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
            let starter = format!(
                "#set heading(numbering: \"1.\")\n\n= {title}\n\nStart writing your Typst document here.\n"
            );
            if std::fs::write(&target_abs, starter).is_err() {
                return;
            }
        }
        let _ = ws.refresh_index();
        let entries = ws
            .entries()
            .map(|entry| (entry.id().clone(), entry.relative_path().to_path_buf()))
            .chain(
                ws.asset_paths()
                    .map(|path| (DocumentId::from_path(path), path.clone())),
            );
        let tree = FileTree::from_entries(entries);
        self.expanded_dirs = tree.all_dir_paths();
        self.file_tree = tree;
        self.open_document_path(&target_rel, window, cx);
        self.open_pdf_studio(&ClickEvent::default(), window, cx);
    }

    fn persist_pdf_studio(&mut self) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let cfg = PdfProjectConfig {
            files: self
                .pdf_studio
                .entries
                .iter()
                .filter(|e| e.included)
                .map(|e| e.relative_path.to_string_lossy().into_owned())
                .collect(),
            paper: match self.pdf_studio.config.paper {
                PaperSize::A4 => "a4",
                PaperSize::Letter => "letter",
                PaperSize::Legal => "legal",
            }
            .to_owned(),
            orientation: match self.pdf_studio.config.orientation {
                PageOrientation::Portrait => "portrait",
                PageOrientation::Landscape => "landscape",
            }
            .to_owned(),
            margin: match self.pdf_studio.config.margin {
                MarginPreset::Normal => "normal",
                MarginPreset::Narrow => "narrow",
                MarginPreset::Wide => "wide",
            }
            .to_owned(),
            page_break_between_files: self.pdf_studio.config.page_break_between_files,
            show_page_numbers: self.pdf_studio.config.show_page_numbers,
            include_toc: self.pdf_studio.config.include_toc,
            font_family: self.pdf_studio.config.font_family.clone(),
            font_size_tenths: self.pdf_studio.config.font_size_tenths,
            style_template: self
                .pdf_studio
                .style_template
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            leading_hundredths: self.pdf_studio.config.leading_hundredths,
            justify: self.pdf_studio.config.justify,
            accent_color: self.pdf_studio.config.accent_color.clone(),
            text_color: self.pdf_studio.config.text_color.clone(),
            heading_style: self.pdf_studio.config.heading_style.as_str().to_owned(),
            callout_style: self.pdf_studio.config.callout_style.as_str().to_owned(),
            show_header: self.pdf_studio.config.show_header,
        };
        let _ = cfg.save_for_workspace(ws.root());
        self.sync_pdf_studio_templates();
    }

    fn sync_pdf_studio_templates(&mut self) {
        let Some(ws) = &mut self.workspace else {
            return;
        };

        if let Some(style_rel) = &self.pdf_studio.style_template {
            let style_abs = ws.root().join(style_rel);
            let style_id = DocumentId::from_path(style_rel);
            let existing = ws
                .buffer(&style_id)
                .map(folio_workspace::DocumentBuffer::text)
                .or_else(|| std::fs::read_to_string(&style_abs).ok());
            if let Some(src) = existing {
                let updated = update_style_typ(&src, &self.pdf_studio.config);
                if updated != src {
                    let _ = std::fs::write(&style_abs, &updated);
                    if let Some(buffer) = ws.buffer_mut(&style_id) {
                        buffer.set_text(&updated);
                        buffer.mark_saved();
                    }
                }
            }
        }

        if let Some(entry_rel) = &self.pdf_studio.entry_typ {
            let entry_abs = ws.root().join(entry_rel);
            let entry_id = DocumentId::from_path(entry_rel);
            let existing = ws
                .buffer(&entry_id)
                .map(folio_workspace::DocumentBuffer::text)
                .or_else(|| std::fs::read_to_string(&entry_abs).ok());
            if let Some(src) = existing {
                let mut ordered_includes = Vec::new();
                let mut toc_position = 0usize;
                let mut saw_toc = false;
                for entry in &self.pdf_studio.entries {
                    if entry.is_toc {
                        saw_toc = true;
                        continue;
                    }
                    if entry.included {
                        if !saw_toc {
                            toc_position += 1;
                        }
                        ordered_includes.push(entry.relative_path.clone());
                    }
                }
                let updated = update_entry_typ(
                    &src,
                    entry_rel,
                    &ordered_includes,
                    self.pdf_studio.config.include_toc,
                    toc_position,
                    self.pdf_studio.config.page_break_between_files,
                );
                if updated != src {
                    let _ = std::fs::write(&entry_abs, &updated);
                    if let Some(buffer) = ws.buffer_mut(&entry_id) {
                        buffer.set_text(&updated);
                        buffer.mark_saved();
                    }
                }
            }
        }
    }

    fn collect_pdf_bundle_items(&self) -> Vec<BundleItem> {
        let Some(ws) = &self.workspace else {
            return Vec::new();
        };
        if let Some(entry_rel) = &self.pdf_studio.entry_typ {
            let doc_id = DocumentId::from_path(entry_rel);
            if let Some(content) = ws
                .buffer(&doc_id)
                .map(folio_workspace::DocumentBuffer::text)
                .or_else(|| std::fs::read_to_string(ws.root().join(entry_rel)).ok())
            {
                return vec![BundleItem::File(BundleInputFile {
                    relative_path: entry_rel.clone(),
                    content,
                    is_markdown: false,
                })];
            }
        }
        self.pdf_studio
            .entries
            .iter()
            .filter(|entry| entry.included)
            .filter_map(|entry| {
                if entry.is_toc {
                    return Some(BundleItem::TableOfContents);
                }
                let doc_id = DocumentId::from_path(&entry.relative_path);
                let content = ws
                    .buffer(&doc_id)
                    .map(folio_workspace::DocumentBuffer::text)
                    .or_else(|| {
                        std::fs::read_to_string(ws.root().join(&entry.relative_path)).ok()
                    })?;
                Some(BundleItem::File(BundleInputFile {
                    relative_path: entry.relative_path.clone(),
                    content,
                    is_markdown: entry.is_markdown,
                }))
            })
            .collect()
    }

    fn recompile_pdf_studio(&mut self, cx: &mut Context<Self>) {
        self.persist_pdf_studio();
        self.pdf_studio.generation += 1;
        let generation = self.pdf_studio.generation;

        let Some(ws) = &self.workspace else {
            return;
        };
        let items = self.collect_pdf_bundle_items();
        if items.is_empty() {
            self.pdf_studio.debounce_task = None;
            self.pdf_studio.document = None;
            self.pdf_studio.page_count = 0;
            self.pdf_studio.clear_page_cache();
            self.pdf_studio.error = None;
            self.pdf_studio.compiling = false;
            cx.notify();
            return;
        }
        let resolver = build_typst_resolver(ws, None);
        let config = self.pdf_studio.config.clone();
        self.pdf_studio.compiling = true;
        self.pdf_studio.error = None;

        self.pdf_studio.debounce_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(120))
                .await;

            let result = cx
                .background_executor()
                .spawn(async move { compile_bundle_items(&items, &config, &resolver) })
                .await;

            let _ = this.update(cx, |shell, cx| {
                if shell.pdf_studio.generation != generation {
                    return;
                }
                shell.pdf_studio.compiling = false;
                shell.pdf_studio.clear_page_cache();
                match result {
                    Ok(doc) => {
                        let count = doc.page_count();
                        if count == 0 && !doc.diagnostics.is_empty() {
                            let error_diags: Vec<_> = doc
                                .diagnostics
                                .iter()
                                .filter(|d| d.severity() == Severity::Error)
                                .collect();
                            let source_diags: Vec<_> = if error_diags.is_empty() {
                                doc.diagnostics.iter().collect()
                            } else {
                                error_diags
                            };
                            let msgs: Vec<String> = source_diags
                                .into_iter()
                                .take(5)
                                .map(|d| {
                                    let base = shell.t(d.message()).to_string();
                                    let offset = d.span().start();
                                    if offset > 0 && offset <= doc.typst_source.len() {
                                        let prefix = &doc.typst_source[..offset];
                                        let line_no =
                                            prefix.bytes().filter(|&b| b == b'\n').count() + 1;
                                        let snippet = doc
                                            .typst_source
                                            .lines()
                                            .nth(line_no.saturating_sub(1))
                                            .unwrap_or("")
                                            .trim();
                                        format!("L{line_no}: {base} — {snippet}")
                                    } else {
                                        base
                                    }
                                })
                                .collect();
                            shell.pdf_studio.error = Some(msgs.join("\n"));
                            shell.pdf_studio.document = None;
                            shell.pdf_studio.page_count = 0;
                        } else {
                            shell.pdf_studio.error = None;
                            shell.pdf_studio.page_count = count;
                            shell.pdf_studio.document = Some(Arc::new(doc));
                        }
                    }
                    Err(err) => {
                        shell.pdf_studio.error = Some(err.to_string());
                        shell.pdf_studio.document = None;
                        shell.pdf_studio.page_count = 0;
                    }
                }
                cx.notify();
            });
        }));
    }

    fn request_pdf_pages(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let Some(doc) = self.pdf_studio.document.clone() else {
            return;
        };
        let total = self.pdf_studio.page_count;
        if total == 0 {
            return;
        }
        let generation = self.pdf_studio.generation;
        let pixel_per_pt = 1.5 * (f32::from(self.pdf_studio.zoom_pct) / 100.0);
        let start = range.start.saturating_sub(1);
        let end = (range.end + 1).min(total);

        for idx in start..end {
            if self.pdf_studio.page_cache.contains_key(&idx)
                || self.pdf_studio.in_flight_pages.contains(&idx)
            {
                continue;
            }
            self.pdf_studio.in_flight_pages.insert(idx);
            let doc_ref = Arc::clone(&doc);
            cx.spawn(async move |this, cx| {
                let png_opt = cx
                    .background_executor()
                    .spawn(async move { doc_ref.render_page_png(idx, pixel_per_pt) })
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    if shell.pdf_studio.generation != generation {
                        return;
                    }
                    shell.pdf_studio.in_flight_pages.remove(&idx);
                    if let Some(png) = png_opt {
                        let image = Arc::new(Image::from_bytes(ImageFormat::Png, png));
                        shell.pdf_studio.cache_page(idx, image);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn export_pdf_studio(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let items = self.collect_pdf_bundle_items();
        if items.is_empty() {
            return;
        }
        let outputs_dir = ws.root().join("outputs");
        let default_dir = if outputs_dir.is_dir() {
            outputs_dir
        } else {
            ws.root().to_path_buf()
        };
        let default_name = ws.root().file_name().map_or_else(
            || "document.pdf".to_owned(),
            |n| format!("{}.pdf", n.to_string_lossy()),
        );
        let resolver = build_typst_resolver(ws, None);
        let config = self.pdf_studio.config.clone();
        let receiver = cx.prompt_for_new_path(&default_dir, Some(&default_name));

        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(dest))) = receiver.await else {
                return;
            };
            let dest_for_msg = dest.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let engine = TypstEngine::new();
                    let bytes = export_bundle_items_pdf(&engine, &items, &config, &resolver)
                        .map_err(|err| err.to_string())?;
                    std::fs::write(&dest, bytes).map_err(|err| err.to_string())?;
                    Ok::<(), String>(())
                })
                .await;

            let _ = this.update(cx, |shell, cx| {
                match result {
                    Ok(()) => {
                        shell.pdf_studio.error = None;
                        let msg = shell.t(&LocalizedMessage::new(keys::PDF_EXPORT_SUCCESS)
                            .with_arg("path", dest_for_msg.to_string_lossy().into_owned()));
                        shell.pdf_studio.status_note = Some(msg.to_string());
                    }
                    Err(err) => {
                        shell.pdf_studio.error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_locale(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.locale = self.locale.toggle();
        self.active_catalog = self.locale.catalog();
        self.config.general.locale = match self.locale {
            UiLocale::English => LocalePreference::En,
            UiLocale::Spanish => LocalePreference::Es,
        };
        self.persist_config();
        cx.notify();
    }

    fn toggle_theme(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (next, pref) = if cx.theme().mode.is_dark() {
            (ThemeMode::Light, ThemePreference::Light)
        } else {
            (ThemeMode::Dark, ThemePreference::Dark)
        };
        self.config.general.theme = pref;
        self.config.general.theme_name = None;
        self.persist_config();
        Theme::change(next, Some(window), cx);
        self.apply_ui_typography_to_theme(cx);
        self.reload_active_icon_theme_for_appearance(cx);
        apply_folio_highlight_theme(cx, next == ThemeMode::Dark);
        Arc::make_mut(&mut self.typst_block_cache).clear();
        if self.config.preview.auto_compile {
            self.refresh_preview_for_active(cx);
        }
        cx.notify();
    }

    fn preview_theme_live(
        &mut self,
        name: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mode = if let Some(n) = name
            && let Some(cfg) = ThemeRegistry::global(cx).themes().get(n).cloned()
        {
            cfg.mode
        } else if cx.theme().mode.is_dark() {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        self.pending_theme_preview = name.map(str::to_owned);
        apply_named_or_mode_theme(name, mode, Some(window), cx);
        self.apply_ui_typography_to_theme(cx);
        cx.notify();
    }

    fn revert_theme_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_theme_preview = None;
        self.pending_theme_locked = false;
        let saved_mode = match self.config.general.theme {
            ThemePreference::Light => ThemeMode::Light,
            ThemePreference::Dark => ThemeMode::Dark,
        };
        apply_named_or_mode_theme(
            self.config.general.theme_name.as_deref(),
            saved_mode,
            Some(window),
            cx,
        );
        self.apply_ui_typography_to_theme(cx);
        cx.notify();
    }

    fn confirm_theme_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.pending_theme_preview.take();
        self.pending_theme_locked = false;
        if let Some(name) = chosen {
            self.select_theme(Some(name), window, cx);
        } else {
            cx.notify();
        }
    }

    fn select_theme(&mut self, name: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_theme_preview = None;
        self.pending_theme_locked = false;
        let mode = if let Some(ref n) = name
            && let Some(cfg) = ThemeRegistry::global(cx).themes().get(n.as_str()).cloned()
        {
            self.config.general.theme = if cfg.mode == ThemeMode::Dark {
                ThemePreference::Dark
            } else {
                ThemePreference::Light
            };
            cfg.mode
        } else if cx.theme().mode.is_dark() {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        self.config.general.theme_name = name;
        self.persist_config();
        apply_named_or_mode_theme(
            self.config.general.theme_name.as_deref(),
            mode,
            Some(window),
            cx,
        );
        self.apply_ui_typography_to_theme(cx);
        self.reload_active_icon_theme_for_appearance(cx);
        Arc::make_mut(&mut self.typst_block_cache).clear();
        if self.config.preview.auto_compile {
            self.refresh_preview_for_active(cx);
        }
        cx.notify();
    }

    // Required signature for `Context::listener`.
    #[expect(clippy::unused_self)]
    fn prompt_open_folder(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(root) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |shell, window, cx| {
                shell.load_workspace(&root, window, cx);
            });
        })
        .detach();
    }

    fn load_workspace(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(workspace) = Workspace::open(root) else {
            return;
        };

        let status = GitCliProvider::new().status(workspace.root()).ok();
        self.git_branch = status
            .as_ref()
            .and_then(|s| s.branch().map(ToOwned::to_owned));
        self.git_status = status;
        self.commit_graph = layout_graph(
            GitCliProvider::new()
                .commit_log(workspace.root(), 100)
                .unwrap_or_default(),
        );
        self.selected_commit = None;
        self.active_diff = None;
        self.pane_tree.clear();
        self.pane_editors.clear();
        self.pane_preview_scrolls.clear();
        self.doc_previews.clear();
        self.pending_editor_reloads.clear();
        self.diagnostics.clear();
        self.preview = PreviewContent::Empty;
        self.status_error = None;
        self.pty_sessions.retain(|k, _| {
            !k.starts_with("__bottom_terminal_") && !k.starts_with("__center_terminal_")
        });
        self.bottom_terminals.clear();
        self.active_bottom_terminal = 0;
        self.terminal_zoomed = false;
        self.workspace_watcher = WorkspaceWatcher::watch(workspace.root()).ok();
        self.watcher_task = self.workspace_watcher.as_ref().map(|_| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(300))
                        .await;
                    if this
                        .update(cx, |shell, cx| {
                            shell.poll_workspace_watcher(cx);
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
        });
        let report = inspect_workspace_structure(workspace.root());
        self.migration_banner_visible = !report.is_folio_compliant;
        self.agent_panel.skills = discover_skills(workspace.root());
        self.agent_panel.external_agents =
            detect_external_agents(&self.config.agent.external_agents);
        self.agent_panel
            .thread_store
            .register_workspace(workspace.root());
        self.agent_panel.thread_store.save_default();
        self.agent_panel.attached_files.clear();
        self.workspace = Some(workspace);
        if let Some(ws) = &self.workspace {
            let entries = ws
                .entries()
                .map(|entry| (entry.id().clone(), entry.relative_path().to_path_buf()))
                .chain(
                    ws.asset_paths()
                        .map(|path| (DocumentId::from_path(path), path.clone())),
                );
            let tree = FileTree::from_entries(entries);
            self.expanded_dirs = tree.all_dir_paths();
            self.file_tree = tree;
        }
        self.sidebar_open = true;

        let first_doc = self.workspace.as_ref().and_then(|ws| {
            ws.entries()
                .next()
                .map(|entry| entry.relative_path().to_path_buf())
        });
        if let Some(rel_path) = first_doc {
            self.open_document_path(&rel_path, window, cx);
        }

        cx.notify();
    }

    fn poll_workspace_watcher(&mut self, cx: &mut Context<Self>) {
        let Some(watcher) = &self.workspace_watcher else {
            return;
        };
        let events: Vec<WorkspaceEvent> = watcher.events().try_iter().collect();
        if events.is_empty() {
            return;
        }

        let mut needs_tree_refresh = false;
        let mut changed_paths = BTreeSet::new();
        for event in events {
            match event {
                WorkspaceEvent::Created(p) | WorkspaceEvent::Removed(p) => {
                    needs_tree_refresh = true;
                    changed_paths.insert(p);
                }
                WorkspaceEvent::Modified(p) => {
                    changed_paths.insert(p);
                }
            }
        }

        let mut reloaded_docs = Vec::new();
        let mut pdf_needs_recompile = false;
        if let Some(ws) = &mut self.workspace {
            if needs_tree_refresh {
                let _ = ws.refresh_index();
                let entries = ws
                    .entries()
                    .map(|entry| (entry.id().clone(), entry.relative_path().to_path_buf()))
                    .chain(
                        ws.asset_paths()
                            .map(|path| (DocumentId::from_path(path), path.clone())),
                    );
                self.file_tree = FileTree::from_entries(entries);
            }

            for rel in &changed_paths {
                let doc_id = DocumentId::from_path(rel);
                if ws.reload_clean_buffer(&doc_id) {
                    reloaded_docs.push(doc_id.clone());
                    self.pending_editor_reloads.insert(doc_id);
                }
                if self.pdf_studio.open && rel.extension().and_then(|e| e.to_str()) == Some("typ") {
                    pdf_needs_recompile = true;
                    if self.pdf_studio.style_template.as_deref() == Some(rel.as_path()) {
                        let style_src = ws
                            .buffer(&DocumentId::from_path(rel))
                            .map(folio_workspace::DocumentBuffer::text)
                            .or_else(|| std::fs::read_to_string(ws.root().join(rel)).ok());
                        if let Some(src) = style_src {
                            self.pdf_studio.style_caps = inspect_style_typ(&src);
                            parse_style_typ(&src, &mut self.pdf_studio.config);
                        }
                    }
                }
            }
        }

        for doc_id in reloaded_docs {
            if self.preview_open {
                self.refresh_preview_for_doc(&doc_id, cx);
            }
        }
        if pdf_needs_recompile {
            self.recompile_pdf_studio(cx);
        }
        self.refresh_git_data(cx);
        cx.notify();
    }

    fn flush_pending_editor_reloads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_editor_reloads.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.pending_editor_reloads);
        let Some(ws) = &self.workspace else {
            return;
        };
        self.syncing_editor = true;
        for doc_id in pending {
            if let Some(text) = ws
                .buffer(&doc_id)
                .map(folio_workspace::DocumentBuffer::text)
            {
                for pe in self.pane_editors.values() {
                    if pe.doc_id.as_ref() == Some(&doc_id) {
                        pe.editor.update(cx, |state, cx| {
                            state.set_value(&text, window, cx);
                        });
                    }
                }
            }
        }
        self.syncing_editor = false;
    }

    fn open_document_path(
        &mut self,
        relative_path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let Ok(doc_id) = workspace.open_document(relative_path) else {
            return;
        };
        self.active_diff = None;
        self.selected_commit = None;
        self.settings_open = false;
        self.status_error = None;
        let pane_id = self.pane_tree.open_tab(PaneTab::Document(doc_id));
        self.sync_pane_editors(window, cx);
        if let Some(tab) = self.pane_tree.active_tab_of(pane_id).cloned() {
            self.activate_pane_tab(pane_id, &tab, window, cx);
        } else {
            cx.notify();
        }
    }

    fn open_image_path(
        &mut self,
        relative_path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if !workspace.root().join(relative_path).is_file() {
            return;
        }
        self.active_diff = None;
        self.selected_commit = None;
        self.settings_open = false;
        self.status_error = None;
        let image_id = DocumentId::from_path(relative_path);
        self.pane_tree.open_tab(PaneTab::Image(image_id));
        self.sync_pane_editors(window, cx);
        cx.notify();
    }

    fn activate_pane_tab(
        &mut self,
        pane_id: PaneId,
        tab: &PaneTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.config.editor.effective_auto_save_mode(),
            AutoSaveMode::OnFocusChange | AutoSaveMode::AfterDelay
        ) {
            self.save_all_dirty_buffers(cx);
        }
        self.active_diff = None;
        self.selected_commit = None;
        self.settings_open = false;
        self.status_error = None;
        self.pane_tree.activate_tab(pane_id, tab);
        self.sync_pane_editors(window, cx);
        if !tab.is_image() {
            self.refresh_preview_for_doc(tab.document_id(), cx);
        }
        cx.notify();
    }

    fn close_pane_tab(
        &mut self,
        pane_id: PaneId,
        tab: &PaneTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if tab.is_terminal() {
            self.pty_sessions.remove(tab.document_id().as_str());
        }
        self.pane_tree.close_tab(pane_id, tab);
        self.sync_pane_editors(window, cx);
        if let Some(active) = self.active_doc() {
            self.refresh_preview_for_doc(&active, cx);
        } else {
            self.preview = PreviewContent::Empty;
            self.diagnostics.clear();
        }
        cx.notify();
    }

    fn handle_tab_drop(
        &mut self,
        drag: DraggedTab,
        target_pane: PaneId,
        placement: DropPlacement,
        insert_index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drag_split_target = None;
        let new_pane = self.pane_tree.drop_tab(
            drag.source_pane,
            drag.tab,
            target_pane,
            placement,
            insert_index,
        );
        self.sync_pane_editors(window, cx);
        if let Some(tab) = self.pane_tree.active_tab_of(new_pane).cloned() {
            self.refresh_preview_for_doc(tab.document_id(), cx);
        }
        cx.notify();
    }

    fn split_pane_action(
        &mut self,
        pane_id: PaneId,
        axis: SplitAxis,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(new_pane) = self.pane_tree.split_active(pane_id, axis) {
            self.sync_pane_editors(window, cx);
            if let Some(tab) = self.pane_tree.active_tab_of(new_pane).cloned() {
                self.refresh_preview_for_doc(tab.document_id(), cx);
            }
            cx.notify();
        }
    }

    fn open_preview_tab_for_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc_id) = self.active_doc() else {
            return;
        };
        let preview_tab = PaneTab::Preview(doc_id.clone());
        let focused = self.pane_tree.focused();
        let opened_pane = self.pane_tree.open_tab(preview_tab.clone());
        if Some(opened_pane) == focused {
            // Place the preview side-by-side when opened from the same code pane.
            let _ = self.pane_tree.drop_tab(
                opened_pane,
                preview_tab,
                opened_pane,
                DropPlacement::Right,
                None,
            );
        }
        self.sync_pane_editors(window, cx);
        self.refresh_preview_for_doc(&doc_id, cx);
        cx.notify();
    }

    fn sync_pane_editors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let valid_ids: BTreeSet<PaneId> = self.pane_tree.pane_ids().into_iter().collect();
        self.pane_editors.retain(|id, _| valid_ids.contains(id));
        self.pane_preview_scrolls
            .retain(|id, _| valid_ids.contains(id));

        for pane_id in valid_ids {
            let active_doc = self
                .pane_tree
                .active_tab_of(pane_id)
                .filter(|tab| tab.is_document())
                .map(|tab| tab.document_id().clone());

            let Some(doc_id) = active_doc else {
                continue;
            };

            let soft_wrap = self.config.editor.soft_wrap;
            self.pane_editors.entry(pane_id).or_insert_with(|| {
                let editor = cx.new(|cx| EditorState::new(window, cx).soft_wrap(soft_wrap));
                let sub = cx.subscribe_in(
                    &editor,
                    window,
                    move |this, entity, event: &InputEvent, window, cx| {
                        if matches!(event, InputEvent::Change) && !this.syncing_editor {
                            let text = entity.read(cx).value().to_string();
                            this.on_editor_changed(pane_id, &text, window, cx);
                        }
                    },
                );
                PaneEditor {
                    doc_id: None,
                    editor,
                    _sub: sub,
                }
            });

            let needs_load = self
                .pane_editors
                .get(&pane_id)
                .is_some_and(|pe| pe.doc_id.as_ref() != Some(&doc_id));
            if needs_load
                && let Some(workspace) = &self.workspace
                && let Some(buffer) = workspace.buffer(&doc_id)
            {
                let text = buffer.text();
                let format = buffer.format().clone();
                let doc_path = buffer.path().to_path_buf();
                if let Some(pe) = self.pane_editors.get_mut(&pane_id) {
                    self.syncing_editor = true;
                    let text_clone = text.clone();
                    pe.editor.update(cx, |state, cx| {
                        let lang = editor_language_for(&format, Some(&doc_path));
                        state.set_value(text, window, cx);
                        state.set_highlighter(lang, cx);
                    });
                    pe.doc_id = Some(doc_id.clone());
                    self.syncing_editor = false;
                    let abs_path = self
                        .workspace
                        .as_ref()
                        .map(|ws| ws.root().join(doc_id.as_str()));
                    if let Some(path) = abs_path {
                        self.notify_lsp_document(&path, &text_clone, false, cx);
                    }
                    self.sync_all_editor_diagnostics(cx);
                }
            }
        }
    }

    #[expect(dead_code)]
    fn auto_save_mode_label(&self) -> SharedString {
        match self.config.editor.effective_auto_save_mode() {
            AutoSaveMode::Off => {
                self.t(&LocalizedMessage::new(keys::SETTINGS_EDITOR_AUTO_SAVE_OFF))
            }
            AutoSaveMode::AfterDelay => self.t(&LocalizedMessage::new(
                keys::SETTINGS_EDITOR_AUTO_SAVE_AFTER_DELAY,
            )),
            AutoSaveMode::OnFocusChange => self.t(&LocalizedMessage::new(
                keys::SETTINGS_EDITOR_AUTO_SAVE_ON_FOCUS_CHANGE,
            )),
            AutoSaveMode::OnWindowChange => self.t(&LocalizedMessage::new(
                keys::SETTINGS_EDITOR_AUTO_SAVE_ON_WINDOW_CHANGE,
            )),
        }
    }

    fn toggle_auto_save(&mut self, cx: &mut Context<Self>) {
        let next = if self.config.editor.effective_auto_save_mode() == AutoSaveMode::Off {
            AutoSaveMode::AfterDelay
        } else {
            AutoSaveMode::Off
        };
        self.set_auto_save_mode(next, cx);
    }

    #[expect(dead_code)]
    fn cycle_auto_save_mode(&mut self, cx: &mut Context<Self>) {
        let next = match self.config.editor.effective_auto_save_mode() {
            AutoSaveMode::Off => AutoSaveMode::AfterDelay,
            AutoSaveMode::AfterDelay => AutoSaveMode::OnFocusChange,
            AutoSaveMode::OnFocusChange => AutoSaveMode::OnWindowChange,
            AutoSaveMode::OnWindowChange => AutoSaveMode::Off,
        };
        self.set_auto_save_mode(next, cx);
    }

    fn set_auto_save_mode(&mut self, next: AutoSaveMode, cx: &mut Context<Self>) {
        self.config.editor.auto_save_mode = next;
        self.config.editor.auto_save = next != AutoSaveMode::Off;
        if next == AutoSaveMode::Off {
            self.autosave_task = None;
        } else {
            self.save_all_dirty_buffers(cx);
        }
        self.persist_config();
        cx.notify();
    }

    fn save_all_dirty_buffers(&mut self, cx: &mut Context<Self>) {
        self.autosave_task = None;
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let dirty_ids = workspace.dirty_document_ids();
        if dirty_ids.is_empty() {
            return;
        }
        let mut saved_any = false;
        let mut first_error = None;
        for doc_id in dirty_ids {
            match workspace.save_document(&doc_id) {
                Ok(()) => saved_any = true,
                Err(err) if first_error.is_none() => first_error = Some(err.to_string()),
                Err(_) => {}
            }
        }
        if let Some(reason) = first_error {
            self.status_error = Some(
                self.t(&LocalizedMessage::new(keys::EDITOR_SAVE_FAILED).with_arg("reason", reason))
                    .to_string(),
            );
        } else if saved_any {
            self.status_error = None;
        }
        if saved_any && self.config.git.auto_refresh_on_save {
            self.refresh_git_data(cx);
            self.persist_active_agent_thread();
        }
        cx.notify();
    }

    fn save_active_document(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let active = self.active_doc();
        let (Some(workspace), Some(doc_id)) = (&mut self.workspace, &active) else {
            return;
        };
        match workspace.save_document(doc_id) {
            Ok(()) => {
                self.status_error = None;
                let abs_path = workspace.root().join(doc_id.as_str());
                let text = workspace
                    .buffer(doc_id)
                    .map(folio_workspace::DocumentBuffer::text)
                    .unwrap_or_default();
                self.notify_lsp_document(&abs_path, &text, true, cx);
            }
            Err(err) => {
                self.status_error = Some(
                    self.t(&LocalizedMessage::new(keys::EDITOR_SAVE_FAILED)
                        .with_arg("reason", err.to_string()))
                        .to_string(),
                );
            }
        }
        cx.notify();
    }

    fn active_is_dirty(&self) -> bool {
        let active = self.active_doc();
        self.workspace
            .as_ref()
            .zip(active.as_ref())
            .and_then(|(ws, id)| ws.buffer(id))
            .is_some_and(folio_workspace::DocumentBuffer::is_dirty)
    }

    fn active_format_label(&self) -> Option<String> {
        let active = self.active_doc();
        self.workspace
            .as_ref()
            .zip(active.as_ref())
            .and_then(|(ws, id)| ws.buffer(id))
            .map(|buf| buf.format().as_str().to_owned())
    }

    fn toggle_agent_panel(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.agent_panel.open = !self.agent_panel.open;
        if self.agent_panel.open
            && let Some(ws) = &self.workspace
        {
            self.agent_panel.skills = discover_skills(ws.root());
            self.agent_panel.external_agents =
                detect_external_agents(&self.config.agent.external_agents);
        }
        cx.notify();
    }

    fn persist_active_agent_thread(&mut self) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let ws_root = ws.root().to_path_buf();
        let thread = self.agent_panel.current_thread_mut();
        if thread.workspace_root.as_os_str().is_empty() {
            thread.workspace_root.clone_from(&ws_root);
        }
        let messages: Vec<(bool, String)> = thread
            .entries
            .iter()
            .filter_map(|e| match e {
                AgentChatEntry::User { text, .. } => Some((true, text.clone())),
                AgentChatEntry::Assistant(text) => Some((false, text.clone())),
                _ => None,
            })
            .collect();
        let persisted = PersistedThread {
            id: thread.id.clone(),
            workspace_root: thread.workspace_root.clone(),
            title: thread.title.clone(),
            kind: thread.kind.clone(),
            updated_epoch_secs: now_epoch_secs(),
            acp_session_id: thread.acp_session_id.clone(),
            messages,
        };
        self.agent_panel.thread_store.upsert_thread(persisted);
    }

    fn ensure_pty_session_for_thread(
        &mut self,
        thread_id: &str,
        title: &str,
        kind: &ThreadKind,
        ws_root: PathBuf,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let command = match kind {
            ThreadKind::FolioAgent | ThreadKind::AcpAgent { .. } => return,
            ThreadKind::Terminal => None,
            ThreadKind::ExternalAgent { command, .. } => Some(command.clone()),
        };

        if !self.pty_sessions.contains_key(thread_id) {
            let cwd = if ws_root.as_os_str().is_empty() {
                std::env::current_dir()
                    .or_else(|_| dirs::home_dir().ok_or(()))
                    .unwrap_or_else(|()| PathBuf::from("."))
            } else {
                ws_root
            };
            if let Ok(session) = PtyTerminalSession::spawn(thread_id, title, command, cwd, cx) {
                self.pty_sessions.insert(thread_id.to_owned(), session);
            }
        }

        if let Some(window) = window
            && let Some(session) = self.pty_sessions.get(thread_id)
        {
            session.focus_handle.focus(window, cx);
        }
    }

    fn restart_pty_session(
        &mut self,
        thread_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if thread_id.starts_with("__bottom_terminal_")
            || thread_id.starts_with("__center_terminal_")
        {
            let ws_root = self
                .workspace
                .as_ref()
                .map(|ws| ws.root().to_path_buf())
                .unwrap_or_default();
            self.pty_sessions.remove(thread_id);
            self.ensure_pty_session_for_thread(
                thread_id,
                "Terminal",
                &ThreadKind::Terminal,
                ws_root,
                Some(window),
                cx,
            );
            cx.notify();
            return;
        }
        let Some(thread) = self
            .agent_panel
            .threads
            .iter()
            .find(|t| t.id == thread_id)
            .cloned()
        else {
            return;
        };
        self.pty_sessions.remove(thread_id);
        self.ensure_pty_session_for_thread(
            &thread.id,
            &thread.title,
            &thread.kind,
            thread.workspace_root,
            Some(window),
            cx,
        );
        cx.notify();
    }

    fn render_pty_session_element(
        &self,
        session_id: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.render_pty_session_element_with_header(session_id, true, window, cx)
    }

    fn render_pty_session_element_with_header(
        &self,
        session_id: &str,
        show_header: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let tid_restart = session_id.to_owned();
        let tid_ctrl_c = tid_restart.clone();
        let tid_key = tid_restart.clone();
        let tid_down = tid_restart.clone();
        let tid_move = tid_restart.clone();
        let tid_up = tid_restart.clone();
        let tid_scroll = tid_restart.clone();

        let font_style = TerminalFontStyle {
            font_family: self
                .config
                .terminal
                .font_family
                .clone()
                .or_else(|| self.config.editor.font_family.clone())
                .map(Into::into),
            font_size_px: f32::from(self.config.terminal.font_size_px),
            font_weight: self.config.terminal.font_weight,
        };

        self.pty_sessions.get(session_id).map(|session| {
            session
                .render(
                    window,
                    show_header,
                    font_style,
                    move |this: &mut Self, win, cx| {
                        this.restart_pty_session(&tid_restart, win, cx);
                    },
                    move |this: &mut Self, _, cx| {
                        if let Some(s) = this.pty_sessions.get_mut(&tid_ctrl_c) {
                            s.write_bytes(b"\x03");
                            cx.notify();
                        }
                    },
                    move |this: &mut Self, event, _, cx| {
                        if let Some(s) = this.pty_sessions.get_mut(&tid_key)
                            && s.handle_key_down(event, cx)
                        {
                            cx.stop_propagation();
                            cx.notify();
                        }
                    },
                    move |this: &mut Self, event, win, cx| {
                        if let Some(s) = this.pty_sessions.get_mut(&tid_down) {
                            s.focus_handle.focus(win, cx);
                            s.start_selection(event);
                            cx.notify();
                        }
                    },
                    move |this: &mut Self, event, _, cx| {
                        if let Some(s) = this.pty_sessions.get_mut(&tid_move) {
                            s.update_selection(event);
                            cx.notify();
                        }
                    },
                    move |this: &mut Self, _, _cx| {
                        if let Some(s) = this.pty_sessions.get_mut(&tid_up) {
                            s.end_selection();
                        }
                    },
                    move |this: &mut Self, event, _, cx| {
                        let delta_y: f32 = event.delta.pixel_delta(px(18.0)).y.into();
                        let lines = if delta_y > 0.0 { 3 } else { -3 };
                        if let Some(s) = this.pty_sessions.get_mut(&tid_scroll) {
                            s.scroll_by(lines);
                            cx.notify();
                        }
                    },
                    cx,
                )
                .into_any_element()
        })
    }

    fn start_new_agent_thread_kind(
        &mut self,
        kind: &ThreadKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ws_root = self
            .workspace
            .as_ref()
            .map(|ws| ws.root().to_path_buf())
            .unwrap_or_default();
        let title = match kind {
            ThreadKind::FolioAgent => "New thread".to_owned(),
            ThreadKind::Terminal => "Terminal".to_owned(),
            ThreadKind::ExternalAgent { name, .. } | ThreadKind::AcpAgent { name, .. } => {
                name.clone()
            }
        };
        let thread = AgentThread::with_kind(ws_root.clone(), title.clone(), kind.clone());
        let thread_id = thread.id.clone();
        self.agent_panel.threads.push(thread);
        self.agent_panel.active_thread = self.agent_panel.threads.len().saturating_sub(1);
        self.agent_panel.new_thread_menu_open = false;
        self.agent_panel.threads_open = false;
        self.ensure_pty_session_for_thread(
            &thread_id,
            &title,
            kind,
            ws_root.clone(),
            Some(window),
            cx,
        );
        if let ThreadKind::AcpAgent { id, name } = kind {
            self.ensure_acp_session_for_thread(&thread_id, id, name, ws_root, cx);
        }
        self.persist_active_agent_thread();
        cx.notify();
    }

    fn start_agent_migration(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ws) = &mut self.workspace {
            let _ = scaffold_migration_skill(ws.root());
            let _ = ws.refresh_index();
            self.agent_panel.skills = discover_skills(ws.root());
        }
        self.migration_banner_visible = false;
        self.agent_panel.open = true;
        self.agent_panel.active_skill = Some("folio-project-migration".to_owned());
        self.agent_panel
            .threads
            .push(AgentThread::new("Migrate project to Folio"));
        self.agent_panel.active_thread = self.agent_panel.threads.len().saturating_sub(1);
        self.agent_prompt_input.update(cx, |state, cx| {
            state.set_value(
                "Analyze this workspace and restructure it into Folio's Docs-as-Code layout without losing content or assets.",
                window,
                cx,
            );
        });
        cx.notify();
    }

    #[expect(clippy::too_many_lines)]
    fn send_agent_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.agent_panel.running {
            return;
        }
        let prompt = self.agent_prompt_input.read(cx).value().trim().to_owned();
        if prompt.is_empty() && self.agent_panel.attached_files.is_empty() {
            return;
        }
        if let Some(player) = self.voice_player.take() {
            player.stop();
        }
        self.agent_panel.playing_audio_path = None;
        let ws_root = self.workspace.as_ref().map_or_else(
            || std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            |ws| ws.root().to_path_buf(),
        );

        self.agent_prompt_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.agent_panel.mention_query = None;
        self.agent_panel.slash_query = None;

        if let Some(cmd_name) = prompt.strip_prefix('/')
            && !cmd_name.contains(char::is_whitespace)
            && self.try_handle_local_slash_command(cmd_name, window, cx)
        {
            return;
        }

        let attached_files = std::mem::take(&mut self.agent_panel.attached_files);
        let active_skill = self.agent_panel.active_skill.as_ref().and_then(|name| {
            self.agent_panel
                .skills
                .iter()
                .find(|s| &s.name == name)
                .cloned()
        });

        let prior_messages: Vec<(bool, String)> = self
            .agent_panel
            .current_thread()
            .map(|t| {
                t.entries
                    .iter()
                    .filter_map(|e| match e {
                        AgentChatEntry::User { text, .. } => Some((true, text.clone())),
                        AgentChatEntry::Assistant(text) => Some((false, text.clone())),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();

        {
            let thread = self.agent_panel.current_thread_mut();
            if thread.entries.is_empty() {
                let short: String = prompt.chars().take(34).collect();
                thread.title = short;
            }
            thread.entries.push(AgentChatEntry::User {
                text: prompt.clone(),
                files: attached_files.clone(),
            });
        }

        let thread_kind = self
            .agent_panel
            .current_thread()
            .map(|t| t.kind.clone())
            .unwrap_or_default();

        if let ThreadKind::AcpAgent { id, name } = &thread_kind {
            let thread_id = self
                .agent_panel
                .current_thread()
                .map(|t| t.id.clone())
                .unwrap_or_default();
            self.ensure_acp_session_for_thread(&thread_id, id, name, ws_root, cx);
            if let Some(session) = self.acp_sessions.get(&thread_id) {
                self.agent_panel.running = true;
                self.agent_panel.pulse_tick = 0;
                self.agent_panel.turn_started_epoch = Some(now_epoch_secs());
                self.agent_cancel = Some(Arc::clone(&session.cancelled));
                session.send_prompt_with_attachments(prompt, attached_files);
            }
            cx.notify();
            return;
        }

        if !matches!(thread_kind, ThreadKind::FolioAgent) {
            return;
        }

        let extra_context = self.build_agent_extra_context(cx);
        self.agent_panel.attach_diagnostics = false;
        self.agent_panel.attach_selection = false;
        self.agent_panel.attach_git = false;
        self.agent_panel.model_picker_open = false;

        let req = AgentTurnRequest {
            workspace_root: ws_root,
            provider: self.resolve_agent_provider_config(),
            mode: self.agent_panel.mode,
            prior_messages,
            prompt,
            attached_files,
            extra_context,
            active_skill,
            available_skills: self.agent_panel.skills.clone(),
        };

        let (event_tx, event_rx) = std::sync::mpsc::channel();
        let (perm_tx, perm_rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.agent_event_rx = Some(event_rx);
        self.agent_perm_tx = Some(perm_tx);
        self.agent_cancel = Some(Arc::clone(&cancel));
        self.agent_panel.running = true;
        self.agent_panel.pulse_tick = 0;
        self.agent_panel.turn_started_epoch = Some(now_epoch_secs());

        std::thread::spawn(move || {
            run_agent_turn(&req, &event_tx, &perm_rx, &cancel);
        });

        self.agent_poll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(80))
                    .await;
                let keep_going = this.update(cx, Self::poll_agent_events).unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
        cx.notify();
    }

    #[expect(clippy::too_many_lines)]
    fn poll_agent_events(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(rx) = &self.agent_event_rx else {
            return false;
        };
        let events: Vec<AgentEvent> = rx.try_iter().collect();
        if events.is_empty() {
            if self.agent_panel.running {
                self.agent_panel.pulse_tick = self.agent_panel.pulse_tick.wrapping_add(1);
                cx.notify();
            }
            return self.agent_panel.running || !self.acp_sessions.is_empty();
        }

        let mut finished = false;
        for ev in events {
            match ev {
                AgentEvent::AcpReady {
                    session_id,
                    models,
                    current_model_id,
                    modes,
                    current_mode_id,
                    config_options,
                    tier,
                    capabilities,
                } => {
                    let thread = self.agent_panel.current_thread_mut();
                    thread.acp_connecting = false;
                    thread.acp_auth_prompt = None;
                    thread.acp_session_id = Some(session_id);
                    thread.acp_models = models;
                    thread.acp_current_model = current_model_id;
                    thread.acp_modes = modes;
                    thread.acp_current_mode = current_mode_id;
                    thread.acp_config_options = config_options;
                    thread.acp_tier = tier;
                    thread.acp_capabilities = capabilities;
                    self.agent_panel.running = false;
                    self.persist_active_agent_thread();
                }
                AgentEvent::AcpForked { session_id } => {
                    let thread = self.agent_panel.current_thread_mut();
                    thread.acp_session_id = Some(session_id.clone());
                    thread.entries.push(AgentChatEntry::Assistant(format!(
                        "Forked into new ACP session `{session_id}`."
                    )));
                    self.persist_active_agent_thread();
                }
                AgentEvent::AcpPlanUpdated(entries) => {
                    self.agent_panel.current_thread_mut().acp_plan = entries;
                }
                AgentEvent::AcpModeUpdated(mode_id) => {
                    self.agent_panel.current_thread_mut().acp_current_mode = Some(mode_id);
                }
                AgentEvent::AcpConfigOptionsUpdated(opts) => {
                    self.agent_panel.current_thread_mut().acp_config_options = opts;
                }
                AgentEvent::AcpUserDelta(delta) => {
                    let entries = &mut self.agent_panel.current_thread_mut().entries;
                    if let Some(AgentChatEntry::User { text: existing, .. }) = entries.last_mut() {
                        existing.push_str(&delta);
                    } else {
                        entries.push(AgentChatEntry::User {
                            text: delta,
                            files: Vec::new(),
                        });
                    }
                }
                AgentEvent::AcpSessionTitleUpdated(title) => {
                    self.agent_panel.current_thread_mut().title = title;
                }
                AgentEvent::AcpSessionsListed(sessions) => {
                    self.agent_panel.acp_remote_sessions = sessions;
                }
                AgentEvent::AcpAuthRequired {
                    agent_name,
                    methods,
                } => {
                    let thread = self.agent_panel.current_thread_mut();
                    thread.acp_connecting = false;
                    thread.acp_auth_prompt = Some((agent_name, methods));
                    self.agent_panel.running = false;
                }
                AgentEvent::AssistantDelta(delta) => {
                    let entries = &mut self.agent_panel.current_thread_mut().entries;
                    if let Some(AgentChatEntry::Assistant(existing)) = entries.last_mut() {
                        existing.push_str(&delta);
                    } else {
                        entries.push(AgentChatEntry::Assistant(delta));
                    }
                }
                AgentEvent::ThoughtDelta(delta) => {
                    let entries = &mut self.agent_panel.current_thread_mut().entries;
                    if let Some(AgentChatEntry::Thought { text, .. }) = entries.last_mut() {
                        text.push_str(&delta);
                    } else {
                        entries.push(AgentChatEntry::Thought {
                            text: delta,
                            collapsed: true,
                        });
                    }
                }
                AgentEvent::AcpCommandsUpdated(cmds) => {
                    self.agent_panel.current_thread_mut().acp_commands = cmds;
                }
                AgentEvent::TokenUsage {
                    input_tokens,
                    output_tokens,
                } => {
                    let thread = self.agent_panel.current_thread_mut();
                    thread.input_tokens = thread.input_tokens.saturating_add(input_tokens);
                    thread.output_tokens = thread.output_tokens.saturating_add(output_tokens);
                }
                AgentEvent::ToolStarted { id, name, summary } => {
                    self.agent_panel
                        .current_thread_mut()
                        .entries
                        .push(AgentChatEntry::ToolCall {
                            id,
                            name,
                            summary,
                            ok: None,
                            output: String::new(),
                            expanded: false,
                            diff: None,
                        });
                }
                AgentEvent::ToolFinished {
                    id,
                    ok,
                    output,
                    file_diff,
                    ..
                } => {
                    self.agent_panel.pending_permission = None;
                    for entry in self
                        .agent_panel
                        .current_thread_mut()
                        .entries
                        .iter_mut()
                        .rev()
                    {
                        if let AgentChatEntry::ToolCall {
                            id: cid,
                            ok: cok,
                            output: cout,
                            diff: cdiff,
                            ..
                        } = entry
                            && cid == &id
                        {
                            *cok = Some(ok);
                            *cout = output;
                            *cdiff = file_diff;
                            break;
                        }
                    }
                }
                AgentEvent::PermissionRequired { id, command } => {
                    self.agent_panel.pending_permission = Some((id, command));
                }
                AgentEvent::CheckpointUpdated(cp) => {
                    self.agent_panel.current_thread_mut().checkpoint = Some(cp);
                }
                AgentEvent::TurnFinished => {
                    let worked = self
                        .agent_panel
                        .turn_started_epoch
                        .map(|s| now_epoch_secs().saturating_sub(s));
                    self.agent_panel.current_thread_mut().last_worked_secs = worked;
                    self.agent_panel.running = false;
                    self.agent_panel.turn_started_epoch = None;
                    self.agent_panel.pending_permission = None;
                    finished = true;
                }
                AgentEvent::Error(err) => {
                    self.agent_panel.running = false;
                    self.agent_panel.turn_started_epoch = None;
                    self.agent_panel.pending_permission = None;
                    let thread = self.agent_panel.current_thread_mut();
                    thread.acp_connecting = false;
                    thread.entries.push(AgentChatEntry::Error(err));
                    finished = true;
                }
            }
        }

        if finished && let Some(ws) = &mut self.workspace {
            let _ = ws.refresh_index();
            let entries = ws
                .entries()
                .map(|entry| (entry.id().clone(), entry.relative_path().to_path_buf()))
                .chain(
                    ws.asset_paths()
                        .map(|path| (DocumentId::from_path(path), path.clone())),
                );
            self.file_tree = FileTree::from_entries(entries);
            let report = inspect_workspace_structure(ws.root());
            if report.is_folio_compliant {
                self.migration_banner_visible = false;
            }
            self.refresh_git_data(cx);
            self.persist_active_agent_thread();
        }

        cx.notify();
        let acp_active = !self.acp_sessions.is_empty();
        !finished || acp_active
    }

    #[expect(clippy::too_many_lines)]
    fn ensure_acp_session_for_thread(
        &mut self,
        thread_id: &str,
        agent_id: &str,
        agent_name: &str,
        ws_root: PathBuf,
        cx: &mut Context<Self>,
    ) {
        if self.acp_sessions.contains_key(thread_id) {
            return;
        }
        let Some(agent) = self
            .agent_panel
            .acp_registry
            .iter()
            .find(|a| a.id == agent_id)
            .cloned()
        else {
            self.agent_panel
                .current_thread_mut()
                .entries
                .push(AgentChatEntry::Error(format!(
                    "ACP agent '{agent_id}' not found in registry."
                )));
            return;
        };
        let Some(cmd) = resolve_installed_acp_command(&agent) else {
            self.agent_panel
                .current_thread_mut()
                .entries
                .push(AgentChatEntry::Error(format!(
                    "ACP agent '{}' is not installed. Install it in Settings → Agent.",
                    agent.name
                )));
            return;
        };

        let cwd = if ws_root.as_os_str().is_empty() {
            std::env::current_dir()
                .or_else(|_| dirs::home_dir().ok_or(()))
                .unwrap_or_else(|()| PathBuf::from("."))
        } else {
            ws_root
        };

        let resume_session_id = self
            .agent_panel
            .threads
            .iter_mut()
            .find(|t| t.id == thread_id)
            .and_then(|thread| {
                thread.acp_connecting = true;
                thread.acp_auth_prompt = None;
                thread.acp_session_id.clone()
            });

        let (event_tx, event_rx) = std::sync::mpsc::channel();
        let (perm_tx, perm_rx) = std::sync::mpsc::channel();
        self.agent_event_rx = Some(event_rx);
        self.agent_perm_tx = Some(perm_tx);

        let mcp_servers: Vec<serde_json::Value> = self
            .config
            .agent
            .mcp_servers
            .iter()
            .filter_map(|srv| {
                if let Some(url) = &srv.url {
                    Some(serde_json::json!({ "type": "http", "name": srv.name, "url": url }))
                } else {
                    srv.command.as_ref().map(|cmd| {
                        serde_json::json!({
                            "name": srv.name,
                            "command": cmd,
                            "args": srv.args,
                            "env": []
                        })
                    })
                }
            })
            .collect();
        let additional_directories: Vec<PathBuf> = self
            .config
            .agent
            .additional_directories
            .iter()
            .map(PathBuf::from)
            .collect();
        let options = AcpSessionOptions {
            resume_session_id,
            system_prompt_append: Some(
                "You are running inside Folio IDE. Respect the Folio workspace layout (src/, assets/, typst/, templates/, folio.toml) and verify Typst builds when editing .typ files."
                    .to_owned(),
            ),
            additional_directories,
            mcp_servers,
            auto_review: self.config.agent.auto_review,
        };
        let handle =
            AcpSessionHandle::spawn_with_options(cmd, &cwd, agent_name, options, event_tx, perm_rx);
        self.agent_cancel = Some(Arc::clone(&handle.cancelled));
        self.acp_sessions.insert(thread_id.to_owned(), handle);

        self.agent_poll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(80))
                    .await;
                let keep_going = this.update(cx, Self::poll_agent_events).unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
    }

    fn restore_agent_checkpoint(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let Some(cp) = self.agent_panel.current_thread_mut().checkpoint.take() else {
            return;
        };
        if restore_checkpoint(ws.root(), &cp).is_ok() {
            let _ = ws.refresh_index();
            let entries = ws
                .entries()
                .map(|entry| (entry.id().clone(), entry.relative_path().to_path_buf()))
                .chain(
                    ws.asset_paths()
                        .map(|path| (DocumentId::from_path(path), path.clone())),
                );
            self.file_tree = FileTree::from_entries(entries);
            self.refresh_git_data(cx);
            self.persist_active_agent_thread();
        }
        cx.notify();
    }

    fn render_migration_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_3()
            .py_1p5()
            .bg(cx.theme().secondary)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .child(Icon::new(LucideIcon::Sparkles).xsmall())
                    .child(self.t(&LocalizedMessage::new(keys::AGENT_MIGRATION_BANNER))),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Button::new("migration-banner-cta")
                            .primary()
                            .xsmall()
                            .label(self.t(&LocalizedMessage::new(keys::AGENT_MIGRATION_CTA)))
                            .on_click(cx.listener(Self::start_agent_migration)),
                    )
                    .child(
                        Button::new("migration-banner-dismiss")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.migration_banner_visible = false;
                                cx.notify();
                            })),
                    ),
            )
    }

    fn render_agent_dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let model_badge: SharedString = if self.config.agent.model.trim().is_empty() {
            self.config.agent.provider.clone().into()
        } else {
            self.config.agent.model.clone().into()
        };
        let labels = AgentPanelLabels {
            title: self.t(&LocalizedMessage::new(keys::AGENT_PANEL_TITLE)),
            send: self.t(&LocalizedMessage::new(keys::AGENT_SEND)),
            restore_checkpoint: self.t(&LocalizedMessage::new(keys::AGENT_RESTORE_CHECKPOINT)),
            model_badge,
        };
        let workspace_files: Vec<PathBuf> = self
            .workspace
            .as_ref()
            .map(|ws| {
                ws.entries()
                    .map(|e| e.relative_path().to_path_buf())
                    .collect()
            })
            .unwrap_or_default();

        let pty_terminal = if let Some(active) = self.agent_panel.current_thread().cloned()
            && matches!(
                active.kind,
                ThreadKind::Terminal | ThreadKind::ExternalAgent { .. }
            ) {
            self.ensure_pty_session_for_thread(
                &active.id,
                &active.title,
                &active.kind,
                active.workspace_root.clone(),
                None,
                cx,
            );
            self.render_pty_session_element(&active.id, window, cx)
        } else {
            None
        };

        let active_ws = self
            .workspace
            .as_ref()
            .map(folio_workspace::Workspace::root);

        let active_provider = AgentProviderKind::from_id(&self.config.agent.provider);
        let active_model = if self.config.agent.model.trim().is_empty() {
            active_provider.default_model().to_owned()
        } else {
            self.config.agent.model.clone()
        };
        let configured_providers = self.configured_agent_providers();
        let callbacks = Self::build_agent_panel_callbacks(cx);

        let mut panel_wrap = div().size_full().child(render_agent_panel(
            &self.agent_panel,
            &labels,
            &self.agent_prompt_input,
            &workspace_files,
            active_ws,
            active_provider,
            &active_model,
            &configured_providers,
            pty_terminal,
            callbacks,
            cx,
        ));
        if let Some(ref family) = self.config.agent.ui_font_family {
            panel_wrap = panel_wrap.font_family(family.clone());
        }
        if let Some(size_px) = self.config.agent.ui_font_size_px {
            panel_wrap = panel_wrap.text_size(px(f32::from(size_px)));
        }
        panel_wrap
    }

    fn configured_agent_providers(&self) -> Vec<AgentProviderKind> {
        let has_env = |kind: AgentProviderKind| -> bool {
            kind.env_var_name()
                .and_then(|v| std::env::var(v).ok())
                .is_some_and(|s| !s.trim().is_empty())
        };
        let mut out = Vec::new();
        if self
            .config
            .agent
            .gemini_api_key
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || has_env(AgentProviderKind::Gemini)
        {
            out.push(AgentProviderKind::Gemini);
        }
        if self
            .config
            .agent
            .openai_api_key
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || has_env(AgentProviderKind::OpenAi)
        {
            out.push(AgentProviderKind::OpenAi);
        }
        if self
            .config
            .agent
            .anthropic_api_key
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || has_env(AgentProviderKind::Anthropic)
        {
            out.push(AgentProviderKind::Anthropic);
        }
        if self
            .config
            .agent
            .openrouter_api_key
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || has_env(AgentProviderKind::OpenRouter)
        {
            out.push(AgentProviderKind::OpenRouter);
        }
        if self.config.agent.provider == AgentProviderKind::Ollama.id()
            || !self.agent_panel.discovered_models.is_empty()
        {
            out.push(AgentProviderKind::Ollama);
        }
        out
    }

    #[expect(clippy::too_many_lines)]
    fn build_agent_panel_callbacks(cx: &mut Context<Self>) -> AgentPanelCallbacks {
        let entity = cx.entity();
        let ent_sel = entity.clone();
        let ent_kind = entity.clone();
        let ent_perm = entity.clone();
        let ent_skill = entity.clone();
        let ent_attach = entity.clone();
        let ent_remove = entity.clone();
        let ent_pick_model = entity.clone();
        let ent_diff = entity.clone();
        let ent_auth_acp = entity.clone();
        let ent_acp_model = entity.clone();
        let ent_acp_mode = entity.clone();
        let ent_expand = entity.clone();
        let ent_slash = entity.clone();
        let ent_copy = entity.clone();
        let ent_work_group = entity.clone();
        let ent_acp_cfg = entity.clone();
        let ent_hover_model = entity.clone();
        let ent_hover_usage = entity.clone();
        let ent_resume_acp = entity.clone();
        let ent_preview_img = entity.clone();
        let ent_voice_play = entity;

        AgentPanelCallbacks {
            close: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.open = false;
                this.agent_panel.new_thread_menu_open = false;
                this.agent_panel.settings_menu_open = false;
                cx.notify();
            })),
            open_settings: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.new_thread_menu_open = false;
                this.agent_panel.settings_menu_open = false;
                this.settings_category = SettingsCategory::Agent;
                this.agent_settings_tab = AgentSettingsTab::AcpRegistry;
                this.settings_open = true;
                cx.notify();
            })),
            toggle_threads: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.threads_open = !this.agent_panel.threads_open;
                this.agent_panel.new_thread_menu_open = false;
                this.agent_panel.settings_menu_open = false;
                cx.notify();
            })),
            toggle_new_menu: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.new_thread_menu_open = !this.agent_panel.new_thread_menu_open;
                this.agent_panel.settings_menu_open = false;
                cx.notify();
            })),
            start_thread_kind: Box::new(move |kind: ThreadKind, win, app| {
                ent_kind.update(app, |this, cx| {
                    this.start_new_agent_thread_kind(&kind, win, cx);
                });
            }),
            select_persisted_thread: Box::new(move |id: String, win, app| {
                ent_sel.update(app, |this, cx| {
                    this.select_persisted_agent_thread(&id, win, cx);
                });
            }),
            send_or_stop: Box::new(cx.listener(|this, _, window, cx| {
                if this.agent_panel.running {
                    let tid = this
                        .agent_panel
                        .current_thread()
                        .map(|t| t.id.clone())
                        .unwrap_or_default();
                    if let Some(session) = this.acp_sessions.get(&tid) {
                        session.cancel();
                    } else if let Some(cancel) = &this.agent_cancel {
                        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                } else {
                    this.send_agent_prompt(window, cx);
                }
            })),
            restore_checkpoint: Box::new(cx.listener(Self::restore_agent_checkpoint)),
            respond_permission: Box::new(move |allowed: bool, _, app| {
                ent_perm.update(app, |this, cx| {
                    if let Some(tx) = &this.agent_perm_tx {
                        let _ = tx.send(allowed);
                    }
                    this.agent_panel.pending_permission = None;
                    cx.notify();
                });
            }),
            toggle_skill: Box::new(move |name: String, _, app| {
                ent_skill.update(app, |this, cx| {
                    if this.agent_panel.active_skill.as_deref() == Some(name.as_str()) {
                        this.agent_panel.active_skill = None;
                    } else {
                        this.agent_panel.active_skill = Some(name);
                    }
                    cx.notify();
                });
            }),
            attach_file: Box::new(move |path: PathBuf, window, app| {
                ent_attach.update(app, |this, cx| {
                    if !this.agent_panel.attached_files.contains(&path) {
                        this.agent_panel.attached_files.push(path);
                    }
                    this.agent_panel.mention_query = None;
                    let current = this.agent_prompt_input.read(cx).value().to_string();
                    if let Some(at_pos) = current.rfind('@') {
                        let trimmed = current[..at_pos].to_owned();
                        this.agent_prompt_input.update(cx, |state, cx| {
                            state.set_value(&trimmed, window, cx);
                        });
                    }
                    cx.notify();
                });
            }),
            remove_attached_file: Box::new(move |idx: usize, _, app| {
                ent_remove.update(app, |this, cx| {
                    if idx < this.agent_panel.attached_files.len() {
                        this.agent_panel.attached_files.remove(idx);
                        cx.notify();
                    }
                });
            }),
            toggle_mode: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.mode = match this.agent_panel.mode {
                    AgentMode::Write => AgentMode::Ask,
                    AgentMode::Ask => AgentMode::Write,
                };
                cx.notify();
            })),
            toggle_model_picker: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.model_picker_open = !this.agent_panel.model_picker_open;
                this.agent_panel.mode_picker_open = false;
                this.agent_panel.hovered_acp_model_id = None;
                this.agent_panel.hovered_usage = false;
                if this.agent_panel.model_picker_open {
                    if let Some(ThreadKind::AcpAgent { id, .. }) =
                        this.agent_panel.current_thread().map(|t| t.kind.clone())
                    {
                        this.refresh_acp_usage(&id, cx);
                    } else if matches!(
                        AgentProviderKind::from_id(&this.config.agent.provider),
                        AgentProviderKind::Ollama
                    ) {
                        this.refresh_agent_discovered_models(cx);
                    }
                }
                cx.notify();
            })),
            select_provider_model: Box::new(move |provider, model, _, app| {
                ent_pick_model.update(app, |this, cx| {
                    provider.id().clone_into(&mut this.config.agent.provider);
                    this.config.agent.model = model;
                    this.agent_panel.model_picker_open = false;
                    this.agent_panel.discovered_models.clear();
                    this.persist_config();
                    cx.notify();
                });
            }),
            toggle_diagnostics_ctx: Box::new(cx.listener(|this, _, window, cx| {
                this.agent_panel.attach_diagnostics = !this.agent_panel.attach_diagnostics;
                this.agent_panel.mention_query = None;
                let current = this.agent_prompt_input.read(cx).value().to_string();
                if let Some(at_pos) = current.rfind('@') {
                    let trimmed = current[..at_pos].to_owned();
                    this.agent_prompt_input.update(cx, |state, cx| {
                        state.set_value(&trimmed, window, cx);
                    });
                }
                cx.notify();
            })),
            toggle_selection_ctx: Box::new(cx.listener(|this, _, window, cx| {
                this.agent_panel.attach_selection = !this.agent_panel.attach_selection;
                this.agent_panel.mention_query = None;
                let current = this.agent_prompt_input.read(cx).value().to_string();
                if let Some(at_pos) = current.rfind('@') {
                    let trimmed = current[..at_pos].to_owned();
                    this.agent_prompt_input.update(cx, |state, cx| {
                        state.set_value(&trimmed, window, cx);
                    });
                }
                cx.notify();
            })),
            open_tool_diff: Box::new(move |rel, before, after, _, app| {
                ent_diff.update(app, |this, cx| {
                    this.open_agent_tool_diff(&rel, &before, &after, cx);
                });
            }),
            compact_thread: Box::new(cx.listener(|this, _, _, cx| {
                this.compact_active_agent_thread(cx);
            })),
            authenticate_acp: Box::new(move |method_id: String, _, app| {
                ent_auth_acp.update(app, |this, cx| {
                    let tid = this
                        .agent_panel
                        .current_thread()
                        .map(|t| t.id.clone())
                        .unwrap_or_default();
                    if let Some(session) = this.acp_sessions.get(&tid) {
                        let thread = this.agent_panel.current_thread_mut();
                        thread.acp_connecting = true;
                        thread.acp_auth_prompt = None;
                        session.authenticate(method_id);
                        cx.notify();
                    }
                });
            }),
            login_acp_terminal: Box::new(cx.listener(|this, _, win, cx| {
                this.start_new_agent_thread_kind(&ThreadKind::Terminal, win, cx);
            })),
            select_acp_model: Box::new(move |model_id: String, _, app| {
                ent_acp_model.update(app, |this, cx| {
                    let tid = this
                        .agent_panel
                        .current_thread()
                        .map(|t| t.id.clone())
                        .unwrap_or_default();
                    if let Some(session) = this.acp_sessions.get(&tid) {
                        session.set_model(model_id.clone());
                    }
                    this.agent_panel.current_thread_mut().acp_current_model = Some(model_id);
                    this.agent_panel.model_picker_open = false;
                    cx.notify();
                });
            }),
            toggle_mode_picker: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.mode_picker_open = !this.agent_panel.mode_picker_open;
                if this.agent_panel.mode_picker_open {
                    this.agent_panel.model_picker_open = false;
                    this.agent_panel.mention_query = None;
                    this.agent_panel.slash_query = None;
                }
                cx.notify();
            })),
            select_acp_mode: Box::new(move |mode_id: String, _, app| {
                ent_acp_mode.update(app, |this, cx| {
                    let tid = this
                        .agent_panel
                        .current_thread()
                        .map(|t| t.id.clone())
                        .unwrap_or_default();
                    if let Some(session) = this.acp_sessions.get(&tid) {
                        session.set_mode(mode_id.clone());
                    }
                    this.agent_panel.current_thread_mut().acp_current_mode = Some(mode_id);
                    this.agent_panel.mode_picker_open = false;
                    cx.notify();
                });
            }),
            toggle_entry_expand: Box::new(move |idx: usize, _, app| {
                ent_expand.update(app, |this, cx| {
                    if let Some(entry) = this.agent_panel.current_thread_mut().entries.get_mut(idx)
                    {
                        match entry {
                            AgentChatEntry::Thought { collapsed, .. } => *collapsed = !*collapsed,
                            AgentChatEntry::ToolCall { expanded, .. } => *expanded = !*expanded,
                            _ => {}
                        }
                        cx.notify();
                    }
                });
            }),
            toggle_git_ctx: Box::new(cx.listener(|this, _, window, cx| {
                this.agent_panel.attach_git = !this.agent_panel.attach_git;
                this.agent_panel.mention_query = None;
                let current = this.agent_prompt_input.read(cx).value().to_string();
                if let Some(at_pos) = current.rfind('@') {
                    let trimmed = current[..at_pos].to_owned();
                    this.agent_prompt_input.update(cx, |state, cx| {
                        state.set_value(&trimmed, window, cx);
                    });
                }
                cx.notify();
            })),
            run_slash_command: Box::new(move |cmd_name: String, window, app| {
                ent_slash.update(app, |this, cx| {
                    this.agent_panel.slash_query = None;
                    if this.try_handle_local_slash_command(&cmd_name, window, cx) {
                        this.agent_prompt_input.update(cx, |state, cx| {
                            state.set_value("", window, cx);
                        });
                    } else {
                        this.agent_prompt_input.update(cx, |state, cx| {
                            state.set_value(format!("/{cmd_name} "), window, cx);
                        });
                    }
                    cx.notify();
                });
            }),
            copy_text: Box::new(move |text: String, _, app| {
                ent_copy.update(app, |_, cx| {
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                });
            }),
            toggle_work_group: Box::new(move |group_start: usize, _, app| {
                ent_work_group.update(app, |this, cx| {
                    let set = &mut this.agent_panel.current_thread_mut().expanded_work_groups;
                    if !set.remove(&group_start) {
                        set.insert(group_start);
                    }
                    cx.notify();
                });
            }),
            toggle_attach_menu: Box::new(cx.listener(|this, _, _, cx| {
                if this.agent_panel.mention_query.is_some() {
                    this.agent_panel.mention_query = None;
                } else {
                    this.agent_panel.mention_query = Some(String::new());
                    this.agent_panel.mention_selected_idx = 0;
                }
                this.agent_panel.slash_query = None;
                this.agent_panel.model_picker_open = false;
                this.agent_panel.mode_picker_open = false;
                cx.notify();
            })),
            set_acp_config_option: Box::new(move |config_id: String, value: String, _, app| {
                ent_acp_cfg.update(app, |this, cx| {
                    let tid = this
                        .agent_panel
                        .current_thread()
                        .map(|t| t.id.clone())
                        .unwrap_or_default();
                    if let Some(session) = this.acp_sessions.get(&tid) {
                        session.set_config_option(config_id.clone(), value.clone());
                    }
                    let thread = this.agent_panel.current_thread_mut();
                    if let Some(opt) = thread
                        .acp_config_options
                        .iter_mut()
                        .find(|o| o.id == config_id)
                    {
                        opt.current_value = value;
                    }
                    if config_id == "model" || config_id == "thought_level" {
                        this.agent_panel.model_picker_open = false;
                        this.agent_panel.hovered_acp_model_id = None;
                        this.agent_panel.hovered_usage = false;
                    } else if config_id == "mode" {
                        this.agent_panel.mode_picker_open = false;
                    }
                    cx.notify();
                });
            }),
            hover_acp_model: Box::new(move |model_id: Option<String>, _, app| {
                ent_hover_model.update(app, |this, cx| {
                    if this.agent_panel.hovered_acp_model_id != model_id
                        || (model_id.is_some() && this.agent_panel.hovered_usage)
                    {
                        this.agent_panel.hovered_acp_model_id = model_id;
                        if this.agent_panel.hovered_acp_model_id.is_some() {
                            this.agent_panel.hovered_usage = false;
                        }
                        cx.notify();
                    }
                });
            }),
            hover_usage: Box::new(move |hovered: bool, _, app| {
                ent_hover_usage.update(app, |this, cx| {
                    if this.agent_panel.hovered_usage != hovered
                        || (hovered && this.agent_panel.hovered_acp_model_id.is_some())
                    {
                        this.agent_panel.hovered_usage = hovered;
                        if hovered {
                            this.agent_panel.hovered_acp_model_id = None;
                        }
                        cx.notify();
                    }
                });
            }),
            toggle_settings_menu: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.settings_menu_open = !this.agent_panel.settings_menu_open;
                this.agent_panel.new_thread_menu_open = false;
                cx.notify();
            })),
            logout_acp: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.settings_menu_open = false;
                this.agent_panel.model_picker_open = false;
                let tid = this
                    .agent_panel
                    .current_thread()
                    .map(|t| t.id.clone())
                    .unwrap_or_default();
                if let Some(session) = this.acp_sessions.get(&tid) {
                    let thread = this.agent_panel.current_thread_mut();
                    thread.acp_connecting = true;
                    thread.acp_session_id = None;
                    thread.acp_models.clear();
                    thread.acp_current_model = None;
                    thread.acp_config_options.clear();
                    thread.acp_tier = None;
                    session.logout();
                    cx.notify();
                }
            })),
            fork_acp_session: Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.settings_menu_open = false;
                let tid = this
                    .agent_panel
                    .current_thread()
                    .map(|t| t.id.clone())
                    .unwrap_or_default();
                if let Some(session) = this.acp_sessions.get(&tid) {
                    session.fork();
                    cx.notify();
                }
            })),
            open_external_url: Box::new(|url: String, _, app| {
                app.open_url(&url);
            }),
            toggle_plan_expand: Box::new(cx.listener(|this, _, _, cx| {
                let thread = this.agent_panel.current_thread_mut();
                thread.plan_expanded = !thread.plan_expanded;
                cx.notify();
            })),
            resume_acp_session: Box::new(move |summary, _, app| {
                ent_resume_acp.update(app, |this, cx| {
                    let active_kind = this.agent_panel.current_thread().map_or_else(
                        || ThreadKind::AcpAgent {
                            id: "antigravity-acp".to_owned(),
                            name: "Google Antigravity".to_owned(),
                        },
                        |t| t.kind.clone(),
                    );
                    let ws_root = summary
                        .cwd
                        .as_deref()
                        .map(PathBuf::from)
                        .or_else(|| this.workspace.as_ref().map(|w| w.root().to_path_buf()))
                        .unwrap_or_default();
                    let title = summary
                        .title
                        .as_deref()
                        .filter(|t| !t.trim().is_empty())
                        .unwrap_or(&summary.session_id)
                        .to_owned();
                    let mut thread =
                        AgentThread::with_kind(ws_root.clone(), title, active_kind.clone());
                    thread.acp_session_id = Some(summary.session_id);
                    let thread_id = thread.id.clone();
                    this.agent_panel.threads.push(thread);
                    this.agent_panel.active_thread =
                        this.agent_panel.threads.len().saturating_sub(1);
                    this.agent_panel.threads_open = false;
                    if let ThreadKind::AcpAgent { id, name } = active_kind {
                        this.ensure_acp_session_for_thread(&thread_id, &id, &name, ws_root, cx);
                    }
                    this.persist_active_agent_thread();
                    cx.notify();
                });
            }),
            toggle_voice_recording: Box::new(cx.listener(|this, _, _, cx| {
                this.toggle_agent_voice_recording(cx);
            })),
            discard_voice_recording: Box::new(cx.listener(|this, _, _, cx| {
                this.discard_agent_voice_recording(cx);
            })),
            composer_key_down: Box::new(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if this.try_paste_clipboard_attachments(&ev.keystroke, cx) {
                    cx.stop_propagation();
                }
            })),
            preview_attached_image: Box::new(move |path: PathBuf, _, app| {
                ent_preview_img.update(app, |this, cx| {
                    this.preview_image_path = Some(path);
                    cx.notify();
                });
            }),
            toggle_voice_playback: Box::new(move |path: PathBuf, _, app| {
                ent_voice_play.update(app, |this, cx| {
                    this.toggle_agent_voice_playback(path, cx);
                });
            }),
            cycle_voice_device: Box::new(cx.listener(|this, _, _, cx| {
                this.cycle_agent_voice_device(cx);
            })),
        }
    }

    fn render_threads_dock(&self, cx: &mut Context<Self>) -> AnyElement {
        let active_ws = self.workspace.as_ref().map(Workspace::root);
        let entity = cx.entity();
        let ent_sel = entity.clone();
        let ent_new_in_ws = entity.clone();
        let ent_resume_acp = entity;
        render_threads_sidebar_panel(
            &self.agent_panel,
            active_ws,
            Box::new(move |id: String, win, app| {
                ent_sel.update(app, |this, cx| {
                    this.agent_panel.open = true;
                    this.select_persisted_agent_thread(&id, win, cx);
                });
            }),
            Box::new(move |ws_path: PathBuf, _, app| {
                ent_new_in_ws.update(app, |this, cx| {
                    let thread =
                        AgentThread::with_kind(ws_path, "New thread", ThreadKind::FolioAgent);
                    this.agent_panel.threads.push(thread);
                    this.agent_panel.active_thread = this.agent_panel.threads.len() - 1;
                    this.agent_panel.open = true;
                    this.agent_panel.new_thread_menu_open = false;
                    this.persist_active_agent_thread();
                    cx.notify();
                });
            }),
            Box::new(move |summary, _, app| {
                ent_resume_acp.update(app, |this, cx| {
                    let active_kind = this.agent_panel.current_thread().map_or_else(
                        || ThreadKind::AcpAgent {
                            id: "antigravity-acp".to_owned(),
                            name: "Google Antigravity".to_owned(),
                        },
                        |t| t.kind.clone(),
                    );
                    let ws_root = summary
                        .cwd
                        .as_deref()
                        .map(PathBuf::from)
                        .or_else(|| this.workspace.as_ref().map(|w| w.root().to_path_buf()))
                        .unwrap_or_default();
                    let title = summary
                        .title
                        .as_deref()
                        .filter(|t| !t.trim().is_empty())
                        .unwrap_or(&summary.session_id)
                        .to_owned();
                    let mut thread =
                        AgentThread::with_kind(ws_root.clone(), title, active_kind.clone());
                    thread.acp_session_id = Some(summary.session_id);
                    let thread_id = thread.id.clone();
                    this.agent_panel.threads.push(thread);
                    this.agent_panel.active_thread =
                        this.agent_panel.threads.len().saturating_sub(1);
                    this.agent_panel.open = true;
                    if let ThreadKind::AcpAgent { id, name } = active_kind {
                        this.ensure_acp_session_for_thread(&thread_id, &id, &name, ws_root, cx);
                    }
                    this.persist_active_agent_thread();
                    cx.notify();
                });
            }),
            Box::new(cx.listener(|this, _, _, cx| {
                this.agent_panel.open = true;
                this.agent_panel.new_thread_menu_open = true;
                this.agent_panel.settings_menu_open = false;
                cx.notify();
            })),
            cx,
        )
    }

    fn try_handle_local_slash_command(
        &mut self,
        cmd_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match cmd_name.trim().to_ascii_lowercase().as_str() {
            "compact" => {
                self.compact_active_agent_thread(cx);
                true
            }
            "clear" => {
                self.agent_panel.current_thread_mut().entries.clear();
                cx.notify();
                true
            }
            "new" => {
                let kind = self
                    .agent_panel
                    .current_thread()
                    .map(|t| t.kind.clone())
                    .unwrap_or_default();
                self.start_new_agent_thread_kind(&kind, window, cx);
                true
            }
            "write" => {
                self.agent_panel.mode = AgentMode::Write;
                cx.notify();
                true
            }
            "ask" => {
                self.agent_panel.mode = AgentMode::Ask;
                cx.notify();
                true
            }
            _ => false,
        }
    }

    fn build_agent_extra_context(&self, cx: &Context<Self>) -> Option<String> {
        let mut sections = Vec::new();
        if self.agent_panel.attach_diagnostics {
            let unified = self.unified_diagnostics();
            if unified.is_empty() {
                sections.push("### Attached @diagnostics\nNo compiler diagnostics.".to_owned());
            } else {
                use std::fmt::Write as _;
                let mut text = String::from("### Attached @diagnostics\n");
                for d in unified.iter().take(20) {
                    let _ = writeln!(
                        text,
                        "- {}:{}:{} [{:?} / {}] ({:?}): {}",
                        d.doc_id,
                        d.start_line,
                        d.start_col,
                        d.source,
                        d.code,
                        d.severity,
                        d.message
                    );
                }
                sections.push(text);
            }
        }
        if self.agent_panel.attach_selection
            && let Some(editor) = self.focused_editor()
        {
            let content = editor.read(cx).value().to_string();
            let excerpt: String = content.chars().take(2500).collect();
            let label = self
                .active_doc()
                .map_or_else(|| "active editor".to_owned(), |d| d.as_str().to_owned());
            sections.push(format!(
                "### Attached @selection ({label})\n```\n{excerpt}\n```"
            ));
        }
        if self.agent_panel.attach_git
            && let Some(ws) = &self.workspace
            && let Ok(out) = std::process::Command::new("git")
                .arg("diff")
                .current_dir(ws.root())
                .output()
        {
            let diff_text = String::from_utf8_lossy(&out.stdout);
            let excerpt: String = diff_text.chars().take(3500).collect();
            if !excerpt.trim().is_empty() {
                sections.push(format!("### Attached @git diff\n```diff\n{excerpt}\n```"));
            }
        }
        if sections.is_empty() {
            None
        } else {
            Some(sections.join("\n\n"))
        }
    }

    fn open_agent_tool_diff(
        &mut self,
        rel: &Path,
        before: &str,
        after: &str,
        cx: &mut Context<Self>,
    ) {
        let patch = build_simple_unified_diff(rel, before, after);
        let files = DiffFile::parse(&patch).unwrap_or_default();
        self.diff_state.update(cx, |state, cx| {
            state.set_files(files, cx);
        });
        self.selected_commit = None;
        self.settings_open = false;
        self.active_diff = Some(ActiveDiff {
            path: rel.to_path_buf(),
            staged: false,
            label: format!("Agent edit: {}", rel.display()).into(),
        });
        cx.notify();
    }

    fn compact_active_agent_thread(&mut self, cx: &mut Context<Self>) {
        use std::fmt::Write as _;
        let thread = self.agent_panel.current_thread_mut();
        if thread.entries.len() <= 2 {
            return;
        }
        let mut summary = String::from("Compacted thread summary:\n");
        for entry in &thread.entries {
            match entry {
                AgentChatEntry::User { text, .. } => {
                    let short: String = text.chars().take(120).collect();
                    let _ = writeln!(summary, "- User: {short}");
                }
                AgentChatEntry::Assistant(text) => {
                    let short: String = text.chars().take(160).collect();
                    let _ = writeln!(summary, "- Assistant: {short}");
                }
                AgentChatEntry::ToolCall {
                    name, summary: s, ..
                } => {
                    let _ = writeln!(summary, "- Tool {name}: {s}");
                }
                AgentChatEntry::Thought { .. } | AgentChatEntry::Error(_) => {}
            }
        }
        thread.entries = vec![AgentChatEntry::Assistant(summary)];
        thread.input_tokens = 0;
        thread.output_tokens = 0;
        cx.notify();
    }

    fn refresh_agent_discovered_models(&mut self, cx: &mut Context<Self>) {
        let cfg = self.resolve_agent_provider_config();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(discover_provider_models(&cfg));
        });
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { rx.recv() })
                .await;
            if let Ok(res) = result {
                let _ = this.update(cx, |shell, cx| {
                    match res {
                        Ok(models) => {
                            let count = models.len();
                            shell.agent_panel.discovered_models = models;
                            shell.agent_connection_status =
                                Some(format!("Connected ({count} models)"));
                        }
                        Err(err) => {
                            shell.agent_connection_status = Some(format!("Error: {err}"));
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn refresh_acp_usage(&mut self, agent_id: &str, cx: &mut Context<Self>) {
        if agent_id != "antigravity-acp" {
            return;
        }
        let Some(agent) = self
            .agent_panel
            .acp_registry
            .iter()
            .find(|a| a.id == agent_id)
            .cloned()
        else {
            return;
        };
        let Some(cmd) = resolve_installed_acp_command(&agent) else {
            return;
        };
        self.agent_panel.acp_quota_loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(fetch_antigravity_usage(&cmd.program));
        });
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { rx.recv() })
                .await;
            if let Ok(snapshot) = result {
                let _ = this.update(cx, |shell, cx| {
                    shell.agent_panel.acp_quota_loading = false;
                    if let Some(snap) = snapshot {
                        shell.agent_panel.acp_quota = Some(snap);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn refresh_acp_registry(cx: &mut Context<Self>) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let res = fetch_acp_registry().map(|manifest| {
                cache_acp_registry_icons(&manifest.agents);
                let installed: BTreeSet<String> = manifest
                    .agents
                    .iter()
                    .filter(|a| resolve_installed_acp_command(a).is_some())
                    .map(|a| a.id.clone())
                    .collect();
                (manifest.agents, installed)
            });
            let _ = tx.send(res);
        });
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { rx.recv() })
                .await;
            if let Ok(res) = result {
                let _ = this.update(cx, |shell, cx| {
                    shell.acp_refreshing = false;
                    match res {
                        Ok((agents, installed)) => {
                            shell.agent_panel.acp_registry = agents;
                            shell.agent_panel.installed_acp_ids = installed;
                            shell.acp_registry_status = None;
                        }
                        Err(err) => {
                            shell.acp_registry_status = Some(err.to_string());
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn install_acp_registry_agent(&mut self, agent: AcpRegistryAgent, cx: &mut Context<Self>) {
        let agent_id = agent.id.clone();
        if self.installing_acp_ids.contains(&agent_id) {
            return;
        }
        match agent.check_compatibility() {
            AcpCompatibility::Supported => {}
            AcpCompatibility::UnsupportedPlatform { reason } => {
                self.acp_registry_status = Some(format!("{}: {reason}", agent.name));
                self.acp_recent_reactions
                    .insert(agent_id, (false, Some(reason), std::time::Instant::now()));
                self.ensure_lsp_animation_ticker(cx);
                cx.notify();
                return;
            }
            AcpCompatibility::MissingTool { tool } => {
                let reason = format!("Requires `{tool}` on PATH");
                self.acp_registry_status = Some(format!("{}: {reason}", agent.name));
                self.acp_recent_reactions
                    .insert(agent_id, (false, Some(reason), std::time::Instant::now()));
                self.ensure_lsp_animation_ticker(cx);
                cx.notify();
                return;
            }
        }
        self.installing_acp_ids.insert(agent_id.clone());
        self.acp_registry_status = Some(format!("Installing {}…", agent.name));
        self.ensure_lsp_animation_ticker(cx);
        let agent_name = agent.name.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(install_acp_agent(&agent));
        });
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { rx.recv() })
                .await;
            if let Ok(res) = result {
                let _ = this.update(cx, |shell, cx| {
                    shell.installing_acp_ids.remove(&agent_id);
                    match res {
                        Ok(_) => {
                            shell.agent_panel.installed_acp_ids.insert(agent_id.clone());
                            shell.acp_registry_status = Some(format!("Installed {agent_name}"));
                            shell
                                .acp_recent_reactions
                                .insert(agent_id, (true, None, std::time::Instant::now()));
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            shell.acp_registry_status = Some(format!("Install error: {msg}"));
                            shell
                                .acp_recent_reactions
                                .insert(agent_id, (false, Some(msg), std::time::Instant::now()));
                        }
                    }
                    shell.ensure_lsp_animation_ticker(cx);
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    fn remove_acp_registry_agent(&mut self, id: &str, cx: &mut Context<Self>) {
        let _ = remove_acp_agent(id);
        self.agent_panel.installed_acp_ids.remove(id);
        self.acp_registry_status = Some(format!("Removed {id}"));
        self.acp_recent_reactions.insert(
            id.to_owned(),
            (true, Some("Removed".to_owned()), std::time::Instant::now()),
        );
        self.ensure_lsp_animation_ticker(cx);
        cx.notify();
    }

    fn render_agent_settings_tabbed(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_general = self.agent_settings_tab == AgentSettingsTab::General;
        let is_providers = self.agent_settings_tab == AgentSettingsTab::Providers;
        let is_acp = self.agent_settings_tab == AgentSettingsTab::AcpRegistry;

        let tab_bar = div()
            .h_flex()
            .items_center()
            .gap_1()
            .p_1()
            .rounded(cx.theme().radius)
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                if is_general {
                    Button::new("agent-tab-general").primary()
                } else {
                    Button::new("agent-tab-general").ghost()
                }
                .xsmall()
                .label("General")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.agent_settings_tab = AgentSettingsTab::General;
                    cx.notify();
                })),
            )
            .child(
                if is_providers {
                    Button::new("agent-tab-providers").primary()
                } else {
                    Button::new("agent-tab-providers").ghost()
                }
                .xsmall()
                .label("LLM Providers")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.agent_settings_tab = AgentSettingsTab::Providers;
                    cx.notify();
                })),
            )
            .child(
                if is_acp {
                    Button::new("agent-tab-acp").primary()
                } else {
                    Button::new("agent-tab-acp").ghost()
                }
                .xsmall()
                .label(format!(
                    "ACP Registry ({})",
                    self.agent_panel.acp_registry.len()
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.agent_settings_tab = AgentSettingsTab::AcpRegistry;
                    cx.notify();
                })),
            );

        let content = match self.agent_settings_tab {
            AgentSettingsTab::General => self.render_acp_options_card(cx).into_any_element(),
            AgentSettingsTab::Providers => {
                self.render_llm_providers_settings(cx).into_any_element()
            }
            AgentSettingsTab::AcpRegistry => {
                self.render_acp_registry_settings(cx).into_any_element()
            }
        };

        div()
            .w_full()
            .v_flex()
            .gap_4()
            .child(tab_bar)
            .child(content)
    }

    #[expect(clippy::too_many_lines)]
    fn render_llm_providers_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_provider = AgentProviderKind::from_id(&self.config.agent.provider);
        let active_model = if self.config.agent.model.trim().is_empty() {
            active_provider.default_model().to_owned()
        } else {
            self.config.agent.model.clone()
        };

        let mut provider_pills = div().w_full().h_flex().flex_wrap().gap_1p5();
        for (idx, provider) in AgentProviderKind::ALL.iter().enumerate() {
            let selected = *provider == active_provider;
            let prov = *provider;
            provider_pills = provider_pills.child(
                if selected {
                    Button::new(ElementId::Name(format!("agent-prov-pill-{idx}").into())).primary()
                } else {
                    Button::new(ElementId::Name(format!("agent-prov-pill-{idx}").into())).outline()
                }
                .small()
                .label(provider.display_name())
                .on_click(cx.listener(move |this, _, _, cx| {
                    prov.id().clone_into(&mut this.config.agent.provider);
                    prov.default_model()
                        .clone_into(&mut this.config.agent.model);
                    this.agent_connection_status = None;
                    this.persist_config();
                    cx.notify();
                })),
            );
        }

        let key_configured = match active_provider {
            AgentProviderKind::Gemini => self
                .config
                .agent
                .gemini_api_key
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            AgentProviderKind::OpenAi => self
                .config
                .agent
                .openai_api_key
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            AgentProviderKind::Anthropic => self
                .config
                .agent
                .anthropic_api_key
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            AgentProviderKind::OpenRouter => self
                .config
                .agent
                .openrouter_api_key
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            AgentProviderKind::Ollama => true,
        };
        let env_configured = active_provider
            .env_var_name()
            .and_then(|v| std::env::var(v).ok())
            .is_some_and(|s| !s.trim().is_empty());

        let (status_badge, status_color) = if active_provider == AgentProviderKind::Ollama {
            ("Local (no key needed)", cx.theme().success)
        } else if key_configured {
            ("Key saved", cx.theme().success)
        } else if env_configured {
            ("Using env var", cx.theme().primary)
        } else {
            ("Missing API key", cx.theme().warning)
        };

        let key_row = match active_provider {
            AgentProviderKind::Gemini => Some(render_action_row(
                "Gemini API Key".into(),
                div().w(px(280.0)).child(
                    Input::new(&self.agent_gemini_key_input)
                        .small()
                        .mask_toggle(),
                ),
                cx,
            )),
            AgentProviderKind::OpenAi => Some(render_action_row(
                "OpenAI API Key".into(),
                div().w(px(280.0)).child(
                    Input::new(&self.agent_openai_key_input)
                        .small()
                        .mask_toggle(),
                ),
                cx,
            )),
            AgentProviderKind::Anthropic => Some(render_action_row(
                "Anthropic API Key".into(),
                div().w(px(280.0)).child(
                    Input::new(&self.agent_anthropic_key_input)
                        .small()
                        .mask_toggle(),
                ),
                cx,
            )),
            AgentProviderKind::OpenRouter => Some(render_action_row(
                "OpenRouter API Key".into(),
                div().w(px(280.0)).child(
                    Input::new(&self.agent_openrouter_key_input)
                        .small()
                        .mask_toggle(),
                ),
                cx,
            )),
            AgentProviderKind::Ollama => None,
        };

        let card = div()
            .w_full()
            .v_flex()
            .gap_3()
            .p_4()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(active_provider.display_name()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().background)
                                    .text_color(status_color)
                                    .child(status_badge),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .children(self.agent_connection_status.as_ref().map(|status| {
                                div()
                                    .text_xs()
                                    .text_color(if status.starts_with("Error") {
                                        cx.theme().danger
                                    } else {
                                        cx.theme().success
                                    })
                                    .child(status.clone())
                            }))
                            .child(
                                Button::new("settings-agent-test-conn")
                                    .outline()
                                    .small()
                                    .label("Test & Discover")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.agent_connection_status = Some("Checking…".to_owned());
                                        this.refresh_agent_discovered_models(cx);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(render_action_row(
                "Default Model".into(),
                Button::new("settings-agent-model")
                    .outline()
                    .small()
                    .label(active_model)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let kind = AgentProviderKind::from_id(&this.config.agent.provider);
                        let presets = kind.preset_models();
                        let cur = this.config.agent.model.as_str();
                        let next_idx = presets
                            .iter()
                            .position(|m| *m == cur)
                            .map_or(0, |i| (i + 1) % presets.len());
                        presets[next_idx].clone_into(&mut this.config.agent.model);
                        this.persist_config();
                        cx.notify();
                    })),
                cx,
            ))
            .children(key_row)
            .children((active_provider == AgentProviderKind::Ollama).then(|| {
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Expects local Ollama server at http://localhost:11434. Click Test & Discover to load installed models.")
            }));

        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(provider_pills)
            .child(card)
    }

    #[expect(clippy::too_many_lines)]
    fn render_acp_agent_card(
        &self,
        idx: usize,
        agent: &AcpRegistryAgent,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let installed = self.agent_panel.installed_acp_ids.contains(&agent.id);
        let is_installing = self.installing_acp_ids.contains(&agent.id);
        let compat = agent.check_compatibility();
        let reaction = self.acp_recent_reactions.get(&agent.id);

        let (border_color, card_bg) = if is_installing {
            (
                cx.theme().primary.opacity(0.60),
                cx.theme().primary.opacity(0.05),
            )
        } else if let Some((ok, _, ts)) = reaction {
            let elapsed = ts.elapsed().as_secs_f32();
            let fade = (1.0 - (elapsed / 2.4)).clamp(0.15, 1.0);
            if *ok {
                (
                    cx.theme().success.opacity(0.8 * fade),
                    cx.theme().success.opacity(0.08 * fade),
                )
            } else {
                (
                    cx.theme().danger.opacity(0.85 * fade),
                    cx.theme().danger.opacity(0.08 * fade),
                )
            }
        } else {
            (cx.theme().border, cx.theme().secondary)
        };

        let mut title_row = div()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h_flex()
            .items_center()
            .gap_1p5()
            .child(crate::icons::acp_agent_icon_element(&agent.id, 16.0, cx))
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(agent.name.clone()),
            );

        if !agent.version.trim().is_empty() {
            let ver = if agent.version.starts_with('v') {
                agent.version.clone()
            } else {
                format!("v{}", agent.version)
            };
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(ver),
            );
        }

        for ch in agent.distribution_channels() {
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().primary.opacity(0.12))
                    .text_size(px(10.0))
                    .text_color(cx.theme().primary)
                    .child(ch),
            );
        }

        if let Some(license) = agent.license.as_deref().filter(|l| !l.trim().is_empty()) {
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(license.to_owned()),
            );
        }

        let support = agent.platform_support();
        let mut meta_row = div().h_flex().items_center().gap_2().flex_wrap();
        let mut os_icons = div().h_flex().items_center().gap_1();
        if support.linux {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::Linux)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if support.macos {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::MacOs)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if support.windows {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::Windows)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        meta_row = meta_row.child(os_icons);

        let arch_label = match (support.x64, support.arm64, support.universal) {
            (_, _, true) => "Universal (x64 / arm64)",
            (true, true, false) => "x64 · arm64",
            (true, false, false) => "x64",
            (false, true, false) => "arm64",
            (false, false, false) => "Platform-specific",
        };
        meta_row = meta_row.child(
            div()
                .text_size(px(10.0))
                .text_color(cx.theme().muted_foreground)
                .child(arch_label),
        );

        if let Some(website) = agent.website.clone().filter(|u| !u.trim().is_empty()) {
            meta_row = meta_row.child(
                Button::new(ElementId::Name(format!("acp-web-{idx}").into()))
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::ExternalLink)
                    .label("Website")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.open_url(&website);
                    })),
            );
        }
        if let Some(repo) = agent.repository.clone().filter(|u| !u.trim().is_empty()) {
            meta_row = meta_row.child(
                Button::new(ElementId::Name(format!("acp-repo-{idx}").into()))
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::GitBranch)
                    .label("Repo")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.open_url(&repo);
                    })),
            );
        }

        if let Some((ok, Some(note), _)) = reaction {
            let color = if *ok {
                cx.theme().success
            } else {
                cx.theme().danger
            };
            meta_row = meta_row.child(
                div()
                    .text_size(px(10.0))
                    .text_color(color)
                    .child(note.clone()),
            );
        } else if !installed {
            match &compat {
                AcpCompatibility::Supported => {}
                AcpCompatibility::UnsupportedPlatform { reason } => {
                    meta_row = meta_row.child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().warning.opacity(0.14))
                            .text_size(px(10.0))
                            .text_color(cx.theme().warning)
                            .child(reason.clone()),
                    );
                }
                AcpCompatibility::MissingTool { tool } => {
                    meta_row = meta_row.child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().warning.opacity(0.14))
                            .text_size(px(10.0))
                            .text_color(cx.theme().warning)
                            .child(format!("Requires `{tool}` on PATH")),
                    );
                }
            }
        }

        let agent_owned = agent.clone();
        let id_remove = agent.id.clone();
        let kind_open = ThreadKind::AcpAgent {
            id: agent.id.clone(),
            name: agent.name.clone(),
        };

        let action_el = if is_installing {
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .px_2p5()
                .py_1()
                .rounded(cx.theme().radius)
                .bg(cx.theme().primary.opacity(0.14))
                .text_xs()
                .text_color(cx.theme().primary)
                .child(Spinner::new().xsmall().color(cx.theme().primary))
                .child("Installing…")
                .into_any_element()
        } else if installed {
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .px_1p5()
                        .py_0p5()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().success.opacity(0.14))
                        .text_size(px(10.0))
                        .text_color(cx.theme().success)
                        .child("● Installed"),
                )
                .child(
                    Button::new(ElementId::Name(format!("acp-open-{idx}").into()))
                        .primary()
                        .xsmall()
                        .label("Open")
                        .on_click(cx.listener(move |this, _, win, cx| {
                            this.settings_open = false;
                            this.agent_panel.open = true;
                            this.start_new_agent_thread_kind(&kind_open, win, cx);
                        })),
                )
                .child(
                    Button::new(ElementId::Name(format!("acp-remove-{idx}").into()))
                        .outline()
                        .xsmall()
                        .label("Remove")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_acp_registry_agent(&id_remove, cx);
                        })),
                )
                .into_any_element()
        } else {
            match compat {
                AcpCompatibility::Supported => {
                    Button::new(ElementId::Name(format!("acp-install-{idx}").into()))
                        .primary()
                        .xsmall()
                        .label("Install")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_acp_registry_agent(agent_owned.clone(), cx);
                        }))
                        .into_any_element()
                }
                AcpCompatibility::UnsupportedPlatform { .. } => {
                    Button::new(ElementId::Name(format!("acp-incompatible-{idx}").into()))
                        .outline()
                        .xsmall()
                        .disabled(true)
                        .label("Incompatible")
                        .into_any_element()
                }
                AcpCompatibility::MissingTool { tool } => {
                    Button::new(ElementId::Name(format!("acp-missing-tool-{idx}").into()))
                        .outline()
                        .xsmall()
                        .disabled(true)
                        .label(format!("Needs {tool}"))
                        .into_any_element()
                }
            }
        };

        div()
            .id(ElementId::Name(format!("acp-reg-row-{idx}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(border_color)
            .bg(card_bg)
            .hover(|s| {
                s.bg(cx.theme().accent.opacity(0.32))
                    .border_color(cx.theme().primary.opacity(0.45))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .gap_1p5()
                    .child(title_row)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(agent.description.clone()),
                    )
                    .child(meta_row),
            )
            .child(action_el)
    }

    #[expect(clippy::too_many_lines)]
    fn render_acp_registry_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let total_count = self.agent_panel.acp_registry.len();
        let installed_count = self.agent_panel.installed_acp_ids.len();
        let needle = self.acp_registry_filter.trim().to_ascii_lowercase();
        let filtered: Vec<&AcpRegistryAgent> = self
            .agent_panel
            .acp_registry
            .iter()
            .filter(|a| {
                let installed = self.agent_panel.installed_acp_ids.contains(&a.id);
                let matches_tab = match self.acp_registry_only_installed {
                    None => true,
                    Some(want) => installed == want,
                };
                let matches_query = needle.is_empty()
                    || a.name.to_ascii_lowercase().contains(&needle)
                    || a.id.to_ascii_lowercase().contains(&needle)
                    || a.description.to_ascii_lowercase().contains(&needle);
                matches_tab && matches_query
            })
            .take(50)
            .collect();

        let mut list = div().w_full().v_flex().gap_2();

        if filtered.is_empty() {
            list = list.child(
                div()
                    .w_full()
                    .p_6()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No matching ACP agents found. Click Refresh to sync the official registry."),
            );
        } else {
            for (idx, agent) in filtered.into_iter().enumerate() {
                list = list.child(self.render_acp_agent_card(idx, agent, cx));
            }
        }

        let refresh_btn = if self.acp_refreshing {
            Button::new("acp-registry-refresh")
                .outline()
                .xsmall()
                .loading(true)
                .label("Refreshing…")
        } else {
            Button::new("acp-registry-refresh")
                .outline()
                .xsmall()
                .icon(LucideIcon::RefreshCw)
                .label("Refresh")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.acp_refreshing = true;
                    this.acp_registry_status = Some("Syncing registry…".to_owned());
                    this.ensure_lsp_animation_ticker(cx);
                    Self::refresh_acp_registry(cx);
                    cx.notify();
                }))
        };

        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{total_count} official ACP agents · {installed_count} installed"
                            )),
                    )
                    .child(refresh_btn),
            )
            .children(self.acp_registry_status.as_ref().map(|status| {
                let is_busy = self.acp_refreshing || !self.installing_acp_ids.is_empty();
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2p5()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().primary.opacity(0.08))
                    .text_xs()
                    .text_color(cx.theme().primary)
                    .children(is_busy.then(|| Spinner::new().xsmall().color(cx.theme().primary)))
                    .child(status.clone())
            }))
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.acp_registry_filter_input).small()),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                if self.acp_registry_only_installed.is_none() {
                                    Button::new("acp-filter-all").primary()
                                } else {
                                    Button::new("acp-filter-all").outline()
                                }
                                .small()
                                .label("All")
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.acp_registry_only_installed = None;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                if self.acp_registry_only_installed == Some(true) {
                                    Button::new("acp-filter-installed").primary()
                                } else {
                                    Button::new("acp-filter-installed").outline()
                                }
                                .small()
                                .label("Installed")
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.acp_registry_only_installed = Some(true);
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                if self.acp_registry_only_installed == Some(false) {
                                    Button::new("acp-filter-available").primary()
                                } else {
                                    Button::new("acp-filter-available").outline()
                                }
                                .small()
                                .label("Not Installed")
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.acp_registry_only_installed = Some(false);
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            )
            .child(list)
    }

    #[expect(clippy::too_many_lines)]
    fn render_acp_options_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut mcp_rows = div().w_full().v_flex().gap_1();
        for (idx, srv) in self.config.agent.mcp_servers.iter().enumerate() {
            let target = srv.url.as_deref().or(srv.command.as_deref()).unwrap_or("");
            mcp_rows = mcp_rows.child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(srv.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(target.to_owned()),
                            ),
                    )
                    .child(
                        Button::new(ElementId::Name(format!("acp-mcp-del-{idx}").into()))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if idx < this.config.agent.mcp_servers.len() {
                                    this.config.agent.mcp_servers.remove(idx);
                                    this.persist_config();
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }

        let mut dir_rows = div().w_full().v_flex().gap_1();
        for (idx, dir) in self.config.agent.additional_directories.iter().enumerate() {
            dir_rows = dir_rows.child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(dir.clone()),
                    )
                    .child(
                        Button::new(ElementId::Name(format!("acp-dir-del-{idx}").into()))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if idx < this.config.agent.additional_directories.len() {
                                    this.config.agent.additional_directories.remove(idx);
                                    this.persist_config();
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }

        div()
            .w_full()
            .v_flex()
            .gap_2p5()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .v_flex()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child("Agent Dock Position"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Explorer, Terminal, Diagnostics & Git dock on the opposite side"),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("agent-dock-side-left")
                                    .xsmall()
                                    .outline()
                                    .selected(self.config.agent.dock_side == DockSide::Left)
                                    .label("Left")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.agent.dock_side = DockSide::Left;
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("agent-dock-side-right")
                                    .xsmall()
                                    .outline()
                                    .selected(self.config.agent.dock_side == DockSide::Right)
                                    .label("Right")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.agent.dock_side = DockSide::Right;
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child(render_toggle_row(
                "acp-auto-review-toggle",
                "Antigravity Auto-Review".into(),
                self.config.agent.auto_review,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.agent.auto_review = *checked;
                    this.persist_config();
                    cx.notify();
                }),
                cx,
            ))
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child(
                div()
                    .w_full()
                    .v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child("Additional Directories"),
                            )
                            .child(
                                Button::new("acp-add-extra-dir")
                                    .outline()
                                    .xsmall()
                                    .icon(IconName::Plus)
                                    .label("Add Folder")
                                    .on_click(cx.listener(|_this, _, _, cx| {
                                        Self::pick_acp_additional_directory(cx);
                                    })),
                            ),
                    )
                    .child(dir_rows),
            )
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child(
                div()
                    .w_full()
                    .v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child("MCP Servers"),
                    )
                    .child(mcp_rows)
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .w(px(140.0))
                                    .child(Input::new(&self.acp_mcp_name_input)),
                            )
                            .child(div().flex_1().child(Input::new(&self.acp_mcp_target_input)))
                            .child(
                                Button::new("acp-add-mcp-btn")
                                    .primary()
                                    .small()
                                    .icon(IconName::Plus)
                                    .label("Add")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let name = this
                                            .acp_mcp_name_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        let target = this
                                            .acp_mcp_target_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        if name.is_empty() || target.is_empty() {
                                            return;
                                        }
                                        let entry = if target.starts_with("http://")
                                            || target.starts_with("https://")
                                        {
                                            McpServerConfig {
                                                name,
                                                url: Some(target),
                                                command: None,
                                                args: Vec::new(),
                                            }
                                        } else {
                                            let mut parts = target.split_whitespace();
                                            let cmd = parts.next().unwrap_or("").to_owned();
                                            let args = parts.map(str::to_owned).collect();
                                            McpServerConfig {
                                                name,
                                                url: None,
                                                command: Some(cmd),
                                                args,
                                            }
                                        };
                                        this.config.agent.mcp_servers.push(entry);
                                        this.acp_mcp_name_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        this.acp_mcp_target_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child({
                let mut cli_rows = div().w_full().v_flex().gap_1();
                for (idx, ext) in self.config.agent.external_agents.iter().enumerate() {
                    cli_rows = cli_rows.child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px_2()
                            .py_1()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().background)
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(cx.theme().foreground)
                                            .child(ext.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .truncate()
                                            .child(ext.command.clone()),
                                    ),
                            )
                            .child(
                                Button::new(ElementId::Name(format!("cli-agent-del-{idx}").into()))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if idx < this.config.agent.external_agents.len() {
                                            this.config.agent.external_agents.remove(idx);
                                            this.agent_panel.external_agents =
                                                detect_external_agents(
                                                    &this.config.agent.external_agents,
                                                );
                                            this.persist_config();
                                            cx.notify();
                                        }
                                    })),
                            ),
                    );
                }
                div()
                    .w_full()
                    .v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child("Custom CLI Agents"),
                    )
                    .child(cli_rows)
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .w(px(140.0))
                                    .child(Input::new(&self.custom_cli_name_input)),
                            )
                            .child(div().flex_1().child(Input::new(&self.custom_cli_cmd_input)))
                            .child(
                                Button::new("acp-add-cli-btn")
                                    .primary()
                                    .small()
                                    .icon(IconName::Plus)
                                    .label("Add")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let name = this
                                            .custom_cli_name_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        let command = this
                                            .custom_cli_cmd_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        if name.is_empty() || command.is_empty() {
                                            return;
                                        }
                                        this.config.agent.external_agents.push(
                                            ExternalAgentConfig {
                                                name,
                                                command,
                                                args: Vec::new(),
                                            },
                                        );
                                        this.agent_panel.external_agents = detect_external_agents(
                                            &this.config.agent.external_agents,
                                        );
                                        this.custom_cli_name_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        this.custom_cli_cmd_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                        });
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            ),
                    )
            })
    }

    fn pick_acp_additional_directory(cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |shell, cx| {
                    let s = dir.to_string_lossy().into_owned();
                    if !shell.config.agent.additional_directories.contains(&s) {
                        shell.config.agent.additional_directories.push(s);
                        shell.persist_config();
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn toggle_agent_voice_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(recorder) = self.voice_recorder.take() {
            let wav_path = recorder.stop_and_save();
            self.agent_panel.voice_recording = false;
            self.agent_panel.voice_started_epoch = None;
            self.agent_panel.voice_levels = [0.15; 7];
            if wav_path.is_file() && !self.agent_panel.attached_files.contains(&wav_path) {
                self.agent_panel.attached_files.push(wav_path);
            }
            cx.notify();
            return;
        }

        let devices = crate::audio::list_input_devices();
        if self.agent_panel.selected_voice_device.is_none()
            && let Some(usb_mic) = devices.iter().find(|d| {
                let l = d.to_ascii_lowercase();
                l.contains("fifine")
                    || l.contains("omkara")
                    || l.contains("yeti")
                    || l.contains("rode")
            })
        {
            self.agent_panel.selected_voice_device = Some(usb_mic.clone());
        }
        self.agent_panel.voice_input_devices = devices;

        let wav_path = std::env::temp_dir().join(format!("folio-voice-{}.wav", now_epoch_secs()));
        match crate::audio::VoiceRecorderHandle::start(
            wav_path,
            self.agent_panel.selected_voice_device.as_deref(),
        ) {
            Ok(recorder) => {
                self.voice_recorder = Some(recorder);
                self.agent_panel.voice_recording = true;
                self.agent_panel.voice_started_epoch = Some(now_epoch_secs());
                self.agent_panel.voice_levels = [0.12; 7];
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(33))
                            .await;
                        let keep_going = this
                            .update(cx, |shell, cx| {
                                let Some(ref rec) = shell.voice_recorder else {
                                    return false;
                                };
                                if !shell.agent_panel.voice_recording {
                                    return false;
                                }
                                let rms = (rec.rms_level() * 5.5).clamp(0.06, 1.0);
                                let prev = shell.agent_panel.voice_levels;
                                for i in 0..6 {
                                    shell.agent_panel.voice_levels[i] =
                                        prev[i] * 0.45 + prev[i + 1] * 0.55;
                                }
                                shell.agent_panel.voice_levels[6] = prev[6] * 0.35 + rms * 0.65;
                                cx.notify();
                                true
                            })
                            .unwrap_or(false);
                        if !keep_going {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(err) => {
                self.agent_panel
                    .current_thread_mut()
                    .entries
                    .push(AgentChatEntry::Error(format!(
                        "Voice recording unavailable: {err}"
                    )));
            }
        }
        cx.notify();
    }

    fn cycle_agent_voice_device(&mut self, cx: &mut Context<Self>) {
        let devices = crate::audio::list_input_devices();
        if devices.is_empty() {
            return;
        }
        let next = match self.agent_panel.selected_voice_device.as_deref() {
            Some(cur) => {
                let idx = devices.iter().position(|d| d == cur).unwrap_or(0);
                devices[(idx + 1) % devices.len()].clone()
            }
            None => devices[0].clone(),
        };
        self.agent_panel.selected_voice_device = Some(next);
        self.agent_panel.voice_input_devices = devices;
        if let Some(old) = self.voice_recorder.take() {
            old.discard();
            self.agent_panel.voice_recording = false;
            self.toggle_agent_voice_recording(cx);
        } else {
            cx.notify();
        }
    }

    fn discard_agent_voice_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(recorder) = self.voice_recorder.take() {
            recorder.discard();
        }
        self.agent_panel.voice_recording = false;
        self.agent_panel.voice_started_epoch = None;
        self.agent_panel.voice_levels = [0.15; 7];
        cx.notify();
    }

    fn toggle_agent_voice_playback(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let was_same = self.agent_panel.playing_audio_path.as_ref() == Some(&path);
        if let Some(player) = self.voice_player.take() {
            player.stop();
        }
        self.agent_panel.playing_audio_path = None;
        if was_same {
            cx.notify();
            return;
        }

        if let Ok(player) = crate::audio::VoicePlayerHandle::play(&path) {
            self.voice_player = Some(player);
            self.agent_panel.playing_audio_path = Some(path);
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(90))
                        .await;
                    let keep_going = this
                        .update(cx, |shell, cx| {
                            if let Some(ref player) = shell.voice_player
                                && !player.is_finished()
                            {
                                shell.agent_panel.voice_anim_tick =
                                    shell.agent_panel.voice_anim_tick.wrapping_add(1);
                                cx.notify();
                                return true;
                            }
                            shell.voice_player = None;
                            shell.agent_panel.playing_audio_path = None;
                            cx.notify();
                            false
                        })
                        .unwrap_or(false);
                    if !keep_going {
                        break;
                    }
                }
            })
            .detach();
        }
        cx.notify();
    }

    fn agent_workspace_files(&self) -> Vec<PathBuf> {
        self.workspace
            .as_ref()
            .map(|ws| {
                ws.entries()
                    .map(|e| e.relative_path().to_path_buf())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn clear_at_mention_suffix(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.agent_prompt_input.read(cx).value().to_string();
        if let Some(at_pos) = current.rfind('@') {
            let trimmed = current[..at_pos].to_owned();
            self.agent_prompt_input.update(cx, |state, cx| {
                state.set_value(&trimmed, window, cx);
            });
        }
    }

    fn move_popover_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let step = |cur: usize, len: usize| -> usize {
            let cur = cur.min(len - 1);
            if delta >= 0 {
                (cur + delta.unsigned_abs()) % len
            } else {
                (cur + len - (delta.unsigned_abs() % len)) % len
            }
        };
        if let Some(query) = self.agent_panel.mention_query.as_deref() {
            let files = self.agent_workspace_files();
            let len = filtered_mention_items(query, &files, &self.agent_panel.skills).len();
            if len > 0 {
                self.agent_panel.mention_selected_idx =
                    step(self.agent_panel.mention_selected_idx, len);
                cx.notify();
            }
        } else if let Some(query) = self.agent_panel.slash_query.as_deref() {
            let acp_cmds = self
                .agent_panel
                .current_thread()
                .map_or(&[][..], |t| t.acp_commands.as_slice());
            let len = filtered_slash_commands(query, acp_cmds).len();
            if len > 0 {
                self.agent_panel.slash_selected_idx =
                    step(self.agent_panel.slash_selected_idx, len);
                cx.notify();
            }
        }
    }

    fn confirm_mention_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(query) = self.agent_panel.mention_query.clone() else {
            return false;
        };
        let files = self.agent_workspace_files();
        let items = filtered_mention_items(&query, &files, &self.agent_panel.skills);
        let Some(item) = items
            .get(
                self.agent_panel
                    .mention_selected_idx
                    .min(items.len().saturating_sub(1)),
            )
            .cloned()
        else {
            return false;
        };

        match item.kind {
            MentionItemKind::Diagnostics => {
                self.agent_panel.attach_diagnostics = !self.agent_panel.attach_diagnostics;
            }
            MentionItemKind::Selection => {
                self.agent_panel.attach_selection = !self.agent_panel.attach_selection;
            }
            MentionItemKind::Git => {
                self.agent_panel.attach_git = !self.agent_panel.attach_git;
            }
            MentionItemKind::Skill(name) => {
                self.agent_panel.active_skill =
                    if self.agent_panel.active_skill.as_deref() == Some(name.as_str()) {
                        None
                    } else {
                        Some(name)
                    };
            }
            MentionItemKind::File(path) => {
                if !self.agent_panel.attached_files.contains(&path) {
                    self.agent_panel.attached_files.push(path);
                }
            }
        }
        self.agent_panel.mention_query = None;
        self.agent_panel.mention_selected_idx = 0;
        self.clear_at_mention_suffix(window, cx);
        cx.notify();
        true
    }

    fn confirm_slash_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(query) = self.agent_panel.slash_query.clone() else {
            return false;
        };
        let cmd_name = {
            let acp_cmds = self
                .agent_panel
                .current_thread()
                .map_or(&[][..], |t| t.acp_commands.as_slice());
            let items = filtered_slash_commands(&query, acp_cmds);
            let Some((name, _, _)) = items.get(
                self.agent_panel
                    .slash_selected_idx
                    .min(items.len().saturating_sub(1)),
            ) else {
                return false;
            };
            (*name).to_owned()
        };

        self.agent_panel.slash_query = None;
        self.agent_panel.slash_selected_idx = 0;
        if self.try_handle_local_slash_command(&cmd_name, window, cx) {
            self.agent_prompt_input.update(cx, |state, cx| {
                state.set_value("", window, cx);
            });
        } else {
            self.agent_prompt_input.update(cx, |state, cx| {
                state.set_value(format!("/{cmd_name} "), window, cx);
            });
        }
        cx.notify();
        true
    }

    fn try_paste_clipboard_attachments(
        &mut self,
        keystroke: &Keystroke,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_paste = keystroke.key.eq_ignore_ascii_case("v")
            && (keystroke.modifiers.control || keystroke.modifiers.platform)
            && !keystroke.modifiers.alt;
        if !is_paste {
            return false;
        }
        let mut attached_any = false;
        if let Some(item) = cx.read_from_clipboard() {
            for (idx, entry) in item.entries().iter().enumerate() {
                match entry {
                    gpui_kit::ClipboardEntry::Image(img) => {
                        let ext = match img.format() {
                            gpui_kit::ImageFormat::Jpeg => "jpg",
                            gpui_kit::ImageFormat::Webp => "webp",
                            gpui_kit::ImageFormat::Gif => "gif",
                            _ => "png",
                        };
                        let path = std::env::temp_dir()
                            .join(format!("folio-paste-{}-{idx}.{ext}", now_epoch_secs()));
                        if std::fs::write(&path, img.bytes()).is_ok() {
                            self.agent_panel.attached_files.push(path);
                            attached_any = true;
                        }
                    }
                    gpui_kit::ClipboardEntry::ExternalPaths(ext_paths) => {
                        for p in ext_paths.paths() {
                            if p.is_file() && !self.agent_panel.attached_files.contains(p) {
                                self.agent_panel.attached_files.push(p.clone());
                                attached_any = true;
                            }
                        }
                    }
                    gpui_kit::ClipboardEntry::String(_) => {}
                }
            }
        }
        if !attached_any {
            for path in read_platform_clipboard_attachments() {
                if !self.agent_panel.attached_files.contains(&path) {
                    self.agent_panel.attached_files.push(path);
                    attached_any = true;
                }
            }
        }
        if attached_any {
            cx.notify();
        }
        attached_any
    }

    fn resolve_agent_provider_config(&self) -> ProviderRequestConfig {
        let kind = AgentProviderKind::from_id(&self.config.agent.provider);
        let explicit_key = match kind {
            AgentProviderKind::Gemini => self
                .config
                .agent
                .gemini_api_key
                .clone()
                .or_else(|| self.config.agent.api_key.clone()),
            AgentProviderKind::OpenAi => self
                .config
                .agent
                .openai_api_key
                .clone()
                .or_else(|| self.config.agent.api_key.clone()),
            AgentProviderKind::Anthropic => self
                .config
                .agent
                .anthropic_api_key
                .clone()
                .or_else(|| self.config.agent.api_key.clone()),
            AgentProviderKind::OpenRouter => self
                .config
                .agent
                .openrouter_api_key
                .clone()
                .or_else(|| self.config.agent.api_key.clone()),
            AgentProviderKind::Ollama => None,
        };
        ProviderRequestConfig {
            kind,
            model: self.config.agent.model.clone(),
            api_key: explicit_key,
            base_url: self.config.agent.base_url.clone(),
        }
    }

    fn select_persisted_agent_thread(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pos) = self.agent_panel.threads.iter().position(|t| t.id == id) {
            self.agent_panel.active_thread = pos;
        } else if let Some(saved) = self
            .agent_panel
            .thread_store
            .threads
            .iter()
            .find(|t| t.id == id)
            .cloned()
        {
            let mut thread = AgentThread::with_kind(saved.workspace_root, saved.title, saved.kind);
            thread.id = saved.id;
            thread.acp_session_id = saved.acp_session_id;
            for (is_user, text) in saved.messages {
                if is_user {
                    thread.entries.push(AgentChatEntry::User {
                        text,
                        files: Vec::new(),
                    });
                } else {
                    thread.entries.push(AgentChatEntry::Assistant(text));
                }
            }
            self.agent_panel.threads.push(thread);
            self.agent_panel.active_thread = self.agent_panel.threads.len().saturating_sub(1);
        }
        if let Some(active) = self.agent_panel.current_thread().cloned() {
            self.ensure_pty_session_for_thread(
                &active.id,
                &active.title,
                &active.kind,
                active.workspace_root.clone(),
                Some(window),
                cx,
            );
            if let ThreadKind::AcpAgent { id, name } = active.kind {
                self.ensure_acp_session_for_thread(
                    &active.id,
                    &id,
                    &name,
                    active.workspace_root,
                    cx,
                );
            }
        }
        self.agent_panel.threads_open = false;
        cx.notify();
    }

    fn render_title_bar_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let preview_tooltip = self.t(&LocalizedMessage::new(keys::PREVIEW_ACTION_TOGGLE));
        let theme_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_TOGGLE_THEME));
        let open_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_OPEN_FOLDER));
        let search_tooltip = self.t(&LocalizedMessage::new(keys::SEARCH_TITLE));
        let theme_icon = if cx.theme().mode.is_dark() {
            IconName::Sun
        } else {
            IconName::Moon
        };

        div()
            .h_flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("shell-title-search")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::Search)
                    .tooltip(search_tooltip)
                    .on_click(cx.listener(Self::show_search)),
            )
            .child(
                Button::new("shell-open-commands")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::Command)
                    .tooltip(self.t(&LocalizedMessage::new(keys::COMMAND_PALETTE_OPEN)))
                    .on_click(cx.listener(Self::open_palette)),
            )
            .child(
                Button::new("shell-title-open-folder")
                    .ghost()
                    .xsmall()
                    .icon(IconName::FolderOpen)
                    .tooltip(open_tooltip)
                    .on_click(cx.listener(Self::prompt_open_folder)),
            )
            .child(
                Button::new("shell-toggle-preview")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::PanelRight)
                    .tooltip(preview_tooltip)
                    .on_click(cx.listener(Self::toggle_preview)),
            )
            .children(self.workspace.is_some().then(|| {
                Button::new("shell-open-pdf-studio")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::FileDown)
                    .tooltip(self.t(&LocalizedMessage::new(keys::PDF_ACTION_OPEN)))
                    .on_click(cx.listener(Self::open_pdf_studio))
            }))
            .child(
                Button::new("shell-toggle-locale")
                    .ghost()
                    .xsmall()
                    .label(self.locale.short_code())
                    .tooltip(self.t(&LocalizedMessage::new(keys::SHELL_ACTION_SWITCH_LOCALE)))
                    .on_click(cx.listener(Self::toggle_locale)),
            )
            .child(
                Button::new("shell-toggle-theme")
                    .ghost()
                    .xsmall()
                    .icon(theme_icon)
                    .tooltip(theme_tooltip)
                    .on_click(cx.listener(Self::toggle_theme)),
            )
    }

    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let app_name = self.t(&LocalizedMessage::new(keys::APP_NAME));
        let workspace_name: Option<SharedString> = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.root().file_name())
            .map(|name| name.to_string_lossy().into_owned().into());
        let sidebar_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_TOGGLE_SIDEBAR));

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
                            Button::new("shell-app-menu-button")
                                .ghost()
                                .xsmall()
                                .label(app_name)
                                .on_click(cx.listener(Self::toggle_app_menu)),
                        )
                        .children(workspace_name.map(|name| {
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(name)
                        }))
                        .children(self.git_branch.as_deref().map(|branch| {
                            Button::new("titlebar-branch-switcher")
                                .ghost()
                                .xsmall()
                                .icon(LucideIcon::GitBranch)
                                .label(SharedString::from(branch.to_owned()))
                                .tooltip(self.t(&LocalizedMessage::new(keys::GIT_BRANCH_SWITCH)))
                                .on_click(cx.listener(Self::open_branch_switcher))
                        })),
                )
                .child(self.render_title_bar_actions(cx)),
        )
    }

    fn render_git_file_row(
        &self,
        path: std::path::PathBuf,
        status: FileStatus,
        staged: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let label: SharedString = path.to_string_lossy().into_owned().into();
        let row_id = ElementId::Name(format!("git-row:{staged}:{label}").into());
        let action_id = ElementId::Name(format!("git-act:{staged}:{label}").into());
        let diff_path = path.clone();
        let act_path = path;
        let badge_color = match status {
            FileStatus::Added | FileStatus::Untracked => cx.theme().success,
            FileStatus::Deleted | FileStatus::Conflicted => cx.theme().danger,
            FileStatus::Modified | FileStatus::Renamed => cx.theme().warning,
        };
        let (action_icon, action_tooltip) = if staged {
            (
                IconName::Minus,
                self.t(&LocalizedMessage::new(keys::GIT_ACTION_UNSTAGE)),
            )
        } else {
            (
                IconName::Plus,
                self.t(&LocalizedMessage::new(keys::GIT_ACTION_STAGE)),
            )
        };

        div()
            .id(row_id)
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().secondary))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_git_diff(&diff_path, staged, cx);
            }))
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(badge_color)
                            .child(status_letter(status)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(label),
                    ),
            )
            .child(
                Button::new(action_id)
                    .ghost()
                    .xsmall()
                    .icon(action_icon)
                    .tooltip(action_tooltip)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if staged {
                            this.unstage_git_file(&act_path, window, cx);
                        } else {
                            this.stage_git_file(&act_path, window, cx);
                        }
                    })),
            )
    }

    fn render_git_section(
        &self,
        heading: SharedString,
        items: Vec<(std::path::PathBuf, FileStatus)>,
        staged: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut group = div().v_flex().gap_1().child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child(heading),
        );
        for (path, st) in items {
            group = group.child(self.render_git_file_row(path, st, staged, cx));
        }
        group
    }

    /// Renders the commits-only history list without branch tree lanes or ref badges.
    #[expect(clippy::too_many_lines)]
    fn render_git_history_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.commit_graph.is_empty() {
            return div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::GIT_HISTORY_EMPTY)))
                .into_any_element();
        }

        let mut list = div().v_flex().gap_1().w_full();
        for row in &self.commit_graph {
            let hash = row.commit.hash.clone();
            let short_hash: SharedString = row.commit.short_hash.clone().into();
            let is_selected = self
                .selected_commit
                .as_ref()
                .is_some_and(|d| d.summary.hash == hash);
            let bg = if is_selected {
                cx.theme().secondary
            } else {
                cx.theme().sidebar
            };
            let subject: SharedString = row.commit.subject.clone().into();
            let meta: SharedString = format!(
                "{} · {} · {}",
                short_hash, row.commit.author_name, row.commit.relative_date
            )
            .into();
            let row_id = ElementId::Name(format!("git-history-commit:{hash}").into());
            let author_avatar = self
                .avatar_cache
                .get(&normalize_email(&row.commit.author_email))
                .and_then(|entry| match entry {
                    AvatarEntry::Loaded(avatar) => Some(Arc::clone(avatar)),
                    AvatarEntry::Loading | AvatarEntry::Missing => None,
                });
            let avatar_bg = lane_color(row.commit.author_email.len(), cx);
            let initials = row.commit.author_initials();
            let avatar_el = if let Some(avatar) = author_avatar {
                img(ImageSource::Image(avatar))
                    .w(px(24.0))
                    .h(px(24.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .border_1()
                    .border_color(cx.theme().border)
                    .into_any_element()
            } else {
                div()
                    .w(px(24.0))
                    .h(px(24.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(avatar_bg.opacity(0.2))
                    .border_1()
                    .border_color(avatar_bg)
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(initials)
                    .into_any_element()
            };

            list = list.child(
                div()
                    .id(row_id)
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(bg)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_commit(&hash, cx);
                    }))
                    .child(avatar_el)
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(subject),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(meta),
                            ),
                    ),
            );
        }

        list.into_any_element()
    }

    /// Renders the visual branch graph tree with lanes and ref badges.
    fn render_git_graph_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.commit_graph.is_empty() {
            return div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::GIT_HISTORY_EMPTY)))
                .into_any_element();
        }

        let mut list = div().v_flex().w_full();
        for row in &self.commit_graph {
            let hash = row.commit.hash.clone();
            let is_selected = self
                .selected_commit
                .as_ref()
                .is_some_and(|d| d.summary.hash == hash);
            let bg = if is_selected {
                cx.theme().secondary
            } else {
                cx.theme().sidebar
            };
            let lanes = render_graph_lanes(row, cx);
            let subject: SharedString = row.commit.subject.clone().into();
            let meta: SharedString =
                format!("{} · {}", row.commit.author_name, row.commit.relative_date).into();
            let row_id = ElementId::Name(format!("git-commit:{hash}").into());

            let mut refs_strip = div().h_flex().items_center().gap_1().flex_wrap();
            for r in row.commit.refs.iter().take(2) {
                refs_strip = refs_strip.child(
                    div()
                        .px_1()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .child(SharedString::from(r.clone())),
                );
            }

            list = list.child(
                div()
                    .id(row_id)
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .rounded(cx.theme().radius)
                    .bg(bg)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_commit(&hash, cx);
                    }))
                    .child(lanes)
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w_0()
                            .py_1()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(subject),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(meta),
                            )
                            .children((!row.commit.refs.is_empty()).then_some(refs_strip)),
                    ),
            );
        }

        list.into_any_element()
    }

    fn render_git_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let changes_active = self.git_tab == GitSidebarTab::Changes;
        let history_active = self.git_tab == GitSidebarTab::History;
        let graph_active = self.git_tab == GitSidebarTab::Graph;
        let changes_label = self.t(&LocalizedMessage::new(keys::GIT_TAB_CHANGES));
        let history_label = self.t(&LocalizedMessage::new(keys::GIT_TAB_HISTORY));
        let graph_label = self.t(&LocalizedMessage::new(keys::GIT_TAB_GRAPH));

        div()
            .w_full()
            .h_flex()
            .gap_1()
            .child(
                Button::new("git-tab-changes")
                    .ghost()
                    .xsmall()
                    .selected(changes_active)
                    .label(changes_label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.git_tab = GitSidebarTab::Changes;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("git-tab-history")
                    .ghost()
                    .xsmall()
                    .selected(history_active)
                    .label(history_label)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.git_tab = GitSidebarTab::History;
                        this.refresh_git_status(window, cx);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("git-tab-graph")
                    .ghost()
                    .xsmall()
                    .selected(graph_active)
                    .label(graph_label)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.git_tab = GitSidebarTab::Graph;
                        this.refresh_git_status(window, cx);
                        cx.notify();
                    })),
            )
    }

    fn render_source_control(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::GIT_TITLE));
        let commit_label = self.t(&LocalizedMessage::new(keys::GIT_ACTION_COMMIT));
        let refresh_tooltip = self.t(&LocalizedMessage::new(keys::GIT_ACTION_REFRESH));
        let tabs = self.render_git_tabs(cx);

        let body = match self.git_tab {
            GitSidebarTab::History => self.render_git_history_list(cx).into_any_element(),
            GitSidebarTab::Graph => self.render_git_graph_list(cx).into_any_element(),
            GitSidebarTab::Changes => match &self.git_status {
                None => div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.t(&LocalizedMessage::new(keys::SHELL_STATUS_NO_BRANCH)))
                    .into_any_element(),
                Some(status) if status.is_clean() => div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.t(&LocalizedMessage::new(keys::GIT_CLEAN)))
                    .into_any_element(),
                Some(status) => {
                    let mut list = div().v_flex().gap_2().w_full();
                    let staged: Vec<_> = status
                        .entries()
                        .iter()
                        .filter_map(|e| e.staged().map(|s| (e.path().to_path_buf(), s)))
                        .collect();
                    let unstaged: Vec<_> = status
                        .entries()
                        .iter()
                        .filter_map(|e| e.unstaged().map(|s| (e.path().to_path_buf(), s)))
                        .collect();

                    if !staged.is_empty() {
                        let heading = self.t(&LocalizedMessage::new(keys::GIT_SECTION_STAGED));
                        list = list.child(self.render_git_section(heading, staged, true, cx));
                    }
                    if !unstaged.is_empty() {
                        let heading = self.t(&LocalizedMessage::new(keys::GIT_SECTION_CHANGES));
                        list = list.child(self.render_git_section(heading, unstaged, false, cx));
                    }
                    list.into_any_element()
                }
            },
        };

        let commit_box = (self.git_tab == GitSidebarTab::Changes).then(|| {
            div()
                .v_flex()
                .gap_2()
                .child(Input::new(&self.commit_input))
                .child(
                    Button::new("git-commit-button")
                        .primary()
                        .small()
                        .label(commit_label)
                        .on_click(cx.listener(Self::commit_git_changes)),
                )
        });

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .px_3()
            .py_3()
            .gap_3()
            .overflow_hidden()
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().muted_foreground)
                            .child(title),
                    )
                    .child(
                        Button::new("git-refresh-status")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::RefreshCw)
                            .tooltip(refresh_tooltip)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.refresh_git_status(window, cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(tabs)
            .children(commit_box)
            .child(
                div()
                    .id("git-status-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
    }

    fn run_project_search(&mut self) {
        let Some(workspace) = &self.workspace else {
            self.search_results.clear();
            return;
        };
        self.search_results = search_workspace(workspace, &self.search_query, 100);
    }

    fn show_search(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar_open && self.sidebar_mode == SidebarMode::Search {
            self.sidebar_open = false;
        } else {
            let placeholder = self.t(&LocalizedMessage::new(keys::SEARCH_PLACEHOLDER));
            self.sidebar_open = true;
            self.sidebar_mode = SidebarMode::Search;
            self.search_input.update(cx, |state, cx| {
                state.set_placeholder(placeholder, window, cx);
                state.focus_handle(cx).focus(window, cx);
            });
            self.run_project_search();
        }
        cx.notify();
    }

    fn toggle_dir(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.expanded_dirs.remove(path) {
            self.expanded_dirs.insert(path.to_path_buf());
        }
        cx.notify();
    }

    fn show_explorer(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar_open && self.sidebar_mode == SidebarMode::Explorer {
            self.sidebar_open = false;
        } else {
            self.sidebar_open = true;
            self.sidebar_mode = SidebarMode::Explorer;
        }
        cx.notify();
    }

    fn git_status_for_path(&self, rel_path: &Path) -> Option<FileStatus> {
        self.git_status.as_ref().and_then(|status| {
            status
                .entries()
                .iter()
                .find(|entry| entry.path() == rel_path)
                .and_then(|entry| entry.unstaged().or_else(|| entry.staged()))
        })
    }

    fn git_change_count(&self) -> usize {
        self.git_status
            .as_ref()
            .map_or(0, |status| status.entries().len())
    }

    #[allow(dead_code)]
    fn render_dock_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let explorer_active = self.sidebar_open && self.sidebar_mode == SidebarMode::Explorer;
        let git_active = self.sidebar_open && self.sidebar_mode == SidebarMode::SourceControl;
        let changes = self.git_change_count();
        let explorer_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_TITLE));
        let git_tooltip = self.t(&LocalizedMessage::new(keys::GIT_TITLE));

        let explorer_color = if explorer_active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let git_color = if git_active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };

        let search_active = self.sidebar_open && self.sidebar_mode == SidebarMode::Search;
        let search_color = if search_active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let search_tooltip = self.t(&LocalizedMessage::new(keys::SEARCH_TITLE));
        let settings_color = if self.settings_open {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let settings_tooltip = self.t(&LocalizedMessage::new(keys::SETTINGS_TITLE));

        div()
            .w(px(38.0))
            .h_full()
            .v_flex()
            .items_center()
            .justify_between()
            .py_2()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .v_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("dock-rail-explorer")
                            .ghost()
                            .small()
                            .icon(Icon::new(LucideIcon::FolderTree).text_color(explorer_color))
                            .tooltip(explorer_tooltip)
                            .on_click(cx.listener(Self::show_explorer)),
                    )
                    .child(
                        Button::new("dock-rail-search")
                            .ghost()
                            .small()
                            .icon(Icon::new(LucideIcon::Search).text_color(search_color))
                            .tooltip(search_tooltip)
                            .on_click(cx.listener(Self::show_search)),
                    )
                    .child(
                        div()
                            .v_flex()
                            .items_center()
                            .child(
                                Button::new("dock-rail-git")
                                    .ghost()
                                    .small()
                                    .icon(Icon::new(LucideIcon::GitBranch).text_color(git_color))
                                    .tooltip(git_tooltip)
                                    .on_click(cx.listener(Self::toggle_git_view)),
                            )
                            .children((changes > 0).then(|| {
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().primary)
                                    .child(changes.to_string())
                            })),
                    ),
            )
            .child(
                Button::new("dock-rail-settings")
                    .ghost()
                    .small()
                    .icon(Icon::new(LucideIcon::Settings).text_color(settings_color))
                    .tooltip(settings_tooltip)
                    .on_click(cx.listener(Self::toggle_settings)),
            )
    }

    fn render_tree_dir_row(
        &self,
        name: String,
        path: PathBuf,
        depth: usize,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let indent = px(f32::from(u16::try_from(depth).unwrap_or(8)) * 12.0);
        let folder_icon = if expanded {
            LucideIcon::FolderOpen
        } else {
            LucideIcon::Folder
        };
        let chevron_id =
            ElementId::Name(format!("tree-chev-{}-{expanded}", path.to_string_lossy()).into());
        let chevron_el = self
            .active_icon_theme
            .as_ref()
            .and_then(|theme| theme.chevron_icon_asset(expanded))
            .map_or_else(
                || {
                    Icon::new(LucideIcon::ChevronRight)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground)
                        .with_animation(
                            chevron_id,
                            Animation::new(std::time::Duration::from_millis(150))
                                .with_easing(ease_in_out),
                            move |this, delta| {
                                let turn = if expanded {
                                    0.25 * delta
                                } else {
                                    0.25 * (1.0 - delta)
                                };
                                this.transform(Transformation::rotate(percentage(turn)))
                            },
                        )
                        .into_any_element()
                },
                |asset| icon_theme_svg_element(&asset, 16.0, cx),
            );
        let folder_el = self
            .active_icon_theme
            .as_ref()
            .and_then(|theme| theme.directory_icon_asset(&name, expanded))
            .map_or_else(
                || {
                    Icon::new(folder_icon)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground)
                        .into_any_element()
                },
                |asset| icon_theme_svg_element(&asset, 16.0, cx),
            );
        let element_id = ElementId::Name(format!("tree-dir:{}", path.display()).into());
        let toggle_path = path;

        div()
            .id(element_id)
            .w_full()
            .h_flex()
            .items_center()
            .gap_1()
            .pl(indent + px(6.0))
            .pr_2()
            .py_1()
            .rounded(cx.theme().radius)
            .text_sm()
            .text_color(cx.theme().foreground)
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().secondary))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_dir(&toggle_path, cx);
            }))
            .child(chevron_el)
            .child(folder_el)
            .child(div().truncate().child(SharedString::from(name)))
    }

    fn render_tree_file_row(
        &self,
        name: String,
        id: &DocumentId,
        relative_path: PathBuf,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_active = self.active_doc().as_ref() == Some(id);
        let background_color = if is_active {
            cx.theme().secondary
        } else {
            cx.theme().sidebar
        };
        let text_color = if is_active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let indent = px(f32::from(u16::try_from(depth).unwrap_or(8)) * 12.0 + 18.0);
        let git_badge = self
            .config
            .git
            .show_tree_badges
            .then(|| self.git_status_for_path(&relative_path))
            .flatten()
            .map(|st| {
                let color = match st {
                    FileStatus::Added | FileStatus::Untracked => cx.theme().success,
                    FileStatus::Deleted | FileStatus::Conflicted => cx.theme().danger,
                    FileStatus::Modified | FileStatus::Renamed => cx.theme().warning,
                };
                (status_letter(st), color)
            });
        let is_image = is_image_asset_path(&relative_path);
        let file_icon = if is_image {
            LucideIcon::Image
        } else {
            LucideIcon::FileText
        };
        let file_icon_el = self
            .active_icon_theme
            .as_ref()
            .and_then(|theme| theme.file_icon_asset(&name))
            .map_or_else(
                || Icon::new(file_icon).xsmall().into_any_element(),
                |asset| icon_theme_svg_element(&asset, 16.0, cx),
            );
        let element_id = ElementId::Name(format!("tree-file:{id}").into());

        div()
            .id(element_id)
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .pl(indent)
            .pr_2()
            .py_1()
            .rounded(cx.theme().radius)
            .bg(background_color)
            .text_sm()
            .text_color(text_color)
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().secondary))
            .on_click(cx.listener(move |this, _, window, cx| {
                if is_image {
                    this.open_image_path(&relative_path, window, cx);
                } else {
                    this.open_document_path(&relative_path, window, cx);
                }
            }))
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .flex_1()
                    .child(file_icon_el)
                    .child(div().truncate().child(SharedString::from(name))),
            )
            .children(git_badge.map(|(letter, color)| {
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color)
                    .child(letter)
            }))
    }

    fn render_tree_row(&self, row: VisibleTreeRow, cx: &mut Context<Self>) -> impl IntoElement {
        match row {
            VisibleTreeRow::Directory {
                name,
                path,
                depth,
                expanded,
            } => self
                .render_tree_dir_row(name, path, depth, expanded, cx)
                .into_any_element(),
            VisibleTreeRow::File {
                name,
                id,
                relative_path,
                depth,
            } => self
                .render_tree_file_row(name, &id, relative_path, depth, cx)
                .into_any_element(),
        }
    }

    fn render_search_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::SEARCH_TITLE));
        let content = if self.search_query.trim().is_empty() {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::SEARCH_EMPTY)))
                .into_any_element()
        } else if self.search_results.is_empty() {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::SEARCH_NO_RESULTS)))
                .into_any_element()
        } else {
            let mut list = div().v_flex().gap_1().w_full();
            for item in &self.search_results {
                let rel = item.relative_path.clone();
                let header: SharedString =
                    format!("{}:{}", item.id.as_str(), item.line_number).into();
                let snippet: SharedString = item.snippet.clone().into();
                let row_id =
                    ElementId::Name(format!("search-hit:{}:{}", item.id, item.line_number).into());

                list = list.child(
                    div()
                        .id(row_id)
                        .w_full()
                        .v_flex()
                        .gap_0p5()
                        .px_2()
                        .py_1()
                        .rounded(cx.theme().radius)
                        .cursor_pointer()
                        .hover(|style| style.bg(cx.theme().secondary))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_document_path(&rel, window, cx);
                        }))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(header),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(snippet),
                        ),
                );
            }
            list.into_any_element()
        };

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .px_3()
            .py_3()
            .gap_3()
            .overflow_hidden()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child(title),
            )
            .child(Input::new(&self.search_input))
            .child(
                div()
                    .id("search-results-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(content),
            )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.sidebar_mode == SidebarMode::Search {
            return self.render_search_panel(cx).into_any_element();
        }
        if self.sidebar_mode == SidebarMode::SourceControl {
            return self.render_source_control(cx).into_any_element();
        }
        let title = self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_TITLE));
        let content = if self.workspace.is_none() {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_EMPTY)))
                .into_any_element()
        } else {
            let rows = self.file_tree.flatten(&self.expanded_dirs);
            if rows.is_empty() {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.t(&LocalizedMessage::new(keys::EXPLORER_NO_DOCUMENTS)))
                    .into_any_element()
            } else {
                let mut list = div()
                    .id("explorer-tree-scroll")
                    .size_full()
                    .v_flex()
                    .gap_0p5()
                    .overflow_y_scroll();
                for row in rows {
                    list = list.child(self.render_tree_row(row, cx));
                }
                list.into_any_element()
            }
        };

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .px_2()
            .py_3()
            .gap_2()
            .overflow_hidden()
            .child(
                div()
                    .px_2()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child(title),
            )
            .child(div().flex_1().min_h_0().overflow_hidden().child(content))
            .into_any_element()
    }

    fn render_empty_canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::SHELL_EMPTY_TITLE));
        let description = self.t(&LocalizedMessage::new(keys::SHELL_EMPTY_DESCRIPTION));
        let open_label = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_OPEN_FOLDER));
        let new_project_label = self.t(&LocalizedMessage::new(keys::PROJECT_NEW_TITLE));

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
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("shell-new-project")
                                    .primary()
                                    .icon(IconName::Plus)
                                    .label(new_project_label)
                                    .on_click(cx.listener(Self::open_new_project_modal)),
                            )
                            .child(
                                Button::new("shell-open-folder")
                                    .outline()
                                    .icon(IconName::FolderOpen)
                                    .label(open_label)
                                    .on_click(cx.listener(Self::prompt_open_folder)),
                            ),
                    ),
            )
    }

    #[expect(clippy::too_many_lines)]
    fn render_pane_tab_bar(
        &self,
        pane_id: PaneId,
        tabs: &[PaneTab],
        active: Option<&PaneTab>,
        is_focused: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut tab_bar = TabBar::new(ElementId::Name(format!("pane-tabs-{}", pane_id.0).into()));
        let total_tabs = tabs.len();
        for (idx, tab) in tabs.iter().enumerate() {
            let doc_id = tab.document_id();
            let file_name = Path::new(doc_id.as_str()).file_name().map_or_else(
                || doc_id.as_str().to_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
            let is_preview = tab.is_preview();
            let is_dirty = tab.is_document()
                && self
                    .workspace
                    .as_ref()
                    .and_then(|ws| ws.buffer(doc_id))
                    .is_some_and(folio_workspace::DocumentBuffer::is_dirty);

            let tab_icon_asset = if is_preview {
                None
            } else {
                self.active_icon_theme
                    .as_ref()
                    .and_then(|theme| theme.file_icon_asset(&file_name))
            };
            let is_terminal = tab.is_terminal();
            let display: SharedString = if is_terminal {
                self.pty_sessions
                    .get(doc_id.as_str())
                    .map_or_else(|| "Terminal".into(), |s| s.title.clone().into())
            } else if is_preview {
                self.t(&LocalizedMessage::new(keys::PREVIEW_TAB_TITLE).with_arg("name", file_name))
            } else if is_dirty {
                format!("{file_name} •").into()
            } else {
                file_name.into()
            };

            let is_active = active == Some(tab);
            let select_tab = tab.clone();
            let close_tab = tab.clone();
            let drag_payload = DraggedTab {
                source_pane: pane_id,
                tab: tab.clone(),
                label: display.clone(),
                icon_asset: tab_icon_asset.clone(),
            };
            let close_elem_id = ElementId::Name(
                format!("tab-close:{}:{}:{}", pane_id.0, is_preview, doc_id).into(),
            );

            let mut tab_item = Tab::new().label(display).selected(is_active);
            if is_terminal {
                tab_item = tab_item.prefix(
                    div().pr_1().h_flex().items_center().child(
                        Icon::new(LucideIcon::Terminal)
                            .xsmall()
                            .text_color(cx.theme().primary),
                    ),
                );
            } else if let Some(asset) = tab_icon_asset {
                tab_item = tab_item.prefix(
                    div()
                        .pr_1()
                        .h_flex()
                        .items_center()
                        .child(icon_theme_svg_element(&asset, 16.0, cx)),
                );
            }
            let tab_item = tab_item
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate_pane_tab(pane_id, &select_tab, window, cx);
                }))
                .on_drag(drag_payload, move |drag, _, _, cx| {
                    let label = drag.label.clone();
                    let is_preview = drag.tab.is_preview();
                    let is_image = drag.tab.is_image();
                    let icon_asset = drag.icon_asset.clone();
                    cx.new(move |_| DragTabPreview {
                        label,
                        is_preview,
                        is_image,
                        icon_asset,
                    })
                })
                .drag_over::<DraggedTab>(|this, _, _, cx| {
                    this.border_l_2().border_color(cx.theme().drag_border)
                })
                .on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
                    this.handle_tab_drop(
                        drag.clone(),
                        pane_id,
                        DropPlacement::Center,
                        Some(idx),
                        window,
                        cx,
                    );
                }))
                .suffix(
                    Button::new(close_elem_id)
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.close_pane_tab(pane_id, &close_tab, window, cx);
                        })),
                );

            tab_bar = tab_bar.child(tab_item);
        }

        let empty_drop_id = ElementId::Name(format!("pane-tab-tail-{}", pane_id.0).into());
        tab_bar = tab_bar.last_empty_space(
            div()
                .id(empty_drop_id)
                .self_stretch()
                .flex_grow(1.0)
                .min_w_12()
                .drag_over::<DraggedTab>(|this, _, _, cx| this.bg(cx.theme().tokens.drop_target))
                .on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
                    this.handle_tab_drop(
                        drag.clone(),
                        pane_id,
                        DropPlacement::Center,
                        Some(total_tabs),
                        window,
                        cx,
                    );
                })),
        );

        let save_label = self.t(&LocalizedMessage::new(keys::EDITOR_ACTION_SAVE));
        let find_tooltip = self.t(&LocalizedMessage::new(keys::EDITOR_FIND_TOOLTIP));
        let split_right_tooltip = self.t(&LocalizedMessage::new(keys::EDITOR_ACTION_SPLIT_RIGHT));
        let split_down_tooltip = self.t(&LocalizedMessage::new(keys::EDITOR_ACTION_SPLIT_DOWN));
        let open_preview_tooltip =
            self.t(&LocalizedMessage::new(keys::EDITOR_ACTION_OPEN_PREVIEW_TAB));
        let is_dirty = self.active_is_dirty();
        let can_open_preview_tab = self.config.preview.mode
            == PreviewModePreference::IndependentTabs
            && active.is_some_and(PaneTab::is_document);
        let active_is_document = active.is_some_and(PaneTab::is_document);

        let mut bar = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(cx.theme().border)
            .pr_2()
            .gap_1()
            .child(div().flex_1().min_w_0().child(tab_bar));

        if can_open_preview_tab {
            bar = bar.child(
                Button::new(ElementId::Name(
                    format!("pane-open-preview-{}", pane_id.0).into(),
                ))
                .ghost()
                .xsmall()
                .icon(LucideIcon::Eye)
                .tooltip(open_preview_tooltip)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.pane_tree.focus(pane_id);
                    this.open_preview_tab_for_focused(window, cx);
                })),
            );
        }

        bar = bar
            .child(
                Button::new(ElementId::Name(
                    format!("pane-split-right-{}", pane_id.0).into(),
                ))
                .ghost()
                .xsmall()
                .icon(LucideIcon::Columns2)
                .tooltip(split_right_tooltip)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.split_pane_action(pane_id, SplitAxis::Horizontal, window, cx);
                })),
            )
            .child(
                Button::new(ElementId::Name(
                    format!("pane-split-down-{}", pane_id.0).into(),
                ))
                .ghost()
                .xsmall()
                .icon(LucideIcon::Rows2)
                .tooltip(split_down_tooltip)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.split_pane_action(pane_id, SplitAxis::Vertical, window, cx);
                })),
            );

        if is_focused && active_is_document {
            bar = bar
                .child(
                    Button::new("editor-find-button")
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::Search)
                        .tooltip(find_tooltip)
                        .on_click(cx.listener(Self::toggle_file_find)),
                )
                .child(
                    Button::new("editor-save-button")
                        .ghost()
                        .xsmall()
                        .disabled(!is_dirty)
                        .label(save_label)
                        .on_click(cx.listener(Self::save_active_document)),
                );
        }

        bar
    }

    fn compute_drop_placement(bounds: Bounds<Pixels>, position: Point<Pixels>) -> DropPlacement {
        const DROP_TARGET_SIZE: f32 = 0.2;
        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        if width <= 0.0 || height <= 0.0 {
            return DropPlacement::Center;
        }
        let edge_size = width.min(height) * DROP_TARGET_SIZE;
        let rel_x = f32::from(position.x - bounds.left());
        let rel_y = f32::from(position.y - bounds.top());

        if rel_x < edge_size
            || rel_x > width - edge_size
            || rel_y < edge_size
            || rel_y > height - edge_size
        {
            let candidates = [
                (DropPlacement::Left, rel_x),
                (DropPlacement::Right, width - rel_x),
                (DropPlacement::Top, rel_y),
                (DropPlacement::Bottom, height - rel_y),
            ];
            candidates
                .into_iter()
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(DropPlacement::Center, |(placement, _)| placement)
        } else {
            DropPlacement::Center
        }
    }

    fn render_image_viewer_pane(
        &self,
        doc_id: &DocumentId,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let rel_path = doc_id.as_str().to_owned();
        let full_path = self
            .workspace
            .as_ref()
            .map(|ws| ws.root().join(doc_id.as_str()));

        let size_label = full_path
            .as_ref()
            .and_then(|path| std::fs::metadata(path).ok())
            .map(|meta| {
                let bytes = meta.len();
                if bytes >= 1024 * 1024 {
                    #[expect(clippy::cast_precision_loss)]
                    let mb = bytes as f64 / (1024.0 * 1024.0);
                    format!("{mb:.1} MB")
                } else if bytes >= 1024 {
                    format!("{} KB", bytes / 1024)
                } else {
                    format!("{bytes} B")
                }
            });

        let meta_text: SharedString = match size_label {
            Some(sz) => format!("{rel_path}  ·  {sz}").into(),
            None => rel_path.into(),
        };

        div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .gap_3()
            .p_6()
            .bg(cx.theme().background)
            .children(full_path.map(|path| {
                img(path)
                    .max_w(relative(0.9))
                    .max_h(relative(0.85))
                    .object_fit(ObjectFit::Contain)
                    .rounded(cx.theme().radius)
            }))
            .child(
                div()
                    .px_3()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().secondary)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(meta_text),
            )
    }

    fn render_drop_target_overlay(
        placement: DropPlacement,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let base = div()
            .absolute()
            .bg(cx.theme().tokens.drop_target)
            .border_2()
            .border_color(cx.theme().drag_border)
            .rounded(cx.theme().radius);

        match placement {
            DropPlacement::Left => base.top_0().left_0().w(relative(0.5)).h_full(),
            DropPlacement::Right => base.top_0().right_0().w(relative(0.5)).h_full(),
            DropPlacement::Top => base.top_0().left_0().w_full().h(relative(0.5)),
            DropPlacement::Bottom => base.bottom_0().left_0().w_full().h(relative(0.5)),
            DropPlacement::Center => base.top_0().left_0().size_full(),
        }
    }

    #[expect(clippy::too_many_lines)]
    fn render_pane_node(
        &self,
        node: &PaneNode,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        match node {
            PaneNode::Split { id, axis, children } => {
                let split_id =
                    ElementId::Name(format!("pane-split-{}-{}", id.0, children.len()).into());
                match axis {
                    SplitAxis::Horizontal => {
                        let mut group = h_resizable(split_id);
                        for child in children {
                            group = group.child(
                                resizable_panel().child(self.render_pane_node(child, window, cx)),
                            );
                        }
                        group.into_any_element()
                    }
                    SplitAxis::Vertical => {
                        let mut group = v_resizable(split_id);
                        for child in children {
                            group = group.child(
                                resizable_panel().child(self.render_pane_node(child, window, cx)),
                            );
                        }
                        group.into_any_element()
                    }
                }
            }
            PaneNode::Leaf { id, tabs, active } => {
                let pane_id = *id;
                let is_focused = self.pane_tree.focused() == Some(pane_id);
                let has_drag = cx.has_active_drag();

                let body = match active {
                    Some(PaneTab::Document(_)) => {
                        if let Some(pe) = self.pane_editors.get(&pane_id) {
                            let mut editor_el = Editor::new(&pe.editor)
                                .bordered(false)
                                .h(relative(1.0))
                                .text_size(px(f32::from(self.config.editor.font_size_px)));
                            if let Some(ref family) = self.config.editor.font_family {
                                editor_el = editor_el.font_family(family.clone());
                            }
                            editor_el.into_any_element()
                        } else {
                            div().size_full().into_any_element()
                        }
                    }
                    Some(PaneTab::Preview(doc_id)) => {
                        let content = self
                            .doc_previews
                            .get(doc_id)
                            .unwrap_or(&PreviewContent::Empty);
                        let workspace_root =
                            self.workspace.as_ref().map(|ws| ws.root().to_path_buf());
                        let doc_dir = self
                            .workspace
                            .as_ref()
                            .and_then(|ws| ws.buffer(doc_id))
                            .and_then(|buf| buf.path().parent().map(Path::to_path_buf))
                            .and_then(|rel| workspace_root.as_ref().map(|root| root.join(rel)));
                        let scroll_handle = self
                            .pane_preview_scrolls
                            .get(&pane_id)
                            .cloned()
                            .unwrap_or_default();
                        let image_ctx = PreviewImageContext {
                            doc_dir,
                            workspace_root,
                            remote_images: Arc::clone(&self.markdown_remote_images),
                            typst_blocks: Arc::clone(&self.typst_block_cache),
                            scroll_handle,
                            font_family: self.config.preview.font_family.clone(),
                            font_size_px: self.config.preview.font_size_px,
                        };
                        render_preview_pane(
                            content,
                            &image_ctx,
                            self.t(&LocalizedMessage::new(keys::PREVIEW_TITLE)),
                            self.t(&LocalizedMessage::new(keys::PREVIEW_COMPILING)),
                            self.t(&LocalizedMessage::new(keys::PREVIEW_EMPTY)),
                            self.t(&LocalizedMessage::new(keys::PREVIEW_UNSUPPORTED)),
                            cx,
                        )
                        .into_any_element()
                    }
                    Some(PaneTab::Image(doc_id)) => {
                        self.render_image_viewer_pane(doc_id, cx).into_any_element()
                    }
                    Some(PaneTab::Terminal(doc_id)) => self
                        .render_pty_session_element_with_header(doc_id.as_str(), false, window, cx)
                        .unwrap_or_else(|| div().size_full().into_any_element()),
                    None => div().size_full().into_any_element(),
                };

                div()
                    .id(ElementId::Name(format!("pane-leaf-{}", pane_id.0).into()))
                    .size_full()
                    .relative()
                    .v_flex()
                    .overflow_hidden()
                    .bg(cx.theme().background)
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if this.pane_tree.focused() != Some(pane_id) {
                                this.pane_tree.focus(pane_id);
                                this.refresh_preview_for_active(cx);
                                cx.notify();
                            }
                        }),
                    )
                    .child(self.render_pane_tab_bar(pane_id, tabs, active.as_ref(), is_focused, cx))
                    .child(
                        div()
                            .id(ElementId::Name(format!("pane-body-{}", pane_id.0).into()))
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .relative()
                            .overflow_hidden()
                            .on_drag_move(cx.listener(
                                move |this, event: &DragMoveEvent<DraggedTab>, _, cx| {
                                    if event.bounds.contains(&event.event.position) {
                                        let placement = Self::compute_drop_placement(
                                            event.bounds,
                                            event.event.position,
                                        );
                                        let next = Some((pane_id, placement));
                                        if this.drag_split_target != next {
                                            this.drag_split_target = next;
                                            cx.notify();
                                        }
                                    }
                                },
                            ))
                            .on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
                                let placement = this
                                    .drag_split_target
                                    .and_then(|(id, dir)| (id == pane_id).then_some(dir))
                                    .unwrap_or(DropPlacement::Center);
                                this.handle_tab_drop(
                                    drag.clone(),
                                    pane_id,
                                    placement,
                                    None,
                                    window,
                                    cx,
                                );
                            }))
                            .child(body)
                            .children(
                                has_drag
                                    .then_some(self.drag_split_target)
                                    .flatten()
                                    .and_then(|(target_id, placement)| {
                                        (target_id == pane_id).then(|| {
                                            Self::render_drop_target_overlay(placement, cx)
                                        })
                                    }),
                            ),
                    )
                    .children(
                        (is_focused && self.file_find_open).then(|| self.render_file_find_bar(cx)),
                    )
                    .into_any_element()
            }
        }
    }

    fn render_file_find_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let match_count = self.count_file_find_matches();
        let has_query = !self.file_find_query.trim().is_empty();

        div()
            .id("editor-find-popover")
            .absolute()
            .top(px(40.0))
            .right(px(12.0))
            .w(px(280.0))
            .h_flex()
            .items_center()
            .gap_1()
            .p_1p5()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius_lg)
            .shadow_lg()
            .on_key_down(cx.listener(Self::on_file_find_key_down))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.file_find_input)),
            )
            .children(has_query.then(|| {
                div()
                    .text_xs()
                    .text_color(if match_count > 0 {
                        cx.theme().muted_foreground
                    } else {
                        cx.theme().danger
                    })
                    .px_1()
                    .child(match_count.to_string())
            }))
            .child(
                Button::new("editor-find-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .on_click(cx.listener(Self::close_file_find)),
            )
    }

    // Declarative diff pane with working-tree/staged metadata header.
    #[expect(clippy::too_many_lines)]
    fn render_diff_pane(&self, active: &ActiveDiff, cx: &mut Context<Self>) -> impl IntoElement {
        let label = active.label.clone();
        let diff_kind = if active.staged {
            self.t(&LocalizedMessage::new(keys::GIT_DIFF_STAGED))
        } else {
            self.t(&LocalizedMessage::new(keys::GIT_DIFF_WORKING_TREE))
        };
        let last_commit_meta: Option<SharedString> = self.commit_graph.first().map(|row| {
            SharedString::from(format!(
                "{} · {} · {}",
                row.commit.author_name, row.commit.relative_date, row.commit.short_hash
            ))
        });
        let has_files = !self.diff_state.read(cx).files().is_empty();
        let body = if has_files {
            div()
                .size_full()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .child(
                    Diff::new(&self.diff_state)
                        .size_full()
                        .soft_wrap(true)
                        .sticky_header(false),
                )
                .into_any_element()
        } else {
            div()
                .size_full()
                .v_flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::GIT_DIFF_EMPTY)))
                .into_any_element()
        };

        div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .v_flex()
            .bg(cx.theme().background)
            .child(
                div()
                    .w_full()
                    .h(px(36.0))
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(LucideIcon::GitBranch).xsmall())
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().foreground)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().secondary)
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(diff_kind),
                            )
                            .children(last_commit_meta.map(|meta| {
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(meta)
                            })),
                    )
                    .child(
                        Button::new("git-diff-close")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(Self::close_git_diff)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .w_full()
                    .overflow_hidden()
                    .child(body),
            )
    }

    // Flat declarative dispatch over the five settings categories.
    #[expect(clippy::too_many_lines)]
    #[expect(dead_code)]
    fn render_settings_body(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        match self.settings_category {
            SettingsCategory::General => {
                let is_dark = cx.theme().mode.is_dark();
                let is_es = self.locale == UiLocale::Spanish;
                let ui_font_label: SharedString = self
                    .config
                    .general
                    .ui_font_family
                    .clone()
                    .unwrap_or_else(|| {
                        self.t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION))
                            .to_string()
                    })
                    .into();
                let ui_font_size_label = format!("{} px", self.config.general.ui_font_size_px);
                render_settings_card(
                    "Appearance & Language",
                    "Interface theme, font family, size, language, and startup behavior",
                    cx,
                )
                .child(render_action_row(
                    "Interface font".into(),
                    Self::render_zed_select_trigger(
                        "settings-ui-font-family",
                        ui_font_label,
                        self.font_picker_target == Some(FontPickerTarget::UiSettings),
                        cx.listener(|this, ev: &ClickEvent, window, cx| {
                            this.open_font_picker(
                                FontPickerTarget::UiSettings,
                                ev.position(),
                                window,
                                cx,
                            );
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_action_row(
                    "Interface font size".into(),
                    render_stepper_control(
                        "settings-ui-font-size",
                        ui_font_size_label,
                        cx.listener(|this, _, window, cx| {
                            this.config.general.ui_font_size_px = this
                                .config
                                .general
                                .ui_font_size_px
                                .saturating_sub(1)
                                .max(11);
                            this.apply_ui_typography_to_theme(cx);
                            window.set_rem_size(px(f32::from(this.config.general.ui_font_size_px)));
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, window, cx| {
                            this.config.general.ui_font_size_px =
                                (this.config.general.ui_font_size_px + 1).min(24);
                            this.apply_ui_typography_to_theme(cx);
                            window.set_rem_size(px(f32::from(this.config.general.ui_font_size_px)));
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_action_row(
                    self.t(&LocalizedMessage::new(keys::SHELL_ACTION_TOGGLE_THEME)),
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("settings-theme-dark")
                                .outline()
                                .xsmall()
                                .selected(is_dark)
                                .label(self.t(&LocalizedMessage::new(keys::SHELL_THEME_DARK)))
                                .on_click(cx.listener(|this, ev, window, cx| {
                                    if !cx.theme().mode.is_dark() {
                                        this.toggle_theme(ev, window, cx);
                                    }
                                })),
                        )
                        .child(
                            Button::new("settings-theme-light")
                                .outline()
                                .xsmall()
                                .selected(!is_dark)
                                .label(self.t(&LocalizedMessage::new(keys::SHELL_THEME_LIGHT)))
                                .on_click(cx.listener(|this, ev, window, cx| {
                                    if cx.theme().mode.is_dark() {
                                        this.toggle_theme(ev, window, cx);
                                    }
                                })),
                        ),
                    cx,
                ))
                .child(render_action_row(
                    self.t(&LocalizedMessage::new(keys::SHELL_ACTION_SWITCH_LOCALE)),
                    Self::render_zed_select_trigger(
                        "settings-locale-select",
                        if is_es { "Español" } else { "English" },
                        matches!(self.settings_dropdown, Some(SettingsDropdown::Language(_))),
                        cx.listener(|this, ev: &ClickEvent, _, cx| {
                            this.font_picker_target = None;
                            this.settings_dropdown = match this.settings_dropdown {
                                Some(SettingsDropdown::Language(_)) => None,
                                _ => Some(SettingsDropdown::Language(ev.position())),
                            };
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_toggle_row(
                    "settings-restore-last-ws",
                    "Restore last workspace on launch".into(),
                    self.config.general.restore_last_workspace,
                    cx.listener(|this, checked: &bool, _, cx| {
                        this.config.general.restore_last_workspace = *checked;
                        this.persist_config();
                        cx.notify();
                    }),
                    cx,
                ))
                .into_any_element()
            }
            SettingsCategory::Appearance => self.render_appearance_settings(cx).into_any_element(),
            SettingsCategory::Editor => {
                let auto_save_mode = self.config.editor.effective_auto_save_mode();
                let auto_save_label = self.auto_save_mode_label();
                let delay_label = format!("{} ms", self.config.editor.auto_save_delay_ms);
                let editor_font_label = format!("{} px", self.config.editor.font_size_px);
                let tab_label = format!("{} spaces", self.config.editor.tab_size);
                let editor_font_family_label: SharedString = self
                    .config
                    .editor
                    .font_family
                    .clone()
                    .unwrap_or_else(|| {
                        self.t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION))
                            .to_string()
                    })
                    .into();
                div()
                    .v_flex()
                    .gap_3()
                    .child(
                        render_settings_card(
                            "Typography & Display",
                            "Editor wrapping, line numbers, font family, size, and indentation",
                            cx,
                        )
                        .child(render_action_row(
                            "Font family".into(),
                            Self::render_zed_select_trigger(
                                "settings-editor-font-family",
                                editor_font_family_label,
                                self.font_picker_target == Some(FontPickerTarget::EditorSettings),
                                cx.listener(|this, ev: &ClickEvent, window, cx| {
                                    this.open_font_picker(
                                        FontPickerTarget::EditorSettings,
                                        ev.position(),
                                        window,
                                        cx,
                                    );
                                }),
                                cx,
                            ),
                            cx,
                        ))
                        .child(render_toggle_row(
                            "settings-soft-wrap",
                            self.t(&LocalizedMessage::new(keys::SETTINGS_EDITOR_SOFT_WRAP)),
                            self.config.editor.soft_wrap,
                            cx.listener(|this, checked: &bool, window, cx| {
                                this.config.editor.soft_wrap = *checked;
                                for pe in this.pane_editors.values() {
                                    pe.editor.update(cx, |state, cx| {
                                        state.set_soft_wrap(*checked, window, cx);
                                    });
                                }
                                this.persist_config();
                                cx.notify();
                            }),
                            cx,
                        ))
                        .child(render_toggle_row(
                            "settings-editor-line-numbers",
                            "Show line numbers".into(),
                            self.config.editor.show_line_numbers,
                            cx.listener(|this, checked: &bool, _, cx| {
                                this.config.editor.show_line_numbers = *checked;
                                this.persist_config();
                                cx.notify();
                            }),
                            cx,
                        ))
                        .child(render_action_row(
                            "Font size".into(),
                            render_stepper_control(
                                "settings-editor-font",
                                editor_font_label,
                                cx.listener(|this, _, _, cx| {
                                    this.config.editor.font_size_px =
                                        this.config.editor.font_size_px.saturating_sub(1).max(11);
                                    this.persist_config();
                                    cx.notify();
                                }),
                                cx.listener(|this, _, _, cx| {
                                    this.config.editor.font_size_px =
                                        (this.config.editor.font_size_px + 1).min(24);
                                    this.persist_config();
                                    cx.notify();
                                }),
                                cx,
                            ),
                            cx,
                        ))
                        .child(render_action_row(
                            "Tab size".into(),
                            render_stepper_control(
                                "settings-editor-tab",
                                tab_label,
                                cx.listener(|this, _, _, cx| {
                                    this.config.editor.tab_size = match this.config.editor.tab_size
                                    {
                                        8 => 4,
                                        _ => 2,
                                    };
                                    this.persist_config();
                                    cx.notify();
                                }),
                                cx.listener(|this, _, _, cx| {
                                    this.config.editor.tab_size = match this.config.editor.tab_size
                                    {
                                        2 => 4,
                                        _ => 8,
                                    };
                                    this.persist_config();
                                    cx.notify();
                                }),
                                cx,
                            ),
                            cx,
                        )),
                    )
                    .child(
                        render_settings_card(
                            "Auto Save",
                            "Automatically persist modified buffers",
                            cx,
                        )
                        .child(render_action_row(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_EDITOR_AUTO_SAVE)),
                            Button::new("settings-auto-save-mode")
                                .outline()
                                .xsmall()
                                .label(auto_save_label)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cycle_auto_save_mode(cx);
                                })),
                            cx,
                        ))
                        .children(
                            (auto_save_mode == AutoSaveMode::AfterDelay).then(|| {
                                render_action_row(
                                    self.t(&LocalizedMessage::new(
                                        keys::SETTINGS_EDITOR_AUTO_SAVE_DELAY,
                                    )),
                                    render_stepper_control(
                                        "settings-auto-save-delay",
                                        delay_label,
                                        cx.listener(|this, _, _, cx| {
                                            this.config.editor.auto_save_delay_ms = this
                                                .config
                                                .editor
                                                .auto_save_delay_ms
                                                .saturating_sub(250)
                                                .max(250);
                                            this.persist_config();
                                            cx.notify();
                                        }),
                                        cx.listener(|this, _, _, cx| {
                                            this.config.editor.auto_save_delay_ms =
                                                (this.config.editor.auto_save_delay_ms + 250)
                                                    .min(10_000);
                                            this.persist_config();
                                            cx.notify();
                                        }),
                                        cx,
                                    ),
                                    cx,
                                )
                            }),
                        ),
                    )
                    .into_any_element()
            }
            SettingsCategory::Preview => {
                let debounce_label = format!("{} ms", self.config.preview.debounce_ms);
                let font_size_label = format!("{} px", self.config.preview.font_size_px);
                let font_family_label: SharedString = self
                    .config
                    .preview
                    .font_family
                    .clone()
                    .unwrap_or_else(|| {
                        self.t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION))
                            .to_string()
                    })
                    .into();
                let is_follow = self.config.preview.mode == PreviewModePreference::FollowFocus;
                div()
                    .v_flex()
                    .gap_3()
                    .child(
                        render_settings_card(
                            "Behavior & Compilation",
                            "Preview pane placement, live compilation, and scroll sync",
                            cx,
                        )
                        .child(render_action_row(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_MODE)),
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("settings-preview-follow")
                                        .outline()
                                        .xsmall()
                                        .selected(is_follow)
                                        .label(self.t(&LocalizedMessage::new(
                                            keys::SETTINGS_PREVIEW_MODE_FOLLOW_FOCUS,
                                        )))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.config.preview.mode =
                                                PreviewModePreference::FollowFocus;
                                            this.pane_tree.remove_preview_tabs();
                                            this.sync_pane_editors(window, cx);
                                            this.persist_config();
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("settings-preview-tabs")
                                        .outline()
                                        .xsmall()
                                        .selected(!is_follow)
                                        .label(self.t(&LocalizedMessage::new(
                                            keys::SETTINGS_PREVIEW_MODE_INDEPENDENT_TABS,
                                        )))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.config.preview.mode =
                                                PreviewModePreference::IndependentTabs;
                                            this.persist_config();
                                            cx.notify();
                                        })),
                                ),
                            cx,
                        ))
                        .child(render_toggle_row(
                            "settings-preview-default",
                            self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_OPEN_DEFAULT)),
                            self.config.preview.open_by_default,
                            cx.listener(|this, checked: &bool, _, cx| {
                                this.config.preview.open_by_default = *checked;
                                this.preview_open = *checked;
                                this.persist_config();
                                cx.notify();
                            }),
                            cx,
                        ))
                        .child(render_toggle_row(
                            "settings-preview-autocompile",
                            self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_AUTO_COMPILE)),
                            self.config.preview.auto_compile,
                            cx.listener(|this, checked: &bool, _, cx| {
                                this.config.preview.auto_compile = *checked;
                                this.persist_config();
                                cx.notify();
                            }),
                            cx,
                        ))
                        .child(render_action_row(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_DEBOUNCE)),
                            render_stepper_control(
                                "settings-preview-debounce",
                                debounce_label,
                                cx.listener(|this, _, _, cx| {
                                    this.config.preview.debounce_ms =
                                        this.config.preview.debounce_ms.saturating_sub(25).max(25);
                                    this.persist_config();
                                    cx.notify();
                                }),
                                cx.listener(|this, _, _, cx| {
                                    this.config.preview.debounce_ms =
                                        (this.config.preview.debounce_ms + 25).min(1000);
                                    this.persist_config();
                                    cx.notify();
                                }),
                                cx,
                            ),
                            cx,
                        ))
                        .child(render_toggle_row(
                            "settings-preview-sync-scroll",
                            self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_SYNC_SCROLL)),
                            self.config.preview.sync_scroll,
                            cx.listener(|this, checked: &bool, _, cx| {
                                this.config.preview.sync_scroll = *checked;
                                this.persist_config();
                                cx.notify();
                            }),
                            cx,
                        )),
                    )
                    .child(
                        render_settings_card(
                            "Content & Typography",
                            "Markdown & Typst rendering options",
                            cx,
                        )
                        .child(render_action_row(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_FONT_FAMILY)),
                            Self::render_zed_select_trigger(
                                "settings-preview-font-family",
                                font_family_label,
                                self.font_picker_target == Some(FontPickerTarget::PreviewSettings),
                                cx.listener(|this, ev: &ClickEvent, window, cx| {
                                    this.open_font_picker(
                                        FontPickerTarget::PreviewSettings,
                                        ev.position(),
                                        window,
                                        cx,
                                    );
                                }),
                                cx,
                            ),
                            cx,
                        ))
                        .child(render_action_row(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_FONT_SIZE)),
                            render_stepper_control(
                                "settings-preview-font",
                                font_size_label,
                                cx.listener(|this, _, _, cx| {
                                    this.config.preview.font_size_px =
                                        this.config.preview.font_size_px.saturating_sub(1).max(11);
                                    this.persist_config();
                                    cx.notify();
                                }),
                                cx.listener(|this, _, _, cx| {
                                    this.config.preview.font_size_px =
                                        (this.config.preview.font_size_px + 1).min(24);
                                    this.persist_config();
                                    cx.notify();
                                }),
                                cx,
                            ),
                            cx,
                        ))
                        .child(render_toggle_row(
                            "settings-preview-typst-blocks",
                            self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_TYPST_BLOCKS)),
                            self.config.preview.render_typst_blocks,
                            cx.listener(|this, checked: &bool, _, cx| {
                                this.config.preview.render_typst_blocks = *checked;
                                this.persist_config();
                                this.refresh_preview_for_active(cx);
                                cx.notify();
                            }),
                            cx,
                        ))
                        .child(render_toggle_row(
                            "settings-preview-html-blocks",
                            self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_HTML_BLOCKS)),
                            self.config.preview.render_html_blocks,
                            cx.listener(|this, checked: &bool, _, cx| {
                                this.config.preview.render_html_blocks = *checked;
                                this.persist_config();
                                cx.notify();
                            }),
                            cx,
                        ))
                        .child(render_toggle_row(
                            "settings-preview-remote-images",
                            self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_REMOTE_IMAGES)),
                            self.config.preview.fetch_remote_images,
                            cx.listener(|this, checked: &bool, _, cx| {
                                this.config.preview.fetch_remote_images = *checked;
                                this.persist_config();
                                cx.notify();
                            }),
                            cx,
                        ))
                        .child(render_toggle_row(
                            "settings-preview-strip-pandoc",
                            self.t(&LocalizedMessage::new(
                                keys::SETTINGS_PREVIEW_STRIP_PANDOC_ATTRS,
                            )),
                            self.config.preview.strip_pandoc_image_attrs,
                            cx.listener(|this, checked: &bool, _, cx| {
                                this.config.preview.strip_pandoc_image_attrs = *checked;
                                this.persist_config();
                                cx.notify();
                            }),
                            cx,
                        )),
                    )
                    .into_any_element()
            }
            SettingsCategory::Analyzer => render_settings_card(
                "Cross-Document Analyzer",
                "Toggle real-time diagnostic rules across your workspace",
                cx,
            )
            .child(render_toggle_row(
                "settings-rule-broken-link",
                self.t(&LocalizedMessage::new(keys::SETTINGS_ANALYZER_BROKEN_LINK)),
                self.config.analyzer.broken_link_rule,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.analyzer.broken_link_rule = *checked;
                    this.persist_config();
                    this.refresh_preview_for_active(cx);
                    cx.notify();
                }),
                cx,
            ))
            .child(render_toggle_row(
                "settings-rule-missing-asset",
                self.t(&LocalizedMessage::new(
                    keys::SETTINGS_ANALYZER_MISSING_ASSET,
                )),
                self.config.analyzer.missing_asset_rule,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.analyzer.missing_asset_rule = *checked;
                    this.persist_config();
                    this.refresh_preview_for_active(cx);
                    cx.notify();
                }),
                cx,
            ))
            .child(render_toggle_row(
                "settings-rule-format-mismatch",
                self.t(&LocalizedMessage::new(
                    keys::SETTINGS_ANALYZER_FORMAT_MISMATCH,
                )),
                self.config.analyzer.format_mismatch_rule,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.analyzer.format_mismatch_rule = *checked;
                    this.persist_config();
                    this.refresh_preview_for_active(cx);
                    cx.notify();
                }),
                cx,
            ))
            .child(render_toggle_row(
                "settings-rule-unclosed-block",
                self.t(&LocalizedMessage::new(
                    keys::SETTINGS_ANALYZER_UNCLOSED_BLOCK,
                )),
                self.config.analyzer.unclosed_block_rule,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.analyzer.unclosed_block_rule = *checked;
                    this.persist_config();
                    this.refresh_preview_for_active(cx);
                    cx.notify();
                }),
                cx,
            ))
            .child(render_toggle_row(
                "settings-rule-non-portable-path",
                self.t(&LocalizedMessage::new(
                    keys::SETTINGS_ANALYZER_NON_PORTABLE_PATH,
                )),
                self.config.analyzer.non_portable_path_rule,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.analyzer.non_portable_path_rule = *checked;
                    this.persist_config();
                    this.refresh_preview_for_active(cx);
                    cx.notify();
                }),
                cx,
            ))
            .into_any_element(),
            SettingsCategory::Languages => {
                self.render_languages_lsp_settings(cx).into_any_element()
            }
            SettingsCategory::Git => {
                let is_unified = self.config.git.default_diff_mode == DiffModePreference::Unified;
                let limit_label = format!("{} KB", self.config.git.large_patch_limit_kb);
                render_settings_card(
                    "Repository & Diffs",
                    "Status badges, background refresh, avatars, and diff layout",
                    cx,
                )
                .child(render_toggle_row(
                    "settings-git-tree-badges",
                    self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_TREE_BADGES)),
                    self.config.git.show_tree_badges,
                    cx.listener(|this, checked: &bool, _, cx| {
                        this.config.git.show_tree_badges = *checked;
                        this.persist_config();
                        cx.notify();
                    }),
                    cx,
                ))
                .child(render_toggle_row(
                    "settings-git-auto-refresh",
                    self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_AUTO_REFRESH)),
                    self.config.git.auto_refresh_on_save,
                    cx.listener(|this, checked: &bool, _, cx| {
                        this.config.git.auto_refresh_on_save = *checked;
                        this.persist_config();
                        cx.notify();
                    }),
                    cx,
                ))
                .child(render_toggle_row(
                    "settings-git-remote-avatars",
                    self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_REMOTE_AVATARS)),
                    self.config.git.fetch_remote_avatars,
                    cx.listener(|this, checked: &bool, _, cx| {
                        this.config.git.fetch_remote_avatars = *checked;
                        this.persist_config();
                        cx.notify();
                    }),
                    cx,
                ))
                .child(render_action_row(
                    self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_DEFAULT_DIFF_MODE)),
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("settings-git-diff-unified")
                                .outline()
                                .xsmall()
                                .selected(is_unified)
                                .label(self.t(&LocalizedMessage::new(keys::GIT_DIFF_MODE_UNIFIED)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.config.git.default_diff_mode = DiffModePreference::Unified;
                                    this.diff_state
                                        .update(cx, |s, cx| s.set_mode(DiffMode::Unified, cx));
                                    this.persist_config();
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("settings-git-diff-split")
                                .outline()
                                .xsmall()
                                .selected(!is_unified)
                                .label(self.t(&LocalizedMessage::new(keys::GIT_DIFF_MODE_SPLIT)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.config.git.default_diff_mode = DiffModePreference::Split;
                                    this.diff_state
                                        .update(cx, |s, cx| s.set_mode(DiffMode::Split, cx));
                                    this.persist_config();
                                    cx.notify();
                                })),
                        ),
                    cx,
                ))
                .child(render_action_row(
                    self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_LARGE_PATCH_LIMIT)),
                    render_stepper_control(
                        "settings-git-patch-limit",
                        limit_label,
                        cx.listener(|this, _, _, cx| {
                            this.config.git.large_patch_limit_kb = this
                                .config
                                .git
                                .large_patch_limit_kb
                                .saturating_sub(128)
                                .max(128);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.git.large_patch_limit_kb =
                                (this.config.git.large_patch_limit_kb + 128).min(2048);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .into_any_element()
            }
            SettingsCategory::Terminal => {
                let lines_label = self.config.terminal.max_output_lines.to_string();
                let entries_label = self.config.terminal.max_entries.to_string();
                let term_font_label = format!("{} px", self.config.terminal.font_size_px);
                let term_font_family_label = self
                    .config
                    .terminal
                    .font_family
                    .clone()
                    .or_else(|| self.config.editor.font_family.clone())
                    .unwrap_or_else(|| "System Mono".to_owned());
                let term_font_weight_label = format!("{}", self.config.terminal.font_weight);
                let shell_label = self
                    .config
                    .terminal
                    .default_shell
                    .clone()
                    .unwrap_or_else(|| "System ($SHELL)".to_owned());
                render_settings_card(
                    "Terminal & Scrollback",
                    "Shell executable, typography, and output retention limits",
                    cx,
                )
                .child(render_action_row(
                    "Default shell".into(),
                    Self::render_zed_select_trigger(
                        "settings-terminal-shell",
                        shell_label,
                        matches!(self.settings_dropdown, Some(SettingsDropdown::Shell(_))),
                        cx.listener(|this, ev: &ClickEvent, _, cx| {
                            this.font_picker_target = None;
                            this.settings_dropdown = match this.settings_dropdown {
                                Some(SettingsDropdown::Shell(_)) => None,
                                _ => Some(SettingsDropdown::Shell(ev.position())),
                            };
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_action_row(
                    "Font family".into(),
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(Self::render_zed_select_trigger(
                            "settings-terminal-font-family",
                            term_font_family_label,
                            self.font_picker_target == Some(FontPickerTarget::TerminalSettings),
                            cx.listener(|this, ev: &ClickEvent, window, cx| {
                                this.open_font_picker(
                                    FontPickerTarget::TerminalSettings,
                                    ev.position(),
                                    window,
                                    cx,
                                );
                            }),
                            cx,
                        ))
                        .children(self.config.terminal.font_family.is_some().then(|| {
                            Button::new("settings-terminal-font-family-reset")
                                .ghost()
                                .xsmall()
                                .icon(LucideIcon::RotateCcw)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.config.terminal.font_family = None;
                                    this.persist_config();
                                    cx.notify();
                                }))
                        })),
                    cx,
                ))
                .child(render_action_row(
                    "Font weight".into(),
                    render_stepper_control(
                        "settings-terminal-weight",
                        term_font_weight_label,
                        cx.listener(|this, _, _, cx| {
                            this.config.terminal.font_weight = this
                                .config
                                .terminal
                                .font_weight
                                .saturating_sub(100)
                                .max(100);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.terminal.font_weight =
                                (this.config.terminal.font_weight + 100).min(900);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_action_row(
                    "Font size".into(),
                    render_stepper_control(
                        "settings-terminal-font",
                        term_font_label,
                        cx.listener(|this, _, _, cx| {
                            this.config.terminal.font_size_px =
                                this.config.terminal.font_size_px.saturating_sub(1).max(10);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.terminal.font_size_px =
                                (this.config.terminal.font_size_px + 1).min(22);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_action_row(
                    self.t(&LocalizedMessage::new(keys::SETTINGS_TERMINAL_MAX_LINES)),
                    render_stepper_control(
                        "settings-terminal-max-lines",
                        lines_label,
                        cx.listener(|this, _, _, cx| {
                            this.config.terminal.max_output_lines = this
                                .config
                                .terminal
                                .max_output_lines
                                .saturating_sub(250)
                                .max(250);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.terminal.max_output_lines =
                                (this.config.terminal.max_output_lines + 250).min(5000);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_action_row(
                    self.t(&LocalizedMessage::new(keys::SETTINGS_TERMINAL_MAX_ENTRIES)),
                    render_stepper_control(
                        "settings-terminal-max-entries",
                        entries_label,
                        cx.listener(|this, _, _, cx| {
                            this.config.terminal.max_entries =
                                this.config.terminal.max_entries.saturating_sub(50).max(50);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.terminal.max_entries =
                                (this.config.terminal.max_entries + 50).min(1000);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .into_any_element()
            }
            SettingsCategory::Agent => self.render_agent_settings_tabbed(cx).into_any_element(),
            SettingsCategory::Keybindings => {
                let shortcuts = [
                    ("Save active document", "Ctrl + S"),
                    ("Command Palette", "Ctrl + Shift + P"),
                    ("Find in project", "Ctrl + Shift + F"),
                    ("Toggle file explorer", "Ctrl + B"),
                    ("Toggle integrated terminal", "Ctrl + J"),
                    ("Toggle Agent panel", "Ctrl + Shift + A"),
                    ("Mention files, skills, or context", "@"),
                    ("Run or insert slash command", "/"),
                    ("Send / confirm selection", "Enter / Tab"),
                    ("Insert newline in Agent prompt", "Shift + Enter"),
                ];
                let mut card = render_settings_card(
                    "Keyboard Shortcuts",
                    "Core navigation, editing, and Agent Panel bindings",
                    cx,
                );
                for (desc, keys_label) in shortcuts {
                    card = card.child(render_action_row(
                        desc.into(),
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded(cx.theme().radius)
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().foreground)
                            .child(keys_label),
                        cx,
                    ));
                }
                card.into_any_element()
            }
        }
    }

    #[expect(clippy::too_many_lines)]
    fn render_appearance_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let sub = self.appearance_sub;
        let show = |target: AppearanceSubSection| sub == AppearanceSubSection::All || sub == target;
        let is_dark = cx.theme().mode.is_dark();
        let default_label = self.t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION));
        let buf_family: SharedString = self
            .config
            .editor
            .font_family
            .clone()
            .unwrap_or_else(|| default_label.to_string())
            .into();
        let ui_family: SharedString = self
            .config
            .general
            .ui_font_family
            .clone()
            .unwrap_or_else(|| default_label.to_string())
            .into();
        let agent_family: SharedString = self
            .config
            .agent
            .ui_font_family
            .clone()
            .unwrap_or_else(|| "Inherits UI Font".to_owned())
            .into();
        let preview_family: SharedString = self
            .config
            .preview
            .font_family
            .clone()
            .unwrap_or_else(|| default_label.to_string())
            .into();
        let preview_code_family: SharedString = self
            .config
            .preview
            .code_font_family
            .clone()
            .unwrap_or_else(|| "Inherits Buffer Font".to_owned())
            .into();
        let agent_size_label = self.config.agent.ui_font_size_px.map_or_else(
            || format!("{} (UI)", self.config.general.ui_font_size_px),
            |s| format!("{s}.00"),
        );

        let mut col = div().w_full().v_flex().gap_1();

        if show(AppearanceSubSection::Theme) {
            let saved_theme_name = self.config.general.theme_name.clone();
            let preview_theme_name = self.pending_theme_preview.clone();
            let all_themes: Vec<_> = ThemeRegistry::global(cx)
                .sorted_themes()
                .into_iter()
                .filter(|cfg| self.theme_mode_filter.is_none_or(|want| cfg.mode == want))
                .cloned()
                .collect();

            let mut theme_cards = div()
                .id("theme-cards-grid")
                .w_full()
                .h_flex()
                .flex_wrap()
                .gap_2();
            for (idx, cfg) in all_themes.into_iter().enumerate() {
                let saved_mode = match self.config.general.theme {
                    ThemePreference::Light => ThemeMode::Light,
                    ThemePreference::Dark => ThemeMode::Dark,
                };
                let is_saved = saved_theme_name
                    .as_deref()
                    .is_some_and(|n| n == cfg.name.as_ref())
                    || (saved_theme_name.is_none() && cfg.is_default && cfg.mode == saved_mode);
                let is_previewing = preview_theme_name
                    .as_deref()
                    .is_some_and(|n| n == cfg.name.as_ref());
                let (bg_hex, surf_hex, pri_hex, fg_hex) = theme_preview_colors(&cfg, cx);
                let sw_bg = parse_swatch_color(&bg_hex).unwrap_or_else(|| cx.theme().background);
                let sw_surf = parse_swatch_color(&surf_hex).unwrap_or_else(|| cx.theme().secondary);
                let sw_pri = parse_swatch_color(&pri_hex).unwrap_or_else(|| cx.theme().primary);
                let sw_text = parse_swatch_color(&fg_hex).unwrap_or_else(|| cx.theme().foreground);
                let click_name = cfg.name.to_string();
                let mode_label = if cfg.mode == ThemeMode::Dark {
                    "Dark"
                } else {
                    "Light"
                };

                theme_cards = theme_cards.child(
                    div()
                        .id(ElementId::Name(format!("theme-card-{idx}").into()))
                        .w(px(210.0))
                        .p_2p5()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(if is_previewing || is_saved {
                            cx.theme().primary
                        } else {
                            cx.theme().border
                        })
                        .bg(if is_previewing || is_saved {
                            cx.theme().primary.opacity(0.08)
                        } else {
                            cx.theme().secondary
                        })
                        .cursor_pointer()
                        .hover(|s| {
                            s.border_color(cx.theme().primary.opacity(0.65))
                                .bg(cx.theme().accent.opacity(0.35))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.pending_theme_locked = true;
                            this.preview_theme_live(Some(&click_name), window, cx);
                        }))
                        .v_flex()
                        .gap_2()
                        .child(
                            div()
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(cfg.name.clone()),
                                )
                                .child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded(cx.theme().radius)
                                        .bg(cx.theme().background)
                                        .text_size(px(10.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(mode_label),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            div()
                                                .size(px(14.0))
                                                .rounded_full()
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .bg(sw_bg),
                                        )
                                        .child(
                                            div()
                                                .size(px(14.0))
                                                .rounded_full()
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .bg(sw_surf),
                                        )
                                        .child(
                                            div()
                                                .size(px(14.0))
                                                .rounded_full()
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .bg(sw_pri),
                                        )
                                        .child(
                                            div()
                                                .size(px(14.0))
                                                .rounded_full()
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .bg(sw_text),
                                        ),
                                )
                                .children(if is_previewing && !is_saved {
                                    Some(
                                        div()
                                            .text_size(px(10.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(cx.theme().warning)
                                            .child("● Preview"),
                                    )
                                } else if is_saved {
                                    Some(
                                        div()
                                            .text_size(px(10.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(cx.theme().primary)
                                            .child("● Active"),
                                    )
                                } else {
                                    None
                                }),
                        ),
                );
            }

            let theme_toolbar = div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .py_1p5()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("theme-filter-all")
                                .outline()
                                .xsmall()
                                .selected(self.theme_mode_filter.is_none())
                                .label("All")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.theme_mode_filter = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("theme-filter-dark")
                                .outline()
                                .xsmall()
                                .selected(self.theme_mode_filter == Some(ThemeMode::Dark))
                                .label("Dark")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.theme_mode_filter = Some(ThemeMode::Dark);
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("theme-filter-light")
                                .outline()
                                .xsmall()
                                .selected(self.theme_mode_filter == Some(ThemeMode::Light))
                                .label("Light")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.theme_mode_filter = Some(ThemeMode::Light);
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    Button::new("theme-open-folder")
                        .outline()
                        .xsmall()
                        .icon(LucideIcon::FolderOpen)
                        .label("Open Themes Folder")
                        .on_click(cx.listener(|_, _, _, cx| {
                            let dir = user_themes_dir();
                            let _ = std::fs::create_dir_all(&dir);
                            cx.open_url(&format!("file://{}", dir.display()));
                        })),
                );

            col = col
                .child(render_zed_section_header("Theme", cx))
                .child(render_zed_setting_row(
                    "app-theme",
                    "Theme Mode".into(),
                    "Quickly switch between dark and light mode or pick a theme below".into(),
                    self.config.general.theme != ThemePreference::Dark
                        || self.config.general.theme_name.is_some(),
                    Some(Box::new(cx.listener(|this, _, window, cx| {
                        this.select_theme(None, window, cx);
                    }))),
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("app-theme-dark")
                                .outline()
                                .xsmall()
                                .selected(is_dark)
                                .label("Dark")
                                .on_click(cx.listener(|this, ev, window, cx| {
                                    if !cx.theme().mode.is_dark() {
                                        this.toggle_theme(ev, window, cx);
                                    }
                                })),
                        )
                        .child(
                            Button::new("app-theme-light")
                                .outline()
                                .xsmall()
                                .selected(!is_dark)
                                .label("Light")
                                .on_click(cx.listener(|this, ev, window, cx| {
                                    if cx.theme().mode.is_dark() {
                                        this.toggle_theme(ev, window, cx);
                                    }
                                })),
                        ),
                    cx,
                ))
                .child(theme_toolbar)
                .children(self.pending_theme_preview.as_ref().map(|preview_name| {
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .my_1()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(cx.theme().primary.opacity(0.65))
                        .bg(cx.theme().primary.opacity(0.1))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child(format!("Previewing theme: {preview_name}")),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("theme-preview-cancel")
                                        .outline()
                                        .xsmall()
                                        .label("Cancel")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.revert_theme_preview(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("theme-preview-confirm")
                                        .primary()
                                        .xsmall()
                                        .label("Confirm & Save")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.confirm_theme_preview(window, cx);
                                        })),
                                ),
                        )
                }))
                .child(theme_cards);
        }

        if show(AppearanceSubSection::IconThemes) {
            col = col
                .child(render_zed_section_header("Icon Themes", cx))
                .child(self.render_icon_themes_settings(cx));
        }

        if show(AppearanceSubSection::BufferFont) {
            col = col
                .child(render_zed_section_header("Buffer Font", cx))
                .child(render_zed_setting_row(
                    "app-buf-family",
                    "Font Family".into(),
                    "Font family for editor text.".into(),
                    self.config.editor.font_family.is_some(),
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.editor.font_family = None;
                        this.persist_config();
                        cx.notify();
                    }))),
                    Self::render_zed_select_trigger(
                        "app-buf-family-btn",
                        buf_family,
                        self.font_picker_target == Some(FontPickerTarget::EditorSettings),
                        cx.listener(|this, ev: &ClickEvent, window, cx| {
                            this.open_font_picker(
                                FontPickerTarget::EditorSettings,
                                ev.position(),
                                window,
                                cx,
                            );
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-buf-size",
                    "Font Size".into(),
                    "Font size for editor text.".into(),
                    self.config.editor.font_size_px != 14,
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.editor.font_size_px = 14;
                        this.persist_config();
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-buf-size-step",
                        format!("{}.00", self.config.editor.font_size_px),
                        cx.listener(|this, _, _, cx| {
                            this.config.editor.font_size_px =
                                this.config.editor.font_size_px.saturating_sub(1).max(10);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.editor.font_size_px =
                                (this.config.editor.font_size_px + 1).min(28);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-buf-weight",
                    "Font Weight".into(),
                    "Font weight for editor text (100-900).".into(),
                    self.config.editor.font_weight != 400,
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.editor.font_weight = 400;
                        this.persist_config();
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-buf-weight-step",
                        self.config.editor.font_weight.to_string(),
                        cx.listener(|this, _, _, cx| {
                            this.config.editor.font_weight =
                                this.config.editor.font_weight.saturating_sub(100).max(100);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.editor.font_weight =
                                (this.config.editor.font_weight + 100).min(900);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-buf-lh",
                    "Line Height".into(),
                    "Line height for editor text.".into(),
                    self.config.editor.line_height != "comfortable",
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        "comfortable".clone_into(&mut this.config.editor.line_height);
                        this.persist_config();
                        cx.notify();
                    }))),
                    Button::new("app-buf-lh-btn")
                        .outline()
                        .xsmall()
                        .label(match self.config.editor.line_height.as_str() {
                            "compact" => "Compact",
                            "spacious" => "Spacious",
                            _ => "Comfortable",
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = match this.config.editor.line_height.as_str() {
                                "compact" => "comfortable",
                                "comfortable" => "spacious",
                                _ => "compact",
                            };
                            next.clone_into(&mut this.config.editor.line_height);
                            this.persist_config();
                            cx.notify();
                        })),
                    cx,
                ));
        }

        if show(AppearanceSubSection::UiFont) {
            col = col
                .child(render_zed_section_header("UI Font", cx))
                .child(render_zed_setting_row(
                    "app-ui-family",
                    "Font Family".into(),
                    "Font family for UI elements.".into(),
                    self.config.general.ui_font_family.is_some(),
                    Some(Box::new(cx.listener(|this, _, window, cx| {
                        this.config.general.ui_font_family = None;
                        let mode = cx.theme().mode;
                        Theme::change(mode, Some(window), cx);
                        apply_folio_highlight_theme(cx, mode == ThemeMode::Dark);
                        this.apply_ui_typography_to_theme(cx);
                        this.persist_config();
                        cx.notify();
                    }))),
                    Self::render_zed_select_trigger(
                        "app-ui-family-btn",
                        ui_family,
                        self.font_picker_target == Some(FontPickerTarget::UiSettings),
                        cx.listener(|this, ev: &ClickEvent, window, cx| {
                            this.open_font_picker(
                                FontPickerTarget::UiSettings,
                                ev.position(),
                                window,
                                cx,
                            );
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-ui-size",
                    "Font Size".into(),
                    "Font size for UI elements.".into(),
                    self.config.general.ui_font_size_px != 16,
                    Some(Box::new(cx.listener(|this, _, window, cx| {
                        this.config.general.ui_font_size_px = 16;
                        this.apply_ui_typography_to_theme(cx);
                        window.set_rem_size(px(16.0));
                        this.persist_config();
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-ui-size-step",
                        format!("{}.00", self.config.general.ui_font_size_px),
                        cx.listener(|this, _, window, cx| {
                            this.config.general.ui_font_size_px = this
                                .config
                                .general
                                .ui_font_size_px
                                .saturating_sub(1)
                                .max(11);
                            this.apply_ui_typography_to_theme(cx);
                            window.set_rem_size(px(f32::from(this.config.general.ui_font_size_px)));
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, window, cx| {
                            this.config.general.ui_font_size_px =
                                (this.config.general.ui_font_size_px + 1).min(24);
                            this.apply_ui_typography_to_theme(cx);
                            window.set_rem_size(px(f32::from(this.config.general.ui_font_size_px)));
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-ui-weight",
                    "Font Weight".into(),
                    "Font weight for UI elements (100-900).".into(),
                    self.config.general.ui_font_weight != 400,
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.general.ui_font_weight = 400;
                        this.persist_config();
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-ui-weight-step",
                        self.config.general.ui_font_weight.to_string(),
                        cx.listener(|this, _, _, cx| {
                            this.config.general.ui_font_weight = this
                                .config
                                .general
                                .ui_font_weight
                                .saturating_sub(100)
                                .max(100);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.general.ui_font_weight =
                                (this.config.general.ui_font_weight + 100).min(900);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ));
        }

        if show(AppearanceSubSection::AgentFont) {
            col = col
                .child(render_zed_section_header("Agent Panel Font", cx))
                .child(render_zed_setting_row(
                    "app-agent-family",
                    "Font Family".into(),
                    "Font family for the Agent Panel. Falls back to the UI font family.".into(),
                    self.config.agent.ui_font_family.is_some(),
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.agent.ui_font_family = None;
                        this.persist_config();
                        cx.notify();
                    }))),
                    Self::render_zed_select_trigger(
                        "app-agent-family-btn",
                        agent_family,
                        self.font_picker_target == Some(FontPickerTarget::AgentUiSettings),
                        cx.listener(|this, ev: &ClickEvent, window, cx| {
                            this.open_font_picker(
                                FontPickerTarget::AgentUiSettings,
                                ev.position(),
                                window,
                                cx,
                            );
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-agent-size",
                    "Font Size".into(),
                    "Font size for the Agent Panel. Falls back to the UI font size.".into(),
                    self.config.agent.ui_font_size_px.is_some(),
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.agent.ui_font_size_px = None;
                        this.persist_config();
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-agent-size-step",
                        agent_size_label,
                        cx.listener(|this, _, _, cx| {
                            let cur = this
                                .config
                                .agent
                                .ui_font_size_px
                                .unwrap_or(this.config.general.ui_font_size_px);
                            this.config.agent.ui_font_size_px = Some(cur.saturating_sub(1).max(11));
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            let cur = this
                                .config
                                .agent
                                .ui_font_size_px
                                .unwrap_or(this.config.general.ui_font_size_px);
                            this.config.agent.ui_font_size_px = Some((cur + 1).min(24));
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ));
        }

        if show(AppearanceSubSection::PreviewFont) {
            col = col
                .child(render_zed_section_header("Markdown Preview Font", cx))
                .child(render_zed_setting_row(
                    "app-prev-family",
                    "Font Family".into(),
                    "Font family for the markdown preview. Falls back to the UI font family."
                        .into(),
                    self.config.preview.font_family.is_some(),
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.preview.font_family = None;
                        this.persist_config();
                        this.refresh_preview_for_active(cx);
                        cx.notify();
                    }))),
                    Self::render_zed_select_trigger(
                        "app-prev-family-btn",
                        preview_family,
                        self.font_picker_target == Some(FontPickerTarget::PreviewSettings),
                        cx.listener(|this, ev: &ClickEvent, window, cx| {
                            this.open_font_picker(
                                FontPickerTarget::PreviewSettings,
                                ev.position(),
                                window,
                                cx,
                            );
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-prev-code-family",
                    "Code Font Family".into(),
                    "Font family for code blocks in the markdown preview. Falls back to the editor font family.".into(),
                    self.config.preview.code_font_family.is_some(),
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.preview.code_font_family = None;
                        this.persist_config();
                        this.refresh_preview_for_active(cx);
                        cx.notify();
                    }))),
                    Self::render_zed_select_trigger(
                        "app-prev-code-family-btn",
                        preview_code_family,
                        self.font_picker_target == Some(FontPickerTarget::PreviewCodeSettings),
                        cx.listener(|this, ev: &ClickEvent, window, cx| {
                            this.open_font_picker(
                                FontPickerTarget::PreviewCodeSettings,
                                ev.position(),
                                window,
                                cx,
                            );
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-prev-size",
                    "Font Size".into(),
                    "Font size for the markdown preview.".into(),
                    self.config.preview.font_size_px != 15,
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.preview.font_size_px = 15;
                        this.persist_config();
                        this.refresh_preview_for_active(cx);
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-prev-size-step",
                        format!("{}.00", self.config.preview.font_size_px),
                        cx.listener(|this, _, _, cx| {
                            this.config.preview.font_size_px =
                                this.config.preview.font_size_px.saturating_sub(1).max(11);
                            this.persist_config();
                            this.refresh_preview_for_active(cx);
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.preview.font_size_px =
                                (this.config.preview.font_size_px + 1).min(24);
                            this.persist_config();
                            this.refresh_preview_for_active(cx);
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ))
                .child(render_zed_setting_row(
                    "app-prev-heading-weight",
                    "Heading Font Weight".into(),
                    "Font weight for headings in the markdown preview, in CSS units from 100 to 900.".into(),
                    self.config.preview.heading_font_weight != 600,
                    Some(Box::new(cx.listener(|this, _, _, cx| {
                        this.config.preview.heading_font_weight = 600;
                        this.persist_config();
                        cx.notify();
                    }))),
                    render_stepper_control(
                        "app-prev-heading-weight-step",
                        self.config.preview.heading_font_weight.to_string(),
                        cx.listener(|this, _, _, cx| {
                            this.config.preview.heading_font_weight = this
                                .config
                                .preview
                                .heading_font_weight
                                .saturating_sub(100)
                                .max(100);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.config.preview.heading_font_weight =
                                (this.config.preview.heading_font_weight + 100).min(900);
                            this.persist_config();
                            cx.notify();
                        }),
                        cx,
                    ),
                    cx,
                ));
        }

        col
    }

    fn reload_active_icon_theme_for_appearance(&mut self, cx: &App) {
        let prefer_dark = cx.theme().mode.is_dark();
        let variant = self.config.general.icon_theme_variant.as_deref();
        self.active_icon_theme = self
            .config
            .general
            .icon_theme
            .as_deref()
            .and_then(|id| load_installed_icon_theme(id, variant, prefer_dark));
    }

    fn refresh_icon_theme_registry(&mut self, cx: &mut Context<Self>) {
        if self.icon_theme_refreshing {
            return;
        }
        self.icon_theme_refreshing = true;
        self.icon_theme_status = Some("Fetching Zed Icon Themes…".to_owned());
        self.ensure_lsp_animation_ticker(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { fetch_icon_theme_registry() })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.icon_theme_refreshing = false;
                match res {
                    Ok(exts) => {
                        shell.installed_icon_theme_ids = discover_installed_icon_theme_ids();
                        shell.icon_theme_status =
                            Some(format!("Loaded {} icon themes", exts.len()));
                        shell.icon_theme_registry = exts;
                    }
                    Err(err) => {
                        shell.icon_theme_status = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn install_icon_theme(
        &mut self,
        ext: ZedIconThemeExtension,
        activate_after: bool,
        cx: &mut Context<Self>,
    ) {
        let id = ext.id.clone();
        let name = ext.name.clone();
        if self.installing_icon_theme_ids.contains(&id) {
            return;
        }
        self.installing_icon_theme_ids.insert(id.clone());
        self.icon_theme_status = Some(format!("Installing {name}…"));
        self.ensure_lsp_animation_ticker(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { install_icon_theme_package(&ext) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.installing_icon_theme_ids.remove(&id);
                match res {
                    Ok(_) => {
                        shell.installed_icon_theme_ids = discover_installed_icon_theme_ids();
                        shell.installed_icon_variants = list_installed_icon_theme_variants();
                        shell.icon_theme_status = Some(format!("Installed {name}"));
                        shell
                            .icon_theme_recent_reactions
                            .insert(id.clone(), (true, None, std::time::Instant::now()));
                        if activate_after {
                            shell.select_icon_theme(Some(id), None, cx);
                        }
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        shell.icon_theme_status = Some(format!("Failed {name}: {msg}"));
                        shell
                            .icon_theme_recent_reactions
                            .insert(id, (false, Some(msg), std::time::Instant::now()));
                    }
                }
                shell.ensure_lsp_animation_ticker(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn uninstall_icon_theme(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Err(err) = uninstall_icon_theme_package(id) {
            let msg = err.to_string();
            self.icon_theme_status = Some(msg.clone());
            self.icon_theme_recent_reactions
                .insert(id.to_owned(), (false, Some(msg), std::time::Instant::now()));
        } else {
            self.installed_icon_theme_ids.remove(id);
            self.installed_icon_variants = list_installed_icon_theme_variants();
            if self.config.general.icon_theme.as_deref() == Some(id) {
                self.config.general.icon_theme = None;
                self.config.general.icon_theme_variant = None;
                self.active_icon_theme = None;
                self.persist_config();
            }
            self.icon_theme_status = Some(format!("Removed {id}"));
            self.icon_theme_recent_reactions.insert(
                id.to_owned(),
                (true, Some("Removed".to_owned()), std::time::Instant::now()),
            );
        }
        self.ensure_lsp_animation_ticker(cx);
        cx.notify();
    }

    fn preview_icon_theme_live(
        &mut self,
        ext_id: Option<&str>,
        variant: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let prefer_dark = cx.theme().mode.is_dark();
        self.pending_icon_theme_preview =
            Some((ext_id.map(str::to_owned), variant.map(str::to_owned)));
        self.active_icon_theme =
            ext_id.and_then(|id| load_installed_icon_theme(id, variant, prefer_dark));
        cx.notify();
    }

    fn revert_icon_theme_preview(&mut self, cx: &mut Context<Self>) {
        self.pending_icon_theme_preview = None;
        self.pending_icon_theme_locked = false;
        self.reload_active_icon_theme_for_appearance(cx);
        cx.notify();
    }

    fn confirm_icon_theme_preview(&mut self, cx: &mut Context<Self>) {
        self.pending_icon_theme_locked = false;
        if let Some((ext_id, variant)) = self.pending_icon_theme_preview.take() {
            self.select_icon_theme(ext_id, variant, cx);
        } else {
            cx.notify();
        }
    }

    fn select_icon_theme(
        &mut self,
        id: Option<String>,
        variant: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.pending_icon_theme_preview = None;
        self.pending_icon_theme_locked = false;
        self.config.general.icon_theme = id;
        self.config.general.icon_theme_variant = variant;
        self.reload_active_icon_theme_for_appearance(cx);
        self.persist_config();
        cx.notify();
    }

    #[expect(clippy::too_many_lines)]
    fn render_icon_theme_card(
        &self,
        idx: usize,
        ext: &ZedIconThemeExtension,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_installed = self.installed_icon_theme_ids.contains(&ext.id);
        let is_installing = self.installing_icon_theme_ids.contains(&ext.id);
        let is_active = self.config.general.icon_theme.as_deref() == Some(ext.id.as_str());
        let reaction = self.icon_theme_recent_reactions.get(&ext.id);

        let (border_color, card_bg) = if is_installing {
            (
                cx.theme().primary.opacity(0.60),
                cx.theme().primary.opacity(0.05),
            )
        } else if let Some((ok, _, ts)) = reaction {
            let elapsed = ts.elapsed().as_secs_f32();
            let fade = (1.0 - (elapsed / 2.4)).clamp(0.15, 1.0);
            if *ok {
                (
                    cx.theme().success.opacity(0.8 * fade),
                    cx.theme().success.opacity(0.08 * fade),
                )
            } else {
                (
                    cx.theme().danger.opacity(0.85 * fade),
                    cx.theme().danger.opacity(0.08 * fade),
                )
            }
        } else if is_active {
            (cx.theme().primary, cx.theme().primary.opacity(0.08))
        } else {
            (cx.theme().border, cx.theme().secondary)
        };

        let mut title_row = div()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h_flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(ext.name.clone()),
            );

        if !ext.version.trim().is_empty() {
            let ver = if ext.version.starts_with('v') {
                ext.version.clone()
            } else {
                format!("v{}", ext.version)
            };
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(ver),
            );
        }

        if ext.download_count > 0 {
            let dl_label = if ext.download_count >= 1000 {
                format!("{}k downloads", ext.download_count / 1000)
            } else {
                format!("{} downloads", ext.download_count)
            };
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(dl_label),
            );
        }

        let mut meta_row = div().h_flex().items_center().gap_2().flex_wrap();
        if !ext.authors.is_empty() {
            meta_row = meta_row.child(
                div()
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(ext.authors.join(", ")),
            );
        }
        if !ext.repository.trim().is_empty() {
            let repo_url = ext.repository.clone();
            meta_row = meta_row.child(
                Button::new(ElementId::Name(format!("icon-theme-repo-{idx}").into()))
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::GitBranch)
                    .label("Repo")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.open_url(&repo_url);
                    })),
            );
        }
        if let Some((ok, Some(note), _)) = reaction {
            meta_row = meta_row.child(
                div()
                    .text_size(px(10.0))
                    .text_color(if *ok {
                        cx.theme().success
                    } else {
                        cx.theme().danger
                    })
                    .child(note.clone()),
            );
        }

        let ext_clone = ext.clone();
        let id_use = ext.id.clone();
        let id_remove = ext.id.clone();
        let action_el = if is_installing {
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .px_2p5()
                .py_1()
                .rounded(cx.theme().radius)
                .bg(cx.theme().primary.opacity(0.14))
                .text_xs()
                .text_color(cx.theme().primary)
                .child(Spinner::new().xsmall().color(cx.theme().primary))
                .child("Installing…")
                .into_any_element()
        } else if is_installed {
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .child(if is_active {
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().primary.opacity(0.16))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().primary)
                        .child("● Active")
                        .into_any_element()
                } else {
                    Button::new(ElementId::Name(format!("icon-theme-use-{idx}").into()))
                        .primary()
                        .xsmall()
                        .label("Use")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_icon_theme(Some(id_use.clone()), None, cx);
                        }))
                        .into_any_element()
                })
                .child(
                    Button::new(ElementId::Name(format!("icon-theme-remove-{idx}").into()))
                        .outline()
                        .xsmall()
                        .label("Remove")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.uninstall_icon_theme(&id_remove, cx);
                        })),
                )
                .into_any_element()
        } else {
            Button::new(ElementId::Name(format!("icon-theme-install-{idx}").into()))
                .primary()
                .xsmall()
                .label("Install")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.install_icon_theme(ext_clone.clone(), true, cx);
                }))
                .into_any_element()
        };

        div()
            .id(ElementId::Name(format!("icon-theme-card-{idx}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(border_color)
            .bg(card_bg)
            .hover(|s| {
                s.bg(cx.theme().accent.opacity(0.32))
                    .border_color(cx.theme().primary.opacity(0.45))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .gap_1()
                    .child(title_row)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(ext.description.clone()),
                    )
                    .child(meta_row),
            )
            .child(action_el)
    }

    #[expect(clippy::too_many_lines)]
    fn render_icon_themes_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let needle = self.icon_theme_filter.trim().to_ascii_lowercase();
        let total = self.icon_theme_registry.len();
        let installed_count = self.installed_icon_theme_ids.len();

        let mut list = div().w_full().v_flex().gap_2();
        if total == 0 {
            list = list.child(
                div()
                    .p_4()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Click Refresh to fetch Zed Icon Themes from api.zed.dev/extensions."),
            );
        } else {
            for (idx, ext) in self
                .icon_theme_registry
                .iter()
                .filter(|ext| {
                    let is_inst = self.installed_icon_theme_ids.contains(&ext.id);
                    if let Some(only) = self.icon_theme_only_installed
                        && is_inst != only
                    {
                        return false;
                    }
                    needle.is_empty()
                        || ext.name.to_ascii_lowercase().contains(&needle)
                        || ext.id.to_ascii_lowercase().contains(&needle)
                        || ext.description.to_ascii_lowercase().contains(&needle)
                })
                .take(40)
                .enumerate()
            {
                list = list.child(self.render_icon_theme_card(idx, ext, cx));
            }
        }

        let refresh_btn = if self.icon_theme_refreshing {
            Button::new("icon-theme-refresh")
                .outline()
                .xsmall()
                .loading(true)
                .label("Refreshing…")
        } else {
            Button::new("icon-theme-refresh")
                .outline()
                .xsmall()
                .icon(LucideIcon::RefreshCw)
                .label("Refresh")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_icon_theme_registry(cx);
                }))
        };

        let variants = &self.installed_icon_variants;
        let saved_ext = self.config.general.icon_theme.as_deref();
        let saved_variant = self.config.general.icon_theme_variant.as_deref();
        let active_resolved_name = self
            .active_icon_theme
            .as_ref()
            .map(|t| t.theme.name.as_str());

        let mut variant_cards = div()
            .id("icon-theme-variants-grid")
            .w_full()
            .v_flex()
            .gap_1();

        let is_default_saved = saved_ext.is_none();
        let is_default_preview = self
            .pending_icon_theme_preview
            .as_ref()
            .is_some_and(|(e, _)| e.is_none());
        variant_cards = variant_cards.child(
            div()
                .id("icon-variant-default")
                .w_full()
                .px_3()
                .py_2()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(if is_default_preview || is_default_saved {
                    cx.theme().primary
                } else {
                    cx.theme().border
                })
                .bg(if is_default_preview || is_default_saved {
                    cx.theme().primary.opacity(0.08)
                } else {
                    cx.theme().secondary
                })
                .cursor_pointer()
                .hover(|s| {
                    s.border_color(cx.theme().primary.opacity(0.65))
                        .bg(cx.theme().accent.opacity(0.35))
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.pending_icon_theme_locked = true;
                    this.preview_icon_theme_live(None, None, cx);
                }))
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(LucideIcon::Folder)
                                .xsmall()
                                .text_color(cx.theme().muted_foreground),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child("Default (Lucide)"),
                        ),
                )
                .children(if is_default_preview && !is_default_saved {
                    Some(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().warning)
                            .child("● Preview"),
                    )
                } else if is_default_saved {
                    Some(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().primary)
                            .child("● Active"),
                    )
                } else {
                    None
                }),
        );

        for (vidx, var) in variants.iter().enumerate() {
            let is_saved = saved_ext == Some(var.extension_id.as_str())
                && (saved_variant == Some(var.name.as_str())
                    || (saved_variant.is_none()
                        && active_resolved_name == Some(var.name.as_str())));
            let is_preview = self
                .pending_icon_theme_preview
                .as_ref()
                .is_some_and(|(e, v)| {
                    e.as_deref() == Some(var.extension_id.as_str())
                        && v.as_deref() == Some(var.name.as_str())
                });
            let click_ext = var.extension_id.clone();
            let click_var = var.name.clone();
            let sample_icon = var.sample_folder_asset.as_deref().map_or_else(
                || {
                    Icon::new(LucideIcon::Folder)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground)
                        .into_any_element()
                },
                |asset| icon_theme_svg_element(asset, 16.0, cx),
            );

            variant_cards = variant_cards.child(
                div()
                    .id(ElementId::Name(format!("icon-variant-{vidx}").into()))
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(if is_preview || is_saved {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .bg(if is_preview || is_saved {
                        cx.theme().primary.opacity(0.08)
                    } else {
                        cx.theme().secondary
                    })
                    .cursor_pointer()
                    .hover(|s| {
                        s.border_color(cx.theme().primary.opacity(0.65))
                            .bg(cx.theme().accent.opacity(0.35))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pending_icon_theme_locked = true;
                        this.preview_icon_theme_live(Some(&click_ext), Some(&click_var), cx);
                    }))
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(sample_icon)
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(var.name.clone()),
                            )
                            .children((!var.appearance.is_empty()).then(|| {
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().background)
                                    .text_size(px(10.0))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(var.appearance.clone())
                            }))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(var.extension_id.clone()),
                            ),
                    )
                    .children(if is_preview && !is_saved {
                        Some(
                            div()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().warning)
                                .child("● Preview"),
                        )
                    } else if is_saved {
                        Some(
                            div()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().primary)
                                .child("● Active"),
                        )
                    } else {
                        None
                    }),
            );
        }

        div()
            .w_full()
            .v_flex()
            .gap_2p5()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(format!(
                        "Active Icon Theme ({} variants installed)",
                        variants.len()
                    )),
            )
            .children(self.pending_icon_theme_preview.as_ref().map(|(e, v)| {
                let label = match (e.as_deref(), v.as_deref()) {
                    (_, Some(name)) => name.to_owned(),
                    (Some(id), None) => id.to_owned(),
                    (None, None) => "Default (Lucide)".to_owned(),
                };
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().primary.opacity(0.65))
                    .bg(cx.theme().primary.opacity(0.1))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(format!("Previewing icon theme: {label}")),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("icon-theme-preview-cancel")
                                    .outline()
                                    .xsmall()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.revert_icon_theme_preview(cx);
                                    })),
                            )
                            .child(
                                Button::new("icon-theme-preview-confirm")
                                    .primary()
                                    .xsmall()
                                    .label("Confirm & Save")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_icon_theme_preview(cx);
                                    })),
                            ),
                    )
            }))
            .child(variant_cards)
            .child(
                div()
                    .pt_2()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{total} icon theme packs · {installed_count} installed"
                            )),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .children(self.config.general.icon_theme.is_some().then(|| {
                                Button::new("icon-theme-reset-default")
                                    .outline()
                                    .xsmall()
                                    .label("Use Default Icons")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.select_icon_theme(None, None, cx);
                                    }))
                            }))
                            .child(refresh_btn),
                    ),
            )
            .children(self.icon_theme_status.as_ref().map(|msg| {
                let is_busy =
                    self.icon_theme_refreshing || !self.installing_icon_theme_ids.is_empty();
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2p5()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().primary.opacity(0.08))
                    .text_xs()
                    .text_color(cx.theme().primary)
                    .children(is_busy.then(|| Spinner::new().xsmall().color(cx.theme().primary)))
                    .child(msg.clone())
            }))
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.icon_theme_filter_input)),
                    )
                    .child(
                        Button::new("icon-theme-filter-all")
                            .outline()
                            .xsmall()
                            .selected(self.icon_theme_only_installed.is_none())
                            .label("All")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.icon_theme_only_installed = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("icon-theme-filter-installed")
                            .outline()
                            .xsmall()
                            .selected(self.icon_theme_only_installed == Some(true))
                            .label("Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.icon_theme_only_installed = Some(true);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("icon-theme-filter-available")
                            .outline()
                            .xsmall()
                            .selected(self.icon_theme_only_installed == Some(false))
                            .label("Not Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.icon_theme_only_installed = Some(false);
                                cx.notify();
                            })),
                    ),
            )
            .child(list)
    }

    fn ensure_lsp_animation_ticker(&mut self, cx: &mut Context<Self>) {
        if self.lsp_anim_task.is_some() {
            return;
        }
        self.lsp_anim_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(80))
                    .await;
                let keep_running = this
                    .update(cx, |shell, cx| {
                        let now = std::time::Instant::now();
                        shell
                            .lsp_recent_reactions
                            .retain(|_, (_, _, ts)| now.duration_since(*ts).as_millis() < 2400);
                        shell
                            .acp_recent_reactions
                            .retain(|_, (_, _, ts)| now.duration_since(*ts).as_millis() < 2400);
                        shell
                            .icon_theme_recent_reactions
                            .retain(|_, (_, _, ts)| now.duration_since(*ts).as_millis() < 2400);
                        let active = !shell.lsp_recent_reactions.is_empty()
                            || !shell.acp_recent_reactions.is_empty()
                            || !shell.icon_theme_recent_reactions.is_empty();
                        if active {
                            cx.notify();
                        } else {
                            shell.lsp_anim_task = None;
                        }
                        active
                    })
                    .unwrap_or(false);
                if !keep_running {
                    break;
                }
            }
        }));
    }

    fn refresh_lsp_registry(&mut self, cx: &mut Context<Self>) {
        if self.lsp_refreshing {
            return;
        }
        self.lsp_refreshing = true;
        self.lsp_registry_status = Some("Fetching mason-registry…".to_owned());
        self.ensure_lsp_animation_ticker(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { fetch_lsp_registry() })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.lsp_refreshing = false;
                match res {
                    Ok(pkgs) => {
                        shell.installed_lsp_names = discover_installed_lsp_names(&pkgs);
                        shell.lsp_registry_status =
                            Some(format!("Loaded {} language servers", pkgs.len()));
                        shell.lsp_registry = pkgs;
                    }
                    Err(err) => {
                        shell.lsp_registry_status = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn install_lsp_server(&mut self, pkg: LspRegistryPackage, cx: &mut Context<Self>) {
        let name = pkg.name.clone();
        if self.installing_lsp_names.contains(&name) {
            return;
        }
        match pkg.check_compatibility() {
            LspCompatibility::Supported => {}
            LspCompatibility::UnsupportedPlatform { reason } => {
                self.lsp_registry_status = Some(format!("{name}: {reason}"));
                self.lsp_recent_reactions
                    .insert(name, (false, Some(reason), std::time::Instant::now()));
                self.ensure_lsp_animation_ticker(cx);
                cx.notify();
                return;
            }
            LspCompatibility::MissingTool { tool } => {
                let reason = format!("Requires `{tool}` on PATH");
                self.lsp_registry_status = Some(format!("{name}: {reason}"));
                self.lsp_recent_reactions
                    .insert(name, (false, Some(reason), std::time::Instant::now()));
                self.ensure_lsp_animation_ticker(cx);
                cx.notify();
                return;
            }
        }
        self.installing_lsp_names.insert(name.clone());
        self.lsp_registry_status = Some(format!("Installing {name}…"));
        self.ensure_lsp_animation_ticker(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { install_lsp_package(&pkg) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.installing_lsp_names.remove(&name);
                match res {
                    Ok(_) => {
                        shell.installed_lsp_names =
                            discover_installed_lsp_names(&shell.lsp_registry);
                        shell.lsp_registry_status = Some(format!("Installed {name}"));
                        shell
                            .lsp_recent_reactions
                            .insert(name, (true, None, std::time::Instant::now()));
                        shell.attach_lsp_to_open_editors(cx);
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        shell.lsp_registry_status = Some(format!("Failed {name}: {msg}"));
                        shell
                            .lsp_recent_reactions
                            .insert(name, (false, Some(msg), std::time::Instant::now()));
                    }
                }
                shell.ensure_lsp_animation_ticker(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn uninstall_lsp_server(&mut self, name: &str, cx: &mut Context<Self>) {
        self.lsp_clients.remove(name);
        if let Err(err) = uninstall_lsp_package(name) {
            let msg = err.to_string();
            self.lsp_registry_status = Some(msg.clone());
            self.lsp_recent_reactions.insert(
                name.to_owned(),
                (false, Some(msg), std::time::Instant::now()),
            );
        } else {
            self.installed_lsp_names.remove(name);
            self.lsp_registry_status = Some(format!("Removed {name}"));
            self.lsp_recent_reactions.insert(
                name.to_owned(),
                (true, Some("Removed".to_owned()), std::time::Instant::now()),
            );
        }
        self.ensure_lsp_animation_ticker(cx);
        cx.notify();
    }

    fn attach_lsp_to_open_editors(&mut self, cx: &mut Context<Self>) {
        let Some(ws_root) = self.workspace.as_ref().map(|w| w.root().to_path_buf()) else {
            return;
        };
        let open_docs: Vec<(PathBuf, String)> = self
            .pane_editors
            .values()
            .filter_map(|pe| {
                let doc_id = pe.doc_id.as_ref()?;
                let text = pe.editor.read(cx).value().to_string();
                Some((ws_root.join(doc_id.as_str()), text))
            })
            .collect();
        for (abs_path, text) in open_docs {
            self.notify_lsp_document(&abs_path, &text, false, cx);
        }
    }

    fn drain_lsp_events(&mut self, cx: &mut Context<Self>) {
        let mut updated_paths: Vec<PathBuf> = Vec::new();
        while let Ok(ev) = self.lsp_event_rx.try_recv() {
            match ev {
                LspEvent::Diagnostics {
                    server,
                    path,
                    items,
                } => {
                    if items.is_empty() {
                        self.lsp_diagnostics.remove(&path);
                    } else {
                        self.lsp_diagnostics.insert(
                            path.clone(),
                            items.into_iter().map(|i| (server.clone(), i)).collect(),
                        );
                    }
                    updated_paths.push(path);
                }
            }
        }
        if !updated_paths.is_empty() {
            self.sync_all_editor_diagnostics(cx);
        }
    }

    fn unified_diagnostics(&self) -> Vec<UnifiedDiagnostic> {
        let mut texts: HashMap<String, String> = HashMap::new();
        if let Some(ws) = &self.workspace {
            for diag in &self.diagnostics {
                let id_str = diag.document_id().as_str();
                if !texts.contains_key(id_str)
                    && let Some(buf) = ws.buffer(diag.document_id())
                {
                    texts.insert(id_str.to_owned(), buf.text());
                }
            }
        }
        let ws_root = self
            .workspace
            .as_ref()
            .map(folio_workspace::Workspace::root);
        unify_diagnostics(
            &self.diagnostics,
            &self.lsp_diagnostics,
            ws_root,
            |doc_id| texts.get(doc_id).map_or("", String::as_str),
            |msg| self.t(msg),
        )
    }

    fn sync_all_editor_diagnostics(&self, cx: &mut Context<Self>) {
        let unified = self.unified_diagnostics();
        for pe in self.pane_editors.values() {
            if let Some(doc_id) = &pe.doc_id {
                sync_unified_diagnostics_to_editor(&pe.editor, doc_id.as_str(), &unified, cx);
            }
        }
    }

    fn notify_lsp_document(
        &mut self,
        abs_path: &Path,
        text: &str,
        is_save: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(ws_root) = self.workspace.as_ref().map(|w| w.root().to_path_buf()) else {
            return;
        };
        let ext = abs_path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let candidates = preferred_lsp_names_for_extension(ext);
        if candidates.is_empty() {
            return;
        }
        let Some(pkg) = candidates.iter().find_map(|name| {
            self.lsp_registry
                .iter()
                .find(|p| p.name == *name && self.installed_lsp_names.contains(&p.name))
                .cloned()
        }) else {
            return;
        };
        let server_name = pkg.name.clone();
        if !self.lsp_clients.contains_key(&server_name)
            && let Some(cmd) = resolve_lsp_command(&pkg)
        {
            let handle = LspClientHandle::spawn(cmd, &ws_root, self.lsp_event_tx.clone());
            self.lsp_clients.insert(server_name.clone(), handle);
        }
        let Some(client) = self.lsp_clients.get(&server_name).cloned() else {
            return;
        };
        let path_owned = abs_path.to_path_buf();
        let entry = self.lsp_doc_versions.entry(path_owned.clone()).or_insert(0);
        if *entry == 0 {
            *entry = 1;
            client.did_open(path_owned.clone(), ext.to_owned(), text.to_owned());
        } else if is_save {
            client.did_save(path_owned.clone());
        } else {
            *entry += 1;
            client.did_change(path_owned.clone(), *entry, text.to_owned());
        }

        let provider = FolioLspEditorProvider::new(client, path_owned.clone());
        for pe in self.pane_editors.values() {
            if let Some(doc_id) = &pe.doc_id
                && ws_root.join(doc_id.as_str()) == path_owned
            {
                pe.editor.update(cx, |state, _cx| {
                    let lsp = state.lsp_mut();
                    if lsp.completion_provider.is_none() {
                        lsp.completion_provider = Some(provider.clone());
                    }
                    if lsp.hover_provider.is_none() {
                        lsp.hover_provider = Some(provider.clone());
                    }
                    if lsp.definition_provider.is_none() {
                        lsp.definition_provider = Some(provider.clone());
                    }
                    if lsp.semantic_tokens_provider.is_none() {
                        lsp.semantic_tokens_provider = Some(provider.clone());
                    }
                });
            }
        }

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(180))
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.drain_lsp_events(cx);
                cx.notify();
            });
        })
        .detach();
    }

    #[expect(clippy::too_many_lines)]
    fn render_lsp_package_card(
        &self,
        idx: usize,
        pkg: &LspRegistryPackage,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_installed = self.installed_lsp_names.contains(&pkg.name);
        let is_installing = self.installing_lsp_names.contains(&pkg.name);
        let compat = pkg.check_compatibility();
        let reaction = self.lsp_recent_reactions.get(&pkg.name);

        let (border_color, card_bg) = if is_installing {
            (
                cx.theme().primary.opacity(0.60),
                cx.theme().primary.opacity(0.05),
            )
        } else if let Some((ok, _, ts)) = reaction {
            let elapsed = ts.elapsed().as_secs_f32();
            let fade = (1.0 - (elapsed / 2.4)).clamp(0.15, 1.0);
            if *ok {
                (
                    cx.theme().success.opacity(0.8 * fade),
                    cx.theme().success.opacity(0.08 * fade),
                )
            } else {
                (
                    cx.theme().danger.opacity(0.85 * fade),
                    cx.theme().danger.opacity(0.08 * fade),
                )
            }
        } else {
            (cx.theme().border, cx.theme().secondary)
        };

        let mut title_row = div()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h_flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(pkg.name.clone()),
            );

        if let Some(ver) = pkg.version() {
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(ver),
            );
        }

        title_row = title_row.child(
            div()
                .flex_shrink_0()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().primary.opacity(0.12))
                .text_size(px(10.0))
                .text_color(cx.theme().primary)
                .child(pkg.source_ecosystem()),
        );

        for cat in pkg.categories.iter().filter(|c| *c != "LSP").take(2) {
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(cat.clone()),
            );
        }

        let langs_shown = pkg.languages.iter().take(3);
        for lang in langs_shown {
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().background)
                    .text_size(px(10.0))
                    .text_color(cx.theme().foreground.opacity(0.8))
                    .child(lang.clone()),
            );
        }
        if pkg.languages.len() > 3 {
            title_row = title_row.child(
                div()
                    .flex_shrink_0()
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("+{}", pkg.languages.len() - 3)),
            );
        }

        let support = pkg.platform_support();
        let mut meta_row = div().h_flex().items_center().gap_2().flex_wrap();
        let mut os_icons = div().h_flex().items_center().gap_1();
        if support.linux {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::Linux)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if support.macos {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::MacOs)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if support.windows {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::Windows)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        meta_row = meta_row.child(os_icons);

        let arch_label = match (support.x64, support.arm64, support.universal) {
            (_, _, true) => "Universal (x64 / arm64)",
            (true, true, false) => "x64 · arm64",
            (true, false, false) => "x64",
            (false, true, false) => "arm64",
            (false, false, false) => "Platform-specific",
        };
        meta_row = meta_row.child(
            div()
                .text_size(px(10.0))
                .text_color(cx.theme().muted_foreground)
                .child(arch_label),
        );

        if let Some(homepage) = pkg.homepage.clone() {
            meta_row = meta_row.child(
                Button::new(ElementId::Name(format!("lsp-docs-{idx}").into()))
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::ExternalLink)
                    .label("Docs")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.open_url(&homepage);
                    })),
            );
        }

        if let Some((ok, Some(note), _)) = reaction {
            let color = if *ok {
                cx.theme().success
            } else {
                cx.theme().danger
            };
            meta_row = meta_row.child(
                div()
                    .text_size(px(10.0))
                    .text_color(color)
                    .child(note.clone()),
            );
        } else if !is_installed {
            match &compat {
                LspCompatibility::Supported => {}
                LspCompatibility::UnsupportedPlatform { reason } => {
                    meta_row = meta_row.child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().warning.opacity(0.14))
                            .text_size(px(10.0))
                            .text_color(cx.theme().warning)
                            .child(reason.clone()),
                    );
                }
                LspCompatibility::MissingTool { tool } => {
                    meta_row = meta_row.child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().warning.opacity(0.14))
                            .text_size(px(10.0))
                            .text_color(cx.theme().warning)
                            .child(format!("Requires `{tool}` on PATH")),
                    );
                }
            }
        }

        let pkg_clone = pkg.clone();
        let name_owned = pkg.name.clone();
        let action_el = if is_installing {
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .px_2p5()
                .py_1()
                .rounded(cx.theme().radius)
                .bg(cx.theme().primary.opacity(0.14))
                .text_xs()
                .text_color(cx.theme().primary)
                .child(Spinner::new().xsmall().color(cx.theme().primary))
                .child("Installing…")
                .into_any_element()
        } else if is_installed {
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .px_1p5()
                        .py_0p5()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().success.opacity(0.14))
                        .text_size(px(10.0))
                        .text_color(cx.theme().success)
                        .child("● Installed"),
                )
                .child(
                    Button::new(ElementId::Name(format!("lsp-remove-{idx}").into()))
                        .outline()
                        .xsmall()
                        .label("Remove")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.uninstall_lsp_server(&name_owned, cx);
                        })),
                )
                .into_any_element()
        } else {
            match compat {
                LspCompatibility::Supported => {
                    Button::new(ElementId::Name(format!("lsp-install-{idx}").into()))
                        .primary()
                        .xsmall()
                        .label("Install")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_lsp_server(pkg_clone.clone(), cx);
                        }))
                        .into_any_element()
                }
                LspCompatibility::UnsupportedPlatform { .. } => {
                    Button::new(ElementId::Name(format!("lsp-incompatible-{idx}").into()))
                        .outline()
                        .xsmall()
                        .disabled(true)
                        .label("Incompatible")
                        .into_any_element()
                }
                LspCompatibility::MissingTool { tool } => {
                    Button::new(ElementId::Name(format!("lsp-missing-tool-{idx}").into()))
                        .outline()
                        .xsmall()
                        .disabled(true)
                        .label(format!("Needs {tool}"))
                        .into_any_element()
                }
            }
        };

        div()
            .id(ElementId::Name(format!("lsp-card-{idx}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(border_color)
            .bg(card_bg)
            .hover(|s| {
                s.bg(cx.theme().accent.opacity(0.32))
                    .border_color(cx.theme().primary.opacity(0.45))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .gap_1p5()
                    .child(title_row)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(pkg.description.lines().next().unwrap_or("").to_owned()),
                    )
                    .child(meta_row),
            )
            .child(action_el)
    }

    #[expect(clippy::too_many_lines)]
    fn render_languages_lsp_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let needle = self.lsp_filter.trim().to_ascii_lowercase();
        let total = self.lsp_registry.len();
        let installed_count = self.installed_lsp_names.len();

        let mut list = div().w_full().v_flex().gap_2();
        if total == 0 {
            list = list.child(
                div()
                    .p_4()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        "Click Refresh to fetch Language Servers from mason-org/mason-registry.",
                    ),
            );
        } else {
            for (idx, pkg) in self
                .lsp_registry
                .iter()
                .filter(|pkg| {
                    let is_inst = self.installed_lsp_names.contains(&pkg.name);
                    if let Some(only) = self.lsp_only_installed
                        && is_inst != only
                    {
                        return false;
                    }
                    needle.is_empty()
                        || pkg.name.to_ascii_lowercase().contains(&needle)
                        || pkg.description.to_ascii_lowercase().contains(&needle)
                        || pkg
                            .languages
                            .iter()
                            .any(|l| l.to_ascii_lowercase().contains(&needle))
                })
                .take(60)
                .enumerate()
            {
                list = list.child(self.render_lsp_package_card(idx, pkg, cx));
            }
        }

        let refresh_btn = if self.lsp_refreshing {
            Button::new("lsp-registry-refresh")
                .outline()
                .xsmall()
                .loading(true)
                .label("Refreshing…")
        } else {
            Button::new("lsp-registry-refresh")
                .outline()
                .xsmall()
                .icon(LucideIcon::RefreshCw)
                .label("Refresh")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_lsp_registry(cx);
                }))
        };

        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{total} language servers · {installed_count} installed"
                            )),
                    )
                    .child(refresh_btn),
            )
            .children(self.lsp_registry_status.as_ref().map(|msg| {
                let is_busy = self.lsp_refreshing || !self.installing_lsp_names.is_empty();
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2p5()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().primary.opacity(0.08))
                    .text_xs()
                    .text_color(cx.theme().primary)
                    .children(is_busy.then(|| Spinner::new().xsmall().color(cx.theme().primary)))
                    .child(msg.clone())
            }))
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.lsp_filter_input)))
                    .child(
                        Button::new("lsp-filter-all")
                            .outline()
                            .xsmall()
                            .selected(self.lsp_only_installed.is_none())
                            .label("All")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.lsp_only_installed = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("lsp-filter-installed")
                            .outline()
                            .xsmall()
                            .selected(self.lsp_only_installed == Some(true))
                            .label("Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.lsp_only_installed = Some(true);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("lsp-filter-missing")
                            .outline()
                            .xsmall()
                            .selected(self.lsp_only_installed == Some(false))
                            .label("Not Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.lsp_only_installed = Some(false);
                                cx.notify();
                            })),
                    ),
            )
            .child(list)
    }

    fn settings_category_index(&self) -> usize {
        match self.settings_category {
            SettingsCategory::General => 0,
            SettingsCategory::Appearance => 1,
            SettingsCategory::Editor => 2,
            SettingsCategory::Preview => 3,
            SettingsCategory::Analyzer => 4,
            SettingsCategory::Languages => 5,
            SettingsCategory::Git => 6,
            SettingsCategory::Terminal => 7,
            SettingsCategory::Agent => 8,
            SettingsCategory::Keybindings => 9,
        }
    }

    #[expect(clippy::too_many_lines, clippy::similar_names)]
    fn build_settings_pages(&self, cx: &mut Context<Self>) -> Vec<SettingPage> {
        fn font_options(
            default_label: &str,
            families: &[String],
        ) -> Vec<(SharedString, SharedString)> {
            let mut opts = vec![(
                SharedString::from(""),
                SharedString::from(default_label.to_owned()),
            )];
            for fam in families {
                let s = SharedString::from(fam.clone());
                opts.push((s.clone(), s));
            }
            opts
        }

        let shell = cx.entity();
        let fonts = available_font_families();
        let default_font_label = self
            .t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION))
            .to_string();
        let std_font_opts = font_options(&default_font_label, fonts);
        let agent_font_opts = font_options("Inherits UI Font", fonts);
        let preview_code_font_opts = font_options("Inherits Buffer Font", fonts);
        let term_font_opts = font_options("System Mono", fonts);

        let weight_opts_300_700: Vec<(SharedString, SharedString)> =
            ["300", "400", "500", "600", "700"]
                .into_iter()
                .map(|w| (SharedString::from(w), SharedString::from(w)))
                .collect();
        let weight_opts_100_900: Vec<(SharedString, SharedString)> = (1..=9)
            .map(|i| {
                let s: SharedString = format!("{}", i * 100).into();
                (s.clone(), s)
            })
            .collect();

        let shell_opts = {
            let mut opts = vec![(
                SharedString::from(""),
                SharedString::from("System ($SHELL)"),
            )];
            for candidate in ["/bin/bash", "/bin/zsh", "/usr/bin/fish", "/bin/sh"] {
                if std::path::Path::new(candidate).exists() {
                    let s = SharedString::from(candidate);
                    opts.push((s.clone(), s));
                }
            }
            opts
        };

        let s_gen_lang_r = shell.clone();
        let s_gen_lang_w = shell.clone();
        let s_gen_theme_r = shell.clone();
        let s_gen_theme_w = shell.clone();
        let s_gen_ws_r = shell.clone();
        let s_gen_ws_w = shell.clone();

        let general_page =
            SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_GENERAL)))
                .icon(Icon::new(SettingsCategory::General.icon()))
                .group(
                    SettingGroup::new()
                        .title("Startup & Language")
                        .description(
                            "Interface language, theme mode, and workspace restore behavior",
                        )
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SHELL_ACTION_SWITCH_LOCALE)),
                                SettingField::dropdown(
                                    vec![
                                        (SharedString::from("en"), SharedString::from("English")),
                                        (SharedString::from("es"), SharedString::from("Español")),
                                    ],
                                    move |cx| {
                                        if s_gen_lang_r.read(cx).locale == UiLocale::Spanish {
                                            "es".into()
                                        } else {
                                            "en".into()
                                        }
                                    },
                                    move |val, cx| {
                                        s_gen_lang_w.update(cx, |this, cx| {
                                            this.locale = if val.as_ref() == "es" {
                                                UiLocale::Spanish
                                            } else {
                                                UiLocale::English
                                            };
                                            this.active_catalog = this.locale.catalog();
                                            this.config.general.locale = match this.locale {
                                                UiLocale::English => LocalePreference::En,
                                                UiLocale::Spanish => LocalePreference::Es,
                                            };
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value("en"),
                            )
                            .keywords(["language", "locale", "idioma", "english", "spanish"]),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SHELL_ACTION_TOGGLE_THEME)),
                                SettingField::dropdown(
                                    vec![
                                        (SharedString::from("dark"), SharedString::from("Dark")),
                                        (SharedString::from("light"), SharedString::from("Light")),
                                    ],
                                    move |cx| {
                                        if s_gen_theme_r.read(cx).config.general.theme
                                            == ThemePreference::Light
                                        {
                                            "light".into()
                                        } else {
                                            "dark".into()
                                        }
                                    },
                                    move |val, cx| {
                                        let want_dark = val.as_ref() != "light";
                                        let mode = if want_dark {
                                            ThemeMode::Dark
                                        } else {
                                            ThemeMode::Light
                                        };
                                        Theme::change(mode, None, cx);
                                        apply_folio_highlight_theme(cx, want_dark);
                                        s_gen_theme_w.update(cx, |this, cx| {
                                            this.config.general.theme = if want_dark {
                                                ThemePreference::Dark
                                            } else {
                                                ThemePreference::Light
                                            };
                                            this.config.general.theme_name = None;
                                            this.reload_active_icon_theme_for_appearance(cx);
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value("dark"),
                            )
                            .keywords(["theme", "dark", "light", "mode"]),
                            SettingItem::new(
                                "Restore last workspace on launch",
                                SettingField::switch(
                                    move |cx| {
                                        s_gen_ws_r.read(cx).config.general.restore_last_workspace
                                    },
                                    move |checked, cx| {
                                        s_gen_ws_w.update(cx, |this, cx| {
                                            this.config.general.restore_last_workspace = checked;
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            )
                            .description("Automatically reopen the last folder when Folio starts.")
                            .keywords([
                                "workspace",
                                "startup",
                                "restore",
                            ]),
                        ]),
                );

        let s_app_theme = shell.clone();
        let s_app_icons = shell.clone();
        let s_buf_fam_r = shell.clone();
        let s_buf_fam_w = shell.clone();
        let s_buf_sz_r = shell.clone();
        let s_buf_sz_w = shell.clone();
        let s_buf_wt_r = shell.clone();
        let s_buf_wt_w = shell.clone();
        let s_ui_fam_r = shell.clone();
        let s_ui_fam_w = shell.clone();
        let s_ui_sz_r = shell.clone();
        let s_ui_sz_w = shell.clone();
        let s_ag_fam_r = shell.clone();
        let s_ag_fam_w = shell.clone();
        let s_ag_sz_r = shell.clone();
        let s_ag_sz_w = shell.clone();
        let s_pv_fam_r = shell.clone();
        let s_pv_fam_w = shell.clone();
        let s_pv_cfam_r = shell.clone();
        let s_pv_cfam_w = shell.clone();
        let s_pv_sz_r = shell.clone();
        let s_pv_sz_w = shell.clone();

        let appearance_page = SettingPage::new("Appearance")
            .icon(Icon::new(SettingsCategory::Appearance.icon()))
            .default_open(true)
            .groups([
                SettingGroup::new().title("Theme").item(
                    SettingItem::render(move |_, _, cx| {
                        s_app_theme.update(cx, |this, cx| {
                            this.render_appearance_settings(cx).into_any_element()
                        })
                    })
                    .keywords(["theme", "dark", "light", "color", "palette"]),
                ),
                SettingGroup::new().title("Icon Themes").item(
                    SettingItem::render(move |_, _, cx| {
                        s_app_icons.update(cx, |this, cx| {
                            this.render_icon_themes_settings(cx).into_any_element()
                        })
                    })
                    .keywords([
                        "icon",
                        "icons",
                        "catppuccin",
                        "vscode",
                        "material",
                    ]),
                ),
                SettingGroup::new()
                    .title("Buffer Font")
                    .description("Typography for the code and document editor.")
                    .items([
                        SettingItem::new(
                            "Font Family",
                            SettingField::scrollable_dropdown(
                                std_font_opts.clone(),
                                move |cx| {
                                    s_buf_fam_r
                                        .read(cx)
                                        .config
                                        .editor
                                        .font_family
                                        .clone()
                                        .unwrap_or_default()
                                        .into()
                                },
                                move |val, cx| {
                                    s_buf_fam_w.update(cx, |this, cx| {
                                        this.config.editor.font_family =
                                            (!val.is_empty()).then(|| val.to_string());
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(""),
                        )
                        .keywords(["buffer", "editor", "font", "family"]),
                        SettingItem::new(
                            "Font Size",
                            SettingField::number_input(
                                NumberFieldOptions {
                                    min: 11.0,
                                    max: 24.0,
                                    step: 1.0,
                                },
                                move |cx| f64::from(s_buf_sz_r.read(cx).config.editor.font_size_px),
                                move |val, cx| {
                                    s_buf_sz_w.update(cx, |this, cx| {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            clippy::cast_sign_loss
                                        )]
                                        {
                                            this.config.editor.font_size_px =
                                                (val.round() as u16).clamp(11, 24);
                                        }
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(14.0),
                        )
                        .keywords(["buffer", "editor", "font", "size"]),
                        SettingItem::new(
                            "Font Weight",
                            SettingField::dropdown(
                                weight_opts_300_700,
                                move |cx| {
                                    format!("{}", s_buf_wt_r.read(cx).config.editor.font_weight)
                                        .into()
                                },
                                move |val, cx| {
                                    if let Ok(w) = val.parse::<u16>() {
                                        s_buf_wt_w.update(cx, |this, cx| {
                                            this.config.editor.font_weight = w.clamp(300, 700);
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    }
                                },
                            )
                            .default_value("400"),
                        )
                        .keywords(["buffer", "editor", "font", "weight"]),
                    ]),
                SettingGroup::new()
                    .title("UI Font")
                    .description("Typography and scaling for menus, sidebars, and panels.")
                    .items([
                        SettingItem::new(
                            "Font Family",
                            SettingField::scrollable_dropdown(
                                std_font_opts.clone(),
                                move |cx| {
                                    s_ui_fam_r
                                        .read(cx)
                                        .config
                                        .general
                                        .ui_font_family
                                        .clone()
                                        .unwrap_or_default()
                                        .into()
                                },
                                move |val, cx| {
                                    s_ui_fam_w.update(cx, |this, cx| {
                                        this.config.general.ui_font_family =
                                            (!val.is_empty()).then(|| val.to_string());
                                        this.apply_ui_typography_to_theme(cx);
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(""),
                        )
                        .keywords(["ui", "interface", "font", "family"]),
                        SettingItem::new(
                            "Font Size",
                            SettingField::number_input(
                                NumberFieldOptions {
                                    min: 11.0,
                                    max: 24.0,
                                    step: 1.0,
                                },
                                move |cx| {
                                    f64::from(s_ui_sz_r.read(cx).config.general.ui_font_size_px)
                                },
                                move |val, cx| {
                                    s_ui_sz_w.update(cx, |this, cx| {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            clippy::cast_sign_loss
                                        )]
                                        {
                                            this.config.general.ui_font_size_px =
                                                (val.round() as u16).clamp(11, 24);
                                        }
                                        this.apply_ui_typography_to_theme(cx);
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(14.0),
                        )
                        .description("Scales UI rem units across the window.")
                        .keywords([
                            "ui",
                            "interface",
                            "font",
                            "size",
                            "rem",
                        ]),
                    ]),
                SettingGroup::new()
                    .title("Agent Panel Font")
                    .description("Typography for the AI Agent panel.")
                    .items([
                        SettingItem::new(
                            "Font Family",
                            SettingField::scrollable_dropdown(
                                agent_font_opts,
                                move |cx| {
                                    s_ag_fam_r
                                        .read(cx)
                                        .config
                                        .agent
                                        .ui_font_family
                                        .clone()
                                        .unwrap_or_default()
                                        .into()
                                },
                                move |val, cx| {
                                    s_ag_fam_w.update(cx, |this, cx| {
                                        this.config.agent.ui_font_family =
                                            (!val.is_empty()).then(|| val.to_string());
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(""),
                        )
                        .keywords(["agent", "font", "family"]),
                        SettingItem::new(
                            "Font Size",
                            SettingField::number_input(
                                NumberFieldOptions {
                                    min: 10.0,
                                    max: 24.0,
                                    step: 1.0,
                                },
                                move |cx| {
                                    let r = s_ag_sz_r.read(cx);
                                    f64::from(
                                        r.config
                                            .agent
                                            .ui_font_size_px
                                            .unwrap_or(r.config.general.ui_font_size_px),
                                    )
                                },
                                move |val, cx| {
                                    s_ag_sz_w.update(cx, |this, cx| {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            clippy::cast_sign_loss
                                        )]
                                        {
                                            this.config.agent.ui_font_size_px =
                                                Some((val.round() as u16).clamp(10, 24));
                                        }
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(14.0),
                        )
                        .keywords(["agent", "font", "size"]),
                    ]),
                SettingGroup::new()
                    .title("Markdown Preview Font")
                    .description("Typography for rendered Markdown preview prose and code blocks.")
                    .items([
                        SettingItem::new(
                            "Font Family",
                            SettingField::scrollable_dropdown(
                                std_font_opts,
                                move |cx| {
                                    s_pv_fam_r
                                        .read(cx)
                                        .config
                                        .preview
                                        .font_family
                                        .clone()
                                        .unwrap_or_default()
                                        .into()
                                },
                                move |val, cx| {
                                    s_pv_fam_w.update(cx, |this, cx| {
                                        this.config.preview.font_family =
                                            (!val.is_empty()).then(|| val.to_string());
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(""),
                        )
                        .keywords(["preview", "markdown", "font", "family"]),
                        SettingItem::new(
                            "Code Font Family",
                            SettingField::scrollable_dropdown(
                                preview_code_font_opts,
                                move |cx| {
                                    s_pv_cfam_r
                                        .read(cx)
                                        .config
                                        .preview
                                        .code_font_family
                                        .clone()
                                        .unwrap_or_default()
                                        .into()
                                },
                                move |val, cx| {
                                    s_pv_cfam_w.update(cx, |this, cx| {
                                        this.config.preview.code_font_family =
                                            (!val.is_empty()).then(|| val.to_string());
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(""),
                        )
                        .keywords(["preview", "code", "font", "family"]),
                        SettingItem::new(
                            "Font Size",
                            SettingField::number_input(
                                NumberFieldOptions {
                                    min: 11.0,
                                    max: 24.0,
                                    step: 1.0,
                                },
                                move |cx| f64::from(s_pv_sz_r.read(cx).config.preview.font_size_px),
                                move |val, cx| {
                                    s_pv_sz_w.update(cx, |this, cx| {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            clippy::cast_sign_loss
                                        )]
                                        {
                                            this.config.preview.font_size_px =
                                                (val.round() as u16).clamp(11, 24);
                                        }
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(14.0),
                        )
                        .keywords(["preview", "markdown", "font", "size"]),
                    ]),
            ]);

        let s_ed_wrap_r = shell.clone();
        let s_ed_wrap_w = shell.clone();
        let s_ed_ln_r = shell.clone();
        let s_ed_ln_w = shell.clone();
        let s_ed_tab_r = shell.clone();
        let s_ed_tab_w = shell.clone();
        let s_ed_as_r = shell.clone();
        let s_ed_as_w = shell.clone();
        let s_ed_asd_r = shell.clone();
        let s_ed_asd_w = shell.clone();

        let editor_page =
            SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_EDITOR)))
                .icon(Icon::new(SettingsCategory::Editor.icon()))
                .groups([
                    SettingGroup::new()
                        .title("Typography & Display")
                        .description("Editor wrapping, line numbers, and indentation")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_EDITOR_SOFT_WRAP)),
                                SettingField::switch(
                                    move |cx| s_ed_wrap_r.read(cx).config.editor.soft_wrap,
                                    move |checked, cx| {
                                        s_ed_wrap_w.update(cx, |this, cx| {
                                            this.config.editor.soft_wrap = checked;
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            )
                            .keywords(["wrap", "soft wrap"]),
                            SettingItem::new(
                                "Show line numbers",
                                SettingField::switch(
                                    move |cx| s_ed_ln_r.read(cx).config.editor.show_line_numbers,
                                    move |checked, cx| {
                                        s_ed_ln_w.update(cx, |this, cx| {
                                            this.config.editor.show_line_numbers = checked;
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            )
                            .keywords(["line numbers", "gutter"]),
                            SettingItem::new(
                                "Tab size",
                                SettingField::dropdown(
                                    vec![
                                        (SharedString::from("2"), SharedString::from("2 spaces")),
                                        (SharedString::from("4"), SharedString::from("4 spaces")),
                                        (SharedString::from("8"), SharedString::from("8 spaces")),
                                    ],
                                    move |cx| {
                                        format!("{}", s_ed_tab_r.read(cx).config.editor.tab_size)
                                            .into()
                                    },
                                    move |val, cx| {
                                        if let Ok(t) = val.parse::<u8>() {
                                            s_ed_tab_w.update(cx, |this, cx| {
                                                this.config.editor.tab_size = t;
                                                this.persist_config();
                                                cx.notify();
                                            });
                                        }
                                    },
                                )
                                .default_value("4"),
                            )
                            .keywords(["tab", "indent", "spaces"]),
                        ]),
                    SettingGroup::new()
                        .title("Auto Save")
                        .description("Automatically persist modified buffers")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_EDITOR_AUTO_SAVE)),
                                SettingField::dropdown(
                                    vec![
                                        (SharedString::from("off"), SharedString::from("Off")),
                                        (
                                            SharedString::from("delay"),
                                            SharedString::from("After Delay"),
                                        ),
                                        (
                                            SharedString::from("focus"),
                                            SharedString::from("On Focus Change"),
                                        ),
                                        (
                                            SharedString::from("window"),
                                            SharedString::from("On Window Change"),
                                        ),
                                    ],
                                    move |cx| match s_ed_as_r
                                        .read(cx)
                                        .config
                                        .editor
                                        .effective_auto_save_mode()
                                    {
                                        AutoSaveMode::Off => "off".into(),
                                        AutoSaveMode::AfterDelay => "delay".into(),
                                        AutoSaveMode::OnFocusChange => "focus".into(),
                                        AutoSaveMode::OnWindowChange => "window".into(),
                                    },
                                    move |val, cx| {
                                        s_ed_as_w.update(cx, |this, cx| {
                                            this.config.editor.auto_save_mode = match val.as_ref() {
                                                "delay" => AutoSaveMode::AfterDelay,
                                                "focus" => AutoSaveMode::OnFocusChange,
                                                "window" => AutoSaveMode::OnWindowChange,
                                                _ => AutoSaveMode::Off,
                                            };
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value("off"),
                            )
                            .keywords(["auto save", "save"]),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_EDITOR_AUTO_SAVE_DELAY,
                                )),
                                SettingField::number_input(
                                    NumberFieldOptions {
                                        min: 250.0,
                                        max: 10_000.0,
                                        step: 250.0,
                                    },
                                    move |cx| {
                                        f64::from(
                                            s_ed_asd_r.read(cx).config.editor.auto_save_delay_ms,
                                        )
                                    },
                                    move |val, cx| {
                                        s_ed_asd_w.update(cx, |this, cx| {
                                            #[expect(
                                                clippy::cast_possible_truncation,
                                                clippy::cast_sign_loss
                                            )]
                                            {
                                                this.config.editor.auto_save_delay_ms =
                                                    (val.round() as u32).clamp(250, 10_000);
                                            }
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(1000.0),
                            )
                            .keywords(["auto save", "delay", "ms"]),
                        ]),
                ]);

        let s_pv_mode_r = shell.clone();
        let s_pv_mode_w = shell.clone();
        let s_pv_def_r = shell.clone();
        let s_pv_def_w = shell.clone();
        let s_pv_ac_r = shell.clone();
        let s_pv_ac_w = shell.clone();
        let s_pv_deb_r = shell.clone();
        let s_pv_deb_w = shell.clone();
        let s_pv_sync_r = shell.clone();
        let s_pv_sync_w = shell.clone();
        let s_pv_typ_r = shell.clone();
        let s_pv_typ_w = shell.clone();
        let s_pv_html_r = shell.clone();
        let s_pv_html_w = shell.clone();
        let s_pv_img_r = shell.clone();
        let s_pv_img_w = shell.clone();
        let s_pv_pan_r = shell.clone();
        let s_pv_pan_w = shell.clone();

        let preview_page =
            SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_PREVIEW)))
                .icon(Icon::new(SettingsCategory::Preview.icon()))
                .groups([
                    SettingGroup::new()
                        .title("Behavior & Compilation")
                        .description("Preview pane placement, live compilation, and scroll sync")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_MODE)),
                                SettingField::dropdown(
                                    vec![
                                        (
                                            SharedString::from("follow"),
                                            self.t(&LocalizedMessage::new(
                                                keys::SETTINGS_PREVIEW_MODE_FOLLOW_FOCUS,
                                            )),
                                        ),
                                        (
                                            SharedString::from("tabs"),
                                            self.t(&LocalizedMessage::new(
                                                keys::SETTINGS_PREVIEW_MODE_INDEPENDENT_TABS,
                                            )),
                                        ),
                                    ],
                                    move |cx| {
                                        if s_pv_mode_r.read(cx).config.preview.mode
                                            == PreviewModePreference::FollowFocus
                                        {
                                            "follow".into()
                                        } else {
                                            "tabs".into()
                                        }
                                    },
                                    move |val, cx| {
                                        s_pv_mode_w.update(cx, |this, cx| {
                                            this.config.preview.mode = if val.as_ref() == "tabs" {
                                                PreviewModePreference::IndependentTabs
                                            } else {
                                                PreviewModePreference::FollowFocus
                                            };
                                            if this.config.preview.mode
                                                == PreviewModePreference::FollowFocus
                                            {
                                                this.pane_tree.remove_preview_tabs();
                                            }
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value("follow"),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_OPEN_DEFAULT)),
                                SettingField::switch(
                                    move |cx| s_pv_def_r.read(cx).config.preview.open_by_default,
                                    move |checked, cx| {
                                        s_pv_def_w.update(cx, |this, cx| {
                                            this.config.preview.open_by_default = checked;
                                            this.preview_open = checked;
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                ),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_AUTO_COMPILE)),
                                SettingField::switch(
                                    move |cx| s_pv_ac_r.read(cx).config.preview.auto_compile,
                                    move |checked, cx| {
                                        s_pv_ac_w.update(cx, |this, cx| {
                                            this.config.preview.auto_compile = checked;
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_DEBOUNCE)),
                                SettingField::number_input(
                                    NumberFieldOptions {
                                        min: 25.0,
                                        max: 1000.0,
                                        step: 25.0,
                                    },
                                    move |cx| {
                                        f64::from(s_pv_deb_r.read(cx).config.preview.debounce_ms)
                                    },
                                    move |val, cx| {
                                        s_pv_deb_w.update(cx, |this, cx| {
                                            #[expect(
                                                clippy::cast_possible_truncation,
                                                clippy::cast_sign_loss
                                            )]
                                            {
                                                this.config.preview.debounce_ms =
                                                    (val.round() as u32).clamp(25, 1000);
                                            }
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(200.0),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_SYNC_SCROLL)),
                                SettingField::switch(
                                    move |cx| s_pv_sync_r.read(cx).config.preview.sync_scroll,
                                    move |checked, cx| {
                                        s_pv_sync_w.update(cx, |this, cx| {
                                            this.config.preview.sync_scroll = checked;
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            ),
                        ]),
                    SettingGroup::new()
                        .title("Content & Typography")
                        .description("Markdown & Typst rendering options")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_TYPST_BLOCKS)),
                                SettingField::switch(
                                    move |cx| {
                                        s_pv_typ_r.read(cx).config.preview.render_typst_blocks
                                    },
                                    move |checked, cx| {
                                        s_pv_typ_w.update(cx, |this, cx| {
                                            this.config.preview.render_typst_blocks = checked;
                                            this.persist_config();
                                            this.refresh_preview_for_active(cx);
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_HTML_BLOCKS)),
                                SettingField::switch(
                                    move |cx| {
                                        s_pv_html_r.read(cx).config.preview.render_html_blocks
                                    },
                                    move |checked, cx| {
                                        s_pv_html_w.update(cx, |this, cx| {
                                            this.config.preview.render_html_blocks = checked;
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_PREVIEW_REMOTE_IMAGES,
                                )),
                                SettingField::switch(
                                    move |cx| {
                                        s_pv_img_r.read(cx).config.preview.fetch_remote_images
                                    },
                                    move |checked, cx| {
                                        s_pv_img_w.update(cx, |this, cx| {
                                            this.config.preview.fetch_remote_images = checked;
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_PREVIEW_STRIP_PANDOC_ATTRS,
                                )),
                                SettingField::switch(
                                    move |cx| {
                                        s_pv_pan_r.read(cx).config.preview.strip_pandoc_image_attrs
                                    },
                                    move |checked, cx| {
                                        s_pv_pan_w.update(cx, |this, cx| {
                                            this.config.preview.strip_pandoc_image_attrs = checked;
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            ),
                        ]),
                ]);

        let s_an_bl_r = shell.clone();
        let s_an_bl_w = shell.clone();
        let s_an_ma_r = shell.clone();
        let s_an_ma_w = shell.clone();
        let s_an_fm_r = shell.clone();
        let s_an_fm_w = shell.clone();
        let s_an_ub_r = shell.clone();
        let s_an_ub_w = shell.clone();
        let s_an_np_r = shell.clone();
        let s_an_np_w = shell.clone();

        let analyzer_page =
            SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_ANALYZER)))
                .icon(Icon::new(SettingsCategory::Analyzer.icon()))
                .group(
                    SettingGroup::new()
                        .title("Cross-Document Analyzer")
                        .description("Toggle real-time diagnostic rules across your workspace")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_ANALYZER_BROKEN_LINK)),
                                SettingField::switch(
                                    move |cx| s_an_bl_r.read(cx).config.analyzer.broken_link_rule,
                                    move |checked, cx| {
                                        s_an_bl_w.update(cx, |this, cx| {
                                            this.config.analyzer.broken_link_rule = checked;
                                            this.persist_config();
                                            this.refresh_preview_for_active(cx);
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_ANALYZER_MISSING_ASSET,
                                )),
                                SettingField::switch(
                                    move |cx| s_an_ma_r.read(cx).config.analyzer.missing_asset_rule,
                                    move |checked, cx| {
                                        s_an_ma_w.update(cx, |this, cx| {
                                            this.config.analyzer.missing_asset_rule = checked;
                                            this.persist_config();
                                            this.refresh_preview_for_active(cx);
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_ANALYZER_FORMAT_MISMATCH,
                                )),
                                SettingField::switch(
                                    move |cx| {
                                        s_an_fm_r.read(cx).config.analyzer.format_mismatch_rule
                                    },
                                    move |checked, cx| {
                                        s_an_fm_w.update(cx, |this, cx| {
                                            this.config.analyzer.format_mismatch_rule = checked;
                                            this.persist_config();
                                            this.refresh_preview_for_active(cx);
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_ANALYZER_UNCLOSED_BLOCK,
                                )),
                                SettingField::switch(
                                    move |cx| {
                                        s_an_ub_r.read(cx).config.analyzer.unclosed_block_rule
                                    },
                                    move |checked, cx| {
                                        s_an_ub_w.update(cx, |this, cx| {
                                            this.config.analyzer.unclosed_block_rule = checked;
                                            this.persist_config();
                                            this.refresh_preview_for_active(cx);
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_ANALYZER_NON_PORTABLE_PATH,
                                )),
                                SettingField::switch(
                                    move |cx| {
                                        s_an_np_r.read(cx).config.analyzer.non_portable_path_rule
                                    },
                                    move |checked, cx| {
                                        s_an_np_w.update(cx, |this, cx| {
                                            this.config.analyzer.non_portable_path_rule = checked;
                                            this.persist_config();
                                            this.refresh_preview_for_active(cx);
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(true),
                            ),
                        ]),
                );

        let s_lsp = shell.clone();
        let languages_page = SettingPage::new("Languages & LSP")
            .icon(Icon::new(SettingsCategory::Languages.icon()))
            .group(
                SettingGroup::new().item(
                    SettingItem::render(move |_, _, cx| {
                        s_lsp.update(cx, |this, cx| {
                            this.render_languages_lsp_settings(cx).into_any_element()
                        })
                    })
                    .keywords(["lsp", "language", "server", "tinymist", "typst", "rust"]),
                ),
            );

        let s_git_tb_r = shell.clone();
        let s_git_tb_w = shell.clone();
        let s_git_ar_r = shell.clone();
        let s_git_ar_w = shell.clone();
        let s_git_av_r = shell.clone();
        let s_git_av_w = shell.clone();
        let s_git_dm_r = shell.clone();
        let s_git_dm_w = shell.clone();
        let s_git_lp_r = shell.clone();
        let s_git_lp_w = shell.clone();

        let git_page = SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_GIT)))
            .icon(Icon::new(SettingsCategory::Git.icon()))
            .group(
                SettingGroup::new()
                    .title("Repository & Diffs")
                    .description("Status badges, background refresh, avatars, and diff layout")
                    .items([
                        SettingItem::new(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_TREE_BADGES)),
                            SettingField::switch(
                                move |cx| s_git_tb_r.read(cx).config.git.show_tree_badges,
                                move |checked, cx| {
                                    s_git_tb_w.update(cx, |this, cx| {
                                        this.config.git.show_tree_badges = checked;
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(true),
                        ),
                        SettingItem::new(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_AUTO_REFRESH)),
                            SettingField::switch(
                                move |cx| s_git_ar_r.read(cx).config.git.auto_refresh_on_save,
                                move |checked, cx| {
                                    s_git_ar_w.update(cx, |this, cx| {
                                        this.config.git.auto_refresh_on_save = checked;
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(true),
                        ),
                        SettingItem::new(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_REMOTE_AVATARS)),
                            SettingField::switch(
                                move |cx| s_git_av_r.read(cx).config.git.fetch_remote_avatars,
                                move |checked, cx| {
                                    s_git_av_w.update(cx, |this, cx| {
                                        this.config.git.fetch_remote_avatars = checked;
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(true),
                        ),
                        SettingItem::new(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_DEFAULT_DIFF_MODE)),
                            SettingField::dropdown(
                                vec![
                                    (
                                        SharedString::from("unified"),
                                        self.t(&LocalizedMessage::new(keys::GIT_DIFF_MODE_UNIFIED)),
                                    ),
                                    (
                                        SharedString::from("split"),
                                        self.t(&LocalizedMessage::new(keys::GIT_DIFF_MODE_SPLIT)),
                                    ),
                                ],
                                move |cx| {
                                    if s_git_dm_r.read(cx).config.git.default_diff_mode
                                        == DiffModePreference::Unified
                                    {
                                        "unified".into()
                                    } else {
                                        "split".into()
                                    }
                                },
                                move |val, cx| {
                                    s_git_dm_w.update(cx, |this, cx| {
                                        let unified = val.as_ref() != "split";
                                        this.config.git.default_diff_mode = if unified {
                                            DiffModePreference::Unified
                                        } else {
                                            DiffModePreference::Split
                                        };
                                        this.diff_state.update(cx, |s, cx| {
                                            s.set_mode(
                                                if unified {
                                                    DiffMode::Unified
                                                } else {
                                                    DiffMode::Split
                                                },
                                                cx,
                                            );
                                        });
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value("unified"),
                        ),
                        SettingItem::new(
                            self.t(&LocalizedMessage::new(keys::SETTINGS_GIT_LARGE_PATCH_LIMIT)),
                            SettingField::number_input(
                                NumberFieldOptions {
                                    min: 128.0,
                                    max: 2048.0,
                                    step: 128.0,
                                },
                                move |cx| {
                                    f64::from(s_git_lp_r.read(cx).config.git.large_patch_limit_kb)
                                },
                                move |val, cx| {
                                    s_git_lp_w.update(cx, |this, cx| {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            clippy::cast_sign_loss
                                        )]
                                        {
                                            this.config.git.large_patch_limit_kb =
                                                (val.round() as u32).clamp(128, 2048);
                                        }
                                        this.persist_config();
                                        cx.notify();
                                    });
                                },
                            )
                            .default_value(512.0),
                        ),
                    ]),
            );

        let s_tr_sh_r = shell.clone();
        let s_tr_sh_w = shell.clone();
        let s_tr_fam_r = shell.clone();
        let s_tr_fam_w = shell.clone();
        let s_tr_wt_r = shell.clone();
        let s_tr_wt_w = shell.clone();
        let s_tr_sz_r = shell.clone();
        let s_tr_sz_w = shell.clone();
        let s_tr_ln_r = shell.clone();
        let s_tr_ln_w = shell.clone();
        let s_tr_en_r = shell.clone();
        let s_tr_en_w = shell.clone();

        let terminal_page =
            SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_TERMINAL)))
                .icon(Icon::new(SettingsCategory::Terminal.icon()))
                .group(
                    SettingGroup::new()
                        .title("Terminal & Scrollback")
                        .description("Shell executable, typography, and output retention limits")
                        .items([
                            SettingItem::new(
                                "Default shell",
                                SettingField::dropdown(
                                    shell_opts,
                                    move |cx| {
                                        s_tr_sh_r
                                            .read(cx)
                                            .config
                                            .terminal
                                            .default_shell
                                            .clone()
                                            .unwrap_or_default()
                                            .into()
                                    },
                                    move |val, cx| {
                                        s_tr_sh_w.update(cx, |this, cx| {
                                            this.config.terminal.default_shell =
                                                (!val.is_empty()).then(|| val.to_string());
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(""),
                            )
                            .keywords(["shell", "bash", "zsh", "fish", "terminal"]),
                            SettingItem::new(
                                "Font family",
                                SettingField::scrollable_dropdown(
                                    term_font_opts,
                                    move |cx| {
                                        s_tr_fam_r
                                            .read(cx)
                                            .config
                                            .terminal
                                            .font_family
                                            .clone()
                                            .unwrap_or_default()
                                            .into()
                                    },
                                    move |val, cx| {
                                        s_tr_fam_w.update(cx, |this, cx| {
                                            this.config.terminal.font_family =
                                                (!val.is_empty()).then(|| val.to_string());
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(""),
                            )
                            .keywords(["terminal", "font", "family"]),
                            SettingItem::new(
                                "Font weight",
                                SettingField::dropdown(
                                    weight_opts_100_900,
                                    move |cx| {
                                        format!(
                                            "{}",
                                            s_tr_wt_r.read(cx).config.terminal.font_weight
                                        )
                                        .into()
                                    },
                                    move |val, cx| {
                                        if let Ok(w) = val.parse::<u16>() {
                                            s_tr_wt_w.update(cx, |this, cx| {
                                                this.config.terminal.font_weight =
                                                    w.clamp(100, 900);
                                                this.persist_config();
                                                cx.notify();
                                            });
                                        }
                                    },
                                )
                                .default_value("400"),
                            ),
                            SettingItem::new(
                                "Font size",
                                SettingField::number_input(
                                    NumberFieldOptions {
                                        min: 10.0,
                                        max: 22.0,
                                        step: 1.0,
                                    },
                                    move |cx| {
                                        f64::from(s_tr_sz_r.read(cx).config.terminal.font_size_px)
                                    },
                                    move |val, cx| {
                                        s_tr_sz_w.update(cx, |this, cx| {
                                            #[expect(
                                                clippy::cast_possible_truncation,
                                                clippy::cast_sign_loss
                                            )]
                                            {
                                                this.config.terminal.font_size_px =
                                                    (val.round() as u16).clamp(10, 22);
                                            }
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(13.0),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_TERMINAL_MAX_LINES)),
                                SettingField::number_input(
                                    NumberFieldOptions {
                                        min: 250.0,
                                        max: 5000.0,
                                        step: 250.0,
                                    },
                                    move |cx| {
                                        f64::from(
                                            u32::try_from(
                                                s_tr_ln_r.read(cx).config.terminal.max_output_lines,
                                            )
                                            .unwrap_or(1000),
                                        )
                                    },
                                    move |val, cx| {
                                        s_tr_ln_w.update(cx, |this, cx| {
                                            #[expect(
                                                clippy::cast_possible_truncation,
                                                clippy::cast_sign_loss
                                            )]
                                            {
                                                this.config.terminal.max_output_lines =
                                                    (val.round() as usize).clamp(250, 5000);
                                            }
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(1000.0),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_TERMINAL_MAX_ENTRIES)),
                                SettingField::number_input(
                                    NumberFieldOptions {
                                        min: 50.0,
                                        max: 1000.0,
                                        step: 50.0,
                                    },
                                    move |cx| {
                                        f64::from(
                                            u32::try_from(
                                                s_tr_en_r.read(cx).config.terminal.max_entries,
                                            )
                                            .unwrap_or(200),
                                        )
                                    },
                                    move |val, cx| {
                                        s_tr_en_w.update(cx, |this, cx| {
                                            #[expect(
                                                clippy::cast_possible_truncation,
                                                clippy::cast_sign_loss
                                            )]
                                            {
                                                this.config.terminal.max_entries =
                                                    (val.round() as usize).clamp(50, 1000);
                                            }
                                            this.persist_config();
                                            cx.notify();
                                        });
                                    },
                                )
                                .default_value(200.0),
                            ),
                        ]),
                );

        let s_ag = shell;
        let agent_page = SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_AGENT)))
            .icon(Icon::new(SettingsCategory::Agent.icon()))
            .group(
                SettingGroup::new().item(
                    SettingItem::render(move |_, _, cx| {
                        s_ag.update(cx, |this, cx| {
                            this.render_agent_settings_tabbed(cx).into_any_element()
                        })
                    })
                    .keywords(["agent", "acp", "llm", "mcp", "claude", "gemini", "codex"]),
                ),
            );

        let shortcuts = [
            ("Save active document", "Ctrl + S"),
            ("Command Palette", "Ctrl + Shift + P"),
            ("Find in project", "Ctrl + Shift + F"),
            ("Toggle file explorer", "Ctrl + B"),
            ("Toggle integrated terminal", "Ctrl + J"),
            ("Toggle Agent panel", "Ctrl + Shift + A"),
            ("Mention files, skills, or context", "@"),
            ("Run or insert slash command", "/"),
            ("Send / confirm selection", "Enter / Tab"),
            ("Insert newline in Agent prompt", "Shift + Enter"),
        ];
        let keybindings_page = SettingPage::new("Keybindings")
            .icon(Icon::new(SettingsCategory::Keybindings.icon()))
            .group(
                SettingGroup::new()
                    .title("Keyboard Shortcuts")
                    .description("Core navigation, editing, and Agent Panel bindings")
                    .items(shortcuts.into_iter().map(|(desc, keys_label)| {
                        SettingItem::render(move |_, _, cx| {
                            div()
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .py_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().foreground)
                                        .child(desc),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded(cx.theme().radius)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .bg(cx.theme().background)
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(cx.theme().foreground)
                                        .child(keys_label),
                                )
                        })
                        .keywords([desc, keys_label])
                    })),
            );

        vec![
            general_page,
            appearance_page,
            editor_page,
            preview_page,
            analyzer_page,
            languages_page,
            git_page,
            terminal_page,
            agent_page,
            keybindings_page,
        ]
    }

    fn render_settings_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::SETTINGS_TITLE));
        let pages = self.build_settings_pages(cx);
        let default_index = SelectIndex {
            page_ix: self.settings_category_index(),
            group_ix: None,
        };

        div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .v_flex()
            .bg(cx.theme().background)
            .child(
                div()
                    .w_full()
                    .h(px(40.0))
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().primary.opacity(0.14))
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().primary)
                                    .child("User"),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("settings-edit-toml")
                                    .outline()
                                    .xsmall()
                                    .label("Edit in settings.toml")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Ok(path) = FolioConfig::default_path() {
                                            this.settings_open = false;
                                            this.open_document_path(&path, window, cx);
                                        }
                                    })),
                            )
                            .child(
                                Button::new("settings-reset-defaults")
                                    .ghost()
                                    .xsmall()
                                    .icon(LucideIcon::RefreshCw)
                                    .label("Reset defaults")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.config = FolioConfig::default();
                                        let mode = cx.theme().mode;
                                        Theme::change(mode, Some(window), cx);
                                        apply_folio_highlight_theme(cx, mode == ThemeMode::Dark);
                                        this.apply_ui_typography_to_theme(cx);
                                        window.set_rem_size(px(f32::from(
                                            this.config.general.ui_font_size_px,
                                        )));
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("settings-close-button")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(Self::close_settings)),
                            ),
                    ),
            )
            .child(
                div().flex_1().min_h_0().w_full().overflow_hidden().child(
                    Settings::new("folio-settings")
                        .pages(pages)
                        .default_selected_index(default_index)
                        .sidebar_width(px(230.0)),
                ),
            )
    }

    // Declarative dispatch for settings, commit detail, active diff, or editor pane.
    #[expect(clippy::too_many_lines)]
    fn render_editor_area(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.settings_open {
            return self.render_settings_view(cx).into_any_element();
        }
        if self.pdf_studio.open {
            let total = self.pdf_studio.page_count;
            let page_count_label = if total == 0 {
                SharedString::default()
            } else {
                self.t(&LocalizedMessage::new(keys::PDF_PAGE_COUNTER)
                    .with_arg("current", "1")
                    .with_arg("total", total.to_string()))
            };
            let labels = PdfStudioLabels {
                title: self.t(&LocalizedMessage::new(keys::PDF_STUDIO_TITLE)),
                files_heading: self.t(&LocalizedMessage::new(keys::PDF_FILES_HEADING)),
                layout_heading: self.t(&LocalizedMessage::new(keys::PDF_LAYOUT_HEADING)),
                paper_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_PAPER)),
                orientation_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_ORIENTATION)),
                margins_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_MARGINS)),
                font_family_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_FONT_FAMILY)),
                font_size_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_FONT_SIZE)),
                font_family_value: self
                    .pdf_studio
                    .config
                    .font_family
                    .clone()
                    .unwrap_or_else(|| {
                        self.t(&LocalizedMessage::new(keys::FONT_DEFAULT_OPTION))
                            .to_string()
                    })
                    .into(),
                page_break_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_PAGE_BREAK)),
                page_numbers_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_PAGE_NUMBERS)),
                toc_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_TOC)),
                empty_selection: self.t(&LocalizedMessage::new(keys::PDF_EMPTY_SELECTION)),
                compiling_label: self.t(&LocalizedMessage::new(keys::PREVIEW_COMPILING)),
                export_label: self.t(&LocalizedMessage::new(keys::PDF_ACTION_EXPORT)),
                page_count_label,
                engine_label: self.t(&LocalizedMessage::new(keys::PDF_ENGINE_LABEL)),
                no_typst_files_hint: self.t(&LocalizedMessage::new(keys::PDF_NO_TYPST_FILES)),
                create_main_typ_label: self
                    .t(&LocalizedMessage::new(keys::PDF_ACTION_CREATE_MAIN_TYP)),
                section_page: self.t(&LocalizedMessage::new(keys::PDF_SECTION_PAGE)),
                section_typography: self.t(&LocalizedMessage::new(keys::PDF_SECTION_TYPOGRAPHY)),
                section_colors: self.t(&LocalizedMessage::new(keys::PDF_SECTION_COLORS)),
                section_design: self.t(&LocalizedMessage::new(keys::PDF_SECTION_DESIGN)),
                leading_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_LEADING)),
                justify_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_JUSTIFY)),
                accent_color_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_ACCENT_COLOR)),
                text_color_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_TEXT_COLOR)),
                heading_style_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_HEADING_STYLE)),
                callout_style_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_CALLOUT_STYLE)),
                header_label: self.t(&LocalizedMessage::new(keys::PDF_OPTION_HEADER)),
                swatches_label: self.t(&LocalizedMessage::new(keys::PDF_COLOR_SWATCHES)),
            };
            let entity = cx.entity();
            let entity_for_tab = entity.clone();
            let entity_for_pages = entity.clone();
            let ent_sec = entity.clone();
            let ent_color_open = entity.clone();
            let ent_color_close = entity.clone();
            let ent_color_hex = entity.clone();
            let ent_heading = entity.clone();
            let ent_callout = entity.clone();
            let layout_callbacks = PdfLayoutCallbacks {
                toggle_section: Box::new(move |sec: PdfLayoutSection, _, app| {
                    ent_sec.update(app, |this, cx| {
                        match sec {
                            PdfLayoutSection::Page => {
                                this.pdf_studio.sections.page = !this.pdf_studio.sections.page;
                            }
                            PdfLayoutSection::Typography => {
                                this.pdf_studio.sections.typography =
                                    !this.pdf_studio.sections.typography;
                            }
                            PdfLayoutSection::Colors => {
                                this.pdf_studio.sections.colors = !this.pdf_studio.sections.colors;
                            }
                            PdfLayoutSection::Design => {
                                this.pdf_studio.sections.design = !this.pdf_studio.sections.design;
                            }
                        }
                        cx.notify();
                    });
                }),
                cycle_leading: Box::new(cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.leading_hundredths =
                        match this.pdf_studio.config.leading_hundredths {
                            0..=55 => 65,
                            56..=75 => 85,
                            76..=95 => 105,
                            _ => 50,
                        };
                    this.recompile_pdf_studio(cx);
                })),
                toggle_justify: Box::new(cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.justify = *checked;
                    this.recompile_pdf_studio(cx);
                })),
                toggle_header: Box::new(cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.show_header = *checked;
                    this.recompile_pdf_studio(cx);
                })),
                open_color_picker: Box::new(move |target: PdfColorTarget, win, app| {
                    ent_color_open.update(app, |this, cx| {
                        if this.pdf_studio.color_picker_target == Some(target) {
                            this.pdf_studio.color_picker_target = None;
                        } else {
                            this.pdf_studio.color_picker_target = Some(target);
                            let hex = match target {
                                PdfColorTarget::Accent => {
                                    this.pdf_studio.config.accent_color.clone()
                                }
                                PdfColorTarget::Text => this.pdf_studio.config.text_color.clone(),
                            };
                            this.syncing_color_hex = true;
                            this.pdf_color_hex_input.update(cx, |state, cx| {
                                state.set_value(&hex, win, cx);
                            });
                            this.syncing_color_hex = false;
                        }
                        cx.notify();
                    });
                }),
                close_color_picker: Box::new(move |_, _, app| {
                    ent_color_close.update(app, |this, cx| {
                        this.pdf_studio.color_picker_target = None;
                        cx.notify();
                    });
                }),
                select_hex_color: Box::new(move |hex: String, win, app| {
                    ent_color_hex.update(app, |this, cx| {
                        match this.pdf_studio.color_picker_target {
                            Some(PdfColorTarget::Accent) => {
                                this.pdf_studio.config.accent_color.clone_from(&hex);
                            }
                            Some(PdfColorTarget::Text) => {
                                this.pdf_studio.config.text_color.clone_from(&hex);
                            }
                            None => {}
                        }
                        this.syncing_color_hex = true;
                        this.pdf_color_hex_input.update(cx, |state, cx| {
                            state.set_value(&hex, win, cx);
                        });
                        this.syncing_color_hex = false;
                        this.recompile_pdf_studio(cx);
                    });
                }),
                select_heading_style: Box::new(move |style: HeadingStyle, _, app| {
                    ent_heading.update(app, |this, cx| {
                        this.pdf_studio.config.heading_style = style;
                        this.recompile_pdf_studio(cx);
                    });
                }),
                select_callout_style: Box::new(move |style: CalloutStyle, _, app| {
                    ent_callout.update(app, |this, cx| {
                        this.pdf_studio.config.callout_style = style;
                        this.recompile_pdf_studio(cx);
                    });
                }),
            };
            return render_pdf_studio(
                &self.pdf_studio,
                &labels,
                cx.listener(Self::close_pdf_studio),
                cx.listener(Self::export_pdf_studio),
                move |tab: PdfStudioTab, _, app| {
                    entity_for_tab.update(app, |this, cx| {
                        this.pdf_studio.active_tab = tab;
                        cx.notify();
                    });
                },
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.paper = match this.pdf_studio.config.paper {
                        PaperSize::A4 => PaperSize::Letter,
                        PaperSize::Letter => PaperSize::Legal,
                        PaperSize::Legal => PaperSize::A4,
                    };
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.orientation = match this.pdf_studio.config.orientation {
                        PageOrientation::Portrait => PageOrientation::Landscape,
                        PageOrientation::Landscape => PageOrientation::Portrait,
                    };
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.margin = match this.pdf_studio.config.margin {
                        MarginPreset::Normal => MarginPreset::Narrow,
                        MarginPreset::Narrow => MarginPreset::Wide,
                        MarginPreset::Wide => MarginPreset::Normal,
                    };
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, ev: &ClickEvent, window, cx| {
                    this.open_font_picker(FontPickerTarget::PdfStudio, ev.position(), window, cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.config.font_size_tenths =
                        match this.pdf_studio.config.font_size_tenths {
                            95 => 100,
                            100 => 105,
                            105 => 110,
                            110 => 120,
                            _ => 95,
                        };
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.zoom_pct = this.pdf_studio.zoom_pct.saturating_sub(25).max(75);
                    this.pdf_studio.clear_page_cache();
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    this.pdf_studio.zoom_pct = (this.pdf_studio.zoom_pct + 25).min(150);
                    this.pdf_studio.clear_page_cache();
                    cx.notify();
                }),
                cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.page_break_between_files = *checked;
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.show_page_numbers = *checked;
                    this.recompile_pdf_studio(cx);
                }),
                cx.listener(|this, checked: &bool, _, cx| {
                    this.pdf_studio.config.include_toc = *checked;
                    for entry in &mut this.pdf_studio.entries {
                        if entry.is_toc {
                            entry.included = *checked;
                        }
                    }
                    this.recompile_pdf_studio(cx);
                }),
                move |range: std::ops::Range<usize>, app| {
                    entity_for_pages.update(app, |this, cx| {
                        this.request_pdf_pages(range, cx);
                    });
                },
                cx.listener(Self::create_main_typ_for_pdf_studio),
                &self.pdf_color_hex_input,
                layout_callbacks,
                cx,
                move |idx| {
                    let ent_toggle = entity.clone();
                    let ent_drop = entity.clone();
                    (
                        Box::new(move |_: &ClickEvent, _, app| {
                            ent_toggle.update(app, |this, cx| {
                                if let Some(entry) = this.pdf_studio.entries.get_mut(idx) {
                                    entry.included = !entry.included;
                                    let val = entry.included;
                                    if entry.is_toc {
                                        this.pdf_studio.config.include_toc = val;
                                    }
                                    this.recompile_pdf_studio(cx);
                                }
                            });
                        }),
                        Box::new(move |drag: &DraggedPdfEntry, _, app| {
                            let from = drag.source_idx;
                            ent_drop.update(app, |this, cx| {
                                let len = this.pdf_studio.entries.len();
                                if from < len && idx < len && from != idx {
                                    let item = this.pdf_studio.entries.remove(from);
                                    this.pdf_studio.entries.insert(idx, item);
                                    this.recompile_pdf_studio(cx);
                                }
                            });
                        }),
                    )
                },
            )
            .into_any_element();
        }
        if let Some(detail) = self.selected_commit.clone() {
            let large_diff_warning = match &self.commit_diff_status {
                CommitDiffStatus::LargeSkipped { size_label } => self
                    .t(&LocalizedMessage::new(keys::GIT_DIFF_LARGE_WARNING)
                        .with_arg("size", size_label.to_string())),
                _ => SharedString::default(),
            };
            let labels = CommitDetailLabels {
                files_heading: self.t(&LocalizedMessage::new(keys::GIT_COMMIT_FILES)),
                all_files: self.t(&LocalizedMessage::new(keys::GIT_COMMIT_ALL_FILES)),
                copy_hash_tooltip: self.t(&LocalizedMessage::new(keys::GIT_COMMIT_COPY_HASH)),
                mode_unified: self.t(&LocalizedMessage::new(keys::GIT_DIFF_MODE_UNIFIED)),
                mode_split: self.t(&LocalizedMessage::new(keys::GIT_DIFF_MODE_SPLIT)),
                empty_diff: self.t(&LocalizedMessage::new(keys::GIT_DIFF_EMPTY)),
                loading_diff: self.t(&LocalizedMessage::new(keys::GIT_DIFF_LOADING)),
                large_diff_warning,
                load_anyway: self.t(&LocalizedMessage::new(keys::GIT_DIFF_LOAD_ANYWAY)),
            };
            let selected_file = self.selected_commit_file.as_deref();
            let this_for_file = cx.entity();
            let this_for_mode = cx.entity();
            let actions = CommitDetailActions {
                select_file: move |file: Option<String>, _: &mut Window, cx: &mut App| {
                    this_for_file.update(cx, |this, cx| {
                        this.select_commit_file(file, cx);
                    });
                },
                set_mode: move |mode: DiffMode, _: &mut Window, cx: &mut App| {
                    this_for_mode.update(cx, |this, cx| {
                        this.set_diff_mode(mode, cx);
                    });
                },
                toggle_collapse: cx.listener(Self::toggle_commit_files_collapsed),
                load_large: cx.listener(Self::load_large_commit_diff),
                close: cx.listener(Self::close_commit_detail),
            };
            let author_avatar = self
                .avatar_cache
                .get(&normalize_email(&detail.summary.author_email))
                .and_then(|entry| match entry {
                    AvatarEntry::Loaded(img) => Some(Arc::clone(img)),
                    AvatarEntry::Loading | AvatarEntry::Missing => None,
                });
            return render_commit_detail(
                &detail,
                author_avatar,
                selected_file,
                self.commit_files_collapsed,
                &self.commit_diff_status,
                &self.diff_state,
                &labels,
                actions,
                cx,
            )
            .into_any_element();
        }
        if let Some(active_diff) = self.active_diff.clone() {
            return self.render_diff_pane(&active_diff, cx).into_any_element();
        }
        if self.workspace.is_none() {
            return self.render_empty_canvas(cx).into_any_element();
        }

        let Some(root) = self.pane_tree.root() else {
            let title = self.t(&LocalizedMessage::new(keys::EDITOR_NO_FILE_OPEN));
            let hint = self.t(&LocalizedMessage::new(keys::EDITOR_SELECT_FILE_HINT));
            return div()
                .size_full()
                .v_flex()
                .items_center()
                .justify_center()
                .gap_2()
                .bg(cx.theme().background)
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().foreground)
                        .child(title),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(hint),
                )
                .into_any_element();
        };

        let editor_pane = self.render_pane_node(root, window, cx);
        let focused_is_image = self
            .pane_tree
            .focused()
            .and_then(|id| self.pane_tree.active_tab_of(id))
            .is_some_and(PaneTab::is_image);

        if self.config.preview.mode == PreviewModePreference::FollowFocus
            && self.preview_open
            && !focused_is_image
        {
            let workspace_root = self.workspace.as_ref().map(|ws| ws.root().to_path_buf());
            let active_doc = self.active_doc();
            let doc_dir = self
                .workspace
                .as_ref()
                .zip(active_doc.as_ref())
                .and_then(|(ws, id)| ws.buffer(id))
                .and_then(|buf| buf.path().parent().map(Path::to_path_buf))
                .and_then(|rel| workspace_root.as_ref().map(|root| root.join(rel)));
            let remote_images = Arc::clone(&self.markdown_remote_images);
            let image_ctx = PreviewImageContext {
                doc_dir,
                workspace_root,
                remote_images,
                typst_blocks: Arc::clone(&self.typst_block_cache),
                scroll_handle: self.preview_scroll.clone(),
                font_family: self.config.preview.font_family.clone(),
                font_size_px: self.config.preview.font_size_px,
            };
            let preview_pane = render_preview_pane(
                &self.preview,
                &image_ctx,
                self.t(&LocalizedMessage::new(keys::PREVIEW_TITLE)),
                self.t(&LocalizedMessage::new(keys::PREVIEW_COMPILING)),
                self.t(&LocalizedMessage::new(keys::PREVIEW_EMPTY)),
                self.t(&LocalizedMessage::new(keys::PREVIEW_UNSUPPORTED)),
                cx,
            );
            h_resizable("editor-preview-split")
                .child(resizable_panel().child(editor_pane))
                .child(
                    resizable_panel()
                        .size_range(px(260.0)..px(960.0))
                        .child(preview_pane),
                )
                .into_any_element()
        } else {
            editor_pane
        }
    }

    fn render_command_palette(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.palette_query.trim().to_lowercase();
        let empty_label = self.t(&LocalizedMessage::new(keys::COMMAND_PALETTE_EMPTY));

        let matches: Vec<(PaletteCommand, SharedString)> = PaletteCommand::ALL
            .iter()
            .copied()
            .map(|cmd| (cmd, self.t(&LocalizedMessage::new(cmd.label_key()))))
            .filter(|(_, label)| query.is_empty() || label.to_lowercase().contains(&query))
            .collect();

        let mut list = div().v_flex().gap_1().w_full().py_1();
        if matches.is_empty() {
            list = list.child(
                div()
                    .px_3()
                    .py_3()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(empty_label),
            );
        } else {
            for (cmd, label) in matches {
                list = list.child(
                    div()
                        .id(ElementId::Name(cmd.id().into()))
                        .w_full()
                        .h_flex()
                        .items_center()
                        .px_3()
                        .py_2()
                        .rounded(cx.theme().radius)
                        .text_sm()
                        .text_color(cx.theme().foreground)
                        .cursor_pointer()
                        .hover(|style| style.bg(cx.theme().secondary))
                        .child(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.execute_command(cmd, window, cx);
                        })),
                );
            }
        }

        div()
            .id("command-palette-backdrop")
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .v_flex()
            .items_center()
            .pt(px(88.0))
            .px_4()
            .bg(cx.theme().background.opacity(0.6))
            .on_key_down(cx.listener(Self::on_palette_key_down))
            .on_click(cx.listener(Self::close_palette))
            .child(
                div()
                    .id("command-palette-surface")
                    .w_full()
                    .max_w(px(520.0))
                    .v_flex()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(cx.theme().radius_lg)
                    .overflow_hidden()
                    .p_2()
                    .gap_2()
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(Input::new(&self.palette_input))
                    .child(list),
            )
    }

    // Declarative overlay combining filter input, create row, and branch list.
    #[expect(clippy::too_many_lines)]
    fn render_branch_switcher(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.branch_query.trim().to_owned();
        let query_lower = query.to_lowercase();
        let empty_label = self.t(&LocalizedMessage::new(keys::GIT_BRANCH_EMPTY));

        let matches: Vec<BranchInfo> = self
            .branches
            .iter()
            .filter(|b| query_lower.is_empty() || b.name.to_lowercase().contains(&query_lower))
            .cloned()
            .collect();
        let exact_exists = self.branches.iter().any(|b| b.name == query);

        let mut list = div().v_flex().gap_1().w_full().py_1();
        if !query.is_empty() && !exact_exists {
            let create_name = query.clone();
            let create_label = self
                .t(&LocalizedMessage::new(keys::GIT_BRANCH_CREATE).with_arg("name", query.clone()));
            list = list.child(
                div()
                    .id("branch-create-new")
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .text_sm()
                    .text_color(cx.theme().primary)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .child(Icon::new(IconName::Plus).xsmall())
                    .child(create_label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.create_new_branch(&create_name, window, cx);
                    })),
            );
        }

        if matches.is_empty() && query.is_empty() {
            list = list.child(
                div()
                    .px_3()
                    .py_3()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(empty_label),
            );
        } else {
            for branch in matches {
                let name = branch.name.clone();
                let row_id = ElementId::Name(format!("branch-item:{name}").into());
                list = list.child(
                    div()
                        .id(row_id)
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_2()
                        .rounded(cx.theme().radius)
                        .text_sm()
                        .text_color(cx.theme().foreground)
                        .cursor_pointer()
                        .hover(|style| style.bg(cx.theme().secondary))
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .child(Icon::new(LucideIcon::GitBranch).xsmall())
                                .child(SharedString::from(branch.name)),
                        )
                        .children(
                            branch
                                .is_current
                                .then(|| Icon::new(IconName::Check).xsmall()),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.switch_to_branch(&name, window, cx);
                        })),
                );
            }
        }

        div()
            .id("branch-switcher-backdrop")
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .on_key_down(cx.listener(Self::on_branch_key_down))
            .on_click(cx.listener(Self::close_branch_switcher))
            .child(
                div()
                    .id("branch-switcher-surface")
                    .absolute()
                    .top(px(36.0))
                    .left(px(140.0))
                    .w(px(320.0))
                    .v_flex()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(cx.theme().radius_lg)
                    .shadow_lg()
                    .overflow_hidden()
                    .p_2()
                    .gap_1()
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(Input::new(&self.branch_input))
                    .child(list),
            )
    }

    fn open_global_settings_file(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.app_menu_open = false;
        let Ok(path) = FolioConfig::default_path() else {
            return;
        };
        if !path.exists() {
            let _ = self.config.save_global();
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        self.settings_open = false;
        self.selected_commit = None;
        self.active_diff = None;
        if let Some(editor) = self.focused_editor().cloned() {
            self.syncing_editor = true;
            editor.update(cx, |state, cx| {
                state.set_value(text, window, cx);
                state.set_highlighter("toml", cx);
            });
            self.syncing_editor = false;
        }
        cx.notify();
    }

    #[expect(clippy::too_many_lines)]
    fn render_app_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut menu = div()
            .id("app-menu-surface")
            .absolute()
            .top(px(36.0))
            .left(px(8.0))
            .w(px(268.0))
            .v_flex()
            .gap_0p5()
            .p_1p5()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius_lg)
            .shadow_lg()
            .on_click(|_, _, cx| {
                cx.stop_propagation();
            });

        let add_cmd_item = |menu: gpui_kit::Stateful<gpui_kit::Div>,
                            cmd: PaletteCommand,
                            elem_id: &'static str,
                            shortcut: &'static str,
                            this: &Self,
                            cx: &mut Context<Self>| {
            let label = this.t(&LocalizedMessage::new(cmd.label_key()));
            menu.child(
                div()
                    .id(ElementId::Name(elem_id.into()))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .px_2p5()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .text_sm()
                    .text_color(cx.theme().foreground)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .child(label)
                    .children((!shortcut.is_empty()).then(|| {
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(shortcut)
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.app_menu_open = false;
                        this.execute_command(cmd, window, cx);
                    })),
            )
        };
        let divider = |cx: &App| div().w_full().h(px(1.0)).my_1().bg(cx.theme().border);

        let new_proj_label = self.t(&LocalizedMessage::new(keys::PROJECT_NEW_TITLE));
        menu = menu.child(
            div()
                .id("app-menu:new-project")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_sm()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .child(new_proj_label)
                .on_click(cx.listener(Self::open_new_project_modal)),
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::OpenFolder,
            "app-menu:open-folder",
            "Ctrl-O",
            self,
            cx,
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::ExportPdf,
            "app-menu:export-pdf",
            "",
            self,
            cx,
        );
        let auto_save_title = self.t(&LocalizedMessage::new(keys::SETTINGS_EDITOR_AUTO_SAVE));
        let auto_save_active = self.config.editor.effective_auto_save_mode() != AutoSaveMode::Off;
        menu = menu.child(
            div()
                .id("app-menu:auto-save")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_4()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_sm()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .child(auto_save_title)
                .children(auto_save_active.then(|| {
                    Icon::new(LucideIcon::Check)
                        .xsmall()
                        .text_color(cx.theme().primary)
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_auto_save(cx);
                })),
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::OpenSettings,
            "app-menu:settings",
            "Ctrl-,",
            self,
            cx,
        );
        let open_file_label = self.t(&LocalizedMessage::new(keys::MENU_OPEN_SETTINGS_FILE));
        menu = menu.child(
            div()
                .id("app-menu:settings-file")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_sm()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .child(open_file_label)
                .on_click(cx.listener(Self::open_global_settings_file)),
        );

        menu = menu.child(divider(cx));

        menu = add_cmd_item(
            menu,
            PaletteCommand::ToggleTheme,
            "app-menu:theme",
            "",
            self,
            cx,
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::SwitchLocale,
            "app-menu:locale",
            "",
            self,
            cx,
        );

        menu = menu.child(divider(cx));

        menu = add_cmd_item(
            menu,
            PaletteCommand::ToggleSidebar,
            "app-menu:explorer",
            "Ctrl-B",
            self,
            cx,
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::TogglePreview,
            "app-menu:preview",
            "",
            self,
            cx,
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::ToggleDiagnostics,
            "app-menu:diagnostics",
            "",
            self,
            cx,
        );
        let term_label = self.t(&LocalizedMessage::new(keys::TERMINAL_ACTION_TOGGLE));
        menu = menu.child(
            div()
                .id("app-menu:terminal")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_sm()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .child(term_label)
                .on_click(cx.listener(|this, ev, window, cx| {
                    this.app_menu_open = false;
                    this.toggle_terminal(ev, window, cx);
                })),
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::ToggleGitView,
            "app-menu:git",
            "",
            self,
            cx,
        );

        menu = menu.child(divider(cx));

        let quit_label = self.t(&LocalizedMessage::new(keys::MENU_QUIT));
        menu = menu.child(
            div()
                .id("app-menu:quit")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_sm()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .child(quit_label)
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Ctrl-Q"),
                )
                .on_click(cx.listener(|_, _, _, cx| {
                    cx.quit();
                })),
        );

        div()
            .id("app-menu-backdrop")
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .on_click(cx.listener(Self::close_app_menu))
            .child(menu)
    }

    // Combines status metadata on the left with Zed-style dock buttons on the right.
    #[expect(clippy::too_many_lines)]
    fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state_label = if let Some(err) = &self.status_error {
            SharedString::from(err.clone())
        } else if self.active_doc().is_some() {
            let key = if self.active_is_dirty() {
                keys::EDITOR_UNSAVED
            } else {
                keys::EDITOR_SAVED
            };
            self.t(&LocalizedMessage::new(key))
        } else {
            self.t(&LocalizedMessage::new(keys::SHELL_STATUS_READY))
        };
        let format_label: Option<SharedString> = self.active_format_label().map(Into::into);
        let diag_count = self.unified_diagnostics().len();
        let git_count = self.git_change_count();
        let explorer_active = self.sidebar_open && self.sidebar_mode == SidebarMode::Explorer;
        let git_active = self.sidebar_open && self.sidebar_mode == SidebarMode::SourceControl;
        let settings_active = self.settings_open;

        let tools_dock = div()
            .h_flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("status-dock-explorer")
                    .ghost()
                    .xsmall()
                    .selected(explorer_active)
                    .icon(LucideIcon::FolderTree)
                    .tooltip(self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_TITLE)))
                    .on_click(cx.listener(Self::show_explorer)),
            )
            .child(
                Button::new("status-dock-terminal")
                    .ghost()
                    .xsmall()
                    .selected(self.terminal_open)
                    .icon(LucideIcon::Terminal)
                    .tooltip(self.t(&LocalizedMessage::new(keys::TERMINAL_ACTION_TOGGLE)))
                    .on_click(cx.listener(Self::toggle_terminal)),
            )
            .child(
                div()
                    .relative()
                    .h_flex()
                    .items_center()
                    .child(
                        Button::new("status-dock-diagnostics")
                            .ghost()
                            .xsmall()
                            .selected(self.diagnostics_open)
                            .icon(LucideIcon::Bug)
                            .tooltip(
                                self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_ACTION_TOGGLE)),
                            )
                            .on_click(cx.listener(Self::toggle_diagnostics)),
                    )
                    .children((diag_count > 0).then(|| {
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(cx.theme().danger)
                    })),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .child(
                        Button::new("status-dock-git")
                            .ghost()
                            .xsmall()
                            .selected(git_active)
                            .icon(LucideIcon::GitBranch)
                            .tooltip(self.t(&LocalizedMessage::new(keys::GIT_TITLE)))
                            .on_click(cx.listener(Self::toggle_git_view)),
                    )
                    .children((git_count > 0).then(|| {
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().primary)
                            .child(git_count.to_string())
                    })),
            )
            .child(
                Button::new("status-dock-settings")
                    .ghost()
                    .xsmall()
                    .selected(settings_active)
                    .icon(LucideIcon::Settings)
                    .tooltip(self.t(&LocalizedMessage::new(keys::SETTINGS_TITLE)))
                    .on_click(cx.listener(Self::toggle_settings)),
            );

        let agent_dock_btns = self.workspace.is_some().then(|| {
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new("status-dock-agent-threads")
                        .ghost()
                        .xsmall()
                        .selected(self.agent_panel.threads_open)
                        .icon(LucideIcon::PanelLeft)
                        .tooltip("Threads sidebar")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.agent_panel.threads_open = !this.agent_panel.threads_open;
                            this.agent_panel.new_thread_menu_open = false;
                            this.agent_panel.settings_menu_open = false;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("status-dock-agent")
                        .ghost()
                        .xsmall()
                        .selected(self.agent_panel.open)
                        .icon(LucideIcon::Sparkles)
                        .tooltip(self.t(&LocalizedMessage::new(keys::AGENT_PANEL_TITLE)))
                        .on_click(cx.listener(Self::toggle_agent_panel)),
                )
        });

        let (left_group, right_group) = match self.config.agent.dock_side {
            DockSide::Right => (
                div()
                    .h_flex()
                    .items_center()
                    .gap_3()
                    .child(tools_dock)
                    .child(state_label)
                    .children(format_label),
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .children(agent_dock_btns),
            ),
            DockSide::Left => (
                div()
                    .h_flex()
                    .items_center()
                    .gap_3()
                    .children(agent_dock_btns)
                    .child(state_label)
                    .children(format_label),
                tools_dock,
            ),
        };

        div()
            .h(px(28.0))
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .px_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(left_group)
            .child(right_group)
    }
}

impl Render for FolioShell {
    #[expect(clippy::too_many_lines)]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_rem_size(px(f32::from(
            self.config.general.ui_font_size_px.clamp(11, 24),
        )));
        self.flush_pending_editor_reloads(window, cx);
        self.drain_lsp_events(cx);
        let window_active = window.is_window_active();
        if self.was_window_active
            && !window_active
            && matches!(
                self.config.editor.effective_auto_save_mode(),
                AutoSaveMode::OnWindowChange
                    | AutoSaveMode::OnFocusChange
                    | AutoSaveMode::AfterDelay
            )
        {
            self.save_all_dirty_buffers(cx);
        }
        self.was_window_active = window_active;
        let center_with_banner = if self.migration_banner_visible && self.workspace.is_some() {
            div()
                .size_full()
                .v_flex()
                .child(self.render_migration_banner(cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(self.render_editor_area(window, cx)),
                )
                .into_any_element()
        } else {
            self.render_editor_area(window, cx).into_any_element()
        };

        let diagnostics_panel = (self.diagnostics_open && !self.terminal_open).then(|| {
            let rows: Vec<DiagnosticRow> = self
                .unified_diagnostics()
                .iter()
                .map(DiagnosticRow::from_unified)
                .collect();
            render_diagnostics_panel(
                self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_TITLE)),
                self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_EMPTY)),
                rows,
                cx.listener(Self::toggle_diagnostics),
                cx,
            )
            .into_any_element()
        });

        let terminal_panel = if self.terminal_open {
            if self.bottom_terminals.is_empty() {
                self.spawn_bottom_terminal_tab(None, cx);
            }
            self.render_bottom_terminal_panel(window, cx)
        } else {
            None
        };

        let center_with_bottom = if self.terminal_open && self.terminal_zoomed {
            if let Some(term) = terminal_panel {
                div()
                    .size_full()
                    .overflow_hidden()
                    .child(term)
                    .into_any_element()
            } else {
                center_with_banner
            }
        } else if let Some(term) = terminal_panel {
            v_resizable("shell-bottom-split")
                .child(
                    resizable_panel().child(
                        div()
                            .size_full()
                            .overflow_hidden()
                            .child(center_with_banner),
                    ),
                )
                .child(
                    resizable_panel()
                        .size(px(230.0))
                        .size_range(px(120.0)..px(520.0))
                        .child(term),
                )
                .into_any_element()
        } else if let Some(diag) = diagnostics_panel {
            v_resizable("shell-bottom-split")
                .child(
                    resizable_panel().child(
                        div()
                            .size_full()
                            .overflow_hidden()
                            .child(center_with_banner),
                    ),
                )
                .child(
                    resizable_panel()
                        .size(px(180.0))
                        .size_range(px(100.0)..px(420.0))
                        .child(diag),
                )
                .into_any_element()
        } else {
            center_with_banner
        };

        let agent_dock_side = self.config.agent.dock_side;
        let show_threads = self.workspace.is_some() && self.agent_panel.threads_open;
        let center_and_agent = if self.agent_panel.open || show_threads {
            let center_res = resizable_panel().child(center_with_bottom);
            let threads_res = show_threads.then(|| {
                resizable_panel()
                    .size(px(230.0))
                    .size_range(px(180.0)..px(360.0))
                    .child(self.render_threads_dock(cx))
            });
            let agent_res = self.agent_panel.open.then(|| {
                resizable_panel()
                    .size(px(360.0))
                    .size_range(px(280.0)..px(560.0))
                    .child(self.render_agent_dock(window, cx))
            });
            let split_id = match (self.agent_panel.open, show_threads) {
                (true, true) => "shell-agent-and-threads-split",
                (true, false) => "shell-agent-split",
                (false, true) => "shell-threads-split",
                (false, false) => unreachable!(),
            };
            let mut split = h_resizable(split_id);
            match agent_dock_side {
                DockSide::Right => {
                    split = split.child(center_res);
                    if let Some(t) = threads_res {
                        split = split.child(t);
                    }
                    if let Some(a) = agent_res {
                        split = split.child(a);
                    }
                }
                DockSide::Left => {
                    if let Some(t) = threads_res {
                        split = split.child(t);
                    }
                    if let Some(a) = agent_res {
                        split = split.child(a);
                    }
                    split = split.child(center_res);
                }
            }
            split.into_any_element()
        } else {
            center_with_bottom
        };

        let workspace = if self.sidebar_open {
            let sidebar_res = resizable_panel()
                .size(px(240.0))
                .size_range(px(180.0)..px(420.0))
                .child(self.render_sidebar(cx));
            let main_res = resizable_panel().child(center_and_agent);
            match agent_dock_side.opposite() {
                DockSide::Left => h_resizable("shell-workspace-split")
                    .child(sidebar_res)
                    .child(main_res)
                    .into_any_element(),
                DockSide::Right => h_resizable("shell-workspace-split")
                    .child(main_res)
                    .child(sidebar_res)
                    .into_any_element(),
            }
        } else {
            center_and_agent
        };

        let title_bar = self.render_title_bar(cx).into_any_element();
        let status_bar = self.render_status_bar(cx).into_any_element();
        let app_menu = self
            .app_menu_open
            .then(|| self.render_app_menu(cx).into_any_element());
        let palette = self
            .palette_open
            .then(|| self.render_command_palette(cx).into_any_element());
        let branch_switcher = self
            .branch_switcher_open
            .then(|| self.render_branch_switcher(cx).into_any_element());
        let center = workspace;

        let new_project_modal = self.new_project_open.then(|| {
            let name_value = self.new_project_name_input.read(cx).value().to_string();
            let labels = NewProjectLabels {
                title: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_TITLE)),
                name_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_NAME)),
                location_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_LOCATION)),
                browse_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_BROWSE)),
                template_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_TEMPLATE)),
                preview_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_PREVIEW)),
                init_git_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_INIT_GIT)),
                create_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_CREATE)),
                cancel_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_CANCEL)),
            };
            let view_state = NewProjectViewState {
                name_input: &self.new_project_name_input,
                name_value: &name_value,
                parent_dir: &self.new_project_parent_dir,
                selected_template_id: &self.new_project_template_id,
                init_git: self.new_project_init_git,
                error: self.new_project_error.as_deref(),
            };
            let this_for_tpl = cx.entity();
            let actions = NewProjectActions {
                select_template: move |id: String, _: &mut Window, cx: &mut App| {
                    this_for_tpl.update(cx, |shell, cx| {
                        shell.new_project_template_id = id;
                        shell.new_project_error = None;
                        cx.notify();
                    });
                },
                browse_location: cx.listener(Self::browse_new_project_dir),
                create: cx.listener(Self::create_new_project),
                close: cx.listener(Self::close_new_project_modal),
                on_key_down: cx.listener(Self::on_new_project_key_down),
                toggle_git: cx.listener(|this, checked: &bool, _, cx| {
                    this.new_project_init_git = *checked;
                    cx.notify();
                }),
            };
            render_new_project_modal(&self.template_registry, &view_state, &labels, actions, cx)
                .into_any_element()
        });

        let font_picker_modal = self.font_picker_target.map(|target| {
            self.render_font_picker_modal(target, window, cx)
                .into_any_element()
        });
        let settings_dropdown_overlay = self.settings_dropdown.map(|dd| {
            self.render_settings_dropdown(dd, window, cx)
                .into_any_element()
        });

        let image_lightbox_modal = self.preview_image_path.as_ref().map(|path| {
            let name = path.file_name().map_or_else(
                || path.to_string_lossy().into_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
            div()
                .id("agent-image-lightbox-backdrop")
                .absolute()
                .inset_0()
                .bg(cx.theme().background.opacity(0.82))
                .flex()
                .items_center()
                .justify_center()
                .p_6()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.preview_image_path = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("agent-image-lightbox-card")
                        .max_w(px(860.0))
                        .max_h(px(680.0))
                        .v_flex()
                        .gap_2()
                        .p_3()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().popover)
                        .shadow_lg()
                        .on_click(|_, _, cx| {
                            cx.stop_propagation();
                        })
                        .child(
                            div()
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(name),
                                )
                                .child(
                                    Button::new("agent-image-lightbox-close")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Close)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.preview_image_path = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .max_w(px(820.0))
                                .max_h(px(600.0))
                                .rounded(cx.theme().radius)
                                .overflow_hidden()
                                .child(
                                    img(path.clone())
                                        .max_w(px(820.0))
                                        .max_h(px(600.0))
                                        .object_fit(ObjectFit::Contain),
                                ),
                        ),
                )
                .into_any_element()
        });

        let mut root = div()
            .size_full()
            .relative()
            .v_flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(title_bar)
            .child(div().flex_1().min_h_0().overflow_hidden().child(center))
            .child(status_bar)
            .children(app_menu)
            .children(palette)
            .children(branch_switcher)
            .children(new_project_modal)
            .children(font_picker_modal)
            .children(settings_dropdown_overlay)
            .children(image_lightbox_modal);
        if let Some(ref ui_font) = self.config.general.ui_font_family {
            root = root.font_family(ui_font.clone());
        }
        root
    }
}

struct WorkspaceDiskResolver {
    root: PathBuf,
    canonical_root: Option<PathBuf>,
    doc_dir: Option<PathBuf>,
    open_buffers: BTreeMap<PathBuf, Vec<u8>>,
}

impl WorkspaceDiskResolver {
    fn read_confined(&self, candidate: &Path) -> Option<Vec<u8>> {
        let canonical_root = self.canonical_root.as_ref()?;
        let canonical_target = candidate.canonicalize().ok()?;
        if !canonical_target.starts_with(canonical_root) {
            return None;
        }
        std::fs::read(canonical_target).ok()
    }
}

impl WorkspaceFileResolver for WorkspaceDiskResolver {
    fn exists(&self, path: &Path) -> bool {
        let normalized = path.strip_prefix("/").unwrap_or(path);
        if self.open_buffers.contains_key(normalized) {
            return true;
        }
        let Some(canonical_root) = self.canonical_root.as_ref() else {
            return false;
        };
        if let Ok(target) = self.root.join(normalized).canonicalize()
            && target.starts_with(canonical_root)
            && target.is_file()
        {
            return true;
        }
        if let Some(ref dir) = self.doc_dir
            && let Ok(target) = self.root.join(dir).join(normalized).canonicalize()
            && target.starts_with(canonical_root)
            && target.is_file()
        {
            return true;
        }
        false
    }

    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, folio_core::CoreError> {
        let normalized = path.strip_prefix("/").unwrap_or(path);
        if let Some(bytes) = self.open_buffers.get(normalized) {
            return Ok(bytes.clone());
        }
        let root_candidate = self.root.join(normalized);
        if let Some(bytes) = self.read_confined(&root_candidate) {
            return Ok(bytes);
        }
        if let Some(ref dir) = self.doc_dir {
            let rel_candidate = self.root.join(dir).join(normalized);
            if let Some(bytes) = self.read_confined(&rel_candidate) {
                return Ok(bytes);
            }
        }
        Err(folio_core::CoreError::EngineFailure {
            engine: "typst".to_owned(),
            reason: format!("file not found: {}", path.display()),
        })
    }
}

fn build_typst_resolver(workspace: &Workspace, doc_dir: Option<PathBuf>) -> WorkspaceDiskResolver {
    let mut open_buffers = BTreeMap::new();
    for entry in workspace.entries() {
        if let Some(buf) = workspace.buffer(entry.id()) {
            open_buffers.insert(entry.relative_path().to_path_buf(), buf.text().into_bytes());
        }
    }
    let root = workspace.root().to_path_buf();
    let canonical_root = root.canonicalize().ok();
    WorkspaceDiskResolver {
        root,
        canonical_root,
        doc_dir,
        open_buffers,
    }
}

fn editor_language_for(format: &DocumentFormat, path: Option<&Path>) -> &'static str {
    if format == &DocumentFormat::MARKDOWN {
        return "markdown";
    }
    if format == &DocumentFormat::TYPST {
        return "typst";
    }
    if format == &DocumentFormat::ASCIIDOC {
        return "asciidoc";
    }
    let Some(ext) = path
        .and_then(Path::extension)
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
    else {
        return "";
    };
    match ext.as_str() {
        "md" | "markdown" | "qmd" => "markdown",
        "typ" => "typst",
        "html" | "htm" => "html",
        "css" => "css",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "jsx",
        "ts" | "mts" => "typescript",
        "tsx" => "tsx",
        "rs" => "rust",
        "py" => "python",
        "go" => "go",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" => "cpp",
        "java" => "java",
        "json" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "sh" | "bash" | "zsh" => "bash",
        "sql" => "sql",
        "diff" | "patch" => "diff",
        "astro" => "astro",
        "svelte" => "svelte",
        "lua" => "lua",
        "zig" => "zig",
        _ => "",
    }
}

fn extract_at_mention_query(input: &str) -> Option<String> {
    let pos = input.rfind('@')?;
    let before_ok = pos == 0 || input.as_bytes()[pos - 1].is_ascii_whitespace();
    if !before_ok {
        return None;
    }
    let query = &input[pos + 1..];
    if query.contains(char::is_whitespace) {
        return None;
    }
    Some(query.to_owned())
}

fn extract_slash_query(input: &str) -> Option<String> {
    let trimmed = input.trim_start();
    let rest = trimmed.strip_prefix('/')?;
    if rest.contains(char::is_whitespace) {
        return None;
    }
    Some(rest.to_owned())
}

fn build_simple_unified_diff(rel: &Path, before: &str, after: &str) -> String {
    use std::fmt::Write as _;

    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();
    let path_str = rel.to_string_lossy();
    let mut patch = format!(
        "diff --git a/{path_str} b/{path_str}\n--- a/{path_str}\n+++ b/{path_str}\n@@ -1,{} +1,{} @@\n",
        before_lines.len().max(1),
        after_lines.len().max(1)
    );
    for line in before_lines {
        let _ = writeln!(patch, "-{line}");
    }
    for line in after_lines {
        let _ = writeln!(patch, "+{line}");
    }
    patch
}

#[cfg(target_os = "linux")]
fn read_platform_clipboard_attachments() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let types_out = std::process::Command::new("wl-paste")
        .arg("--list-types")
        .output();
    if let Ok(list) = types_out
        && list.status.success()
    {
        let types = String::from_utf8_lossy(&list.stdout);
        for (mime, ext) in [
            ("image/png", "png"),
            ("image/jpeg", "jpg"),
            ("image/webp", "webp"),
            ("image/gif", "gif"),
        ] {
            if types.lines().any(|l| l.trim() == mime)
                && let Ok(img) = std::process::Command::new("wl-paste")
                    .args(["--no-newline", "--type", mime])
                    .output()
                && img.status.success()
                && !img.stdout.is_empty()
            {
                let path =
                    std::env::temp_dir().join(format!("folio-paste-{}.{ext}", now_epoch_secs()));
                if std::fs::write(&path, &img.stdout).is_ok() {
                    out.push(path);
                    return out;
                }
            }
        }
        if types.lines().any(|l| l.trim() == "text/uri-list")
            && let Ok(uris) = std::process::Command::new("wl-paste")
                .args(["--no-newline", "--type", "text/uri-list"])
                .output()
            && uris.status.success()
        {
            for line in String::from_utf8_lossy(&uris.stdout).lines() {
                let trimmed = line.trim();
                if let Some(raw_path) = trimmed.strip_prefix("file://") {
                    let path = PathBuf::from(raw_path);
                    if path.is_file() {
                        out.push(path);
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }
    // X11 fallback via xclip if Wayland wl-paste wasn't available.
    for (mime, ext) in [("image/png", "png"), ("image/jpeg", "jpg")] {
        if let Ok(img) = std::process::Command::new("xclip")
            .args(["-selection", "clipboard", "-t", mime, "-o"])
            .output()
            && img.status.success()
            && !img.stdout.is_empty()
        {
            let path = std::env::temp_dir().join(format!("folio-paste-{}.{ext}", now_epoch_secs()));
            if std::fs::write(&path, &img.stdout).is_ok() {
                out.push(path);
                return out;
            }
        }
    }
    out
}

#[cfg(not(target_os = "linux"))]
fn read_platform_clipboard_attachments() -> Vec<PathBuf> {
    // macOS and Windows populate GPUI's native ClipboardEntry::Image / ExternalPaths directly.
    Vec::new()
}
