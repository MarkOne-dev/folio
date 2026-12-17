//! Document engine toolchain registry and installer (`typst`, `tectonic`, `pandoc`).
//!
//! Queries official GitHub Releases using `aqua-registry`-style target-triple
//! matching, installs versioned binaries into `~/.folio/toolchains/<engine>/<version>/`
//! with a `toolchain.json` manifest, and probes system `PATH` installations.

use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use folio_kernel::DomainError;
use serde::{Deserialize, Serialize};

/// How source text is passed to an external engine CLI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineInputMode {
    /// Pipe source bytes to stdin (`-`).
    #[default]
    Stdin,
    /// Stage source into a temporary file inside `/tmp` and pass `{input}`.
    TempFile,
}

/// Output format produced by an engine's preview command.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineOutputKind {
    /// Paginated SVG files (`page-*.svg`) in `{out_dir}`.
    #[default]
    SvgPages,
    /// Single PDF file in `{out_dir}` / `{out_file}`.
    Pdf,
    /// Single HTML document in `{out_file}`.
    Html,
}

/// Declarative CLI invocation recipe for a document engine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInvocationSpec {
    /// How input is passed (`stdin` or `temp_file`).
    pub input_mode: EngineInputMode,
    /// Output format of `preview_args`.
    pub output_kind: EngineOutputKind,
    /// Arguments for preview compilation (supports `{input}`, `{root}`, `{out_dir}`, `{out_file}`).
    pub preview_args: Vec<String>,
    /// Arguments for PDF export (supports `{input}`, `{root}`, `{out_dir}`, `{out_file}`).
    pub export_pdf_args: Vec<String>,
}

/// Supported host operating systems reported for an engine package.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnginePlatformSupport {
    /// Whether Linux builds are published.
    pub linux: bool,
    /// Whether macOS builds are published.
    pub macos: bool,
    /// Whether Windows builds are published.
    pub windows: bool,
}

fn default_engine_source() -> String {
    "aqua-registry".to_owned()
}

/// Known document engine descriptor and remotely discovered release versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineRegistryPackage {
    /// Stable engine identifier (`"typst"`, `"tectonic"`, `"pandoc"`).
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// Short description.
    pub description: String,
    /// Executable binary stem (`"typst"`, `"tectonic"`, `"pandoc"`).
    pub binary_name: String,
    /// GitHub `owner/repo`.
    pub repo: String,
    /// Registry source label (e.g. `"aqua-registry"`).
    #[serde(default = "default_engine_source")]
    pub source: String,
    /// Operating systems supported by upstream releases.
    #[serde(default)]
    pub platforms: EnginePlatformSupport,
    /// File extensions associated with this engine.
    pub extensions: Vec<String>,
    /// Declarative CLI invocation recipe.
    #[serde(default)]
    pub invocation: EngineInvocationSpec,
    /// Available versions discovered from GitHub Releases (newest first).
    pub releases: Vec<EngineReleaseAsset>,
}

/// A single installable release version and its host-matched download URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineReleaseAsset {
    /// Version tag (e.g. `"v0.13.1"` or `"0.15.0"`).
    pub version: String,
    /// Direct archive download URL for the current host OS/architecture.
    pub download_url: String,
    /// Archive file name (e.g. `"typst-x86_64-unknown-linux-musl.tar.xz"`).
    pub asset_name: String,
}

/// Local manifest written inside `~/.folio/toolchains/<engine>/<version>/toolchain.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineToolchainManifest {
    /// Engine identifier (`"typst"`, `"tectonic"`, `"pandoc"`).
    pub engine_id: String,
    /// Installed version string.
    pub version: String,
    /// Absolute path to the executable binary.
    pub binary_path: PathBuf,
    /// Whether this installation is managed by Folio.
    pub installed_by_folio: bool,
    /// UNIX timestamp (seconds) when installed.
    pub installed_at_epoch: u64,
}

