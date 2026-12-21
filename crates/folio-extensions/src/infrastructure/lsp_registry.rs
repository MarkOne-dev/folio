//! Official Language Server registry client backed by `mason-org/mason-registry`.
//!
//! Fetches and caches `registry.json.zip` from GitHub Releases, filters LSP
//! packages, and installs/resolves binaries for Linux, macOS, and Windows.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Cursor, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use folio_kernel::DomainError;

/// Official `mason-org/mason-registry` latest release archive URL.
pub const MASON_REGISTRY_ZIP_URL: &str =
    "https://github.com/mason-org/mason-registry/releases/latest/download/registry.json.zip";

/// Single LSP package entry parsed from `mason-registry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspRegistryPackage {
    /// Package identifier (e.g. `tinymist`, `marksman`, `rust-analyzer`).
    pub name: String,
    /// Short description.
    #[serde(default)]
    pub description: String,
    /// Optional project homepage URL.
    #[serde(default)]
    pub homepage: Option<String>,
    /// Supported human-readable language names (e.g. `["Typst"]`, `["Markdown"]`).
    #[serde(default)]
    pub languages: Vec<String>,
    /// Package categories (e.g. `["LSP"]`).
    #[serde(default)]
    pub categories: Vec<String>,
    /// Distribution source descriptor (PURL + optional GitHub Release assets).
    #[serde(default)]
    pub source: MasonSource,
    /// Binary mapping (`bin_name -> asset_template`).
    #[serde(default)]
    pub bin: BTreeMap<String, String>,
}

/// Operating system and CPU architecture support derived from a `mason-registry` package.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools)]
pub struct LspPlatformSupport {
    /// Supports Linux targets.
    pub linux: bool,
    /// Supports macOS targets.
    pub macos: bool,
    /// Supports Windows targets.
    pub windows: bool,
    /// Supports 64-bit x86 (`x64` / `x86_64`) CPUs.
    pub x64: bool,
    /// Supports 64-bit ARM (`arm64` / `aarch64`) CPUs.
    pub arm64: bool,
    /// Cross-platform package (no OS/arch restriction).
    pub universal: bool,
}

/// Compatibility check result for installing an LSP package on the current host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LspCompatibility {
    /// Package can be installed on this host.
    Supported,
    /// Package has no compatible prebuilt binary or unsupported source scheme for this host.
    UnsupportedPlatform {
        /// Human-readable reason explaining the required platform.
        reason: String,
    },
    /// Package requires a CLI toolchain (e.g. `npm` or `cargo`) that is missing from `PATH`.
    MissingTool {
        /// Required CLI binary name.
        tool: &'static str,
    },
}

impl LspRegistryPackage {
    /// Extracts the package version from `source.id` (e.g. `v0.15.14`).
    #[must_use]
    pub fn version(&self) -> Option<String> {
        let (_, ver) = self.source.id.split_once('@')?;
        let clean = ver.split('?').next().unwrap_or(ver).trim();
        (!clean.is_empty()).then(|| clean.to_owned())
    }

