//! Domain layer for Settings & Localization (`folio-settings`, zero I/O).

use crate::infrastructure::config::FolioConfig;
use folio_kernel::DomainResult;

/// Domain port for loading and persisting user settings.
pub trait SettingsRepositoryPort {
    /// Loads the persisted configuration (or defaults if none exists).
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError`] if reading or parsing fails.
    fn load(&self) -> DomainResult<FolioConfig>;

    /// Persists the configuration.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError`] if serialization or writing fails.
    fn save(&self, config: &FolioConfig) -> DomainResult<()>;
}
