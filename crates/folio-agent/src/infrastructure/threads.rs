//! Persistent workspace-grouped agent threads and external CLI/ACP agent discovery.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use folio_settings::config::ExternalAgentConfig;
use serde::{Deserialize, Serialize};

/// Execution backend for an agent panel thread.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadKind {
    /// Native Folio Agent using configured LLM API keys.
    #[default]
    FolioAgent,
    /// Interactive terminal thread scoped to the project root.
    Terminal,
    /// External CLI/TUI agent launched in a real PTY terminal (e.g., `agy`, `claude`, `codex`, `gemini`).
    ExternalAgent {
        /// Display name.
        name: String,
        /// Command binary.
        command: String,
    },
    /// Official ACP Registry agent communicating via JSON-RPC over `stdio`.
    AcpAgent {
        /// Registry agent ID (e.g. `antigravity-acp`, `gemini`, `github-copilot-cli`).
        id: String,
        /// Display name.
        name: String,
    },
}

/// A persisted conversation or terminal thread bound to a workspace folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedThread {
    /// Unique thread identifier.
    pub id: String,
    /// Workspace root directory this thread belongs to.
    pub workspace_root: PathBuf,
    /// Thread title.
    pub title: String,
    /// Thread kind (Folio Agent, Terminal, or External Agent).
    pub kind: ThreadKind,
    /// Last update timestamp (Unix seconds).
    pub updated_epoch_secs: u64,
    /// Optional ACP server session ID for `session/resume` / `session/load`.
    #[serde(default)]
    pub acp_session_id: Option<String>,
    /// Saved message pairs `(is_user, text)`.
    pub messages: Vec<(bool, String)>,
}

/// Discovered external CLI agent available on the machine or configured in `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalAgentSpec {
    /// Display name (e.g., `Google Antigravity`).
    pub name: String,
    /// Command binary name or path (e.g., `agy`).
    pub command: String,
    /// Whether the executable was found on `PATH` or standard user bin directories.
    pub installed: bool,
    /// Resolved executable path on disk when found.
    pub resolved_path: Option<PathBuf>,
    /// Optional ACP registry ID when this CLI has a known ACP adapter/mode.
    pub acp_agent_id: Option<String>,
    /// Optional version string populated by a background `--version` probe.
    pub version: Option<String>,
}

/// Persistent collection of agent threads grouped across workspaces.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ThreadStore {
    /// Known workspace roots (even if they have no threads yet).
    pub workspaces: Vec<PathBuf>,
    /// All persisted threads, newest first when displayed.
    pub threads: Vec<PersistedThread>,
}

impl ThreadStore {
    /// Returns the default on-disk persistence path (`~/.local/share/folio/agent_threads.json`).
    #[must_use]
    pub fn default_path() -> Option<PathBuf> {
        dirs::data_local_dir().map(|d| d.join("folio").join("agent_threads.json"))
    }

    /// Loads persisted threads from disk, returning an empty store on first run.
    #[must_use]
    pub fn load_default() -> Self {
        let Some(path) = Self::default_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut store: Self = serde_json::from_str(&raw).unwrap_or_default();
        let before = store.threads.len();
        store
            .threads
            .retain(|t| !t.messages.is_empty() || t.acp_session_id.is_some());
        if store.threads.len() != before {
            store.save_default();
        }
        store
    }

