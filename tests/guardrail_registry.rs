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

// ---- Guardrail #159: a source-text check names a fixture (ticket #159, ADR-0065)

/// A test file with one source-text check, `the_check`, that reads a file through `the_text`, and
/// one fixture, `a_fixture`, that calls the check's pure function `violations` on a literal text.
const CHECK_AND_FIXTURE: &str = r#"
const SOURCE: &str = "src/lib.rs";

fn the_text(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn violations(text: &str) -> Vec<String> {
    count(text);
    Vec::new()
}

fn count(text: &str) -> usize {
    text.len()
}

#[test]
fn the_check() {
    let text = the_text(SOURCE);
    assert!(violations(&text).is_empty());
}

#[test]
fn a_fixture() {
    assert_eq!(violations("bad"), vec!["x".to_owned()]);
}
"#;

#[test]
fn the_fns_of_a_source_and_their_calls_are_found() {
    let items = fn_items(CHECK_AND_FIXTURE);
    let names: Vec<&str> = items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(
        names,
        ["the_text", "violations", "count", "the_check", "a_fixture"]
    );
    let tests: Vec<&str> = items
        .iter()
        .filter(|item| item.is_test)
        .map(|item| item.name.as_str())
        .collect();
    assert_eq!(tests, ["the_check", "a_fixture"]);
    // A body ends at the first line that is exactly `}`, so the next fn's body is its own.
    let body_of = |name: &str| {
        items
            .iter()
            .find(|item| item.name == name)
            .map(|item| item.body.as_str())
            .unwrap_or_default()
    };
    assert!(body_of("the_text").contains("read_to_string"));
    assert!(!body_of("violations").contains("read_to_string"));
    assert!(body_of("violations").contains("count(text);"));
    assert!(!body_of("count").contains("count(text)"));
    // The closure of a fn is itself and every same-file fn it calls, transitively, by name order.
    assert_eq!(
        closure_of(&items, "the_check"),
        ["count", "the_check", "the_text", "violations"]
    );
    assert_eq!(
        closure_of(&items, "a_fixture"),
        ["a_fixture", "count", "violations"]
    );
    assert_eq!(closure_of(&items, "count"), ["count"]);
    // A name inside a longer identifier, and a name not followed by `(`, is not a call.
    let near = "fn a() {\n    not_count(1);\n    let c = count;\n}\n\nfn count() {\n}\n\nfn not_count(x: u32) {\n}\n";
    let near_items = fn_items(near);
    assert_eq!(closure_of(&near_items, "a"), ["a", "not_count"]);
    // One-line fns, `pub fn`, and attributes between `#[test]` and the fn.
    let short = "#[test]\n#[allow(dead_code)]\npub fn first() {}\n\nfn second() {}\n\n#[test]\nfn third() {\n}\n";
    let short_items = fn_items(short);
    let summary: Vec<(&str, bool)> = short_items
        .iter()
        .map(|item| (item.name.as_str(), item.is_test))
        .collect();
    assert_eq!(
        summary,
        [("first", true), ("second", false), ("third", true)]
    );
    // An indented fn is not a top-level one (the threat model is rustfmt-formatted files).
    assert!(fn_items("mod m {\n    fn inner() {\n    }\n}\n").is_empty());
}

#[test]
fn a_file_reads_source_text_when_a_literal_names_a_rs_or_md_file() {
    assert!(reads_source_text(
        "const A: &str = \"docs/guardrails.md\";\n"
    ));
    assert!(reads_source_text("let p = dir.join(\"mod.rs\");\n"));
    assert!(reads_source_text("name.ends_with(\".md\")\n"));
    assert!(reads_source_text("extension == \"rs\"\n"));
    assert!(reads_source_text("extension == \"md\"\n"));
    assert!(!reads_source_text(
        "const A: &str = \"rulesets/duel.yaml\";\n"
    ));
    assert!(!reads_source_text("let words = \"rsvp\";\n"));
}

#[test]
fn a_source_text_check_without_a_fixture_is_named() {
    let row = "| a check | 3 | tests/x.rs (`the_check`) | origin |";
    assert_eq!(
        tests_without_fixture(row, CHECK_AND_FIXTURE),
        vec!["the_check".to_owned()]
    );
    // A row that names no test of the file names nothing to check.
    let other = "| a check | 3 | tests/x.rs (`some_other_test`) | origin |";
    assert_eq!(
        tests_without_fixture(other, CHECK_AND_FIXTURE),
        Vec::<String>::new()
    );
}

#[test]
fn a_fixture_calling_the_checks_function_satisfies_it() {
    let row = "| a check | 3 | tests/x.rs (`the_check`, `a_fixture`) | origin |";
    assert_eq!(
        tests_without_fixture(row, CHECK_AND_FIXTURE),
        Vec::<String>::new()
    );
    // The check itself is among the real-text tests the row names; the fixture is not.
    assert_eq!(
        source_text_checks(row, CHECK_AND_FIXTURE),
        vec!["the_check".to_owned()]
    );
}

#[test]
fn a_fixture_must_be_pure_named_and_share_the_checks_function() {
    let only = vec!["the_check".to_owned()];
    // A fixture that reads a file is no fixture: it is a second check.
    let reading = CHECK_AND_FIXTURE.replace(
        "assert_eq!(violations(\"bad\"), vec![\"x\".to_owned()]);",
        "assert_eq!(violations(&the_text(SOURCE)), vec![\"x\".to_owned()]);",
    );
    let row = "| a check | 3 | tests/x.rs (`the_check`, `a_fixture`) | origin |";
    assert_eq!(tests_without_fixture(row, &reading), only);
    // A fixture the row does not name does not count.
    let unnamed = "| a check | 3 | tests/x.rs (`the_check`) | origin |";
    assert_eq!(tests_without_fixture(unnamed, CHECK_AND_FIXTURE), only);
    // A fixture that calls a fn the check does not use does not count.
    let unrelated = CHECK_AND_FIXTURE.replace(
        "assert_eq!(violations(\"bad\"), vec![\"x\".to_owned()]);",
        "assert_eq!(elsewhere(\"bad\"), vec![\"x\".to_owned()]);",
    )
        + "\nfn elsewhere(text: &str) -> Vec<String> {\n    vec![text.to_owned()]\n}\n";
    assert_eq!(tests_without_fixture(row, &unrelated), only);
    // A fixture that shares only a reader with the check does not count either.
    let shares_reader = CHECK_AND_FIXTURE.replace(
        "assert_eq!(violations(\"bad\"), vec![\"x\".to_owned()]);",
        "assert_eq!(the_text(\"bad\").len(), 0);",
    );
    assert_eq!(tests_without_fixture(row, &shares_reader), only);
    // A test of the row that is not a `#[test]` is not a fixture.
    let not_a_test = CHECK_AND_FIXTURE.replace("#[test]\nfn a_fixture", "fn a_fixture");
    assert_eq!(tests_without_fixture(row, &not_a_test), only);
}

#[test]
fn a_test_reading_no_source_text_needs_no_fixture() {
    // A check that reads a data file (a YAML ruleset) is not a source-text check.
    let data = CHECK_AND_FIXTURE.replace("src/lib.rs", "rulesets/duel-ruleset/duel-ruleset.yaml");
    let row = "| a check | 3 | tests/x.rs (`the_check`) | origin |";
    assert_eq!(tests_without_fixture(row, &data), Vec::<String>::new());
    assert_eq!(source_text_checks(row, &data), Vec::<String>::new());
    // A `#[path = "x.rs"]` attribute names a module file, not a text the test reads.
    let path_attribute = format!("#[path = \"../common/mod.rs\"]\nmod common;\n{data}");
    assert_eq!(
        tests_without_fixture(row, &path_attribute),
        Vec::<String>::new()
    );
    // A test that reads nothing, in a file that names `.rs` files, is not a check either.
    let no_reader =
        "const A: &str = \"x.rs\";\n\n#[test]\nfn the_check() {\n    assert!(true);\n}\n";
    assert_eq!(tests_without_fixture(row, no_reader), Vec::<String>::new());
}

#[test]
fn a_registry_row_names_the_test_files_it_cites() {
    let registry = "\
# Guardrails\n\
\n\
| Guardrail | Layer |\n\
|---|---|\n\
| a (`tests/a.rs`, `crates/tcg-wire/tests/b.rs`, `docs/c.md`, `src/d.rs`, `crates/x/tests/s/e.rs`) | 3 |\n\
\n\
## Registry\n\
\n\
| Guardrail | Layer |\n\
|---|---|\n\
| one (`tests/f.rs`) | 3 |\n\
| two | 2 |\n\
\n\
## Still in review only\n\
\n\
| row (`tests/g.rs`) | x |\n";
    let rows = registry_rows(registry);
    // Every table line under `## Registry`, the header and the separator included (they cite no
    // file), with its line number from 1; the tables before and after are not read.
    assert_eq!(
        rows,
        vec![
            (9, "| Guardrail | Layer |".to_owned()),
            (10, "|---|---|".to_owned()),
            (11, "| one (`tests/f.rs`) | 3 |".to_owned()),
            (12, "| two | 2 |".to_owned())
        ]
    );
    let row = "| a (`tests/a.rs`, `crates/tcg-wire/tests/b.rs`, `docs/c.md`, `src/d.rs`, `crates/x/tests/s/e.rs`, `crates/y/src/f.rs`) | 3 |";
    assert_eq!(
        cited_test_files(row),
        vec![
            "tests/a.rs".to_owned(),
            "crates/tcg-wire/tests/b.rs".to_owned(),
            "crates/x/tests/s/e.rs".to_owned()
        ]
    );
}

/// The names of the source-text checks that `docs/guardrails.md` must be found to name: a floor,
/// so that the check below cannot pass for finding nothing (the lesson of PR #155, where a floor
/// counted citations the check never examined). Each is a `#[test]` that reads a source or doc
/// text; the list only grows.
const KNOWN_SOURCE_TEXT_CHECKS: [&str; 10] = [
    "every_amended_adr_carries_its_back_link",
    "every_back_link_is_named_in_its_amenders_amends_sentence",
    "every_existing_adr_keeps_the_text_of_its_lines",
    "every_new_back_link_line_stands_under_the_title",
    "every_decided_open_item_is_amended_in_its_adr",
    "every_restated_amended_phrase_is_marked",
    "every_error_order_test_is_named_in_its_registry_row",
    "the_engine_source_names_no_std_io",
    "the_play_code_builds_session_errors_only_through_play_error",
    "every_source_text_check_names_a_fixture",
];

#[test]
fn every_source_text_check_names_a_fixture() {
    let registry = read("docs/guardrails.md");
    let mut found = Vec::new();
    let mut failures = Vec::new();
    for (line, row) in registry_rows(&registry) {
        for file in cited_test_files(&row) {
            let source = read(&file);
            found.extend(source_text_checks(&row, &source));
            for test in tests_without_fixture(&row, &source) {
                failures.push(format!(
                    "docs/guardrails.md:{line}: `{test}` of {file} reads source text and the row names no fixture for it"
                ));
            }
        }
    }
    // The floor: the checks that exist are found, so an empty list of failures means something.
    let not_found: Vec<&&str> = KNOWN_SOURCE_TEXT_CHECKS
        .iter()
        .filter(|name| !found.iter().any(|found| found == **name))
        .collect();
    assert!(
        not_found.is_empty(),
        "docs/guardrails.md names no row for these known source-text checks (or the detection missed them): {not_found:?}"
    );
    assert!(
        failures.is_empty(),
        "a source-text check needs a fixture named in its row (ADR-0065):\n{}",
        failures.join("\n")
    );
}
