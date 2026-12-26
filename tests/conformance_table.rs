//! Guardrail (ticket #188, ADR-0080): the Conformance Table of the Leader Ruleset stays well
//! formed and every row it calls `done` names tests that exist and run.
//!
//! The table has the columns Section, Rule, Status, Ticket and the tests or the reason. Each rule of
//! its shape is a pure function of the table's text that returns one line per failure, and each has
//! a fixture here on a literal text. What the check cannot see stays in review: that the named test
//! shows what the row says, and that no section that states a rule of play is missing. The table is
//! not checked to be complete: `numbering_gaps` sees a number skipped between siblings, never a
//! missing last one.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const TABLE: &str = "rulesets/leader-ruleset/conformance.md";

/// The directories whose `.rs` files hold the tests a row may name. `crates/*/tests` are added by
/// `test_sources`.
const TEST_DIRECTORIES: [&str; 2] = ["tests", "crates/tcg-selfplay/tests/selfplay"];

/// The cells of each row of the table in `table`, in order, each with its line number counted
/// from 1: every line that starts with `|`, but the header and the separator.
fn rows(table: &str) -> Vec<(usize, Vec<String>)> {
    table
        .lines()
        .enumerate()
        .filter_map(|(index, line)| {
            let inner = line.trim_end().strip_prefix('|')?;
            let inner = inner.strip_suffix('|').unwrap_or(inner);
            let cells: Vec<String> = inner
                .split('|')
                .map(|cell| cell.trim().to_owned())
                .collect();
            let header = cells.first().is_some_and(|first| first == "Section");
            let separator = cells
                .iter()
                .all(|cell| !cell.is_empty() && cell.chars().all(|c| c == '-'));
            (!header && !separator).then_some((index + 1, cells))
        })
        .collect()
}

const STATUSES: [&str; 3] = ["done", "different on purpose", "deferred"];

const AFTER_THIS_PHASE: &str = "after this phase";

/// The start of the paragraph that lists the sections left out of the table.
const WITHOUT_A_ROW: &str = "**Sections without a row.**";

/// The chapters of the rules: each has at least one row.
const CHAPTERS: std::ops::RangeInclusive<u32> = 1..=11;

/// The numbers of a section such as `8-1-3`: two or more, separated by `-`.
fn section_numbers(text: &str) -> Option<Vec<u32>> {
    let numbers: Option<Vec<u32>> = text
        .split('-')
        .map(|number| {
            number
                .bytes()
                .all(|byte| byte.is_ascii_digit())
                .then(|| number.parse().ok())
                .flatten()
        })
        .collect();
    numbers.filter(|numbers| numbers.len() >= 2)
}

/// Whether `text` is a roadmap ticket, `[nn] #n`.
fn is_ticket(text: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    text.strip_prefix('[')
        .and_then(|rest| rest.split_once("] #"))
        .is_some_and(|(ticket, issue)| digits(ticket) && digits(issue))
}

