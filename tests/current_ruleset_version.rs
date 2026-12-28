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
