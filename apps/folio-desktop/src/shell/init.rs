//! Minimalist, theme-aware desktop App Shell with workspace explorer, editor, and live preview.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use folio_authoring::engines::generic_cli::{
    CliEngineDescriptor, CliInputMode, CliOutputKind, GenericCliEngine,
};
use folio_authoring::runtime::{EngineRegistry, spawn_runtime};
use folio_authoring::workspace::{ProjectArchitecture, TemplateRegistry};
use folio_extensions::infrastructure::engine_registry::{
    EngineInputMode, EngineOutputKind, load_cached_engine_catalog, resolve_active_engine,
};
use folio_kernel::DocumentFormat;
use folio_extensions::infrastructure::icon_theme_registry::{
    discover_installed_icon_theme_ids, list_installed_icon_theme_variants,
    load_cached_icon_theme_registry, load_installed_icon_theme,
};
use folio_extensions::infrastructure::lsp_registry::{
    discover_installed_lsp_names, discover_installed_lsp_versions, load_cached_lsp_registry,
};
use folio_intelligence::analyzer::default_analyzer;
use folio_settings::config::{
    FolioConfig, LocalePreference, ThemePreference,
};
use folio_settings::i18n::locales::{self};
use gpui_kit::component::diff::DiffState;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{
    AppContext as _, Context, Focusable as _, KeystrokeEvent, ScrollHandle, Window, px,
};

use crate::agent::AgentSettingsTab;
use crate::agent::panel::AgentPanelState;
use crate::agent::state::{extract_at_mention_query, extract_slash_query};
use crate::authoring::file_tree::FileTree;
use crate::authoring::pane_tree::PaneTree;
use crate::authoring::pdf_studio::{PdfColorTarget, PdfStudioState};
use crate::authoring::preview::PreviewContent;
use crate::vcs::{CommitDiffStatus, GitSidebarTab};


