//! Bidirectional synchronization between PDF Studio settings and Typst `style.typ` templates.

mod design;
mod entry;
mod parser;

pub use self::design::{
    apply_design_slot_in_style, parse_active_design_libraries, prune_missing_preset_imports,
    toggle_design_library_in_style,
};
pub use self::entry::{
    ParsedEntryTyp, discover_entry_typ, discover_style_template, parse_entry_typ, update_entry_typ,
    wrap_chapter_with_style,
};
pub use self::parser::{
    StyleCapabilities, enable_folio_theme_in_style_typ, inspect_style_typ, parse_style_typ,
    update_style_typ,
};

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::infrastructure::engines::typst::{
        MarginPreset, PageOrientation, PaperSize, PdfBundleConfig,
    };

    #[test]
    fn roundtrips_style_typ_preserving_project_wrapper() {
        let src = concat!(
            "#let project(title: \"\", body) = {\n",
            "  set page(paper: \"a4\", margin: 2.2cm, numbering: \"1 / 1\")\n",
            "  set text(size: 11pt)\n",
            "  align(center)[#text(size: 20pt, weight: \"bold\")[#title]]\n",
            "  v(1em)\n",
            "  body\n",
            "}\n",
        );

        let mut cfg = PdfBundleConfig::default();
        assert!(parse_style_typ(src, &mut cfg));
        assert_eq!(cfg.paper, PaperSize::A4);
        assert_eq!(cfg.margin, MarginPreset::Normal);
        assert_eq!(cfg.font_size_tenths, 110);
        assert!(cfg.show_page_numbers);

        cfg.paper = PaperSize::Letter;
        cfg.orientation = PageOrientation::Landscape;
        cfg.margin = MarginPreset::Narrow;
        cfg.show_page_numbers = false;
        cfg.font_family = Some("Inter".to_owned());
        cfg.font_size_tenths = 105;

        let updated = update_style_typ(src, &cfg);
        assert!(updated.contains("paper: \"us-letter\""));
        assert!(updated.contains("flipped: true"));
        assert!(updated.contains("margin: 1.4cm"));
        assert!(updated.contains("numbering: none"));
        assert!(updated.contains("font: \"Inter\""));
        assert!(updated.contains("size: 10.5pt"));
        assert!(!updated.contains("folio-theme:"));
        assert!(!updated.contains("set par("));
        assert!(updated.contains("#text(size: 20pt, weight: \"bold\")[#title]"));

        let themed = enable_folio_theme_in_style_typ(&updated, &cfg);
        assert!(themed.contains("folio-theme: accent=#2563EB"));
        assert!(themed.contains("set par(leading: 0.65em, justify: false)"));
        assert!(themed.contains("#let callout("));

        let mut reparsed = PdfBundleConfig::default();
        assert!(parse_style_typ(&updated, &mut reparsed));
        assert_eq!(reparsed.paper, PaperSize::Letter);
        assert_eq!(reparsed.orientation, PageOrientation::Landscape);
        assert_eq!(reparsed.margin, MarginPreset::Narrow);
        assert!(!reparsed.show_page_numbers);
        assert_eq!(reparsed.font_family.as_deref(), Some("Inter"));
        assert_eq!(reparsed.font_size_tenths, 105);
    }

    #[test]
    fn toggle_design_library_is_idempotent() {
        let base = "#let project(title: \"\", body) = {\n  body\n}\n";
        let with_codly = toggle_design_library_in_style(
            base,
            "codly",
            "#import \"@preview/codly:1.3.0\": *\n#show: codly-init.with()",
            true,
        );
        assert!(parse_active_design_libraries(&with_codly).contains("codly"));
        assert!(with_codly.contains("#let project"));

        let removed = toggle_design_library_in_style(&with_codly, "codly", "", false);
        assert!(!parse_active_design_libraries(&removed).contains("codly"));
        assert_eq!(removed, base);
    }

    #[test]
    fn slot_replaces_previous_preset_in_same_category() {
        let base = "#let project(title: \"\", body) = {\n  set text(size: 11pt)\n  body\n}\n";
        let (step1, rep1) = apply_design_slot_in_style(
            base,
            "tables",
            "academic-table",
            "apply",
            "light",
            "#2563EB",
            true,
        );
        assert!(rep1.is_none());
        assert!(parse_active_design_libraries(&step1).contains("academic-table"));
        assert!(step1.contains("  import \"presets/academic-table.typ\" as _slot_tables"));
        assert!(step1.contains("  show: _slot_tables.apply.with("));
        assert!(!step1.contains("#import"));
        assert!(!step1.contains("#show:"));

        let (step2, rep2) = apply_design_slot_in_style(
            &step1,
            "tables",
            "minimal-table",
            "apply",
            "light",
            "#2563EB",
            true,
        );
        assert_eq!(rep2.as_deref(), Some("academic-table"));
        let active = parse_active_design_libraries(&step2);
        assert!(active.contains("minimal-table"));
        assert!(!active.contains("academic-table"));
    }

    #[test]
    fn roundtrips_entry_typ_preserving_preamble() {
        let entry_rel = Path::new("typst/main.typ");
        let src = concat!(
            "#import \"templates/style.typ\": project\n\n",
            "#show: project.with(title: \"Demo\")\n\n",
            "#include \"chapters/01-intro.typ\"\n",
        );

        let parsed = parse_entry_typ(src, entry_rel);
        assert_eq!(
            parsed.includes,
            vec![PathBuf::from("typst/chapters/01-intro.typ")]
        );
        assert!(!parsed.include_toc);

        let updated = update_entry_typ(
            src,
            entry_rel,
            &[
                PathBuf::from("typst/chapters/02-design.typ"),
                PathBuf::from("typst/chapters/01-intro.typ"),
            ],
            true,
            1,
            true,
        );
        assert!(updated.contains("#import \"templates/style.typ\": project"));
        assert!(updated.contains("#show: project.with(title: \"Demo\")"));
        assert!(updated.contains("#include \"chapters/02-design.typ\"\n#pagebreak(weak: true)\n#outline(indent: auto)\n#pagebreak(weak: true)\n#include \"chapters/01-intro.typ\""));

        let reparsed = parse_entry_typ(&updated, entry_rel);
        assert_eq!(
            reparsed.includes,
            vec![
                PathBuf::from("typst/chapters/02-design.typ"),
                PathBuf::from("typst/chapters/01-intro.typ"),
            ]
        );
        assert!(reparsed.include_toc);
        assert_eq!(reparsed.toc_position, 1);
    }

    #[test]
    fn wrap_chapter_with_style_applies_project_wrapper_when_absent() {
        let style_rel = Path::new("typst/templates/style.typ");
        let chapter_rel = Path::new("typst/chapters/01-intro.typ");
        let style_src = "#let project(body) = {\n  set page(paper: \"a4\")\n  body\n}\n";
        let wrapped = wrap_chapter_with_style(chapter_rel, "= Intro\nHello", style_rel, style_src);
        assert!(wrapped.starts_with(
            "#import \"/typst/templates/style.typ\": project\n#show: project.with()\n\n= Intro"
        ));

        let already = "#import \"../templates/style.typ\": project\n= Intro";
        assert_eq!(
            wrap_chapter_with_style(chapter_rel, already, style_rel, style_src),
            already
        );
    }
}
