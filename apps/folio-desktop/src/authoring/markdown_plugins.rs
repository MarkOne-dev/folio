//! Native GPUI Markdown plugins for LaTeX math (`$...$`, `$$...$$`) and Mermaid diagrams.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::text::{
    InlineElement, InlineRenderContext, MarkdownExtensions, MarkdownNode, MarkdownParseContext,
    MarkdownPlugin, markdown_ast,
};
use gpui_kit::{
    App, Hsla, Image, ImageFormat, ImageSource, IntoElement, ParentElement as _, Styled as _,
    Window, div, img, px,
};
use latex_rust::{Color as MathColor, Dim, MathFont, MathStyle, PngBackground, PngOptions};

const MAX_CACHE_ENTRIES: usize = 512;

#[derive(Clone)]
struct CachedSvg {
    image: Arc<Image>,
    width_px: f32,
    height_px: f32,
    baseline_px: f32,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct MathCacheKey {
    source_hash: u64,
    display: bool,
    em_size_bits: u32,
    rgba: u32,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct MermaidCacheKey {
    source_hash: u64,
    dark: bool,
}

static MATH_FONT: OnceLock<Option<MathFont>> = OnceLock::new();
static MATH_CACHE: OnceLock<Mutex<HashMap<MathCacheKey, Option<CachedSvg>>>> = OnceLock::new();
static MERMAID_RENDERER: OnceLock<crabmaid::Renderer> = OnceLock::new();
static MERMAID_CACHE: OnceLock<Mutex<HashMap<MermaidCacheKey, Option<CachedSvg>>>> = OnceLock::new();

fn hash_str(value: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn hsla_to_rgba_u32(color: Hsla) -> (MathColor, u32) {
    let rgb = color.to_rgb();
    let to_u8 = |channel: f32| -> u8 {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            (channel.clamp(0.0, 1.0) * 255.0).round() as u8
        }
    };
    let r = to_u8(rgb.r);
    let g = to_u8(rgb.g);
    let b = to_u8(rgb.b);
    let a = to_u8(rgb.a);
    let packed = u32::from_be_bytes([r, g, b, a]);
    (MathColor::rgb(r, g, b), packed)
}

fn dim_to_f32(dim: &Dim) -> f32 {
    f32::from_bits(dim.to_ieee32_bits()).max(0.0)
}

fn render_math_cached(source: &str, display: bool, em_size: f32, color: Hsla) -> Option<CachedSvg> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return None;
    }

    let font = MATH_FONT
        .get_or_init(|| MathFont::stix_two_math().ok())
        .as_ref()?;
    let (math_color, rgba) = hsla_to_rgba_u32(color);
    let clamped_em = em_size.clamp(8.0, 72.0);
    let key = MathCacheKey {
        source_hash: hash_str(trimmed),
        display,
        em_size_bits: clamped_em.to_bits(),
        rgba,
    };

    let cache = MATH_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(hit) = guard.get(&key)
    {
        return hit.clone();
    }

    let rendered = render_math_uncached(trimmed, display, clamped_em, math_color, font);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= MAX_CACHE_ENTRIES {
            guard.clear();
        }
        guard.insert(key, rendered.clone());
    }
    rendered
}

fn render_math_uncached(
    source: &str,
    display: bool,
    em_size: f32,
    color: MathColor,
    font: &MathFont,
) -> Option<CachedSvg> {
    let ast = latex_rust::parse(source).ok()?;
    let style = if display {
        MathStyle::Display
    } else {
        MathStyle::Text
    };
    let em_dim = Dim::from_ieee32_bits(em_size.to_bits());
    let boxed = latex_rust::layout_with_em_size_pt(&ast, font, style, &em_dim).ok()?;
    let options = PngOptions {
        font_size_pt: em_dim.clone(),
        dpi: Dim::from_i64(144),
        color,
        background: PngBackground::Transparent,
        display,
    };
    let png = latex_rust::render_png(&boxed, font, &options).ok()?;
    let width_px = dim_to_f32(&(&boxed.width * &em_dim)).ceil().max(1.0);
    let height_px = dim_to_f32(&((&boxed.height + &boxed.depth) * &em_dim))
        .ceil()
        .max(1.0);
    let baseline_px =
        dim_to_f32(&(&boxed.height * &em_dim)).clamp(0.0, (height_px - 0.01).max(0.0));
    Some(CachedSvg {
        image: Arc::new(Image::from_bytes(ImageFormat::Png, png)),
        width_px,
        height_px,
        baseline_px,
    })
}

