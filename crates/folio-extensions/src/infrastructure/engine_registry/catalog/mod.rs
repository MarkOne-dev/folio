//! Document engine catalog definitions, Aqua Registry discovery, and GitHub Releases caching.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::installer::select_host_asset;
use super::{
    EngineInvocationSpec, EnginePlatformSupport, EngineRegistryPackage, EngineReleaseAsset,
    GhAsset, GhRelease,
};


mod specs;
use specs::{AQUA_DOC_SPECS, BUILTIN_ENGINES, DEFAULT_PLATFORMS};
pub use specs::default_engine_packages;
pub(super) use specs::{binary_name_for_engine, builtin_binary_name};

#[must_use]
/// Returns the cache file path for the engine catalog (`~/.folio/cache/engines.json`).
pub fn engine_catalog_cache_path() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".folio")
        .join("cache")
        .join("engines.json")
}

/// Loads the cached engine catalog from disk, merging in any newly added default packages
/// so stale caches automatically surface new engines and OS platform badges.
#[must_use]
pub fn load_cached_engine_catalog() -> Vec<EngineRegistryPackage> {
    let defaults = default_engine_packages();
    let path = engine_catalog_cache_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return defaults;
    };
    let Ok(mut cached) = serde_json::from_str::<Vec<EngineRegistryPackage>>(&raw) else {
        return defaults;
    };
    if cached.is_empty() {
        return defaults;
    }
    for pkg in &mut cached {
        if !pkg.platforms.linux && !pkg.platforms.macos && !pkg.platforms.windows {
            pkg.platforms = DEFAULT_PLATFORMS;
        }
    }
    for def in defaults {
        if !cached.iter().any(|p| p.id == def.id) {
            cached.push(def);
        }
    }
    cached
}

/// Persists the engine catalog to `~/.folio/cache/engines.json`.
pub fn save_engine_catalog(packages: &[EngineRegistryPackage]) {
    let path = engine_catalog_cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(packages) {
        let _ = fs::write(path, json);
    }
}

/// Finds the first engine package in `catalog` supporting `ext` (case-insensitive, without dot).
#[must_use]
pub fn find_engine_for_extension<'a>(
    catalog: &'a [EngineRegistryPackage],
    ext: &str,
) -> Option<&'a EngineRegistryPackage> {
    let clean = ext.trim().trim_start_matches('.');
    catalog
        .iter()
        .find(|pkg| pkg.extensions.iter().any(|e| e.eq_ignore_ascii_case(clean)))
}


fn shared_catalog_client() -> Option<&'static reqwest::blocking::Client> {
    static CLIENT: std::sync::OnceLock<Option<reqwest::blocking::Client>> =
        std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .user_agent("Folio-IDE/1.0")
                .timeout(std::time::Duration::from_secs(12))
                .build()
                .ok()
        })
        .as_ref()
}

