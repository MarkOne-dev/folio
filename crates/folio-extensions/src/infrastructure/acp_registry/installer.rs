use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use folio_kernel::DomainError;

use super::models::{
    ACP_REGISTRY_URL, AcpCompatibility, AcpRegistryAgent, AcpRegistryManifest, AcpResolvedCommand,
};

/// Returns Folio's local ACP registry directory (`~/.local/share/folio/acp-registry`).
#[must_use]
pub fn folio_acp_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("folio")
        .join("acp-registry")
}

/// Returns Zed's ACP registry directory if present (`~/.local/share/zed/external_agents/registry`).
#[must_use]
pub fn zed_acp_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("zed")
        .join("external_agents")
        .join("registry")
}

/// Returns a locally cached SVG icon path for an ACP registry agent if available.
#[must_use]
pub fn acp_agent_icon_file(agent_id: &str) -> Option<PathBuf> {
    let file_name = format!("{agent_id}.svg");
    let folio_icon = folio_acp_root().join("icons").join(&file_name);
    if folio_icon.is_file() {
        return Some(folio_icon);
    }
    let zed_icon = zed_acp_root().join("icons").join(&file_name);
    if zed_icon.is_file() {
        return Some(zed_icon);
    }
    None
}

/// Downloads missing SVG icons for ACP registry agents into Folio's local cache in parallel.
pub fn cache_acp_registry_icons(agents: &[AcpRegistryAgent]) {
    let icons_dir = folio_acp_root().join("icons");
    if std::fs::create_dir_all(&icons_dir).is_err() {
        return;
    }
    let Ok(client) = crate::infrastructure::shared_http_client() else {
        return;
    };
    let pending: Vec<(&str, &str)> = agents
        .iter()
        .filter(|agent| acp_agent_icon_file(&agent.id).is_none())
        .filter_map(|agent| {
            agent
                .icon
                .as_deref()
                .filter(|u| u.starts_with("https://"))
                .map(|url| (agent.id.as_str(), url))
        })
        .collect();
    if pending.is_empty() {
        return;
    }
    std::thread::scope(|scope| {
        for (agent_id, url) in pending {
            let icons_dir = &icons_dir;
            scope.spawn(move || {
                if let Ok(resp) = client.get(url).send()
                    && resp.status().is_success()
                    && let Ok(bytes) = resp.bytes()
                {
                    let _ = std::fs::write(icons_dir.join(format!("{agent_id}.svg")), &bytes);
                }
            });
        }
    });
}

/// Returns the current platform's ACP target key (e.g. `linux-x86_64`).
#[must_use]
pub const fn current_target_key() -> &'static str {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "linux-x86_64"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "linux-aarch64"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "darwin-x86_64"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "darwin-aarch64"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "windows-x86_64"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "windows-aarch64"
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
        "linux-x86_64"
    }
}

/// Fetches the official ACP Registry manifest, caching locally and falling back to cached copies.
///
/// # Errors
///
/// Returns [`DomainError`] if both network fetch and local cached manifests fail.
pub fn fetch_acp_registry() -> Result<AcpRegistryManifest, DomainError> {
    let cache_path = folio_acp_root().join("registry.json");

    if let Ok(body) = crate::infrastructure::fetch_text_with_etag(ACP_REGISTRY_URL, &cache_path)
        && let Ok(manifest) = serde_json::from_str::<AcpRegistryManifest>(&body)
    {
        return Ok(manifest);
    }

    if let Ok(raw) = fs::read_to_string(&cache_path)
        && let Ok(manifest) = serde_json::from_str::<AcpRegistryManifest>(&raw)
    {
        return Ok(manifest);
    }

    let zed_cache = zed_acp_root().join("registry.json");
    if let Ok(raw) = fs::read_to_string(zed_cache)
        && let Ok(manifest) = serde_json::from_str::<AcpRegistryManifest>(&raw)
    {
        return Ok(manifest);
    }

    Err(DomainError::Infrastructure(
        "Unable to load ACP Registry (network unreachable and no local cache).".to_owned(),
    ))
}

/// Returns the installed version string for `agent` if present in Folio or Zed's ACP cache.
#[must_use]
pub fn installed_acp_version(agent: &AcpRegistryAgent) -> Option<String> {
    let target = current_target_key();
    if let Some(bin) = agent.distribution.binary.get(target) {
        let rel_cmd = bin.cmd.trim_start_matches("./");
        let folio_agent_dir = folio_acp_root().join(&agent.id);
        if folio_agent_dir.join(&agent.version).join(rel_cmd).is_file() {
            return Some(agent.version.clone());
        }
        if let Some((ver, _)) = find_any_version_binary(&folio_agent_dir, rel_cmd) {
            return Some(ver);
        }
        if let Some((ver, _)) = find_any_version_binary(&zed_acp_root().join(&agent.id), rel_cmd) {
            return Some(ver);
        }
    }

    let marker = folio_acp_root().join(&agent.id).join(".installed");
    if marker.is_file()
        && (agent.distribution.npx.is_some() || agent.distribution.uvx.is_some())
    {
        let ver = fs::read_to_string(&marker).ok()?.trim().to_owned();
        return Some(if ver.is_empty() {
            agent.version.clone()
        } else {
            ver
        });
    }

    None
}

