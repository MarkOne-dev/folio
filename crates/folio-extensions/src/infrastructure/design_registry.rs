//! Typst Universe (`typst/packages`) Design Libraries catalog.
//!
//! Lists curated, actively maintained `@preview/*` component libraries for
//! boxes/callouts, code blocks, diagrams, charts, and tables that augment
//! a project's `style.typ` without replacing its base template.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Category of a design library inside PDF Studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignPackageCategory {
    /// Callout boxes, admonitions, and theorem cards.
    Callouts,
    /// Styled code blocks and syntax frames.
    CodeBlocks,
    /// Vector diagrams, flowcharts, and data plots.
    Diagrams,
    /// Enhanced tables and data grids.
    Tables,
    /// General Typst Universe packages (typography, layout, math, etc.).
    Other,
}

impl DesignPackageCategory {
    /// Short human-readable badge label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Callouts => "Boxes",
            Self::CodeBlocks => "Code",
            Self::Diagrams => "Diagrams",
            Self::Tables => "Tables",
            Self::Other => "Package",
        }
    }
}

/// A design/component library from Typst Universe (`typst/packages`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignLibraryPackage {
    /// Package identifier in `typst/packages/packages/preview/<id>`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Target engine ID (`"typst"`).
    pub engine_id: String,
    /// Library category.
    pub category: DesignPackageCategory,
    /// Latest resolved `SemVer` version.
    pub version: String,
    /// Concise description.
    pub description: String,
    /// Upstream repository (`"typst/packages"`).
    pub repo: String,
    /// Typst code injected inside `templates/style.typ` when enabled.
    pub style_snippet: String,
    /// Optional remote preview thumbnail URL (e.g. `thumbnail.png` in `typst/packages`).
    #[serde(default)]
    pub preview_url: Option<String>,
    /// Optional self-contained snippet for local micro-render preview fallback.
    #[serde(default)]
    pub example_snippet: Option<String>,
}

struct BuiltinDesignSpec {
    id: &'static str,
    name: &'static str,
    category: DesignPackageCategory,
    default_version: &'static str,
    description: &'static str,
    snippet_template: &'static str,
    example_template: &'static str,
}

const BUILTIN_DESIGN_SPECS: &[BuiltinDesignSpec] = &[
    BuiltinDesignSpec {
        id: "codly",
        name: "Codly",
        category: DesignPackageCategory::CodeBlocks,
        default_version: "1.3.0",
        description: "Modern code blocks with language badges, line numbers, and copy-ready framing",
        snippet_template: "#import \"@preview/codly:{ver}\": *\n#show: codly-init.with()",
        example_template: "#set page(width: 240pt, height: auto, margin: 8pt)\n#import \"@preview/codly:{ver}\": *\n#show: codly-init.with()\n```rust\nfn main() { println!(\"Hello Folio\"); }\n```",
    },
    BuiltinDesignSpec {
        id: "showybox",
        name: "Showybox",
        category: DesignPackageCategory::Callouts,
        default_version: "2.0.4",
        description: "Colorful, customizable rounded callout boxes and framed containers",
        snippet_template: "#import \"@preview/showybox:{ver}\": showybox",
        example_template: "#set page(width: 240pt, height: auto, margin: 8pt)\n#import \"@preview/showybox:{ver}\": showybox\n#showybox(title: \"Note\", frame: (border-color: blue, title-color: blue.lighten(80%)))[Styled callout container]",
    },
    BuiltinDesignSpec {
        id: "gentle-clues",
        name: "Gentle Clues",
        category: DesignPackageCategory::Callouts,
        default_version: "1.2.0",
        description: "Clean admonitions for info, tip, warning, quote, and task callouts",
        snippet_template: "#import \"@preview/gentle-clues:{ver}\": *",
        example_template: "#set page(width: 240pt, height: auto, margin: 8pt)\n#import \"@preview/gentle-clues:{ver}\": info\n#info[Clean admonition callout in Folio.]",
    },
    BuiltinDesignSpec {
        id: "cetz",
        name: "CeTZ",
        category: DesignPackageCategory::Diagrams,
        default_version: "0.3.4",
        description: "TikZ-inspired 2D vector drawing and canvas library for Typst",
        snippet_template: "#import \"@preview/cetz:{ver}\"",
        example_template: "#set page(width: 220pt, height: auto, margin: 8pt)\n#import \"@preview/cetz:{ver}\"\n#cetz.canvas({ import cetz.draw: *; circle((0,0), radius: 0.8, stroke: blue); rect((1.2,-0.6), (2.4,0.6), stroke: teal) })",
    },
    BuiltinDesignSpec {
        id: "fletcher",
        name: "Fletcher",
        category: DesignPackageCategory::Diagrams,
        default_version: "0.5.7",
        description: "Commutative diagrams, flowcharts, and node-edge graphs built on CeTZ",
        snippet_template: "#import \"@preview/fletcher:{ver}\" as fletcher: diagram, node, edge",
        example_template: "#set page(width: 220pt, height: auto, margin: 8pt)\n#import \"@preview/fletcher:{ver}\" as fletcher: diagram, node, edge\n#diagram(node((0,0))[Input], edge(\"->\"), node((1,0))[PDF])",
    },
    BuiltinDesignSpec {
        id: "lilaq",
        name: "Lilaq",
        category: DesignPackageCategory::Diagrams,
        default_version: "0.2.0",
        description: "Scientific data visualization, line/bar/scatter plots for Typst",
        snippet_template: "#import \"@preview/lilaq:{ver}\" as lq",
        example_template: "#set page(width: 240pt, height: auto, margin: 8pt)\n#import \"@preview/lilaq:{ver}\" as lq\n#lq.diagram(width: 190pt, height: 90pt, lq.plot((1, 2, 3, 4), (2, 5, 3, 7)))",
    },
    BuiltinDesignSpec {
        id: "tablem",
        name: "Tablem",
        category: DesignPackageCategory::Tables,
        default_version: "0.2.0",
        description: "Clean Markdown-like table syntax and styled data grids inside Typst",
        snippet_template: "#import \"@preview/tablem:{ver}\": tablem",
        example_template: "#set page(width: 220pt, height: auto, margin: 8pt)\n#import \"@preview/tablem:{ver}\": tablem\n#tablem[| Engine | Speed |\n| --- | --- |\n| Typst | Fast |]",
    },
];