/// The tests of the last cell of a `done` row, as (file stem, test name): one or more
/// `` `file_stem::test_name` ``, separated by `, `.
fn named_tests(cell: &str) -> Option<Vec<(&str, &str)>> {
    let word = |part: &str| {
        !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    cell.split(", ")
        .map(|part| {
            let (stem, name) = part
                .strip_prefix('`')?
                .strip_suffix('`')?
                .split_once("::")?;
            (word(stem) && word(name)).then_some((stem, name))
        })
        .collect()
}

/// What is wrong with the shape of the rows: the number of cells, the section, the rule, the
/// ticket, and the last cell by status.
fn malformed_rows(table: &str) -> Vec<String> {
    let mut failures = Vec::new();
    for (line, cells) in rows(table) {
        let [section, rule, status, ticket, last] = cells.as_slice() else {
            failures.push(format!(
                "line {line}: 5 cells expected, found {}",
                cells.len()
            ));
            continue;
        };
        if section_numbers(section).is_none() {
            failures.push(format!("line {line}: `{section}` is not a section number"));
            continue;
        }
        if rule.is_empty() {
            failures.push(format!("{section}: the rule is empty"));
        }
        if ticket == AFTER_THIS_PHASE {
            if status != "deferred" {
                failures.push(format!(
                    "{section}: only a deferred row may be {AFTER_THIS_PHASE}"
                ));
            }
        } else if !is_ticket(ticket) {
            failures.push(format!("{section}: `{ticket}` is not a ticket"));
        }
        match status.as_str() {
            "done" if named_tests(last).is_none() => failures.push(format!(
                "{section}: a done row names backticked `file_stem::test_name`, separated by `, `"
            )),
            "different on purpose" if last.is_empty() => {
                failures.push(format!(
                    "{section}: a row different on purpose gives its reason"
                ));
            }
            "deferred" if !last.is_empty() => {
                failures.push(format!("{section}: a deferred row has an empty last cell"));
            }
            _ => {}
        }
    }
    failures
}

/// The rows whose status is none of `done`, `different on purpose` and `deferred`.
fn unknown_statuses(table: &str) -> Vec<String> {
    rows(table)
        .iter()
        .filter_map(|(_, cells)| {
            let [section, _, status, _, _] = cells.as_slice() else {
                return None;
            };
            (!STATUSES.contains(&status.as_str()))
                .then(|| format!("{section}: unknown status `{status}`"))
        })
        .collect()
}

/// The sections that more than one row has.
fn duplicate_sections(table: &str) -> Vec<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (_, cells) in rows(table) {
        if let Some(section) = cells.first() {
            *counts.entry(section.clone()).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(section, count)| format!("{section}: the section has {count} rows"))
        .collect()
}

/// The names of the `#[test]` functions of a test file that are not `#[ignore]`d.
fn running_tests(source: &str) -> Vec<&str> {
    let mut tests = Vec::new();
    let mut attributes: Vec<&str> = Vec::new();
    for line in source.lines().map(str::trim) {
        if line.starts_with("#[") {
            attributes.push(line);
        } else if !line.starts_with("//") {
            let runs = attributes.contains(&"#[test]")
                && !attributes.iter().any(|a| a.starts_with("#[ignore"));
            let name = line
                .strip_prefix("pub ")
                .unwrap_or(line)
                .strip_prefix("fn ")
                .and_then(|rest| rest.split('(').next());
            if runs {
                tests.extend(name);
            }
            attributes.clear();
        }
    }
    tests
}

/// Each `file_stem::test_name` of a `done` row that is no `#[test]` that runs in the file of that
/// stem. `tests` holds each test file as its stem and its source.
fn missing_tests(table: &str, tests: &[(String, String)]) -> Vec<String> {
    let mut failures = Vec::new();
    for (_, cells) in rows(table) {
        let [section, _, status, _, last] = cells.as_slice() else {
            continue;
        };
        if status != "done" {
            continue;
        }
        for (stem, name) in named_tests(last).unwrap_or_default() {
            let files: Vec<&String> = tests
                .iter()
                .filter(|(other, _)| other == stem)
                .map(|(_, source)| source)
                .collect();
            match files.as_slice() {
                [source] if running_tests(source).contains(&name) => {}
                [] | [_] => {
                    failures.push(format!("{section}: `{stem}::{name}` is no test that runs"))
                }
                _ => failures.push(format!(
                    "{section}: more than one test file has the stem `{stem}`"
                )),
            }
        }
    }
    failures
}

/// The sections that the paragraph `**Sections without a row.**` lists.
fn sections_without_a_row(table: &str) -> BTreeSet<Vec<u32>> {
    table
        .lines()
        .skip_while(|line| !line.starts_with(WITHOUT_A_ROW))
        .take_while(|line| !line.trim().is_empty())
        .flat_map(|line| line.split([',', ' ']))
        .filter_map(|word| section_numbers(word.trim_end_matches('.')))
        .collect()
}

/// The sections that are neither in the table nor listed as without a row: a number missing among
/// its siblings, or a chapter of 1 to 11 without a row. A section that has a row and is also listed
/// is a failure too. A row does not cover a number missing among its own subsections once one of
/// them has a row or a place in the list. A missing **last** sibling is not seen, and nor is a
/// section whose subsections are all absent: the table's text does not say how many there are, so
/// that no section is missing stays in review.
fn numbering_gaps(table: &str) -> Vec<String> {
    let listed = sections_without_a_row(table);
    let with_a_row: BTreeSet<Vec<u32>> = rows(table)
        .iter()
        .filter_map(|(_, cells)| section_numbers(cells.first()?))
        .collect();
    let name = |section: &[u32]| {
        let numbers: Vec<String> = section.iter().map(u32::to_string).collect();
        numbers.join("-")
    };
    // By section, so that the failures are in the order of the rules.
    let mut failures: BTreeMap<Vec<u32>, String> = BTreeMap::new();
    for section in listed.intersection(&with_a_row) {
        let failure = format!("{}: has a row and is listed as without one", name(section));
        failures.insert(section.clone(), failure);
    }
    for chapter in CHAPTERS {
        if !with_a_row
            .iter()
            .any(|section| section.first() == Some(&chapter))
        {
            failures.insert(vec![chapter], format!("chapter {chapter} has no row"));
        }
    }
    // The highest number among the children of each section.
    let mut last_child: BTreeMap<&[u32], u32> = BTreeMap::new();
    for section in with_a_row.union(&listed) {
        for depth in 1..section.len() {
            if let (Some(parent), Some(&child)) = (section.get(..depth), section.get(depth)) {
                let last = last_child.entry(parent).or_default();
                *last = (*last).max(child);
            }
        }
    }
    for (parent, last) in last_child {
        for number in 1..=last {
            let mut child = parent.to_vec();
            child.push(number);
            let covered = with_a_row
                .union(&listed)
                .any(|section| section.starts_with(&child));
            if !covered {
                let failure = format!("{}: no row, and not listed as without one", name(&child));
                failures.insert(child, failure);
            }
        }
    }
    failures.into_values().collect()
}

fn repository() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The entries of `directory`, sorted.
fn entries(directory: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("{}: {error}", directory.display()))
        .map(|entry| entry.expect("a directory entry is read").path())
        .collect();
    entries.sort();
    entries
}

