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
//! The functions below are pure over `&str`, each tested on fixed texts; the real-repo tests apply
//! them to `docs/adr/`.
//!
//! The second part is guardrail #147 (ADR-0062), the reverse: an ADR-N that carries `Amended by
//! ADR-X` (or `amended by`, `Superseded by`, `superseded by`, at any marker depth and on the top
//! line) is named by ADR-X: `amended_by(text of X)` contains N. A citation of ADR-N itself is not a
//! back-link; a pair whose X is below `FIRST_AMENDS_SENTENCE_ADR` (ADR-0053, which introduced the
//! `Amends` sentence rule) is grandfathered; `KNOWN_UNLINKED` lists the pairs that only cite X in
//! passing, and the test fails on an entry that has become linked, so the list only shrinks.
//!
//! The third part is guardrail #135 (ticket #140, ADR-0058): *an amended clause keeps its text*.
//! Each ADR of `docs/adr/` is compared with its version at the merge base with `origin/main`: a
//! line that existed may only gain a marker (`*(Amended by ADR-NNNN: ...)*`) or nested markers
//! inside a marker, at every depth; a reworded or deleted line, and a deleted or reworded marker at any
//! depth, fail, naming the ADR and the line.
//!
//! The fourth part is guardrail #156 (ADR-0064): *a back-link line stands under the title*. A top
//! back-link line (it begins `Amended by ADR-` or `Superseded by ADR-` once its leading `*` is
//! stripped) that is new against the same merge base stands in the top block, the blank lines and
//! back-link lines right after the title, and not after the first other line. An old trailing
//! line is never checked, so no allowlist is needed.
//!
//! The fifth part is guardrail #148 (ADR-0067): *a marked `CONTEXT.md` line keeps its text*. A line
//! of `CONTEXT.md` that carries a marker (a standard one, or `Amended by ADR-` / `Superseded by
//! ADR-` followed by a digit in any form) is still there against the merge base, with the same text
//! and its markers surviving, and may only gain a standard marker; a reworded or new line may not
//! be given one. Lines without a marker are free: `context_failures`.
//!
//! The sixth part is guardrail #162 (ticket #165, ADR-0068): *an implemented guardrail's
//! out-of-scope mentions are linked*. ADR X implements guardrail #N iff its text holds `Guardrail
//! #N` (capital G) outside parentheses and brackets (`implemented_guardrails`; a lowercase or
//! parenthesised mention is a citation). An older ADR that names `#N` in an Out-of-Scope Clause
//! (`guardrails_left_out_of_scope`: a paragraph that begins `Out of scope`, or a bullet that holds
//! it) carries `Amended by ADR-X`: `missing_guardrail_back_links` names each (older ADR,
//! implementer, guardrail) that does not. Only older ADRs are named, and there is no cutoff.

use std::fs;
use std::io::Write;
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

/// Whether a file name of `docs/adr/` is an ADR: four digits, a `-` and the `.md` extension. The
/// registry `open-items.md` and any other document of the directory are not ADRs (ticket #140).
fn is_adr_file_name(name: &str) -> bool {
    let mut chars = name.chars();
    let digits = chars.by_ref().take(4).filter(char::is_ascii_digit).count();
    digits == 4 && chars.next() == Some('-') && name.ends_with(".md")
}

#[test]
fn only_a_file_named_with_four_digits_and_a_dash_is_an_adr() {
    assert!(is_adr_file_name("0058-known-gaps.md"));
    assert!(!is_adr_file_name("open-items.md"));
    assert!(!is_adr_file_name("README.md"));
    assert!(!is_adr_file_name("0058.md"));
    assert!(!is_adr_file_name("0058-known-gaps.txt"));
    assert!(!is_adr_file_name("058-known-gaps.md"));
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
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_adr_file_name)
        })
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

// ---- Guardrail #147: a back-link is named in its amender's `Amends` sentence (ADR-0062)

/// The ADR numbers that the text of an ADR cites in a back-link form (`Amended by ADR-X`,
/// `amended by ADR-X`, `Superseded by ADR-X`, `superseded by ADR-X`), at any marker depth and on
/// the top `Amended by ADR-X:` line, without repeats, in order of first citation.
fn cited_amenders(text: &str) -> Vec<u32> {
    const FORMS: [&str; 4] = [
        "Amended by ADR-",
        "amended by ADR-",
        "Superseded by ADR-",
        "superseded by ADR-",
    ];
    let mut found: Vec<(usize, u32)> = Vec::new();
    for form in FORMS {
        for (at, _) in text.match_indices(form) {
            let digits: String = text[at + form.len()..]
                .chars()
                .take(4)
                .take_while(char::is_ascii_digit)
                .collect();
            if digits.len() == 4 {
                if let Ok(number) = digits.parse() {
                    found.push((at, number));
                }
            }
        }
    }
    found.sort_by_key(|(at, _)| *at);
    let mut cited = Vec::new();
    for (_, number) in found {
        if !cited.contains(&number) {
            cited.push(number);
        }
    }
    cited
}

/// The first ADR whose back-link is checked as a cited amender: ADR-0053 introduced the `Amends`
/// sentence rule (`amended_by`). Earlier ADRs recorded their amendments in prose ("Conflicts,
/// amended in place ...") that the rule does not read, and those amendments are recorded there: a
/// pair `(N, X)` with `X` below this number is grandfathered, not backfilled (ADR-0062).
const FIRST_AMENDS_SENTENCE_ADR: u32 = 53;

/// The `(amended, cited)` pairs of `adrs` (number and text, any order) that are missing from the
/// `Amends` sentences, for the cited ADRs from `first_checked` on: ADR `amended` cites ADR `cited`
/// in a back-link form, and `cited` does not state that it amends `amended` by the rule of ADR-0053
/// (`amended_by`). A cited ADR that is not in `adrs` is missing, too. An ADR citing itself (the
/// text that describes the `Amended by` line it adds) is not a back-link and is never missing.
fn missing_amends_from(adrs: &[(u32, String)], first_checked: u32) -> Vec<(u32, u32)> {
    let mut missing = Vec::new();
    for (amended, text) in adrs {
        for cited in cited_amenders(text) {
            if cited == *amended || cited < first_checked {
                continue;
            }
            let named = adrs
                .iter()
                .find(|(number, _)| *number == cited)
                .is_some_and(|(_, amender_text)| amended_by(amender_text).contains(amended));
            if !named {
                missing.push((*amended, cited));
            }
        }
    }
    missing
}

/// The number of `(amended, cited)` citations of `adrs` that `missing_amends_from` looks at: the
/// citations of an ADR other than itself, with `cited` from `first_checked` on.
fn checked_citations(adrs: &[(u32, String)], first_checked: u32) -> usize {
    adrs.iter()
        .map(|(amended, text)| {
            cited_amenders(text)
                .into_iter()
                .filter(|cited| cited != amended && *cited >= first_checked)
                .count()
        })
        .sum()
}

/// `missing_amends_from` the first ADR with an `Amends` sentence rule.
fn missing_amends(adrs: &[(u32, String)]) -> Vec<(u32, u32)> {
    missing_amends_from(adrs, FIRST_AMENDS_SENTENCE_ADR)
}

/// The pairs of `known` that are not missing in `adrs` (from `first_checked` on): stale entries of
/// the allowlist.
fn stale_known_unlinked(
    adrs: &[(u32, String)],
    known: &[(u32, u32)],
    first_checked: u32,
) -> Vec<(u32, u32)> {
    let missing = missing_amends_from(adrs, first_checked);
    known
        .iter()
        .copied()
        .filter(|pair| !missing.contains(pair))
        .collect()
}

/// The back-links whose cited ADR does not amend the ADR that carries them, and cannot be fixed:
/// the marker only cites the other ADR in passing, and an existing line is never reworded
/// (ADR-0058, #135). The list only shrinks: an entry whose pair has become linked fails the test.
/// `(ADR that carries the marker, ADR the marker cites)`, each with a reason.
const KNOWN_UNLINKED: [(u32, u32); 1] = [
    // ADR-0058 quotes `*amended by ADR-0054: ...*` as an example of a marker that does not use the
    // fixed opening (PR #130); ADR-0054 does not amend ADR-0058 (written after it, it is a content
    // hash decision). A passing citation in a line that cannot be reworded.
    (58, 54),
];

#[test]
fn a_back_link_whose_amender_does_not_name_it_is_named() {
    let adrs = [
        (
            10,
            "# ADR-0010\n\nA rule. *(Amended by ADR-0020: x)* *(Amended by ADR-0021: y)*"
                .to_string(),
        ),
        (20, "# ADR-0020\n\nAmends ADR-0010 (the rule).".to_string()),
        (21, "# ADR-0021\n\nAmends ADR-0011 (another).".to_string()),
    ];
    // ADR-0021 does not name ADR-0010: exactly that pair.
    assert_eq!(missing_amends_from(&adrs, 0), vec![(10, 21)]);
    // ADR-0021 states it amends nothing at all.
    let silent = [
        (10, "A rule. *(Amended by ADR-0021: y)*".to_string()),
        (21, "Nothing here.".to_string()),
    ];
    assert_eq!(missing_amends_from(&silent, 0), vec![(10, 21)]);
}