fn render_mermaid_cached(source: &str, dark: bool) -> Option<CachedSvg> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return None;
    }

    let key = MermaidCacheKey {
        source_hash: hash_str(trimmed),
        dark,
    };
    let cache = MERMAID_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(hit) = guard.get(&key)
    {
        return hit.clone();
    }

    let renderer = MERMAID_RENDERER.get_or_init(crabmaid::Renderer::default);
    let options = crabmaid::RenderOptions {
        theme: Some(if dark { "dark" } else { "default" }.to_owned()),
        color_scheme: Some(if dark {
            crabmaid::ColorScheme::Dark
        } else {
            crabmaid::ColorScheme::Light
        }),
        text: crabmaid::TextMode::Paths,
        ..Default::default()
    };
    let svg_entry = renderer.render(trimmed, &options).ok().map(|out| {
        #[expect(clippy::cast_possible_truncation)]
        let width_px = (out.width as f32).max(1.0);
        #[expect(clippy::cast_possible_truncation)]
        let height_px = (out.height as f32).max(1.0);
        CachedSvg {
            image: Arc::new(Image::from_bytes(ImageFormat::Svg, out.svg.into_bytes())),
            width_px,
            height_px,
            baseline_px: height_px,
        }
    });

    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= MAX_CACHE_ENTRIES {
            guard.clear();
        }
        guard.insert(key, svg_entry.clone());
    }
    svg_entry
}

/// Renders inline `$...$` LaTeX math expressions inside `TextView::markdown`.
struct InlineMathPlugin;

impl MarkdownPlugin for InlineMathPlugin {
    fn name(&self) -> &'static str {
        "folio-inline-math"
    }

    fn parse(&self, node: &markdown_ast::Node, _cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let markdown_ast::Node::InlineMath(math) = node else {
            return None;
        };
        let literal = format!("${}$", math.value);
        Some(
            MarkdownNode::new(self.name(), math.value.clone())
                .text(literal.clone())
                .markdown(literal),
        )
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<InlineElement> {
        let latex = node.data::<String>()?;
        let font_size = f32::from(context.font_size());
        let color = context.text_style().color;
        let cached = render_math_cached(latex, false, font_size, color)?;
        let element = img(ImageSource::Image(cached.image))
            .w(px(cached.width_px))
            .h(px(cached.height_px))
            .flex_shrink_0();
        Some(InlineElement::new(element).with_baseline(px(cached.baseline_px)))
    }
}

/// Renders block `$$...$$` LaTeX math expressions inside `TextView::markdown`.
struct DisplayMathPlugin;

impl MarkdownPlugin for DisplayMathPlugin {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &'static str {
        "folio-display-math"
    }

    fn parse(&self, node: &markdown_ast::Node, _cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let markdown_ast::Node::Math(math) = node else {
            return None;
        };
        let literal = format!("$$\n{}\n$$", math.value);
        Some(
            MarkdownNode::new(self.name(), math.value.clone())
                .text(literal.clone())
                .markdown(literal),
        )
    }

    fn render(&self, node: &MarkdownNode, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(latex) = node.data::<String>() else {
            return div().into_any_element();
        };
        let Some(cached) = render_math_cached(latex, true, 16.0, cx.theme().foreground) else {
            return div()
                .w_full()
                .rounded_md()
                .bg(cx.theme().muted)
                .px_3()
                .py_2()
                .text_sm()
                .text_color(cx.theme().foreground)
                .child(node.as_text().to_owned())
                .into_any_element();
        };

        div()
            .w_full()
            .flex()
            .justify_center()
            .py_2()
            .overflow_x_hidden()
            .child(
                img(ImageSource::Image(cached.image))
                    .w(px(cached.width_px))
                    .h(px(cached.height_px))
                    .max_w_full(),
            )
            .into_any_element()
    }
}

