//! The open-item guardrail (ticket #140, ADR-0058, guardrail #132): an open item of an ADR is
//! amended when it is decided. `docs/adr/open-items.md` is the registry: one bullet per open item,
//!
//! ```text
//! - ADR-NNNN: "<a verbatim short quote of ADR-NNNN>"
//! - ADR-NNNN: "<a verbatim short quote of ADR-NNNN>" — decided by ADR-MMMM
//! ```
//!
//! A test of the root crate reads the registry and `docs/adr/*.md` (read only) and fails, naming
//! the entry, when:
//!
//! 1. an entry is decided by ADR-MMMM and the text of ADR-NNNN has no `Amended by ADR-MMMM` or
//!    `amended by ADR-MMMM` (the back-link of ADR-0053's test, here for the open item);
//! 2. the quote is not in the text of ADR-NNNN;
//! 3. ADR-NNNN or ADR-MMMM does not exist;
//! 4. a bullet of the registry is not of either form above.
//!
//! Lines that are not bullets (the header, blank lines) are not entries. The functions are pure over
//! the registry text and the ADR texts, each tested on fixed texts; the last test applies them to
//! the real files.

use std::fs;
use std::path::PathBuf;

/// One entry of the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenItem {
    /// The ADR that holds the open item.
    adr: u32,
    /// The verbatim quote of the open item in that ADR.
    quote: String,
    /// The ADR that decided it, once decided.
    decided_by: Option<u32>,
}

/// What is wrong with the registry, one value per problem, in registry order.
#[derive(Debug, Clone, PartialEq, Eq)]
enum OpenItemFailure {
    /// A bullet that is not of the form of the registry.
    Malformed { line: String },
    /// ADR `missing` is named by the entry of ADR `adr` and does not exist.
    UnknownAdr { adr: u32, missing: u32 },
    /// The quote of the entry is not in the text of its ADR.
    QuoteNotFound { adr: u32, quote: String },
    /// The entry is decided by ADR `decided_by` and ADR `adr` has no `Amended by` line for it.
    NotAmended {
        adr: u32,
        decided_by: u32,
        quote: String,
    },
}

/// The text between the quotes and the decision of a bullet.
const DECIDED_BY: &str = "\" \u{2014} decided by ";

/// The ADR number of the four digits that follow `ADR-` at the start of `text`, and the rest.
fn adr_number(text: &str) -> Option<(u32, &str)> {
    let rest = text.strip_prefix("ADR-")?;
    let digits = rest.get(..4)?;
    if !digits.chars().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    Some((digits.parse().ok()?, rest.get(4..)?))
}

/// The entry of a bullet line, or `None` when the line is not of the form of the registry.
fn parse_entry(line: &str) -> Option<OpenItem> {
    let (adr, rest) = adr_number(line.strip_prefix("- ")?)?;
    let rest = rest.strip_prefix(": \"")?;
    let (quote, decided_by) = match rest.rfind(DECIDED_BY) {
        Some(at) => {
            let (number, after) = adr_number(rest.get(at + DECIDED_BY.len()..)?)?;
            // Anything after `ADR-NNNN` makes the line malformed.
            if !after.is_empty() {
                return None;
            }
            (rest.get(..at)?, Some(number))
        }
        None => (rest.strip_suffix('"')?, None),
    };
    (!quote.is_empty()).then(|| OpenItem {
        adr,
        quote: quote.to_string(),
        decided_by,
    })
}

/// The entries of the registry `text`, and the bullets that are not entries.
fn parse_registry(text: &str) -> (Vec<OpenItem>, Vec<OpenItemFailure>) {
    let mut items = Vec::new();
    let mut malformed = Vec::new();
    for line in text.lines().map(str::trim_end) {
        if line.starts_with("- ") {
            match parse_entry(line) {
                Some(item) => items.push(item),
                None => malformed.push(OpenItemFailure::Malformed {
                    line: line.to_string(),
                }),
            }
        }
    }
    (items, malformed)
}

