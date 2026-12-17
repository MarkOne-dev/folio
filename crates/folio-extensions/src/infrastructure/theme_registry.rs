//! Zed Themes Registry client & Zed-to-`gpui-kit` `ThemeSet` converter.
//!
//! Fetches Theme extensions from `https://api.zed.dev/extensions`,
//! downloads and extracts `.tar.gz` theme packs into `~/.local/share/folio/themes/`,
//! converts Zed `themes/*.json` into `gpui-kit` `ThemeSet` JSON files inside
//! `~/.config/folio/themes/`, and supports instant hot-reloading.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use folio_kernel::DomainError;

use super::icon_theme_registry::ZED_EXTENSIONS_API_URL;

/// Single Theme extension entry returned by `https://api.zed.dev/extensions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZedThemeExtension {
    /// Extension identifier (e.g. `catppuccin`, `tokyo-night`, `one-dark-pro`).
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
    /// Provided capabilities (e.g. `["themes"]`).
    #[serde(default)]
    pub provides: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum ExtensionsResponse {
    Wrapped { data: Vec<ZedThemeExtension> },
    List(Vec<ZedThemeExtension>),
}

/// Returns Folio's managed raw Zed themes root directory (`~/.local/share/folio/themes`).
#[must_use]
pub fn zed_themes_install_root() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("folio").join("themes"))
}

fn zed_theme_cache_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("folio").join("zed_themes_registry.json"))
}

/// Loads previously cached Zed Theme extensions if present on disk.
#[must_use]
pub fn load_cached_theme_registry() -> Vec<ZedThemeExtension> {
    let Some(path) = zed_theme_cache_path() else {
        return Vec::new();
    };
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_theme_extensions(&text).unwrap_or_default()
}

/// Fetches the Theme extensions catalog from `https://api.zed.dev/extensions`.
///
/// # Errors
///
/// Returns [`DomainError`] if the HTTP request or JSON parsing fails.
pub fn fetch_theme_registry() -> Result<Vec<ZedThemeExtension>, DomainError> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("Folio-Theme-Client/0.1")
        .build()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    let url = format!("{ZED_EXTENSIONS_API_URL}?max_schema_version=1");
    let body = client
        .get(&url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|err| DomainError::Infrastructure(format!("Theme registry fetch failed: {err}")))?
        .text()
        .map_err(|err| DomainError::Infrastructure(format!("Failed reading registry body: {err}")))?;

    let mut exts = parse_theme_extensions(&body)?;
    exts.sort_by_key(|a| std::cmp::Reverse(a.download_count));

    if let Some(cache_path) = zed_theme_cache_path() {
        if let Some(parent) = cache_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(cache_path, &body);
    }

    Ok(exts)
}

fn parse_theme_extensions(body: &str) -> Result<Vec<ZedThemeExtension>, DomainError> {
    let parsed = serde_json::from_str::<ExtensionsResponse>(body)
        .map_err(|err| DomainError::Infrastructure(format!("Invalid Zed extensions JSON: {err}")))?;
    let all = match parsed {
        ExtensionsResponse::Wrapped { data } | ExtensionsResponse::List(data) => data,
    };
    Ok(all
        .into_iter()
        .filter(|ext| {
            ext.provides
                .iter()
                .any(|p| p.eq_ignore_ascii_case("themes"))
        })
        .collect())
}

/// Lists all installed Zed theme extension IDs by scanning `gpui_themes_dir` for `zed-*.json`.
#[must_use]
pub fn discover_installed_theme_ids(gpui_themes_dir: &Path) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let Ok(entries) = fs::read_dir(gpui_themes_dir) else {
        return ids;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            && let Some(id) = stem.strip_prefix("zed-")
        {
            ids.insert(id.to_owned());
        }
    }
    ids
}

