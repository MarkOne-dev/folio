//! Minimalist, theme-aware desktop App Shell with workspace explorer, editor, and live preview.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use folio_agent::application::runtime::AgentEvent;
use folio_agent::infrastructure::acp::AcpSessionHandle;
use folio_authoring::runtime::{FolioRuntimeHandle, RuntimeEvent};
use folio_authoring::workspace::{TemplateRegistry, Workspace, WorkspaceWatcher};
use folio_extensions::infrastructure::design_registry::DesignLibraryPackage;
use folio_extensions::infrastructure::engine_registry::{
    EngineInstallProgress, EngineRegistryPackage, EngineToolchainManifest, EngineToolchainSource,
    ResolvedEngineToolchain, list_installed_engine_versions,
};
use folio_extensions::infrastructure::icon_theme_registry::{
    InstalledIconThemeVariant, LoadedIconTheme, ZedIconThemeExtension,
};
use folio_extensions::infrastructure::theme_registry::ZedThemeExtension;
use folio_extensions::infrastructure::lsp_registry::LspRegistryPackage;
use folio_intelligence::infrastructure::lsp::{LspClientHandle, LspDiagnosticItem, LspEvent};
use folio_kernel::{Diagnostic, DocumentId};
use folio_settings::config::{
    AutoSaveMode, DockSide, FolioConfig,
};
use folio_settings::i18n::locales::keys;
use folio_settings::i18n::{InMemoryCatalog, LocalizedMessage, Translator};
use folio_vcs::{BranchInfo, CommitDetail, GraphRow, RepoInsights, RepoStatus};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::component::diff::DiffState;
use gpui_kit::component::input::{EditorState, InputState, TextareaState};
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _, ThemeMode,
};
use gpui_kit::{
    App, Context, Entity, FontWeight,
    Image, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription, Task, Window,
    div, img, px,
};

use crate::agent::AgentSettingsTab;
use crate::agent::panel::AgentPanelState;
use crate::authoring::PaneEditor;
use crate::authoring::file_tree::FileTree;
use crate::authoring::new_project_modal::{
    EngineProjectChoice, NewProjectActions, NewProjectEngineCallbacks, NewProjectLabels,
    NewProjectViewState, RequiredEngineStatus, render_new_project_modal,
};
use crate::authoring::pane_tree::{DropPlacement, PaneId, PaneTab, PaneTree};
use crate::authoring::pdf_studio::PdfStudioState;
use crate::authoring::preview::{PreviewContent, TypstBlockRender};
use crate::avatars::AvatarEntry;
use crate::intelligence::diagnostics_panel::{
    DiagnosticRow, DiagnosticsFilter, render_diagnostics_panel,
};
use crate::vcs::{ActiveDiff, CommitDiffStatus, GitChartKind, GitSidebarTab};

#[path = "../settings/mod.rs"]
pub(crate) mod settings;
use settings::{FontPickerTarget, UiLocale};
use crate::authoring::project_search::SearchMatch;
use crate::shell::settings::views::{AppearanceSubSection, SettingsCategory};
use crate::terminal::BottomTerminalTab;
use crate::terminal::pty::PtyTerminalSession;

/// Active view shown inside the left sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SidebarMode {
    Explorer,
    Search,
    SourceControl,
}