/// Fetches the latest stable releases for all supported engines from GitHub Releases API
/// and filters additional document tools from `aquaproj/aqua-registry`.
///
/// If an individual repository fails or hits rate limits, its `releases` list remains empty
/// so local/system toolchains still function.
#[must_use]
pub fn fetch_engine_catalog() -> Vec<EngineRegistryPackage> {
    let client = shared_catalog_client();

    let (builtin_pkgs, aqua_repos, aqua_results) = std::thread::scope(|scope| {
        let aqua_handle = scope.spawn(move || client.map(fetch_aqua_doc_repos).unwrap_or_default());

        #[expect(clippy::needless_collect)]
        let builtin_handles: Vec<_> = BUILTIN_ENGINES
            .iter()
            .map(|spec| {
                scope.spawn(move || {
                    let (releases, platforms) = client.map_or((Vec::new(), DEFAULT_PLATFORMS), |c| {
                        fetch_repo_releases_and_platforms(c, spec.id, spec.repo)
                    });
                    spec.to_package(releases, platforms)
                })
            })
            .collect();

        #[expect(clippy::needless_collect)]
        let aqua_handles: Vec<_> = AQUA_DOC_SPECS
            .iter()
            .map(|aqua| {
                scope.spawn(move || {
                    let (releases, platforms) = client.map_or((Vec::new(), DEFAULT_PLATFORMS), |c| {
                        fetch_repo_releases_and_platforms(c, aqua.id, aqua.repo)
                    });
                    (aqua, releases, platforms)
                })
            })
            .collect();

        let builtin_pkgs: Vec<EngineRegistryPackage> = builtin_handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .collect();
        let aqua_repos = aqua_handle.join().unwrap_or_default();
        let aqua_results: Vec<_> = aqua_handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .collect();

        (builtin_pkgs, aqua_repos, aqua_results)
    });

    let mut catalog = builtin_pkgs;
    for (aqua, releases, platforms) in aqua_results {
        let source = if aqua_repos.is_empty() || aqua_repos.iter().any(|r| r == aqua.repo) {
            "aqua-registry".to_owned()
        } else {
            "github-releases".to_owned()
        };
        catalog.push(EngineRegistryPackage {
            id: aqua.id.to_owned(),
            name: aqua.name.to_owned(),
            description: aqua.description.to_owned(),
            binary_name: aqua.binary_name.to_owned(),
            repo: aqua.repo.to_owned(),
            source,
            platforms,
            extensions: aqua.extensions.iter().map(|s| (*s).to_owned()).collect(),
            invocation: EngineInvocationSpec::default(),
            releases,
        });
    }

    for repo in aqua_repos {
        if catalog.iter().any(|p| p.repo.eq_ignore_ascii_case(&repo)) {
            continue;
        }
        let Some((_, pkg_name)) = repo.split_once('/') else {
            continue;
        };
        let id = pkg_name.to_ascii_lowercase();
        if catalog.iter().any(|p| p.id == id) {
            continue;
        }
        catalog.push(EngineRegistryPackage {
            id,
            name: pkg_name.to_owned(),
            description: format!("Document & publishing tool from aqua-registry ({repo})"),
            binary_name: pkg_name.to_owned(),
            repo,
            source: "aqua-registry".to_owned(),
            platforms: DEFAULT_PLATFORMS,
            extensions: Vec::new(),
            invocation: EngineInvocationSpec::default(),
            releases: Vec::new(),
        });
    }

    save_engine_catalog(&catalog);
    catalog
}

/// Fetches releases and OS support for a single `owner/repo` on demand.
#[must_use]
pub fn fetch_engine_releases_for_repo(
    engine_id: &str,
    repo: &str,
) -> (Vec<EngineReleaseAsset>, EnginePlatformSupport) {
    let Some(client) = shared_catalog_client() else {
        return (Vec::new(), DEFAULT_PLATFORMS);
    };
    fetch_repo_releases_and_platforms(client, engine_id, repo)
}

#[derive(Debug, Deserialize)]
struct GhTreeResponse {
    #[serde(default)]
    tree: Vec<GhTreeEntry>,
}

#[derive(Debug, Deserialize)]
struct GhTreeEntry {
    path: String,
}

const AQUA_DOC_KEYWORDS: &[&str] = &[
    "asciidoc",
    "bibtex",
    "cspell",
    "d2",
    "doctoc",
    "dprint",
    "drawio",
    "epub",
    "excalidraw",
    "glow",
    "graphviz",
    "hugo",
    "katex",
    "kroki",
    "latex",
    "ltex",
    "lychee",
    "markdown",
    "marksman",
    "marp",
    "mdbook",
    "mdformat",
    "mermaid",
    "mkdocs",
    "pandoc",
    "plantuml",
    "presenterm",
    "prose",
    "quarto",
    "reveal",
    "rumdl",
    "slides",
    "tectonic",
    "texlab",
    "tinymist",
    "typst",
    "typstyle",
    "vale",
    "weasyprint",
    "zola",
];

