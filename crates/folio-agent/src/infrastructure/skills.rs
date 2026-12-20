//! Open-standard workspace instructions (`AGENTS.md`) and Agent Skills (`.agents/skills/`),
//! backed by the remote `MarkOne-dev/folio-skills` (`skills.sh`) repository with local caching.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::AgentError;

/// Official Folio skills repository slug on GitHub / `skills.sh`.
pub const FOLIO_SKILLS_REPO: &str = "MarkOne-dev/folio-skills";

const FOLIO_SKILLS_MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/MarkOne-dev/folio-skills/main/skills-manifest.json";
const FOLIO_SKILLS_RAW_BASE: &str =
    "https://raw.githubusercontent.com/MarkOne-dev/folio-skills/main";
const FOLIO_SKILLS_API_BASE: &str =
    "https://api.github.com/repos/MarkOne-dev/folio-skills/contents";

/// Default `AGENTS.md` scaffolded when preparing a workspace for external or built-in agents.
pub const DEFAULT_FOLIO_AGENTS_MD: &str = r"# Folio Docs-as-Code Workspace

This repository uses **Folio** conventions:
- Project manifests live in `.folio/config.toml` and (for Typst/PDF Studio) `.folio/pdf.toml`.
- **Single-file design**: all layout, typography, presets, and theme rules live in one centralized style file per engine. Chapter files must stay focused on content.
- **Strict engine directory vs. Markdown**: engine files (`.typ`, `.tex`, `.qmd`) must use pure native syntax; `.md` files may include light HTML/CSS when targeting web/preview. In Dual mode, `markdown/` and `<engine>/` stay separated and share only `assets/images/`.
- Workspace skills live in `.agents/skills/<name>/SKILL.md`.
";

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
    /// `true` when provided from the remote `MarkOne-dev/folio-skills` catalog rather than installed on disk.
    pub builtin: bool,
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

/// Returns the local cache directory (`~/.local/share/folio/skills_cache`).
#[must_use]
pub fn skills_cache_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("folio").join("skills_cache"))
}

/// Loads the cached `skills-manifest.json` from disk if available.
#[must_use]
pub fn load_cached_manifest() -> Option<RemoteSkillManifest> {
    let path = skills_cache_dir()?.join("manifest.json");
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Fetches the latest `skills-manifest.json` from `MarkOne-dev/folio-skills` and updates local cache.
///
/// # Errors
///
/// Returns [`AgentError::Io`] when network/JSON/filesystem operations fail.
pub fn sync_remote_skills_manifest() -> Result<RemoteSkillManifest, AgentError> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(6))
        .user_agent("Folio-Desktop/0.1")
        .build()
        .map_err(|e| AgentError::Io(std::io::Error::other(e)))?;

    let resp = client
        .get(FOLIO_SKILLS_MANIFEST_URL)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|e| AgentError::Io(std::io::Error::other(e)))?;
    let manifest: RemoteSkillManifest = resp
        .json()
        .map_err(|e| AgentError::Io(std::io::Error::other(e)))?;

    if let Some(cache_dir) = skills_cache_dir() {
        let _ = fs::create_dir_all(&cache_dir);
        if let Ok(encoded) = serde_json::to_string_pretty(&manifest) {
            let _ = fs::write(cache_dir.join("manifest.json"), encoded);
        }
    }
    Ok(manifest)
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

