use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;

use folio_kernel::DomainError;

use super::cache::lsp_install_root;
use super::models::{
    LspCompatibility, LspRegistryPackage, LspResolvedCommand, MasonAsset, MasonAssetField,
    MasonAssetFile, current_mason_targets,
};

#[must_use]
/// Lists all LSP package names currently installed in Folio's managed dir or on `PATH`.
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
        let dest = pkg_dir.join(bin_name);
        fs::write(&gz_path, &bytes)?;
        decompress_gz(&gz_path, &dest)?;
        make_executable(&dest);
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

fn decompress_gz(gz_path: &Path, dest: &Path) -> Result<(), DomainError> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let src = gz_path.to_string_lossy().replace('\'', "''");
        let dst = dest.to_string_lossy().replace('\'', "''");
        let script = format!(
            "$in = [System.IO.File]::OpenRead('{src}'); \
             $gz = New-Object System.IO.Compression.GzipStream($in, [System.IO.Compression.CompressionMode]::Decompress); \
             $out = [System.IO.File]::Create('{dst}'); \
             $gz.CopyTo($out); $out.Close(); $gz.Close(); $in.Close()"
        );
        let status = Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(DomainError::from)?;
        let _ = fs::remove_file(gz_path);
        if !status.success() {
            return Err(DomainError::Infrastructure(
                "Failed to decompress .gz asset".to_owned(),
            ));
        }
        return Ok(());
    }
    #[cfg(not(windows))]
    {
        let status = Command::new("gzip")
            .arg("-df")
            .arg(gz_path)
            .status()
            .map_err(DomainError::from)?;
        if !status.success() {
            return Err(DomainError::Infrastructure(
                "Failed to decompress .gz asset".to_owned(),
            ));
        }
        let decompressed = gz_path.with_extension("");
        if decompressed != dest && decompressed.exists() {
            let _ = fs::rename(&decompressed, dest);
        }
        Ok(())
    }
}

fn install_npm_package(purl_rest: &str, pkg_dir: &Path) -> Result<(), DomainError> {
    let spec = purl_rest.split('?').next().unwrap_or(purl_rest);
    let decoded = spec.replace("%40", "@");
    let npm_bin = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let mut cmd = Command::new(npm_bin);
    cmd.arg("install")
        .arg("--no-audit")
        .arg("--no-fund")
        .arg("--prefix")
        .arg(pkg_dir)
        .arg(&decoded);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let status = cmd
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
    crate::hide_windows_console(&mut cmd);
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

pub(super) fn find_matching_asset(pkg: &LspRegistryPackage) -> Option<&MasonAsset> {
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

pub(super) fn default_lsp_args(pkg_name: &str) -> Vec<String> {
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

pub(super) fn is_on_path(bin: &str) -> bool {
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
    let status = {
        let mut cmd = Command::new("tar");
        cmd.arg("-xf").arg(archive).arg("-C").arg(dest);
        crate::hide_windows_console(&mut cmd);
        cmd.status()?
    };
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
    let mut cmd = Command::new("tar");
    cmd.arg("-xzf").arg(archive).arg("-C").arg(dest);
    crate::hide_windows_console(&mut cmd);
    let status = cmd.status()?;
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