/// Every test file of the workspace, as its stem and its source.
fn test_sources() -> Vec<(String, String)> {
    let mut directories: Vec<PathBuf> = TEST_DIRECTORIES
        .iter()
        .map(|directory| repository().join(directory))
        .collect();
    directories.extend(
        entries(&repository().join("crates"))
            .into_iter()
            .map(|member| member.join("tests"))
            .filter(|tests| tests.is_dir()),
    );
    directories
        .iter()
        .flat_map(|directory| entries(directory))
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .map(|path| {
            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .expect("a test file has a name")
                .to_owned();
            (stem, read(&path))
        })
        .collect()
}

#[test]
fn the_conformance_table_of_the_leader_ruleset_is_well_formed() {
    let table = read(&repository().join(TABLE));
    let failures = [
        malformed_rows(&table),
        unknown_statuses(&table),
        duplicate_sections(&table),
        missing_tests(&table, &test_sources()),
        numbering_gaps(&table),
    ]
    .concat();
    assert!(failures.is_empty(), "{TABLE}:\n{}", failures.join("\n"));
    let rows = rows(&table);
    assert_eq!(rows.len(), 283, "the rows of {TABLE}");
    assert!(
        rows.iter().any(|(_, cells)| {
            cells.first().is_some_and(|section| section == "11-1-1")
                && cells
                    .get(2)
                    .is_some_and(|status| status == "different on purpose")
        }),
        "11-1-1 is different on purpose: the Trigger Cap"
    );
}

