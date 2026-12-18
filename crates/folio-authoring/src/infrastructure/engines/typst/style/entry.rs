//! Discovery and synchronization for Typst entry files (`main.typ`) and chapter wrapping.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const CANDIDATE_STYLE_PATHS: [&str; 2] = ["templates/style.typ", "typst/templates/style.typ"];
const CANDIDATE_ENTRY_PATHS: [&str; 2] = ["main.typ", "typst/main.typ"];

/// Parsed structure of a managed Typst entry file (`main.typ` or `typst/main.typ`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedEntryTyp {
    /// Ordered workspace-relative paths referenced by `#include "..."`.
    pub includes: Vec<PathBuf>,
    /// Whether `#outline(...)` is present in the entry file.
    pub include_toc: bool,
    /// `0`-based index within `includes` where `#outline(...)` appears (e.g. `0` = before first include).
    pub toc_position: usize,
}

/// Finds the workspace-relative path to the managed Typst entry file (`main.typ` or `typst/main.typ`).
#[must_use]
pub fn discover_entry_typ(workspace_root: &Path) -> Option<PathBuf> {
    for rel in CANDIDATE_ENTRY_PATHS {
        let candidate = PathBuf::from(rel);
        if workspace_root.join(&candidate).is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Parses `#include "..."` and `#outline(...)` order from `entry_src`.
///
/// Paths in `#include` are resolved relative to `entry_rel.parent()`.
#[must_use]
pub fn parse_entry_typ(entry_src: &str, entry_rel: &Path) -> ParsedEntryTyp {
    let entry_dir = entry_rel.parent().unwrap_or_else(|| Path::new(""));
    let mut parsed = ParsedEntryTyp::default();

    for line in entry_src.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") {
            continue;
        }
        if trimmed.starts_with("#outline") || trimmed.starts_with("outline(") {
            if !parsed.include_toc {
                parsed.include_toc = true;
                parsed.toc_position = parsed.includes.len();
            }
            continue;
        }
        if let Some(rel_str) = parse_include_line(trimmed) {
            let joined = if entry_dir.as_os_str().is_empty() {
                PathBuf::from(rel_str)
            } else {
                entry_dir.join(rel_str)
            };
            let normalized = normalize_rel_path(&joined);
            if !normalized.as_os_str().is_empty() && !parsed.includes.contains(&normalized) {
                parsed.includes.push(normalized);
            }
        }
    }

    parsed
}

/// Rewrites the `#outline(...)` and `#include "..."` assembly section of `entry_src`,
/// preserving the preamble (`#import`, `#show`, etc.) above it.
#[must_use]
pub fn update_entry_typ(
    entry_src: &str,
    entry_rel: &Path,
    ordered_includes: &[PathBuf],
    include_toc: bool,
    toc_position: usize,
    page_break_between_files: bool,
) -> String {
    let entry_dir = entry_rel.parent().unwrap_or_else(|| Path::new(""));
    let mut preamble_lines: Vec<&str> = Vec::new();
    for line in entry_src.lines() {
        let trimmed = line.trim();
        if parse_include_line(trimmed).is_some()
            || trimmed.starts_with("#outline")
            || trimmed.starts_with("#pagebreak")
        {
            break;
        }
        preamble_lines.push(line);
    }

    while preamble_lines
        .last()
        .is_some_and(|line| line.trim().is_empty())
    {
        preamble_lines.pop();
    }

    let mut out = preamble_lines.join("\n");
    if !out.is_empty() {
        out.push_str("\n\n");
    }

    let toc_idx = toc_position.min(ordered_includes.len());
    let mut emitted_any = false;

    for (idx, inc) in ordered_includes.iter().enumerate() {
        if include_toc && idx == toc_idx {
            if emitted_any && page_break_between_files {
                out.push_str("#pagebreak(weak: true)\n");
            }
            out.push_str("#outline(indent: auto)\n");
            emitted_any = true;
        }
        if emitted_any && page_break_between_files {
            out.push_str("#pagebreak(weak: true)\n");
        }
        let rel = inc.strip_prefix(entry_dir).unwrap_or(inc);
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let _ = writeln!(out, "#include \"{rel_str}\"");
        emitted_any = true;
    }

    if include_toc && toc_idx >= ordered_includes.len() {
        if emitted_any && page_break_between_files {
            out.push_str("#pagebreak(weak: true)\n");
        }
        out.push_str("#outline(indent: auto)\n");
    }

    out
}

/// Finds the workspace-relative path to the active Typst style template, if one exists.
#[must_use]
pub fn discover_style_template(workspace_root: &Path, configured: Option<&str>) -> Option<PathBuf> {
    if let Some(rel) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        let candidate = PathBuf::from(rel);
        if workspace_root.join(&candidate).is_file() {
            return Some(candidate);
        }
    }
    for rel in CANDIDATE_STYLE_PATHS {
        let candidate = PathBuf::from(rel);
        if workspace_root.join(&candidate).is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Wraps a standalone Typst chapter/file with the project's `style.typ` template
/// if it does not already import a style or declare page setup.
#[must_use]
pub fn wrap_chapter_with_style(
    doc_rel: &Path,
    source: &str,
    style_rel: &Path,
    style_src: &str,
) -> String {
    if doc_rel == style_rel {
        return source.to_owned();
    }
    let has_own_layout = source.lines().any(|line| {
        let t = line.trim_start();
        t.starts_with("#import") || t.starts_with("#show:") || t.starts_with("#set page(")
    });
    if has_own_layout {
        return source.to_owned();
    }

    let style_posix = style_rel
        .to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_owned();
    if style_src.contains("let project(") {
        format!("#import \"/{style_posix}\": project\n#show: project.with()\n\n{source}")
    } else if style_src.trim().is_empty() {
        source.to_owned()
    } else {
        format!("{style_src}\n\n{source}")
    }
}

fn parse_include_line(trimmed: &str) -> Option<&str> {
    let rest = trimmed
        .strip_prefix("#include")
        .or_else(|| trimmed.strip_prefix("include"))?
        .trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn normalize_rel_path(path: &Path) -> PathBuf {
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for comp in path.components() {
        match comp {
            std::path::Component::Normal(s) => parts.push(s.to_os_string()),
            std::path::Component::ParentDir => {
                parts.pop();
            }
            std::path::Component::CurDir
            | std::path::Component::RootDir
            | std::path::Component::Prefix(_) => {}
        }
    }
    parts.into_iter().collect()
}
