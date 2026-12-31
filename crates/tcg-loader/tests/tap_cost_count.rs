//! Acceptance tests for ticket [67] (#170, ADR-0076): the `count` of a `tap: { zone, count }` cost is
//! an int Expression, read when the cost is paid, as the `count` of a `draw` is (ADR-0072,
//! `draw_effect_count.rs`). A literal below 1 is `InvalidCount` at load, a non-int is
//! `ExpressionTypeMismatch`; a value of 0 at run time taps nothing, a negative one refuses the Action
//! (`NegativeCount`) with the GameState unchanged and no Events. `{ ref: card.cost }`, the only
//! count there was, still loads and behaves as it did.
//!
//! The ruleset is the real Leader Ruleset with its real catalog and the v12 sample decks, kept as
//! fixtures (ADR-0098); each case edits
//! the one line of `play_character` that pays its cost.

#[path = "common/liveness.rs"]
mod liveness;
#[path = "common/opening.rs"]
mod opening;

use opening::keep_opening_hands;
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Argument, CardInstanceId, DeclarativeRuleset, Event, GameState, Rejection,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Ruleset, Transition};
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, FieldType, FieldValue, ReferenceTarget,
    StateName, ZoneId,
};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition, LoadError};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const DECK_A: &str = include_str!("fixtures/leader-deck-a-v12.yaml");
const DECK_B: &str = include_str!("fixtures/leader-deck-b-v12.yaml");

/// The tap of the cost of `play_character`, as the real ruleset writes it.
const PLAY_COST: &str = "tap: { zone: cost_area, count: { ref: card.cost } }";
/// The end of the `where` of `play_character` and the start of its cost: the other actions that play
/// a card write the same tap, so this is what names the one of `play_character`.
const BEFORE_PLAY_COST: &str = "5 ] } }\n    cost:\n      - ";
const PLAY_WHERE: &str = "where: { lt: [ { count: { zone: character_area, player: active } }, ";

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

/// The real ruleset text with the `count` of the cost of `play_character` written as `count`.
fn with_count(count: &str) -> String {
    edit(
        RULESET,
        &format!("{PLAY_WHERE}{BEFORE_PLAY_COST}{PLAY_COST}"),
        &format!("{PLAY_WHERE}{BEFORE_PLAY_COST}tap: {{ zone: cost_area, count: {count} }}"),
    )
}

fn definition_error(ruleset_yaml: &str) -> DefinitionError {
    match load_ruleset_definition(ruleset_yaml) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

fn at_tap_count() -> DefinitionPath {
    DefinitionPath::root()
        .key("actions")
        .id("play_character")
        .key("cost")
        .index(0)
        .key("tap")
        .key("count")
}

/// The cards of seat 0's `zone_id`, bottom first.
fn cards_in(state: &GameState, zone_id: &str) -> Vec<CardInstanceId> {
    state
        .zone(p(0), &zone(zone_id))
        .expect("the zone exists")
        .to_vec()
}

fn moved(card: CardInstanceId, from: &str, to: &str) -> Event {
    Event::CardMoved {
        card,
        player: p(0),
        from: zone(from),
        to: zone(to),
    }
}

/// A Game of the real ruleset in which seat 0 may play: Turn 1, in Main, with `don` DON!! cards in
/// the cost area, all active, and the returned `pebble_imp` in the hand (an arrangement: Events
/// applied to the GameState, not a transition).
fn game(ruleset_yaml: &str, don: usize) -> (DeclarativeRuleset, GameState, CardInstanceId) {
    let definition = load_ruleset_definition(ruleset_yaml).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<DeckList> = [DECK_A, DECK_B]
        .iter()
        .map(|deck| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), deck)
                .expect("the sample deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    let creation = ruleset
        .create_game(&decks, Seed(1))
        .expect("the decks create a game");
    let mut state = keep_opening_hands(&ruleset, &creation.opening).0;
    while cards_in(&state, "cost_area").len() < don {
        let top = *cards_in(&state, "don_deck")
            .last()
            .expect("the DON!! deck holds a card");
        state
            .apply(&moved(top, "don_deck", "cost_area"))
            .expect("the arranged Event is accepted");
    }
    let imp = state
        .cards()
        .iter()
        .find(|card| {
            card.owner() == p(0)
                && card.definition().as_str() == "pebble_imp"
                && state.zone_of(card.id()) == Some(&zone("deck"))
        })
        .map(|card| card.id())
        .expect("seat 0's deck holds a pebble_imp");
    state
        .apply(&moved(imp, "deck", "hand"))
        .expect("the arranged Event is accepted");
    (ruleset, state, imp)
}

fn play(card: CardInstanceId) -> Action {
    Action::Declared {
        player: p(0),
        action: ActionId::new("play_character"),
        arguments: vec![Argument::Card(card)],
    }
}

fn tapped(card: CardInstanceId) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("tapped"),
        value: FieldValue::Bool(true),
    }
}

