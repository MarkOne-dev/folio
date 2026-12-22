use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Supported interface theme modes persisted in user settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    /// Light appearance.
    Light,
    /// Dark appearance.
    #[default]
    Dark,
}

/// Supported interface language codes persisted in user settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LocalePreference {
    /// English (`en`).
    #[default]
    En,
    /// Spanish (`es`).
    Es,
}

/// Placement policy for title-bar window control buttons (minimize, maximize, close).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowControlsLayout {
    /// Follow the host platform and desktop environment defaults.
    #[default]
    Auto,
    /// Force window controls on the top-right of the title bar.
    Right,
    /// Force window controls on the top-left of the title bar.
    Left,
    /// Hide title-bar window controls on Windows and Linux.
    Off,
}

/// General appearance and localization settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[expect(clippy::struct_excessive_bools)]
pub struct GeneralConfig {
    /// Active UI language.
    pub locale: LocalePreference,
    /// Active UI theme mode (`light` or `dark`).
    pub theme: ThemePreference,
    /// Optional named theme loaded from `ThemeRegistry` (e.g. `Catppuccin Mocha`, `Tokyo Night`).
    pub theme_name: Option<String>,
    /// Optional installed Zed Icon Theme extension ID (e.g. `catppuccin-icons`).
    pub icon_theme: Option<String>,
    /// Optional variant name inside the active Zed Icon Theme (e.g. `Catppuccin Mocha`).
    pub icon_theme_variant: Option<String>,
    /// Optional interface font family (`None` = system/theme default).
    pub ui_font_family: Option<String>,
    /// Base UI font size in logical pixels (maps to GPUI `rem_size`).
    pub ui_font_size_px: u16,
    /// UI font weight (100–900).
    pub ui_font_weight: u16,
    /// Reopen the most recent workspace automatically on launch.
    pub restore_last_workspace: bool,
    /// Whether the first-run onboarding wizard has been completed or skipped.
    #[serde(default)]
    pub onboarding_completed: bool,
    /// Trust all workspaces automatically without Restricted Mode prompts (like Zed's `trust_all_worktrees`).
    #[serde(default)]
    pub trust_all_workspaces: bool,
    /// Prompt with a non-blocking notification when opening a file whose LSP is not installed.
    #[serde(default = "default_true")]
    pub suggest_missing_lsp: bool,
    /// Language/LSP keys dismissed with "Don't ask again" for missing-LSP prompts.
    #[serde(default)]
    pub ignored_lsp_suggestions: Vec<String>,
    /// Ordered list of recently opened workspace directories (most recent first).
    #[serde(default)]
    pub recent_workspaces: Vec<PathBuf>,
    /// Show Zed-style inline Git blame on the active cursor line and status bar.
    #[serde(default = "default_true")]
    pub inline_blame_enabled: bool,
    /// Title-bar window controls placement policy (`auto`, `right`, `left`, `off`).
    #[serde(default)]
    pub window_controls_layout: WindowControlsLayout,
    /// Check GitHub Releases automatically in the background for newer Folio versions.
    #[serde(default = "default_true")]
    pub auto_update_enabled: bool,
}

impl GeneralConfig {
    /// Maximum number of recent workspaces persisted in settings.
    pub const MAX_RECENT_WORKSPACES: usize = 12;

    /// Records `path` as the most recently opened workspace, deduplicating and capping the list.
    pub fn record_recent_workspace(&mut self, path: &Path) {
        self.recent_workspaces.retain(|existing| existing != path);
        self.recent_workspaces.insert(0, path.to_path_buf());
        self.recent_workspaces.truncate(Self::MAX_RECENT_WORKSPACES);
    }
}

const fn default_true() -> bool {
    true
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            locale: LocalePreference::default(),
            theme: ThemePreference::default(),
            theme_name: None,
            icon_theme: None,
            icon_theme_variant: None,
            ui_font_family: None,
            ui_font_size_px: 16,
            ui_font_weight: 400,
            restore_last_workspace: true,
            onboarding_completed: false,
            trust_all_workspaces: false,
            suggest_missing_lsp: true,
            ignored_lsp_suggestions: Vec::new(),
            recent_workspaces: Vec::new(),
            inline_blame_enabled: true,
            window_controls_layout: WindowControlsLayout::default(),
            auto_update_enabled: true,
        }
    }
}