/// Renders fenced ```` ```mermaid ```` diagram blocks inside `TextView::markdown`.
struct MermaidPlugin;

impl MarkdownPlugin for MermaidPlugin {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &'static str {
        "folio-mermaid"
    }

    fn parse(&self, node: &markdown_ast::Node, _cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let markdown_ast::Node::Code(code) = node else {
            return None;
        };
        let is_mermaid = code
            .lang
            .as_deref()
            .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"));
        if !is_mermaid {
            return None;
        }
        let literal = format!("```mermaid\n{}\n```", code.value);
        Some(
            MarkdownNode::new(self.name(), code.value.clone())
                .text(literal.clone())
                .markdown(literal),
        )
    }

    fn render(&self, node: &MarkdownNode, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(source) = node.data::<String>() else {
            return div().into_any_element();
        };
        let Some(cached) = render_mermaid_cached(source, cx.theme().is_dark()) else {
            return div()
                .w_full()
                .rounded_md()
                .bg(cx.theme().muted)
                .px_3()
                .py_2()
                .text_sm()
                .text_color(cx.theme().foreground)
                .child(source.clone())
                .into_any_element();
        };

        div()
            .w_full()
            .flex()
            .justify_center()
            .py_2()
            .child(
                img(ImageSource::Image(cached.image))
                    .w(px(cached.width_px))
                    .h(px(cached.height_px))
                    .max_w_full(),
            )
            .into_any_element()
    }
}

/// Returns Folio's advanced Markdown extensions (LaTeX math, Mermaid diagrams, frontmatter).
#[must_use]
pub fn folio_markdown_extensions() -> MarkdownExtensions {
    MarkdownExtensions::default()
        .parser_revision(1)
        .frontmatter()
        .plugin(InlineMathPlugin)
        .plugin(DisplayMathPlugin)
        .plugin(MermaidPlugin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_quantum_latex_math_to_svg() {
        let inline_ket = render_math_cached(r"\lvert 0 \rangle", false, 14.0, Hsla::black());
        assert!(inline_ket.is_some(), "expected inline ket formula to render");

        let Some(display_psi) = render_math_cached(
            r"\lvert \psi \rangle = \alpha\lvert 0 \rangle + \beta\lvert 1 \rangle",
            true,
            16.0,
            Hsla::white(),
        ) else {
            panic!("expected display psi formula to render");
        };
        assert!(display_psi.width_px > 10.0);
        assert!(display_psi.height_px > 5.0);

        let amplitudes =
            render_math_cached(r"|\alpha|^2 + |\beta|^2 = 1", false, 14.0, Hsla::black());
        assert!(amplitudes.is_some(), "expected amplitude formula to render");

        let Some(power) = render_math_cached("2^n", false, 14.0, Hsla::white()) else {
            panic!("expected 2^n to render");
        };
        assert!(power.width_px > 5.0);
        assert!(power.height_px > 5.0);
    }

    #[test]
    fn invalid_math_returns_none_for_literal_fallback() {
        let invalid = render_math_cached(r"\frac{1", false, 14.0, Hsla::black());
        assert!(invalid.is_none());
    }

    #[test]
    fn renders_mermaid_diagram_to_svg() {
        let Some(diagram) = render_mermaid_cached("graph TD\n  A[Start] --> B[End]", true) else {
            panic!("expected mermaid diagram to render");
        };
        assert!(diagram.width_px > 10.0);
        assert!(diagram.height_px > 10.0);
    }
}
