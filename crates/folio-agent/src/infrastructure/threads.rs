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
    /// Whether the executable was found on `PATH`.
    pub installed: bool,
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
        serde_json::from_str(&raw).unwrap_or_default()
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

/// Detects standard CLI/ACP agents on `PATH` and merges custom agents from config.
#[must_use]
pub fn detect_external_agents(custom: &[ExternalAgentConfig]) -> Vec<ExternalAgentSpec> {
    let builtin = [
        ("Google Antigravity", "agy"),
        ("Claude Code", "claude"),
        ("Codex CLI", "codex"),
        ("Gemini CLI", "gemini"),
    ];
    let mut out: Vec<ExternalAgentSpec> = builtin
        .into_iter()
        .map(|(name, cmd)| ExternalAgentSpec {
            name: name.to_owned(),
            command: cmd.to_owned(),
            installed: command_in_path(cmd),
        })
        .collect();

    for entry in custom {
        if !entry.name.trim().is_empty() && !entry.command.trim().is_empty() {
            out.push(ExternalAgentSpec {
                name: entry.name.clone(),
                command: entry.command.clone(),
                installed: command_in_path(&entry.command),
            });
        }
    }
    out
}

fn command_in_path(cmd: &str) -> bool {
    let candidate = Path::new(cmd);
    if candidate.is_absolute() {
        return candidate.is_file();
    }
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| dir.join(cmd).is_file())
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
}
