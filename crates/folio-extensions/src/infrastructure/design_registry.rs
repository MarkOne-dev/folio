//! Folio Designs (`MarkOne-dev/folio-designs`) catalog client.
//!
//! Fetches curated Light/Dark document component presets for Typst and LaTeX
//! from `https://markone-dev.github.io/folio-designs/`, caches the catalog in
//! `~/.folio/cache/folio_designs_catalog.json`, and downloads `preset.typ` /
//! `preset.sty` and `preview.png` assets on demand.

use std::fs;
use std::path::PathBuf;

use folio_kernel::DomainError;
use serde::{Deserialize, Serialize};

/// Public GitHub Pages base URL for `MarkOne-dev/folio-designs`.
pub const FOLIO_DESIGNS_BASE_URL: &str = "https://markone-dev.github.io/folio-designs";

/// A single component preset entry from `typst/index.json` or `latex/index.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignLibraryPackage {
    /// Stable component identifier (e.g. `academic-table`, `callout-box`).
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// Target engine (`"typst"` or `"latex"`).
    pub engine: String,
    /// Component category (e.g. `callouts`, `tables`, `code`, `charts`, `typography`).
    pub category: String,
    /// Visual register (`"minimal"`, `"formal"`, `"academic"`).
    #[serde(default)]
    pub style: String,
    /// Semantic version string.
    #[serde(default)]
    pub version: String,
    /// Supported theme modes (`["light", "dark"]`).
    #[serde(default)]
    pub themes: Vec<String>,
    /// Relative path to `preset.typ` or `preset.sty`.
    pub preset: String,
    /// Relative path to `sample.typ` or `sample.tex`.
    #[serde(default)]
    pub sample: String,
    /// Relative path to `preview.png`.
    pub preview: String,
    /// Optional recommended font family (informational; never overrides user config).
    #[serde(default)]
    pub recommended_font: Option<String>,
    /// `"slot"` (global `#show` style) or `"component"` (insertable block).
    #[serde(default)]
    pub apply_mode: String,
    /// Exported Typst function name for slot presets (defaults to `"apply"`).
    #[serde(default)]
    pub apply_fn: Option<String>,
}

impl DesignLibraryPackage {
    /// Returns `true` when this preset applies globally as an exclusive category slot.
    #[must_use]
    pub fn is_slot(&self) -> bool {
        self.apply_mode == "slot"
    }
    /// Full URL to download the preset source file (`preset.typ` / `preset.sty`).
    #[must_use]
    pub fn preset_url(&self) -> String {
        format!(
            "{FOLIO_DESIGNS_BASE_URL}/{}",
            self.preset.trim_start_matches('/')
        )
    }

    /// Full URL to download the pre-rendered `preview.png`.
    #[must_use]
    pub fn preview_url(&self) -> String {
        format!(
            "{FOLIO_DESIGNS_BASE_URL}/{}",
            self.preview.trim_start_matches('/')
        )
    }

    /// Full URL to download the sample snippet (`sample.typ` / `sample.tex`).
    #[must_use]
    pub fn sample_url(&self) -> String {
        format!(
            "{FOLIO_DESIGNS_BASE_URL}/{}",
            self.sample.trim_start_matches('/')
        )
    }

    /// Import/include line injected into the project's template when activated.
    #[must_use]
    pub fn import_statement(&self) -> String {
        if self.engine == "typst" {
            format!("#import \"presets/{}.typ\": *", self.id)
        } else {
            format!("\\usepackage{{presets/{}}}", self.id)
        }
    }
}

/// Returns the disk cache path (`~/.folio/cache/folio_designs_catalog.json`).
#[must_use]
pub fn design_catalog_cache_path() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".folio")
        .join("cache")
        .join("folio_designs_catalog.json")
}

/// Cross-platform disk cache path for a downloaded `preview.png`.
#[must_use]
pub fn design_preview_cache_path(engine: &str, pkg_id: &str, version: &str) -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("folio")
        .join("design_previews")
        .join(engine)
        .join(format!("{pkg_id}-{version}.png"))
}

/// Loads previously cached Folio Designs entries from disk.
#[must_use]
pub fn load_cached_design_catalog() -> Vec<DesignLibraryPackage> {
    let path = design_catalog_cache_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let parsed = serde_json::from_str::<Vec<DesignLibraryPackage>>(&raw).unwrap_or_default();
    if parsed.iter().any(|p| p.apply_mode.is_empty()) {
        return Vec::new();
    }
    parsed
}

/// Persists the Folio Designs catalog to `~/.folio/cache/folio_designs_catalog.json`.
pub fn save_design_catalog(packages: &[DesignLibraryPackage]) {
    let path = design_catalog_cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(packages) {
        let _ = fs::write(path, json);
    }
}