/// Downloads, extracts, and converts a Zed Theme extension into `gpui_themes_dir/zed-<id>.json`.
///
/// Returns `(converted_json_content, installed_theme_names)`.
///
/// # Errors
///
/// Returns [`DomainError`] if downloading, extracting, or converting fails.
pub fn install_zed_theme_package(
    ext: &ZedThemeExtension,
    gpui_themes_dir: &Path,
) -> Result<(String, Vec<String>), DomainError> {
    let root = zed_themes_install_root()
        .ok_or_else(|| DomainError::Infrastructure("Cannot determine local data directory".to_owned()))?;
    let dest_dir = root.join(&ext.id);
    let _ = fs::remove_dir_all(&dest_dir);
    fs::create_dir_all(&dest_dir)?;

    let bytes = download_zed_extension_archive(ext)?;
    let archive_path = dest_dir.join("archive.tar.gz");
    fs::write(&archive_path, &bytes)?;

    let status = Command::new("tar")
        .arg("-xzf")
        .arg(&archive_path)
        .arg("-C")
        .arg(&dest_dir)
        .status()
        .map_err(|err| DomainError::Infrastructure(format!("Failed running tar: {err}")))?;
    let _ = fs::remove_file(&archive_path);
    if !status.success() {
        return Err(DomainError::Infrastructure(format!(
            "Failed extracting theme archive for {}",
            ext.id
        )));
    }

    let json_files = collect_theme_json_files(&dest_dir, 0);
    if json_files.is_empty() {
        return Err(DomainError::Infrastructure(format!(
            "No themes/*.json found in {}",
            ext.id
        )));
    }

    let mut converted_themes = Vec::new();
    let mut names = Vec::new();
    for file in json_files {
        let Ok(raw) = fs::read_to_string(&file) else {
            continue;
        };
        if let Ok(mut items) = convert_zed_theme_family(&raw) {
            for item in &items {
                if let Some(n) = item.get("name").and_then(Value::as_str) {
                    names.push(n.to_owned());
                }
            }
            converted_themes.append(&mut items);
        }
    }

    if converted_themes.is_empty() {
        return Err(DomainError::Infrastructure(format!(
            "Could not parse any valid themes in {}",
            ext.id
        )));
    }

    fs::create_dir_all(gpui_themes_dir)?;
    let family_json = serde_json::to_string_pretty(&json!({
        "name": ext.name,
        "author": ext.authors.first().cloned().unwrap_or_else(|| "Zed Community".to_owned()),
        "themes": converted_themes,
    }))
    .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    let target_file = gpui_themes_dir.join(format!("zed-{}.json", ext.id));
    fs::write(&target_file, &family_json)?;
    Ok((family_json, names))
}

/// Removes an installed Zed theme extension and its converted `gpui-kit` JSON file.
///
/// # Errors
///
/// Returns [`DomainError`] on filesystem removal error.
pub fn uninstall_zed_theme_package(ext_id: &str, gpui_themes_dir: &Path) -> Result<(), DomainError> {
    let target_file = gpui_themes_dir.join(format!("zed-{ext_id}.json"));
    if target_file.exists() {
        fs::remove_file(target_file)?;
    }
    if let Some(root) = zed_themes_install_root() {
        let raw_dir = root.join(ext_id);
        if raw_dir.exists() {
            let _ = fs::remove_dir_all(raw_dir);
        }
    }
    Ok(())
}

fn download_zed_extension_archive(ext: &ZedThemeExtension) -> Result<Vec<u8>, DomainError> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .user_agent("Folio-Theme-Client/0.1")
        .build()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    let download_url = format!("{ZED_EXTENSIONS_API_URL}/{}/download", ext.id);
    if let Ok(resp) = client
        .get(&download_url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        && let Ok(bytes) = resp.bytes()
    {
        return Ok(bytes.to_vec());
    }

    let repo = ext.repository.trim().trim_end_matches('/');
    if repo.starts_with("https://github.com/") {
        for branch in ["main", "master"] {
            let gh_url = format!("{repo}/archive/refs/heads/{branch}.tar.gz");
            if let Ok(resp) = client
                .get(&gh_url)
                .send()
                .and_then(reqwest::blocking::Response::error_for_status)
                && let Ok(bytes) = resp.bytes()
            {
                return Ok(bytes.to_vec());
            }
        }
    }

    Err(DomainError::Infrastructure(format!(
        "Failed downloading theme {}",
        ext.id
    )))
}

fn collect_theme_json_files(dir: &Path, depth: usize) -> Vec<PathBuf> {
    if depth > 3 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(collect_theme_json_files(&path, depth + 1));
        } else if path.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            && path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("themes"))
        {
            out.push(path);
        }
    }
    out
}