#[derive(Debug, Clone)]
pub(crate) enum ExplorerPromptKind {
    NewFile { parent_dir: PathBuf },
    NewFolder { parent_dir: PathBuf },
    Rename { target: PathBuf, is_dir: bool },
    DeleteConfirm { target: PathBuf, is_dir: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum HomeSection {
    #[default]
    Compose,
    Projects,
    Styles,
    Agents,
}

#[expect(clippy::struct_excessive_bools)]
pub struct FolioShell {
    pub(crate) sidebar_open: bool,
    pub(crate) sidebar_mode: SidebarMode,
    pub(crate) preview_open: bool,
    pub(crate) diagnostics_open: bool,
    pub(crate) diagnostics_filter: DiagnosticsFilter,
    pub(crate) diagnostics_active_file_only: bool,
    pub(crate) diagnostics_collapsed_files: std::collections::HashSet<String>,
    pub(crate) new_project_open: bool,
    pub(crate) template_registry: TemplateRegistry,
    pub(crate) new_project_name_input: Entity<InputState>,
    pub(crate) new_project_parent_dir: PathBuf,
    pub(crate) new_project_template_id: String,
    pub(crate) new_project_architecture: folio_authoring::workspace::ProjectArchitecture,
    pub(crate) available_style_packs: Vec<folio_authoring::workspace::StylePreset>,
    pub(crate) new_project_preset_id: String,
    pub(crate) new_project_language: folio_authoring::workspace::DocumentLanguage,
    pub(crate) new_project_layout: folio_authoring::workspace::ProjectLayout,
    pub(crate) new_project_init_git: bool,
    pub(crate) new_project_error: Option<String>,
    pub(crate) new_project_engine_dropdown: Option<String>,
    pub(crate) terminal_open: bool,
    pub(crate) terminal_zoomed: bool,
    pub(crate) bottom_terminals: Vec<BottomTerminalTab>,
    pub(crate) active_bottom_terminal: usize,
    pub(crate) next_terminal_seq: usize,
    pub(crate) pdf_studio: PdfStudioState,
    pub(crate) agent_panel: AgentPanelState,
    pub(crate) agent_scroller: Entity<gpui_kit::component::message_scroller::MessageScrollerState>,
    pub(crate) agent_scroller_sync: (String, usize, usize),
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
    pub(crate) installed_lsp_versions: std::collections::BTreeMap<String, String>,
    pub(crate) lsp_filter_input: Entity<InputState>,
    pub(crate) lsp_filter: String,
    pub(crate) _lsp_filter_sub: Subscription,
    pub(crate) lsp_only_installed: Option<bool>,
    pub(crate) lsp_registry_status: Option<String>,
    pub(crate) lsp_refreshing: bool,
    pub(crate) installing_lsp_names: BTreeSet<String>,
    pub(crate) lsp_install_progress: HashMap<String, (f32, String)>,
    pub(crate) lsp_recent_reactions: HashMap<String, (bool, Option<String>, std::time::Instant)>,
    pub(crate) lsp_anim_task: Option<Task<()>>,
    pub(crate) prompted_lsp_suggestions: BTreeSet<String>,
    pub(crate) engine_catalog: Vec<EngineRegistryPackage>,
    pub(crate) engine_resolved_cache: HashMap<String, Option<ResolvedEngineToolchain>>,
    pub(crate) engine_installed_versions_cache: HashMap<String, Vec<EngineToolchainManifest>>,
    pub(crate) engine_filter_input: Entity<InputState>,
    pub(crate) engine_filter: String,
    pub(crate) _engine_filter_sub: Subscription,
    pub(crate) engine_only_installed: Option<bool>,
    pub(crate) engine_refreshing: bool,
    pub(crate) engine_installing: BTreeSet<String>,
    pub(crate) engine_install_progress: HashMap<String, EngineInstallProgress>,
    pub(crate) engine_status: Option<String>,
    pub(crate) active_engine_binaries: HashMap<String, Arc<RwLock<Option<PathBuf>>>>,
    pub(crate) active_workspace_root: Arc<RwLock<Option<PathBuf>>>,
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
    pub(crate) theme_registry: Vec<ZedThemeExtension>,
    pub(crate) installed_theme_ids: BTreeSet<String>,
    pub(crate) theme_filter_input: Entity<InputState>,
    pub(crate) theme_filter: String,
    pub(crate) _theme_filter_sub: Subscription,
    pub(crate) theme_only_installed: Option<bool>,
    pub(crate) theme_refreshing: bool,
    pub(crate) installing_theme_ids: BTreeSet<String>,
    pub(crate) theme_registry_status: Option<String>,
    pub(crate) design_catalog: Vec<DesignLibraryPackage>,
    pub(crate) design_refreshing: bool,
    pub(crate) design_filter_input: Entity<InputState>,
    pub(crate) _design_filter_sub: Subscription,
    pub(crate) font_catalog: Vec<folio_extensions::infrastructure::font_registry::FontCatalogEntry>,
    pub(crate) installed_font_ids: BTreeSet<String>,
    pub(crate) installing_font_ids: BTreeSet<String>,
    pub(crate) font_catalog_filter_input: Entity<InputState>,
    pub(crate) font_catalog_filter: String,
    pub(crate) _font_catalog_filter_sub: Subscription,
    pub(crate) font_category_filter: Option<String>,
    pub(crate) font_only_installed: Option<bool>,
    pub(crate) font_catalog_refreshing: bool,
    pub(crate) font_catalog_status: Option<String>,
    pub(crate) selected_preview_font_id: Option<String>,
    pub(crate) preview_loaded_font_ids: std::collections::HashSet<String>,
    pub(crate) preview_loading_font_id: Option<String>,
    pub(crate) preview_zoom_pct: u16,
    pub(crate) markdown_engine_preview: bool,
    pub(crate) preview_zoom_input: Entity<InputState>,
    pub(crate) _preview_zoom_sub: Subscription,
    pub(crate) syncing_preview_zoom: bool,
    pub(crate) preview_pdf_scroll: gpui_kit::gpui::UniformListScrollHandle,
    pub(crate) preview_pdf_cache: Arc<HashMap<(DocumentId, usize), Arc<gpui_kit::Image>>>,
    pub(crate) preview_pdf_lru: std::collections::VecDeque<(DocumentId, usize)>,
    pub(crate) preview_pdf_in_flight: std::collections::HashSet<(DocumentId, usize)>,
    pub(crate) preview_pdf_failed: std::collections::HashSet<(DocumentId, usize)>,
    pub(crate) preview_pdf_last_span: usize,
    pub(crate) preview_compile_generation: HashMap<DocumentId, u64>,
    pub(crate) preview_compile_tasks: HashMap<DocumentId, Task<()>>,
    pub(crate) edit_prediction_suggestion: Option<folio_agent::infrastructure::edit_prediction::EditPredictionSuggestion>,
    pub(crate) edit_prediction_loading: bool,
    pub(crate) edit_prediction_generation: u64,
    pub(crate) edit_prediction_task: Option<Task<()>>,
    pub(crate) edit_prediction_discovered_models: Vec<String>,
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
    pub(crate) migration_menu_open: bool,
    pub(crate) trust_banner_dismissed: bool,
    pub(crate) workspace_trust_modal_open: bool,
    pub(crate) trusted_workspaces: folio_agent::infrastructure::trust::TrustedWorkspaceStore,
    pub(crate) external_agent_snapshot:
        Option<folio_agent::application::guardrails::WorkspaceGuardSnapshot>,
    pub(crate) skills_drawer_open: bool,
    pub(crate) skills_settings_tab: crate::agent::state::SkillsSettingsTab,
    pub(crate) skills_sh_query_input: Entity<InputState>,
    pub(crate) _skills_sh_filter_sub: Subscription,
    pub(crate) skills_sh_filter: String,
    pub(crate) skills_sh_results: Vec<folio_agent::infrastructure::skills::SkillsShSearchItem>,
    pub(crate) skills_sh_descriptions: HashMap<String, Option<String>>,
    pub(crate) expanded_skill_id: Option<String>,
    pub(crate) expanded_skill_bodies: HashMap<String, crate::agent::state::SkillDetailState>,
    pub(crate) skills_sh_searching: bool,
    pub(crate) skills_sh_installing: BTreeSet<String>,
    pub(crate) skills_install_progress: HashMap<String, (f32, String)>,
    pub(crate) skills_sh_status: Option<String>,
    pub(crate) adapt_prompt_locale: folio_agent::application::guardrails::PromptLocale,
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
    pub(crate) project_switcher_open: bool,
    pub(crate) settings_open: bool,
    pub(crate) editor_workspace_mode: bool,
    pub(crate) home_section: HomeSection,
    pub(crate) home_agent_picker_open: bool,
    pub(crate) home_project_picker_open: bool,
    pub(crate) home_branch_picker_open: bool,
    pub(crate) home_selected_project: Option<PathBuf>,
    pub(crate) home_project_branches: Vec<BranchInfo>,
    pub(crate) home_whats_new_open: bool,
    pub(crate) onboarding_open: bool,
    pub(crate) onboarding_splash: bool,
    pub(crate) onboarding_splash_progress: f32,
    pub(crate) onboarding_step: usize,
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
    pub(crate) explorer_tree: Entity<gpui_kit::component::tree::TreeState>,
    pub(crate) _explorer_tree_sub: Subscription,
    pub(crate) expanded_dirs: BTreeSet<PathBuf>,
    pub(crate) explorer_context_menu:
        Option<(PathBuf, bool, gpui_kit::gpui::Point<gpui_kit::gpui::Pixels>)>,
    pub(crate) explorer_prompt: Option<ExplorerPromptKind>,
    pub(crate) explorer_input: Entity<InputState>,
    pub(crate) _explorer_input_sub: Subscription,
    pub(crate) git_branch: Option<String>,
    pub(crate) blame_cache: HashMap<String, Vec<folio_vcs::BlameLine>>,
    pub(crate) blame_target: Option<(String, u32)>,
    pub(crate) active_blame: Option<crate::vcs::ActiveBlameInfo>,
    pub(crate) blame_debounce_task: Option<Task<()>>,
    pub(crate) git_refreshing: bool,
    pub(crate) git_status: Option<RepoStatus>,
    pub(crate) git_tab: GitSidebarTab,
    pub(crate) commit_graph: Vec<GraphRow>,
    pub(crate) git_graph_open: bool,
    pub(crate) uncommitted_view_open: bool,
    pub(crate) git_tree_view: bool,
    pub(crate) git_collapsed_dirs: BTreeSet<String>,
    pub(crate) git_can_uncommit: bool,
    pub(crate) git_chart_kind: GitChartKind,
    pub(crate) git_charts_open: bool,
    pub(crate) repo_insights: Option<RepoInsights>,
    pub(crate) insights_loading: bool,
    pub(crate) selected_commit: Option<CommitDetail>,
    pub(crate) selected_commit_file: Option<String>,
    pub(crate) commit_files_collapsed: bool,
    pub(crate) commit_diff_status: CommitDiffStatus,
    pub(crate) commit_load_generation: u64,
    pub(crate) pending_large_patch: Option<String>,
    pub(crate) avatar_cache: HashMap<String, AvatarEntry>,
    pub(crate) avatar_lru: std::collections::VecDeque<String>,
    pub(crate) markdown_image_cache: HashMap<String, AvatarEntry>,
    pub(crate) markdown_image_lru: std::collections::VecDeque<String>,
    pub(crate) markdown_remote_images: Arc<HashMap<String, Arc<Image>>>,
    pub(crate) typst_block_cache: Arc<HashMap<String, TypstBlockRender>>,
    pub(crate) typst_block_lru: std::collections::VecDeque<String>,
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
    #[expect(dead_code)]
    pub(crate) runtime_handle: FolioRuntimeHandle,
    pub(crate) _palette_sub: Subscription,
    pub(crate) _branch_sub: Subscription,
    pub(crate) _search_sub: Subscription,
}

mod chrome;
mod init;
mod menus;

impl FolioShell {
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
                let content = if compiled.pages().is_empty()
                    && let Some(first_diag) = diagnostics.first()
                {
                    PreviewContent::Error {
                        summary: "Preview could not be rendered".to_owned(),
                        detail: self.t(first_diag.message()).to_string(),
                    }
                } else {
                    PreviewContent::from_pages(compiled.pages())
                };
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
                let err_content = PreviewContent::Error {
                    summary: "Preview compilation failed".to_owned(),
                    detail: error.clone(),
                };
                self.doc_previews.insert(document_id.clone(), err_content.clone());
                if active.as_ref() == Some(&document_id) {
                    self.preview = err_content;
                    self.status_error = Some(error);
                }
                cx.notify();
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

}


mod render;
