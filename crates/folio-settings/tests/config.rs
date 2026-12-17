//! Integration tests for `folio-config` TOML persistence and defaults.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use folio_settings::config::{FolioConfig, LocalePreference, ThemePreference};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "folio_cfg_test_{label}_{}_{nanos}_{seq}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn config_should_round_trip_through_toml_file() {
    let temp = TempDir::new("roundtrip");
    let path = temp.0.join("folio/settings.toml");

    let mut cfg = FolioConfig::default();
    cfg.general.locale = LocalePreference::Es;
    cfg.general.theme = ThemePreference::Light;
    cfg.editor.soft_wrap = false;
    cfg.editor.font_size_px = 16;
    cfg.git.show_tree_badges = false;

    assert!(cfg.save_to(&path).is_ok());

    let loaded = FolioConfig::load_from(&path).ok();
    assert_eq!(loaded, Some(cfg));
}

#[test]
fn config_should_return_defaults_when_file_is_missing() {
    let temp = TempDir::new("missing");
    let path = temp.0.join("does_not_exist.toml");

    let loaded = FolioConfig::load_from(&path).ok();
    assert_eq!(loaded, Some(FolioConfig::default()));
}
