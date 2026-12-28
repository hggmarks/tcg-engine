//! The registry `docs/guardrails.md` stays true to the tests it names. Two parts, both read only:
//!
//! 1. Guardrail #146 (ticket #143, ADR-0061, the first check proposed on PR #151): the `(#131)` row
//!    names every `#[test]` function of `crates/tcg-loader/tests/wire_error_order.rs`, and ADR-0057
//!    names every `*_KINDS` constant of that file. A new table test or kind list that the registry
//!    and the ADR do not name fails, naming what is missing.
//! 2. Guardrail #159 (ADR-0065): a registry row that names a *source-text check* (a test that
//!    reads a `.rs` or `.md` text, Amended by ADR-0066: other than a `.md` under `rulesets/`) names at least one *check function* of it (a pure function of
//!    the test file that holds the rule, neither a test nor a reader) and, for each check function
//!    it names, a *fixture*: another test of the row that calls it on a literal text and reads no
//!    file. The rule is `fixture_failures`; `every_source_text_check_names_a_fixture` applies it
//!    to every row of the registry, asserts that the checks it detects are exactly
//!    `KNOWN_SOURCE_TEXT_CHECKS`, and that the `#[test]` lines of each cited file are as many as
//!    the test fns the scan found. That a named check function holds the rule and is no shared
//!    helper, and that the fixtures cover each rule and fail, stay in review
//!    (`docs/guardrails.md`, *Still in review only*).
//!
//! 3. Guardrail #157 (ADR-0066): the registry names what exists. `unnamed_fns`: every test a row
//!    names (a backticked lowercase snake_case name) is a fn of a `.rs` file the row cites;
//!    `unnamed_tests`: every `#[test]` of a file of `OWNED_TEST_FILES` is named in a row that cites
//!    it; `unregistered_checks`: every source-text check of the files under `tests/` and
//!    `crates/*/tests/` is named in some row. Their real tests are
//!    `every_test_a_registry_row_names_exists`,
//!    `every_test_of_an_owned_file_is_named_in_a_registry_row` and
//!    `every_source_text_check_is_in_the_registry`.
//!
//! The functions are pure over texts, each tested on fixed texts; the real-file tests apply them to
//! the real files. Parts 2 and 3 read rustfmt-formatted sources by their shape, on their `masked` text
//! (strings, chars and comments blanked, newlines kept): `top_level_items` finds the fns and the
//! consts, each starting at a line that begins `fn `, `pub fn `, `const ` or `pub const `; a fn
//! ends at the next line that is exactly `}`, a const at the first line that ends in `;`. A
//! closure follows whole-word references to other items. The threat model is an honest mistake,
//! not code written to defeat the check.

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

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `chars[at]` is an `r` that opens a raw string (`r"`, `r#"`, `br##"`): the number of `#` and the
/// length of the opening, up to and with the quote.
fn raw_string_opening(chars: &[char], at: usize) -> Option<(usize, usize)> {
    let previous = at.checked_sub(1).and_then(|before| chars.get(before));
    let before_that = at.checked_sub(2).and_then(|before| chars.get(before));
    let standalone = match previous {
        None => true,
        Some('b') => !before_that.is_some_and(|c| is_word_char(*c)),
        Some(c) => !is_word_char(*c),
    };
    if chars.get(at) != Some(&'r') || !standalone {
        return None;
    }
    let hashes = chars.iter().skip(at + 1).take_while(|c| **c == '#').count();
    (chars.get(at + 1 + hashes) == Some(&'"')).then_some((hashes, hashes + 2))
}

/// `chars[at]` is a `'` that opens a char literal (`'x'`, `'\n'`, `'\''`, `'\u{1F600}'`) and not a
/// lifetime (`'a`): the length of the literal, its quotes included.
fn char_literal_length(chars: &[char], at: usize) -> Option<usize> {
    match chars.get(at + 1)? {
        '\\' => {
            let close = (at + 3..at + 12).find(|index| chars.get(*index) == Some(&'\''))?;
            Some(close + 1 - at)
        }
        '\'' => None,
        _ => (chars.get(at + 2) == Some(&'\'')).then_some(3),
    }
}

/// `source` with the contents of its string literals (normal, with escapes and `\` continuations;
/// raw, with any number of `#`; byte), its char literals (not lifetimes) and its comments (line,
/// doc and block, which nest) blanked: every character of them but a newline becomes a space, the
/// quotes of a literal stay, a comment goes whole. The text keeps its length in characters and in
/// lines, so a line and a column of the masked text are those of the source. A scan of code that
/// must not see what a string or a comment says (a `fn ` at column 0 of a fixture text, a call in
/// a comment) works on this text.
fn masked(source: &str) -> String {
    fn blank(out: &mut String, c: char) {
        out.push(if c == '\n' { '\n' } else { ' ' });
    }
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        let next = chars.get(at + 1).copied();
        if c == '/' && next == Some('/') {
            while let Some(&held) = chars.get(at).filter(|held| **held != '\n') {
                blank(&mut out, held);
                at += 1;
            }
        } else if c == '/' && next == Some('*') {
            let mut depth = 0_usize;
            while let Some(&held) = chars.get(at) {
                let after = chars.get(at + 1).copied();
                if held == '/' && after == Some('*') {
                    depth += 1;
                    out.push_str("  ");
                    at += 2;
                } else if held == '*' && after == Some('/') {
                    depth = depth.saturating_sub(1);
                    out.push_str("  ");
                    at += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    blank(&mut out, held);
                    at += 1;
                }
            }
        } else if let Some((hashes, opening)) = raw_string_opening(&chars, at) {
            out.extend(chars.iter().skip(at).take(opening));
            at += opening;
            while let Some(&held) = chars.get(at) {
                let closes = held == '"'
                    && chars.iter().skip(at + 1).take(hashes).all(|c| *c == '#')
                    && chars.len() >= at + 1 + hashes;
                if closes {
                    out.extend(chars.iter().skip(at).take(1 + hashes));
                    at += 1 + hashes;
                    break;
                }
                blank(&mut out, held);
                at += 1;
            }
        } else if c == '"' {
            out.push('"');
            at += 1;
            while let Some(&held) = chars.get(at) {
                at += 1;
                if held == '"' {
                    out.push('"');
                    break;
                }
                blank(&mut out, held);
                if held == '\\' {
                    if let Some(&escaped) = chars.get(at) {
                        blank(&mut out, escaped);
                        at += 1;
                    }
                }
            }
        } else if let Some(length) = (c == '\'')
            .then(|| char_literal_length(&chars, at))
            .flatten()
        {
            out.push('\'');
            out.extend(std::iter::repeat_n(' ', length.saturating_sub(2)));
            out.push('\'');
            at += length;
        } else {
            out.push(c);
            at += 1;
        }
    }
    out
}

/// What a top-level item of a Rust source is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    Fn,
    Const,
}

/// A top-level fn or const of a Rust source: its name, its kind, whether `#[test]` marks it, its
/// text as written and its text `masked`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Item {
    name: String,
    kind: ItemKind,
    is_test: bool,
    text: String,
    code: String,
}

