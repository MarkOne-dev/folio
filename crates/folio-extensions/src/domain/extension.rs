//! Pure domain entities, value objects, and compatibility rules for extensions.

use folio_kernel::{ArchKind, HostPlatform, OsKind};
use serde::{Deserialize, Serialize};

/// Stable identifier for an extension or registry package.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ExtensionId(pub String);

impl ExtensionId {
    /// Returns the string slice of this identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Category of an installable extension/registry package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExtensionKind {
    /// Language server (`LSP` registry).
    LspServer,
    /// Agent Client Protocol (`ACP` registry) agent.
    AcpAgent,
    /// File-tree icon theme pack.
    IconTheme,
    /// Editor & UI color theme pack.
    ColorTheme,
}

/// Installation lifecycle state of an extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallState {
    /// Available in the catalog but not installed locally.
    NotInstalled,
    /// Download/installation is currently in progress.
    Installing,
    /// Installed locally.
    Installed,
}

/// Filter applied to extension catalog queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InstallFilter {
    /// Show all extensions.
    #[default]
    All,
    /// Show only installed extensions.
    Installed,
    /// Show only uninstalled extensions.
    NotInstalled,
}

/// Result of checking an extension's platform requirements against a [`HostPlatform`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageCompatibility {
    /// Supported on the target host platform.
    Supported,
    /// Unsupported on the target host platform with an explanatory reason.
    Unsupported(String),
}

impl PackageCompatibility {
    /// Returns `true` when the package is compatible with the host platform.
    #[must_use]
    pub const fn is_supported(&self) -> bool {
        matches!(self, Self::Supported)
    }
}

/// Domain contract implemented by any catalog entry (LSP, ACP, Icon Theme, Color Theme).
pub trait ExtensionDescriptor: Clone + Send + Sync + 'static {
    /// Unique identifier for this extension.
    fn id(&self) -> &str;
    /// Display name.
    fn display_name(&self) -> &str;
    /// Short description.
    fn description(&self) -> &str;
    /// Kind of extension.
    fn kind(&self) -> ExtensionKind;
    /// Supported operating systems (empty means universal).
    fn supported_oses(&self) -> &[OsKind];
    /// Supported CPU architectures (empty means universal).
    fn supported_arches(&self) -> &[ArchKind];
    /// Searchable tags/languages.
    fn keywords(&self) -> Vec<&str>;

    /// Evaluates compatibility against a given [`HostPlatform`].
    fn check_compatibility(&self, host: HostPlatform) -> PackageCompatibility {
        let oses = self.supported_oses();
        if !oses.is_empty() && !oses.contains(&host.os) {
            return PackageCompatibility::Unsupported(format!(
                "{} is not supported on {}",
                self.display_name(),
                host.os.label()
            ));
        }
        let arches = self.supported_arches();
        if !arches.is_empty() && !arches.contains(&host.arch) {
            return PackageCompatibility::Unsupported(format!(
                "{} does not provide {} binaries",
                self.display_name(),
                host.arch.label()
            ));
        }
        PackageCompatibility::Supported
    }

    /// Returns `true` if this extension matches a case-insensitive search query.
    fn matches_query(&self, query_lower: &str) -> bool {
        if query_lower.is_empty() {
            return true;
        }
        self.display_name()
            .to_ascii_lowercase()
            .contains(query_lower)
            || self.id().to_ascii_lowercase().contains(query_lower)
            || self
                .description()
                .to_ascii_lowercase()
                .contains(query_lower)
            || self
                .keywords()
                .into_iter()
                .any(|kw| kw.to_ascii_lowercase().contains(query_lower))
    }
}
