//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;

use crate::icons::{FolioIcon, acp_agent_icon_element};
use folio_agent::acp_registry::{
    AcpAuthMethod, AcpConfigOption, AcpModeInfo, AcpModelInfo, AcpPlanEntry, AcpQuotaSnapshot,
    AcpRegistryAgent, AcpServerCapabilities, AcpSessionSummary, AcpSlashCommand, AcpTierInfo,
    format_reset_countdown,
};
use folio_agent::provider::AgentProviderKind;
use folio_agent::skills::AgentSkill;
use folio_agent::threads::{
    ExternalAgentSpec, ThreadKind, ThreadStore, format_relative_age, now_epoch_secs,
};
use folio_agent::tools::{AgentMode, CheckpointSnapshot};
use gpui_kit::StyledImage as _;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};

/// A single item inside an agent conversation thread.
#[derive(Debug, Clone)]
pub enum AgentChatEntry {
    /// Prompt submitted by the user (with optional attached `@file` chips).
    User {
        /// Prompt text.
        text: String,
        /// Workspace-relative attached file paths.
        files: Vec<PathBuf>,
    },
    /// Assistant prose response.
    Assistant(String),
    /// Collapsible thinking / reasoning block.
    Thought {
        /// Accumulated reasoning text.
        text: String,
        /// Whether the reasoning block is collapsed.
        collapsed: bool,
    },
    /// Executed or in-progress tool call card.
    ToolCall {
        /// Unique call identifier.
        id: String,
        /// Tool name (e.g. `read_file`, `edit_file`, `compile_typst`).
        name: String,
        /// Compact summary of tool arguments.
        summary: String,
        /// `None` while running, `Some(true)` on success, `Some(false)` on error.
        ok: Option<bool>,
        /// Output or error preview.
        output: String,
        /// Whether the output drawer is expanded.
        expanded: bool,
        /// Optional `(relative_path, before, after)` diff for clickable diff review.
        diff: Option<(PathBuf, String, String)>,
    },
    /// Error banner for failed requests or missing API keys.
    Error(String),
}

/// An independent agent conversation or terminal thread.
#[derive(Debug, Clone)]
pub struct AgentThread {
    /// Unique thread identifier.
    pub id: String,
    /// Workspace root this thread belongs to.
    pub workspace_root: PathBuf,
    /// Human-readable thread title.
    pub title: String,
    /// Execution backend (`FolioAgent`, `Terminal`, or `ExternalAgent`).
    pub kind: ThreadKind,
    /// Ordered entries in this thread.
    pub entries: Vec<AgentChatEntry>,
    /// Pre-turn file checkpoint for one-click restore.
    pub checkpoint: Option<CheckpointSnapshot>,
    /// Cumulative prompt/input tokens used in this thread.
    pub input_tokens: u64,
    /// Cumulative completion/output tokens used in this thread.
    pub output_tokens: u64,
    /// Pending ACP authentication prompt `(agent_name, auth_methods)`.
    pub acp_auth_prompt: Option<(String, Vec<AcpAuthMethod>)>,
    /// Whether an ACP session handshake is currently in flight.
    pub acp_connecting: bool,
    /// Available models advertised by the ACP server's `session/new`.
    pub acp_models: Vec<AcpModelInfo>,
    /// Active ACP model ID.
    pub acp_current_model: Option<String>,
    /// Available execution modes advertised by the ACP server's `session/new`.
    pub acp_modes: Vec<AcpModeInfo>,
    /// Active ACP mode ID.
    pub acp_current_mode: Option<String>,
    /// Slash commands advertised by the ACP server (`available_commands_update`).
    pub acp_commands: Vec<AcpSlashCommand>,
    /// Expanded `Thought`/`ToolCall` work-group start indices.
    pub expanded_work_groups: BTreeSet<usize>,
    /// Duration in seconds of the most recent completed work turn.
    pub last_worked_secs: Option<u64>,
    /// Dynamic session config options (`model`, `thought_level`, `mode`) from `session/new`.
    pub acp_config_options: Vec<AcpConfigOption>,
    /// Active ACP server session ID (used for `session/resume`, `session/load`, `session/fork`).
    pub acp_session_id: Option<String>,
    /// Plan tier metadata advertised by `_meta.antigravity.tier`.
    pub acp_tier: Option<AcpTierInfo>,
    /// Server capabilities advertised by `initialize`.
    pub acp_capabilities: AcpServerCapabilities,
    /// Live execution plan / task checklist from `sessionUpdate: "plan"`.
    pub acp_plan: Vec<AcpPlanEntry>,
    /// Whether the live plan checklist card is expanded.
    pub plan_expanded: bool,
}

impl AgentThread {
    /// Creates a fresh empty thread.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self::with_kind(PathBuf::new(), title, ThreadKind::FolioAgent)
    }

    /// Creates a fresh thread bound to `workspace_root` and `kind`.
    #[must_use]
    pub fn with_kind(workspace_root: PathBuf, title: impl Into<String>, kind: ThreadKind) -> Self {
        Self {
            id: format!("thread-{}", now_epoch_secs()),
            workspace_root,
            title: title.into(),
            kind,
            entries: Vec::new(),
            checkpoint: None,
            input_tokens: 0,
            output_tokens: 0,
            acp_auth_prompt: None,
            acp_connecting: false,
            acp_models: Vec::new(),
            acp_current_model: None,
            acp_modes: Vec::new(),
            acp_current_mode: None,
            acp_commands: Vec::new(),
            expanded_work_groups: BTreeSet::new(),
            last_worked_secs: None,
            acp_config_options: Vec::new(),
            acp_session_id: None,
            acp_tier: None,
            acp_capabilities: AcpServerCapabilities::default(),
            acp_plan: Vec::new(),
            plan_expanded: true,
        }
    }
}

/// Retained state for the Agent Panel inside `FolioShell`.
#[expect(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub struct AgentPanelState {
    /// Whether the right-docked Agent Panel is visible.
    pub open: bool,
    /// Whether the Threads drawer is expanded.
    pub threads_open: bool,
    /// Whether the `+` New Thread menu popover is open.
    pub new_thread_menu_open: bool,
    /// Whether the header gear `⚙` dropdown menu is open.
    pub settings_menu_open: bool,
    /// Persistent workspace-grouped thread store.
    pub thread_store: ThreadStore,
    /// Discovered external CLI/ACP agents.
    pub external_agents: Vec<ExternalAgentSpec>,
    /// Cached ACP Registry catalog.
    pub acp_registry: Vec<AcpRegistryAgent>,
    /// IDs of ACP Registry agents currently installed (Folio or Zed cache).
    pub installed_acp_ids: BTreeSet<String>,
    /// All conversation threads in the current session.
    pub threads: Vec<AgentThread>,
    /// Active thread index into `threads`.
    pub active_thread: usize,
    /// Discovered workspace & built-in skills.
    pub skills: Vec<AgentSkill>,
    /// Optional active skill name applied to the next turn.
    pub active_skill: Option<String>,
    /// Files attached via `@file` mentions for the next prompt.
    pub attached_files: Vec<PathBuf>,
    /// Active `@mention` filter query when typing `@...`.
    pub mention_query: Option<String>,
    /// Currently highlighted index in the `@mention` popover.
    pub mention_selected_idx: usize,
    /// Active `/` slash command filter query when typing `/...`.
    pub slash_query: Option<String>,
    /// Currently highlighted index in the `/` slash command popover.
    pub slash_selected_idx: usize,
    /// Pending shell command permission `(call_id, command)`.
    pub pending_permission: Option<(String, String)>,
    /// Active permission mode (`Write` vs read-only `Ask`).
    pub mode: AgentMode,
    /// Active provider/model picker popover is open.
    pub model_picker_open: bool,
    /// Active ACP execution mode picker popover (`Default`, `Plan`, etc.) is open.
    pub mode_picker_open: bool,
    /// ACP model ID currently hovered in the model picker (opens `Thinking effort` submenu).
    pub hovered_acp_model_id: Option<String>,
    /// Whether `View Usage` is currently hovered in the model picker (opens `Usage` submenu).
    pub hovered_usage: bool,
    /// Cached account quota snapshot fetched from `antigravity usage --json`.
    pub acp_quota: Option<AcpQuotaSnapshot>,
    /// Whether `antigravity usage --json` is currently loading.
    pub acp_quota_loading: bool,
    /// Remote ACP sessions returned by `session/list`.
    pub acp_remote_sessions: Vec<AcpSessionSummary>,
    /// Models discovered from the active provider (e.g. Ollama local tags).
    pub discovered_models: Vec<String>,
    /// Whether `@diagnostics` is attached to the next prompt.
    pub attach_diagnostics: bool,
    /// Whether `@selection` is attached to the next prompt.
    pub attach_selection: bool,
    /// Whether `@git` diff is attached to the next prompt.
    pub attach_git: bool,
    /// `true` while a background turn is executing.
    pub running: bool,
    /// Animation tick incremented while `running` is true.
    pub pulse_tick: u64,
    /// Unix epoch seconds when the active turn started.
    pub turn_started_epoch: Option<u64>,
    /// Whether voice audio recording is currently active.
    pub voice_recording: bool,
    /// Unix epoch seconds when voice recording started.
    pub voice_started_epoch: Option<u64>,
    /// Path of the attached voice note currently playing (`None` when stopped).
    pub playing_audio_path: Option<PathBuf>,
    /// Animation tick incremented while recording or playing voice audio.
    pub voice_anim_tick: u64,
    /// Smoothed real-time RMS waveform levels (`0.0..=1.0`) for the 7 minimalist bars.
    pub voice_levels: [f32; 7],
    /// Available native microphone input devices.
    pub voice_input_devices: Vec<String>,
    /// Currently selected microphone input device name (`None` = system default).
    pub selected_voice_device: Option<String>,
}

impl Default for AgentPanelState {
    fn default() -> Self {
        Self {
            open: false,
            threads_open: false,
            new_thread_menu_open: false,
            settings_menu_open: false,
            thread_store: ThreadStore::load_default(),
            external_agents: Vec::new(),
            acp_registry: Vec::new(),
            installed_acp_ids: BTreeSet::new(),
            threads: vec![AgentThread::new("New thread")],
            active_thread: 0,
            skills: Vec::new(),
            active_skill: None,
            attached_files: Vec::new(),
            mention_query: None,
            mention_selected_idx: 0,
            slash_query: None,
            slash_selected_idx: 0,
            pending_permission: None,
            mode: AgentMode::Write,
            model_picker_open: false,
            mode_picker_open: false,
            hovered_acp_model_id: None,
            hovered_usage: false,
            acp_quota: None,
            acp_quota_loading: false,
            acp_remote_sessions: Vec::new(),
            discovered_models: Vec::new(),
            attach_diagnostics: false,
            attach_selection: false,
            attach_git: false,
            running: false,
            pulse_tick: 0,
            turn_started_epoch: None,
            voice_recording: false,
            voice_started_epoch: None,
            playing_audio_path: None,
            voice_anim_tick: 0,
            voice_levels: [0.15; 7],
            voice_input_devices: Vec::new(),
            selected_voice_device: None,
        }
    }
}

impl AgentPanelState {
    /// Returns the active thread mutably.
    pub fn current_thread_mut(&mut self) -> &mut AgentThread {
        if self.threads.is_empty() {
            self.threads.push(AgentThread::new("New thread"));
            self.active_thread = 0;
        }
        let idx = self.active_thread.min(self.threads.len() - 1);
        &mut self.threads[idx]
    }

    /// Returns the active thread immutably.
    #[must_use]
    pub fn current_thread(&self) -> Option<&AgentThread> {
        self.threads.get(self.active_thread)
    }
}

/// Localized labels passed to [`render_agent_panel`].
pub struct AgentPanelLabels {
    /// Panel title.
    pub title: SharedString,
    /// Send button label.
    pub send: SharedString,
    /// Restore checkpoint button label.
    pub restore_checkpoint: SharedString,
    /// Active provider/model display label.
    pub model_badge: SharedString,
}

/// Typed click callback for Agent Panel actions.
pub type AgentClickCb = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
/// Typed key-down callback for the Agent Panel composer.
pub type AgentKeyDownCb = Box<dyn Fn(&gpui_kit::KeyDownEvent, &mut Window, &mut App) + 'static>;
/// Typed index/path callback for Agent Panel actions.
pub type AgentArgCb<T> = Box<dyn Fn(T, &mut Window, &mut App) + 'static>;
/// Typed provider+model selection callback.
pub type AgentModelSelectCb =
    Box<dyn Fn(AgentProviderKind, String, &mut Window, &mut App) + 'static>;
