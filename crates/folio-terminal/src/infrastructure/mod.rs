//! Infrastructure layer: Shell resolution and `portable-pty` helpers for `folio-terminal`.

use std::path::Path;

/// Detects available interactive shells installed on the host.
#[must_use]
pub fn available_shells() -> Vec<String> {
    ["/bin/bash", "/bin/zsh", "/usr/bin/fish", "/bin/sh"]
        .into_iter()
        .filter(|path| Path::new(path).exists())
        .map(str::to_owned)
        .collect()
}

/// Resolves the effective shell executable from an optional user override or `$SHELL`.
#[must_use]
pub fn resolve_shell(preferred: Option<&str>) -> String {
    if let Some(shell) = preferred.map(str::trim).filter(|s| !s.is_empty()) {
        return shell.to_owned();
    }
    std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_owned())
}
