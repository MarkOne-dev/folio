//! Toolchain archive downloading, extraction, PATH probing, and version management.

use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use folio_kernel::DomainError;

use super::{
    EngineInstallProgress, EngineInstallStage, EngineToolchainManifest,
    EngineToolchainSource, GhAsset, ResolvedEngineToolchain,
};

/// Returns the root directory for Folio-managed toolchains (`~/.folio/toolchains`).
#[must_use]
pub fn toolchains_root() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".folio")
        .join("toolchains")
}


/// Returns candidate target substrings for the current host OS and CPU architecture.
#[must_use]
pub const fn host_asset_patterns(engine_id: &str) -> &'static [&'static str] {
    if matches!(
        engine_id.as_bytes(),
        b"pandoc" | b"quarto" | b"hugo" | b"d2" | b"vale" | b"glow" | b"slides" | b"pandoc-crossref"
    ) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        return &["linux-amd64", "linux_amd64", "linux-64bit", "Linux_x86_64", "linux-x86_64"];
        #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
        return &["linux-arm64", "linux_arm64", "Linux_arm64"];
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        return &[
            "arm64-macOS",
            "macos-arm64",
            "darwin_arm64",
            "darwin-arm64",
            "Darwin_arm64",
            "macOS-universal",
            "darwin-universal",
            "macOS",
        ];
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        return &[
            "x86_64-macOS",
            "macos-amd64",
            "darwin_amd64",
            "darwin-amd64",
            "Darwin_x86_64",
            "macOS-universal",
            "darwin-universal",
            "macOS",
        ];
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        return &[
            "windows-x86_64",
            "win-amd64",
            "windows-amd64",
            "windows_amd64",
            "Windows_x86_64",
            "windows-64bit",
        ];
        #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
        return &[
            "windows-arm64",
            "win-arm64",
            "windows_arm64",
            "Windows_arm64",
            "windows-x86_64",
            "windows-amd64",
        ];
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

pub(super) fn select_host_asset<'a>(engine_id: &str, assets: &'a [GhAsset]) -> Option<&'a GhAsset> {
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
    install_engine_toolchain_with_progress(engine_id, version, download_url, asset_name, |_| {})
}

/// Installs an engine release while reporting streaming download and extraction progress.
///
/// # Errors
fn download_engine_archive_with_progress(
    engine_id: &str,
    version: &str,
    download_url: &str,
    archive_path: &Path,
    on_progress: &mut impl FnMut(EngineInstallProgress),
) -> Result<Option<u64>, DomainError> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("Folio-IDE/1.0")
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|err| DomainError::Infrastructure(format!("HTTP client error: {err}")))?;

    let mut resp = client.get(download_url).send().map_err(|err| {
        DomainError::Infrastructure(format!("Failed to download {engine_id} {version}: {err}"))
    })?;
    if !resp.status().is_success() {
        return Err(DomainError::Infrastructure(format!(
            "Download failed with HTTP {}",
            resp.status()
        )));
    }
    let total_bytes = resp.content_length();
    on_progress(EngineInstallProgress {
        stage: EngineInstallStage::Downloading,
        downloaded_bytes: 0,
        total_bytes,
    });

    let mut f = fs::File::create(archive_path)
        .map_err(|err| DomainError::Infrastructure(format!("Failed to write archive: {err}")))?;
    let mut buf = vec![0u8; 32 * 1024];
    let mut downloaded_bytes = 0u64;
    loop {
        let n = resp.read(&mut buf).map_err(|err| {
            DomainError::Infrastructure(format!("Failed to read archive bytes: {err}"))
        })?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|err| {
            DomainError::Infrastructure(format!("Failed to write archive bytes: {err}"))
        })?;
        downloaded_bytes = downloaded_bytes.saturating_add(n as u64);
        on_progress(EngineInstallProgress {
            stage: EngineInstallStage::Downloading,
            downloaded_bytes,
            total_bytes,
        });
    }
    Ok(total_bytes)
}

