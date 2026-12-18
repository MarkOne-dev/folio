//! Host OS/distribution detection and native package-manager install recipes for engines.

use std::fs;
use std::process::Command;

/// Native system package-manager install suggestion for the current host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemPackageManagerInfo {
    /// Package manager command name (`"pacman"`, `"apt"`, `"dnf"`, `"brew"`, `"winget"`, `"scoop"`).
    pub manager: &'static str,
    /// Human-readable OS / distribution label (e.g. `"Arch Linux"`, `"macOS Homebrew"`).
    pub os_label: &'static str,
    /// Ready-to-run shell command to install the engine system-wide.
    pub install_command: String,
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

/// Returns the native system package-manager install command for `engine_id` on this host, if known.
#[must_use]
pub fn system_install_command(engine_id: &str) -> Option<SystemPackageManagerInfo> {
    let (manager, os_label) = detect_host_package_manager()?;
    let install_command = command_for_manager(manager, engine_id)?;
    Some(SystemPackageManagerInfo {
        manager,
        os_label,
        install_command,
    })
}

/// Builds the install command for a specific `(manager, engine_id)` pair.
#[must_use]
pub fn command_for_manager(manager: &str, engine_id: &str) -> Option<String> {
    match manager {
        "pacman" => {
            let pkg = match engine_id {
                "typst" | "tectonic" | "pandoc" | "mdbook" | "zola" | "hugo" | "d2" | "vale"
                | "lychee" | "glow" | "slides" | "presenterm" | "typstyle" | "pandoc-crossref" => {
                    engine_id
                }
                _ => return None,
            };
            Some(format!("sudo pacman -S {pkg}"))
        }
        "apt" => {
            let pkg = match engine_id {
                "pandoc" | "hugo" | "pandoc-crossref" => engine_id,
                _ => return None,
            };
            Some(format!("sudo apt update && sudo apt install -y {pkg}"))
        }
        "dnf" => {
            let pkg = match engine_id {
                "typst" | "pandoc" | "hugo" | "zola" | "pandoc-crossref" => engine_id,
                _ => return None,
            };
            Some(format!("sudo dnf install -y {pkg}"))
        }
        "zypper" => {
            let pkg = match engine_id {
                "typst" | "pandoc" | "hugo" | "zola" => engine_id,
                _ => return None,
            };
            Some(format!("sudo zypper install -y {pkg}"))
        }
        "apk" => {
            let pkg = match engine_id {
                "typst" | "pandoc" | "hugo" | "zola" | "mdbook" => engine_id,
                _ => return None,
            };
            Some(format!("sudo apk add {pkg}"))
        }
        "brew" => {
            if engine_id == "quarto" {
                return Some("brew install --cask quarto".to_owned());
            }
            let pkg = match engine_id {
                "typst" | "tectonic" | "pandoc" | "mdbook" | "zola" | "hugo" | "d2" | "vale"
                | "lychee" | "glow" | "slides" | "presenterm" | "typstyle" | "pandoc-crossref" => {
                    engine_id
                }
                _ => return None,
            };
            Some(format!("brew install {pkg}"))
        }
        "winget" => {
            let pkg = match engine_id {
                "typst" => "Typst.Typst",
                "tectonic" => "Tectonic.Tectonic",
                "pandoc" => "JohnMacFarlane.Pandoc",
                "quarto" => "Posit.Quarto",
                "hugo" => "Hugo.Hugo.Extended",
                "zola" => "getzola.zola",
                "glow" => "charmbracelet.glow",
                "d2" => "Terrastruct.D2",
                _ => return None,
            };
            Some(format!("winget install {pkg}"))
        }
        "scoop" => {
            let pkg = match engine_id {
                "typst" | "tectonic" | "pandoc" | "quarto" | "mdbook" | "zola" | "hugo" | "d2"
                | "vale" | "lychee" | "glow" | "slides" | "typstyle" => engine_id,
                _ => return None,
            };
            Some(format!("scoop install {pkg}"))
        }
        _ => None,
    }
}

fn tool_on_path(bin: &str) -> bool {
    Command::new("which")
        .arg(bin)
        .output()
        .is_ok_and(|o| o.status.success())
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
    }
}
