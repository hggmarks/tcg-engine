//! Acceptance tests for ticket #125 (ADR-0055), the Game Record half: a Game Record is a Wire
//! Format document, written in one canonical layout, with a Seed above 2^53 as a decimal string,
//! and every way a document can be wrong is a typed `WireError` naming where, never a panic. The
//! record here is read with the real Small Ruleset, whose catalog and Deck List validation the
//! reader goes through; the legality of its Actions is Replay's (ADR-0019), so the Actions of these
//! records need not be playable. The Action half is in `crates/tcg-wire/tests/action_wire.rs`.

use tcg_engine::deck_list::{DeckError, DeckErrorKind, DeckList};
use tcg_engine::declarative::{
    Action, Answer, Argument, CardInstanceId, DeclarativeRuleset, GameRecord, ReplayError,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset_definition::{ActionId, ReferenceTarget, RulesetId, RulesetVersion};
use tcg_loader::{content_hash, load_card_catalog, load_deck_list, load_ruleset_definition};
use tcg_wire::{read_game_record, write_game_record, WireError, WireErrorKind, WireType};

const SMALL_RULESET: &str = include_str!("../../../rulesets/small-ruleset/small-ruleset.yaml");
const SMALL_CATALOG: &str = include_str!("../../../rulesets/small-ruleset/small-catalog.yaml");
const DECK_A: &str = include_str!("../../../rulesets/small-ruleset/decks/deck-a.yaml");
const DECK_B: &str = include_str!("../../../rulesets/small-ruleset/decks/deck-b.yaml");

fn small() -> DeclarativeRuleset {
    let definition = load_ruleset_definition(SMALL_RULESET).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, SMALL_CATALOG).expect("the catalog loads");
    DeclarativeRuleset::new(definition, catalog)
}

fn decks(ruleset: &DeclarativeRuleset) -> Vec<DeckList> {
    [DECK_A, DECK_B]
        .iter()
        .map(|yaml| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                .expect("the sample deck is legal")
        })
        .collect()
}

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

/// A record of the Small Ruleset with `actions`; they are not played.
fn record_with(seed: u64, actions: Vec<Action>) -> GameRecord {
    let ruleset = small();
    let mut record = GameRecord::new(&ruleset, &decks(&ruleset), Seed(seed));
    for action in actions {
        record.push_accepted(action);
    }
    record
}

fn some_actions() -> Vec<Action> {
    vec![
        declared(0, "play_creature", &[3]),
        declared(1, "pass_turn", &[]),
        declared(0, "attack", &[3, 61]),
    ]
}

fn error_of(text: &str) -> WireError {
    read_game_record(text, &small()).expect_err("the document is not a valid Game Record")
}

fn at(keys: &[&str]) -> DefinitionPath {
    keys.iter()
        .fold(DefinitionPath::root(), |path, key| path.key(*key))
}

fn ruleset_hash() -> String {
    content_hash(SMALL_RULESET).to_string()
}

fn catalog_hash() -> String {
    content_hash(SMALL_CATALOG).to_string()
}

#[test]
fn a_game_record_written_twice_gives_the_same_bytes() {
    let record = record_with(1, some_actions());
    let first = write_game_record(&record);
    let second = write_game_record(&record);
    assert_eq!(first, second);
    assert!(first.starts_with("{\n  \"format_version\": 1,"));
    assert!(first.ends_with("}\n") && !first.ends_with("\n\n"));
    // And what is read from it writes the same bytes again.
    let read = read_game_record(&first, &small()).expect("the record reads");
    assert_eq!(read, record);
    assert_eq!(write_game_record(&read), first);
}

