use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use crate::{REPO_SLUG, UpdateError};

const HTTP_TIMEOUT: Duration = Duration::from_secs(15);

/// Metadata for a single downloadable release asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    /// Filename on GitHub Releases.
    pub name: String,
    /// Direct browser download URL.
    pub download_url: String,
    /// Reported asset size in bytes.
    pub size_bytes: u64,
}

/// Summary of an available newer Folio release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Normalized semantic version without leading `v`.
    pub version: String,
    /// Raw Git tag name (e.g. `v0.2.0`).
    pub tag_name: String,
    /// Platform-matched installer or archive asset.
    pub asset: ReleaseAsset,
    /// Optional `SHA256SUMS.txt` download URL for integrity verification.
    pub checksums_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
pub struct GitHubAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

/// Parses a semver-like string (`v0.1.0`, `0.2.1-rc1`) into `(major, minor, patch)`.
fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches('v');
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` when `candidate` is strictly newer than `current`.
#[must_use]
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver_tuple(current), parse_semver_tuple(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

/// Parses `SHA256SUMS.txt` into a map of `filename -> lowercase hex sha256`.
#[must_use]
pub fn parse_checksums(contents: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in contents.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(raw_name) = parts.next() else {
            continue;
        };
        let name = raw_name.trim_start_matches('*');
        if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            map.insert(name.to_owned(), hash.to_ascii_lowercase());
        }
    }
    map
}

/// Selects the best release asset for `(os, arch)` and installation layout.
#[must_use]
pub fn select_asset_for_platform(
    assets: &[GitHubAsset],
    os: &str,
    arch: &str,
    prefer_deb_on_linux: bool,
) -> Option<ReleaseAsset> {
    let find_match = |predicate: &dyn Fn(&str) -> bool| -> Option<ReleaseAsset> {
        assets.iter().find(|a| predicate(&a.name)).map(|a| ReleaseAsset {
            name: a.name.clone(),
            download_url: a.browser_download_url.clone(),
            size_bytes: a.size,
        })
    };

    match (os, arch) {
        ("windows", "x86_64") => find_match(&|n| n.ends_with("-setup.exe"))
            .or_else(|| {
                find_match(&|n| {
                    Path::new(n)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                        && n.contains("x64")
                })
            })
            .or_else(|| {
                find_match(&|n| {
                    Path::new(n)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("msi"))
                })
            }),
        ("macos", "aarch64") => find_match(&|n| n.ends_with("_aarch64.dmg")),
        ("macos", "x86_64") => find_match(&|n| n.ends_with("_x64.dmg")),
        ("linux", "x86_64") => {
            if prefer_deb_on_linux {
                find_match(&|n| n.ends_with("_amd64.deb"))
                    .or_else(|| find_match(&|n| n == "folio-linux-x86_64.tar.gz"))
            } else {
                find_match(&|n| n == "folio-linux-x86_64.tar.gz")
                    .or_else(|| find_match(&|n| n.ends_with("_amd64.deb")))
            }
        }
        ("linux", "aarch64") => {
            if prefer_deb_on_linux {
                find_match(&|n| n.ends_with("_arm64.deb"))
                    .or_else(|| find_match(&|n| n == "folio-linux-aarch64.tar.gz"))
            } else {
                find_match(&|n| n == "folio-linux-aarch64.tar.gz")
                    .or_else(|| find_match(&|n| n.ends_with("_arm64.deb")))
            }
        }
        _ => None,
    }
}

pub(crate) fn should_prefer_deb_on_linux() -> bool {
    let exe_in_usr_bin =
        std::env::current_exe().is_ok_and(|p| p.starts_with(Path::new("/usr/bin")));
    let has_apt = Path::new("/usr/bin/apt-get").exists();
    exe_in_usr_bin && has_apt
}

/// Queries GitHub Releases for the latest stable Folio release newer than `current_version`.
///
/// # Errors
///
/// Returns [`UpdateError`] if the HTTP request fails, JSON parsing fails, or no asset
/// matches the current OS and architecture.
pub fn check_latest_release(current_version: &str) -> Result<Option<ReleaseInfo>, UpdateError> {
    let client = reqwest::blocking::Client::builder()
        .timeout(HTTP_TIMEOUT)
        .user_agent("Folio-Updater/0.1")
        .build()
        .map_err(|e| UpdateError::Http(e.to_string()))?;

    let url = format!("https://api.github.com/repos/{REPO_SLUG}/releases/latest");
    let resp = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| UpdateError::Http(e.to_string()))?;

    if !resp.status().is_success() {
        return Err(UpdateError::Http(format!("HTTP {}", resp.status())));
    }

    let release: GitHubRelease = resp
        .json()
        .map_err(|e| UpdateError::Parse(e.to_string()))?;
    if release.draft || release.prerelease || !is_newer_version(current_version, &release.tag_name)
    {
        return Ok(None);
    }

    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let prefer_deb = os == "linux" && should_prefer_deb_on_linux();
    let asset = select_asset_for_platform(&release.assets, os, arch, prefer_deb)
        .ok_or(UpdateError::UnsupportedPlatform { os, arch })?;

    let checksums_url = release
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS.txt")
        .map(|a| a.browser_download_url.clone());

    Ok(Some(ReleaseInfo {
        version: release.tag_name.trim_start_matches('v').to_owned(),
        tag_name: release.tag_name,
        asset,
        checksums_url,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_assets() -> Vec<GitHubAsset> {
        vec![
            GitHubAsset {
                name: "folio-desktop_0.2.0_amd64.deb".into(),
                browser_download_url: "https://example.com/amd64.deb".into(),
                size: 100,
            },
            GitHubAsset {
                name: "folio-linux-x86_64.tar.gz".into(),
                browser_download_url: "https://example.com/linux-x86_64.tar.gz".into(),
                size: 100,
            },
            GitHubAsset {
                name: "Folio_0.2.0_aarch64.dmg".into(),
                browser_download_url: "https://example.com/aarch64.dmg".into(),
                size: 100,
            },
            GitHubAsset {
                name: "Folio_0.2.0_x64.dmg".into(),
                browser_download_url: "https://example.com/x64.dmg".into(),
                size: 100,
            },
            GitHubAsset {
                name: "folio-desktop_0.2.0_x64-setup.exe".into(),
                browser_download_url: "https://example.com/setup.exe".into(),
                size: 100,
            },
        ]
    }

    #[test]
    fn semver_comparison_handles_v_prefix_and_ordering() {
        assert!(is_newer_version("0.1.0", "v0.1.1"));
        assert!(is_newer_version("v0.1.0", "0.2.0"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
    }

    #[test]
    fn checksums_parser_extracts_valid_sha256_entries() {
        let raw = "a".repeat(64) + "  folio-linux-x86_64.tar.gz\ninvalid line\n";
        let parsed = parse_checksums(&raw);
        assert_eq!(
            parsed.get("folio-linux-x86_64.tar.gz").map(String::as_str),
            Some("a".repeat(64).as_str())
        );
        assert_eq!(parsed.len(), 1);
    }

    #[test]
    fn asset_selection_matches_each_target_platform() {
        let assets = sample_assets();
        assert_eq!(
            select_asset_for_platform(&assets, "windows", "x86_64", false)
                .map(|a| a.name)
                .as_deref(),
            Some("folio-desktop_0.2.0_x64-setup.exe")
        );
        assert_eq!(
            select_asset_for_platform(&assets, "macos", "aarch64", false)
                .map(|a| a.name)
                .as_deref(),
            Some("Folio_0.2.0_aarch64.dmg")
        );
        assert_eq!(
            select_asset_for_platform(&assets, "macos", "x86_64", false)
                .map(|a| a.name)
                .as_deref(),
            Some("Folio_0.2.0_x64.dmg")
        );
        assert_eq!(
            select_asset_for_platform(&assets, "linux", "x86_64", false)
                .map(|a| a.name)
                .as_deref(),
            Some("folio-linux-x86_64.tar.gz")
        );
        assert_eq!(
            select_asset_for_platform(&assets, "linux", "x86_64", true)
                .map(|a| a.name)
                .as_deref(),
            Some("folio-desktop_0.2.0_amd64.deb")
        );
    }
}
