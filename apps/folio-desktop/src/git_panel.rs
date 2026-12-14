//! Helper types and status formatting for the Source Control sidebar.

use std::path::PathBuf;

use folio_vcs::FileStatus;
use gpui_kit::SharedString;

/// Compact single-character badge letter representing a Git file status.
#[must_use]
pub const fn status_letter(status: FileStatus) -> &'static str {
    match status {
        FileStatus::Added => "A",
        FileStatus::Modified => "M",
        FileStatus::Deleted => "D",
        FileStatus::Renamed => "R",
        FileStatus::Untracked => "U",
        FileStatus::Conflicted => "C",
    }
}

/// Identifies a file currently displayed in the main Diff viewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveDiff {
    /// Repository-relative path of the diffed file.
    pub path: PathBuf,
    /// Whether the diff compares staged index vs `HEAD`.
    pub staged: bool,
    /// Display label shown in the diff header.
    pub label: SharedString,
}