/// Origin of a resolved engine binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineToolchainSource {
    /// Installed and managed inside `~/.folio/toolchains/`.
    Managed,
    /// Configured explicitly by the user via custom binary path.
    CustomPath,
    /// Detected on the system `PATH`.
    SystemPath,
}

/// Active phase of an engine toolchain installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineInstallStage {
    /// Streaming archive bytes from GitHub Releases.
    Downloading,
    /// Extracting downloaded archive into `~/.folio/toolchains/`.
    Extracting,
    /// Verifying binary permissions and writing `toolchain.json`.
    Verifying,
}

/// Live progress snapshot reported while installing an engine toolchain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineInstallProgress {
    /// Current installation stage.
    pub stage: EngineInstallStage,
    /// Bytes downloaded so far.
    pub downloaded_bytes: u64,
    /// Total expected bytes (`Content-Length`), when known.
    pub total_bytes: Option<u64>,
}

/// Active resolved engine binary ready for execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedEngineToolchain {
    /// Engine identifier.
    pub engine_id: String,
    /// Version string (from manifest or `--version`).
    pub version: String,
    /// Executable path.
    pub binary_path: PathBuf,
    /// Where this toolchain came from.
    pub source: EngineToolchainSource,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

struct BuiltinEngineSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    binary_name: &'static str,
    repo: &'static str,
    extensions: &'static [&'static str],
    input_mode: EngineInputMode,
    output_kind: EngineOutputKind,
    preview_args: &'static [&'static str],
    export_pdf_args: &'static [&'static str],
}

const BUILTIN_ENGINES: &[BuiltinEngineSpec] = &[
    BuiltinEngineSpec {
        id: "typst",
        name: "Typst",
        description: "Modern markup-based typesetting compiler (typst/typst)",
        binary_name: "typst",
        repo: "typst/typst",
        extensions: &["typ"],
        input_mode: EngineInputMode::Stdin,
        output_kind: EngineOutputKind::SvgPages,
        preview_args: &[
            "compile",
            "--format",
            "svg",
            "-",
            "{out_dir}/page-{p}.svg",
            "--root",
            "{root}",
        ],
        export_pdf_args: &[
            "compile",
            "--format",
            "pdf",
            "-",
            "{out_file}",
            "--root",
            "{root}",
        ],
    },
    BuiltinEngineSpec {
        id: "tectonic",
        name: "Tectonic (LaTeX)",
        description: "Self-contained XeTeX/LaTeX engine with on-demand packages",
        binary_name: "tectonic",
        repo: "tectonic-typesetting/tectonic",
        extensions: &["tex", "ltx"],
        input_mode: EngineInputMode::TempFile,
        output_kind: EngineOutputKind::Pdf,
        preview_args: &["-X", "compile", "{input}", "--outdir", "{out_dir}"],
        export_pdf_args: &["-X", "compile", "{input}", "--outdir", "{out_dir}"],
    },
    BuiltinEngineSpec {
        id: "pandoc",
        name: "Pandoc",
        description: "Universal markup and document format converter",
        binary_name: "pandoc",
        repo: "jgm/pandoc",
        extensions: &["rst", "org"],
        input_mode: EngineInputMode::Stdin,
        output_kind: EngineOutputKind::Html,
        preview_args: &["-t", "html5", "-o", "{out_file}"],
        export_pdf_args: &["-o", "{out_file}"],
    },
    BuiltinEngineSpec {
        id: "quarto",
        name: "Quarto",
        description: "Scientific and technical publishing system (quarto-dev/quarto-cli)",
        binary_name: "quarto",
        repo: "quarto-dev/quarto-cli",
        extensions: &["qmd"],
        input_mode: EngineInputMode::TempFile,
        output_kind: EngineOutputKind::Html,
        preview_args: &["render", "{input}", "--to", "html", "--output-dir", "{out_dir}"],
        export_pdf_args: &["render", "{input}", "--to", "pdf", "--output-dir", "{out_dir}"],
    },
    BuiltinEngineSpec {
        id: "mdbook",
        name: "mdBook",
        description: "Create modern online books from Markdown files (rust-lang/mdBook)",
        binary_name: "mdbook",
        repo: "rust-lang/mdBook",
        extensions: &[],
        input_mode: EngineInputMode::TempFile,
        output_kind: EngineOutputKind::Html,
        preview_args: &["build", "{root}", "--dest-dir", "{out_dir}"],
        export_pdf_args: &[],
    },
    BuiltinEngineSpec {
        id: "zola",
        name: "Zola",
        description: "Fast static site and documentation generator in Rust (getzola/zola)",
        binary_name: "zola",
        repo: "getzola/zola",
        extensions: &[],
        input_mode: EngineInputMode::TempFile,
        output_kind: EngineOutputKind::Html,
        preview_args: &["--root", "{root}", "build", "--output-dir", "{out_dir}"],
        export_pdf_args: &[],
    },
    BuiltinEngineSpec {
        id: "hugo",
        name: "Hugo",
        description: "Fast and flexible static site & docs engine (gohugoio/hugo)",
        binary_name: "hugo",
        repo: "gohugoio/hugo",
        extensions: &[],
        input_mode: EngineInputMode::TempFile,
        output_kind: EngineOutputKind::Html,
        preview_args: &["--source", "{root}", "--destination", "{out_dir}"],
        export_pdf_args: &[],
    },
];

