//! Acceptance tests for ticket #124 (ADR-0054): the Content Hash of a ruleset file and of a
//! catalog file, the SHA-256 of the exact text the loader is given.

use tcg_engine::card_catalog::CardCatalog;
use tcg_engine::ruleset_definition::RulesetDefinition;
use tcg_loader::{content_hash, load_card_catalog, load_ruleset_definition};

const SMALL_RULESET: &str = include_str!("../../../rulesets/small-ruleset/small-ruleset.yaml");
const SMALL_CATALOG: &str = include_str!("../../../rulesets/small-ruleset/small-catalog.yaml");
const EFFECTS_RULESET: &str =
    include_str!("../../../rulesets/effects-ruleset/effects-ruleset.yaml");
const EFFECTS_CATALOG: &str =
    include_str!("../../../rulesets/effects-ruleset/effects-catalog.yaml");
const RESPONSE_RULESET: &str =
    include_str!("../../../rulesets/response-ruleset/response-ruleset.yaml");
const RESPONSE_CATALOG: &str =
    include_str!("../../../rulesets/response-ruleset/response-catalog.yaml");
const DUEL_RULESET: &str = include_str!("../../../rulesets/duel-ruleset/duel-ruleset.yaml");
const DUEL_CATALOG: &str = include_str!("../../../rulesets/duel-ruleset/duel-catalog.yaml");

/// A comment line appended to `text`: the smallest edit that keeps the file loading.
fn with_comment(text: &str) -> String {
    format!("{text}\n# a comment edit\n")
}

fn loaded(ruleset: &str, catalog: &str) -> (RulesetDefinition, CardCatalog) {
    let definition = load_ruleset_definition(ruleset).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, catalog).expect("the catalog loads");
    (definition, catalog)
}

#[test]
fn the_content_hash_of_each_shipped_ruleset_and_catalog_is_pinned() {
    // Computed with `sha256sum` on the committed files. A byte change to a frozen file fails here.
    // (ruleset text, ruleset pin, catalog text, catalog pin) per shipped ruleset.
    let shipped = [
        (
            "small",
            SMALL_RULESET,
            "00d7f07296ba311384837f1c233b83fa77919ca0ae65411c3e4a2920ed404de4",
            SMALL_CATALOG,
            "d7f86dc9a686247fc7472aa42088fe0ac000410f100c1e9645bc9aa27c1ab82f",
        ),
        (
            "effects",
            EFFECTS_RULESET,
            "52b4b17a0ff1fa3c22eeaaf0895ffcee48080b86c972138d4656339c80cd6de7",
            EFFECTS_CATALOG,
            "6da4b72ecf0a9a7bd9d2f43116f19bd0f46c576b474a9b5a5c45ee9420547f69",
        ),
        (
            "response",
            RESPONSE_RULESET,
            "7acac8f7fa90a60fac164472593f30c062e659a8d0e3f57d398ec7e43c04ea95",
            RESPONSE_CATALOG,
            "195e7b31412ff6bf9fbc18e1456271e5bec509df873bac47292e4006851b0e99",
        ),
        (
            "duel",
            DUEL_RULESET,
            "7c3f793363dbeb475b9acdaabbfb98683eb0194b438e0a12d0298fbf4df9c16b",
            DUEL_CATALOG,
            "3bf5924302b3ea3462bb9197e322133f64f45fb3779d21c071249f096d09c4c6",
        ),
    ];
    for (name, ruleset_text, ruleset_pin, catalog_text, catalog_pin) in shipped {
        assert_eq!(
            content_hash(ruleset_text).to_string(),
            ruleset_pin,
            "{name} ruleset text"
        );
        assert_eq!(
            content_hash(catalog_text).to_string(),
            catalog_pin,
            "{name} catalog text"
        );

        // The loaded definition and catalog carry the hash of the text they came from.
        let (definition, catalog) = loaded(ruleset_text, catalog_text);
        assert_eq!(
            definition.meta().content_hash().to_string(),
            ruleset_pin,
            "{name} loaded ruleset"
        );
        assert_eq!(
            catalog.meta().content_hash().to_string(),
            catalog_pin,
            "{name} loaded catalog"
        );
    }
}

