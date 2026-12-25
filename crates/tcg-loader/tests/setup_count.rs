//! Acceptance tests for ticket [63] (ADR-0070), the Setup Count: the `count` of a setup `draw` is an
//! unquoted integer of at least 1 or `{ ref: <card type>.<int field> }`, the value of that field of
//! the drawing Player's one card of that card type, read as a `ref` reads it (derived, with the active
//! Field Modifiers).
//!
//! The ruleset, catalog and deck are the fixtures `count-*.yaml`: two Players, a card type `chief`
//! (an int field `life`, a bool field `proud`, an instance state `tapped`) with one Deck Input of
//! size 1, and a setup that draws 3 cards to the hand and then as many to the Life Zone as the `life`
//! of the Player's chief. Each load error is made by editing one line of the ruleset text, as `edit`
//! says. A Player opens with the hand `envoy`, `herald`, `steward` (drawn in that order); the nine
//! `pawn` are left for the Life Zone.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::card_catalog::CardId;
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    CardInstanceId, DeclarativeRuleset, Event, GameCreation, GameCreationError, Rejection,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset_definition::{
    CardTypeId, DefinitionError, DefinitionErrorKind, FieldType, ReferenceTarget, ZoneId,
};
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, LoadError, YamlErrorKind,
};

const RULESET: &str = include_str!("fixtures/count-ruleset.yaml");
const CATALOG: &str = include_str!("fixtures/count-catalog.yaml");
const DECK: &str = include_str!("fixtures/count-deck.yaml");

/// The setup step that draws to the Life Zone, as `setup[LIFE_STEP]`.
const LIFE_STEP: usize = 1;

const LIFE_COUNT: &str = "count: { ref: chief.life } }";

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

/// `text` with the one occurrence of `from` replaced by `to`.
fn edit(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "`{from}` occurs exactly once in the text"
    );
    text.replacen(from, to, 1)
}

/// The fixture ruleset with the Setup Count `count` in place of `{ ref: chief.life }`.
fn ruleset_counting(count: &str) -> String {
    edit(RULESET, LIFE_COUNT, &format!("count: {count} }}"))
}

/// The path of the Setup Count of the life step: `setup[1].draw.count`.
fn at_count() -> DefinitionPath {
    DefinitionPath::root()
        .key("setup")
        .index(LIFE_STEP)
        .key("draw")
        .key("count")
}

fn definition_error(ruleset_yaml: &str) -> DefinitionError {
    match load_ruleset_definition(ruleset_yaml) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

fn ruleset_of(ruleset_yaml: &str) -> DeclarativeRuleset {
    let definition = load_ruleset_definition(ruleset_yaml).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    DeclarativeRuleset::new(definition, catalog)
}

fn deck_of(ruleset: &DeclarativeRuleset, chief: &str) -> DeckList {
    let yaml = edit(
        DECK,
        "{ card: elder, count: 1 }",
        &format!("{{ card: {chief}, count: 1 }}"),
    );
    load_deck_list(ruleset.definition(), ruleset.catalog(), &yaml).expect("the deck is legal")
}

/// The Game of the fixture ruleset with the chiefs `chiefs` for seat 0 and seat 1.
fn create(
    ruleset: &DeclarativeRuleset,
    chiefs: [&str; 2],
) -> Result<GameCreation, GameCreationError> {
    let decks = [deck_of(ruleset, chiefs[0]), deck_of(ruleset, chiefs[1])];
    let created = ruleset.create_game(&decks, Seed(1));
    if created.is_ok() {
        liveness::assert_live(ruleset, &decks);
    }
    created
}

fn created(chiefs: [&str; 2]) -> (DeclarativeRuleset, GameCreation) {
    let ruleset = ruleset_of(RULESET);
    let creation = create(&ruleset, chiefs).expect("the decks create a game");
    (ruleset, creation)
}

fn cards_in(creation: &GameCreation, seat: u32, zone_id: &str) -> Vec<CardInstanceId> {
    creation
        .opening
        .state
        .zone(p(seat), &zone(zone_id))
        .expect("the zone exists")
        .to_vec()
}

/// The `pawn` cards of `seat`, in the order they were created, which is the order of the deck list
/// and so the order of the deck from its bottom up (nothing is shuffled).
fn pawns_of(creation: &GameCreation, seat: u32) -> Vec<CardInstanceId> {
    creation
        .opening
        .trace
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::CardCreated {
                card,
                owner,
                definition,
                ..
            } if *owner == p(seat) && definition == &CardId::new("pawn") => Some(*card),
            _ => None,
        })
        .collect()
}