fn find_any_version_binary(agent_dir: &Path, rel_cmd: &str) -> Option<(String, PathBuf)> {
    let entries = fs::read_dir(agent_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let candidate = path.join(rel_cmd);
            if candidate.is_file()
                && let Some(ver) = path.file_name().and_then(|s| s.to_str())
            {
                return Some((ver.to_owned(), candidate));
            }
        }
    }
    None
}

/// Resolves an already-installed command for `agent` (checking Folio's cache and Zed's cache).
#[must_use]
pub fn resolve_installed_acp_command(agent: &AcpRegistryAgent) -> Option<AcpResolvedCommand> {
    let target = current_target_key();
    if let Some(bin) = agent.distribution.binary.get(target) {
        let rel_cmd = bin.cmd.trim_start_matches("./");
        let folio_agent_dir = folio_acp_root().join(&agent.id);
        let exact_bin = folio_agent_dir.join(&agent.version).join(rel_cmd);
        if exact_bin.is_file() {
            return Some(AcpResolvedCommand {
                program: exact_bin,
                args: bin.args.clone(),
                env: BTreeMap::new(),
            });
        }
        if let Some((_, candidate)) = find_any_version_binary(&folio_agent_dir, rel_cmd) {
            return Some(AcpResolvedCommand {
                program: candidate,
                args: bin.args.clone(),
                env: BTreeMap::new(),
            });
        }
        if let Some((_, candidate)) =
            find_any_version_binary(&zed_acp_root().join(&agent.id), rel_cmd)
        {
            return Some(AcpResolvedCommand {
                program: candidate,
                args: bin.args.clone(),
                env: BTreeMap::new(),
            });
        }
    }

    let marker = folio_acp_root().join(&agent.id).join(".installed");
    if marker.is_file() {
        if let Some(npx) = &agent.distribution.npx {
            let mut args = vec!["-y".to_owned(), npx.package.clone()];
            args.extend(npx.args.clone());
            return Some(AcpResolvedCommand {
                program: PathBuf::from("npx"),
                args,
                env: npx.env.clone(),
            });
        }
        if let Some(uvx) = &agent.distribution.uvx {
            let mut args = vec![uvx.package.clone()];
            args.extend(uvx.args.clone());
            return Some(AcpResolvedCommand {
                program: PathBuf::from("uvx"),
                args,
                env: uvx.env.clone(),
            });
        }
    }

    None
}

/// Installs or updates an agent from the ACP Registry into `~/.local/share/folio/acp-registry/<id>`.
///
/// # Errors
///
/// Returns [`DomainError`] on unsupported target, download failure, or extraction error.
pub fn install_acp_agent(agent: &AcpRegistryAgent) -> Result<AcpResolvedCommand, DomainError> {
    if installed_acp_version(agent).as_deref() == Some(agent.version.as_str())
        && let Some(existing) = resolve_installed_acp_command(agent)
    {
        return Ok(existing);
    }
    match agent.check_compatibility() {
        AcpCompatibility::Supported => {}
        AcpCompatibility::UnsupportedPlatform { reason } => {
            return Err(DomainError::Validation(format!(
                "{} is not compatible with this system: {reason}",
                agent.name
            )));
        }
        AcpCompatibility::MissingTool { tool } => {
            return Err(DomainError::Validation(format!(
                "{} requires `{tool}` on PATH to run",
                agent.name
            )));
        }
    }

    let target = current_target_key();
    if let Some(bin) = agent.distribution.binary.get(target) {
        let dest_dir = folio_acp_root().join(&agent.id).join(&agent.version);
        fs::create_dir_all(&dest_dir)?;

        let client = reqwest::blocking::Client::builder()
            .user_agent("Folio/0.1")
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .map_err(|err| DomainError::Infrastructure(err.to_string()))?;
        let resp = client
            .get(&bin.archive)
            .send()
            .map_err(|err| DomainError::Infrastructure(format!("Download failed: {err}")))?;
        if !resp.status().is_success() {
            return Err(DomainError::Infrastructure(format!(
                "Download failed with HTTP {}",
                resp.status()
            )));
        }
        let bytes = resp
            .bytes()
            .map_err(|err| DomainError::Infrastructure(format!("Read archive failed: {err}")))?;

        let rel_cmd = bin.cmd.trim_start_matches("./");
        let cmd_path = dest_dir.join(rel_cmd);
        match detect_archive_kind(&bin.archive) {
            AcpArchiveKind::RawBinary => {
                if let Some(parent) = cmd_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&cmd_path, &bytes)?;
            }
            kind => {
                let archive_path = dest_dir.join(kind.temp_filename());
                fs::write(&archive_path, &bytes)?;
                extract_archive(&archive_path, &dest_dir, kind)?;
                let _ = fs::remove_file(&archive_path);
            }
        }
        if !cmd_path.is_file() {
            return Err(DomainError::Validation(format!(
                "Expected executable '{}' not found after extraction",
                cmd_path.display()
            )));
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            if let Ok(meta) = fs::metadata(&cmd_path) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = fs::set_permissions(&cmd_path, perms);
            }
        }

        // Prune older Folio-managed version directories after the new version succeeds.
        let agent_root = folio_acp_root().join(&agent.id);
        if let Ok(entries) = fs::read_dir(&agent_root) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.file_name().and_then(|s| s.to_str()) != Some(&agent.version) {
                    let _ = fs::remove_dir_all(p);
                }
            }
        }

        return Ok(AcpResolvedCommand {
            program: cmd_path,
            args: bin.args.clone(),
            env: BTreeMap::new(),
        });
    }

    if agent.distribution.npx.is_some() || agent.distribution.uvx.is_some() {
        let dir = folio_acp_root().join(&agent.id);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(".installed"), &agent.version)?;
        if let Some(cmd) = resolve_installed_acp_command(agent) {
            return Ok(cmd);
        }
    }

    Err(DomainError::Validation(format!(
        "No compatible ACP distribution found for {} on {target}",
        agent.id
    )))
}

