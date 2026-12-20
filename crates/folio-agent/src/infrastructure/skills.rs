//! Open-standard workspace instructions (`AGENTS.md`) and Agent Skills (`.agents/skills/`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::AgentError;

/// Built-in `folio-project-migration` skill (`SKILL.md`) for restructuring external projects.
pub const BUILTIN_MIGRATION_SKILL_MD: &str = r##"---
name: folio-project-migration
description: Interactive Docs-as-Code migration skill for Folio IDE. Audits an external repository, asks the user which engine and structure to adopt, centralizes design in a single file, separates mixed syntax, and verifies builds in both built-in and CLI agents.
---

# Folio Project Migration Skill

Use this workflow when a user opens an external folder that does not yet follow Folio's Docs-as-Code structure. Works identically from Folio's Agent Panel or from external CLI agents (`agy`, `codex`, `claude`, `gemini`) in the terminal.

## Phase 1: Audit (Read-Only)
Before moving, creating, or editing any file:
1. Inspect the directory tree and read key files (`.md`, `.typ`, `.tex`, `.qmd`, `book.toml`, `config.toml`, `hugo.toml`, `_quarto.yml`, images, and existing configs).
2. Detect any **mixed syntax** (e.g., raw HTML/CSS or `{=typst}` inside `.md`, or `#set page(...)` / `#set text(...)` duplicated inside individual `.typ` chapters).
3. Check which document engines are available in `PATH` (`typst`, `tectonic`, `quarto`, `mdbook`, `zola`, `hugo`).

## Phase 2: Ask the User Before Restructuring
Present a brief summary of what you found and **explicitly ask the user** to choose:
1. **Target engine & Folio structure** (recommend the closest match to their files):
   - **Typst** (`.typ` PDF & reports):
     - `.folio/config.toml`, `.folio/pdf.toml`
     - `templates/style.typ`, `main.typ`, `chapters/*.typ`, `assets/images/`, `outputs/`
   - **Markdown** (`.md` web, GitHub & live preview):
     - `.folio/config.toml`
     - `content/index.md`, `content/*.md`, `assets/images/`, `outputs/`
   - **Dual (Markdown + Typst separated)** (`.md` for GitHub/web AND `.typ` for PDF Studio):
     - `.folio/config.toml`, `.folio/pdf.toml`
     - `markdown/index.md`, `markdown/*.md`
     - `typst/templates/style.typ`, `typst/main.typ`, `typst/chapters/*.typ`
     - `assets/images/`, `outputs/`
   - **Hybrid (Markdown + Typst style)** (`.md` sources compiled via `style.typ` in PDF Studio):
     - `.folio/config.toml`, `.folio/pdf.toml`
     - `content/index.md`, `content/*.md`, `templates/style.typ`, `assets/images/`, `outputs/`
   - **LaTeX (Tectonic)** (`.tex` academic PDF):
     - `.folio/config.toml`
     - `main.tex`, `chapters/*.tex`, `assets/images/`, `outputs/`
   - **Quarto** (`.qmd`): `.folio/config.toml`, `_quarto.yml`, `index.qmd`
   - **mdBook**: `.folio/config.toml`, `book.toml`, `src/SUMMARY.md`, `src/*.md`
   - **Zola**: `.folio/config.toml`, `config.toml`, `content/_index.md`
   - **Hugo**: `.folio/config.toml`, `hugo.toml`, `content/_index.md`
2. **Design preference**: extract/preserve existing styling or apply Folio's default clean style.

Do **not** move or rewrite files until the user confirms their choice.

## Phase 3: Strict Folio Architecture Rules
1. **Single-file centralized design**:
   - **Typst / Dual / Hybrid**: ALL layout, typography, page setup, colors, and theme markers live **only** in `templates/style.typ` (or `typst/templates/style.typ`):
     ```typst
     #let project(title: "", body) = {
       set page(paper: "a4", margin: 2.2cm, numbering: "1 / 1")
       set text(size: 11pt, fill: rgb("#18181B"))
       set par(leading: 0.65em, justify: false)
       // folio:theme:start
       // folio-theme: accent=#2563EB, heading=numbered, callout=left_bar
       set heading(numbering: "1.1")
       show heading: it => block(below: 0.7em)[#text(fill: rgb("#2563EB"))[#it]]
       // folio:theme:end
       align(center)[#text(size: 20pt, weight: "bold")[#title]]
       v(1em)
       body
     }
     ```
   - Individual chapters (`chapters/*.typ` or `typst/chapters/*.typ`) must contain **pure content only** — strip duplicated `#set page(...)`, `#set text(...)`, `#set par(...)`, or `#import` design rules.
   - `main.typ` (or `typst/main.typ`) only imports `style.typ`, applies `#show: project.with(title: "...")`, and `#include`s ordered chapters.
   - **LaTeX**: centralize `\documentclass`, packages, and styling in `main.tex` (or a single `.sty`) and keep `chapters/*.tex` clean.
