//! The restatement guardrail (ticket #143, ADR-0061, guardrail #146): a phrase an ADR amends is
//! marked wherever it is restated, not only in the ADR it amends.
//!
//! An ADR that amends older statements lists the phrases it amends in a paragraph that starts with
//! `**Amended phrases.**` and continues with lines that are exactly
//!
//! ```text
//! - ADR-NNNN: "<a verbatim short phrase of the statement it amends>"
//! ```
//!
//! The test reads `docs/**/*.md`, `CONTEXT.md`, `CLAUDE.md`, `README.md` and the `//!` and `///`
//! lines of `src/**/*.rs` and `crates/*/{src,tests}/**/*.rs` (read only). It fails, naming file and
//! line, when
//!
//! 1. a phrase occurs (ASCII case-insensitively) in a paragraph that does not hold
//!    `Amended by ADR-<the declaring ADR>`; the declaring ADR itself is exempt;
//! 2. a line of an `Amended phrases` paragraph is not of the form above;
//! 3. the phrase does not occur in the ADR it names (a mistyped phrase would match nothing and
//!    pass), or that ADR does not exist.
//!
//! A paragraph is a maximal run of non-blank lines. A markdown table row (a line led by `|`) is a
//! paragraph of its own, and a doc comment line that holds only `//!` or `///` is a blank line.
//! A phrase is matched against the lines of its paragraph joined with single spaces (doc comment
//! prefixes stripped), so a phrase wrapped across two lines is found, and the failure names the
//! line where the match starts.
//! The functions are pure over (path, text) pairs, each tested on fixed texts; the last test
//! applies them to the real files.
//!
//! The paragraph is required from ADR-0068 on (guardrail #163, ticket #165): an ADR from
//! `FIRST_AMENDED_PHRASES_ADR` on that has an `Amends` sentence (`has_amends_sentence`) has an
//! `**Amended phrases.**` paragraph (`has_amended_phrases_paragraph`), or the single line
//! `**Amended phrases.** none`, which lists no phrase and has no further line in its paragraph.
//! `adrs_without_amended_phrases` names each ADR that has the sentence and no paragraph.

use std::fs;
use std::path::{Path, PathBuf};

/// What is wrong, one value per problem, in file order then line order.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Failure {
    /// `phrase`, declared by ADR `declaring`, occurs at `line` of `file` in a paragraph without
    /// `Amended by ADR-<declaring>`.
    Unmarked {
        file: String,
        line: usize,
        declaring: u32,
        phrase: String,
    },
    /// A line of an `Amended phrases` paragraph that is not `- ADR-NNNN: "phrase"`.
    Malformed { file: String, line: usize },
    /// The declaration at `line` of `file` names ADR `amended`, which does not hold `phrase` (or
    /// does not exist).
    PhraseNotInAdr {
        file: String,
        line: usize,
        amended: u32,
        phrase: String,
    },
    /// `file`, an ADR from `FIRST_AMENDED_PHRASES_ADR` on, has an `Amends` sentence and no
    /// `**Amended phrases.**` paragraph (`none` included).
    NoAmendedPhrases { file: String },
}

/// A phrase an ADR declares it amends.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Declaration {
    /// The file of the declaring ADR.
    file: String,
    /// Its number.
    declaring: u32,
    /// The line of the declaration (1-based).
    line: usize,
    /// The ADR the declaration names.
    amended: u32,
    phrase: String,
}

/// The number of an ADR file, `docs/adr/NNNN-*.md`.
fn adr_file_number(path: &str) -> Option<u32> {
    let name = path.strip_prefix("docs/adr/")?;
    if name.contains('/') || !name.ends_with(".md") {
        return None;
    }
    let digits = name.get(..4)?;
    if !digits.chars().all(|digit| digit.is_ascii_digit()) || name.get(4..5) != Some("-") {
        return None;
    }
    digits.parse().ok()
}

/// The ADR number and the phrase of a line `- ADR-NNNN: "phrase"`, or `None` when the line is not
/// of that form.
fn parse_phrase_line(line: &str) -> Option<(u32, String)> {
    let rest = line.strip_prefix("- ADR-")?;
    let digits = rest.get(..4)?;
    if !digits.chars().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    let quoted = rest.get(4..)?.strip_prefix(": \"")?;
    let phrase = quoted.strip_suffix('"')?;
    if phrase.is_empty() {
        return None;
    }
    Some((digits.parse().ok()?, phrase.to_owned()))
}

