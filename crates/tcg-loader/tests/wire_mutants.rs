//! Mutant tests of the Wire Format (ticket #127): the mistakes a record on the wire can carry, each
//! made on a committed Golden Record and rejected with its typed error, and the mistake of a wire
//! type whose field order changes, which writes other bytes than the golden ones.
//!
//! The identities are Replay's (ADR-0054): a record whose ruleset or catalog Content Hash was changed
//! reads (the reader does not compare identities) and is rejected by `replay` and by `verify_record`
//! with both hashes. A Format Version other than 1 and a renamed field are the reader's.

#[path = "common/wire_goldens.rs"]
mod wire_goldens;

use tcg_engine::declarative::{Action, GameRecord, ReplayError};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_loader::content_hash;
use tcg_selfplay::{verify_record, FailureKind};
use tcg_wire::{read_game_record, write_game_record, WireError, WireErrorKind, WireType};
use wire_goldens::{golden_records, GoldenRecord};

fn golden(name: &str) -> GoldenRecord {
    golden_records()
        .into_iter()
        .find(|golden| golden.name == name)
        .unwrap_or_else(|| panic!("{name} is a Golden Record"))
}

fn read(golden: &GoldenRecord, text: &str) -> GameRecord {
    read_game_record(text, &golden.ruleset)
        .unwrap_or_else(|error| panic!("{}: the text does not read: {error}", golden.name))
}

/// `text` with the one occurrence of `from` replaced by `to`.
fn changed(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "`{from}` occurs once in the record"
    );
    text.replace(from, to)
}

#[test]
fn a_record_with_a_changed_ruleset_content_hash_is_rejected_by_replay() {
    let golden = golden("small-leader-kill");
    let real = read(&golden, &golden.text).ruleset_content_hash();
    let other = content_hash("another ruleset text");
    assert_ne!(real, other);

    let text = changed(&golden.text, &real.to_string(), &other.to_string());
    let record = read(&golden, &text);
    assert_eq!(record.ruleset_content_hash(), other, "the hash is read");

    let expected = ReplayError::RulesetContentHashMismatch {
        record: other,
        ruleset: real,
    };
    assert_eq!(golden.ruleset.replay(&record).err(), Some(expected.clone()));
    let failure = verify_record(&golden.ruleset, &record).expect_err("the record is rejected");
    assert_eq!(failure.kind, FailureKind::Replay(expected));
    assert_eq!(failure.action_index, None, "before any Action");
    assert!(failure.record == record);
}

#[test]
fn a_record_with_a_changed_catalog_content_hash_is_rejected_by_replay() {
    let golden = golden("small-leader-kill");
    let real = read(&golden, &golden.text).catalog().content_hash();
    let other = content_hash("another catalog text");
    assert_ne!(real, other);

    let text = changed(&golden.text, &real.to_string(), &other.to_string());
    let record = read(&golden, &text);
    assert_eq!(record.catalog().content_hash(), other, "the hash is read");

    let expected = ReplayError::CatalogContentHashMismatch {
        record: other,
        ruleset: real,
    };
    assert_eq!(golden.ruleset.replay(&record).err(), Some(expected.clone()));
    let failure = verify_record(&golden.ruleset, &record).expect_err("the record is rejected");
    assert_eq!(failure.kind, FailureKind::Replay(expected));
    assert_eq!(failure.action_index, None, "before any Action");
    assert!(failure.record == record);
}

#[test]
fn a_record_of_format_version_2_is_unsupported() {
    for golden in golden_records() {
        let text = changed(
            &golden.text,
            "\"format_version\": 1",
            "\"format_version\": 2",
        );
        assert_eq!(
            read_game_record(&text, &golden.ruleset),
            Err(WireError {
                path: DefinitionPath::root().key("format_version"),
                kind: WireErrorKind::UnsupportedFormatVersion { found: 2 },
            }),
            "{}",
            golden.name
        );
    }
}