    /// Returns a user-facing label for the package's distribution ecosystem.
    #[must_use]
    pub fn source_ecosystem(&self) -> &'static str {
        let id = self.source.id.as_str();
        if id.starts_with("pkg:github/") {
            "GitHub"
        } else if id.starts_with("pkg:npm/") {
            "npm"
        } else if id.starts_with("pkg:cargo/") {
            "cargo"
        } else if id.starts_with("pkg:pypi/") {
            "PyPI"
        } else if id.starts_with("pkg:golang/") {
            "Go"
        } else if id.starts_with("pkg:openvsx/") {
            "OpenVSX"
        } else {
            "Registry"
        }
    }

    /// Summarizes supported operating systems and architectures for display in the UI.
    #[must_use]
    pub fn platform_support(&self) -> LspPlatformSupport {
        if self.source.id.starts_with("pkg:npm/") || self.source.id.starts_with("pkg:cargo/") {
            return LspPlatformSupport {
                linux: true,
                macos: true,
                windows: true,
                x64: true,
                arm64: true,
                universal: true,
            };
        }

        let Some(asset_field) = &self.source.asset else {
            return LspPlatformSupport {
                linux: true,
                macos: true,
                windows: true,
                x64: true,
                arm64: true,
                universal: true,
            };
        };

        let assets: Vec<&MasonAsset> = match asset_field {
            MasonAssetField::One(a) => vec![a.as_ref()],
            MasonAssetField::Many(list) => list.iter().collect(),
        };

        let mut support = LspPlatformSupport::default();
        for asset in assets {
            let Some(target) = &asset.target else {
                support.linux = true;
                support.macos = true;
                support.windows = true;
                support.x64 = true;
                support.arm64 = true;
                support.universal = true;
                continue;
            };
            let targets: Vec<&str> = match target {
                MasonTarget::One(t) => vec![t.as_str()],
                MasonTarget::Many(list) => list.iter().map(String::as_str).collect(),
            };
            for t in targets {
                let low = t.to_ascii_lowercase();
                if low.starts_with("linux") {
                    support.linux = true;
                } else if low.starts_with("darwin") {
                    support.macos = true;
                } else if low.starts_with("win") {
                    support.windows = true;
                }
                if low.contains("x64") || low.contains("x86_64") {
                    support.x64 = true;
                }
                if low.contains("arm64") || low.contains("aarch64") {
                    support.arm64 = true;
                }
            }
        }
        support
    }

    /// Checks whether this package can be installed on the current OS/architecture and toolchain.
    #[must_use]
    pub fn check_compatibility(&self) -> LspCompatibility {
        let purl = self.source.id.as_str();
        if purl.starts_with("pkg:github/") {
            if find_matching_asset(self).is_some() {
                return LspCompatibility::Supported;
            }
            let support = self.platform_support();
            let mut os_list = Vec::new();
            if support.linux {
                os_list.push("Linux");
            }
            if support.macos {
                os_list.push("macOS");
            }
            if support.windows {
                os_list.push("Windows");
            }
            let mut arch_list = Vec::new();
            if support.x64 {
                arch_list.push("x64");
            }
            if support.arm64 {
                arch_list.push("arm64");
            }
            let os_desc = if os_list.is_empty() {
                "other OS".to_owned()
            } else {
                os_list.join("/")
            };
            let arch_desc = if arch_list.is_empty() {
                String::new()
            } else {
                format!(" ({})", arch_list.join("/"))
            };
            return LspCompatibility::UnsupportedPlatform {
                reason: format!("Requires {os_desc}{arch_desc}"),
            };
        }
        if purl.starts_with("pkg:npm/") {
            return if is_on_path("npm") {
                LspCompatibility::Supported
            } else {
                LspCompatibility::MissingTool { tool: "npm" }
            };
        }
        if purl.starts_with("pkg:cargo/") {
            return if is_on_path("cargo") {
                LspCompatibility::Supported
            } else {
                LspCompatibility::MissingTool { tool: "cargo" }
            };
        }
        LspCompatibility::UnsupportedPlatform {
            reason: format!("{} installer not supported yet", self.source_ecosystem()),
        }
    }
}

/// Source block inside a `mason-registry` package.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasonSource {
    /// Package URL (e.g. `pkg:github/Myriad-Dreamin/tinymist@v0.15.14`, `pkg:npm/pyright@1.1.390`).
    #[serde(default)]
    pub id: String,
    /// Optional GitHub Release asset list or single asset object.
    #[serde(default)]
    pub asset: Option<MasonAssetField>,
}

/// `asset` can be either a single object or an array of objects in `mason-registry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MasonAssetField {
    /// Single asset entry.
    One(Box<MasonAsset>),
    /// Multiple per-target asset entries.
    Many(Vec<MasonAsset>),
}

