use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::installer::current_target_key;

/// Official CDN endpoint for the open Agent Client Protocol registry.
pub const ACP_REGISTRY_URL: &str =
    "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";

/// Root manifest returned by `registry.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AcpRegistryManifest {
    /// Registry schema version.
    #[serde(default)]
    pub version: String,
    /// Available ACP agents.
    #[serde(default)]
    pub agents: Vec<AcpRegistryAgent>,
}

/// Metadata for a single external agent in the ACP Registry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcpRegistryAgent {
    /// Stable agent identifier (e.g. `antigravity-acp`, `gemini`, `github-copilot-cli`).
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// Version string.
    #[serde(default)]
    pub version: String,
    /// Short description.
    #[serde(default)]
    pub description: String,
    /// Optional source repository URL.
    #[serde(default)]
    pub repository: Option<String>,
    /// Optional SVG icon URL from the ACP Registry.
    #[serde(default)]
    pub icon: Option<String>,
    /// Optional website URL.
    #[serde(default)]
    pub website: Option<String>,
    /// License identifier.
    #[serde(default)]
    pub license: Option<String>,
    /// Distribution channels (`binary`, `npx`, `uvx`).
    #[serde(default)]
    pub distribution: AcpDistribution,
}

/// Operating system and CPU architecture support derived from an ACP agent's distribution.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools)]
pub struct AcpPlatformSupport {
    /// Supports Linux targets.
    pub linux: bool,
    /// Supports macOS targets.
    pub macos: bool,
    /// Supports Windows targets.
    pub windows: bool,
    /// Supports 64-bit x86 (`x86_64` / `x64`) CPUs.
    pub x64: bool,
    /// Supports 64-bit ARM (`aarch64` / `arm64`) CPUs.
    pub arm64: bool,
    /// Cross-platform via `npx` or `uvx`.
    pub universal: bool,
}

/// Compatibility check result for installing an ACP agent on the current host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcpCompatibility {
    /// Agent can be installed on this host.
    Supported,
    /// Agent has no binary for this OS/architecture and no fallback package runner.
    UnsupportedPlatform {
        /// Human-readable reason explaining the required platform.
        reason: String,
    },
    /// Agent requires `npx` or `uvx` on `PATH` to run.
    MissingTool {
        /// Required CLI binary name.
        tool: &'static str,
    },
}

fn acp_tool_on_path(bin: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| {
        #[cfg(windows)]
        let win_match = [".exe", ".cmd", ".bat"]
            .iter()
            .any(|ext| dir.join(format!("{bin}{ext}")).is_file());
        #[cfg(not(windows))]
        let win_match = false;
        dir.join(bin).is_file() || win_match
    })
}

impl AcpRegistryAgent {
    /// Lists the available distribution channels (`Binary`, `npx`, `uvx`).
    #[must_use]
    pub fn distribution_channels(&self) -> Vec<&'static str> {
        let mut channels = Vec::new();
        if !self.distribution.binary.is_empty() {
            channels.push("Binary");
        }
        if self.distribution.npx.is_some() {
            channels.push("npx");
        }
        if self.distribution.uvx.is_some() {
            channels.push("uvx");
        }
        channels
    }

    /// Summarizes supported operating systems and architectures for display in the UI.
    #[must_use]
    pub fn platform_support(&self) -> AcpPlatformSupport {
        let mut support = AcpPlatformSupport::default();
        if self.distribution.npx.is_some() || self.distribution.uvx.is_some() {
            support.linux = true;
            support.macos = true;
            support.windows = true;
            support.x64 = true;
            support.arm64 = true;
            support.universal = true;
        }
        for key in self.distribution.binary.keys() {
            let low = key.to_ascii_lowercase();
            if low.starts_with("linux") {
                support.linux = true;
            } else if low.starts_with("darwin") {
                support.macos = true;
            } else if low.starts_with("win") {
                support.windows = true;
            }
            if low.contains("x86_64") || low.contains("x64") {
                support.x64 = true;
            }
            if low.contains("aarch64") || low.contains("arm64") {
                support.arm64 = true;
            }
        }
        support
    }

    /// Checks whether this agent can be installed on the current OS/architecture and toolchain.
    #[must_use]
    pub fn check_compatibility(&self) -> AcpCompatibility {
        if self.distribution.binary.contains_key(current_target_key()) {
            return AcpCompatibility::Supported;
        }
        if self.distribution.npx.is_some() {
            if acp_tool_on_path("npx") {
                return AcpCompatibility::Supported;
            }
            if self.distribution.uvx.is_some() && acp_tool_on_path("uvx") {
                return AcpCompatibility::Supported;
            }
            return AcpCompatibility::MissingTool { tool: "npx" };
        }
        if self.distribution.uvx.is_some() {
            if acp_tool_on_path("uvx") {
                return AcpCompatibility::Supported;
            }
            return AcpCompatibility::MissingTool { tool: "uvx" };
        }

        let support = self.platform_support();
        let mut os_list = Vec::new();
        if support.linux {
            os_list.push("Linux");
        }
        if support.macos {
            os_list.push("macOS");
        }
        if support.windows {
            os_list.push("Windows");
        }
        let mut arch_list = Vec::new();
        if support.x64 {
            arch_list.push("x64");
        }
        if support.arm64 {
            arch_list.push("arm64");
        }
        let os_desc = if os_list.is_empty() {
            "other OS".to_owned()
        } else {
            os_list.join("/")
        };
        let arch_desc = if arch_list.is_empty() {
            String::new()
        } else {
            format!(" ({})", arch_list.join("/"))
        };
        AcpCompatibility::UnsupportedPlatform {
            reason: format!("Requires {os_desc}{arch_desc}"),
        }
    }
}

