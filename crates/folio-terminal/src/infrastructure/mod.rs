//! Infrastructure layer: Shell resolution and `portable-pty` helpers for `folio-terminal`.

use std::path::Path;

/// Detects available interactive shells installed on the host.
#[must_use]
pub fn available_shells() -> Vec<String> {
    #[cfg(windows)]
    {
        let mut shells = Vec::new();
        for candidate in ["pwsh.exe", "powershell.exe", "cmd.exe"] {
            if find_on_path(candidate).is_some() {
                shells.push(candidate.to_owned());
            }
        }
        if shells.is_empty() {
            shells.push(
                std::env::var("COMSPEC")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "cmd.exe".to_owned()),
            );
        }
        shells
    }
    #[cfg(not(windows))]
    {
        ["/bin/bash", "/bin/zsh", "/usr/bin/fish", "/bin/sh"]
            .into_iter()
            .filter(|path| Path::new(path).exists())
            .map(str::to_owned)
            .collect()
    }
}

/// Resolves the effective shell executable from an optional user override or `$SHELL`.
#[must_use]
pub fn resolve_shell(preferred: Option<&str>) -> String {
    if let Some(shell) = preferred.map(str::trim).filter(|s| !s.is_empty()) {
        return shell.to_owned();
    }
    #[cfg(windows)]
    {
        if let Some(shell) = std::env::var("SHELL")
            .ok()
            .filter(|s| !s.trim().is_empty() && Path::new(s).exists())
        {
            return shell;
        }
        if find_on_path("powershell.exe").is_some() {
            return "powershell.exe".to_owned();
        }
        std::env::var("COMSPEC")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "cmd.exe".to_owned())
    }
    #[cfg(not(windows))]
    {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_owned())
    }
}

#[cfg(windows)]
fn find_on_path(exe: &str) -> Option<std::path::PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(exe))
        .find(|candidate| candidate.is_file())
}
