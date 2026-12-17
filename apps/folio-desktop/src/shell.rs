//! Minimalist, theme-aware desktop App Shell with workspace explorer, editor, and live preview.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use folio_agent::application::runtime::AgentEvent;
use folio_agent::infrastructure::acp::AcpSessionHandle;
use folio_authoring::runtime::{EngineRegistry, FolioRuntimeHandle, RuntimeEvent, spawn_runtime};
use folio_authoring::typst::{TypstEngine, available_font_families};
use folio_authoring::workspace::{TemplateRegistry, Workspace, WorkspaceWatcher};
use folio_extensions::infrastructure::icon_theme_registry::{
    InstalledIconThemeVariant, LoadedIconTheme, ZedIconThemeExtension,
    discover_installed_icon_theme_ids, list_installed_icon_theme_variants,
    load_cached_icon_theme_registry, load_installed_icon_theme,
};
use folio_extensions::infrastructure::lsp_registry::{
    LspRegistryPackage, discover_installed_lsp_names, load_cached_lsp_registry,
};
use folio_intelligence::analyzer::default_analyzer;
use folio_intelligence::infrastructure::lsp::{LspClientHandle, LspDiagnosticItem, LspEvent};
use folio_kernel::{Diagnostic, DocumentId};
use folio_settings::config::{
    AutoSaveMode, DockSide, FolioConfig, LocalePreference, PreviewModePreference, ThemePreference,
};
use folio_settings::i18n::locales::{self, keys};
use folio_settings::i18n::{InMemoryCatalog, LocalizedMessage, Translator};
use folio_vcs::{BranchInfo, CommitDetail, GraphRow, RepoStatus};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::{DiffMode, DiffState};
use gpui_kit::component::input::{EditorState, Input, InputEvent, InputState, TextareaState};
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, Theme, ThemeMode, TitleBar,
};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, ElementId, Entity, Focusable as _, FontWeight,
    Image, InteractiveElement as _, IntoElement, KeyDownEvent, KeystrokeEvent, ObjectFit,
    ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription, Task, Window,
    div, img, px,
};

use crate::agent::AgentSettingsTab;
use crate::agent::panel::AgentPanelState;
use crate::agent::state::{extract_at_mention_query, extract_slash_query};
use crate::authoring::PaneEditor;
use crate::authoring::file_tree::FileTree;
use crate::authoring::new_project_modal::{
    NewProjectActions, NewProjectLabels, NewProjectViewState, render_new_project_modal,
};
use crate::authoring::pane_tree::{DropPlacement, PaneId, PaneTab, PaneTree};
use crate::authoring::pdf_studio::{PdfColorTarget, PdfStudioState};
use crate::authoring::preview::{PreviewContent, TypstBlockRender};
use crate::avatars::AvatarEntry;
use crate::command_palette::PaletteCommand;
use crate::intelligence::diagnostics_panel::{DiagnosticRow, render_diagnostics_panel};
use crate::vcs::{ActiveDiff, CommitDiffStatus, GitSidebarTab};

#[path = "settings/mod.rs"]
pub(crate) mod settings;
use settings::{FontPickerTarget, UiLocale};
use crate::authoring::project_search::SearchMatch;
use crate::extensions::syntax_theme::apply_folio_highlight_theme;
use crate::extensions::themes::{apply_named_or_mode_theme, init_theme_registry};
use crate::settings_view::{AppearanceSubSection, SettingsCategory};
use crate::terminal::BottomTerminalTab;
use crate::terminal::pty::PtyTerminalSession;

/// Active view shown inside the left sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SidebarMode {
    Explorer,
    Search,
    SourceControl,
}

