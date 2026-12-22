//! Full-text search across workspace documentation files and unsaved buffers.

use std::path::PathBuf;

use folio_authoring::workspace::Workspace;
use folio_kernel::{DocumentId, WorkspaceFileResolver};

/// A single matching line discovered inside a workspace document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    /// Document identifier containing the match.
    pub id: DocumentId,
    /// Workspace-relative path for opening the file.
    pub relative_path: PathBuf,
    /// 1-based line number of the matching line.
    pub line_number: usize,
    /// Trimmed line snippet shown in the search results sidebar.
    pub snippet: String,
}

/// Searches all supported documents in `workspace` for a case-insensitive substring match.
///
/// Prefers unsaved in-memory buffer text over disk contents via [`WorkspaceFileResolver`].
#[must_use]
pub fn search_workspace(
    workspace: &Workspace,
    query: &str,
    max_results: usize,
) -> Vec<SearchMatch> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() || max_results == 0 {
        return Vec::new();
    }

    let mut results = Vec::new();
    for entry in workspace.entries() {
        let Ok(bytes) = workspace.read_bytes(entry.relative_path()) else {
            continue;
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        for (idx, line) in text.lines().enumerate() {
            if line.to_lowercase().contains(&needle) {
                let trimmed = line.trim();
                let snippet: String = trimmed.chars().take(120).collect();
                results.push(SearchMatch {
                    id: entry.id().clone(),
                    relative_path: entry.relative_path().to_path_buf(),
                    line_number: idx + 1,
                    snippet,
                });
                if results.len() >= max_results {
                    return results;
                }
            }
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn search_should_find_case_insensitive_matches_and_prefer_unsaved_buffer() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "folio_search_test_{}_{nanos}_{seq}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join("intro.md"), "# Hello\nDisk content here.\n");

        if let Ok(mut ws) = Workspace::open(&dir) {
            if let Ok(doc_id) = ws.open_document(Path::new("intro.md"))
                && let Some(buf) = ws.buffer_mut(&doc_id)
            {
                buf.set_text("# Hello\nMemory needle here.\n");
            }
            let hits = search_workspace(&ws, "NEEDLE", 20);
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].line_number, 2);
            assert!(hits[0].snippet.contains("Memory needle"));
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
