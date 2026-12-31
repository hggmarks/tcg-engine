//! Acceptance tests for ticket [81] (#200, ADR-0099): the optional key `set` of the Action Effect
//! `draw`, `set: { state, value }`, sets that instance state on each card the draw moves, right after
//! its move and before the next card moves. A state no card type declares and a value of another type
//! are load errors; the setup `draw` and the automatic `draw` refuse the key. The ruleset, catalog
//! and deck are the fixtures `count-*.yaml`, with a `tapped` state given to the units; each case edits
//! one line.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::card_catalog::{CatalogError, CatalogErrorKind};
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, CardInstanceId, DeclarativeRuleset, Event, GameCreation, GameState,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::Ruleset;
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, FieldType, FieldValue, ReferenceTarget,
    StateName, ZoneId,
};
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, CatalogLoadError, LoadError,
    YamlErrorKind,
};

const RULESET: &str = include_str!("fixtures/count-ruleset.yaml");
const CATALOG: &str = include_str!("fixtures/count-catalog.yaml");
const DECK: &str = include_str!("fixtures/count-deck.yaml");

const DRAW_FOR_OPPONENT: &str = "draw: { player: opponent, from: deck, to: hand, count: 1 }";

/// The units of the fixture have no instance state; the chiefs have `tapped`.
const UNIT_STATES: &str = "      - { name: power, type: int }
    instance_state: []";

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

/// The fixture ruleset with the draw of `draw_for_opponent` drawing `count` cards and setting `set`,
/// the units having a bool `tapped` that starts false.
fn with_set(count: u32, set: &str) -> String {
    let ruleset = edit(
        RULESET,
        UNIT_STATES,
        "      - { name: power, type: int }
    instance_state:
      - { name: tapped, type: bool, init: false }",
    );
    edit(
        &ruleset,
        DRAW_FOR_OPPONENT,
        &format!("draw: {{ player: opponent, from: deck, to: hand, count: {count}, set: {set} }}"),
    )
}

fn created_from(ruleset_yaml: &str, catalog_yaml: &str) -> (DeclarativeRuleset, GameCreation) {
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
    (ruleset, creation)
}

/// The Events of seat 0's `draw_for_opponent`, and the GameState after them.
fn draw_for_opponent(ruleset_yaml: &str) -> (GameState, Vec<Event>, GameState) {
    let (ruleset, creation) = created_from(ruleset_yaml, CATALOG);
    let state = creation.opening.state;
    let action = Action::Declared {
        player: p(0),
        action: ActionId::new("draw_for_opponent"),
        arguments: Vec::new(),
    };
    let drew = ruleset
        .transition(&state, &action)
        .expect("the draw is accepted");
    let events = drew.trace.events().to_vec();
    (state, events, drew.state)
}

/// The Top `count` cards of seat 1's deck, the Top one first.
fn top_of_the_deck(state: &GameState, count: usize) -> Vec<CardInstanceId> {
    let deck = state.zone(p(1), &zone("deck")).expect("the zone exists");
    deck.iter().rev().take(count).copied().collect()
}

fn drawn(card: CardInstanceId) -> Event {
    Event::CardMoved {
        card,
        player: p(1),
        from: zone("deck"),
        to: zone("hand"),
    }
}

fn rested(card: CardInstanceId) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("tapped"),
        value: FieldValue::Bool(true),
    }
}

