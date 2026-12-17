//! Open-standard workspace instructions (`AGENTS.md`) and Agent Skills (`.agents/skills/`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::AgentError;

/// Built-in `folio-project-migration` skill (`SKILL.md`) for restructuring external projects.
pub const BUILTIN_MIGRATION_SKILL_MD: &str = r#"---
name: folio-project-migration
description: Restructure an external or legacy documentation folder into Folio's Docs-as-Code layout (.folio/, templates/style.typ, main.typ, chapters/ or markdown/ + typst/) without losing content or assets.
---

# Folio Project Migration Skill

Use this workflow when a user opens an external folder that does not yet follow Folio's standard layout.

## Target Folio Structure
Choose the layout that best fits the existing files:
1. **Pure Typst** (if sources are `.typ`):
   - `.folio/config.toml` and `.folio/pdf.toml`
   - `templates/style.typ` (`#let project(title: "", body) = { ... }` with `set page(...)`, `set text(...)`, `set par(...)`, and `// folio:theme:start ... // folio:theme:end`)
   - `main.typ` (`#import "templates/style.typ": project`, `#show: project.with(...)`, and ordered `#include "chapters/..."`)
   - `chapters/*.typ` (clean content without duplicated page setup)
   - `assets/images/`
2. **Dual (Markdown + Typst)** (if the repo uses `.md` for GitHub/web AND needs `.typ` for PDF Studio):
   - `markdown/` for clean `.md` files
   - `typst/templates/style.typ`, `typst/main.typ`, `typst/chapters/*.typ`
   - `assets/` shared across both

## Procedure
1. Inspect existing files with `list_files` and `read_file` before moving or editing anything.
2. Preserve all user prose, images, and git history; update relative asset paths (`assets/...`) when moving files.
3. Create or update `.folio/config.toml`, `.folio/pdf.toml`, `templates/style.typ` (or `typst/templates/style.typ`), and `main.typ` (or `typst/main.typ`).
4. Run `compile_typst` on the entry file (`main.typ` or `typst/main.typ`) to verify zero compilation errors before finishing.
"#;

/// Default `AGENTS.md` scaffolded when preparing a workspace for external or built-in agents.
pub const DEFAULT_FOLIO_AGENTS_MD: &str = r"# Folio Docs-as-Code Workspace

This repository uses **Folio** conventions:
- Project manifests live in `.folio/config.toml` and `.folio/pdf.toml`.
- Typst layout and typography rules live in `templates/style.typ` (or `typst/templates/style.typ`).
- The Typst entry file `main.typ` (or `typst/main.typ`) imports `style.typ` and `#include`s ordered chapters from `chapters/` (or `typst/chapters/`).
- Markdown files (`.md`) are kept clean for repository reading and live preview.
- Workspace skills live in `.agents/skills/<name>/SKILL.md`.
";

/// A discovered Agent Skill following the open `SKILL.md` standard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSkill {
    /// Skill identifier from YAML frontmatter `name` (or directory name).
    pub name: String,
    /// Short description from YAML frontmatter `description`.
    pub description: String,
    /// Full Markdown body of `SKILL.md`.
    pub body: String,
    /// Path to `SKILL.md` on disk (`None` for embedded built-in skills).
    pub path: Option<PathBuf>,
    /// `true` when provided as a built-in Folio fallback.
    pub builtin: bool,
}

/// Loads `AGENTS.md`, `CLAUDE.md`, or `GEMINI.md` from `workspace_root` if present.
#[must_use]
pub fn load_workspace_instructions(workspace_root: &Path) -> Option<String> {
    for candidate in ["AGENTS.md", "CLAUDE.md", "GEMINI.md"] {
        let path = workspace_root.join(candidate);
        if let Ok(content) = fs::read_to_string(&path)
            && !content.trim().is_empty()
        {
            return Some(content);
        }
    }
    None
}

