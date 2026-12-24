//! Host OS/distribution detection and native package-manager install recipes for engines.

#[cfg(target_os = "linux")]
use std::fs;
use std::process::Command;

/// Native system package-manager install and uninstall recipes for the current host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemPackageManagerInfo {
    /// Package manager command name (`"pacman"`, `"apt"`, `"dnf"`, `"brew"`, `"winget"`, `"scoop"`).
    pub manager: &'static str,
    /// Human-readable OS / distribution label (e.g. `"Arch Linux"`, `"macOS Homebrew"`).
    pub os_label: &'static str,
    /// Ready-to-run shell command to install the engine system-wide.
    pub install_command: String,
    /// Ready-to-run shell command to uninstall the engine system-wide.
    pub uninstall_command: String,
}

/// Detects the primary native package manager for the current OS / Linux distribution.
#[must_use]
pub fn detect_host_package_manager() -> Option<(&'static str, &'static str)> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(os_release) = fs::read_to_string("/etc/os-release") {
            let lower = os_release.to_ascii_lowercase();
            if lower.contains("id=arch")
                || lower.contains("id_like=arch")
                || lower.contains("manjaro")
                || lower.contains("endeavouros")
                || lower.contains("cachyos")
                || lower.contains("garuda")
            {
                return Some(("pacman", "Arch Linux"));
            }
            if lower.contains("id=fedora") || lower.contains("id_like=\"rhel") {
                return Some(("dnf", "Fedora / RHEL"));
            }
            if lower.contains("id=ubuntu")
                || lower.contains("id=debian")
                || lower.contains("id_like=debian")
                || lower.contains("id_like=\"ubuntu")
            {
                return Some(("apt", "Debian / Ubuntu"));
            }
            if lower.contains("opensuse") || lower.contains("suse") {
                return Some(("zypper", "openSUSE"));
            }
            if lower.contains("id=alpine") {
                return Some(("apk", "Alpine Linux"));
            }
        }
        for (bin, label) in [
            ("pacman", "Arch Linux"),
            ("dnf", "Fedora / RHEL"),
            ("apt-get", "Debian / Ubuntu"),
            ("brew", "Linuxbrew"),
        ] {
            if tool_on_path(bin) {
                let mgr = if bin == "apt-get" { "apt" } else { bin };
                return Some((mgr, label));
            }
        }
        None
    }

    #[cfg(target_os = "macos")]
    {
        if tool_on_path("brew") {
            Some(("brew", "macOS Homebrew"))
        } else {
            None
        }
    }

    #[cfg(target_os = "windows")]
    {
        if tool_on_path("winget") {
            Some(("winget", "Windows winget"))
        } else if tool_on_path("scoop") {
            Some(("scoop", "Windows Scoop"))
        } else {
            None
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

/// Returns the native system package-manager install and uninstall commands for `engine_id` on this host, if known.
#[must_use]
pub fn system_install_command(engine_id: &str) -> Option<SystemPackageManagerInfo> {
    let (manager, os_label) = detect_host_package_manager()?;
    let install_command = command_for_manager(manager, engine_id)?;
    let uninstall_command = uninstall_command_for_manager(manager, engine_id)?;
    Some(SystemPackageManagerInfo {
        manager,
        os_label,
        install_command,
        uninstall_command,
    })
}

fn package_for_manager<'a>(manager: &str, engine_id: &'a str) -> Option<&'a str> {
    match manager {
        "pacman" => match engine_id {
            "typst" | "tectonic" | "pandoc" | "mdbook" | "zola" | "hugo" | "d2" | "vale"
            | "lychee" | "glow" | "slides" | "presenterm" | "typstyle" | "pandoc-crossref" => {
                Some(engine_id)
            }
            _ => None,
        },
        "apt" => match engine_id {
            "pandoc" | "hugo" | "pandoc-crossref" => Some(engine_id),
            _ => None,
        },
        "dnf" => match engine_id {
            "typst" | "pandoc" | "hugo" | "zola" | "pandoc-crossref" => Some(engine_id),
            _ => None,
        },
        "zypper" => match engine_id {
            "typst" | "pandoc" | "hugo" | "zola" => Some(engine_id),
            _ => None,
        },
        "apk" => match engine_id {
            "typst" | "pandoc" | "hugo" | "zola" | "mdbook" => Some(engine_id),
            _ => None,
        },
        "brew" => match engine_id {
            "typst" | "tectonic" | "pandoc" | "quarto" | "mdbook" | "zola" | "hugo" | "d2"
            | "vale" | "lychee" | "glow" | "slides" | "presenterm" | "typstyle"
            | "pandoc-crossref" => Some(engine_id),
            _ => None,
        },
        "winget" => match engine_id {
            "typst" => Some("Typst.Typst"),
            "tectonic" => Some("Tectonic.Tectonic"),
            "pandoc" => Some("JohnMacFarlane.Pandoc"),
            "quarto" => Some("Posit.Quarto"),
            "hugo" => Some("Hugo.Hugo.Extended"),
            "zola" => Some("getzola.zola"),
            "glow" => Some("charmbracelet.glow"),
            "d2" => Some("Terrastruct.D2"),
            _ => None,
        },
        "scoop" => match engine_id {
            "typst" | "tectonic" | "pandoc" | "quarto" | "mdbook" | "zola" | "hugo" | "d2"
            | "vale" | "lychee" | "glow" | "slides" | "typstyle" => Some(engine_id),
            _ => None,
        },
        _ => None,
    }
}

