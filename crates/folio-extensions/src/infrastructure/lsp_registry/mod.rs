//! Official Language Server registry client backed by `mason-org/mason-registry`.
//!
//! Fetches and caches `registry.json.zip` from GitHub Releases, filters LSP
//! packages, and installs/resolves binaries for Linux, macOS, and Windows.

mod cache;
mod installer;
mod models;

pub use cache::{fetch_lsp_registry, load_cached_lsp_registry, lsp_install_root, lsp_registry_cache_path};
pub use installer::{
    discover_installed_lsp_names, discover_installed_lsp_versions, install_lsp_package,
    preferred_lsp_names_for_extension, resolve_lsp_command, uninstall_lsp_package,
};
pub use models::*;


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mason_registry_lsp_packages_and_maps_extensions() {
        let sample = r#"[
            {
                "name": "tinymist",
                "description": "Typst LSP",
                "languages": ["Typst"],
                "categories": ["LSP"],
                "source": {
                    "id": "pkg:github/Myriad-Dreamin/tinymist@v0.15.14",
                    "asset": [
                        { "target": "linux_x64_gnu", "file": "tinymist-linux-x64" },
                        { "target": "darwin_arm64", "file": "tinymist-darwin-arm64" },
                        { "target": "win_x64", "file": "tinymist-win32-x64.exe" }
                    ]
                },
                "bin": { "tinymist": "{{source.asset.file}}" }
            },
            {
                "name": "stylua",
                "categories": ["Formatter"],
                "source": { "id": "pkg:github/JohnnyMorganz/StyLua@v2.0.0" }
            }
        ]"#;
        let pkgs: Vec<LspRegistryPackage> =
            serde_json::from_str(sample).unwrap_or_else(|e| panic!("parse sample: {e}"));
        let lsps: Vec<_> = pkgs
            .into_iter()
            .filter(|p| p.categories.iter().any(|c| c.eq_ignore_ascii_case("LSP")))
            .collect();
        assert_eq!(lsps.len(), 1);
        assert_eq!(lsps[0].name, "tinymist");
        assert_eq!(lsps[0].version().as_deref(), Some("v0.15.14"));
        assert_eq!(lsps[0].source_ecosystem(), "GitHub");
        let support = lsps[0].platform_support();
        assert!(support.linux && support.macos && support.windows);
        assert!(support.x64 && support.arm64);
        assert!(!support.universal);
        assert_eq!(preferred_lsp_names_for_extension("typ"), &["tinymist"]);
        assert_eq!(preferred_lsp_names_for_extension("md"), &["marksman"]);
    }
}