#[test]
fn a_back_link_named_in_the_amends_sentence_is_not_missing() {
    let adrs = [
        (10, "A rule. *(Amended by ADR-0020: x)*".to_string()),
        (20, "Amends ADR-0010 (the rule) and ADR-0011.".to_string()),
        (11, "Another. *(amended by ADR-0020 in part)*".to_string()),
    ];
    assert!(missing_amends_from(&adrs, 0).is_empty());
}

#[test]
fn a_nested_or_top_line_back_link_is_a_citation() {
    // A nested marker, a marker inside a marker, and the top line `Amended by ADR-X:`.
    let nested = "A clause. *(Amended by ADR-0020: x *(Amended by ADR-0021: y)*)*";
    assert_eq!(cited_amenders(nested), vec![20, 21]);
    let top = "# ADR-0010\n\nAmended by ADR-0022: the whole shape.\n\nBody.";
    assert_eq!(cited_amenders(top), vec![22]);
    // A repeat is cited once; the order is the order of the text.
    let repeated = "*(amended by ADR-0030)* then *(Amended by ADR-0020)* and Amended by ADR-0030.";
    assert_eq!(cited_amenders(repeated), vec![30, 20]);
    // A form without an ADR number cites nothing.
    assert!(cited_amenders("Amends ADR-0010. Amended by the rule; Amended by ADR-12.").is_empty());
    // The pairs are found through the nested form.
    let adrs = [
        (10, nested.to_string()),
        (20, "Amends ADR-0010.".to_string()),
        (21, "Amends ADR-0010.".to_string()),
    ];
    assert!(missing_amends_from(&adrs, 0).is_empty());
    let adrs = [
        (10, nested.to_string()),
        (20, "Amends ADR-0010.".to_string()),
    ];
    assert_eq!(missing_amends_from(&adrs, 0), vec![(10, 21)]);
    let adrs = [
        (10, top.replace("ADR-0022", "ADR-0020")),
        (20, "Nothing.".to_string()),
    ];
    assert_eq!(missing_amends_from(&adrs, 0), vec![(10, 20)]);
}

#[test]
fn a_superseded_by_marker_is_a_citation() {
    assert_eq!(
        cited_amenders("*(Superseded by ADR-0040: x)* and superseded by ADR-0041."),
        vec![40, 41]
    );
    let adrs = [
        (10, "*(Superseded by ADR-0040: x)*".to_string()),
        (40, "Unrelated.".to_string()),
    ];
    assert_eq!(missing_amends_from(&adrs, 0), vec![(10, 40)]);
}

#[test]
fn an_adr_named_only_in_parentheses_does_not_link_the_back_link() {
    let adrs = [
        (10, "A rule. *(Amended by ADR-0020: x)*".to_string()),
        (
            20,
            "Amends ADR-0011 (a rule that ADR-0010 also touches).".to_string(),
        ),
    ];
    assert_eq!(missing_amends_from(&adrs, 0), vec![(10, 20)]);
}

#[test]
fn a_back_link_to_a_missing_adr_is_named() {
    let adrs = [(10, "A rule. *(Amended by ADR-0099: x)*".to_string())];
    assert_eq!(missing_amends_from(&adrs, 0), vec![(10, 99)]);
}

#[test]
fn a_self_citation_is_not_a_back_link() {
    // ADR-0060 describes the `Amended by ADR-0060` line it adds: that is no back-link.
    let adrs = [(
        60,
        "Each carries an `Amended by ADR-0060` line.".to_string(),
    )];
    assert!(missing_amends(&adrs).is_empty());
    // The same text in another ADR is a citation.
    let adrs = [
        (
            61,
            "Each carries an `Amended by ADR-0060` line.".to_string(),
        ),
        (60, "Nothing.".to_string()),
    ];
    assert_eq!(missing_amends(&adrs), vec![(61, 60)]);
}

#[test]
fn an_amender_before_the_amends_sentence_rule_is_not_checked() {
    let before = format!("*(Amended by ADR-{:04}: x)*", FIRST_AMENDS_SENTENCE_ADR - 1);
    let from = format!("*(Amended by ADR-{FIRST_AMENDS_SENTENCE_ADR:04}: x)*");
    let adrs = [
        (60, before),
        (FIRST_AMENDS_SENTENCE_ADR - 1, "Nothing.".to_string()),
    ];
    assert!(missing_amends(&adrs).is_empty());
    // From the first ADR with the rule on, the same shape is checked.
    let adrs = [
        (60, from),
        (FIRST_AMENDS_SENTENCE_ADR, "Nothing.".to_string()),
    ];
    assert_eq!(missing_amends(&adrs), vec![(60, FIRST_AMENDS_SENTENCE_ADR)]);
}

#[test]
fn checked_citations_leave_out_self_citations_and_amenders_below_the_cutoff() {
    let adrs = [
        (
            60,
            "*(Amended by ADR-0060: s)* *(Amended by ADR-0052: b)* *(Amended by ADR-0061: c)*"
                .to_string(),
        ),
        (61, "*(Amended by ADR-0053: d)*".to_string()),
    ];
    assert_eq!(checked_citations(&adrs, 53), 2);
    assert_eq!(checked_citations(&adrs, 0), 3);
}

#[test]
fn a_linked_pair_on_the_known_unlinked_list_is_stale() {
    let adrs = [
        (
            10,
            "A rule. *(Amended by ADR-0020: x)* *(Amended by ADR-0021: y)*".to_string(),
        ),
        (20, "Amends ADR-0010.".to_string()),
        (21, "Nothing.".to_string()),
    ];
    // (10, 20) is linked: a stale entry. (10, 21) is still missing: not stale.
    assert_eq!(
        stale_known_unlinked(&adrs, &[(10, 20), (10, 21)], 0),
        vec![(10, 20)]
    );
    // A pair that never was missing is stale as well.
    assert_eq!(stale_known_unlinked(&adrs, &[(77, 78)], 0), vec![(77, 78)]);
}

