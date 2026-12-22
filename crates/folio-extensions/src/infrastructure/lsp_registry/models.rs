use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::installer::{find_matching_asset, is_on_path};

/// Official `mason-org/mason-registry` latest release archive URL.
pub const MASON_REGISTRY_ZIP_URL: &str =
    "https://github.com/mason-org/mason-registry/releases/latest/download/registry.json.zip";

/// Single LSP package entry parsed from `mason-registry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspRegistryPackage {
    /// Package identifier (e.g. `tinymist`, `marksman`, `rust-analyzer`).
    pub name: String,
    /// Short description.
    #[serde(default)]
    pub description: String,
    /// Optional project homepage URL.
    #[serde(default)]
    pub homepage: Option<String>,
    /// Supported human-readable language names (e.g. `["Typst"]`, `["Markdown"]`).
    #[serde(default)]
    pub languages: Vec<String>,
    /// Package categories (e.g. `["LSP"]`).
    #[serde(default)]
    pub categories: Vec<String>,
    /// Distribution source descriptor (PURL + optional GitHub Release assets).
    #[serde(default)]
    pub source: MasonSource,
    /// Binary mapping (`bin_name -> asset_template`).
    #[serde(default)]
    pub bin: BTreeMap<String, String>,
}

/// Operating system and CPU architecture support derived from a `mason-registry` package.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools)]
pub struct LspPlatformSupport {
    /// Supports Linux targets.
    pub linux: bool,
    /// Supports macOS targets.
    pub macos: bool,
    /// Supports Windows targets.
    pub windows: bool,
    /// Supports 64-bit x86 (`x64` / `x86_64`) CPUs.
    pub x64: bool,
    /// Supports 64-bit ARM (`arm64` / `aarch64`) CPUs.
    pub arm64: bool,
    /// Cross-platform package (no OS/arch restriction).
    pub universal: bool,
}

/// Compatibility check result for installing an LSP package on the current host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LspCompatibility {
    /// Package can be installed on this host.
    Supported,
    /// Package has no compatible prebuilt binary or unsupported source scheme for this host.
    UnsupportedPlatform {
        /// Human-readable reason explaining the required platform.
        reason: String,
    },
    /// Package requires a CLI toolchain (e.g. `npm` or `cargo`) that is missing from `PATH`.
    MissingTool {
        /// Required CLI binary name.
        tool: &'static str,
    },
}

impl LspRegistryPackage {
    /// Extracts the package version from `source.id` (e.g. `v0.15.14`).
    #[must_use]
    pub fn version(&self) -> Option<String> {
        let (_, ver) = self.source.id.split_once('@')?;
        let clean = ver.split('?').next().unwrap_or(ver).trim();
        (!clean.is_empty()).then(|| clean.to_owned())
    }

    /// Returns a user-facing label for the package's distribution ecosystem.
    #[must_use]
    pub fn source_ecosystem(&self) -> &'static str {
        let id = self.source.id.as_str();
        if id.starts_with("pkg:github/") {
            "GitHub"
        } else if id.starts_with("pkg:npm/") {
            "npm"
        } else if id.starts_with("pkg:cargo/") {
            "cargo"
        } else if id.starts_with("pkg:pypi/") {
            "PyPI"
        } else if id.starts_with("pkg:golang/") {
            "Go"
        } else if id.starts_with("pkg:openvsx/") {
            "OpenVSX"
        } else {
            "Registry"
        }
    }

    /// Summarizes supported operating systems and architectures for display in the UI.
    #[must_use]
    pub fn platform_support(&self) -> LspPlatformSupport {
        if self.source.id.starts_with("pkg:npm/") || self.source.id.starts_with("pkg:cargo/") {
            return LspPlatformSupport {
                linux: true,
                macos: true,
                windows: true,
                x64: true,
                arm64: true,
                universal: true,
            };
        }

        let Some(asset_field) = &self.source.asset else {
            return LspPlatformSupport {
                linux: true,
                macos: true,
                windows: true,
                x64: true,
                arm64: true,
                universal: true,
            };
        };

        let assets: Vec<&MasonAsset> = match asset_field {
            MasonAssetField::One(a) => vec![a.as_ref()],
            MasonAssetField::Many(list) => list.iter().collect(),
        };

        let mut support = LspPlatformSupport::default();
        for asset in assets {
            let Some(target) = &asset.target else {
                support.linux = true;
                support.macos = true;
                support.windows = true;
                support.x64 = true;
                support.arm64 = true;
                support.universal = true;
                continue;
            };
            let targets: Vec<&str> = match target {
                MasonTarget::One(t) => vec![t.as_str()],
                MasonTarget::Many(list) => list.iter().map(String::as_str).collect(),
            };
            for t in targets {
                let low = t.to_ascii_lowercase();
                if low.starts_with("linux") {
                    support.linux = true;
                } else if low.starts_with("darwin") {
                    support.macos = true;
                } else if low.starts_with("win") {
                    support.windows = true;
                }
                if low.contains("x64") || low.contains("x86_64") {
                    support.x64 = true;
                }
                if low.contains("arm64") || low.contains("aarch64") {
                    support.arm64 = true;
                }
            }
        }
        support
    }

    /// Checks whether this package can be installed on the current OS/architecture and toolchain.
    #[must_use]
    pub fn check_compatibility(&self) -> LspCompatibility {
        let purl = self.source.id.as_str();
        if purl.starts_with("pkg:github/") {
            if find_matching_asset(self).is_some() {
                return LspCompatibility::Supported;
            }
            let support = self.platform_support();
            let mut os_list = Vec::new();
            if support.linux {
                os_list.push("Linux");
            }
            if support.macos {
                os_list.push("macOS");
            }
            if support.windows {
                os_list.push("Windows");
            }
            let mut arch_list = Vec::new();
            if support.x64 {
                arch_list.push("x64");
            }
            if support.arm64 {
                arch_list.push("arm64");
            }
            let os_desc = if os_list.is_empty() {
                "other OS".to_owned()
            } else {
                os_list.join("/")
            };
            let arch_desc = if arch_list.is_empty() {
                String::new()
            } else {
                format!(" ({})", arch_list.join("/"))
            };
            return LspCompatibility::UnsupportedPlatform {
                reason: format!("Requires {os_desc}{arch_desc}"),
            };
        }
        if purl.starts_with("pkg:npm/") {
            return if is_on_path("npm") {
                LspCompatibility::Supported
            } else {
                LspCompatibility::MissingTool { tool: "npm" }
            };
        }
        if purl.starts_with("pkg:cargo/") {
            return if is_on_path("cargo") {
                LspCompatibility::Supported
            } else {
                LspCompatibility::MissingTool { tool: "cargo" }
            };
        }
        LspCompatibility::UnsupportedPlatform {
            reason: format!("{} installer not supported yet", self.source_ecosystem()),
        }
    }
}