/// Automatic file saving strategy in the editor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoSaveMode {
    /// Manual save only (`Ctrl+S`).
    Off,
    /// Save automatically after a short pause without typing.
    #[default]
    AfterDelay,
    /// Save automatically when switching tabs or leaving the active editor.
    OnFocusChange,
    /// Save automatically when the application window loses focus.
    OnWindowChange,
}

/// Editor behavior and typography settings.
#[expect(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorConfig {
    /// Wrap long lines inside the viewport.
    pub soft_wrap: bool,
    /// Optional editor font family (`None` = default monospace).
    pub font_family: Option<String>,
    /// Editor font size in logical pixels.
    pub font_size_px: u16,
    /// Editor font weight (100–900).
    pub font_weight: u16,
    /// Editor line height preset (`compact`, `comfortable`, `spacious`).
    pub line_height: String,
    /// Show line number gutter.
    pub show_line_numbers: bool,
    /// Legacy boolean auto-save flag kept for backwards-compatible TOML loading.
    pub auto_save: bool,
    /// Auto-save strategy (`off`, `after_delay`, `on_focus_change`, `on_window_change`).
    pub auto_save_mode: AutoSaveMode,
    /// Debounce delay in milliseconds when `auto_save_mode` is `after_delay`.
    pub auto_save_delay_ms: u32,
    /// Number of spaces per indentation tab stop.
    pub tab_size: u8,
    /// Enable AI inline edit prediction while editing documents.
    pub edit_prediction_enabled: bool,
    /// Optional provider override for edit prediction (`None` = use active agent provider).
    pub edit_prediction_provider: Option<String>,
    /// Optional model override for edit prediction (`None` = provider default fast model).
    pub edit_prediction_model: Option<String>,
    /// Debounce delay in milliseconds before requesting an edit prediction.
    pub edit_prediction_delay_ms: u32,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            soft_wrap: true,
            font_family: None,
            font_size_px: 14,
            font_weight: 400,
            line_height: "comfortable".to_owned(),
            show_line_numbers: true,
            auto_save: true,
            auto_save_mode: AutoSaveMode::AfterDelay,
            auto_save_delay_ms: 500,
            tab_size: 4,
            edit_prediction_enabled: false,
            edit_prediction_provider: None,
            edit_prediction_model: None,
            edit_prediction_delay_ms: 450,
        }
    }
}

impl EditorConfig {
    /// Returns the effective auto-save mode, honoring legacy `auto_save = true` configs.
    #[must_use]
    pub const fn effective_auto_save_mode(&self) -> AutoSaveMode {
        if !matches!(self.auto_save_mode, AutoSaveMode::Off) {
            self.auto_save_mode
        } else if self.auto_save {
            AutoSaveMode::AfterDelay
        } else {
            AutoSaveMode::Off
        }
    }
}

/// Preview pane placement and synchronization mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewModePreference {
    /// Single preview pane that automatically tracks the focused editor pane.
    #[default]
    FollowFocus,
    /// Preview opens as an independent draggable tab inside any split pane.
    IndependentTabs,
}

