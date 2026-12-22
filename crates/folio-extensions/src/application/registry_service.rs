//! Application use cases & queries for managing any extension registry.

use std::collections::BTreeSet;

use folio_kernel::{DomainError, DomainResult, HostPlatform};

use crate::domain::{
    ExtensionCatalogPort, ExtensionDescriptor, ExtensionInstallerPort, InstallFilter,
    PackageCompatibility,
};

/// Synchronizes an extension catalog from the remote gateway and updates the local cache,
/// falling back to the local cache if remote fetch fails and a non-empty cache exists.
///
/// # Errors
/// Returns [`DomainError`] if both remote fetch and local cache fail.
pub fn sync_catalog<T, C>(catalog: &C) -> DomainResult<Vec<T>>
where
    T: ExtensionDescriptor,
    C: ExtensionCatalogPort<T>,
{
    match catalog.fetch_remote() {
        Ok(items) => {
            let _ = catalog.save_cached(&items);
            Ok(items)
        }
        Err(remote_err) => match catalog.load_cached() {
            Ok(cached) if !cached.is_empty() => Ok(cached),
            _ => Err(remote_err),
        },
    }
}

/// Validates host compatibility and delegates installation to the [`ExtensionInstallerPort`].
///
/// # Errors
/// Returns [`DomainError::UnsupportedPlatform`] if incompatible with `host`, or adapter errors.
pub fn install_extension<T, I>(installer: &I, item: &T, host: HostPlatform) -> DomainResult<()>
where
    T: ExtensionDescriptor,
    I: ExtensionInstallerPort<T>,
{
    if let PackageCompatibility::Unsupported(reason) = item.check_compatibility(host) {
        return Err(DomainError::UnsupportedPlatform(reason));
    }
    installer.install(item)
}

/// Uninstalls an extension by ID via [`ExtensionInstallerPort`].
///
/// # Errors
/// Returns [`DomainError::Validation`] if `id` is empty, or adapter errors.
pub fn uninstall_extension<T, I>(installer: &I, id: &str) -> DomainResult<()>
where
    T: ExtensionDescriptor,
    I: ExtensionInstallerPort<T>,
{
    if id.trim().is_empty() {
        return Err(DomainError::Validation(
            "extension id cannot be empty".to_owned(),
        ));
    }
    installer.uninstall(id)
}

/// Filters catalog entries by installation state and case-insensitive search query.
#[must_use]
pub fn filter_extensions<'a, T: ExtensionDescriptor>(
    items: &'a [T],
    installed_ids: &BTreeSet<String>,
    filter: InstallFilter,
    query: &str,
) -> Vec<&'a T> {
    let needle = query.trim().to_ascii_lowercase();
    items
        .iter()
        .filter(|item| {
            let is_installed = installed_ids.contains(item.id());
            let matches_tab = match filter {
                InstallFilter::All => true,
                InstallFilter::Installed => is_installed,
                InstallFilter::NotInstalled => !is_installed,
            };
            matches_tab && item.matches_query(&needle)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use folio_kernel::{ArchKind, OsKind};

    use super::*;
    use crate::domain::ExtensionKind;

    #[derive(Clone)]
    struct MockExt {
        id: String,
        name: String,
        oses: Vec<OsKind>,
        arches: Vec<ArchKind>,
    }

    impl ExtensionDescriptor for MockExt {
        fn id(&self) -> &str {
            &self.id
        }
        fn display_name(&self) -> &str {
            &self.name
        }
        fn description(&self) -> &'static str {
            "mock extension"
        }
        fn kind(&self) -> ExtensionKind {
            ExtensionKind::LspServer
        }
        fn supported_oses(&self) -> &[OsKind] {
            &self.oses
        }
        fn supported_arches(&self) -> &[ArchKind] {
            &self.arches
        }
        fn keywords(&self) -> Vec<&str> {
            vec!["typst"]
        }
    }

    struct MockInstaller {
        installed: RefCell<BTreeSet<String>>,
    }

    impl ExtensionInstallerPort<MockExt> for MockInstaller {
        fn discover_installed(&self) -> DomainResult<BTreeSet<String>> {
            Ok(self.installed.borrow().clone())
        }
        fn install(&self, item: &MockExt) -> DomainResult<()> {
            self.installed.borrow_mut().insert(item.id.clone());
            Ok(())
        }
        fn uninstall(&self, id: &str) -> DomainResult<()> {
            self.installed.borrow_mut().remove(id);
            Ok(())
        }
    }

    #[test]
    fn install_rejects_unsupported_platform_before_calling_adapter() {
        let installer = MockInstaller {
            installed: RefCell::new(BTreeSet::new()),
        };
        let mac_only = MockExt {
            id: "mac-tool".to_owned(),
            name: "MacTool".to_owned(),
            oses: vec![OsKind::MacOs],
            arches: vec![ArchKind::Arm64],
        };
        let linux_host = HostPlatform::new(OsKind::Linux, ArchKind::X64);
        let res = install_extension(&installer, &mac_only, linux_host);
        assert!(matches!(res, Err(DomainError::UnsupportedPlatform(_))));
        assert!(installer.installed.borrow().is_empty());
    }

    #[test]
    fn filter_extensions_respects_tab_and_query() {
        let items = vec![
            MockExt {
                id: "tinymist".to_owned(),
                name: "Tinymist".to_owned(),
                oses: vec![],
                arches: vec![],
            },
            MockExt {
                id: "rust-analyzer".to_owned(),
                name: "Rust Analyzer".to_owned(),
                oses: vec![],
                arches: vec![],
            },
        ];
        let installed = BTreeSet::from(["tinymist".to_owned()]);
        let only_installed = filter_extensions(&items, &installed, InstallFilter::Installed, "");
        assert_eq!(only_installed.len(), 1);
        assert_eq!(only_installed[0].id(), "tinymist");

        let by_keyword = filter_extensions(&items, &installed, InstallFilter::All, "TYPST");
        assert_eq!(by_keyword.len(), 2);
    }
}