/// Removes a Folio-installed ACP agent directory.
///
/// # Errors
///
/// Returns [`DomainError::Infrastructure`] if removal fails.
pub fn remove_acp_agent(id: &str) -> Result<(), DomainError> {
    let dir = folio_acp_root().join(id);
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AcpArchiveKind {
    Zip,
    TarGz,
    TarBz2,
    TarXz,
    RawBinary,
}

impl AcpArchiveKind {
    const fn temp_filename(self) -> &'static str {
        match self {
            Self::Zip => "archive.zip",
            Self::TarGz => "archive.tar.gz",
            Self::TarBz2 => "archive.tar.bz2",
            Self::TarXz => "archive.tar.xz",
            Self::RawBinary => "binary",
        }
    }
}

pub(super) fn detect_archive_kind(url: &str) -> AcpArchiveKind {
    let clean = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase();
    let ext = Path::new(&clean).extension().and_then(|e| e.to_str());
    if ext.is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        AcpArchiveKind::Zip
    } else if clean.ends_with(".tar.gz") || ext.is_some_and(|e| e.eq_ignore_ascii_case("tgz")) {
        AcpArchiveKind::TarGz
    } else if clean.ends_with(".tar.bz2") || ext.is_some_and(|e| e.eq_ignore_ascii_case("tbz2")) {
        AcpArchiveKind::TarBz2
    } else if clean.ends_with(".tar.xz") || ext.is_some_and(|e| e.eq_ignore_ascii_case("txz")) {
        AcpArchiveKind::TarXz
    } else {
        AcpArchiveKind::RawBinary
    }
}

fn run_hidden(mut cmd: Command) -> std::io::Result<std::process::ExitStatus> {
    crate::hide_windows_console(&mut cmd);
    cmd.status()
}

fn extract_archive(
    archive_path: &Path,
    dest_dir: &Path,
    kind: AcpArchiveKind,
) -> Result<(), DomainError> {
    let status = match kind {
        AcpArchiveKind::Zip => {
            #[cfg(target_os = "windows")]
            {
                let mut cmd = Command::new("tar");
                cmd.arg("-xf").arg(archive_path).arg("-C").arg(dest_dir);
                run_hidden(cmd)?
            }
            #[cfg(not(target_os = "windows"))]
            {
                let mut unzip = Command::new("unzip");
                unzip.arg("-o").arg(archive_path).arg("-d").arg(dest_dir);
                if let Ok(s) = run_hidden(unzip) {
                    s
                } else {
                    let mut tar = Command::new("tar");
                    tar.arg("-xf").arg(archive_path).arg("-C").arg(dest_dir);
                    run_hidden(tar)?
                }
            }
        }
        AcpArchiveKind::TarGz => {
            let mut cmd = Command::new("tar");
            cmd.arg("-xzf").arg(archive_path).arg("-C").arg(dest_dir);
            run_hidden(cmd)?
        }
        AcpArchiveKind::TarBz2 => {
            let mut cmd = Command::new("tar");
            cmd.arg("-xjf").arg(archive_path).arg("-C").arg(dest_dir);
            run_hidden(cmd)?
        }
        AcpArchiveKind::TarXz => {
            let mut cmd = Command::new("tar");
            cmd.arg("-xJf").arg(archive_path).arg("-C").arg(dest_dir);
            run_hidden(cmd)?
        }
        AcpArchiveKind::RawBinary => return Ok(()),
    };
    if !status.success() {
        return Err(DomainError::Validation(format!(
            "Failed to extract archive {}",
            archive_path.display()
        )));
    }
    Ok(())
}