/// Whether `text`, the text of an ADR, holds the back-link `Amended by ADR-NNNN` of ADR `decider`.
fn has_amended_by(text: &str, decider: u32) -> bool {
    text.contains(&format!("Amended by ADR-{decider:04}"))
        || text.contains(&format!("amended by ADR-{decider:04}"))
}

/// The failures of the registry `registry` against the ADRs `adrs` (number and text, any order):
/// the malformed bullets, then for each entry in order the unknown ADRs, the quote not found, and
/// the missing `Amended by` line.
fn open_item_failures(registry: &str, adrs: &[(u32, String)]) -> Vec<OpenItemFailure> {
    let (items, mut failures) = parse_registry(registry);
    let text_of = |number: u32| {
        adrs.iter()
            .find(|(held, _)| *held == number)
            .map(|(_, text)| text)
    };
    for item in items {
        let holder = text_of(item.adr);
        let decider = item.decided_by.map(|number| (number, text_of(number)));
        if holder.is_none() {
            failures.push(OpenItemFailure::UnknownAdr {
                adr: item.adr,
                missing: item.adr,
            });
        }
        if let Some((number, None)) = decider {
            failures.push(OpenItemFailure::UnknownAdr {
                adr: item.adr,
                missing: number,
            });
        }
        let Some(holder) = holder else { continue };
        if !holder.contains(&item.quote) {
            failures.push(OpenItemFailure::QuoteNotFound {
                adr: item.adr,
                quote: item.quote.clone(),
            });
        }
        if let Some((number, Some(_))) = decider {
            if !has_amended_by(holder, number) {
                failures.push(OpenItemFailure::NotAmended {
                    adr: item.adr,
                    decided_by: number,
                    quote: item.quote,
                });
            }
        }
    }
    failures
}

/// Whether a file name of `docs/adr/` is an ADR: four digits, a `-` and the `.md` extension. The
/// registry itself, `open-items.md`, is not.
fn is_adr_file_name(name: &str) -> bool {
    let mut chars = name.chars();
    let digits = chars.by_ref().take(4).filter(char::is_ascii_digit).count();
    digits == 4 && chars.next() == Some('-') && name.ends_with(".md")
}

const REGISTRY_HEADER: &str = "# Open items\n\nEach bullet is one open item.\n\n";

fn fixture_adrs() -> Vec<(u32, String)> {
    vec![
        (
            4,
            "# ADR-0004\n\nA run is identified by version or hash, not decided yet.\n".to_string(),
        ),
        (
            54,
            "# ADR-0054\n\nThe Content Hash decides it.\n".to_string(),
        ),
    ]
}

fn fixture_registry() -> String {
    format!(
        "{REGISTRY_HEADER}- ADR-0004: \"identified by version or hash\" — decided by ADR-0054\n"
    )
}

#[test]
fn an_open_item_decided_by_an_adr_without_its_amended_by_line_is_named() {
    assert_eq!(
        open_item_failures(&fixture_registry(), &fixture_adrs()),
        vec![OpenItemFailure::NotAmended {
            adr: 4,
            decided_by: 54,
            quote: "identified by version or hash".to_string(),
        }]
    );
    // An open item that is not decided needs no back-link.
    let undecided = format!("{REGISTRY_HEADER}- ADR-0004: \"identified by version or hash\"\n");
    assert!(open_item_failures(&undecided, &fixture_adrs()).is_empty());
    // An `Amended by` line for another ADR is not the one.
    let mut adrs = fixture_adrs();
    adrs[0].1.push_str("Amended by ADR-0055: something else.\n");
    assert_eq!(
        open_item_failures(&fixture_registry(), &adrs),
        vec![OpenItemFailure::NotAmended {
            adr: 4,
            decided_by: 54,
            quote: "identified by version or hash".to_string(),
        }],
        "only an `Amended by ADR-0054` line is the back-link"
    );
}

