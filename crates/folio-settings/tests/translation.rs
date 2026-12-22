//! Integration tests for `folio-i18n` message resolution and fallback behavior.

use folio_settings::i18n::locales::{self, keys};
use folio_settings::i18n::{InMemoryCatalog, LocaleId, LocalizedMessage, Translator};

#[test]
fn format_should_resolve_english_and_spanish_messages_with_arguments() {
    let en = locales::english();
    let es = locales::spanish();
    let message =
        LocalizedMessage::new(keys::VALIDATOR_BROKEN_LINK).with_arg("target", "docs/missing.typ");

    let english_text = Translator::new(&en, None).format(&message);
    let spanish_text = Translator::new(&es, Some(&en)).format(&message);

    assert_eq!(english_text, "Broken internal link to 'docs/missing.typ'");
    assert_eq!(spanish_text, "Enlace interno roto hacia 'docs/missing.typ'");
}

#[test]
fn format_should_select_singular_form_when_count_is_one() {
    let en = locales::english();
    let message = LocalizedMessage::new(keys::DIAGNOSTICS_SUMMARY)
        .with_arg("count", 1_i64)
        .with_plural_count(1);

    let text = Translator::new(&en, None).format(&message);

    assert_eq!(text, "1 issue found");
}

#[test]
fn format_should_select_plural_form_when_count_is_greater_than_one() {
    let es = locales::spanish();
    let message = LocalizedMessage::new(keys::DIAGNOSTICS_SUMMARY)
        .with_arg("count", 3_i64)
        .with_plural_count(3);

    let text = Translator::new(&es, None).format(&message);

    assert_eq!(text, "Se encontraron 3 problemas");
}

#[test]
fn format_should_fall_back_to_secondary_catalog_when_key_missing_in_active() {
    let en = locales::english();
    let partial = InMemoryCatalog::new(LocaleId::from_static("fr"));
    let message = LocalizedMessage::new(keys::ENGINE_COMPILE_FAILED)
        .with_arg("engine", "Typst")
        .with_arg("reason", "unexpected token");

    let text = Translator::new(&partial, Some(&en)).format(&message);

    assert_eq!(text, "Typst compilation failed: unexpected token");
}

#[test]
fn format_should_return_raw_key_when_missing_in_all_catalogs() {
    let en = locales::english();
    let message = LocalizedMessage::new("unknown.section.key");

    let text = Translator::new(&en, None).format(&message);

    assert_eq!(text, "unknown.section.key");
}

#[test]
fn format_should_preserve_unknown_placeholders_and_unclosed_braces() {
    let catalog = InMemoryCatalog::new(LocaleId::from_static("en"))
        .with_message("sample.key", "Hello {missing} and {unclosed");
    let message = LocalizedMessage::new("sample.key");

    let text = Translator::new(&catalog, None).format(&message);

    assert_eq!(text, "Hello {missing} and {unclosed");
}

#[test]
fn locale_id_should_extract_base_language_subtag() {
    let locale = LocaleId::from_static("es-PE");

    assert_eq!(locale.language(), "es");
}