#[expect(clippy::struct_excessive_bools)]
pub struct FolioShell {
    pub(crate) sidebar_open: bool,
    pub(crate) sidebar_mode: SidebarMode,
    pub(crate) preview_open: bool,
    pub(crate) diagnostics_open: bool,
    pub(crate) new_project_open: bool,
    pub(crate) template_registry: TemplateRegistry,
    pub(crate) new_project_name_input: Entity<InputState>,
    pub(crate) new_project_parent_dir: PathBuf,
    pub(crate) new_project_template_id: String,
    pub(crate) new_project_init_git: bool,
    pub(crate) new_project_error: Option<String>,
    pub(crate) terminal_open: bool,
    pub(crate) terminal_zoomed: bool,
    pub(crate) bottom_terminals: Vec<BottomTerminalTab>,
    pub(crate) active_bottom_terminal: usize,
    pub(crate) next_terminal_seq: usize,
    pub(crate) pdf_studio: PdfStudioState,
    pub(crate) agent_panel: AgentPanelState,
    pub(crate) pty_sessions: HashMap<String, PtyTerminalSession>,
    pub(crate) acp_sessions: HashMap<String, AcpSessionHandle>,
    pub(crate) agent_prompt_input: Entity<TextareaState>,
    pub(crate) _agent_prompt_sub: Subscription,
    pub(crate) _keystroke_sub: Subscription,
    pub(crate) agent_gemini_key_input: Entity<InputState>,
    pub(crate) _agent_gemini_key_sub: Subscription,
    pub(crate) agent_openai_key_input: Entity<InputState>,
    pub(crate) _agent_openai_key_sub: Subscription,
    pub(crate) agent_anthropic_key_input: Entity<InputState>,
    pub(crate) _agent_anthropic_key_sub: Subscription,
    pub(crate) agent_openrouter_key_input: Entity<InputState>,
    pub(crate) _agent_openrouter_key_sub: Subscription,
    pub(crate) agent_connection_status: Option<String>,
    pub(crate) acp_registry_filter_input: Entity<InputState>,
    pub(crate) _acp_filter_sub: Subscription,
    pub(crate) lsp_registry: Vec<LspRegistryPackage>,
    pub(crate) installed_lsp_names: BTreeSet<String>,
    pub(crate) lsp_filter_input: Entity<InputState>,
    pub(crate) lsp_filter: String,
    pub(crate) _lsp_filter_sub: Subscription,
    pub(crate) lsp_only_installed: Option<bool>,
    pub(crate) lsp_registry_status: Option<String>,
    pub(crate) lsp_refreshing: bool,
    pub(crate) installing_lsp_names: BTreeSet<String>,
    pub(crate) lsp_recent_reactions: HashMap<String, (bool, Option<String>, std::time::Instant)>,
    pub(crate) lsp_anim_task: Option<Task<()>>,
    pub(crate) icon_theme_registry: Vec<ZedIconThemeExtension>,
    pub(crate) installed_icon_theme_ids: BTreeSet<String>,
    pub(crate) installed_icon_variants: Vec<InstalledIconThemeVariant>,
    pub(crate) active_icon_theme: Option<LoadedIconTheme>,
    pub(crate) icon_theme_filter_input: Entity<InputState>,
    pub(crate) icon_theme_filter: String,
    pub(crate) _icon_theme_filter_sub: Subscription,
    pub(crate) icon_theme_only_installed: Option<bool>,
    pub(crate) icon_theme_refreshing: bool,
    pub(crate) installing_icon_theme_ids: BTreeSet<String>,
    pub(crate) icon_theme_recent_reactions: HashMap<String, (bool, Option<String>, std::time::Instant)>,
    pub(crate) icon_theme_status: Option<String>,
    pub(crate) pending_icon_theme_preview: Option<(Option<String>, Option<String>)>,
    pub(crate) pending_icon_theme_locked: bool,
    pub(crate) lsp_clients: HashMap<String, LspClientHandle>,
    pub(crate) lsp_event_tx: std::sync::mpsc::Sender<LspEvent>,
    pub(crate) lsp_event_rx: std::sync::mpsc::Receiver<LspEvent>,
    pub(crate) lsp_diagnostics: HashMap<PathBuf, Vec<(String, LspDiagnosticItem)>>,
    pub(crate) lsp_doc_versions: HashMap<PathBuf, i32>,
    pub(crate) acp_mcp_name_input: Entity<InputState>,
    pub(crate) acp_mcp_target_input: Entity<InputState>,
    pub(crate) custom_cli_name_input: Entity<InputState>,
    pub(crate) custom_cli_cmd_input: Entity<InputState>,
    pub(crate) voice_recorder: Option<crate::agent::audio::VoiceRecorderHandle>,
    pub(crate) voice_player: Option<crate::agent::audio::VoicePlayerHandle>,
    pub(crate) acp_registry_filter: String,
    pub(crate) acp_registry_only_installed: Option<bool>,
    pub(crate) acp_registry_status: Option<String>,
    pub(crate) acp_refreshing: bool,
    pub(crate) installing_acp_ids: BTreeSet<String>,
    pub(crate) acp_recent_reactions: HashMap<String, (bool, Option<String>, std::time::Instant)>,
    pub(crate) agent_settings_tab: AgentSettingsTab,
    pub(crate) agent_event_rx: Option<std::sync::mpsc::Receiver<AgentEvent>>,
    pub(crate) agent_perm_tx: Option<std::sync::mpsc::Sender<bool>>,
    pub(crate) agent_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    #[allow(dead_code)]
    pub(crate) agent_poll_task: Option<Task<()>>,
    pub(crate) migration_banner_visible: bool,
    pub(crate) pdf_color_hex_input: Entity<InputState>,
    pub(crate) _pdf_color_hex_sub: Subscription,
    pub(crate) syncing_color_hex: bool,
    pub(crate) font_picker_target: Option<FontPickerTarget>,
    pub(crate) font_picker_anchor: Option<Point<Pixels>>,
    pub(crate) preview_image_path: Option<PathBuf>,
    pub(crate) font_filter_input: Entity<InputState>,
    pub(crate) font_filter_query: String,
    pub(crate) _font_filter_sub: Subscription,
    pub(crate) palette_open: bool,
    pub(crate) app_menu_open: bool,
    pub(crate) file_find_open: bool,
    pub(crate) file_find_input: Entity<InputState>,
    pub(crate) file_find_query: String,
    pub(crate) settings_open: bool,
    pub(crate) branch_switcher_open: bool,
    pub(crate) branch_input: Entity<InputState>,
    pub(crate) branch_query: String,
    pub(crate) branches: Vec<BranchInfo>,
    pub(crate) settings_category: SettingsCategory,
    pub(crate) appearance_sub: AppearanceSubSection,
    pub(crate) theme_mode_filter: Option<ThemeMode>,
    pub(crate) pending_theme_preview: Option<String>,
    pub(crate) pending_theme_locked: bool,
    pub(crate) config: FolioConfig,
    pub(crate) palette_input: Entity<InputState>,
    pub(crate) palette_query: String,
    pub(crate) locale: UiLocale,
    pub(crate) english_catalog: InMemoryCatalog,
    pub(crate) active_catalog: InMemoryCatalog,
    pub(crate) workspace: Option<Workspace>,
    pub(crate) workspace_watcher: Option<WorkspaceWatcher>,
    #[allow(dead_code)]
    pub(crate) watcher_task: Option<Task<()>>,
    pub(crate) pending_editor_reloads: BTreeSet<DocumentId>,
    pub(crate) file_tree: FileTree,
    pub(crate) expanded_dirs: BTreeSet<PathBuf>,
    pub(crate) git_branch: Option<String>,
    pub(crate) git_status: Option<RepoStatus>,
    pub(crate) git_tab: GitSidebarTab,
    pub(crate) commit_graph: Vec<GraphRow>,
    pub(crate) selected_commit: Option<CommitDetail>,
    pub(crate) selected_commit_file: Option<String>,
    pub(crate) commit_files_collapsed: bool,
    pub(crate) commit_diff_status: CommitDiffStatus,
    pub(crate) commit_load_generation: u64,
    pub(crate) pending_large_patch: Option<String>,
    pub(crate) avatar_cache: HashMap<String, AvatarEntry>,
    pub(crate) markdown_image_cache: HashMap<String, AvatarEntry>,
    pub(crate) markdown_remote_images: Arc<HashMap<String, Arc<Image>>>,
    pub(crate) typst_block_cache: Arc<HashMap<String, TypstBlockRender>>,
    pub(crate) preview_debounce_task: Option<Task<()>>,
    pub(crate) autosave_task: Option<Task<()>>,
    pub(crate) was_window_active: bool,
    pub(crate) active_diff: Option<ActiveDiff>,
    pub(crate) diff_state: Entity<DiffState>,
    pub(crate) commit_input: Entity<InputState>,
    pub(crate) search_input: Entity<InputState>,
    pub(crate) search_query: String,
    pub(crate) search_results: Vec<SearchMatch>,
    pub(crate) pane_tree: PaneTree,
    pub(crate) pane_editors: HashMap<PaneId, PaneEditor>,
    pub(crate) pane_preview_scrolls: HashMap<PaneId, ScrollHandle>,
    pub(crate) doc_previews: HashMap<DocumentId, PreviewContent>,
    pub(crate) drag_split_target: Option<(PaneId, DropPlacement)>,
    pub(crate) syncing_editor: bool,
    pub(crate) preview: PreviewContent,
    pub(crate) preview_scroll: ScrollHandle,
    pub(crate) last_editor_scroll_ratio: f64,
    pub(crate) last_preview_scroll_ratio: f64,
    pub(crate) ignore_editor_sync_until: Option<std::time::Instant>,
    pub(crate) ignore_preview_sync_until: Option<std::time::Instant>,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) status_error: Option<String>,
    pub(crate) _tokio_runtime: Arc<tokio::runtime::Runtime>,
    pub(crate) runtime_handle: FolioRuntimeHandle,
    pub(crate) _palette_sub: Subscription,
    pub(crate) _branch_sub: Subscription,
    pub(crate) _search_sub: Subscription,
    pub(crate) _file_find_sub: Subscription,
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
            appearance_sub: AppearanceSubSection::Theme,
            theme_mode_filter: None,
            pending_theme_preview: None,
            pending_theme_locked: false,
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

    pub(crate) fn t(&self, message: &LocalizedMessage) -> SharedString {
        let fallback = (self.locale != UiLocale::English).then_some(&self.english_catalog as _);
        Translator::new(&self.active_catalog, fallback)
            .format(message)
            .into()
    }

    pub(crate) fn active_doc(&self) -> Option<DocumentId> {
        self.pane_tree.active_document()
    }

    pub(crate) fn focused_editor(&self) -> Option<&Entity<EditorState>> {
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

    fn toggle_sidebar(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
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
            .children(image_lightbox_modal);
        if let Some(ref ui_font) = self.config.general.ui_font_family {
            root = root.font_family(ui_font.clone());
        }
        root
    }
}

