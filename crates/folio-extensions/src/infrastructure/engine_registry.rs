//! Document engine toolchain registry and installer (`typst`, `tectonic`, `pandoc`).
//!
//! Queries official GitHub Releases using `aqua-registry`-style target-triple
//! matching, installs versioned binaries into `~/.folio/toolchains/<engine>/<version>/`
//! with a `toolchain.json` manifest, and probes system `PATH` installations.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use folio_kernel::DomainError;
use serde::{Deserialize, Serialize};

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
    /// File extensions associated with this engine.
    pub extensions: Vec<String>,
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
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

struct BuiltinEngineSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    binary_name: &'static str,
    repo: &'static str,
    extensions: &'static [&'static str],
}

const BUILTIN_ENGINES: &[BuiltinEngineSpec] = &[
    BuiltinEngineSpec {
        id: "typst",
        name: "Typst",
        description: "Modern markup-based typesetting compiler (typst/typst)",
        binary_name: "typst",
        repo: "typst/typst",
        extensions: &["typ"],
    },
    BuiltinEngineSpec {
        id: "tectonic",
        name: "Tectonic (LaTeX)",
        description: "Self-contained XeTeX/LaTeX engine with on-demand packages",
        binary_name: "tectonic",
        repo: "tectonic-typesetting/tectonic",
        extensions: &["tex", "ltx"],
    },
    BuiltinEngineSpec {
        id: "pandoc",
        name: "Pandoc",
        description: "Universal markup and document format converter",
        binary_name: "pandoc",
        repo: "jgm/pandoc",
        extensions: &["md", "rst", "org"],
    },
];

/// Returns the root directory for Folio-managed toolchains (`~/.folio/toolchains`).
#[must_use]
pub fn toolchains_root() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".folio")
        .join("toolchains")
}

/// Returns the builtin engine descriptors with empty release lists (for offline/initial state).
#[must_use]
pub fn default_engine_packages() -> Vec<EngineRegistryPackage> {
    BUILTIN_ENGINES
        .iter()
        .map(|spec| EngineRegistryPackage {
            id: spec.id.to_owned(),
            name: spec.name.to_owned(),
            description: spec.description.to_owned(),
            binary_name: spec.binary_name.to_owned(),
            repo: spec.repo.to_owned(),
            extensions: spec.extensions.iter().map(|s| (*s).to_owned()).collect(),
            releases: Vec::new(),
        })
        .collect()
}

/// Fetches the latest stable releases for all supported engines from GitHub Releases API.
///
/// If an individual repository fails or hits rate limits, its `releases` list remains empty
/// so local/system toolchains still function.
#[must_use]
pub fn fetch_engine_catalog() -> Vec<EngineRegistryPackage> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("Folio-IDE/1.0")
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .ok();

    BUILTIN_ENGINES
        .iter()
        .map(|spec| {
            let releases = client
                .as_ref()
                .map(|c| fetch_repo_releases(c, spec.id, spec.repo))
                .unwrap_or_default();
            EngineRegistryPackage {
                id: spec.id.to_owned(),
                name: spec.name.to_owned(),
                description: spec.description.to_owned(),
                binary_name: spec.binary_name.to_owned(),
                repo: spec.repo.to_owned(),
                extensions: spec.extensions.iter().map(|s| (*s).to_owned()).collect(),
                releases,
            }
        })
        .collect()
}

fn fetch_repo_releases(
    client: &reqwest::blocking::Client,
    engine_id: &str,
    repo: &str,
) -> Vec<EngineReleaseAsset> {
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=8");
    let Ok(resp) = client.get(&url).send() else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(gh_releases) = resp.json::<Vec<GhRelease>>() else {
        return Vec::new();
    };

    gh_releases
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| {
            let asset = select_host_asset(engine_id, &r.assets)?;
            Some(EngineReleaseAsset {
                version: r.tag_name,
                download_url: asset.browser_download_url.clone(),
                asset_name: asset.name.clone(),
            })
        })
        .take(5)
        .collect()
}

/// Returns candidate target substrings for the current host OS and CPU architecture.
#[must_use]
pub const fn host_asset_patterns(engine_id: &str) -> &'static [&'static str] {
    if matches!(engine_id.as_bytes(), b"pandoc") {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        return &["linux-amd64"];
        #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
        return &["linux-arm64"];
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        return &["arm64-macOS", "macOS-universal", "macOS"];
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        return &["x86_64-macOS", "macOS-universal", "macOS"];
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        return &["windows-x86_64"];
        #[cfg(not(any(
            all(target_os = "linux", target_arch = "x86_64"),
            all(target_os = "linux", target_arch = "aarch64"),
            all(target_os = "macos", target_arch = "aarch64"),
            all(target_os = "macos", target_arch = "x86_64"),
            all(target_os = "windows", target_arch = "x86_64"),
        )))]
        return &[];
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return &["x86_64-unknown-linux-musl", "x86_64-unknown-linux-gnu"];
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    return &["aarch64-unknown-linux-musl", "aarch64-unknown-linux-gnu"];
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return &["aarch64-apple-darwin"];
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return &["x86_64-apple-darwin"];
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return &["x86_64-pc-windows-msvc"];
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    return &["aarch64-pc-windows-msvc"];
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
    )))]
    return &[];
}

