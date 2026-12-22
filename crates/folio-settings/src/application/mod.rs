//! Application layer: Use cases for `folio-settings`.

use crate::infrastructure::config::FolioConfig;
use folio_kernel::DomainResult;

use crate::domain::SettingsRepositoryPort;

/// Loads user settings from [`SettingsRepositoryPort`].
///
/// # Errors
/// Returns [`folio_kernel::DomainError`] on adapter failure.
pub fn load_settings<R: SettingsRepositoryPort>(repo: &R) -> DomainResult<FolioConfig> {
    repo.load()
}

/// Persists user settings via [`SettingsRepositoryPort`].
///
/// # Errors
/// Returns [`folio_kernel::DomainError`] on adapter failure.
pub fn save_settings<R: SettingsRepositoryPort>(
    repo: &R,
    config: &FolioConfig,
) -> DomainResult<()> {
    repo.save(config)
}

/// Resets user settings to defaults and persists them via [`SettingsRepositoryPort`].
///
/// # Errors
/// Returns [`folio_kernel::DomainError`] on adapter failure.
pub fn reset_settings<R: SettingsRepositoryPort>(repo: &R) -> DomainResult<FolioConfig> {
    let defaults = FolioConfig::default();
    repo.save(&defaults)?;
    Ok(defaults)
}
