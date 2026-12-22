//! Official ACP Registry client: fetches `registry.json`, detects already-installed
//! ACP servers (Folio & Zed), and installs/removes external ACP agents.

mod installer;
mod models;

pub use installer::{
    acp_agent_icon_file, cache_acp_registry_icons, current_target_key, fetch_acp_registry,
    folio_acp_root, install_acp_agent, installed_acp_version, remove_acp_agent,
    resolve_installed_acp_command, zed_acp_root,
};
pub use models::*;

use std::path::Path;
use std::process::Command;

#[cfg(test)]
use installer::{AcpArchiveKind, detect_archive_kind};

#[must_use]
/// Queries `antigravity usage --json` and parses account quota groups.
pub fn fetch_antigravity_usage(program: &Path) -> Option<AcpQuotaSnapshot> {
    let output = Command::new(program)
        .args(["usage", "--json"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let root: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let groups_val = root.pointer("/command/data/groups")?;
    let groups: Vec<AcpQuotaGroup> = serde_json::from_value(groups_val.clone()).ok()?;
    Some(AcpQuotaSnapshot { groups })
}

/// Formats an ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`) into a relative countdown like `4d 22h` or `3h 33m`.
#[must_use]
pub fn format_reset_countdown(iso_utc: &str) -> Option<String> {
    let (date_part, time_part) = iso_utc.trim().strip_suffix('Z')?.split_once('T')?;
    let mut d_it = date_part.split('-');
    let year: i64 = d_it.next()?.parse().ok()?;
    let month: i64 = d_it.next()?.parse().ok()?;
    let day: i64 = d_it.next()?.parse().ok()?;
    let mut t_it = time_part.split(':');
    let hour: i64 = t_it.next()?.parse().ok()?;
    let min: i64 = t_it.next()?.parse().ok()?;
    let sec: i64 = t_it.next()?.split('.').next()?.parse().ok()?;

    // Howard Hinnant civil-from-days inverse for UTC epoch seconds.
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let target_secs = days * 86_400 + hour * 3600 + min * 60 + sec;

    let now_secs = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs(),
    )
    .ok()?;
    let diff = target_secs - now_secs;
    if diff <= 0 {
        return Some("soon".to_owned());
    }
    let total_mins = diff / 60;
    let total_hours = total_mins / 60;
    let days_rem = total_hours / 24;
    let hours_rem = total_hours % 24;
    let mins_rem = total_mins % 60;
    if days_rem > 0 {
        Some(format!("{days_rem}d {hours_rem}h"))
    } else if total_hours > 0 {
        Some(format!("{total_hours}h {mins_rem}m"))
    } else {
        Some(format!("{mins_rem}m"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_archive_and_raw_binary_formats_across_acp_registry() {
        assert_eq!(
            detect_archive_kind("https://example.com/agent-linux-x86_64.tar.gz"),
            AcpArchiveKind::TarGz
        );
        assert_eq!(
            detect_archive_kind("https://example.com/goose-x86_64-unknown-linux-gnu.tar.bz2"),
            AcpArchiveKind::TarBz2
        );
        assert_eq!(
            detect_archive_kind("https://example.com/agent-win.zip"),
            AcpArchiveKind::Zip
        );
        assert_eq!(
            detect_archive_kind("https://example.com/duo-linux-x64"),
            AcpArchiveKind::RawBinary
        );
        assert_eq!(
            detect_archive_kind("https://example.com/cli_windows_x64.exe"),
            AcpArchiveKind::RawBinary
        );
        assert_eq!(
            detect_archive_kind("https://lookaside.example.com/download/?file=muse-aarch64-linux"),
            AcpArchiveKind::RawBinary
        );
    }

    #[test]
    fn extracts_terminal_auth_command_from_acp_auth_method() {
        let json = r#"{
            "id": "claude-ai-login",
            "name": "Claude Subscription",
            "type": "terminal",
            "args": ["--cli", "auth", "login"],
            "_meta": {
                "terminal-auth": {
                    "command": "/opt/claude-agent-acp",
                    "args": ["--cli", "auth", "login", "--claudeai"]
                }
            }
        }"#;
        let method: Result<AcpAuthMethod, _> = serde_json::from_str(json);
        assert!(method.is_ok());
        if let Ok(m) = method {
            let term = m.terminal_auth_command();
            assert!(term.is_some());
            if let Some(launch) = term {
                assert_eq!(launch.command.as_deref(), Some("/opt/claude-agent-acp"));
                assert_eq!(launch.args, vec!["--cli", "auth", "login", "--claudeai"]);
            }
        }
    }
}
