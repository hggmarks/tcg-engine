//! Acceptance tests for ticket #126 (ADR-0056), the reading half: every way an Observed Step
//! document or an Observed Action document can be wrong is a typed `WireError` naming where, never
//! a panic, with the cases of [53] (ADR-0055) and the kinds the observation documents add
//! (`InvalidPlayerOrder`, `InvalidTerminalOutcome`, `WrongType` of a boolean). These tests need no
//! ruleset.
//!
//! The documents are compact JSON built from a valid default by overriding, removing or adding
//! members, so each test names only what is wrong; the reader accepts any whitespace.
//! `InvalidContentHash` and `InvalidDeckList` cannot occur in an observation document: it holds no
//! Content Hash and no Deck List (ADR-0056).

use tcg_engine::card_catalog::CardId;
use tcg_engine::declarative::{
    ApplyError, DecisionKind, Loss, LossReason, ObservedAction, ObservedAnswer, ObservedApplyError,
    ObservedBoundCard, ObservedCard, ObservedEvent, ObservedPendingDecision, ObservedStackItem,
    ObservedStackSource, ObservedStep, ObservedZone, TakenArgument, TerminalOutcome, Viewer,
    VisibleCard,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::{PlayerId, PlayerOrder, PlayerOrderError};
use tcg_engine::ruleset_definition::{
    Face, FieldValue, PhaseId, PlayerStateId, WinConditionId, ZoneId,
};
use tcg_engine::turn::TurnNumber;
use tcg_wire::{
    read_action, read_observed_action, read_observed_step, WireError, WireErrorKind, WireType,
};

// ---- building documents

/// An override value that removes the member.
const REMOVE: &str = "<remove>";

/// An object in compact JSON: each of `defaults` in order, replaced by the override of its name or
/// dropped when that is `REMOVE`; then every override whose name is not declared (an unknown
/// field) and every override named `+name` (an extra member, a duplicate when `name` is declared).
fn object(defaults: &[(&str, &str)], overrides: &[(&str, &str)]) -> String {
    let mut members = Vec::new();
    for (name, default) in defaults {
        let value = overrides
            .iter()
            .find(|(wanted, _)| wanted == name)
            .map_or(*default, |(_, replaced)| *replaced);
        if value != REMOVE {
            members.push(format!("\"{name}\":{value}"));
        }
    }
    for (name, value) in overrides {
        if let Some(name) = name.strip_prefix('+') {
            members.push(format!("\"{name}\":{value}"));
        } else if !defaults.iter().any(|(declared, _)| declared == name) {
            members.push(format!("\"{name}\":{value}"));
        }
    }
    format!("{{{}}}", members.join(","))
}

const VIEWER: &str = r#"{"kind":"player","player":0}"#;
const PASS: &str = r#"{"kind":"pass","player":0}"#;
const EMPTY_PLAYERS: &str = r#"[{"player":0,"states":[]},{"player":1,"states":[]}]"#;
const EMPTY_ZONES: &str = r#"[{"player":0,"zones":[]},{"player":1,"zones":[]}]"#;

/// A valid Observed GameState, with `overrides`.
fn state(overrides: &[(&str, &str)]) -> String {
    object(
        &[
            ("players", "[0,1]"),
            ("active_player", "0"),
            ("turn_number", "null"),
            ("phase", "null"),
            ("outcome", "null"),
            ("pending", "null"),
            ("stack", "[]"),
            ("player_state", EMPTY_PLAYERS),
            ("zones", EMPTY_ZONES),
            ("cards", "[]"),
            ("concealed", "[]"),
        ],
        overrides,
    )
}

/// A valid Observed Step document, with `overrides`.
fn step(overrides: &[(&str, &str)]) -> String {
    let default_state = state(&[]);
    object(
        &[
            ("format_version", "1"),
            ("viewer", VIEWER),
            ("events", "[]"),
            ("taken", "null"),
            ("state", &default_state),
            ("derived_reads", "[]"),
            ("legal_actions", "[]"),
        ],
        overrides,
    )
}

/// A valid Observed Action document, with `overrides`.
fn action_document(overrides: &[(&str, &str)]) -> String {
    object(&[("format_version", "1"), ("action", PASS)], overrides)
}

fn with_state(overrides: &[(&str, &str)]) -> String {
    step(&[("state", &state(overrides))])
}

fn with_events(events: &[&str]) -> String {
    step(&[("events", &format!("[{}]", events.join(",")))])
}

fn with_legal_actions(actions: &[&str]) -> String {
    step(&[("legal_actions", &format!("[{}]", actions.join(",")))])
}

const CARD_MOVED: &str = r#"{"kind":"card_moved","card":0,"player":0,"from":"hand","to":"field"}"#;
const VISIBLE_CARD: &str =
    r#"{"card":0,"owner":0,"definition":"ember_wisp","state":[],"face":"up"}"#;

/// An Observed Event that changes a Player state to `value`.
fn state_changed(value: &str) -> String {
    format!(r#"{{"kind":"player_state_changed","player":0,"state":"life_points","value":{value}}}"#)
}

// ---- checking errors

/// A path from segments: a segment of digits is an index, any other a key.
fn path(segments: &[&str]) -> DefinitionPath {
    segments
        .iter()
        .fold(DefinitionPath::root(), |path, segment| {
            match segment.parse::<usize>() {
                Ok(index) => path.index(index),
                Err(_) => path.key(*segment),
            }
        })
}

fn error_of(text: &str) -> WireError {
    read_observed_step(text).expect_err("the document is not a valid Observed Step")
}

fn action_error_of(text: &str) -> WireError {
    read_observed_action(text).expect_err("the document is not a valid Observed Action")
}

/// The Observed Step an accepted document holds.
fn read_step(text: &str) -> ObservedStep {
    read_observed_step(text).unwrap_or_else(|error| panic!("{error}\n{text}"))
}

/// The Observed Action an accepted document holds.
fn read_action_document(text: &str) -> ObservedAction {
    read_observed_action(text).unwrap_or_else(|error| panic!("{error}\n{text}"))
}

/// The Observed Event of the one-event step `text`.
fn only_event(text: &str) -> ObservedEvent {
    let mut events = read_step(text).events;
    assert_eq!(events.len(), 1, "{text}");
    events.remove(0)
}

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn card_moved_event() -> ObservedEvent {
    ObservedEvent::CardMoved {
        card: ObservedCard(0),
        player: p(0),
        from: ZoneId::new("hand"),
        to: ZoneId::new("field"),
    }
}

fn life_points_changed(value: FieldValue) -> ObservedEvent {
    ObservedEvent::PlayerStateChanged {
        player: p(0),
        state: PlayerStateId::new("life_points"),
        value,
    }
}

fn wire_error(segments: &[&str], kind: WireErrorKind) -> WireError {
    WireError {
        path: path(segments),
        kind,
    }
}

/// Reading the Observed Step `text` fails at `segments` with `kind`.
fn assert_step_error(text: &str, segments: &[&str], kind: WireErrorKind) {
    assert_eq!(error_of(text), wire_error(segments, kind), "{text}");
}

/// Reading the Observed Action document `text` fails at `segments` with `kind`.
fn assert_action_error(text: &str, segments: &[&str], kind: WireErrorKind) {
    assert_eq!(action_error_of(text), wire_error(segments, kind), "{text}");
}

fn wrong_type(expected: WireType) -> WireErrorKind {
    WireErrorKind::WrongType { expected }
}

fn unknown_kind(kind: &str) -> WireErrorKind {
    WireErrorKind::UnknownKind {
        kind: kind.to_string(),
    }
}

fn invalid_identifier(id: &str) -> WireErrorKind {
    WireErrorKind::InvalidIdentifier { id: id.to_string() }
}

fn invalid_decimal(text: &str) -> WireErrorKind {
    WireErrorKind::InvalidDecimal {
        text: text.to_string(),
    }
}

fn missing(field: &str) -> WireErrorKind {
    WireErrorKind::MissingField {
        field: field.to_string(),
    }
}

fn unknown_field(field: &str) -> WireErrorKind {
    WireErrorKind::UnknownField {
        field: field.to_string(),
    }
}

fn duplicate(field: &str) -> WireErrorKind {
    WireErrorKind::DuplicateField {
        field: field.to_string(),
    }
}

// ---- the defaults are valid

#[test]
fn the_default_documents_of_these_tests_are_valid() {
    // So that every error below is the override's.
    let default = read_step(&step(&[]));
    assert_eq!(default.viewer, Viewer::Player(p(0)));
    assert_eq!(default.events, Vec::new());
    assert_eq!(default.taken, None);
    assert_eq!(default.state.players(), [p(0), p(1)].as_slice());
    assert_eq!(default.state.active_player(), p(0));
    assert_eq!(default.derived_reads, Vec::new());
    assert_eq!(default.legal_actions, Vec::new());
    assert_eq!(
        read_step(&with_events(&[CARD_MOVED])).events,
        vec![card_moved_event()]
    );
    assert_eq!(
        read_action_document(&action_document(&[])),
        ObservedAction::Pass { player: p(0) }
    );
}

// ---- the Format Version

#[test]
fn an_observed_step_of_format_version_2_is_unsupported() {
    let version = |found| WireErrorKind::UnsupportedFormatVersion { found };
    assert_step_error(
        &step(&[("format_version", "2")]),
        &["format_version"],
        version(2),
    );
    assert_step_error(
        &step(&[("format_version", "0")]),
        &["format_version"],
        version(0),
    );
    // The version is checked before anything else of the document, whatever else it holds.
    assert_step_error(
        &step(&[
            ("format_version", "2"),
            ("viewer", "7"),
            ("surprise", "1"),
            ("events", REMOVE),
        ]),
        &["format_version"],
        version(2),
    );
    assert_step_error(
        &step(&[("format_version", "4294967295")]),
        &["format_version"],
        version(u32::MAX),
    );
    // A string is not a version, and a number out of range is not one either.
    assert_step_error(
        &step(&[("format_version", r#""1""#)]),
        &["format_version"],
        wrong_type(WireType::Number),
    );
    assert_step_error(
        &step(&[("format_version", "-1")]),
        &["format_version"],
        WireErrorKind::OutOfRange,
    );
    assert_step_error(
        &step(&[("format_version", REMOVE)]),
        &[],
        missing("format_version"),
    );
}

#[test]
fn an_observed_action_of_format_version_2_is_unsupported() {
    assert_action_error(
        &action_document(&[("format_version", "2")]),
        &["format_version"],
        WireErrorKind::UnsupportedFormatVersion { found: 2 },
    );
    assert_action_error(
        &action_document(&[("format_version", "2"), ("action", "7")]),
        &["format_version"],
        WireErrorKind::UnsupportedFormatVersion { found: 2 },
    );
    assert_action_error(
        &action_document(&[("format_version", REMOVE)]),
        &[],
        missing("format_version"),
    );
}

// ---- the shape of an object

#[test]
fn an_observed_step_with_an_unknown_field_is_rejected() {
    assert_step_error(&step(&[("extra", "1")]), &[], unknown_field("extra"));
    assert_step_error(
        &step(&[("viewer", r#"{"kind":"player","player":0,"seat":1}"#)]),
        &["viewer"],
        unknown_field("seat"),
    );
    assert_step_error(
        &with_state(&[("winner", "0")]),
        &["state"],
        unknown_field("winner"),
    );
    // A field of another variant is unknown to this one.
    assert_step_error(
        &with_events(&[
            r#"{"kind":"card_moved","card":0,"player":0,"from":"hand","to":"field","definition":"ember_wisp"}"#,
        ]),
        &["events", "0"],
        unknown_field("definition"),
    );
    // A Concealed Card's viewer-side `face` is derived, so it is not written and not read.
    assert_step_error(
        &with_state(&[(
            "concealed",
            r#"[{"card":3,"owner":1,"card_type":"monster","state":[],"face":"down"}]"#,
        )]),
        &["state", "concealed", "0"],
        unknown_field("face"),
    );
    // The winners of a Terminal Outcome are derived, so they are not written and not read.
    assert_step_error(
        &with_state(&[(
            "outcome",
            r#"{"losses":[{"player":1,"reason":"x"}],"winners":[0]}"#,
        )]),
        &["state", "outcome"],
        unknown_field("winners"),
    );
    // The Observed GameState inside a step has no viewer of its own.
    assert_step_error(
        &with_state(&[("viewer", VIEWER)]),
        &["state"],
        unknown_field("viewer"),
    );
    assert_action_error(
        &action_document(&[("extra", "1")]),
        &[],
        unknown_field("extra"),
    );
    assert_action_error(
        &action_document(&[("action", r#"{"kind":"pass","player":0,"ability":1}"#)]),
        &["action"],
        unknown_field("ability"),
    );
}

#[test]
fn an_observed_step_with_a_missing_field_is_rejected() {
    assert_step_error(
        &step(&[("legal_actions", REMOVE)]),
        &[],
        missing("legal_actions"),
    );
    // An absent value is `null`, never a missing field.
    assert_step_error(&step(&[("taken", REMOVE)]), &[], missing("taken"));
    assert_step_error(
        &with_state(&[("phase", REMOVE)]),
        &["state"],
        missing("phase"),
    );
    assert_step_error(
        &with_events(&[r#"{"kind":"card_moved","card":0,"player":0,"from":"hand"}"#]),
        &["events", "0"],
        missing("to"),
    );
    // `kind` is read first in a tagged object.
    assert_step_error(
        &with_events(&[r#"{"card":0,"player":0,"from":"hand","to":"field"}"#]),
        &["events", "0"],
        missing("kind"),
    );
    assert_step_error(
        &with_state(&[(
            "zones",
            r#"[{"player":0,"zones":[{"kind":"unseen","zone":"deck"}]}]"#,
        )]),
        &["state", "zones", "0", "zones", "0"],
        missing("count"),
    );
    assert_step_error(
        &with_events(&[&state_changed(r#"{"kind":"int"}"#)]),
        &["events", "0", "value"],
        missing("value"),
    );
    assert_step_error(
        &with_state(&[(
            "stack",
            r#"[{"controller":0,"source":{"kind":"action","action":"attack"}}]"#,
        )]),
        &["state", "stack", "0"],
        missing("bound"),
    );
    assert_action_error(
        &action_document(&[("action", REMOVE)]),
        &[],
        missing("action"),
    );
    assert_action_error(
        &action_document(&[("action", r#"{"kind":"pass"}"#)]),
        &["action"],
        missing("player"),
    );
    assert_action_error(
        &action_document(&[("action", r#"{"player":0}"#)]),
        &["action"],
        missing("kind"),
    );
}

const MODIFY: &str = r#"{"kind":"modify","field":"power","amount":"-2000"}"#;
const PROHIBIT: &str = r#"{"kind":"prohibit","prohibition":"attack"}"#;

/// A Lasting Effect with `overrides`.
fn lasting_effect(overrides: &[(&str, &str)]) -> String {
    object(
        &[
            ("card", "0"),
            ("controller", "0"),
            ("duration", r#""turn""#),
            ("change", MODIFY),
            ("turn", "1"),
        ],
        overrides,
    )
}

/// A step whose Observed GameState holds the one Lasting Effect `effect`, and a step whose one
/// Event is `effect` beginning, each with the path of the effect in it.
fn holding(effect: &str) -> [(String, Vec<&'static str>); 2] {
    [
        (
            with_state(&[("lasting_effects", &format!("[{effect}]"))]),
            vec!["state", "lasting_effects", "0"],
        ),
        (
            with_events(&[&format!(
                r#"{{"kind":"lasting_effect_began","effect":{effect}}}"#
            )]),
            vec!["events", "0", "effect"],
        ),
    ]
}

/// Reading an effect `effect` fails below the effect at `below` with `kind`, both in the Observed
/// GameState and in an Observed Event.
fn assert_effect_error(effect: &str, below: &[&'static str], kind: WireErrorKind) {
    for (text, at) in holding(effect) {
        let segments: Vec<&str> = at.into_iter().chain(below.iter().copied()).collect();
        assert_step_error(&text, &segments, kind.clone());
    }
}

#[test]
fn an_empty_list_of_lasting_effects_reads_as_none() {
    let read = read_step(&with_state(&[("lasting_effects", "[]")]));
    assert!(read.state.lasting_effects().is_empty());
    assert_eq!(read, read_step(&step(&[])));
    // The effects these tests break are valid unbroken.
    for effect in [lasting_effect(&[]), lasting_effect(&[("change", PROHIBIT)])] {
        for (text, _) in holding(&effect) {
            read_step(&text);
        }
    }
}

#[test]
fn a_lasting_effect_with_an_unknown_change_kind_is_rejected() {
    assert_effect_error(
        &lasting_effect(&[("change", r#"{"kind":"replace","field":"power"}"#)]),
        &["change", "kind"],
        unknown_kind("replace"),
    );
}

#[test]
fn a_lasting_effect_with_a_missing_field_is_rejected() {
    for name in ["card", "controller", "duration", "change", "turn"] {
        assert_effect_error(&lasting_effect(&[(name, REMOVE)]), &[], missing(name));
    }
    for (change, name) in [
        (r#"{"kind":"modify","amount":"1"}"#, "field"),
        (r#"{"kind":"modify","field":"power"}"#, "amount"),
        (r#"{"kind":"prohibit"}"#, "prohibition"),
        (r#"{"field":"power","amount":"1"}"#, "kind"),
    ] {
        assert_effect_error(
            &lasting_effect(&[("change", change)]),
            &["change"],
            missing(name),
        );
    }
    assert_step_error(
        &with_events(&[r#"{"kind":"lasting_effect_ended"}"#]),
        &["events", "0"],
        missing("effect"),
    );
}

#[test]
fn an_unknown_member_beside_the_lasting_effects_is_still_rejected() {
    for overrides in [
        [("lasting_effects", "[]"), ("lasting_effect", "[]")],
        [("lasting_effect", "[]"), ("winner", "0")],
    ] {
        assert_step_error(
            &with_state(&overrides),
            &["state"],
            unknown_field("lasting_effect"),
        );
    }
    assert_effect_error(
        &lasting_effect(&[("source", "0")]),
        &[],
        unknown_field("source"),
    );
    // A field of the other change is unknown to this one.
    assert_effect_error(
        &lasting_effect(&[(
            "change",
            r#"{"kind":"prohibit","prohibition":"attack","field":"power"}"#,
        )]),
        &["change"],
        unknown_field("field"),
    );
}

#[test]
fn an_observed_step_with_a_duplicate_field_is_rejected() {
    assert_step_error(&step(&[("+viewer", VIEWER)]), &[], duplicate("viewer"));
    assert_step_error(
        &with_state(&[("+phase", "null")]),
        &["state"],
        duplicate("phase"),
    );
    assert_step_error(
        &step(&[("taken", r#"{"kind":"pass","player":0,"player":1}"#)]),
        &["taken"],
        duplicate("player"),
    );
    assert_action_error(
        &action_document(&[("+action", PASS)]),
        &[],
        duplicate("action"),
    );
    assert_action_error(
        &action_document(&[("action", r#"{"kind":"pass","player":0,"player":1}"#)]),
        &["action"],
        duplicate("player"),
    );
}

#[test]
fn the_first_error_of_an_object_wins_in_the_order_of_adr_0055() {
    // A duplicate, an unknown field, a missing field and two values of the wrong type: the
    // duplicate first, then the unknown field, then the missing field, then the values in
    // declared order (the viewer before the events).
    let bad = [
        ("+taken", "null"),
        ("extra", "1"),
        ("legal_actions", REMOVE),
        ("viewer", "7"),
        ("events", "{}"),
    ];
    assert_step_error(&step(&bad), &[], duplicate("taken"));
    assert_step_error(&step(&bad[1..]), &[], unknown_field("extra"));
    assert_step_error(&step(&bad[2..]), &[], missing("legal_actions"));
    assert_step_error(&step(&bad[3..]), &["viewer"], wrong_type(WireType::Object));
    assert_step_error(&step(&bad[4..]), &["events"], wrong_type(WireType::Array));
}

#[test]
fn every_shape_error_of_a_step_precedes_every_engine_check_of_it() {
    // Stage 1 reads the whole document (types, ranges, decimals, kinds); stage 2 then checks the
    // identifiers, the Player order and the Terminal Outcome. An invalid identifier in the events
    // does not hide a Turn Number of 0 in the state after them.
    assert_step_error(
        &step(&[
            (
                "events",
                &format!("[{}]", CARD_MOVED.replace("hand", "Hand")),
            ),
            ("state", &state(&[("turn_number", "0")])),
        ]),
        &["state", "turn_number"],
        WireErrorKind::OutOfRange,
    );
    // And an empty Player order does not hide a Concealed Card with a wrong type later on.
    assert_step_error(
        &with_state(&[
            ("players", "[]"),
            (
                "concealed",
                r#"[{"card":"3","owner":1,"card_type":"monster","state":[]}]"#,
            ),
        ]),
        &["state", "concealed", "0", "card"],
        wrong_type(WireType::Number),
    );
    // Within stage 1 the fields are read in declared order: the events, then the state, then the
    // Derived Reads, then the Legal Actions.
    assert_step_error(
        &step(&[
            ("legal_actions", r#"[{"kind":"pass","player":"0"}]"#),
            (
                "derived_reads",
                r#"[{"card":0,"field":"atk","value":"+1"}]"#,
            ),
        ]),
        &["derived_reads", "0", "value"],
        invalid_decimal("+1"),
    );
}

// ---- types: a boolean and a null are values now

#[test]
fn a_value_of_the_wrong_type_is_a_wire_error() {
    let wrong = |text: String, segments: &[&str], expected: WireType| {
        assert_step_error(&text, segments, wrong_type(expected));
    };
    wrong("[]".to_string(), &[], WireType::Object);
    wrong(step(&[("viewer", "0")]), &["viewer"], WireType::Object);
    wrong(step(&[("events", "{}")]), &["events"], WireType::Array);
    wrong(step(&[("state", "[]")]), &["state"], WireType::Object);
    wrong(
        with_state(&[("active_player", r#""0""#)]),
        &["state", "active_player"],
        WireType::Number,
    );
    wrong(
        with_state(&[("players", "[0,\"1\"]")]),
        &["state", "players", "1"],
        WireType::Number,
    );
    wrong(
        with_state(&[("zones", r#"[{"player":0,"zones":{}}]"#)]),
        &["state", "zones", "0", "zones"],
        WireType::Array,
    );
    // The path of an element of a list has its index.
    wrong(
        with_events(&[
            CARD_MOVED,
            &CARD_MOVED.replace("\"card\":0", "\"card\":\"0\""),
        ]),
        &["events", "1", "card"],
        WireType::Number,
    );
    // A boolean where a number, a string or an object is expected.
    wrong(
        with_state(&[("active_player", "true")]),
        &["state", "active_player"],
        WireType::Number,
    );
    wrong(
        with_state(&[("phase", "false")]),
        &["state", "phase"],
        WireType::String,
    );
    wrong(step(&[("viewer", "true")]), &["viewer"], WireType::Object);
    wrong(
        step(&[("format_version", "true")]),
        &["format_version"],
        WireType::Number,
    );
    // A null where a value that cannot be absent is expected.
    wrong(step(&[("viewer", "null")]), &["viewer"], WireType::Object);
    wrong(step(&[("events", "null")]), &["events"], WireType::Array);
    wrong(step(&[("state", "null")]), &["state"], WireType::Object);
    wrong(
        with_state(&[("active_player", "null")]),
        &["state", "active_player"],
        WireType::Number,
    );
    wrong(
        with_state(&[("players", "null")]),
        &["state", "players"],
        WireType::Array,
    );
    wrong(
        with_events(&[&CARD_MOVED.replace("\"hand\"", "null")]),
        &["events", "0", "from"],
        WireType::String,
    );
    wrong(
        step(&[("format_version", "null")]),
        &["format_version"],
        WireType::Number,
    );
    // Another type at a value that can be absent is the type it holds when present.
    wrong(step(&[("taken", "5")]), &["taken"], WireType::Object);
    wrong(step(&[("taken", "false")]), &["taken"], WireType::Object);
    wrong(
        with_state(&[("turn_number", r#""3""#)]),
        &["state", "turn_number"],
        WireType::Number,
    );
    wrong(
        with_state(&[("turn_number", "true")]),
        &["state", "turn_number"],
        WireType::Number,
    );
    wrong(
        with_state(&[("phase", "3")]),
        &["state", "phase"],
        WireType::String,
    );
    wrong(
        with_state(&[("outcome", "[]")]),
        &["state", "outcome"],
        WireType::Object,
    );
    wrong(
        with_state(&[("pending", "0")]),
        &["state", "pending"],
        WireType::Object,
    );
    wrong(
        with_state(&[(
            "stack",
            r#"[{"controller":0,"source":{"kind":"ability","card":"0","ability":0},"bound":[]}]"#,
        )]),
        &["state", "stack", "0", "source", "card"],
        WireType::Number,
    );
    wrong(
        with_state(&[(
            "stack",
            r#"[{"controller":0,"source":{"kind":"action","action":"attack"},"bound":[{"param":"target","zone":"field","card":true}]}]"#,
        )]),
        &["state", "stack", "0", "bound", "0", "card"],
        WireType::Number,
    );
    // The value of a field: a bool is a boolean, an int a string (not a number), a text a string.
    wrong(
        step(&[(
            "events",
            &format!("[{}]", state_changed(r#"{"kind":"bool","value":"true"}"#)),
        )]),
        &["events", "0", "value", "value"],
        WireType::Boolean,
    );
    wrong(
        step(&[(
            "events",
            &format!("[{}]", state_changed(r#"{"kind":"bool","value":1}"#)),
        )]),
        &["events", "0", "value", "value"],
        WireType::Boolean,
    );
    wrong(
        step(&[(
            "events",
            &format!("[{}]", state_changed(r#"{"kind":"bool","value":null}"#)),
        )]),
        &["events", "0", "value", "value"],
        WireType::Boolean,
    );
    wrong(
        step(&[(
            "events",
            &format!("[{}]", state_changed(r#"{"kind":"int","value":5}"#)),
        )]),
        &["events", "0", "value", "value"],
        WireType::String,
    );
    wrong(
        step(&[(
            "events",
            &format!("[{}]", state_changed(r#"{"kind":"text","value":true}"#)),
        )]),
        &["events", "0", "value", "value"],
        WireType::String,
    );
    wrong(
        step(&[(
            "derived_reads",
            r#"[{"card":0,"field":"atk","value":1500}]"#,
        )]),
        &["derived_reads", "0", "value"],
        WireType::String,
    );
    // The Observed Action document.
    let wrong_action = |text: String, segments: &[&str], expected: WireType| {
        assert_action_error(&text, segments, wrong_type(expected));
    };
    wrong_action("[]".to_string(), &[], WireType::Object);
    wrong_action("null".to_string(), &[], WireType::Object);
    wrong_action(
        action_document(&[("action", "[]")]),
        &["action"],
        WireType::Object,
    );
    wrong_action(
        action_document(&[("action", r#"{"kind":"pass","player":"0"}"#)]),
        &["action", "player"],
        WireType::Number,
    );
    wrong_action(
        action_document(&[("action", r#"{"kind":"pass","player":true}"#)]),
        &["action", "player"],
        WireType::Number,
    );
    wrong_action(
        action_document(&[("action", r#"{"kind":null,"player":0}"#)]),
        &["action", "kind"],
        WireType::String,
    );
    wrong_action(
        action_document(&[(
            "action",
            r#"{"kind":"declared","player":0,"action":"attack","arguments":[{"kind":"card","card":"1"}]}"#,
        )]),
        &["action", "arguments", "0", "card"],
        WireType::Number,
    );
}

#[test]
fn a_bool_or_a_null_where_a_number_is_expected_is_still_a_number_error_in_an_action() {
    // The Game Record's reader shares the tree: splitting the "boolean or null" node into two
    // changes none of its errors.
    for value in ["true", "false", "null"] {
        let text = format!(r#"{{"format_version":1,"action":{{"kind":"pass","player":{value}}}}}"#);
        assert_eq!(
            read_action(&text),
            Err(wire_error(
                &["action", "player"],
                wrong_type(WireType::Number)
            )),
            "{value}"
        );
    }
}

#[test]
fn a_zone_count_read_at_the_top_of_the_range_cannot_grow() {
    let zones = r#"[{"player":0,"zones":[{"kind":"unseen","zone":"deck","count":4294967295}]}]"#;
    let read = read_step(&with_state(&[("zones", zones)]));
    // The checked `u32` increment of `apply` fails with the existing error, state untouched.
    let mut full = read.state.clone();
    assert_eq!(
        full.apply(&ObservedEvent::UnseenCardCreated {
            owner: p(0),
            zone: ZoneId::new("deck"),
        }),
        Err(ObservedApplyError::EventDoesNotFit)
    );
    assert_eq!(full, read.state);
}

// ---- ranges and decimals

#[test]
fn an_observed_step_with_a_number_out_of_range_is_rejected() {
    let out_of_range = WireErrorKind::OutOfRange;
    // A zone count above u32::MAX, negative or not an integer.
    for number in ["4294967296", "-1", "1.5", "1e3", "18446744073709551616"] {
        let zones = format!(
            r#"[{{"player":0,"zones":[{{"kind":"seen","zone":"hand","cards":[]}},{{"kind":"unseen","zone":"deck","count":{number}}}]}}]"#
        );
        assert_step_error(
            &with_state(&[("zones", &zones)]),
            &["state", "zones", "0", "zones", "1", "count"],
            out_of_range.clone(),
        );
    }
    // The largest count is in range.
    let zones = r#"[{"player":0,"zones":[{"kind":"unseen","zone":"deck","count":4294967295}]}]"#;
    let read = read_step(&with_state(&[("zones", zones)]));
    assert_eq!(
        read.state.zone(p(0), &ZoneId::new("deck")),
        Some(&ObservedZone::unseen(ZoneId::new("deck"), u32::MAX))
    );
    // Turn Numbers are 1-based: 0 is out of range, in the state and in an event.
    assert_step_error(
        &with_state(&[("turn_number", "0")]),
        &["state", "turn_number"],
        out_of_range.clone(),
    );
    assert_step_error(
        &with_events(&[r#"{"kind":"turn_began","player":0,"turn":0}"#]),
        &["events", "0", "turn"],
        out_of_range.clone(),
    );
    assert_step_error(
        &with_state(&[("turn_number", "4294967296")]),
        &["state", "turn_number"],
        out_of_range.clone(),
    );
    assert_eq!(
        read_step(&with_state(&[("turn_number", "4294967295")]))
            .state
            .turn_number(),
        TurnNumber::new(u32::MAX)
    );
    // A handle, a player or an index above u32::MAX.
    assert_step_error(
        &with_events(&[&CARD_MOVED.replace("\"card\":0", "\"card\":4294967296")]),
        &["events", "0", "card"],
        out_of_range.clone(),
    );
    assert_step_error(
        &with_state(&[("players", "[0,-1]")]),
        &["state", "players", "1"],
        out_of_range.clone(),
    );
    // A signed 64-bit decimal beyond i64, either way, in a field value and in a Derived Read.
    for text in [
        "9223372036854775808",
        "-9223372036854775809",
        "99999999999999999999",
    ] {
        assert_step_error(
            &with_events(&[&state_changed(&format!(
                r#"{{"kind":"int","value":"{text}"}}"#
            ))]),
            &["events", "0", "value", "value"],
            out_of_range.clone(),
        );
        assert_step_error(
            &step(&[(
                "derived_reads",
                &format!(r#"[{{"card":0,"field":"atk","value":"{text}"}}]"#),
            )]),
            &["derived_reads", "0", "value"],
            out_of_range.clone(),
        );
    }
    // The extremes of i64 are in range.
    for (text, value) in [
        ("9223372036854775807", i64::MAX),
        ("-9223372036854775808", i64::MIN),
    ] {
        let document = with_events(&[&state_changed(&format!(
            r#"{{"kind":"int","value":"{text}"}}"#
        ))]);
        assert_eq!(
            only_event(&document),
            life_points_changed(FieldValue::Int(value))
        );
        let reads = step(&[(
            "derived_reads",
            &format!(r#"[{{"card":0,"field":"atk","value":"{text}"}}]"#),
        )]);
        assert_eq!(
            read_step(&reads).derived_reads,
            vec![(
                ObservedCard(0),
                tcg_engine::ruleset_definition::FieldName::new("atk"),
                value
            )]
        );
    }
    // The Observed Action document.
    for number in ["4294967296", "-1", "1.5"] {
        assert_action_error(
            &action_document(&[("action", &format!(r#"{{"kind":"pass","player":{number}}}"#))]),
            &["action", "player"],
            out_of_range.clone(),
        );
    }
    assert_action_error(
        &action_document(&[(
            "action",
            r#"{"kind":"activate","player":0,"card":1,"ability":4294967296}"#,
        )]),
        &["action", "ability"],
        out_of_range,
    );
}

#[test]
fn an_observed_step_with_an_invalid_decimal_is_rejected() {
    for text in [
        "-0", "+1", "01", "-01", "1e3", "", "-", "--1", "1.5", " 1", "1 ", "0x10", "٣", "1_000",
        "NaN",
    ] {
        assert_step_error(
            &with_events(&[&state_changed(&format!(
                r#"{{"kind":"int","value":"{text}"}}"#
            ))]),
            &["events", "0", "value", "value"],
            invalid_decimal(text),
        );
        assert_step_error(
            &step(&[(
                "derived_reads",
                &format!(r#"[{{"card":0,"field":"atk","value":"{text}"}}]"#),
            )]),
            &["derived_reads", "0", "value"],
            invalid_decimal(text),
        );
    }
    // `0` and `-1` are decimals.
    for (text, value) in [
        ("0", 0),
        ("-1", -1),
        ("7", 7),
        ("-9223372036854775808", i64::MIN),
    ] {
        let document = with_events(&[&state_changed(&format!(
            r#"{{"kind":"int","value":"{text}"}}"#
        ))]);
        assert_eq!(
            only_event(&document),
            life_points_changed(FieldValue::Int(value))
        );
    }
}

// ---- kinds

#[test]
fn an_observed_step_with_an_unknown_kind_is_rejected() {
    // An enum: the tag of an object, or a snake_case string for one without fields.
    assert_step_error(
        &step(&[("viewer", r#"{"kind":"spectator"}"#)]),
        &["viewer", "kind"],
        unknown_kind("spectator"),
    );
    assert_step_error(
        &with_events(&[r#"{"kind":"card_vanished","card":0}"#]),
        &["events", "0", "kind"],
        unknown_kind("card_vanished"),
    );
    // The kind is the snake_case of the variant, nothing else.
    for spelling in ["CardMoved", "card-moved", "CARD_MOVED"] {
        assert_step_error(
            &with_events(&[&CARD_MOVED.replace("card_moved", spelling)]),
            &["events", "0", "kind"],
            unknown_kind(spelling),
        );
    }
    assert_step_error(
        &step(&[("taken", r#"{"kind":"declare","player":0}"#)]),
        &["taken", "kind"],
        unknown_kind("declare"),
    );
    assert_step_error(
        &with_events(&[&state_changed(r#"{"kind":"float","value":"1"}"#)]),
        &["events", "0", "value", "kind"],
        unknown_kind("float"),
    );
    assert_step_error(
        &with_state(&[(
            "zones",
            r#"[{"player":0,"zones":[{"kind":"half_seen","zone":"hand"}]}]"#,
        )]),
        &["state", "zones", "0", "zones", "0", "kind"],
        unknown_kind("half_seen"),
    );
    assert_step_error(
        &with_state(&[(
            "stack",
            r#"[{"controller":0,"source":{"kind":"spell","action":"x"},"bound":[]}]"#,
        )]),
        &["state", "stack", "0", "source", "kind"],
        unknown_kind("spell"),
    );
    // A Face and a DecisionKind are snake_case strings.
    for face in ["sideways", "Up", "UP", ""] {
        let card = VISIBLE_CARD.replace("\"up\"", &format!("\"{face}\""));
        assert_step_error(
            &with_state(&[("cards", &format!("[{card}]"))]),
            &["state", "cards", "0", "face"],
            unknown_kind(face),
        );
    }
    assert_step_error(
        &with_events(&[r#"{"kind":"card_turned","card":0,"face":"sideways"}"#]),
        &["events", "0", "face"],
        unknown_kind("sideways"),
    );
    assert_step_error(
        &with_state(&[("pending", r#"{"decider":0,"decision":"maybe"}"#)]),
        &["state", "pending", "decision"],
        unknown_kind("maybe"),
    );
    assert_step_error(
        &with_events(&[r#"{"kind":"decision_pending","decider":0,"decision":"Card"}"#]),
        &["events", "0", "decision"],
        unknown_kind("Card"),
    );
    // A Face given as an object is a wrong type, not a kind.
    let card = VISIBLE_CARD.replace("\"up\"", r#"{"kind":"up"}"#);
    assert_step_error(
        &with_state(&[("cards", &format!("[{card}]"))]),
        &["state", "cards", "0", "face"],
        wrong_type(WireType::String),
    );
    // A hidden card is a Taken Argument and a Taken Answer, never an Observed Argument.
    assert_step_error(
        &with_legal_actions(&[
            r#"{"kind":"declared","player":0,"action":"attack","arguments":[{"kind":"hidden_card"}]}"#,
        ]),
        &["legal_actions", "0", "arguments", "0", "kind"],
        unknown_kind("hidden_card"),
    );
    assert_step_error(
        &step(&[(
            "taken",
            r#"{"kind":"declared","player":0,"action":"attack","arguments":[{"kind":"face_down"}]}"#,
        )]),
        &["taken", "arguments", "0", "kind"],
        unknown_kind("face_down"),
    );
    assert_step_error(
        &with_events(&[
            r#"{"kind":"decision_answered","player":0,"answer":{"kind":"index","index":1}}"#,
        ]),
        &["events", "0", "answer", "kind"],
        unknown_kind("index"),
    );
    // The Observed Action document.
    assert_action_error(
        &action_document(&[("action", r#"{"kind":"resign","player":0}"#)]),
        &["action", "kind"],
        unknown_kind("resign"),
    );
    assert_action_error(
        &action_document(&[(
            "action",
            r#"{"kind":"answer","player":0,"answer":{"kind":"text","text":"x"}}"#,
        )]),
        &["action", "answer", "kind"],
        unknown_kind("text"),
    );
    // `hidden_card` is an Answer an Observed Action can carry (translate_action refuses it).
    assert_eq!(
        read_action_document(&action_document(&[(
            "action",
            r#"{"kind":"answer","player":0,"answer":{"kind":"hidden_card"}}"#,
        )])),
        ObservedAction::Answer {
            player: p(0),
            answer: ObservedAnswer::Card(TakenArgument::HiddenCard),
        }
    );
}

// ---- identifiers, stage 2

#[test]
fn an_observed_step_with_an_invalid_identifier_is_rejected() {
    let cases: Vec<(String, Vec<&str>, &str)> = vec![
        (
            with_state(&[("phase", r#""Main""#)]),
            vec!["state", "phase"],
            "Main",
        ),
        (
            with_state(&[(
                "zones",
                r#"[{"player":0,"zones":[{"kind":"unseen","zone":"Hand","count":1}]}]"#,
            )]),
            vec!["state", "zones", "0", "zones", "0", "zone"],
            "Hand",
        ),
        (
            with_state(&[(
                "zones",
                r#"[{"player":0,"zones":[{"kind":"seen","zone":"2nd","cards":[]}]}]"#,
            )]),
            vec!["state", "zones", "0", "zones", "0", "zone"],
            "2nd",
        ),
        (
            with_state(&[(
                "cards",
                &format!("[{}]", VISIBLE_CARD.replace("ember_wisp", "Ember Wisp")),
            )]),
            vec!["state", "cards", "0", "definition"],
            "Ember Wisp",
        ),
        (
            with_state(&[(
                "cards",
                &format!(
                    "[{}]",
                    VISIBLE_CARD.replace(
                        r#""state":[]"#,
                        r#""state":[{"state":"counters!","value":{"kind":"bool","value":true}}]"#
                    )
                ),
            )]),
            vec!["state", "cards", "0", "state", "0", "state"],
            "counters!",
        ),
        (
            with_state(&[(
                "concealed",
                r#"[{"card":3,"owner":1,"card_type":"true","state":[]}]"#,
            )]),
            vec!["state", "concealed", "0", "card_type"],
            "true",
        ),
        (
            with_state(&[(
                "player_state",
                r#"[{"player":0,"states":[{"state":"null","value":{"kind":"bool","value":true}}]}]"#,
            )]),
            vec!["state", "player_state", "0", "states", "0", "state"],
            "null",
        ),
        (
            with_state(&[(
                "stack",
                r#"[{"controller":0,"source":{"kind":"action","action":"é"},"bound":[]}]"#,
            )]),
            vec!["state", "stack", "0", "source", "action"],
            "é",
        ),
        (
            with_state(&[(
                "stack",
                r#"[{"controller":0,"source":{"kind":"action","action":"attack"},"bound":[{"param":"Target","zone":"field","card":null}]}]"#,
            )]),
            vec!["state", "stack", "0", "bound", "0", "param"],
            "Target",
        ),
        (
            with_state(&[(
                "outcome",
                r#"{"losses":[{"player":1,"reason":"life points"}]}"#,
            )]),
            vec!["state", "outcome", "losses", "0", "reason"],
            "life points",
        ),
        (
            with_events(&[&CARD_MOVED.replace("\"hand\"", "\"\"")]),
            vec!["events", "0", "from"],
            "",
        ),
        (
            with_events(&[r#"{"kind":"phase_began","phase":"main phase"}"#]),
            vec!["events", "0", "phase"],
            "main phase",
        ),
        (
            with_events(&[
                r#"{"kind":"concealed_card_turned_face_up","card":0,"definition":"false"}"#,
            ]),
            vec!["events", "0", "definition"],
            "false",
        ),
        (
            step(&[(
                "taken",
                r#"{"kind":"declared","player":0,"action":"End-Turn","arguments":[]}"#,
            )]),
            vec!["taken", "action"],
            "End-Turn",
        ),
        (
            step(&[("derived_reads", r#"[{"card":0,"field":"ATK","value":"1"}]"#)]),
            vec!["derived_reads", "0", "field"],
            "ATK",
        ),
        (
            with_legal_actions(&[
                r#"{"kind":"declared","player":0,"action":"9lives","arguments":[]}"#,
            ]),
            vec!["legal_actions", "0", "action"],
            "9lives",
        ),
    ];
    for (text, segments, id) in cases {
        assert_step_error(&text, &segments, invalid_identifier(id));
    }
    // The Observed Action document.
    assert_action_error(
        &action_document(&[(
            "action",
            r#"{"kind":"declared","player":0,"action":"Attack","arguments":[]}"#,
        )]),
        &["action", "action"],
        invalid_identifier("Attack"),
    );
}

#[test]
fn identifiers_are_checked_in_the_declared_order_of_the_document() {
    // The events, then the state, then the Derived Reads, then the Legal Actions.
    let bad_event = format!("[{}]", CARD_MOVED.replace("hand", "Hand"));
    let bad_state = state(&[("phase", r#""Phase""#)]);
    let bad_read = r#"[{"card":0,"field":"ATK","value":"1"}]"#;
    let bad_legal = r#"[{"kind":"declared","player":0,"action":"Act","arguments":[]}]"#;
    let all = [
        ("events", bad_event.as_str()),
        ("state", bad_state.as_str()),
        ("derived_reads", bad_read),
        ("legal_actions", bad_legal),
    ];
    assert_step_error(
        &step(&all),
        &["events", "0", "from"],
        invalid_identifier("Hand"),
    );
    assert_step_error(
        &step(&all[1..]),
        &["state", "phase"],
        invalid_identifier("Phase"),
    );
    assert_step_error(
        &step(&all[2..]),
        &["derived_reads", "0", "field"],
        invalid_identifier("ATK"),
    );
    assert_step_error(
        &step(&all[3..]),
        &["legal_actions", "0", "action"],
        invalid_identifier("Act"),
    );
    // Within the state, in the order the fields are declared.
    let zones = r#"[{"player":0,"zones":[{"kind":"unseen","zone":"Hand","count":1}]}]"#;
    assert_step_error(
        &with_state(&[("zones", zones), ("phase", r#""Phase""#)]),
        &["state", "phase"],
        invalid_identifier("Phase"),
    );
}

#[test]
fn an_observed_step_with_an_invalid_player_order_is_rejected() {
    assert_step_error(
        &with_state(&[("players", "[]")]),
        &["state", "players"],
        WireErrorKind::InvalidPlayerOrder {
            error: PlayerOrderError::Empty,
        },
    );
    assert_step_error(
        &with_state(&[("players", "[0,1,0]")]),
        &["state", "players"],
        WireErrorKind::InvalidPlayerOrder {
            error: PlayerOrderError::DuplicatePlayer {
                player: PlayerId(0),
            },
        },
    );
    // The Player order is checked after the identifiers of the events, which come first in the
    // document, and before the identifiers of the rest of the state.
    assert_step_error(
        &step(&[
            (
                "events",
                &format!("[{}]", CARD_MOVED.replace("hand", "Hand")),
            ),
            ("state", &state(&[("players", "[]")])),
        ]),
        &["events", "0", "from"],
        invalid_identifier("Hand"),
    );
    assert_step_error(
        &with_state(&[("players", "[]"), ("phase", r#""Phase""#)]),
        &["state", "players"],
        WireErrorKind::InvalidPlayerOrder {
            error: PlayerOrderError::Empty,
        },
    );
}

#[test]
fn an_observed_step_with_an_invalid_terminal_outcome_is_rejected() {
    let invalid = |error| WireErrorKind::InvalidTerminalOutcome { error };
    // The outcome is rebuilt from the Player order and the losses, as the engine builds one.
    assert_step_error(
        &with_state(&[("outcome", r#"{"losses":[]}"#)]),
        &["state", "outcome"],
        invalid(ApplyError::NoLoser),
    );
    assert_step_error(
        &with_state(&[(
            "outcome",
            r#"{"losses":[{"player":5,"reason":"deck_out"}]}"#,
        )]),
        &["state", "outcome"],
        invalid(ApplyError::UnknownPlayer {
            player: PlayerId(5),
        }),
    );
    assert_step_error(
        &with_state(&[(
            "outcome",
            r#"{"losses":[{"player":1,"reason":"deck_out"},{"player":0,"reason":"deck_out"}]}"#,
        )]),
        &["state", "outcome"],
        invalid(ApplyError::LosersOutOfSeatOrder {
            player: PlayerId(0),
        }),
    );
    assert_step_error(
        &with_state(&[(
            "outcome",
            r#"{"losses":[{"player":1,"reason":"deck_out"},{"player":1,"reason":"deck_out"}]}"#,
        )]),
        &["state", "outcome"],
        invalid(ApplyError::LosersOutOfSeatOrder {
            player: PlayerId(1),
        }),
    );
    // A drawn game is a valid outcome: every Player lost.
    let drawn = read_step(&with_state(&[(
        "outcome",
        r#"{"losses":[{"player":0,"reason":"deck_out"},{"player":1,"reason":"deck_out"}]}"#,
    )]));
    let losses = vec![
        Loss {
            player: p(0),
            reason: LossReason::WinCondition(WinConditionId::new("deck_out")),
        },
        Loss {
            player: p(1),
            reason: LossReason::WinCondition(WinConditionId::new("deck_out")),
        },
    ];
    let order = PlayerOrder::new(vec![p(0), p(1)]).expect("a Player Order");
    assert_eq!(
        drawn.state.outcome(),
        Some(&TerminalOutcome::of(&order, &losses).expect("a Terminal Outcome"))
    );
    assert!(drawn.state.outcome().expect("an outcome").is_drawn_game());
    // The outcome is checked after the Player order and after the phase.
    assert_step_error(
        &with_state(&[("outcome", r#"{"losses":[]}"#), ("phase", r#""Phase""#)]),
        &["state", "phase"],
        invalid_identifier("Phase"),
    );
    assert_step_error(
        &with_state(&[("outcome", r#"{"losses":[]}"#), ("players", "[]")]),
        &["state", "players"],
        WireErrorKind::InvalidPlayerOrder {
            error: PlayerOrderError::Empty,
        },
    );
}

#[test]
fn the_reader_checks_shape_and_grammar_only_never_consistency() {
    // A Viewer that is not a Player of the Game, a card the zones do not hold, handles that
    // repeat, a pending decision with a Stack, a GameEnded Event with no loss and a phase before
    // any Turn: whether they fit is the Observer's and `translate_action`'s, not the reader's.
    let text = step(&[
        ("viewer", r#"{"kind":"player","player":9}"#),
        (
            "events",
            r#"[{"kind":"game_ended","losses":[]},{"kind":"card_moved","card":4,"player":9,"from":"a","to":"b"}]"#,
        ),
        (
            "state",
            &state(&[
                ("phase", r#""main""#),
                ("pending", r#"{"decider":9,"decision":"card"}"#),
                (
                    "stack",
                    r#"[{"controller":9,"source":{"kind":"ability","card":null,"ability":0},"bound":[]}]"#,
                ),
                ("cards", &format!("[{VISIBLE_CARD},{VISIBLE_CARD}]")),
            ]),
        ),
    ]);
    let read = read_step(&text);
    assert_eq!(read.viewer, Viewer::Player(p(9)));
    assert_eq!(read.state.viewer(), Viewer::Player(p(9)));
    assert_eq!(
        read.events,
        vec![
            ObservedEvent::GameEnded { losses: Vec::new() },
            ObservedEvent::CardMoved {
                card: ObservedCard(4),
                player: p(9),
                from: ZoneId::new("a"),
                to: ZoneId::new("b"),
            },
        ]
    );
    assert_eq!(read.state.phase(), Some(&PhaseId::new("main")));
    assert_eq!(
        read.state.pending_decision(),
        Some(&ObservedPendingDecision {
            decider: p(9),
            kind: DecisionKind::Card,
        })
    );
    assert_eq!(
        read.state.stack(),
        [ObservedStackItem {
            controller: p(9),
            source: ObservedStackSource::Ability {
                card: None,
                ability: 0,
            },
            bound: Vec::<ObservedBoundCard>::new(),
        }]
    );
    let visible = VisibleCard::new(
        ObservedCard(0),
        p(0),
        CardId::new("ember_wisp"),
        Vec::new(),
        Face::Up,
    );
    assert_eq!(read.state.cards(), [visible.clone(), visible].as_slice());
    // Likewise a card handle in an Observed Action the Observer never gave.
    assert_eq!(
        read_action_document(&action_document(&[(
            "action",
            r#"{"kind":"activate","player":9,"card":4000000000,"ability":7}"#,
        )])),
        ObservedAction::Activate {
            player: p(9),
            card: ObservedCard(4_000_000_000),
            ability: 7,
        }
    );
}

// ---- ticket [78] (#197): conceding and the redraw

#[test]
fn a_loss_reason_and_a_redraw_of_the_wrong_shape_are_rejected() {
    // A reason is the id of a win condition, as a string, or an object for a concession.
    let outcome = |reason: &str| {
        with_state(&[(
            "outcome",
            &format!(r#"{{"losses":[{{"player":1,"reason":{reason}}}]}}"#),
        )])
    };
    let ended = |reason: &str| {
        with_events(&[&format!(
            r#"{{"kind":"game_ended","losses":[{{"player":1,"reason":{reason}}}]}}"#
        )])
    };
    for (reason, below, kind) in [
        ("5", None, wrong_type(WireType::String)),
        (
            r#"{"kind":"surrendered"}"#,
            Some("kind"),
            unknown_kind("surrendered"),
        ),
        (r#"{"kind":"conceded","by":1}"#, None, unknown_field("by")),
        ("{}", None, missing("kind")),
    ] {
        for (text, mut segments) in [
            (
                outcome(reason),
                vec!["state", "outcome", "losses", "0", "reason"],
            ),
            (ended(reason), vec!["events", "0", "losses", "0", "reason"]),
        ] {
            segments.extend(below);
            assert_step_error(&text, &segments, kind.clone());
        }
    }
    // The string `conceded` is the id of a win condition, not a concession.
    let losses_of = |reason: &str| match only_event(&ended(reason)) {
        ObservedEvent::GameEnded { losses } => losses,
        other => panic!("expected the end of the Game, got {other:?}"),
    };
    assert_eq!(
        losses_of(r#""conceded""#),
        [Loss {
            player: p(1),
            reason: LossReason::WinCondition(WinConditionId::new("conceded")),
        }]
    );
    assert_eq!(
        losses_of(r#"{"kind":"conceded"}"#),
        [Loss {
            player: p(1),
            reason: LossReason::Conceded,
        }]
    );

    assert_step_error(
        &with_events(&[
            r#"{"kind":"decision_answered","player":0,"answer":{"kind":"redraw","redraw":1}}"#,
        ]),
        &["events", "0", "answer", "redraw"],
        wrong_type(WireType::Boolean),
    );
    assert_step_error(
        &with_events(&[r#"{"kind":"decision_answered","player":0,"answer":{"kind":"redraw"}}"#]),
        &["events", "0", "answer"],
        missing("redraw"),
    );
    assert_action_error(
        &action_document(&[("action", r#"{"kind":"concede"}"#)]),
        &["action"],
        missing("player"),
    );
    assert_eq!(
        read_action_document(&action_document(&[(
            "action",
            r#"{"kind":"concede","player":0}"#,
        )])),
        ObservedAction::Concede { player: p(0) }
    );
}

// ---- the text

#[test]
fn malformed_json_is_a_wire_error() {
    let malformed = |line, column| WireErrorKind::MalformedJson { line, column };
    assert_step_error("", &[], malformed(1, 0));
    assert_step_error("{", &[], malformed(1, 1));
    assert_step_error("not json", &[], malformed(1, 2));
    assert_action_error("", &[], malformed(1, 0));
    assert_action_error("{", &[], malformed(1, 1));
    assert_action_error("not json", &[], malformed(1, 2));
    // A valid document followed by anything else is not one document.
    let text = action_document(&[]);
    assert_action_error(
        &format!("{text} x"),
        &[],
        malformed(1, u64::try_from(text.len() + 2).expect("a small number")),
    );
    // A number beyond the range of an f64 is not valid JSON for the reader: MalformedJson at the
    // root, not an out-of-range field.
    let error = error_of(&with_state(&[("turn_number", "1e400")]));
    assert_eq!(error.path, DefinitionPath::root());
    assert!(matches!(error.kind, WireErrorKind::MalformedJson { .. }));
    // A document that is JSON but no object.
    assert_step_error("true", &[], wrong_type(WireType::Object));
    assert_step_error("null", &[], wrong_type(WireType::Object));
    assert_step_error("3", &[], wrong_type(WireType::Object));
    assert_step_error("\"text\"", &[], wrong_type(WireType::Object));
}

#[test]
fn every_prefix_of_an_observed_document_is_rejected_without_panic() {
    let documents = [
        with_events(&[CARD_MOVED, &state_changed(r#"{"kind":"int","value":"-5"}"#)]),
        step(&[(
            "state",
            &state(&[("phase", r#""main""#), ("turn_number", "2")]),
        )]),
    ];
    let [events, state] = &documents;
    assert_eq!(
        read_step(events).events,
        vec![card_moved_event(), life_points_changed(FieldValue::Int(-5))]
    );
    let read = read_step(state);
    assert_eq!(read.state.turn_number(), TurnNumber::new(2));
    assert_eq!(read.state.phase(), Some(&PhaseId::new("main")));
    for document in documents {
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
    let document = action_document(&[]);
    for length in 0..document.len() {
        let prefix = document.get(..length).expect("the document is ASCII");
        assert!(matches!(
            action_error_of(prefix).kind,
            WireErrorKind::MalformedJson { .. }
        ));
    }
}

#[test]
fn a_deeply_nested_document_is_malformed_json_and_not_a_panic() {
    let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
    for error in [error_of(&deep), action_error_of(&deep)] {
        assert_eq!(error.path, DefinitionPath::root());
        assert!(matches!(error.kind, WireErrorKind::MalformedJson { .. }));
    }
    let deep_field = step(&[("events", &deep)]);
    assert!(matches!(
        error_of(&deep_field).kind,
        WireErrorKind::MalformedJson { .. }
    ));
}

// ---- the declared order, field by field

/// How a value can be wrong: the document member that replaces the valid one, where the error is
/// (the path below the field) and what it is.
struct Wrong {
    json: String,
    below: Vec<&'static str>,
    kind: WireErrorKind,
}

fn wrong(json: &str, below: &[&'static str], kind: WireErrorKind) -> Wrong {
    Wrong {
        json: json.to_string(),
        below: below.to_vec(),
        kind,
    }
}

/// One field of an object under test, in declared order: a valid value, a stage 1 way to be wrong
/// (`shape`) and, for a field that holds an identifier, the Player order or a Terminal Outcome,
/// a stage 2 one (`engine`).
struct Field {
    name: &'static str,
    valid: String,
    shape: Wrong,
    engine: Option<Wrong>,
}

fn field(name: &'static str, valid: &str, shape: Wrong, engine: Option<Wrong>) -> Field {
    Field {
        name,
        valid: valid.to_string(),
        shape,
        engine,
    }
}

const INT_VALUE: &str = r#"{"kind":"int","value":"1"}"#;
const BAD_ENTRY: &str = r#"[{"state":"Bad","value":{"kind":"int","value":"1"}}]"#;
const BAD_ITEM: &str = r#"{"controller":0,"source":{"kind":"action","action":"Bad"},"bound":[]}"#;
const ACTION_ITEM: &str = r#"{"controller":0,"source":{"kind":"action","action":"x"},"bound":[]}"#;

fn not_an(expected: WireType) -> Wrong {
    wrong("5", &[], wrong_type(expected))
}

fn number(name: &'static str) -> Field {
    field(
        name,
        "0",
        wrong(r#""x""#, &[], wrong_type(WireType::Number)),
        None,
    )
}

/// A card that may be absent: `null` is valid.
fn maybe_card(name: &'static str) -> Field {
    field(
        name,
        "null",
        wrong(r#""x""#, &[], wrong_type(WireType::Number)),
        None,
    )
}

fn identifier(name: &'static str) -> Field {
    field(
        name,
        r#""some_id""#,
        not_an(WireType::String),
        Some(wrong(r#""Bad""#, &[], invalid_identifier("Bad"))),
    )
}

/// A list of `{ state, value }` entries.
fn entries(name: &'static str) -> Field {
    field(
        name,
        "[]",
        not_an(WireType::Array),
        Some(wrong(BAD_ENTRY, &["0", "state"], invalid_identifier("Bad"))),
    )
}

fn value(name: &'static str) -> Field {
    field(name, INT_VALUE, not_an(WireType::Object), None)
}

fn decimal(name: &'static str) -> Field {
    field(
        name,
        r#""1""#,
        wrong(r#""+1""#, &[], invalid_decimal("+1")),
        None,
    )
}

fn face(name: &'static str) -> Field {
    field(
        name,
        r#""up""#,
        wrong(r#""sideways""#, &[], unknown_kind("sideways")),
        None,
    )
}

fn decision(name: &'static str) -> Field {
    field(
        name,
        r#""option""#,
        wrong(r#""zzz""#, &[], unknown_kind("zzz")),
        None,
    )
}

fn turn(name: &'static str) -> Field {
    field(name, "1", wrong("0", &[], WireErrorKind::OutOfRange), None)
}

/// A list with no error of its own below its elements' shape: cards, arguments.
fn list(name: &'static str) -> Field {
    field(name, "[]", not_an(WireType::Array), None)
}

fn answer(name: &'static str) -> Field {
    field(
        name,
        r#"{"kind":"hidden_card"}"#,
        not_an(WireType::Object),
        None,
    )
}

fn losses(name: &'static str) -> Field {
    field(
        name,
        "[]",
        not_an(WireType::Array),
        Some(wrong(
            r#"[{"player":0,"reason":"Bad"}]"#,
            &["0", "reason"],
            invalid_identifier("Bad"),
        )),
    )
}

fn item(name: &'static str) -> Field {
    field(
        name,
        ACTION_ITEM,
        not_an(WireType::Object),
        Some(wrong(
            BAD_ITEM,
            &["source", "action"],
            invalid_identifier("Bad"),
        )),
    )
}

/// The object of `fields` in declared order, tagged by `tag` when there is one, with `overrides`.
fn object_of(tag: Option<&str>, fields: &[Field], overrides: &[(&str, &str)]) -> String {
    let tag = tag.map(|tag| format!("\"{tag}\""));
    let mut defaults: Vec<(&str, &str)> = Vec::new();
    if let Some(tag) = &tag {
        defaults.push(("kind", tag));
    }
    for field in fields {
        defaults.push((field.name, &field.valid));
    }
    object(&defaults, overrides)
}

/// A document built from overrides of the members of the object under test.
type DocumentOf<'a> = dyn Fn(&[(&str, &str)]) -> String + 'a;

/// Checks that the first error of an object is the earlier field's, for fields of `fields`
/// (declared order) that fail together, in each stage:
/// - every field alone gives its own error (so the table is right);
/// - each adjacent pair of stage 1 errors reports the earlier field;
/// - each adjacent pair of stage 2 errors (among the fields that have one) reports the earlier;
/// - a stage 1 error of any field comes before a stage 2 error of any other, wherever they are.
///
/// `document` builds a document from overrides of the object's members; `at` is the path of the
/// object in it and `error` the reader.
fn check_declared_order(
    shape: &str,
    at: &[&str],
    fields: &[Field],
    document: &DocumentOf<'_>,
    error: fn(&str) -> WireError,
) {
    let expect = |text: &str, field: &Field, wrong: &Wrong, context: &str| {
        let mut segments = at.to_vec();
        segments.push(field.name);
        segments.extend(wrong.below.iter().copied());
        assert_eq!(
            error(text),
            wire_error(&segments, wrong.kind.clone()),
            "{shape}: {context}\n{text}"
        );
    };
    for field in fields {
        let text = document(&[(field.name, &field.shape.json)]);
        expect(&text, field, &field.shape, "stage 1, alone");
        if let Some(engine) = &field.engine {
            let text = document(&[(field.name, &engine.json)]);
            expect(&text, field, engine, "stage 2, alone");
        }
    }
    for pair in fields.windows(2) {
        let [earlier, later] = pair else { continue };
        let text = document(&[
            (earlier.name, &earlier.shape.json),
            (later.name, &later.shape.json),
        ]);
        let context = format!("stage 1, {} before {}", earlier.name, later.name);
        expect(&text, earlier, &earlier.shape, &context);
    }
    let with_engine: Vec<(&Field, &Wrong)> = fields
        .iter()
        .filter_map(|field| field.engine.as_ref().map(|engine| (field, engine)))
        .collect();
    for pair in with_engine.windows(2) {
        let [(earlier, earlier_wrong), (later, later_wrong)] = pair else {
            continue;
        };
        let text = document(&[
            (earlier.name, &earlier_wrong.json),
            (later.name, &later_wrong.json),
        ]);
        let context = format!("stage 2, {} before {}", earlier.name, later.name);
        expect(&text, earlier, earlier_wrong, &context);
    }
    for (with_stage_two, engine) in &with_engine {
        for other in fields {
            if other.name == with_stage_two.name {
                continue;
            }
            let text = document(&[
                (with_stage_two.name, &engine.json),
                (other.name, &other.shape.json),
            ]);
            let context = format!(
                "stage 1 of {} before stage 2 of {}",
                other.name, with_stage_two.name
            );
            expect(&text, other, &other.shape, &context);
        }
    }
}

fn empty_player_order() -> WireErrorKind {
    WireErrorKind::InvalidPlayerOrder {
        error: PlayerOrderError::Empty,
    }
}

fn root_fields() -> Vec<Field> {
    vec![
        field("viewer", VIEWER, not_an(WireType::Object), None),
        field(
            "events",
            "[]",
            wrong(r#"[{"kind":"zzz"}]"#, &["0", "kind"], unknown_kind("zzz")),
            Some(wrong(
                r#"[{"kind":"phase_began","phase":"Bad"}]"#,
                &["0", "phase"],
                invalid_identifier("Bad"),
            )),
        ),
        field(
            "taken",
            "null",
            wrong(r#"{"kind":"zzz"}"#, &["kind"], unknown_kind("zzz")),
            Some(wrong(
                r#"{"kind":"declared","player":0,"action":"Bad","arguments":[]}"#,
                &["action"],
                invalid_identifier("Bad"),
            )),
        ),
        field(
            "state",
            &state(&[]),
            not_an(WireType::Object),
            Some(wrong(
                &state(&[("players", "[]")]),
                &["players"],
                empty_player_order(),
            )),
        ),
        field(
            "derived_reads",
            "[]",
            wrong(
                r#"[{"card":0,"field":"atk","value":"+1"}]"#,
                &["0", "value"],
                invalid_decimal("+1"),
            ),
            Some(wrong(
                r#"[{"card":0,"field":"Bad","value":"1"}]"#,
                &["0", "field"],
                invalid_identifier("Bad"),
            )),
        ),
        field(
            "legal_actions",
            "[]",
            wrong(r#"[{"kind":"zzz"}]"#, &["0", "kind"], unknown_kind("zzz")),
            Some(wrong(
                r#"[{"kind":"declared","player":0,"action":"Bad","arguments":[]}]"#,
                &["0", "action"],
                invalid_identifier("Bad"),
            )),
        ),
    ]
}

/// The fields of an Observed GameState, in declared order.
fn state_fields() -> Vec<Field> {
    vec![
        field(
            "players",
            "[0,1]",
            wrong(r#"["x"]"#, &["0"], wrong_type(WireType::Number)),
            Some(wrong("[]", &[], empty_player_order())),
        ),
        number("active_player"),
        field(
            "turn_number",
            "null",
            wrong("0", &[], WireErrorKind::OutOfRange),
            None,
        ),
        field(
            "phase",
            "null",
            not_an(WireType::String),
            Some(wrong(r#""Bad""#, &[], invalid_identifier("Bad"))),
        ),
        field(
            "outcome",
            "null",
            not_an(WireType::Object),
            Some(wrong(
                r#"{"losses":[]}"#,
                &[],
                WireErrorKind::InvalidTerminalOutcome {
                    error: ApplyError::NoLoser,
                },
            )),
        ),
        field("pending", "null", not_an(WireType::Object), None),
        field(
            "stack",
            "[]",
            not_an(WireType::Array),
            Some(wrong(
                &format!("[{BAD_ITEM}]"),
                &["0", "source", "action"],
                invalid_identifier("Bad"),
            )),
        ),
        field(
            "player_state",
            EMPTY_PLAYERS,
            not_an(WireType::Array),
            Some(wrong(
                &format!(r#"[{{"player":0,"states":{BAD_ENTRY}}}]"#),
                &["0", "states", "0", "state"],
                invalid_identifier("Bad"),
            )),
        ),
        field(
            "zones",
            EMPTY_ZONES,
            not_an(WireType::Array),
            Some(wrong(
                r#"[{"player":0,"zones":[{"kind":"seen","zone":"Bad","cards":[]}]}]"#,
                &["0", "zones", "0", "zone"],
                invalid_identifier("Bad"),
            )),
        ),
        field(
            "cards",
            "[]",
            not_an(WireType::Array),
            Some(wrong(
                r#"[{"card":0,"owner":0,"definition":"Bad","state":[],"face":"up"}]"#,
                &["0", "definition"],
                invalid_identifier("Bad"),
            )),
        ),
        field(
            "concealed",
            "[]",
            not_an(WireType::Array),
            Some(wrong(
                r#"[{"card":0,"owner":0,"card_type":"Bad","state":[]}]"#,
                &["0", "card_type"],
                invalid_identifier("Bad"),
            )),
        ),
    ]
}

#[test]
fn the_first_error_of_a_step_follows_the_declared_order_of_its_fields_and_of_its_state() {
    check_declared_order("step", &[], &root_fields(), &step, error_of);
    check_declared_order("state", &["state"], &state_fields(), &with_state, error_of);
}

/// The Observed Events, one shape each, with their fields in declared order.
fn event_shapes() -> Vec<(&'static str, Vec<Field>)> {
    let moved = || {
        vec![
            number("card"),
            number("player"),
            identifier("from"),
            identifier("to"),
        ]
    };
    let moved_and = |more: Vec<Field>| {
        let mut fields = moved();
        fields.extend(more);
        fields
    };
    vec![
        (
            "card_created",
            vec![
                number("card"),
                number("owner"),
                identifier("definition"),
                identifier("zone"),
                entries("state"),
            ],
        ),
        (
            "unseen_card_created",
            vec![number("owner"), identifier("zone")],
        ),
        ("card_moved", moved()),
        (
            "card_moved_into_sight",
            moved_and(vec![identifier("definition"), entries("state")]),
        ),
        ("card_moved_out_of_sight", moved()),
        (
            "unseen_card_moved",
            vec![number("player"), identifier("from"), identifier("to")],
        ),
        ("card_moved_face_down", moved()),
        (
            "card_moved_face_down_into_sight",
            moved_and(vec![identifier("definition"), entries("state")]),
        ),
        (
            "concealed_card_moved_into_sight",
            moved_and(vec![identifier("card_type"), entries("state")]),
        ),
        (
            "card_moved_face_down_concealed",
            moved_and(vec![identifier("card_type")]),
        ),
        ("card_turned", vec![number("card"), face("face")]),
        (
            "card_turned_concealed",
            vec![number("card"), identifier("card_type")],
        ),
        (
            "concealed_card_turned_face_up",
            vec![number("card"), identifier("definition")],
        ),
        (
            "concealed_card_moved_face_up",
            moved_and(vec![identifier("definition")]),
        ),
        (
            "zone_shuffled",
            vec![number("player"), identifier("zone"), list("order")],
        ),
        (
            "unseen_zone_shuffled",
            vec![number("player"), identifier("zone")],
        ),
        (
            "card_state_changed",
            vec![number("card"), identifier("state"), value("value")],
        ),
        (
            "player_state_changed",
            vec![number("player"), identifier("state"), value("value")],
        ),
        ("turn_began", vec![number("player"), turn("turn")]),
        ("phase_began", vec![identifier("phase")]),
        (
            "moment_reached",
            vec![number("player"), identifier("moment")],
        ),
        (
            "draw_from_empty_zone",
            vec![number("player"), identifier("zone")],
        ),
        ("game_ended", vec![losses("losses")]),
        (
            "decision_pending",
            vec![number("decider"), decision("decision")],
        ),
        (
            "decision_answered",
            vec![number("player"), answer("answer")],
        ),
        ("item_pushed", vec![item("item")]),
        ("item_resolved", vec![item("item")]),
        ("item_fizzled", vec![item("item")]),
    ]
}

#[test]
fn the_first_error_of_an_observed_event_follows_the_declared_order_of_its_fields() {
    let shapes = event_shapes();
    assert_eq!(shapes.len(), 28, "one shape per Observed Event");
    for (kind, fields) in &shapes {
        let document =
            |overrides: &[(&str, &str)]| with_events(&[&object_of(Some(kind), fields, overrides)]);
        // The valid shape reads, so every error below is the override's.
        assert_eq!(read_step(&document(&[])).events.len(), 1, "{kind}");
        check_declared_order(kind, &["events", "0"], fields, &document, error_of);
    }
}

/// An `item_pushed` event holding the Stack Item `item`.
fn item_event(item: &str) -> String {
    format!(r#"{{"kind":"item_pushed","item":{item}}}"#)
}

fn item_fields() -> Vec<Field> {
    vec![
        number("controller"),
        field(
            "source",
            r#"{"kind":"action","action":"x"}"#,
            not_an(WireType::Object),
            Some(wrong(
                r#"{"kind":"action","action":"Bad"}"#,
                &["action"],
                invalid_identifier("Bad"),
            )),
        ),
        field(
            "bound",
            "[]",
            not_an(WireType::Array),
            Some(wrong(
                r#"[{"param":"Bad","zone":"hand","card":null}]"#,
                &["0", "param"],
                invalid_identifier("Bad"),
            )),
        ),
    ]
}

#[test]
fn the_first_error_of_a_stack_item_and_of_what_it_holds_follows_the_declared_order() {
    let in_item = |overrides: &[(&str, &str)]| {
        with_events(&[&item_event(&object_of(None, &item_fields(), overrides))])
    };
    check_declared_order(
        "item",
        &["events", "0", "item"],
        &item_fields(),
        &in_item,
        error_of,
    );
    let bound = vec![identifier("param"), identifier("zone"), maybe_card("card")];
    let in_bound = |overrides: &[(&str, &str)]| {
        let one = object_of(None, &bound, overrides);
        let item = object_of(None, &item_fields(), &[("bound", &format!("[{one}]"))]);
        with_events(&[&item_event(&item)])
    };
    check_declared_order(
        "bound card",
        &["events", "0", "item", "bound", "0"],
        &bound,
        &in_bound,
        error_of,
    );
    let ability = vec![maybe_card("card"), number("ability")];
    let in_ability = |overrides: &[(&str, &str)]| {
        let source = object_of(Some("ability"), &ability, overrides);
        let item = object_of(None, &item_fields(), &[("source", &source)]);
        with_events(&[&item_event(&item)])
    };
    check_declared_order(
        "ability source",
        &["events", "0", "item", "source"],
        &ability,
        &in_ability,
        error_of,
    );
}

#[test]
fn the_first_error_of_a_derived_read_a_loss_and_a_pending_decision_follows_the_declared_order() {
    let read = vec![number("card"), identifier("field"), decimal("value")];
    let in_reads = |overrides: &[(&str, &str)]| {
        let one = object_of(None, &read, overrides);
        step(&[("derived_reads", &format!("[{one}]"))])
    };
    check_declared_order(
        "derived read",
        &["derived_reads", "0"],
        &read,
        &in_reads,
        error_of,
    );
    let loss = vec![number("player"), identifier("reason")];
    let in_losses = |overrides: &[(&str, &str)]| {
        let one = object_of(None, &loss, overrides);
        with_events(&[&format!(r#"{{"kind":"game_ended","losses":[{one}]}}"#)])
    };
    check_declared_order(
        "loss",
        &["events", "0", "losses", "0"],
        &loss,
        &in_losses,
        error_of,
    );
    let pending = vec![number("decider"), decision("decision")];
    let in_pending = |overrides: &[(&str, &str)]| {
        with_state(&[("pending", &object_of(None, &pending, overrides))])
    };
    check_declared_order(
        "pending decision",
        &["state", "pending"],
        &pending,
        &in_pending,
        error_of,
    );
}

#[test]
fn the_first_error_of_the_lists_of_a_state_follows_the_declared_order_of_their_elements() {
    let entry = vec![identifier("state"), value("value")];
    let in_entries = |overrides: &[(&str, &str)]| {
        let one = object_of(None, &entry, overrides);
        with_state(&[(
            "player_state",
            &format!(r#"[{{"player":0,"states":[{one}]}}]"#),
        )])
    };
    check_declared_order(
        "player state entry",
        &["state", "player_state", "0", "states", "0"],
        &entry,
        &in_entries,
        error_of,
    );
    let of_player = vec![
        number("player"),
        field(
            "states",
            "[]",
            not_an(WireType::Array),
            Some(wrong(BAD_ENTRY, &["0", "state"], invalid_identifier("Bad"))),
        ),
    ];
    let in_player_states = |overrides: &[(&str, &str)]| {
        let one = object_of(None, &of_player, overrides);
        with_state(&[("player_state", &format!("[{one}]"))])
    };
    check_declared_order(
        "player state of a Player",
        &["state", "player_state", "0"],
        &of_player,
        &in_player_states,
        error_of,
    );
    let zones_of_player = vec![
        number("player"),
        field(
            "zones",
            "[]",
            not_an(WireType::Array),
            Some(wrong(
                r#"[{"kind":"seen","zone":"Bad","cards":[]}]"#,
                &["0", "zone"],
                invalid_identifier("Bad"),
            )),
        ),
    ];
    let in_zones = |overrides: &[(&str, &str)]| {
        let one = object_of(None, &zones_of_player, overrides);
        with_state(&[("zones", &format!("[{one}]"))])
    };
    check_declared_order(
        "zones of a Player",
        &["state", "zones", "0"],
        &zones_of_player,
        &in_zones,
        error_of,
    );
    for (tag, fields) in [
        ("seen", vec![identifier("zone"), list("cards")]),
        ("unseen", vec![identifier("zone"), number("count")]),
    ] {
        let in_view = |overrides: &[(&str, &str)]| {
            let view = object_of(Some(tag), &fields, overrides);
            with_state(&[("zones", &format!(r#"[{{"player":0,"zones":[{view}]}}]"#))])
        };
        check_declared_order(
            tag,
            &["state", "zones", "0", "zones", "0"],
            &fields,
            &in_view,
            error_of,
        );
    }
    let visible = vec![
        number("card"),
        number("owner"),
        identifier("definition"),
        entries("state"),
        face("face"),
    ];
    let in_cards = |overrides: &[(&str, &str)]| {
        let one = object_of(None, &visible, overrides);
        with_state(&[("cards", &format!("[{one}]"))])
    };
    check_declared_order(
        "visible card",
        &["state", "cards", "0"],
        &visible,
        &in_cards,
        error_of,
    );
    let concealed = vec![
        number("card"),
        number("owner"),
        identifier("card_type"),
        entries("state"),
    ];
    let in_concealed = |overrides: &[(&str, &str)]| {
        let one = object_of(None, &concealed, overrides);
        with_state(&[("concealed", &format!("[{one}]"))])
    };
    check_declared_order(
        "concealed card",
        &["state", "concealed", "0"],
        &concealed,
        &in_concealed,
        error_of,
    );
}

/// The Observed Actions of each shape, as the member of the Action document, as a step's `taken`
/// and as one of its Legal Actions.
#[test]
fn the_first_error_of_an_observed_action_follows_the_declared_order_of_its_fields() {
    let shapes = vec![
        (
            "declared",
            vec![number("player"), identifier("action"), list("arguments")],
        ),
        ("answer", vec![number("player"), answer("answer")]),
        (
            "activate",
            vec![number("player"), number("card"), number("ability")],
        ),
    ];
    for (kind, fields) in &shapes {
        let in_document = |overrides: &[(&str, &str)]| {
            action_document(&[("action", &object_of(Some(kind), fields, overrides))])
        };
        read_action_document(&in_document(&[]));
        check_declared_order(kind, &["action"], fields, &in_document, action_error_of);
        let in_taken = |overrides: &[(&str, &str)]| {
            step(&[("taken", &object_of(Some(kind), fields, overrides))])
        };
        check_declared_order(kind, &["taken"], fields, &in_taken, error_of);
        let in_legal = |overrides: &[(&str, &str)]| {
            with_legal_actions(&[&object_of(Some(kind), fields, overrides)])
        };
        check_declared_order(kind, &["legal_actions", "0"], fields, &in_legal, error_of);
    }
}

#[test]
fn the_kind_of_a_tagged_object_is_read_before_a_duplicate_an_unknown_or_a_missing_member() {
    type Embedding<'a> = (&'a str, Box<dyn Fn(&str) -> String>, Vec<&'a str>);
    let embeddings: Vec<Embedding> = vec![
        (
            "action document",
            Box::new(|object| action_document(&[("action", object)])),
            vec!["action"],
        ),
        (
            "taken",
            Box::new(|object| step(&[("taken", object)])),
            vec!["taken"],
        ),
        (
            "legal action",
            Box::new(|object| with_legal_actions(&[object])),
            vec!["legal_actions", "0"],
        ),
        (
            "viewer",
            Box::new(|object| step(&[("viewer", object)])),
            vec!["viewer"],
        ),
        (
            "event",
            Box::new(|object| with_events(&[object])),
            vec!["events", "0"],
        ),
        (
            "field value",
            Box::new(|object| with_events(&[&state_changed(object)])),
            vec!["events", "0", "value"],
        ),
        (
            "answer",
            Box::new(|object| {
                with_events(&[&format!(
                    r#"{{"kind":"decision_answered","player":0,"answer":{object}}}"#
                )])
            }),
            vec!["events", "0", "answer"],
        ),
        (
            "stack item source",
            Box::new(|object| {
                let item = object_of(None, &item_fields(), &[("source", object)]);
                with_events(&[&item_event(&item)])
            }),
            vec!["events", "0", "item", "source"],
        ),
        (
            "zone",
            Box::new(|object| {
                with_state(&[("zones", &format!(r#"[{{"player":0,"zones":[{object}]}}]"#))])
            }),
            vec!["state", "zones", "0", "zones", "0"],
        ),
        (
            "taken argument",
            Box::new(|object| {
                let taken = format!(
                    r#"{{"kind":"declared","player":0,"action":"x","arguments":[{object}]}}"#
                );
                step(&[("taken", &taken)])
            }),
            vec!["taken", "arguments", "0"],
        ),
    ];
    for (name, document, at) in &embeddings {
        let error_of = if *name == "action document" {
            action_error_of
        } else {
            error_of
        };
        let at_kind: Vec<&str> = at.iter().copied().chain(["kind"]).collect();
        let expect = |object: &str, segments: &[&str], kind: WireErrorKind| {
            let text = document(object);
            assert_eq!(
                error_of(&text),
                wire_error(segments, kind),
                "{name}: {object}"
            );
        };
        // An unknown kind, with a duplicate and an unknown field after it.
        expect(
            r#"{"kind":"zzz","player":0,"player":1,"extra":2}"#,
            &at_kind,
            unknown_kind("zzz"),
        );
        // A kind of the wrong type, with a duplicate field after it.
        expect(
            r#"{"kind":5,"player":0,"player":1}"#,
            &at_kind,
            wrong_type(WireType::String),
        );
        // No kind, with a duplicate field.
        expect(r#"{"player":0,"player":1}"#, at, missing("kind"));
    }
}
