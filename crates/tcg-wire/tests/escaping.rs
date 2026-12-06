//! Strings are escaped as RFC 8259 requires (ADR-0055), though a valid identifier never needs it:
//! `RulesetId::new` and `ActionId::new` do not check, so a value built in code can hold anything,
//! and writing is infallible. The escaped bytes are those `serde_json` gives for the same string.

use tcg_engine::card_catalog::CatalogMeta;
use tcg_engine::content_hash::ContentHash;
use tcg_engine::declarative::{Action, GameRecord};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset_definition::{ActionId, RulesetId, RulesetVersion};
use tcg_wire::{write_action, write_game_record};

/// A quote, a backslash, a line feed, a carriage return, a tab, a backspace, a form feed, U+0001, a
/// DEL, U+2028 and an astral character.
const AWKWARD: &str = "q\"b\\n\nr\rt\tb\u{8}f\u{c}c\u{1}d\u{7f}s\u{2028}a\u{1f600}z";

/// What the text of AWKWARD is, written by hand: the escapes of RFC 8259 for the control
/// characters below U+0020, `\"` and `\\`, and every other character as it is.
const AWKWARD_ESCAPED: &str =
    "\"q\\\"b\\\\n\\nr\\rt\\tb\\bf\\fc\\u0001d\u{7f}s\u{2028}a\u{1f600}z\"";

#[test]
fn a_string_is_escaped_as_rfc_8259_requires_and_as_serde_json_writes_it() {
    let by_serde_json = serde_json::to_string(AWKWARD).expect("a string is written");
    assert_eq!(by_serde_json, AWKWARD_ESCAPED);

    let action = Action::Declared {
        player: PlayerId(0),
        action: ActionId::new(AWKWARD),
        arguments: Vec::new(),
    };
    let text = write_action(&action);
    assert!(
        text.contains(&format!("    \"action\": {AWKWARD_ESCAPED},\n")),
        "{text}"
    );

    let record = GameRecord::from_parts(
        RulesetId::new(AWKWARD),
        RulesetVersion::new(1),
        ContentHash::from_bytes([0; 32]),
        CatalogMeta::new(
            RulesetId::new(AWKWARD),
            RulesetVersion::new(1),
            ContentHash::from_bytes([0; 32]),
        ),
        Vec::new(),
        Seed(0),
        Vec::new(),
    );
    let text = write_game_record(&record);
    assert!(
        text.contains(&format!("    \"id\": {AWKWARD_ESCAPED},\n")),
        "{text}"
    );
    assert!(
        text.contains(&format!("    \"ruleset\": {AWKWARD_ESCAPED},\n")),
        "{text}"
    );
}

#[test]
fn every_control_character_is_escaped_and_the_text_is_valid_json() {
    let every_control: String = (0u32..0x20).filter_map(char::from_u32).collect();
    let action = Action::Declared {
        player: PlayerId(0),
        action: ActionId::new(every_control.clone()),
        arguments: Vec::new(),
    };
    let text = write_action(&action);
    assert!(!text.contains('\t'), "no raw tab in the document");
    let by_serde_json = serde_json::to_string(&every_control).expect("a string is written");
    assert!(text.contains(&by_serde_json), "{text}");
    // A JSON parser reads the id back as it was.
    let value: serde_json::Value = serde_json::from_str(&text).expect("the document is JSON");
    assert_eq!(
        value["action"]["action"].as_str(),
        Some(every_control.as_str())
    );
}