/// Converts a Zed `themes/*.json` family string into a list of `gpui-kit` `ThemeConfig` JSON values.
///
/// # Errors
///
/// Returns [`DomainError`] if the JSON is malformed or contains no `themes` array.
pub fn convert_zed_theme_family(raw: &str) -> Result<Vec<Value>, DomainError> {
    let root: Value = serde_json::from_str(raw)
        .map_err(|err| DomainError::Infrastructure(format!("Invalid theme JSON: {err}")))?;
    let themes = root
        .get("themes")
        .and_then(Value::as_array)
        .ok_or_else(|| DomainError::Infrastructure("Missing 'themes' array".to_owned()))?;

    let mut out = Vec::new();
    for item in themes {
        if let Some(converted) = convert_single_zed_theme(item) {
            out.push(converted);
        }
    }

    Ok(out)
}

fn convert_single_zed_theme(item: &Value) -> Option<Value> {
    let name = item.get("name").and_then(Value::as_str)?;
    let is_light = item
        .get("appearance")
        .and_then(Value::as_str)
        .is_some_and(|a| a.eq_ignore_ascii_case("light"));
    let mode = if is_light { "light" } else { "dark" };
    let style = item.get("style").and_then(Value::as_object)?;

    let bg = pick_color(
        style,
        &["background", "editor.background"],
        is_light,
        "#18181b",
        "#ffffff",
    );
    let fg = pick_color(
        style,
        &["text", "editor.foreground"],
        is_light,
        "#e4e4e7",
        "#18181b",
    );
    let colors = build_gpui_colors(style, is_light, &bg, &fg);
    let highlight = build_gpui_highlight(style, is_light, &bg, &fg);

    Some(json!({
        "name": name,
        "mode": mode,
        "colors": colors,
        "highlight": highlight,
    }))
}

fn build_gpui_colors(
    style: &Map<String, Value>,
    is_light: bool,
    bg: &str,
    fg: &str,
) -> Map<String, Value> {
    let muted_bg = pick_color(
        style,
        &["surface.background", "panel.background", "background"],
        is_light,
        "#1f1f23",
        "#f4f4f5",
    );
    let muted_text = pick_color(
        style,
        &["text.muted", "editor.line_number"],
        is_light,
        "#a1a1aa",
        "#71717a",
    );
    let secondary_bg = pick_color(
        style,
        &["element.background", "elevated_surface.background", "surface.background"],
        is_light,
        "#27272a",
        "#e4e4e7",
    );
    let hover_bg = pick_color(
        style,
        &["element.hover", "ghost_element.hover", "element.background"],
        is_light,
        "#3f3f46",
        "#d4d4d8",
    );
    let primary = pick_color(
        style,
        &["text.accent", "border.focused", "element.selected"],
        is_light,
        "#60a5fa",
        "#2563eb",
    );
    let border = pick_color(
        style,
        &["border", "border.variant"],
        is_light,
        "#27272a",
        "#e4e4e7",
    );
    let popover = pick_color(
        style,
        &["elevated_surface.background", "surface.background", "background"],
        is_light,
        "#18181b",
        "#ffffff",
    );

    let mut colors = Map::new();
    colors.insert("background".into(), Value::String(bg.to_owned()));
    colors.insert("foreground".into(), Value::String(fg.to_owned()));
    colors.insert("muted.background".into(), Value::String(muted_bg));
    colors.insert("muted.foreground".into(), Value::String(muted_text));
    colors.insert("secondary.background".into(), Value::String(secondary_bg.clone()));
    colors.insert("secondary.foreground".into(), Value::String(fg.to_owned()));
    colors.insert("secondary.hover.background".into(), Value::String(hover_bg.clone()));
    colors.insert("accent.background".into(), Value::String(secondary_bg));
    colors.insert("accent.foreground".into(), Value::String(fg.to_owned()));
    colors.insert("primary.background".into(), Value::String(primary.clone()));
    colors.insert(
        "primary.foreground".into(),
        Value::String(if is_light { "#ffffff".into() } else { "#11111b".into() }),
    );
    colors.insert("primary.hover.background".into(), Value::String(primary.clone()));
    colors.insert("border".into(), Value::String(border.clone()));
    colors.insert("input.border".into(), Value::String(border));
    colors.insert("ring".into(), Value::String(primary.clone()));
    colors.insert("popover.background".into(), Value::String(popover));
    colors.insert("popover.foreground".into(), Value::String(fg.to_owned()));
    colors.insert("list.background".into(), Value::String(bg.to_owned()));
    colors.insert("list.hover.background".into(), Value::String(hover_bg));
    colors.insert("list.active.border".into(), Value::String(primary.clone()));
    colors.insert(
        "danger.background".into(),
        Value::String(pick_color(style, &["error"], is_light, "#f38ba8", "#dc2626")),
    );
    colors.insert(
        "warning.background".into(),
        Value::String(pick_color(style, &["warning"], is_light, "#f9e2af", "#d97706")),
    );
    colors.insert(
        "success.background".into(),
        Value::String(pick_color(style, &["success"], is_light, "#a6e3a1", "#16a34a")),
    );
    colors.insert(
        "info.background".into(),
        Value::String(pick_color(style, &["info"], is_light, "#89b4fa", "#2563eb")),
    );
    colors.insert("caret".into(), Value::String(primary));
    colors
}

