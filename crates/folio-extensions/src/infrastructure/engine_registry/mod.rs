//! Document engine toolchain registry and installer (`typst`, `tectonic`, `pandoc`).
//!
//! Queries official GitHub Releases using `aqua-registry`-style target-triple
//! matching, installs versioned binaries into `~/.folio/toolchains/<engine>/<version>/`
//! with a `toolchain.json` manifest, and probes system `PATH` installations.

mod catalog;
mod installer;
mod system_pkg;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub use self::catalog::{
    default_engine_packages, engine_catalog_cache_path, fetch_engine_catalog,
    fetch_engine_releases_for_repo, find_engine_for_extension, load_cached_engine_catalog,
    save_engine_catalog,
};
pub use self::installer::{
    host_asset_patterns, install_engine_toolchain, install_engine_toolchain_with_progress,
    invalidate_installed_engine_cache, invalidate_system_engine_cache,
    list_installed_engine_versions, probe_system_engine, resolve_active_engine, toolchains_root,
    uninstall_engine_toolchain,
};
pub use self::system_pkg::{
    SystemPackageManagerInfo, command_for_manager, detect_host_package_manager,
    system_install_command,
};

/// How source text is passed to an external engine CLI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineInputMode {
    /// Pipe source bytes to stdin (`-`).
    #[default]
    Stdin,
    /// Stage source into a temporary file inside `/tmp` and pass `{input}`.
    TempFile,
}

/// Output format produced by an engine's preview command.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineOutputKind {
    /// Paginated SVG files (`page-*.svg`) in `{out_dir}`.
    #[default]
    SvgPages,
    /// Single PDF file in `{out_dir}` / `{out_file}`.
    Pdf,
    /// Single HTML document in `{out_file}`.
    Html,
}

/// Declarative CLI invocation recipe for a document engine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInvocationSpec {
    /// How input is passed (`stdin` or `temp_file`).
    pub input_mode: EngineInputMode,
    /// Output format of `preview_args`.
    pub output_kind: EngineOutputKind,
    /// Arguments for preview compilation (supports `{input}`, `{root}`, `{out_dir}`, `{out_file}`).
    pub preview_args: Vec<String>,
    /// Arguments for PDF export (supports `{input}`, `{root}`, `{out_dir}`, `{out_file}`).
    pub export_pdf_args: Vec<String>,
}

/// Supported host operating systems reported for an engine package.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnginePlatformSupport {
    /// Whether Linux builds are published.
    pub linux: bool,
    /// Whether macOS builds are published.
    pub macos: bool,
    /// Whether Windows builds are published.
    pub windows: bool,
}

pub(super) fn default_engine_source() -> String {
    "aqua-registry".to_owned()
}

/// Known document engine descriptor and remotely discovered release versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineRegistryPackage {
    /// Stable engine identifier (`"typst"`, `"tectonic"`, `"pandoc"`).
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// Short description.
    pub description: String,
    /// Executable binary stem (`"typst"`, `"tectonic"`, `"pandoc"`).
    pub binary_name: String,
    /// GitHub `owner/repo`.
    pub repo: String,
    /// Registry source label (e.g. `"aqua-registry"`).
    #[serde(default = "default_engine_source")]
    pub source: String,
    /// Operating systems supported by upstream releases.
    #[serde(default)]
    pub platforms: EnginePlatformSupport,
    /// File extensions associated with this engine.
    pub extensions: Vec<String>,
    /// Declarative CLI invocation recipe.
    #[serde(default)]
    pub invocation: EngineInvocationSpec,
    /// Available versions discovered from GitHub Releases (newest first).
    pub releases: Vec<EngineReleaseAsset>,
}

/// A single installable release version and its host-matched download URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineReleaseAsset {
    /// Version tag (e.g. `"v0.13.1"` or `"0.15.0"`).
    pub version: String,
    /// Direct archive download URL for the current host OS/architecture.
    pub download_url: String,
    /// Archive file name (e.g. `"typst-x86_64-unknown-linux-musl.tar.xz"`).
    pub asset_name: String,
}

/// Local manifest written inside `~/.folio/toolchains/<engine>/<version>/toolchain.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineToolchainManifest {
    /// Engine identifier (`"typst"`, `"tectonic"`, `"pandoc"`).
    pub engine_id: String,
    /// Installed version string.
    pub version: String,
    /// Absolute path to the executable binary.
    pub binary_path: PathBuf,
    /// Whether this installation is managed by Folio.
    pub installed_by_folio: bool,
    /// UNIX timestamp (seconds) when installed.
    pub installed_at_epoch: u64,
}

/// Origin of a resolved engine binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineToolchainSource {
    /// Installed and managed inside `~/.folio/toolchains/`.
    Managed,
    /// Configured explicitly by the user via custom binary path.
    CustomPath,
    /// Detected on the system `PATH`.
    SystemPath,
}

/// Active phase of an engine toolchain installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineInstallStage {
    /// Streaming archive bytes from GitHub Releases.
    Downloading,
    /// Extracting downloaded archive into `~/.folio/toolchains/`.
    Extracting,
    /// Verifying binary permissions and writing `toolchain.json`.
    Verifying,
}

/// Live progress snapshot reported while installing an engine toolchain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineInstallProgress {
    /// Current installation stage.
    pub stage: EngineInstallStage,
    /// Bytes downloaded so far.
    pub downloaded_bytes: u64,
    /// Total expected bytes (`Content-Length`), when known.
    pub total_bytes: Option<u64>,
}

/// Active resolved engine binary ready for execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedEngineToolchain {
    /// Engine identifier.
    pub engine_id: String,
    /// Version string (from manifest or `--version`).
    pub version: String,
    /// Executable path.
    pub binary_path: PathBuf,
    /// Where this toolchain came from.
    pub source: EngineToolchainSource,
}

#[derive(Debug, Deserialize)]
pub(super) struct GhRelease {
    pub(super) tag_name: String,
    #[serde(default)]
    pub(super) draft: bool,
    #[serde(default)]
    pub(super) prerelease: bool,
    #[serde(default)]
    pub(super) assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
pub(super) struct GhAsset {
    pub(super) name: String,
    pub(super) browser_download_url: String,
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_engine_packages_include_typst_tectonic_pandoc() {
        let pkgs = default_engine_packages();
        let ids: Vec<&str> = pkgs.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "typst",
                "tectonic",
                "pandoc",
                "quarto",
                "mdbook",
                "zola",
                "hugo",
                "d2",
                "vale",
                "lychee",
                "glow",
                "slides",
                "presenterm",
                "pandoc-crossref",
                "mdbook-mermaid",
                "typstyle",
            ]
        );
    }

    #[test]
    fn host_asset_selection_matches_archive_and_skips_sha256() {
        let assets = vec![
            GhAsset {
                name: "typst-x86_64-unknown-linux-musl.tar.xz.sha256".to_owned(),
                browser_download_url: "https://example.invalid/sha".to_owned(),
            },
            GhAsset {
                name: "typst-x86_64-unknown-linux-musl.tar.xz".to_owned(),
                browser_download_url: "https://example.invalid/bin".to_owned(),
            },
        ];
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            let picked = installer::select_host_asset("typst", &assets);
            assert_eq!(
                picked.map(|a| a.name.as_str()),
                Some("typst-x86_64-unknown-linux-musl.tar.xz")
            );
        }
    }
}
