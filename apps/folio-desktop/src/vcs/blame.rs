//! Debounced per-line Git blame attribution for the active editor cursor.

use crate::authoring::pane_tree::PaneId;
use crate::shell::FolioShell;
use folio_vcs::{BlameLine, GitCliProvider, VcsProvider as _};
use gpui_kit::Context;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const BLAME_DEBOUNCE_MS: u64 = 350;
const MAX_BLAME_CACHE_FILES: usize = 32;
const UNCOMMITTED_HASH: &str = "0000000000000000000000000000000000000000";

/// O(1) fast-path lookup (with O(log n) binary-search fallback) in sorted `git blame` output.
fn lookup_blame_line(lines: &[BlameLine], line_1: u32) -> Option<&BlameLine> {
    let idx = usize::try_from(line_1.saturating_sub(1)).ok()?;
    if let Some(entry) = lines.get(idx)
        && entry.line == line_1
    {
        return Some(entry);
    }
    lines
        .binary_search_by_key(&line_1, |entry| entry.line)
        .ok()
        .and_then(|found| lines.get(found))
}

/// Resolved blame metadata for the currently focused editor line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActiveBlameInfo {
    pub doc_id: String,
    pub line_1: u32,
    pub author: String,
    pub relative_time: String,
    pub summary: String,
    pub short_sha: String,
    pub uncommitted: bool,
}

impl ActiveBlameInfo {
    fn from_blame_line(doc_id: String, line: &BlameLine, now_unix: i64) -> Self {
        let uncommitted = line.commit_hash == UNCOMMITTED_HASH;
        let author = if uncommitted {
            "You".to_owned()
        } else {
            line.author.clone()
        };
        let relative_time = if uncommitted {
            "uncommitted".to_owned()
        } else {
            format_relative_blame_time(line.author_time_unix, now_unix)
        };
        let short_sha = line.commit_hash.chars().take(7).collect();
        Self {
            doc_id,
            line_1: line.line,
            author,
            relative_time,
            summary: line.summary.clone(),
            short_sha,
            uncommitted,
        }
    }
}

/// Formats a Unix timestamp as a concise Zed-style relative age string.
#[must_use]
pub(crate) fn format_relative_blame_time(unix_secs: i64, now_unix: i64) -> String {
    let diff = now_unix.saturating_sub(unix_secs).max(0);
    if diff < 60 {
        return "just now".to_owned();
    }
    let mins = diff / 60;
    if mins < 60 {
        return if mins == 1 {
            "1 minute ago".to_owned()
        } else {
            format!("{mins} minutes ago")
        };
    }
    let hours = mins / 60;
    if hours < 24 {
        return if hours == 1 {
            "1 hour ago".to_owned()
        } else {
            format!("{hours} hours ago")
        };
    }
    let days = hours / 24;
    if days < 30 {
        return if days == 1 {
            "1 day ago".to_owned()
        } else {
            format!("{days} days ago")
        };
    }
    let months = days / 30;
    if months < 12 {
        return if months == 1 {
            "1 month ago".to_owned()
        } else {
            format!("{months} months ago")
        };
    }
    let years = days / 365;
    if years <= 1 {
        "1 year ago".to_owned()
    } else {
        format!("{years} years ago")
    }
}

fn current_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

impl FolioShell {
    pub(crate) fn invalidate_blame_for_doc(&mut self, doc_id: &str) {
        self.blame_cache.remove(doc_id);
        self.blame_target = None;
    }

    pub(crate) fn schedule_blame_refresh(&mut self, pane_id: PaneId, cx: &mut Context<Self>) {
        if !self.config.general.inline_blame_enabled {
            if self.active_blame.is_some() {
                self.active_blame = None;
                self.blame_target = None;
                cx.notify();
            }
            return;
        }
        let Some(ws_root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) else {
            return;
        };
        let Some(pe) = self.pane_editors.get(&pane_id) else {
            return;
        };
        let Some(doc_id) = pe.doc_id.as_ref().map(|id| id.as_str().to_owned()) else {
            return;
        };
        let line_1 = pe.editor.read(cx).cursor_position().line.saturating_add(1);
        let target = (doc_id.clone(), line_1);
        if self.blame_target.as_ref() == Some(&target) {
            return;
        }
        self.blame_target = Some(target);

        if let Some(lines) = self.blame_cache.get(&doc_id) {
            let now = current_unix_secs();
            let next = lookup_blame_line(lines, line_1)
                .map(|entry| ActiveBlameInfo::from_blame_line(doc_id, entry, now));
            if self.active_blame != next {
                self.active_blame = next;
                cx.notify();
            }
            return;
        }

        self.blame_debounce_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(BLAME_DEBOUNCE_MS))
                .await;
            let doc_for_bg = doc_id.clone();
            let lines = cx
                .background_executor()
                .spawn(async move {
                    GitCliProvider::new()
                        .blame_file(&ws_root, Path::new(&doc_for_bg))
                        .ok()
                })
                .await;
            let Some(lines) = lines else {
                return;
            };
            let _ = this.update(cx, |shell, cx| {
                let now = current_unix_secs();
                let next = lookup_blame_line(&lines, line_1)
                    .map(|entry| ActiveBlameInfo::from_blame_line(doc_id.clone(), entry, now));
                if shell.blame_cache.len() >= MAX_BLAME_CACHE_FILES
                    && !shell.blame_cache.contains_key(&doc_id)
                    && let Some(evict_key) = shell.blame_cache.keys().next().cloned()
                {
                    shell.blame_cache.remove(&evict_key);
                }
                shell.blame_cache.insert(doc_id, lines);
                if shell.blame_target.as_ref().is_some_and(|(_, l)| *l == line_1)
                    && shell.active_blame != next
                {
                    shell.active_blame = next;
                    cx.notify();
                }
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_relative_blame_time_handles_units() {
        assert_eq!(format_relative_blame_time(1000, 1030), "just now");
        assert_eq!(format_relative_blame_time(1000, 1060), "1 minute ago");
        assert_eq!(format_relative_blame_time(1000, 4600), "1 hour ago");
        assert_eq!(format_relative_blame_time(1000, 1000 + 10 * 3600), "10 hours ago");
        assert_eq!(format_relative_blame_time(1000, 1000 + 3 * 86_400), "3 days ago");
    }
}
