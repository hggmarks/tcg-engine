//! Acceptance tests for ticket #125 (ADR-0055), the Action half: an Action is a Wire Format
//! document of its own, `{ "format_version": 1, "action": { .. } }`, written in one canonical
//! layout and read back as an equal value, and every way a document can be wrong is a typed
//! `WireError` naming where, never a panic. These tests need no ruleset; the Game Record half is
//! in `crates/tcg-loader/tests/wire_game_record.rs`.

use tcg_engine::declarative::{Action, Answer, Argument, CardInstanceId};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::ActionId;
use tcg_wire::{read_action, write_action, WireError, WireErrorKind, WireType, FORMAT_VERSION};

fn declared(player: u32, id: &str, cards: &[u32]) -> Action {
    Action::Declared {
        player: PlayerId(player),
        action: ActionId::new(id),
        arguments: cards
            .iter()
            .map(|card| Argument::Card(CardInstanceId(*card)))
            .collect(),
    }
}

/// Every shape an Action has in the four rulesets, and the largest value of each `u32`.
fn every_action_shape() -> Vec<Action> {
    vec![
        declared(0, "pass_turn", &[]),
        declared(1, "play_creature", &[7]),
        declared(0, "attack", &[3, 61]),
        declared(u32::MAX, "attack", &[u32::MAX, u32::MAX]),
        Action::Answer {
            player: PlayerId(1),
            answer: Answer::Option(2),
        },
        Action::Answer {
            player: PlayerId(0),
            answer: Answer::Card(CardInstanceId(9)),
        },
        Action::Answer {
            player: PlayerId(u32::MAX),
            answer: Answer::Option(u32::MAX),
        },
        Action::Pass {
            player: PlayerId(1),
        },
        Action::Activate {
            player: PlayerId(1),
            card: CardInstanceId(77),
            ability: 0,
        },
        Action::Activate {
            player: PlayerId(u32::MAX),
            card: CardInstanceId(u32::MAX),
            ability: u32::MAX,
        },
        Action::Answer {
            player: PlayerId(0),
            answer: Answer::Redraw(false),
        },
        Action::Answer {
            player: PlayerId(1),
            answer: Answer::Redraw(true),
        },
        Action::Concede {
            player: PlayerId(0),
        },
        Action::Concede {
            player: PlayerId(u32::MAX),
        },
    ]
}

fn error_of(text: &str) -> WireError {
    read_action(text).expect_err("the document is not a valid Action document")
}

fn at(keys: &[&str]) -> DefinitionPath {
    keys.iter()
        .fold(DefinitionPath::root(), |path, key| path.key(*key))
}

#[test]
fn every_action_shape_round_trips_as_an_equal_value() {
    for action in every_action_shape() {
        let text = write_action(&action);
        assert_eq!(read_action(&text), Ok(action.clone()), "{text}");
        // And the text is a fixed point: writing what was read gives the same bytes.
        assert_eq!(write_action(&read_action(&text).expect("reads")), text);
    }
}