/// Builds the install command for a specific `(manager, engine_id)` pair.
#[must_use]
pub fn command_for_manager(manager: &str, engine_id: &str) -> Option<String> {
    let pkg = package_for_manager(manager, engine_id)?;
    match manager {
        "pacman" => Some(format!("sudo pacman -S {pkg}")),
        "apt" => Some(format!("sudo apt update && sudo apt install -y {pkg}")),
        "dnf" => Some(format!("sudo dnf install -y {pkg}")),
        "zypper" => Some(format!("sudo zypper install -y {pkg}")),
        "apk" => Some(format!("sudo apk add {pkg}")),
        "brew" if engine_id == "quarto" => Some("brew install --cask quarto".to_owned()),
        "brew" => Some(format!("brew install {pkg}")),
        "winget" => Some(format!("winget install {pkg}")),
        "scoop" => Some(format!("scoop install {pkg}")),
        _ => None,
    }
}

/// Builds the uninstall command for a specific `(manager, engine_id)` pair.
#[must_use]
pub fn uninstall_command_for_manager(manager: &str, engine_id: &str) -> Option<String> {
    let pkg = package_for_manager(manager, engine_id)?;
    match manager {
        "pacman" => Some(format!("sudo pacman -R {pkg}")),
        "apt" => Some(format!("sudo apt remove -y {pkg}")),
        "dnf" => Some(format!("sudo dnf remove -y {pkg}")),
        "zypper" => Some(format!("sudo zypper remove -y {pkg}")),
        "apk" => Some(format!("sudo apk del {pkg}")),
        "brew" if engine_id == "quarto" => Some("brew uninstall --cask quarto".to_owned()),
        "brew" => Some(format!("brew uninstall {pkg}")),
        "winget" => Some(format!("winget uninstall {pkg}")),
        "scoop" => Some(format!("scoop uninstall {pkg}")),
        _ => None,
    }
}

fn tool_on_path(bin: &str) -> bool {
    let finder = if cfg!(windows) { "where" } else { "which" };
    let mut cmd = Command::new(finder);
    cmd.arg(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.output().is_ok_and(|o| o.status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_native_package_manager_commands_across_platforms() {
        assert_eq!(
            command_for_manager("pacman", "typst").as_deref(),
            Some("sudo pacman -S typst")
        );
        assert_eq!(
            command_for_manager("brew", "quarto").as_deref(),
            Some("brew install --cask quarto")
        );
        assert_eq!(
            command_for_manager("winget", "pandoc").as_deref(),
            Some("winget install JohnMacFarlane.Pandoc")
        );
        assert_eq!(command_for_manager("apt", "quarto"), None);
        assert_eq!(
            uninstall_command_for_manager("pacman", "typst").as_deref(),
            Some("sudo pacman -R typst")
        );
        assert_eq!(
            uninstall_command_for_manager("brew", "quarto").as_deref(),
            Some("brew uninstall --cask quarto")
        );
        assert_eq!(uninstall_command_for_manager("apt", "quarto"), None);
    }
}
