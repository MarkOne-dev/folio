//! Path rebasing and workspace-relative image resolution for Typst bundles.

use std::path::{Component, Path};

use folio_kernel::WorkspaceFileResolver;

pub(super) fn rebase_typst_paths(
    src: &str,
    doc_dir: Option<&Path>,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> String {
    let Some(dir) = doc_dir.filter(|d| !d.as_os_str().is_empty()) else {
        return src.to_owned();
    };

    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let bytes = src.as_bytes();
    while i < bytes.len() {
        if let Some((quote_start, quote_end, path)) = match_typst_path_literal(src, i) {
            out.push_str(&src[i..=quote_start]);
            let rebased = rebase_single_typst_path(path, dir, resolver);
            out.push_str(&rebased);
            out.push('"');
            i = quote_end + 1;
            continue;
        }
        let ch = src[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn match_typst_path_literal(src: &str, pos: usize) -> Option<(usize, usize, &str)> {
    let bytes = src.as_bytes();
    let prev_ok = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric() && bytes[pos - 1] != b'_';
    if !prev_ok {
        return None;
    }

    let rest = &src[pos..];
    let after_kw = if rest.starts_with("import") {
        pos + "import".len()
    } else if rest.starts_with("include") {
        pos + "include".len()
    } else if rest.starts_with("image") {
        let mut idx = pos + "image".len();
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if bytes.get(idx) != Some(&b'(') {
            return None;
        }
        idx + 1
    } else {
        return None;
    };

    if !rest.starts_with("image")
        && !src[after_kw..]
            .chars()
            .next()
            .is_some_and(char::is_whitespace)
    {
        return None;
    }

    let mut quote_start = after_kw;
    while quote_start < bytes.len() && bytes[quote_start].is_ascii_whitespace() {
        quote_start += 1;
    }
    if bytes.get(quote_start) != Some(&b'"') {
        return None;
    }

    let mut cursor = quote_start + 1;
    let mut escaped = false;
    while cursor < bytes.len() {
        let b = bytes[cursor];
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == b'"' {
            return Some((quote_start, cursor, &src[quote_start + 1..cursor]));
        } else if b == b'\n' {
            return None;
        }
        cursor += 1;
    }
    None
}

fn rebase_single_typst_path(
    raw: &str,
    dir: &Path,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> String {
    if raw.is_empty()
        || raw.starts_with('@')
        || raw.starts_with('/')
        || raw.starts_with("http://")
        || raw.starts_with("https://")
    {
        return raw.to_owned();
    }
    let candidate = normalize_rel_path(&dir.join(raw));
    if let Some(res) = resolver {
        if !candidate.is_empty() && res.exists(Path::new(&candidate)) {
            return candidate;
        }
        let root_norm = normalize_rel_path(Path::new(raw));
        if !root_norm.is_empty() && res.exists(Path::new(&root_norm)) {
            return root_norm;
        }
    }
    if candidate.is_empty() {
        raw.to_owned()
    } else {
        candidate
    }
}

pub(super) fn resolve_image_path(
    src: &str,
    doc_dir: Option<&Path>,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> Option<String> {
    let mut candidates = Vec::new();
    if let Some(dir) = doc_dir {
        candidates.push(normalize_rel_path(&dir.join(src)));
    }
    candidates.push(normalize_rel_path(Path::new(src)));
    let trimmed = src.trim_start_matches("./").trim_start_matches("../");
    if trimmed != src {
        candidates.push(normalize_rel_path(Path::new(trimmed)));
    }

    match resolver {
        Some(res) => candidates
            .into_iter()
            .find(|cand| !cand.is_empty() && res.exists(Path::new(cand))),
        None => candidates.into_iter().next(),
    }
}

fn normalize_rel_path(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop();
            }
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    parts.join("/")
}