/// Typed diff-open callback for tool call cards.
pub type AgentDiffCb = Box<dyn Fn(PathBuf, String, String, &mut Window, &mut App) + 'static>;
/// Typed ACP config option callback `(config_id, value)`.
pub type AgentConfigOptionCb = Box<dyn Fn(String, String, &mut Window, &mut App) + 'static>;

/// Callbacks wired from `FolioShell` into [`render_agent_panel`].
pub struct AgentPanelCallbacks {
    /// Close panel.
    pub close: AgentClickCb,
    /// Open `Settings → Agent` to configure API keys and custom agents.
    pub open_settings: AgentClickCb,
    /// Toggle threads drawer.
    pub toggle_threads: AgentClickCb,
    /// Toggle the `+` New Thread menu popover.
    pub toggle_new_menu: AgentClickCb,
    /// Start a new thread of a given [`ThreadKind`].
    pub start_thread_kind: AgentArgCb<ThreadKind>,
    /// Create a new thread scoped to a specific workspace path from the threads sidebar.
    pub new_thread_in_workspace: AgentArgCb<PathBuf>,
    /// Select a persisted thread by its ID.
    pub select_persisted_thread: AgentArgCb<String>,
    /// Send the current prompt (or stop if running).
    pub send_or_stop: AgentClickCb,
    /// Restore the active thread's checkpoint.
    pub restore_checkpoint: AgentClickCb,
    /// Respond to a pending `run_command` permission request.
    pub respond_permission: AgentArgCb<bool>,
    /// Toggle or cycle the active skill.
    pub toggle_skill: AgentArgCb<String>,
    /// Attach a file from the `@mention` picker.
    pub attach_file: AgentArgCb<PathBuf>,
    /// Remove an attached file chip by index.
    pub remove_attached_file: AgentArgCb<usize>,
    /// Toggle between `Write` and read-only `Ask` modes.
    pub toggle_mode: AgentClickCb,
    /// Toggle the inline provider/model picker popover.
    pub toggle_model_picker: AgentClickCb,
    /// Switch active provider and model `(provider, model)`.
    pub select_provider_model: AgentModelSelectCb,
    /// Toggle `@diagnostics` context attachment.
    pub toggle_diagnostics_ctx: AgentClickCb,
    /// Toggle `@selection` context attachment.
    pub toggle_selection_ctx: AgentClickCb,
    /// Open a diff review pane for a `write_file` / `edit_file` tool card.
    pub open_tool_diff: AgentDiffCb,
    /// Compact long conversation history into a summary.
    pub compact_thread: AgentClickCb,
    /// Authenticate an external ACP agent using the selected `methodId`.
    pub authenticate_acp: AgentArgCb<String>,
    /// Open a real PTY terminal for manual CLI login (`Log in from the terminal`).
    pub login_acp_terminal: AgentClickCb,
    /// Select an ACP model (`session/set_model`).
    pub select_acp_model: AgentArgCb<String>,
    /// Toggle the ACP execution mode picker popover.
    pub toggle_mode_picker: AgentClickCb,
    /// Select an ACP execution mode (`session/set_mode` or `mode` config option).
    pub select_acp_mode: AgentArgCb<String>,
    /// Expand or collapse a `Thought` or `ToolCall` entry by index.
    pub toggle_entry_expand: AgentArgCb<usize>,
    /// Toggle `@git` diff context attachment.
    pub toggle_git_ctx: AgentClickCb,
    /// Execute or insert a `/` slash command.
    pub run_slash_command: AgentArgCb<String>,
    /// Copy assistant response text to clipboard.
    pub copy_text: AgentArgCb<String>,
    /// Expand or collapse a grouped `Worked for Xs` section by start index.
    pub toggle_work_group: AgentArgCb<usize>,
    /// Toggle the `@` context attachment popover from the `+` composer button.
    pub toggle_attach_menu: AgentClickCb,
    /// Update a dynamic ACP session config option (`session/set_config_option`).
    pub set_acp_config_option: AgentConfigOptionCb,
    /// Update hovered ACP model ID in the model picker (`None` clears).
    pub hover_acp_model: AgentArgCb<Option<String>>,
    /// Update hovered state of `View Usage` in the model picker.
    pub hover_usage: AgentArgCb<bool>,
    /// Toggle the header gear `⚙` dropdown menu.
    pub toggle_settings_menu: AgentClickCb,
    /// Log out of the active ACP agent session (`logout`).
    pub logout_acp: AgentClickCb,
    /// Fork the active ACP session (`session/fork`).
    pub fork_acp_session: AgentClickCb,
    /// Open an external URL (e.g. plan upgrade URI).
    pub open_external_url: AgentArgCb<String>,
    /// Expand or collapse the live ACP task plan card.
    pub toggle_plan_expand: AgentClickCb,
    /// Resume a remote ACP session returned by `session/list`.
    pub resume_acp_session: AgentArgCb<AcpSessionSummary>,
    /// Toggle voice audio recording for attaching `.wav` audio to the prompt.
    pub toggle_voice_recording: AgentClickCb,
    /// Discard the active voice recording without attaching any file.
    pub discard_voice_recording: AgentClickCb,
    /// Intercept key-down events in the composer (e.g. `Ctrl+V` for clipboard images).
    pub composer_key_down: AgentKeyDownCb,
    /// Open a full-size preview lightbox for an attached image.
    pub preview_attached_image: AgentArgCb<PathBuf>,
    /// Toggle playback of an attached voice/audio note before sending.
    pub toggle_voice_playback: AgentArgCb<PathBuf>,
    /// Cycle through available microphone input devices.
    pub cycle_voice_device: AgentClickCb,
}