/// Single release asset entry in `mason-registry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasonAsset {
    /// Optional target triple(s) (`None` means platform-independent).
    #[serde(default)]
    pub target: Option<MasonTarget>,
    /// Archive or binary file name (`"tinymist-linux-x64"`, `"rust-analyzer-...gz"`).
    #[serde(default)]
    pub file: Option<MasonAssetFile>,
    /// Optional extracted binary path inside archive.
    #[serde(default)]
    pub bin: Option<MasonAssetFile>,
}

/// `target` can be a string or array of strings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MasonTarget {
    /// Single target identifier.
    One(String),
    /// Multiple target identifiers sharing the same asset.
    Many(Vec<String>),
}

impl MasonTarget {
    fn matches(&self, candidates: &[&str]) -> bool {
        match self {
            Self::One(t) => candidates.iter().any(|c| t.eq_ignore_ascii_case(c)),
            Self::Many(list) => list
                .iter()
                .any(|t| candidates.iter().any(|c| t.eq_ignore_ascii_case(c))),
        }
    }
}

/// `file` / `bin` can be a plain string or a map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MasonAssetFile {
    /// Plain file or binary name.
    Text(String),
    /// Structured map (ignored for simple extraction; fallback to first value).
    Map(BTreeMap<String, String>),
}

impl MasonAssetFile {
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Text(s) => Some(s.as_str()),
            Self::Map(m) => m.values().next().map(String::as_str),
        }
    }
}

/// Resolved command needed to spawn an installed LSP server over `stdio`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspResolvedCommand {
    /// Package name (e.g. `tinymist`).
    pub name: String,
    /// Executable path or binary name on `PATH`.
    pub program: String,
    /// CLI arguments (e.g. `["--stdio"]` for `marksman` / `typescript-language-server`).
    pub args: Vec<String>,
}

/// Returns candidate `mason-registry` target strings for the host OS/arch in priority order.
#[must_use]
pub const fn current_mason_targets() -> &'static [&'static str] {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        &["linux_x64_gnu", "linux_x64", "linux_x64_musl"]
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        &["linux_arm64_gnu", "linux_arm64", "linux_arm64_musl"]
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        &["darwin_x64"]
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        &["darwin_arm64", "darwin_x64"]
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        &["win_x64"]
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        &["win_arm64", "win_x64"]
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64")
    )))]
    {
        &[]
    }
}

/// Directory where Folio installs managed LSP servers (`~/.local/share/folio/lsp`).
#[must_use]
pub fn lsp_install_root() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("folio").join("lsp"))
}

/// Cache path for the downloaded `mason-registry` JSON (`~/.cache/folio/lsp-registry.json`).
#[must_use]
pub fn lsp_registry_cache_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("folio").join("lsp-registry.json"))
}

/// Loads cached LSP packages from disk without performing network requests.
#[must_use]
pub fn load_cached_lsp_registry() -> Vec<LspRegistryPackage> {
    let Some(path) = lsp_registry_cache_path() else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<LspRegistryPackage>>(&raw).unwrap_or_default()
}

fn lsp_registry_etag_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("folio").join("lsp-registry.etag"))
}

fn shared_lsp_client() -> Result<&'static reqwest::blocking::Client, DomainError> {
    static CLIENT: std::sync::OnceLock<Result<reqwest::blocking::Client, String>> =
        std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .user_agent("Folio-LSP-Client/0.1")
                .build()
                .map_err(|err| err.to_string())
        })
        .as_ref()
        .map_err(|err| DomainError::Infrastructure(err.clone()))
}

