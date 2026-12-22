use super::*;

#[test]
fn validate_project_name_should_reject_invalid_names() {
    assert!(validate_project_name("").is_err());
    assert!(validate_project_name("..").is_err());
    assert!(validate_project_name("a/b").is_err());
    assert!(validate_project_name("a\\b").is_err());
    assert_eq!(
        validate_project_name("  my-docs  ").ok().as_deref(),
        Some("my-docs")
    );
}

#[test]
fn scaffold_project_should_create_all_four_templates_and_refuse_overwrite()
-> Result<(), Box<dyn std::error::Error>> {
    let registry = TemplateRegistry::with_defaults();
    assert_eq!(registry.all().len(), 9);

    let base = std::env::temp_dir().join(format!("folio-scaffold-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base)?;

    for tpl in registry.all() {
        let result = scaffold_project(&base, tpl.id(), tpl.as_ref(), false)?;
        assert!(result.root.join(&result.entry_file).is_file());
        assert!(result.root.join(".folio/config.toml").is_file());
        if matches!(tpl.id(), "typst" | "dual" | "hybrid") {
            assert!(result.root.join(".folio/pdf.toml").is_file());
        }
        assert!(matches!(
            scaffold_project(&base, tpl.id(), tpl.as_ref(), false),
            Err(ScaffoldError::AlreadyExists(_))
        ));
    }

    let _ = fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn generates_dual_and_generic_fallback_for_any_engine() {
    let registry = TemplateRegistry::with_defaults();
    let (dual_latex, entry) = generate_project_files(
        "latex",
        "LaTeX",
        ProjectArchitecture::Dual,
        "thesis",
        &registry,
    );
    assert_eq!(entry, "latex/main.tex");
    assert!(dual_latex.iter().any(|f| f.path == "markdown/index.md"));
    assert!(dual_latex.iter().any(|f| f.path == "latex/main.tex"));

    let (generic_adoc, adoc_entry) = generate_project_files(
        "asciidoctor",
        "AsciiDoctor",
        ProjectArchitecture::Native,
        "handbook",
        &registry,
    );
    assert_eq!(adoc_entry, "main.adoc");
    assert!(generic_adoc.iter().any(|f| f.path == ".folio/config.toml"));
    assert!(generic_adoc.iter().any(|f| f.path == "main.adoc"));
}