/// Fetches both `typst/index.json` and `latex/index.json` from `MarkOne-dev/folio-designs`.
///
/// # Errors
///
/// Returns [`DomainError`] if the HTTP client fails or neither engine index could be fetched.
pub fn fetch_design_catalog() -> Result<Vec<DesignLibraryPackage>, DomainError> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("Folio-IDE/1.0")
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    let mut all = Vec::new();
    let mut last_err = None;

    for endpoint in ["typst/index.json", "latex/index.json"] {
        let url = format!("{FOLIO_DESIGNS_BASE_URL}/{endpoint}");
        match client
            .get(&url)
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .and_then(reqwest::blocking::Response::text)
        {
            Ok(body) => match parse_design_index_json(&body) {
                Ok(mut items) => all.append(&mut items),
                Err(err) => last_err = Some(err),
            },
            Err(err) => {
                last_err = Some(DomainError::Infrastructure(format!(
                    "Failed fetching {endpoint}: {err}"
                )));
            }
        }
    }

    if all.is_empty()
        && let Some(err) = last_err
    {
        return Err(err);
    }

    save_design_catalog(&all);
    Ok(all)
}

/// Parses a `typst/index.json` or `latex/index.json` array into [`DesignLibraryPackage`] items.
///
/// # Errors
///
/// Returns [`DomainError`] if the JSON is invalid.
pub fn parse_design_index_json(raw: &str) -> Result<Vec<DesignLibraryPackage>, DomainError> {
    serde_json::from_str::<Vec<DesignLibraryPackage>>(raw)
        .map_err(|err| DomainError::Infrastructure(format!("Invalid folio-designs index: {err}")))
}

/// Downloads the preset source (`preset.typ` or `preset.sty`) for `pkg`.
///
/// # Errors
///
/// Returns [`DomainError`] if downloading fails or returns empty content.
pub fn download_design_preset_source(pkg: &DesignLibraryPackage) -> Result<String, DomainError> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("Folio-IDE/1.0")
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    let text = client
        .get(pkg.preset_url())
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|err| {
            DomainError::Infrastructure(format!("Failed downloading preset {}: {err}", pkg.id))
        })?
        .text()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    if text.trim().is_empty() {
        return Err(DomainError::Infrastructure(format!(
            "Downloaded preset {} is empty",
            pkg.id
        )));
    }
    Ok(text)
}

/// Downloads the sample snippet (`sample.typ` / `sample.tex`) for `pkg`.
///
/// # Errors
///
/// Returns [`DomainError`] if downloading fails or returns empty content.
pub fn download_design_sample_source(pkg: &DesignLibraryPackage) -> Result<String, DomainError> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("Folio-IDE/1.0")
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    let text = client
        .get(pkg.sample_url())
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|err| {
            DomainError::Infrastructure(format!("Failed downloading sample {}: {err}", pkg.id))
        })?
        .text()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    if text.trim().is_empty() {
        return Err(DomainError::Infrastructure(format!(
            "Downloaded sample {} is empty",
            pkg.id
        )));
    }
    Ok(text)
}

/// Prepares a downloaded `sample.typ` / `sample.tex` for insertion into a user document,
/// stripping standalone `#set page` / `#set text` lines and rewriting the preset import path.
#[must_use]
pub fn prepare_sample_for_insertion(
    sample: &str,
    engine: &str,
    relative_preset_import: &str,
) -> String {
    if engine == "latex" {
        return sample.trim().to_owned();
    }
    let mut lines = Vec::new();
    for line in sample.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("// ")
            || trimmed.starts_with("#set page(")
            || trimmed.starts_with("#set text(")
        {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("#import \"preset.typ\"") {
            lines.push(format!("#import \"{relative_preset_import}\"{rest}"));
        } else {
            lines.push(line.to_owned());
        }
    }
    lines.join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_folio_designs_index_json() -> Result<(), Box<dyn std::error::Error>> {
        let raw = r#"[
          {
            "id": "academic-table",
            "name": "Academic Table (Booktabs)",
            "engine": "typst",
            "category": "tables",
            "style": "academic",
            "version": "1.0.0",
            "themes": ["light", "dark"],
            "preset": "typst/tables/academic-table/preset.typ",
            "sample": "typst/tables/academic-table/sample.typ",
            "preview": "typst/tables/academic-table/preview.png",
            "recommended_font": "Libertinus Serif",
            "apply_mode": "slot",
            "apply_fn": "apply"
          }
        ]"#;
        let parsed = parse_design_index_json(raw)?;
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "academic-table");
        assert!(parsed[0].is_slot());
        assert_eq!(parsed[0].apply_fn.as_deref(), Some("apply"));
        assert_eq!(
            parsed[0].preview_url(),
            "https://markone-dev.github.io/folio-designs/typst/tables/academic-table/preview.png"
        );
        assert_eq!(
            parsed[0].import_statement(),
            "#import \"presets/academic-table.typ\": *"
        );
        Ok(())
    }
}
