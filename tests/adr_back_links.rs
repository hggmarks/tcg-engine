//! The ADR back-link guardrail (ticket #123, ADR-0053): an ADR that amends another carries the
//! amended ADR's back-link. A test of the root crate reads `docs/adr/*.md` (read only: tests read
//! files, never write them) and fails, naming both ADRs, when ADR X states that it amends ADR-N and
//! ADR-N has no `Amended by ADR-X`.
//!
//! The rule, over text:
//!
//! - A *sentence* ends at a `.` followed by whitespace or the end of the text, or at a line break,
//!   outside parentheses and brackets: a period inside `( )` or `[ ]` does not end it, and neither
//!   does a period inside the nested `*(Amended by ADR-NNNN: ...)*` of an older amendment.
//! - ADR X *amends* ADR-N iff one of these holds (case-sensitive; leading whitespace and `*`
//!   emphasis of a sentence are ignored):
//!   1. ADR-N is named, outside parentheses and brackets, in a sentence of X that begins with
//!      `Amends `;
//!   2. the same, for a sentence that begins with `This amends `;
//!   3. a sentence of X contains ` it amends ADR-N`, outside parentheses and brackets: only the ADR
//!      named right after `it amends`.
//!
//!   An ADR named inside a parenthesis, such as the `Amended by ADR-0042` of a clause, is not
//!   amended. A relative clause such as `ADR-0048, which already amends ADR-0034's "sees"` is not a
//!   statement of X: it begins no sentence and has no ` it amends `.
//! - The back-link exists iff the text of ADR-N contains `Amended by ADR-X` or `amended by ADR-X`.
//!
//! The functions below are pure over `&str`, each tested on fixed texts; the last test applies them
//! to the real `docs/adr/`.

use std::fs;
use std::path::PathBuf;

/// The sentences of `text`, each with its text trimmed of leading whitespace, as defined above.
fn sentences(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        let ends = depth == 0
            && (c == '\n' || (c == '.' && chars.peek().is_none_or(|next| next.is_whitespace())));
        current.push(c);
        if ends {
            found.push(std::mem::take(&mut current));
        }
    }
    found.push(current);
    found
}

/// The ADR numbers named in `sentence` outside parentheses and brackets, in order.
fn adrs_named_outside_parentheses(sentence: &str) -> Vec<u32> {
    let mut named = Vec::new();
    let mut depth = 0usize;
    let chars: Vec<char> = sentence.chars().collect();
    for (at, c) in chars.iter().enumerate() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && starts_with_at(&chars, at, "ADR-") {
            let digits: String = chars
                .iter()
                .skip(at + 4)
                .take(4)
                .take_while(|digit| digit.is_ascii_digit())
                .collect();
            if digits.len() == 4 {
                if let Ok(number) = digits.parse() {
                    named.push(number);
                }
            }
        }
    }
    named
}

fn starts_with_at(chars: &[char], at: usize, prefix: &str) -> bool {
    prefix
        .chars()
        .enumerate()
        .all(|(offset, expected)| chars.get(at + offset) == Some(&expected))
}

/// The ADR numbers that the ADR with this text states that it amends, without repeats, in order
/// (the three forms of the rule above).
fn amended_by(text: &str) -> Vec<u32> {
    let mut amended = Vec::new();
    let mut note = |number: u32| {
        if !amended.contains(&number) {
            amended.push(number);
        }
    };
    for sentence in sentences(text) {
        let body = sentence.trim_start_matches(|c: char| c.is_whitespace() || c == '*');
        if body.starts_with("Amends ") || body.starts_with("This amends ") {
            adrs_named_outside_parentheses(body)
                .into_iter()
                .for_each(&mut note);
        } else if let Some(at) = body.find(" it amends ADR-") {
            // Only the ADR right after `it amends`, and only outside parentheses and brackets.
            let (before, after) = body.split_at(at + " it amends ".len());
            if depth_of(before) == 0 {
                if let Some(first) = adrs_named_outside_parentheses(after).first() {
                    note(*first);
                }
            }
        }
    }
    amended
}

