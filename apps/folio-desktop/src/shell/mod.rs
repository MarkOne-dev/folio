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
use crate::intelligence::diagnostics_panel::{DiagnosticRow, render_diagnostics_panel};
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
    pub(crate) new_project_architecture: folio_authoring::workspace::ProjectArchitecture,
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
    pub(crate) preview_zoom_pct: u16,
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
    pub(crate) settings_open: bool,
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

impl Render for FolioShell {
    #[expect(clippy::too_many_lines)]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_rem_size(px(f32::from(
            self.config.general.ui_font_size_px.clamp(11, 24),
        )));
        let window_active = window.is_window_active();
        if !self.was_window_active && window_active {
            self.sync_external_changes_on_focus(window, cx);
        }
        self.flush_pending_editor_reloads(window, cx);
        self.drain_lsp_events(cx);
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
        let show_trust_banner = !self.trust_banner_dismissed
            && self
                .workspace
                .as_ref()
                .is_some_and(|ws| !self.is_workspace_trusted(ws.root()));
        let show_migration_banner = self.migration_banner_visible && self.workspace.is_some();
        let center_with_banner = if show_migration_banner || show_trust_banner {
            div()
                .relative()
                .size_full()
                .v_flex()
                .when(show_trust_banner, |el| {
                    el.child(Self::render_workspace_trust_banner(cx))
                })
                .when(show_migration_banner, |el| {
                    el.child(self.render_migration_banner(cx))
                })
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(self.render_editor_area(window, cx)),
                )
                .children(
                    (show_migration_banner && self.migration_menu_open)
                        .then(|| self.render_migration_menu(cx)),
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
            let shell_entity = cx.entity();
            let on_send: crate::intelligence::diagnostics_panel::DiagnosticSendCb =
                std::rc::Rc::new(move |text, win, app| {
                    shell_entity.update(app, |this, cx| {
                        this.send_diagnostics_to_active_agent(&text, win, cx);
                    });
                });
            render_diagnostics_panel(
                self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_TITLE)),
                self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_EMPTY)),
                rows,
                on_send,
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
        let center_and_agent = if self.agent_panel.open {
            let center_res = resizable_panel().child(center_with_bottom);
            let agent_res = resizable_panel()
                .size(px(360.0))
                .size_range(px(280.0)..px(560.0))
                .child(self.render_agent_dock(window, cx));
            let mut split = h_resizable("shell-agent-split");
            match agent_dock_side {
                DockSide::Right => {
                    split = split.child(center_res).child(agent_res);
                }
                DockSide::Left => {
                    split = split.child(agent_res).child(center_res);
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
        let workspace_trust_modal = self
            .workspace_trust_modal_open
            .then(|| self.render_workspace_trust_modal(cx).into_any_element());
        let explorer_context_menu = self
            .explorer_context_menu
            .as_ref()
            .map(|(path, is_dir, pos)| {
                Self::render_explorer_context_menu(path.clone(), *is_dir, *pos, cx)
                    .into_any_element()
            });
        let center = workspace;

        let new_project_modal = self.new_project_open.then(|| {
            let name_value = self.new_project_name_input.read(cx).value().to_string();
            let labels = NewProjectLabels {
                title: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_TITLE)),
                name_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_NAME)),
                location_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_LOCATION)),
                browse_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_BROWSE)),
                preview_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_PREVIEW)),
                init_git_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_INIT_GIT)),
                create_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_CREATE)),
                cancel_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_CANCEL)),
            };
            let required_engine_ids: Vec<&str> = self
                .template_registry
                .find(&self.new_project_template_id)
                .map_or_else(
                    || vec![self.new_project_template_id.as_str()],
                    |t| t.required_engines().to_vec(),
                );
            let extra_engines: Vec<EngineProjectChoice> = self
                .engine_catalog
                .iter()
                .filter(|pkg| {
                    self.template_registry.find(&pkg.id).is_none()
                        && self.resolved_engine(&pkg.id).is_some()
                })
                .map(|pkg| EngineProjectChoice {
                    id: pkg.id.clone(),
                    title: pkg.name.clone(),
                    subtitle: format!("Installed engine ({})", pkg.id),
                })
                .collect();
            let required_engines: Vec<RequiredEngineStatus<'_>> = required_engine_ids
                .iter()
                .map(|&engine_id| {
                    let active_version = self.resolved_engine(engine_id).map(|res| {
                        let origin = match res.source {
                            EngineToolchainSource::Managed => "Folio",
                            EngineToolchainSource::CustomPath => "Custom",
                            EngineToolchainSource::SystemPath => "PATH",
                        };
                        format!("{} ({origin})", res.version)
                    });
                    let installed_versions = list_installed_engine_versions(engine_id)
                        .into_iter()
                        .map(|m| m.version)
                        .collect();
                    let available_versions = self
                        .engine_catalog
                        .iter()
                        .find(|p| p.id == engine_id)
                        .map(|p| p.releases.iter().map(|r| r.version.clone()).collect())
                        .unwrap_or_default();
                    RequiredEngineStatus {
                        engine_id,
                        active_version,
                        installed_versions,
                        available_versions,
                        dropdown_open: self.new_project_engine_dropdown.as_deref()
                            == Some(engine_id),
                        installing: self.engine_installing.contains(engine_id),
                        install_progress: self.engine_install_progress.get(engine_id).copied(),
                    }
                })
                .collect();

            let view_state = NewProjectViewState {
                name_input: &self.new_project_name_input,
                name_value: &name_value,
                parent_dir: &self.new_project_parent_dir,
                selected_template_id: &self.new_project_template_id,
                architecture: self.new_project_architecture,
                extra_engines: &extra_engines,
                init_git: self.new_project_init_git,
                error: self.new_project_error.as_deref(),
                required_engines: &required_engines,
            };
            let this_for_tpl = cx.entity();
            let this_for_arch = cx.entity();
            let this_for_dd = cx.entity();
            let this_for_ver = cx.entity();
            let this_for_eng = cx.entity();
            let this_for_eng_ver = cx.entity();
            let this_for_browse = cx.entity();
            let this_for_sys = cx.entity();
            let actions = NewProjectActions {
                select_template: move |id: String, _: &mut Window, cx: &mut App| {
                    this_for_tpl.update(cx, |shell, cx| {
                        shell.new_project_template_id = id;
                        shell.new_project_error = None;
                        shell.new_project_engine_dropdown = None;
                        cx.notify();
                    });
                },
                select_architecture: Box::new(move |arch, _: &mut Window, cx: &mut App| {
                    this_for_arch.update(cx, |shell, cx| {
                        shell.new_project_architecture = arch;
                        shell.new_project_error = None;
                        cx.notify();
                    });
                }),
                browse_location: cx.listener(Self::browse_new_project_dir),
                create: cx.listener(Self::create_new_project),
                close: cx.listener(Self::close_new_project_modal),
                on_key_down: cx.listener(Self::on_new_project_key_down),
                toggle_git: cx.listener(|this, checked: &bool, _, cx| {
                    this.new_project_init_git = *checked;
                    cx.notify();
                }),
                engine: NewProjectEngineCallbacks {
                    toggle_dropdown: Box::new(move |engine_id: String, _: &mut Window, cx: &mut App| {
                        this_for_dd.update(cx, |shell, cx| {
                            if shell.new_project_engine_dropdown.as_deref()
                                == Some(engine_id.as_str())
                            {
                                shell.new_project_engine_dropdown = None;
                            } else {
                                shell.new_project_engine_dropdown = Some(engine_id);
                            }
                            cx.notify();
                        });
                    }),
                    select_version: Box::new(
                        move |engine_id: String, version: String, _: &mut Window, cx: &mut App| {
                            this_for_ver.update(cx, |shell, cx| {
                                let entry = shell
                                    .config
                                    .engines
                                    .entry(engine_id)
                                    .or_default();
                                entry.active_version = Some(version);
                                entry.custom_binary = None;
                                shell.persist_config();
                                shell.sync_active_engine_paths();
                                shell.new_project_engine_dropdown = None;
                                cx.notify();
                            });
                        },
                    ),
                    install_latest: Box::new(
                        move |engine_id: String, _: &mut Window, cx: &mut App| {
                            this_for_eng.update(cx, |shell, cx| {
                                shell.new_project_engine_dropdown = None;
                                shell.install_engine_toolchain_action(engine_id, None, cx);
                            });
                        },
                    ),
                    install_version: Box::new(
                        move |engine_id: String, version: String, _: &mut Window, cx: &mut App| {
                            this_for_eng_ver.update(cx, |shell, cx| {
                                shell.new_project_engine_dropdown = None;
                                shell.install_engine_toolchain_action(
                                    engine_id,
                                    Some(version),
                                    cx,
                                );
                            });
                        },
                    ),
                    browse_binary: Box::new(
                        move |engine_id: String, _: &mut Window, cx: &mut App| {
                            this_for_browse.update(cx, |shell, cx| {
                                shell.new_project_engine_dropdown = None;
                                shell.browse_custom_engine_binary(engine_id, cx);
                            });
                        },
                    ),
                    install_system: Box::new(
                        move |engine_id: String, win: &mut Window, cx: &mut App| {
                            if let Some(sys) = folio_extensions::infrastructure::engine_registry::system_install_command(&engine_id) {
                                this_for_sys.update(cx, |shell, cx| {
                                    folio_extensions::infrastructure::engine_registry::invalidate_system_engine_cache();
                                    shell.new_project_open = false;
                                    shell.new_project_engine_dropdown = None;
                                    shell.run_command_in_bottom_terminal(&sys.install_command, win, cx);
                                });
                            }
                        },
                    ),
                },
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

        let main_area = if self.onboarding_open {
            self.render_onboarding_wizard(window, cx)
        } else {
            center
        };

        let mut root = div()
            .size_full()
            .relative()
            .v_flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &crate::keybindings::SaveActiveDocument, win, cx| {
                this.save_active_document(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::OpenCommandPalette, win, cx| {
                this.open_palette(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::ToggleProjectSearch, win, cx| {
                this.show_search(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::FindInFile, win, cx| {
                this.toggle_file_find(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::UndoActiveEditor, win, cx| {
                this.dispatch_active_editor_action(gpui_kit::component::input::Undo, win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::RedoActiveEditor, win, cx| {
                this.dispatch_active_editor_action(gpui_kit::component::input::Redo, win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::CopyPdfSelection, _, cx| {
                if this.pdf_studio.open {
                    this.copy_pdf_selection(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::CloseActiveTab, win, cx| {
                if let Some(pane_id) = this.pane_tree.focused()
                    && let Some(tab) = this.pane_tree.active_tab_of(pane_id).cloned()
                {
                    this.close_pane_tab(pane_id, &tab, win, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::ToggleSidebar, win, cx| {
                this.toggle_sidebar(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::OpenSettings, win, cx| {
                this.toggle_settings(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::ToggleBottomTerminal, win, cx| {
                this.toggle_terminal(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::SplitPaneVertical, win, cx| {
                if let Some(pane_id) = this.pane_tree.focused() {
                    this.split_pane_action(
                        pane_id,
                        crate::authoring::pane_tree::SplitAxis::Vertical,
                        win,
                        cx,
                    );
                }
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::ToggleAgentPanel, win, cx| {
                this.toggle_agent_panel(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::TogglePreview, win, cx| {
                this.toggle_preview(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .child(title_bar)
            .child(div().flex_1().min_h_0().overflow_hidden().child(main_area))
            .children((!self.onboarding_open).then_some(status_bar))
            .children(app_menu)
            .children(explorer_context_menu)
            .children(palette)
            .children(branch_switcher)
            .children(new_project_modal)
            .children(workspace_trust_modal)
            .children(font_picker_modal)
            .children(image_lightbox_modal);
        if let Some(ref ui_font) = self.config.general.ui_font_family {
            root = root.font_family(ui_font.clone());
        }
        root
    }
}