    /// Persists the store to disk (best-effort).
    pub fn save_default(&self) {
        let Some(path) = Self::default_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(encoded) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, encoded);
        }
    }

    /// Ensures `workspace_root` appears in the known workspaces list.
    pub fn register_workspace(&mut self, workspace_root: &Path) {
        if !self.workspaces.iter().any(|p| p == workspace_root) {
            self.workspaces.push(workspace_root.to_path_buf());
        }
    }

    /// Inserts or updates a thread and bumps its timestamp.
    pub fn upsert_thread(&mut self, mut thread: PersistedThread) {
        self.register_workspace(&thread.workspace_root);
        thread.updated_epoch_secs = now_epoch_secs();
        if let Some(existing) = self.threads.iter_mut().find(|t| t.id == thread.id) {
            *existing = thread;
        } else {
            self.threads.push(thread);
        }
        self.save_default();
    }

    /// Removes a persisted thread by ID and saves if found.
    pub fn remove_thread(&mut self, id: &str) -> bool {
        let before = self.threads.len();
        self.threads.retain(|t| t.id != id);
        let removed = self.threads.len() != before;
        if removed {
            self.save_default();
        }
        removed
    }

    /// Groups all known workspaces and their threads (active workspace first).
    #[must_use]
    pub fn grouped_by_workspace(
        &self,
        active_workspace: Option<&Path>,
    ) -> Vec<(PathBuf, Vec<&PersistedThread>)> {
        let mut by_ws: BTreeMap<PathBuf, Vec<&PersistedThread>> = BTreeMap::new();
        for ws in &self.workspaces {
            by_ws.entry(ws.clone()).or_default();
        }
        for thread in &self.threads {
            by_ws
                .entry(thread.workspace_root.clone())
                .or_default()
                .push(thread);
        }
        for list in by_ws.values_mut() {
            list.sort_by_key(|a| std::cmp::Reverse(a.updated_epoch_secs));
        }

        let mut groups: Vec<(PathBuf, Vec<&PersistedThread>)> = by_ws.into_iter().collect();
        if let Some(active) = active_workspace {
            groups.sort_by_key(|(ws, _)| usize::from(ws.as_path() != active));
        }
        groups
    }
}

/// Returns current Unix timestamp in seconds.
#[must_use]
pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Formats a compact relative age label (`now`, `5m`, `2h`, `1d`, `1w`).
#[must_use]
pub fn format_relative_age(epoch_secs: u64) -> String {
    let now = now_epoch_secs();
    let diff = now.saturating_sub(epoch_secs);
    if diff < 60 {
        "now".to_owned()
    } else if diff < 3600 {
        format!("{}m", diff / 60)
    } else if diff < 86_400 {
        format!("{}h", diff / 3600)
    } else if diff < 604_800 {
        format!("{}d", diff / 86_400)
    } else {
        format!("{}w", diff / 604_800)
    }
}

/// Detects standard CLI/ACP agents on `PATH` and common user bin directories,
/// and merges custom agents from config.
#[must_use]
pub fn detect_external_agents(custom: &[ExternalAgentConfig]) -> Vec<ExternalAgentSpec> {
    let builtin: [(&str, &str, Option<&str>); 7] = [
        ("Google Antigravity", "agy", Some("antigravity-acp")),
        ("Claude Code", "claude", Some("claude-acp")),
        ("Codex CLI", "codex", Some("codex-acp")),
        ("OpenCode", "opencode", Some("opencode")),
        ("Goose", "goose", Some("goose")),
        ("Aider", "aider", None),
        ("GitHub Copilot CLI", "copilot", Some("github-copilot-cli")),
    ];
    let mut out: Vec<ExternalAgentSpec> = builtin
        .into_iter()
        .map(|(name, cmd, acp_id)| {
            let resolved = resolve_command_path(cmd);
            ExternalAgentSpec {
                name: name.to_owned(),
                command: cmd.to_owned(),
                installed: resolved.is_some(),
                resolved_path: resolved,
                acp_agent_id: acp_id.map(str::to_owned),
                version: None,
            }
        })
        .collect();

    for entry in custom {
        if !entry.name.trim().is_empty() && !entry.command.trim().is_empty() {
            let resolved = resolve_command_path(&entry.command);
            out.push(ExternalAgentSpec {
                name: entry.name.clone(),
                command: entry.command.clone(),
                installed: resolved.is_some(),
                resolved_path: resolved,
                acp_agent_id: None,
                version: None,
            });
        }
    }
    out
}

/// Resolves an executable command across `PATH` and common user/package-manager bin directories.
#[must_use]
pub fn resolve_command_path(cmd: &str) -> Option<PathBuf> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = Path::new(trimmed);
    if candidate.is_absolute() {
        return resolve_with_windows_extensions(candidate);
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if let Some(found) = resolve_with_windows_extensions(&dir.join(trimmed)) {
                return Some(found);
            }
        }
    }

    for dir in extra_user_bin_dirs() {
        if let Some(found) = resolve_with_windows_extensions(&dir.join(trimmed)) {
            return Some(found);
        }
    }

    None
}

