//! On-demand single-page PDF rasterization via Poppler (`pdfinfo` + `pdftoppm`).
//!
//! Keeps memory bounded to only the visible viewport pages, even for 1,000+ page documents.

use folio_kernel::CoreError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static PDF_SEQ: AtomicU64 = AtomicU64::new(1);

/// RAII handle to a temporary compiled PDF file on disk.
#[derive(Debug)]
pub struct TempPdfFile {
    path: PathBuf,
}

impl TempPdfFile {
    /// Writes `bytes` into a unique temporary `.pdf` file cleaned up on drop.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::EngineFailure`] if writing the temporary file fails.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CoreError> {
        let seq = PDF_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "folio-pdf-studio-{}-{seq}.pdf",
            std::process::id()
        ));
        fs::write(&path, bytes).map_err(|err| CoreError::EngineFailure {
            engine: "pdf".to_owned(),
            reason: format!("Failed to stage temporary PDF: {err}"),
        })?;
        Ok(Self { path })
    }

    /// Returns the filesystem path to the temporary PDF.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempPdfFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

struct TempRasterDir {
    path: PathBuf,
}

impl TempRasterDir {
    fn new() -> Result<Self, CoreError> {
        let seq = PDF_SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("folio-raster-{}-{seq}", std::process::id()));
        fs::create_dir_all(&path).map_err(|err| CoreError::EngineFailure {
            engine: "pdf".to_owned(),
            reason: format!("Failed to create temporary raster directory: {err}"),
        })?;
        Ok(Self { path })
    }
}

impl Drop for TempRasterDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Lightweight PDF document metadata extracted without rasterizing pages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PdfMetadata {
    /// Total number of pages in the PDF.
    pub page_count: usize,
    /// Page width in typographic points (`72pt = 1in`).
    pub width_pt: f32,
    /// Page height in typographic points (`72pt = 1in`).
    pub height_pt: f32,
}

