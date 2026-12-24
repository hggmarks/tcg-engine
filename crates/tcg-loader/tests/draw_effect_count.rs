//! Acceptance tests for ticket [64] (ADR-0072): the `count` of a `draw` in an action's `effects` or a
//! Card Effect is an int Expression, read when the draw runs. A literal below 1 is `InvalidCount` at
//! load, a non-int is `ExpressionTypeMismatch`; a value of 0 at run time draws nothing, a negative one
//! refuses the Action (`NegativeCount`) with the GameState unchanged and no Events. The ruleset,
//! catalog and deck are the fixtures `count-*.yaml` of `action_draw.rs`; each case edits one line.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::card_catalog::{CatalogError, CatalogErrorKind};
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Argument, CardInstanceId, DeclarativeRuleset, Event, GameCreation, GameState, Rejection,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Ruleset, Transition};
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, FieldType, ZoneId,
};
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, CatalogLoadError, LoadError,
};

const RULESET: &str = include_str!("fixtures/count-ruleset.yaml");
const CATALOG: &str = include_str!("fixtures/count-catalog.yaml");
const DECK: &str = include_str!("fixtures/count-deck.yaml");

const DRAW_FOR_OPPONENT: &str = "draw: { player: opponent, from: deck, to: hand, count: 1 }";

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

/// The fixture ruleset with the `count` of the draw of `draw_for_opponent` written as `count`.
fn with_count(count: &str) -> String {
    edit(
        RULESET,
        DRAW_FOR_OPPONENT,
        &format!("draw: {{ player: opponent, from: deck, to: hand, count: {count} }}"),
    )
}

fn created_from(
    ruleset_yaml: &str,
    catalog_yaml: &str,
) -> (DeclarativeRuleset, GameCreation, Vec<DeckList>) {
    let definition = load_ruleset_definition(ruleset_yaml).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, catalog_yaml).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<DeckList> = (0..2)
        .map(|_| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), DECK)
                .expect("the deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    let creation = ruleset
        .create_game(&decks, Seed(1))
        .expect("the decks create a game");
    (ruleset, creation, decks)
}