/// The declarations of one ADR text and the lines (1-based) that are malformed.
fn read_declarations(file: &str, declaring: u32, text: &str) -> (Vec<Declaration>, Vec<usize>) {
    let mut declarations = Vec::new();
    let mut malformed = Vec::new();
    let mut inside = false;
    let mut none = false;
    let mut after_blank = true;
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        if line.trim().is_empty() {
            inside = false;
            none = false;
            after_blank = true;
            continue;
        }
        if after_blank && line.starts_with("**Amended phrases.**") {
            inside = true;
            none = line == "**Amended phrases.** none";
            if line != "**Amended phrases.**" && !none {
                malformed.push(number);
            }
        } else if inside && none {
            malformed.push(number);
        } else if inside {
            match parse_phrase_line(line) {
                Some((amended, phrase)) => declarations.push(Declaration {
                    file: file.to_owned(),
                    declaring,
                    line: number,
                    amended,
                    phrase,
                }),
                None => malformed.push(number),
            }
        }
        after_blank = false;
    }
    (declarations, malformed)
}

/// One scanned line: its 1-based number and its text.
struct Scanned<'a> {
    line: usize,
    text: &'a str,
}

/// The scanned paragraphs of a file, each a run of lines. A Rust file contributes its `//!` and
/// `///` lines (their text after the marker); every other line ends a paragraph.
fn scanned_paragraphs<'a>(path: &str, text: &'a str) -> Vec<Vec<Scanned<'a>>> {
    let rust = path.ends_with(".rs");
    let mut paragraphs: Vec<Vec<Scanned<'a>>> = Vec::new();
    let mut in_paragraph = false;
    for (index, raw) in text.lines().enumerate() {
        let content = if rust {
            let trimmed = raw.trim_start();
            trimmed
                .strip_prefix("//!")
                .or_else(|| trimmed.strip_prefix("///"))
        } else {
            Some(raw)
        };
        let Some(content) = content.filter(|content| !content.trim().is_empty()) else {
            in_paragraph = false;
            continue;
        };
        let table_row = !rust && content.trim_start().starts_with('|');
        if !in_paragraph || table_row {
            paragraphs.push(Vec::new());
        }
        in_paragraph = !table_row;
        if let Some(paragraph) = paragraphs.last_mut() {
            paragraph.push(Scanned {
                line: index + 1,
                text: content.trim(),
            });
        }
    }
    paragraphs
}

/// A paragraph as one lowercase text, its lines joined with single spaces, and the byte offset at
/// which each line starts in it.
fn joined(paragraph: &[Scanned]) -> (String, Vec<(usize, usize)>) {
    let mut text = String::new();
    let mut starts = Vec::new();
    for scanned in paragraph {
        if !text.is_empty() {
            text.push(' ');
        }
        starts.push((text.len(), scanned.line));
        text.push_str(&scanned.text.to_ascii_lowercase());
    }
    (text, starts)
}

/// The lines (1-based, in order, once each) at which `phrase` starts in `paragraph`.
fn match_lines(paragraph: &[Scanned], phrase: &str) -> Vec<usize> {
    let (text, starts) = joined(paragraph);
    let mut lines: Vec<usize> = Vec::new();
    for (offset, _) in text.match_indices(&phrase.to_ascii_lowercase()) {
        let line = starts
            .iter()
            .take_while(|(start, _)| *start <= offset)
            .last()
            .map(|(_, line)| *line);
        if let Some(line) = line {
            if lines.last() != Some(&line) {
                lines.push(line);
            }
        }
    }
    lines
}