impl BuiltinEngineSpec {
    fn to_package(
        &self,
        releases: Vec<EngineReleaseAsset>,
        platforms: EnginePlatformSupport,
    ) -> EngineRegistryPackage {
        EngineRegistryPackage {
            id: self.id.to_owned(),
            name: self.name.to_owned(),
            description: self.description.to_owned(),
            binary_name: self.binary_name.to_owned(),
            repo: self.repo.to_owned(),
            source: default_engine_source(),
            platforms,
            extensions: self.extensions.iter().map(|s| (*s).to_owned()).collect(),
            invocation: EngineInvocationSpec {
                input_mode: self.input_mode,
                output_kind: self.output_kind,
                preview_args: self.preview_args.iter().map(|s| (*s).to_owned()).collect(),
                export_pdf_args: self
                    .export_pdf_args
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect(),
            },
            releases,
        }
    }
}

struct AquaDocSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    binary_name: &'static str,
    repo: &'static str,
    extensions: &'static [&'static str],
}

/// Additional document, diagram, and publishing tools curated from `aquaproj/aqua-registry`.
const AQUA_DOC_SPECS: &[AquaDocSpec] = &[
    AquaDocSpec {
        id: "d2",
        name: "D2",
        description: "Modern diagram scripting language that turns text to diagrams (terrastruct/d2)",
        binary_name: "d2",
        repo: "terrastruct/d2",
        extensions: &["d2"],
    },
    AquaDocSpec {
        id: "vale",
        name: "Vale",
        description: "Syntax-aware prose linter for Markdown, AsciiDoc, and reStructuredText (errata-ai/vale)",
        binary_name: "vale",
        repo: "errata-ai/vale",
        extensions: &[],
    },
    AquaDocSpec {
        id: "lychee",
        name: "Lychee",
        description: "Fast, async link checker for Markdown and HTML documents (lycheeverse/lychee)",
        binary_name: "lychee",
        repo: "lycheeverse/lychee",
        extensions: &[],
    },
    AquaDocSpec {
        id: "glow",
        name: "Glow",
        description: "Render markdown on the CLI with pizzazz (charmbracelet/glow)",
        binary_name: "glow",
        repo: "charmbracelet/glow",
        extensions: &[],
    },
    AquaDocSpec {
        id: "slides",
        name: "Slides",
        description: "Terminal-based presentation tool for Markdown decks (maaslalani/slides)",
        binary_name: "slides",
        repo: "maaslalani/slides",
        extensions: &[],
    },
    AquaDocSpec {
        id: "presenterm",
        name: "Presenterm",
        description: "Markdown terminal slideshow tool with images and code execution (mfontanini/presenterm)",
        binary_name: "presenterm",
        repo: "mfontanini/presenterm",
        extensions: &[],
    },
    AquaDocSpec {
        id: "pandoc-crossref",
        name: "Pandoc Crossref",
        description: "Pandoc filter for cross-referencing figures, equations, and tables (lierdakil/pandoc-crossref)",
        binary_name: "pandoc-crossref",
        repo: "lierdakil/pandoc-crossref",
        extensions: &[],
    },
    AquaDocSpec {
        id: "mdbook-mermaid",
        name: "mdBook Mermaid",
        description: "Preprocessor for mdBook to add Mermaid diagram support (badboy/mdbook-mermaid)",
        binary_name: "mdbook-mermaid",
        repo: "badboy/mdbook-mermaid",
        extensions: &[],
    },
    AquaDocSpec {
        id: "typstyle",
        name: "Typstyle",
        description: "Beautiful and reliable code formatter for Typst documents (Enter-tainer/typstyle)",
        binary_name: "typstyle",
        repo: "Enter-tainer/typstyle",
        extensions: &[],
    },
];