/// Queries `aquaproj/aqua-registry` and returns `owner/repo` entries
/// matching document, diagram, and publishing tool keywords.
fn fetch_aqua_doc_repos(client: &reqwest::blocking::Client) -> Vec<String> {
    let url = "https://api.github.com/repos/aquaproj/aqua-registry/git/trees/main?recursive=1";
    let Ok(resp) = client.get(url).send() else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(tree) = resp.json::<GhTreeResponse>() else {
        return Vec::new();
    };
    let mut repos: Vec<String> = tree
        .tree
        .into_iter()
        .filter_map(|e| {
            let trimmed = e.path.strip_prefix("pkgs/")?;
            let pkg = trimmed.strip_suffix("/registry.yaml")?;
            let mut parts = pkg.split('/');
            let owner = parts.next()?;
            let repo = parts.next()?;
            let lower = repo.to_ascii_lowercase();
            let is_doc = AQUA_DOC_KEYWORDS.iter().any(|kw| lower.contains(kw));
            is_doc.then(|| format!("{owner}/{repo}"))
        })
        .collect();
    repos.sort();
    repos.dedup();
    repos
}

fn infer_platforms_from_assets(assets: &[GhAsset]) -> EnginePlatformSupport {
    let mut support = EnginePlatformSupport::default();
    for a in assets {
        let is_sig = Path::new(&a.name).extension().is_some_and(|ext| {
            ext.eq_ignore_ascii_case("sha256")
                || ext.eq_ignore_ascii_case("sig")
                || ext.eq_ignore_ascii_case("asc")
        });
        if is_sig {
            continue;
        }
        let lower = a.name.to_ascii_lowercase();
        if lower.contains("linux") {
            support.linux = true;
        }
        if lower.contains("darwin") || lower.contains("macos") || lower.contains("apple") {
            support.macos = true;
        }
        if lower.contains("windows")
            || lower.contains("win64")
            || lower.contains("win32")
            || lower.contains("-win-")
            || lower.contains("_win_")
        {
            support.windows = true;
        }
    }
    if !support.linux && !support.macos && !support.windows {
        DEFAULT_PLATFORMS
    } else {
        support
    }
}

fn fetch_repo_releases_and_platforms(
    client: &reqwest::blocking::Client,
    engine_id: &str,
    repo: &str,
) -> (Vec<EngineReleaseAsset>, EnginePlatformSupport) {
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=8");
    let Ok(resp) = client.get(&url).send() else {
        return (Vec::new(), DEFAULT_PLATFORMS);
    };
    if !resp.status().is_success() {
        return (Vec::new(), DEFAULT_PLATFORMS);
    }
    let Ok(gh_releases) = resp.json::<Vec<GhRelease>>() else {
        return (Vec::new(), DEFAULT_PLATFORMS);
    };

    let mut releases: Vec<EngineReleaseAsset> = gh_releases
        .iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| {
            let asset = select_host_asset(engine_id, &r.assets)?;
            Some(EngineReleaseAsset {
                version: r.tag_name.clone(),
                download_url: asset.browser_download_url.clone(),
                asset_name: asset.name.clone(),
            })
        })
        .take(5)
        .collect();

    if releases.is_empty() {
        releases = gh_releases
            .iter()
            .filter(|r| !r.draft)
            .filter_map(|r| {
                let asset = select_host_asset(engine_id, &r.assets)?;
                Some(EngineReleaseAsset {
                    version: r.tag_name.clone(),
                    download_url: asset.browser_download_url.clone(),
                    asset_name: asset.name.clone(),
                })
            })
            .take(5)
            .collect();
    }

    let platforms = gh_releases
        .iter()
        .find(|r| !r.draft && select_host_asset(engine_id, &r.assets).is_some())
        .or_else(|| gh_releases.iter().find(|r| !r.draft && !r.assets.is_empty()))
        .map_or(DEFAULT_PLATFORMS, |r| infer_platforms_from_assets(&r.assets));
    (releases, platforms)
}