/// Renders the right-docked Agent Panel.
#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::similar_names
)]
pub fn render_agent_panel<V: 'static>(
    state: &AgentPanelState,
    labels: &AgentPanelLabels,
    prompt_input: &Entity<TextareaState>,
    workspace_files: &[PathBuf],
    active_workspace: Option<&std::path::Path>,
    active_provider: AgentProviderKind,
    active_model: &str,
    configured_providers: &[AgentProviderKind],
    pty_terminal: Option<AnyElement>,
    callbacks: AgentPanelCallbacks,
    cx: &Context<V>,
) -> AnyElement {
    let active_thread = state.current_thread();
    let select_persisted_rc = Rc::new(callbacks.select_persisted_thread);
    let start_kind_rc = Rc::new(callbacks.start_thread_kind);
    let open_settings_rc = Rc::new(callbacks.open_settings);
    let respond_perm_rc = Rc::new(callbacks.respond_permission);
    let toggle_skill_rc = Rc::new(callbacks.toggle_skill);
    let attach_file_rc = Rc::new(callbacks.attach_file);
    let remove_file_rc = Rc::new(callbacks.remove_attached_file);
    let select_model_rc = Rc::new(callbacks.select_provider_model);
    let toggle_diag_rc = Rc::new(callbacks.toggle_diagnostics_ctx);
    let toggle_sel_rc = Rc::new(callbacks.toggle_selection_ctx);
    let toggle_git_rc = Rc::new(callbacks.toggle_git_ctx);
    let open_diff_rc = Rc::new(callbacks.open_tool_diff);
    let toggle_expand_rc = Rc::new(callbacks.toggle_entry_expand);
    let run_slash_rc = Rc::new(callbacks.run_slash_command);
    let auth_acp_rc = Rc::new(callbacks.authenticate_acp);
    let login_term_rc = Rc::new(callbacks.login_acp_terminal);
    let select_acp_model_rc = Rc::new(callbacks.select_acp_model);
    let select_acp_mode_rc = Rc::new(callbacks.select_acp_mode);
    let copy_text_rc = Rc::new(callbacks.copy_text);
    let toggle_work_group_rc = Rc::new(callbacks.toggle_work_group);
    let set_acp_cfg_rc = Rc::new(callbacks.set_acp_config_option);
    let hover_acp_model_rc = Rc::new(callbacks.hover_acp_model);
    let hover_usage_rc = Rc::new(callbacks.hover_usage);
    let logout_acp_rc = Rc::new(callbacks.logout_acp);
    let fork_acp_rc = Rc::new(callbacks.fork_acp_session);
    let open_url_rc = Rc::new(callbacks.open_external_url);
    let resume_acp_rc = Rc::new(callbacks.resume_acp_session);
    let new_in_ws_rc = Rc::new(callbacks.new_thread_in_workspace);
    let toggle_threads_rc = Rc::new(callbacks.toggle_threads);
    let toggle_new_menu_rc = Rc::new(callbacks.toggle_new_menu);
    let preview_img_rc = Rc::new(callbacks.preview_attached_image);
    let voice_play_rc = Rc::new(callbacks.toggle_voice_playback);
    let toggle_voice_rc = Rc::new(callbacks.toggle_voice_recording);

    let header_title: SharedString = active_thread
        .map(|t| t.title.clone())
        .filter(|s| !s.trim().is_empty())
        .map_or_else(|| labels.title.clone(), SharedString::from);

    let header = div()
        .w_full()
        .h(px(38.0))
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
                .gap_1p5()
                .min_w_0()
                .flex_1()
                .child({
                    let cb = Rc::clone(&toggle_threads_rc);
                    Button::new("agent-threads-toggle")
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::PanelLeft)
                        .tooltip("Toggle threads sidebar")
                        .on_click(move |ev, win, app| cb(ev, win, app))
                })
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().foreground)
                        .truncate()
                        .child(header_title),
                ),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .child({
                    let cb = Rc::clone(&toggle_new_menu_rc);
                    Button::new("agent-new-thread")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Plus)
                        .on_click(move |ev, win, app| cb(ev, win, app))
                })
                .child(
                    Button::new("agent-open-settings")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Settings)
                        .on_click(callbacks.toggle_settings_menu),
                )
                .child(
                    Button::new("agent-panel-close")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(callbacks.close),
                ),
        );

    let new_thread_menu = state.new_thread_menu_open.then(|| {
        render_new_thread_menu(
            &state.acp_registry,
            &state.installed_acp_ids,
            &start_kind_rc,
            &open_settings_rc,
            cx,
        )
    });

    let acp_logout_label = active_thread.and_then(|t| match &t.kind {
        ThreadKind::AcpAgent { name, .. } if t.acp_capabilities.supports_logout => {
            Some(name.clone())
        }
        _ => None,
    });
    let acp_supports_fork = active_thread.is_some_and(|t| {
        matches!(t.kind, ThreadKind::AcpAgent { .. }) && t.acp_capabilities.supports_fork
    });
    let settings_menu = state.settings_menu_open.then(|| {
        render_settings_dropdown_menu(
            acp_logout_label.as_deref(),
            acp_supports_fork,
            &open_settings_rc,
            &fork_acp_rc,
            &logout_acp_rc,
            cx,
        )
    });

    let threads_sidebar = state.threads_open.then(|| {
        render_threads_sidebar(
            &state.thread_store,
            active_workspace,
            active_thread.map(|t| t.id.as_str()),
            &state.acp_remote_sessions,
            &select_persisted_rc,
            &new_in_ws_rc,
            &resume_acp_rc,
            &toggle_threads_rc,
            &toggle_new_menu_rc,
            cx,
        )
    });

    let mut feed = div().w_full().v_flex().gap_2p5().p_3();
    if let Some(thread) = active_thread {
        if thread.acp_connecting {
            feed = feed.child(
                div()
                    .w_full()
                    .p_3()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("Connecting to {}…", thread.title)),
            );
        }
        if let Some((agent_name, methods)) = &thread.acp_auth_prompt {
            let mut buttons_row = div().w_full().h_flex().flex_wrap().gap_1p5();
            let term_cb = Rc::clone(&login_term_rc);
            buttons_row = buttons_row.child(
                Button::new("acp-auth-terminal")
                    .outline()
                    .xsmall()
                    .label("Log in from the terminal")
                    .on_click(move |ev, win, app| term_cb(ev, win, app)),
            );
            for (idx, method) in methods.iter().enumerate() {
                let cb = Rc::clone(&auth_acp_rc);
                let method_id = method.id.clone();
                let is_primary = idx == 0;
                buttons_row = buttons_row.child(
                    if is_primary {
                        Button::new(ElementId::Name(format!("acp-auth-opt-{idx}").into())).primary()
                    } else {
                        Button::new(ElementId::Name(format!("acp-auth-opt-{idx}").into())).outline()
                    }
                    .xsmall()
                    .label(method.name.clone())
                    .on_click(move |_, win, app| cb(method_id.clone(), win, app)),
                );
            }
            feed = feed.child(
                div()
                    .w_full()
                    .v_flex()
                    .gap_2()
                    .p_3()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(Icon::new(LucideIcon::Info).xsmall())
                            .child(format!("Authenticate to {agent_name}")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Choose one of the following authentication options:"),
                    )
                    .child(buttons_row),
            );
        }
        if thread.entries.is_empty() && !thread.acp_connecting && thread.acp_auth_prompt.is_none() {
            if matches!(thread.kind, ThreadKind::AcpAgent { .. }) {
                feed = feed.child(
                    div()
                        .w_full()
                        .py_2()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "Connected to {} via ACP. Ready in workspace.",
                            thread.title
                        )),
                );
            } else {
                feed = feed.child(render_empty_agent_state(
                    &state.skills,
                    &toggle_skill_rc,
                    cx,
                ));
            }
        } else {
            let mut idx = 0;
            let total_entries = thread.entries.len();
            while idx < total_entries {
                if matches!(
                    thread.entries[idx],
                    AgentChatEntry::Thought { .. } | AgentChatEntry::ToolCall { .. }
                ) {
                    let group_start = idx;
                    while idx < total_entries
                        && matches!(
                            thread.entries[idx],
                            AgentChatEntry::Thought { .. } | AgentChatEntry::ToolCall { .. }
                        )
                    {
                        idx += 1;
                    }
                    let is_tail_group = idx == total_entries;
                    let group_running = is_tail_group && state.running;
                    let expanded = thread.expanded_work_groups.contains(&group_start);
                    feed = feed.child(render_work_group(
                        group_start,
                        &thread.entries[group_start..idx],
                        expanded,
                        group_running,
                        state.pulse_tick,
                        if group_running {
                            state
                                .turn_started_epoch
                                .map(|s| now_epoch_secs().saturating_sub(s))
                        } else if is_tail_group {
                            thread.last_worked_secs
                        } else {
                            None
                        },
                        &toggle_work_group_rc,
                        &open_diff_rc,
                        &toggle_expand_rc,
                        cx,
                    ));
                } else {
                    feed = feed.child(render_chat_entry(
                        idx,
                        &thread.entries[idx],
                        &open_diff_rc,
                        &toggle_expand_rc,
                        &copy_text_rc,
                        cx,
                    ));
                    idx += 1;
                }
            }
        }
        let has_tail_work = thread.entries.last().is_some_and(|e| {
            matches!(
                e,
                AgentChatEntry::Thought { .. } | AgentChatEntry::ToolCall { .. }
            )
        });
        if state.running && !has_tail_work {
            feed = feed.child(render_running_indicator(
                state.pulse_tick,
                state.turn_started_epoch,
                None,
                cx,
            ));
        }
    }

    if let Some((_, cmd)) = &state.pending_permission {
        let allow_cb = Rc::clone(&respond_perm_rc);
        let deny_cb = Rc::clone(&respond_perm_rc);
        feed = feed.child(
            div()
                .w_full()
                .v_flex()
                .gap_2()
                .p_2p5()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().warning)
                .bg(cx.theme().background)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child("Allow command execution?"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(cmd.clone()),
                )
                .child(
                    div()
                        .h_flex()
                        .justify_end()
                        .gap_1p5()
                        .child(
                            Button::new("agent-perm-deny")
                                .outline()
                                .xsmall()
                                .label("Deny")
                                .on_click(move |_, win, app| deny_cb(false, win, app)),
                        )
                        .child(
                            Button::new("agent-perm-allow")
                                .primary()
                                .xsmall()
                                .label("Allow")
                                .on_click(move |_, win, app| allow_cb(true, win, app)),
                        ),
                ),
        );
    }

    let checkpoint_bar = active_thread
        .and_then(|t| t.checkpoint.as_ref())
        .filter(|cp| !cp.is_empty())
        .map(|cp| {
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_3()
                .py_1p5()
                .border_t_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{} file(s) modified", cp.file_count())),
                )
                .child(
                    Button::new("agent-restore-checkpoint")
                        .outline()
                        .xsmall()
                        .icon(LucideIcon::Undo2)
                        .label(labels.restore_checkpoint.clone())
                        .on_click(callbacks.restore_checkpoint),
                )
        });

    let mention_popover = state.mention_query.as_ref().map(|query| {
        render_mention_popover(
            query,
            state.mention_selected_idx,
            workspace_files,
            &state.skills,
            &attach_file_rc,
            &toggle_diag_rc,
            &toggle_sel_rc,
            &toggle_git_rc,
            &toggle_skill_rc,
            cx,
        )
    });

    let slash_popover = state.slash_query.as_ref().map(|query| {
        let acp_cmds = active_thread.map_or(&[][..], |t| t.acp_commands.as_slice());
        render_slash_popover(query, state.slash_selected_idx, acp_cmds, &run_slash_rc, cx)
    });

    let acp_agent_name = active_thread.and_then(|t| match &t.kind {
        ThreadKind::AcpAgent { name, .. } => Some(name.clone()),
        _ => None,
    });
    let is_acp_thread = acp_agent_name.is_some();

    let mode_picker_popover = (state.mode_picker_open && is_acp_thread).then(|| {
        let modes = active_thread.map_or(&[][..], |t| t.acp_modes.as_slice());
        let current_mode_id = active_thread.and_then(|t| t.acp_current_mode.as_deref());
        let cfg_opts = active_thread.map_or(&[][..], |t| t.acp_config_options.as_slice());
        render_acp_mode_picker_popover(
            modes,
            current_mode_id,
            cfg_opts,
            &select_acp_mode_rc,
            &set_acp_cfg_rc,
            cx,
        )
    });

    let model_picker_popover = state.model_picker_open.then(|| {
        if is_acp_thread {
            let models = active_thread.map_or(&[][..], |t| t.acp_models.as_slice());
            let current_id = active_thread.and_then(|t| t.acp_current_model.as_deref());
            let cfg_opts = active_thread.map_or(&[][..], |t| t.acp_config_options.as_slice());
            let token_usage = active_thread.map_or((0, 0), |t| (t.input_tokens, t.output_tokens));
            let acp_tier = active_thread.and_then(|t| t.acp_tier.as_ref());
            render_acp_model_picker_popover(
                models,
                current_id,
                cfg_opts,
                acp_agent_name.as_deref(),
                acp_tier,
                token_usage,
                state.acp_quota.as_ref(),
                state.acp_quota_loading,
                state.hovered_acp_model_id.as_deref(),
                state.hovered_usage,
                &select_acp_model_rc,
                &set_acp_cfg_rc,
                &hover_acp_model_rc,
                &hover_usage_rc,
                &open_url_rc,
                cx,
            )
            .into_any_element()
        } else {
            render_model_picker_popover(
                active_provider,
                active_model,
                configured_providers,
                &state.discovered_models,
                &select_model_rc,
                &open_settings_rc,
                cx,
            )
            .into_any_element()
        }
    });

    let mut chips_row = div().w_full().h_flex().flex_wrap().gap_1();
    if let Some(skill_name) = &state.active_skill {
        let cb = Rc::clone(&toggle_skill_rc);
        let name_owned = skill_name.clone();
        chips_row = chips_row.child(
            div()
                .id("agent-active-skill-chip")
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().primary)
                .text_xs()
                .text_color(cx.theme().primary)
                .cursor_pointer()
                .on_click(move |_, win, app| cb(name_owned.clone(), win, app))
                .child(Icon::new(LucideIcon::Sparkles).xsmall())
                .child(skill_name.clone())
                .child("×"),
        );
    }
    if state.attach_diagnostics {
        let cb = Rc::clone(&toggle_diag_rc);
        chips_row = chips_row.child(
            div()
                .id("agent-attach-diagnostics")
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().warning)
                .text_xs()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .on_click(move |ev, win, app| cb(ev, win, app))
                .child("@diagnostics ×"),
        );
    }
    if state.attach_selection {
        let cb = Rc::clone(&toggle_sel_rc);
        chips_row = chips_row.child(
            div()
                .id("agent-attach-selection")
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().primary)
                .text_xs()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .on_click(move |ev, win, app| cb(ev, win, app))
                .child("@selection ×"),
        );
    }
    if state.attach_git {
        let cb = Rc::clone(&toggle_git_rc);
        chips_row = chips_row.child(
            div()
                .id("agent-attach-git")
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().primary)
                .text_xs()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .on_click(move |ev, win, app| cb(ev, win, app))
                .child("@git ×"),
        );
    }
    for (idx, path) in state.attached_files.iter().enumerate() {
        let cb = Rc::clone(&remove_file_rc);
        let name = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let is_img = matches!(
            ext.as_deref(),
            Some("png" | "jpg" | "jpeg" | "webp" | "gif")
        );
        let is_audio = matches!(
            ext.as_deref(),
            Some("wav" | "mp3" | "ogg" | "flac" | "m4a" | "webm")
        );
        if is_img {
            let preview_cb = Rc::clone(&preview_img_rc);
            let path_preview = path.clone();
            chips_row = chips_row.child(
                div()
                    .id(ElementId::Name(format!("agent-attach-img-{idx}").into()))
                    .relative()
                    .w(px(56.0))
                    .h(px(56.0))
                    .rounded(cx.theme().radius)
                    .overflow_hidden()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .cursor_pointer()
                    .on_click(move |_, win, app| preview_cb(path_preview.clone(), win, app))
                    .child(
                        gpui_kit::img(path.clone())
                            .size_full()
                            .object_fit(gpui_kit::ObjectFit::Cover),
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("agent-attach-img-rm-{idx}").into()))
                            .absolute()
                            .top(px(2.0))
                            .right(px(2.0))
                            .w(px(16.0))
                            .h(px(16.0))
                            .rounded_full()
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .h_flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .cursor_pointer()
                            .on_click(move |_, win, app| {
                                app.stop_propagation();
                                cb(idx, win, app);
                            })
                            .child("×"),
                    ),
            );
        } else if is_audio {
            let play_cb = Rc::clone(&voice_play_rc);
            let path_play = path.clone();
            let is_playing = state.playing_audio_path.as_ref() == Some(path);
            let duration_secs =
                std::fs::metadata(path).map_or(0, |m| m.len().saturating_sub(44) / 32_000);
            let d_mins = duration_secs / 60;
            let d_secs = duration_secs % 60;
            let tick = if is_playing { state.voice_anim_tick } else { 0 };
            let t0 = f32::from((tick % 3) as u8);
            let t1 = f32::from(((tick + 1) % 3) as u8);
            let t2 = f32::from(((tick + 2) % 3) as u8);
            let t_even = f32::from((tick % 2) as u8);
            let heights = [
                6.0 + t0 * 3.0,
                10.0 + t1 * 2.5,
                13.0 - t2 * 2.5,
                8.0 + t_even * 4.0,
                11.0 - t0 * 2.0,
            ];
            let mut bars = div().h_flex().items_center().gap_0p5().h(px(16.0));
            for h_px in heights {
                bars = bars.child(
                    div()
                        .w(px(2.5))
                        .h(px(h_px))
                        .rounded_full()
                        .bg(if is_playing {
                            cx.theme().primary
                        } else {
                            cx.theme().muted_foreground
                        }),
                );
            }
            chips_row = chips_row.child(
                div()
                    .id(ElementId::Name(format!("agent-attach-audio-{idx}").into()))
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius_lg)
                    .bg(cx.theme().secondary)
                    .border_1()
                    .border_color(if is_playing {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .child(
                        Button::new(ElementId::Name(
                            format!("agent-attach-audio-play-{idx}").into(),
                        ))
                        .ghost()
                        .xsmall()
                        .icon(if is_playing {
                            LucideIcon::Square
                        } else {
                            LucideIcon::Play
                        })
                        .on_click(move |_, win, app| play_cb(path_play.clone(), win, app)),
                    )
                    .child(bars)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(format!("Voice · {d_mins}:{d_secs:02}")),
                    )
                    .child(
                        div()
                            .id(ElementId::Name(
                                format!("agent-attach-audio-rm-{idx}").into(),
                            ))
                            .px_1()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .cursor_pointer()
                            .on_click(move |_, win, app| cb(idx, win, app))
                            .child("×"),
                    ),
            );
        } else {
            chips_row = chips_row.child(
                div()
                    .id(ElementId::Name(format!("agent-attach-{idx}").into()))
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().secondary)
                    .border_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .cursor_pointer()
                    .on_click(move |_, win, app| cb(idx, win, app))
                    .child(format!("@{name} ×")),
            );
        }
    }

    let has_chips = state.active_skill.is_some()
        || state.attach_diagnostics
        || state.attach_selection
        || state.attach_git
        || !state.attached_files.is_empty();
    let migration_skill_name = "folio-project-migration".to_owned();
    let skill_btn_cb = Rc::clone(&toggle_skill_rc);

    let context_meter = active_thread
        .filter(|t| t.input_tokens > 0 || t.output_tokens > 0)
        .map(|t| render_context_meter(t, active_provider, callbacks.compact_thread, cx));

    let footer_left = if let Some(acp_name) = acp_agent_name {
        let mode_cfg = active_thread.and_then(|t| {
            t.acp_config_options
                .iter()
                .find(|o| o.id == "mode" || o.category.as_deref() == Some("mode"))
        });
        let mode_label = mode_cfg
            .and_then(|opt| {
                opt.options
                    .iter()
                    .find(|v| v.value == opt.current_value)
                    .map(|v| v.name.clone())
                    .or_else(|| Some(opt.current_value.clone()))
            })
            .or_else(|| {
                active_thread.and_then(|t| {
                    let cur = t.acp_current_mode.as_deref()?;
                    t.acp_modes
                        .iter()
                        .find(|m| m.id == cur)
                        .map(|m| m.name.clone())
                })
            })
            .unwrap_or_else(|| "Default".to_owned());
        let has_modes =
            mode_cfg.is_some() || active_thread.is_some_and(|t| !t.acp_modes.is_empty());

        let model_label = active_thread
            .and_then(|t| {
                if let Some(model_opt) = t
                    .acp_config_options
                    .iter()
                    .find(|o| o.id == "model" || o.category.as_deref() == Some("model"))
                {
                    let base = model_opt
                        .options
                        .iter()
                        .find(|v| v.value == model_opt.current_value)
                        .map_or_else(|| model_opt.current_value.clone(), |v| v.name.clone());
                    let thought = t
                        .acp_config_options
                        .iter()
                        .find(|o| {
                            o.id == "thought_level"
                                || o.category.as_deref() == Some("thought_level")
                        })
                        .and_then(|o| {
                            o.options
                                .iter()
                                .find(|v| v.value == o.current_value)
                                .map(|v| v.name.clone())
                        });
                    return Some(match thought {
                        Some(lvl) => format!("{base} · {lvl}"),
                        None => base,
                    });
                }
                let cur = t.acp_current_model.as_deref()?;
                t.acp_models
                    .iter()
                    .find(|m| m.model_id == cur)
                    .map(|m| m.name.clone())
            })
            .unwrap_or(acp_name);
        let has_models = active_thread.is_some_and(|t| {
            !t.acp_models.is_empty()
                || t.acp_config_options
                    .iter()
                    .any(|o| o.id == "model" || o.category.as_deref() == Some("model"))
        });

        div()
            .h_flex()
            .items_center()
            .gap_1()
            .min_w_0()
            .flex_1()
            .child(
                Button::new("agent-composer-attach")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Plus)
                    .on_click(callbacks.toggle_attach_menu),
            )
            .children(has_modes.then(|| {
                Button::new("agent-acp-mode-toggle")
                    .ghost()
                    .xsmall()
                    .label(format!("{mode_label} ▾"))
                    .on_click(callbacks.toggle_mode_picker)
            }))
            .child(if has_models {
                Button::new("agent-acp-model-picker-btn")
                    .ghost()
                    .xsmall()
                    .icon(FolioIcon::Gemini)
                    .label(format!("{model_label} ▾"))
                    .on_click(callbacks.toggle_model_picker)
                    .into_any_element()
            } else {
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(format!("ACP · {model_label}"))
                    .into_any_element()
            })
            .into_any_element()
    } else {
        let pill_label = if configured_providers.contains(&active_provider) {
            format!("✦ {} ▾", labels.model_badge)
        } else {
            "Configure API key ▾".to_owned()
        };
        div()
            .h_flex()
            .items_center()
            .gap_1()
            .min_w_0()
            .flex_1()
            .child(
                Button::new("agent-composer-attach")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Plus)
                    .on_click(callbacks.toggle_attach_menu),
            )
            .child(
                Button::new("agent-mode-toggle")
                    .ghost()
                    .xsmall()
                    .label(state.mode.label())
                    .on_click(callbacks.toggle_mode),
            )
            .child(
                Button::new("agent-model-picker-btn")
                    .ghost()
                    .xsmall()
                    .label(pill_label)
                    .on_click(callbacks.toggle_model_picker),
            )
            .child(
                Button::new("agent-toggle-migration-skill")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::Sparkles)
                    .on_click(move |_, win, app| {
                        skill_btn_cb(migration_skill_name.clone(), win, app);
                    }),
            )
            .into_any_element()
    };

    let recording_bar = state.voice_recording.then(|| {
        let elapsed = state
            .voice_started_epoch
            .map_or(0, |s| now_epoch_secs().saturating_sub(s));
        let mins = elapsed / 60;
        let secs = elapsed % 60;
        let mut eq = div().h_flex().items_center().gap(px(2.5)).h(px(16.0));
        for level in state.voice_levels {
            let h_px = 3.0 + level.clamp(0.0, 1.0) * 13.0;
            eq = eq.child(
                div()
                    .w(px(2.0))
                    .h(px(h_px))
                    .rounded_full()
                    .bg(cx.theme().foreground),
            );
        }
        let mic_btn = (state.voice_input_devices.len() > 1).then(|| {
            let raw = state
                .selected_voice_device
                .as_deref()
                .or_else(|| state.voice_input_devices.first().map(String::as_str))
                .unwrap_or("Mic");
            let short = raw
                .split("USB ")
                .last()
                .unwrap_or(raw)
                .chars()
                .take(14)
                .collect::<String>();
            Button::new("agent-voice-device-cycle")
                .ghost()
                .xsmall()
                .label(short)
                .tooltip(raw.to_owned())
                .on_click(callbacks.cycle_voice_device)
        });
        div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2p5()
            .py_1()
            .rounded(cx.theme().radius_lg)
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(cx.theme().danger),
                    )
                    .child(eq)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{mins}:{secs:02}")),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .children(mic_btn)
                    .child({
                        let cb = Rc::clone(&toggle_voice_rc);
                        Button::new("agent-voice-stop-btn")
                            .outline()
                            .xsmall()
                            .icon(LucideIcon::Square)
                            .label("Stop")
                            .on_click(move |ev, win, app| cb(ev, win, app))
                    })
                    .child(
                        Button::new("agent-voice-discard-btn")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip("Discard recording")
                            .on_click(callbacks.discard_voice_recording),
                    ),
            )
    });

    let prompt_box = div()
        .w_full()
        .px_3()
        .pb_3()
        .pt_1()
        .relative()
        .v_flex()
        .gap_1p5()
        .children(mention_popover)
        .children(slash_popover)
        .children(mode_picker_popover)
        .children(model_picker_popover)
        .child(
            div()
                .w_full()
                .v_flex()
                .gap_2()
                .p_2p5()
                .rounded(px(12.0))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .children(has_chips.then_some(chips_row))
                .children(recording_bar)
                .child(
                    div()
                        .w_full()
                        .max_h(px(160.0))
                        .capture_key_down(callbacks.composer_key_down)
                        .child(Textarea::new(prompt_input).appearance(false)),
                )
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .overflow_hidden()
                                .child(footer_left),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .flex_shrink_0()
                                .child(if state.voice_recording {
                                    let cb = Rc::clone(&toggle_voice_rc);
                                    Button::new("agent-voice-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(LucideIcon::MicOff)
                                        .tooltip("Stop recording")
                                        .on_click(move |ev, win, app| cb(ev, win, app))
                                        .into_any_element()
                                } else {
                                    let cb = Rc::clone(&toggle_voice_rc);
                                    Button::new("agent-voice-btn")
                                        .ghost()
                                        .xsmall()
                                        .icon(LucideIcon::Mic)
                                        .tooltip("Record voice audio")
                                        .on_click(move |ev, win, app| cb(ev, win, app))
                                        .into_any_element()
                                })
                                .child(if state.running {
                                    Button::new("agent-send-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(LucideIcon::Square)
                                        .on_click(callbacks.send_or_stop)
                                } else {
                                    Button::new("agent-send-btn")
                                        .primary()
                                        .xsmall()
                                        .icon(IconName::ArrowUp)
                                        .tooltip(labels.send.clone())
                                        .on_click(callbacks.send_or_stop)
                                }),
                        ),
                ),
        );

    let mut main_col = div()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .v_flex()
        .child(header);

    let plan_card = active_thread.filter(|t| !t.acp_plan.is_empty()).map(|t| {
        render_acp_plan_card(
            &t.acp_plan,
            t.plan_expanded,
            callbacks.toggle_plan_expand,
            cx,
        )
    });

    if let Some(terminal_view) = pty_terminal {
        main_col = main_col.child(div().flex_1().min_h_0().child(terminal_view));
    } else {
        main_col = main_col
            .child(div().flex_1().min_h_0().overflow_y_scrollbar().child(feed))
            .children(plan_card)
            .children(context_meter)
            .children(checkpoint_bar)
            .child(prompt_box);
    }

    if !state.threads_open {
        let cb_open = Rc::clone(&toggle_threads_rc);
        let cb_new = Rc::clone(&toggle_new_menu_rc);
        main_col = main_col.child(
            div()
                .h(px(32.0))
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(
                    Button::new("agent-threads-bottom-toggle")
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::PanelLeft)
                        .tooltip("Open threads sidebar")
                        .on_click(move |ev, win, app| cb_open(ev, win, app)),
                )
                .child(
                    Button::new("agent-threads-bottom-new")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Plus)
                        .tooltip("New thread")
                        .on_click(move |ev, win, app| cb_new(ev, win, app)),
                ),
        );
    }

    let main_col = main_col.children(new_thread_menu).children(settings_menu);

    div()
        .size_full()
        .h_flex()
        .bg(cx.theme().sidebar)
        .border_l_1()
        .border_color(cx.theme().border)
        .children(threads_sidebar)
        .child(main_col)
        .into_any_element()
}