#[test]
fn a_malformed_conformance_row_is_named() {
    let well_formed = "\
| Section | Rule, in our words | Status | Ticket | Covered by, or why it differs |
|---|---|---|---|---|
| 1-1 | a rule | done | [63] #166 | `file::a_test` |
| 1-2 | a rule | different on purpose | [63] #166 | a reason |
| 1-3 | a rule | deferred | [70] #189 | |
| 1-4-1-1 | a rule | deferred | after this phase | |
| 1-5 | a rule | done | [63] #166 | `file::a_test`, `other_file::another_test` |
";
    assert_eq!(malformed_rows(well_formed), Vec::<String>::new());

    let malformed = "\
| 1-1 | a rule | deferred | [70] #189 |
| 1-a | a rule | deferred | [70] #189 | |
| 1 | a rule | deferred | [70] #189 | |
| 2-1 |  | deferred | [70] #189 | |
| 2-2 | a rule | deferred | #189 | |
| 2-3 | a rule | deferred | [70] | |
| 3-1 | a rule | done | [63] #166 | |
| 3-2 | a rule | done | [63] #166 | `a_test` |
| 3-3 | a rule | done | [63] #166 | `file::a_test` and more |
| 4-1 | a rule | different on purpose | [63] #166 | |
| 5-1 | a rule | deferred | [70] #189 | `file::a_test` |
| 6-1 | a rule | done | after this phase | `file::a_test` |
| 7-1 | a rule | done | [63] #166 | `file::a_test`, another_test |
| 7-2 | a rule | done | [63] #166 | `file::a_test`,`file::b_test` |
| 7-3 | a rule | done | [63] #166 | `file::a_test`, |
";
    assert_eq!(
        malformed_rows(malformed),
        [
            "line 1: 5 cells expected, found 4",
            "line 2: `1-a` is not a section number",
            "line 3: `1` is not a section number",
            "2-1: the rule is empty",
            "2-2: `#189` is not a ticket",
            "2-3: `[70]` is not a ticket",
            "3-1: a done row names backticked `file_stem::test_name`, separated by `, `",
            "3-2: a done row names backticked `file_stem::test_name`, separated by `, `",
            "3-3: a done row names backticked `file_stem::test_name`, separated by `, `",
            "4-1: a row different on purpose gives its reason",
            "5-1: a deferred row has an empty last cell",
            "6-1: only a deferred row may be after this phase",
            "7-1: a done row names backticked `file_stem::test_name`, separated by `, `",
            "7-2: a done row names backticked `file_stem::test_name`, separated by `, `",
            "7-3: a done row names backticked `file_stem::test_name`, separated by `, `",
        ]
    );
}

#[test]
fn an_unknown_conformance_status_is_named() {
    let table = "\
| 1-1 | a rule | done | [63] #166 | `file::a_test` |
| 1-2 | a rule | different on purpose | [63] #166 | a reason |
| 1-3 | a rule | deferred | [70] #189 | |
| 2-1 | a rule | Done | [63] #166 | `file::a_test` |
| 2-2 | a rule | partial | [63] #166 | |
| 2-3 | a rule |  | [63] #166 | |
";
    assert_eq!(
        unknown_statuses(table),
        [
            "2-1: unknown status `Done`",
            "2-2: unknown status `partial`",
            "2-3: unknown status ``",
        ]
    );
}

#[test]
fn a_duplicate_conformance_section_is_named() {
    let table = "\
| 1-1 | a rule | deferred | [70] #189 | |
| 1-2 | a rule | deferred | [70] #189 | |
| 1-1 | another rule | deferred | [71] #190 | |
| 1-1 | a third rule | deferred | [71] #190 | |
| 1-1-1 | a rule | deferred | [70] #189 | |
";
    assert_eq!(duplicate_sections(table), ["1-1: the section has 3 rows"]);
}

