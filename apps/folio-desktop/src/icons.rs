//! Custom Folio SVG icons (`16x16` Zed-style) paired with `gpui_kit::assets::AllAssets`.

use std::borrow::Cow;

use folio_extensions::infrastructure::acp_registry::acp_agent_icon_file;
use folio_extensions::infrastructure::icon_theme_registry::resolve_icon_theme_disk_path;
use gpui_kit::assets::{AllAssets, IconName as LucideIcon, IconNamed};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use gpui_kit::{
    AnyElement, App, AssetSource, IntoElement as _, ObjectFit, Result, SharedString, Styled as _,
    StyledImage as _, img, px,
};

fn svg_uses_current_color(disk_path: &PathBuf) -> bool {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, bool>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(&cached) = guard.get(disk_path)
    {
        return cached;
    }
    let uses = std::fs::read_to_string(disk_path).is_ok_and(|s| s.contains("currentColor"));
    if let Ok(mut guard) = cache.lock() {
        guard.insert(disk_path.clone(), uses);
    }
    uses
}

/// Custom SVG icon identifiers bundled into `folio-desktop`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolioIcon {
    /// Google Gemini 4-point sparkle.
    Gemini,
    /// Anthropic Claude starburst.
    Claude,
    /// `OpenAI` / GPT emblem.
    OpenAi,
    /// Google Antigravity arch emblem.
    Antigravity,
    /// Linux OS emblem.
    Linux,
    /// macOS / Apple emblem.
    MacOs,
    /// Windows OS emblem.
    Windows,
    /// `skills.sh` directory emblem.
    SkillsSh,
}

impl FolioIcon {
    /// Returns the asset path used by [`FolioAssets`].
    #[must_use]
    pub const fn asset_path(self) -> &'static str {
        match self {
            Self::Gemini => "icons/folio/gemini.svg",
            Self::Claude => "icons/folio/claude.svg",
            Self::OpenAi => "icons/folio/openai.svg",
            Self::Antigravity => "icons/folio/antigravity.svg",
            Self::Linux => "icons/folio/os-linux.svg",
            Self::MacOs => "icons/folio/os-macos.svg",
            Self::Windows => "icons/folio/os-windows.svg",
            Self::SkillsSh => "icons/folio/skills-sh.svg",
        }
    }
}

impl IconNamed for FolioIcon {
    fn path(self) -> SharedString {
        SharedString::from(self.asset_path())
    }
}

/// Composite GPUI [`AssetSource`] serving Folio's custom SVGs and falling back to [`AllAssets`].
pub struct FolioAssets;

impl AssetSource for FolioAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: Option<&'static [u8]> = match path {
            "icons/folio/folio.svg" => Some(include_bytes!("../assets/icons/folio.svg")),
            "icons/folio/gemini.svg" => Some(include_bytes!("../assets/icons/gemini.svg")),
            "icons/folio/claude.svg" => Some(include_bytes!("../assets/icons/claude.svg")),
            "icons/folio/openai.svg" => Some(include_bytes!("../assets/icons/openai.svg")),
            "icons/folio/antigravity.svg" => {
                Some(include_bytes!("../assets/icons/antigravity.svg"))
            }
            "icons/folio/os-linux.svg" => Some(include_bytes!("../assets/icons/os-linux.svg")),
            "icons/folio/os-macos.svg" => Some(include_bytes!("../assets/icons/os-macos.svg")),
            "icons/folio/os-windows.svg" => Some(include_bytes!("../assets/icons/os-windows.svg")),
            "icons/folio/skills-sh.svg" => Some(include_bytes!("../assets/icons/skills-sh.svg")),
            _ => None,
        };
        if let Some(data) = bytes {
            return Ok(Some(Cow::Borrowed(data)));
        }
        if path.starts_with("icons/acp/") || path.starts_with("icons/icon-theme/") {
            type IconByteMap = HashMap<String, Option<Cow<'static, [u8]>>>;
            static DISK_ICON_CACHE: OnceLock<Mutex<IconByteMap>> = OnceLock::new();
            let cache = DISK_ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
            if let Ok(guard) = cache.lock()
                && let Some(cached) = guard.get(path)
            {
                return Ok(cached.clone());
            }
            let disk_path = if let Some(agent_id) = path
                .strip_prefix("icons/acp/")
                .and_then(|rest| rest.strip_suffix(".svg"))
            {
                acp_agent_icon_file(agent_id)
            } else {
                resolve_icon_theme_disk_path(path)
            };
            let loaded = disk_path
                .and_then(|p| std::fs::read(&p).ok())
                .map(Cow::Owned);
            if let Ok(mut guard) = cache.lock() {
                guard.insert(path.to_owned(), loaded.clone());
            }
            if loaded.is_some() {
                return Ok(loaded);
            }
        }
        AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = AllAssets.list(path)?;
        for custom in [
            "icons/folio/folio.svg",
            "icons/folio/gemini.svg",
            "icons/folio/claude.svg",
            "icons/folio/openai.svg",
            "icons/folio/antigravity.svg",
        ] {
            if custom.starts_with(path) {
                items.push(SharedString::from(custom));
            }
        }
        Ok(items)
    }
}