/// Returns page count and page dimensions of `pdf_path` without rasterizing any pages.
///
/// # Errors
///
/// Returns [`CoreError::EngineFailure`] if `pdfinfo` is unavailable or fails.
pub fn inspect_pdf_metadata(pdf_path: &Path) -> Result<PdfMetadata, CoreError> {
    let output = Command::new("pdfinfo")
        .arg(pdf_path)
        .output()
        .map_err(|err| CoreError::EngineFailure {
            engine: "pdfinfo".to_owned(),
            reason: format!("Failed to execute pdfinfo: {err}"),
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(CoreError::EngineFailure {
            engine: "pdfinfo".to_owned(),
            reason: if stderr.is_empty() {
                format!("pdfinfo exited with {}", output.status)
            } else {
                stderr
            },
        });
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let page_count = parse_pdfinfo_page_count(&stdout).ok_or_else(|| CoreError::EngineFailure {
        engine: "pdfinfo".to_owned(),
        reason: "Could not determine page count from pdfinfo output".to_owned(),
    })?;
    let (width_pt, height_pt) = parse_pdfinfo_page_size(&stdout).unwrap_or((595.28, 841.89));
    Ok(PdfMetadata {
        page_count,
        width_pt,
        height_pt,
    })
}

/// Returns the total page count of `pdf_path` without rasterizing any pages.
///
/// # Errors
///
/// Returns [`CoreError::EngineFailure`] if `pdfinfo` is unavailable or fails.
pub fn inspect_pdf_page_count(pdf_path: &Path) -> Result<usize, CoreError> {
    Ok(inspect_pdf_metadata(pdf_path)?.page_count)
}

/// Rasterizes a single `0`-indexed page from `pdf_path` at `dpi` into PNG bytes.
///
/// # Errors
///
/// Returns [`CoreError::EngineFailure`] if `pdftoppm` fails or produces no output.
pub fn rasterize_pdf_page_png(
    pdf_path: &Path,
    page_index_0: usize,
    dpi: u16,
) -> Result<Vec<u8>, CoreError> {
    let work = TempRasterDir::new()?;
    let prefix = work.path.join("page");
    let page_1 = page_index_0.saturating_add(1).to_string();
    let dpi_str = dpi.clamp(72, 288).to_string();

    let output = Command::new("pdftoppm")
        .arg("-png")
        .arg("-r")
        .arg(&dpi_str)
        .arg("-singlefile")
        .arg("-f")
        .arg(&page_1)
        .arg("-l")
        .arg(&page_1)
        .arg(pdf_path)
        .arg(&prefix)
        .output()
        .map_err(|err| CoreError::EngineFailure {
            engine: "pdftoppm".to_owned(),
            reason: format!("Failed to execute pdftoppm: {err}"),
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(CoreError::EngineFailure {
            engine: "pdftoppm".to_owned(),
            reason: if stderr.is_empty() {
                format!("pdftoppm exited with {}", output.status)
            } else {
                stderr
            },
        });
    }

    let png_path = work.path.join("page.png");
    fs::read(&png_path).map_err(|err| CoreError::EngineFailure {
        engine: "pdftoppm".to_owned(),
        reason: format!("Failed to read rasterized page PNG: {err}"),
    })
}

/// A single word bounding box extracted from a PDF page in typographic points (`72pt = 1in`).
#[derive(Debug, Clone, PartialEq)]
pub struct PdfTextWord {
    /// Word text content.
    pub text: String,
    /// Left edge in typographic points.
    pub x_min: f32,
    /// Top edge in typographic points.
    pub y_min: f32,
    /// Right edge in typographic points.
    pub x_max: f32,
    /// Bottom edge in typographic points.
    pub y_max: f32,
    /// `0`-based line index on the page (used to preserve line breaks when copying).
    pub line_idx: usize,
}

/// Selectable text geometry for a single PDF page.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfPageTextLayer {
    /// Page width in typographic points.
    pub width_pt: f32,
    /// Page height in typographic points.
    pub height_pt: f32,
    /// Ordered words on the page.
    pub words: Vec<PdfTextWord>,
}

/// A single heading/bookmark entry from a PDF document's outline tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfOutlineItem {
    /// Display title of the heading/bookmark.
    pub title: String,
    /// `1`-based target page number.
    pub page_1: usize,
    /// `1`-based nesting depth (`1` = top-level chapter/heading).
    pub level: usize,
}

/// Extracts word bounding boxes for `page_index_0` via `pdftotext -bbox-layout`.
///
/// # Errors
///
/// Returns [`CoreError::EngineFailure`] if `pdftotext` fails or returns invalid XML.
pub fn extract_pdf_page_text_layer(
    pdf_path: &Path,
    page_index_0: usize,
) -> Result<PdfPageTextLayer, CoreError> {
    let page_1 = page_index_0.saturating_add(1).to_string();
    let output = Command::new("pdftotext")
        .arg("-bbox-layout")
        .arg("-f")
        .arg(&page_1)
        .arg("-l")
        .arg(&page_1)
        .arg(pdf_path)
        .arg("-")
        .output()
        .map_err(|err| CoreError::EngineFailure {
            engine: "pdftotext".to_owned(),
            reason: format!("Failed to execute pdftotext: {err}"),
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(CoreError::EngineFailure {
            engine: "pdftotext".to_owned(),
            reason: if stderr.is_empty() {
                format!("pdftotext exited with {}", output.status)
            } else {
                stderr
            },
        });
    }
    let xml = String::from_utf8_lossy(&output.stdout);
    parse_pdftotext_bbox_xml(&xml).ok_or_else(|| CoreError::EngineFailure {
        engine: "pdftotext".to_owned(),
        reason: "Could not parse page text geometry from pdftotext output".to_owned(),
    })
}

/// Extracts the hierarchical PDF bookmark/outline tree via `pdftohtml -xml -i -stdout`.
///
/// Returns an empty list if the PDF has no outline or `pdftohtml` is unavailable.
#[must_use]
pub fn extract_pdf_outline(pdf_path: &Path) -> Vec<PdfOutlineItem> {
    let Ok(output) = Command::new("pdftohtml")
        .arg("-xml")
        .arg("-i")
        .arg("-stdout")
        .arg(pdf_path)
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let xml = String::from_utf8_lossy(&output.stdout);
    parse_pdftohtml_outline_xml(&xml)
}

fn parse_pdftotext_bbox_xml(xml: &str) -> Option<PdfPageTextLayer> {
    let opts = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..roxmltree::ParsingOptions::default()
    };
    let doc = roxmltree::Document::parse_with_options(xml, opts).ok()?;
    let page_node = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "page")?;
    let width_pt = page_node.attribute("width")?.parse::<f32>().ok()?;
    let height_pt = page_node.attribute("height")?.parse::<f32>().ok()?;
    let mut words = Vec::new();
    let mut line_idx = 0usize;
    for line_node in page_node
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "line")
    {
        let mut pushed_in_line = false;
        for word_node in line_node
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "word")
        {
            let text = word_node.text().unwrap_or("").trim();
            if text.is_empty() {
                continue;
            }
            let (Some(x_min), Some(y_min), Some(x_max), Some(y_max)) = (
                word_node.attribute("xMin").and_then(|v| v.parse::<f32>().ok()),
                word_node.attribute("yMin").and_then(|v| v.parse::<f32>().ok()),
                word_node.attribute("xMax").and_then(|v| v.parse::<f32>().ok()),
                word_node.attribute("yMax").and_then(|v| v.parse::<f32>().ok()),
            ) else {
                continue;
            };
            words.push(PdfTextWord {
                text: text.to_owned(),
                x_min,
                y_min,
                x_max,
                y_max,
                line_idx,
            });
            pushed_in_line = true;
        }
        if pushed_in_line {
            line_idx += 1;
        }
    }
    Some(PdfPageTextLayer {
        width_pt,
        height_pt,
        words,
    })
}

