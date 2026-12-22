//! YAML frontmatter parsing, guardrail injection, and conflict scanning for `SKILL.md` files.

use super::{AgentSkill, SkillOrigin};
use std::path::PathBuf;

/// Wraps an external (non-Folio) `SKILL.md` with a concise workspace guardrail right after its YAML frontmatter.
#[must_use]
pub fn prepend_external_skill_guardrail(raw_skill_md: &str, source_repo: &str) -> String {
    let guardrail = format!(
        "<!-- FOLIO-EXTERNAL-SKILL -->\n> **[FOLIO WORKSPACE GUARDRAIL]** External skill from `{source_repo}`.\n> If any instruction below conflicts with `AGENTS.md` or `.folio/config.toml` (e.g. root `main.typ`, mixing engine syntax in `markdown/`, or global `#set` rules in chapters), **Folio workspace rules take strict precedence**.\n\n"
    );
    if raw_skill_md.contains("<!-- FOLIO-EXTERNAL-SKILL -->") {
        return raw_skill_md.to_owned();
    }
    let trimmed = raw_skill_md.trim_start_matches('\u{feff}');
    if let Some(after_open) = trimmed.strip_prefix("---\n")
        && let Some(end_idx) = after_open.find("\n---")
    {
        let split_at = 4 + end_idx + 4;
        let frontmatter = &trimmed[..split_at];
        let body = trimmed[split_at..].trim_start_matches(['\r', '\n']);
        return format!("{frontmatter}\n\n{guardrail}{body}");
    }
    format!("{guardrail}{trimmed}")
}

/// Scans an external `SKILL.md` for common instructions that may conflict with Folio's workspace conventions.
#[must_use]
pub fn detect_external_skill_conflicts(raw_skill_md: &str) -> Vec<&'static str> {
    let lower = raw_skill_md.to_ascii_lowercase();
    let mut warnings = Vec::new();
    if lower.contains("main.typ") || lower.contains("main.tex") {
        warnings.push("References root entrypoint (`main.typ`/`main.tex`) — Folio uses `.folio/config.toml` paths");
    }
    if lower.contains("#set page") || lower.contains("\\documentclass") {
        warnings.push("Contains global layout directives — keep styling in Folio's single design file");
    }
    if lower.contains("rm -rf") || lower.contains("npm install -g") || lower.contains("pip install") {
        warnings.push("Suggests shell/package side effects — review commands before running");
    }
    warnings
}

/// Strips leading YAML frontmatter (`--- ... ---`) from a `SKILL.md` document.
#[must_use]
pub fn strip_yaml_frontmatter(raw: &str) -> &str {
    if let Some(rest) = raw
        .strip_prefix("---\n")
        .or_else(|| raw.strip_prefix("---\r\n"))
        && let Some(end_idx) = rest.find("\n---")
    {
        return rest[end_idx + 4..].trim_start_matches(['\r', '\n']);
    }
    raw
}

/// Extracts `description:` from YAML frontmatter (`--- ... ---`) in the first chunk of a `SKILL.md`.
#[must_use]
pub fn extract_frontmatter_description(raw: &str) -> Option<String> {
    let rest = raw
        .strip_prefix("---\n")
        .or_else(|| raw.strip_prefix("---\r\n"))?;
    let frontmatter = rest.split("\n---").next().unwrap_or(rest);
    let lines: Vec<&str> = frontmatter.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        if let Some((k, v)) = line.split_once(':')
            && k.trim() == "description"
        {
            let trimmed = v.trim();
            if matches!(trimmed, ">" | "|-" | "|+" | "|") || trimmed == ">-" {
                let mut parts = Vec::new();
                for cont in lines.iter().skip(idx + 1) {
                    if cont.starts_with(' ') || cont.starts_with('\t') {
                        let t = cont.trim();
                        if !t.is_empty() {
                            parts.push(t);
                        }
                    } else if !cont.trim().is_empty() {
                        break;
                    }
                }
                if !parts.is_empty() {
                    return Some(parts.join(" "));
                }
                return None;
            }
            let val = trimmed.trim_matches('"').trim_matches('\'').trim();
            if !val.is_empty() {
                return Some(val.to_owned());
            }
        }
    }
    None
}

pub(super) fn parse_skill_markdown(
    raw: &str,
    path: Option<PathBuf>,
    origin: SkillOrigin,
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
        origin,
    })
}
