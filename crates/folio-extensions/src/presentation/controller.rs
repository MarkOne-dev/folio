//! Presentation controller / entrypoint for `folio-extensions`.

use std::collections::BTreeSet;

use folio_kernel::HostPlatform;

use crate::application::{filter_extensions, install_extension, sync_catalog, uninstall_extension};
use crate::domain::{ExtensionCatalogPort, ExtensionDescriptor, ExtensionInstallerPort};

use super::dto::{
    CatalogSummaryDto, ExtensionCardDto, InstallExtensionRequest, PresentationError,
    PresentationErrorCode, SearchExtensionsRequest, UninstallExtensionRequest,
};

/// Framework-agnostic Presentation Controller.
///
/// Validates request DTOs syntactically, delegates only to `application` use cases,
/// and maps domain outputs/errors to presentation DTOs.
pub struct ExtensionsController;

impl ExtensionsController {
    /// Synchronizes the catalog via [`sync_catalog`] and maps errors to [`PresentationError`].
    ///
    /// # Errors
    /// Returns [`PresentationError`] on remote & cache failure.
    pub fn refresh_catalog<T, C>(catalog: &C) -> Result<Vec<T>, PresentationError>
    where
        T: ExtensionDescriptor,
        C: ExtensionCatalogPort<T>,
    {
        sync_catalog(catalog).map_err(PresentationError::from)
    }

    /// Queries and filters extensions, returning a [`CatalogSummaryDto`] without exposing raw entities.
    ///
    /// # Errors
    /// Returns [`PresentationError`] if `request.filter` fails syntactic validation.
    pub fn list_extensions<T: ExtensionDescriptor>(
        items: &[T],
        installed_ids: &BTreeSet<String>,
        request: &SearchExtensionsRequest,
        host: HostPlatform,
    ) -> Result<CatalogSummaryDto, PresentationError> {
        let filter = request.parsed_filter()?;
        let filtered = filter_extensions(items, installed_ids, filter, &request.query);
        let cards = filtered
            .into_iter()
            .map(|item| ExtensionCardDto::from_descriptor(item, installed_ids, host))
            .collect();
        Ok(CatalogSummaryDto {
            total_count: items.len(),
            installed_count: installed_ids.len(),
            items: cards,
        })
    }

    /// Validates [`InstallExtensionRequest`], locates the target item, and invokes [`install_extension`].
    ///
    /// # Errors
    /// Returns [`PresentationError`] on invalid input, missing extension, or unsupported platform.
    pub fn install<T, I>(
        installer: &I,
        catalog_items: &[T],
        request: &InstallExtensionRequest,
        host: HostPlatform,
    ) -> Result<(), PresentationError>
    where
        T: ExtensionDescriptor,
        I: ExtensionInstallerPort<T>,
    {
        let id = request.normalized_id()?;
        let item = catalog_items
            .iter()
            .find(|ext| ext.id() == id)
            .ok_or_else(|| PresentationError {
                code: PresentationErrorCode::NotFound,
                message: format!("extension '{id}' not found in catalog"),
            })?;
        install_extension(installer, item, host).map_err(PresentationError::from)
    }

    /// Validates [`UninstallExtensionRequest`] and invokes [`uninstall_extension`].
    ///
    /// # Errors
    /// Returns [`PresentationError`] on invalid input or adapter failure.
    pub fn uninstall<T, I>(
        installer: &I,
        request: &UninstallExtensionRequest,
    ) -> Result<(), PresentationError>
    where
        T: ExtensionDescriptor,
        I: ExtensionInstallerPort<T>,
    {
        let id = request.normalized_id()?;
        uninstall_extension(installer, id).map_err(PresentationError::from)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use folio_kernel::{ArchKind, DomainResult, OsKind};

    use super::*;
    use crate::domain::ExtensionKind;

    #[derive(Clone)]
    struct TestExt {
        id: String,
        oses: Vec<OsKind>,
    }

    impl ExtensionDescriptor for TestExt {
        fn id(&self) -> &str {
            &self.id
        }
        fn display_name(&self) -> &str {
            &self.id
        }
        fn description(&self) -> &'static str {
            "desc"
        }
        fn kind(&self) -> ExtensionKind {
            ExtensionKind::AcpAgent
        }
        fn supported_oses(&self) -> &[OsKind] {
            &self.oses
        }
        fn supported_arches(&self) -> &[ArchKind] {
            &[]
        }
        fn keywords(&self) -> Vec<&str> {
            vec![]
        }
    }

    struct StubInstaller {
        calls: RefCell<usize>,
    }

    impl ExtensionInstallerPort<TestExt> for StubInstaller {
        fn discover_installed(&self) -> DomainResult<BTreeSet<String>> {
            Ok(BTreeSet::new())
        }
        fn install(&self, _item: &TestExt) -> DomainResult<()> {
            *self.calls.borrow_mut() += 1;
            Ok(())
        }
        fn uninstall(&self, _id: &str) -> DomainResult<()> {
            Ok(())
        }
    }

    #[test]
    fn install_rejects_empty_id_at_presentation_layer() {
        let installer = StubInstaller {
            calls: RefCell::new(0),
        };
        let req = InstallExtensionRequest {
            extension_id: "   ".to_owned(),
        };
        let host = HostPlatform::new(OsKind::Linux, ArchKind::X64);
        let res = ExtensionsController::install::<TestExt, _>(&installer, &[], &req, host);
        assert!(matches!(
            res,
            Err(PresentationError {
                code: PresentationErrorCode::InvalidInput,
                ..
            })
        ));
        assert_eq!(*installer.calls.borrow(), 0);
    }

    #[test]
    fn list_extensions_maps_domain_items_into_dtos() {
        let items = vec![TestExt {
            id: "claude".to_owned(),
            oses: vec![OsKind::MacOs],
        }];
        let installed = BTreeSet::new();
        let req = SearchExtensionsRequest {
            query: "cla".to_owned(),
            filter: "all".to_owned(),
        };
        let host = HostPlatform::new(OsKind::Linux, ArchKind::X64);
        let summary = ExtensionsController::list_extensions(&items, &installed, &req, host)
            .unwrap_or_else(|e| panic!("unexpected error: {}", e.message));
        assert_eq!(summary.total_count, 1);
        assert_eq!(summary.items.len(), 1);
        assert!(!summary.items[0].supported);
        assert!(summary.items[0].unsupported_reason.is_some());
    }
}
