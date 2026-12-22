//! DDD Port implementations bridging concrete LSP, ACP, and Icon Theme registries
//! to `folio-extensions`'s [`domain`] contracts.

use std::collections::BTreeSet;

use folio_kernel::{ArchKind, DomainResult, HostPlatform, OsKind};

use crate::domain::{
    ExtensionCatalogPort, ExtensionDescriptor, ExtensionInstallerPort, ExtensionKind,
    PackageCompatibility,
};

use super::acp_registry::{
    AcpCompatibility, AcpRegistryAgent, fetch_acp_registry, folio_acp_root, install_acp_agent,
    remove_acp_agent,
};
use super::icon_theme_registry::{
    ZedIconThemeExtension, discover_installed_icon_theme_ids, fetch_icon_theme_registry,
    install_icon_theme_package, load_cached_icon_theme_registry, uninstall_icon_theme_package,
};
use super::lsp_registry::{
    LspCompatibility, LspRegistryPackage, discover_installed_lsp_names, fetch_lsp_registry,
    install_lsp_package, load_cached_lsp_registry, uninstall_lsp_package,
};

impl ExtensionDescriptor for LspRegistryPackage {
    fn id(&self) -> &str {
        &self.name
    }

    fn display_name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn kind(&self) -> ExtensionKind {
        ExtensionKind::LspServer
    }

    fn supported_oses(&self) -> &[OsKind] {
        &[]
    }

    fn supported_arches(&self) -> &[ArchKind] {
        &[]
    }

    fn keywords(&self) -> Vec<&str> {
        self.languages.iter().map(String::as_str).collect()
    }

    fn check_compatibility(&self, _host: HostPlatform) -> PackageCompatibility {
        match LspRegistryPackage::check_compatibility(self) {
            LspCompatibility::Supported => PackageCompatibility::Supported,
            LspCompatibility::MissingTool { tool } => {
                PackageCompatibility::Unsupported(format!("Requires `{tool}` on PATH"))
            }
            LspCompatibility::UnsupportedPlatform { reason } => {
                PackageCompatibility::Unsupported(reason)
            }
        }
    }
}

/// Concrete [`ExtensionCatalogPort`] and [`ExtensionInstallerPort`] for Mason LSP packages.
#[derive(Debug, Default, Clone, Copy)]
pub struct LspRegistryAdapter;

impl ExtensionCatalogPort<LspRegistryPackage> for LspRegistryAdapter {
    fn fetch_remote(&self) -> DomainResult<Vec<LspRegistryPackage>> {
        fetch_lsp_registry()
    }

    fn load_cached(&self) -> DomainResult<Vec<LspRegistryPackage>> {
        Ok(load_cached_lsp_registry())
    }

    fn save_cached(&self, _items: &[LspRegistryPackage]) -> DomainResult<()> {
        Ok(())
    }
}

impl ExtensionInstallerPort<LspRegistryPackage> for LspRegistryAdapter {
    fn discover_installed(&self) -> DomainResult<BTreeSet<String>> {
        Ok(discover_installed_lsp_names(&load_cached_lsp_registry()))
    }

    fn install(&self, item: &LspRegistryPackage) -> DomainResult<()> {
        install_lsp_package(item).map(|_| ())
    }

    fn uninstall(&self, id: &str) -> DomainResult<()> {
        uninstall_lsp_package(id)
    }
}

impl ExtensionDescriptor for AcpRegistryAgent {
    fn id(&self) -> &str {
        &self.id
    }

    fn display_name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn kind(&self) -> ExtensionKind {
        ExtensionKind::AcpAgent
    }

    fn supported_oses(&self) -> &[OsKind] {
        &[]
    }

    fn supported_arches(&self) -> &[ArchKind] {
        &[]
    }

    fn keywords(&self) -> Vec<&str> {
        Vec::new()
    }

    fn check_compatibility(&self, _host: HostPlatform) -> PackageCompatibility {
        match AcpRegistryAgent::check_compatibility(self) {
            AcpCompatibility::Supported => PackageCompatibility::Supported,
            AcpCompatibility::MissingTool { tool } => {
                PackageCompatibility::Unsupported(format!("Requires `{tool}` on PATH"))
            }
            AcpCompatibility::UnsupportedPlatform { reason } => {
                PackageCompatibility::Unsupported(reason)
            }
        }
    }
}

/// Concrete [`ExtensionCatalogPort`] and [`ExtensionInstallerPort`] for ACP agents.
#[derive(Debug, Default, Clone, Copy)]
pub struct AcpRegistryAdapter;

impl ExtensionCatalogPort<AcpRegistryAgent> for AcpRegistryAdapter {
    fn fetch_remote(&self) -> DomainResult<Vec<AcpRegistryAgent>> {
        fetch_acp_registry().map(|m| m.agents)
    }

    fn load_cached(&self) -> DomainResult<Vec<AcpRegistryAgent>> {
        Ok(Vec::new())
    }

    fn save_cached(&self, _items: &[AcpRegistryAgent]) -> DomainResult<()> {
        Ok(())
    }
}

impl ExtensionInstallerPort<AcpRegistryAgent> for AcpRegistryAdapter {
    fn discover_installed(&self) -> DomainResult<BTreeSet<String>> {
        let mut ids = BTreeSet::new();
        if let Ok(entries) = std::fs::read_dir(folio_acp_root()) {
            for entry in entries.flatten() {
                if entry.path().is_dir()
                    && let Some(name) = entry.file_name().to_str()
                {
                    ids.insert(name.to_owned());
                }
            }
        }
        Ok(ids)
    }

    fn install(&self, item: &AcpRegistryAgent) -> DomainResult<()> {
        install_acp_agent(item).map(|_| ())
    }

    fn uninstall(&self, id: &str) -> DomainResult<()> {
        remove_acp_agent(id)
    }
}

impl ExtensionDescriptor for ZedIconThemeExtension {
    fn id(&self) -> &str {
        &self.id
    }

    fn display_name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn kind(&self) -> ExtensionKind {
        ExtensionKind::IconTheme
    }

    fn supported_oses(&self) -> &[OsKind] {
        &[]
    }

    fn supported_arches(&self) -> &[ArchKind] {
        &[]
    }

    fn keywords(&self) -> Vec<&str> {
        self.authors.iter().map(String::as_str).collect()
    }
}

/// Concrete [`ExtensionCatalogPort`] and [`ExtensionInstallerPort`] for Zed Icon Themes.
#[derive(Debug, Default, Clone, Copy)]
pub struct IconThemeRegistryAdapter;

impl ExtensionCatalogPort<ZedIconThemeExtension> for IconThemeRegistryAdapter {
    fn fetch_remote(&self) -> DomainResult<Vec<ZedIconThemeExtension>> {
        fetch_icon_theme_registry()
    }

    fn load_cached(&self) -> DomainResult<Vec<ZedIconThemeExtension>> {
        Ok(load_cached_icon_theme_registry())
    }

    fn save_cached(&self, _items: &[ZedIconThemeExtension]) -> DomainResult<()> {
        Ok(())
    }
}

impl ExtensionInstallerPort<ZedIconThemeExtension> for IconThemeRegistryAdapter {
    fn discover_installed(&self) -> DomainResult<BTreeSet<String>> {
        Ok(discover_installed_icon_theme_ids())
    }

    fn install(&self, item: &ZedIconThemeExtension) -> DomainResult<()> {
        install_icon_theme_package(item).map(|_| ())
    }

    fn uninstall(&self, id: &str) -> DomainResult<()> {
        uninstall_icon_theme_package(id)
    }
}
