//! Guardrail #218: the texts that describe the current ruleset as it is now name no other version
//! of it than the `meta.version` of its YAML. They are the *Not yet* section of its `.md`, the
//! `//!` header of the script of its Golden Game and the comment lines of the tests of its Local
//! Game; the rest of the `.md` names older versions as history, on purpose.

use std::fs;
use std::path::Path;

const RULESET: &str = "rulesets/leader-ruleset/leader-ruleset.yaml";
const SPECIFICATION: &str = "rulesets/leader-ruleset/leader-ruleset.md";
const SCRIPT: &str = "crates/tcg-loader/tests/common/scripts/leader.rs";
const LOCAL_GAME: &str = "crates/tcg-wasm/tests/local_game_leader.rs";

fn read(relative: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(relative))
        .unwrap_or_else(|error| panic!("{relative}: {error}"))
}

/// The `version` of the `meta` line of a ruleset's YAML, `meta: { id: .., version: N }`.
fn ruleset_version(yaml: &str) -> Option<u32> {
    let meta = yaml.lines().find(|line| line.starts_with("meta:"))?;
    let (_, after) = meta.split_once("version:")?;
    leading_number(after.trim_start())
}

/// The number that `text` begins with.
fn leading_number(text: &str) -> Option<u32> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The versions that `text` names, as `v8` or as `version 8`.
fn named_versions(text: &str) -> Vec<u32> {
    let words: Vec<&str> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let mut versions = Vec::new();
    let mut after_the_word = false;
    for word in words {
        let number = match word.strip_prefix('v') {
            Some(digits) if digits.chars().all(|c| c.is_ascii_digit()) => leading_number(digits),
            _ if after_the_word => leading_number(word),
            _ => None,
        };
        versions.extend(number);
        after_the_word = word.eq_ignore_ascii_case("version");
    }
    versions
}

/// The *Not yet* section of a specification: from its heading to the next one.
fn not_yet_section(specification: &str) -> String {
    specification
        .lines()
        .skip_while(|line| *line != "## Not yet")
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The `//!` lines that a source file begins with.
fn module_header(source: &str) -> String {
    source
        .lines()
        .take_while(|line| line.starts_with("//!"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The comment lines of a source file: those that begin with `//`, `///` and `//!` among them.
fn comment_lines(source: &str) -> String {
    source
        .lines()
        .filter(|line| line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Each version other than `current` that a named text names; a text that is not found is a failure
/// too, so the check cannot pass for reading nothing.
fn other_versions(current: u32, texts: &[(&str, String)]) -> Vec<String> {
    let mut failures = Vec::new();
    for (name, text) in texts {
        if text.trim().is_empty() {
            failures.push(format!("{name}: no text"));
        }
        for version in named_versions(text) {
            if version != current {
                failures.push(format!("{name}: names version {version}, not {current}"));
            }
        }
    }
    failures
}

#[test]
fn the_current_ruleset_documents_name_no_other_version() {
    let current = ruleset_version(&read(RULESET)).expect("the ruleset has a `meta.version`");
    let failures = other_versions(
        current,
        &[
            (SPECIFICATION, not_yet_section(&read(SPECIFICATION))),
            (SCRIPT, module_header(&read(SCRIPT))),
            (LOCAL_GAME, comment_lines(&read(LOCAL_GAME))),
        ],
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_version_of_a_ruleset_is_read_from_its_meta() {
    assert_eq!(
        ruleset_version("# v1\nmeta: { id: leader, version: 12 }\n"),
        Some(12)
    );
    assert_eq!(ruleset_version("meta: { id: leader }\n"), None);
}

#[test]
fn a_version_is_named_in_either_form() {
    assert_eq!(
        named_versions("v8, (v10's) Version 6 and version 7; ADR-0087, div2, 3 versions"),
        vec![8, 10, 6, 7]
    );
}

#[test]
fn the_not_yet_section_ends_at_the_next_heading() {
    assert_eq!(
        not_yet_section("## Cards\nv1\n## Not yet\nv2\n### More\nv3\n## Glossary\nv4\n"),
        "v2\n### More\nv3"
    );
}

#[test]
fn the_module_header_is_the_leading_doc_lines() {
    assert_eq!(
        module_header("//! v2\n//! more\nuse a::b;\n//! v3\n"),
        "//! v2\n//! more"
    );
}

#[test]
fn an_older_version_in_a_comment_is_named_and_one_in_code_is_not() {
    let failures = |source: &str| other_versions(12, &[("c.rs", comment_lines(source))]);
    // In a module, a doc and an indented line comment.
    for source in [
        "//! the v11 decks\nfn a() {}\n",
        "/// The Seeds of the v11 decks.\nconst A: u64 = 1;\n",
        "fn a() {\n    // Version 11 of the ruleset.\n}\n",
    ] {
        assert_eq!(
            failures(source),
            vec!["c.rs: names version 11, not 12".to_owned()],
            "{source}"
        );
    }
    assert!(failures("// the v12 decks\nconst A: &str = \"v11\";\n").is_empty());
    // A source without a comment is a failure: nothing was read.
    assert_eq!(
        failures("const A: &str = \"v11\";\n"),
        vec!["c.rs: no text".to_owned()]
    );
}

#[test]
fn another_version_and_a_missing_text_are_named() {
    assert_eq!(
        other_versions(
            9,
            &[
                ("a.md", "since v9, not version 8".to_owned()),
                ("b.rs", String::new()),
            ],
        ),
        vec![
            "a.md: names version 8, not 9".to_owned(),
            "b.rs: no text".to_owned(),
        ]
    );
}