/// Every problem of `files`, the (path, text) pairs with `/`-separated paths below the repository
/// root: the declarations of the ADRs among them, then each restated phrase without its marker.
fn restatement_failures(files: &[(String, String)]) -> Vec<Failure> {
    let mut declarations = Vec::new();
    let mut failures = Vec::new();
    for (path, text) in files {
        if let Some(declaring) = adr_file_number(path) {
            let (found, malformed) = read_declarations(path, declaring, text);
            declarations.extend(found);
            failures.extend(malformed.into_iter().map(|line| Failure::Malformed {
                file: path.clone(),
                line,
            }));
        }
    }
    for declaration in &declarations {
        let holds = files
            .iter()
            .filter(|(path, _)| adr_file_number(path) == Some(declaration.amended))
            .any(|(path, text)| {
                scanned_paragraphs(path, text)
                    .iter()
                    .any(|paragraph| !match_lines(paragraph, &declaration.phrase).is_empty())
            });
        if !holds {
            failures.push(Failure::PhraseNotInAdr {
                file: declaration.file.clone(),
                line: declaration.line,
                amended: declaration.amended,
                phrase: declaration.phrase.clone(),
            });
        }
    }
    let mut unmarked = Vec::new();
    for (path, text) in files {
        let paragraphs = scanned_paragraphs(path, text);
        for declaration in declarations.iter().filter(|d| d.file != *path) {
            let marker = format!("amended by adr-{:04}", declaration.declaring);
            for paragraph in &paragraphs {
                let lines = match_lines(paragraph, &declaration.phrase);
                if lines.is_empty() || !match_lines(paragraph, &marker).is_empty() {
                    continue;
                }
                for line in lines {
                    unmarked.push(Failure::Unmarked {
                        file: path.clone(),
                        line,
                        declaring: declaration.declaring,
                        phrase: declaration.phrase.clone(),
                    });
                }
            }
        }
    }
    failures.extend(unmarked);
    failures
}

/// The first ADR that must list its amended phrases when it amends (ADR-0068).
const FIRST_AMENDED_PHRASES_ADR: u32 = 68;

/// Whether `text`, the text of an ADR, has an `Amends` sentence: a line that begins `Amends ` or
/// `This amends ` once its leading whitespace and `*` are stripped and names `ADR-` later on the
/// line, or a line that holds `. Amends ` or `. This amends ` followed later on the line by
/// `ADR-`, or that holds ` it amends ADR-`. ADR-0053 reads a sentence that begins `Amends ` and
/// names an ADR anywhere in it (`Amends the out-of-scope clause of ADR-0061.`); this reads lines,
/// so it accepts every such sentence on one line, and a line that merely holds one after a period,
/// which approximates the rule toward requiring the paragraph.
fn has_amends_sentence(text: &str) -> bool {
    let names_an_adr_after = |line: &str, opening: &str| {
        line.match_indices(opening)
            .any(|(at, _)| line[at + opening.len()..].contains("ADR-"))
    };
    text.lines().any(|line| {
        let body = line.trim_start_matches(|c: char| c.is_whitespace() || c == '*');
        ["Amends ", "This amends "]
            .iter()
            .any(|opening| body.starts_with(opening) && body.contains("ADR-"))
            || names_an_adr_after(line, ". Amends ")
            || names_an_adr_after(line, ". This amends ")
            || line.contains(" it amends ADR-")
    })
}

/// Whether `text` has an `**Amended phrases.**` paragraph: a line that begins a paragraph with
/// `**Amended phrases.**`, the list form or the `none` form.
fn has_amended_phrases_paragraph(text: &str) -> bool {
    let mut after_blank = true;
    for line in text.lines() {
        if line.trim().is_empty() {
            after_blank = true;
            continue;
        }
        if after_blank && line.starts_with("**Amended phrases.**") {
            return true;
        }
        after_blank = false;
    }
    false
}

/// The ADRs of `files` from `FIRST_AMENDED_PHRASES_ADR` on that have an `Amends` sentence and no
/// `**Amended phrases.**` paragraph, in file order.
fn adrs_without_amended_phrases(files: &[(String, String)]) -> Vec<Failure> {
    files
        .iter()
        .filter(|(path, text)| {
            adr_file_number(path).is_some_and(|number| number >= FIRST_AMENDED_PHRASES_ADR)
                && has_amends_sentence(text)
                && !has_amended_phrases_paragraph(text)
        })
        .map(|(path, _)| Failure::NoAmendedPhrases { file: path.clone() })
        .collect()
}

// ---- fixtures

const DECLARING_PATH: &str = "docs/adr/0061-the-binding.md";

fn declaring() -> (String, String) {
    (
        DECLARING_PATH.to_owned(),
        "# ADR-0061\n\n**Amended phrases.**\n- ADR-0055: \"WASM bindings\"\n\nOut of scope: WASM bindings are done.\n"
            .to_owned(),
    )
}