/// Supported distribution targets for an ACP agent.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AcpDistribution {
    /// Prebuilt binary archives keyed by `<os>-<arch>` (e.g. `linux-x86_64`).
    #[serde(default)]
    pub binary: BTreeMap<String, AcpBinaryTarget>,
    /// Optional Node.js `npx` package distribution.
    #[serde(default)]
    pub npx: Option<AcpPackageTarget>,
    /// Optional Python `uvx` package distribution.
    #[serde(default)]
    pub uvx: Option<AcpPackageTarget>,
}

/// Platform-specific binary archive entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcpBinaryTarget {
    /// Download URL (`.tar.gz` or `.zip`).
    pub archive: String,
    /// Executable path relative to the extracted directory.
    pub cmd: String,
    /// Default CLI arguments required to start ACP mode.
    #[serde(default)]
    pub args: Vec<String>,
}

/// Package-runner (`npx` / `uvx`) entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcpPackageTarget {
    /// Package name/specifier.
    pub package: String,
    /// Extra arguments passed after the package name.
    #[serde(default)]
    pub args: Vec<String>,
    /// Optional environment variables.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

/// Authentication method advertised by an ACP server in `initialize`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcpAuthMethod {
    /// Method identifier (e.g. `oauth-personal`, `claude-ai-login`).
    pub id: String,
    /// Human-readable button label (e.g. `Continue with Google`, `Claude Subscription`).
    pub name: String,
    /// Optional description.
    #[serde(default)]
    pub description: Option<String>,
    /// Optional ACP auth type (`"terminal"` for out-of-band interactive login).
    #[serde(default, rename = "type")]
    pub method_type: Option<String>,
    /// Optional CLI arguments for `"terminal"` auth methods.
    #[serde(default)]
    pub args: Vec<String>,
    /// Optional environment variables for `"terminal"` auth methods.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Optional `_meta` payload (may contain `"terminal-auth": { "command", "args", "env" }`).
    #[serde(default, rename = "_meta")]
    pub meta: Option<serde_json::Value>,
}

/// Resolved launch parameters for an ACP `terminal-auth` (`type: "terminal"`) method.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalAuthLaunch {
    /// Optional explicit executable path from `_meta["terminal-auth"].command`.
    pub command: Option<String>,
    /// CLI arguments to pass for interactive authentication.
    pub args: Vec<String>,
    /// Extra environment variables required by the auth command.
    pub env: BTreeMap<String, String>,
}

impl AcpAuthMethod {
    /// Extracts [`TerminalAuthLaunch`] when this method uses ACP `terminal-auth` (`type: "terminal"`).
    #[must_use]
    pub fn terminal_auth_command(&self) -> Option<TerminalAuthLaunch> {
        let meta_term = self.meta.as_ref().and_then(|m| m.get("terminal-auth"));
        if self.method_type.as_deref() != Some("terminal") && meta_term.is_none() {
            return None;
        }
        let command = meta_term
            .and_then(|t| t.get("command"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let args = meta_term
            .and_then(|t| t.get("args"))
            .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| self.args.clone());
        let mut env = self.env.clone();
        if let Some(meta_env) = meta_term
            .and_then(|t| t.get("env"))
            .and_then(|v| serde_json::from_value::<BTreeMap<String, String>>(v.clone()).ok())
        {
            env.extend(meta_env);
        }
        Some(TerminalAuthLaunch { command, args, env })
    }
}

/// Model advertised by an ACP server in `session/new`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcpModelInfo {
    /// Model identifier passed to `session/set_model`.
    pub model_id: String,
    /// Human-readable model name.
    pub name: String,
}

/// Execution mode advertised by an ACP server in `session/new`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcpModeInfo {
    /// Mode identifier passed to `session/set_mode`.
    pub id: String,
    /// Human-readable mode label (e.g. `Default`, `Accept edits`, `Plan`).
    pub name: String,
    /// Optional mode description.
    #[serde(default)]
    pub description: Option<String>,
}

/// Slash command advertised by an ACP server via `available_commands_update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcpSlashCommand {
    /// Command name without leading `/` (e.g. `goal`, `compact`).
    pub name: String,
    /// Short description shown in the `/` autocomplete popover.
    #[serde(default)]
    pub description: String,
}