/// Returns the cache file path for the engine catalog (`~/.folio/cache/engines.json`).
#[must_use]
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

/// Returns the root directory for Folio-managed toolchains (`~/.folio/toolchains`).
#[must_use]
pub fn toolchains_root() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".folio")
        .join("toolchains")
}

const DEFAULT_PLATFORMS: EnginePlatformSupport = EnginePlatformSupport {
    linux: true,
    macos: true,
    windows: true,
};

/// Returns the builtin engine descriptors with empty release lists (for offline/initial state).
#[must_use]
pub fn default_engine_packages() -> Vec<EngineRegistryPackage> {
    let mut pkgs: Vec<EngineRegistryPackage> = BUILTIN_ENGINES
        .iter()
        .map(|spec| spec.to_package(Vec::new(), DEFAULT_PLATFORMS))
        .collect();
    for aqua in AQUA_DOC_SPECS {
        pkgs.push(EngineRegistryPackage {
            id: aqua.id.to_owned(),
            name: aqua.name.to_owned(),
            description: aqua.description.to_owned(),
            binary_name: aqua.binary_name.to_owned(),
            repo: aqua.repo.to_owned(),
            source: default_engine_source(),
            platforms: DEFAULT_PLATFORMS,
            extensions: aqua.extensions.iter().map(|s| (*s).to_owned()).collect(),
            invocation: EngineInvocationSpec::default(),
            releases: Vec::new(),
        });
    }
    pkgs
}