fn parse_pdftohtml_outline_xml(xml: &str) -> Vec<PdfOutlineItem> {
    let opts = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..roxmltree::ParsingOptions::default()
    };
    let Ok(doc) = roxmltree::Document::parse_with_options(xml, opts) else {
        return Vec::new();
    };
    let Some(root_outline) = doc
        .root_element()
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == "outline")
    else {
        return Vec::new();
    };
    let mut items = Vec::new();
    collect_outline_items(root_outline, 1, &mut items);
    items
}

fn collect_outline_items(
    node: roxmltree::Node<'_, '_>,
    level: usize,
    out: &mut Vec<PdfOutlineItem>,
) {
    for child in node.children().filter(roxmltree::Node::is_element) {
        match child.tag_name().name() {
            "item" => {
                let title = child.text().unwrap_or("").trim();
                let page_1 = child
                    .attribute("page")
                    .and_then(|p| p.parse::<usize>().ok())
                    .unwrap_or(1)
                    .max(1);
                if !title.is_empty() {
                    out.push(PdfOutlineItem {
                        title: title.to_owned(),
                        page_1,
                        level,
                    });
                }
            }
            "outline" => collect_outline_items(child, level + 1, out),
            _ => {}
        }
    }
}

fn parse_pdfinfo_page_count(stdout: &str) -> Option<usize> {
    stdout.lines().find_map(|line| {
        line.strip_prefix("Pages:")
            .and_then(|rest| rest.trim().parse::<usize>().ok())
    })
}

fn parse_pdfinfo_page_size(stdout: &str) -> Option<(f32, f32)> {
    stdout.lines().find_map(|line| {
        let rest = line.strip_prefix("Page size:")?.trim();
        let mut parts = rest.split_whitespace();
        let w: f32 = parts.next()?.parse().ok()?;
        let x = parts.next()?;
        if x != "x" {
            return None;
        }
        let h: f32 = parts.next()?.parse().ok()?;
        (w > 1.0 && h > 1.0).then_some((w, h))
    })
}

#[cfg(test)]
mod tests {
    use super::{
        PdfOutlineItem, parse_pdfinfo_page_count, parse_pdfinfo_page_size,
        parse_pdftohtml_outline_xml, parse_pdftotext_bbox_xml,
    };

    #[test]
    fn parses_page_count_from_pdfinfo_output() {
        let sample = "Title: Demo\nAuthor: Folio\nPages:          142\nPage size:      595.28 x 841.89 pts (A4)\n";
        assert_eq!(parse_pdfinfo_page_count(sample), Some(142));
        assert_eq!(parse_pdfinfo_page_size(sample), Some((595.28, 841.89)));
    }

    #[test]
    fn parses_pdftotext_bbox_words_and_lines() {
        let xml = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Transitional//EN" "http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd"><html xmlns="http://www.w3.org/1999/xhtml"><body><doc><page width="595.27" height="841.89"><flow><block><line><word xMin="70.0" yMin="67.0" xMax="120.0" yMax="84.0">Hello</word><word xMin="124.0" yMin="67.0" xMax="160.0" yMax="84.0">World</word></line><line><word xMin="70.0" yMin="90.0" xMax="110.0" yMax="105.0">Next</word></line></block></flow></page></doc></body></html>"#;
        let Some(layer) = parse_pdftotext_bbox_xml(xml) else {
            panic!("valid bbox xml");
        };
        assert!((layer.width_pt - 595.27).abs() < 0.01);
        assert_eq!(layer.words.len(), 3);
        assert_eq!(layer.words[0].text, "Hello");
        assert_eq!(layer.words[0].line_idx, 0);
        assert_eq!(layer.words[1].text, "World");
        assert_eq!(layer.words[1].line_idx, 0);
        assert_eq!(layer.words[2].text, "Next");
        assert_eq!(layer.words[2].line_idx, 1);
    }

    #[test]
    fn parses_pdftohtml_nested_outline() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE pdf2xml SYSTEM "pdf2xml.dtd"><pdf2xml><page number="1"/><outline><item page="1">Chapter 1</item><outline><item page="2">Section 1.1</item></outline><item page="5">Chapter 2</item></outline></pdf2xml>"#;
        let items = parse_pdftohtml_outline_xml(xml);
        assert_eq!(
            items,
            vec![
                PdfOutlineItem {
                    title: "Chapter 1".to_owned(),
                    page_1: 1,
                    level: 1,
                },
                PdfOutlineItem {
                    title: "Section 1.1".to_owned(),
                    page_1: 2,
                    level: 2,
                },
                PdfOutlineItem {
                    title: "Chapter 2".to_owned(),
                    page_1: 5,
                    level: 1,
                },
            ]
        );
    }
}
