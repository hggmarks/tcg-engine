//! Acceptance tests for ticket #142 [59] (ADR-0060): the Session Error document of the Wire Format
//! and the Seed as bare text. The document is read and written with every rule of ADR-0055: the
//! `format_version` first, the `kind` read first, then a duplicate field, an unknown field, a
//! missing field and the values in declared order.

use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_wire::{
    read_player_id, read_seed, read_session_error, write_session_error, SessionError,
    SessionErrorKind, WireError, WireErrorKind, WireType,
};

const NAMES: [&str; 12] = [
    "wire",
    "load",
    "deck",
    "creation",
    "unknown_seat",
    "not_your_decision",
    "other_seat",
    "unseen_card",
    "rejected",
    "game_over",
    "record_unavailable",
    "engine_fault",
];

fn error_of(kind: SessionErrorKind, path: Option<&str>) -> SessionError {
    SessionError {
        kind,
        path: path.map(str::to_owned),
        message: "a \"quoted\" message\nwith a line break and a tab\t".to_owned(),
    }
}

fn root() -> DefinitionPath {
    DefinitionPath::root()
}

fn wire_error(path: DefinitionPath, kind: WireErrorKind) -> WireError {
    WireError { path, kind }
}

#[test]
fn every_session_error_kind_round_trips() {
    assert_eq!(SessionErrorKind::ALL.len(), 12);
    for (kind, name) in SessionErrorKind::ALL.iter().zip(NAMES) {
        assert_eq!(kind.as_str(), name);
    }
    for kind in SessionErrorKind::ALL {
        for path in [None, Some("decks[1].inputs[0]")] {
            let error = error_of(kind, path);
            let text = write_session_error(&error);
            let read = read_session_error(&text)
                .unwrap_or_else(|failure| panic!("{} {path:?}: {failure}", kind.as_str()));
            assert_eq!(read, error, "{} {path:?}: the value", kind.as_str());
            assert_eq!(
                write_session_error(&read),
                text,
                "{} {path:?}: the bytes",
                kind.as_str()
            );
        }
    }
}

#[test]
fn a_path_and_a_message_with_characters_that_need_escaping_round_trip() {
    let awkward = "quote \" backslash \\ newline \n tab \t control \u{1} unit \u{1f} del \u{7f} é ü 日本 😀 \u{2028}";
    for kind in SessionErrorKind::ALL {
        for path in [None, Some(awkward)] {
            let error = SessionError {
                kind,
                path: path.map(str::to_owned),
                message: awkward.to_owned(),
            };
            let text = write_session_error(&error);
            assert!(text.contains("\\u0001"), "the control character is escaped");
            let read = read_session_error(&text).expect("a Session Error");
            assert_eq!(read, error, "{}: the value", kind.as_str());
            assert_eq!(
                write_session_error(&read),
                text,
                "{}: the bytes",
                kind.as_str()
            );
        }
    }
}

#[test]
fn a_session_error_is_written_in_the_declared_order_in_the_canonical_layout() {
    let error = SessionError {
        kind: SessionErrorKind::NotYourDecision,
        path: Some("action.player".to_owned()),
        message: "not now".to_owned(),
    };
    assert_eq!(
        write_session_error(&error),
        "{\n  \"format_version\": 1,\n  \"kind\": \"not_your_decision\",\n  \"path\": \"action.player\",\n  \"message\": \"not now\"\n}\n"
    );
    let error = SessionError {
        kind: SessionErrorKind::GameOver,
        path: None,
        message: String::new(),
    };
    assert_eq!(
        write_session_error(&error),
        "{\n  \"format_version\": 1,\n  \"kind\": \"game_over\",\n  \"path\": null,\n  \"message\": \"\"\n}\n"
    );
}