#[test]
fn an_action_document_is_written_in_the_canonical_layout() {
    assert_eq!(FORMAT_VERSION, 1);

    assert_eq!(
        write_action(&declared(0, "attack", &[3, 61])),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "declared",
    "player": 0,
    "action": "attack",
    "arguments": [
      {
        "kind": "card",
        "card": 3
      },
      {
        "kind": "card",
        "card": 61
      }
    ]
  }
}
"#
    );
    assert_eq!(
        write_action(&declared(1, "pass_turn", &[])),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "declared",
    "player": 1,
    "action": "pass_turn",
    "arguments": []
  }
}
"#
    );
    assert_eq!(
        write_action(&declared(1, "play_creature", &[7])),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "declared",
    "player": 1,
    "action": "play_creature",
    "arguments": [
      {
        "kind": "card",
        "card": 7
      }
    ]
  }
}
"#
    );
    assert_eq!(
        write_action(&Action::Answer {
            player: PlayerId(1),
            answer: Answer::Option(2),
        }),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "answer",
    "player": 1,
    "answer": {
      "kind": "option",
      "index": 2
    }
  }
}
"#
    );
    assert_eq!(
        write_action(&Action::Answer {
            player: PlayerId(0),
            answer: Answer::Card(CardInstanceId(9)),
        }),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "answer",
    "player": 0,
    "answer": {
      "kind": "card",
      "card": 9
    }
  }
}
"#
    );
    assert_eq!(
        write_action(&Action::Pass {
            player: PlayerId(1)
        }),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "pass",
    "player": 1
  }
}
"#
    );
    assert_eq!(
        write_action(&Action::Activate {
            player: PlayerId(1),
            card: CardInstanceId(77),
            ability: 0,
        }),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "activate",
    "player": 1,
    "card": 77,
    "ability": 0
  }
}
"#
    );
    assert_eq!(
        write_action(&Action::Answer {
            player: PlayerId(0),
            answer: Answer::Redraw(true),
        }),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "answer",
    "player": 0,
    "answer": {
      "kind": "redraw",
      "redraw": true
    }
  }
}
"#
    );
    assert_eq!(
        write_action(&Action::Concede {
            player: PlayerId(0)
        }),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "concede",
    "player": 0
  }
}
"#
    );
    // A u32 is a JSON number, even the largest one.
    assert!(write_action(&declared(u32::MAX, "pass_turn", &[])).contains("\"player\": 4294967295,"));
}

#[test]
fn the_reader_accepts_any_whitespace_and_any_field_order() {
    let reordered = r#"{"action":{"player":1,"kind":"pass"},"format_version":1}"#;
    assert_eq!(
        read_action(reordered),
        Ok(Action::Pass {
            player: PlayerId(1)
        })
    );
    let spaced =
        "\t{ \"format_version\" : 1 ,\r\n \"action\" : { \"kind\" : \"pass\" , \"player\" : 1 } }";
    assert_eq!(
        read_action(spaced),
        Ok(Action::Pass {
            player: PlayerId(1)
        })
    );
}

