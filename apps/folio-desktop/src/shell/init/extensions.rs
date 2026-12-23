//! Extensions, themes, LSP, and document-engine catalog bootstrap for [`FolioShell`].

use std::collections::{BTreeMap, BTreeSet, HashMap};

use folio_extensions::infrastructure::design_registry::{
    DesignLibraryPackage, load_cached_design_catalog,
};
use folio_extensions::infrastructure::font_registry::{
    FontCatalogEntry, list_installed_folio_fonts, load_cached_font_catalog,
};
use folio_extensions::infrastructure::engine_registry::{
    EngineRegistryPackage, EngineToolchainManifest, ResolvedEngineToolchain,
    list_installed_engine_versions, load_cached_engine_catalog, resolve_active_engine,
};
use folio_extensions::infrastructure::icon_theme_registry::{
    InstalledIconThemeVariant, LoadedIconTheme, ZedIconThemeExtension,
    discover_installed_icon_theme_ids, list_installed_icon_theme_variants,
    load_cached_icon_theme_registry, load_installed_icon_theme,
};
use folio_extensions::infrastructure::lsp_registry::{
    LspRegistryPackage, discover_installed_lsp_names, discover_installed_lsp_versions,
    load_cached_lsp_registry,
};
use folio_extensions::infrastructure::theme_registry::{
    ZedThemeExtension, discover_installed_theme_ids, load_cached_theme_registry,
};
use folio_settings::config::FolioConfig;
use gpui_kit::component::ThemeMode;
use gpui_kit::component::input::InputState;
use gpui_kit::{Context, Entity, Subscription, Window};

use super::inputs::bind_filter_input;
use crate::extensions::themes::user_themes_dir;
use crate::shell::FolioShell;

pub(super) struct ExtensionsBootstrap {
    pub lsp_registry: Vec<LspRegistryPackage>,
    pub installed_lsp_names: BTreeSet<String>,
    pub installed_lsp_versions: BTreeMap<String, String>,
    pub lsp_filter_input: Entity<InputState>,
    pub lsp_filter_sub: Subscription,

    pub engine_catalog: Vec<EngineRegistryPackage>,
    pub engine_resolved_cache: HashMap<String, Option<ResolvedEngineToolchain>>,
    pub engine_installed_versions_cache: HashMap<String, Vec<EngineToolchainManifest>>,
    pub engine_filter_input: Entity<InputState>,
    pub engine_filter_sub: Subscription,

    pub icon_theme_registry: Vec<ZedIconThemeExtension>,
    pub installed_icon_theme_ids: BTreeSet<String>,
    pub installed_icon_variants: Vec<InstalledIconThemeVariant>,
    pub active_icon_theme: Option<LoadedIconTheme>,
    pub icon_theme_filter_input: Entity<InputState>,
    pub icon_theme_filter_sub: Subscription,

    pub theme_registry: Vec<ZedThemeExtension>,
    pub installed_theme_ids: BTreeSet<String>,
    pub theme_filter_input: Entity<InputState>,
    pub theme_filter_sub: Subscription,

    pub design_catalog: Vec<DesignLibraryPackage>,
    pub design_filter_input: Entity<InputState>,
    pub design_filter_sub: Subscription,

    pub font_catalog: Vec<FontCatalogEntry>,
    pub installed_font_ids: BTreeSet<String>,
    pub font_catalog_filter_input: Entity<InputState>,
    pub font_catalog_filter_sub: Subscription,
}

impl ExtensionsBootstrap {
    pub(super) fn load(
        config: &FolioConfig,
        theme_mode: ThemeMode,
        window: &mut Window,
        cx: &mut Context<FolioShell>,
    ) -> Self {
        let lsp_registry = load_cached_lsp_registry();
        let installed_lsp_names = discover_installed_lsp_names(&lsp_registry);
        let installed_lsp_versions = discover_installed_lsp_versions();
        let (lsp_filter_input, lsp_filter_sub) =
            bind_filter_input("Search language servers…", window, cx, |this, val| {
                this.lsp_filter = val;
            });

        let engine_catalog = load_cached_engine_catalog();
        let mut engine_resolved_cache = HashMap::with_capacity(engine_catalog.len());
        let mut engine_installed_versions_cache = HashMap::with_capacity(engine_catalog.len());
        for pkg in &engine_catalog {
            let cfg = config.engines.get(&pkg.id);
            let resolved = resolve_active_engine(
                &pkg.id,
                cfg.and_then(|c| c.active_version.as_deref()),
                cfg.and_then(|c| c.custom_binary.as_deref()),
            );
            let versions = list_installed_engine_versions(&pkg.id);
            engine_resolved_cache.insert(pkg.id.clone(), resolved);
            engine_installed_versions_cache.insert(pkg.id.clone(), versions);
        }
        let (engine_filter_input, engine_filter_sub) =
            bind_filter_input("Search document engines…", window, cx, |this, val| {
                this.engine_filter = val;
            });

        let icon_theme_registry = load_cached_icon_theme_registry();
        let installed_icon_theme_ids = discover_installed_icon_theme_ids();
        let installed_icon_variants = list_installed_icon_theme_variants();
        let active_icon_theme = config.general.icon_theme.as_deref().and_then(|id| {
            load_installed_icon_theme(
                id,
                config.general.icon_theme_variant.as_deref(),
                theme_mode == ThemeMode::Dark,
            )
        });
        let (icon_theme_filter_input, icon_theme_filter_sub) =
            bind_filter_input("Search icon themes…", window, cx, |this, val| {
                this.icon_theme_filter = val;
            });

        let theme_registry = load_cached_theme_registry();
        let installed_theme_ids = discover_installed_theme_ids(&user_themes_dir());
        let (theme_filter_input, theme_filter_sub) =
            bind_filter_input("Search Zed themes…", window, cx, |this, val| {
                this.theme_filter = val;
            });

        let design_catalog = load_cached_design_catalog();
        let (design_filter_input, design_filter_sub) =
            bind_filter_input("Search Folio Designs…", window, cx, |this, val| {
                this.pdf_studio.design_filter = val;
            });

        let font_catalog = load_cached_font_catalog();
        let installed_font_ids = list_installed_folio_fonts();
        let (font_catalog_filter_input, font_catalog_filter_sub) =
            bind_filter_input("Search Fontsource fonts…", window, cx, |this, val| {
                this.font_catalog_filter = val;
            });

        Self {
            lsp_registry,
            installed_lsp_names,
            installed_lsp_versions,
            lsp_filter_input,
            lsp_filter_sub,
            engine_catalog,
            engine_resolved_cache,
            engine_installed_versions_cache,
            engine_filter_input,
            engine_filter_sub,
            icon_theme_registry,
            installed_icon_theme_ids,
            installed_icon_variants,
            active_icon_theme,
            icon_theme_filter_input,
            icon_theme_filter_sub,
            theme_registry,
            installed_theme_ids,
            theme_filter_input,
            theme_filter_sub,
            design_catalog,
            design_filter_input,
            design_filter_sub,
            font_catalog,
            installed_font_ids,
            font_catalog_filter_input,
            font_catalog_filter_sub,
        }
    }
}
