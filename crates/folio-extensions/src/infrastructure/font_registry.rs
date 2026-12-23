//! Fontsource font catalog, on-demand preview `.ttf` fetcher, and `~/.folio/fonts` installer.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use folio_kernel::DomainError;
use serde::{Deserialize, Serialize};

use super::FsJsonCache;

const FONTSOURCE_LIST_URL: &str = "https://api.fontsource.org/v1/fonts";
const FONTSOURCE_DETAIL_URL: &str = "https://api.fontsource.org/v1/fonts";

/// Lightweight catalog entry returned by `GET https://api.fontsource.org/v1/fonts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontCatalogEntry {
    /// Stable Fontsource identifier (e.g., `"inter"`, `"roboto"`).
    pub id: String,
    /// Display family name (e.g., `"Inter"`, `"Roboto"`).
    pub family: String,
    /// Supported script subsets (e.g., `["latin", "latin-ext"]`).
    #[serde(default)]
    pub subsets: Vec<String>,
    /// Available numeric weights (e.g., `[400, 500, 600, 700]`).
    #[serde(default)]
    pub weights: Vec<u16>,
    /// Available styles (`"normal"`, `"italic"`).
    #[serde(default)]
    pub styles: Vec<String>,
    /// Default subset (`"latin"` for most fonts).
    #[serde(rename = "defSubset", default = "default_subset")]
    pub def_subset: String,
    /// Font category (`"sans-serif"`, `"serif"`, `"monospace"`, `"display"`, `"handwriting"`).
    #[serde(default)]
    pub category: String,
    /// SPDX or font license identifier (e.g., `"OFL-1.1"`).
    #[serde(default)]
    pub license: String,
}

fn default_subset() -> String {
    "latin".to_owned()
}

/// Returns the user's Folio fonts directory (`~/.folio/fonts`).
#[must_use]
pub fn folio_fonts_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".folio")
        .join("fonts")
}

/// Returns the temporary font preview cache directory (`~/.folio/cache/font-previews`).
#[must_use]
pub fn font_preview_cache_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".folio")
        .join("cache")
        .join("font-previews")
}

fn font_catalog_cache() -> FsJsonCache {
    FsJsonCache::new(
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".folio")
            .join("cache")
            .join("fontsource.json"),
    )
}

/// Loads cached Fontsource catalog if present on disk.
#[must_use]
pub fn load_cached_font_catalog() -> Vec<FontCatalogEntry> {
    font_catalog_cache().load().unwrap_or_default()
}

/// Fetches the Fontsource font catalog from `api.fontsource.org` and updates the local cache.
///
/// # Errors
///
/// Returns [`DomainError::Infrastructure`] if the HTTP request or JSON parsing fails.
pub fn fetch_fontsource_catalog() -> Result<Vec<FontCatalogEntry>, DomainError> {
    let client = http_client(20)?;
    let resp = client
        .get(FONTSOURCE_LIST_URL)
        .send()
        .map_err(|err| DomainError::Infrastructure(format!("Fontsource request failed: {err}")))?;
    if !resp.status().is_success() {
        return Err(DomainError::Infrastructure(format!(
            "Fontsource returned HTTP {}",
            resp.status()
        )));
    }
    let mut entries: Vec<FontCatalogEntry> = resp
        .json()
        .map_err(|err| DomainError::Infrastructure(format!("Fontsource JSON parse failed: {err}")))?;
    entries.sort_by(|a, b| a.family.cmp(&b.family));
    let _ = font_catalog_cache().save(&entries);
    Ok(entries)
}

/// Fetches a single regular `.ttf` file for live preview rendering (cached under `~/.folio/cache/font-previews`).
///
/// # Errors
///
/// Returns [`DomainError::Infrastructure`] if the font metadata or `.ttf` download fails.
pub fn fetch_font_preview_ttf(font_id: &str, def_subset: &str) -> Result<Vec<u8>, DomainError> {
    let cache_dir = font_preview_cache_dir();
    let cache_path = cache_dir.join(format!("{font_id}.ttf"));
    if let Ok(bytes) = fs::read(&cache_path)
        && !bytes.is_empty()
    {
        return Ok(bytes);
    }

    let detail = fetch_font_detail(font_id)?;
    let subset = if def_subset.is_empty() {
        detail
            .get("defSubset")
            .and_then(|v| v.as_str())
            .unwrap_or("latin")
    } else {
        def_subset
    };

    let ttf_url = pick_preview_ttf_url(&detail, subset).ok_or_else(|| {
        DomainError::NotFound(format!("No .ttf preview URL found for font '{font_id}'"))
    })?;

    let client = http_client(20)?;
    let bytes = client
        .get(&ttf_url)
        .send()
        .and_then(reqwest::blocking::Response::bytes)
        .map_err(|err| DomainError::Infrastructure(format!("Failed to download preview .ttf: {err}")))?
        .to_vec();

    let _ = fs::create_dir_all(&cache_dir);
    let _ = fs::write(&cache_path, &bytes);
    Ok(bytes)
}