#[test]
fn malformed_json_is_a_wire_error() {
    assert_eq!(
        error_of("{"),
        WireError {
            path: DefinitionPath::root(),
            kind: WireErrorKind::MalformedJson { line: 1, column: 1 },
        }
    );
    assert_eq!(
        error_of("not json"),
        WireError {
            path: DefinitionPath::root(),
            kind: WireErrorKind::MalformedJson { line: 1, column: 2 },
        }
    );
    // A valid document followed by anything else is not one document.
    assert_eq!(
        error_of(r#"{"format_version":1,"action":{"kind":"pass","player":0}} x"#),
        WireError {
            path: DefinitionPath::root(),
            kind: WireErrorKind::MalformedJson {
                line: 1,
                column: 58
            },
        }
    );
}

#[test]
fn every_prefix_of_an_action_document_is_rejected_without_panic() {
    for action in every_action_shape() {
        let text = write_action(&action);
        // The newline after the closing brace is optional: the text without it is a document.
        let document = text.trim_end();
        assert!(read_action(document).is_ok());
        for length in 0..document.len() {
            let prefix = document.get(..length).expect("the document is ASCII");
            let error = error_of(prefix);
            assert!(
                matches!(error.kind, WireErrorKind::MalformedJson { .. }),
                "prefix of {length} bytes: {error:?}"
            );
            assert_eq!(error.path, DefinitionPath::root());
        }
    }
}

#[test]
fn an_unknown_field_is_a_wire_error() {
    assert_eq!(
        error_of(r#"{"format_version":1,"action":{"kind":"pass","player":0},"extra":1}"#),
        WireError {
            path: DefinitionPath::root(),
            kind: WireErrorKind::UnknownField {
                field: "extra".to_string()
            },
        }
    );
    assert_eq!(
        error_of(r#"{"format_version":1,"action":{"kind":"pass","player":0,"ability":1}}"#),
        WireError {
            path: at(&["action"]),
            kind: WireErrorKind::UnknownField {
                field: "ability".to_string()
            },
        }
    );
}

#[test]
fn a_missing_field_is_a_wire_error() {
    assert_eq!(
        error_of(r#"{"action":{"kind":"pass","player":0}}"#),
        WireError {
            path: DefinitionPath::root(),
            kind: WireErrorKind::MissingField {
                field: "format_version".to_string()
            },
        }
    );
    assert_eq!(
        error_of(r#"{"format_version":1,"action":{"kind":"pass"}}"#),
        WireError {
            path: at(&["action"]),
            kind: WireErrorKind::MissingField {
                field: "player".to_string()
            },
        }
    );
    // `kind` is read first in a tagged object.
    assert_eq!(
        error_of(r#"{"format_version":1,"action":{"player":0}}"#),
        WireError {
            path: at(&["action"]),
            kind: WireErrorKind::MissingField {
                field: "kind".to_string()
            },
        }
    );
}

#[test]
fn a_duplicate_field_is_a_wire_error() {
    assert_eq!(
        error_of(r#"{"format_version":1,"format_version":1,"action":{"kind":"pass","player":0}}"#),
        WireError {
            path: DefinitionPath::root(),
            kind: WireErrorKind::DuplicateField {
                field: "format_version".to_string()
            },
        }
    );
    assert_eq!(
        error_of(r#"{"format_version":1,"action":{"kind":"pass","player":0,"player":1}}"#),
        WireError {
            path: at(&["action"]),
            kind: WireErrorKind::DuplicateField {
                field: "player".to_string()
            },
        }
    );
}

#[test]
fn a_value_of_the_wrong_type_is_a_wire_error() {
    let wrong = |text: &str, path: DefinitionPath, expected: WireType| {
        assert_eq!(
            error_of(text),
            WireError {
                path,
                kind: WireErrorKind::WrongType { expected }
            },
            "{text}"
        );
    };
    wrong("[]", DefinitionPath::root(), WireType::Object);
    wrong(
        r#"{"format_version":"1","action":{"kind":"pass","player":0}}"#,
        at(&["format_version"]),
        WireType::Number,
    );
    wrong(
        r#"{"format_version":1,"action":[]}"#,
        at(&["action"]),
        WireType::Object,
    );
    wrong(
        r#"{"format_version":1,"action":{"kind":"pass","player":"0"}}"#,
        at(&["action", "player"]),
        WireType::Number,
    );
    wrong(
        r#"{"format_version":1,"action":{"kind":3,"player":0}}"#,
        at(&["action", "kind"]),
        WireType::String,
    );
    wrong(
        r#"{"format_version":1,"action":{"kind":"declared","player":0,"action":"attack","arguments":{}}}"#,
        at(&["action", "arguments"]),
        WireType::Array,
    );
    wrong(
        r#"{"format_version":1,"action":{"kind":"declared","player":0,"action":3,"arguments":[]}}"#,
        at(&["action", "action"]),
        WireType::String,
    );
    // The path of an element of a list has its index.
    assert_eq!(
        error_of(
            r#"{"format_version":1,"action":{"kind":"declared","player":0,"action":"attack","arguments":[{"kind":"card","card":1},{"kind":"card","card":"2"}]}}"#
        ),
        WireError {
            path: at(&["action", "arguments"]).index(1).key("card"),
            kind: WireErrorKind::WrongType {
                expected: WireType::Number
            },
        }
    );
}

#[test]
fn a_misshapen_concession_or_redraw_answer_is_a_wire_error() {
    let cases = [
        (
            r#"{"kind":"concede"}"#,
            at(&["action"]),
            WireErrorKind::MissingField {
                field: "player".to_string(),
            },
        ),
        (
            r#"{"kind":"concede","player":0,"card":1}"#,
            at(&["action"]),
            WireErrorKind::UnknownField {
                field: "card".to_string(),
            },
        ),
        (
            r#"{"kind":"answer","player":0,"answer":{"kind":"redraw"}}"#,
            at(&["action", "answer"]),
            WireErrorKind::MissingField {
                field: "redraw".to_string(),
            },
        ),
        (
            r#"{"kind":"answer","player":0,"answer":{"kind":"redraw","redraw":1}}"#,
            at(&["action", "answer", "redraw"]),
            WireErrorKind::WrongType {
                expected: WireType::Boolean,
            },
        ),
        (
            r#"{"kind":"answer","player":0,"answer":{"kind":"redraw","redraw":true,"index":0}}"#,
            at(&["action", "answer"]),
            WireErrorKind::UnknownField {
                field: "index".to_string(),
            },
        ),
    ];
    for (action, path, kind) in cases {
        let text = format!(r#"{{"format_version":1,"action":{action}}}"#);
        assert_eq!(error_of(&text), WireError { path, kind }, "{text}");
    }
}

#[test]
fn a_number_out_of_range_is_a_wire_error() {
    for number in ["4294967296", "-1", "1.5", "1e3", "18446744073709551616"] {
        let text =
            format!(r#"{{"format_version":1,"action":{{"kind":"pass","player":{number}}}}}"#);
        assert_eq!(
            error_of(&text),
            WireError {
                path: at(&["action", "player"]),
                kind: WireErrorKind::OutOfRange
            },
            "{number}"
        );
    }
    // The largest u32 is in range.
    assert!(
        read_action(r#"{"format_version":1,"action":{"kind":"pass","player":4294967295}}"#).is_ok()
    );
}

#[test]
fn an_invalid_identifier_is_a_wire_error() {
    for id in ["Play", "true", "", "9a", "a-b"] {
        let text = format!(
            r#"{{"format_version":1,"action":{{"kind":"declared","player":0,"action":"{id}","arguments":[]}}}}"#
        );
        assert_eq!(
            error_of(&text),
            WireError {
                path: at(&["action", "action"]),
                kind: WireErrorKind::InvalidIdentifier { id: id.to_string() }
            },
            "{id:?}"
        );
    }
}

#[test]
fn an_unknown_kind_is_a_wire_error() {
    assert_eq!(
        error_of(r#"{"format_version":1,"action":{"kind":"shout","player":0}}"#),
        WireError {
            path: at(&["action", "kind"]),
            kind: WireErrorKind::UnknownKind {
                kind: "shout".to_string()
            },
        }
    );
    assert_eq!(
        error_of(
            r#"{"format_version":1,"action":{"kind":"declared","player":0,"action":"attack","arguments":[{"kind":"coin","card":1}]}}"#
        ),
        WireError {
            path: at(&["action", "arguments"]).index(0).key("kind"),
            kind: WireErrorKind::UnknownKind {
                kind: "coin".to_string()
            },
        }
    );
    assert_eq!(
        error_of(
            r#"{"format_version":1,"action":{"kind":"answer","player":0,"answer":{"kind":"text","card":1}}}"#
        ),
        WireError {
            path: at(&["action", "answer", "kind"]),
            kind: WireErrorKind::UnknownKind {
                kind: "text".to_string()
            },
        }
    );
}

#[test]
fn format_version_2_is_an_unsupported_format_version() {
    // The version is checked before anything else, so a document of a later Format Version, with
    // fields this one does not know, still reports its version.
    assert_eq!(
        error_of(r#"{"format_version":2,"unexpected":true}"#),
        WireError {
            path: at(&["format_version"]),
            kind: WireErrorKind::UnsupportedFormatVersion { found: 2 },
        }
    );
    assert_eq!(
        error_of(r#"{"action":{"kind":"unknown"},"format_version":0}"#),
        WireError {
            path: at(&["format_version"]),
            kind: WireErrorKind::UnsupportedFormatVersion { found: 0 },
        }
    );
}

#[test]
fn in_an_object_a_duplicate_comes_before_an_unknown_field_before_a_missing_one_before_a_bad_value()
{
    // A duplicate field, then an unknown one, then a missing one, then a value, each of which
    // would be the error if the ones before it were absent.
    let duplicate =
        r#"{"format_version":1,"action":{"kind":"declared","player":"x","player":0,"extra":1}}"#;
    assert_eq!(
        error_of(duplicate),
        WireError {
            path: at(&["action"]),
            kind: WireErrorKind::DuplicateField {
                field: "player".to_string()
            },
        }
    );
    let unknown = r#"{"format_version":1,"action":{"kind":"declared","player":"x","extra":1}}"#;
    assert_eq!(
        error_of(unknown),
        WireError {
            path: at(&["action"]),
            kind: WireErrorKind::UnknownField {
                field: "extra".to_string()
            },
        }
    );
    let missing = r#"{"format_version":1,"action":{"kind":"declared","player":"x"}}"#;
    assert_eq!(
        error_of(missing),
        WireError {
            path: at(&["action"]),
            kind: WireErrorKind::MissingField {
                field: "action".to_string()
            },
        }
    );
    // The values, in declared order: `player` before `action`.
    let values = r#"{"format_version":1,"action":{"kind":"declared","player":"x","action":3,"arguments":[]}}"#;
    assert_eq!(
        error_of(values),
        WireError {
            path: at(&["action", "player"]),
            kind: WireErrorKind::WrongType {
                expected: WireType::Number
            },
        }
    );
}

#[test]
fn every_shape_error_comes_before_every_identifier_error() {
    // `Play` is not an identifier (stage 2), but the `card` further on is not a number (stage 1),
    // and a shape error is reported first wherever it is.
    let text = r#"{"format_version":1,"action":{"kind":"declared","player":0,"action":"Play","arguments":[{"kind":"card","card":"x"}]}}"#;
    assert_eq!(
        error_of(text),
        WireError {
            path: at(&["action", "arguments"]).index(0).key("card"),
            kind: WireErrorKind::WrongType {
                expected: WireType::Number
            },
        }
    );
}

#[test]
fn a_wire_error_names_where_it_failed_when_displayed() {
    assert_eq!(
        error_of(r#"{"format_version":1,"action":{"kind":"pass","player":"0"}}"#).to_string(),
        "action.player: expected a number"
    );
    assert_eq!(
        error_of(r#"{"action":{"kind":"pass","player":0}}"#).to_string(),
        "the document: missing field `format_version`"
    );
}

#[test]
fn the_kind_of_a_tagged_object_is_read_before_any_duplicate_or_unknown_field() {
    // The kind is read first: an unknown kind is reported though the object also has a duplicate
    // field, and a duplicate field of a known kind is reported only once the kind is known.
    assert_eq!(
        error_of(r#"{"format_version":1,"action":{"kind":"shout","player":0,"player":1}}"#),
        WireError {
            path: at(&["action", "kind"]),
            kind: WireErrorKind::UnknownKind {
                kind: "shout".to_string()
            },
        }
    );
    assert_eq!(
        error_of(r#"{"format_version":1,"action":{"player":0,"player":1,"kind":"shout"}}"#),
        WireError {
            path: at(&["action", "kind"]),
            kind: WireErrorKind::UnknownKind {
                kind: "shout".to_string()
            },
        }
    );
    // A kind that is not a string is reported before a duplicate field too.
    assert_eq!(
        error_of(r#"{"format_version":1,"action":{"kind":3,"player":0,"player":1}}"#),
        WireError {
            path: at(&["action", "kind"]),
            kind: WireErrorKind::WrongType {
                expected: WireType::String
            },
        }
    );
}

#[test]
fn a_number_beyond_the_range_of_f64_is_malformed_json_at_the_root() {
    // serde_json rejects it while parsing, so it is a syntax error of the document and not an
    // `OutOfRange` of the field: 1e400 and an integer of 400 digits, in a u32 field.
    let digits = "9".repeat(400);
    for number in ["1e400", "-1e400", digits.as_str()] {
        let text =
            format!(r#"{{"format_version":1,"action":{{"kind":"pass","player":{number}}}}}"#);
        let error = error_of(&text);
        assert_eq!(error.path, DefinitionPath::root(), "{number}");
        assert!(
            matches!(error.kind, WireErrorKind::MalformedJson { line: 1, .. }),
            "{number}: {error:?}"
        );
    }
}