fn render_acp_plan_card<V: 'static>(
    entries: &[AcpPlanEntry],
    expanded: bool,
    on_toggle: AgentClickCb,
    cx: &Context<V>,
) -> AnyElement {
    let completed = entries.iter().filter(|e| e.status == "completed").count();
    let total = entries.len();
    let mut card = div()
        .id("agent-acp-plan-card")
        .mx_3()
        .mb_1()
        .p_2()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .v_flex()
        .gap_1()
        .child(
            div()
                .id("agent-acp-plan-header")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .on_click(on_toggle)
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1p5()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(Icon::new(LucideIcon::ListTodo).xsmall())
                        .child(format!("Tasks ({completed}/{total})")),
                )
                .child(
                    Icon::new(if expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
                ),
        );

    if expanded {
        let mut list = div()
            .id("agent-acp-plan-list")
            .w_full()
            .max_h(px(140.0))
            .overflow_y_scrollbar()
            .v_flex()
            .gap_0p5();
        for entry in entries {
            let (icon_el, text_color) = match entry.status.as_str() {
                "completed" => (
                    Icon::new(IconName::Check)
                        .xsmall()
                        .text_color(cx.theme().success)
                        .into_any_element(),
                    cx.theme().muted_foreground,
                ),
                "in_progress" => (
                    Icon::new(LucideIcon::Sparkles)
                        .xsmall()
                        .text_color(cx.theme().primary)
                        .into_any_element(),
                    cx.theme().foreground,
                ),
                _ => (
                    div()
                        .w(px(12.0))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("○")
                        .into_any_element(),
                    cx.theme().muted_foreground,
                ),
            };
            list = list.child(
                div()
                    .w_full()
                    .h_flex()
                    .items_start()
                    .gap_1p5()
                    .text_xs()
                    .text_color(text_color)
                    .child(icon_el)
                    .child(div().flex_1().child(entry.content.clone())),
            );
        }
        card = card.child(list);
    }

    card.into_any_element()
}

fn render_settings_dropdown_menu<V: 'static>(
    acp_logout_agent_name: Option<&str>,
    supports_fork: bool,
    on_open_settings: &Rc<AgentClickCb>,
    on_fork_acp: &Rc<AgentClickCb>,
    on_logout_acp: &Rc<AgentClickCb>,
    cx: &Context<V>,
) -> AnyElement {
    let cb_settings = Rc::clone(on_open_settings);
    let mut menu = div()
        .id("agent-settings-dropdown-menu")
        .absolute()
        .top(px(40.0))
        .right_2()
        .w(px(210.0))
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .occlude()
        .child(
            div()
                .id("agent-settings-open-item")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().list_hover))
                .on_click(move |ev, win, app| cb_settings(ev, win, app))
                .child(Icon::new(IconName::Settings).xsmall())
                .child("Agent settings"),
        );

    if supports_fork {
        let cb_fork = Rc::clone(on_fork_acp);
        menu = menu.child(
            div()
                .id("agent-settings-fork-item")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().list_hover))
                .on_click(move |ev, win, app| cb_fork(ev, win, app))
                .child(Icon::new(LucideIcon::Copy).xsmall())
                .child("Fork session"),
        );
    }

    if let Some(agent_name) = acp_logout_agent_name {
        let cb_logout = Rc::clone(on_logout_acp);
        menu = menu
            .child(div().w_full().h(px(1.0)).my_0p5().bg(cx.theme().border))
            .child(
                div()
                    .id("agent-settings-logout-item")
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().list_hover))
                    .on_click(move |ev, win, app| cb_logout(ev, win, app))
                    .child(Icon::new(LucideIcon::LogOut).xsmall())
                    .child(format!("Log out ({agent_name})")),
            );
    }

    menu.into_any_element()
}