/// Installs the main `.ttf` weights (`400`, `500`, `600`, `700` in `normal` & `italic`) into `~/.folio/fonts`.
///
/// # Errors
///
/// Returns [`DomainError::Infrastructure`] if metadata fetching, downloading, or writing fails.
pub fn install_fontsource_family(font_id: &str) -> Result<Vec<PathBuf>, DomainError> {
    let fonts_dir = folio_fonts_dir();
    fs::create_dir_all(&fonts_dir)?;

    let detail = fetch_font_detail(font_id)?;
    let subset = detail
        .get("defSubset")
        .and_then(|v| v.as_str())
        .unwrap_or("latin");

    let mut targets = Vec::new();
    if let Some(variants) = detail.get("variants").and_then(|v| v.as_object()) {
        for weight in ["400", "500", "600", "700"] {
            let Some(styles) = variants.get(weight).and_then(|v| v.as_object()) else {
                continue;
            };
            for style in ["normal", "italic"] {
                if let Some(url) = extract_ttf_url_for(styles.get(style), subset) {
                    targets.push((format!("{font_id}-{weight}-{style}.ttf"), url));
                }
            }
        }
        if targets.is_empty()
            && let Some(url) = pick_preview_ttf_url(&detail, subset)
        {
            targets.push((format!("{font_id}-400-normal.ttf"), url));
        }
    }

    if targets.is_empty() {
        return Err(DomainError::NotFound(format!(
            "No downloadable .ttf variants found for '{font_id}'"
        )));
    }

    let client = http_client(30)?;
    let mut installed = Vec::new();
    for (filename, url) in targets {
        let bytes = client
            .get(&url)
            .send()
            .and_then(reqwest::blocking::Response::bytes)
            .map_err(|err| {
                DomainError::Infrastructure(format!("Failed to download '{filename}': {err}"))
            })?;
        let dest = fonts_dir.join(filename);
        fs::write(&dest, &bytes)?;
        installed.push(dest);
    }
    Ok(installed)
}

/// Removes all installed `.ttf` files belonging to `font_id` from `~/.folio/fonts`.
///
/// # Errors
///
/// Returns [`DomainError::Infrastructure`] if directory inspection or removal fails.
pub fn uninstall_fontsource_family(font_id: &str) -> Result<(), DomainError> {
    let fonts_dir = folio_fonts_dir();
    if !fonts_dir.is_dir() {
        return Ok(());
    }
    let prefix = format!("{font_id}-");
    for entry in fs::read_dir(&fonts_dir)?.flatten() {
        let path = entry.path();
        if let Some(name) = path.file_name().and_then(|n| n.to_str())
            && name.starts_with(&prefix)
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ttf"))
        {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// Lists Fontsource font IDs currently installed in `~/.folio/fonts`.
#[must_use]
pub fn list_installed_folio_fonts() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let fonts_dir = folio_fonts_dir();
    let Ok(entries) = fs::read_dir(&fonts_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if !path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ttf"))
        {
            continue;
        }
        // Files installed by Folio are named `{font_id}-{weight}-{style}.ttf`.
        let mut parts = stem.rsplitn(3, '-');
        let style = parts.next();
        let weight = parts.next();
        let id = parts.next();
        if let (Some(id), Some(w), Some(s)) = (id, weight, style)
            && w.chars().all(|c| c.is_ascii_digit())
            && (s == "normal" || s == "italic")
        {
            out.insert(id.to_owned());
        }
    }
    out
}

fn fetch_font_detail(font_id: &str) -> Result<serde_json::Value, DomainError> {
    let client = http_client(20)?;
    let url = format!("{FONTSOURCE_DETAIL_URL}/{font_id}");
    let resp = client
        .get(&url)
        .send()
        .map_err(|err| DomainError::Infrastructure(format!("Fontsource detail failed: {err}")))?;
    if !resp.status().is_success() {
        return Err(DomainError::Infrastructure(format!(
            "Fontsource detail returned HTTP {}",
            resp.status()
        )));
    }
    resp.json()
        .map_err(|err| DomainError::Infrastructure(format!("Fontsource detail JSON failed: {err}")))
}

fn pick_preview_ttf_url(detail: &serde_json::Value, preferred_subset: &str) -> Option<String> {
    let variants = detail.get("variants")?.as_object()?;
    for weight in ["400", "500", "300"] {
        if let Some(styles) = variants.get(weight).and_then(|v| v.as_object())
            && let Some(url) = extract_ttf_url_for(styles.get("normal"), preferred_subset)
        {
            return Some(url);
        }
    }
    variants.values().find_map(|styles| {
        styles
            .as_object()
            .and_then(|map| map.values().find_map(|s| extract_ttf_url_for(Some(s), preferred_subset)))
    })
}

fn extract_ttf_url_for(style_val: Option<&serde_json::Value>, subset: &str) -> Option<String> {
    let subsets = style_val?.as_object()?;
    let entry = subsets
        .get(subset)
        .or_else(|| subsets.get("latin"))
        .or_else(|| subsets.values().next())?;
    entry
        .get("url")
        .and_then(|u| u.get("ttf"))
        .and_then(|t| t.as_str())
        .map(str::to_owned)
}

fn http_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, DomainError> {
    reqwest::blocking::Client::builder()
        .user_agent("Folio-Desktop")
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|err| DomainError::Infrastructure(format!("HTTP client init failed: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_ttf_url_from_fontsource_detail_json() {
        let json: serde_json::Value = serde_json::json!({
            "id": "roboto",
            "defSubset": "latin",
            "variants": {
                "400": {
                    "normal": {
                        "latin": {
                            "url": {
                                "woff2": "https://cdn.jsdelivr.net/fontsource/fonts/roboto@5.3.1/latin-400-normal.woff2",
                                "ttf": "https://cdn.jsdelivr.net/fontsource/fonts/roboto@5.3.1/latin-400-normal.ttf"
                            }
                        }
                    }
                }
            }
        });
        assert_eq!(
            pick_preview_ttf_url(&json, "latin").as_deref(),
            Some("https://cdn.jsdelivr.net/fontsource/fonts/roboto@5.3.1/latin-400-normal.ttf")
        );
    }
}