impl BuiltinDesignSpec {
    fn to_package(&self, version: String) -> DesignLibraryPackage {
        let style_snippet = self.snippet_template.replace("{ver}", &version);
        let example_snippet = Some(self.example_template.replace("{ver}", &version));
        let preview_url = Some(format!(
            "https://raw.githubusercontent.com/typst/packages/main/packages/preview/{}/{version}/thumbnail.png",
            self.id
        ));
        DesignLibraryPackage {
            id: self.id.to_owned(),
            name: self.name.to_owned(),
            engine_id: "typst".to_owned(),
            category: self.category,
            version,
            description: self.description.to_owned(),
            repo: "typst/packages".to_owned(),
            style_snippet,
            preview_url,
            example_snippet,
        }
    }
}

/// Returns the cache file path (`~/.folio/cache/design_packages.json`).
#[must_use]
pub fn design_catalog_cache_path() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".folio")
        .join("cache")
        .join("design_packages.json")
}

/// Returns built-in design library descriptors with default versions.
#[must_use]
pub fn default_design_packages() -> Vec<DesignLibraryPackage> {
    BUILTIN_DESIGN_SPECS
        .iter()
        .map(|s| s.to_package(s.default_version.to_owned()))
        .collect()
}

/// Loads cached design packages from disk, merging any newly added built-in specs.
#[must_use]
pub fn load_cached_design_catalog() -> Vec<DesignLibraryPackage> {
    let defaults = default_design_packages();
    let path = design_catalog_cache_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return defaults;
    };
    let Ok(mut cached) = serde_json::from_str::<Vec<DesignLibraryPackage>>(&raw) else {
        return defaults;
    };
    if cached.is_empty() {
        return defaults;
    }
    for pkg in &mut cached {
        if pkg.preview_url.is_none() {
            pkg.preview_url = Some(format!(
                "https://raw.githubusercontent.com/typst/packages/main/packages/preview/{}/{}/thumbnail.png",
                pkg.id, pkg.version
            ));
        }
        if pkg.example_snippet.is_none()
            && let Some(def) = defaults.iter().find(|d| d.id == pkg.id)
        {
            pkg.example_snippet = def.example_snippet.as_ref().map(|_| {
                BUILTIN_DESIGN_SPECS
                    .iter()
                    .find(|s| s.id == pkg.id)
                    .map_or_else(String::new, |s| s.example_template.replace("{ver}", &pkg.version))
            });
        }
    }
    for def in defaults {
        if !cached.iter().any(|p| p.id == def.id) {
            cached.push(def);
        }
    }
    cached
}

/// Cross-platform disk cache path for a rendered/downloaded design preview PNG.
#[must_use]
pub fn design_preview_cache_path(engine_id: &str, pkg_id: &str, version: &str) -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("folio")
        .join("design_previews")
        .join(engine_id)
        .join(format!("{pkg_id}-{version}.png"))
}

