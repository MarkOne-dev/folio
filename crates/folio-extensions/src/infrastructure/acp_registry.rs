//! Official ACP Registry client: fetches `registry.json`, detects already-installed
//! ACP servers (Folio & Zed), and installs/removes external ACP agents.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use folio_kernel::DomainError;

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

/// Returns Folio's local ACP registry directory (`~/.local/share/folio/acp-registry`).
#[must_use]
pub fn folio_acp_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("folio")
        .join("acp-registry")
}

/// Returns Zed's ACP registry directory if present (`~/.local/share/zed/external_agents/registry`).
#[must_use]
pub fn zed_acp_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("zed")
        .join("external_agents")
        .join("registry")
}

/// Returns a locally cached SVG icon path for an ACP registry agent if available.
#[must_use]
pub fn acp_agent_icon_file(agent_id: &str) -> Option<PathBuf> {
    let file_name = format!("{agent_id}.svg");
    let folio_icon = folio_acp_root().join("icons").join(&file_name);
    if folio_icon.is_file() {
        return Some(folio_icon);
    }
    let zed_icon = zed_acp_root().join("icons").join(&file_name);
    if zed_icon.is_file() {
        return Some(zed_icon);
    }
    None
}

/// Downloads missing SVG icons for ACP registry agents into Folio's local cache.
pub fn cache_acp_registry_icons(agents: &[AcpRegistryAgent]) {
    let icons_dir = folio_acp_root().join("icons");
    if std::fs::create_dir_all(&icons_dir).is_err() {
        return;
    }
    let Ok(client) = reqwest::blocking::Client::builder()
        .user_agent("Folio/0.1")
        .timeout(std::time::Duration::from_secs(8))
        .build()
    else {
        return;
    };
    for agent in agents {
        if acp_agent_icon_file(&agent.id).is_some() {
            continue;
        }
        let Some(url) = agent.icon.as_deref().filter(|u| u.starts_with("https://")) else {
            continue;
        };
        if let Ok(resp) = client.get(url).send()
            && resp.status().is_success()
            && let Ok(bytes) = resp.bytes()
        {
            let _ = std::fs::write(icons_dir.join(format!("{}.svg", agent.id)), &bytes);
        }
    }
}

/// Returns the current platform's ACP target key (e.g. `linux-x86_64`).
#[must_use]
pub const fn current_target_key() -> &'static str {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "linux-x86_64"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "linux-aarch64"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "darwin-x86_64"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "darwin-aarch64"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "windows-x86_64"
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "windows", target_arch = "x86_64")
    )))]
    {
        "linux-x86_64"
    }
}

/// Fetches the official ACP Registry manifest, caching locally and falling back to cached copies.
///
/// # Errors
///
/// Returns [`DomainError`] if both network fetch and local cached manifests fail.
pub fn fetch_acp_registry() -> Result<AcpRegistryManifest, DomainError> {
    let cache_path = folio_acp_root().join("registry.json");

    if let Ok(client) = reqwest::blocking::Client::builder()
        .user_agent("Folio/0.1")
        .timeout(std::time::Duration::from_secs(12))
        .build()
        && let Ok(resp) = client.get(ACP_REGISTRY_URL).send()
        && resp.status().is_success()
        && let Ok(body) = resp.text()
        && let Ok(manifest) = serde_json::from_str::<AcpRegistryManifest>(&body)
    {
        if let Some(parent) = cache_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&cache_path, &body);
        return Ok(manifest);
    }

    if let Ok(raw) = fs::read_to_string(&cache_path)
        && let Ok(manifest) = serde_json::from_str::<AcpRegistryManifest>(&raw)
    {
        return Ok(manifest);
    }

    let zed_cache = zed_acp_root().join("registry.json");
    if let Ok(raw) = fs::read_to_string(zed_cache)
        && let Ok(manifest) = serde_json::from_str::<AcpRegistryManifest>(&raw)
    {
        return Ok(manifest);
    }

    Err(DomainError::Infrastructure(
        "Unable to load ACP Registry (network unreachable and no local cache).".to_owned(),
    ))
}

