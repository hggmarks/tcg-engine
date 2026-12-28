//! Guardrail #218 (ticket [75], #194): the texts that describe the current ruleset do not name an
//! older version of it. The current ruleset is the Leader Ruleset, at the `meta.version` of its
//! YAML. Two texts are judged: the *Not yet* section of its spec, and the `//!` header of the script
//! of its Golden Game. A version is written `v8` or `version 8`; one that is not the current one
//! fails.
//!
//! The check functions are pure over texts, each tested on fixed texts; the last test applies them
//! to the real files (read only).

use std::fs;
use std::path::PathBuf;

const RULESET: &str = "rulesets/leader-ruleset/leader-ruleset.yaml";
const SPEC: &str = "rulesets/leader-ruleset/leader-ruleset.md";
const SCRIPT: &str = "crates/tcg-loader/tests/common/scripts/leader.rs";

fn read(path: &str) -> String {
    let full = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path);
    fs::read_to_string(&full).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The `meta.version` of a ruleset text: the `version:` of its `meta:` line.
fn meta_version(yaml: &str) -> Option<u32> {
    let line = yaml.lines().find(|line| line.starts_with("meta:"))?;
    let after = line.split_once("version:")?.1.trim_start();
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The *Not yet* section of a spec: from its heading to the next heading of the same level.
fn not_yet_section(spec: &str) -> Option<&str> {
    let heading = "## Not yet\n";
    let body = &spec[spec.find(heading)?..];
    let end = body[heading.len()..]
        .find("\n## ")
        .map_or(body.len(), |at| heading.len() + at);
    Some(&body[..end])
}

/// The `//!` lines of a source file, without the marker.
fn module_doc(source: &str) -> String {
    source
        .lines()
        .filter_map(|line| line.strip_prefix("//!"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every version `text` names that is not `current`, in order: a word `vN`, or the word `version`
/// followed by a number.
fn other_versions(text: &str, current: u32) -> Vec<String> {
    let words: Vec<&str> = text
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let number = |digits: &str| {
        digits
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| digits.parse::<u32>().ok())
            .flatten()
    };
    words
        .iter()
        .enumerate()
        .filter_map(|(at, word)| {
            let (found, named) = match word.strip_prefix('v').and_then(number) {
                Some(found) => (found, (*word).to_string()),
                None if word.eq_ignore_ascii_case("version") => {
                    let found = words.get(at + 1).and_then(|next| number(next))?;
                    (found, format!("version {found}"))
                }
                None => return None,
            };
            (found != current).then_some(named)
        })
        .collect()
}

#[test]
fn the_current_version_is_the_meta_version_of_the_ruleset() {
    let yaml = "# The Leader Ruleset v8.\nmeta: { id: leader, version: 9 }\n\nparameters:\n";
    assert_eq!(meta_version(yaml), Some(9));
    assert_eq!(meta_version("parameters:\n  players: 2\n"), None);
}

#[test]
fn a_not_yet_section_that_names_an_older_version_is_named() {
    let spec = "# Spec\n\nVersion 8 added keywords.\n\n## Not yet\n\nv8 has no [Trigger]. Since \
                version 7 there are Stages.\n\n## Glossary\n\nAs in v1.\n";
    let section = not_yet_section(spec).expect("the section is there");
    assert_eq!(other_versions(section, 9), ["v8", "version 7"]);
    assert_eq!(not_yet_section("# Spec\n\n## Glossary\n"), None);
}

#[test]
fn a_golden_script_header_that_names_an_older_version_is_named() {
    let script = "//! The script (ADR-0081; the Seed and the ids of v8,\n//! ADR-0085). Version 9.\n\nuse x;\n\n/// With the decks of v7.\n";
    assert_eq!(other_versions(&module_doc(script), 9), ["v8"]);
}

#[test]
fn the_current_version_and_words_that_are_no_version_pass() {
    let text = "In v9, version 9, ADR-0085, a div2, rev8, v8x, the versions 8 and 7 are gone.";
    assert_eq!(other_versions(text, 9), Vec::<String>::new());
}

#[test]
fn the_current_ruleset_documents_name_no_older_version() {
    let current = meta_version(&read(RULESET)).expect("the ruleset has a meta.version");
    let spec = read(SPEC);
    let section = not_yet_section(&spec).expect("the spec has a `## Not yet` section");
    assert_eq!(
        other_versions(section, current),
        Vec::<String>::new(),
        "*Not yet* of {SPEC} names a version other than {current}"
    );
    assert_eq!(
        other_versions(&module_doc(&read(SCRIPT)), current),
        Vec::<String>::new(),
        "the header of {SCRIPT} names a version other than {current}"
    );
}