#[test]
fn every_back_link_is_named_in_its_amenders_amends_sentence() {
    let adrs = read_adrs();
    assert!(adrs.len() >= 52, "docs/adr holds the ADRs: {}", adrs.len());
    // The rule checks pairs (a test that checks none would pass for nothing): the citations of an
    // ADR other than itself, of an amender from the cutoff on.
    let checked = checked_citations(&adrs, FIRST_AMENDS_SENTENCE_ADR);
    assert!(
        checked >= 50,
        "the rule checks the back-links of docs/adr: {checked}"
    );
    let stale = stale_known_unlinked(&adrs, &KNOWN_UNLINKED, FIRST_AMENDS_SENTENCE_ADR);
    assert!(
        stale.is_empty(),
        "KNOWN_UNLINKED lists a pair that is linked now (remove it): {}",
        stale
            .iter()
            .map(|(amended, cited)| format!("ADR-{amended:04}/ADR-{cited:04}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let missing: Vec<(u32, u32)> = missing_amends(&adrs)
        .into_iter()
        .filter(|pair| !KNOWN_UNLINKED.contains(pair))
        .collect();
    assert!(
        missing.is_empty(),
        "an ADR carries a back-link whose ADR does not name it in an `Amends` sentence: {}",
        missing
            .iter()
            .map(|(amended, cited)| format!(
                "ADR-{amended:04} carries `Amended by ADR-{cited:04}`, but ADR-{cited:04} does not state that it amends ADR-{amended:04}"
            ))
            .collect::<Vec<_>>()
            .join("; ")
    );
}

// ---- Guardrail #135: an amended clause keeps its text (ticket #140, ADR-0058)

/// The openings of a marker parenthesis.
const MARKER_OPENINGS: [&str; 4] = [
    "(Amended by ADR-",
    "(amended by ADR-",
    "(Superseded by ADR-",
    "(superseded by ADR-",
];

/// The index of the `)` that closes the `(` at `open`, counting every parenthesis in between.
fn balanced_close(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (at, c) in chars.iter().enumerate().skip(open) {
        match c {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

/// A marker, as a tree: its kind (`amended` or `superseded`, lowercase), the ADR number it names
/// (four digits as written), its own text after the number (with the markers nested inside it
/// removed and its whitespace collapsed) and the markers nested inside it, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Marker {
    kind: String,
    adr: String,
    text: String,
    nested: Vec<Marker>,
}

/// `text` with its whitespace collapsed to single spaces and trimmed.
fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The marker whose parenthesis holds `inner` (the characters between `(` and `)`).
fn marker_of(inner: &[char]) -> Marker {
    let inner: String = inner.iter().collect();
    let kind = inner
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let after = inner
        .split_once("ADR-")
        .map(|(_, after)| after)
        .unwrap_or_default();
    let adr: String = after.chars().take_while(char::is_ascii_digit).collect();
    let rest = after.get(adr.len()..).unwrap_or_default();
    let (own_text, nested) = strip_markers(rest);
    Marker {
        kind,
        adr,
        text: collapsed(&own_text),
        nested: nested.into_iter().map(|(_, marker)| marker).collect(),
    }
}

/// `text` without its marker parentheses: every `(` immediately followed by `Amended by ADR-`,
/// `amended by ADR-`, `Superseded by ADR-` or `superseded by ADR-`, up to its balanced `)`
/// (markers nest), together with the `*` emphasis around it (when both sides have one) and one
/// preceding space. A marker whose parenthesis never closes is left as it is. With the markers
/// removed, each with the index of the line (of the text that is left) it stood in.
fn strip_markers(text: &str) -> (String, Vec<(usize, Marker)>) {
    let chars: Vec<char> = text.chars().collect();
    let mut kept: Vec<char> = Vec::new();
    let mut markers = Vec::new();
    let mut line = 0;
    let mut at = 0;
    while at < chars.len() {
        let opens_marker = chars.get(at) == Some(&'(')
            && MARKER_OPENINGS
                .iter()
                .any(|opening| starts_with_at(&chars, at, opening));
        if let Some(close) = opens_marker.then(|| balanced_close(&chars, at)).flatten() {
            markers.push((
                line,
                marker_of(chars.get(at + 1..close).unwrap_or_default()),
            ));
            at = close + 1;
            if kept.last() == Some(&'*') && chars.get(at) == Some(&'*') {
                kept.pop();
                at += 1;
            }
            if kept.last() == Some(&' ') {
                kept.pop();
            }
        } else {
            if chars.get(at) == Some(&'\n') {
                line += 1;
            }
            kept.extend(chars.get(at));
            at += 1;
        }
    }
    (kept.into_iter().collect(), markers)
}

/// A line of an ADR with its markers removed: its text, trimmed and with its whitespace collapsed,
/// and the markers that stood in it, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    text: String,
    markers: Vec<Marker>,
}

/// The lines of `text` as [`Line`]s. A line that is empty and holds no marker is dropped; a line
/// that holds only markers is kept (its markers must survive too).
fn marked_lines(text: &str) -> Vec<Line> {
    let (stripped, markers) = strip_markers(text);
    stripped
        .split('\n')
        .enumerate()
        .map(|(index, line)| Line {
            text: collapsed(line),
            markers: markers
                .iter()
                .filter(|(at, _)| *at == index)
                .map(|(_, marker)| marker.clone())
                .collect(),
        })
        .filter(|line| !line.text.is_empty() || !line.markers.is_empty())
        .collect()
}

/// Whether the marker `base` survives as `head`: the same kind, ADR number and own text, and every
/// marker nested in `base` survives, in order, among those nested in `head` (at every depth).
fn marker_survives(base: &Marker, head: &Marker) -> bool {
    base.kind == head.kind
        && base.adr == head.adr
        && base.text == head.text
        && nested_survive(&base.nested, &head.nested)
}

/// Whether every marker of `base` survives, in order, among `head` (so `head` may hold more).
fn nested_survive(base: &[Marker], head: &[Marker]) -> bool {
    let mut cursor = 0;
    base.iter().all(|marker| {
        let found = head
            .iter()
            .skip(cursor)
            .position(|held| marker_survives(marker, held));
        found.map(|found| cursor += found + 1).is_some()
    })
}

/// Whether every marker of `base` survives among `head`, each head marker used once (a marker of
/// the line may gain markers at any depth and is never deleted or reworded).
fn markers_survive(base: &[Marker], head: &[Marker]) -> bool {
    let mut remaining: Vec<&Marker> = head.iter().collect();
    base.iter().all(|marker| {
        remaining
            .iter()
            .position(|held| marker_survives(marker, held))
            .map(|found| remaining.remove(found))
            .is_some()
    })
}

/// The lines of `base` that `head` no longer holds. A base line matches a head line iff (i) their
/// texts are equal once every marker is removed (a marker is a `(` immediately followed by
/// `Amended by ADR-`, `amended by ADR-`, `Superseded by ADR-` or `superseded by ADR-`, up to its
/// balanced `)`, markers nest; with the `*` emphasis around it and one preceding space; then the
/// line is trimmed and its whitespace collapsed) and (ii) every marker of the base line survives in
/// the head line, at every depth (a marker may gain nested markers, but none is deleted or reworded). Every
/// non-empty base line must match, in order, a line of `head`, new lines of `head` being free
/// anywhere. The answer is those base lines, normalised, in order (a line that holds only markers
/// is named by its markers).
fn changed_lines(base: &str, head: &str) -> Vec<String> {
    let head = marked_lines(head);
    let mut cursor = 0;
    let mut changed = Vec::new();
    for line in marked_lines(base) {
        let found = head.iter().skip(cursor).position(|held| {
            held.text == line.text && markers_survive(&line.markers, &held.markers)
        });
        match found {
            Some(found) => cursor += found + 1,
            None if line.text.is_empty() => {
                changed.extend(line.markers.iter().map(|marker| {
                    format!("({} by ADR-{}{})", marker.kind, marker.adr, marker.text)
                }))
            }
            None => changed.push(line.text),
        }
    }
    changed
}

/// The failures of `(file name, text at the base, text now)` triples, one line each, naming the ADR
/// file and the line.
fn text_failures(adrs: &[(String, String, String)]) -> Vec<String> {
    adrs.iter()
        .flat_map(|(name, base, head)| {
            changed_lines(base, head)
                .into_iter()
                .map(move |line| format!("{name}: `{line}` was reworded or deleted"))
        })
        .collect()
}

const BASE_ADR: &str = "# The Events\n\nA first clause that stays.\nA second clause that is exact.\n\n**Status**: accepted\n";

#[test]
fn a_reworded_line_of_an_existing_adr_is_named() {
    let head = BASE_ADR.replace("that is exact", "that is now vague");
    assert_eq!(
        changed_lines(BASE_ADR, &head),
        vec!["A second clause that is exact.".to_string()]
    );
    // The failure line names the ADR file and the base line.
    assert_eq!(
        text_failures(&[("0010-the-events.md".to_string(), BASE_ADR.to_string(), head)]),
        vec![
            "0010-the-events.md: `A second clause that is exact.` was reworded or deleted"
                .to_string()
        ]
    );
    // A change of the heading is a reworded line too, and the order of the answer follows the base.
    let head = BASE_ADR
        .replace("The Events", "The Event Log")
        .replace("accepted", "rejected");
    assert_eq!(
        changed_lines(BASE_ADR, &head),
        vec![
            "# The Events".to_string(),
            "**Status**: accepted".to_string()
        ]
    );
}

#[test]
fn a_deleted_line_of_an_existing_adr_is_named() {
    let head = BASE_ADR.replace("A first clause that stays.\n", "");
    assert_eq!(
        changed_lines(BASE_ADR, &head),
        vec!["A first clause that stays.".to_string()]
    );
    // Moving a line before another is a reorder, not an unchanged text: the monotone match fails.
    let head = BASE_ADR.replace(
        "A first clause that stays.\nA second clause that is exact.",
        "A second clause that is exact.\nA first clause that stays.",
    );
    assert_eq!(
        changed_lines(BASE_ADR, &head),
        vec!["A second clause that is exact.".to_string()]
    );
}

#[test]
fn a_clause_that_gains_an_amended_by_marker_keeps_its_text() {
    // An inline marker after the clause, one in the middle of a line, a nested one, and a new
    // `Amended by` line on top: the text of every base line is still there.
    let head = "Amended by ADR-0099: the first clause is marked where it stands.\n\
        # The Events\n\n\
        A first clause that stays. *(Amended by ADR-0099: it is `v2` now (see ADR-0098). *(Superseded by ADR-0100: v3.)*)*\n\
        A second *(amended by ADR-0099: the word.)* clause that is exact.\n\n\
        **Status**: accepted\n";
    assert!(changed_lines(BASE_ADR, head).is_empty());
    // A marker whose first `)` is inside a sub-parenthesis is removed up to its balanced one.
    let nested = "# The Events\nA first clause that stays. *(Amended by ADR-0099: a (b) c)* tail\n";
    assert_eq!(
        changed_lines("# The Events\nA first clause that stays. tail\n", nested),
        Vec::<String>::new()
    );
    // The same markers in the base are ignored too, so a line keeps matching once it is marked.
    assert!(changed_lines(head, head).is_empty());
    // An unbalanced marker is not removed, so the line it sits in no longer matches.
    let unbalanced = "# The Events\nA first clause that stays. *(Amended by ADR-0099: open\n";
    assert_eq!(
        changed_lines("# The Events\nA first clause that stays.\n", unbalanced),
        vec!["A first clause that stays.".to_string()]
    );
}

#[test]
fn added_lines_whitespace_and_nested_markers_are_free() {
    // New lines anywhere: first, between, after.
    let head = "A new first line\n# The Events\n\nA new paragraph.\n\nA first clause that stays.\nOne more line\nA second clause that is exact.\n\n**Status**: accepted\nAmended by ADR-0099: x\n";
    assert!(changed_lines(BASE_ADR, head).is_empty());
    // Whitespace around the markers and between words does not count.
    let head = "# T\nA   clause.   *(Amended by ADR-0099: x)*   \n";
    assert!(changed_lines("# T\nA clause.\n", head).is_empty());
    // An existing marker may gain a nested marker, and keeps matching once it has one.
    let base = "# T\nA clause. *(Amended by ADR-0098: it is 531 s now.)*\n";
    let head = "# T\nA clause. *(Amended by ADR-0098: it is 531 s now. *(Superseded by ADR-0099: 80 s.)*)*\n";
    assert!(changed_lines(base, head).is_empty());
    assert!(changed_lines(head, head).is_empty());
    // A nested marker may gain a nested marker in turn (depth 2), and keeps matching.
    let deeper = "# T\nA clause. *(Amended by ADR-0098: it is 531 s now. *(Superseded by ADR-0099: 80 s. *(Amended by ADR-0100: and 60 s.)*)*)*\n";
    assert!(changed_lines(head, deeper).is_empty());
    assert!(changed_lines(deeper, deeper).is_empty());
    // A new nested marker next to an old one, before or after it.
    let two = "# T\nA clause. *(Amended by ADR-0098: it is 531 s now. *(Amended by ADR-0101: new.)* *(Superseded by ADR-0099: 80 s.)* *(Amended by ADR-0102: newer.)*)*\n";
    assert!(changed_lines(head, two).is_empty());
    // Two markers on a line, both kept, with another added between them.
    let base = "# T\nA clause. *(Amended by ADR-0098: one.)* *(Amended by ADR-0097: two.)*\n";
    let head = "# T\nA clause. *(Amended by ADR-0098: one.)* *(Amended by ADR-0099: new.)* *(Amended by ADR-0097: two.)*\n";
    assert!(changed_lines(base, head).is_empty());
}

#[test]
fn a_deleted_marker_of_an_existing_line_is_named() {
    let base = "# T\nA clause. *(Amended by ADR-0098: it is 531 s now.)*\n";
    // The clause stays but its marker is gone.
    assert_eq!(
        changed_lines(base, "# T\nA clause.\n"),
        vec!["A clause.".to_string()]
    );
    // One of two markers is gone.
    let two = "# T\nA clause. *(Amended by ADR-0098: one.)* *(Amended by ADR-0097: two.)*\n";
    let one = "# T\nA clause. *(Amended by ADR-0097: two.)*\n";
    assert_eq!(changed_lines(two, one), vec!["A clause.".to_string()]);
    // A line that holds only a marker is named by it when the marker goes.
    let alone = "# T\n*(Amended by ADR-0098: kept.)*\nA clause.\n";
    assert_eq!(
        changed_lines(alone, "# T\nA clause.\n"),
        vec!["(amended by ADR-0098: kept.)".to_string()]
    );
}

#[test]
fn a_deleted_nested_marker_is_named() {
    let base = "# T\nA clause. *(Amended by ADR-0098: one. *(Amended by ADR-0099: two.)*)*\n";
    // The outer marker stays, the nested one is gone (and so is the outer one's own change).
    assert_eq!(
        changed_lines(base, "# T\nA clause. *(Amended by ADR-0098: one.)*\n"),
        vec!["A clause.".to_string()]
    );
    // The nested marker was removed from the outer marker of the base that held it.
    let nested = "# T\nA clause. *(Amended by ADR-0098: one. *(Amended by ADR-0099: two. *(Superseded by ADR-0100: three.)*)*)*\n";
    let without_deepest =
        "# T\nA clause. *(Amended by ADR-0098: one. *(Amended by ADR-0099: two.)*)*\n";
    assert_eq!(
        changed_lines(nested, without_deepest),
        vec!["A clause.".to_string()]
    );
    // One of two nested markers is gone.
    let two = "# T\nA clause. *(Amended by ADR-0098: one. *(Amended by ADR-0099: a.)* *(Amended by ADR-0100: b.)*)*\n";
    let one = "# T\nA clause. *(Amended by ADR-0098: one. *(Amended by ADR-0100: b.)*)*\n";
    assert_eq!(changed_lines(two, one), vec!["A clause.".to_string()]);
    // Two nested markers swapped are not kept in order.
    let swapped = "# T\nA clause. *(Amended by ADR-0098: one. *(Amended by ADR-0100: b.)* *(Amended by ADR-0099: a.)*)*\n";
    assert_eq!(changed_lines(two, swapped), vec!["A clause.".to_string()]);
}

#[test]
fn a_reworded_nested_marker_is_named() {
    let base = "# T\nA clause. *(Amended by ADR-0098: one. *(Amended by ADR-0099: two.)*)*\n";
    for head in [
        // The text of the nested marker changed.
        "# T\nA clause. *(Amended by ADR-0098: one. *(Amended by ADR-0099: three.)*)*\n",
        // Its ADR number changed.
        "# T\nA clause. *(Amended by ADR-0098: one. *(Amended by ADR-0100: two.)*)*\n",
        // Its kind changed.
        "# T\nA clause. *(Amended by ADR-0098: one. *(Superseded by ADR-0099: two.)*)*\n",
        // The own text of the outer marker changed, around an unchanged nested one.
        "# T\nA clause. *(Amended by ADR-0098: uno. *(Amended by ADR-0099: two.)*)*\n",
    ] {
        assert_eq!(
            changed_lines(base, head),
            vec!["A clause.".to_string()],
            "{head}"
        );
    }
    // A marker nested two deep is protected too.
    let deep = "# T\nA clause. *(Amended by ADR-0098: one. *(Amended by ADR-0099: two. *(Amended by ADR-0100: three.)*)*)*\n";
    let reworded = "# T\nA clause. *(Amended by ADR-0098: one. *(Amended by ADR-0099: two. *(Amended by ADR-0100: four.)*)*)*\n";
    assert_eq!(changed_lines(deep, reworded), vec!["A clause.".to_string()]);
}

#[test]
fn a_reworded_marker_is_named() {
    let base = "# T\nA clause. *(Amended by ADR-0098: it is 531 s now.)*\n";
    // The text inside the marker changed.
    assert_eq!(
        changed_lines(
            base,
            "# T\nA clause. *(Amended by ADR-0098: it is 80 s now.)*\n"
        ),
        vec!["A clause.".to_string()]
    );
    // The ADR number changed, and the kind changed.
    for head in [
        "# T\nA clause. *(Amended by ADR-0099: it is 531 s now.)*\n",
        "# T\nA clause. *(Superseded by ADR-0098: it is 531 s now.)*\n",
    ] {
        assert_eq!(
            changed_lines(base, head),
            vec!["A clause.".to_string()],
            "{head}"
        );
    }
    // The case of the opening is not a rewording.
    let lowercase = "# T\nA clause. *(amended by ADR-0098: it is 531 s now.)*\n";
    assert!(changed_lines(base, lowercase).is_empty());
}

// ---- Guardrail #156: a back-link line stands under the title (ticket #156, ADR-0064)

/// Whether `line` is a *top back-link line*: after its leading `*` (bold or italic emphasis) it
/// begins `Amended by ADR-` or `Superseded by ADR-`. An inline marker (`*(Amended by ...)*`), an
/// indented line and a prose sentence that merely mentions the words are not.
fn is_back_link_line(line: &str) -> bool {
    let line = line.trim_start_matches('*');
    line.starts_with("Amended by ADR-") || line.starts_with("Superseded by ADR-")
}

/// A line as it is compared with the base: its markers removed, its whitespace collapsed
/// (guardrail #135), so that an old line that gained a nested marker is the same line.
fn line_key(line: &str) -> String {
    collapsed(&strip_markers(line).0)
}

/// The 1-based line numbers of the new top back-link lines of `head` that stand outside its top
/// block. The *top block* starts at line 1 (the title) and holds the lines that follow while each
/// is blank or a top back-link line; it ends at the first other line. A line is *new* when its
/// key (`line_key`) is that of no line of `base`; with no base (a new ADR) every line is new.
/// Only new lines are checked: old ADRs keep their trailing lines (ADR-0058 forbids moving them).
fn misplaced_back_link_lines(base: Option<&str>, head: &str) -> Vec<usize> {
    let old: Vec<String> = base
        .map(|base| base.lines().map(line_key).collect())
        .unwrap_or_default();
    let mut in_top_block = true;
    let mut misplaced = Vec::new();
    for (index, line) in head.lines().enumerate().skip(1) {
        let back_link = is_back_link_line(line);
        if !(line.trim().is_empty() || back_link) {
            in_top_block = false;
        }
        if back_link && !in_top_block && !old.contains(&line_key(line)) {
            misplaced.push(index + 1);
        }
    }
    misplaced
}

/// The output of `git <args>` run at the root of the repository, `None` when git fails.
fn git_output(args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")))
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The merge base of `HEAD` with `origin/main`, or with `main` when there is no remote. Without git
/// or without a merge base a check against it cannot run: `None`, after saying so, visibly (CI
/// fetches the history and a step before the tests fails when there is no merge base). `test`
/// names the test in that message.
fn merge_base(test: &str) -> Option<String> {
    let base = ["origin/main", "main"]
        .iter()
        .find_map(|branch| git_output(&["merge-base", "HEAD", branch]))
        .map(|base| base.trim().to_string());
    if base.is_none() {
        // Written to stderr directly: `eprintln!` is captured by libtest and never shown for a
        // passing test.
        let _ = writeln!(
            std::io::stderr(),
            "SKIPPED {test}: no git history, or no merge base of HEAD with origin/main or main"
        );
    }
    base
}

/// The ADRs of `docs/adr/` against the merge base, as `(file name, text at the base, text now)`,
/// in file name order: the text at the base is `None` for an ADR that is new. The merge base is
/// that of `merge_base`; without one, `None`. `test` names the test in its message.
fn adrs_against_the_merge_base(test: &str) -> Option<Vec<(String, Option<String>, String)>> {
    let git = git_output;
    let base = merge_base(test)?;
    let mut paths: Vec<PathBuf> = fs::read_dir(adr_directory())
        .expect("docs/adr is readable")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_adr_file_name)
        })
        .collect();
    paths.sort();
    let mut adrs = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a file name")
            .to_string();
        let at_base = git(&["show", &format!("{base}:docs/adr/{name}")]);
        let now = fs::read_to_string(&path).expect("an ADR is readable");
        adrs.push((name, at_base, now));
    }
    // A base exists, so some ADR existed at it: a broken `git show` path must not pass silently.
    assert!(
        adrs.iter().any(|(_, at_base, _)| at_base.is_some()),
        "no ADR of docs/adr was found at the merge base {base}"
    );
    Some(adrs)
}

#[test]
fn every_existing_adr_keeps_the_text_of_its_lines() {
    let Some(adrs) = adrs_against_the_merge_base("every_existing_adr_keeps_the_text_of_its_lines")
    else {
        return;
    };
    // An ADR absent at the base is new, and new ADRs are free.
    let compared: Vec<(String, String, String)> = adrs
        .into_iter()
        .filter_map(|(name, at_base, now)| Some((name, at_base?, now)))
        .collect();
    let failures = text_failures(&compared);
    assert!(
        failures.is_empty(),
        "an existing ADR line was reworded or deleted (it may only gain a marker or new lines): {}",
        failures.join("; ")
    );
}

// ---- Guardrail #156: a back-link line stands under the title (ticket #156, ADR-0064)

#[test]
fn a_new_back_link_line_below_the_body_is_named() {
    let base = "# T\n\nAmended by ADR-0010: a.\n\nThe body.\n\n**Status**: accepted\n";
    let head = format!("{base}\nAmended by ADR-0020: b.\n");
    // Line 9 is the new one: 1 title, 2 blank, 3 top line, 4 blank, 5 body, 6 blank, 7 status,
    // 8 blank, 9 the new line.
    assert_eq!(misplaced_back_link_lines(Some(base), &head), vec![9]);
    // Right below the first paragraph of the body is below the body too, and each new line is named.
    let two =
        "# T\n\nThe body.\n\nAmended by ADR-0020: b.\n\nMore body.\nAmended by ADR-0021: c.\n";
    assert_eq!(
        misplaced_back_link_lines(Some("# T\n\nThe body.\n\nMore body.\n"), two),
        vec![5, 8]
    );
}

#[test]
fn a_new_back_link_line_under_the_title_is_not_misplaced() {
    let base = "# T\n\nAmended by ADR-0010: a.\n\nAmended by ADR-0011: b.\n\nThe body.\n";
    // A third line at the end of the top block, in its middle, right after the title, and in a
    // block with no blank line.
    let at_end = "# T\n\nAmended by ADR-0010: a.\n\nAmended by ADR-0011: b.\n\nAmended by ADR-0020: c.\n\nThe body.\n";
    let in_middle = "# T\n\nAmended by ADR-0010: a.\n\nAmended by ADR-0020: c.\n\nAmended by ADR-0011: b.\n\nThe body.\n";
    let at_start = "# T\n\nAmended by ADR-0020: c.\n\nAmended by ADR-0010: a.\n\nAmended by ADR-0011: b.\n\nThe body.\n";
    let tight = "# T\nAmended by ADR-0010: a.\nAmended by ADR-0011: b.\nAmended by ADR-0020: c.\n\nThe body.\n";
    for head in [at_end, in_middle, at_start, tight] {
        assert_eq!(
            misplaced_back_link_lines(Some(base), head),
            Vec::<usize>::new(),
            "{head}"
        );
    }
    // The top block ends at the first line that is neither blank nor a back-link line: a new line
    // after an `Amends` sentence is below it.
    let amends_base = "# T\n\nAmended by ADR-0010: a.\n\nAmends ADR-0005 (a clause).\n";
    let after_amends = format!("{amends_base}\nAmended by ADR-0020: c.\n");
    assert_eq!(
        misplaced_back_link_lines(Some(amends_base), &after_amends),
        vec![7]
    );
}

#[test]
fn an_existing_back_link_line_below_the_body_is_not_new() {
    // Old ADRs keep their trailing lines (ADR-0004, ADR-0016): only a new line is checked.
    let base = "# T\n\nThe body.\n\n**Status**: accepted\n\nAmended by ADR-0010: a.\n";
    assert_eq!(
        misplaced_back_link_lines(Some(base), base),
        Vec::<usize>::new()
    );
    // An old trailing line that gains a nested marker is the same line (ADR-0058).
    let gains = "# T\n\nThe body.\n\n**Status**: accepted\n\nAmended by ADR-0010: a. *(Amended by ADR-0020: a clause.)*\n";
    assert_eq!(
        misplaced_back_link_lines(Some(base), gains),
        Vec::<usize>::new()
    );
    // A new line below it is still named.
    let more = format!("{base}\nAmended by ADR-0020: b.\n");
    assert_eq!(misplaced_back_link_lines(Some(base), &more), vec![9]);
}

#[test]
fn a_new_adr_with_a_back_link_below_its_body_is_named() {
    let head = "# T\n\nThe body.\n\nAmended by ADR-0010: a.\n";
    assert_eq!(misplaced_back_link_lines(None, head), vec![5]);
    let good = "# T\n\nAmended by ADR-0010: a.\n\nThe body.\n";
    assert_eq!(misplaced_back_link_lines(None, good), Vec::<usize>::new());
}

#[test]
fn a_superseded_or_emphasised_back_link_line_is_a_top_line() {
    let head = [
        "# T",
        "",
        "The body.",
        "",
        "**Amended by ADR-0033:** bold.",
        "*Amended by ADR-0034: italic.*",
        "Superseded by ADR-0035: plain.",
        "*Superseded by ADR-0036: italic.*",
        "",
        "*(Amended by ADR-0037: an inline marker is not a top line.)*",
        "A clause that says in prose it was Amended by ADR-0038: not a top line.",
        "  Amended by ADR-0039: an indented line is not a top line either.",
        "",
    ]
    .join("\n");
    assert_eq!(
        misplaced_back_link_lines(Some("# T\n\nThe body.\n"), &head),
        vec![5, 6, 7, 8]
    );
    // The same forms under the title are fine.
    let top =
        "# T\n\n**Amended by ADR-0033:** bold.\n*Superseded by ADR-0036: italic.*\n\nThe body.\n";
    assert_eq!(
        misplaced_back_link_lines(Some("# T\n\nThe body.\n"), top),
        Vec::<usize>::new()
    );
}

#[test]
fn every_new_back_link_line_stands_under_the_title() {
    let Some(adrs) = adrs_against_the_merge_base("every_new_back_link_line_stands_under_the_title")
    else {
        return;
    };
    assert!(adrs.len() >= 63, "docs/adr holds the ADRs: {}", adrs.len());
    let failures: Vec<String> = adrs
        .iter()
        .flat_map(|(name, at_base, now)| {
            misplaced_back_link_lines(at_base.as_deref(), now)
                .into_iter()
                .map(move |line| format!("{name}:{line}"))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "a new back-link line stands below the first paragraph of its ADR, not under the title (ADR-0064): {}",
        failures.join("; ")
    );
}

// ---- Guardrail #148: a marked CONTEXT.md line keeps its text (guardrail #148, ADR-0067)

/// The lines of `text` as `(line number from 1, Line)`, each line read alone: its markers removed
/// and its whitespace collapsed (guardrail #135's normalisation). A line that is empty and holds no
/// marker is dropped. A marker whose parenthesis closes on a later line is left in the text.
fn context_lines(text: &str) -> Vec<(usize, Line)> {
    text.lines()
        .enumerate()
        .filter_map(|(index, line)| Some((index + 1, marked_lines(line).into_iter().next()?)))
        .collect()
}

/// Whether `text` names an amendment in any form: `Amended by ADR-` or `Superseded by ADR-` (the
/// first letter in either case) followed by a digit. The digit keeps a mention of the vocabulary
/// (the backticked `Amended by ADR-` of an entry, `ADR-NNNN`) free.
fn names_an_amendment(text: &str) -> bool {
    [
        "Amended by ADR-",
        "amended by ADR-",
        "Superseded by ADR-",
        "superseded by ADR-",
    ]
    .iter()
    .any(|phrase| {
        text.match_indices(phrase).any(|(at, _)| {
            text.get(at + phrase.len()..)
                .and_then(|rest| rest.chars().next())
                .is_some_and(|c| c.is_ascii_digit())
        })
    })
}

/// Whether a line of `CONTEXT.md` *carries a marker*: it holds a standard marker that names an ADR
/// (a number of digits: the `ADR-NNNN` of a line that describes the form names none), or its text
/// still names an amendment in another form (`*Amended by ADR-0041: ...*` inside another
/// parenthesis). For the second kind the marker is part of the text, so such a line is frozen as
/// written: it may only gain a standard marker.
fn carries_a_marker(line: &Line) -> bool {
    line.markers.iter().any(|marker| !marker.adr.is_empty()) || names_an_amendment(&line.text)
}

/// How a failure shows a line: its text, or, for a line that holds only markers, its markers.
fn context_line_text(line: &Line) -> String {
    if line.text.is_empty() {
        line.markers
            .iter()
            .map(|marker| format!("({} by ADR-{}{})", marker.kind, marker.adr, marker.text))
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        line.text.clone()
    }
}

/// The failures of `CONTEXT.md` against its text at the merge base, one line each, in the order
/// (a) then (b). A line *carries a marker* by `carries_a_marker`:
///
/// - (a) a *marked line was reworded or deleted*: a base line that carries a marker has no head
///   line with the same text whose standard markers all survive (`markers_survive`, as for the
///   ADRs); named by its line number at the base;
/// - (b) a *line was reworded and marked*: a head line that carries a marker has no base line with
///   the same text; named by its line number in the head. A new line that carries a marker is one.
///
/// Only the lines that carry a marker are frozen: a line without a marker, in the base and in the
/// head, is free, and so are new lines without one. A line that only gains a standard marker, or a
/// marker that gains nested markers, passes, wherever the line moves. The threat model is an honest
/// mistake: each line is read alone, so a marker whose parenthesis closes on a later line is left
/// in the text, and a marker written in a form that names no `Amended by ADR-<digit>` is not one.
fn context_failures(base: &str, head: &str) -> Vec<String> {
    let base = context_lines(base);
    let head = context_lines(head);
    let mut failures = Vec::new();
    for (number, line) in base.iter().filter(|(_, line)| carries_a_marker(line)) {
        let kept = head.iter().any(|(_, held)| {
            held.text == line.text && markers_survive(&line.markers, &held.markers)
        });
        if !kept {
            failures.push(format!(
                "CONTEXT.md:{number} (merge base): a marked line was reworded or deleted: `{}`",
                context_line_text(line)
            ));
        }
    }
    for (number, line) in head.iter().filter(|(_, line)| carries_a_marker(line)) {
        if !base.iter().any(|(_, old)| old.text == line.text) {
            failures.push(format!(
                "CONTEXT.md:{number}: a reworded or new line was given a marker: `{}`",
                context_line_text(line)
            ));
        }
    }
    failures
}

/// `CONTEXT.md` against the merge base, as `(text at the base, text now)`; `None`, after saying so
/// (the message of `merge_base`), without one. `test` names the test in that message.
fn context_against_the_merge_base(test: &str) -> Option<(String, String)> {
    let base = merge_base(test)?;
    let at_base = git_output(&["show", &format!("{base}:CONTEXT.md")])
        .expect("CONTEXT.md exists at the merge base");
    let now = fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("CONTEXT.md"))
        .expect("CONTEXT.md is readable");
    Some((at_base, now))
}

/// A glossary of three entries; the definition of *Random State* (line 7) is marked.
const BASE_CONTEXT: &str = "# Context\n\n**Seed**:\nThe number that starts the Random State.\n\n**Random State**:\nThe seeded generator state, the engine's only source of randomness *(Amended by ADR-0059: of game execution)*.\n\n**Turn**:\nA period of play.\n";

#[test]
fn a_reworded_or_deleted_marked_context_line_is_named() {
    let marked = "The seeded generator state, the engine's only source of randomness *(Amended by ADR-0059: of game execution)*.";
    let stripped = "The seeded generator state, the engine's only source of randomness.";
    let named =
        format!("CONTEXT.md:7 (merge base): a marked line was reworded or deleted: `{stripped}`");
    // Reworded and the marker kept: the old text is gone (a), and the new text is a reworded line
    // that carries a marker (b).
    let reworded = BASE_CONTEXT.replace(
        marked,
        "The seeded state, the only source of randomness *(Amended by ADR-0059: of game execution)*.",
    );
    assert_eq!(
        context_failures(BASE_CONTEXT, &reworded),
        [
            named.clone(),
            "CONTEXT.md:7: a reworded or new line was given a marker: `The seeded state, the only source of randomness.`".to_owned()
        ]
    );
    // Reworded and the marker dropped: only (a).
    let unmarked = BASE_CONTEXT.replace(marked, "The generator state.");
    assert_eq!(context_failures(BASE_CONTEXT, &unmarked), [named.as_str()]);
    // Deleted: only (a), at its line of the base.
    let deleted = BASE_CONTEXT.replace(&format!("{marked}\n"), "");
    assert_eq!(context_failures(BASE_CONTEXT, &deleted), [named.as_str()]);
    // The text is kept and the marker is deleted, or reworded: the marker does not survive.
    let no_marker = BASE_CONTEXT.replace(" *(Amended by ADR-0059: of game execution)*", "");
    assert_eq!(context_failures(BASE_CONTEXT, &no_marker), [named.as_str()]);
    let marker_reworded = BASE_CONTEXT.replace("of game execution", "of a Game");
    assert_eq!(context_failures(BASE_CONTEXT, &marker_reworded), [named]);
    // A marker in another form, `*Amended by ADR-NNNN: ...*` inside a parenthesis, is part of the
    // text of its line, so the line is frozen as written: reworded (and still carrying it, which is
    // (b) too) or deleted.
    let phase = "A period of play (ADR-0012; *Amended by ADR-0042: one or more Action Phases*).";
    let named_phase =
        format!("CONTEXT.md:7 (merge base): a marked line was reworded or deleted: `{phase}`");
    let phase_reworded = NONSTANDARD_CONTEXT.replace("A period of play", "A span of play");
    assert_eq!(
        context_failures(NONSTANDARD_CONTEXT, &phase_reworded),
        [
            named_phase.as_str(),
            "CONTEXT.md:7: a reworded or new line was given a marker: `A span of play (ADR-0012; *Amended by ADR-0042: one or more Action Phases*).`"
        ]
    );
    let phase_deleted = NONSTANDARD_CONTEXT.replace(&format!("{phase}\n"), "");
    assert_eq!(
        context_failures(NONSTANDARD_CONTEXT, &phase_deleted),
        [named_phase.as_str()]
    );
}

/// A glossary of three entries: the definition of *Marker* (line 4) only mentions the vocabulary,
/// and the definition of *Turn* (line 7) carries a marker in another form than the standard one.
const NONSTANDARD_CONTEXT: &str = "# Context\n\n**Marker**:\nA parenthesis that begins `Amended by ADR-` and names an ADR, such as ADR-NNNN.\n\n**Turn**:\nA period of play (ADR-0012; *Amended by ADR-0042: one or more Action Phases*).\n";

#[test]
fn a_context_line_reworded_and_marked_is_named() {
    // The shape of PR #145 (the *Random State* entry): an unmarked line that is reworded and given
    // a marker at once.
    let head = BASE_CONTEXT.replace(
        "The number that starts the Random State.",
        "The number that seeds a GameState's Random State *(Amended by ADR-0059: it is a u64)*.",
    );
    assert_eq!(
        context_failures(BASE_CONTEXT, &head),
        ["CONTEXT.md:4: a reworded or new line was given a marker: `The number that seeds a GameState's Random State.`"]
    );
    // A new line that carries a marker is one too, at its line of the head.
    let new_entry = format!(
        "{BASE_CONTEXT}\n**Hand**:\nThe cards held. *(Amended by ADR-0070: and the deck.)*\n"
    );
    assert_eq!(
        context_failures(BASE_CONTEXT, &new_entry),
        ["CONTEXT.md:13: a reworded or new line was given a marker: `The cards held.`"]
    );
    // A marker in another form (`*Amended by ADR-NNNN: ...*` inside a parenthesis) is one too: added
    // to a reworded line, to a line that is not reworded (it changes the text, so the standard form
    // is the way), and on a new line.
    let reworded = NONSTANDARD_CONTEXT.replace(
        "such as ADR-NNNN.",
        "such as ADR-0001 (*Amended by ADR-0099: it is `Amended by ADR-NNNN:`*).",
    );
    assert_eq!(
        context_failures(NONSTANDARD_CONTEXT, &reworded),
        ["CONTEXT.md:4: a reworded or new line was given a marker: `A parenthesis that begins `Amended by ADR-` and names an ADR, such as ADR-0001 (*Amended by ADR-0099: it is `Amended by ADR-NNNN:`*).`"]
    );
    let appended = BASE_CONTEXT.replace(
        "A period of play.",
        "A period of play. (*Superseded by ADR-0042: more.*)",
    );
    assert_eq!(
        context_failures(BASE_CONTEXT, &appended),
        ["CONTEXT.md:10: a reworded or new line was given a marker: `A period of play. (*Superseded by ADR-0042: more.*)`"]
    );
}

#[test]
fn a_context_line_that_only_gains_a_marker_passes() {
    // An unmarked line that gains a marker in its middle and one at its end, a marker that gains a
    // nested marker, and a marked line that moves: the text of every line is still there.
    let head = BASE_CONTEXT
        .replace(
            "The number that starts the Random State.",
            "The number that starts the *(Amended by ADR-0070: seeded)* Random State. *(Amended by ADR-0071: a u64.)*",
        )
        .replace(
            "*(Amended by ADR-0059: of game execution)*",
            "*(Amended by ADR-0059: of game execution *(Superseded by ADR-0072: and replay)*)*",
        );
    assert_eq!(context_failures(BASE_CONTEXT, &head), Vec::<String>::new());
    // The head is the base of the next change: the markers it holds are kept.
    assert_eq!(context_failures(&head, &head), Vec::<String>::new());
    assert_eq!(
        context_failures(BASE_CONTEXT, BASE_CONTEXT),
        Vec::<String>::new()
    );
    // Moving a marked line is not rewording it, and whitespace is free.
    let moved = "# Context\n\n**Random State**:\nThe  seeded generator state, the engine's only source of randomness *(Amended by ADR-0059: of game execution)*.\n\n**Seed**:\nThe number that starts the Random State.\n\n**Turn**:\nA period of play.\n";
    assert_eq!(context_failures(BASE_CONTEXT, moved), Vec::<String>::new());
    // A line frozen in another marker form may gain a standard marker, and keeps its text.
    let phase_head = NONSTANDARD_CONTEXT.replace(
        "Action Phases*).",
        "Action Phases*). *(Amended by ADR-0099: and a cycle.)*",
    );
    assert_eq!(
        context_failures(NONSTANDARD_CONTEXT, &phase_head),
        Vec::<String>::new()
    );
    assert_eq!(
        context_failures(NONSTANDARD_CONTEXT, NONSTANDARD_CONTEXT),
        Vec::<String>::new()
    );
}

#[test]
fn unmarked_context_lines_are_free() {
    // A typo fixed in a title, an unmarked definition reworded, an unmarked definition deleted
    // with its term, and a new unmarked entry: none is a failure, and the marked line is intact.
    let head = "# The Context\n\n**Seed**:\nThe number that starts a Game's Random State, reworded.\n\n**Random State**:\nThe seeded generator state, the engine's only source of randomness *(Amended by ADR-0059: of game execution)*.\n\n**Hand**:\nThe cards a Player holds.\n";
    assert_eq!(context_failures(BASE_CONTEXT, head), Vec::<String>::new());
    // A mention of the vocabulary names no ADR (`Amended by ADR-` before a backtick, `ADR-NNNN`),
    // so the line is not marked and may be reworded, or deleted, freely.
    let reworded = NONSTANDARD_CONTEXT.replace("A parenthesis that begins", "What opens");
    assert_eq!(
        context_failures(NONSTANDARD_CONTEXT, &reworded),
        Vec::<String>::new()
    );
    let deleted = NONSTANDARD_CONTEXT.replace(
        "A parenthesis that begins `Amended by ADR-` and names an ADR, such as ADR-NNNN.\n",
        "",
    );
    assert_eq!(
        context_failures(NONSTANDARD_CONTEXT, &deleted),
        Vec::<String>::new()
    );
    // A line that describes the standard form, `*(Amended by ADR-NNNN: ...)*`, holds a marker with
    // no ADR number: it names no amendment, so it is a mention too (the *Marker* entry of the real
    // file): reworded, deleted, and added as a new line, none is a failure.
    let marker_entry = "# Context\n\n**Marker**:\nThe parenthesis an amendment adds, `*(Amended by ADR-NNNN: ...)*` where it stands.\n";
    let reworded = marker_entry.replace(
        "The parenthesis an amendment adds",
        "What an amendment adds",
    );
    assert_eq!(
        context_failures(marker_entry, &reworded),
        Vec::<String>::new()
    );
    assert_eq!(
        context_failures(marker_entry, "# Context\n"),
        Vec::<String>::new()
    );
    assert_eq!(
        context_failures("# Context\n", marker_entry),
        Vec::<String>::new()
    );
    // With a number it is a marker, and the line is frozen.
    let numbered = marker_entry.replace("ADR-NNNN", "ADR-0001");
    assert_eq!(
        context_failures(&numbered, &numbered.replace("The parenthesis", "What")),
        [
            "CONTEXT.md:4 (merge base): a marked line was reworded or deleted: `The parenthesis an amendment adds, `` where it stands.`",
            "CONTEXT.md:4: a reworded or new line was given a marker: `What an amendment adds, `` where it stands.`"
        ]
    );
}

#[test]
fn context_md_keeps_the_text_of_its_marked_lines() {
    let Some((at_base, now)) =
        context_against_the_merge_base("context_md_keeps_the_text_of_its_marked_lines")
    else {
        return;
    };
    let marked = context_lines(&at_base)
        .iter()
        .filter(|(_, line)| carries_a_marker(line))
        .count();
    assert!(
        marked >= 50,
        "CONTEXT.md at the merge base holds marked lines: {marked}"
    );
    let failures = context_failures(&at_base, &now);
    assert!(
        failures.is_empty(),
        "a marked line of CONTEXT.md keeps its text (ADR-0067); append the marker to the line that exists, reword nothing:\n{}",
        failures.join("\n")
    );
}

// ---- Guardrail #162: an implemented guardrail's out-of-scope mentions are linked (ticket #165, ADR-0068)

/// The paragraphs of `text`: the maximal runs of non-blank lines, each a list of its lines.
fn paragraphs(text: &str) -> Vec<Vec<&str>> {
    let mut found: Vec<Vec<&str>> = Vec::new();
    let mut in_paragraph = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            in_paragraph = false;
            continue;
        }
        if !in_paragraph {
            found.push(Vec::new());
        }
        in_paragraph = true;
        if let Some(paragraph) = found.last_mut() {
            paragraph.push(line);
        }
    }
    found
}