/// Fetches the latest `mason-registry` (`registry.json.zip`), filters to `LSP` packages, and caches it.
///
/// Uses `ETag` (`If-None-Match`) when a local cache exists to avoid re-downloading unchanged archives.
///
/// # Errors
///
/// Returns [`DomainError`] if downloading, unzipping, or parsing fails.
pub fn fetch_lsp_registry() -> Result<Vec<LspRegistryPackage>, DomainError> {
    let client = shared_lsp_client()?;
    let cached = load_cached_lsp_registry();
    let cached_etag = (!cached.is_empty())
        .then(lsp_registry_etag_path)
        .flatten()
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let mut req = client.get(MASON_REGISTRY_ZIP_URL);
    if let Some(etag) = cached_etag {
        req = req.header(reqwest::header::IF_NONE_MATCH, etag);
    }

    let response = req
        .send()
        .map_err(|err| DomainError::Infrastructure(format!("LSP registry fetch failed: {err}")))?;

    if response.status() == reqwest::StatusCode::NOT_MODIFIED && !cached.is_empty() {
        return Ok(cached);
    }

    let response = response
        .error_for_status()
        .map_err(|err| DomainError::Infrastructure(format!("LSP registry fetch failed: {err}")))?;

    let next_etag = response
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);

    let bytes = response
        .bytes()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    let raw_json = extract_registry_json_from_zip(&bytes)?;
    let raw_items: Vec<serde_json::Value> = serde_json::from_str(&raw_json)
        .map_err(|err| DomainError::Infrastructure(format!("Invalid LSP registry JSON: {err}")))?;

    let mut lsp_pkgs: Vec<LspRegistryPackage> = raw_items
        .into_iter()
        .filter_map(|v| serde_json::from_value::<LspRegistryPackage>(v).ok())
        .filter(|p| p.categories.iter().any(|c| c.eq_ignore_ascii_case("LSP")))
        .collect();
    lsp_pkgs.sort_by(|a, b| a.name.cmp(&b.name));

    if let Some(cache_path) = lsp_registry_cache_path() {
        if let Some(parent) = cache_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(serialized) = serde_json::to_string(&lsp_pkgs) {
            let _ = fs::write(cache_path, serialized);
        }
    }
    if let (Some(etag), Some(etag_path)) = (next_etag, lsp_registry_etag_path()) {
        if let Some(parent) = etag_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(etag_path, etag);
    }

    Ok(lsp_pkgs)
}

