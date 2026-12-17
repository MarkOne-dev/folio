//! Infrastructure layer: Concrete filesystem, HTTP, and registry adapters for `folio-extensions`.

pub mod acp_registry;
pub mod adapters;
pub mod design_registry;
pub mod engine_registry;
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
