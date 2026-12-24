//! Guardrail #178 (ADR-0077): a ruleset that loads can still leave a Game stuck, so each loader
//! test file that creates a Game checks Liveness over its rulesets, with `assert_live` of
//! `crates/tcg-loader/tests/common/liveness.rs`, or states why it need not.
//!
//! The check reads source text. Its threat model is an honest mistake, a new test file or a moved
//! call, and not code written to defeat it. It sees that a file calls `assert_live`, and not that
//! every ruleset of the file reaches the call: that stays in review.

use std::fs;
use std::path::Path;

/// The loader test files that create a Game and need no Liveness Check, each with its reason.
const EXEMPT: [(&str, &str); 9] = [
    ("create_game.rs", NO_TURN),
    ("duel_face_down.rs", SHIPPED),
    ("duel_golden_game.rs", SHIPPED),
    ("duel_traps.rs", SHIPPED),
    ("golden_observed_steps.rs", SHIPPED),
    ("leader_golden_game.rs", SHIPPED),
    ("observations.rs", SHIPPED),
    ("small_ruleset_end_to_end.rs", SHIPPED),
    ("tributes_and_spells.rs", SHIPPED),
];

const SHIPPED: &str = "it plays only shipped rulesets and catalogs, which self-play covers";

const NO_TURN: &str = "it creates Games only of the Small Ruleset cut before `turn:`, which has \
                       no Action, so no such Game is live: it tests creation alone";

/// `source` without its comments: each line cut at its first `//`.
fn code(source: &str) -> String {
    source
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n")
}

/// What is wrong, one message per fault: each file of `files` (name, source) that creates a Game,
/// calls no `assert_live` and is not in `exempt` (name, reason), in the order of `files`; then each
/// entry of `exempt` that has no reason or is stale, in the order of `exempt`.
fn files_without_liveness(files: &[(&str, &str)], exempt: &[(&str, &str)]) -> Vec<String> {
    let creates = |source: &str| code(source).contains(".create_game(");
    let checks = |source: &str| code(source).contains("assert_live(");
    let mut faults = Vec::new();
    for (name, source) in files {
        let exempted = exempt.iter().any(|(file, _)| file == name);
        if creates(source) && !checks(source) && !exempted {
            faults.push(format!(
                "{name}: creates a Game and never calls assert_live"
            ));
        }
    }
    for (name, reason) in exempt {
        if reason.trim().is_empty() {
            faults.push(format!("{name}: exempt without a reason"));
        }
        match files.iter().find(|(file, _)| file == name) {
            None => faults.push(format!("{name}: exempt, but there is no such file")),
            Some((_, source)) if !creates(source) => {
                faults.push(format!("{name}: exempt, but it creates no Game"));
            }
            Some((_, source)) if checks(source) => {
                faults.push(format!("{name}: exempt, but it calls assert_live"));
            }
            Some(_) => {}
        }
    }
    faults
}

const CREATES: &str =
    "fn game() {\n    let creation = ruleset\n        .create_game(&decks, Seed(1));\n}\n";

const CREATES_AND_CHECKS: &str =
    "fn game() {\n    liveness::assert_live(&ruleset, &decks);\n    ruleset.create_game(&decks, Seed(1));\n}\n";

#[test]
fn a_file_that_creates_a_game_and_checks_no_liveness_is_named() {
    assert_eq!(
        files_without_liveness(&[("a.rs", CREATES_AND_CHECKS), ("b.rs", CREATES)], &[]),
        ["b.rs: creates a Game and never calls assert_live"]
    );
}

#[test]
fn a_liveness_call_in_a_comment_does_not_count() {
    let commented = "// liveness::assert_live(&ruleset, &decks);\nfn game() {\n    ruleset.create_game(&decks, Seed(1)); // assert_live(\n}\n";
    // A comment does not make a file create a Game either.
    let talks = "//! `.create_game(` is called elsewhere.\nfn helper() {}\n";
    assert_eq!(
        files_without_liveness(&[("a.rs", commented), ("b.rs", talks)], &[]),
        ["a.rs: creates a Game and never calls assert_live"]
    );
}

#[test]
fn an_exempt_file_that_does_not_exist_is_named() {
    assert_eq!(
        files_without_liveness(&[("a.rs", CREATES_AND_CHECKS)], &[("gone.rs", "shipped")]),
        ["gone.rs: exempt, but there is no such file"]
    );
}

#[test]
fn an_exempt_file_that_creates_no_game_is_named() {
    let loads = "fn loads() {\n    load_ruleset_definition(RULESET);\n}\n";
    assert_eq!(
        files_without_liveness(&[("a.rs", loads)], &[("a.rs", "shipped")]),
        ["a.rs: exempt, but it creates no Game"]
    );
}

#[test]
fn an_exempt_file_that_checks_liveness_is_named() {
    assert_eq!(
        files_without_liveness(&[("a.rs", CREATES_AND_CHECKS)], &[("a.rs", "shipped")]),
        ["a.rs: exempt, but it calls assert_live"]
    );
}

#[test]
fn an_exemption_without_a_reason_is_named() {
    assert_eq!(
        files_without_liveness(&[("a.rs", CREATES)], &[("a.rs", "  ")]),
        ["a.rs: exempt without a reason"]
    );
}

#[test]
fn a_file_that_checks_liveness_or_is_exempt_or_creates_no_game_passes() {
    let loads = "fn loads() {\n    load_ruleset_definition(RULESET);\n}\n";
    assert_eq!(
        files_without_liveness(
            &[
                ("a.rs", CREATES_AND_CHECKS),
                ("b.rs", CREATES),
                ("c.rs", loads)
            ],
            &[("b.rs", "it plays only shipped rulesets")]
        ),
        Vec::<String>::new()
    );
}

#[test]
fn every_loader_test_file_that_creates_a_game_checks_liveness() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/tcg-loader/tests");
    let mut sources: Vec<(String, String)> = fs::read_dir(&directory)
        .expect("the loader tests are read")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .map(|path| {
            let name = path.file_name().and_then(|name| name.to_str());
            let name = name.expect("a UTF-8 file name").to_owned();
            let source = fs::read_to_string(&path).expect("a test file is read");
            (name, source)
        })
        .collect();
    sources.sort();
    let files: Vec<(&str, &str)> = sources
        .iter()
        .map(|(name, source)| (name.as_str(), source.as_str()))
        .collect();
    // The floor: the check cannot pass for reading no file.
    let creating = files
        .iter()
        .filter(|(_, source)| code(source).contains(".create_game("))
        .count();
    assert!(
        creating >= 45,
        "the loader tests were not found: {creating}"
    );

    assert_eq!(
        files_without_liveness(&files, &EXEMPT),
        Vec::<String>::new()
    );
}
