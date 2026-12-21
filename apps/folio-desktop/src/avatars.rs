//! Asynchronous commit author avatar resolution with local disk caching.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime};

use gpui_kit::{Image, ImageFormat};
use sha2::{Digest as _, Sha256};

/// Maximum accepted avatar image payload (2 MB).
const MAX_AVATAR_BYTES: usize = 2 * 1024 * 1024;
/// Network timeout when fetching remote author avatars.
const AVATAR_HTTP_TIMEOUT: Duration = Duration::from_secs(5);
/// Disk cache freshness TTL for remote images and avatars (7 days).
const DISK_CACHE_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
/// Maximum number of cached files kept per image/avatar directory on disk.
const MAX_DISK_CACHE_FILES: usize = 256;

fn shared_http_client() -> Option<&'static reqwest::blocking::Client> {
    static CLIENT: OnceLock<Option<reqwest::blocking::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(AVATAR_HTTP_TIMEOUT)
                .user_agent("Folio/0.1")
                .build()
                .ok()
        })
        .as_ref()
}

fn read_fresh_cached_image(path: &Path) -> (Option<Arc<Image>>, bool) {
    let is_fresh = fs::metadata(path)
        .and_then(|m| m.modified())
        .and_then(|mtime| SystemTime::now().duration_since(mtime).map_err(std::io::Error::other))
        .is_ok_and(|age| age < DISK_CACHE_TTL);

    let image = fs::read(path)
        .ok()
        .and_then(|bytes| detect_image_format(&bytes).map(|fmt| Arc::new(Image::from_bytes(fmt, bytes))));

    (image, is_fresh)
}

fn write_cached_image(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
        if fs::write(path, bytes).is_ok() {
            prune_disk_cache_dir(parent, MAX_DISK_CACHE_FILES);
        }
    }
}

fn prune_disk_cache_dir(dir: &Path, max_files: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, SystemTime)> = entries
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            Some((entry.path(), modified))
        })
        .collect();
    if files.len() <= max_files {
        return;
    }
    files.sort_by_key(|(_, modified)| *modified);
    let excess = files.len().saturating_sub(max_files);
    for (old_path, _) in files.into_iter().take(excess) {
        let _ = fs::remove_file(old_path);
    }
}

/// In-memory cache state for a single normalized author email.
#[derive(Clone)]
pub enum AvatarEntry {
    /// Background fetch is currently in flight.
    Loading,
    /// Decoded avatar image ready for GPU rendering.
    Loaded(Arc<Image>),
    /// Avatar could not be resolved (404, offline, or invalid payload).
    Missing,
}

/// Normalizes an author email address for hashing and cache lookup.
#[must_use]
pub fn normalize_email(email: &str) -> String {
    email.trim().to_ascii_lowercase()
}

/// Computes the lowercase SHA-256 hex digest of a normalized email.
#[must_use]
pub fn email_sha256_hex(email: &str) -> String {
    let normalized = normalize_email(email);
    let digest = Sha256::digest(normalized.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Returns `true` when `name` matches GitHub's handle rules (1–39 ASCII alnum/`-`).
fn looks_like_github_username(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 39 {
        return false;
    }
    if trimmed.starts_with('-') || trimmed.ends_with('-') {
        return false;
    }
    trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Returns ordered candidate avatar URLs for a commit author.
///
/// Checks GitHub `users.noreply.github.com` first, then Gravatar (`d=404`),
/// and finally `https://github.com/<author_name>.png?size=96` when `author_name`
/// looks like a valid GitHub handle.
#[must_use]
pub fn avatar_candidate_urls(author_name: &str, email: &str) -> Vec<String> {
    let mut urls = Vec::with_capacity(3);
    let normalized_email = normalize_email(email);

    if let Some(local) = normalized_email.strip_suffix("@users.noreply.github.com") {
        if let Some((id, _username)) = local.split_once('+')
            && !id.is_empty()
            && id.chars().all(|c| c.is_ascii_digit())
        {
            urls.push(format!("https://avatars.githubusercontent.com/u/{id}?s=96"));
        } else if !local.is_empty() {
            urls.push(format!("https://github.com/{local}.png?size=96"));
        }
    } else if !normalized_email.is_empty() {
        let hash = email_sha256_hex(&normalized_email);
        urls.push(format!("https://gravatar.com/avatar/{hash}?s=96&d=404"));
    }

    let trimmed_name = author_name.trim();
    if looks_like_github_username(trimmed_name) {
        let gh_url = format!("https://github.com/{trimmed_name}.png?size=96");
        if !urls.contains(&gh_url) {
            urls.push(gh_url);
        }
    }

    urls
}

/// Builds the primary remote avatar URL from a commit author email address.
#[cfg(test)]
#[must_use]
pub fn avatar_url_for_email(email: &str) -> Option<String> {
    avatar_candidate_urls("", email).into_iter().next()
}

/// Detects the image container format from the leading magic bytes.
#[must_use]
pub fn detect_image_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageFormat::Png)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageFormat::Jpeg)
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(ImageFormat::Webp)
    } else if bytes.starts_with(b"GIF8") {
        Some(ImageFormat::Gif)
    } else {
        None
    }
}