/// Fetches the latest stable releases for all supported engines from GitHub Releases API
/// and filters additional document tools from `aquaproj/aqua-registry`.
///
/// If an individual repository fails or hits rate limits, its `releases` list remains empty
/// so local/system toolchains still function.
#[must_use]
pub fn fetch_engine_catalog() -> Vec<EngineRegistryPackage> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("Folio-IDE/1.0")
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .ok();

    let mut catalog: Vec<EngineRegistryPackage> = BUILTIN_ENGINES
        .iter()
        .map(|spec| {
            let (releases, platforms) = client
                .as_ref()
                .map_or((Vec::new(), DEFAULT_PLATFORMS), |c| {
                    fetch_repo_releases_and_platforms(c, spec.id, spec.repo)
                });
            spec.to_package(releases, platforms)
        })
        .collect();

    let aqua_repos = client
        .as_ref()
        .map(fetch_aqua_doc_repos)
        .unwrap_or_default();

    for aqua in AQUA_DOC_SPECS {
        let source = if aqua_repos.is_empty() || aqua_repos.iter().any(|r| r == aqua.repo) {
            "aqua-registry".to_owned()
        } else {
            "github-releases".to_owned()
        };
        let (releases, platforms) = client
            .as_ref()
            .map_or((Vec::new(), DEFAULT_PLATFORMS), |c| {
                fetch_repo_releases_and_platforms(c, aqua.id, aqua.repo)
            });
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
    let Ok(client) = reqwest::blocking::Client::builder()
        .user_agent("Folio-IDE/1.0")
        .timeout(std::time::Duration::from_secs(12))
        .build()
    else {
        return (Vec::new(), DEFAULT_PLATFORMS);
    };
    fetch_repo_releases_and_platforms(&client, engine_id, repo)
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

    let stable: Vec<GhRelease> = gh_releases
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .collect();
    let platforms = stable
        .first()
        .map_or(DEFAULT_PLATFORMS, |r| infer_platforms_from_assets(&r.assets));

    let releases = stable
        .into_iter()
        .filter_map(|r| {
            let asset = select_host_asset(engine_id, &r.assets)?;
            Some(EngineReleaseAsset {
                version: r.tag_name,
                download_url: asset.browser_download_url.clone(),
                asset_name: asset.name.clone(),
            })
        })
        .take(5)
        .collect();
    (releases, platforms)
}

/// Returns candidate target substrings for the current host OS and CPU architecture.
#[must_use]
pub const fn host_asset_patterns(engine_id: &str) -> &'static [&'static str] {
    if matches!(
        engine_id.as_bytes(),
        b"pandoc" | b"quarto" | b"hugo" | b"d2" | b"vale" | b"glow" | b"slides" | b"pandoc-crossref"
    ) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        return &["linux-amd64", "linux_amd64", "linux-64bit", "Linux_x86_64", "linux-x86_64"];
        #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
        return &["linux-arm64", "linux_arm64", "Linux_arm64"];
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        return &[
            "arm64-macOS",
            "macos-arm64",
            "darwin_arm64",
            "darwin-arm64",
            "Darwin_arm64",
            "macOS-universal",
            "darwin-universal",
            "macOS",
        ];
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        return &[
            "x86_64-macOS",
            "macos-amd64",
            "darwin_amd64",
            "darwin-amd64",
            "Darwin_x86_64",
            "macOS-universal",
            "darwin-universal",
            "macOS",
        ];
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        return &[
            "windows-x86_64",
            "win-amd64",
            "windows-amd64",
            "windows_amd64",
            "Windows_x86_64",
            "windows-64bit",
        ];
        #[cfg(not(any(
            all(target_os = "linux", target_arch = "x86_64"),
            all(target_os = "linux", target_arch = "aarch64"),
            all(target_os = "macos", target_arch = "aarch64"),
            all(target_os = "macos", target_arch = "x86_64"),
            all(target_os = "windows", target_arch = "x86_64"),
        )))]
        return &[];
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return &["x86_64-unknown-linux-musl", "x86_64-unknown-linux-gnu"];
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    return &["aarch64-unknown-linux-musl", "aarch64-unknown-linux-gnu"];
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return &["aarch64-apple-darwin"];
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return &["x86_64-apple-darwin"];
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return &["x86_64-pc-windows-msvc"];
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    return &["aarch64-pc-windows-msvc"];
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
    )))]
    return &[];
}

fn select_host_asset<'a>(engine_id: &str, assets: &'a [GhAsset]) -> Option<&'a GhAsset> {
    let patterns = host_asset_patterns(engine_id);
    for pat in patterns {
        if let Some(found) = assets.iter().find(|a| {
            let lower = a.name.to_ascii_lowercase();
            let ext_is = |ext: &str| {
                Path::new(&a.name)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(ext))
            };
            let is_archive = lower.ends_with(".tar.xz")
                || lower.ends_with(".tar.gz")
                || ext_is("tgz")
                || ext_is("zip");
            is_archive && a.name.contains(pat) && !ext_is("sha256")
        }) {
            return Some(found);
        }
    }
    None
}