/// Source block inside a `mason-registry` package.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasonSource {
    /// Package URL (e.g. `pkg:github/Myriad-Dreamin/tinymist@v0.15.14`, `pkg:npm/pyright@1.1.390`).
    #[serde(default)]
    pub id: String,
    /// Optional GitHub Release asset list or single asset object.
    #[serde(default)]
    pub asset: Option<MasonAssetField>,
}

/// `asset` can be either a single object or an array of objects in `mason-registry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MasonAssetField {
    /// Single asset entry.
    One(Box<MasonAsset>),
    /// Multiple per-target asset entries.
    Many(Vec<MasonAsset>),
}

/// Single release asset entry in `mason-registry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasonAsset {
    /// Optional target triple(s) (`None` means platform-independent).
    #[serde(default)]
    pub target: Option<MasonTarget>,
    /// Archive or binary file name (`"tinymist-linux-x64"`, `"rust-analyzer-...gz"`).
    #[serde(default)]
    pub file: Option<MasonAssetFile>,
    /// Optional extracted binary path inside archive.
    #[serde(default)]
    pub bin: Option<MasonAssetFile>,
}

/// `target` can be a string or array of strings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MasonTarget {
    /// Single target identifier.
    One(String),
    /// Multiple target identifiers sharing the same asset.
    Many(Vec<String>),
}

impl MasonTarget {
    pub(super) fn matches(&self, candidates: &[&str]) -> bool {
        match self {
            Self::One(t) => candidates.iter().any(|c| t.eq_ignore_ascii_case(c)),
            Self::Many(list) => list
                .iter()
                .any(|t| candidates.iter().any(|c| t.eq_ignore_ascii_case(c))),
        }
    }
}

/// `file` / `bin` can be a plain string or a map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MasonAssetFile {
    /// Plain file or binary name.
    Text(String),
    /// Structured map (ignored for simple extraction; fallback to first value).
    Map(BTreeMap<String, String>),
}

impl MasonAssetFile {
    pub(super) fn as_str(&self) -> Option<&str> {
        match self {
            Self::Text(s) => Some(s.as_str()),
            Self::Map(m) => m.values().next().map(String::as_str),
        }
    }
}

/// Resolved command needed to spawn an installed LSP server over `stdio`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspResolvedCommand {
    /// Package name (e.g. `tinymist`).
    pub name: String,
    /// Executable path or binary name on `PATH`.
    pub program: String,
    /// CLI arguments (e.g. `["--stdio"]` for `marksman` / `typescript-language-server`).
    pub args: Vec<String>,
}

/// Returns candidate `mason-registry` target strings for the host OS/arch in priority order.
#[must_use]
pub const fn current_mason_targets() -> &'static [&'static str] {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        &["linux_x64_gnu", "linux_x64", "linux_x64_musl"]
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        &["linux_arm64_gnu", "linux_arm64", "linux_arm64_musl"]
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        &["darwin_x64"]
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        &["darwin_arm64", "darwin_x64"]
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        &["win_x64"]
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        &["win_arm64", "win_x64"]
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64")
    )))]
    {
        &[]
    }
}

