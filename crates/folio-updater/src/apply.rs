use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use sha2::{Digest as _, Sha256};

use crate::release::{ReleaseAsset, ReleaseInfo, parse_checksums};
use crate::UpdateError;

const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);

/// Outcome returned after applying a downloaded update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateApplyOutcome {
    /// A new version has been installed and relaunched; the caller should quit the current process.
    Relaunching,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn download_verified_asset(
    asset: &ReleaseAsset,
    checksums_url: Option<&str>,
) -> Result<PathBuf, UpdateError> {
    let client = reqwest::blocking::Client::builder()
        .timeout(DOWNLOAD_TIMEOUT)
        .user_agent("Folio-Updater/0.1")
        .build()
        .map_err(|e| UpdateError::Http(e.to_string()))?;

    let bytes = client
        .get(&asset.download_url)
        .send()
        .map_err(|e| UpdateError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| UpdateError::Http(e.to_string()))?
        .bytes()
        .map_err(|e| UpdateError::Http(e.to_string()))?;

    let sums_url = checksums_url.ok_or_else(|| {
        UpdateError::Parse(format!(
            "release is missing SHA256SUMS.txt for {}",
            asset.name
        ))
    })?;
    let sums_text = client
        .get(sums_url)
        .send()
        .map_err(|e| UpdateError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| UpdateError::Http(e.to_string()))?
        .text()
        .map_err(|e| UpdateError::Http(e.to_string()))?;

    let checksums = parse_checksums(&sums_text);
    let expected = checksums.get(&asset.name).ok_or_else(|| {
        UpdateError::Parse(format!(
            "SHA256SUMS.txt does not contain a checksum for {}",
            asset.name
        ))
    })?;
    let actual = sha256_hex(&bytes);
    if actual != *expected {
        return Err(UpdateError::ChecksumMismatch {
            asset_name: asset.name.clone(),
        });
    }

    let update_dir = std::env::temp_dir().join("folio-updates");
    fs::create_dir_all(&update_dir)?;
    let dest = update_dir.join(&asset.name);
    fs::write(&dest, &bytes)?;
    Ok(dest)
}

/// Downloads, verifies, and applies `release` in one click, scheduling an app relaunch.
///
/// # Errors
///
/// Returns [`UpdateError`] if downloading, checksum verification, or OS installation fails.
pub fn download_and_apply_update(release: &ReleaseInfo) -> Result<UpdateApplyOutcome, UpdateError> {
    let downloaded_path =
        download_verified_asset(&release.asset, release.checksums_url.as_deref())?;
    apply_platform_update(&downloaded_path)
}

#[cfg(target_os = "linux")]
fn apply_platform_update(package_path: &Path) -> Result<UpdateApplyOutcome, UpdateError> {
    if package_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext == "deb")
    {
        let status = Command::new("pkexec")
            .args(["apt-get", "install", "-y"])
            .arg(package_path)
            .status()?;
        if !status.success() {
            return Err(UpdateError::Command(format!(
                "pkexec apt-get install exited with {status}"
            )));
        }
        Command::new("/usr/bin/folio-desktop").spawn()?;
        return Ok(UpdateApplyOutcome::Relaunching);
    }

    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| UpdateError::Command("HOME environment variable is unset".into()))?;
    let install_dir = std::env::var_os("FOLIO_INSTALL_DIR")
        .map_or_else(|| home.join(".local/folio.app"), PathBuf::from);
    let parent_dir = install_dir.parent().unwrap_or(&home);
    fs::create_dir_all(parent_dir)?;

    let stage_dir = parent_dir.join(".folio-update-stage");
    if stage_dir.exists() {
        fs::remove_dir_all(&stage_dir)?;
    }
    fs::create_dir_all(&stage_dir)?;

    let status = Command::new("tar")
        .arg("-xzf")
        .arg(package_path)
        .arg("-C")
        .arg(&stage_dir)
        .status()?;
    if !status.success() {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(UpdateError::Command(format!("tar exited with {status}")));
    }

    let extracted = stage_dir.join("folio-app");
    if !extracted.exists() {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(UpdateError::Command(
            "extracted archive is missing folio-app directory".into(),
        ));
    }

    let replace_res = replace_dir_cross_device_safe(&extracted, &install_dir);
    let _ = fs::remove_dir_all(&stage_dir);
    replace_res?;

    let bin = install_dir.join("bin/folio-desktop");
    Command::new(&bin).spawn()?;
    Ok(UpdateApplyOutcome::Relaunching)
}