/// The cards moved to the Life Zone of `seat` by the creation trace, in order.
fn dealt_to_life(creation: &GameCreation, seat: u32) -> Vec<CardInstanceId> {
    creation
        .opening
        .trace
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::CardMoved {
                card, player, to, ..
            } if *player == p(seat) && to == &zone("life") => Some(*card),
            _ => None,
        })
        .collect()
}

// ---- the Setup Count at Game creation

#[test]
fn a_setup_draw_counts_by_a_card_field() {
    // Seat 0 has the chief `elder` (life 3) and seat 1 `young` (life 4): the Life Zone of each holds
    // as many cards as its chief's `life`, dealt from the top of the deck after the hand of 3 (a
    // Fixed count, unchanged), seat 0 first, in the order they were drawn.
    let (_, creation) = created(["elder", "young"]);
    for seat in 0..2 {
        assert_eq!(
            cards_in(&creation, seat, "hand").len(),
            3,
            "seat {seat}'s hand"
        );
    }

    let pawns_0 = pawns_of(&creation, 0);
    let pawns_1 = pawns_of(&creation, 1);
    assert_eq!((pawns_0.len(), pawns_1.len()), (9, 9));
    let top_down = |pawns: &[CardInstanceId], count: usize| -> Vec<CardInstanceId> {
        pawns.iter().rev().take(count).copied().collect()
    };
    assert_eq!(cards_in(&creation, 0, "life"), top_down(&pawns_0, 3));
    assert_eq!(cards_in(&creation, 1, "life"), top_down(&pawns_1, 4));
    assert_eq!(cards_in(&creation, 0, "deck").len(), 6);
    assert_eq!(cards_in(&creation, 1, "deck").len(), 5);

    // The Events: one `CardMoved` of each dealt card, seat 0's three before seat 1's four.
    let dealt: Vec<(u32, CardInstanceId)> = creation
        .opening
        .trace
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::CardMoved {
                card,
                player,
                from,
                to,
            } if to == &zone("life") => {
                assert_eq!(from, &zone("deck"));
                Some((player.0, *card))
            }
            _ => None,
        })
        .collect();
    let expected: Vec<(u32, CardInstanceId)> = top_down(&pawns_0, 3)
        .into_iter()
        .map(|card| (0, card))
        .chain(top_down(&pawns_1, 4).into_iter().map(|card| (1, card)))
        .collect();
    assert_eq!(dealt, expected);
}

#[test]
fn a_setup_count_of_zero_draws_nothing_and_emits_no_event() {
    let (_, creation) = created(["bare", "young"]);
    assert_eq!(cards_in(&creation, 0, "life"), vec![]);
    assert!(
        dealt_to_life(&creation, 0).is_empty(),
        "no Event for 0 cards"
    );
    assert_eq!(dealt_to_life(&creation, 1).len(), 4);
    assert_eq!(cards_in(&creation, 0, "deck").len(), 9);
    assert!(creation.opening.state.outcome().is_none());
}

#[test]
fn a_setup_count_reads_the_card_derived_with_its_active_field_modifiers() {
    // `boost_chief` has `life` 3 and a continuous Card Effect `+2 life` while in the chief zone,
    // the Active Zone: the Setup Count is the value a `ref` reads, so 5 cards are dealt.
    let (_, creation) = created(["boost_chief", "elder"]);
    assert_eq!(dealt_to_life(&creation, 0).len(), 5);
    assert_eq!(dealt_to_life(&creation, 1).len(), 3);
}