#[test]
fn a_done_row_that_names_no_existing_test_is_named() {
    let tests = [
        (
            "rules".to_owned(),
            "\
#[test]
fn a_rule_holds() {}

fn a_helper() {}

#[test]
#[ignore = \"slow\"]
fn an_ignored_test() {}

#[ignore]
#[test]
fn an_earlier_ignored_test() {}
"
            .to_owned(),
        ),
        (
            "other".to_owned(),
            "#[test]\nfn a_test_of_another_file() {}\n".to_owned(),
        ),
        ("twice".to_owned(), "#[test]\nfn a_test() {}\n".to_owned()),
        ("twice".to_owned(), String::new()),
    ];
    let table = "\
| 1-1 | a rule | done | [63] #166 | `rules::a_rule_holds` |
| 1-2 | a rule | done | [63] #166 | `rules::a_missing_test` |
| 1-3 | a rule | done | [63] #166 | `rules::a_test_of_another_file` |
| 1-4 | a rule | done | [63] #166 | `rules::a_helper` |
| 1-5 | a rule | done | [63] #166 | `rules::an_ignored_test` |
| 1-6 | a rule | done | [63] #166 | `rules::an_earlier_ignored_test` |
| 1-7 | a rule | done | [63] #166 | `nowhere::a_rule_holds` |
| 1-8 | a rule | done | [63] #166 | `twice::a_test` |
| 1-9 | a rule | deferred | [70] #189 | |
| 1-10 | a rule | different on purpose | [63] #166 | `rules::a_missing_test` |
| 1-11 | a rule | done | [63] #166 | `rules::a_rule_holds`, `other::a_test_of_another_file` |
| 1-12 | a rule | done | [63] #166 | `rules::a_rule_holds`, `rules::a_missing_test` |
";
    assert_eq!(
        missing_tests(table, &tests),
        [
            "1-2: `rules::a_missing_test` is no test that runs",
            "1-3: `rules::a_test_of_another_file` is no test that runs",
            "1-4: `rules::a_helper` is no test that runs",
            "1-5: `rules::an_ignored_test` is no test that runs",
            "1-6: `rules::an_earlier_ignored_test` is no test that runs",
            "1-7: `nowhere::a_rule_holds` is no test that runs",
            "1-8: more than one test file has the stem `twice`",
            "1-12: `rules::a_missing_test` is no test that runs",
        ]
    );
}

#[test]
fn a_gap_in_the_conformance_sections_is_named() {
    // Chapters 1 to 11 with one row each but chapter 7. A row covers its parents (3-1-1 covers
    // 3-1) and stands for its subsections only while none of them has a row or a place in the
    // list: 2-1-2 asks for 2-1-1, 6-1-1 and 6-1-3 for 6-1-2, and the listed 9-1-2 for 9-1-1.
    let table = "\
| 1-1 | a rule | deferred | [70] #189 | |
| 1-3 | a rule | deferred | [70] #189 | |
| 2-1 | a rule | deferred | [70] #189 | |
| 2-1-2 | a rule | deferred | [70] #189 | |
| 3-1-1 | a rule | deferred | [70] #189 | |
| 3-2 | a rule | deferred | [70] #189 | |
| 4-2 | a rule | deferred | [70] #189 | |
| 5-1 | a rule | deferred | [70] #189 | |
| 6-1 | a rule | deferred | [70] #189 | |
| 6-1-1 | a rule | deferred | [70] #189 | |
| 6-1-3 | a rule | deferred | [70] #189 | |
| 8-1-1 | a rule | deferred | [70] #189 | |
| 8-1-3 | a rule | deferred | [70] #189 | |
| 9-1 | a rule | deferred | [70] #189 | |
| 10-1 | a rule | deferred | [70] #189 | |
| 11-1 | a rule | deferred | [70] #189 | |

**Sections without a row.** These only define a word:
4-1, 5-1,
6-2, 9-1-2.

A later paragraph may name 1-2 without listing it.
";
    assert_eq!(
        numbering_gaps(table),
        [
            "1-2: no row, and not listed as without one",
            "2-1-1: no row, and not listed as without one",
            "5-1: has a row and is listed as without one",
            "6-1-2: no row, and not listed as without one",
            "chapter 7 has no row",
            "8-1-2: no row, and not listed as without one",
            "9-1-1: no row, and not listed as without one",
        ]
    );
}
