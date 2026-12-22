//! Detects whether an opened workspace follows Folio's Docs-as-Code structure.

use std::path::Path;

/// Result of inspecting a workspace against Folio's standard project conventions.
#[expect(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceStructureReport {
    /// `true` when the workspace has `.folio/config.toml` and either Typst or Markdown Folio layout.
    pub is_folio_compliant: bool,
    /// `.folio/config.toml` exists.
    pub has_folio_config: bool,
    /// `.folio/pdf.toml` exists.
    pub has_pdf_manifest: bool,
    /// `templates/style.typ` or `typst/templates/style.typ` exists.
    pub has_style_typ: bool,
    /// `main.typ` or `typst/main.typ` exists.
    pub has_entry_typ: bool,
    /// Human-readable missing structure items when non-compliant.
    pub missing_items: Vec<String>,
}

/// Inspects `workspace_root` to see if it follows Folio's Docs-as-Code layout.
#[must_use]
pub fn inspect_workspace_structure(workspace_root: &Path) -> WorkspaceStructureReport {
    let has_folio_config = workspace_root.join(".folio/config.toml").is_file();
    let has_pdf_manifest = workspace_root.join(".folio/pdf.toml").is_file();
    let has_style_typ = workspace_root.join("templates/style.typ").is_file()
        || workspace_root.join("typst/templates/style.typ").is_file();
    let has_entry_typ = workspace_root.join("main.typ").is_file()
        || workspace_root.join("typst/main.typ").is_file();

    let mut missing_items = Vec::new();
    if !has_folio_config {
        missing_items.push(".folio/config.toml".to_owned());
    }
    if !has_pdf_manifest {
        missing_items.push(".folio/pdf.toml".to_owned());
    }
    if !has_style_typ {
        missing_items.push("templates/style.typ".to_owned());
    }
    if !has_entry_typ {
        missing_items.push("main.typ".to_owned());
    }

    // Pure Markdown-only Folio projects have `.folio/config.toml` + `content/index.md`.
    let has_markdown_folio = has_folio_config && workspace_root.join("content/index.md").is_file();
    let has_latex_folio = has_folio_config && workspace_root.join("main.tex").is_file();
    let has_quarto_folio = has_folio_config && workspace_root.join("_quarto.yml").is_file();
    let has_mdbook_folio = has_folio_config
        && workspace_root.join("book.toml").is_file()
        && workspace_root.join("src/SUMMARY.md").is_file();
    let has_static_docs_folio = has_folio_config
        && workspace_root.join("content/_index.md").is_file()
        && (workspace_root.join("config.toml").is_file()
            || workspace_root.join("hugo.toml").is_file());
    let is_folio_compliant =
        (has_folio_config && has_pdf_manifest && has_style_typ && has_entry_typ)
            || has_markdown_folio
            || has_latex_folio
            || has_quarto_folio
            || has_mdbook_folio
            || has_static_docs_folio;

    WorkspaceStructureReport {
        is_folio_compliant,
        has_folio_config,
        has_pdf_manifest,
        has_style_typ,
        has_entry_typ,
        missing_items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn detects_compliant_and_non_compliant_workspaces() {
        let base = std::env::temp_dir().join(format!("folio-mig-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        assert!(fs::create_dir_all(&base).is_ok());
        assert!(fs::write(base.join("notes.md"), "# Notes").is_ok());

        let non_compliant = inspect_workspace_structure(&base);
        assert!(!non_compliant.is_folio_compliant);
        assert_eq!(non_compliant.missing_items.len(), 4);

        assert!(fs::create_dir_all(base.join(".folio")).is_ok());
        assert!(fs::create_dir_all(base.join("templates")).is_ok());
        assert!(fs::write(base.join(".folio/config.toml"), "").is_ok());
        assert!(fs::write(base.join(".folio/pdf.toml"), "").is_ok());
        assert!(fs::write(base.join("templates/style.typ"), "").is_ok());
        assert!(fs::write(base.join("main.typ"), "").is_ok());

        let compliant = inspect_workspace_structure(&base);
        assert!(compliant.is_folio_compliant);
        assert_eq!(compliant.missing_items, Vec::<String>::new());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn detects_latex_and_quarto_compliant_workspaces() {
        let base = std::env::temp_dir().join(format!("folio-mig-engines-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        assert!(fs::create_dir_all(base.join(".folio")).is_ok());
        assert!(fs::write(base.join(".folio/config.toml"), "").is_ok());
        assert!(fs::write(base.join("main.tex"), "\\documentclass{article}").is_ok());
        assert!(inspect_workspace_structure(&base).is_folio_compliant);

        assert!(fs::remove_file(base.join("main.tex")).is_ok());
        assert!(!inspect_workspace_structure(&base).is_folio_compliant);
        assert!(fs::write(base.join("_quarto.yml"), "project:\n  type: book\n").is_ok());
        assert!(inspect_workspace_structure(&base).is_folio_compliant);

        let _ = fs::remove_dir_all(&base);
    }
}
