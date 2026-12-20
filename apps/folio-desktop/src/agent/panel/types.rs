//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::collections::BTreeSet;
use std::path::PathBuf;

use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::skills::AgentSkill;
use folio_agent::infrastructure::threads::{
    ExternalAgentSpec, ThreadKind, ThreadStore, now_epoch_secs,
};
use folio_agent::infrastructure::tools::{AgentMode, CheckpointSnapshot};
use folio_extensions::infrastructure::acp_registry::{
    AcpAuthMethod, AcpConfigOption, AcpModeInfo, AcpModelInfo, AcpPlanEntry, AcpQuotaSnapshot,
    AcpRegistryAgent, AcpServerCapabilities, AcpSessionSummary, AcpSlashCommand, AcpTierInfo,
};
use gpui_kit::{
    App, ClickEvent, SharedString, Window,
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
    /// Pending ACP workspace trust prompt `(agent_name, workspace_path)`.
    pub acp_trust_prompt: Option<(String, String)>,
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
    /// Temporary threads (such as auth/trust terminals) that should not persist in Threads history.
    pub ephemeral: bool,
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
            acp_trust_prompt: None,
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
            ephemeral: false,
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
    /// Installed version strings keyed by ACP Registry agent ID.
    pub installed_acp_versions: std::collections::BTreeMap<String, String>,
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
            installed_acp_versions: std::collections::BTreeMap::new(),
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
    /// Toggle the workspace Skills popover above the composer.
    pub toggle_skills_popover: AgentClickCb,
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
    /// Cancel a hung ACP connection or authentication attempt.
    pub cancel_acp_connect: AgentClickCb,
    /// Open the ACP CLI in a terminal to trust the active workspace and mark it trusted in Folio.
    pub trust_acp_workspace_terminal: AgentClickCb,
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
    /// Send `Ctrl+C` (`0x03`) to the active terminal thread PTY.
    pub send_terminal_ctrl_c: AgentClickCb,
    /// Restart the active terminal thread PTY.
    pub restart_terminal_thread: AgentClickCb,
}