#[test]
fn a_setup_count_that_is_negative_fails_game_creation() {
    let ruleset = ruleset_of(RULESET);
    let error = create(&ruleset, ["elder", "owing"]).expect_err("a negative count fails");
    assert_eq!(
        error,
        GameCreationError::SetupCountNegative {
            step: LIFE_STEP,
            player: p(1),
            value: -2,
        }
    );
}

#[test]
fn a_setup_count_whose_read_overflows_fails_game_creation() {
    // `edge_chief` has the largest `life` and a continuous Card Effect that adds 1 to it: reading it
    // as a `ref` does is the Rejection `DerivedValueOverflow`, which the Setup Count reports.
    let ruleset = ruleset_of(RULESET);
    let error = create(&ruleset, ["edge_chief", "elder"]).expect_err("the read overflows");
    let GameCreationError::SetupCountRejected {
        step,
        player,
        rejection,
    } = error
    else {
        panic!("expected a rejected Setup Count, got {error:?}");
    };
    assert_eq!((step, player), (LIFE_STEP, p(0)));
    assert!(
        matches!(
            &rejection,
            Rejection::DerivedValueOverflow { field, .. } if field.as_str() == "life"
        ),
        "got {rejection:?}"
    );
}

#[test]
fn a_setup_count_of_more_cards_than_the_zone_holds_is_a_setup_draw_from_an_empty_zone() {
    // `greedy` has `life` 10 and the deck holds 9 cards after the hand.
    let ruleset = ruleset_of(RULESET);
    let error = create(&ruleset, ["greedy", "elder"]).expect_err("the deck runs out");
    assert_eq!(
        error,
        GameCreationError::SetupDrawFromEmptyZone {
            step: LIFE_STEP,
            player: p(0),
            zone: zone("deck"),
        }
    );
}

// ---- the load errors of a Setup Count, at `setup[i].draw.count`

#[test]
fn a_setup_count_of_an_undeclared_card_type_is_a_dangling_reference() {
    assert_eq!(
        definition_error(&ruleset_counting("{ ref: nobody.life }")),
        DefinitionError {
            path: at_count(),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::CardType,
                id: "nobody".to_string(),
            },
        }
    );
}

#[test]
fn a_setup_count_of_an_undeclared_name_is_a_dangling_reference() {
    assert_eq!(
        definition_error(&ruleset_counting("{ ref: chief.nope }")),
        DefinitionError {
            path: at_count(),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::FieldOrInstanceState,
                id: "nope".to_string(),
            },
        }
    );
}

#[test]
fn a_setup_count_of_an_instance_state_is_an_invalid_reference() {
    assert_eq!(
        definition_error(&ruleset_counting("{ ref: chief.tapped }")),
        DefinitionError {
            path: at_count(),
            kind: DefinitionErrorKind::InvalidReference {
                reference: "chief.tapped".to_string(),
            },
        }
    );
}

#[test]
fn a_setup_count_of_a_field_that_is_not_an_int_is_an_expression_type_mismatch() {
    for (field, found) in [("proud", FieldType::Bool), ("name", FieldType::Text)] {
        assert_eq!(
            definition_error(&ruleset_counting(&format!("{{ ref: chief.{field} }}"))),
            DefinitionError {
                path: at_count(),
                kind: DefinitionErrorKind::ExpressionTypeMismatch {
                    expected: FieldType::Int,
                    found,
                },
            },
            "the field `{field}`"
        );
    }
}

#[test]
fn a_setup_count_of_a_card_ref_is_an_invalid_reference() {
    // `{ ref: chief }` is the card, not a value of it.
    assert_eq!(
        definition_error(&ruleset_counting("{ ref: chief }")),
        DefinitionError {
            path: at_count(),
            kind: DefinitionErrorKind::InvalidReference {
                reference: "chief".to_string(),
            },
        }
    );
}