fn build_gpui_highlight(
    style: &Map<String, Value>,
    is_light: bool,
    bg: &str,
    fg: &str,
) -> Map<String, Value> {
    let mut highlight = Map::new();
    highlight.insert(
        "editor.background".into(),
        Value::String(pick_color(style, &["editor.background", "background"], is_light, bg, bg)),
    );
    highlight.insert(
        "editor.foreground".into(),
        Value::String(pick_color(style, &["editor.foreground", "text"], is_light, fg, fg)),
    );
    if let Some(active_line) = style.get("editor.active_line.background").and_then(Value::as_str) {
        highlight.insert(
            "editor.active_line.background".into(),
            Value::String(active_line.to_owned()),
        );
    }
    if let Some(ln) = style.get("editor.line_number").and_then(Value::as_str) {
        highlight.insert("editor.line_number".into(), Value::String(ln.to_owned()));
    }
    if let Some(aln) = style.get("editor.active_line_number").and_then(Value::as_str) {
        highlight.insert("editor.active_line_number".into(), Value::String(aln.to_owned()));
    }
    if let Some(syntax) = style.get("syntax").cloned() {
        highlight.insert("syntax".into(), syntax);
    }
    highlight
}

fn pick_color(
    style: &Map<String, Value>,
    keys: &[&str],
    is_light: bool,
    dark_default: &str,
    light_default: &str,
) -> String {
    for k in keys {
        if let Some(val) = style.get(*k).and_then(Value::as_str)
            && val.starts_with('#')
        {
            return val.to_owned();
        }
    }
    if is_light {
        light_default.to_owned()
    } else {
        dark_default.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_zed_theme_extensions_and_filters_themes() -> Result<(), Box<dyn std::error::Error>> {
        let payload = r#"{
          "data": [
            {
              "id": "catppuccin",
              "name": "Catppuccin",
              "version": "0.2.15",
              "description": "Soothing pastel theme",
              "authors": ["Catppuccin"],
              "repository": "https://github.com/catppuccin/zed",
              "download_count": 500000,
              "provides": ["themes"]
            },
            {
              "id": "catppuccin-icons",
              "name": "Catppuccin Icons",
              "provides": ["icon-themes"]
            }
          ]
        }"#;
        let parsed = parse_theme_extensions(payload)?;
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "catppuccin");
        Ok(())
    }

    #[test]
    fn converts_zed_theme_family_to_gpui_kit_format() -> Result<(), Box<dyn std::error::Error>> {
        let zed_json = r##"{
          "name": "Sample",
          "author": "Test",
          "themes": [
            {
              "name": "Sample Dark",
              "appearance": "dark",
              "style": {
                "background": "#101014",
                "text": "#f0f0f4",
                "text.accent": "#7aa2f7",
                "syntax": {
                  "keyword": { "color": "#bb9af7" }
                }
              }
            }
          ]
        }"##;
        let converted = convert_zed_theme_family(zed_json)?;
        assert_eq!(converted.len(), 1);
        assert_eq!(converted[0]["name"], "Sample Dark");
        assert_eq!(converted[0]["mode"], "dark");
        assert_eq!(converted[0]["colors"]["background"], "#101014");
        assert_eq!(converted[0]["highlight"]["syntax"]["keyword"]["color"], "#bb9af7");
        Ok(())
    }
}
