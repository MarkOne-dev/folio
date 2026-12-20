//! Deterministic CLI hooks (`PreToolUse`) for enforcing Folio workspace structure.

use crate::AgentError;
use std::fs;
use std::path::Path;

const GUARD_SCRIPT: &str = r#"#!/usr/bin/env bash
set -euo pipefail

# Folio Workspace Structure Hook (exit code 2 hard-blocks the tool call in Claude/compatible CLIs)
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

const GEMINI_SETTINGS: &str = r#"{
  "hooks": {
    "BeforeTool": [
      {
        "matcher": "write_file|edit_file|replace",
        "hooks": [
          {
            "name": "folio-guard-structure",
            "type": "command",
            "command": ".folio/hooks/guard-structure.sh"
          }
        ]
      }
    ]
  }
}
"#;

/// Scaffolds `.folio/hooks/guard-structure.sh`, `.claude/settings.local.json`, and
/// `.gemini/settings.json` (if missing) so external CLI agents cannot silently violate Folio's directory structure.
///
/// # Errors
///
/// Returns [`AgentError::Io`] if writing the hook script or settings fails.
pub fn ensure_workspace_cli_hooks(workspace_root: &Path) -> Result<(), AgentError> {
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

    let claude_dir = workspace_root.join(".claude");
    let claude_settings = claude_dir.join("settings.local.json");
    if !claude_settings.exists() {
        fs::create_dir_all(&claude_dir)?;
        fs::write(&claude_settings, CLAUDE_SETTINGS_LOCAL)?;
    }

    let gemini_dir = workspace_root.join(".gemini");
    let gemini_settings = gemini_dir.join("settings.json");
    if !gemini_settings.exists() {
        fs::create_dir_all(&gemini_dir)?;
        fs::write(&gemini_settings, GEMINI_SETTINGS)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaffolds_cli_guard_hook_for_folio_workspace() {
        let temp = std::env::temp_dir().join(format!(
            "folio-hooks-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let folio_dir = temp.join(".folio");
        assert!(fs::create_dir_all(&folio_dir).is_ok());
        assert!(fs::write(folio_dir.join("config.toml"), "[engines.typst]\n").is_ok());

        assert!(ensure_workspace_cli_hooks(&temp).is_ok());
        assert!(temp.join(".folio/hooks/guard-structure.sh").exists());
        assert!(temp.join(".claude/settings.local.json").exists());
        assert!(temp.join(".gemini/settings.json").exists());

        let _ = fs::remove_dir_all(&temp);
    }
}