2. **No mixed code in source files**:
   - `.md` files must be clean Markdown (use `$...$` / `$$...$$` for LaTeX math and ```` ```mermaid ```` for diagrams; remove ad-hoc HTML/CSS wrappers or `{=typst}` blocks unless explicitly requested).
   - `.typ` files must be pure Typst; `.tex` files must be pure LaTeX.
   - In **Dual** mode, keep `markdown/` and `typst/` strictly separated; share only `assets/images/`.
3. **Exact Folio manifests**:
   - `.folio/config.toml`:
     ```toml
     [preview]
     open_by_default = true
     auto_compile = true
     sync_scroll = true
     ```
   - `.folio/pdf.toml` (when using Typst / Dual / Hybrid):
     ```toml
     files = ["chapters/01-intro.typ"]
     paper = "a4"
     orientation = "portrait"
     margin = "normal"
     page_break_between_files = true
     show_page_numbers = true
     include_toc = false
     font_size_tenths = 110
     style_template = "templates/style.typ"
     ```
4. **Preserve content & portable assets**:
   - Never delete user prose or git history (`git mv` when tracked).
   - Consolidate images under `assets/images/` and update relative links in every chapter.

## Phase 4: Verify
Run the chosen engine's compiler/check from the workspace root and fix any errors before finishing:
- Typst / Dual: `typst compile main.typ outputs/main.pdf` (or `typst/main.typ`)
- LaTeX: `tectonic main.tex`
- Quarto: `quarto render`
- mdBook: `mdbook build`
- Zola: `zola check`
"##;

/// Default `AGENTS.md` scaffolded when preparing a workspace for external or built-in agents.
pub const DEFAULT_FOLIO_AGENTS_MD: &str = r"# Folio Docs-as-Code Workspace

This repository uses **Folio** conventions:
- Project manifests live in `.folio/config.toml` and (for Typst/PDF Studio) `.folio/pdf.toml`.
- **Single-file design**: all Typst layout, typography, presets, and theme rules live in `templates/style.typ` (or `typst/templates/style.typ`). Chapter files must never duplicate `#set page(...)` or design setup.
- **No mixed syntax**: keep `.md`, `.typ`, `.tex`, and `.qmd` files in their own native syntax. In Dual projects, `markdown/` and `typst/` stay strictly separated and share only `assets/images/`.
- Entry files by engine: `main.typ` (Typst), `typst/main.typ` (Dual), `content/index.md` (Markdown/Hybrid), `main.tex` (LaTeX), `_quarto.yml` (Quarto), `book.toml` (mdBook), `config.toml` (Zola), `hugo.toml` (Hugo).
- Workspace skills live in `.agents/skills/<name>/SKILL.md`.
";

const BUILTIN_DESIGN_SYSTEM_SKILL_MD: &str = r"---
name: folio-design-system
description: Centralize document styling, typography, and layout rules into the workspace's single engine style file without mixing design code into content chapters.
---

# Folio Design System

Use this skill when styling or refactoring visual design in a Folio project.

## Rules
1. Inspect `folio.toml` (or the workspace root) to identify the active engine (`typst`, `latex`, `quarto`, `markdown`) and its single style file (`style.typ`, `preamble.tex`, `_quarto.yml`, or `style.css`).
2. Keep **all** visual configuration (page geometry, fonts, headings, colors, headers/footers, custom components) inside that single style file.
3. Keep content/chapter files focused purely on document prose and semantic markup; replace inline styling blocks or duplicated `#set` / `\renewcommand` rules in chapters with imports/macros from the style file.
4. Preserve all content and asset paths (`assets/`).
";

const BUILTIN_FIX_DIAGNOSTICS_SKILL_MD: &str = r"---
name: folio-fix-diagnostics
description: Diagnose and fix active compiler, LSP, and broken asset path errors while preserving Folio's workspace structure.
---

# Folio Fix Diagnostics

Use this skill when the active engine or LSP reports compilation errors, broken imports, or missing asset paths.

## Workflow
1. Read the active diagnostics (line, file, and error message) and inspect the affected source files.
2. Check whether asset paths (`assets/...`) or relative `#include` / `\input` paths match the actual workspace tree and project root.
3. Fix syntax errors, unclosed delimiters, or broken references minimally without altering unrelated design rules or prose.
4. Re-verify that the document compiles cleanly.
";

const BUILTIN_CITATIONS_BIB_SKILL_MD: &str = r"---
name: folio-citations-bib
description: Validate, normalize, and wire `.bib` bibliographies and in-text citations for the active document engine.
---

# Folio Citations & Bibliography

Use this skill when working with `.bib` files, citation keys, or bibliography configuration.

## Workflow
1. Locate `.bib` files in the workspace and inspect how the active engine references them (`#bibliography(...)` in Typst, `\bibliography{...}` / `\addbibresource{...}` in LaTeX, `bibliography:` in Quarto/Markdown).
2. Check for duplicate keys, missing required fields (`author`, `title`, `year`), or broken citation keys (`@key` / `\cite{key}`).
3. Normalize entries and ensure the bibliography is cleanly linked from the entry/style configuration without duplicating citation logic across chapters.
";

const BUILTIN_DOCUMENT_REVIEW_SKILL_MD: &str = r"---
name: folio-document-review
description: Audit heading hierarchy, cross-references, clarity, and editorial consistency across a Folio document without changing design files.
---

# Folio Document Review

Use this skill to perform an editorial and structural review of a healthy Folio project.

## Checklist
1. Verify heading levels (`=`, `==`, `\section`, `##`) follow a consistent hierarchy without skipped levels.
2. Check internal cross-references, figure/table captions, and section transitions across chapters.
3. Flag typos, inconsistent terminology, or formatting inconsistencies while leaving the engine style file untouched unless explicitly asked.
";

const BUILTIN_SKILLS: [(&str, &str); 5] = [
    ("folio-project-migration", BUILTIN_MIGRATION_SKILL_MD),
    ("folio-design-system", BUILTIN_DESIGN_SYSTEM_SKILL_MD),
    ("folio-fix-diagnostics", BUILTIN_FIX_DIAGNOSTICS_SKILL_MD),
    ("folio-citations-bib", BUILTIN_CITATIONS_BIB_SKILL_MD),
    ("folio-document-review", BUILTIN_DOCUMENT_REVIEW_SKILL_MD),
];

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

/// Context signals used to recommend relevant skills without writing `.agents/skills` upfront.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkillContextSignals {
    /// Whether the workspace follows Folio's project structure.
    pub is_folio_compliant: bool,
    /// Number of active compiler, LSP, or analyzer errors.
    pub diagnostic_error_count: usize,
    /// Whether the workspace contains `.bib` bibliography files.
    pub has_bib_files: bool,
    /// Whether the active editor tab is a design/style file (`style.typ`, `preamble.tex`, `_quarto.yml`, `style.css`).
    pub active_is_style_file: bool,
}