/// The ADR that `declaring()` names, with the phrase marked where it stands.
fn amended_adr() -> (String, String) {
    (
        "docs/adr/0055-amended.md".to_owned(),
        "# ADR-0055\n\nOut of scope. WASM bindings *(Amended by ADR-0061: they exist)*.\n"
            .to_owned(),
    )
}

fn file(path: &str, text: &str) -> (String, String) {
    (path.to_owned(), text.to_owned())
}

fn unmarked(file: &str, line: usize) -> Failure {
    Failure::Unmarked {
        file: file.to_owned(),
        line,
        declaring: 61,
        phrase: "WASM bindings".to_owned(),
    }
}

#[test]
fn a_restated_amended_phrase_without_a_marker_is_reported() {
    let files = vec![
        declaring(),
        file(
            "docs/adr/0055-old.md",
            "# ADR-0055\n\nOut of scope. WASM bindings.\n",
        ),
        file(
            "README.md",
            "Nothing here.\n\nSee the WASM bindings later.\n",
        ),
    ];
    assert_eq!(
        restatement_failures(&files),
        vec![
            unmarked("docs/adr/0055-old.md", 3),
            unmarked("README.md", 3)
        ]
    );
}

#[test]
fn a_marker_in_the_paragraph_marks_a_restatement() {
    let files = vec![
        declaring(),
        file(
            "docs/adr/0055-old.md",
            "# ADR-0055\n\nOut of scope. WASM bindings\n*(Amended by ADR-0061: they exist)*.\n",
        ),
        file(
            "CONTEXT.md",
            "The WASM bindings are out.\nAmended by ADR-0061: not any more.\n",
        ),
    ];
    assert_eq!(restatement_failures(&files), Vec::new());
}

#[test]
fn a_marker_of_another_adr_does_not_mark_a_restatement() {
    let files = vec![
        declaring(),
        file(
            "docs/adr/0055-old.md",
            "# ADR-0055\n\nOut of scope. WASM bindings *(Amended by ADR-0060: sessions)*.\n\n\
             WASM bindings, a paragraph below the marker of ADR-0061.\n",
        ),
        file(
            "docs/adr/0062-later.md",
            "# ADR-0062\n\nWASM bindings. Amended by ADR-0062: yes.\n",
        ),
    ];
    assert_eq!(
        restatement_failures(&files),
        vec![
            unmarked("docs/adr/0055-old.md", 3),
            unmarked("docs/adr/0055-old.md", 5),
            unmarked("docs/adr/0062-later.md", 3),
        ]
    );
}

#[test]
fn the_declaring_adr_is_not_a_restatement() {
    // `declaring()` names the phrase in its own declaration and again in its text.
    assert_eq!(
        restatement_failures(&[declaring(), amended_adr()]),
        Vec::new()
    );
}

#[test]
fn the_phrase_matches_whatever_its_case() {
    let files = vec![
        declaring(),
        amended_adr(),
        file(
            "CLAUDE.md",
            "no WASM BINDINGS yet\n\nwasm Bindings neither\n",
        ),
    ];
    assert_eq!(
        restatement_failures(&files),
        vec![unmarked("CLAUDE.md", 1), unmarked("CLAUDE.md", 3)]
    );
}

#[test]
fn a_bare_doc_comment_line_ends_a_paragraph() {
    let source = "//! The phrase WASM bindings is here,\n//!\n//! Amended by ADR-0061: below the bare line.\n\n\
                  /// WASM bindings again\n/// Amended by ADR-0061: in the same paragraph.\nfn marked() {}\n\n\
                  // WASM bindings in a plain comment are not scanned\nlet text = \"WASM bindings\";\n";
    let files = vec![
        declaring(),
        amended_adr(),
        file("crates/tcg-wasm/src/lib.rs", source),
    ];
    assert_eq!(
        restatement_failures(&files),
        vec![unmarked("crates/tcg-wasm/src/lib.rs", 1)]
    );
}

#[test]
fn a_table_row_is_its_own_paragraph() {
    let text = "| Rule | Check |\n|---|---|\n| WASM bindings | review |\n| Amended by ADR-0061 | the next row |\n\n\
                | WASM bindings (Amended by ADR-0061) | marked in its own row |\n";
    let files = vec![declaring(), amended_adr(), file("docs/guardrails.md", text)];
    assert_eq!(
        restatement_failures(&files),
        vec![unmarked("docs/guardrails.md", 3)]
    );
}

