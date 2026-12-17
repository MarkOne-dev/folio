//! Zed Icon Themes Registry client & `icon_themes/v0.3.0.json` resolver.
//!
//! Fetches Icon Theme extensions from `https://api.zed.dev/extensions`,
//! downloads and extracts `.tar.gz` icon packs into `~/.local/share/folio/icon_themes/`,
//! and resolves file/folder/chevron SVGs for the file explorer and editor tabs.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};

use folio_kernel::DomainError;

/// Official Zed Extensions API endpoint.
pub const ZED_EXTENSIONS_API_URL: &str = "https://api.zed.dev/extensions";

/// Single extension entry returned by `https://api.zed.dev/extensions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZedIconThemeExtension {
    /// Extension identifier (e.g. `catppuccin-icons`, `material-icon-theme`).
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// Latest published version.
    #[serde(default)]
    pub version: String,
    /// Short description.
    #[serde(default)]
    pub description: String,
    /// Extension authors.
    #[serde(default)]
    pub authors: Vec<String>,
    /// Source repository URL (e.g. `https://github.com/...`).
    #[serde(default)]
    pub repository: String,
    /// Total download count reported by the registry.
    #[serde(default)]
    pub download_count: u64,
    /// Provided capabilities (e.g. `["icon-themes"]`).
    #[serde(default)]
    pub provides: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum ExtensionsResponse {
    Wrapped { data: Vec<ZedIconThemeExtension> },
    List(Vec<ZedIconThemeExtension>),
}

/// Directory icon pair (`collapsed` / `expanded` relative SVG paths).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZedDirectoryIcons {
    /// SVG path when folder is collapsed.
    #[serde(default)]
    pub collapsed: Option<String>,
    /// SVG path when folder is expanded.
    #[serde(default)]
    pub expanded: Option<String>,
}

/// Single file icon entry (`{ "path": "./icons/rust.svg" }`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZedFileIconEntry {
    /// Relative path to the SVG asset.
    pub path: String,
}

/// One theme variant inside a Zed `icon_themes/*.json` manifest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZedIconTheme {
    /// Theme display name.
    pub name: String,
    /// `"dark"` or `"light"`.
    #[serde(default)]
    pub appearance: String,
    /// Fallback directory icons.
    #[serde(default)]
    pub directory_icons: ZedDirectoryIcons,
    /// Named directory overrides (e.g. `src`, `tests`).
    #[serde(default)]
    pub named_directory_icons: HashMap<String, ZedDirectoryIcons>,
    /// Tree disclosure chevrons.
    #[serde(default)]
    pub chevron_icons: ZedDirectoryIcons,
    /// Exact file name -> icon key (`Cargo.toml` -> `toml`).
    #[serde(default)]
    pub file_stems: HashMap<String, String>,
    /// File extension -> icon key (`rs` -> `rust`).
    #[serde(default)]
    pub file_suffixes: HashMap<String, String>,
    /// Icon key -> SVG path.
    #[serde(default)]
    pub file_icons: HashMap<String, ZedFileIconEntry>,
}

/// Root manifest parsed from `icon_themes/*.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZedIconThemeManifest {
    /// Icon theme family name.
    #[serde(default)]
    pub name: String,
    /// Author name.
    #[serde(default)]
    pub author: Option<String>,
    /// Variants inside this icon theme.
    #[serde(default)]
    pub themes: Vec<ZedIconTheme>,
}

/// Loaded, ready-to-resolve icon theme bound to its extracted root directory.
#[derive(Debug, Clone)]
pub struct LoadedIconTheme {
    /// Installed extension ID (`catppuccin-icons`).
    pub extension_id: String,
    /// Extracted extension root directory on disk.
    pub root_dir: PathBuf,
    /// Selected variant (`dark` or `light` matching Folio's active appearance).
    pub theme: ZedIconTheme,
}

impl LoadedIconTheme {
    /// Builds the virtual asset path (`icons/icon-theme/<id>/<rel>`) served by `FolioAssets`.
    #[must_use]
    fn to_asset_path(&self, rel: &str) -> Option<String> {
        let clean = rel.trim().trim_start_matches("./").replace('\\', "/");
        if clean.is_empty() || clean.contains("..") {
            return None;
        }
        let disk_path = self.root_dir.join(&clean);
        if disk_path.is_file() {
            Some(format!("icons/icon-theme/{}/{clean}", self.extension_id))
        } else {
            None
        }
    }

