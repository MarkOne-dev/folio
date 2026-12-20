//! Workspace structure Policy Gate and deterministic repair-prompt builder.

use crate::application::migration::inspect_workspace_structure;
use std::fs;
use std::path::Path;

/// Outcome of validating a proposed `write_file` / `edit_file` against Folio workspace rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WritePolicyVerdict {
    /// Write is permitted, optionally carrying non-blocking structure warnings for the agent.
    Allow {
        /// Warnings appended to the tool observation so the agent self-corrects.
        warnings: Vec<String>,
    },
    /// Write violates Folio's workspace structure and must be blocked.
    Deny(String),
}

/// Validates a proposed file write against `.folio/config.toml` conventions when present.
#[must_use]
pub fn validate_workspace_write(
    workspace_root: &Path,
    rel_path: &Path,
    new_content: &str,
) -> WritePolicyVerdict {
    let config_path = workspace_root.join(".folio").join("config.toml");
    if !config_path.exists() {
        return WritePolicyVerdict::Allow {
            warnings: Vec::new(),
        };
    }

    let rel_norm = rel_path.to_string_lossy().replace('\\', "/");
    let ext = rel_path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    let is_engine_ext = matches!(ext.as_str(), "typ" | "tex" | "qmd");
    if rel_norm.starts_with("markdown/") && is_engine_ext {
        return WritePolicyVerdict::Deny(format!(
            "Policy Gate: cannot place engine file `{rel_norm}` inside `markdown/`. Keep Markdown and engine directories separated per AGENTS.md."
        ));
    }

    let in_engine_dir = rel_norm.starts_with("typst/")
        || rel_norm.starts_with("latex/")
        || rel_norm.starts_with("quarto/");
    if in_engine_dir && ext == "md" {
        return WritePolicyVerdict::Deny(format!(
            "Policy Gate: cannot place Markdown file `{rel_norm}` inside an engine directory. Place `.md` files under `markdown/`."
        ));
    }

    let is_root_file = !rel_norm.contains('/');
    if is_root_file
        && matches!(rel_norm.as_str(), "main.typ" | "main.tex" | "index.qmd")
        && let Ok(cfg) = fs::read_to_string(&config_path)
        && (cfg.contains("typst/") || cfg.contains("latex/") || cfg.contains("quarto/"))
    {
        return WritePolicyVerdict::Deny(format!(
            "Policy Gate: `{rel_norm}` at workspace root conflicts with `.folio/config.toml` entrypoint. Edit the configured engine directory instead."
        ));
    }

    let mut warnings = Vec::new();
    let file_name = rel_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let is_design_file = matches!(
        file_name.as_str(),
        "template.typ" | "styles.typ" | "style.typ" | "preamble.tex" | "styles.css"
    );
    if is_engine_ext && !is_design_file {
        let lower = new_content.to_ascii_lowercase();
        if lower.contains("#set page") || lower.contains("\\documentclass") {
            warnings.push(
                "FOLIO GUARDRAIL WARNING: Global layout directives (`#set page` / `\\documentclass`) belong in Folio's single centralized design file, not in content chapters. Move styling there."
                    .to_owned(),
            );
        }
    }

    WritePolicyVerdict::Allow { warnings }
}

/// Builds a deterministic repair prompt for ACP or CLI agents when workspace structure drifts.
#[must_use]
pub fn build_structure_repair_prompt(workspace_root: &Path) -> String {
    let report = inspect_workspace_structure(workspace_root);
    let mut prompt = String::from(
        "Folio detected workspace structure issues that violate `.folio/config.toml` / `AGENTS.md`.\n\
         Repair them now while strictly preserving Folio conventions:\n\
         1. Keep `.folio/config.toml` as the single source of truth for entrypoints.\n\
         2. Keep global styling in the single centralized design file (never in chapters).\n\
         3. Keep `markdown/` and engine directories (`typst/`, `latex/`, `quarto/`) separated.\n",
    );
    if !report.missing_items.is_empty() {
        prompt.push_str("\nMissing or non-compliant items:\n");
        for item in &report.missing_items {
            prompt.push_str("- ");
            prompt.push_str(item);
            prompt.push('\n');
        }
    }
    prompt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_gate_blocks_mixed_directories_and_warns_on_chapter_layout() {
        let temp = std::env::temp_dir().join(format!(
            "folio-guardrails-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let folio_dir = temp.join(".folio");
        assert!(fs::create_dir_all(&folio_dir).is_ok());
        assert!(
            fs::write(
                folio_dir.join("config.toml"),
                "[engines.typst]\nentry = \"typst/main.typ\"\n"
            )
            .is_ok()
        );

        let deny_mix =
            validate_workspace_write(&temp, Path::new("markdown/intro.typ"), "= Hello");
        assert!(matches!(deny_mix, WritePolicyVerdict::Deny(_)));

        let deny_root = validate_workspace_write(&temp, Path::new("main.typ"), "= Hello");
        assert!(matches!(deny_root, WritePolicyVerdict::Deny(_)));

        let warn_chapter = validate_workspace_write(
            &temp,
            Path::new("typst/chapters/ch1.typ"),
            "#set page(margin: 2cm)\n= Chapter 1",
        );
        match warn_chapter {
            WritePolicyVerdict::Allow { warnings } => assert_eq!(warnings.len(), 1),
            WritePolicyVerdict::Deny(msg) => panic!("unexpected deny: {msg}"),
        }

        let _ = fs::remove_dir_all(&temp);
    }
}