/// The parenthesis depth at the end of `text`.
fn depth_of(text: &str) -> usize {
    text.chars().fold(0usize, |depth, c| match c {
        '(' | '[' => depth + 1,
        ')' | ']' => depth.saturating_sub(1),
        _ => depth,
    })
}

/// Whether `text`, the text of an ADR, holds the back-link `Amended by ADR-NNNN` of ADR `amender`.
fn has_back_link(text: &str, amender: u32) -> bool {
    text.contains(&format!("Amended by ADR-{amender:04}"))
        || text.contains(&format!("amended by ADR-{amender:04}"))
}

/// The `(amender, amended)` pairs of `adrs` (number and text, any order) whose amended ADR has no
/// back-link to the amender, in `adrs` order. An amended ADR that is not in `adrs` has none.
fn missing_back_links(adrs: &[(u32, String)]) -> Vec<(u32, u32)> {
    let mut missing = Vec::new();
    for (amender, text) in adrs {
        for amended in amended_by(text) {
            let linked = adrs
                .iter()
                .find(|(number, _)| *number == amended)
                .is_some_and(|(_, amended_text)| has_back_link(amended_text, *amender));
            if !linked {
                missing.push((*amender, amended));
            }
        }
    }
    missing
}

#[test]
fn an_adr_amending_another_without_its_back_link_is_named() {
    let adrs = [
        (
            28,
            "# ADR-0028\n\nThe Observer. Nothing says who changed it.".to_string(),
        ),
        (
            30,
            "# ADR-0030\n\nA decision.\n\nAmends ADR-0028 (the Errors paragraph) and ADR-0029."
                .to_string(),
        ),
        (29, "# ADR-0029\n\nAn older decision.".to_string()),
    ];
    // Both amended ADRs lack the link: the pairs are exact, in the order the statement names them.
    assert_eq!(missing_back_links(&adrs), vec![(30, 28), (30, 29)]);

    // A statement without a sentence that begins with `Amends ` amends nothing.
    assert!(amended_by("This text mentions ADR-0010 and says it amends nothing.").is_empty());
    // Lowercase `amends` does not begin a statement.
    assert!(amended_by("It amends ADR-0022 (the lift above).").is_empty());
    // A heading without a period does not swallow the sentence under it.
    assert_eq!(amended_by("# A title\nAmends ADR-0010 (x)."), vec![10]);
    // Emphasis around the verb is ignored, and the verb may follow another sentence.
    assert_eq!(
        amended_by("Done. *Amends ADR-0023:* a `do` ends early."),
        vec![23]
    );
}

#[test]
fn a_sentence_beginning_this_amends_is_a_statement() {
    assert_eq!(
        amended_by("The Action. This amends ADR-0012: the shape, and ADR-0013's order."),
        vec![12, 13]
    );
    // Emphasis and leading whitespace before the verb are ignored.
    assert_eq!(amended_by("  *This amends ADR-0014:* a rule."), vec![14]);
    // `This amends` in the middle of a sentence is not a beginning.
    assert!(amended_by("We say that this amends ADR-0014.").is_empty());
}

#[test]
fn a_sentence_containing_it_amends_names_only_the_adr_right_after() {
    // `it amends ADR-0022` is a statement; ADR-0015 and ADR-0016, which the sentence only extends,
    // are not amended.
    let text = "No conflict with an accepted decision: it amends ADR-0022 (the lift above) and extends ADR-0015/ADR-0016's effects.";
    assert_eq!(amended_by(text), vec![22]);
    // Inside parentheses it is not a statement of this ADR.
    assert!(amended_by("A clause (as it amends ADR-0022 here) stays.").is_empty());
}

#[test]
fn a_relative_clause_saying_which_already_amends_is_not_a_statement() {
    // ADR-0050 says of ADR-0048 that it already amends ADR-0034: ADR-0050 amends neither.
    let text = "and Concealed (ADR-0048, which already amends ADR-0034's \"sees\"; ADR-0034 needs nothing more). Note the two orders.";
    assert!(amended_by(text).is_empty());
    let bare = "Candidates are listed by handle: ADR-0048, which already amends ADR-0034, says so.";
    assert!(amended_by(bare).is_empty());
}

