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
    use super::{parse_pdfinfo_page_count, parse_pdfinfo_page_size};

    #[test]
    fn parses_page_count_from_pdfinfo_output() {
        let sample = "Title: Demo\nAuthor: Folio\nPages:          142\nPage size:      595.28 x 841.89 pts (A4)\n";
        assert_eq!(parse_pdfinfo_page_count(sample), Some(142));
        assert_eq!(parse_pdfinfo_page_size(sample), Some((595.28, 841.89)));
    }
}