/// Returns the installed version string for `agent` if present in Folio or Zed's ACP cache.
#[must_use]
pub fn installed_acp_version(agent: &AcpRegistryAgent) -> Option<String> {
    let target = current_target_key();
    if let Some(bin) = agent.distribution.binary.get(target) {
        let rel_cmd = bin.cmd.trim_start_matches("./");
        let folio_agent_dir = folio_acp_root().join(&agent.id);
        if folio_agent_dir.join(&agent.version).join(rel_cmd).is_file() {
            return Some(agent.version.clone());
        }
        if let Some((ver, _)) = find_any_version_binary(&folio_agent_dir, rel_cmd) {
            return Some(ver);
        }
        if let Some((ver, _)) = find_any_version_binary(&zed_acp_root().join(&agent.id), rel_cmd) {
            return Some(ver);
        }
    }

    let marker = folio_acp_root().join(&agent.id).join(".installed");
    if marker.is_file()
        && (agent.distribution.npx.is_some() || agent.distribution.uvx.is_some())
    {
        let ver = fs::read_to_string(&marker).ok()?.trim().to_owned();
        return Some(if ver.is_empty() {
            agent.version.clone()
        } else {
            ver
        });
    }

    None
}

fn find_any_version_binary(agent_dir: &Path, rel_cmd: &str) -> Option<(String, PathBuf)> {
    let entries = fs::read_dir(agent_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let candidate = path.join(rel_cmd);
            if candidate.is_file()
                && let Some(ver) = path.file_name().and_then(|s| s.to_str())
            {
                return Some((ver.to_owned(), candidate));
            }
        }
    }
    None
}

/// Resolves an already-installed command for `agent` (checking Folio's cache and Zed's cache).
#[must_use]
pub fn resolve_installed_acp_command(agent: &AcpRegistryAgent) -> Option<AcpResolvedCommand> {
    let target = current_target_key();
    if let Some(bin) = agent.distribution.binary.get(target) {
        let rel_cmd = bin.cmd.trim_start_matches("./");
        let folio_agent_dir = folio_acp_root().join(&agent.id);
        let exact_bin = folio_agent_dir.join(&agent.version).join(rel_cmd);
        if exact_bin.is_file() {
            return Some(AcpResolvedCommand {
                program: exact_bin,
                args: bin.args.clone(),
                env: BTreeMap::new(),
            });
        }
        if let Some((_, candidate)) = find_any_version_binary(&folio_agent_dir, rel_cmd) {
            return Some(AcpResolvedCommand {
                program: candidate,
                args: bin.args.clone(),
                env: BTreeMap::new(),
            });
        }
        if let Some((_, candidate)) =
            find_any_version_binary(&zed_acp_root().join(&agent.id), rel_cmd)
        {
            return Some(AcpResolvedCommand {
                program: candidate,
                args: bin.args.clone(),
                env: BTreeMap::new(),
            });
        }
    }

    let marker = folio_acp_root().join(&agent.id).join(".installed");
    if marker.is_file() {
        if let Some(npx) = &agent.distribution.npx {
            let mut args = vec!["-y".to_owned(), npx.package.clone()];
            args.extend(npx.args.clone());
            return Some(AcpResolvedCommand {
                program: PathBuf::from("npx"),
                args,
                env: npx.env.clone(),
            });
        }
        if let Some(uvx) = &agent.distribution.uvx {
            let mut args = vec![uvx.package.clone()];
            args.extend(uvx.args.clone());
            return Some(AcpResolvedCommand {
                program: PathBuf::from("uvx"),
                args,
                env: uvx.env.clone(),
            });
        }
    }

    None
}