#[expect(clippy::too_many_lines)]
fn render_new_thread_menu<V: 'static>(
    acp_registry: &[AcpRegistryAgent],
    installed_acp_ids: &BTreeSet<String>,
    on_start: &Rc<AgentArgCb<ThreadKind>>,
    on_open_settings: &Rc<AgentClickCb>,
    cx: &Context<V>,
) -> AnyElement {
    let cb_folio = Rc::clone(on_start);
    let cb_term = Rc::clone(on_start);
    let cb_settings = Rc::clone(on_open_settings);

    let mut menu = div()
        .id("agent-new-thread-menu")
        .absolute()
        .top(px(40.0))
        .right(px(8.0))
        .w(px(232.0))
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .child(
            div()
                .id("agent-new:folio")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary))
                .on_click(move |_, win, app| cb_folio(ThreadKind::FolioAgent, win, app))
                .child(Icon::new(LucideIcon::Sparkles).xsmall())
                .child("Folio Agent"),
        )
        .child(
            div()
                .id("agent-new:terminal")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary))
                .on_click(move |_, win, app| cb_term(ThreadKind::Terminal, win, app))
                .child(Icon::new(LucideIcon::Terminal).xsmall())
                .child("Terminal"),
        )
        .child(div().w_full().h(px(1.0)).my_1().bg(cx.theme().border))
        .child(
            div()
                .px_2()
                .py_0p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("External Agents"),
        );

    let installed_acp: Vec<&AcpRegistryAgent> = acp_registry
        .iter()
        .filter(|a| installed_acp_ids.contains(&a.id))
        .collect();

    if installed_acp.is_empty() {
        menu = menu.child(
            div()
                .px_2()
                .py_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("No ACP agents installed"),
        );
    } else {
        for (idx, agent) in installed_acp.into_iter().enumerate() {
            let cb = Rc::clone(on_start);
            let kind = ThreadKind::AcpAgent {
                id: agent.id.clone(),
                name: agent.name.clone(),
            };
            menu = menu.child(
                div()
                    .id(ElementId::Name(format!("agent-acp-{idx}").into()))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .text_xs()
                    .text_color(cx.theme().popover_foreground)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().secondary))
                    .on_click(move |_, win, app| cb(kind.clone(), win, app))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(acp_agent_icon_element(&agent.id, 14.0, cx))
                            .child(agent.name.clone()),
                    )
                    .child(div().text_xs().text_color(cx.theme().primary).child("ACP")),
            );
        }
    }

    menu.child(div().w_full().h(px(1.0)).my_1().bg(cx.theme().border))
        .child(
            div()
                .id("agent-add-more")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary))
                .on_click(move |ev, win, app| cb_settings(ev, win, app))
                .child(Icon::new(IconName::Plus).xsmall())
                .child("ACP Registry…"),
        )
        .into_any_element()
}

#[expect(clippy::too_many_lines, clippy::too_many_arguments)]
fn render_threads_sidebar<V: 'static>(
    store: &ThreadStore,
    active_workspace: Option<&std::path::Path>,
    active_thread_id: Option<&str>,
    acp_remote_sessions: &[AcpSessionSummary],
    on_select: &Rc<AgentArgCb<String>>,
    on_new_in_ws: &Rc<AgentArgCb<PathBuf>>,
    on_resume_acp: &Rc<AgentArgCb<AcpSessionSummary>>,
    on_toggle_threads: &Rc<AgentClickCb>,
    on_toggle_new_menu: &Rc<AgentClickCb>,
    cx: &Context<V>,
) -> AnyElement {
    let groups = store.grouped_by_workspace(active_workspace);
    let mut list = div()
        .id("agent-threads-sidebar-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scrollbar()
        .v_flex()
        .gap_2p5()
        .p_2();

    for (ws_idx, (ws_path, threads)) in groups.into_iter().enumerate() {
        let ws_name = ws_path.file_name().map_or_else(
            || ws_path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let cb_new = Rc::clone(on_new_in_ws);
        let ws_owned = ws_path;
        let mut group_el = div().w_full().v_flex().gap_0p5().child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_1p5()
                .py_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .truncate()
                        .child(ws_name),
                )
                .child(
                    Button::new(ElementId::Name(format!("agent-ws-add-{ws_idx}").into()))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Plus)
                        .on_click(move |_, win, app| cb_new(ws_owned.clone(), win, app)),
                ),
        );

        if threads.is_empty() {
            group_el = group_el.child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .py_0p5()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("•")
                    .child("No threads yet"),
            );
        } else {
            for (t_idx, thread) in threads.into_iter().enumerate() {
                let selected = active_thread_id == Some(thread.id.as_str());
                let icon_el: AnyElement = match &thread.kind {
                    ThreadKind::FolioAgent => Icon::new(LucideIcon::Sparkles)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground)
                        .into_any_element(),
                    ThreadKind::AcpAgent { id, .. } => acp_agent_icon_element(id, 13.0, cx),
                    ThreadKind::Terminal | ThreadKind::ExternalAgent { .. } => {
                        Icon::new(LucideIcon::Terminal)
                            .xsmall()
                            .text_color(cx.theme().muted_foreground)
                            .into_any_element()
                    }
                };
                let cb = Rc::clone(on_select);
                let tid = thread.id.clone();
                group_el = group_el.child(
                    div()
                        .id(ElementId::Name(
                            format!("agent-persisted-{ws_idx}-{t_idx}").into(),
                        ))
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_2()
                        .py_1()
                        .rounded(cx.theme().radius)
                        .bg(if selected {
                            cx.theme().secondary
                        } else {
                            cx.theme().sidebar
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(cx.theme().list_hover))
                        .on_click(move |_, win, app| cb(tid.clone(), win, app))
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .min_w_0()
                                .flex_1()
                                .child(icon_el)
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(thread.title.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format_relative_age(thread.updated_epoch_secs)),
                        ),
                );
            }
        }

        list = list.child(group_el);
    }

    if !acp_remote_sessions.is_empty() {
        let mut remote_group = div().w_full().v_flex().gap_0p5().child(
            div()
                .px_1p5()
                .pt_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child("Remote ACP Sessions"),
        );
        for (idx, session) in acp_remote_sessions.iter().take(10).enumerate() {
            let cb = Rc::clone(on_resume_acp);
            let s_owned = session.clone();
            let title = session
                .title
                .as_deref()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or(session.session_id.as_str())
                .to_owned();
            remote_group = remote_group.child(
                div()
                    .id(ElementId::Name(format!("agent-acp-remote-{idx}").into()))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().list_hover))
                    .on_click(move |_, win, app| cb(s_owned.clone(), win, app))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(cx.theme().primary)
                            .child("Resume"),
                    ),
            );
        }
        list = list.child(remote_group);
    }

    let cb_collapse = Rc::clone(on_toggle_threads);
    let cb_new_menu = Rc::clone(on_toggle_new_menu);
    let bottom_bar = div()
        .h(px(36.0))
        .w_full()
        .h_flex()
        .items_center()
        .justify_between()
        .px_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(
            Button::new("agent-threads-sidebar-collapse")
                .ghost()
                .xsmall()
                .icon(LucideIcon::PanelLeft)
                .tooltip("Collapse threads sidebar")
                .on_click(move |ev, win, app| cb_collapse(ev, win, app)),
        )
        .child(
            Button::new("agent-threads-sidebar-new")
                .ghost()
                .xsmall()
                .icon(IconName::Plus)
                .on_click(move |ev, win, app| cb_new_menu(ev, win, app)),
        );

    div()
        .w(px(230.0))
        .flex_shrink_0()
        .h_full()
        .v_flex()
        .border_r_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .child(list)
        .child(bottom_bar)
        .into_any_element()
}

fn render_empty_agent_state<V: 'static>(
    skills: &[AgentSkill],
    on_toggle_skill: &Rc<AgentArgCb<String>>,
    cx: &Context<V>,
) -> impl IntoElement {
    let mut skill_list = div().w_full().v_flex().gap_1p5();
    for (idx, skill) in skills.iter().take(4).enumerate() {
        let cb = Rc::clone(on_toggle_skill);
        let name = skill.name.clone();
        skill_list = skill_list.child(
            div()
                .id(ElementId::Name(format!("agent-empty-skill-{idx}").into()))
                .w_full()
                .v_flex()
                .gap_0p5()
                .p_2()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().list_hover))
                .on_click(move |_, win, app| cb(name.clone(), win, app))
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1p5()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(Icon::new(LucideIcon::Sparkles).xsmall())
                        .child(skill.name.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(skill.description.clone()),
                ),
        );
    }

    div()
        .w_full()
        .v_flex()
        .gap_3()
        .py_2()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Folio Agent reads AGENTS.md & .agents/skills/ and verifies Typst builds."),
        )
        .child(skill_list)
}

#[expect(clippy::too_many_arguments)]
fn render_work_group<V: 'static>(
    group_start: usize,
    entries: &[AgentChatEntry],
    expanded: bool,
    running: bool,
    pulse_tick: u64,
    worked_secs: Option<u64>,
    on_toggle_group: &Rc<AgentArgCb<usize>>,
    on_open_diff: &Rc<AgentDiffCb>,
    on_toggle_expand: &Rc<AgentArgCb<usize>>,
    cx: &Context<V>,
) -> gpui_kit::AnyElement {
    let active_tool = entries.iter().rev().find_map(|e| match e {
        AgentChatEntry::ToolCall { name, ok: None, .. } => Some(name.as_str()),
        _ => None,
    });
    let dots = match pulse_tick % 4 {
        0 => "",
        1 => ".",
        2 => "..",
        _ => "...",
    };

    let summary_label = if running {
        let sec_suffix = worked_secs
            .filter(|s| *s > 0)
            .map_or_else(String::new, |s| format!(" {s}s"));
        match active_tool {
            Some(tool) => format!("Running {tool}{dots}{sec_suffix}"),
            None => format!("Working{dots}{sec_suffix}"),
        }
    } else if let Some(secs) = worked_secs.filter(|s| *s > 0) {
        format!("Worked for {secs}s")
    } else {
        let count = entries.len();
        if count == 1 {
            "1 step".to_owned()
        } else {
            format!("{count} steps")
        }
    };

    let mut dot_color = cx.theme().primary;
    dot_color.a = if (pulse_tick / 2) % 2 == 0 { 1.0 } else { 0.35 };

    let cb = Rc::clone(on_toggle_group);
    let mut container = div()
        .id(ElementId::Name(
            format!("agent-work-group-{group_start}").into(),
        ))
        .w_full()
        .v_flex()
        .gap_1p5()
        .child(
            div()
                .id(ElementId::Name(
                    format!("agent-work-toggle-{group_start}").into(),
                ))
                .h_flex()
                .items_center()
                .gap_1p5()
                .py_0p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .cursor_pointer()
                .hover(|s| s.text_color(cx.theme().foreground))
                .on_click(move |_, win, app| cb(group_start, win, app))
                .children(running.then(|| div().size(px(6.0)).rounded_full().bg(dot_color)))
                .child(summary_label)
                .child(
                    Icon::new(if expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .xsmall(),
                ),
        );

    if expanded {
        let mut inner = div()
            .w_full()
            .pl_3()
            .border_l_1()
            .border_color(cx.theme().border)
            .v_flex()
            .gap_1p5();
        for (offset, entry) in entries.iter().enumerate() {
            let entry_idx = group_start + offset;
            inner = inner.child(render_chat_entry(
                entry_idx,
                entry,
                on_open_diff,
                on_toggle_expand,
                &Rc::new(Box::new(|_, _, _| {})),
                cx,
            ));
        }
        container = container.child(inner);
    }

    container.into_any_element()
}

fn render_markdown_prose<V: 'static>(text: &str, cx: &Context<V>) -> impl IntoElement {
    let mono_font = cx.theme().mono_font_family.clone();
    let mut blocks = div().w_full().v_flex().gap_1p5();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut row = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap_x_1()
            .text_xs()
            .line_height(px(18.0))
            .text_color(cx.theme().foreground);

        for token in parse_inline_tokens(trimmed) {
            match token {
                InlineToken::Code(code) => {
                    row = row.child(
                        div()
                            .px_1()
                            .rounded(px(4.0))
                            .bg(cx.theme().secondary)
                            .font_family(mono_font.clone())
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(code),
                    );
                }
                InlineToken::Bold(bold) => {
                    for word in bold.split_whitespace() {
                        row = row.child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(word.to_owned()),
                        );
                    }
                }
                InlineToken::Plain(plain) => {
                    for word in plain.split_whitespace() {
                        row = row.child(word.to_owned());
                    }
                }
            }
        }
        blocks = blocks.child(row);
    }

    blocks
}