/// Builds a fast, self-contained sample document for `(engine_id, category)` with `pkg.style_snippet` applied.
///
/// Designed to be engine-extensible so any motor (`typst`, `tectonic`, `quarto`, `pandoc`)
/// can render consistent category previews in memory.
#[must_use]
pub fn build_engine_category_sample(
    engine_id: &str,
    category: DesignPackageCategory,
    pkg: &DesignLibraryPackage,
) -> Option<String> {
    if engine_id != "typst" {
        return None;
    }
    let body = match category {
        DesignPackageCategory::Callouts => {
            "= Callout Preview\n\n#rect(width: 100%, inset: 8pt, radius: 4pt, stroke: blue)[*Note:* Styled container preview.]\n\nSample paragraph below."
        }
        DesignPackageCategory::CodeBlocks => {
            "= Code Preview\n\n```rust\nfn render(doc: &str) -> bool {\n    !doc.is_empty()\n}\n```"
        }
        DesignPackageCategory::Tables => {
            "= Table Preview\n\n#table(\n  columns: (auto, 1fr, auto),\n  [*Item*], [*Description*], [*Status*],\n  [Typst], [Fast compiler], [Ready],\n  [Folio], [Docs IDE], [Active],\n)"
        }
        DesignPackageCategory::Diagrams => {
            "= Diagram & Visual\n\n#align(center)[#box(inset: 10pt, stroke: teal, radius: 4pt)[Input -> Engine -> PDF]]"
        }
        DesignPackageCategory::Other => {
            "= Document Preview\n\nClean typography and layout preview.\n\n- Structured headings\n- Consistent spacing\n\n#quote(block: true)[Styled with Typst Universe.]"
        }
    };
    Some(format!(
        "#set page(width: 240pt, height: auto, margin: 8pt)\n{}\n{body}",
        pkg.style_snippet
    ))
}

/// Extracts the first runnable `typ`/`typst` fenced example from a package `README.md`.
#[must_use]
pub fn extract_typst_example_from_readme(
    readme: &str,
    pkg_id: &str,
    version: &str,
) -> Option<String> {
    let mut in_block = false;
    let mut lines = Vec::new();
    for line in readme.lines() {
        let trimmed = line.trim();
        if !in_block {
            if trimmed.starts_with("```typst") || trimmed == "```typ" || trimmed.starts_with("```typ ") {
                in_block = true;
            }
            continue;
        }
        if trimmed.starts_with("```") {
            break;
        }
        lines.push(line);
    }
    if lines.is_empty() {
        return None;
    }
    let body = lines.join("\n");
    let mut out = String::from("#set page(width: 240pt, height: auto, margin: 8pt)\n");
    if !body.contains("@preview/") {
        use std::fmt::Write as _;
        let _ = writeln!(out, "#import \"@preview/{pkg_id}:{version}\": *");
    }
    out.push_str(&body);
    Some(out)
}

/// Saves the design catalog to `~/.folio/cache/design_packages.json`.
pub fn save_design_catalog(packages: &[DesignLibraryPackage]) {
    let path = design_catalog_cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(packages) {
        let _ = fs::write(path, json);
    }
}

#[derive(Debug, Deserialize)]
struct UniverseIndexEntry {
    name: String,
    version: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    categories: Vec<String>,
}

const TYPST_UNIVERSE_INDEX_URL: &str = "https://packages.typst.org/preview/index.json";

/// Fetches all `@preview/*` packages from `https://packages.typst.org/preview/index.json`,
/// keeping curated design libraries first with tested `#show` snippets.
#[must_use]
pub fn fetch_design_catalog() -> Vec<DesignLibraryPackage> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("Folio-IDE/1.0")
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .ok();

    let universe_raw = client
        .as_ref()
        .and_then(|c| c.get(TYPST_UNIVERSE_INDEX_URL).send().ok())
        .filter(|r| r.status().is_success())
        .and_then(|r| r.text().ok());

    let catalog = universe_raw
        .as_deref()
        .and_then(|raw| parse_typst_universe_index(raw).ok())
        .unwrap_or_else(default_design_packages);

    save_design_catalog(&catalog);
    catalog
}