#[test]
fn two_loads_of_the_same_text_give_equal_content_hashes() {
    let (first_definition, first_catalog) = loaded(SMALL_RULESET, SMALL_CATALOG);
    let (second_definition, second_catalog) = loaded(SMALL_RULESET, SMALL_CATALOG);

    assert_eq!(
        first_definition.meta().content_hash(),
        second_definition.meta().content_hash()
    );
    assert_eq!(
        first_catalog.meta().content_hash(),
        second_catalog.meta().content_hash()
    );
    assert_eq!(first_definition.meta(), second_definition.meta());
    assert_eq!(first_catalog.meta(), second_catalog.meta());
}

#[test]
fn a_comment_edit_changes_the_content_hash() {
    let (definition, catalog) = loaded(SMALL_RULESET, SMALL_CATALOG);

    // The ruleset: the edited text still loads, as the same id and version, with another hash.
    let edited_ruleset = with_comment(SMALL_RULESET);
    let (edited_definition, edited_catalog) = loaded(&edited_ruleset, SMALL_CATALOG);
    assert_eq!(edited_definition.meta().id(), definition.meta().id());
    assert_eq!(
        edited_definition.meta().version(),
        definition.meta().version()
    );
    assert_ne!(
        edited_definition.meta().content_hash(),
        definition.meta().content_hash()
    );
    assert_eq!(
        edited_definition.meta().content_hash(),
        content_hash(&edited_ruleset)
    );
    // The catalog text did not change, so its hash did not.
    assert_eq!(
        edited_catalog.meta().content_hash(),
        catalog.meta().content_hash()
    );

    // The catalog: the same, one file at a time.
    let edited_text = with_comment(SMALL_CATALOG);
    let edited = load_card_catalog(&definition, &edited_text).expect("the edited catalog loads");
    assert_eq!(edited.meta().ruleset(), catalog.meta().ruleset());
    assert_eq!(
        edited.meta().ruleset_version(),
        catalog.meta().ruleset_version()
    );
    assert_ne!(edited.meta().content_hash(), catalog.meta().content_hash());
    assert_eq!(edited.meta().content_hash(), content_hash(&edited_text));
}

/// `text` with the one occurrence of `from` replaced by `to`.
fn replaced(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "`{from}` occurs once");
    text.replace(from, to)
}

#[test]
fn a_one_byte_a_whitespace_or_a_line_ending_edit_changes_the_content_hash() {
    let (definition, _) = loaded(SMALL_RULESET, SMALL_CATALOG);
    let original = definition.meta().content_hash();
    assert_eq!(original, content_hash(SMALL_RULESET));

    // One byte: a letter of an existing comment (`# the top is the last card`).
    let one_byte = replaced(SMALL_RULESET, "the last card", "the last cart");
    assert_eq!(one_byte.len(), SMALL_RULESET.len());
    // Whitespace only: the file has no final newline, so one is added; and a space is added at
    // the end of a comment.
    let final_newline = format!("{SMALL_RULESET}\n");
    let trailing_space = replaced(SMALL_RULESET, "the last card", "the last card ");
    // Line endings: every LF becomes CRLF. The same text to a reader, and another file.
    assert!(
        !SMALL_RULESET.contains('\r'),
        "the shipped file has LF only"
    );
    let crlf = SMALL_RULESET.replace('\n', "\r\n");

    for (what, text) in [
        ("one byte", &one_byte),
        ("a final newline", &final_newline),
        ("a trailing space", &trailing_space),
        ("CRLF", &crlf),
    ] {
        let (changed, _) = loaded(text, SMALL_CATALOG);
        assert_ne!(changed.meta().content_hash(), original, "{what}");
        assert_eq!(changed.meta().content_hash(), content_hash(text), "{what}");
        assert_eq!(changed.meta().id(), definition.meta().id(), "{what}");
        assert_eq!(
            changed.meta().version(),
            definition.meta().version(),
            "{what}"
        );
    }

    // The four edits are four different texts with four different hashes: no normalisation.
    let hashes = [&one_byte, &final_newline, &trailing_space, &crlf].map(|text| content_hash(text));
    for (i, first) in hashes.iter().enumerate() {
        for second in &hashes[i + 1..] {
            assert_ne!(first, second);
        }
    }

    // The same for a catalog.
    assert!(
        !SMALL_CATALOG.contains('\r'),
        "the shipped file has LF only"
    );
    let catalog_crlf = SMALL_CATALOG.replace('\n', "\r\n");
    assert_ne!(content_hash(&catalog_crlf), content_hash(SMALL_CATALOG));
    let (_, crlf_catalog) = loaded(SMALL_RULESET, &catalog_crlf);
    assert_eq!(
        crlf_catalog.meta().content_hash(),
        content_hash(&catalog_crlf)
    );
}