#[test]
fn a_malformed_amended_phrase_line_is_reported() {
    let text = "# ADR-0063\n\n**Amended phrases.**\n- ADR-0055: \"fine phrase\"\n- ADR-55: \"short number\"\n\
                - ADR-0056: \"\"\n- ADR-0057: unquoted\nProse.\n\nProse after a blank line is free.\n\n\
                **Amended phrases.** with text on the marker line\n- ADR-0058: \"ok\"\n";
    let files = vec![
        file("docs/adr/0063-bad.md", text),
        file(
            "docs/adr/0055-a.md",
            "# ADR-0055\n\nA fine phrase, Amended by ADR-0063.\n",
        ),
        file(
            "docs/adr/0058-a.md",
            "# ADR-0058\n\nIt is ok, Amended by ADR-0063.\n",
        ),
    ];
    let malformed = |line| Failure::Malformed {
        file: "docs/adr/0063-bad.md".to_owned(),
        line,
    };
    assert_eq!(
        restatement_failures(&files),
        vec![
            malformed(5),
            malformed(6),
            malformed(7),
            malformed(8),
            malformed(12)
        ]
    );
}

/// An ADR of the cutoff that amends ADR-0061 and lists nothing.
const AMENDER_WITHOUT_PARAGRAPH: &str =
    "# ADR-0068\n\nA decision.\n\nAmends ADR-0061 (the paragraph is optional).\n";

fn without_phrases(file: &str) -> Failure {
    Failure::NoAmendedPhrases {
        file: file.to_owned(),
    }
}

#[test]
fn an_adr_from_the_cutoff_with_an_amends_sentence_and_no_amended_phrases_is_named() {
    let files = vec![
        file("docs/adr/0068-new.md", AMENDER_WITHOUT_PARAGRAPH),
        file(
            "docs/adr/0069-later.md",
            "# ADR-0069\n\nThis amends ADR-0068 (a clause).\n",
        ),
        file("docs/adr/0070-plain.md", "# ADR-0070\n\nA decision.\n"),
    ];
    assert_eq!(
        adrs_without_amended_phrases(&files),
        vec![
            without_phrases("docs/adr/0068-new.md"),
            without_phrases("docs/adr/0069-later.md")
        ]
    );
}

#[test]
fn an_amended_phrases_paragraph_satisfies_the_rule() {
    let text = "# ADR-0068\n\nAmends ADR-0061 (the paragraph).\n\n**Amended phrases.**\n- ADR-0061: \"the paragraph is optional\"\n";
    let files = vec![
        file("docs/adr/0068-new.md", text),
        file(
            "docs/adr/0061-old.md",
            "# ADR-0061\n\nThe paragraph is optional. *(Amended by ADR-0068: required)*\n",
        ),
    ];
    assert!(has_amended_phrases_paragraph(text));
    assert_eq!(adrs_without_amended_phrases(&files), Vec::new());
    assert_eq!(restatement_failures(&files), Vec::new());
}

#[test]
fn an_amended_phrases_paragraph_saying_none_satisfies_the_rule() {
    let text = "# ADR-0068\n\nAmends ADR-0061 (a wording).\n\n**Amended phrases.** none\n";
    let files = vec![file("docs/adr/0068-new.md", text)];
    assert!(has_amended_phrases_paragraph(text));
    assert_eq!(adrs_without_amended_phrases(&files), Vec::new());
    assert_eq!(restatement_failures(&files), Vec::new());
    // The line declares no phrase and is not malformed.
    assert_eq!(
        read_declarations("docs/adr/0068-new.md", 68, text),
        (Vec::new(), Vec::new())
    );
}

#[test]
fn a_line_after_amended_phrases_none_is_malformed() {
    let text = "# ADR-0068\n\nAmends ADR-0061 (a wording).\n\n**Amended phrases.** none\n- ADR-0061: \"a wording\"\n";
    let files = vec![file("docs/adr/0068-new.md", text)];
    assert_eq!(
        restatement_failures(&files),
        vec![Failure::Malformed {
            file: "docs/adr/0068-new.md".to_owned(),
            line: 6
        }]
    );
    // The paragraph is there, so the rule of the cutoff is met; the line is what is wrong.
    assert_eq!(adrs_without_amended_phrases(&files), Vec::new());
    // `none` with other text on its line is malformed too, like any other text after the marker.
    let other = "# ADR-0068\n\nAmends ADR-0061 (a wording).\n\n**Amended phrases.** none, really\n";
    assert_eq!(
        restatement_failures(&[file("docs/adr/0068-new.md", other)]),
        vec![Failure::Malformed {
            file: "docs/adr/0068-new.md".to_owned(),
            line: 5
        }]
    );
}