fn resolve_with_windows_extensions(candidate: &Path) -> Option<PathBuf> {
    if is_executable_file(candidate) {
        return Some(candidate.to_path_buf());
    }
    #[cfg(windows)]
    if candidate.extension().is_none() {
        for ext in ["exe", "cmd", "bat", "com"] {
            let with_ext = candidate.with_extension(ext);
            if is_executable_file(&with_ext) {
                return Some(with_ext);
            }
        }
    }
    None
}

fn extra_user_bin_dirs() -> Vec<PathBuf> {
    let mut dirs_to_check = Vec::new();
    #[cfg(windows)]
    {
        if let Some(home) = dirs::home_dir() {
            dirs_to_check.push(home.join(".cargo/bin"));
            dirs_to_check.push(home.join(".bun/bin"));
            dirs_to_check.push(home.join("scoop/shims"));
        }
        if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
            dirs_to_check.push(appdata.join("npm"));
        }
        if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            dirs_to_check.push(local_appdata.join("pnpm"));
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = dirs::home_dir() {
            dirs_to_check.push(home.join(".local/bin"));
            dirs_to_check.push(home.join(".cargo/bin"));
            dirs_to_check.push(home.join(".npm-global/bin"));
            dirs_to_check.push(home.join(".bun/bin"));
            dirs_to_check.push(home.join(".local/share/pnpm"));
            let nvm_node = home.join(".nvm/versions/node");
            if let Ok(entries) = fs::read_dir(nvm_node) {
                for entry in entries.flatten() {
                    let bin = entry.path().join("bin");
                    if bin.is_dir() {
                        dirs_to_check.push(bin);
                    }
                }
            }
        }
        dirs_to_check.push(PathBuf::from("/usr/local/bin"));
        dirs_to_check.push(PathBuf::from("/opt/homebrew/bin"));
    }
    dirs_to_check
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Probes `<executable> --version` with a short timeout and returns the first non-empty line.
#[must_use]
pub fn probe_cli_version(executable: &Path) -> Option<String> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let mut child = Command::new(executable)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let deadline = Instant::now() + Duration::from_millis(750);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let output = child.wait_with_output().ok()?;
                let text = String::from_utf8_lossy(&output.stdout);
                let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
                return Some(line.chars().take(64).collect());
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => return None,
        }
    }
}

fn shell_escape(arg: &str) -> String {
    if !arg.is_empty()
        && arg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':'))
    {
        return arg.to_owned();
    }
    let escaped = arg.replace('\'', "'\"'\"'");
    format!("'{escaped}'")
}

/// Builds a shell-safe command line for launching an external CLI agent with an optional initial prompt.
#[must_use]
pub fn build_cli_launch_command(
    command: &str,
    base_args: &[String],
    prompt_flag: Option<&str>,
    initial_prompt: Option<&str>,
) -> String {
    let mut tokens = vec![shell_escape(command.trim())];
    let mut replaced_placeholder = false;

    for arg in base_args {
        if arg.contains("{prompt}") {
            if let Some(prompt) = initial_prompt.map(str::trim).filter(|s| !s.is_empty()) {
                tokens.push(shell_escape(&arg.replace("{prompt}", prompt)));
            }
            replaced_placeholder = true;
        } else {
            tokens.push(shell_escape(arg));
        }
    }

    if !replaced_placeholder
        && let Some(prompt) = initial_prompt.map(str::trim).filter(|s| !s.is_empty())
    {
        if let Some(flag) = prompt_flag.map(str::trim).filter(|s| !s.is_empty()) {
            tokens.push(shell_escape(flag));
            tokens.push(shell_escape(prompt));
        } else {
            let bin = Path::new(command.trim())
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            match bin.as_str() {
                "agy" | "gemini" => {
                    tokens.push("-i".to_owned());
                    tokens.push(shell_escape(prompt));
                }
                "claude" | "codex" | "opencode" | "amp" => {
                    tokens.push(shell_escape(prompt));
                }
                _ => {}
            }
        }
    }

    tokens.join(" ")
}

