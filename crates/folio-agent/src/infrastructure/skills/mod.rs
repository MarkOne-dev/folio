//! Open-standard workspace instructions (`AGENTS.md`) and Agent Skills (`.agents/skills/`),
//! backed by `MarkOne-dev/folio-skills` and the public `skills.sh` directory.

mod frontmatter;
mod local;
mod remote;

pub use frontmatter::{
    detect_external_skill_conflicts, extract_frontmatter_description,
    prepend_external_skill_guardrail, strip_yaml_frontmatter,
};
pub use local::{
    discover_skills, load_workspace_instructions, remove_workspace_skill, suggest_contextual_skills,
};
pub use remote::{
    ensure_essential_folio_skills, fetch_full_skill_markdown, fetch_popular_skills_sh,
    fetch_skill_description_for_item, hydrate_skills_sh_descriptions_batch, install_remote_skill,
    install_skill_from_repo, load_cached_descriptions, load_cached_manifest,
    save_cached_descriptions, scaffold_migration_skill, search_skills_sh, skills_cache_dir,
    sync_remote_skills_manifest,
};

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Official Folio skills repository slug on GitHub / `skills.sh`.
pub const FOLIO_SKILLS_REPO: &str = "MarkOne-dev/folio-skills";

/// Essential official skills auto-provisioned into Folio workspaces when available.
pub const ESSENTIAL_FOLIO_SKILLS: &[&str] = &[
    "folio-design-system",
    "folio-fix-diagnostics",
    "folio-project-migration",
    "folio-skill-adapter",
];

/// Default `AGENTS.md` scaffolded when preparing a workspace for external or built-in agents.
pub const DEFAULT_FOLIO_AGENTS_MD: &str = r"# Folio Docs-as-Code Workspace

This repository uses **Folio** conventions (Typst + Pandoc):
- Project manifests live in `.folio/config.toml` and `.folio/pdf.toml` (including style `preset` such as `apa-7` / `ieee` / `clean-report` / `minimal` and `language`).
- **Single-file design**: all global layout, typography, margins, and `#set`/`#show` rules live in `templates/style.typ`. Content chapters must never duplicate `#set page(...)` or global styling.
- **Authoring model (Markdown + `{=typst}`)**: write chapters in clean Markdown (`.md`) using BibTeX citations (`[@key]` with `references.bib`) and `$...$` math. Use raw ```` ```{=typst} ... ``` ```` blocks only for advanced layout (e.g., complex grids or tables) — never write raw HTML in `.md` files.
- **Project structure**: Academic reports use `front-matter/`, `chapters/`, `back-matter/`, `annexes/`, `assets/images/`, and `references.bib` (or `content/` for Simple layout).
- Workspace skills live in `.agents/skills/<name>/SKILL.md`.
- **Precedence**: `.folio/config.toml`, `.folio/pdf.toml`, and this `AGENTS.md` strictly override any conflicting instructions in third-party skills. Never create parallel entrypoints outside the configured Folio paths.
";

/// Origin of a discovered [`AgentSkill`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillOrigin {
    /// Installed inside the current workspace (`.agents/skills`, `.folio/skills`, or `.claude/skills`).
    Workspace,
    /// Installed globally in `~/.agents/skills`.
    Global,
    /// Listed in the cached remote `MarkOne-dev/folio-skills` catalog (installed on demand).
    RemoteCatalog,
}

impl SkillOrigin {
    /// Human-readable badge label for UI rendering.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Workspace => "Workspace",
            Self::Global => "Global",
            Self::RemoteCatalog => "Remote",
        }
    }
}

/// Remote manifest entry in `skills-manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteSkillEntry {
    /// Skill identifier (e.g., `folio-project-migration`).
    pub name: String,
    /// Short description for discovery & UI.
    pub description: String,
    /// Relative path inside `MarkOne-dev/folio-skills` (e.g., `skills/folio-project-migration/SKILL.md`).
    pub path: String,
}

/// Top-level `skills-manifest.json` served from `MarkOne-dev/folio-skills`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteSkillManifest {
    /// Schema version.
    #[serde(default)]
    pub version: u32,
    /// Source repository slug.
    #[serde(default)]
    pub repository: String,
    /// Published skills in this repository.
    #[serde(default)]
    pub skills: Vec<RemoteSkillEntry>,
}

/// Search hit returned by `https://www.skills.sh/api/search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsShSearchItem {
    /// Composite identifier (`owner/repo/skillId`).
    pub id: String,
    /// GitHub `owner/repo` slug.
    pub source: String,
    /// Skill identifier within the repository.
    pub skill_id: String,
    /// Display name.
    pub name: String,
    /// Total install count reported by `skills.sh`.
    #[serde(default)]
    pub installs: u64,
}

/// Formats an install count concisely (e.g., `2451` -> `"2.4k installs"`).
#[must_use]
pub fn format_installs_count(installs: u64) -> String {
    if installs >= 1_000 {
        let whole = installs / 1_000;
        let tenths = (installs % 1_000) / 100;
        if tenths == 0 {
            format!("{whole}k installs")
        } else {
            format!("{whole}.{tenths}k installs")
        }
    } else if installs == 1 {
        "1 install".to_owned()
    } else {
        format!("{installs} installs")
    }
}

/// A discovered Agent Skill following the open `SKILL.md` standard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSkill {
    /// Skill identifier from YAML frontmatter `name` (or directory name).
    pub name: String,
    /// Short description from YAML frontmatter `description`.
    pub description: String,
    /// Full Markdown body of `SKILL.md`.
    pub body: String,
    /// Path to `SKILL.md` on disk (`None` for remote catalog skills not yet installed locally).
    pub path: Option<PathBuf>,
    /// Where this skill was discovered.
    pub origin: SkillOrigin,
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