    /// Resolves the virtual asset path for a file name (e.g. `main.rs`, `Cargo.toml`).
    #[must_use]
    pub fn file_icon_asset(&self, file_name: &str) -> Option<String> {
        if let Some(icon_key) = self.theme.file_stems.get(file_name)
            && let Some(entry) = self.theme.file_icons.get(icon_key)
            && let Some(asset) = self.to_asset_path(&entry.path)
        {
            return Some(asset);
        }
        if let Some((_, ext)) = file_name.rsplit_once('.') {
            let ext_lower = ext.to_ascii_lowercase();
            if let Some(icon_key) = self
                .theme
                .file_suffixes
                .get(ext)
                .or_else(|| self.theme.file_suffixes.get(&ext_lower))
                && let Some(entry) = self.theme.file_icons.get(icon_key)
                && let Some(asset) = self.to_asset_path(&entry.path)
            {
                return Some(asset);
            }
        }
        self.theme
            .file_icons
            .get("default")
            .and_then(|entry| self.to_asset_path(&entry.path))
    }

    /// Resolves the virtual asset path for a folder (`expanded` or `collapsed`).
    #[must_use]
    pub fn directory_icon_asset(&self, dir_name: &str, expanded: bool) -> Option<String> {
        let lower = dir_name.to_ascii_lowercase();
        let named = self
            .theme
            .named_directory_icons
            .get(dir_name)
            .or_else(|| self.theme.named_directory_icons.get(&lower));
        if let Some(entry) = named {
            let rel = if expanded {
                entry.expanded.as_deref().or(entry.collapsed.as_deref())
            } else {
                entry.collapsed.as_deref().or(entry.expanded.as_deref())
            };
            if let Some(path) = rel
                && let Some(asset) = self.to_asset_path(path)
            {
                return Some(asset);
            }
        }
        let rel = if expanded {
            self.theme.directory_icons.expanded.as_deref().or(self
                .theme
                .directory_icons
                .collapsed
                .as_deref())
        } else {
            self.theme.directory_icons.collapsed.as_deref().or(self
                .theme
                .directory_icons
                .expanded
                .as_deref())
        };
        rel.and_then(|p| self.to_asset_path(p))
    }

    /// Resolves the virtual asset path for tree disclosure chevrons (`expanded` or `collapsed`).
    #[must_use]
    pub fn chevron_icon_asset(&self, expanded: bool) -> Option<String> {
        let rel = if expanded {
            self.theme.chevron_icons.expanded.as_deref().or(self
                .theme
                .chevron_icons
                .collapsed
                .as_deref())
        } else {
            self.theme.chevron_icons.collapsed.as_deref().or(self
                .theme
                .chevron_icons
                .expanded
                .as_deref())
        };
        rel.and_then(|p| self.to_asset_path(p))
    }
}

/// Returns Folio's managed icon themes root directory (`~/.local/share/folio/icon_themes`).
#[must_use]
pub fn icon_themes_install_root() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("folio").join("icon_themes"))
}

fn icon_theme_cache_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("folio").join("zed_icon_themes_registry.json"))
}

/// Loads previously cached Icon Theme extensions if present on disk.
#[must_use]
pub fn load_cached_icon_theme_registry() -> Vec<ZedIconThemeExtension> {
    let Some(path) = icon_theme_cache_path() else {
        return Vec::new();
    };
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_icon_theme_extensions(&text).unwrap_or_default()
}

/// Fetches the Icon Theme extensions catalog from `https://api.zed.dev/extensions`.
///
/// # Errors
///
/// Returns [`DomainError`] if the HTTP request or JSON parsing fails.
pub fn fetch_icon_theme_registry() -> Result<Vec<ZedIconThemeExtension>, DomainError> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("Folio-IconTheme-Client/0.1")
        .build()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    let url = format!("{ZED_EXTENSIONS_API_URL}?max_schema_version=1");
    let body = client
        .get(&url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|err| {
            DomainError::Infrastructure(format!("Icon theme registry fetch failed: {err}"))
        })?
        .text()
        .map_err(|err| {
            DomainError::Infrastructure(format!("Failed reading registry body: {err}"))
        })?;

    let mut exts = parse_icon_theme_extensions(&body)?;
    exts.sort_by_key(|a| std::cmp::Reverse(a.download_count));

    if let Some(cache_path) = icon_theme_cache_path() {
        if let Some(parent) = cache_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(cache_path, &body);
    }

    Ok(exts)
}

fn parse_icon_theme_extensions(body: &str) -> Result<Vec<ZedIconThemeExtension>, DomainError> {
    let parsed = serde_json::from_str::<ExtensionsResponse>(body).map_err(|err| {
        DomainError::Infrastructure(format!("Invalid Zed extensions JSON: {err}"))
    })?;
    let all = match parsed {
        ExtensionsResponse::Wrapped { data } | ExtensionsResponse::List(data) => data,
    };
    Ok(all
        .into_iter()
        .filter(|ext| {
            ext.provides.iter().any(|p| {
                p.eq_ignore_ascii_case("icon-themes") || p.eq_ignore_ascii_case("icon themes")
            })
        })
        .collect())
}