/// Installs an engine release into `~/.folio/toolchains/<engine_id>/<version>/`.
///
/// # Errors
/// Returns [`DomainError`] if downloading, extracting, or locating the binary fails.
pub fn install_engine_toolchain(
    engine_id: &str,
    version: &str,
    download_url: &str,
    asset_name: &str,
) -> Result<EngineToolchainManifest, DomainError> {
    install_engine_toolchain_with_progress(engine_id, version, download_url, asset_name, |_| {})
}

/// Installs an engine release while reporting streaming download and extraction progress.
///
/// # Errors
fn download_engine_archive_with_progress(
    engine_id: &str,
    version: &str,
    download_url: &str,
    archive_path: &Path,
    on_progress: &mut impl FnMut(EngineInstallProgress),
) -> Result<Option<u64>, DomainError> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("Folio-IDE/1.0")
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|err| DomainError::Infrastructure(format!("HTTP client error: {err}")))?;

    let mut resp = client.get(download_url).send().map_err(|err| {
        DomainError::Infrastructure(format!("Failed to download {engine_id} {version}: {err}"))
    })?;
    if !resp.status().is_success() {
        return Err(DomainError::Infrastructure(format!(
            "Download failed with HTTP {}",
            resp.status()
        )));
    }
    let total_bytes = resp.content_length();
    on_progress(EngineInstallProgress {
        stage: EngineInstallStage::Downloading,
        downloaded_bytes: 0,
        total_bytes,
    });

    let mut f = fs::File::create(archive_path)
        .map_err(|err| DomainError::Infrastructure(format!("Failed to write archive: {err}")))?;
    let mut buf = vec![0u8; 32 * 1024];
    let mut downloaded_bytes = 0u64;
    loop {
        let n = resp.read(&mut buf).map_err(|err| {
            DomainError::Infrastructure(format!("Failed to read archive bytes: {err}"))
        })?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|err| {
            DomainError::Infrastructure(format!("Failed to write archive bytes: {err}"))
        })?;
        downloaded_bytes = downloaded_bytes.saturating_add(n as u64);
        on_progress(EngineInstallProgress {
            stage: EngineInstallStage::Downloading,
            downloaded_bytes,
            total_bytes,
        });
    }
    Ok(total_bytes)
}