fn definition_error(ruleset_yaml: &str) -> DefinitionError {
    match load_ruleset_definition(ruleset_yaml) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

fn at_draw() -> DefinitionPath {
    DefinitionPath::root()
        .key("actions")
        .id("draw_for_opponent")
        .key("effects")
        .index(0)
        .key("draw")
}

fn at_draw_set() -> DefinitionPath {
    at_draw().key("set")
}

// ---- run time

#[test]
fn a_draw_sets_a_state_on_each_card_it_moves() {
    let (before, events, after) = draw_for_opponent(&with_set(2, "{ state: tapped, value: true }"));
    let top = top_of_the_deck(&before, 2);
    assert_eq!(
        events,
        [drawn(top[0]), rested(top[0]), drawn(top[1]), rested(top[1]),]
    );
    for card in &top {
        assert_eq!(
            after
                .card(*card)
                .and_then(|card| card.state_value(&StateName::new("tapped"))),
            Some(&FieldValue::Bool(true))
        );
    }

    // A value the card has already changes nothing.
    let (before, events, _) = draw_for_opponent(&with_set(2, "{ state: tapped, value: false }"));
    let top = top_of_the_deck(&before, 2);
    assert_eq!(events, [drawn(top[0]), drawn(top[1])]);

    // A card whose type does not declare the state only moves: the units here have none.
    let text = edit(
        RULESET,
        DRAW_FOR_OPPONENT,
        "draw: { player: opponent, from: deck, to: hand, count: 2, set: { state: tapped, value: true } }",
    );
    let (before, events, _) = draw_for_opponent(&text);
    let top = top_of_the_deck(&before, 2);
    assert_eq!(events, [drawn(top[0]), drawn(top[1])]);
}

// ---- load time

#[test]
fn the_draw_count_is_checked_before_the_set_key() {
    assert_eq!(
        definition_error(&with_set(0, "{ state: asleep, value: true }")),
        DefinitionError {
            path: at_draw().key("count"),
            kind: DefinitionErrorKind::InvalidCount,
        }
    );
}

#[test]
fn a_draw_with_an_undeclared_state_is_a_load_error() {
    let kind = DefinitionErrorKind::DanglingReference {
        target: ReferenceTarget::InstanceState,
        id: "asleep".to_string(),
    };
    assert_eq!(
        definition_error(&with_set(1, "{ state: asleep, value: true }")),
        DefinitionError {
            path: at_draw_set().key("state"),
            kind: kind.clone(),
        }
    );

    // In a Card Effect, at the catalog path.
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    let bad = edit(
        CATALOG,
        "do: [ { draw: { player: opponent, from: deck, to: hand, count: 1 } } ]",
        "do: [ { draw: { player: opponent, from: deck, to: hand, count: 1, set: { state: asleep, value: true } } } ]",
    );
    match load_card_catalog(&definition, &bad) {
        Err(CatalogLoadError::Catalog(error)) => assert_eq!(
            error,
            CatalogError {
                path: DefinitionPath::root()
                    .key("cards")
                    .id("envoy")
                    .key("effects")
                    .index(0)
                    .key("do")
                    .index(0)
                    .key("draw")
                    .key("set")
                    .key("state"),
                kind: CatalogErrorKind::InvalidCardEffect {
                    error: Box::new(kind),
                },
            }
        ),
        other => panic!("expected a catalog error, got {other:?}"),
    }
}

#[test]
fn a_draw_with_a_value_of_another_type_is_a_load_error() {
    assert_eq!(
        definition_error(&with_set(1, "{ state: tapped, value: 3 }")),
        DefinitionError {
            path: at_draw_set().key("value"),
            kind: DefinitionErrorKind::StateValueTypeMismatch {
                state: "tapped".to_string(),
                declared: FieldType::Bool,
                found: FieldType::Int,
            },
        }
    );
}

#[test]
fn the_setup_and_automatic_draws_refuse_the_set_key() {
    let setup = edit(
        RULESET,
        "draw: { player: each, from: deck, to: hand, count: 3 }",
        "draw: { player: each, from: deck, to: hand, count: 3, set: { state: tapped, value: true } }",
    );
    let automatic = edit(
        RULESET,
        "    - id: start
      automatic: []",
        "    - id: start
      automatic:
        - draw: { player: active, from: deck, to: hand, count: 1, set: { state: tapped, value: true } }",
    );
    for (which, text) in [("setup", setup), ("automatic", automatic)] {
        match load_ruleset_definition(&text) {
            Err(LoadError::Yaml(error)) => assert_eq!(
                error.kind,
                YamlErrorKind::UnknownKey {
                    key: "set".to_string()
                },
                "the {which} draw"
            ),
            other => panic!("the {which} draw: expected an unknown key, got {other:?}"),
        }
    }
}
