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
//! 2. a line of an `Amended phrases` paragraph is not of the form above.
//!
//! A paragraph is a maximal run of non-blank lines. A markdown table row (a line led by `|`) is a
//! paragraph of its own, and a doc comment line that holds only `//!` or `///` is a blank line.
//! The functions are pure over (path, text) pairs, each tested on fixed texts; the last test
//! applies them to the real files.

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
}

/// A phrase an ADR declares it amends.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Declaration {
    /// The file of the declaring ADR.
    file: String,
    /// Its number.
    declaring: u32,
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

/// The phrase of a line `- ADR-NNNN: "phrase"`, or `None` when the line is not of that form.
fn parse_phrase_line(line: &str) -> Option<String> {
    let rest = line.strip_prefix("- ADR-")?;
    let digits = rest.get(..4)?;
    if !digits.chars().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    let quoted = rest.get(4..)?.strip_prefix(": \"")?;
    let phrase = quoted.strip_suffix('"')?;
    (!phrase.is_empty()).then(|| phrase.to_owned())
}

/// The declarations of one ADR text and the lines (1-based) that are malformed.
fn read_declarations(file: &str, declaring: u32, text: &str) -> (Vec<Declaration>, Vec<usize>) {
    let mut declarations = Vec::new();
    let mut malformed = Vec::new();
    let mut inside = false;
    let mut after_blank = true;
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        if line.trim().is_empty() {
            inside = false;
            after_blank = true;
            continue;
        }
        if after_blank && line.starts_with("**Amended phrases.**") {
            inside = true;
            if line != "**Amended phrases.**" {
                malformed.push(number);
            }
        } else if inside {
            match parse_phrase_line(line) {
                Some(phrase) => declarations.push(Declaration {
                    file: file.to_owned(),
                    declaring,
                    phrase,
                }),
                None => malformed.push(number),
            }
        }
        after_blank = false;
    }
    (declarations, malformed)
}

/// One scanned line: its 1-based number, its text and the paragraph it belongs to.
struct Scanned<'a> {
    line: usize,
    text: &'a str,
    paragraph: usize,
}

/// The scanned lines of a file. A Rust file contributes its `//!` and `///` lines (their text after
/// the marker); every other line ends a paragraph.
fn scanned_lines<'a>(path: &str, text: &'a str) -> Vec<Scanned<'a>> {
    let rust = path.ends_with(".rs");
    let mut lines = Vec::new();
    let mut paragraph = 0;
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
            paragraph += 1;
        }
        in_paragraph = !table_row;
        lines.push(Scanned {
            line: index + 1,
            text: content,
            paragraph,
        });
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
    let mut unmarked = Vec::new();
    for (path, text) in files {
        let lines = scanned_lines(path, text);
        for declaration in declarations.iter().filter(|d| d.file != *path) {
            let phrase = declaration.phrase.to_ascii_lowercase();
            let marker = format!("amended by adr-{:04}", declaration.declaring);
            for scanned in &lines {
                if !scanned.text.to_ascii_lowercase().contains(&phrase) {
                    continue;
                }
                let marked = lines
                    .iter()
                    .filter(|other| other.paragraph == scanned.paragraph)
                    .any(|other| other.text.to_ascii_lowercase().contains(&marker));
                if !marked {
                    unmarked.push(Failure::Unmarked {
                        file: path.clone(),
                        line: scanned.line,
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

// ---- fixtures

const DECLARING_PATH: &str = "docs/adr/0061-the-binding.md";

fn declaring() -> (String, String) {
    (
        DECLARING_PATH.to_owned(),
        "# ADR-0061\n\n**Amended phrases.**\n- ADR-0055: \"WASM bindings\"\n\nOut of scope: WASM bindings are done.\n"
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
    assert_eq!(restatement_failures(&[declaring()]), Vec::new());
}

#[test]
fn the_phrase_matches_whatever_its_case() {
    let files = vec![
        declaring(),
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
    let files = vec![declaring(), file("crates/tcg-wasm/src/lib.rs", source)];
    assert_eq!(
        restatement_failures(&files),
        vec![unmarked("crates/tcg-wasm/src/lib.rs", 1)]
    );
}

#[test]
fn a_table_row_is_its_own_paragraph() {
    let text = "| Rule | Check |\n|---|---|\n| WASM bindings | review |\n| Amended by ADR-0061 | the next row |\n\n\
                | WASM bindings (Amended by ADR-0061) | marked in its own row |\n";
    let files = vec![declaring(), file("docs/guardrails.md", text)];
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
    let files = vec![file("docs/adr/0063-bad.md", text)];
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
