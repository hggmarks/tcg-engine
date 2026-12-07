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

/// The entries of the registry `text`, and the bullets that are not entries.
fn parse_registry(text: &str) -> (Vec<OpenItem>, Vec<OpenItemFailure>) {
    todo!("ADR-0058: {text}")
}

/// The failures of the registry `registry` against the ADRs `adrs` (number and text, any order):
/// the malformed bullets, then for each entry in order the unknown ADRs, the quote not found, and
/// the missing `Amended by` line.
fn open_item_failures(registry: &str, adrs: &[(u32, String)]) -> Vec<OpenItemFailure> {
    todo!("ADR-0058: {registry} {adrs:?}")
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
    // A `Amended by` line for another ADR is not the one.
    let mut adrs = fixture_adrs();
    adrs[0].1.push_str("Amended by ADR-0055: something else.\n");
    assert_eq!(
        open_item_failures(&fixture_registry(), &adrs).len(),
        1,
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
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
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
    // The registry is not empty: a test that finds no entry would pass for nothing.
    let (items, _) = parse_registry(&registry);
    assert!(!items.is_empty(), "docs/adr/open-items.md lists open items");
    let failures = open_item_failures(&registry, &adrs);
    assert!(failures.is_empty(), "docs/adr/open-items.md: {failures:?}");
}
