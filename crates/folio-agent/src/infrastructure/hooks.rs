//! Deterministic CLI hooks (`PreToolUse`) driven by a table of detected CLI adapters.

use crate::AgentError;
use std::fs;
use std::path::Path;

const GUARD_SCRIPT: &str = r#"#!/usr/bin/env bash
set -euo pipefail

# Folio Workspace Structure Hook (exit code 2 hard-blocks the tool call in supported CLIs)
input=$(cat || true)

if [ ! -f ".folio/config.toml" ]; then
  exit 0
fi

# Block placing engine files inside markdown/
if echo "$input" | grep -qE '"file_path"\s*:\s*"([^"]*[/\\])?markdown/[^"]*\.(typ|tex|qmd)"'; then
  echo "FOLIO POLICY GATE: Cannot create engine files (.typ/.tex/.qmd) inside markdown/. Keep Markdown and engine directories separated per AGENTS.md." >&2
  exit 2
fi

# Block placing .md files inside engine directories
if echo "$input" | grep -qE '"file_path"\s*:\s*"([^"]*[/\\])?(typst|latex|quarto)/[^"]*\.md"'; then
  echo "FOLIO POLICY GATE: Cannot place Markdown (.md) inside an engine directory. Place Markdown files under markdown/." >&2
  exit 2
fi

# Block root main.typ / main.tex when .folio/config.toml configures a nested engine dir
if grep -qE '(typst|latex|quarto)/' ".folio/config.toml"; then
  if echo "$input" | grep -qE '"file_path"\s*:\s*"(main\.typ|main\.tex|index\.qmd)"'; then
    echo "FOLIO POLICY GATE: Root main.typ/main.tex conflicts with .folio/config.toml. Edit the configured engine directory instead." >&2
    exit 2
  fi
fi

exit 0
"#;

const CLAUDE_SETTINGS_LOCAL: &str = r#"{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Write|Edit",
        "hooks": [
          {
            "type": "command",
            "command": "\"$CLAUDE_PROJECT_DIR/.folio/hooks/guard-structure.sh\""
          }
        ]
      }
    ]
  }
}
"#;

const CODEX_HOOKS_JSON: &str = r#"{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash|Write|Edit",
        "hooks": [
          {
            "type": "command",
            "command": ".folio/hooks/guard-structure.sh"
          }
        ]
      }
    ]
  }
}
"#;

const COPILOT_HOOKS_JSON: &str = r#"{
  "version": 1,
  "hooks": {
    "preToolUse": [
      {
        "matcher": "edit|create|bash",
        "command": ".folio/hooks/guard-structure.sh"
      }
    ]
  }
}
"#;

const OPENCODE_PLUGIN_JS: &str = r#"import { execFileSync } from "node:child_process";

export const FolioGuardPlugin = async ({ directory }) => ({
  "tool.execute.before": async (input, output) => {
    const tool = String(input?.tool || "").toLowerCase();
    if (tool !== "write" && tool !== "edit") return;
    const filePath = output?.args?.filePath || output?.args?.path || "";
    if (!filePath) return;
    try {
      execFileSync(".folio/hooks/guard-structure.sh", [], {
        cwd: directory,
        input: JSON.stringify({ file_path: filePath }),
        stdio: ["pipe", "pipe", "pipe"],
      });
    } catch (err) {
      const msg = err?.stderr?.toString()?.trim() || "Blocked by Folio Policy Gate (.folio/hooks/guard-structure.sh)";
      throw new Error(msg);
    }
  },
});

export default FolioGuardPlugin;
"#;

/// Declarative hook adapter mapping a CLI binary name to its native hook config file.
struct CliHookAdapter {
    command: &'static str,
    rel_config_path: &'static str,
    config_template: &'static str,
}

const CLI_HOOK_ADAPTERS: &[CliHookAdapter] = &[
    CliHookAdapter {
        command: "claude",
        rel_config_path: ".claude/settings.local.json",
        config_template: CLAUDE_SETTINGS_LOCAL,
    },
    CliHookAdapter {
        command: "codex",
        rel_config_path: ".codex/hooks.json",
        config_template: CODEX_HOOKS_JSON,
    },
    CliHookAdapter {
        command: "copilot",
        rel_config_path: ".github/hooks/folio-guard.json",
        config_template: COPILOT_HOOKS_JSON,
    },
    CliHookAdapter {
        command: "opencode",
        rel_config_path: ".opencode/plugins/folio-guard.js",
        config_template: OPENCODE_PLUGIN_JS,
    },
];

fn command_basename(cmd: &str) -> &str {
    Path::new(cmd)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(cmd)
}

/// Scaffolds `.folio/hooks/guard-structure.sh` and native hook configs only for the
/// installed CLI commands listed in `installed_commands` that have an adapter entry.
///
/// # Errors
///
/// Returns [`AgentError::Io`] if writing the hook script or adapter config fails.
pub fn ensure_workspace_cli_hooks_for_agents(
    workspace_root: &Path,
    installed_commands: &[String],
) -> Result<(), AgentError> {
    if !workspace_root.join(".folio").join("config.toml").exists() {
        return Ok(());
    }

    let hooks_dir = workspace_root.join(".folio").join("hooks");
    fs::create_dir_all(&hooks_dir)?;
    let script_path = hooks_dir.join("guard-structure.sh");
    if !script_path.exists() {
        fs::write(&script_path, GUARD_SCRIPT)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mut perms = fs::metadata(&script_path)?.permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&script_path, perms)?;
        }
    }

    for adapter in CLI_HOOK_ADAPTERS {
        let is_installed = installed_commands
            .iter()
            .any(|cmd| command_basename(cmd).eq_ignore_ascii_case(adapter.command));
        if !is_installed {
            continue;
        }
        let target = workspace_root.join(adapter.rel_config_path);
        if !target.exists() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&target, adapter.config_template)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaffolds_cli_guard_hook_only_for_detected_adapters() {
        let temp = std::env::temp_dir().join(format!(
            "folio-hooks-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let folio_dir = temp.join(".folio");
        assert!(fs::create_dir_all(&folio_dir).is_ok());
        assert!(fs::write(folio_dir.join("config.toml"), "[engines.typst]\n").is_ok());

        let only_aider = vec!["aider".to_owned()];
        assert!(ensure_workspace_cli_hooks_for_agents(&temp, &only_aider).is_ok());
        assert!(temp.join(".folio/hooks/guard-structure.sh").exists());
        assert!(!temp.join(".claude/settings.local.json").exists());
        assert!(!temp.join(".codex/hooks.json").exists());
        assert!(!temp.join(".github/hooks/folio-guard.json").exists());
        assert!(!temp.join(".opencode/plugins/folio-guard.js").exists());

        let with_supported = vec![
            "/usr/local/bin/claude".to_owned(),
            "codex".to_owned(),
            "copilot".to_owned(),
            "opencode".to_owned(),
        ];
        assert!(ensure_workspace_cli_hooks_for_agents(&temp, &with_supported).is_ok());
        assert!(temp.join(".claude/settings.local.json").exists());
        assert!(temp.join(".codex/hooks.json").exists());
        assert!(temp.join(".github/hooks/folio-guard.json").exists());
        assert!(temp.join(".opencode/plugins/folio-guard.js").exists());

        let _ = fs::remove_dir_all(&temp);
    }
}