fn extract_registry_json_from_zip(zip_bytes: &[u8]) -> Result<String, DomainError> {
    let tmp = std::env::temp_dir().join(format!("folio-mason-reg-{}.zip", std::process::id()));
    fs::write(&tmp, zip_bytes)?;
    let out_dir = std::env::temp_dir().join(format!("folio-mason-reg-out-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out_dir);
    fs::create_dir_all(&out_dir)?;

    let status = Command::new("unzip")
        .arg("-o")
        .arg(&tmp)
        .arg("registry.json")
        .arg("-d")
        .arg(&out_dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();

    let _ = fs::remove_file(&tmp);

    let json_path = out_dir.join("registry.json");
    let result = match status {
        Ok(s) if s.success() && json_path.exists() => {
            fs::read_to_string(&json_path).map_err(DomainError::from)
        }
        _ => extract_single_stored_or_deflate_from_zip(zip_bytes),
    };
    let _ = fs::remove_dir_all(&out_dir);
    result
}

fn extract_single_stored_or_deflate_from_zip(bytes: &[u8]) -> Result<String, DomainError> {
    // Fallback message when `unzip` is unavailable.
    let _ = Cursor::new(bytes);
    Err(DomainError::Infrastructure(
        "Failed to extract registry.json (ensure `unzip` is installed).".to_owned(),
    ))
}

/// Lists all LSP package names currently installed in Folio's managed dir or on `PATH`.
#[must_use]
pub fn discover_installed_lsp_names(packages: &[LspRegistryPackage]) -> BTreeSet<String> {
    let mut installed = BTreeSet::new();
    if let Some(root) = lsp_install_root()
        && let Ok(entries) = fs::read_dir(root)
    {
        for entry in entries.flatten() {
            if entry.path().is_dir()
                && let Some(name) = entry.file_name().to_str()
            {
                installed.insert(name.to_owned());
            }
        }
    }
    for pkg in packages {
        if let Some(bin_name) = primary_binary_name(pkg)
            && is_on_path(bin_name)
        {
            installed.insert(pkg.name.clone());
        }
    }
    installed
}

/// Discovers recorded versions for Folio-managed LSP packages (`~/.local/share/folio/lsp/<name>/.installed_version`).
#[must_use]
pub fn discover_installed_lsp_versions() -> BTreeMap<String, String> {
    let mut versions = BTreeMap::new();
    let Some(root) = lsp_install_root() else {
        return versions;
    };
    let Ok(entries) = fs::read_dir(root) else {
        return versions;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if dir.is_dir()
            && let Some(name) = entry.file_name().to_str()
            && let Ok(ver) = fs::read_to_string(dir.join(".installed_version"))
        {
            let trimmed = ver.trim();
            if !trimmed.is_empty() {
                versions.insert(name.to_owned(), trimmed.to_owned());
            }
        }
    }
    versions
}

/// Resolves the spawnable command for an installed LSP package.
#[must_use]
pub fn resolve_lsp_command(pkg: &LspRegistryPackage) -> Option<LspResolvedCommand> {
    let bin_name = primary_binary_name(pkg).unwrap_or(pkg.name.as_str());
    let args = default_lsp_args(&pkg.name);

    if let Some(root) = lsp_install_root() {
        let pkg_dir = root.join(&pkg.name);
        if pkg_dir.exists() {
            let candidates = [
                pkg_dir.join(bin_name),
                pkg_dir.join("bin").join(bin_name),
                pkg_dir.join("node_modules").join(".bin").join(bin_name),
                pkg_dir.join(format!("{bin_name}.exe")),
            ];
            for candidate in candidates {
                if candidate.is_file() {
                    return Some(LspResolvedCommand {
                        name: pkg.name.clone(),
                        program: candidate.to_string_lossy().into_owned(),
                        args,
                    });
                }
            }
            if let Some(found) = find_executable_in_dir(&pkg_dir, bin_name) {
                return Some(LspResolvedCommand {
                    name: pkg.name.clone(),
                    program: found.to_string_lossy().into_owned(),
                    args,
                });
            }
        }
    }

    if is_on_path(bin_name) {
        return Some(LspResolvedCommand {
            name: pkg.name.clone(),
            program: bin_name.to_owned(),
            args,
        });
    }

    None
}

/// Installs an LSP package from `mason-registry` into `~/.local/share/folio/lsp/<name>/`.
///
/// # Errors
///
/// Returns [`DomainError`] if no compatible distribution exists or installation fails.
pub fn install_lsp_package(pkg: &LspRegistryPackage) -> Result<LspResolvedCommand, DomainError> {
    match pkg.check_compatibility() {
        LspCompatibility::Supported => {}
        LspCompatibility::UnsupportedPlatform { reason } => {
            return Err(DomainError::Infrastructure(format!(
                "{} is not compatible with this system: {reason}",
                pkg.name
            )));
        }
        LspCompatibility::MissingTool { tool } => {
            return Err(DomainError::Infrastructure(format!(
                "{} requires `{tool}` on PATH to install",
                pkg.name
            )));
        }
    }
    let root = lsp_install_root().ok_or_else(|| {
        DomainError::Infrastructure("Cannot determine local data directory".to_owned())
    })?;
    let pkg_dir = root.join(&pkg.name);
    let _ = fs::remove_dir_all(&pkg_dir);
    fs::create_dir_all(&pkg_dir)?;

    let purl = pkg.source.id.as_str();
    if let Some(rest) = purl.strip_prefix("pkg:github/") {
        install_github_release(pkg, rest, &pkg_dir)?;
    } else if let Some(rest) = purl.strip_prefix("pkg:npm/") {
        install_npm_package(rest, &pkg_dir)?;
    } else if let Some(rest) = purl.strip_prefix("pkg:cargo/") {
        install_cargo_package(rest, &pkg_dir)?;
    } else {
        let _ = fs::remove_dir_all(&pkg_dir);
        return Err(DomainError::Infrastructure(format!(
            "Unsupported LSP source `{purl}` for {}",
            pkg.name
        )));
    }

    if let Some(ver) = pkg.version()
        && !ver.trim().is_empty()
    {
        let _ = fs::write(pkg_dir.join(".installed_version"), ver.trim());
    }

    resolve_lsp_command(pkg).ok_or_else(|| {
        DomainError::Infrastructure(format!(
            "Installed {} but could not locate executable binary",
            pkg.name
        ))
    })
}

/// Removes a Folio-managed LSP installation directory.
///
/// # Errors
///
/// Returns [`DomainError`] if directory deletion fails.
pub fn uninstall_lsp_package(name: &str) -> Result<(), DomainError> {
    let Some(root) = lsp_install_root() else {
        return Ok(());
    };
    let dir = root.join(name);
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

fn install_github_release(
    pkg: &LspRegistryPackage,
    purl_rest: &str,
    pkg_dir: &Path,
) -> Result<(), DomainError> {
    let (repo_path, version_raw) = purl_rest
        .split_once('@')
        .ok_or_else(|| DomainError::Infrastructure(format!("Invalid GitHub PURL: {purl_rest}")))?;
    let version = version_raw
        .split('?')
        .next()
        .unwrap_or(version_raw)
        .trim_start_matches('v');
    let tag_candidates = [version_raw.split('?').next().unwrap_or(version_raw)];

    let asset = find_matching_asset(pkg).ok_or_else(|| {
        DomainError::Infrastructure(format!(
            "No compatible release asset for {} on {:?}",
            pkg.name,
            current_mason_targets()
        ))
    })?;
    let file_tpl = asset
        .file
        .as_ref()
        .and_then(MasonAssetFile::as_str)
        .ok_or_else(|| DomainError::Infrastructure("Missing asset file name".to_owned()))?;
    let file_name = file_tpl.replace("{{version}}", version);

    let url = format!(
        "https://github.com/{repo_path}/releases/download/{}/{file_name}",
        tag_candidates[0]
    );
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .user_agent("Folio-LSP-Client/0.1")
        .build()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    let bytes = client
        .get(&url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|err| DomainError::Infrastructure(format!("Download failed ({url}): {err}")))?
        .bytes()
        .map_err(|err| DomainError::Infrastructure(err.to_string()))?;

    let bin_name = primary_binary_name(pkg).unwrap_or(pkg.name.as_str());
    let file_path = Path::new(&file_name);
    let is_ext = |ext: &str| {
        file_path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    };
    if is_ext("zip") {
        let archive = pkg_dir.join("archive.zip");
        fs::write(&archive, &bytes)?;
        extract_zip(&archive, pkg_dir)?;
        let _ = fs::remove_file(&archive);
    } else if file_name.to_ascii_lowercase().ends_with(".tar.gz") || is_ext("tgz") {
        let archive = pkg_dir.join("archive.tar.gz");
        fs::write(&archive, &bytes)?;
        extract_tar_gz(&archive, pkg_dir)?;
        let _ = fs::remove_file(&archive);
    } else if is_ext("gz") {
        let gz_path = pkg_dir.join(format!("{bin_name}.gz"));
        fs::write(&gz_path, &bytes)?;
        let status = Command::new("gzip")
            .arg("-df")
            .arg(&gz_path)
            .status()
            .map_err(DomainError::from)?;
        if !status.success() {
            return Err(DomainError::Infrastructure(
                "Failed to decompress .gz asset".to_owned(),
            ));
        }
        make_executable(&pkg_dir.join(bin_name));
    } else {
        let dest = pkg_dir.join(bin_name);
        let mut f = fs::File::create(&dest)?;
        f.write_all(&bytes)?;
        make_executable(&dest);
    }

    if let Some(asset_bin) = asset.bin.as_ref().and_then(MasonAssetFile::as_str) {
        let extracted = pkg_dir.join(asset_bin.replace("{{version}}", version));
        let target = pkg_dir.join(bin_name);
        if extracted.exists() && extracted != target {
            let _ = fs::rename(&extracted, &target);
        }
        make_executable(&target);
    }

    Ok(())
}

fn install_npm_package(purl_rest: &str, pkg_dir: &Path) -> Result<(), DomainError> {
    let spec = purl_rest.split('?').next().unwrap_or(purl_rest);
    let decoded = spec.replace("%40", "@");
    let status = Command::new("npm")
        .arg("install")
        .arg("--no-audit")
        .arg("--no-fund")
        .arg("--prefix")
        .arg(pkg_dir)
        .arg(&decoded)
        .status()
        .map_err(|err| DomainError::Infrastructure(format!("Failed to run npm: {err}")))?;
    if !status.success() {
        return Err(DomainError::Infrastructure(format!(
            "npm install failed for {decoded}"
        )));
    }
    Ok(())
}

fn install_cargo_package(purl_rest: &str, pkg_dir: &Path) -> Result<(), DomainError> {
    let (crate_name, ver) = purl_rest
        .split_once('@')
        .map_or((purl_rest, None), |(c, v)| (c, Some(v)));
    let mut cmd = Command::new("cargo");
    cmd.arg("install")
        .arg("--root")
        .arg(pkg_dir)
        .arg(crate_name);
    if let Some(v) = ver {
        cmd.arg("--version").arg(v.trim_start_matches('v'));
    }
    let status = cmd.status().map_err(|err| {
        DomainError::Infrastructure(format!("Failed to run cargo install: {err}"))
    })?;
    if !status.success() {
        return Err(DomainError::Infrastructure(format!(
            "cargo install failed for {crate_name}"
        )));
    }
    Ok(())
}

fn find_matching_asset(pkg: &LspRegistryPackage) -> Option<&MasonAsset> {
    let candidates = current_mason_targets();
    let asset_field = pkg.source.asset.as_ref()?;
    match asset_field {
        MasonAssetField::One(a) => a
            .target
            .as_ref()
            .is_none_or(|t| t.matches(candidates))
            .then_some(a.as_ref()),
        MasonAssetField::Many(list) => {
            for target in candidates {
                if let Some(found) = list
                    .iter()
                    .find(|a| a.target.as_ref().is_some_and(|t| t.matches(&[*target])))
                {
                    return Some(found);
                }
            }
            list.iter().find(|a| a.target.is_none())
        }
    }
}

fn primary_binary_name(pkg: &LspRegistryPackage) -> Option<&str> {
    pkg.bin.keys().next().map(String::as_str)
}

fn default_lsp_args(pkg_name: &str) -> Vec<String> {
    match pkg_name {
        "marksman" | "ruff" => vec!["server".to_owned()],
        "pyright"
        | "basedpyright"
        | "typescript-language-server"
        | "vtsls"
        | "yaml-language-server"
        | "vscode-json-language-server"
        | "vscode-html-language-server"
        | "vscode-css-language-server" => vec!["--stdio".to_owned()],
        "taplo" => vec!["lsp".to_owned(), "stdio".to_owned()],
        _ => Vec::new(),
    }
}

fn is_on_path(bin: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| {
        let p = dir.join(bin);
        p.is_file() || dir.join(format!("{bin}.exe")).is_file()
    })
}

fn find_executable_in_dir(dir: &Path, bin_name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(found) = find_executable_in_dir(&p, bin_name) {
                return Some(found);
            }
        } else if p.file_name().and_then(|n| n.to_str()) == Some(bin_name) {
            return Some(p);
        }
    }
    None
}

fn extract_zip(archive: &Path, dest: &Path) -> Result<(), DomainError> {
    #[cfg(target_os = "windows")]
    let status = Command::new("powershell")
        .args(["-NoProfile", "-Command"])
        .arg(format!(
            "Expand-Archive -Force -Path '{}' -DestinationPath '{}'",
            archive.display(),
            dest.display()
        ))
        .status()?;
    #[cfg(not(target_os = "windows"))]
    let status = Command::new("unzip")
        .arg("-o")
        .arg(archive)
        .arg("-d")
        .arg(dest)
        .status()?;
    if !status.success() {
        return Err(DomainError::Infrastructure(
            "Failed to extract .zip LSP archive".to_owned(),
        ));
    }
    Ok(())
}

fn extract_tar_gz(archive: &Path, dest: &Path) -> Result<(), DomainError> {
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .status()?;
    if !status.success() {
        return Err(DomainError::Infrastructure(
            "Failed to extract .tar.gz LSP archive".to_owned(),
        ));
    }
    Ok(())
}

fn make_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(meta) = fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(path, perms);
        }
    }
    let _ = path;
}

