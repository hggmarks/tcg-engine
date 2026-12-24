//! Acceptance tests for ticket [63] (ADR-0071): `draw` in an action's `effects` (any action, pushed
//! ones too) names its Player as `active` or `opponent` (the acting Player's opponent), and in a Card
//! Effect as `controller`, `active` or `opponent` (the controller's opponent). In an action
//! `controller` is still `ControllerOutsideCardEffect` and `each` or anything else still
//! `UnknownEffectPlayer`; `opponent` needs exactly 2 Players. No Event is new: a draw is a
//! `CardMoved` of each card, and an empty `from` is one `DrawFromEmptyZone` for the drawer.
//!
//! The ruleset, catalog and deck are the fixtures `count-*.yaml`; each load error is made by editing
//! one line of the ruleset text. A Player opens with the hand `envoy`, `herald`, `steward` (drawn in
//! that order) and the Life Zone of the chief `elder` (3 cards) dealt from the nine `pawn`.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::card_catalog::{CatalogError, CatalogErrorKind};
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Argument, CardInstanceId, DeclarativeRuleset, Event, GameCreation, GameState,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Ruleset, Transition};
use tcg_engine::ruleset_definition::{ActionId, DefinitionError, DefinitionErrorKind, ZoneId};
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, CatalogLoadError, LoadError,
};

const RULESET: &str = include_str!("fixtures/count-ruleset.yaml");
const CATALOG: &str = include_str!("fixtures/count-catalog.yaml");
const DECK: &str = include_str!("fixtures/count-deck.yaml");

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

fn ruleset_of(ruleset_yaml: &str) -> DeclarativeRuleset {
    let definition = load_ruleset_definition(ruleset_yaml).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    DeclarativeRuleset::new(definition, catalog)
}

