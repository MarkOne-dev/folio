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
}

struct BuiltinDesignSpec {
    id: &'static str,
    name: &'static str,
    category: DesignPackageCategory,
    default_version: &'static str,
    description: &'static str,
    snippet_template: &'static str,
}

const BUILTIN_DESIGN_SPECS: &[BuiltinDesignSpec] = &[
    BuiltinDesignSpec {
        id: "codly",
        name: "Codly",
        category: DesignPackageCategory::CodeBlocks,
        default_version: "1.3.0",
        description: "Modern code blocks with language badges, line numbers, and copy-ready framing",
        snippet_template: "#import \"@preview/codly:{ver}\": *\n#show: codly-init.with()",
    },
    BuiltinDesignSpec {
        id: "showybox",
        name: "Showybox",
        category: DesignPackageCategory::Callouts,
        default_version: "2.0.4",
        description: "Colorful, customizable rounded callout boxes and framed containers",
        snippet_template: "#import \"@preview/showybox:{ver}\": showybox",
    },
    BuiltinDesignSpec {
        id: "gentle-clues",
        name: "Gentle Clues",
        category: DesignPackageCategory::Callouts,
        default_version: "1.2.0",
        description: "Clean admonitions for info, tip, warning, quote, and task callouts",
        snippet_template: "#import \"@preview/gentle-clues:{ver}\": *",
    },
    BuiltinDesignSpec {
        id: "cetz",
        name: "CeTZ",
        category: DesignPackageCategory::Diagrams,
        default_version: "0.3.4",
        description: "TikZ-inspired 2D vector drawing and canvas library for Typst",
        snippet_template: "#import \"@preview/cetz:{ver}\"",
    },
    BuiltinDesignSpec {
        id: "fletcher",
        name: "Fletcher",
        category: DesignPackageCategory::Diagrams,
        default_version: "0.5.7",
        description: "Commutative diagrams, flowcharts, and node-edge graphs built on CeTZ",
        snippet_template: "#import \"@preview/fletcher:{ver}\" as fletcher: diagram, node, edge",
    },
    BuiltinDesignSpec {
        id: "lilaq",
        name: "Lilaq",
        category: DesignPackageCategory::Diagrams,
        default_version: "0.2.0",
        description: "Scientific data visualization, line/bar/scatter plots for Typst",
        snippet_template: "#import \"@preview/lilaq:{ver}\" as lq",
    },
    BuiltinDesignSpec {
        id: "tablem",
        name: "Tablem",
        category: DesignPackageCategory::Tables,
        default_version: "0.2.0",
        description: "Clean Markdown-like table syntax and styled data grids inside Typst",
        snippet_template: "#import \"@preview/tablem:{ver}\": tablem",
    },
];

impl BuiltinDesignSpec {
    fn to_package(&self, version: String) -> DesignLibraryPackage {
        let style_snippet = self.snippet_template.replace("{ver}", &version);
        DesignLibraryPackage {
            id: self.id.to_owned(),
            name: self.name.to_owned(),
            engine_id: "typst".to_owned(),
            category: self.category,
            version,
            description: self.description.to_owned(),
            repo: "typst/packages".to_owned(),
            style_snippet,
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
    for def in defaults {
        if !cached.iter().any(|p| p.id == def.id) {
            cached.push(def);
        }
    }
    cached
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
struct GhContentDir {
    name: String,
    #[serde(rename = "type")]
    kind: String,
}

/// Fetches latest versions for curated design packages from `typst/packages` on GitHub.
#[must_use]
pub fn fetch_design_catalog() -> Vec<DesignLibraryPackage> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("Folio-IDE/1.0")
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .ok();

    let catalog: Vec<DesignLibraryPackage> = BUILTIN_DESIGN_SPECS
        .iter()
        .map(|spec| {
            let ver = client
                .as_ref()
                .and_then(|c| fetch_latest_typst_package_version(c, spec.id))
                .unwrap_or_else(|| spec.default_version.to_owned());
            spec.to_package(ver)
        })
        .collect();

    save_design_catalog(&catalog);
    catalog
}

fn fetch_latest_typst_package_version(
    client: &reqwest::blocking::Client,
    pkg_id: &str,
) -> Option<String> {
    let url = format!("https://api.github.com/repos/typst/packages/contents/packages/preview/{pkg_id}");
    let resp = client.get(&url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let entries = resp.json::<Vec<GhContentDir>>().ok()?;
    let mut versions: Vec<(u64, u64, u64, String)> = entries
        .into_iter()
        .filter(|e| e.kind == "dir")
        .filter_map(|e| {
            let mut parts = e.name.split('.');
            let maj = parts.next()?.parse::<u64>().ok()?;
            let min = parts.next()?.parse::<u64>().ok()?;
            let pat = parts.next()?.parse::<u64>().ok()?;
            Some((maj, min, pat, e.name))
        })
        .collect();
    versions.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    versions.pop().map(|v| v.3)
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
}
