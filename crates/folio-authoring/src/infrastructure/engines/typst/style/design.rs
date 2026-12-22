//! Design-preset slot management and pruning in `style.typ`.

use std::collections::BTreeSet;
use std::path::Path;

/// Parses active `// folio-slot:<cat>:start:<id>`, `// folio-design:<id>:start`,
/// or `#import "presets/<id>.typ"` blocks in `style_src`.
#[must_use]
pub fn parse_active_design_libraries(style_src: &str) -> BTreeSet<String> {
    let mut active = BTreeSet::new();
    for line in style_src.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("// folio-slot:")
            && let Some((_, id)) = rest.split_once(":start:")
        {
            active.insert(id.trim().to_owned());
        } else if let Some(rest) = trimmed.strip_prefix("// folio-design:")
            && let Some(id) = rest.strip_suffix(":start")
        {
            active.insert(id.trim().to_owned());
        } else if let Some(rest) = trimmed
            .strip_prefix("#import \"presets/")
            .or_else(|| trimmed.strip_prefix("import \"presets/"))
            && let Some((id, _)) = rest.split_once(".typ\"")
        {
            active.insert(id.trim().to_owned());
        }
    }
    active
}

/// Removes any `// folio-design:<id>:start` or `// folio-slot:<cat>:start:<id>` blocks
/// whose `presets/<id>.typ` file does not exist inside `style_dir`.
#[must_use]
pub fn prune_missing_preset_imports(style_src: &str, style_dir: &Path) -> String {
    let mut out = Vec::new();
    let mut skip_until: Option<String> = None;

    for line in style_src.lines() {
        let trimmed = line.trim();
        if let Some(end_marker) = &skip_until {
            if trimmed == end_marker {
                skip_until = None;
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("// folio-design:")
            && let Some(id) = rest.strip_suffix(":start")
        {
            let id = id.trim();
            if !style_dir.join("presets").join(format!("{id}.typ")).is_file() {
                skip_until = Some(format!("// folio-design:{id}:end"));
                continue;
            }
        } else if let Some(rest) = trimmed.strip_prefix("// folio-slot:")
            && let Some((cat, id)) = rest.split_once(":start:")
        {
            let id = id.trim();
            if !style_dir.join("presets").join(format!("{id}.typ")).is_file() {
                skip_until = Some(format!("// folio-slot:{}:end", cat.trim()));
                continue;
            }
        }
        out.push(line);
    }

    let mut joined = out.join("\n");
    if style_src.ends_with('\n') && !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

/// Applies or removes an exclusive global design slot for `category` inside `style_src`.
///
/// Replaces any previous preset in the same `category` slot and returns `(updated_src, replaced_pkg_id)`.
#[must_use]
pub fn apply_design_slot_in_style(
    style_src: &str,
    category: &str,
    pkg_id: &str,
    apply_fn: &str,
    theme: &str,
    accent_hex: &str,
    enable: bool,
) -> (String, Option<String>) {
    let slot_prefix = format!("// folio-slot:{category}:start:");
    let end_marker = format!("// folio-slot:{category}:end");
    let legacy_start = format!("// folio-design:{pkg_id}:start");
    let legacy_end = format!("// folio-design:{pkg_id}:end");
    let mut replaced_id: Option<String> = None;

    let mut cleaned = Vec::new();
    let mut skip_end: Option<String> = None;
    for line in style_src.lines() {
        let trimmed = line.trim();
        if let Some(marker) = &skip_end {
            if trimmed == marker {
                skip_end = None;
            }
            continue;
        }
        if let Some(prev_id) = trimmed.strip_prefix(&slot_prefix) {
            let prev = prev_id.trim();
            if !prev.is_empty() && prev != pkg_id {
                replaced_id = Some(prev.to_owned());
            }
            skip_end = Some(end_marker.clone());
            continue;
        }
        if trimmed == legacy_start {
            skip_end = Some(legacy_end.clone());
            continue;
        }
        cleaned.push(line);
    }

    let mut out = if enable {
        let safe_cat: String = category
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let alias = format!("_slot_{safe_cat}");
        let block = format!(
            "  {slot_prefix}{pkg_id}\n  import \"presets/{pkg_id}.typ\" as {alias}\n  show: {alias}.{apply_fn}.with(theme: \"{theme}\", accent: rgb(\"{accent_hex}\"))\n  {end_marker}"
        );
        if let Some(body_idx) = cleaned.iter().rposition(|l| l.trim() == "body") {
            let mut result_lines: Vec<String> =
                cleaned[..body_idx].iter().map(|s| (*s).to_owned()).collect();
            result_lines.push(block);
            result_lines.extend(cleaned[body_idx..].iter().map(|s| (*s).to_owned()));
            result_lines.join("\n")
        } else {
            let top_block = format!(
                "{slot_prefix}{pkg_id}\n#import \"presets/{pkg_id}.typ\" as {alias}\n#show: {alias}.{apply_fn}.with(theme: \"{theme}\", accent: rgb(\"{accent_hex}\"))\n{end_marker}\n"
            );
            let rest = cleaned.join("\n");
            format!("{top_block}{rest}")
        }
    } else {
        cleaned.join("\n")
    };

    if style_src.ends_with('\n') && !out.ends_with('\n') {
        out.push('\n');
    }
    (out, replaced_id)
}

/// Inserts or removes an idempotent `// folio-design:<id>:start` block in `style_src`.
#[must_use]
pub fn toggle_design_library_in_style(
    style_src: &str,
    id: &str,
    snippet: &str,
    enable: bool,
) -> String {
    let start_marker = format!("// folio-design:{id}:start");
    let end_marker = format!("// folio-design:{id}:end");

    let mut cleaned = Vec::new();
    let mut skipping = false;
    for line in style_src.lines() {
        let trimmed = line.trim();
        if trimmed == start_marker {
            skipping = true;
            continue;
        }
        if skipping {
            if trimmed == end_marker {
                skipping = false;
            }
            continue;
        }
        cleaned.push(line);
    }

    let mut out = if enable {
        let mut prefix = format!("{start_marker}\n{snippet}\n{end_marker}\n");
        let body = cleaned.join("\n");
        if !body.is_empty() {
            prefix.push_str(&body);
        }
        prefix
    } else {
        cleaned.join("\n")
    };

    if style_src.ends_with('\n') && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}