#[test]
fn a_game_record_is_written_in_the_canonical_layout() {
    let text = write_game_record(&record_with(
        1,
        vec![
            declared(1, "pass_turn", &[]),
            declared(0, "attack", &[3, 61]),
        ],
    ));
    let (ruleset_hash, catalog_hash) = (ruleset_hash(), catalog_hash());
    let head = format!(
        r#"{{
  "format_version": 1,
  "ruleset": {{
    "id": "small",
    "version": 1,
    "content_hash": "{ruleset_hash}"
  }},
  "catalog": {{
    "ruleset": "small",
    "ruleset_version": 1,
    "content_hash": "{catalog_hash}"
  }},
  "decks": [
    {{
      "inputs": [
        {{
          "input": "leader",
          "cards": [
            {{
              "card": "captain_ardel",
              "count": 1
            }}
          ]
        }},
        {{
          "input": "main_deck",
          "cards": [
"#
    );
    assert!(text.starts_with(&head), "{text}");
    // The second deck follows the first, and the actions follow the decks, in the order played.
    assert!(text.contains(
        r#"
          "cards": [
            {
              "card": "warden_ilse",
              "count": 1
            }
          ]
"#
    ));
    let tail = r#"  ],
  "seed": "1",
  "actions": [
    {
      "kind": "declared",
      "player": 1,
      "action": "pass_turn",
      "arguments": []
    },
    {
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
  ]
}
"#;
    assert!(text.ends_with(tail), "{text}");
    // A record with no Action has an empty array, written `[]`.
    assert!(write_game_record(&record_with(1, Vec::new()))
        .ends_with("  \"seed\": \"1\",\n  \"actions\": []\n}\n"));
}

#[test]
fn a_game_record_with_every_action_shape_round_trips() {
    let mut actions = some_actions();
    actions.push(Action::Answer {
        player: PlayerId(0),
        answer: Answer::Option(1),
    });
    actions.push(Action::Answer {
        player: PlayerId(1),
        answer: Answer::Card(CardInstanceId(9)),
    });
    actions.push(Action::Pass {
        player: PlayerId(1),
    });
    actions.push(Action::Activate {
        player: PlayerId(0),
        card: CardInstanceId(u32::MAX),
        ability: 0,
    });
    let record = record_with(7, actions);
    let text = write_game_record(&record);
    assert_eq!(read_game_record(&text, &small()), Ok(record));
}

#[test]
fn a_seed_above_2_pow_53_round_trips_exactly_as_a_decimal_string() {
    for (seed, literal) in [
        ((1u64 << 53) + 1, "9007199254740993"),
        (u64::MAX, "18446744073709551615"),
        (0, "0"),
    ] {
        let record = record_with(seed, some_actions());
        let text = write_game_record(&record);
        assert!(
            text.contains(&format!("\"seed\": \"{literal}\"")),
            "seed {seed}"
        );
        let read = read_game_record(&text, &small()).expect("the record reads");
        assert_eq!(read, record);
        assert_eq!(read.seed(), Seed(seed));
    }
}

#[test]
fn the_reader_accepts_a_record_with_no_whitespace() {
    let record = record_with(u64::MAX, some_actions());
    let minified: String = write_game_record(&record)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert!(!minified.contains('\n'));
    assert_eq!(read_game_record(&minified, &small()), Ok(record));
}

/// The written record of seed 1, with `from` replaced by `to` once; it fails if `from` is absent.
fn edited(from: &str, to: &str) -> String {
    let text = write_game_record(&record_with(1, some_actions()));
    assert!(text.contains(from), "{from:?} is in the record");
    text.replacen(from, to, 1)
}

#[test]
fn an_invalid_decimal_is_a_wire_error() {
    for text in ["007", "-1", "1e3", "", "+1", " 1", "1 ", "0x10", "1.0"] {
        assert_eq!(
            error_of(&edited("\"seed\": \"1\"", &format!("\"seed\": \"{text}\""))),
            WireError {
                path: at(&["seed"]),
                kind: WireErrorKind::InvalidDecimal {
                    text: text.to_string()
                },
            },
            "{text:?}"
        );
    }
}

#[test]
fn a_seed_that_is_not_a_string_or_exceeds_u64_is_a_wire_error() {
    assert_eq!(
        error_of(&edited("\"seed\": \"1\"", "\"seed\": 1")),
        WireError {
            path: at(&["seed"]),
            kind: WireErrorKind::WrongType {
                expected: WireType::String
            },
        }
    );
    assert_eq!(
        error_of(&edited(
            "\"seed\": \"1\"",
            "\"seed\": \"18446744073709551616\""
        )),
        WireError {
            path: at(&["seed"]),
            kind: WireErrorKind::OutOfRange,
        }
    );
}

#[test]
fn an_invalid_content_hash_is_a_wire_error() {
    let hash = ruleset_hash();
    let uppercase = hash.to_uppercase();
    assert_ne!(uppercase, hash, "the hash has a letter to uppercase");
    let short = catalog_hash().chars().take(63).collect::<String>();
    let not_hex = format!("g{}", hash.chars().skip(1).collect::<String>());
    for (replaced, bad, path) in [
        (hash.clone(), uppercase, at(&["ruleset", "content_hash"])),
        (hash, not_hex, at(&["ruleset", "content_hash"])),
        (catalog_hash(), short, at(&["catalog", "content_hash"])),
    ] {
        assert_eq!(
            error_of(&edited(&replaced, &bad)),
            WireError {
                path,
                kind: WireErrorKind::InvalidContentHash { text: bad }
            }
        );
    }
}

#[test]
fn an_invalid_identifier_in_a_record_is_a_wire_error() {
    for (from, to, path) in [
        (
            "\"id\": \"small\"",
            "\"id\": \"Small\"",
            at(&["ruleset", "id"]),
        ),
        (
            "\"ruleset\": \"small\"",
            "\"ruleset\": \"true\"",
            at(&["catalog", "ruleset"]),
        ),
        (
            "\"action\": \"pass_turn\"",
            "\"action\": \"Pass\"",
            at(&["actions"]).index(1).key("action"),
        ),
    ] {
        let id = to.split('"').nth(3).expect("the id").to_string();
        assert_eq!(
            error_of(&edited(from, to)),
            WireError {
                path,
                kind: WireErrorKind::InvalidIdentifier { id }
            }
        );
    }
}

#[test]
fn an_unknown_field_in_a_record_is_a_wire_error() {
    assert_eq!(
        error_of(&edited(
            "\"id\": \"small\",",
            "\"id\": \"small\",\n \"extra\": 1,"
        )),
        WireError {
            path: at(&["ruleset"]),
            kind: WireErrorKind::UnknownField {
                field: "extra".to_string()
            },
        }
    );
}

#[test]
fn a_missing_field_in_a_record_is_a_wire_error() {
    assert_eq!(
        error_of(&edited("  \"seed\": \"1\",\n", "")),
        WireError {
            path: DefinitionPath::root(),
            kind: WireErrorKind::MissingField {
                field: "seed".to_string()
            },
        }
    );
}

#[test]
fn an_invalid_deck_list_is_a_wire_error_at_its_seat() {
    // Seat 1's Leader is `warden_ilse`; no such card is `ghost`.
    let error = error_of(&edited("\"card\": \"warden_ilse\"", "\"card\": \"ghost\""));
    assert_eq!(
        error,
        WireError {
            path: at(&["decks"]).index(1),
            kind: WireErrorKind::InvalidDeckList {
                error: DeckError {
                    path: at(&["inputs"]).index(0).key("cards").index(0).key("card"),
                    kind: DeckErrorKind::DanglingReference {
                        target: ReferenceTarget::Card,
                        id: "ghost".to_string()
                    },
                }
            },
        }
    );
    assert_eq!(error.path.to_string(), "decks[1]");
}

#[test]
fn every_shape_error_of_a_record_comes_before_every_identifier_and_deck_list_error() {
    // A deck list that no catalog accepts and an identifier that is not one, both before a Seed
    // that is not a decimal: the shape error is the one reported.
    let text = edited("\"card\": \"warden_ilse\"", "\"card\": \"ghost\"")
        .replacen("\"id\": \"small\"", "\"id\": \"Small\"", 1)
        .replacen("\"seed\": \"1\"", "\"seed\": \"1e3\"", 1);
    assert_eq!(
        error_of(&text),
        WireError {
            path: at(&["seed"]),
            kind: WireErrorKind::InvalidDecimal {
                text: "1e3".to_string()
            },
        }
    );
    // Without it, the identifier of the ruleset comes before the Deck Lists, in declared order.
    let text = edited("\"card\": \"warden_ilse\"", "\"card\": \"ghost\"").replacen(
        "\"id\": \"small\"",
        "\"id\": \"Small\"",
        1,
    );
    assert_eq!(
        error_of(&text),
        WireError {
            path: at(&["ruleset", "id"]),
            kind: WireErrorKind::InvalidIdentifier {
                id: "Small".to_string()
            },
        }
    );
}

#[test]
fn stage_two_errors_of_a_record_come_in_declared_order_pair_by_pair() {
    let bad_deck = || {
        write_game_record(&record_with(1, some_actions())).replacen(
            "\"card\": \"warden_ilse\"",
            "\"card\": \"ghost\"",
            1,
        )
    };
    // ruleset.id, then catalog.ruleset, then decks[i], then actions[i].action: each adjacent pair,
    // the later one also wrong, reports the earlier.
    let text = bad_deck()
        .replacen("\"ruleset\": \"small\"", "\"ruleset\": \"true\"", 1)
        .replacen("\"id\": \"small\"", "\"id\": \"Small\"", 1);
    assert_eq!(
        error_of(&text),
        WireError {
            path: at(&["ruleset", "id"]),
            kind: WireErrorKind::InvalidIdentifier {
                id: "Small".to_string()
            },
        }
    );
    // (a) a bad catalog.ruleset together with a bad deck.
    let text = bad_deck().replacen("\"ruleset\": \"small\"", "\"ruleset\": \"true\"", 1);
    assert_eq!(
        error_of(&text),
        WireError {
            path: at(&["catalog", "ruleset"]),
            kind: WireErrorKind::InvalidIdentifier {
                id: "true".to_string()
            },
        }
    );
    // (b) a bad deck together with a bad action id.
    let text = bad_deck().replacen("\"action\": \"pass_turn\"", "\"action\": \"Pass\"", 1);
    let error = error_of(&text);
    assert_eq!(error.path, at(&["decks"]).index(1));
    assert!(matches!(error.kind, WireErrorKind::InvalidDeckList { .. }));
}

#[test]
fn stage_one_errors_of_a_record_come_in_declared_field_order() {
    // `ruleset.content_hash` is declared before `seed`.
    let hash = ruleset_hash();
    let bad_hash = hash.to_uppercase();
    assert_ne!(bad_hash, hash);
    let text = edited(&hash, &bad_hash).replacen("\"seed\": \"1\"", "\"seed\": \"1e3\"", 1);
    assert_eq!(
        error_of(&text),
        WireError {
            path: at(&["ruleset", "content_hash"]),
            kind: WireErrorKind::InvalidContentHash { text: bad_hash },
        }
    );
}

#[test]
fn a_record_of_another_ruleset_version_reads_and_replay_rejects_it() {
    // The reader does not check identity: Replay owns it (ADR-0054). The Game Record of version 9
    // reads, with the Deck Lists of the Small Ruleset, and Replay says it is not this ruleset's.
    let text = edited("\"version\": 1", "\"version\": 9");
    let ruleset = small();
    let record = read_game_record(&text, &ruleset).expect("the record reads");
    assert_eq!(record.ruleset_version().get(), 9);
    assert_eq!(
        ruleset.replay(&record),
        Err(ReplayError::RulesetMismatch {
            record_id: RulesetId::new("small"),
            record_version: RulesetVersion::new(9),
            ruleset_id: RulesetId::new("small"),
            ruleset_version: RulesetVersion::new(1),
        })
    );
}

#[test]
fn stage_one_errors_of_a_record_come_in_declared_order_field_by_field() {
    // Each adjacent pair of stage 1, both failing: the earlier field's error is the one reported,
    // wherever the later one is in the text.
    let text = write_game_record(&record_with(1, some_actions()));
    let bad_ruleset = ("\"version\": 1", "\"version\": \"1\"");
    let bad_catalog = ("\"ruleset_version\": 1", "\"ruleset_version\": \"1\"");
    let bad_deck = ("\"count\": 1", "\"count\": -1");
    let bad_seed = ("\"seed\": \"1\"", "\"seed\": \"01\"");
    let bad_action = ("\"player\": 0", "\"player\": \"0\"");
    let wrong_number = WireErrorKind::WrongType {
        expected: WireType::Number,
    };
    let rows = [
        (
            bad_ruleset,
            bad_catalog,
            at(&["ruleset", "version"]),
            wrong_number.clone(),
        ),
        (
            bad_catalog,
            bad_deck,
            at(&["catalog", "ruleset_version"]),
            wrong_number.clone(),
        ),
        (
            bad_deck,
            bad_seed,
            at(&["decks"])
                .index(0)
                .key("inputs")
                .index(0)
                .key("cards")
                .index(0)
                .key("count"),
            WireErrorKind::OutOfRange,
        ),
        (
            bad_seed,
            bad_action,
            at(&["seed"]),
            WireErrorKind::InvalidDecimal {
                text: "01".to_string(),
            },
        ),
    ];
    for ((earlier, earlier_to), (later, later_to), path, kind) in rows {
        let edited = text
            .replacen(earlier, earlier_to, 1)
            .replacen(later, later_to, 1);
        assert_eq!(error_of(&edited), WireError { path, kind }, "{earlier:?}");
    }
}
