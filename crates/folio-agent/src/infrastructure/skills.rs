//! Open-standard workspace instructions (`AGENTS.md`) and Agent Skills (`.agents/skills/`),
//! backed by `MarkOne-dev/folio-skills` and the public `skills.sh` directory.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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
const SKILLS_SH_SEARCH_API: &str = "https://www.skills.sh/api/search";

/// Default `AGENTS.md` scaffolded when preparing a workspace for external or built-in agents.
pub const DEFAULT_FOLIO_AGENTS_MD: &str = r"# Folio Docs-as-Code Workspace

This repository uses **Folio** conventions:
- Project manifests live in `.folio/config.toml` and (for Typst/PDF Studio) `.folio/pdf.toml`.
- **Single-file design**: all layout, typography, presets, and theme rules live in one centralized style file per engine. Chapter files must stay focused on content.
- **Strict engine directory vs. Markdown**: engine files (`.typ`, `.tex`, `.qmd`) must use pure native syntax; `.md` files may include light HTML/CSS when targeting web/preview. In Dual mode, `markdown/` and `<engine>/` stay separated and share only `assets/images/`.
- Workspace skills live in `.agents/skills/<name>/SKILL.md`.
- **Precedence**: `.folio/config.toml` and this `AGENTS.md` strictly override any conflicting instructions in third-party skills. Never create parallel entrypoints (e.g. root `main.typ`) outside the configured Folio paths.
";

/// Essential official skills auto-provisioned into Folio workspaces when available.
pub const ESSENTIAL_FOLIO_SKILLS: &[&str] = &[
    "folio-design-system",
    "folio-fix-diagnostics",
    "folio-project-migration",
];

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

#[derive(Deserialize)]
struct SkillsShSearchResponse {
    #[serde(default)]
    skills: Vec<SkillsShSearchItem>,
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

fn http_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, AgentError> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent("Folio-Desktop/0.1")
        .build()
        .map_err(|e| AgentError::Io(std::io::Error::other(e)))
}

/// Fetches the latest `skills-manifest.json` from `MarkOne-dev/folio-skills` and updates local cache.
///
/// # Errors
///
/// Returns [`AgentError::Io`] when network/JSON/filesystem operations fail.
pub fn sync_remote_skills_manifest() -> Result<RemoteSkillManifest, AgentError> {
    let client = http_client(6)?;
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

/// Queries the public `skills.sh` search API (`https://www.skills.sh/api/search`).
///
/// # Errors
///
/// Returns [`AgentError::Io`] if the HTTP request or JSON parsing fails.
pub fn search_skills_sh(query: &str, limit: usize) -> Result<Vec<SkillsShSearchItem>, AgentError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let client = http_client(8)?;
    let resp = client
        .get(SKILLS_SH_SEARCH_API)
        .query(&[("q", trimmed), ("limit", &limit.clamp(1, 50).to_string())])
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|e| AgentError::Io(std::io::Error::other(e)))?;
    let parsed: SkillsShSearchResponse = resp
        .json()
        .map_err(|e| AgentError::Io(std::io::Error::other(e)))?;
    Ok(parsed.skills)
}

/// Fetches a curated feed of popular `skills.sh` entries across Folio-relevant topics
/// (`typst`, `latex`, `markdown`, `academic`, `git`), deduplicated and sorted by install count.
#[must_use]
pub fn fetch_popular_skills_sh() -> Vec<SkillsShSearchItem> {
    let mut by_id: BTreeMap<String, SkillsShSearchItem> = BTreeMap::new();
    for topic in ["typst", "latex", "markdown", "academic", "git"] {
        if let Ok(items) = search_skills_sh(topic, 8) {
            for item in items {
                by_id.entry(item.id.clone()).or_insert(item);
            }
        }
    }
    let mut out: Vec<SkillsShSearchItem> = by_id.into_values().collect();
    out.sort_by(|a, b| b.installs.cmp(&a.installs).then_with(|| a.name.cmp(&b.name)));
    out.truncate(30);
    out
}

const DESCRIPTION_CACHE_TTL_SECS: u64 = 7 * 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedSkillDescription {
    description: String,
    fetched_at_epoch: u64,
}

