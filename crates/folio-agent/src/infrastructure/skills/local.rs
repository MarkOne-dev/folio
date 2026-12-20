//! Local skill discovery, workspace cleanup, and contextual recommendations.

use super::frontmatter::parse_skill_markdown;
use super::remote::{load_cached_manifest, skills_cache_dir};
use super::{AgentSkill, ContextualSkillSuggestion, SkillContextSignals, SkillOrigin};
use crate::AgentError;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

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
                    origin: SkillOrigin::RemoteCatalog,
                },
            );
        }
    }

    if let Some(home) = dirs::home_dir() {
        scan_skill_dir(
            &home.join(".agents").join("skills"),
            SkillOrigin::Global,
            &mut by_name,
        );
    }

    for rel in [".claude/skills", ".folio/skills", ".agents/skills"] {
        scan_skill_dir(
            &workspace_root.join(rel),
            SkillOrigin::Workspace,
            &mut by_name,
        );
    }

    by_name.into_values().collect()
}

/// Removes an installed workspace skill directory from `.agents/skills/<skill_name>` (or `.folio/skills`).
///
/// # Errors
///
/// Returns [`AgentError::Io`] if deletion fails.
pub fn remove_workspace_skill(workspace_root: &Path, skill_name: &str) -> Result<(), AgentError> {
    for rel in [".agents/skills", ".folio/skills"] {
        let dir = workspace_root.join(rel).join(skill_name);
        if dir.is_dir() {
            fs::remove_dir_all(dir)?;
        }
    }
    Ok(())
}

fn scan_skill_dir(dir: &Path, origin: SkillOrigin, out: &mut BTreeMap<String, AgentSkill>) {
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
            if let Some(skill) = parse_skill_markdown(&raw, Some(skill_md), origin, &fallback) {
                out.insert(skill.name.clone(), skill);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_and_removes_workspace_skills_and_suggests_contextually() {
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
        assert!(skills.iter().any(|s| {
            s.name == "custom-doc"
                && s.description == "Custom workflow"
                && s.origin == SkillOrigin::Workspace
        }));

        assert!(remove_workspace_skill(&temp, "custom-doc").is_ok());
        assert!(!custom_dir.exists());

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