/// The name and kind of the item that a line of masked code starting at column 0 declares:
/// `fn name`, `pub fn name`, `const NAME` or `pub const NAME`.
fn declared_item(line: &str) -> Option<(String, ItemKind)> {
    let word = |rest: &str| -> String { rest.chars().take_while(|c| is_word_char(*c)).collect() };
    let name = |rest: &str, kind| Some((word(rest), kind)).filter(|(name, _)| !name.is_empty());
    if let Some(rest) = line
        .strip_prefix("pub fn ")
        .or_else(|| line.strip_prefix("fn "))
    {
        return name(rest, ItemKind::Fn);
    }
    let rest = line
        .strip_prefix("pub const ")
        .or_else(|| line.strip_prefix("const "))?;
    (!rest.starts_with("fn ")).then(|| name(rest, ItemKind::Const))?
}

/// The index of the last line of the item that starts at line `at` of the masked `lines`. A fn
/// ends at the next line that is exactly `}` (a fn whose first line also ends in `}` is that one
/// line); a const ends at the first line that ends in `;`.
fn item_end(lines: &[&str], at: usize, kind: ItemKind) -> usize {
    let last = lines.len().saturating_sub(1);
    let first = lines.get(at).copied().unwrap_or_default();
    let ends = |line: &str| match kind {
        ItemKind::Fn => line == "}",
        ItemKind::Const => line.trim_end().ends_with(';'),
    };
    if kind == ItemKind::Fn && first.contains('{') && first.trim_end().ends_with('}') {
        return at;
    }
    (at..lines.len())
        .find(|index| lines.get(*index).is_some_and(|line| ends(line)))
        .unwrap_or(last)
}

/// The top-level fns and consts of a Rust source, in source order, found in its `masked` text: an
/// item starts at a line that begins `fn `, `pub fn `, `const ` or `pub const `. What a string or a
/// comment says (a fixture text with a `fn` at column 0, a `}` or a call) is blank there, so it
/// starts and ends nothing. An indented fn is not an item. That is the threat model:
/// rustfmt-formatted files and honest mistakes.
fn top_level_items(source: &str) -> Vec<Item> {
    let code = masked(source);
    let lines: Vec<&str> = code.lines().collect();
    let written: Vec<&str> = source.lines().collect();
    let slice = |from: &[&str], start: usize, end: usize| -> String {
        from.get(start..=end).unwrap_or_default().join("\n")
    };
    let mut items = Vec::new();
    let mut is_test = false;
    let mut at = 0;
    while let Some(&line) = lines.get(at) {
        if let Some((name, kind)) = declared_item(line) {
            let end = item_end(&lines, at, kind);
            items.push(Item {
                name,
                kind,
                is_test,
                text: slice(&written, at, end),
                code: slice(&lines, at, end),
            });
            is_test = false;
            at = end + 1;
            continue;
        }
        let trimmed = line.trim();
        if is_test_attribute(trimmed) {
            is_test = true;
        } else if !trimmed.starts_with("#[") && !trimmed.is_empty() {
            is_test = false;
        }
        at += 1;
    }
    items
}

/// Whether a masked, trimmed line is a test attribute: `#[test]` or `#[wasm_bindgen_test]` (a test
/// of the wasm32 target, as in `crates/tcg-wasm/tests/node_smoke.rs`).
fn is_test_attribute(line: &str) -> bool {
    line == "#[test]" || line == "#[wasm_bindgen_test]"
}

/// The words of masked code: its maximal runs of identifier characters.
fn words(code: &str) -> Vec<&str> {
    code.split(|c: char| !is_word_char(c))
        .filter(|word| !word.is_empty())
        .collect()
}

/// The items of `items` that the item `name` is or refers to, transitively: it, and every fn or
/// const of the file that its masked text names as a whole word.
fn closure_items<'a>(items: &'a [Item], name: &str) -> Vec<&'a Item> {
    let mut seen: Vec<&Item> = Vec::new();
    let mut pending: Vec<&str> = vec![name];
    while let Some(next) = pending.pop() {
        if seen.iter().any(|item| item.name == next) {
            continue;
        }
        if let Some(item) = items.iter().find(|item| item.name == next) {
            pending.extend(words(&item.code));
            seen.push(item);
        }
    }
    seen
}

/// The names of the item `name` and of everything it refers to, transitively, sorted.
fn closure_of(items: &[Item], name: &str) -> Vec<String> {
    let mut names: Vec<String> = closure_items(items, name)
        .iter()
        .map(|item| item.name.clone())
        .collect();
    names.sort();
    names
}

/// What makes an item a *reader*: its code holds one of these.
const READER_MARKERS: [&str; 4] = ["read_to_string", "read_dir", "include_str!", "fs::read"];

/// What makes a text name *source text*: a string literal that ends a `.rs` or `.md` name, or is
/// the extension itself (Amended by ADR-0066: a `.md` literal that holds `rulesets/` is game data, not source text). A `#[path = "..."]` line names a module file, not a text that is read.
const SOURCE_TEXT_MARKERS: [&str; 4] = [".rs\"", ".md\"", "\"rs\"", "\"md\""];

fn is_reader(item: &Item) -> bool {
    READER_MARKERS
        .iter()
        .any(|marker| item.code.contains(marker))
}

/// Whether the marker of `SOURCE_TEXT_MARKERS` found at byte `at` of `line` ends a `.md` literal
/// whose text holds `rulesets/`: a ruleset spec or the authoring guide, read for its bytes (a
/// digest pin) or its examples. That is game data, not source text (ADR-0066).
fn ends_a_ruleset_literal(line: &str, at: usize, marker: &str) -> bool {
    marker == ".md\""
        && line
            .get(..at)
            .and_then(|head| head.rsplit('"').next())
            .is_some_and(|literal| literal.contains("rulesets/"))
}

/// Whether a Rust text names a `.rs` or `.md` file (or extension) in a string literal, other than
/// a `.md` under `rulesets/`.
fn reads_source_text(text: &str) -> bool {
    text.lines()
        .filter(|line| !line.trim_start().starts_with("#[path"))
        .any(|line| {
            SOURCE_TEXT_MARKERS.iter().any(|marker| {
                line.match_indices(marker)
                    .any(|(at, _)| !ends_a_ruleset_literal(line, at, marker))
            })
        })
}

/// The tests of `items` that `row` names: backticked whole identifiers that are `#[test]` fns.
fn named_tests<'a>(row: &str, items: &'a [Item]) -> Vec<&'a Item> {
    let spans = backticked(row);
    items
        .iter()
        .filter(|item| item.is_test && spans.contains(&item.name.as_str()))
        .collect()
}

/// Whether the test `name` is a *source-text check*: its closure holds a reader, and the text of
/// the closure names a `.rs` or `.md` file (Amended by ADR-0066: not a `.md` under `rulesets/`). Decided per test, not per file: a test that reads a
/// YAML ruleset in a file that elsewhere names `.rs` files is not one.
fn is_source_text_check(items: &[Item], name: &str) -> bool {
    let closure = closure_items(items, name);
    let text: Vec<&str> = closure.iter().map(|item| item.text.as_str()).collect();
    closure.iter().any(|item| is_reader(item)) && reads_source_text(&text.join("\n"))
}

