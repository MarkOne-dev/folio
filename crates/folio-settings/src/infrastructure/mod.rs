//! Infrastructure layer: TOML config & i18n catalog adapters for `folio-settings`.

use std::path::PathBuf;

use folio_config::FolioConfig;
use folio_kernel::{DomainError, DomainResult};

pub use folio_config as config;
pub use folio_i18n as i18n;

use crate::domain::SettingsRepositoryPort;

/// TOML file adapter implementing [`SettingsRepositoryPort`].
#[derive(Debug, Clone)]
pub struct TomlSettingsRepository {
    path: PathBuf,
}

impl TomlSettingsRepository {
    /// Creates a repository targeting a specific `settings.toml` path.
    #[must_use]
    pub const fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Creates a repository targeting Folio's default user `settings.toml` path.
    ///
    /// # Errors
    /// Returns [`DomainError::Infrastructure`] if the config directory cannot be resolved.
    pub fn default_location() -> DomainResult<Self> {
        let path = FolioConfig::default_path()
            .map_err(|err| DomainError::Infrastructure(err.to_string()))?;
        Ok(Self { path })
    }
}

impl SettingsRepositoryPort for TomlSettingsRepository {
    fn load(&self) -> DomainResult<FolioConfig> {
        FolioConfig::load_from(&self.path)
            .map_err(|err| DomainError::Infrastructure(err.to_string()))
    }

    fn save(&self, config: &FolioConfig) -> DomainResult<()> {
        config
            .save_to(&self.path)
            .map_err(|err| DomainError::Infrastructure(err.to_string()))
    }
}