#[test]
fn a_line_break_ends_a_sentence_and_emphasis_before_the_verb_is_ignored() {
    // The heading has no period, and the verb sits under it.
    assert_eq!(
        amended_by("# 0046. A title\n*Amends ADR-0040 (x)*."),
        vec![40]
    );
    // Two lines: the second line is its own sentence, so the first does not swallow it.
    assert_eq!(
        amended_by("A first line without a period\nAmends ADR-0010 (x)."),
        vec![10]
    );
}

#[test]
fn an_adr_named_inside_parentheses_or_brackets_is_not_amended() {
    assert_eq!(
        amended_by("Amends ADR-0020 (a rule *(Amended by ADR-0042: x)*) [see ADR-0043]."),
        vec![20]
    );
}

#[test]
fn a_period_inside_parentheses_does_not_end_the_amends_sentence() {
    // The period inside the parenthesis ends nothing, so ADR-0012 after it is still amended; the
    // `Amended by ADR-0042` inside a nested clause is not an amendment of ADR-0042.
    let text = "Amends ADR-0010 (a new Event. Then another), ADR-0012 (a gap *(Amended by ADR-0042: yes. Really.)*) and ADR-0014. Unrelated ADR-0099.";
    assert_eq!(amended_by(text), vec![10, 12, 14]);
    // Brackets work as parentheses do.
    assert_eq!(
        amended_by("Amends ADR-0010 [a. b], ADR-0011."),
        vec![10, 11]
    );
}

#[test]
fn a_present_back_link_is_not_missing() {
    let amender = "Amends ADR-0010 (the Events).".to_string();
    for link in [
        "*(Amended by ADR-0020: x)*",
        "was amended by ADR-0020 in part",
    ] {
        let adrs = [(20, amender.clone()), (10, format!("The Events. {link}"))];
        assert!(missing_back_links(&adrs).is_empty(), "{link}");
    }
    // A link to another ADR is not the link.
    let adrs = [
        (20, amender),
        (10, "The Events. *(Amended by ADR-0021: x)*".to_string()),
    ];
    assert_eq!(missing_back_links(&adrs), vec![(20, 10)]);
}

#[test]
fn an_amended_adr_that_does_not_exist_is_named() {
    let adrs = [(20, "Amends ADR-0010 (the Events).".to_string())];
    assert_eq!(missing_back_links(&adrs), vec![(20, 10)]);
}

fn adr_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs/adr")
}

/// Every ADR of `docs/adr/`: its number, from the first four characters of the file name, and its
/// text, in file name order.
fn read_adrs() -> Vec<(u32, String)> {
    let mut paths: Vec<PathBuf> = fs::read_dir(adr_directory())
        .expect("docs/adr is readable")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_string();
            let number = name.get(..4)?.parse().ok()?;
            Some((
                number,
                fs::read_to_string(&path).expect("an ADR is readable"),
            ))
        })
        .collect()
}

#[test]
fn every_amended_adr_carries_its_back_link() {
    let adrs = read_adrs();
    assert!(adrs.len() >= 52, "docs/adr holds the ADRs: {}", adrs.len());
    // The rule finds the statements (a test that finds none would pass for nothing).
    let statements: usize = adrs.iter().map(|(_, text)| amended_by(text).len()).sum();
    assert!(
        statements >= 40,
        "the rule finds the amendment statements of docs/adr: {statements}"
    );
    let missing = missing_back_links(&adrs);
    assert!(
        missing.is_empty(),
        "an ADR states that it amends another that has no `Amended by` line for it: {}",
        missing
            .iter()
            .map(|(amender, amended)| format!(
                "ADR-{amender:04} amends ADR-{amended:04}, which lacks `Amended by ADR-{amender:04}`"
            ))
            .collect::<Vec<_>>()
            .join("; ")
    );
}