#[test]
fn an_adr_before_the_cutoff_is_not_checked() {
    let files = vec![file(
        "docs/adr/0067-before.md",
        "# ADR-0067\n\nAmends ADR-0061 (the paragraph is optional).\n",
    )];
    assert_eq!(adrs_without_amended_phrases(&files), Vec::new());
    // The same text one number later is named.
    let files = vec![file("docs/adr/0068-at.md", AMENDER_WITHOUT_PARAGRAPH)];
    assert_eq!(
        adrs_without_amended_phrases(&files),
        vec![without_phrases("docs/adr/0068-at.md")]
    );
}

#[test]
fn an_adr_without_an_amends_sentence_needs_no_amended_phrases() {
    let files = vec![
        file(
            "docs/adr/0068-plain.md",
            "# ADR-0068\n\nA decision. It cites ADR-0061 (and says nothing of amending).\n\nThe Amends sentence is absent; ADR-0053 says that this amends ADR-0061 only in a sentence.\n",
        ),
        file("docs/adr/open-items.md", "Amends ADR-0061 (not an ADR).\n"),
        file("docs/notes.md", "Amends ADR-0061 (not an ADR).\n"),
    ];
    assert_eq!(adrs_without_amended_phrases(&files), Vec::new());
}

#[test]
fn an_amends_sentence_is_recognised_in_each_of_its_forms() {
    assert!(has_amends_sentence("# T\n\nAmends ADR-0061 (x).\n"));
    assert!(has_amends_sentence("# T\n\n  *Amends ADR-0061 (x).*\n"));
    assert!(has_amends_sentence("# T\n\nThis amends ADR-0061 (x).\n"));
    assert!(has_amends_sentence(
        "# T\n\nA decision. Amends ADR-0061 (x).\n"
    ));
    assert!(has_amends_sentence(
        "# T\n\nA decision. This amends ADR-0061 (x).\n"
    ));
    assert!(has_amends_sentence(
        "# T\n\nThe decision: it amends ADR-0061 (x).\n"
    ));
    // ADR-0053's own form: the ADR is named later in the sentence, not right after the verb.
    assert!(has_amends_sentence(
        "# T\n\nAmends the out-of-scope clause of ADR-0061.\n"
    ));
    assert!(has_amends_sentence(
        "# T\n\nA decision. This amends the clause of ADR-0061 (x).\n"
    ));
    assert!(has_amends_sentence(
        "# T\n\nA decision. Amends the rule, and ADR-0061 too.\n"
    ));
    // A relative clause, a lowercase verb that begins a line, and a bare number are not one.
    assert!(!has_amends_sentence(
        "# T\n\nADR-0048, which already amends ADR-0034's phrase.\n"
    ));
    assert!(!has_amends_sentence("# T\n\namends ADR-0061 (x).\n"));
    assert!(!has_amends_sentence("# T\n\nAmends the rule (x).\n"));
    assert!(!has_amends_sentence(
        "# T\n\nA decision. Amends the rule (x).\n"
    ));
}

fn read_files(root: &Path) -> Vec<(String, String)> {
    fn walk(directory: &Path, extension: &str, found: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(directory) else {
            return;
        };
        for entry in entries {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                walk(&path, extension, found);
            } else if path.extension().and_then(|e| e.to_str()) == Some(extension) {
                found.push(path);
            }
        }
    }
    let mut paths = vec![
        root.join("CONTEXT.md"),
        root.join("CLAUDE.md"),
        root.join("README.md"),
    ];
    walk(&root.join("docs"), "md", &mut paths);
    walk(&root.join("src"), "rs", &mut paths);
    let mut crates: Vec<PathBuf> = fs::read_dir(root.join("crates"))
        .expect("crates/ is readable")
        .map(|entry| entry.expect("a directory entry").path())
        .collect();
    crates.sort();
    for krate in crates {
        walk(&krate.join("src"), "rs", &mut paths);
        walk(&krate.join("tests"), "rs", &mut paths);
    }
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let relative = path
                .strip_prefix(root)
                .expect("a path below the root")
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let text = fs::read_to_string(&path).expect("a source or doc file is readable");
            (relative, text)
        })
        .collect()
}