/// Renders the official cached ACP Registry SVG for `agent_id`, or a fallback [`FolioIcon`].
#[must_use]
pub fn acp_agent_icon_element(agent_id: &str, size_px: f32, cx: &App) -> AnyElement {
    if acp_agent_icon_file(agent_id).is_some() {
        return gpui_kit::svg()
            .path(format!("icons/acp/{agent_id}.svg"))
            .size(px(size_px))
            .text_color(cx.theme().foreground)
            .flex_shrink_0()
            .into_any_element();
    }
    let lower = agent_id.to_ascii_lowercase();
    if lower.contains("antigravity") {
        gpui_kit::svg()
            .path(FolioIcon::Antigravity.asset_path())
            .size(px(size_px))
            .text_color(cx.theme().foreground)
            .flex_shrink_0()
            .into_any_element()
    } else if lower.contains("claude") {
        gpui_kit::svg()
            .path(FolioIcon::Claude.asset_path())
            .size(px(size_px))
            .flex_shrink_0()
            .into_any_element()
    } else if lower.contains("gemini") {
        gpui_kit::svg()
            .path(FolioIcon::Gemini.asset_path())
            .size(px(size_px))
            .flex_shrink_0()
            .into_any_element()
    } else if lower.contains("codex") || lower.contains("openai") {
        gpui_kit::svg()
            .path(FolioIcon::OpenAi.asset_path())
            .size(px(size_px))
            .text_color(cx.theme().foreground)
            .flex_shrink_0()
            .into_any_element()
    } else {
        Icon::new(LucideIcon::Bot)
            .xsmall()
            .text_color(cx.theme().muted_foreground)
            .into_any_element()
    }
}

/// Renders an SVG icon from an installed Zed Icon Theme.
///
/// Uses `gpui_kit::img` for full-color SVGs and falls back to tinted `gpui_kit::svg`
/// when the SVG relies on `currentColor`.
#[must_use]
pub fn icon_theme_svg_element(asset_path: &str, size_px: f32, cx: &App) -> AnyElement {
    if let Some(disk_path) = resolve_icon_theme_disk_path(asset_path) {
        if svg_uses_current_color(&disk_path) {
            return gpui_kit::svg()
                .path(SharedString::from(asset_path.to_owned()))
                .size(px(size_px))
                .text_color(cx.theme().muted_foreground)
                .flex_shrink_0()
                .into_any_element();
        }
        return img(disk_path)
            .w(px(size_px))
            .h(px(size_px))
            .object_fit(ObjectFit::Contain)
            .flex_shrink_0()
            .into_any_element();
    }
    gpui_kit::svg()
        .path(SharedString::from(asset_path.to_owned()))
        .size(px(size_px))
        .text_color(cx.theme().muted_foreground)
        .flex_shrink_0()
        .into_any_element()
}