/// Discovers Agent Skills from cached `MarkOne-dev/folio-skills` catalog, global `~/.agents/skills`,
/// and workspace `.agents/skills` / `.folio/skills`.
#[must_use]
pub fn discover_skills(workspace_root: &Path) -> Vec<AgentSkill> {
    let mut by_name: BTreeMap<String, AgentSkill> = BTreeMap::new();

    if let Some(manifest) = load_cached_manifest() {
        for entry in manifest.skills {
            let cached_body = skills_cache_dir()
                .map(|d| d.join(&entry.name).join("SKILL.md"))
                .and_then(|p| fs::read_to_string(p).ok())
                .unwrap_or_default();
            by_name.insert(
                entry.name.clone(),
                AgentSkill {
                    name: entry.name,
                    description: entry.description,
                    body: cached_body,
                    path: None,
                    builtin: true,
                },
            );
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

#[derive(Deserialize)]
struct GitHubContentEntry {
    name: String,
    #[serde(rename = "type")]
    kind: String,
    download_url: Option<String>,
}

fn fetch_and_cache_remote_skill(skill_name: &str) -> Result<PathBuf, AgentError> {
    let cache_skill_dir = skills_cache_dir()
        .ok_or_else(|| AgentError::Io(std::io::Error::other("missing local data directory")))?
        .join(skill_name);
    let cache_skill_md = cache_skill_dir.join("SKILL.md");

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("Folio-Desktop/0.1")
        .build()
        .map_err(|e| AgentError::Io(std::io::Error::other(e)))?;

    let skill_url = format!("{FOLIO_SKILLS_RAW_BASE}/skills/{skill_name}/SKILL.md");
    match client
        .get(&skill_url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .and_then(reqwest::blocking::Response::text)
    {
        Ok(skill_md) => {
            fs::create_dir_all(&cache_skill_dir)?;
            fs::write(&cache_skill_md, skill_md)?;

            let refs_api = format!("{FOLIO_SKILLS_API_BASE}/skills/{skill_name}/references");
            if let Ok(resp) = client.get(&refs_api).send()
                && resp.status().is_success()
                && let Ok(entries) = resp.json::<Vec<GitHubContentEntry>>()
            {
                let refs_dir = cache_skill_dir.join("references");
                let _ = fs::create_dir_all(&refs_dir);
                for entry in entries {
                    if entry.kind == "file"
                        && let Some(dl_url) = entry.download_url
                        && let Ok(ref_resp) = client.get(&dl_url).send()
                        && let Ok(ref_text) = ref_resp.text()
                    {
                        let _ = fs::write(refs_dir.join(&entry.name), ref_text);
                    }
                }
            }
            Ok(cache_skill_dir)
        }
        Err(err) => {
            if cache_skill_md.is_file() {
                Ok(cache_skill_dir)
            } else {
                Err(AgentError::Io(std::io::Error::other(err)))
            }
        }
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), AgentError> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Downloads a skill (and its `references/`) from `MarkOne-dev/folio-skills` (or local cache)
/// into `<workspace>/.agents/skills/<skill_name>/`, and writes `AGENTS.md` if missing.
///
/// # Errors
///
/// Returns [`AgentError::Io`] if downloading or writing files fails.
pub fn scaffold_builtin_skill(
    workspace_root: &Path,
    skill_name: &str,
) -> Result<PathBuf, AgentError> {
    let agents_md = workspace_root.join("AGENTS.md");
    if !agents_md.exists() {
        fs::write(&agents_md, DEFAULT_FOLIO_AGENTS_MD)?;
    }

    let skill_dir = workspace_root
        .join(".agents")
        .join("skills")
        .join(skill_name);
    let skill_file = skill_dir.join("SKILL.md");

    let cached_dir = fetch_and_cache_remote_skill(skill_name)?;
    copy_dir_recursive(&cached_dir, &skill_dir)?;
    Ok(skill_file)
}

/// Installs `folio-project-migration` from `MarkOne-dev/folio-skills` (or cache) into the workspace.
///
/// # Errors
///
/// Returns [`AgentError::Io`] if downloading or writing files fails.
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
    fn discovers_workspace_skills_and_suggests_contextually() {
        let temp = std::env::temp_dir().join(format!("folio-skills-test-{}", std::process::id()));
        let custom_dir = temp.join(".agents").join("skills").join("custom-doc");
        let _ = fs::remove_dir_all(&temp);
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
            skills.iter().any(|s| s.name == "custom-doc"
                && s.description == "Custom workflow"
                && !s.builtin)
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

        let _ = fs::remove_dir_all(&temp);
    }
}