/// Task entry inside an ACP `sessionUpdate: "plan"` notification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcpPlanEntry {
    /// Human-readable task description.
    pub content: String,
    /// Relative priority (`high`, `medium`, `low`).
    #[serde(default)]
    pub priority: String,
    /// Task status (`pending`, `in_progress`, `completed`).
    #[serde(default)]
    pub status: String,
}

/// Remote session summary returned by ACP `session/list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcpSessionSummary {
    /// Server-side session ID.
    pub session_id: String,
    /// Optional session title / summary.
    #[serde(default)]
    pub title: Option<String>,
    /// Optional workspace path.
    #[serde(default)]
    pub cwd: Option<String>,
    /// Optional ISO-8601 updated timestamp.
    #[serde(default)]
    pub updated_at: Option<String>,
}

/// Option value inside an ACP [`AcpConfigOption`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcpConfigOptionValue {
    /// Option identifier sent to `session/set_config_option`.
    pub value: String,
    /// Display label.
    pub name: String,
}

/// Dynamic session configuration option advertised in `session/new` (`configOptions`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcpConfigOption {
    /// Option ID (e.g. `model`, `thought_level`, `mode`).
    pub id: String,
    /// Human-readable label (e.g. `Model`, `Thinking Level`).
    pub name: String,
    /// Optional category (`model`, `thought_level`, `mode`).
    #[serde(default)]
    pub category: Option<String>,
    /// Currently selected option value.
    pub current_value: String,
    /// Available choices.
    #[serde(default)]
    pub options: Vec<AcpConfigOptionValue>,
}

/// Single rate-limit bucket inside an [`AcpQuotaGroup`] (e.g. `weekly` or `5h`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcpQuotaBucket {
    /// Bucket identifier (`gemini-weekly`, `gemini-5h`, `3p-weekly`, etc.).
    pub id: String,
    /// Display name (`Weekly limit` / `5h limit`).
    pub name: String,
    /// Window identifier (`weekly` or `5h`).
    #[serde(default)]
    pub window: String,
    /// Remaining fraction (`0.0..=1.0`).
    pub remaining_fraction: f64,
    /// Optional ISO-8601 UTC reset timestamp (`2026-12-21T04:16:04Z`).
    #[serde(default)]
    pub reset_time: Option<String>,
}

/// Model quota group returned by `antigravity usage --json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcpQuotaGroup {
    /// Group label (`Gemini Models`, `Claude and GPT models`).
    pub name: String,
    /// Rate-limit buckets in this group.
    #[serde(default)]
    pub buckets: Vec<AcpQuotaBucket>,
}

/// Account quota snapshot for an ACP agent.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AcpQuotaSnapshot {
    /// Quota groups.
    pub groups: Vec<AcpQuotaGroup>,
}

/// Plan tier metadata advertised in `_meta.antigravity.tier` of `session/new`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcpTierInfo {
    /// Human-readable plan name (e.g. `Antigravity Starter Quota`, `Google AI Pro`).
    pub name: String,
    /// Plan identifier (e.g. `free-tier`, `pro-tier`).
    #[serde(default)]
    pub id: String,
    /// Optional upgrade URL.
    #[serde(default)]
    pub upgrade_uri: Option<String>,
}

/// Server capabilities discovered during ACP `initialize`.
#[expect(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcpServerCapabilities {
    /// Whether `agentCapabilities.auth.logout` is advertised.
    pub supports_logout: bool,
    /// Whether `sessionCapabilities.resume` is advertised.
    pub supports_resume: bool,
    /// Whether `loadSession` / `sessionCapabilities.load` is advertised.
    pub supports_load: bool,
    /// Whether `sessionCapabilities.fork` is advertised.
    pub supports_fork: bool,
    /// Whether `sessionCapabilities.close` is advertised.
    pub supports_close: bool,
    /// Whether `sessionCapabilities.list` is advertised.
    pub supports_list: bool,
    /// Whether `promptCapabilities.image` is advertised.
    pub supports_image: bool,
    /// Whether `promptCapabilities.audio` is advertised.
    pub supports_audio: bool,
    /// Whether `promptCapabilities.embeddedContext` is advertised.
    pub supports_embedded_context: bool,
    /// Whether `sessionCapabilities.additionalDirectories` is advertised.
    pub supports_additional_dirs: bool,
    /// Whether `_meta.antigravity.systemPrompt.append` is advertised.
    pub supports_system_prompt_append: bool,
    /// Whether `_meta.antigravity.autoReview` is advertised.
    pub supports_auto_review: bool,
}

/// Concrete command + args ready to spawn as an ACP server subprocess.
#[derive(Debug, Clone)]
pub struct AcpResolvedCommand {
    /// Executable path or runner (`npx` / `uvx`).
    pub program: PathBuf,
    /// Arguments to pass to `program`.
    pub args: Vec<String>,
    /// Additional environment variables.
    pub env: BTreeMap<String, String>,
}