/// The *source-text checks* the row names in `source`, in source order.
fn source_text_checks(row: &str, source: &str) -> Vec<String> {
    let items = top_level_items(source);
    named_tests(row, &items)
        .into_iter()
        .filter(|test| is_source_text_check(&items, &test.name))
        .map(|test| test.name.clone())
        .collect()
}

/// What is wrong with the rows' fixtures for the source-text checks of `source` that `row` names,
/// one message per fault, in source order. For each check T the row must name
///
/// - at least one *check function* of T: a fn of the file that is neither a test nor a reader,
///   that T's closure holds, backticked as a whole identifier (meant to be the pure function that
///   holds the rule; that it is, and no helper that every test reaches, is for the reviewer); and
/// - for each check function it names that T's closure holds, a *fixture* of it: a test the row
///   names, other than T, whose closure holds no reader and holds that function.
fn fixture_failures(row: &str, source: &str) -> Vec<String> {
    let items = top_level_items(source);
    let spans = backticked(row);
    let named = named_tests(row, &items);
    let fixtures: Vec<(&Item, Vec<String>)> = named
        .iter()
        .filter(|test| {
            !closure_items(&items, &test.name)
                .iter()
                .any(|i| is_reader(i))
        })
        .map(|test| (*test, closure_of(&items, &test.name)))
        .collect();
    let mut failures = Vec::new();
    for check in named
        .iter()
        .filter(|test| is_source_text_check(&items, &test.name))
    {
        let closure = closure_of(&items, &check.name);
        let functions: Vec<&str> = spans
            .iter()
            .copied()
            .filter(|span| {
                closure.iter().any(|name| name == span)
                    && items
                        .iter()
                        .any(|item| item.name == *span && item.kind == ItemKind::Fn)
                    && !items
                        .iter()
                        .any(|item| item.name == *span && (item.is_test || is_reader(item)))
            })
            .collect();
        if functions.is_empty() {
            failures.push(format!(
                "`{}`: the row names no check function of it",
                check.name
            ));
        }
        for function in functions {
            let called = fixtures.iter().any(|(fixture, closure)| {
                fixture.name != check.name && closure.iter().any(|name| name == function)
            });
            if !called {
                failures.push(format!(
                    "`{}`: no fixture the row names calls its check function `{function}`",
                    check.name
                ));
            }
        }
    }
    failures
}

// ---- Guardrail #157: the registry names what exists (ADR-0066)

/// The `.rs` files a row cites, in order and once each: every backticked path (it holds a `/`, so
/// the extension `.rs` alone is none) that ends in `.rs`: a test file, a source of a crate.
fn cited_rust_files(row: &str) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    for span in backticked(row) {
        if span.ends_with(".rs") && span.contains('/') && !files.iter().any(|file| file == span) {
            files.push(span.to_owned());
        }
    }
    files
}

/// The backticked spans of a row that are a *test name*: a lowercase snake_case identifier that
/// holds a `_` (so a type, a constant, a path, a crate lint and a one-word fn are none), in order
/// and once each.
fn named_identifiers(row: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for span in backticked(row) {
        let mut chars = span.chars();
        let lowercase_start = chars.next().is_some_and(|c| c.is_ascii_lowercase());
        let snake = chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if lowercase_start && snake && span.contains('_') && !names.iter().any(|name| name == span)
        {
            names.push(span.to_owned());
        }
    }
    names
}

/// Whether the masked text of a source declares `fn <name>`, at any indentation, with `name` a
/// whole identifier (`fn foo_bar` does not declare `foo`).
fn declares_fn(code: &str, name: &str) -> bool {
    let needle = format!("fn {name}");
    code.match_indices(&needle).any(|(at, _)| {
        let before = code.get(..at).and_then(|head| head.chars().next_back());
        let after = code
            .get(at + needle.len()..)
            .and_then(|tail| tail.chars().next());
        !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
    })
}

/// The test names of `row` (`named_identifiers`) that are no fn of the files it cites: of the
/// `(path, text)` pairs of `sources`, the ones whose path the row cites, each text read
/// `masked`, a fn found at any indentation (a unit test in `mod tests` counts). A row that cites
/// no `.rs` file is not checked.
fn unnamed_fns(row: &str, sources: &[(String, String)]) -> Vec<String> {
    let cited = cited_rust_files(row);
    let codes: Vec<String> = sources
        .iter()
        .filter(|(path, _)| cited.contains(path))
        .map(|(_, text)| masked(text))
        .collect();
    if cited.is_empty() {
        return Vec::new();
    }
    named_identifiers(row)
        .into_iter()
        .filter(|name| !codes.iter().any(|code| declares_fn(code, name)))
        .collect()
}

/// The `#[test]`s of `source`, the file `file`, that no row of `rows` names: a row names a test
/// when it cites `file` and holds the test's name as a backticked whole identifier. Only the
/// tests found in the masked text count (a `#[test]` in a fixture text is none).
fn unnamed_tests(file: &str, source: &str, rows: &[(usize, String)]) -> Vec<String> {
    let named: Vec<String> = rows
        .iter()
        .filter(|(_, row)| cited_test_files(row).iter().any(|cited| cited == file))
        .flat_map(|(_, row)| backticked(row).into_iter().map(str::to_owned))
        .collect();
    top_level_items(source)
        .into_iter()
        .filter(|item| item.is_test && !named.contains(&item.name))
        .map(|item| item.name)
        .collect()
}