fn declared(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: p(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

fn take(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    action: &Action,
) -> Transition<GameState, Event> {
    ruleset
        .transition(state, action)
        .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"))
}

fn cards_in(state: &GameState, seat: u32, zone_id: &str) -> Vec<CardInstanceId> {
    state
        .zone(p(seat), &zone(zone_id))
        .expect("the zone exists")
        .to_vec()
}

fn drawn(card: CardInstanceId, seat: u32) -> Event {
    Event::CardMoved {
        card,
        player: p(seat),
        from: zone("deck"),
        to: zone("hand"),
    }
}

fn definition_error(ruleset_yaml: &str) -> DefinitionError {
    match load_ruleset_definition(ruleset_yaml) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

fn at_draw_count(action: &str) -> DefinitionPath {
    DefinitionPath::root()
        .key("actions")
        .id(action)
        .key("effects")
        .index(0)
        .key("draw")
        .key("count")
}

// ---- run time

#[test]
fn a_draw_effect_count_is_an_expression_read_when_the_draw_runs() {
    // `add: [1, 1]` is 2: two cards, the top one first, for the opponent.
    let (ruleset, creation, _) = created_from(&with_count("{ add: [1, 1] }"), CATALOG);
    let state = &creation.opening.state;
    let deck = cards_in(state, 1, "deck");
    let (top, second) = (deck[deck.len() - 1], deck[deck.len() - 2]);
    let drew = take(&ruleset, state, &declared(0, "draw_for_opponent", &[]));
    assert_eq!(
        drew.trace.events().to_vec(),
        vec![drawn(top, 1), drawn(second, 1)]
    );
}

#[test]
fn a_draw_effect_count_of_zero_draws_nothing_and_records_no_fact() {
    // `sub: [1, 1]` is 0: no Event, and so no draw-from-empty fact either.
    let (ruleset, creation, _) = created_from(&with_count("{ sub: [1, 1] }"), CATALOG);
    let state = &creation.opening.state;
    let drew = take(&ruleset, state, &declared(0, "draw_for_opponent", &[]));
    assert!(drew.trace.events().is_empty());
    assert_eq!(drew.state, *state);
}

#[test]
fn a_negative_draw_effect_count_refuses_the_action() {
    // `sub: [0, 1]` is -1: the Action is refused with the value, no Events, and the GameState as it
    // was.
    let (ruleset, creation, _) = created_from(&with_count("{ sub: [0, 1] }"), CATALOG);
    let state = &creation.opening.state;
    let before = state.clone();
    assert_eq!(
        ruleset.transition(state, &declared(0, "draw_for_opponent", &[])),
        Err(Rejection::NegativeCount { value: -1 })
    );
    assert_eq!(*state, before);
}

// ---- load time

#[test]
fn a_draw_effect_count_below_one_or_not_an_int_is_rejected_at_load() {
    // A literal below 1 is `InvalidCount`, as 0 was before the count was an Expression.
    for literal in ["0", "-1"] {
        assert_eq!(
            definition_error(&with_count(literal)),
            DefinitionError {
                path: at_draw_count("draw_for_opponent"),
                kind: DefinitionErrorKind::InvalidCount,
            },
            "the literal {literal}"
        );
    }
    // A non-int Expression is a type mismatch, at the `count` key.
    assert_eq!(
        definition_error(&with_count("true")),
        DefinitionError {
            path: at_draw_count("draw_for_opponent"),
            kind: DefinitionErrorKind::ExpressionTypeMismatch {
                expected: FieldType::Int,
                found: FieldType::Bool,
            },
        }
    );
    // The `count` is checked after `from` and `to`: a bad `from` is reported first.
    let both = edit(
        &with_count("0"),
        "draw: { player: opponent, from: deck, to: hand, count: 0 }",
        "draw: { player: opponent, from: hand, to: hand, count: 0 }",
    );
    assert_eq!(
        definition_error(&both),
        DefinitionError {
            path: DefinitionPath::root()
                .key("actions")
                .id("draw_for_opponent")
                .key("effects")
                .index(0)
                .key("draw")
                .key("from"),
            kind: DefinitionErrorKind::ZoneNotOrdered {
                zone: "hand".to_string(),
            },
        }
    );
}

#[test]
fn a_card_effect_draw_count_may_be_an_int_expression() {
    // The catalog fixture's `envoy` draws for the opponent of its controller when it enters the
    // field: with `add: [1, 1]` it draws two cards.
    let catalog = edit(
        CATALOG,
        "do: [ { draw: { player: opponent, from: deck, to: hand, count: 1 } } ]",
        "do: [ { draw: { player: opponent, from: deck, to: hand, count: { add: [1, 1] } } } ]",
    );
    let (ruleset, creation, _) = created_from(RULESET, &catalog);
    let state = &creation.opening.state;
    let envoy = cards_in(state, 0, "hand")
        .into_iter()
        .find(|&card| {
            state
                .card(card)
                .is_some_and(|instance| instance.definition().as_str() == "envoy")
        })
        .expect("the opening hand holds the envoy");
    let deck = cards_in(state, 1, "deck");
    let (top, second) = (deck[deck.len() - 1], deck[deck.len() - 2]);
    let deployed = take(&ruleset, state, &declared(0, "deploy", &[envoy]));
    let to_hand: Vec<Event> = deployed
        .trace
        .events()
        .iter()
        .filter(|event| matches!(event, Event::CardMoved { to, .. } if to == &zone("hand")))
        .cloned()
        .collect();
    assert_eq!(to_hand, vec![drawn(top, 1), drawn(second, 1)]);

    // The same load checks apply in a Card Effect, at the catalog path: a literal 0 is
    // `InvalidCount`, a non-int a type mismatch.
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    let path = DefinitionPath::root()
        .key("cards")
        .id("envoy")
        .key("effects")
        .index(0)
        .key("do")
        .index(0)
        .key("draw")
        .key("count");
    for (count, kind) in [
        ("0", DefinitionErrorKind::InvalidCount),
        (
            "true",
            DefinitionErrorKind::ExpressionTypeMismatch {
                expected: FieldType::Int,
                found: FieldType::Bool,
            },
        ),
    ] {
        let bad = edit(
            CATALOG,
            "do: [ { draw: { player: opponent, from: deck, to: hand, count: 1 } } ]",
            &format!(
                "do: [ {{ draw: {{ player: opponent, from: deck, to: hand, count: {count} }} }} ]"
            ),
        );
        match load_card_catalog(&definition, &bad) {
            Err(CatalogLoadError::Catalog(error)) => assert_eq!(
                error,
                CatalogError {
                    path: path.clone(),
                    kind: CatalogErrorKind::InvalidCardEffect {
                        error: Box::new(kind),
                    },
                },
                "the count {count}"
            ),
            other => panic!("expected a catalog error for {count}, got {other:?}"),
        }
    }
}