#[test]
fn a_renamed_field_is_an_unknown_field() {
    // Each top-level field of each Golden Record, and each field of its identities, renamed: the
    // new name is the unknown field, reported before the field that is now missing.
    for golden in golden_records() {
        let name = golden.name;
        for (field, indent, at) in [
            ("ruleset", "  ", DefinitionPath::root()),
            ("catalog", "  ", DefinitionPath::root()),
            ("decks", "  ", DefinitionPath::root()),
            ("seed", "  ", DefinitionPath::root()),
            ("actions", "  ", DefinitionPath::root()),
            ("id", "    ", DefinitionPath::root().key("ruleset")),
            ("version", "    ", DefinitionPath::root().key("ruleset")),
            (
                "content_hash",
                "    ",
                DefinitionPath::root().key("ruleset"),
            ),
            ("ruleset", "    ", DefinitionPath::root().key("catalog")),
            (
                "ruleset_version",
                "    ",
                DefinitionPath::root().key("catalog"),
            ),
        ] {
            let renamed = format!("{field}_renamed");
            // The first occurrence: `content_hash` is the ruleset's, which comes before the
            // catalog's.
            let from = format!("\n{indent}\"{field}\": ");
            assert!(golden.text.contains(&from), "{name}: `{field}` is written");
            let text = golden
                .text
                .replacen(&from, &format!("\n{indent}\"{renamed}\": "), 1);
            assert_eq!(
                read_game_record(&text, &golden.ruleset),
                Err(WireError {
                    path: at,
                    kind: WireErrorKind::UnknownField { field: renamed },
                }),
                "{name}: `{field}` renamed"
            );
        }
    }
}

/// The text of a canonical record as its members, each the lines of one top-level field with
/// its trailing comma removed.
fn top_level_members(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.first(), Some(&"{"));
    assert_eq!(lines.last(), Some(&"}"));
    let body = &lines[1..lines.len() - 1];
    let mut members: Vec<String> = Vec::new();
    for line in body {
        if line.starts_with("  \"") {
            members.push((*line).to_owned());
        } else {
            let last = members.last_mut().expect("a member opens the body");
            last.push('\n');
            last.push_str(line);
        }
    }
    members
        .into_iter()
        .map(|member| member.strip_suffix(',').unwrap_or(&member).to_owned())
        .collect()
}

fn document_of(members: &[String]) -> String {
    format!("{{\n{}\n}}\n", members.join(",\n"))
}

#[test]
fn a_record_with_two_fields_swapped_reads_back_but_is_not_the_golden_bytes() {
    // A wire type whose field order changes writes other bytes than the Golden Record, though
    // everything it holds is the same: the reader is liberal in order and the writer is not.
    for golden in golden_records() {
        let name = golden.name;
        let record = read(&golden, &golden.text);
        let members = top_level_members(&golden.text);
        assert_eq!(document_of(&members), golden.text, "{name}: the split");
        assert_eq!(members.len(), 6, "{name}: six top-level fields");
        for first in 0..members.len() - 1 {
            let mut swapped = members.clone();
            swapped.swap(first, first + 1);
            let text = document_of(&swapped);
            let what = format!("{name}: fields {first} and {} swapped", first + 1);
            assert_ne!(text, golden.text, "{what}");
            assert_eq!(
                read(&golden, &text),
                record,
                "{what}: reads the same record"
            );
            assert_eq!(
                write_game_record(&read(&golden, &text)),
                golden.text,
                "{what}: writes the golden bytes"
            );
        }
    }
}

// The reader alone: these texts are rejected, or read, before any Game is created.
#[test]
fn a_record_with_a_misshapen_concession_or_redraw_is_rejected_by_the_reader() {
    let golden = golden("small-leader-kill");
    let with_first = |action: &str| {
        changed(
            &golden.text,
            "\"actions\": [\n",
            &format!("\"actions\": [\n{action},\n"),
        )
    };
    let first = DefinitionPath::root().key("actions").index(0);
    for (action, path, kind) in [
        (
            r#"{"kind":"concede"}"#,
            first.clone(),
            WireErrorKind::MissingField {
                field: "player".to_string(),
            },
        ),
        (
            r#"{"kind":"concede","player":0,"card":1}"#,
            first.clone(),
            WireErrorKind::UnknownField {
                field: "card".to_string(),
            },
        ),
        (
            r#"{"kind":"answer","player":0,"answer":{"kind":"redraw","redraw":"true"}}"#,
            first.clone().key("answer").key("redraw"),
            WireErrorKind::WrongType {
                expected: WireType::Boolean,
            },
        ),
        (
            r#"{"kind":"answer","player":0,"answer":{"kind":"redraw"}}"#,
            first.clone().key("answer"),
            WireErrorKind::MissingField {
                field: "redraw".to_string(),
            },
        ),
    ] {
        assert_eq!(
            read_game_record(&with_first(action), &golden.ruleset),
            Err(WireError { path, kind }),
            "{action}"
        );
    }
    let record = read(&golden, &with_first(r#"{"kind":"concede","player":0}"#));
    assert_eq!(
        record.actions().first(),
        Some(&Action::Concede {
            player: PlayerId(0)
        })
    );
}