#[test]
fn a_session_error_is_read_liberally_in_whitespace_and_order() {
    let read =
        read_session_error(r#"{"message":"m","path":null,"kind":"rejected","format_version":1}"#)
            .expect("a Session Error");
    assert_eq!(
        read,
        SessionError {
            kind: SessionErrorKind::Rejected,
            path: None,
            message: "m".to_owned()
        }
    );
}

#[test]
fn a_session_error_that_does_not_read_is_a_typed_wire_error_naming_where() {
    let read = |text: &str| read_session_error(text).expect_err("a Wire Error");

    assert!(matches!(
        read("nope").kind,
        WireErrorKind::MalformedJson { .. }
    ));
    assert_eq!(
        read(r#"{"format_version":2,"kind":"wire","path":null,"message":""}"#),
        wire_error(
            root().key("format_version"),
            WireErrorKind::UnsupportedFormatVersion { found: 2 }
        )
    );
    assert_eq!(
        read(r#"{"kind":"wire","path":null,"message":""}"#),
        wire_error(
            root(),
            WireErrorKind::MissingField {
                field: "format_version".to_owned()
            }
        )
    );
    // The `kind` is read first, before a duplicate or an unknown field.
    assert_eq!(
        read(r#"{"format_version":1,"kind":"nope","path":null,"message":"","zz":1}"#),
        wire_error(
            root().key("kind"),
            WireErrorKind::UnknownKind {
                kind: "nope".to_owned()
            }
        )
    );
    assert_eq!(
        read(r#"{"format_version":1,"path":null,"message":""}"#),
        wire_error(
            root(),
            WireErrorKind::MissingField {
                field: "kind".to_owned()
            }
        )
    );
    assert_eq!(
        read(r#"{"format_version":1,"kind":true,"path":null,"message":""}"#),
        wire_error(
            root().key("kind"),
            WireErrorKind::WrongType {
                expected: WireType::String
            }
        )
    );
    assert_eq!(
        read(r#"{"format_version":1,"kind":"wire","path":null,"path":null,"message":""}"#),
        wire_error(
            root(),
            WireErrorKind::DuplicateField {
                field: "path".to_owned()
            }
        )
    );
    assert_eq!(
        read(r#"{"format_version":1,"kind":"wire","path":null,"message":"","zz":1}"#),
        wire_error(
            root(),
            WireErrorKind::UnknownField {
                field: "zz".to_owned()
            }
        )
    );
    assert_eq!(
        read(r#"{"format_version":1,"kind":"wire","path":null}"#),
        wire_error(
            root(),
            WireErrorKind::MissingField {
                field: "message".to_owned()
            }
        )
    );
    // The values, in declared order: the path before the message.
    assert_eq!(
        read(r#"{"format_version":1,"kind":"wire","path":1,"message":2}"#),
        wire_error(
            root().key("path"),
            WireErrorKind::WrongType {
                expected: WireType::String
            }
        )
    );
    assert_eq!(
        read(r#"{"format_version":1,"kind":"wire","path":null,"message":2}"#),
        wire_error(
            root().key("message"),
            WireErrorKind::WrongType {
                expected: WireType::String
            }
        )
    );
}

#[test]
fn a_seed_is_read_as_bare_decimal_text() {
    assert_eq!(read_seed("0"), Ok(Seed(0)));
    assert_eq!(read_seed("42"), Ok(Seed(42)));
    assert_eq!(read_seed("18446744073709551615"), Ok(Seed(u64::MAX)));

    for bad in ["01", "-1", "+1", "", "1e3", " 1", "1 ", "0x1", "１"] {
        assert_eq!(
            read_seed(bad),
            Err(wire_error(
                root(),
                WireErrorKind::InvalidDecimal {
                    text: bad.to_owned()
                }
            )),
            "{bad:?}"
        );
    }
    assert_eq!(
        read_seed("18446744073709551616"),
        Err(wire_error(root(), WireErrorKind::OutOfRange))
    );
}

#[test]
fn a_player_id_is_read_as_bare_decimal_text() {
    assert_eq!(read_player_id("0"), Ok(PlayerId(0)));
    assert_eq!(read_player_id("1"), Ok(PlayerId(1)));
    assert_eq!(read_player_id("42"), Ok(PlayerId(42)));
    assert_eq!(read_player_id("4294967295"), Ok(PlayerId(u32::MAX)));
}

#[test]
fn a_player_id_that_is_not_a_decimal_is_invalid_at_the_root() {
    for bad in ["01", "-1", "+1", "", "1e3", " 1", "1 ", "0x1", "\u{ff11}"] {
        assert_eq!(
            read_player_id(bad),
            Err(wire_error(
                root(),
                WireErrorKind::InvalidDecimal {
                    text: bad.to_owned()
                }
            )),
            "{bad:?}"
        );
    }
}

#[test]
fn a_player_id_past_u32_is_out_of_range_at_the_root() {
    // The least value past the range of a `u32`, one that is a `u64` and one that is not.
    for bad in ["4294967296", "18446744073709551615", "18446744073709551616"] {
        assert_eq!(
            read_player_id(bad),
            Err(wire_error(root(), WireErrorKind::OutOfRange)),
            "{bad:?}"
        );
    }
}