/// The guardrail numbers N of the `#N` tokens in `text` (a `#` and its maximal run of digits, so
/// `#1480` is 1480 and never 148), sorted, once each.
fn numbers_after_hash(text: &str) -> Vec<u32> {
    let mut found: Vec<u32> = text
        .split('#')
        .skip(1)
        .filter_map(|after| {
            let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// The guardrails ADR with this text implements: those N of a `Guardrail #N` (capital G, a
/// non-digit or the end after N's digits) outside parentheses and brackets, sorted, once each. A
/// lowercase `guardrail #N`, and anything inside `( )` or `[ ]`, is a citation. The depth restarts
/// at each paragraph, so an unbalanced `(` cannot hide the rest of the ADR.
fn implemented_guardrails(text: &str) -> Vec<u32> {
    let mut found = Vec::new();
    for paragraph in paragraphs(text) {
        let chars: Vec<char> = paragraph.join("\n").chars().collect();
        let mut depth = 0usize;
        for (at, c) in chars.iter().enumerate() {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => depth = depth.saturating_sub(1),
                _ => {}
            }
            if depth == 0 && starts_with_at(&chars, at, "Guardrail #") {
                let digits: String = chars
                    .iter()
                    .skip(at + "Guardrail #".len())
                    .take_while(|digit| digit.is_ascii_digit())
                    .collect();
                if let Ok(number) = digits.parse() {
                    found.push(number);
                }
            }
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

/// The out-of-scope clauses of `text`: a paragraph whose first line, once its leading whitespace,
/// `*` and `_` are stripped, begins `Out of scope` or `out of scope`; and a bullet (a line that
/// begins `- ` or `* ` after its indentation, with its continuation lines up to the next bullet or
/// blank line) that holds `out of scope` or `Out of scope`. Each clause is its lines joined.
fn out_of_scope_clauses(text: &str) -> Vec<String> {
    let mut clauses = Vec::new();
    for paragraph in paragraphs(text) {
        let first = paragraph.first().map_or("", |line| {
            line.trim_start_matches(|c: char| c.is_whitespace() || c == '*' || c == '_')
        });
        if first.starts_with("Out of scope") || first.starts_with("out of scope") {
            clauses.push(paragraph.join("\n"));
        }
        let mut bullets: Vec<Vec<&str>> = Vec::new();
        for line in &paragraph {
            let indented = line.trim_start();
            if indented.starts_with("- ") || indented.starts_with("* ") {
                bullets.push(Vec::new());
            }
            if let Some(bullet) = bullets.last_mut() {
                bullet.push(line);
            }
        }
        for bullet in bullets {
            let joined = bullet.join("\n");
            if joined.contains("out of scope") || joined.contains("Out of scope") {
                clauses.push(joined);
            }
        }
    }
    clauses
}

/// The guardrails (`#N`) that the out-of-scope clauses of `text` name, sorted, once each.
fn guardrails_left_out_of_scope(text: &str) -> Vec<u32> {
    let mut found: Vec<u32> = out_of_scope_clauses(text)
        .iter()
        .flat_map(|clause| numbers_after_hash(clause))
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// The `(older ADR, implementer, guardrail)` triples of `adrs` (number and text, any order) that
/// the rule applies to: ADR `implementer` implements guardrail `N` and an older ADR names `N` in
/// an out-of-scope clause. Only an ADR with a smaller number than the implementer is paired.
/// Sorted, once each.
fn guardrail_back_link_obligations(adrs: &[(u32, String)]) -> Vec<(u32, u32, u32)> {
    let mut obligations = Vec::new();
    for (implementer, text) in adrs {
        for guardrail in implemented_guardrails(text) {
            for (older, older_text) in adrs {
                if older < implementer
                    && guardrails_left_out_of_scope(older_text).contains(&guardrail)
                {
                    obligations.push((*older, *implementer, guardrail));
                }
            }
        }
    }
    obligations.sort_unstable();
    obligations.dedup();
    obligations
}

/// The obligations whose older ADR has no back-link to the implementer, sorted.
fn missing_guardrail_back_links(adrs: &[(u32, String)]) -> Vec<(u32, u32, u32)> {
    guardrail_back_link_obligations(adrs)
        .into_iter()
        .filter(|(older, implementer, _)| {
            !adrs
                .iter()
                .any(|(number, text)| number == older && has_back_link(text, *implementer))
        })
        .collect()
}

/// A fixture ADR that implements guardrail #148 and says so outside parentheses.
const IMPLEMENTER: &str =
    "# ADR-0020\n\nGuardrail #148, from PR 1: a marked line keeps its text.\n";

/// A fixture ADR that leaves #148 out of scope and has no back-link to ADR-0020.
const OLDER_UNLINKED: &str =
    "# ADR-0010\n\nA decision.\n\nOut of scope: the marked-line check (#148).\n";

#[test]
fn an_adr_implementing_a_guardrail_left_out_of_scope_without_its_back_link_is_named() {
    let adrs = [
        (20, IMPLEMENTER.to_string()),
        (10, OLDER_UNLINKED.to_string()),
    ];
    assert_eq!(guardrail_back_link_obligations(&adrs), vec![(10, 20, 148)]);
    assert_eq!(missing_guardrail_back_links(&adrs), vec![(10, 20, 148)]);
}

#[test]
fn an_older_adr_with_the_back_link_is_not_missing() {
    let linked = "# ADR-0010\n\nAmended by ADR-0020: the check exists now.\n\nA decision.\n\nOut of scope: the marked-line check (#148) *(Amended by ADR-0020: done)*.\n";
    let adrs = [(20, IMPLEMENTER.to_string()), (10, linked.to_string())];
    // The clause is still found, so the empty result is the back-link's doing.
    assert_eq!(guardrail_back_link_obligations(&adrs), vec![(10, 20, 148)]);
    assert_eq!(missing_guardrail_back_links(&adrs), Vec::new());
    // The lowercase form of the back-link is one too (`has_back_link`).
    let lower = "# ADR-0010\n\nOut of scope: the check (#148), later amended by ADR-0020.\n";
    let adrs = [(20, IMPLEMENTER.to_string()), (10, lower.to_string())];
    assert_eq!(guardrails_left_out_of_scope(lower), vec![148]);
    assert_eq!(missing_guardrail_back_links(&adrs), Vec::new());
}

#[test]
fn a_guardrail_named_outside_an_out_of_scope_clause_needs_no_back_link() {
    let older = "# ADR-0010\n\nThe marked-line check, #148, is planned.\n\n- A bullet about #148 that says nothing else.\n\n**Conflicts.** ADR-0005 says\n\"Out of scope: the marked-line check (#148)\", which this ADR keeps.\n\nOut of scope: the retry loop (#149).\n";
    assert_eq!(guardrails_left_out_of_scope(older), vec![149]);
    let adrs = [(20, IMPLEMENTER.to_string()), (10, older.to_string())];
    assert_eq!(missing_guardrail_back_links(&adrs), Vec::new());
}

#[test]
fn a_bullet_leaving_the_guardrail_out_of_scope_is_a_clause() {
    let older = "# ADR-0010\n\nThe decision:\n\n- The retry is a later ticket (#150).\n- The marked-line check is out of scope for now,\n  and so is guardrail #148.\n- Another bullet.\n";
    assert_eq!(guardrails_left_out_of_scope(older), vec![148]);
    let adrs = [(20, IMPLEMENTER.to_string()), (10, older.to_string())];
    assert_eq!(missing_guardrail_back_links(&adrs), vec![(10, 20, 148)]);
    // A `*` bullet and an indented one are bullets, and `Out of scope` may be capitalised.
    let starred = "# ADR-0011\n\n  * Out of scope: guardrail #148.\n";
    assert_eq!(guardrails_left_out_of_scope(starred), vec![148]);
    // The hyphenated adjective is not the clause.
    let hyphen = "# ADR-0012\n\n- An out-of-scope remark about #148.\n";
    assert_eq!(guardrails_left_out_of_scope(hyphen), Vec::<u32>::new());
}

#[test]
fn a_lowercase_or_parenthesised_guardrail_is_a_citation() {
    assert_eq!(
        implemented_guardrails("# ADR-0067\n\nGuardrail #148, from PR 145: a line keeps its text."),
        vec![148]
    );
    assert_eq!(
        implemented_guardrails("The text (guardrail #135: a clause keeps its text) cites it."),
        Vec::<u32>::new()
    );
    assert_eq!(
        implemented_guardrails(
            "It is (Guardrail #135: capital, but inside) and [Guardrail #136] too."
        ),
        Vec::<u32>::new()
    );
    assert_eq!(
        implemented_guardrails("A lowercase guardrail #147 cites; Guardrail #156 implements."),
        vec![156]
    );
    assert_eq!(
        implemented_guardrails("**1. Guardrail #162: x.** Guardrail #163. Guardrail #162 again."),
        vec![162, 163]
    );
    // An unbalanced parenthesis ends with its paragraph.
    assert_eq!(
        implemented_guardrails("An open ( paren.\n\nGuardrail #157, here."),
        vec![157]
    );
}

#[test]
fn a_newer_adr_leaving_the_guardrail_out_of_scope_needs_no_back_link() {
    let newer = "# ADR-0030\n\nOut of scope: the marked-line check (#148).\n";
    let adrs = [(20, IMPLEMENTER.to_string()), (30, newer.to_string())];
    assert_eq!(guardrails_left_out_of_scope(newer), vec![148]);
    assert_eq!(missing_guardrail_back_links(&adrs), Vec::new());
    // The implementer itself is not older than itself.
    let own = "# ADR-0020\n\nGuardrail #148, here.\n\nOut of scope: the rest of #148.\n";
    let adrs = [(20, own.to_string())];
    assert_eq!(missing_guardrail_back_links(&adrs), Vec::new());
}

#[test]
fn a_longer_number_is_not_the_guardrail() {
    assert_eq!(
        implemented_guardrails("Guardrail #1480, a longer number."),
        vec![1480]
    );
    assert_eq!(implemented_guardrails("Guardrail #14"), vec![14]);
    let older = "# ADR-0010\n\nOut of scope: the check (#1480).\n";
    assert_eq!(guardrails_left_out_of_scope(older), vec![1480]);
    let adrs = [(20, IMPLEMENTER.to_string()), (10, older.to_string())];
    assert_eq!(missing_guardrail_back_links(&adrs), Vec::new());
    // And the other way round: #14 is not the #148 that the older ADR leaves out.
    let short = "# ADR-0021\n\nGuardrail #14, here.\n";
    let adrs = [(21, short.to_string()), (10, OLDER_UNLINKED.to_string())];
    assert_eq!(missing_guardrail_back_links(&adrs), Vec::new());
}

#[test]
fn every_adr_leaving_an_implemented_guardrail_out_of_scope_carries_its_back_link() {
    let adrs = read_adrs();
    assert!(adrs.len() >= 60, "docs/adr holds the ADRs: {}", adrs.len());
    // The rule applies to real pairs (a rule that pairs nothing would pass for nothing): ADR-0067
    // implements #148, which ADR-0062 leaves out of scope; ADR-0066 implements #157, which
    // ADR-0064 and ADR-0065 leave out of scope.
    let obligations = guardrail_back_link_obligations(&adrs);
    for pair in [(62, 67, 148), (64, 66, 157), (65, 66, 157)] {
        assert!(
            obligations.contains(&pair),
            "the rule applies to {pair:?}: {obligations:?}"
        );
    }
    let missing = missing_guardrail_back_links(&adrs);
    assert!(
        missing.is_empty(),
        "an ADR names guardrail #N in an out-of-scope clause and a newer ADR implements it, without the back-link (ADR-0068): {}",
        missing
            .iter()
            .map(|(older, implementer, guardrail)| format!(
                "ADR-{older:04} leaves #{guardrail} out of scope, ADR-{implementer:04} implements it, and ADR-{older:04} has no `Amended by ADR-{implementer:04}`"
            ))
            .collect::<Vec<_>>()
            .join("; ")
    );
}