enum InlineToken {
    Plain(String),
    Bold(String),
    Code(String),
}

fn parse_inline_tokens(input: &str) -> Vec<InlineToken> {
    let mut tokens = Vec::new();
    let mut rest = input;
    while !rest.is_empty() {
        let next_code = rest.find('`');
        let next_bold = rest.find("**");
        match (next_code, next_bold) {
            (Some(c), Some(b)) if c < b => {
                if c > 0 {
                    tokens.push(InlineToken::Plain(rest[..c].to_owned()));
                }
                let after = &rest[c + 1..];
                if let Some(end) = after.find('`') {
                    tokens.push(InlineToken::Code(after[..end].to_owned()));
                    rest = &after[end + 1..];
                } else {
                    tokens.push(InlineToken::Plain(rest[c..].to_owned()));
                    break;
                }
            }
            (Some(c), None) => {
                if c > 0 {
                    tokens.push(InlineToken::Plain(rest[..c].to_owned()));
                }
                let after = &rest[c + 1..];
                if let Some(end) = after.find('`') {
                    tokens.push(InlineToken::Code(after[..end].to_owned()));
                    rest = &after[end + 1..];
                } else {
                    tokens.push(InlineToken::Plain(rest[c..].to_owned()));
                    break;
                }
            }
            (_, Some(b)) => {
                if b > 0 {
                    tokens.push(InlineToken::Plain(rest[..b].to_owned()));
                }
                let after = &rest[b + 2..];
                if let Some(end) = after.find("**") {
                    tokens.push(InlineToken::Bold(after[..end].to_owned()));
                    rest = &after[end + 2..];
                } else {
                    tokens.push(InlineToken::Plain(rest[b..].to_owned()));
                    break;
                }
            }
            (None, None) => {
                tokens.push(InlineToken::Plain(rest.to_owned()));
                break;
            }
        }
    }
    tokens
}

#[expect(clippy::too_many_lines)]
fn render_chat_entry<V: 'static>(
    idx: usize,
    entry: &AgentChatEntry,
    on_open_diff: &Rc<AgentDiffCb>,
    on_toggle_expand: &Rc<AgentArgCb<usize>>,
    on_copy: &Rc<AgentArgCb<String>>,
    cx: &Context<V>,
) -> gpui_kit::AnyElement {
    match entry {
        AgentChatEntry::User { text, files } => div()
            .id(ElementId::Name(format!("agent-msg-{idx}").into()))
            .w_full()
            .h_flex()
            .justify_end()
            .child(
                div()
                    .max_w(px(280.0))
                    .v_flex()
                    .gap_1()
                    .px_3()
                    .py_1p5()
                    .rounded(px(14.0))
                    .bg(cx.theme().secondary)
                    .children((!files.is_empty()).then(|| {
                        div().text_xs().text_color(cx.theme().primary).child(
                            files
                                .iter()
                                .map(|p| format!("@{}", p.display()))
                                .collect::<Vec<_>>()
                                .join(" "),
                        )
                    }))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(text.clone()),
                    ),
            )
            .into_any_element(),
        AgentChatEntry::Assistant(text) => {
            let cb_copy = Rc::clone(on_copy);
            let text_owned = text.clone();
            div()
                .id(ElementId::Name(format!("agent-msg-{idx}").into()))
                .w_full()
                .v_flex()
                .gap_1()
                .py_0p5()
                .child(render_markdown_prose(text, cx))
                .child(
                    div().w_full().h_flex().items_center().gap_1().child(
                        Button::new(ElementId::Name(format!("agent-copy-{idx}").into()))
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::Copy)
                            .on_click(move |_, win, app| {
                                cb_copy(text_owned.clone(), win, app);
                            }),
                    ),
                )
                .into_any_element()
        }
        AgentChatEntry::Thought { text, collapsed } => {
            let cb = Rc::clone(on_toggle_expand);
            let line_count = text.lines().count().max(1);
            div()
                .id(ElementId::Name(format!("agent-msg-{idx}").into()))
                .w_full()
                .v_flex()
                .gap_1()
                .py_0p5()
                .cursor_pointer()
                .on_click(move |_, win, app| cb(idx, win, app))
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
                                .gap_1p5()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(Icon::new(LucideIcon::Sparkles).xsmall())
                                .child(format!("Thought · {line_count} line(s)")),
                        )
                        .child(
                            Icon::new(if *collapsed {
                                IconName::ChevronRight
                            } else {
                                IconName::ChevronDown
                            })
                            .xsmall()
                            .text_color(cx.theme().muted_foreground),
                        ),
                )
                .children((!*collapsed).then(|| {
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(text.clone())
                }))
                .into_any_element()
        }
        AgentChatEntry::ToolCall {
            name,
            summary,
            ok,
            output,
            expanded,
            diff,
            ..
        } => {
            let (status_label, status_color) = match ok {
                None => ("Running", cx.theme().primary),
                Some(true) => ("Done", cx.theme().success),
                Some(false) => ("Error", cx.theme().danger),
            };
            let expand_cb = Rc::clone(on_toggle_expand);
            let diff_btn = diff.clone().map(|(rel, before, after)| {
                let cb = Rc::clone(on_open_diff);
                Button::new(ElementId::Name(format!("agent-diff-{idx}").into()))
                    .ghost()
                    .xsmall()
                    .label("Diff")
                    .on_click(move |_, win, app| {
                        cb(rel.clone(), before.clone(), after.clone(), win, app);
                    })
            });
            div()
                .id(ElementId::Name(format!("agent-msg-{idx}").into()))
                .w_full()
                .v_flex()
                .gap_1()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .cursor_pointer()
                .on_click(move |_, win, app| expand_cb(idx, win, app))
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .min_w_0()
                                .flex_1()
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(div().size(px(6.0)).rounded_full().bg(status_color))
                                .child(div().truncate().child(if summary.is_empty() {
                                    name.clone()
                                } else {
                                    format!("{name} · {summary}")
                                })),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .children(diff_btn)
                                .child(
                                    div().text_xs().text_color(status_color).child(status_label),
                                ),
                        ),
                )
                .children((*expanded && !output.is_empty()).then(|| {
                    div()
                        .pt_1()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(output.clone())
                }))
                .into_any_element()
        }
        AgentChatEntry::Error(err) => div()
            .id(ElementId::Name(format!("agent-msg-{idx}").into()))
            .w_full()
            .p_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().danger)
            .text_xs()
            .text_color(cx.theme().danger)
            .child(err.clone())
            .into_any_element(),
    }
}

fn render_running_indicator<V: 'static>(
    pulse_tick: u64,
    started_epoch: Option<u64>,
    active_tool: Option<&str>,
    cx: &Context<V>,
) -> impl IntoElement {
    let dots = match pulse_tick % 4 {
        0 => "",
        1 => ".",
        2 => "..",
        _ => "...",
    };
    let mut dot_color = cx.theme().primary;
    dot_color.a = if (pulse_tick / 2) % 2 == 0 { 1.0 } else { 0.35 };
    let elapsed = started_epoch.map_or(0, |s| now_epoch_secs().saturating_sub(s));
    let label = match active_tool {
        Some(tool) => format!("Running {tool}{dots}"),
        None => format!("Thinking{dots}"),
    };

    div()
        .w_full()
        .h_flex()
        .items_center()
        .justify_between()
        .px_2()
        .py_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(div().size(px(7.0)).rounded_full().bg(dot_color))
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(label),
                ),
        )
        .children((elapsed > 0).then(|| {
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(format!("{elapsed}s"))
        }))
}

/// Kind of entry displayed in the `@` mention popover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MentionItemKind {
    /// `@diagnostics` compiler errors & warnings.
    Diagnostics,
    /// `@selection` active editor excerpt.
    Selection,
    /// `@git` working-tree git diff.
    Git,
    /// `@skill:<name>` workspace or built-in skill.
    Skill(String),
    /// Workspace file path.
    File(PathBuf),
}

/// Single-line row entry for the `@` mention popover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionItem {
    /// Entry kind for dispatch on click / Enter / Tab.
    pub kind: MentionItemKind,
    /// Group header (`"Browse"`, `"Rules & Skills"`, `"Files"`).
    pub section: &'static str,
    /// Primary bold label.
    pub title: String,
    /// Compact 1-line muted subtitle.
    pub subtitle: String,
}

fn match_rank(text: &str, needle: &str) -> Option<u8> {
    if needle.is_empty() {
        return Some(0);
    }
    let lower = text.to_ascii_lowercase();
    if lower == needle {
        Some(0)
    } else if lower.starts_with(needle) {
        Some(1)
    } else if lower.contains(needle) {
        Some(2)
    } else {
        None
    }
}

/// Returns filtered and ranked `@` mention entries so index `0` is the best match.
pub fn filtered_mention_items(
    query: &str,
    workspace_files: &[PathBuf],
    skills: &[AgentSkill],
) -> Vec<MentionItem> {
    let needle = query.trim().to_ascii_lowercase();
    let mut ranked: Vec<(u8, u8, MentionItem)> = Vec::new();

    let builtins = [
        (
            "diagnostics",
            "Compiler errors & warnings",
            MentionItemKind::Diagnostics,
        ),
        (
            "selection",
            "Active editor excerpt",
            MentionItemKind::Selection,
        ),
        ("git", "Working-tree git diff", MentionItemKind::Git),
    ];
    for (title, subtitle, kind) in builtins {
        if let Some(rank) = match_rank(title, &needle) {
            ranked.push((
                rank,
                0,
                MentionItem {
                    kind,
                    section: "Browse",
                    title: title.to_owned(),
                    subtitle: subtitle.to_owned(),
                },
            ));
        }
    }

    for skill in skills {
        let rank = match_rank(&skill.name, &needle)
            .or_else(|| match_rank(&skill.description, &needle).map(|r| r.saturating_add(1)));
        if let Some(rank) = rank {
            let one_line = skill
                .description
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_owned();
            ranked.push((
                rank,
                1,
                MentionItem {
                    kind: MentionItemKind::Skill(skill.name.clone()),
                    section: "Rules & Skills",
                    title: skill.name.clone(),
                    subtitle: one_line,
                },
            ));
        }
    }

    let mut file_matches: Vec<(u8, &PathBuf)> = workspace_files
        .iter()
        .filter_map(|path| {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            let full = path.to_string_lossy();
            let rank =
                match_rank(&name, &needle).or_else(|| match_rank(&full, &needle).map(|r| r + 1));
            rank.map(|r| (r, path))
        })
        .collect();
    file_matches.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    for (rank, path) in file_matches.into_iter().take(8) {
        let title = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let subtitle = path.to_string_lossy().into_owned();
        ranked.push((
            rank,
            2,
            MentionItem {
                kind: MentionItemKind::File(path.clone()),
                section: "Files",
                title,
                subtitle,
            },
        ));
    }

    if !needle.is_empty() {
        ranked.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.title.cmp(&b.2.title))
        });
    }

    ranked.into_iter().map(|(_, _, item)| item).collect()
}

/// Built-in and ACP slash commands filtered and ranked for the `/` popover.
pub fn filtered_slash_commands<'a>(
    query: &str,
    acp_commands: &'a [AcpSlashCommand],
) -> Vec<(&'a str, &'a str, bool)> {
    const BUILTINS: [(&str, &str); 5] = [
        ("compact", "Compact thread history into summary"),
        ("clear", "Clear messages in current thread"),
        ("new", "Start a new conversation thread"),
        ("write", "Switch to Write mode (autonomous edits)"),
        ("ask", "Switch to Ask mode (read-only)"),
    ];
    let needle = query.trim().to_ascii_lowercase();
    let mut ranked: Vec<(u8, (&'a str, &'a str, bool))> = Vec::new();
    for cmd in acp_commands {
        if let Some(rank) = match_rank(&cmd.name, &needle) {
            ranked.push((rank, (cmd.name.as_str(), cmd.description.as_str(), true)));
        }
    }
    for (name, desc) in BUILTINS {
        if let Some(rank) = match_rank(name, &needle) {
            ranked.push((rank, (name, desc, false)));
        }
    }
    if !needle.is_empty() {
        ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.0.cmp(b.1.0)));
    }
    ranked.into_iter().map(|(_, item)| item).collect()
}

