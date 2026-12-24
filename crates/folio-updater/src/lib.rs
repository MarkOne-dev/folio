//! Self-updating client for Folio backed by GitHub Releases.

mod apply;
mod release;

use thiserror::Error;

pub use apply::{UpdateApplyOutcome, download_and_apply_update};
pub use release::{
    ReleaseAsset, ReleaseInfo, check_latest_release, is_newer_version, parse_checksums,
    select_asset_for_platform,
};

/// Repository slug used to query GitHub Releases.
pub const REPO_SLUG: &str = "folio-IDE/folio-desktop-app";

/// Errors returned while checking, verifying, or applying an application update.
#[derive(Debug, Error)]
pub enum UpdateError {
    /// Network or HTTP failure while talking to GitHub Releases.
    #[error("failed to query or download release: {0}")]
    Http(String),

    /// Response payload could not be parsed.
    #[error("invalid GitHub release metadata: {0}")]
    Parse(String),

    /// No compatible release asset exists for the host platform.
    #[error("no compatible installer found for {os}/{arch}")]
    UnsupportedPlatform {
        /// Host operating system (`std::env::consts::OS`).
        os: &'static str,
        /// Host CPU architecture (`std::env::consts::ARCH`).
        arch: &'static str,
    },

    /// Downloaded payload failed SHA-256 verification.
    #[error("SHA-256 checksum mismatch for {asset_name}")]
    ChecksumMismatch {
        /// Name of the release asset that failed verification.
        asset_name: String,
    },

    /// Local filesystem or process launch error while applying the update.
    #[error("failed to apply update: {0}")]
    Io(#[from] std::io::Error),

    /// External OS installer or helper returned a non-zero exit code.
    #[error("installer command failed: {0}")]
    Command(String),
}
