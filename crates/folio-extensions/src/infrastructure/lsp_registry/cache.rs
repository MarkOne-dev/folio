use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::process::Command;

use folio_kernel::DomainError;

use super::models::{LspRegistryPackage, MASON_REGISTRY_ZIP_URL};

#[must_use]
/// Directory where Folio installs managed LSP servers (`~/.local/share/folio/lsp`).
pub fn lsp_install_root() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("folio").join("lsp"))
}

/// Cache path for the downloaded `mason-registry` JSON (`~/.cache/folio/lsp-registry.json`).
#[must_use]
pub fn lsp_registry_cache_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("folio").join("lsp-registry.json"))
}

/// Loads cached LSP packages from disk without performing network requests.
#[must_use]
pub fn load_cached_lsp_registry() -> Vec<LspRegistryPackage> {
    let Some(path) = lsp_registry_cache_path() else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<LspRegistryPackage>>(&raw).unwrap_or_default()
}

fn lsp_registry_etag_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("folio").join("lsp-registry.etag"))
}

pub(super) fn shared_lsp_client() -> Result<&'static reqwest::blocking::Client, DomainError> {
    static CLIENT: std::sync::OnceLock<Result<reqwest::blocking::Client, String>> =
        std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .user_agent("Folio-LSP-Client/0.1")
                .build()
                .map_err(|err| err.to_string())
        })
        .as_ref()
        .map_err(|err| DomainError::Infrastructure(err.clone()))
}

/// Fetches the latest `mason-registry` (`registry.json.zip`), filters to `LSP` packages, and caches it.
///
/// Uses `ETag` (`If-None-Match`) when a local cache exists to avoid re-downloading unchanged archives.
///
/// # Errors
///
/// Returns [`DomainError`] if downloading, unzipping, or parsing fails.
pub fn fetch_lsp_registry() -> Result<Vec<LspRegistryPackage>, DomainError> {
    let client = shared_lsp_client()?;
    let cached = load_cached_lsp_registry();
    let cached_etag = (!cached.is_empty())
        .then(lsp_registry_etag_path)
        .flatten()
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let mut req = client.get(MASON_REGISTRY_ZIP_URL);
    if let Some(etag) = cached_etag {
        req = req.header(reqwest::header::IF_NONE_MATCH, etag);
    }

    let response = req
        .send()
        .map_err(|err| DomainError::Infrastructure(format!("LSP registry fetch failed: {err}")))?;

    if response.status() == reqwest::StatusCode::NOT_MODIFIED && !cached.is_empty() {
        return Ok(cached);
    }

    let response = response
        .error_for_status()
        .map_err(|err| DomainError::Infrastructure(format!("LSP registry fetch failed: {err}")))?;

    let next_etag = response
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);

    let bytes = response
        .bytes()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    let raw_json = extract_registry_json_from_zip(&bytes)?;
    let raw_items: Vec<serde_json::Value> = serde_json::from_str(&raw_json)
        .map_err(|err| DomainError::Infrastructure(format!("Invalid LSP registry JSON: {err}")))?;

    let mut lsp_pkgs: Vec<LspRegistryPackage> = raw_items
        .into_iter()
        .filter_map(|v| serde_json::from_value::<LspRegistryPackage>(v).ok())
        .filter(|p| p.categories.iter().any(|c| c.eq_ignore_ascii_case("LSP")))
        .collect();
    lsp_pkgs.sort_by(|a, b| a.name.cmp(&b.name));

    if let Some(cache_path) = lsp_registry_cache_path() {
        if let Some(parent) = cache_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(serialized) = serde_json::to_string(&lsp_pkgs) {
            let _ = fs::write(cache_path, serialized);
        }
    }
    if let (Some(etag), Some(etag_path)) = (next_etag, lsp_registry_etag_path()) {
        if let Some(parent) = etag_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(etag_path, etag);
    }

    Ok(lsp_pkgs)
}

fn extract_registry_json_from_zip(zip_bytes: &[u8]) -> Result<String, DomainError> {
    let tmp = std::env::temp_dir().join(format!("folio-mason-reg-{}.zip", std::process::id()));
    fs::write(&tmp, zip_bytes)?;
    let out_dir = std::env::temp_dir().join(format!("folio-mason-reg-out-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out_dir);
    fs::create_dir_all(&out_dir)?;

    let status = Command::new("unzip")
        .arg("-o")
        .arg(&tmp)
        .arg("registry.json")
        .arg("-d")
        .arg(&out_dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();

    let _ = fs::remove_file(&tmp);

    let json_path = out_dir.join("registry.json");
    let result = match status {
        Ok(s) if s.success() && json_path.exists() => {
            fs::read_to_string(&json_path).map_err(DomainError::from)
        }
        _ => extract_single_stored_or_deflate_from_zip(zip_bytes),
    };
    let _ = fs::remove_dir_all(&out_dir);
    result
}

fn extract_single_stored_or_deflate_from_zip(bytes: &[u8]) -> Result<String, DomainError> {
    // Fallback message when `unzip` is unavailable.
    let _ = Cursor::new(bytes);
    Err(DomainError::Infrastructure(
        "Failed to extract registry.json (ensure `unzip` is installed).".to_owned(),
    ))
}