#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
fn render_mention_popover<V: 'static>(
    query: &str,
    selected_idx: usize,
    workspace_files: &[PathBuf],
    skills: &[AgentSkill],
    on_attach: &Rc<AgentArgCb<PathBuf>>,
    on_toggle_diag: &Rc<AgentClickCb>,
    on_toggle_sel: &Rc<AgentClickCb>,
    on_toggle_git: &Rc<AgentClickCb>,
    on_toggle_skill: &Rc<AgentArgCb<String>>,
    cx: &Context<V>,
) -> impl IntoElement {
    let items = filtered_mention_items(query, workspace_files, skills);
    let active_idx = selected_idx.min(items.len().saturating_sub(1));

    let mut box_el = div()
        .id("agent-mention-popover")
        .w_full()
        .max_h(px(260.0))
        .overflow_y_scrollbar()
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_md();

    if items.is_empty() {
        return box_el.child(
            div()
                .px_2()
                .py_1p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("No matching context, skills, or files"),
        );
    }

    let mut current_section: Option<&'static str> = None;
    for (idx, item) in items.into_iter().enumerate() {
        if current_section != Some(item.section) {
            current_section = Some(item.section);
            box_el = box_el.child(
                div()
                    .px_2()
                    .pt_1()
                    .pb_0p5()
                    .text_color(cx.theme().muted_foreground)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(11.0))
                    .child(item.section),
            );
        }

        let icon = match &item.kind {
            MentionItemKind::Diagnostics => LucideIcon::Bug,
            MentionItemKind::Selection | MentionItemKind::File(_) => LucideIcon::FileText,
            MentionItemKind::Git => LucideIcon::GitBranch,
            MentionItemKind::Skill(_) => LucideIcon::Sparkles,
        };
        let is_selected = idx == active_idx;

        let mut row = div()
            .id(ElementId::Name(format!("agent-mention-item-{idx}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(cx.theme().radius)
            .text_xs()
            .cursor_pointer()
            .hover(|s| s.bg(cx.theme().secondary))
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(if is_selected {
                        cx.theme().foreground
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(Icon::new(icon).xsmall()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().popover_foreground)
                    .child(item.title),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .child(item.subtitle),
            );
        if is_selected {
            row = row.bg(cx.theme().secondary);
        }

        row = match item.kind {
            MentionItemKind::Diagnostics => {
                let cb = Rc::clone(on_toggle_diag);
                row.on_click(move |ev, win, app| cb(ev, win, app))
            }
            MentionItemKind::Selection => {
                let cb = Rc::clone(on_toggle_sel);
                row.on_click(move |ev, win, app| cb(ev, win, app))
            }
            MentionItemKind::Git => {
                let cb = Rc::clone(on_toggle_git);
                row.on_click(move |ev, win, app| cb(ev, win, app))
            }
            MentionItemKind::Skill(name) => {
                let cb = Rc::clone(on_toggle_skill);
                row.on_click(move |_, win, app| cb(name.clone(), win, app))
            }
            MentionItemKind::File(path) => {
                let cb = Rc::clone(on_attach);
                row.on_click(move |_, win, app| cb(path.clone(), win, app))
            }
        };

        box_el = box_el.child(row);
    }
    box_el
}

fn render_slash_popover<V: 'static>(
    query: &str,
    selected_idx: usize,
    acp_commands: &[AcpSlashCommand],
    on_run_slash: &Rc<AgentArgCb<String>>,
    cx: &Context<V>,
) -> impl IntoElement {
    let items = filtered_slash_commands(query, acp_commands);
    let active_idx = selected_idx.min(items.len().saturating_sub(1));

    let mut box_el = div()
        .id("agent-slash-popover")
        .w_full()
        .max_h(px(220.0))
        .overflow_y_scrollbar()
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_md();

    if items.is_empty() {
        return box_el.child(
            div()
                .px_2()
                .py_1p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("No matching commands"),
        );
    }

    for (idx, (name, desc, is_acp)) in items.into_iter().enumerate() {
        let cb = Rc::clone(on_run_slash);
        let name_owned = name.to_owned();
        let is_selected = idx == active_idx;
        let icon = if is_acp {
            LucideIcon::Sparkles
        } else {
            match name {
                "compact" => LucideIcon::ListTodo,
                "clear" => LucideIcon::Square,
                "new" => LucideIcon::Bot,
                "write" => LucideIcon::Terminal,
                "ask" => LucideIcon::Info,
                _ => LucideIcon::Activity,
            }
        };
        let mut row = div()
            .id(ElementId::Name(format!("agent-slash-item-{idx}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(cx.theme().radius)
            .text_xs()
            .cursor_pointer()
            .hover(|s| s.bg(cx.theme().secondary))
            .on_click(move |_, win, app| cb(name_owned.clone(), win, app))
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(if is_selected {
                        cx.theme().foreground
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(Icon::new(icon).xsmall()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if is_acp {
                        cx.theme().primary
                    } else {
                        cx.theme().popover_foreground
                    })
                    .child(name.to_owned()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .child(desc.to_owned()),
            );
        if is_selected {
            row = row.bg(cx.theme().secondary);
        }
        box_el = box_el.child(row);
    }

    box_el
}

fn render_context_meter<V: 'static>(
    thread: &AgentThread,
    provider: AgentProviderKind,
    on_compact: AgentClickCb,
    cx: &Context<V>,
) -> impl IntoElement {
    let total = thread.input_tokens + thread.output_tokens;
    let limit = provider.context_window_tokens().max(1);
    #[expect(clippy::cast_precision_loss)]
    let pct = ((total as f32 / limit as f32) * 100.0).clamp(1.0, 100.0);

    div()
        .w_full()
        .px_3()
        .py_1()
        .h_flex()
        .items_center()
        .justify_between()
        .gap_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .flex_1()
                .child(
                    div()
                        .w(px(64.0))
                        .h(px(4.0))
                        .rounded_full()
                        .bg(cx.theme().muted)
                        .child(
                            div()
                                .h_full()
                                .w(px((pct / 100.0) * 64.0))
                                .rounded_full()
                                .bg(if pct > 80.0 {
                                    cx.theme().warning
                                } else {
                                    cx.theme().primary
                                }),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "↑{} ↓{} ({:.0}%)",
                            thread.input_tokens, thread.output_tokens, pct
                        )),
                ),
        )
        .child(
            Button::new("agent-compact-thread")
                .ghost()
                .xsmall()
                .label("Compact")
                .on_click(on_compact),
        )
}

#[expect(clippy::too_many_lines)]
fn render_acp_mode_picker_popover<V: 'static>(
    modes: &[AcpModeInfo],
    current_mode_id: Option<&str>,
    config_options: &[AcpConfigOption],
    on_select_mode: &Rc<AgentArgCb<String>>,
    on_set_config_option: &Rc<AgentConfigOptionCb>,
    cx: &Context<V>,
) -> impl IntoElement {
    struct ModeEntry {
        id: String,
        name: String,
        desc: Option<String>,
        active: bool,
        cfg_id: Option<String>,
    }

    let mode_cfg = config_options
        .iter()
        .find(|o| o.id == "mode" || o.category.as_deref() == Some("mode"));

    let entries: Vec<ModeEntry> = if let Some(opt) = mode_cfg {
        opt.options
            .iter()
            .map(|v| ModeEntry {
                id: v.value.clone(),
                name: v.name.clone(),
                desc: None,
                active: opt.current_value == v.value,
                cfg_id: Some(opt.id.clone()),
            })
            .collect()
    } else {
        modes
            .iter()
            .map(|m| ModeEntry {
                id: m.id.clone(),
                name: m.name.clone(),
                desc: m.description.clone(),
                active: current_mode_id == Some(m.id.as_str()),
                cfg_id: None,
            })
            .collect()
    };

    let mut box_el = div()
        .id("agent-acp-mode-picker-popover")
        .w(px(260.0))
        .max_h(px(260.0))
        .overflow_y_scrollbar()
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_md()
        .child(
            div()
                .px_2()
                .py_1()
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child("Mode"),
        );

    for (idx, entry) in entries.into_iter().enumerate() {
        let icon = if entry.id.eq_ignore_ascii_case("plan") {
            LucideIcon::ListTodo
        } else if entry.id.eq_ignore_ascii_case("auto") || entry.id.eq_ignore_ascii_case("code") {
            LucideIcon::Sparkles
        } else {
            LucideIcon::Terminal
        };
        let mut row = div()
            .id(ElementId::Name(format!("agent-acp-mode-item-{idx}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded(cx.theme().radius)
            .text_xs()
            .cursor_pointer()
            .hover(|s| s.bg(cx.theme().secondary))
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(if entry.active {
                        cx.theme().foreground
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(Icon::new(icon).xsmall()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().popover_foreground)
                            .child(entry.name),
                    )
                    .children(entry.desc.filter(|d| !d.trim().is_empty()).map(|d| {
                        div()
                            .text_size(px(11.0))
                            .text_color(cx.theme().muted_foreground)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .truncate()
                            .child(d)
                    })),
            )
            .children(entry.active.then(|| {
                div()
                    .flex_shrink_0()
                    .text_color(cx.theme().foreground)
                    .child(Icon::new(IconName::Check).xsmall())
            }));
        if entry.active {
            row = row.bg(cx.theme().secondary);
        }
        row = if let Some(cid) = entry.cfg_id {
            let cb = Rc::clone(on_set_config_option);
            let val = entry.id;
            row.on_click(move |_, win, app| cb(cid.clone(), val.clone(), win, app))
        } else {
            let cb = Rc::clone(on_select_mode);
            let val = entry.id;
            row.on_click(move |_, win, app| cb(val.clone(), win, app))
        };
        box_el = box_el.child(row);
    }

    box_el
}

fn render_model_picker_popover<V: 'static>(
    active_provider: AgentProviderKind,
    active_model: &str,
    configured_providers: &[AgentProviderKind],
    discovered_models: &[String],
    on_select: &Rc<AgentModelSelectCb>,
    on_open_settings: &Rc<AgentClickCb>,
    cx: &Context<V>,
) -> impl IntoElement {
    let mut pop = div()
        .id("agent-model-picker-popover")
        .w_full()
        .max_h(px(260.0))
        .overflow_y_scrollbar()
        .v_flex()
        .gap_1()
        .p_2()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg();

    if configured_providers.is_empty() {
        let cb = Rc::clone(on_open_settings);
        return pop
            .child(
                div()
                    .px_1p5()
                    .py_1()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No LLM API keys configured yet."),
            )
            .child(
                Button::new("agent-picker-open-settings")
                    .primary()
                    .xsmall()
                    .label("Configure in Settings → Agent")
                    .on_click(move |ev, win, app| cb(ev, win, app)),
            );
    }

    for (p_idx, provider) in configured_providers.iter().enumerate() {
        let is_active_provider = *provider == active_provider;
        pop = pop.child(
            div()
                .px_1p5()
                .pt_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if is_active_provider {
                    cx.theme().primary
                } else {
                    cx.theme().muted_foreground
                })
                .child(provider.display_name()),
        );

        let models: Vec<String> = if is_active_provider && !discovered_models.is_empty() {
            discovered_models.iter().take(6).cloned().collect()
        } else {
            provider
                .preset_models()
                .iter()
                .map(|m| (*m).to_owned())
                .collect()
        };

        for (m_idx, model_name) in models.into_iter().enumerate() {
            let selected = is_active_provider
                && (active_model == model_name
                    || (active_model.trim().is_empty() && model_name == provider.default_model()));
            let cb = Rc::clone(on_select);
            let prov = *provider;
            let m_owned = model_name.clone();
            pop = pop.child(
                div()
                    .id(ElementId::Name(
                        format!("agent-pick-model-{p_idx}-{m_idx}").into(),
                    ))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(if selected {
                        cx.theme().secondary
                    } else {
                        cx.theme().popover
                    })
                    .text_xs()
                    .text_color(cx.theme().popover_foreground)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().list_hover))
                    .on_click(move |_, win, app| cb(prov, m_owned.clone(), win, app))
                    .child(model_name)
                    .children(selected.then(|| {
                        Icon::new(IconName::Check)
                            .xsmall()
                            .text_color(cx.theme().primary)
                    })),
            );
        }
    }

    pop
}

fn model_provider_icon(model_name: &str, cx: &App) -> AnyElement {
    let lower = model_name.to_ascii_lowercase();
    if lower.contains("gemini") {
        gpui_kit::svg()
            .path(FolioIcon::Gemini.asset_path())
            .size(px(14.0))
            .flex_shrink_0()
            .into_any_element()
    } else if lower.contains("claude") {
        gpui_kit::svg()
            .path(FolioIcon::Claude.asset_path())
            .size(px(14.0))
            .flex_shrink_0()
            .into_any_element()
    } else if lower.contains("gpt") || lower.contains("openai") || lower.starts_with("o3") {
        Icon::new(FolioIcon::OpenAi)
            .xsmall()
            .text_color(cx.theme().muted_foreground)
            .into_any_element()
    } else if lower.contains("antigravity") {
        Icon::new(FolioIcon::Antigravity)
            .xsmall()
            .text_color(cx.theme().primary)
            .into_any_element()
    } else if lower.contains("orchestrator") {
        div().w(px(14.0)).into_any_element()
    } else {
        Icon::new(LucideIcon::Bot)
            .xsmall()
            .text_color(cx.theme().muted_foreground)
            .into_any_element()
    }
}

#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
fn render_acp_model_picker_popover<V: 'static>(
    models: &[AcpModelInfo],
    current_model_id: Option<&str>,
    config_options: &[AcpConfigOption],
    acp_agent_name: Option<&str>,
    acp_tier: Option<&AcpTierInfo>,
    token_usage: (u64, u64),
    acp_quota: Option<&AcpQuotaSnapshot>,
    acp_quota_loading: bool,
    hovered_model_id: Option<&str>,
    hovered_usage: bool,
    on_select: &Rc<AgentArgCb<String>>,
    on_set_config: &Rc<AgentConfigOptionCb>,
    on_hover_model: &Rc<AgentArgCb<Option<String>>>,
    on_hover_usage: &Rc<AgentArgCb<bool>>,
    on_open_url: &Rc<AgentArgCb<String>>,
    cx: &Context<V>,
) -> impl IntoElement {
    let model_opt = config_options
        .iter()
        .find(|o| o.id == "model" || o.category.as_deref() == Some("model"));
    let thought_opt = config_options
        .iter()
        .find(|o| o.id == "thought_level" || o.category.as_deref() == Some("thought_level"));
    let active_thought_label = thought_opt.and_then(|t| {
        t.options
            .iter()
            .find(|o| o.value == t.current_value)
            .map(|o| o.name.as_str())
    });

    let mut pop = div()
        .id("agent-acp-model-picker-popover")
        .w_full()
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .child(
            div()
                .px_2()
                .py_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child("Model"),
        );

    let mut model_rows = div()
        .id("agent-acp-model-rows")
        .w_full()
        .max_h(px(260.0))
        .overflow_y_scrollbar()
        .v_flex()
        .gap_0p5();

    if let Some(m_opt) = model_opt {
        for (idx, opt) in m_opt.options.iter().enumerate() {
            let selected = m_opt.current_value == opt.value;
            let is_hovered = !hovered_usage && hovered_model_id == Some(opt.value.as_str());
            let set_cb = Rc::clone(on_set_config);
            let hover_cb = Rc::clone(on_hover_model);
            let cfg_id = m_opt.id.clone();
            let val = opt.value.clone();
            let hover_val = opt.value.clone();

            model_rows = model_rows.child(
                div()
                    .id(ElementId::Name(format!("agent-acp-cfg-model-{idx}").into()))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .bg(if is_hovered {
                        cx.theme().list_hover
                    } else if selected {
                        cx.theme().secondary
                    } else {
                        cx.theme().popover
                    })
                    .text_xs()
                    .text_color(cx.theme().popover_foreground)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().list_hover))
                    .on_hover(move |hovered, win, app| {
                        if *hovered {
                            hover_cb(Some(hover_val.clone()), win, app);
                        }
                    })
                    .on_click(move |_, win, app| set_cb(cfg_id.clone(), val.clone(), win, app))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .flex_1()
                            .child(model_provider_icon(&opt.name, cx))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(if selected {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .child(opt.name.clone()),
                            )
                            .children(active_thought_label.map(|t_lbl| {
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(t_lbl.to_owned())
                            })),
                    )
                    .child(if thought_opt.is_some() {
                        Icon::new(IconName::ChevronRight)
                            .xsmall()
                            .text_color(cx.theme().muted_foreground)
                            .into_any_element()
                    } else if selected {
                        Icon::new(IconName::Check)
                            .xsmall()
                            .text_color(cx.theme().primary)
                            .into_any_element()
                    } else {
                        div().w(px(12.0)).into_any_element()
                    }),
            );
        }
    } else {
        for (idx, model) in models.iter().enumerate() {
            let selected = current_model_id == Some(model.model_id.as_str());
            let cb = Rc::clone(on_select);
            let id_owned = model.model_id.clone();
            model_rows = model_rows.child(
                div()
                    .id(ElementId::Name(
                        format!("agent-acp-pick-model-{idx}").into(),
                    ))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .bg(if selected {
                        cx.theme().secondary
                    } else {
                        cx.theme().popover
                    })
                    .text_xs()
                    .text_color(cx.theme().popover_foreground)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().list_hover))
                    .on_click(move |_, win, app| cb(id_owned.clone(), win, app))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .flex_1()
                            .child(model_provider_icon(&model.name, cx))
                            .child(div().truncate().child(model.name.clone())),
                    )
                    .children(selected.then(|| {
                        Icon::new(IconName::Check)
                            .xsmall()
                            .text_color(cx.theme().primary)
                    })),
            );
        }
    }

    pop = pop
        .child(model_rows)
        .child(div().w_full().h(px(1.0)).my_1().bg(cx.theme().border))
        .child({
            let hover_u_cb = Rc::clone(on_hover_usage);
            div()
                .id("agent-acp-view-usage-row")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .bg(if hovered_usage {
                    cx.theme().list_hover
                } else {
                    cx.theme().popover
                })
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().list_hover))
                .on_hover(move |hovered, win, app| {
                    if *hovered {
                        hover_u_cb(true, win, app);
                    }
                })
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(LucideIcon::Activity)
                                .xsmall()
                                .text_color(cx.theme().muted_foreground),
                        )
                        .child("View Usage"),
                )
                .child(
                    Icon::new(IconName::ChevronRight)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground),
                )
        })
        .child(if let Some(tier) = acp_tier {
            let upgrade_btn = tier.upgrade_uri.as_ref().map(|uri| {
                let cb = Rc::clone(on_open_url);
                let url = uri.clone();
                Button::new("agent-acp-upgrade-tier")
                    .outline()
                    .xsmall()
                    .label("Upgrade")
                    .on_click(move |_, win, app| cb(url.clone(), win, app))
            });
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .pt_1()
                .pb_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().popover_foreground)
                        .truncate()
                        .child(tier.name.clone()),
                )
                .children(upgrade_btn)
                .into_any_element()
        } else {
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2()
                .pt_1()
                .pb_0p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(acp_agent_name.unwrap_or("ACP Agent").to_owned())
                .child("ACP")
                .into_any_element()
        });

    let (submenu, submenu_top, submenu_width): (Option<AnyElement>, Option<f32>, f32) =
        if hovered_usage {
            (
                Some(render_acp_usage_submenu(
                    token_usage,
                    acp_quota,
                    acp_quota_loading,
                    cx,
                )),
                None,
                290.0,
            )
        } else if let (Some(h_model_id), Some(t_opt)) = (hovered_model_id, thought_opt) {
            let row_idx = model_opt
                .and_then(|m| m.options.iter().position(|o| o.value == h_model_id))
                .unwrap_or(0);
            #[expect(clippy::cast_precision_loss)]
            let top_px = 30.0 + (row_idx as f32) * 28.0;
            (
                Some(render_acp_thinking_effort_submenu(
                    h_model_id,
                    model_opt,
                    t_opt,
                    on_set_config,
                    cx,
                )),
                Some(top_px),
                210.0,
            )
        } else {
            (None, None, 210.0)
        };

    div()
        .id("agent-acp-model-picker-wrapper")
        .relative()
        .w_full()
        .child(pop)
        .children(submenu.map(|sub| {
            let mut slot = div()
                .absolute()
                .right_full()
                .mr_1p5()
                .w(px(submenu_width))
                .occlude()
                .child(sub);
            if let Some(top_px) = submenu_top {
                slot = slot.top(px(top_px));
            } else {
                slot = slot.bottom(px(26.0));
            }
            slot
        }))
}