/// Installs or updates an agent from the ACP Registry into `~/.local/share/folio/acp-registry/<id>`.
///
/// # Errors
///
/// Returns [`DomainError`] on unsupported target, download failure, or extraction error.
pub fn install_acp_agent(agent: &AcpRegistryAgent) -> Result<AcpResolvedCommand, DomainError> {
    if installed_acp_version(agent).as_deref() == Some(agent.version.as_str())
        && let Some(existing) = resolve_installed_acp_command(agent)
    {
        return Ok(existing);
    }
    match agent.check_compatibility() {
        AcpCompatibility::Supported => {}
        AcpCompatibility::UnsupportedPlatform { reason } => {
            return Err(DomainError::Validation(format!(
                "{} is not compatible with this system: {reason}",
                agent.name
            )));
        }
        AcpCompatibility::MissingTool { tool } => {
            return Err(DomainError::Validation(format!(
                "{} requires `{tool}` on PATH to run",
                agent.name
            )));
        }
    }

    let target = current_target_key();
    if let Some(bin) = agent.distribution.binary.get(target) {
        let dest_dir = folio_acp_root().join(&agent.id).join(&agent.version);
        fs::create_dir_all(&dest_dir)?;

        let client = reqwest::blocking::Client::builder()
            .user_agent("Folio/0.1")
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .map_err(|err| DomainError::Infrastructure(err.to_string()))?;
        let resp = client
            .get(&bin.archive)
            .send()
            .map_err(|err| DomainError::Infrastructure(format!("Download failed: {err}")))?;
        if !resp.status().is_success() {
            return Err(DomainError::Infrastructure(format!(
                "Download failed with HTTP {}",
                resp.status()
            )));
        }
        let bytes = resp
            .bytes()
            .map_err(|err| DomainError::Infrastructure(format!("Read archive failed: {err}")))?;

        let rel_cmd = bin.cmd.trim_start_matches("./");
        let cmd_path = dest_dir.join(rel_cmd);
        match detect_archive_kind(&bin.archive) {
            AcpArchiveKind::RawBinary => {
                if let Some(parent) = cmd_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&cmd_path, &bytes)?;
            }
            kind => {
                let archive_path = dest_dir.join(kind.temp_filename());
                fs::write(&archive_path, &bytes)?;
                extract_archive(&archive_path, &dest_dir, kind)?;
                let _ = fs::remove_file(&archive_path);
            }
        }
        if !cmd_path.is_file() {
            return Err(DomainError::Validation(format!(
                "Expected executable '{}' not found after extraction",
                cmd_path.display()
            )));
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            if let Ok(meta) = fs::metadata(&cmd_path) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = fs::set_permissions(&cmd_path, perms);
            }
        }

        // Prune older Folio-managed version directories after the new version succeeds.
        let agent_root = folio_acp_root().join(&agent.id);
        if let Ok(entries) = fs::read_dir(&agent_root) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.file_name().and_then(|s| s.to_str()) != Some(&agent.version) {
                    let _ = fs::remove_dir_all(p);
                }
            }
        }

        return Ok(AcpResolvedCommand {
            program: cmd_path,
            args: bin.args.clone(),
            env: BTreeMap::new(),
        });
    }

    if agent.distribution.npx.is_some() || agent.distribution.uvx.is_some() {
        let dir = folio_acp_root().join(&agent.id);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(".installed"), &agent.version)?;
        if let Some(cmd) = resolve_installed_acp_command(agent) {
            return Ok(cmd);
        }
    }

    Err(DomainError::Validation(format!(
        "No compatible ACP distribution found for {} on {target}",
        agent.id
    )))
}

/// Removes a Folio-installed ACP agent directory.
///
/// # Errors
///
/// Returns [`DomainError::Infrastructure`] if removal fails.
pub fn remove_acp_agent(id: &str) -> Result<(), DomainError> {
    let dir = folio_acp_root().join(id);
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AcpArchiveKind {
    Zip,
    TarGz,
    TarBz2,
    TarXz,
    RawBinary,
}

impl AcpArchiveKind {
    const fn temp_filename(self) -> &'static str {
        match self {
            Self::Zip => "archive.zip",
            Self::TarGz => "archive.tar.gz",
            Self::TarBz2 => "archive.tar.bz2",
            Self::TarXz => "archive.tar.xz",
            Self::RawBinary => "binary",
        }
    }
}

fn detect_archive_kind(url: &str) -> AcpArchiveKind {
    let clean = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase();
    let ext = Path::new(&clean).extension().and_then(|e| e.to_str());
    if ext.is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        AcpArchiveKind::Zip
    } else if clean.ends_with(".tar.gz") || ext.is_some_and(|e| e.eq_ignore_ascii_case("tgz")) {
        AcpArchiveKind::TarGz
    } else if clean.ends_with(".tar.bz2") || ext.is_some_and(|e| e.eq_ignore_ascii_case("tbz2")) {
        AcpArchiveKind::TarBz2
    } else if clean.ends_with(".tar.xz") || ext.is_some_and(|e| e.eq_ignore_ascii_case("txz")) {
        AcpArchiveKind::TarXz
    } else {
        AcpArchiveKind::RawBinary
    }
}

fn extract_archive(
    archive_path: &Path,
    dest_dir: &Path,
    kind: AcpArchiveKind,
) -> Result<(), DomainError> {
    let status = match kind {
        AcpArchiveKind::Zip => match Command::new("unzip")
            .arg("-o")
            .arg(archive_path)
            .arg("-d")
            .arg(dest_dir)
            .status()
        {
            Ok(s) => s,
            Err(_) => Command::new("tar")
                .arg("-xf")
                .arg(archive_path)
                .arg("-C")
                .arg(dest_dir)
                .status()?,
        },
        AcpArchiveKind::TarGz => Command::new("tar")
            .arg("-xzf")
            .arg(archive_path)
            .arg("-C")
            .arg(dest_dir)
            .status()?,
        AcpArchiveKind::TarBz2 => Command::new("tar")
            .arg("-xjf")
            .arg(archive_path)
            .arg("-C")
            .arg(dest_dir)
            .status()?,
        AcpArchiveKind::TarXz => Command::new("tar")
            .arg("-xJf")
            .arg(archive_path)
            .arg("-C")
            .arg(dest_dir)
            .status()?,
        AcpArchiveKind::RawBinary => return Ok(()),
    };
    if !status.success() {
        return Err(DomainError::Validation(format!(
            "Failed to extract archive {}",
            archive_path.display()
        )));
    }
    Ok(())
}