/// Downloads and extracts an engine toolchain while streaming [`EngineInstallProgress`] updates.
///
/// # Errors
///
/// Returns [`DomainError`] if downloading, extracting, or locating the binary fails.
pub fn install_engine_toolchain_with_progress(
    engine_id: &str,
    version: &str,
    download_url: &str,
    asset_name: &str,
    mut on_progress: impl FnMut(EngineInstallProgress),
) -> Result<EngineToolchainManifest, DomainError> {
    let binary_stem = super::catalog::binary_name_for_engine(engine_id).unwrap_or(engine_id);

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

    let archive_path = install_dir.join(asset_name);
    let total_bytes = download_engine_archive_with_progress(
        engine_id,
        clean_ver,
        download_url,
        &archive_path,
        &mut on_progress,
    )?;

    on_progress(EngineInstallProgress {
        stage: EngineInstallStage::Extracting,
        downloaded_bytes: total_bytes.unwrap_or(0),
        total_bytes,
    });
    extract_archive(&archive_path, &install_dir)?;
    let _ = fs::remove_file(&archive_path);

    on_progress(EngineInstallProgress {
        stage: EngineInstallStage::Verifying,
        downloaded_bytes: total_bytes.unwrap_or(0),
        total_bytes,
    });

    let bin_file_name = if cfg!(windows) {
        format!("{binary_stem}.exe")
    } else {
        binary_stem.to_owned()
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

type InstalledVersionsCache =
    std::collections::HashMap<String, (std::time::Instant, Vec<EngineToolchainManifest>)>;

fn installed_versions_cache() -> &'static std::sync::Mutex<InstalledVersionsCache> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<InstalledVersionsCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Clears the cached installed versions for `engine_id` after an install or uninstall.
pub fn invalidate_installed_engine_cache(engine_id: &str) {
    if let Ok(mut guard) = installed_versions_cache().lock() {
        guard.remove(engine_id);
    }
}

/// Lists all Folio-managed versions installed for `engine_id`.
#[must_use]
pub fn list_installed_engine_versions(engine_id: &str) -> Vec<EngineToolchainManifest> {
    use std::time::{Duration, Instant};

    let cache = installed_versions_cache();
    if let Ok(guard) = cache.lock()
        && let Some((ts, cached)) = guard.get(engine_id)
        && ts.elapsed() < Duration::from_secs(2)
    {
        return cached.clone();
    }

    let dir = toolchains_root().join(engine_id);
    let out = if let Ok(entries) = fs::read_dir(&dir) {
        let mut items = Vec::new();
        for entry in entries.flatten() {
            let manifest_path = entry.path().join("toolchain.json");
            let Ok(raw) = fs::read_to_string(&manifest_path) else {
                continue;
            };
            if let Ok(manifest) = serde_json::from_str::<EngineToolchainManifest>(&raw)
                && manifest.binary_path.is_file()
            {
                items.push(manifest);
            }
        }
        items.sort_by_key(|a| std::cmp::Reverse(a.installed_at_epoch));
        items
    } else {
        Vec::new()
    };

    if let Ok(mut guard) = cache.lock() {
        guard.insert(engine_id.to_owned(), (Instant::now(), out.clone()));
    }
    out
}

type SystemProbeCache =
    std::collections::HashMap<String, (std::time::Instant, Option<(PathBuf, String)>)>;

fn system_probe_cache() -> &'static std::sync::Mutex<SystemProbeCache> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<SystemProbeCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Clears cached `PATH` engine probes so newly installed system binaries are detected immediately.
pub fn invalidate_system_engine_cache() {
    if let Ok(mut guard) = system_probe_cache().lock() {
        guard.clear();
    }
}

/// Probes `PATH` for a system-installed engine binary and reads `--version`.
#[must_use]
pub fn probe_system_engine(binary_name: &str) -> Option<(PathBuf, String)> {
    use std::time::{Duration, Instant};

    let cache = system_probe_cache();
    if let Ok(guard) = cache.lock()
        && let Some((ts, cached)) = guard.get(binary_name)
        && ts.elapsed() < Duration::from_secs(10)
    {
        return cached.clone();
    }

    let finder = if cfg!(windows) { "where" } else { "which" };
    let mut cmd = Command::new(finder);
    cmd.arg(binary_name);
    crate::hide_windows_console(&mut cmd);
    let probed = cmd
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| {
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
        });

    if let Ok(mut guard) = cache.lock() {
        guard.insert(binary_name.to_owned(), (Instant::now(), probed.clone()));
    }
    probed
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

    let binary_name = super::catalog::builtin_binary_name(engine_id)?;
    let (path, version) = probe_system_engine(binary_name)?;
    Some(ResolvedEngineToolchain {
        engine_id: engine_id.to_owned(),
        version,
        binary_path: path,
        source: EngineToolchainSource::SystemPath,
    })
}

fn read_binary_version(binary: &Path) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    type VerCache = HashMap<PathBuf, (Instant, Option<String>)>;
    static CACHE: OnceLock<Mutex<VerCache>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some((ts, cached)) = guard.get(binary)
        && ts.elapsed() < Duration::from_secs(10)
    {
        return cached.clone();
    }

    let mut cmd = Command::new(binary);
    cmd.arg("--version");
    crate::hide_windows_console(&mut cmd);
    let ver = cmd
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| {
            let line = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()?
                .trim()
                .to_owned();
            (!line.is_empty()).then_some(line)
        });

    if let Ok(mut guard) = cache.lock() {
        guard.insert(binary.to_path_buf(), (Instant::now(), ver.clone()));
    }
    ver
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
        let status = {
            let mut cmd = Command::new("tar");
            cmd.arg("-xf").arg(archive).arg("-C").arg(dest);
            crate::hide_windows_console(&mut cmd);
            cmd.status()
        };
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

    let mut cmd = Command::new("tar");
    cmd.arg("-xf").arg(archive).arg("-C").arg(dest);
    crate::hide_windows_console(&mut cmd);
    let status = cmd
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