fn render_acp_thinking_effort_submenu<V: 'static>(
    hovered_model_id: &str,
    model_opt: Option<&AcpConfigOption>,
    thought_opt: &AcpConfigOption,
    on_set_config: &Rc<AgentConfigOptionCb>,
    cx: &Context<V>,
) -> AnyElement {
    let active_model_matches = model_opt.is_some_and(|m| m.current_value == hovered_model_id);
    let mut card = div()
        .id("agent-acp-thinking-submenu")
        .w_full()
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2()
                .py_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child("Thinking effort")
                .child(Icon::new(LucideIcon::Info).xsmall()),
        );

    for (idx, opt) in thought_opt.options.iter().enumerate() {
        let selected = active_model_matches && thought_opt.current_value == opt.value;
        let cb = Rc::clone(on_set_config);
        let thought_cfg_id = thought_opt.id.clone();
        let thought_val = opt.value.clone();
        let model_switch = model_opt.and_then(|m| {
            (m.current_value != hovered_model_id)
                .then(|| (m.id.clone(), hovered_model_id.to_owned()))
        });
        card = card.child(
            div()
                .id(ElementId::Name(format!("agent-acp-thought-{idx}").into()))
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .bg(if selected {
                    cx.theme().secondary
                } else {
                    cx.theme().popover
                })
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().list_hover))
                .on_click(move |_, win, app| {
                    if let Some((m_cfg_id, m_val)) = &model_switch {
                        cb(m_cfg_id.clone(), m_val.clone(), win, app);
                    }
                    cb(thought_cfg_id.clone(), thought_val.clone(), win, app);
                })
                .child(opt.name.clone())
                .children(selected.then(|| {
                    Icon::new(IconName::Check)
                        .xsmall()
                        .text_color(cx.theme().primary)
                })),
        );
    }

    card.into_any_element()
}

#[expect(clippy::too_many_lines)]
fn render_acp_usage_submenu<V: 'static>(
    (input_tokens, output_tokens): (u64, u64),
    acp_quota: Option<&AcpQuotaSnapshot>,
    acp_quota_loading: bool,
    cx: &Context<V>,
) -> AnyElement {
    let total_tokens = input_tokens.saturating_add(output_tokens);
    let mut card = div()
        .id("agent-acp-usage-submenu")
        .w_full()
        .v_flex()
        .gap_2()
        .p_2p5()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child("Usage"),
        );

    if let Some(quota) = acp_quota.filter(|q| !q.groups.is_empty()) {
        for group in &quota.groups {
            let mut g_col = div().v_flex().gap_1p5().child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().popover_foreground)
                    .child(group.name.clone()),
            );
            for bucket in &group.buckets {
                let pct_f = (bucket.remaining_fraction * 100.0).clamp(0.0, 100.0);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    clippy::cast_precision_loss
                )]
                let (pct, fill_w) = {
                    let p = pct_f.round() as u32;
                    (p, (p as f32 / 100.0) * 32.0)
                };
                let window_label = match bucket.window.as_str() {
                    "weekly" => "Weekly limit",
                    "5h" => "5h limit",
                    _ => bucket.name.as_str(),
                };
                let reset_line = bucket
                    .reset_time
                    .as_deref()
                    .and_then(format_reset_countdown)
                    .map(|rel| format!("Resets in {rel}"));
                g_col = g_col.child(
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
                                        .text_color(cx.theme().muted_foreground)
                                        .child(window_label.to_owned()),
                                )
                                .children(reset_line.map(|line| {
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(line)
                                })),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("{pct}% left")),
                                )
                                .child(
                                    div()
                                        .w(px(32.0))
                                        .h(px(6.0))
                                        .rounded_full()
                                        .bg(cx.theme().secondary)
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .w(px(fill_w))
                                                .h_full()
                                                .rounded_full()
                                                .bg(cx.theme().success),
                                        ),
                                ),
                        ),
                );
            }
            card = card.child(g_col);
        }
    } else if acp_quota_loading {
        card = card.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Loading account usage..."),
        );
    } else {
        card = card.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Account quota limits are not exposed by this agent."),
        );
    }

    if total_tokens > 0 {
        card = card
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child(
                div()
                    .h_flex()
                    .justify_between()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Session tokens")
                    .child(format!("{total_tokens}")),
            );
    }

    card.into_any_element()
}
