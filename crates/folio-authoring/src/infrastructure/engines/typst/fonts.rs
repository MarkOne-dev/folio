//! System font discovery using `fontdb` (independent of any embedded compiler).

use std::collections::BTreeSet;
use std::sync::OnceLock;

/// Returns all unique font family names installed on the host system.
#[must_use]
pub fn available_font_families() -> &'static [String] {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let mut names = BTreeSet::new();
        for face in db.faces() {
            for (family, _) in &face.families {
                if !family.trim().is_empty() {
                    names.insert(family.clone());
                }
            }
        }
        names.into_iter().collect()
    })
}