/// Live preview panel settings.
#[expect(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PreviewConfig {
    /// Whether preview follows the focused pane or opens as independent draggable tabs.
    pub mode: PreviewModePreference,
    /// Open the split preview pane automatically.
    pub open_by_default: bool,
    /// Recompile documents automatically while editing.
    pub auto_compile: bool,
    /// Debounce interval before triggering background compilation (milliseconds).
    pub debounce_ms: u32,
    /// Synchronize vertical scroll between editor and preview.
    pub sync_scroll: bool,
    /// Compile and display raw ```` ```{=typst} ```` blocks inside Markdown.
    pub render_typst_blocks: bool,
    /// Render raw ```` ```{=html} ```` blocks inside Markdown.
    pub render_html_blocks: bool,
    /// Download and cache remote `http(s)` images referenced in Markdown.
    pub fetch_remote_images: bool,
    /// Strip Pandoc image attribute blocks (`{width=65%}`) in the preview.
    pub strip_pandoc_image_attrs: bool,
    /// Optional font family used in the live preview renderer (`None` = theme default).
    pub font_family: Option<String>,
    /// Optional font family for code blocks in Markdown preview (`None` = editor font).
    pub code_font_family: Option<String>,
    /// Base font size in logical pixels for the live Markdown preview.
    pub font_size_px: u16,
    /// Heading font weight in Markdown preview (100–900).
    pub heading_font_weight: u16,
}

impl Default for PreviewConfig {
    fn default() -> Self {
        Self {
            mode: PreviewModePreference::FollowFocus,
            open_by_default: true,
            auto_compile: true,
            debounce_ms: 100,
            sync_scroll: true,
            render_typst_blocks: true,
            render_html_blocks: true,
            fetch_remote_images: true,
            strip_pandoc_image_attrs: true,
            font_family: None,
            code_font_family: None,
            font_size_px: 15,
            heading_font_weight: 600,
        }
    }
}

/// Analyzer rule settings.
#[expect(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalyzerConfig {
    /// Enable the `folio.broken_link` validation rule.
    pub broken_link_rule: bool,
    /// Enable the `folio.missing_asset` validation rule.
    pub missing_asset_rule: bool,
    /// Enable the `folio.format_mismatch` validation rule.
    pub format_mismatch_rule: bool,
    /// Enable the `folio.unclosed_block` validation rule.
    pub unclosed_block_rule: bool,
    /// Enable the `folio.non_portable_path` validation rule.
    pub non_portable_path_rule: bool,
}

impl Default for AnalyzerConfig {
    fn default() -> Self {
        Self {
            broken_link_rule: true,
            missing_asset_rule: true,
            format_mismatch_rule: true,
            unclosed_block_rule: true,
            non_portable_path_rule: true,
        }
    }
}

/// Default diff layout mode used in commit detail and working-tree diffs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffModePreference {
    /// Unified single-column diff view.
    #[default]
    Unified,
    /// Side-by-side split diff view.
    Split,
}

/// Version control integration settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GitConfig {
    /// Display inline Git status letters inside the file tree.
    pub show_tree_badges: bool,
    /// Refresh repository status automatically after saving a file.
    pub auto_refresh_on_save: bool,
    /// Fetch remote GitHub/Gravatar author avatars in the background.
    pub fetch_remote_avatars: bool,
    /// Default diff layout mode (`unified` or `split`).
    pub default_diff_mode: DiffModePreference,
    /// Auto-parse size limit in KB for commit/file diff patches.
    pub large_patch_limit_kb: u32,
}

impl Default for GitConfig {
    fn default() -> Self {
        Self {
            show_tree_badges: true,
            auto_refresh_on_save: true,
            fetch_remote_avatars: true,
            default_diff_mode: DiffModePreference::Unified,
            large_patch_limit_kb: 256,
        }
    }
}

/// Integrated terminal panel settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalConfig {
    /// Maximum lines retained per command output before trimming.
    pub max_output_lines: usize,
    /// Maximum command entries kept in scrollback history.
    pub max_entries: usize,
    /// Optional shell binary override (`None` = system default `$SHELL`).
    pub default_shell: Option<String>,
    /// Optional terminal font family (`None` = buffer/theme mono font).
    pub font_family: Option<String>,
    /// Terminal font size in logical pixels.
    pub font_size_px: u16,
    /// Terminal font weight (100–900).
    pub font_weight: u16,
}

impl Default for TerminalConfig {
    fn default() -> Self {
        Self {
            max_output_lines: 500,
            max_entries: 100,
            default_shell: None,
            font_family: None,
            font_size_px: 13,
            font_weight: 400,
        }
    }
}

