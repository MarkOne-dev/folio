//! Custom Folio SVG icons (`16x16` Zed-style) paired with `gpui_kit::assets::AllAssets`.

use std::borrow::Cow;

use gpui_kit::assets::{AllAssets, IconNamed};
use gpui_kit::{AssetSource, Result, SharedString};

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
            "icons/folio/gemini.svg" => Some(include_bytes!("../assets/icons/gemini.svg")),
            "icons/folio/claude.svg" => Some(include_bytes!("../assets/icons/claude.svg")),
            "icons/folio/openai.svg" => Some(include_bytes!("../assets/icons/openai.svg")),
            "icons/folio/antigravity.svg" => {
                Some(include_bytes!("../assets/icons/antigravity.svg"))
            }
            _ => None,
        };
        if let Some(data) = bytes {
            return Ok(Some(Cow::Borrowed(data)));
        }
        AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = AllAssets.list(path)?;
        for custom in [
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
