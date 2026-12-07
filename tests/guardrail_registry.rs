//! The registry `docs/guardrails.md` stays true to the tests it names. Two parts, both read only:
//!
//! 1. Guardrail #146 (ticket #143, ADR-0061, the first check proposed on PR #151): the `(#131)` row
//!    names every `#[test]` function of `crates/tcg-loader/tests/wire_error_order.rs`, and ADR-0057
//!    names every `*_KINDS` constant of that file. A new table test or kind list that the registry
//!    and the ADR do not name fails, naming what is missing.
//! 2. Guardrail #159 (ADR-0065): a registry row that names a *source-text check* (a test that
//!    reads a `.rs` or `.md` text) names at least one *fixture* of it, a test that calls the
//!    check's pure function on a literal text. The rule is `tests_without_fixture`. Whether a
//!    fixture fails for every rule of the check stays in review (`docs/guardrails.md`, *Still in
//!    review only*).
//!
//! The functions are pure over texts, each tested on fixed texts; the real-file tests apply them to
//! the real files. Part 2 reads rustfmt-formatted sources by their shape: a fn starts at a line
//! that begins with `fn ` or `pub fn ` and its body ends at the next line that is exactly `}`. The
//! threat model is an honest mistake, not code written to defeat the check.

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

/// The backticked spans of a registry row, in order (the odd pieces of a split at the backticks).
fn backticked(row: &str) -> Vec<&str> {
    row.split('`').skip(1).step_by(2).collect()
}

/// The table lines (`| ...`) of the `## Registry` section of `docs/guardrails.md`, each with its
/// line number counted from 1, header and separator included (they cite no file). The section ends
/// at the next `## ` heading.
fn registry_rows(guardrails: &str) -> Vec<(usize, String)> {
    let mut in_registry = false;
    let mut rows = Vec::new();
    for (index, line) in guardrails.lines().enumerate() {
        if line.starts_with("## ") {
            in_registry = line.trim_end() == "## Registry";
        } else if in_registry && line.starts_with('|') {
            rows.push((index + 1, line.to_owned()));
        }
    }
    rows
}

/// The test files a row cites, in order and once each: a backticked path ending in `.rs` that
/// starts with `tests/` or with `crates/<name>/tests/`.
fn cited_test_files(row: &str) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    for span in backticked(row) {
        let in_tests = span.starts_with("tests/")
            || span
                .strip_prefix("crates/")
                .and_then(|rest| rest.split_once('/'))
                .is_some_and(|(_, rest)| rest.starts_with("tests/"));
        if in_tests && span.ends_with(".rs") && !files.iter().any(|file| file == span) {
            files.push(span.to_owned());
        }
    }
    files
}

/// A top-level fn of a Rust source: its name, whether `#[test]` marks it, and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FnItem {
    name: String,
    is_test: bool,
    body: String,
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The name of the fn that a line starting at column 0 declares (`fn name` or `pub fn name`).
fn declared_fn_name(line: &str) -> Option<String> {
    let rest = line
        .strip_prefix("pub fn ")
        .or_else(|| line.strip_prefix("fn "))?;
    let name: String = rest.chars().take_while(|c| is_word_char(*c)).collect();
    (!name.is_empty()).then_some(name)
}

/// The top-level fns of a Rust source, in source order. A fn starts at a line that begins with
/// `fn ` or `pub fn `; its body ends at the next line that is exactly `}` (a fn whose first line
/// also ends in `}` is that one line). An indented `}` does not end it, so a nested block or a
/// `}` inside a continued string is safe under rustfmt; a fn that is not at column 0 is not an
/// item here. That is the threat model: rustfmt-formatted files and honest mistakes.
fn fn_items(source: &str) -> Vec<FnItem> {
    let lines: Vec<&str> = source.lines().collect();
    let mut items = Vec::new();
    let mut is_test = false;
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        if let Some(name) = declared_fn_name(line) {
            let one_line = line.contains('{') && line.trim_end().ends_with('}');
            let mut end = at;
            while !one_line && lines.get(end).is_some_and(|held| *held != "}") {
                end += 1;
            }
            let last = end.min(lines.len().saturating_sub(1));
            items.push(FnItem {
                name,
                is_test,
                body: lines.get(at..=last).unwrap_or_default().join("\n"),
            });
            is_test = false;
            at = end + 1;
            continue;
        }
        let trimmed = line.trim();
        if trimmed == "#[test]" {
            is_test = true;
        } else if !trimmed.starts_with("#[") && !trimmed.starts_with("//") {
            is_test = false;
        }
        at += 1;
    }
    items
}