/// Downloads and extracts an engine toolchain while streaming [`EngineInstallProgress`] updates.
///
/// # Errors
///
/// Returns [`DomainError`] if downloading, extracting, or locating the binary fails.
pub fn install_engine_toolchain_with_progress(
    engine_id: &str,
    version: &str,
    download_url: &str,
    asset_name: &str,
    mut on_progress: impl FnMut(EngineInstallProgress),
) -> Result<EngineToolchainManifest, DomainError> {
    let binary_stem = BUILTIN_ENGINES
        .iter()
        .find(|s| s.id == engine_id)
        .map(|s| s.binary_name)
        .or_else(|| {
            AQUA_DOC_SPECS
                .iter()
                .find(|s| s.id == engine_id)
                .map(|s| s.binary_name)
        })
        .unwrap_or(engine_id);

    let clean_ver = version.trim();
    if clean_ver.is_empty() {
        return Err(DomainError::Infrastructure(
            "Engine version cannot be empty".to_owned(),
        ));
    }

    let install_dir = toolchains_root().join(engine_id).join(clean_ver);
    if install_dir.exists() {
        let _ = fs::remove_dir_all(&install_dir);
    }
    fs::create_dir_all(&install_dir).map_err(|err| {
        DomainError::Infrastructure(format!("Failed to create toolchain directory: {err}"))
    })?;

    let archive_path = install_dir.join(asset_name);
    let total_bytes = download_engine_archive_with_progress(
        engine_id,
        clean_ver,
        download_url,
        &archive_path,
        &mut on_progress,
    )?;

    on_progress(EngineInstallProgress {
        stage: EngineInstallStage::Extracting,
        downloaded_bytes: total_bytes.unwrap_or(0),
        total_bytes,
    });
    extract_archive(&archive_path, &install_dir)?;
    let _ = fs::remove_file(&archive_path);

    on_progress(EngineInstallProgress {
        stage: EngineInstallStage::Verifying,
        downloaded_bytes: total_bytes.unwrap_or(0),
        total_bytes,
    });

    let bin_file_name = if cfg!(windows) {
        format!("{binary_stem}.exe")
    } else {
        binary_stem.to_owned()
    };

    let binary_path = find_binary_recursive(&install_dir, &bin_file_name).ok_or_else(|| {
        DomainError::Infrastructure(format!(
            "Installed archive for {engine_id} did not contain '{bin_file_name}'"
        ))
    })?;
    make_executable(&binary_path);

    let installed_at_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let manifest = EngineToolchainManifest {
        engine_id: engine_id.to_owned(),
        version: clean_ver.to_owned(),
        binary_path,
        installed_by_folio: true,
        installed_at_epoch,
    };
    let manifest_json = serde_json::to_string_pretty(&manifest).map_err(|err| {
        DomainError::Infrastructure(format!("Failed to serialize toolchain manifest: {err}"))
    })?;
    fs::write(install_dir.join("toolchain.json"), manifest_json).map_err(|err| {
        DomainError::Infrastructure(format!("Failed to write toolchain.json: {err}"))
    })?;

    Ok(manifest)
}

/// Removes a Folio-managed engine version from `~/.folio/toolchains/<engine_id>/<version>/`.
///
/// # Errors
/// Returns [`DomainError`] if removal fails.
pub fn uninstall_engine_toolchain(engine_id: &str, version: &str) -> Result<(), DomainError> {
    let dir = toolchains_root().join(engine_id).join(version);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|err| {
            DomainError::Infrastructure(format!("Failed to remove toolchain: {err}"))
        })?;
    }
    Ok(())
}

/// Lists all Folio-managed versions installed for `engine_id`.
#[must_use]
pub fn list_installed_engine_versions(engine_id: &str) -> Vec<EngineToolchainManifest> {
    let dir = toolchains_root().join(engine_id);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let manifest_path = entry.path().join("toolchain.json");
        let Ok(raw) = fs::read_to_string(&manifest_path) else {
            continue;
        };
        if let Ok(manifest) = serde_json::from_str::<EngineToolchainManifest>(&raw)
            && manifest.binary_path.is_file()
        {
            out.push(manifest);
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.installed_at_epoch));
    out
}

/// Probes `PATH` for a system-installed engine binary and reads `--version`.
#[must_use]
pub fn probe_system_engine(binary_name: &str) -> Option<(PathBuf, String)> {
    let finder = if cfg!(windows) { "where" } else { "which" };
    let out = Command::new(finder).arg(binary_name).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let first_line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .trim()
        .to_owned();
    if first_line.is_empty() {
        return None;
    }
    let path = PathBuf::from(first_line);
    if !path.is_file() {
        return None;
    }
    let ver = read_binary_version(&path).unwrap_or_else(|| "system".to_owned());
    Some((path, ver))
}

