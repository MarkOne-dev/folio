//! Modular Composition Root for [`FolioShell`].

mod extensions;
mod inputs;
mod runtime;

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use folio_authoring::workspace::{ProjectArchitecture, TemplateRegistry};
use folio_settings::config::{FolioConfig, LocalePreference, ThemePreference};
use folio_settings::i18n::locales;
use gpui_kit::component::diff::DiffState;
use gpui_kit::component::message_scroller::MessageScrollerState;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::gpui::UniformListScrollHandle;
use gpui_kit::{AppContext as _, Context, ScrollHandle, Window, px};

use self::extensions::ExtensionsBootstrap;
use self::inputs::{
    AgentUiInputs, ShellUiInputs, init_agent_ui_inputs, init_shell_ui_inputs,
};
use self::runtime::{
    AuthoringRuntimeBootstrap, init_authoring_runtime, spawn_preview_scroll_sync_loop,
};
use super::{FolioShell, SidebarMode, settings::UiLocale};
use crate::agent::AgentSettingsTab;
use crate::agent::panel::AgentPanelState;
use crate::authoring::file_tree::FileTree;
use crate::authoring::pane_tree::PaneTree;
use crate::authoring::pdf_studio::PdfStudioState;
use crate::authoring::preview::PreviewContent;
use crate::extensions::themes::{apply_named_or_mode_theme, init_theme_registry};
use crate::shell::settings::views::{AppearanceSubSection, SettingsCategory};
use crate::vcs::{CommitDiffStatus, GitSidebarTab};

impl FolioShell {
    /// Creates a new shell initialized from persisted user configuration.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let config = FolioConfig::load_global().unwrap_or_default();
        let (locale, theme_mode) = init_appearance(&config, window, cx);

        let ui = init_shell_ui_inputs(window, cx);
        let agent = init_agent_ui_inputs(&config, window, cx);
        let ext = ExtensionsBootstrap::load(&config, theme_mode, window, cx);
        let rt = init_authoring_runtime(&ext.engine_catalog, &ext.engine_resolved_cache, window, cx);

        let mut shell = Self::assemble_shell(config, locale, ui, agent, ext, rt, cx);

        Self::refresh_acp_registry(cx);
        shell.refresh_external_agents(cx);
        Self::refresh_remote_skills_catalog(cx);
        shell.bootstrap_required_toolchains(cx);
        if shell.onboarding_splash {
            Self::start_onboarding_splash_timer(cx);
        }
        if shell.config.general.auto_update_enabled {
            Self::check_for_updates(false, window, cx);
        }
        spawn_preview_scroll_sync_loop(cx);