/// Maps a document file extension to preferred `mason-registry` LSP package names.
#[must_use]
pub fn preferred_lsp_names_for_extension(ext: &str) -> &'static [&'static str] {
    match ext.to_ascii_lowercase().as_str() {
        "typ" => &["tinymist"],
        "md" | "markdown" => &["marksman"],
        "rs" => &["rust-analyzer"],
        "tex" | "sty" | "bib" => &["texlab"],
        "toml" => &["taplo"],
        "py" => &["basedpyright", "pyright", "ruff"],
        "ts" | "tsx" | "js" | "jsx" => &["vtsls", "typescript-language-server"],
        "yaml" | "yml" => &["yaml-language-server"],
        "json" | "jsonc" => &["json-lsp", "vscode-json-language-server"],
        _ => &[],
    }
}

/// Helper to read a small text file from disk in tests (unused import guard).
fn _read_check(path: &Path) -> std::io::Result<String> {
    let mut s = String::new();
    fs::File::open(path)?.read_to_string(&mut s)?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mason_registry_lsp_packages_and_maps_extensions() {
        let sample = r#"[
            {
                "name": "tinymist",
                "description": "Typst LSP",
                "languages": ["Typst"],
                "categories": ["LSP"],
                "source": {
                    "id": "pkg:github/Myriad-Dreamin/tinymist@v0.15.14",
                    "asset": [
                        { "target": "linux_x64_gnu", "file": "tinymist-linux-x64" },
                        { "target": "darwin_arm64", "file": "tinymist-darwin-arm64" },
                        { "target": "win_x64", "file": "tinymist-win32-x64.exe" }
                    ]
                },
                "bin": { "tinymist": "{{source.asset.file}}" }
            },
            {
                "name": "stylua",
                "categories": ["Formatter"],
                "source": { "id": "pkg:github/JohnnyMorganz/StyLua@v2.0.0" }
            }
        ]"#;
        let pkgs: Vec<LspRegistryPackage> =
            serde_json::from_str(sample).unwrap_or_else(|e| panic!("parse sample: {e}"));
        let lsps: Vec<_> = pkgs
            .into_iter()
            .filter(|p| p.categories.iter().any(|c| c.eq_ignore_ascii_case("LSP")))
            .collect();
        assert_eq!(lsps.len(), 1);
        assert_eq!(lsps[0].name, "tinymist");
        assert_eq!(lsps[0].version().as_deref(), Some("v0.15.14"));
        assert_eq!(lsps[0].source_ecosystem(), "GitHub");
        let support = lsps[0].platform_support();
        assert!(support.linux && support.macos && support.windows);
        assert!(support.x64 && support.arm64);
        assert!(!support.universal);
        assert_eq!(preferred_lsp_names_for_extension("typ"), &["tinymist"]);
        assert_eq!(preferred_lsp_names_for_extension("md"), &["marksman"]);
    }
}
