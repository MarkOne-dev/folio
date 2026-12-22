//! Reusable SVG Stroke Draw ("dash-array") renderer using GPUI's native `PathBuilder`.
//!
//! Single-source-of-truth: parses `<path d="...">` geometry (including `A` arcs) directly
//! from the embedded SVG asset and strokes it with `LineCap::Round` / `LineJoin::Round`.

use gpui_kit::gpui::{
    AnyElement, Hsla, IntoElement as _, LineCap, LineJoin, ParentElement as _, PathBuilder,
    PathStyle, Pixels, Point, StrokeOptions, Styled as _, Window, canvas, div, point, px,
};

/// Embedded Folio SVG icon shared with [`crate::icons::FolioAssets`].
pub(crate) const FOLIO_LOGO_SVG: &str = include_str!("../assets/icons/folio.svg");

/// Smooth cubic ease-in-out curve for `t` in `0.0..=1.0`.
pub(crate) fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum SvgCmd {
    Move(f32, f32),
    Line(f32, f32),
    Arc {
        rx: f32,
        ry: f32,
        x_rot: f32,
        large_arc: bool,
        sweep: bool,
        x: f32,
        y: f32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SvgSubpath {
    cmds: Vec<SvgCmd>,
    norm_len: f32,
}

/// Parses `<path d="...">` commands from `svg_src`, normalized to `0.0..=1.0`.
pub(crate) fn parse_svg_subpaths(svg_src: &str, viewbox_size: f32) -> Vec<SvgSubpath> {
    let scale = if viewbox_size > 0.0 {
        1.0 / viewbox_size
    } else {
        1.0
    };
    let mut out = Vec::new();
    let mut rest = svg_src;
    while let Some(idx) = rest.find("d=\"") {
        rest = &rest[idx + 3..];
        let Some(end) = rest.find('"') else {
            break;
        };
        let d = &rest[..end];
        rest = &rest[end + 1..];
        if let Some(sub) = parse_path_data(d, scale) {
            out.push(sub);
        }
    }
    out
}

fn parse_path_data(d: &str, scale: f32) -> Option<SvgSubpath> {
    let tokens = tokenize_svg_path(d);
    let mut cmds = Vec::new();
    let mut cursor = (0.0_f32, 0.0_f32);
    let mut start = (0.0_f32, 0.0_f32);
    let mut norm_len = 0.0_f32;
    let mut i = 0;

    while i < tokens.len() {
        let cmd = tokens[i];
        i += 1;
        match cmd {
            "M" | "m" => {
                if let Some((nx, ny, next_i)) = read_pair(&tokens, i, cmd == "m", cursor) {
                    cursor = (nx, ny);
                    start = cursor;
                    cmds.push(SvgCmd::Move(cursor.0 * scale, cursor.1 * scale));
                    i = next_i;
                }
            }
            "L" | "l" => {
                if let Some((nx, ny, next_i)) = read_pair(&tokens, i, cmd == "l", cursor) {
                    norm_len += (nx - cursor.0).hypot(ny - cursor.1) * scale;
                    cursor = (nx, ny);
                    cmds.push(SvgCmd::Line(cursor.0 * scale, cursor.1 * scale));
                    i = next_i;
                }
            }
            "H" | "h" => {
                if let Some(v) = tokens.get(i).and_then(|s| s.parse::<f32>().ok()) {
                    let nx = if cmd == "h" { cursor.0 + v } else { v };
                    norm_len += (nx - cursor.0).abs() * scale;
                    cursor.0 = nx;
                    cmds.push(SvgCmd::Line(cursor.0 * scale, cursor.1 * scale));
                    i += 1;
                }
            }
            "V" | "v" => {
                if let Some(v) = tokens.get(i).and_then(|s| s.parse::<f32>().ok()) {
                    let ny = if cmd == "v" { cursor.1 + v } else { v };
                    norm_len += (ny - cursor.1).abs() * scale;
                    cursor.1 = ny;
                    cmds.push(SvgCmd::Line(cursor.0 * scale, cursor.1 * scale));
                    i += 1;
                }
            }
            "A" | "a" => {
                if i + 6 < tokens.len()
                    && let (Ok(rx), Ok(ry), Ok(x_rot), Ok(la), Ok(sw), Ok(x), Ok(y)) = (
                        tokens[i].parse::<f32>(),
                        tokens[i + 1].parse::<f32>(),
                        tokens[i + 2].parse::<f32>(),
                        tokens[i + 3].parse::<u8>(),
                        tokens[i + 4].parse::<u8>(),
                        tokens[i + 5].parse::<f32>(),
                        tokens[i + 6].parse::<f32>(),
                    )
                {
                    let (nx, ny) = if cmd == "a" {
                        (cursor.0 + x, cursor.1 + y)
                    } else {
                        (x, y)
                    };
                    let chord = (nx - cursor.0).hypot(ny - cursor.1);
                    norm_len += chord * 1.15 * scale;
                    cursor = (nx, ny);
                    cmds.push(SvgCmd::Arc {
                        rx: rx * scale,
                        ry: ry * scale,
                        x_rot,
                        large_arc: la != 0,
                        sweep: sw != 0,
                        x: cursor.0 * scale,
                        y: cursor.1 * scale,
                    });
                    i += 7;
                }
            }
            "Z" | "z" => {
                norm_len += (start.0 - cursor.0).hypot(start.1 - cursor.1) * scale;
                cursor = start;
                cmds.push(SvgCmd::Line(start.0 * scale, start.1 * scale));
            }
            _ => {}
        }
    }
    (cmds.len() >= 2).then_some(SvgSubpath { cmds, norm_len })
}

fn read_pair(tokens: &[&str], idx: usize, rel: bool, cursor: (f32, f32)) -> Option<(f32, f32, usize)> {
    let x = tokens.get(idx)?.parse::<f32>().ok()?;
    let y = tokens.get(idx + 1)?.parse::<f32>().ok()?;
    let pt = if rel {
        (cursor.0 + x, cursor.1 + y)
    } else {
        (x, y)
    };
    Some((pt.0, pt.1, idx + 2))
}

fn tokenize_svg_path(d: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let bytes = d.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || b == b',' {
            i += 1;
        } else if b.is_ascii_alphabetic() {
            tokens.push(&d[i..=i]);
            i += 1;
        } else {
            let start = i;
            if b == b'-' || b == b'+' {
                i += 1;
            }
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            if i > start {
                tokens.push(&d[start..i]);
            } else {
                i += 1;
            }
        }
    }
    tokens
}

/// Renders an SVG icon using GPUI's native `dash_array` + `arc_to` Stroke Draw animation.
pub(crate) fn render_svg_stroke_draw(
    svg_src: &'static str,
    viewbox_size: f32,
    progress: f32,
    size_px: f32,
    stroke_px: f32,
    primary: Hsla,
) -> AnyElement {
    let p = progress.clamp(0.0, 1.0);
    div()
        .size(px(size_px))
        .child(
            canvas(
                |bounds, _, _| bounds,
                move |bounds, _, window, _| {
                    let subpaths = parse_svg_subpaths(svg_src, viewbox_size);
                    let to_pt = |x: f32, y: f32| -> Point<Pixels> {
                        point(
                            bounds.origin.x + bounds.size.width * x,
                            bounds.origin.y + bounds.size.height * y,
                        )
                    };
                    // 1. Faint ghost base with exact rounded corners
                    for sub in &subpaths {
                        paint_subpath(
                            sub,
                            stroke_px,
                            None,
                            primary.opacity(0.16),
                            bounds.size.width,
                            to_pt,
                            window,
                        );
                    }

                    // 2. Sequential Stroke Draw reveal using native dash_array
                    let w_f32 = f32::from(bounds.size.width);
                    let total_norm: f32 = subpaths.iter().map(|s| s.norm_len).sum();
                    let mut remaining = p * total_norm * w_f32;
                    for sub in &subpaths {
                        if remaining <= 0.5 {
                            break;
                        }
                        let sub_px = sub.norm_len * w_f32;
                        let dash = if remaining < sub_px {
                            Some([px(remaining), px(sub_px + 24.0)])
                        } else {
                            None
                        };
                        paint_subpath(
                            sub,
                            stroke_px,
                            dash,
                            primary,
                            bounds.size.width,
                            to_pt,
                            window,
                        );
                        remaining -= sub_px;
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

fn paint_subpath(
    sub: &SvgSubpath,
    stroke_px: f32,
    dash: Option<[Pixels; 2]>,
    color: Hsla,
    width_px: Pixels,
    to_pt: impl Fn(f32, f32) -> Point<Pixels>,
    window: &mut Window,
) {
    let style = PathStyle::Stroke(StrokeOptions {
        line_width: stroke_px,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: 4.0,
    });
    let mut builder = PathBuilder::default().with_style(style);
    if let Some(d) = dash.as_ref() {
        builder = builder.dash_array(d);
    }
    for &cmd in &sub.cmds {
        match cmd {
            SvgCmd::Move(x, y) => builder.move_to(to_pt(x, y)),
            SvgCmd::Line(x, y) => builder.line_to(to_pt(x, y)),
            SvgCmd::Arc {
                rx,
                ry,
                x_rot,
                large_arc,
                sweep,
                x,
                y,
            } => builder.arc_to(
                point(width_px * rx, width_px * ry),
                px(x_rot),
                large_arc,
                sweep,
                to_pt(x, y),
            ),
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::{FOLIO_LOGO_SVG, ease_in_out_cubic, parse_svg_subpaths};

    #[test]
    fn parses_folio_svg_into_five_subpaths_with_arcs() {
        let subpaths = parse_svg_subpaths(FOLIO_LOGO_SVG, 24.0);
        assert_eq!(subpaths.len(), 5);
        for sub in &subpaths {
            assert!(sub.norm_len > 0.0);
        }
    }

    #[test]
    fn ease_in_out_cubic_preserves_endpoints_and_midpoint() {
        assert!((ease_in_out_cubic(0.0) - 0.0).abs() < f32::EPSILON);
        assert!((ease_in_out_cubic(0.5) - 0.5).abs() < f32::EPSILON);
        assert!((ease_in_out_cubic(1.0) - 1.0).abs() < f32::EPSILON);
    }
}