        shell
    }

    #[expect(clippy::too_many_lines)]
    fn assemble_shell(
        config: FolioConfig,
        locale: UiLocale,
        ui: ShellUiInputs,
        agent: AgentUiInputs,
        ext: ExtensionsBootstrap,
        rt: AuthoringRuntimeBootstrap,
        cx: &mut Context<Self>,
    ) -> Self {
        let (lsp_event_tx, lsp_event_rx) = std::sync::mpsc::channel();
        let new_project_parent_dir = std::env::current_dir()
            .or_else(|_| dirs::home_dir().ok_or(()))
            .unwrap_or_else(|()| PathBuf::from("."));

        Self {
            sidebar_open: true,
            sidebar_mode: SidebarMode::Explorer,
            preview_open: config.preview.open_by_default,
            diagnostics_open: false,
            diagnostics_filter: crate::intelligence::diagnostics_panel::DiagnosticsFilter::All,
            diagnostics_active_file_only: false,
            diagnostics_collapsed_files: std::collections::HashSet::new(),
            new_project_open: false,
            template_registry: TemplateRegistry::with_defaults(),
            new_project_name_input: ui.new_project_name_input,
            new_project_parent_dir,
            new_project_template_id: "hybrid".to_owned(),
            new_project_architecture: ProjectArchitecture::Native,
            available_style_packs: folio_authoring::workspace::discover_style_packs(),
            new_project_preset_id: folio_authoring::workspace::discover_style_packs()
                .first()
                .map_or_else(|| "default".to_owned(), |p| p.id.clone()),
            new_project_language: folio_authoring::workspace::DocumentLanguage::default(),
            new_project_layout: folio_authoring::workspace::ProjectLayout::default(),
            new_project_init_git: true,
            new_project_error: None,
            new_project_engine_dropdown: None,
            terminal_open: false,
            terminal_zoomed: false,
            bottom_terminals: Vec::new(),
            active_bottom_terminal: 0,
            next_terminal_seq: 0,
            pdf_studio: {
                let mut st = PdfStudioState::new();
                st.design_catalog.clone_from(&ext.design_catalog);
                st
            },
            agent_panel: AgentPanelState::default(),
            agent_scroller: cx.new(|cx| MessageScrollerState::new(0, cx)),
            agent_scroller_sync: (String::new(), 0, 0),
            pty_sessions: HashMap::new(),
            acp_sessions: HashMap::new(),
            agent_prompt_input: agent.agent_prompt_input,
            _agent_prompt_sub: agent.agent_prompt_sub,
            _keystroke_sub: ui.keystroke_sub,
            agent_gemini_key_input: agent.gemini_key_input,
            _agent_gemini_key_sub: agent.gemini_key_sub,
            agent_openai_key_input: agent.openai_key_input,
            _agent_openai_key_sub: agent.openai_key_sub,
            agent_anthropic_key_input: agent.anthropic_key_input,
            _agent_anthropic_key_sub: agent.anthropic_key_sub,
            agent_openrouter_key_input: agent.openrouter_key_input,
            _agent_openrouter_key_sub: agent.openrouter_key_sub,
            agent_connection_status: None,
            acp_registry_filter_input: agent.acp_registry_filter_input,
            _acp_filter_sub: agent.acp_filter_sub,
            lsp_registry: ext.lsp_registry,
            installed_lsp_names: ext.installed_lsp_names,
            installed_lsp_versions: ext.installed_lsp_versions,
            lsp_filter_input: ext.lsp_filter_input,
            lsp_filter: String::new(),
            _lsp_filter_sub: ext.lsp_filter_sub,
            lsp_only_installed: None,
            lsp_registry_status: None,
            lsp_refreshing: false,
            installing_lsp_names: BTreeSet::new(),
            lsp_install_progress: HashMap::new(),
            lsp_recent_reactions: HashMap::new(),
            lsp_anim_task: None,
            prompted_lsp_suggestions: BTreeSet::new(),
            engine_catalog: ext.engine_catalog,
            engine_resolved_cache: ext.engine_resolved_cache,
            engine_installed_versions_cache: ext.engine_installed_versions_cache,
            engine_filter_input: ext.engine_filter_input,
            engine_filter: String::new(),
            _engine_filter_sub: ext.engine_filter_sub,
            engine_only_installed: None,
            engine_refreshing: false,
            engine_installing: BTreeSet::new(),
            engine_install_progress: HashMap::new(),
            engine_status: None,
            active_engine_binaries: rt.active_engine_binaries,
            active_workspace_root: rt.active_workspace_root,
            icon_theme_registry: ext.icon_theme_registry,
            installed_icon_theme_ids: ext.installed_icon_theme_ids,
            installed_icon_variants: ext.installed_icon_variants,
            active_icon_theme: ext.active_icon_theme,
            icon_theme_filter_input: ext.icon_theme_filter_input,
            icon_theme_filter: String::new(),
            _icon_theme_filter_sub: ext.icon_theme_filter_sub,
            icon_theme_only_installed: None,
            icon_theme_refreshing: false,
            installing_icon_theme_ids: BTreeSet::new(),
            icon_theme_recent_reactions: HashMap::new(),
            icon_theme_status: None,
            pending_icon_theme_preview: None,
            pending_icon_theme_locked: false,
            theme_registry: ext.theme_registry,
            installed_theme_ids: ext.installed_theme_ids,
            theme_filter_input: ext.theme_filter_input,
            theme_filter: String::new(),
            _theme_filter_sub: ext.theme_filter_sub,
            theme_only_installed: None,
            theme_refreshing: false,
            installing_theme_ids: BTreeSet::new(),
            theme_registry_status: None,
            design_catalog: ext.design_catalog,
            design_refreshing: false,
            design_filter_input: ext.design_filter_input,
            _design_filter_sub: ext.design_filter_sub,
            font_catalog: ext.font_catalog,
            installed_font_ids: ext.installed_font_ids,
            installing_font_ids: BTreeSet::new(),
            font_catalog_filter_input: ext.font_catalog_filter_input,
            font_catalog_filter: String::new(),
            _font_catalog_filter_sub: ext.font_catalog_filter_sub,
            font_category_filter: None,
            font_only_installed: None,
            font_catalog_refreshing: false,
            font_catalog_status: None,
            selected_preview_font_id: None,
            preview_loaded_font_ids: std::collections::HashSet::new(),
            preview_loading_font_id: None,
            preview_zoom_pct: 100,
            markdown_engine_preview: false,
            preview_zoom_input: ui.preview_zoom_input,
            _preview_zoom_sub: ui.preview_zoom_sub,
            syncing_preview_zoom: false,
            edit_prediction_suggestion: None,
            edit_prediction_loading: false,
            edit_prediction_generation: 0,
            edit_prediction_task: None,
            edit_prediction_discovered_models: Vec::new(),
            lsp_clients: HashMap::new(),
            lsp_event_tx,
            lsp_event_rx,
            lsp_diagnostics: HashMap::new(),
            lsp_doc_versions: HashMap::new(),
            appearance_sub: AppearanceSubSection::Theme,
            theme_mode_filter: None,
            pending_theme_preview: None,
            pending_theme_locked: false,
            acp_mcp_name_input: agent.acp_mcp_name_input,
            acp_mcp_target_input: agent.acp_mcp_target_input,
            custom_cli_name_input: agent.custom_cli_name_input,
            custom_cli_cmd_input: agent.custom_cli_cmd_input,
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
            migration_menu_open: false,
            trust_banner_dismissed: false,
            workspace_trust_modal_open: false,
            trusted_workspaces: folio_agent::infrastructure::trust::TrustedWorkspaceStore::load_default(),
            external_agent_snapshot: None,
            skills_drawer_open: false,
            skills_settings_tab: crate::agent::state::SkillsSettingsTab::default(),
            skills_sh_query_input: agent.skills_sh_query_input,
            _skills_sh_filter_sub: agent.skills_sh_filter_sub,
            skills_sh_filter: String::new(),
            skills_sh_results: Vec::new(),
            skills_sh_descriptions: folio_agent::infrastructure::skills::load_cached_descriptions(),
            expanded_skill_id: None,
            expanded_skill_bodies: HashMap::new(),
            skills_sh_searching: false,
            skills_sh_installing: BTreeSet::new(),
            skills_install_progress: HashMap::new(),
            skills_sh_status: None,
            adapt_prompt_locale: folio_agent::application::guardrails::PromptLocale::default(),
            pdf_color_hex_input: ui.pdf_color_hex_input,
            _pdf_color_hex_sub: ui.pdf_color_hex_sub,
            syncing_color_hex: false,
            font_picker_target: None,
            font_picker_anchor: None,
            preview_image_path: None,
            font_filter_input: ui.font_filter_input,
            font_filter_query: String::new(),
            _font_filter_sub: ui.font_filter_sub,
            palette_open: false,
            app_menu_open: false,
            project_switcher_open: false,
            settings_open: false,
            editor_workspace_mode: false,
            home_section: crate::shell::HomeSection::Compose,
            home_agent_picker_open: false,
            home_project_picker_open: false,
            home_branch_picker_open: false,
            home_selected_project: None,
            home_project_branches: Vec::new(),
            home_whats_new_open: false,
            onboarding_open: !config.general.onboarding_completed,
            onboarding_splash: !config.general.onboarding_completed,
            onboarding_splash_progress: 0.0,
            onboarding_step: 0,
            branch_switcher_open: false,
            branch_input: ui.branch_input,
            branch_query: String::new(),
            branches: Vec::new(),
            settings_category: SettingsCategory::General,
            config,
            palette_input: ui.palette_input,
            palette_query: String::new(),
            locale,
            english_catalog: locales::english(),
            active_catalog: locale.catalog(),
            workspace: None,
            workspace_watcher: None,
            watcher_task: None,
            pending_editor_reloads: BTreeSet::new(),
            file_tree: FileTree::default(),
            explorer_tree: ui.explorer_tree,
            _explorer_tree_sub: ui.explorer_tree_sub,
            expanded_dirs: BTreeSet::new(),
            explorer_context_menu: None,
            explorer_prompt: None,
            explorer_input: ui.explorer_input,
            _explorer_input_sub: ui.explorer_input_sub,
            git_branch: None,
            blame_cache: HashMap::new(),
            blame_target: None,
            active_blame: None,
            blame_debounce_task: None,
            git_refreshing: false,
            git_status: None,
            git_tab: GitSidebarTab::Changes,
            commit_graph: Vec::new(),
            git_graph_open: false,
            uncommitted_view_open: false,
            git_tree_view: true,
            git_collapsed_dirs: BTreeSet::new(),
            git_can_uncommit: false,
            git_chart_kind: crate::vcs::GitChartKind::All,
            git_charts_open: false,
            repo_insights: None,
            insights_loading: false,
            selected_commit: None,
            selected_commit_file: None,
            commit_files_collapsed: false,
            commit_diff_status: CommitDiffStatus::Ready,
            commit_load_generation: 0,
            pending_large_patch: None,
            avatar_cache: HashMap::new(),
            avatar_lru: VecDeque::new(),
            markdown_image_cache: HashMap::new(),
            markdown_image_lru: VecDeque::new(),
            markdown_remote_images: Arc::new(HashMap::new()),
            typst_block_cache: Arc::new(HashMap::new()),
            typst_block_lru: VecDeque::new(),
            preview_pdf_scroll: UniformListScrollHandle::new(),
            preview_pdf_cache: Arc::new(HashMap::new()),
            preview_pdf_lru: VecDeque::new(),
            preview_pdf_in_flight: std::collections::HashSet::new(),
            preview_pdf_failed: std::collections::HashSet::new(),
            preview_pdf_last_span: 0,
            preview_compile_generation: HashMap::new(),
            preview_compile_tasks: HashMap::new(),
            preview_debounce_task: None,
            autosave_task: None,
            was_window_active: true,
            active_diff: None,
            diff_state: cx.new(|cx| DiffState::new(Vec::new(), cx)),
            commit_input: ui.commit_input,
            search_input: ui.search_input,
            search_query: String::new(),
            search_results: Vec::new(),
            pane_tree: PaneTree::new(),
            pane_editors: HashMap::new(),
            pane_preview_scrolls: HashMap::new(),
            doc_previews: HashMap::new(),
            drag_split_target: None,
            syncing_editor: false,
            preview: PreviewContent::Empty,
            preview_scroll: ScrollHandle::new(),
            last_editor_scroll_ratio: 0.0,
            last_preview_scroll_ratio: 0.0,
            ignore_editor_sync_until: None,
            ignore_preview_sync_until: None,
            diagnostics: Vec::new(),
            status_error: None,
            _tokio_runtime: rt.tokio_runtime,
            runtime_handle: rt.runtime_handle,
            _palette_sub: ui.palette_sub,
            _branch_sub: ui.branch_sub,
            _search_sub: ui.search_sub,
        }
    }
}

fn init_appearance(
    config: &FolioConfig,
    window: &mut Window,
    cx: &mut Context<FolioShell>,
) -> (UiLocale, ThemeMode) {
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
    (locale, theme_mode)
}
