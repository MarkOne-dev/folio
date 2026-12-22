//! Domain Ports (Repository & Gateway abstractions) for `folio-extensions`.

use std::collections::BTreeSet;

use folio_kernel::DomainResult;

use super::extension::ExtensionDescriptor;

/// Port for fetching and caching an extension catalog.
pub trait ExtensionCatalogPort<T: ExtensionDescriptor> {
    /// Fetches the latest catalog from the remote source.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError::Infrastructure`] on network or parse failure.
    fn fetch_remote(&self) -> DomainResult<Vec<T>>;

    /// Loads the locally cached catalog, if any.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError::Infrastructure`] if reading or parsing cache fails.
    fn load_cached(&self) -> DomainResult<Vec<T>>;

    /// Persists a catalog snapshot to the local cache.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError::Infrastructure`] on write failure.
    fn save_cached(&self, items: &[T]) -> DomainResult<()>;
}

/// Port for discovering, installing, and uninstalling extensions locally.
pub trait ExtensionInstallerPort<T: ExtensionDescriptor> {
    /// Discovers the set of currently installed extension IDs.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError::Infrastructure`] if scanning local storage fails.
    fn discover_installed(&self) -> DomainResult<BTreeSet<String>>;

    /// Installs the given extension locally.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError`] if installation fails.
    fn install(&self, item: &T) -> DomainResult<()>;

    /// Uninstalls an extension by its ID.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError`] if removal fails.
    fn uninstall(&self, id: &str) -> DomainResult<()>;
}