/// The source-text checks of `source` (`is_source_text_check`, per test) that no row of `rows`
/// names as a backticked whole identifier, in source order.
fn unregistered_checks(source: &str, rows: &[(usize, String)]) -> Vec<String> {
    let named: Vec<&str> = rows.iter().flat_map(|(_, row)| backticked(row)).collect();
    let items = top_level_items(source);
    items
        .iter()
        .filter(|item| item.is_test && is_source_text_check(&items, &item.name))
        .filter(|item| !named.contains(&item.name.as_str()))
        .map(|item| item.name.clone())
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

/// The masked text of `source`, which must keep the length of `source` in characters and in lines.
fn masked_exactly(source: &str) -> String {
    let masked = masked(source);
    assert_eq!(masked.chars().count(), source.chars().count(), "{source}");
    assert_eq!(masked.lines().count(), source.lines().count(), "{source}");
    masked
}

#[test]
fn masked_blanks_the_contents_of_strings_and_keeps_their_quotes() {
    let spaces = |count: usize| " ".repeat(count);
    // An escape, with an escaped quote that does not end the string.
    assert_eq!(
        masked_exactly("let a = \"x\\\"y fn z\"; let b = 1;"),
        format!("let a = \"{}\"; let b = 1;", spaces(9))
    );
    // Raw strings with no hash, one hash (a quote inside) and two hashes (a quote and a hash).
    assert_eq!(masked_exactly("r\"a\\b\""), format!("r\"{}\"", spaces(3)));
    assert_eq!(
        masked_exactly("r#\"a \"q\" b\"# x"),
        format!("r#\"{}\"# x", spaces(7))
    );
    assert_eq!(
        masked_exactly("r##\"x \"# y\"## x"),
        format!("r##\"{}\"## x", spaces(6))
    );
    // Byte strings, raw or not; an `r` that ends an identifier opens no raw string.
    assert_eq!(masked_exactly("b\"ab\""), format!("b\"{}\"", spaces(2)));
    assert_eq!(
        masked_exactly("br#\"x\"#"),
        format!("br#\"{}\"#", spaces(1))
    );
    assert_eq!(
        masked_exactly("bar#\"x\"# \"a\""),
        format!("bar#\"{}\"# \"{}\"", spaces(1), spaces(1))
    );
    // A string that continues over lines with `\`: the newlines stay, the contents go. This is the
    // text that made a `fn ` at column 0 of a fixture start a fn (review of PR #160).
    let continued = "const TEXT: &str = \"\\\nfn inside() {}\\n\\\n\";";
    assert_eq!(
        masked_exactly(continued),
        format!("const TEXT: &str = \" \n{}\n\";", spaces(17))
    );
    // A string of several lines with no continuation.
    assert_eq!(
        masked_exactly("\"a\nfn b() {\n}\n\" end"),
        format!("\"{}\n{}\n{}\n\" end", spaces(1), spaces(8), spaces(1))
    );
}

#[test]
fn masked_blanks_chars_and_comments_and_leaves_lifetimes_alone() {
    let spaces = |count: usize| " ".repeat(count);
    // Char literals, among them the quote and the escaped quote, which must not open a string.
    assert_eq!(
        masked_exactly("'\"' + \"x\""),
        format!("' ' + \"{}\"", spaces(1))
    );
    assert_eq!(masked_exactly("'\\'' end"), format!("'{}' end", spaces(2)));
    assert_eq!(masked_exactly("'{' '}'"), "' ' ' '");
    assert_eq!(masked_exactly("b'x'"), "b' '");
    assert_eq!(masked_exactly("'\\u{1F600}'"), format!("'{}'", spaces(9)));
    // A lifetime is not a char literal.
    assert_eq!(
        masked_exactly("fn f<'a>(x: &'a str) -> &'static str {}"),
        "fn f<'a>(x: &'a str) -> &'static str {}"
    );
    // A line comment, a doc comment and an inner doc comment go whole; the newline stays.
    assert_eq!(
        masked_exactly("x // fn y {\nz"),
        format!("x {}\nz", spaces(9))
    );
    assert_eq!(
        masked_exactly("/// fn doc() {}\n//! inner\nfn real() {}"),
        format!("{}\n{}\nfn real() {{}}", spaces(15), spaces(9))
    );
    // A block comment nests and may span lines.
    assert_eq!(
        masked_exactly("/* a /* b */ c */ d"),
        format!("{} d", spaces(17))
    );
    assert_eq!(
        masked_exactly("a /* fn x() {\n}\n*/ b"),
        format!("a {}\n{}\n{} b", spaces(11), spaces(1), spaces(2))
    );
    // A string inside a comment, and a comment inside a string, are each only what they are.
    assert_eq!(
        masked_exactly("// \"not a string\nlet s = \"// not a comment\";"),
        format!("{}\nlet s = \"{}\";", spaces(16), spaces(16))
    );
    // The review's built example, a column-0 `fn` and a `}` in a string, then a real fn.
    assert_eq!(
        masked_exactly("const T: &str = \"\\\nfn inside() {\n}\\n\\\n\";\nfn real() {\n}\n"),
        format!(
            "const T: &str = \" \n{}\n{}\n\";\nfn real() {{\n}}\n",
            spaces(13),
            spaces(4)
        )
    );
}

/// A test file with one source-text check, `the_check`, that reads a file through `the_text` and
/// checks it with `violations`, and one fixture, `a_fixture`, that calls `violations` on a literal
/// text. `count` is a helper both use.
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

/// The row of `CHECK_AND_FIXTURE` that names the check, its check function and its fixture.
const FULL_ROW: &str =
    "| a check | 3 | tests/x.rs (`the_check`, `violations`, `a_fixture`) | origin |";

#[test]
fn the_fns_of_a_source_and_their_calls_are_found() {
    let items = top_level_items(CHECK_AND_FIXTURE);
    let summary: Vec<(&str, ItemKind, bool)> = items
        .iter()
        .map(|item| (item.name.as_str(), item.kind, item.is_test))
        .collect();
    assert_eq!(
        summary,
        [
            ("SOURCE", ItemKind::Const, false),
            ("the_text", ItemKind::Fn, false),
            ("violations", ItemKind::Fn, false),
            ("count", ItemKind::Fn, false),
            ("the_check", ItemKind::Fn, true),
            ("a_fixture", ItemKind::Fn, true),
        ]
    );
    // The text of an item, whole, from its first line to its closing line.
    let text_of = |name: &str| {
        items
            .iter()
            .find(|item| item.name == name)
            .map(|item| item.text.clone())
            .unwrap_or_default()
    };
    assert_eq!(text_of("SOURCE"), "const SOURCE: &str = \"src/lib.rs\";");
    assert_eq!(
        text_of("the_text"),
        "fn the_text(path: &str) -> String {\n    std::fs::read_to_string(path).unwrap_or_default()\n}"
    );
    assert_eq!(
        text_of("violations"),
        "fn violations(text: &str) -> Vec<String> {\n    count(text);\n    Vec::new()\n}"
    );
    assert_eq!(
        text_of("count"),
        "fn count(text: &str) -> usize {\n    text.len()\n}"
    );
    assert_eq!(
        text_of("the_check"),
        "fn the_check() {\n    let text = the_text(SOURCE);\n    assert!(violations(&text).is_empty());\n}"
    );
    assert_eq!(
        text_of("a_fixture"),
        "fn a_fixture() {\n    assert_eq!(violations(\"bad\"), vec![\"x\".to_owned()]);\n}"
    );
    // The code of an item is its text masked.
    let code_of = |name: &str| {
        items
            .iter()
            .find(|item| item.name == name)
            .map(|item| item.code.clone())
            .unwrap_or_default()
    };
    assert_eq!(
        code_of("SOURCE"),
        format!("const SOURCE: &str = \"{}\";", " ".repeat(10))
    );
    // The closure of an item is itself and every fn or const it names as a whole word,
    // transitively, by name order.
    assert_eq!(
        closure_of(&items, "the_check"),
        ["SOURCE", "count", "the_check", "the_text", "violations"]
    );
    assert_eq!(
        closure_of(&items, "a_fixture"),
        ["a_fixture", "count", "violations"]
    );
    assert_eq!(closure_of(&items, "count"), ["count"]);
    // A name inside a longer word is no reference; a name that is not called is one; a name in a
    // string or a comment is none.
    let near = "fn a() {\n    not_count(1);\n    let c = count;\n}\n\nfn count() {\n}\n\nfn not_count(x: u32) {\n}\n";
    assert_eq!(
        closure_of(&top_level_items(near), "a"),
        ["a", "count", "not_count"]
    );
    let hidden = "fn a() {\n    let s = \"count(1)\"; // count()\n}\n\nfn count() {\n}\n";
    assert_eq!(closure_of(&top_level_items(hidden), "a"), ["a"]);
    // One-line fns, `pub fn`, attributes between `#[test]` and the fn, and a multi-line const.
    let short = "#[test]\n#[allow(dead_code)]\npub fn first() {}\n\nfn second() {}\n\n#[test]\nfn third() {\n}\n\n#[wasm_bindgen_test]\nfn fourth() {}\n\nconst LAST: u32 = 1;\npub const TWO: [&str; 2] = [\n    \"a\",\n    \"b\",\n];\n";
    let short_items = top_level_items(short);
    let summary: Vec<(&str, ItemKind, bool)> = short_items
        .iter()
        .map(|item| (item.name.as_str(), item.kind, item.is_test))
        .collect();
    assert_eq!(
        summary,
        [
            ("first", ItemKind::Fn, true),
            ("second", ItemKind::Fn, false),
            ("third", ItemKind::Fn, true),
            ("fourth", ItemKind::Fn, true),
            ("LAST", ItemKind::Const, false),
            ("TWO", ItemKind::Const, false),
        ]
    );
    assert_eq!(
        short_items.last().map(|item| item.text.as_str()),
        Some("pub const TWO: [&str; 2] = [\n    \"a\",\n    \"b\",\n];")
    );
    // An indented fn is not a top-level one (the threat model is rustfmt-formatted files).
    assert!(top_level_items("mod m {\n    fn inner() {\n    }\n}\n").is_empty());
}

#[test]
fn a_column_zero_fn_inside_a_string_or_a_comment_is_not_an_item() {
    // The text of the review of PR #160: a fixture text with a `fn` at column 0 and a `}`, which
    // used to open a fn that swallowed the real ones after it.
    let source = "const TEXT: &str = \"\\\nfn inside() {}\\n\\\n\";\n\nconst RAW: &str = r#\"\n#[test]\nfn phantom() {\n}\n\"#;\n\n// fn in_a_comment() {}\n/*\nfn in_a_block() {\n}\n*/\n#[test]\nfn the_check() {\n    std::fs::read_to_string(\"src/lib.rs\").ok();\n}\n";
    let items = top_level_items(source);
    let summary: Vec<(&str, bool)> = items
        .iter()
        .map(|item| (item.name.as_str(), item.is_test))
        .collect();
    assert_eq!(
        summary,
        [("TEXT", false), ("RAW", false), ("the_check", true)]
    );
    // The check after the strings is seen, and it has no fixture.
    let row = "| a check | 3 | tests/x.rs (`the_check`) | origin |";
    assert_eq!(source_text_checks(row, source), ["the_check"]);
    assert_eq!(
        fixture_failures(row, source),
        ["`the_check`: the row names no check function of it"]
    );
    // A call or a name in a string is no reference: a fixture text that says `the_text(SOURCE)`
    // is not a source-text check.
    let quoting = "fn the_text() {\n    std::fs::read_to_string(\"src/lib.rs\").ok();\n}\n\n#[test]\nfn a_fixture() {\n    assert_eq!(\"the_text()\", \"x.rs\");\n}\n";
    let row = "| a check | 3 | tests/x.rs (`a_fixture`) | origin |";
    assert_eq!(source_text_checks(row, quoting), Vec::<String>::new());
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
    // A `.md` under `rulesets/` (a spec read for its bytes, the authoring guide read for its
    // examples) is game data, whether it is `include_str!`ed or named by a path.
    assert!(!reads_source_text(
        "const SPEC: &str = include_str!(\"../../rulesets/x/x.md\");\n"
    ));
    assert!(!reads_source_text("let p = \"rulesets/x/x.md\";\n"));
    assert!(!reads_source_text(
        "include_str!(\n    \"../../../rulesets/authoring-guide.md\"\n)\n"
    ));
    // Any other `.md` still is source text, and so is a `.rs` literal beside a ruleset one.
    assert!(reads_source_text(
        "const A: &str = include_str!(\"../docs/adr/0001-x.md\");\n"
    ));
    assert!(reads_source_text(
        "let p = \"rulesets/x/x.md\";\nlet q = \"docs/rulesets-notes.md\";\n"
    ));
    assert!(reads_source_text(
        "const SPEC: &str = include_str!(\"../../rulesets/x/x.md\");\nlet p = \"src/lib.rs\";\n"
    ));
    // A `rulesets/` earlier on the line, in another literal, does not exempt a later `.md`.
    assert!(reads_source_text(
        "let two = [\"rulesets/x/x.md\", \"docs/y.md\"];\n"
    ));
}

#[test]
fn a_source_text_check_naming_no_check_function_is_named() {
    // The row names the check and a fixture, but no function of the check's own.
    let row = "| a check | 3 | tests/x.rs (`the_check`, `a_fixture`) | origin |";
    assert_eq!(
        fixture_failures(row, CHECK_AND_FIXTURE),
        ["`the_check`: the row names no check function of it"]
    );
    // And the check alone.
    let alone = "| a check | 3 | tests/x.rs (`the_check`) | origin |";
    assert_eq!(
        fixture_failures(alone, CHECK_AND_FIXTURE),
        ["`the_check`: the row names no check function of it"]
    );
    // A row that names no test of the file names nothing to check.
    let other = "| a check | 3 | tests/x.rs (`some_other_test`) | origin |";
    assert_eq!(
        fixture_failures(other, CHECK_AND_FIXTURE),
        Vec::<String>::new()
    );
}

#[test]
fn a_check_function_no_fixture_calls_is_named() {
    let uncalled = "`the_check`: no fixture the row names calls its check function `violations`";
    // No fixture is named.
    let no_fixture = "| a check | 3 | tests/x.rs (`the_check`, `violations`) | origin |";
    assert_eq!(fixture_failures(no_fixture, CHECK_AND_FIXTURE), [uncalled]);
    // A fixture that calls only the helper the check also uses (a shared helper is no check function).
    let helper_only = CHECK_AND_FIXTURE.replace(
        "assert_eq!(violations(\"bad\"), vec![\"x\".to_owned()]);",
        "assert_eq!(count(\"bad\"), 3);",
    );
    assert_eq!(fixture_failures(FULL_ROW, &helper_only), [uncalled]);
    // A test that calls the check function but the row does not name.
    let unnamed = "| a check | 3 | tests/x.rs (`the_check`, `violations`) | origin |";
    assert_eq!(fixture_failures(unnamed, CHECK_AND_FIXTURE), [uncalled]);
    // A fn that is not a `#[test]` is not a fixture.
    let not_a_test = CHECK_AND_FIXTURE.replace("#[test]\nfn a_fixture", "fn a_fixture");
    assert_eq!(fixture_failures(FULL_ROW, &not_a_test), [uncalled]);
    // One of two named check functions has no fixture.
    let two = "| a check | 3 | tests/x.rs (`the_check`, `the_text`, `violations`, `a_fixture`) | origin |";
    assert_eq!(
        fixture_failures(two, CHECK_AND_FIXTURE),
        Vec::<String>::new(),
        "`the_text` is a reader, so it is no check function"
    );
    let two_checks =
        "| a check | 3 | tests/x.rs (`the_check`, `violations`, `count`, `a_fixture`) | origin |";
    let only_count = CHECK_AND_FIXTURE.replace("count(text);\n    Vec::new()", "Vec::new()");
    assert_eq!(
        fixture_failures(two_checks, &only_count),
        Vec::<String>::new(),
        "`count` is outside the closure of the check, so it is not one of its check functions"
    );
}

#[test]
fn a_fixture_calling_the_checks_function_satisfies_it() {
    assert_eq!(
        fixture_failures(FULL_ROW, CHECK_AND_FIXTURE),
        Vec::<String>::new()
    );
    // The check itself is the one source-text check the row names; the fixture is not.
    assert_eq!(
        source_text_checks(FULL_ROW, CHECK_AND_FIXTURE),
        ["the_check"]
    );
    // Both named check functions are called, by the one fixture.
    let two =
        "| a check | 3 | tests/x.rs (`the_check`, `violations`, `count`, `a_fixture`) | origin |";
    assert_eq!(
        fixture_failures(two, CHECK_AND_FIXTURE),
        Vec::<String>::new()
    );
}

#[test]
fn a_named_fn_outside_the_checks_closure_does_not_count() {
    // `elsewhere` is a pure fn the fixture calls, but the check never reaches it.
    let elsewhere = CHECK_AND_FIXTURE.replace(
        "assert_eq!(violations(\"bad\"), vec![\"x\".to_owned()]);",
        "assert_eq!(elsewhere(\"bad\"), vec![\"x\".to_owned()]);",
    )
        + "\nfn elsewhere(text: &str) -> Vec<String> {\n    vec![text.to_owned()]\n}\n";
    let row = "| a check | 3 | tests/x.rs (`the_check`, `elsewhere`, `a_fixture`) | origin |";
    assert_eq!(
        fixture_failures(row, &elsewhere),
        ["`the_check`: the row names no check function of it"]
    );
    // With the check function named too, the fixture still does not call it.
    assert_eq!(
        fixture_failures(FULL_ROW, &elsewhere),
        ["`the_check`: no fixture the row names calls its check function `violations`"]
    );
}

#[test]
fn a_fixture_must_be_pure_and_name_the_checks_function() {
    // A fixture that reads a file is no fixture: it is a second source-text check, and it has none.
    let reading = CHECK_AND_FIXTURE.replace(
        "assert_eq!(violations(\"bad\"), vec![\"x\".to_owned()]);",
        "assert_eq!(violations(&the_text(SOURCE)), vec![\"x\".to_owned()]);",
    );
    assert_eq!(
        fixture_failures(FULL_ROW, &reading),
        [
            "`the_check`: no fixture the row names calls its check function `violations`",
            "`a_fixture`: no fixture the row names calls its check function `violations`"
        ]
    );
    assert_eq!(
        source_text_checks(FULL_ROW, &reading),
        ["the_check", "a_fixture"]
    );
}

#[test]
fn a_test_reading_no_source_text_needs_no_fixture() {
    let row = "| a check | 3 | tests/x.rs (`the_check`, `violations`) | origin |";
    // A check that reads a data file (a YAML ruleset) is not a source-text check.
    let data = CHECK_AND_FIXTURE.replace("src/lib.rs", "rulesets/duel-ruleset/duel-ruleset.yaml");
    assert_eq!(fixture_failures(row, &data), Vec::<String>::new());
    assert_eq!(source_text_checks(row, &data), Vec::<String>::new());
    // Nor is it one because another fn of the file names a `.rs` file: it is decided per test.
    let other =
        format!("{data}\nfn walk(extension: &str) -> bool {{\n    extension == \"rs\"\n}}\n");
    assert_eq!(source_text_checks(row, &other), Vec::<String>::new());
    // A `#[path = "x.rs"]` attribute names a module file, not a text the test reads.
    let path_attribute = format!("#[path = \"../common/mod.rs\"]\nmod common;\n{data}");
    assert_eq!(fixture_failures(row, &path_attribute), Vec::<String>::new());
    // A test that reads nothing, in a file that names `.rs` files, is not a check either.
    let no_reader =
        "const A: &str = \"x.rs\";\n\n#[test]\nfn the_check() {\n    assert!(A.len() > 0);\n}\n";
    assert_eq!(fixture_failures(row, no_reader), Vec::<String>::new());
    // A reader through a const (`include_str!`) of a `.md` file is a source-text check.
    let included = "const DOC: &str = include_str!(\"../README.md\");\n\n#[test]\nfn the_check() {\n    assert!(DOC.len() > 0);\n}\n";
    assert_eq!(source_text_checks(row, included), ["the_check"]);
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

/// The source-text checks that `docs/guardrails.md` must be found to name, exactly: the `#[test]`s
/// the registry names that read a source or doc text. The check below asserts that the checks it
/// detects are these and no others, so it cannot pass for finding nothing (the lesson of PR #155)
/// and a new check is added here on purpose.
const KNOWN_SOURCE_TEXT_CHECKS: [&str; 25] = [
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
    "every_kind_list_is_named_in_adr_0057",
    "every_kind_of_a_game_record_and_an_action_is_reached_by_a_generated_row_or_pinned_elsewhere",
    "every_kind_of_an_observed_step_is_reached_by_a_generated_row_or_pinned_elsewhere",
    "every_kind_of_an_observed_action_is_reached_by_a_generated_row_or_pinned_elsewhere",
    "every_kind_of_a_session_error_is_reached_by_a_generated_row_or_pinned_elsewhere",
    "every_test_a_registry_row_names_exists",
    "every_test_of_an_owned_file_is_named_in_a_registry_row",
    "every_source_text_check_is_in_the_registry",
    "context_md_keeps_the_text_of_its_marked_lines",
    "the_bindings_name_no_javascript_value_beyond_strings",
    "every_adr_leaving_an_implemented_guardrail_out_of_scope_carries_its_back_link",
    "every_adr_from_the_cutoff_with_an_amends_sentence_lists_its_amended_phrases",
    "every_loader_test_file_that_creates_a_game_checks_liveness",
    "the_conformance_table_of_the_leader_ruleset_is_well_formed",
    "the_current_ruleset_documents_name_no_other_version",
];

#[test]
fn every_source_text_check_names_a_fixture() {
    let registry = read("docs/guardrails.md");
    let mut found = std::collections::BTreeSet::new();
    let mut checked_files = std::collections::BTreeSet::new();
    let mut failures = Vec::new();
    for (line, row) in registry_rows(&registry) {
        for file in cited_test_files(&row) {
            let source = read(&file);
            if checked_files.insert(file.clone()) {
                // The scan sees every test of the file: the `#[test]` lines of its masked text
                // are the `is_test` items, so a test hidden from the scan is found here.
                let attributes = masked(&source)
                    .lines()
                    .filter(|line| is_test_attribute(line.trim()))
                    .count();
                let tests = top_level_items(&source)
                    .iter()
                    .filter(|item| item.is_test)
                    .count();
                if attributes != tests {
                    failures.push(format!(
                        "{file}: {attributes} `#[test]` lines but {tests} top-level test fns found"
                    ));
                }
            }
            found.extend(source_text_checks(&row, &source));
            for message in fixture_failures(&row, &source) {
                failures.push(format!("docs/guardrails.md:{line}: {file}: {message}"));
            }
        }
    }
    // The floor is exact: neither a known check goes undetected, nor an unknown one is found.
    let known: std::collections::BTreeSet<String> = KNOWN_SOURCE_TEXT_CHECKS
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    let missing: Vec<&String> = known.difference(&found).collect();
    let unknown: Vec<&String> = found.difference(&known).collect();
    assert!(
        missing.is_empty() && unknown.is_empty(),
        "the source-text checks the registry names are not KNOWN_SOURCE_TEXT_CHECKS. Known but not found (not named in a row, or missed by the detection): {missing:?}. Found but not known (add them to the list): {unknown:?}"
    );
    assert!(
        failures.is_empty(),
        "a source-text check needs a fixture of a check function named in its row (ADR-0065):\n{}",
        failures.join("\n")
    );
}

// ---- Guardrail #157: the registry names what exists (ticket #157, ADR-0066)

/// A test file of a crate: fns at any indentation, a longer name that holds a shorter one, and
/// fns that only a string or a comment says.
const NAMED_FILE: &str = r##"
fn helper_one() {}

#[test]
fn the_first_test() {}

fn the_first_test_and_more() {}

fn pre_missing_test() {}

mod tests {
    #[test]
    fn an_indented_test() {}
}

const TEXT: &str = "fn only_in_a_string() {}";
// fn only_in_a_comment() {}
"##;

#[test]
fn a_named_test_that_no_cited_file_defines_is_named() {
    let sources = vec![
        ("tests/x.rs".to_owned(), NAMED_FILE.to_owned()),
        (
            "tests/y.rs".to_owned(),
            "#[test]\nfn only_in_the_second_file() {}\n".to_owned(),
        ),
        (
            "tests/z.rs".to_owned(),
            "fn in_a_file_the_row_does_not_cite() {}\n".to_owned(),
        ),
    ];
    // Found: a fn, a fn in `mod tests`, a helper, a fn of the second cited file. Not found: a name
    // no file has, a prefix of a longer fn, a suffix of one, a fn that a string or a comment says,
    // and a fn of a file the row does not cite. A type, a constant, a one-word name and a path are
    // no test name, and a name is reported once.
    let row = "| a | 3 | `tests/x.rs`, `tests/y.rs` (`the_first_test`, `an_indented_test`, `helper_one`, `only_in_the_second_file`, `missing_test`, `the_first`, `missing_test`, `only_in_a_string`, `only_in_a_comment`, `in_a_file_the_row_does_not_cite`, `FIRST_TEST`, `PlayError`, `helper`, `crates/x/tests/a_b.rs`) | origin |";
    assert_eq!(
        unnamed_fns(row, &sources),
        [
            "missing_test",
            "the_first",
            "only_in_a_string",
            "only_in_a_comment",
            "in_a_file_the_row_does_not_cite"
        ]
    );
    // A row that names only what exists is clean.
    let clean = "| a | 3 | `tests/x.rs` (`the_first_test`, `the_first_test_and_more`, `pre_missing_test`) | origin |";
    assert_eq!(unnamed_fns(clean, &sources), Vec::<String>::new());
    // The cited path names the file: a fn of `tests/x.rs` is not one of `tests/y.rs`.
    let other = "| a | 3 | `tests/y.rs` (`the_first_test`) | origin |";
    assert_eq!(unnamed_fns(other, &sources), ["the_first_test"]);
}

#[test]
fn a_row_citing_no_rust_file_is_not_checked() {
    let sources = vec![("tests/x.rs".to_owned(), NAMED_FILE.to_owned())];
    // Lint names, YAML keys and scripts are not fns, and a row without a `.rs` path is not read.
    let row = "| a | 2 | `clippy::unwrap_used`, `unsafe_code`, `overflow_checks`, `missing_test` in `.github/workflows/test.yml` | origin |";
    assert_eq!(unnamed_fns(row, &sources), Vec::<String>::new());
    assert_eq!(unnamed_fns(row, &[]), Vec::<String>::new());
    // The extension `.rs`, named in a row, is not a file it cites.
    let extension = "| a | 3 | a test that reads a `.rs` or `.md` text (`missing_test`) | origin |";
    assert_eq!(unnamed_fns(extension, &sources), Vec::<String>::new());
    // The same names in a row that cites a `.rs` file are checked.
    let cited = "| a | 3 | `tests/x.rs` (`overflow_checks`, `missing_test`) | origin |";
    assert_eq!(
        unnamed_fns(cited, &sources),
        ["overflow_checks", "missing_test"]
    );
    // A `.rs` path of a source is a cited file too (a unit test is named from its crate).
    let unit = [(
        "crates/x/src/lib.rs".to_owned(),
        "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a_unit_test() {}\n}\n".to_owned(),
    )];
    let unit_row = "| a | 1 | `crates/x/src/lib.rs` (`a_unit_test`, `not_a_unit_test`) | origin |";
    assert_eq!(unnamed_fns(unit_row, &unit), ["not_a_unit_test"]);
}

/// A test file with three tests, and a fixture text that holds a fourth `#[test]`.
const OWNED_FILE: &str = r###"
const FIXTURE: &str = r#"
#[test]
fn phantom() {
}
"#;

#[test]
fn first_test() {}

#[test]
fn second_test() {}

#[test]
fn third_test() {}
"###;

#[test]
fn a_test_of_an_owned_file_that_no_row_names_is_named() {
    let row = |line: usize, text: &str| (line, text.to_owned());
    let rows = vec![
        row(10, "| a | 3 | `tests/owned.rs` (`first_test`) |"),
        // Named only in a row that does not cite the file: still unnamed.
        row(11, "| b | 3 | `tests/other.rs` (`second_test`) |"),
        // A prefix of a longer name, and a name that is not backticked, name nothing.
        row(
            12,
            "| c | 3 | `tests/owned.rs` (`first_test_and_more`, third_test) |",
        ),
    ];
    assert_eq!(
        unnamed_tests("tests/owned.rs", OWNED_FILE, &rows),
        ["second_test", "third_test"]
    );
    // Naming it in a second row that cites the file is enough, whichever row holds each test.
    let mut more = rows.clone();
    more.push(row(
        13,
        "| d | 3 | `tests/owned.rs` (`third_test`, `phantom`) |",
    ));
    assert_eq!(
        unnamed_tests("tests/owned.rs", OWNED_FILE, &more),
        ["second_test"]
    );
    more.push(row(
        14,
        "| e | 3 | `tests/owned.rs`, `tests/other.rs` (`second_test`) |",
    ));
    assert_eq!(
        unnamed_tests("tests/owned.rs", OWNED_FILE, &more),
        Vec::<String>::new()
    );
    // No row at all: every test, and not the `#[test]` that a fixture text holds.
    assert_eq!(
        unnamed_tests("tests/owned.rs", OWNED_FILE, &[]),
        ["first_test", "second_test", "third_test"]
    );
}

/// A test file with two source-text checks (one reads through a helper, one through
/// `include_str!`), a test that reads a data file, and a test that reads nothing.
const CHECKS_FILE: &str = r##"
const SOURCE: &str = "src/lib.rs";
const README: &str = include_str!("../README.md");

fn the_text(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn the_check() {
    assert!(the_text(SOURCE).is_empty());
}

#[test]
fn another_check() {
    assert!(README.is_empty());
}

#[test]
fn reads_a_data_file() {
    assert!(the_text("rulesets/duel.yaml").is_empty());
}

#[test]
fn plain_test() {
    assert_eq!(1 + 1, 2);
}
"##;

#[test]
fn a_source_text_check_no_row_names_is_named() {
    let row = |line: usize, text: &str| (line, text.to_owned());
    // Neither the data reader nor the test that reads nothing is a check; both checks are found.
    assert_eq!(
        unregistered_checks(CHECKS_FILE, &[]),
        ["the_check", "another_check"]
    );
    // A row that names a check, as a whole identifier in backticks, registers it.
    let rows = vec![
        row(5, "| a | 3 | `tests/x.rs` (`the_check`) |"),
        row(
            6,
            "| b | 3 | `tests/y.rs` (`another_check_and_more`, `plain_test`) |",
        ),
    ];
    assert_eq!(unregistered_checks(CHECKS_FILE, &rows), ["another_check"]);
    // Any row registers it, whatever file the row cites.
    let both = vec![row(
        5,
        "| a | 3 | `tests/z.rs` (`the_check`, `another_check`) |",
    )];
    assert_eq!(
        unregistered_checks(CHECKS_FILE, &both),
        Vec::<String>::new()
    );
    // A test that `include_str!`s a ruleset `.md` for its bytes is no check, so no row need name it.
    let pin = "const SPEC: &str = include_str!(\"../../rulesets/x/x.md\");\n\n#[test]\nfn the_pin() {\n    assert!(!SPEC.is_empty());\n}\n";
    assert_eq!(unregistered_checks(pin, &[]), Vec::<String>::new());
    // A `#[wasm_bindgen_test]` is a test too: a check of that kind is found and must be named.
    let wasm = "fn the_text() -> String {\n    std::fs::read_to_string(\"src/lib.rs\").unwrap_or_default()\n}\n\n#[wasm_bindgen_test]\nfn the_wasm_check() {\n    assert!(the_text().is_empty());\n}\n";
    assert_eq!(unregistered_checks(wasm, &[]), ["the_wasm_check"]);
}

/// The `.rs` files under `directory` (a path relative to the root of the repository), as paths
/// relative to it, in path order.
fn rust_files_under(directory: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![directory.to_owned()];
    while let Some(next) = pending.pop() {
        let Ok(entries) = fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join(&next)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let relative = format!("{next}/{name}");
            if entry.path().is_dir() {
                pending.push(relative);
            } else if entry.path().extension().is_some_and(|ext| ext == "rs") {
                found.push(relative);
            }
        }
    }
    found.sort();
    found
}

/// The `.rs` files of the test directories of the repository: `tests/` and `crates/*/tests/`.
fn test_directory_files() -> Vec<String> {
    let mut files = rust_files_under("tests");
    let mut crates: Vec<String> =
        fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("crates"))
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
    crates.sort();
    for name in crates {
        files.extend(rust_files_under(&format!("crates/{name}/tests")));
    }
    files
}

/// The test files that rows of the registry own outright: every `#[test]` of each is named in a row
/// that cites the file. The other test files of the repository are acceptance tests whose tests
/// mostly belong to no guardrail (`crates/tcg-wasm/tests/local_game.rs`, `bindings.rs`), and a row
/// that cites one names the two or three tests that it guards.
const OWNED_TEST_FILES: [&str; 7] = [
    "tests/adr_back_links.rs",
    "tests/adr_open_items.rs",
    "tests/adr_restatements.rs",
    "tests/guardrail_registry.rs",
    "crates/tcg-loader/tests/wire_error_order.rs",
    "tests/liveness_calls.rs",
    "tests/conformance_table.rs",
];

#[test]
fn every_test_a_registry_row_names_exists() {
    let registry = read("docs/guardrails.md");
    let mut rows_checked = 0;
    let mut names_checked = 0;
    let mut failures = Vec::new();
    for (line, row) in registry_rows(&registry) {
        let files = cited_rust_files(&row);
        if files.is_empty() {
            continue;
        }
        rows_checked += 1;
        names_checked += named_identifiers(&row).len();
        let sources: Vec<(String, String)> = files
            .iter()
            .map(|file| (file.clone(), read(file)))
            .collect();
        for name in unnamed_fns(&row, &sources) {
            failures.push(format!(
                "docs/guardrails.md:{line}: `{name}` is a fn of none of {files:?}"
            ));
        }
    }
    // The floors: the check cannot pass for reading no row.
    assert!(
        rows_checked >= 15 && names_checked >= 170,
        "the registry rows were not found: {rows_checked} rows, {names_checked} names"
    );
    assert!(
        failures.is_empty(),
        "a registry row names a test that no file it cites defines (ADR-0066):\n{}",
        failures.join("\n")
    );
}

#[test]
fn every_test_of_an_owned_file_is_named_in_a_registry_row() {
    let registry = read("docs/guardrails.md");
    let rows = registry_rows(&registry);
    let mut failures = Vec::new();
    for file in OWNED_TEST_FILES {
        let source = read(file);
        let tests = top_level_items(&source)
            .iter()
            .filter(|item| item.is_test)
            .count();
        assert!(tests >= 3, "the tests of {file} were not found: {tests}");
        assert!(
            rows.iter()
                .any(|(_, row)| cited_test_files(row).iter().any(|cited| cited == file)),
            "no registry row cites {file}, an owned file"
        );
        for name in unnamed_tests(file, &source, &rows) {
            failures.push(format!("{file}: `{name}`"));
        }
    }
    assert!(
        failures.is_empty(),
        "a test of a file that registry rows own is named in no row that cites the file (ADR-0066): {}",
        failures.join("; ")
    );
}

#[test]
fn every_source_text_check_is_in_the_registry() {
    let registry = read("docs/guardrails.md");
    let rows = registry_rows(&registry);
    let mut found = std::collections::BTreeSet::new();
    let mut failures = Vec::new();
    for file in test_directory_files() {
        let source = read(&file);
        // The scan sees every test of the file, or a check could hide from it.
        let attributes = masked(&source)
            .lines()
            .filter(|line| is_test_attribute(line.trim()))
            .count();
        let items = top_level_items(&source);
        let tests = items.iter().filter(|item| item.is_test).count();
        if attributes != tests {
            failures.push(format!(
                "{file}: {attributes} `#[test]` lines but {tests} top-level test fns found"
            ));
        }
        for item in items.iter().filter(|item| item.is_test) {
            if is_source_text_check(&items, &item.name) {
                found.insert(item.name.clone());
            }
        }
        for name in unregistered_checks(&source, &rows) {
            failures.push(format!("{file}: `{name}` is named in no registry row"));
        }
    }
    // The floor is exact: the checks of the test directories are `KNOWN_SOURCE_TEXT_CHECKS`. A new
    // check, even one named only in a row that cites no `.rs` file, is added to the list, and so
    // comes under the rows of #159 (a row that cites its file, a check function, a fixture).
    let known: std::collections::BTreeSet<String> = KNOWN_SOURCE_TEXT_CHECKS
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    let missed: Vec<&String> = known.difference(&found).collect();
    let unknown: Vec<&String> = found.difference(&known).collect();
    assert!(
        missed.is_empty() && unknown.is_empty(),
        "the source-text checks of the test directories are not KNOWN_SOURCE_TEXT_CHECKS. Known but not found: {missed:?}. Found but not known (add them to the list and give their row a check function and a fixture): {unknown:?}"
    );
    assert!(
        failures.is_empty(),
        "a source-text check outside the registry, or a test hidden from the scan (ADR-0066):\n{}",
        failures.join("\n")
    );
}