/// User-configured external CLI/ACP agent entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalAgentConfig {
    /// Display name shown in the `+` New Thread menu.
    pub name: String,
    /// Executable command (e.g., `agy`, `claude`, `codex`).
    pub command: String,
    /// Optional default CLI arguments (supports `{prompt}` placeholder).
    #[serde(default)]
    pub args: Vec<String>,
    /// Optional flag used to pass an initial interactive prompt (e.g., `-i` or `--prompt`).
    #[serde(default)]
    pub prompt_flag: Option<String>,
}

/// Side of the window where the Agent panel docks (Explorer/Tools dock uses the opposite side).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockSide {
    /// Agent on the left; Explorer, Terminal, Diagnostics & Git on the right.
    Left,
    /// Agent on the right; Explorer, Terminal, Diagnostics & Git on the left.
    #[default]
    Right,
}

impl DockSide {
    /// Returns the opposite side so the two docks never occupy the same side.
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// AI Agent panel provider and model preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentConfig {
    /// Provider identifier (`gemini`, `openai`, or `anthropic`).
    pub provider: String,
    /// Model name (empty uses provider default).
    pub model: String,
    /// Legacy single API key fallback.
    pub api_key: Option<String>,
    /// Google Gemini API key (overrides `api_key` when provider is `gemini`).
    pub gemini_api_key: Option<String>,
    /// `OpenAI` API key (overrides `api_key` when provider is `openai`).
    pub openai_api_key: Option<String>,
    /// Anthropic Claude API key (overrides `api_key` when provider is `anthropic`).
    pub anthropic_api_key: Option<String>,
    /// `OpenRouter` API key (overrides `api_key` when provider is `open_router`).
    pub openrouter_api_key: Option<String>,
    /// Optional OpenAI-compatible base URL.
    pub base_url: Option<String>,
    /// Custom external CLI/ACP agents configured by the user.
    pub external_agents: Vec<ExternalAgentConfig>,
    /// External MCP servers passed to ACP sessions (`session/new` `mcpServers`).
    #[serde(default)]
    pub mcp_servers: Vec<McpServerConfig>,
    /// Whether to request Antigravity `autoReview` in ACP sessions.
    #[serde(default)]
    pub auto_review: bool,
    /// Additional workspace directories passed to ACP `session/new`.
    #[serde(default)]
    pub additional_directories: Vec<String>,
    /// Side where the Agent panel docks (`left` or `right`); other docks use the opposite side.
    #[serde(default)]
    pub dock_side: DockSide,
    /// Optional font family override for the Agent Panel (`None` = inherits UI font).
    #[serde(default)]
    pub ui_font_family: Option<String>,
    /// Optional font size override for the Agent Panel (`None` = inherits UI font size).
    #[serde(default)]
    pub ui_font_size_px: Option<u16>,
}

/// External MCP server entry passed to ACP `mcpServers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerConfig {
    /// Display name / server identifier.
    pub name: String,
    /// Optional HTTP/SSE endpoint URL.
    #[serde(default)]
    pub url: Option<String>,
    /// Optional stdio command binary.
    #[serde(default)]
    pub command: Option<String>,
    /// Optional stdio command arguments.
    #[serde(default)]
    pub args: Vec<String>,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            provider: "gemini".to_owned(),
            model: "gemini-2.5-flash".to_owned(),
            api_key: None,
            gemini_api_key: None,
            openai_api_key: None,
            anthropic_api_key: None,
            openrouter_api_key: None,
            base_url: None,
            external_agents: Vec::new(),
            mcp_servers: Vec::new(),
            auto_review: false,
            additional_directories: Vec::new(),
            dock_side: DockSide::Right,
            ui_font_family: None,
            ui_font_size_px: None,
        }
    }
}

/// Per-engine toolchain preference (active managed version or custom binary path).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineToolchainConfig {
    /// Active Folio-managed version (e.g. `"v0.13.1"`).
    pub active_version: Option<String>,
    /// Optional explicit path to a local binary on disk.
    pub custom_binary: Option<PathBuf>,
}