/// A contextual skill recommendation with a ready-to-use prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextualSkillSuggestion {
    /// Skill identifier (e.g., `folio-fix-diagnostics`).
    pub skill_name: String,
    /// Short UI chip label.
    pub label: String,
    /// Prompt referencing the skill to prefill or send.
    pub prompt: String,
}

/// Recommends up to two context-appropriate skills based on current workspace signals.
#[must_use]
pub fn suggest_contextual_skills(signals: &SkillContextSignals) -> Vec<ContextualSkillSuggestion> {
    let mut out = Vec::new();
    if !signals.is_folio_compliant {
        out.push(ContextualSkillSuggestion {
            skill_name: "folio-project-migration".to_owned(),
            label: "Migrate to Folio".to_owned(),
            prompt: "Use the folio-project-migration skill (.agents/skills/folio-project-migration/SKILL.md) to audit this workspace, ask me which engine/structure I want to use, and restructure it without losing content or assets.".to_owned(),
        });
    }
    if signals.diagnostic_error_count > 0 {
        out.push(ContextualSkillSuggestion {
            skill_name: "folio-fix-diagnostics".to_owned(),
            label: format!("Fix errors ({})", signals.diagnostic_error_count),
            prompt: "Use the folio-fix-diagnostics skill (.agents/skills/folio-fix-diagnostics/SKILL.md) to inspect the active compiler/LSP diagnostics and fix broken paths or syntax errors while keeping Folio's structure intact.".to_owned(),
        });
    }
    if signals.active_is_style_file {
        out.push(ContextualSkillSuggestion {
            skill_name: "folio-design-system".to_owned(),
            label: "Design system".to_owned(),
            prompt: "Use the folio-design-system skill (.agents/skills/folio-design-system/SKILL.md) to centralize visual styling in the workspace's single style file without mixing design code into content chapters.".to_owned(),
        });
    }
    if signals.has_bib_files {
        out.push(ContextualSkillSuggestion {
            skill_name: "folio-citations-bib".to_owned(),
            label: "Check citations".to_owned(),
            prompt: "Use the folio-citations-bib skill (.agents/skills/folio-citations-bib/SKILL.md) to validate `.bib` entries, wire the bibliography to the active engine, and fix unresolved citations.".to_owned(),
        });
    }
    if out.is_empty() {
        out.push(ContextualSkillSuggestion {
            skill_name: "folio-document-review".to_owned(),
            label: "Review document".to_owned(),
            prompt: "Use the folio-document-review skill (.agents/skills/folio-document-review/SKILL.md) to audit heading hierarchy, cross-references, and editorial consistency across the document.".to_owned(),
        });
        out.push(ContextualSkillSuggestion {
            skill_name: "folio-design-system".to_owned(),
            label: "Design system".to_owned(),
            prompt: "Use the folio-design-system skill (.agents/skills/folio-design-system/SKILL.md) to review and refine the workspace's centralized style file.".to_owned(),
        });
    }
    out.truncate(2);
    out
}