fn select_host_asset<'a>(engine_id: &str, assets: &'a [GhAsset]) -> Option<&'a GhAsset> {
    let patterns = host_asset_patterns(engine_id);
    for pat in patterns {
        if let Some(found) = assets.iter().find(|a| {
            let lower = a.name.to_ascii_lowercase();
            let ext_is = |ext: &str| {
                Path::new(&a.name)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(ext))
            };
            let is_archive = lower.ends_with(".tar.xz")
                || lower.ends_with(".tar.gz")
                || ext_is("tgz")
                || ext_is("zip");
            is_archive && a.name.contains(pat) && !ext_is("sha256")
        }) {
            return Some(found);
        }
    }
    None
}

/// Installs an engine release into `~/.folio/toolchains/<engine_id>/<version>/`.
///
/// # Errors
/// Returns [`DomainError`] if downloading, extracting, or locating the binary fails.
pub fn install_engine_toolchain(
    engine_id: &str,
    version: &str,
    download_url: &str,
    asset_name: &str,
) -> Result<EngineToolchainManifest, DomainError> {
    let spec = BUILTIN_ENGINES
        .iter()
        .find(|s| s.id == engine_id)
        .ok_or_else(|| DomainError::Infrastructure(format!("Unknown engine '{engine_id}'")))?;

    let clean_ver = version.trim();
    if clean_ver.is_empty() {
        return Err(DomainError::Infrastructure(
            "Engine version cannot be empty".to_owned(),
        ));
    }

    let install_dir = toolchains_root().join(engine_id).join(clean_ver);
    if install_dir.exists() {
        let _ = fs::remove_dir_all(&install_dir);
    }
    fs::create_dir_all(&install_dir).map_err(|err| {
        DomainError::Infrastructure(format!("Failed to create toolchain directory: {err}"))
    })?;

    let client = reqwest::blocking::Client::builder()
        .user_agent("Folio-IDE/1.0")
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|err| DomainError::Infrastructure(format!("HTTP client error: {err}")))?;

    let resp = client.get(download_url).send().map_err(|err| {
        DomainError::Infrastructure(format!("Failed to download {engine_id} {clean_ver}: {err}"))
    })?;
    if !resp.status().is_success() {
        return Err(DomainError::Infrastructure(format!(
            "Download failed with HTTP {}",
            resp.status()
        )));
    }
    let bytes = resp.bytes().map_err(|err| {
        DomainError::Infrastructure(format!("Failed to read archive bytes: {err}"))
    })?;

    let archive_path = install_dir.join(asset_name);
    {
        let mut f = fs::File::create(&archive_path).map_err(|err| {
            DomainError::Infrastructure(format!("Failed to write archive: {err}"))
        })?;
        f.write_all(&bytes).map_err(|err| {
            DomainError::Infrastructure(format!("Failed to write archive bytes: {err}"))
        })?;
    }

    extract_archive(&archive_path, &install_dir)?;
    let _ = fs::remove_file(&archive_path);

    let bin_file_name = if cfg!(windows) {
        format!("{}.exe", spec.binary_name)
    } else {
        spec.binary_name.to_owned()
    };

    let binary_path = find_binary_recursive(&install_dir, &bin_file_name).ok_or_else(|| {
        DomainError::Infrastructure(format!(
            "Installed archive for {engine_id} did not contain '{bin_file_name}'"
        ))
    })?;
    make_executable(&binary_path);

    let installed_at_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let manifest = EngineToolchainManifest {
        engine_id: engine_id.to_owned(),
        version: clean_ver.to_owned(),
        binary_path,
        installed_by_folio: true,
        installed_at_epoch,
    };
    let manifest_json = serde_json::to_string_pretty(&manifest).map_err(|err| {
        DomainError::Infrastructure(format!("Failed to serialize toolchain manifest: {err}"))
    })?;
    fs::write(install_dir.join("toolchain.json"), manifest_json).map_err(|err| {
        DomainError::Infrastructure(format!("Failed to write toolchain.json: {err}"))
    })?;

    Ok(manifest)
}

/// Removes a Folio-managed engine version from `~/.folio/toolchains/<engine_id>/<version>/`.
///
/// # Errors
/// Returns [`DomainError`] if removal fails.
pub fn uninstall_engine_toolchain(engine_id: &str, version: &str) -> Result<(), DomainError> {
    let dir = toolchains_root().join(engine_id).join(version);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|err| {
            DomainError::Infrastructure(format!("Failed to remove toolchain: {err}"))
        })?;
    }
    Ok(())
}