/// The names that `body` calls: whole identifiers followed by `(`.
fn called_names(body: &str) -> Vec<&str> {
    let mut calls = Vec::new();
    let mut start = None;
    for (at, c) in body.char_indices() {
        match (is_word_char(c), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                if c == '(' {
                    calls.extend(body.get(from..at));
                }
                start = None;
            }
            _ => {}
        }
    }
    calls
}

/// The names of the fn `name` and of every fn of `items` it calls, transitively, sorted.
fn closure_of(items: &[FnItem], name: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut pending = vec![name.to_owned()];
    while let Some(next) = pending.pop() {
        if seen.contains(&next) {
            continue;
        }
        if let Some(item) = items.iter().find(|item| item.name == next) {
            for call in called_names(&item.body) {
                if items.iter().any(|held| held.name == call) {
                    pending.push(call.to_owned());
                }
            }
        }
        seen.push(next);
    }
    seen.sort();
    seen
}

/// What makes a fn a *reader*: its own text holds one of these.
const READER_MARKERS: [&str; 4] = ["read_to_string", "read_dir", "include_str!", "fs::read"];

/// What makes a file read *source text*: a string literal that ends a `.rs` or `.md` name, or is
/// the extension itself. A `#[path = "..."]` line names a module file, not a text that is read.
const SOURCE_TEXT_MARKERS: [&str; 4] = [".rs\"", ".md\"", "\"rs\"", "\"md\""];

fn is_reader(item: &FnItem) -> bool {
    READER_MARKERS
        .iter()
        .any(|marker| item.body.contains(marker))
}

/// Whether a Rust source names a `.rs` or `.md` file (or extension) in a string literal.
fn reads_source_text(source: &str) -> bool {
    source
        .lines()
        .filter(|line| !line.trim_start().starts_with("#[path"))
        .any(|line| {
            SOURCE_TEXT_MARKERS
                .iter()
                .any(|marker| line.contains(marker))
        })
}

/// The tests of `source` that `row` names (backticked whole identifiers that are `#[test]` fns of
/// `source`), in source order.
fn named_tests(row: &str, source: &str) -> Vec<String> {
    let spans = backticked(row);
    test_function_names(source)
        .into_iter()
        .filter(|name| spans.contains(&name.as_str()))
        .collect()
}

/// The *source-text checks* the row names in `source`: its named tests whose closure holds a
/// reader, in a file that reads source text.
fn source_text_checks(row: &str, source: &str) -> Vec<String> {
    if !reads_source_text(source) {
        return Vec::new();
    }
    let items = fn_items(source);
    let reads = |name: &str| {
        closure_of(&items, name).iter().any(|called| {
            items
                .iter()
                .any(|item| item.name == *called && is_reader(item))
        })
    };
    named_tests(row, source)
        .into_iter()
        .filter(|name| items.iter().any(|item| item.name == *name) && reads(name))
        .collect()
}

/// The source-text checks of `source` that `row` names without a fixture. A *fixture* of a check
/// is another test the row names, whose closure holds no reader and shares with the check's
/// closure a fn that is neither a reader nor a test: it calls the check's pure function on a text
/// of its own.
fn tests_without_fixture(row: &str, source: &str) -> Vec<String> {
    let items = fn_items(source);
    let named = named_tests(row, source);
    let is_reader_name = |name: &str| {
        items
            .iter()
            .any(|item| item.name == name && is_reader(item))
    };
    let is_plain = |name: &str| {
        items
            .iter()
            .any(|item| item.name == name && !is_reader(item) && !item.is_test)
    };
    source_text_checks(row, source)
        .into_iter()
        .filter(|check| {
            let checked = closure_of(&items, check);
            !named.iter().any(|fixture| {
                let called = closure_of(&items, fixture);
                fixture != check
                    && items
                        .iter()
                        .any(|item| item.name == *fixture && item.is_test)
                    && !called.iter().any(|name| is_reader_name(name))
                    && called
                        .iter()
                        .any(|name| checked.contains(name) && is_plain(name))
            })
        })
        .collect()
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
    assert!(body_of("the_text").contains("unwrap_or_default"));
    assert!(!body_of("violations").contains("unwrap_or_default"));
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
    // It becomes a source-text check itself, so both are reported.
    assert_eq!(
        tests_without_fixture(row, &reading),
        vec!["the_check".to_owned(), "a_fixture".to_owned()]
    );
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
    // A fixture that shares only a reader with the check does not count either (it is a check too).
    let shares_reader = CHECK_AND_FIXTURE.replace(
        "assert_eq!(violations(\"bad\"), vec![\"x\".to_owned()]);",
        "assert_eq!(the_text(\"bad\").len(), 0);",
    );
    assert_eq!(
        tests_without_fixture(row, &shares_reader),
        vec!["the_check".to_owned(), "a_fixture".to_owned()]
    );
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