/// Lists all installed icon theme extension IDs under `~/.local/share/folio/icon_themes/`.
#[must_use]
pub fn discover_installed_icon_theme_ids() -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let Some(root) = icon_themes_install_root() else {
        return ids;
    };
    let Ok(entries) = fs::read_dir(root) else {
        return ids;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir()
            && path.join("icon_themes").is_dir()
            && let Some(name) = path.file_name().and_then(|n| n.to_str())
        {
            ids.insert(name.to_owned());
        }
    }
    ids
}

/// Downloads and extracts a Zed Icon Theme extension into `~/.local/share/folio/icon_themes/<id>/`.
///
/// # Errors
///
/// Returns [`DomainError`] if downloading or extracting fails.
pub fn install_icon_theme_package(ext: &ZedIconThemeExtension) -> Result<PathBuf, DomainError> {
    let root = icon_themes_install_root().ok_or_else(|| {
        DomainError::Infrastructure("Cannot determine local data directory".to_owned())
    })?;
    let dest_dir = root.join(&ext.id);
    let _ = fs::remove_dir_all(&dest_dir);
    fs::create_dir_all(&dest_dir)?;

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .user_agent("Folio-IconTheme-Client/0.1")
        .build()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    let download_url = format!("{ZED_EXTENSIONS_API_URL}/{}/download", ext.id);
    let bytes = match client
        .get(&download_url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .and_then(reqwest::blocking::Response::bytes)
    {
        Ok(b) => b,
        Err(primary_err) => {
            let repo = ext.repository.trim().trim_end_matches('/');
            if repo.starts_with("https://github.com/") {
                let gh_url = format!("{repo}/archive/refs/heads/main.tar.gz");
                client
                    .get(&gh_url)
                    .send()
                    .and_then(reqwest::blocking::Response::error_for_status)
                    .and_then(reqwest::blocking::Response::bytes)
                    .map_err(|_| {
                        DomainError::Infrastructure(format!(
                            "Failed downloading {} ({primary_err})",
                            ext.id
                        ))
                    })?
            } else {
                return Err(DomainError::Infrastructure(format!(
                    "Failed downloading {} ({primary_err})",
                    ext.id
                )));
            }
        }
    };

    let archive_path = dest_dir.join("archive.tar.gz");
    fs::write(&archive_path, &bytes)?;

    let status = Command::new("tar")
        .arg("-xzf")
        .arg(&archive_path)
        .arg("-C")
        .arg(&dest_dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    let _ = fs::remove_file(&archive_path);

    if !status.success() {
        let _ = fs::remove_dir_all(&dest_dir);
        return Err(DomainError::Infrastructure(format!(
            "Failed to extract icon theme archive for {}",
            ext.id
        )));
    }

    // If GitHub archive extracted into a single nested `<repo>-main/` directory, flatten it.
    if !dest_dir.join("icon_themes").is_dir()
        && let Ok(mut entries) = fs::read_dir(&dest_dir)
        && let Some(Ok(first)) = entries.next()
        && entries.next().is_none()
        && first.path().is_dir()
        && first.path().join("icon_themes").is_dir()
    {
        let nested = first.path();
        if let Ok(inner) = fs::read_dir(&nested) {
            for item in inner.flatten() {
                let target = dest_dir.join(item.file_name());
                let _ = fs::rename(item.path(), target);
            }
        }
        let _ = fs::remove_dir_all(&nested);
    }

    if !dest_dir.join("icon_themes").is_dir() {
        let _ = fs::remove_dir_all(&dest_dir);
        return Err(DomainError::Infrastructure(format!(
            "Extension {} does not contain an `icon_themes/` directory",
            ext.id
        )));
    }

    Ok(dest_dir)
}

/// Removes an installed icon theme extension directory.
///
/// # Errors
///
/// Returns [`DomainError`] if directory deletion fails.
pub fn uninstall_icon_theme_package(id: &str) -> Result<(), DomainError> {
    let Some(root) = icon_themes_install_root() else {
        return Ok(());
    };
    let dir = root.join(id);
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

/// Variant summary across all installed Zed Icon Theme packages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledIconThemeVariant {
    /// Extension package ID (e.g. `catppuccin-icons`).
    pub extension_id: String,
    /// Variant display name (e.g. `Catppuccin Mocha`).
    pub name: String,
    /// `"dark"`, `"light"`, or empty.
    pub appearance: String,
    /// Cached virtual asset path for a sample folder icon (`src` or default folder).
    pub sample_folder_asset: Option<String>,
}

/// Lists every icon theme variant across all installed Zed Icon Theme packages.
#[must_use]
pub fn list_installed_icon_theme_variants() -> Vec<InstalledIconThemeVariant> {
    let mut out = Vec::new();
    for ext_id in discover_installed_icon_theme_ids() {
        let Some(root_dir) = icon_themes_install_root().map(|r| r.join(&ext_id)) else {
            continue;
        };
        let themes_dir = root_dir.join("icon_themes");
        let Ok(entries) = fs::read_dir(&themes_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file()
                && path.extension().and_then(|e| e.to_str()) == Some("json")
                && let Ok(text) = fs::read_to_string(&path)
                && let Ok(manifest) = serde_json::from_str::<ZedIconThemeManifest>(&text)
            {
                for variant in manifest.themes {
                    let loaded = LoadedIconTheme {
                        extension_id: ext_id.clone(),
                        root_dir: root_dir.clone(),
                        theme: variant.clone(),
                    };
                    let sample_folder_asset = loaded.directory_icon_asset("src", false);
                    out.push(InstalledIconThemeVariant {
                        extension_id: ext_id.clone(),
                        name: variant.name,
                        appearance: variant.appearance,
                        sample_folder_asset,
                    });
                }
            }
        }
    }
    out
}

/// Loads an installed icon theme matching `variant_name` (if given) or `prefer_dark`.
#[must_use]
pub fn load_installed_icon_theme(
    extension_id: &str,
    variant_name: Option<&str>,
    prefer_dark: bool,
) -> Option<LoadedIconTheme> {
    let root_dir = icon_themes_install_root()?.join(extension_id);
    let themes_dir = root_dir.join("icon_themes");
    let entries = fs::read_dir(&themes_dir).ok()?;

    let mut variants = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && path.extension().and_then(|e| e.to_str()) == Some("json")
            && let Ok(text) = fs::read_to_string(&path)
            && let Ok(manifest) = serde_json::from_str::<ZedIconThemeManifest>(&text)
        {
            variants.extend(manifest.themes);
        }
    }
    if variants.is_empty() {
        return None;
    }

    let want = if prefer_dark { "dark" } else { "light" };
    let chosen = variant_name
        .and_then(|name| {
            variants
                .iter()
                .find(|t| t.name.eq_ignore_ascii_case(name))
                .cloned()
        })
        .or_else(|| {
            variants
                .iter()
                .find(|t| t.appearance.eq_ignore_ascii_case(want))
                .cloned()
        })
        .unwrap_or_else(|| variants.remove(0));

    Some(LoadedIconTheme {
        extension_id: extension_id.to_owned(),
        root_dir,
        theme: chosen,
    })
}

/// Resolves an `icons/icon-theme/<id>/<rel>` virtual asset path to an on-disk `.svg` path.
#[must_use]
pub fn resolve_icon_theme_disk_path(asset_path: &str) -> Option<PathBuf> {
    let rest = asset_path.strip_prefix("icons/icon-theme/")?;
    let (ext_id, rel) = rest.split_once('/')?;
    if ext_id.is_empty() || rel.contains("..") || ext_id.contains("..") {
        return None;
    }
    let full = icon_themes_install_root()?.join(ext_id).join(rel);
    full.is_file().then_some(full)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_zed_extensions_api_and_icon_theme_manifest() {
        let api_sample = r#"{
            "data": [
                {
                    "id": "catppuccin-icons",
                    "name": "Catppuccin Icons",
                    "version": "1.24.0",
                    "description": "Soothing pastel icons for Zed",
                    "authors": ["Catppuccin"],
                    "repository": "https://github.com/catppuccin/zed-icons",
                    "download_count": 666002,
                    "provides": ["icon-themes"]
                }
            ]
        }"#;
        let exts = parse_icon_theme_extensions(api_sample)
            .unwrap_or_else(|e| panic!("parse api sample: {e}"));
        assert_eq!(exts.len(), 1);
        assert_eq!(exts[0].id, "catppuccin-icons");
        assert_eq!(exts[0].download_count, 666_002);

        let manifest_sample = r#"{
            "name": "Catppuccin Icons",
            "themes": [
                {
                    "name": "Catppuccin Mocha",
                    "appearance": "dark",
                    "directory_icons": { "collapsed": "./icons/folder.svg", "expanded": "./icons/folder-open.svg" },
                    "file_stems": { "Cargo.toml": "cargo" },
                    "file_suffixes": { "rs": "rust" },
                    "file_icons": {
                        "default": { "path": "./icons/file.svg" },
                        "rust": { "path": "./icons/rust.svg" },
                        "cargo": { "path": "./icons/cargo.svg" }
                    }
                }
            ]
        }"#;
        let manifest: ZedIconThemeManifest =
            serde_json::from_str(manifest_sample).unwrap_or_else(|e| panic!("parse manifest: {e}"));
        assert_eq!(manifest.themes.len(), 1);
        assert_eq!(
            manifest.themes[0]
                .file_suffixes
                .get("rs")
                .map(String::as_str),
            Some("rust")
        );
    }
}