/// Queries `antigravity usage --json` and parses account quota groups.
#[must_use]
pub fn fetch_antigravity_usage(program: &Path) -> Option<AcpQuotaSnapshot> {
    let output = Command::new(program)
        .args(["usage", "--json"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let root: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let groups_val = root.pointer("/command/data/groups")?;
    let groups: Vec<AcpQuotaGroup> = serde_json::from_value(groups_val.clone()).ok()?;
    Some(AcpQuotaSnapshot { groups })
}

/// Formats an ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`) into a relative countdown like `4d 22h` or `3h 33m`.
#[must_use]
pub fn format_reset_countdown(iso_utc: &str) -> Option<String> {
    let (date_part, time_part) = iso_utc.trim().strip_suffix('Z')?.split_once('T')?;
    let mut d_it = date_part.split('-');
    let year: i64 = d_it.next()?.parse().ok()?;
    let month: i64 = d_it.next()?.parse().ok()?;
    let day: i64 = d_it.next()?.parse().ok()?;
    let mut t_it = time_part.split(':');
    let hour: i64 = t_it.next()?.parse().ok()?;
    let min: i64 = t_it.next()?.parse().ok()?;
    let sec: i64 = t_it.next()?.split('.').next()?.parse().ok()?;

    // Howard Hinnant civil-from-days inverse for UTC epoch seconds.
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let target_secs = days * 86_400 + hour * 3600 + min * 60 + sec;

    let now_secs = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs(),
    )
    .ok()?;
    let diff = target_secs - now_secs;
    if diff <= 0 {
        return Some("soon".to_owned());
    }
    let total_mins = diff / 60;
    let total_hours = total_mins / 60;
    let days_rem = total_hours / 24;
    let hours_rem = total_hours % 24;
    let mins_rem = total_mins % 60;
    if days_rem > 0 {
        Some(format!("{days_rem}d {hours_rem}h"))
    } else if total_hours > 0 {
        Some(format!("{total_hours}h {mins_rem}m"))
    } else {
        Some(format!("{mins_rem}m"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_archive_and_raw_binary_formats_across_acp_registry() {
        assert_eq!(
            detect_archive_kind("https://example.com/agent-linux-x86_64.tar.gz"),
            AcpArchiveKind::TarGz
        );
        assert_eq!(
            detect_archive_kind("https://example.com/goose-x86_64-unknown-linux-gnu.tar.bz2"),
            AcpArchiveKind::TarBz2
        );
        assert_eq!(
            detect_archive_kind("https://example.com/agent-win.zip"),
            AcpArchiveKind::Zip
        );
        assert_eq!(
            detect_archive_kind("https://example.com/duo-linux-x64"),
            AcpArchiveKind::RawBinary
        );
        assert_eq!(
            detect_archive_kind("https://example.com/cli_windows_x64.exe"),
            AcpArchiveKind::RawBinary
        );
        assert_eq!(
            detect_archive_kind("https://lookaside.example.com/download/?file=muse-aarch64-linux"),
            AcpArchiveKind::RawBinary
        );
    }

    #[test]
    fn extracts_terminal_auth_command_from_acp_auth_method() {
        let json = r#"{
            "id": "claude-ai-login",
            "name": "Claude Subscription",
            "type": "terminal",
            "args": ["--cli", "auth", "login"],
            "_meta": {
                "terminal-auth": {
                    "command": "/opt/claude-agent-acp",
                    "args": ["--cli", "auth", "login", "--claudeai"]
                }
            }
        }"#;
        let method: Result<AcpAuthMethod, _> = serde_json::from_str(json);
        assert!(method.is_ok());
        if let Ok(m) = method {
            let term = m.terminal_auth_command();
            assert!(term.is_some());
            if let Some(launch) = term {
                assert_eq!(launch.command.as_deref(), Some("/opt/claude-agent-acp"));
                assert_eq!(launch.args, vec!["--cli", "auth", "login", "--claudeai"]);
            }
        }
    }
}