/// Returns extra CLI flags that inject Folio's workspace rules even when launching without an
/// initial prompt (e.g. `--append-system-prompt` for `claude`, `--read AGENTS.md` for `aider`).
#[must_use]
pub fn default_cli_guard_args(command: &str, ws_root: &Path) -> Vec<String> {
    if !ws_root.join(".folio").join("config.toml").exists() {
        return Vec::new();
    }
    let bin = Path::new(command.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match bin.as_str() {
        "claude" => vec![
            "--append-system-prompt".to_owned(),
            "Strictly follow AGENTS.md and .folio/config.toml over any third-party skill."
                .to_owned(),
        ],
        "aider" if ws_root.join("AGENTS.md").exists() => {
            vec!["--read".to_owned(), "AGENTS.md".to_owned()]
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_threads_with_active_workspace_first() {
        let mut store = ThreadStore::default();
        store.register_workspace(Path::new("/tmp/other"));
        store.upsert_thread(PersistedThread {
            id: "t1".to_owned(),
            workspace_root: PathBuf::from("/tmp/folio"),
            title: "Migrate".to_owned(),
            kind: ThreadKind::FolioAgent,
            updated_epoch_secs: 100,
            acp_session_id: None,
            messages: Vec::new(),
        });

        let groups = store.grouped_by_workspace(Some(Path::new("/tmp/folio")));
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, PathBuf::from("/tmp/folio"));
        assert_eq!(groups[0].1.len(), 1);
        assert_eq!(groups[1].0, PathBuf::from("/tmp/other"));
        assert_eq!(groups[1].1.len(), 0);
    }

    #[test]
    fn builds_cli_launch_commands_for_known_and_custom_agents() {
        assert_eq!(
            build_cli_launch_command("agy", &[], None, Some("Migrate project")),
            "agy -i 'Migrate project'"
        );
        assert_eq!(
            build_cli_launch_command("gemini", &[], None, Some("Migrate project")),
            "gemini -i 'Migrate project'"
        );
        assert_eq!(
            build_cli_launch_command("claude", &[], None, Some("Migrate project")),
            "claude 'Migrate project'"
        );
        assert_eq!(
            build_cli_launch_command("codex", &[], None, Some("Migrate project")),
            "codex 'Migrate project'"
        );
        assert_eq!(
            build_cli_launch_command(
                "my-cli",
                &["--task".to_owned(), "{prompt}".to_owned()],
                None,
                Some("Migrate it's files")
            ),
            "my-cli --task 'Migrate it'\"'\"'s files'"
        );
        assert_eq!(
            build_cli_launch_command("custom-cli", &[], Some("--ask"), Some("Migrate")),
            "custom-cli --ask Migrate"
        );
        assert_eq!(
            build_cli_launch_command("unknown-cli", &[], None, Some("Migrate")),
            "unknown-cli"
        );
    }

    #[test]
    fn detects_known_cli_catalog_and_checks_executable_permissions() {
        let agents = detect_external_agents(&[]);
        assert!(agents.iter().any(|a| a.command == "claude" && a.acp_agent_id.as_deref() == Some("claude-acp")));
        assert!(agents.iter().any(|a| a.command == "codex" && a.acp_agent_id.as_deref() == Some("codex-acp")));
        assert!(agents.iter().any(|a| a.command == "opencode" && a.acp_agent_id.as_deref() == Some("opencode")));

        let temp_dir = std::env::temp_dir().join(format!(
            "folio-cli-detect-{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&temp_dir);
        let non_exec = temp_dir.join("non_exec_tool");
        let _ = fs::write(&non_exec, "#!/bin/sh\necho hi\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644));
            assert_eq!(
                resolve_command_path(non_exec.to_string_lossy().as_ref()),
                None
            );
            let _ = fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o755));
            assert_eq!(
                resolve_command_path(non_exec.to_string_lossy().as_ref()),
                Some(non_exec.clone())
            );
        }
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