fn cache_path_for_email(email: &str) -> Option<PathBuf> {
    let base = dirs::cache_dir()?;
    let hash = email_sha256_hex(email);
    Some(
        base.join("folio")
            .join("avatars")
            .join(format!("{hash}.img")),
    )
}

/// Fetches a remote image URL with disk caching under `~/.cache/folio/images/`.
///
/// Intended to run on a background thread; supports PNG, JPEG, WebP, and GIF.
#[must_use]
pub fn fetch_remote_image_cached(url: &str) -> Option<Arc<Image>> {
    let digest = Sha256::digest(url.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    let cache_path =
        dirs::cache_dir().map(|base| base.join("folio").join("images").join(format!("{hex}.img")));
    let stale_fallback = if let Some(ref path) = cache_path {
        let (cached, is_fresh) = read_fresh_cached_image(path);
        if is_fresh && cached.is_some() {
            return cached;
        }
        cached
    } else {
        None
    };

    let Some(client) = shared_http_client() else {
        return stale_fallback;
    };
    let Some(response) = client.get(url).send().ok() else {
        return stale_fallback;
    };
    if !response.status().is_success() {
        return stale_fallback;
    }
    let Some(bytes) = response.bytes().ok() else {
        return stale_fallback;
    };
    if bytes.is_empty() || bytes.len() > MAX_AVATAR_BYTES {
        return stale_fallback;
    }
    let Some(format) = detect_image_format(&bytes) else {
        return stale_fallback;
    };
    if let Some(path) = cache_path {
        write_cached_image(&path, &bytes);
    }
    Some(Arc::new(Image::from_bytes(format, bytes.to_vec())))
}

/// Loads an author avatar from disk cache or tries candidate HTTPS URLs in order.
///
/// Intended to run on a background thread; returns `None` when offline,
/// missing (HTTP 404), or if no payload is a supported image format.
#[must_use]
pub fn fetch_avatar_image(author_name: &str, email: &str) -> Option<Arc<Image>> {
    let cache_path = cache_path_for_email(email);
    let stale_fallback = if let Some(ref path) = cache_path {
        let (cached, is_fresh) = read_fresh_cached_image(path);
        if is_fresh && cached.is_some() {
            return cached;
        }
        cached
    } else {
        None
    };

    let urls = avatar_candidate_urls(author_name, email);
    if urls.is_empty() {
        return stale_fallback;
    }
    let Some(client) = shared_http_client() else {
        return stale_fallback;
    };

    for url in urls {
        let Ok(response) = client.get(&url).send() else {
            continue;
        };
        if !response.status().is_success() {
            continue;
        }
        let Ok(bytes) = response.bytes() else {
            continue;
        };
        if bytes.is_empty() || bytes.len() > MAX_AVATAR_BYTES {
            continue;
        }
        let Some(format) = detect_image_format(&bytes) else {
            continue;
        };

        if let Some(path) = cache_path {
            write_cached_image(&path, &bytes);
        }

        return Some(Arc::new(Image::from_bytes(format, bytes.to_vec())));
    }

    stale_fallback
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avatar_url_should_handle_github_noreply_with_id() {
        let url = avatar_url_for_email("123456+OctoCat@users.noreply.github.com");
        assert_eq!(
            url.as_deref(),
            Some("https://avatars.githubusercontent.com/u/123456?s=96")
        );
    }

    #[test]
    fn avatar_url_should_handle_github_noreply_without_id() {
        let url = avatar_url_for_email("octocat@users.noreply.github.com");
        assert_eq!(
            url.as_deref(),
            Some("https://github.com/octocat.png?size=96")
        );
    }

    #[test]
    fn avatar_url_should_use_gravatar_sha256_for_standard_emails() {
        let url = avatar_url_for_email("User@Example.COM").unwrap_or_default();
        assert!(url.starts_with("https://gravatar.com/avatar/"));
        assert!(url.ends_with("?s=96&d=404"));
        assert_eq!(avatar_url_for_email("  "), None);
    }

    #[test]
    fn avatar_candidates_should_include_github_handle_fallback() {
        let urls = avatar_candidate_urls("MarkOne-dev", "user@university.edu");
        assert_eq!(urls.len(), 2);
        assert!(urls[0].starts_with("https://gravatar.com/avatar/"));
        assert_eq!(urls[1], "https://github.com/MarkOne-dev.png?size=96");

        let with_spaces = avatar_candidate_urls("Jane Doe", "jane@example.com");
        assert_eq!(with_spaces.len(), 1);
    }

    #[test]
    fn detect_image_format_should_identify_common_magic_bytes() {
        assert_eq!(
            detect_image_format(b"\x89PNG\r\n\x1a\nrest"),
            Some(ImageFormat::Png)
        );
        assert_eq!(
            detect_image_format(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(
            detect_image_format(b"RIFF\x00\x00\x00\x00WEBP"),
            Some(ImageFormat::Webp)
        );
        assert_eq!(detect_image_format(b"GIF89a"), Some(ImageFormat::Gif));
        assert_eq!(detect_image_format(b"not-an-image"), None);
    }
}
