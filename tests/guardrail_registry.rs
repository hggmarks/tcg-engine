//! The registry of the first-error-wins tables stays true to its tests (ticket #143, guardrail #146,
//! the narrow check proposed on PR #151): the `(#131)` row of `docs/guardrails.md` names every
//! `#[test]` function of `crates/tcg-loader/tests/wire_error_order.rs`, and ADR-0057 names every
//! `*_KINDS` constant of that file. A new table test or kind list that the registry and the ADR
//! do not name fails, naming what is missing.
//!
//! The functions are pure over texts, each tested on fixed texts; the last two tests apply them to
//! the real files (read only).

use std::fs;
use std::path::Path;

/// The name of every `#[test]` function of a Rust source, in source order: the first `fn` after a
/// `#[test]` line, skipping other attributes and comments.
fn test_function_names(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut pending = false;
    for line in source.lines() {
        let line = line.trim();
        if line == "#[test]" {
            pending = true;
        } else if pending && !line.starts_with("#[") && !line.starts_with("//") {
            pending = false;
            let name = line
                .strip_prefix("pub ")
                .unwrap_or(line)
                .strip_prefix("fn ")
                .and_then(|rest| rest.split('(').next());
            if let Some(name) = name {
                names.push(name.trim().to_owned());
            }
        }
    }
    names
}

/// The name of every constant of a Rust source whose name ends in `_KINDS`.
fn kind_constant_names(source: &str) -> Vec<String> {
    source
        .lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let rest = line
                .strip_prefix("pub ")
                .unwrap_or(line)
                .strip_prefix("const ")?;
            let name = rest.split(':').next()?.trim();
            name.ends_with("_KINDS").then(|| name.to_owned())
        })
        .collect()
}

/// The names of `names` that `text` does not hold, as a whole word (an identifier is not found
/// inside a longer one).
fn missing_names(names: &[String], text: &str) -> Vec<String> {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    names
        .iter()
        .filter(|name| {
            !text.match_indices(name.as_str()).any(|(at, _)| {
                let before = text[..at].chars().next_back();
                let after = text[at + name.len()..].chars().next();
                !before.is_some_and(is_word) && !after.is_some_and(is_word)
            })
        })
        .cloned()
        .collect()
}

/// The registry row (a table row) that holds `tag`, such as `(#131)`.
fn registry_row<'a>(registry: &'a str, tag: &str) -> Option<&'a str> {
    registry
        .lines()
        .find(|line| line.starts_with('|') && line.contains(tag))
}

// ---- fixtures

const SOURCE: &str = "\
const A_KINDS: &[&str] = &[];\n\
pub const B_KINDS: &[&str] = &[];\n\
const A_ROWS: usize = 3;\n\
\n\
#[test]\n\
fn first_test() {}\n\
\n\
#[test]\n\
// a comment between\n\
#[allow(dead_code)]\n\
fn second_test() {}\n\
\n\
fn not_a_test() {}\n";

#[test]
fn the_test_functions_and_kind_constants_of_a_source_are_listed() {
    assert_eq!(
        test_function_names(SOURCE),
        vec!["first_test".to_owned(), "second_test".to_owned()]
    );
    assert_eq!(
        kind_constant_names(SOURCE),
        vec!["A_KINDS".to_owned(), "B_KINDS".to_owned()]
    );
}

#[test]
fn a_name_the_text_lacks_is_missing_whatever_it_is_a_prefix_of() {
    let names = vec!["first_test".to_owned(), "second_test".to_owned()];
    assert_eq!(
        missing_names(&names, "`first_test`, `second_test_and_more`"),
        vec!["second_test".to_owned()]
    );
    // Nor is a name satisfied by the end of a longer identifier.
    assert_eq!(
        missing_names(&names, "`first_test`, `not_second_test`"),
        vec!["second_test".to_owned()]
    );
    assert_eq!(
        missing_names(&names, "`first_test` and `second_test`"),
        Vec::<String>::new()
    );
}

#[test]
fn the_registry_row_is_found_by_its_tag() {
    let registry = "| a | b |\n| row (#131) | c |\n(#131) outside the table\n";
    assert_eq!(registry_row(registry, "(#131)"), Some("| row (#131) | c |"));
    assert_eq!(registry_row(registry, "(#999)"), None);
}

fn read(relative: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(relative))
        .unwrap_or_else(|error| panic!("{relative} is readable: {error}"))
}

const ERROR_ORDER_TESTS: &str = "crates/tcg-loader/tests/wire_error_order.rs";

#[test]
fn every_error_order_test_is_named_in_its_registry_row() {
    let source = read(ERROR_ORDER_TESTS);
    let names = test_function_names(&source);
    assert!(
        names.len() >= 17,
        "the tests of {ERROR_ORDER_TESTS} were not found: {names:?}"
    );
    let registry = read("docs/guardrails.md");
    let row = registry_row(&registry, "(#131)").expect("docs/guardrails.md has a (#131) row");
    let missing = missing_names(&names, row);
    assert!(
        missing.is_empty(),
        "the (#131) row of docs/guardrails.md does not name these tests of {ERROR_ORDER_TESTS}: {missing:#?}"
    );
}

#[test]
fn every_kind_list_is_named_in_adr_0057() {
    let source = read(ERROR_ORDER_TESTS);
    let names = kind_constant_names(&source);
    assert!(
        names.len() >= 4,
        "the kind lists of {ERROR_ORDER_TESTS} were not found: {names:?}"
    );
    let adr = read("docs/adr/0057-the-correctness-net-over-the-wire-format.md");
    let missing = missing_names(&names, &adr);
    assert!(
        missing.is_empty(),
        "ADR-0057 does not name these kind lists of {ERROR_ORDER_TESTS}: {missing:#?}"
    );
}