use crate::extensions::themes::{apply_named_or_mode_theme, init_theme_registry};
use crate::shell::settings::views::{AppearanceSubSection, SettingsCategory};
use super::{FolioShell, SidebarMode, settings::UiLocale};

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
        let search_sub =
            cx.subscribe_in(&search_input, window, |this, input, event: &InputEvent, win, cx| {
                match event {
                    InputEvent::Change => {
                        this.search_query = input.read(cx).value().to_string();
                        this.run_project_search();
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => {
                        if let Some(first) = this.search_results.first().cloned() {
                            this.open_document_path(&first.relative_path, win, cx);
                        }
                    }
                    _ => {}
                }
            });
        let explorer_input = cx.new(|cx| InputState::new(window, cx));
        let explorer_input_sub =
            cx.subscribe_in(&explorer_input, window, |this, _, event: &InputEvent, win, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.confirm_explorer_prompt(win, cx);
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
            if event.keystroke.key.eq_ignore_ascii_case("escape") {
                if this.preview_image_path.is_some() {
                    this.preview_image_path = None;
                    cx.notify();
                    return;
                }
                if this.workspace_trust_modal_open {
                    this.close_workspace_trust_modal(cx);
                    return;
                }
                if this.font_picker_target.is_some() {
                    this.font_picker_target = None;
                    cx.notify();
                    return;
                }
                if this.explorer_context_menu.is_some() {
                    this.explorer_context_menu = None;
                    cx.notify();
                    return;
                }
                if this.explorer_prompt.is_some() {
                    this.cancel_explorer_prompt(cx);
                    return;
                }
                if this.search_input.read(cx).focus_handle(cx).is_focused(window) {
                    if this.search_query.is_empty() {
                        this.sidebar_open = false;
                    } else {
                        this.search_query.clear();
                        this.search_results.clear();
                        this.search_input.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                    cx.notify();
                    return;
                }
            }
            if event.keystroke.key.eq_ignore_ascii_case("enter")
                && (event.keystroke.modifiers.control || event.keystroke.modifiers.platform)
                && this.commit_input.read(cx).focus_handle(cx).is_focused(window)
            {
                this.commit_git_changes(&gpui_kit::gpui::ClickEvent::default(), window, cx);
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
        let skills_sh_query_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Filter skills or search skills.sh…"));
        let skills_sh_filter_sub = cx.subscribe(
            &skills_sh_query_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.skills_sh_filter = input.read(cx).value().to_string();
                    cx.notify();
                }
            },
        );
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
        let installed_lsp_versions = discover_installed_lsp_versions();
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
        let theme_registry =
            folio_extensions::infrastructure::theme_registry::load_cached_theme_registry();
        let design_catalog =
            folio_extensions::infrastructure::design_registry::load_cached_design_catalog();
        let design_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search Folio Designs…"));
        let design_filter_sub =
            cx.subscribe(&design_filter_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.pdf_studio.design_filter = input.read(cx).value().to_string();
                    cx.notify();
                }
            });
        let preview_zoom_input =
            cx.new(|cx| InputState::new(window, cx).default_value("100"));
        let preview_zoom_sub = cx.subscribe_in(
            &preview_zoom_input,
            window,
            |this, input, event: &InputEvent, window, cx| {
                if this.syncing_preview_zoom {
                    return;
                }
                match event {
                    InputEvent::Change | InputEvent::PressEnter { .. } => {
                        let raw = input.read(cx).value();
                        let trimmed = raw.trim().trim_end_matches('%').trim();
                        if let Ok(val) = trimmed.parse::<u16>()
                            && (matches!(event, InputEvent::PressEnter { .. })
                                || (25..=250).contains(&val))
                        {
                            this.preview_zoom_pct = val.clamp(25, 250);
                            cx.notify();
                        }
                    }
                    InputEvent::Blur => {
                        this.syncing_preview_zoom = true;
                        let pct = this.preview_zoom_pct.to_string();
                        input.update(cx, |state, cx| state.set_value(pct, window, cx));
                        this.syncing_preview_zoom = false;
                    }
                    InputEvent::Focus => {}
                }
            },
        );
        let installed_theme_ids =
            folio_extensions::infrastructure::theme_registry::discover_installed_theme_ids(
                &crate::extensions::themes::user_themes_dir(),
            );
        let theme_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search Zed themes…"));
        let theme_filter_sub =
            cx.subscribe(&theme_filter_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.theme_filter = input.read(cx).value().to_string();
                    cx.notify();
                }
            });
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

        let engine_catalog = load_cached_engine_catalog();
        let mut engine_resolved_cache = HashMap::new();
        let mut engine_installed_versions_cache = HashMap::new();
        for pkg in &engine_catalog {
            let cfg = config.engines.get(&pkg.id);
            let resolved = resolve_active_engine(
                &pkg.id,
                cfg.and_then(|c| c.active_version.as_deref()),
                cfg.and_then(|c| c.custom_binary.as_deref()),
            );
            let versions = folio_extensions::infrastructure::engine_registry::list_installed_engine_versions(&pkg.id);
            engine_resolved_cache.insert(pkg.id.clone(), resolved);
            engine_installed_versions_cache.insert(pkg.id.clone(), versions);
        }
        let engine_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search document engines…"));
        let engine_filter_sub =
            cx.subscribe(&engine_filter_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.engine_filter = input.read(cx).value().to_string();
                    cx.notify();
                }
            });
        let mut active_engine_binaries: HashMap<String, Arc<RwLock<Option<PathBuf>>>> =
            HashMap::new();
        let active_workspace_root = Arc::new(RwLock::new(None));

        let mut engines = EngineRegistry::new();
        for pkg in &engine_catalog {
            let cfg = config.engines.get(&pkg.id);
            let initial_bin = resolve_active_engine(
                &pkg.id,
                cfg.and_then(|c| c.active_version.as_deref()),
                cfg.and_then(|c| c.custom_binary.as_deref()),
            )
            .map(|r| r.binary_path);
            let bin_slot = Arc::new(RwLock::new(initial_bin));
            active_engine_binaries.insert(pkg.id.clone(), Arc::clone(&bin_slot));

            let formats = match pkg.id.as_str() {
                "typst" => vec![DocumentFormat::TYPST],
                "tectonic" => vec![DocumentFormat::LATEX],
                other => vec![DocumentFormat::new(other.to_owned())],
            };
            let descriptor = CliEngineDescriptor {
                id: pkg.id.clone(),
                formats,
                extensions: pkg.extensions.clone(),
                input_mode: match pkg.invocation.input_mode {
                    EngineInputMode::Stdin => CliInputMode::Stdin,
                    EngineInputMode::TempFile => CliInputMode::TempFile,
                },
                output_kind: match pkg.invocation.output_kind {
                    EngineOutputKind::SvgPages => CliOutputKind::SvgPages,
                    EngineOutputKind::Pdf => CliOutputKind::Pdf,
                    EngineOutputKind::Html => CliOutputKind::Html,
                },
                preview_args: pkg.invocation.preview_args.clone(),
                export_pdf_args: pkg.invocation.export_pdf_args.clone(),
            };
            engines = engines.with_engine(GenericCliEngine::from_shared(
                descriptor,
                bin_slot,
                Arc::clone(&active_workspace_root),
            ));
        }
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
        let explorer_tree = cx.new(|cx| gpui_kit::component::tree::TreeState::new(cx));
        let explorer_tree_sub = cx.subscribe(
            &explorer_tree,
            |this: &mut Self, _, ev: &gpui_kit::component::tree::TreeEvent, cx| {
                match ev {
                    gpui_kit::component::tree::TreeEvent::Expanded(id) => {
                        if let Some(rel) = id.as_ref().strip_prefix("dir:") {
                            this.expanded_dirs.insert(PathBuf::from(rel));
                        }
                    }
                    gpui_kit::component::tree::TreeEvent::Collapsed(id) => {
                        if let Some(rel) = id.as_ref().strip_prefix("dir:") {
                            this.expanded_dirs.remove(std::path::Path::new(rel));
                        }
                    }
                }
                cx.notify();
            },
        );
        let mut shell = Self {
            sidebar_open: true,
            sidebar_mode: SidebarMode::Explorer,
            preview_open: config.preview.open_by_default,
            diagnostics_open: false,
            new_project_open: false,
            template_registry: TemplateRegistry::with_defaults(),
            new_project_name_input,
            new_project_parent_dir,
            new_project_template_id: "typst".to_owned(),
            new_project_architecture: ProjectArchitecture::Native,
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
                st.design_catalog.clone_from(&design_catalog);
                st
            },
            agent_panel: AgentPanelState::default(),
            agent_scroller: cx.new(|cx| {
                gpui_kit::component::message_scroller::MessageScrollerState::new(0, cx)
            }),
            agent_scroller_sync: (String::new(), 0, 0),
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
            installed_lsp_versions,
            lsp_filter_input,
            lsp_filter: String::new(),
            _lsp_filter_sub: lsp_filter_sub,
            lsp_only_installed: None,
            lsp_registry_status: None,
            lsp_refreshing: false,
            installing_lsp_names: BTreeSet::new(),
            lsp_recent_reactions: HashMap::new(),
            lsp_anim_task: None,
            engine_catalog,
            engine_resolved_cache,
            engine_installed_versions_cache,
            engine_filter_input,
            engine_filter: String::new(),
            _engine_filter_sub: engine_filter_sub,
            engine_only_installed: None,
            engine_refreshing: false,
            engine_installing: BTreeSet::new(),
            engine_install_progress: HashMap::new(),
            engine_status: None,
            active_engine_binaries,
            active_workspace_root,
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
            theme_registry,
            installed_theme_ids,
            theme_filter_input,
            theme_filter: String::new(),
            _theme_filter_sub: theme_filter_sub,
            theme_only_installed: None,
            theme_refreshing: false,
            installing_theme_ids: BTreeSet::new(),
            theme_registry_status: None,
            design_catalog,
            design_refreshing: false,
            design_filter_input,
            _design_filter_sub: design_filter_sub,
            preview_zoom_pct: 100,
            preview_zoom_input,
            _preview_zoom_sub: preview_zoom_sub,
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
            migration_menu_open: false,
            trust_banner_dismissed: false,
            workspace_trust_modal_open: false,
            trusted_workspaces: folio_agent::infrastructure::trust::TrustedWorkspaceStore::load_default(),
            external_agent_snapshot: None,
            skills_drawer_open: false,
            skills_settings_tab: crate::agent::state::SkillsSettingsTab::default(),
            skills_sh_query_input,
            _skills_sh_filter_sub: skills_sh_filter_sub,
            skills_sh_filter: String::new(),
            skills_sh_results: Vec::new(),
            skills_sh_descriptions:
                folio_agent::infrastructure::skills::load_cached_descriptions(),
            expanded_skill_id: None,
            expanded_skill_bodies: HashMap::new(),
            skills_sh_searching: false,
            skills_sh_installing: BTreeSet::new(),
            skills_sh_status: None,
            adapt_prompt_locale: folio_agent::application::guardrails::PromptLocale::default(),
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
            settings_open: false,
            onboarding_open: !config.general.onboarding_completed,
            onboarding_step: 0,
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
            explorer_tree,
            _explorer_tree_sub: explorer_tree_sub,
            expanded_dirs: BTreeSet::new(),
            explorer_context_menu: None,
            explorer_prompt: None,
            explorer_input,
            _explorer_input_sub: explorer_input_sub,
            git_branch: None,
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
            avatar_lru: std::collections::VecDeque::new(),
            markdown_image_cache: HashMap::new(),
            markdown_image_lru: std::collections::VecDeque::new(),
            markdown_remote_images: Arc::new(HashMap::new()),
            typst_block_cache: Arc::new(HashMap::new()),
            typst_block_lru: std::collections::VecDeque::new(),
            preview_pdf_scroll: gpui_kit::gpui::UniformListScrollHandle::new(),
            preview_pdf_cache: Arc::new(HashMap::new()),
            preview_pdf_lru: std::collections::VecDeque::new(),
            preview_pdf_in_flight: std::collections::HashSet::new(),
            preview_pdf_failed: std::collections::HashSet::new(),
            preview_pdf_last_span: 0,
            preview_compile_generation: HashMap::new(),
            preview_compile_tasks: HashMap::new(),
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
        };
        Self::refresh_acp_registry(cx);
        shell.refresh_external_agents(cx);
        Self::refresh_remote_skills_catalog(cx);
        cx.spawn(async move |this, cx| {
            loop {
                let preview_active = this
                    .read_with(cx, |shell, _| {
                        shell.preview_open
                            && shell.config.preview.sync_scroll
                            && !shell.settings_open
                            && !shell.pdf_studio.open
                            && !shell.new_project_open
                            && !shell.onboarding_open
                    })
                    .unwrap_or(false);
                let interval_ms = if preview_active { 60 } else { 250 };
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(interval_ms))
                    .await;
                if preview_active {
                    let alive = this.update(cx, |shell, cx| {
                        shell.sync_preview_scroll(cx);
                    });
                    if alive.is_err() {
                        break;
                    }
                } else if this.upgrade().is_none() {
                    break;
                }
            }
        })
        .detach();
        shell
    }

}
