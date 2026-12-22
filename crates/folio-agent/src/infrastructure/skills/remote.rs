//! Remote `MarkOne-dev/folio-skills` & `skills.sh` discovery, caching, and installation.

use super::frontmatter::{extract_frontmatter_description, prepend_external_skill_guardrail};
use super::{
    DEFAULT_FOLIO_AGENTS_MD, ESSENTIAL_FOLIO_SKILLS, FOLIO_SKILLS_REPO, RemoteSkillManifest,
    SkillsShSearchItem,
};
use crate::AgentError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FOLIO_SKILLS_MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/MarkOne-dev/folio-skills/main/skills-manifest.json";
const FOLIO_SKILLS_RAW_BASE: &str =
    "https://raw.githubusercontent.com/MarkOne-dev/folio-skills/main";
const FOLIO_SKILLS_API_BASE: &str =
    "https://api.github.com/repos/MarkOne-dev/folio-skills/contents";
const SKILLS_SH_SEARCH_API: &str = "https://www.skills.sh/api/search";
const DESCRIPTION_CACHE_TTL_SECS: u64 = 7 * 24 * 3600;

#[derive(Deserialize)]
struct SkillsShSearchResponse {
    #[serde(default)]
    skills: Vec<SkillsShSearchItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedSkillDescription {
    description: String,
    fetched_at_epoch: u64,
}

#[derive(Deserialize)]
struct GitHubContentEntry {
    name: String,
    #[serde(rename = "type")]
    kind: String,
    download_url: Option<String>,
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

fn http_client(timeout_secs: u64) -> Result<&'static reqwest::blocking::Client, AgentError> {
    static CLIENT: std::sync::OnceLock<Result<reqwest::blocking::Client, String>> =
        std::sync::OnceLock::new();
    let _ = timeout_secs;
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(20))
                .user_agent("Folio-Desktop/0.1")
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| AgentError::Io(std::io::Error::other(e.clone())))
}

fn now_epoch_secs_skills() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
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
    let content = fetch_full_skill_markdown(source_repo, skill_id)?;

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

/// Installs `folio-project-migration` from `MarkOne-dev/folio-skills` (or cache) into the workspace.
///
/// # Errors
///
/// Returns [`AgentError::Io`] if downloading or writing files fails.
pub fn scaffold_migration_skill(workspace_root: &Path) -> Result<PathBuf, AgentError> {
    install_remote_skill(workspace_root, "folio-project-migration")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::skills::frontmatter::strip_yaml_frontmatter;
    use crate::infrastructure::skills::format_installs_count;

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
        let conflicts = crate::infrastructure::skills::detect_external_skill_conflicts(&wrapped);
        assert_eq!(conflicts.len(), 2);
    }
}