/// Discovers Agent Skills from built-ins, global `~/.agents/skills`, and workspace `.agents/skills` / `.folio/skills`.
#[must_use]
pub fn discover_skills(workspace_root: &Path) -> Vec<AgentSkill> {
    let mut by_name: BTreeMap<String, AgentSkill> = BTreeMap::new();

    for (name, raw_md) in BUILTIN_SKILLS {
        if let Some(builtin) = parse_skill_markdown(raw_md, None, true, name) {
            by_name.insert(builtin.name.clone(), builtin);
        }
    }

    if let Some(home) = dirs::home_dir() {
        scan_skill_dir(&home.join(".agents").join("skills"), &mut by_name);
    }

    for rel in [".claude/skills", ".folio/skills", ".agents/skills"] {
        scan_skill_dir(&workspace_root.join(rel), &mut by_name);
    }

    by_name.into_values().collect()
}

/// Writes `AGENTS.md` (if missing) and `.agents/skills/<skill_name>/SKILL.md` on demand
/// so both Folio's agent panel and external CLI/ACP agents can use the selected skill.
///
/// # Errors
///
/// Returns [`AgentError::Io`] if the skill is unknown or writing files fails.
pub fn scaffold_builtin_skill(
    workspace_root: &Path,
    skill_name: &str,
) -> Result<PathBuf, AgentError> {
    let (_, raw_md) = BUILTIN_SKILLS
        .iter()
        .find(|(name, _)| *name == skill_name)
        .ok_or_else(|| {
            AgentError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Unknown built-in skill: {skill_name}"),
            ))
        })?;
    let agents_md = workspace_root.join("AGENTS.md");
    if !agents_md.exists() {
        fs::write(&agents_md, DEFAULT_FOLIO_AGENTS_MD)?;
    }
    let skill_dir = workspace_root
        .join(".agents")
        .join("skills")
        .join(skill_name);
    fs::create_dir_all(&skill_dir)?;
    let skill_file = skill_dir.join("SKILL.md");
    let should_write = match fs::read_to_string(&skill_file) {
        Ok(existing) => {
            skill_name == "folio-project-migration"
                && existing.contains("Run `compile_typst` on the entry file")
        }
        Err(_) => true,
    };
    if should_write {
        fs::write(&skill_file, raw_md)?;
    }
    Ok(skill_file)
}

/// Writes `AGENTS.md` (if missing) and `.agents/skills/folio-project-migration/SKILL.md`
/// so both Folio's agent panel and external CLI agents (`agy`, `codex`, `claude`, `gemini`) can use them.
///
/// # Errors
///
/// Returns [`AgentError::Io`] if writing files fails.
pub fn scaffold_migration_skill(workspace_root: &Path) -> Result<PathBuf, AgentError> {
    scaffold_builtin_skill(workspace_root, "folio-project-migration")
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
            skills
                .iter()
                .any(|s| s.name == "folio-design-system" && s.builtin)
        );
        assert!(
            skills
                .iter()
                .any(|s| s.name == "folio-fix-diagnostics" && s.builtin)
        );
        assert!(
            skills
                .iter()
                .any(|s| s.name == "folio-citations-bib" && s.builtin)
        );
        assert!(
            skills
                .iter()
                .any(|s| s.name == "folio-document-review" && s.builtin)
        );

        let non_compliant = suggest_contextual_skills(&SkillContextSignals {
            is_folio_compliant: false,
            diagnostic_error_count: 2,
            ..Default::default()
        });
        assert_eq!(non_compliant.len(), 2);
        assert_eq!(non_compliant[0].skill_name, "folio-project-migration");
        assert_eq!(non_compliant[1].skill_name, "folio-fix-diagnostics");

        let healthy = suggest_contextual_skills(&SkillContextSignals {
            is_folio_compliant: true,
            ..Default::default()
        });
        assert_eq!(healthy[0].skill_name, "folio-document-review");
        assert!(
            skills.iter().any(|s| s.name == "custom-doc"
                && s.description == "Custom workflow"
                && !s.builtin)
        );

        let _ = fs::remove_dir_all(&temp);
    }
}