/// Parses `https://packages.typst.org/preview/index.json` into deduplicated latest-version packages.
///
/// # Errors
/// Returns an error if the JSON payload is invalid.
pub fn parse_typst_universe_index(raw: &str) -> Result<Vec<DesignLibraryPackage>, serde_json::Error> {
    let entries: Vec<UniverseIndexEntry> = serde_json::from_str(raw)?;
    let mut latest_by_name: std::collections::BTreeMap<String, UniverseIndexEntry> =
        std::collections::BTreeMap::new();
    for entry in entries {
        let replace = match latest_by_name.get(&entry.name) {
            None => true,
            Some(prev) => semver_tuple(&entry.version) > semver_tuple(&prev.version),
        };
        if replace {
            latest_by_name.insert(entry.name.clone(), entry);
        }
    }

    let mut catalog: Vec<DesignLibraryPackage> = BUILTIN_DESIGN_SPECS
        .iter()
        .map(|spec| {
            let ver = latest_by_name
                .get(spec.id)
                .map_or_else(|| spec.default_version.to_owned(), |e| e.version.clone());
            spec.to_package(ver)
        })
        .collect();

    for (name, entry) in latest_by_name {
        if BUILTIN_DESIGN_SPECS.iter().any(|s| s.id == name) {
            continue;
        }
        let category = classify_universe_package(&name, entry.description.as_deref(), &entry.categories);
        let style_snippet = format!("#import \"@preview/{name}:{}\": *", entry.version);
        let preview_url = Some(format!(
            "https://raw.githubusercontent.com/typst/packages/main/packages/preview/{name}/{}/thumbnail.png",
            entry.version
        ));
        catalog.push(DesignLibraryPackage {
            id: name.clone(),
            name,
            engine_id: "typst".to_owned(),
            category,
            version: entry.version,
            description: entry
                .description
                .unwrap_or_else(|| "Typst Universe @preview package".to_owned()),
            repo: "typst/packages".to_owned(),
            style_snippet,
            preview_url,
            example_snippet: None,
        });
    }

    Ok(catalog)
}

fn semver_tuple(ver: &str) -> (u64, u64, u64) {
    let mut parts = ver.split('.');
    let maj = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let min = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let pat = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    (maj, min, pat)
}

fn classify_universe_package(
    name: &str,
    desc: Option<&str>,
    categories: &[String],
) -> DesignPackageCategory {
    let text = format!(
        "{} {} {}",
        name.to_ascii_lowercase(),
        desc.unwrap_or("").to_ascii_lowercase(),
        categories.join(" ").to_ascii_lowercase()
    );
    if text.contains("visualization") || text.contains("diagram") || text.contains("plot") || text.contains("chart") {
        DesignPackageCategory::Diagrams
    } else if text.contains("code") || text.contains("syntax") || text.contains("listing") {
        DesignPackageCategory::CodeBlocks
    } else if text.contains("table") || text.contains("grid") {
        DesignPackageCategory::Tables
    } else if text.contains("box") || text.contains("callout") || text.contains("admonition") || text.contains("clue") {
        DesignPackageCategory::Callouts
    } else {
        DesignPackageCategory::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_design_packages_include_codly_showybox_cetz() {
        let pkgs = default_design_packages();
        let ids: Vec<&str> = pkgs.iter().map(|p| p.id.as_str()).collect();
        assert!(ids.contains(&"codly"));
        assert!(ids.contains(&"showybox"));
        assert!(ids.contains(&"cetz"));
        assert!(ids.contains(&"fletcher"));
    }

    #[test]
    fn parses_typst_universe_index_json() -> Result<(), Box<dyn std::error::Error>> {
        let raw = r#"[
          {"name": "codly", "version": "1.2.0", "description": "Old", "categories": ["components"]},
          {"name": "codly", "version": "1.3.0", "description": "New", "categories": ["components"]},
          {"name": "touying", "version": "0.6.1", "description": "Slides for Typst", "categories": ["presentation"]}
        ]"#;
        let parsed = parse_typst_universe_index(raw)?;
        let codly = parsed.iter().find(|p| p.id == "codly").ok_or("missing codly")?;
        assert_eq!(codly.version, "1.3.0");
        assert!(parsed.iter().any(|p| p.id == "touying"));
        Ok(())
    }

    #[test]
    fn extracts_typst_example_from_readme() {
        let md = "# Baler\n\n```typst\n#import \"@preview/baler:0.1.0\": *\n[Hello]\n```\n";
        let ex = extract_typst_example_from_readme(md, "baler", "0.1.0");
        assert!(ex.as_deref().is_some_and(|s| s.contains("#set page") && s.contains("[Hello]")));
    }

    #[test]
    fn builds_category_sample_for_each_category() {
        let pkg = &default_design_packages()[0];
        for cat in [
            DesignPackageCategory::Callouts,
            DesignPackageCategory::CodeBlocks,
            DesignPackageCategory::Tables,
            DesignPackageCategory::Diagrams,
            DesignPackageCategory::Other,
        ] {
            let sample = build_engine_category_sample("typst", cat, pkg);
            assert!(sample.as_deref().is_some_and(|s| s.contains("#set page")));
        }
    }
}
