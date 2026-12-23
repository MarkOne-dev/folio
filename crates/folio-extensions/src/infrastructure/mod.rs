//! Infrastructure layer: Concrete filesystem, HTTP, and registry adapters for `folio-extensions`.

pub mod acp_registry;
pub mod adapters;
pub mod design_registry;
pub mod engine_registry;
pub mod font_registry;
pub mod icon_theme_registry;
pub mod lsp_registry;
pub mod theme_registry;

use std::path::{Path, PathBuf};

use folio_kernel::{DomainError, DomainResult};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Filesystem JSON cache adapter shared across extension registries.
#[derive(Debug, Clone)]
pub struct FsJsonCache {
    path: PathBuf,
}

impl FsJsonCache {
    /// Creates a new cache adapter targeting `path`.
    #[must_use]
    pub const fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Returns the underlying cache file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads and deserializes a JSON value from disk.
    ///
    /// # Errors
    /// Returns [`DomainError::Infrastructure`] on I/O or JSON parse failure.
    pub fn load<T: DeserializeOwned>(&self) -> DomainResult<T> {
        let raw = std::fs::read_to_string(&self.path)
            .map_err(|e| DomainError::Infrastructure(format!("cache read failed: {e}")))?;
        serde_json::from_str(&raw)
            .map_err(|e| DomainError::Infrastructure(format!("cache parse failed: {e}")))
    }

    /// Serializes and writes a JSON value to disk, creating parent directories if needed.
    ///
    /// # Errors
    /// Returns [`DomainError::Infrastructure`] on directory creation or write failure.
    pub fn save<T: Serialize>(&self, value: &T) -> DomainResult<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| DomainError::Infrastructure(format!("mkdir failed: {e}")))?;
        }
        let json = serde_json::to_string_pretty(value)
            .map_err(|e| DomainError::Infrastructure(format!("serialize failed: {e}")))?;
        std::fs::write(&self.path, json)
            .map_err(|e| DomainError::Infrastructure(format!("cache write failed: {e}")))
    }
}

/// Blocking HTTP JSON client adapter for remote extension registries.
#[derive(Debug, Clone)]
pub struct ReqwestJsonGateway {
    client: reqwest::blocking::Client,
}

impl ReqwestJsonGateway {
    /// Builds a new gateway with a default `Folio` User-Agent.
    ///
    /// # Errors
    /// Returns [`DomainError::Infrastructure`] if the HTTP client cannot be initialized.
    pub fn new() -> DomainResult<Self> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("Folio-Desktop/0.1")
            .build()
            .map_err(|e| DomainError::Infrastructure(format!("http client init failed: {e}")))?;
        Ok(Self { client })
    }

    /// Fetches and deserializes JSON from `url`.
    ///
    /// # Errors
    /// Returns [`DomainError::Infrastructure`] on HTTP or JSON failure.
    pub fn get_json<T: DeserializeOwned>(&self, url: &str) -> DomainResult<T> {
        let resp = self
            .client
            .get(url)
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|e| DomainError::Infrastructure(format!("http GET {url} failed: {e}")))?;
        resp.json::<T>()
            .map_err(|e| DomainError::Infrastructure(format!("http JSON parse failed: {e}")))
    }
}

/// Returns a process-wide shared blocking HTTP client with connection pooling.
///
/// # Errors
/// Returns [`DomainError::Infrastructure`] if the HTTP client fails to initialize.
pub fn shared_http_client() -> DomainResult<&'static reqwest::blocking::Client> {
    static CLIENT: std::sync::OnceLock<Result<reqwest::blocking::Client, String>> =
        std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .user_agent("Folio-IDE/1.0")
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| DomainError::Infrastructure(e.clone()))
}

/// Fetches UTF-8 text from `url` using conditional `ETag` (`If-None-Match`) caching at `cache_path`.
///
/// When `cache_path` and its `.etag` sidecar exist and the server returns `304 Not Modified`,
/// returns the cached file contents without re-downloading.
///
/// # Errors
/// Returns [`DomainError::Infrastructure`] on HTTP or I/O failure.
pub fn fetch_text_with_etag(url: &str, cache_path: &Path) -> DomainResult<String> {
    let client = shared_http_client()?;
    let etag_path = PathBuf::from(format!("{}.etag", cache_path.display()));
    let cached_etag = cache_path
        .is_file()
        .then(|| std::fs::read_to_string(&etag_path).ok())
        .flatten()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let mut req = client.get(url);
    if let Some(etag) = cached_etag {
        req = req.header(reqwest::header::IF_NONE_MATCH, etag);
    }

    let response = req
        .send()
        .map_err(|e| DomainError::Infrastructure(format!("http GET {url} failed: {e}")))?;

    if response.status() == reqwest::StatusCode::NOT_MODIFIED
        && let Ok(cached) = std::fs::read_to_string(cache_path)
    {
        return Ok(cached);
    }

    let response = response
        .error_for_status()
        .map_err(|e| DomainError::Infrastructure(format!("http GET {url} failed: {e}")))?;

    let next_etag = response
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);

    let body = response
        .text()
        .map_err(|e| DomainError::Infrastructure(format!("http body read failed: {e}")))?;

    if let Some(parent) = cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(cache_path, &body);
    if let Some(etag) = next_etag {
        let _ = std::fs::write(etag_path, etag);
    }

    Ok(body)
}