#[test]
fn every_restated_amended_phrase_is_marked() {
    let files = read_files(Path::new(env!("CARGO_MANIFEST_DIR")));
    let declared = files
        .iter()
        .filter_map(|(path, text)| Some(read_declarations(path, adr_file_number(path)?, text).0))
        .map(|found| found.len())
        .sum::<usize>();
    assert!(
        declared >= 2,
        "ADR-0061 declares the phrases it amends, found {declared}"
    );
    let failures = restatement_failures(&files);
    assert!(
        failures.is_empty(),
        "an amended phrase is restated without its marker, or a declaration is malformed:\n{failures:#?}"
    );
}

#[test]
fn a_phrase_wrapped_across_lines_is_found() {
    let wrapped_doc = "//! The crate names no WASM\n//! bindings yet.\n";
    let wrapped_markdown = "Intro.\n\nSome WASM\nbindings here.\n";
    let files = vec![
        declaring(),
        amended_adr(),
        file("crates/tcg-wasm/src/lib.rs", wrapped_doc),
        file("docs/notes.md", wrapped_markdown),
    ];
    // The failure names the line where the match starts.
    assert_eq!(
        restatement_failures(&files),
        vec![
            unmarked("crates/tcg-wasm/src/lib.rs", 1),
            unmarked("docs/notes.md", 3)
        ]
    );
    // A marker wrapped across two lines marks the paragraph too.
    let marked =
        "//! The crate names no WASM\n//! bindings yet. Amended by\n//! ADR-0061: it has.\n";
    let files = vec![
        declaring(),
        amended_adr(),
        file("crates/tcg-wasm/src/lib.rs", marked),
    ];
    assert_eq!(restatement_failures(&files), Vec::new());
    // A wrapped phrase is not joined across a bare line, which ends the paragraph.
    let split = "//! The crate names no WASM\n//!\n//! bindings yet.\n";
    let files = vec![
        declaring(),
        amended_adr(),
        file("crates/tcg-wasm/src/lib.rs", split),
    ];
    assert_eq!(restatement_failures(&files), Vec::new());
}

#[test]
fn a_declared_phrase_missing_from_its_adr_is_reported() {
    let text = "# ADR-0063\n\n**Amended phrases.**\n- ADR-0055: \"WASM bindngs\"\n- ADR-0099: \"gone phrase\"\n- ADR-0055: \"WASM bindings\"\n";
    let files = vec![file("docs/adr/0063-typo.md", text), amended_adr()];
    let missing = |line, amended, phrase: &str| Failure::PhraseNotInAdr {
        file: "docs/adr/0063-typo.md".to_owned(),
        line,
        amended,
        phrase: phrase.to_owned(),
    };
    // A typo in the phrase, and an ADR that does not exist; the right declaration passes. (The
    // right phrase is restated unmarked by ADR-0055's own text for ADR-0063, which is also named.)
    let failures = restatement_failures(&files);
    assert_eq!(
        &failures[..2],
        [
            missing(4, 55, "WASM bindngs"),
            missing(5, 99, "gone phrase")
        ]
    );
    assert_eq!(failures.len(), 3, "{failures:?}");
    assert!(matches!(&failures[2], Failure::Unmarked { line: 3, .. }));
}

#[test]
fn every_adr_from_the_cutoff_with_an_amends_sentence_lists_its_amended_phrases() {
    let files = read_files(Path::new(env!("CARGO_MANIFEST_DIR")));
    // The rule checks something: ADR-0068, the cutoff ADR, exists and amends, so the check reads
    // at least one ADR that it applies to.
    let applies = files
        .iter()
        .filter(|(path, text)| {
            adr_file_number(path).is_some_and(|number| number >= FIRST_AMENDED_PHRASES_ADR)
                && has_amends_sentence(text)
        })
        .count();
    assert!(
        applies >= 1,
        "an ADR from ADR-{FIRST_AMENDED_PHRASES_ADR:04} on has an Amends sentence: {applies}"
    );
    let failures = adrs_without_amended_phrases(&files);
    assert!(
        failures.is_empty(),
        "an ADR with an Amends sentence has no `**Amended phrases.**` paragraph (`none` is one, ADR-0068):\n{failures:#?}"
    );
}