fn now_epoch_secs_skills() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Loads non-expired skill descriptions from the L2 disk cache (`~/.local/share/folio/skills_cache/descriptions.json`).
#[must_use]
pub fn load_cached_descriptions() -> HashMap<String, Option<String>> {
    let Some(path) = skills_cache_dir().map(|d| d.join("descriptions.json")) else {
        return HashMap::new();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(map) = serde_json::from_str::<HashMap<String, CachedSkillDescription>>(&raw) else {
        return HashMap::new();
    };
    let now = now_epoch_secs_skills();
    map.into_iter()
        .filter(|(_, entry)| now.saturating_sub(entry.fetched_at_epoch) <= DESCRIPTION_CACHE_TTL_SECS)
        .map(|(id, entry)| (id, Some(entry.description)))
        .collect()
}

/// Persists resolved skill descriptions into the L2 disk cache.
pub fn save_cached_descriptions<S: std::hash::BuildHasher>(
    entries: &HashMap<String, Option<String>, S>,
) {
    let Some(dir) = skills_cache_dir() else {
        return;
    };
    let _ = fs::create_dir_all(&dir);
    let now = now_epoch_secs_skills();
    let serializable: HashMap<&str, CachedSkillDescription> = entries
        .iter()
        .filter_map(|(id, desc)| {
            desc.as_ref().map(|d| {
                (
                    id.as_str(),
                    CachedSkillDescription {
                        description: d.clone(),
                        fetched_at_epoch: now,
                    },
                )
            })
        })
        .collect();
    if let Ok(encoded) = serde_json::to_string(&serializable) {
        let _ = fs::write(dir.join("descriptions.json"), encoded);
    }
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

/// Fetches the full `SKILL.md` content for a `skills.sh` repository entry (for detail preview).
///
/// # Errors
///
/// Returns [`AgentError::Io`] if no `SKILL.md` can be fetched.
pub fn fetch_full_skill_markdown(
    source_repo: &str,
    skill_id: &str,
) -> Result<String, AgentError> {
    if !source_repo.contains('/') {
        return Err(AgentError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("External source '{source_repo}' does not host SKILL.md on GitHub"),
        )));
    }
    let client = http_client(6)?;
    let candidates = [
        format!("https://raw.githubusercontent.com/{source_repo}/main/skills/{skill_id}/SKILL.md"),
        format!("https://raw.githubusercontent.com/{source_repo}/main/{skill_id}/SKILL.md"),
        format!("https://raw.githubusercontent.com/{source_repo}/main/SKILL.md"),
        format!("https://raw.githubusercontent.com/{source_repo}/master/skills/{skill_id}/SKILL.md"),
        format!("https://raw.githubusercontent.com/{source_repo}/master/{skill_id}/SKILL.md"),
        format!("https://raw.githubusercontent.com/{source_repo}/master/SKILL.md"),
    ];
    for url in candidates {
        if let Ok(resp) = client.get(&url).send()
            && resp.status().is_success()
            && let Ok(text) = resp.text()
            && !text.trim().is_empty()
        {
            return Ok(text);
        }
    }
    Err(AgentError::Io(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        format!("Could not fetch SKILL.md for {source_repo}/{skill_id}"),
    )))
}

/// Fetches only the first 2 KB of `SKILL.md` for a `skills.sh` item to extract its `description`.
#[must_use]
pub fn fetch_skill_description_for_item(item: &SkillsShSearchItem) -> Option<String> {
    let client = http_client(3).ok()?;
    let candidates = [
        format!(
            "https://raw.githubusercontent.com/{}/main/skills/{}/SKILL.md",
            item.source, item.skill_id
        ),
        format!(
            "https://raw.githubusercontent.com/{}/main/{}/SKILL.md",
            item.source, item.skill_id
        ),
        format!(
            "https://raw.githubusercontent.com/{}/main/SKILL.md",
            item.source
        ),
    ];
    for url in candidates {
        if let Ok(resp) = client.get(&url).header("Range", "bytes=0-2048").send()
            && (resp.status().is_success() || resp.status().as_u16() == 206)
            && let Ok(text) = resp.text()
            && let Some(desc) = extract_frontmatter_description(&text)
        {
            return Some(desc);
        }
    }
    None
}

/// Hydrates up to `max_fetch` `skills.sh` item descriptions concurrently (capped at 4 workers).
#[must_use]
pub fn hydrate_skills_sh_descriptions_batch(
    items: &[SkillsShSearchItem],
    max_fetch: usize,
) -> Vec<(String, Option<String>)> {
    let batch: Vec<&SkillsShSearchItem> = items.iter().take(max_fetch).collect();
    if batch.is_empty() {
        return Vec::new();
    }
    let mut results = Vec::with_capacity(batch.len());
    for chunk in batch.chunks(4) {
        std::thread::scope(|s| {
            let handles: Vec<_> = chunk
                .iter()
                .map(|item| {
                    s.spawn(move || {
                        let desc = fetch_skill_description_for_item(item);
                        (item.id.clone(), desc)
                    })
                })
                .collect();
            for h in handles {
                if let Ok(pair) = h.join() {
                    results.push(pair);
                }
            }
        });
    }
    results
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

    let client = http_client(8)?;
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
pub fn install_remote_skill(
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

/// Installs any skill from a public GitHub `owner/repo` listed on `skills.sh` into
/// `<workspace>/.agents/skills/<skill_id>/SKILL.md`.
///
/// # Errors
///
/// Returns [`AgentError::Io`] if no `SKILL.md` can be fetched or written.
pub fn install_skill_from_repo(
    workspace_root: &Path,
    source_repo: &str,
    skill_id: &str,
) -> Result<PathBuf, AgentError> {
    if source_repo == FOLIO_SKILLS_REPO {
        return install_remote_skill(workspace_root, skill_id);
    }
    let client = http_client(8)?;
    let candidates = [
        format!("https://raw.githubusercontent.com/{source_repo}/main/skills/{skill_id}/SKILL.md"),
        format!("https://raw.githubusercontent.com/{source_repo}/main/{skill_id}/SKILL.md"),
        format!("https://raw.githubusercontent.com/{source_repo}/main/SKILL.md"),
        format!("https://raw.githubusercontent.com/{source_repo}/master/skills/{skill_id}/SKILL.md"),
        format!("https://raw.githubusercontent.com/{source_repo}/master/{skill_id}/SKILL.md"),
        format!("https://raw.githubusercontent.com/{source_repo}/master/SKILL.md"),
    ];

    let mut fetched = None;
    for url in candidates {
        if let Ok(resp) = client.get(&url).send()
            && resp.status().is_success()
            && let Ok(text) = resp.text()
            && !text.trim().is_empty()
        {
            fetched = Some(text);
            break;
        }
    }

    let Some(content) = fetched else {
        return Err(AgentError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("Could not fetch SKILL.md for {source_repo}/{skill_id}"),
        )));
    };

    let agents_md = workspace_root.join("AGENTS.md");
    if !agents_md.exists() {
        fs::write(&agents_md, DEFAULT_FOLIO_AGENTS_MD)?;
    }

    let skill_dir = workspace_root.join(".agents").join("skills").join(skill_id);
    fs::create_dir_all(&skill_dir)?;
    let skill_file = skill_dir.join("SKILL.md");
    let guarded = prepend_external_skill_guardrail(&content, source_repo);
    fs::write(&skill_file, guarded)?;
    Ok(skill_file)
}