#[cfg(target_os = "linux")]
fn replace_dir_cross_device_safe(source: &Path, target: &Path) -> std::io::Result<()> {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let backup = parent.join(".folio-update-backup");
    if backup.exists() {
        fs::remove_dir_all(&backup)?;
    }

    let had_target = target.exists();
    if had_target && fs::rename(target, &backup).is_err() {
        copy_dir_all(target, &backup)?;
        fs::remove_dir_all(target)?;
    }

    let install_res = match fs::rename(source, target) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::CrossesDevices => {
            copy_dir_all(source, target).and_then(|()| fs::remove_dir_all(source))
        }
        Err(err) => Err(err),
    };

    if install_res.is_err() {
        if target.exists() {
            let _ = fs::remove_dir_all(target);
        }
        if had_target && backup.exists() {
            let _ = fs::rename(&backup, target);
        }
        return install_res;
    }

    if backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_symlink() {
            let link_target = fs::read_link(&from)?;
            std::os::unix::fs::symlink(link_target, &to)?;
        } else if file_type.is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn apply_platform_update(dmg_path: &Path) -> Result<UpdateApplyOutcome, UpdateError> {
    let mount_dir = std::env::temp_dir().join("folio-updates/mount");
    if mount_dir.exists() {
        let _ = fs::remove_dir_all(&mount_dir);
    }
    fs::create_dir_all(&mount_dir)?;

    let attach = Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
        .arg(&mount_dir)
        .arg(dmg_path)
        .status()?;
    if !attach.success() {
        return Err(UpdateError::Command(format!(
            "hdiutil attach exited with {attach}"
        )));
    }

    let source_app = mount_dir.join("Folio.app");
    let target_app = PathBuf::from("/Applications/Folio.app");
    let copy_res = Command::new("ditto")
        .arg(&source_app)
        .arg(&target_app)
        .status();

    let copied = match copy_res {
        Ok(s) if s.success() => true,
        _ => {
            let script = format!(
                "do shell script \"rm -rf '{}' && ditto '{}' '{}' && xattr -cr '{}'\" with administrator privileges",
                target_app.display(),
                source_app.display(),
                target_app.display(),
                target_app.display()
            );
            Command::new("osascript")
                .args(["-e", &script])
                .status()?
                .success()
        }
    };

    let _ = Command::new("hdiutil")
        .args(["detach", "-quiet"])
        .arg(&mount_dir)
        .status();

    if !copied {
        return Err(UpdateError::Command("failed to install Folio.app".into()));
    }

    let _ = Command::new("xattr")
        .args(["-cr"])
        .arg(&target_app)
        .status();
    Command::new("open").args(["-n"]).arg(&target_app).spawn()?;
    Ok(UpdateApplyOutcome::Relaunching)
}

#[cfg(target_os = "windows")]
fn apply_platform_update(installer_path: &Path) -> Result<UpdateApplyOutcome, UpdateError> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let exe_path = std::env::current_exe()?;
    let pid = std::process::id();
    let script_dir = std::env::temp_dir().join("folio-updates");
    fs::create_dir_all(&script_dir)?;
    let script_path = script_dir.join("apply_update.ps1");
    let installer_str = installer_path.to_string_lossy().replace('\'', "''");
    let exe_str = exe_path.to_string_lossy().replace('\'', "''");
    let is_msi = installer_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("msi"));
    let install_step = if is_msi {
        format!("Start-Process -FilePath 'msiexec.exe' -ArgumentList '/i','{installer_str}','/qn' -Wait")
    } else {
        format!("Start-Process -FilePath '{installer_str}' -ArgumentList '/S' -Wait")
    };
    let script = format!(
        "Wait-Process -Id {pid} -ErrorAction SilentlyContinue\n\
         {install_step}\n\
         if (Test-Path '{exe_str}') {{ Start-Process -FilePath '{exe_str}' }}\n"
    );
    fs::write(&script_path, script)?;

    Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script_path)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    Ok(UpdateApplyOutcome::Relaunching)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn apply_platform_update(_path: &Path) -> Result<UpdateApplyOutcome, UpdateError> {
    Err(UpdateError::UnsupportedPlatform {
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_hex_matches_known_digest() {
        assert_eq!(
            sha256_hex(b"folio"),
            "4631f244ad4495271986f2ad47fdb560fb8d94727e723e4939fe4e2448bbb156"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn replace_dir_cross_device_safe_replaces_existing_and_cleans_backup() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!(
            "folio-updater-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let source = root.join("stage/folio-app");
        let target = root.join("folio.app");
        fs::create_dir_all(source.join("bin"))?;
        fs::write(source.join("bin/folio-desktop"), b"new")?;
        fs::create_dir_all(target.join("bin"))?;
        fs::write(target.join("bin/folio-desktop"), b"old")?;

        replace_dir_cross_device_safe(&source, &target)?;

        assert_eq!(fs::read(target.join("bin/folio-desktop"))?, b"new");
        assert!(!root.join(".folio-update-backup").exists());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