#[test]
fn an_open_item_decided_with_its_amended_by_line_passes() {
    for line in [
        "Amended by ADR-0054: the Content Hash is the identity.\n",
        "*(amended by ADR-0054: the Content Hash.)*\n",
    ] {
        let mut adrs = fixture_adrs();
        adrs[0].1.push_str(line);
        assert!(
            open_item_failures(&fixture_registry(), &adrs).is_empty(),
            "{line}"
        );
    }
    // The entries parse to what was written.
    let (items, malformed) = parse_registry(&fixture_registry());
    assert!(malformed.is_empty());
    assert_eq!(
        items,
        vec![OpenItem {
            adr: 4,
            quote: "identified by version or hash".to_string(),
            decided_by: Some(54),
        }]
    );
}

#[test]
fn an_open_item_whose_quote_is_not_in_its_adr_is_named() {
    let registry = format!("{REGISTRY_HEADER}- ADR-0004: \"identified by a counter\"\n");
    assert_eq!(
        open_item_failures(&registry, &fixture_adrs()),
        vec![OpenItemFailure::QuoteNotFound {
            adr: 4,
            quote: "identified by a counter".to_string(),
        }]
    );
}

#[test]
fn a_malformed_or_unknown_registry_entry_is_named() {
    // A bullet without the quotes, one with a decision that is not an ADR number, and one that
    // names no ADR are malformed; the lines that are not bullets are not entries.
    let registry = format!(
        "{REGISTRY_HEADER}- ADR-0004: identified by version or hash\n- ADR-0004: \"identified by version or hash\" — decided by ADR-54\n- some other bullet\nplain text, not a bullet\n"
    );
    assert_eq!(
        open_item_failures(&registry, &fixture_adrs()),
        vec![
            OpenItemFailure::Malformed {
                line: "- ADR-0004: identified by version or hash".to_string()
            },
            OpenItemFailure::Malformed {
                line: "- ADR-0004: \"identified by version or hash\" — decided by ADR-54"
                    .to_string()
            },
            OpenItemFailure::Malformed {
                line: "- some other bullet".to_string()
            },
        ]
    );
    // An ADR that holds the item and an ADR that decided it must exist.
    let registry = format!(
        "{REGISTRY_HEADER}- ADR-0099: \"x\"\n- ADR-0004: \"identified by version or hash\" — decided by ADR-0098\n"
    );
    assert_eq!(
        open_item_failures(&registry, &fixture_adrs()),
        vec![
            OpenItemFailure::UnknownAdr {
                adr: 99,
                missing: 99
            },
            OpenItemFailure::UnknownAdr {
                adr: 4,
                missing: 98
            },
        ]
    );
}

#[test]
fn the_registry_is_not_an_adr() {
    assert!(is_adr_file_name("0054-content-hash.md"));
    assert!(!is_adr_file_name("open-items.md"));
    assert!(!is_adr_file_name("0054.md"));
}

fn adr_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs/adr")
}

#[test]
fn every_decided_open_item_is_amended_in_its_adr() {
    let registry = fs::read_to_string(adr_directory().join("open-items.md"))
        .expect("docs/adr/open-items.md is readable");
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
    let adrs: Vec<(u32, String)> = paths
        .into_iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_string();
            let number = name.get(..4)?.parse().ok()?;
            Some((
                number,
                fs::read_to_string(&path).expect("an ADR is readable"),
            ))
        })
        .collect();
    // The registry holds exactly the entries it was seeded with (ADR-0058), so deleting one is a
    // visible change of this number, and no bullet is malformed.
    let (items, malformed) = parse_registry(&registry);
    assert!(malformed.is_empty(), "malformed bullets: {malformed:?}");
    assert_eq!(items.len(), 29, "the open items of docs/adr/open-items.md");
    assert_eq!(
        items
            .iter()
            .filter(|item| item.decided_by.is_some())
            .count(),
        14,
        "the open items of docs/adr/open-items.md that are decided"
    );
    let failures = open_item_failures(&registry, &adrs);
    assert!(failures.is_empty(), "docs/adr/open-items.md: {failures:?}");
}