fn created_with(chiefs: [&str; 2]) -> (DeclarativeRuleset, GameCreation) {
    let ruleset = ruleset_of(RULESET);
    let decks: Vec<DeckList> = chiefs
        .iter()
        .map(|chief| {
            let yaml = edit(
                DECK,
                "{ card: elder, count: 1 }",
                &format!("{{ card: {chief}, count: 1 }}"),
            );
            load_deck_list(ruleset.definition(), ruleset.catalog(), &yaml)
                .expect("the deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    let creation = ruleset
        .create_game(&decks, Seed(1))
        .expect("the decks create a game");
    (ruleset, creation)
}

fn created() -> (DeclarativeRuleset, GameCreation) {
    created_with(["elder", "elder"])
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

/// The top card of a zone of `seat`: the last of its list.
fn top_of(state: &GameState, seat: u32, zone_id: &str) -> CardInstanceId {
    *cards_in(state, seat, zone_id)
        .last()
        .expect("the zone is not empty")
}

fn drawn(card: CardInstanceId, seat: u32, from: &str) -> Event {
    Event::CardMoved {
        card,
        player: p(seat),
        from: zone(from),
        to: zone("hand"),
    }
}

/// The card of the hand of `seat` whose definition is `id`.
fn in_hand(state: &GameState, seat: u32, id: &str) -> CardInstanceId {
    cards_in(state, seat, "hand")
        .into_iter()
        .find(|&card| {
            state
                .card(card)
                .is_some_and(|instance| instance.definition().as_str() == id)
        })
        .unwrap_or_else(|| panic!("the hand of seat {seat} holds {id}"))
}

fn definition_error(ruleset_yaml: &str) -> DefinitionError {
    match load_ruleset_definition(ruleset_yaml) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

fn at_draw_player(action: &str) -> DefinitionPath {
    DefinitionPath::root()
        .key("actions")
        .id(action)
        .key("effects")
        .index(0)
        .key("draw")
        .key("player")
}

// ---- an action draws

#[test]
fn an_action_draws_for_the_opponent() {
    let (ruleset, creation) = created();
    let state = &creation.opening.state;
    let top = top_of(state, 1, "deck");
    let before = state.clone();

    let drew = take(&ruleset, state, &declared(0, "draw_for_opponent", &[]));
    // Exactly one Event: the top card of the deck of the opponent of the acting Player goes to the
    // hand of that opponent.
    assert_eq!(drew.trace.events().to_vec(), vec![drawn(top, 1, "deck")]);
    assert_eq!(cards_in(&drew.state, 1, "hand").len(), 4);
    assert_eq!(cards_in(&drew.state, 1, "hand").last(), Some(&top));
    assert_eq!(cards_in(&drew.state, 0, "hand"), cards_in(state, 0, "hand"));
    assert_eq!(*state, before, "the prior state is untouched");

    // The acting Player is the opponent of the other one: seat 1 draws for seat 0.
    let turn_2 = take(&ruleset, &drew.state, &declared(0, "pass_turn", &[])).state;
    let top_0 = top_of(&turn_2, 0, "deck");
    let back = take(&ruleset, &turn_2, &declared(1, "draw_for_opponent", &[]));
    assert_eq!(back.trace.events().to_vec(), vec![drawn(top_0, 0, "deck")]);
}

#[test]
fn an_action_draws_for_the_active_player() {
    let (ruleset, creation) = created();
    let state = &creation.opening.state;
    let top = top_of(state, 0, "deck");
    let drew = take(&ruleset, state, &declared(0, "draw_for_active", &[]));
    assert_eq!(drew.trace.events().to_vec(), vec![drawn(top, 0, "deck")]);

    let turn_2 = take(&ruleset, &drew.state, &declared(0, "pass_turn", &[])).state;
    let top_1 = top_of(&turn_2, 1, "deck");
    let drew_1 = take(&ruleset, &turn_2, &declared(1, "draw_for_active", &[]));
    assert_eq!(
        drew_1.trace.events().to_vec(),
        vec![drawn(top_1, 1, "deck")]
    );
}

#[test]
fn an_action_draw_moves_the_top_cards_in_order_and_records_one_fact_for_an_empty_zone() {
    // Two cards of the Life Zone of the opponent (3 cards): the top one first.
    let (ruleset, creation) = created();
    let state = &creation.opening.state;
    let life = cards_in(state, 1, "life");
    let (top, second) = (life[2], life[1]);
    let two = take(&ruleset, state, &declared(0, "draw_two_for_opponent", &[]));
    assert_eq!(
        two.trace.events().to_vec(),
        vec![drawn(top, 1, "life"), drawn(second, 1, "life")]
    );

    // An empty `from`: one `DrawFromEmptyZone` for the drawer, not one per missing card.
    let (ruleset, creation) = created_with(["elder", "bare"]);
    let empty = take(
        &ruleset,
        &creation.opening.state,
        &declared(0, "draw_two_for_opponent", &[]),
    );
    assert_eq!(
        empty.trace.events().to_vec(),
        vec![Event::DrawFromEmptyZone {
            player: p(1),
            zone: zone("life"),
        }]
    );
}

#[test]
fn a_card_effect_draws_for_the_opponent_the_active_player_and_its_controller() {
    let (ruleset, creation) = created();
    let state = &creation.opening.state;

    // `envoy`: `draw: { player: opponent }`, the controller's opponent.
    let envoy = in_hand(state, 0, "envoy");
    let top_1 = top_of(state, 1, "deck");
    let after_envoy = take(&ruleset, state, &declared(0, "deploy", &[envoy]));
    let events = after_envoy.trace.events();
    assert_eq!(
        events.first(),
        Some(&Event::CardMoved {
            card: envoy,
            player: p(0),
            from: zone("hand"),
            to: zone("field"),
        })
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, Event::CardMoved { to, .. } if to == &zone("hand")))
            .cloned()
            .collect::<Vec<_>>(),
        vec![drawn(top_1, 1, "deck")]
    );

    // `herald`: `draw: { player: active }`; `steward`: `draw: { player: controller }`. Seat 0 is
    // both the Active Player and the controller on its own Turn.
    for id in ["herald", "steward"] {
        let card = in_hand(&after_envoy.state, 0, id);
        let top_0 = top_of(&after_envoy.state, 0, "deck");
        let deployed = take(
            &ruleset,
            &after_envoy.state,
            &declared(0, "deploy", &[card]),
        );
        assert_eq!(
            deployed
                .trace
                .events()
                .iter()
                .filter(|event| matches!(event, Event::CardMoved { to, .. } if to == &zone("hand")))
                .cloned()
                .collect::<Vec<_>>(),
            vec![drawn(top_0, 0, "deck")],
            "{id}"
        );
    }
}

#[test]
fn a_card_effect_draws_by_each_selector_when_its_controller_is_not_the_active_player() {
    // The `probe` of seat 1 is the top card of its deck. Seat 0 is the Active Player and takes
    // `draw_for_opponent`, which draws the probe into seat 1's hand: the probe's trigger
    // (`on: { enter: hand }`) runs with seat 1 as its controller while seat 0 is the Active Player,
    // so `controller`, `active` and `opponent` name different Players. `opponent` is the
    // controller's opponent (seat 0), `active` is seat 0 and `controller` is seat 1.
    let expected_drawer = [("opponent", 0), ("active", 0), ("controller", 1)];
    for (selector, drawer) in expected_drawer {
        let catalog = format!(
            "{CATALOG}  - {{ id: filler, type: unit, fields: {{ name: \"Filler\", power: 1 }} }}
  - id: probe
    type: unit
    fields: {{ name: \"Probe\", power: 1 }}
    effects:
      - on: {{ enter: hand }}
        do: [ {{ draw: {{ player: {selector}, from: deck, to: hand, count: 1 }} }} ]
"
        );
        let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
        let catalog = load_card_catalog(&definition, &catalog).expect("the catalog loads");
        let ruleset = DeclarativeRuleset::new(definition, catalog);
        // Bottom first: 5 pawns, the probe, 3 fillers (dealt to the Life Zone), then the hand.
        let probe_deck = edit(
            DECK,
            "      - { card: pawn, count: 9 }\n",
            "      - { card: pawn, count: 5 }\n      - { card: probe, count: 1 }\n      - { card: filler, count: 3 }\n",
        );
        let decks: Vec<DeckList> = [DECK, probe_deck.as_str()]
            .iter()
            .map(|yaml| {
                load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                    .expect("the deck is legal")
            })
            .collect();
        liveness::assert_live(&ruleset, &decks);
        let creation = ruleset
            .create_game(&decks, Seed(1))
            .expect("the decks create a game");
        let state = &creation.opening.state;
        assert_eq!(state.active_player(), p(0));

        let deck_0 = cards_in(state, 0, "deck");
        let deck_1 = cards_in(state, 1, "deck");
        let probe = *deck_1.last().expect("seat 1's deck has a top");
        assert_eq!(
            state
                .card(probe)
                .map(|instance| instance.definition().as_str()),
            Some("probe")
        );
        // What each Player's deck shows on top once the probe has been drawn.
        let top_0 = *deck_0.last().expect("seat 0's deck has a top");
        let top_1_after = deck_1[deck_1.len() - 2];
        let drawn_card = if drawer == 0 { top_0 } else { top_1_after };

        let step = take(&ruleset, state, &declared(0, "draw_for_opponent", &[]));
        let to_hand: Vec<Event> = step
            .trace
            .events()
            .iter()
            .filter(|event| matches!(event, Event::CardMoved { to, .. } if to == &zone("hand")))
            .cloned()
            .collect();
        assert_eq!(
            to_hand,
            vec![drawn(probe, 1, "deck"), drawn(drawn_card, drawer, "deck")],
            "`{selector}` of a card of seat 1 while seat 0 is the Active Player"
        );
    }
}

// ---- the load errors of the Player of a `draw`

#[test]
fn controller_in_an_actions_draw_is_still_a_load_error() {
    let yaml = edit(
        RULESET,
        "draw: { player: opponent, from: deck, to: hand, count: 1 }",
        "draw: { player: controller, from: deck, to: hand, count: 1 }",
    );
    assert_eq!(
        definition_error(&yaml),
        DefinitionError {
            path: at_draw_player("draw_for_opponent"),
            kind: DefinitionErrorKind::ControllerOutsideCardEffect,
        }
    );
}

#[test]
fn each_and_any_other_player_of_a_draw_is_an_unknown_effect_player() {
    for player in ["each", "nobody"] {
        let yaml = edit(
            RULESET,
            "draw: { player: active, from: deck, to: hand, count: 1 }",
            &format!("draw: {{ player: {player}, from: deck, to: hand, count: 1 }}"),
        );
        assert_eq!(
            definition_error(&yaml),
            DefinitionError {
                path: at_draw_player("draw_for_active"),
                kind: DefinitionErrorKind::UnknownEffectPlayer {
                    player: player.to_string(),
                },
            },
            "the player `{player}`"
        );
    }
}

#[test]
fn each_in_a_card_effect_draw_is_an_unknown_effect_player() {
    let yaml = edit(
        CATALOG,
        "do: [ { draw: { player: opponent, from: deck, to: hand, count: 1 } } ]",
        "do: [ { draw: { player: each, from: deck, to: hand, count: 1 } } ]",
    );
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    match load_card_catalog(&definition, &yaml) {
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
                    .key("player"),
                kind: CatalogErrorKind::InvalidCardEffect {
                    error: Box::new(DefinitionErrorKind::UnknownEffectPlayer {
                        player: "each".to_string(),
                    }),
                },
            }
        ),
        other => panic!("expected a catalog error, got {other:?}"),
    }
}

#[test]
fn opponent_in_a_draw_needs_two_players() {
    let three = edit(
        RULESET,
        "parameters:\n  players: 2",
        "parameters:\n  players: 3",
    );
    assert_eq!(
        definition_error(&three),
        DefinitionError {
            path: at_draw_player("draw_for_opponent"),
            kind: DefinitionErrorKind::OpponentNeedsTwoPlayers { players: 3 },
        }
    );
}