/// Discovers Agent Skills from built-ins, global `~/.agents/skills`, and workspace `.agents/skills` / `.folio/skills`.
#[must_use]
pub fn discover_skills(workspace_root: &Path) -> Vec<AgentSkill> {
    let mut by_name: BTreeMap<String, AgentSkill> = BTreeMap::new();

    if let Some(builtin) = parse_skill_markdown(
        BUILTIN_MIGRATION_SKILL_MD,
        None,
        true,
        "folio-project-migration",
    ) {
        by_name.insert(builtin.name.clone(), builtin);
    }

    if let Some(home) = dirs::home_dir() {
        scan_skill_dir(&home.join(".agents").join("skills"), &mut by_name);
    }

    for rel in [".claude/skills", ".folio/skills", ".agents/skills"] {
        scan_skill_dir(&workspace_root.join(rel), &mut by_name);
    }

    by_name.into_values().collect()
}

/// Writes `AGENTS.md` (if missing) and `.agents/skills/folio-project-migration/SKILL.md`
/// so both Folio's agent panel and external CLI agents (`agy`, `codex`, `claude`, `gemini`) can use them.
///
/// # Errors
///
/// Returns [`AgentError::Io`] if writing files fails.
pub fn scaffold_migration_skill(workspace_root: &Path) -> Result<PathBuf, AgentError> {
    let agents_md = workspace_root.join("AGENTS.md");
    if !agents_md.exists() {
        fs::write(&agents_md, DEFAULT_FOLIO_AGENTS_MD)?;
    }
    let skill_dir = workspace_root
        .join(".agents")
        .join("skills")
        .join("folio-project-migration");
    fs::create_dir_all(&skill_dir)?;
    let skill_file = skill_dir.join("SKILL.md");
    if !skill_file.exists() {
        fs::write(&skill_file, BUILTIN_MIGRATION_SKILL_MD)?;
    }
    Ok(skill_file)
}

fn scan_skill_dir(dir: &Path, out: &mut BTreeMap<String, AgentSkill>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let skill_md = path.join("SKILL.md");
        if let Ok(raw) = fs::read_to_string(&skill_md) {
            let fallback = entry.file_name().to_string_lossy().into_owned();
            if let Some(skill) = parse_skill_markdown(&raw, Some(skill_md), false, &fallback) {
                out.insert(skill.name.clone(), skill);
            }
        }
    }
}

fn parse_skill_markdown(
    raw: &str,
    path: Option<PathBuf>,
    builtin: bool,
    fallback_name: &str,
) -> Option<AgentSkill> {
    let mut name = fallback_name.to_owned();
    let mut description = String::new();
    let mut body = raw.to_owned();

    if let Some(rest) = raw
        .strip_prefix("---\n")
        .or_else(|| raw.strip_prefix("---\r\n"))
        && let Some(end_idx) = rest.find("\n---")
    {
        let frontmatter = &rest[..end_idx];
        for line in frontmatter.lines() {
            if let Some((k, v)) = line.split_once(':') {
                let val = v.trim().trim_matches('"').trim_matches('\'');
                match k.trim() {
                    "name" if !val.is_empty() => val.clone_into(&mut name),
                    "description" => val.clone_into(&mut description),
                    _ => {}
                }
            }
        }
        let after = &rest[end_idx + 4..];
        after.trim_start_matches(['\r', '\n']).clone_into(&mut body);
    }

    if body.trim().is_empty() {
        return None;
    }

    Some(AgentSkill {
        name,
        description,
        body,
        path,
        builtin,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_builtin_and_workspace_skills() {
        let temp = std::env::temp_dir().join(format!("folio-skills-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp);
        let custom_dir = temp.join(".agents/skills/custom-doc");
        assert!(fs::create_dir_all(&custom_dir).is_ok());
        assert!(
            fs::write(
                custom_dir.join("SKILL.md"),
                "---\nname: custom-doc\ndescription: Custom workflow\n---\n\nDo custom steps.\n"
            )
            .is_ok()
        );

        let skills = discover_skills(&temp);
        assert!(
            skills
                .iter()
                .any(|s| s.name == "folio-project-migration" && s.builtin)
        );
        assert!(
            skills.iter().any(|s| s.name == "custom-doc"
                && s.description == "Custom workflow"
                && !s.builtin)
        );

        let _ = fs::remove_dir_all(&temp);
    }
}