#[test]
fn a_setup_count_of_a_card_type_that_is_not_one_card_of_a_player_is_refused() {
    let not_one_card = |ruleset_yaml: String| {
        assert_eq!(
            definition_error(&ruleset_yaml),
            DefinitionError {
                path: at_count(),
                kind: DefinitionErrorKind::SetupCountNotOneCard {
                    card_type: CardTypeId::new("chief"),
                },
            }
        );
    };

    // The Deck Input of the chief has size 2.
    not_one_card(edit(
        RULESET,
        "{ id: chief,     card_types: [chief], size: 1,  zone: chief_zone }",
        "{ id: chief,     card_types: [chief], size: 2,  zone: chief_zone }",
    ));
    // Two Deck Inputs take the chief.
    not_one_card(edit(
        RULESET,
        "  - { id: main_deck, card_types: [unit],  size: 12, max_copies: 12, zone: deck }",
        "  - { id: second,    card_types: [chief], size: 1,  zone: chief_zone }\n  - { id: main_deck, card_types: [unit],  size: 12, max_copies: 12, zone: deck }",
    ));
    // The Deck Input of the chief takes another card type as well.
    not_one_card(edit(
        RULESET,
        "{ id: chief,     card_types: [chief], size: 1,  zone: chief_zone }",
        "{ id: chief,     card_types: [chief, unit], size: 1,  zone: chief_zone }",
    ));
    // No Deck Input takes the card type at all.
    not_one_card(edit(
        RULESET,
        "  - { id: chief,     card_types: [chief], size: 1,  zone: chief_zone }\n",
        "",
    ));
}

#[test]
fn the_setup_count_errors_come_after_the_zones_of_the_draw() {
    // `from` and `to` are checked before `count`: the zone error wins.
    let broken = edit(
        &ruleset_counting("{ ref: nobody.life }"),
        "draw: { player: each, from: deck, to: life,",
        "draw: { player: each, from: deck, to: nowhere,",
    );
    assert_eq!(
        definition_error(&broken),
        DefinitionError {
            path: DefinitionPath::root()
                .key("setup")
                .index(LIFE_STEP)
                .key("draw")
                .key("to"),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "nowhere".to_string(),
            },
        }
    );
}

// ---- where a Setup Count is not allowed

#[test]
fn an_automatic_step_keeps_its_literal_count() {
    // A Setup Count is only for `setup`: `count` of an automatic `draw` is still an unquoted integer.
    let automatic = edit(
        RULESET,
        "    - id: start\n      automatic: []",
        "    - id: start\n      automatic:\n        - draw: { player: active, from: deck, to: hand, count: { ref: chief.life } }",
    );
    match load_ruleset_definition(&automatic) {
        Err(LoadError::Yaml(error)) => {
            assert!(
                matches!(error.kind, YamlErrorKind::Malformed { .. }),
                "got {:?}",
                error.kind
            );
            assert_eq!(
                error.path,
                DefinitionPath::root()
                    .key("turn")
                    .key("phases")
                    .index(0)
                    .key("automatic")
                    .index(0)
                    .key("draw")
                    .key("count")
            );
        }
        other => panic!("expected a YAML error, got {other:?}"),
    }
}

#[test]
fn a_setup_count_of_zero_is_an_invalid_count() {
    // The literal form is unchanged: an integer of at least 1, as for any `draw`.
    assert_eq!(
        definition_error(&ruleset_counting("0")),
        DefinitionError {
            path: at_count(),
            kind: DefinitionErrorKind::InvalidCount,
        }
    );
}

#[test]
fn a_setup_count_that_is_a_quoted_integer_is_rejected() {
    // A quoted `"3"` is a text, not an integer: a format error at the key.
    match load_ruleset_definition(&ruleset_counting("\"3\"")) {
        Err(LoadError::Yaml(error)) => {
            assert!(
                matches!(error.kind, YamlErrorKind::Malformed { .. }),
                "got {:?}",
                error.kind
            );
            assert_eq!(error.path, at_count());
        }
        other => panic!("expected a YAML error, got {other:?}"),
    }
}