/// Lists all Folio-managed versions installed for `engine_id`.
#[must_use]
pub fn list_installed_engine_versions(engine_id: &str) -> Vec<EngineToolchainManifest> {
    let dir = toolchains_root().join(engine_id);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let manifest_path = entry.path().join("toolchain.json");
        let Ok(raw) = fs::read_to_string(&manifest_path) else {
            continue;
        };
        if let Ok(manifest) = serde_json::from_str::<EngineToolchainManifest>(&raw)
            && manifest.binary_path.is_file()
        {
            out.push(manifest);
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.installed_at_epoch));
    out
}

/// Probes `PATH` for a system-installed engine binary and reads `--version`.
#[must_use]
pub fn probe_system_engine(binary_name: &str) -> Option<(PathBuf, String)> {
    let finder = if cfg!(windows) { "where" } else { "which" };
    let out = Command::new(finder).arg(binary_name).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let first_line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .trim()
        .to_owned();
    if first_line.is_empty() {
        return None;
    }
    let path = PathBuf::from(first_line);
    if !path.is_file() {
        return None;
    }
    let ver = read_binary_version(&path).unwrap_or_else(|| "system".to_owned());
    Some((path, ver))
}

/// Resolves the active engine toolchain without any embedded fallback.
#[must_use]
pub fn resolve_active_engine(
    engine_id: &str,
    preferred_version: Option<&str>,
    custom_binary: Option<&Path>,
) -> Option<ResolvedEngineToolchain> {
    if let Some(custom) = custom_binary
        && custom.is_file()
    {
        let version = read_binary_version(custom).unwrap_or_else(|| "custom".to_owned());
        return Some(ResolvedEngineToolchain {
            engine_id: engine_id.to_owned(),
            version,
            binary_path: custom.to_path_buf(),
            source: EngineToolchainSource::CustomPath,
        });
    }

    let managed = list_installed_engine_versions(engine_id);
    if let Some(pref) = preferred_version
        && let Some(found) = managed.iter().find(|m| m.version == pref)
    {
        return Some(ResolvedEngineToolchain {
            engine_id: engine_id.to_owned(),
            version: found.version.clone(),
            binary_path: found.binary_path.clone(),
            source: EngineToolchainSource::Managed,
        });
    }
    if let Some(latest) = managed.into_iter().next() {
        return Some(ResolvedEngineToolchain {
            engine_id: engine_id.to_owned(),
            version: latest.version,
            binary_path: latest.binary_path,
            source: EngineToolchainSource::Managed,
        });
    }

    let spec = BUILTIN_ENGINES.iter().find(|s| s.id == engine_id)?;
    let (path, version) = probe_system_engine(spec.binary_name)?;
    Some(ResolvedEngineToolchain {
        engine_id: engine_id.to_owned(),
        version,
        binary_path: path,
        source: EngineToolchainSource::SystemPath,
    })
}

fn read_binary_version(binary: &Path) -> Option<String> {
    let out = Command::new(binary).arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .trim()
        .to_owned();
    (!line.is_empty()).then_some(line)
}

fn extract_archive(archive: &Path, dest: &Path) -> Result<(), DomainError> {
    let name = archive
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    if Path::new(&name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        #[cfg(target_os = "windows")]
        let status = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                    archive.display(),
                    dest.display()
                ),
            ])
            .status();
        #[cfg(not(target_os = "windows"))]
        let status = Command::new("unzip")
            .args(["-o", "-q"])
            .arg(archive)
            .arg("-d")
            .arg(dest)
            .status();

        let status = status.map_err(|err| {
            DomainError::Infrastructure(format!("Failed to launch zip extractor: {err}"))
        })?;
        if !status.success() {
            return Err(DomainError::Infrastructure(
                "Failed to extract .zip toolchain archive".to_owned(),
            ));
        }
        return Ok(());
    }

    let status = Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .status()
        .map_err(|err| {
            DomainError::Infrastructure(format!("Failed to launch tar extractor: {err}"))
        })?;
    if !status.success() {
        return Err(DomainError::Infrastructure(format!(
            "Failed to extract toolchain archive '{}'",
            archive.display()
        )));
    }
    Ok(())
}

fn find_binary_recursive(dir: &Path, target_name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && path.file_name().and_then(|s| s.to_str()) == Some(target_name) {
            return Some(path);
        }
        if path.is_dir()
            && let Some(found) = find_binary_recursive(&path, target_name)
        {
            return Some(found);
        }
    }
    None
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(0o755);
        let _ = fs::set_permissions(path, perms);
    }
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_engine_packages_include_typst_tectonic_pandoc() {
        let pkgs = default_engine_packages();
        let ids: Vec<&str> = pkgs.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["typst", "tectonic", "pandoc"]);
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
            let picked = select_host_asset("typst", &assets);
            assert_eq!(
                picked.map(|a| a.name.as_str()),
                Some("typst-x86_64-unknown-linux-musl.tar.xz")
            );
        }
    }
}