/// The `tapped` Events of `events`.
fn taps(events: &[Event]) -> Vec<Event> {
    events
        .iter()
        .filter(|event| {
            matches!(event, Event::CardStateChanged { state, .. } if state.as_str() == "tapped")
        })
        .cloned()
        .collect()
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

// ---- run time

#[test]
fn a_tap_cost_count_is_a_literal_or_an_int_expression() {
    // A literal 2 loads and rests the first two active DON!! cards, in list order; `add: [1, 1]` is
    // the same 2.
    for count in ["2", "{ add: [1, 1] }"] {
        let (ruleset, state, imp) = game(&with_count(count), 3);
        let don = cards_in(&state, "cost_area");
        let played = take(&ruleset, &state, &play(imp));
        assert_eq!(
            taps(played.trace.events()),
            vec![tapped(don[0]), tapped(don[1])],
            "the count {count}"
        );
    }
    // The only count there was, a ref, still loads and rests the cost of the card: the `pebble_imp`
    // costs 1.
    let (ruleset, state, imp) = game(RULESET, 3);
    let don = cards_in(&state, "cost_area");
    let played = take(&ruleset, &state, &play(imp));
    assert_eq!(taps(played.trace.events()), vec![tapped(don[0])]);
}

#[test]
fn a_tap_cost_count_of_zero_at_run_time_taps_nothing() {
    // `sub: [1, 1]` is 0: no `tapped` Event, and the Character is played.
    let (ruleset, state, imp) = game(&with_count("{ sub: [1, 1] }"), 3);
    let played = take(&ruleset, &state, &play(imp));
    assert!(taps(played.trace.events()).is_empty());
    assert_eq!(played.state.zone_of(imp), Some(&zone("character_area")));
}

#[test]
fn a_negative_tap_cost_count_refuses_the_action() {
    // `sub: [0, 1]` is -1: the Action is refused with the value, and the GameState is as it was.
    let (ruleset, state, imp) = game(&with_count("{ sub: [0, 1] }"), 3);
    let before = state.clone();
    assert_eq!(
        ruleset.transition(&state, &play(imp)),
        Err(Rejection::NegativeCount { value: -1 })
    );
    assert_eq!(state, before);
}

// ---- load time

#[test]
fn a_tap_cost_count_literal_of_zero_is_a_load_error() {
    // A literal below 1 is `InvalidCount`, at the `count` key of the tap, as the literal of a draw.
    for literal in ["0", "-1"] {
        assert_eq!(
            definition_error(&with_count(literal)),
            DefinitionError {
                path: at_tap_count(),
                kind: DefinitionErrorKind::InvalidCount,
            },
            "the literal {literal}"
        );
    }
}

#[test]
fn a_tap_cost_count_is_checked_after_the_zone_and_before_the_tapped_state() {
    // The order is the zone, then the count, then the `tapped` state (ADR-0076, as ADR-0015 says for
    // a ref). A dangling zone with a literal 0 reports the zone.
    let dangling = edit(
        &with_count("0"),
        "tap: { zone: cost_area, count: 0 }",
        "tap: { zone: nowhere, count: 0 }",
    );
    assert_eq!(
        definition_error(&dangling),
        DefinitionError {
            path: DefinitionPath::root()
                .key("actions")
                .id("play_character")
                .key("cost")
                .index(0)
                .key("tap")
                .key("zone"),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "nowhere".to_string(),
            },
        }
    );
    // No card type declares `tapped` (each declaration is renamed): a literal 0 reports the count,
    // which comes before the `tapped` state, and a valid count reports the state.
    let untappable = |text: &str| text.replace("name: tapped,", "name: spun,");
    assert_eq!(
        definition_error(&untappable(&with_count("0"))),
        DefinitionError {
            path: at_tap_count(),
            kind: DefinitionErrorKind::InvalidCount,
        }
    );
    let error = definition_error(&untappable(RULESET));
    assert_ne!(error.kind, DefinitionErrorKind::InvalidCount);
    assert_eq!(
        error.path,
        DefinitionPath::root()
            .key("actions")
            .id("play_character")
            .key("cost")
            .index(0)
            .key("tap"),
        "{error:?}"
    );
}

#[test]
fn a_tap_cost_count_that_is_not_an_int_is_a_load_error() {
    // A non-int Expression is a type mismatch, at the `count` key.
    assert_eq!(
        definition_error(&with_count("true")),
        DefinitionError {
            path: at_tap_count(),
            kind: DefinitionErrorKind::ExpressionTypeMismatch {
                expected: FieldType::Int,
                found: FieldType::Bool,
            },
        }
    );
}