/// Resolves the active engine toolchain without any embedded fallback.
#[must_use]
pub fn resolve_active_engine(
    engine_id: &str,
    preferred_version: Option<&str>,
    custom_binary: Option<&Path>,
) -> Option<ResolvedEngineToolchain> {
    if let Some(custom) = custom_binary
        && custom.is_file()
    {
        let version = read_binary_version(custom).unwrap_or_else(|| "custom".to_owned());
        return Some(ResolvedEngineToolchain {
            engine_id: engine_id.to_owned(),
            version,
            binary_path: custom.to_path_buf(),
            source: EngineToolchainSource::CustomPath,
        });
    }

    let managed = list_installed_engine_versions(engine_id);
    if let Some(pref) = preferred_version
        && let Some(found) = managed.iter().find(|m| m.version == pref)
    {
        return Some(ResolvedEngineToolchain {
            engine_id: engine_id.to_owned(),
            version: found.version.clone(),
            binary_path: found.binary_path.clone(),
            source: EngineToolchainSource::Managed,
        });
    }
    if let Some(latest) = managed.into_iter().next() {
        return Some(ResolvedEngineToolchain {
            engine_id: engine_id.to_owned(),
            version: latest.version,
            binary_path: latest.binary_path,
            source: EngineToolchainSource::Managed,
        });
    }

    let spec = BUILTIN_ENGINES.iter().find(|s| s.id == engine_id)?;
    let (path, version) = probe_system_engine(spec.binary_name)?;
    Some(ResolvedEngineToolchain {
        engine_id: engine_id.to_owned(),
        version,
        binary_path: path,
        source: EngineToolchainSource::SystemPath,
    })
}

fn read_binary_version(binary: &Path) -> Option<String> {
    let out = Command::new(binary).arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .trim()
        .to_owned();
    (!line.is_empty()).then_some(line)
}

fn extract_archive(archive: &Path, dest: &Path) -> Result<(), DomainError> {
    let name = archive
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    if Path::new(&name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        #[cfg(target_os = "windows")]
        let status = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                    archive.display(),
                    dest.display()
                ),
            ])
            .status();
        #[cfg(not(target_os = "windows"))]
        let status = Command::new("unzip")
            .args(["-o", "-q"])
            .arg(archive)
            .arg("-d")
            .arg(dest)
            .status();

        let status = status.map_err(|err| {
            DomainError::Infrastructure(format!("Failed to launch zip extractor: {err}"))
        })?;
        if !status.success() {
            return Err(DomainError::Infrastructure(
                "Failed to extract .zip toolchain archive".to_owned(),
            ));
        }
        return Ok(());
    }

    let status = Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .status()
        .map_err(|err| {
            DomainError::Infrastructure(format!("Failed to launch tar extractor: {err}"))
        })?;
    if !status.success() {
        return Err(DomainError::Infrastructure(format!(
            "Failed to extract toolchain archive '{}'",
            archive.display()
        )));
    }
    Ok(())
}

fn find_binary_recursive(dir: &Path, target_name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && path.file_name().and_then(|s| s.to_str()) == Some(target_name) {
            return Some(path);
        }
        if path.is_dir()
            && let Some(found) = find_binary_recursive(&path, target_name)
        {
            return Some(found);
        }
    }
    None
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(0o755);
        let _ = fs::set_permissions(path, perms);
    }
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_engine_packages_include_typst_tectonic_pandoc() {
        let pkgs = default_engine_packages();
        let ids: Vec<&str> = pkgs.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "typst",
                "tectonic",
                "pandoc",
                "quarto",
                "mdbook",
                "zola",
                "hugo",
                "d2",
                "vale",
                "lychee",
                "glow",
                "slides",
                "presenterm",
                "pandoc-crossref",
                "mdbook-mermaid",
                "typstyle",
            ]
        );
    }

    #[test]
    fn host_asset_selection_matches_archive_and_skips_sha256() {
        let assets = vec![
            GhAsset {
                name: "typst-x86_64-unknown-linux-musl.tar.xz.sha256".to_owned(),
                browser_download_url: "https://example.invalid/sha".to_owned(),
            },
            GhAsset {
                name: "typst-x86_64-unknown-linux-musl.tar.xz".to_owned(),
                browser_download_url: "https://example.invalid/bin".to_owned(),
            },
        ];
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            let picked = select_host_asset("typst", &assets);
            assert_eq!(
                picked.map(|a| a.name.as_str()),
                Some("typst-x86_64-unknown-linux-musl.tar.xz")
            );
        }
    }
}