/// Ensures `AGENTS.md` and [`ESSENTIAL_FOLIO_SKILLS`] exist in `<workspace_root>/.agents/skills/`.
///
/// Returns the names of skills newly installed during this call. Best-effort: skips any skill
/// that cannot be fetched offline without failing workspace startup.
#[must_use]
pub fn ensure_essential_folio_skills(workspace_root: &Path) -> Vec<String> {
    let agents_md = workspace_root.join("AGENTS.md");
    if !agents_md.exists() {
        let _ = fs::write(&agents_md, DEFAULT_FOLIO_AGENTS_MD);
    }
    let mut installed = Vec::new();
    for skill_name in ESSENTIAL_FOLIO_SKILLS {
        let target = workspace_root
            .join(".agents")
            .join("skills")
            .join(skill_name)
            .join("SKILL.md");
        if !target.exists() && install_remote_skill(workspace_root, skill_name).is_ok() {
            installed.push((*skill_name).to_owned());
        }
    }
    installed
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

/// Installs `folio-project-migration` from `MarkOne-dev/folio-skills` (or cache) into the workspace.
///
/// # Errors
///
/// Returns [`AgentError::Io`] if downloading or writing files fails.
pub fn scaffold_migration_skill(workspace_root: &Path) -> Result<PathBuf, AgentError> {
    install_remote_skill(workspace_root, "folio-project-migration")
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

fn parse_skill_markdown(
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

    #[test]
    fn parses_skills_sh_search_response_and_formats_installs() {
        let json = r#"{
            "query": "typst",
            "skills": [
                {
                    "id": "lucifer1004/claude-skill-typst/typst",
                    "source": "lucifer1004/claude-skill-typst",
                    "skillId": "typst",
                    "name": "typst",
                    "installs": 2451
                }
            ]
        }"#;
        let parsed: Result<SkillsShSearchResponse, _> = serde_json::from_str(json);
        assert!(parsed.is_ok());
        if let Ok(res) = parsed {
            assert_eq!(res.skills.len(), 1);
            assert_eq!(res.skills[0].source, "lucifer1004/claude-skill-typst");
            assert_eq!(res.skills[0].installs, 2451);
        }
        assert_eq!(format_installs_count(2451), "2.4k installs");
        assert_eq!(format_installs_count(301), "301 installs");
        assert_eq!(format_installs_count(1), "1 install");
        assert_eq!(
            extract_frontmatter_description("---\nname: typst\ndescription: \"Typst helper\"\n---\n# Body"),
            Some("Typst helper".to_owned())
        );
        assert_eq!(
            extract_frontmatter_description("---\nname: slides\ndescription: >\n  Line one\n  line two\n---\n# Body"),
            Some("Line one line two".to_owned())
        );
        assert_eq!(extract_frontmatter_description("No frontmatter"), None);
        assert_eq!(
            strip_yaml_frontmatter("---\nname: typst\n---\n\n# Typst\nBody"),
            "# Typst\nBody"
        );

        let wrapped = prepend_external_skill_guardrail(
            "---\nname: ext\ndescription: \"Test\"\n---\n# Title\nUse main.typ and #set page()",
            "someone/repo",
        );
        assert!(wrapped.starts_with("---\nname: ext"));
        assert!(wrapped.contains("<!-- FOLIO-EXTERNAL-SKILL -->"));
        assert!(wrapped.contains("# Title"));
        let conflicts = detect_external_skill_conflicts(&wrapped);
        assert_eq!(conflicts.len(), 2);
    }
}
