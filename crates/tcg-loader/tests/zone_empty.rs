//! Acceptance tests for ticket [72] (#191, ADR-0083): the win condition `zone_empty: <zone>`, which
//! holds for a Player who has no card in that zone in the GameState a transition produced, whatever
//! emptied it. It is judged whenever the win conditions are, once at the end of a transition or of
//! Game creation (ADR-0014), so no `DrawFromEmptyZone` is needed.
//!
//! The tests use a small ruleset written here (`ruleset_text`). The deck has 6 cards and setup draws
//! as many as the `life` of the Player's chief (a Setup Count, ADR-0070), so the chief chooses how
//! many cards a deck holds: `brim` 6, `two_left` 2, `one_left` 1, `none_left` 0.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Argument, CardInstanceId, DeclarativeRuleset, Event, GameCreation, GameState, Loss,
    LossReason,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Ruleset, Transition};
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, ReferenceTarget, WinConditionId, ZoneId,
};
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, LoadError, YamlErrorKind,
};

const CATALOG: &str = "
meta: { ruleset: empties, ruleset_version: 1 }
cards:
  - { id: brim,      type: chief, fields: { life: 0 } }
  - { id: two_left,  type: chief, fields: { life: 4 } }
  - { id: one_left,  type: chief, fields: { life: 5 } }
  - { id: none_left, type: chief, fields: { life: 6 } }
  - id: scholar
    type: pawn
    fields: {}
    effects:
      - on: { enter: field }
        do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ]
";

/// The one win condition most tests declare.
const EMPTIED: &str = "  - { id: emptied, when: { zone_empty: deck }, loser: owner }\n";
/// The condition of an empty draw.
const STARVED: &str = "  - { id: starved, when: { draw_from_empty: deck }, loser: owner }\n";

/// The ruleset text: `end_steps` are the automatic steps of the End Phase and `conditions` the
/// lines of `win_conditions`.
fn ruleset_text(end_steps: &str, conditions: &str) -> String {
    format!(
        "
meta: {{ id: empties, version: 1 }}
parameters: {{ players: 2, starting_player: 0 }}
zones:
  - {{ id: deck,       visibility: hidden, ordered: true }}
  - {{ id: hand,       visibility: owner,  ordered: false }}
  - {{ id: field,      visibility: public, ordered: false }}
  - {{ id: trash,      visibility: public, ordered: true }}
  - {{ id: chief_area, visibility: public, ordered: false }}
card_types:
  - id: chief
    fields: [ {{ name: life, type: int }} ]
    instance_state: []
    effects: false
  - id: pawn
    fields: []
    instance_state: []
    effects: true
inputs:
  - {{ id: chief, card_types: [chief], size: 1, zone: chief_area }}
  - {{ id: main,  card_types: [pawn],  size: 6, max_copies: 6, zone: deck }}
effects:
  active_zone: field
setup:
  - draw: {{ player: each, from: deck, to: hand, count: {{ ref: chief.life }} }}
turn:
  phases:
    - id: draw
      automatic:
        - if: {{ first_turn: {{}} }}
          then: []
          else:
            - draw: {{ player: active, from: deck, to: hand, count: 1 }}
    - id: main
      actions: [deploy, mill, mill_theirs, mill_both, draw_two, pass_turn]
    - id: end
      automatic: [{end_steps}]
actions:
  - id: deploy
    params:
      - {{ name: card, zone: hand, card_type: pawn }}
    effects:
      - move: {{ card: {{ ref: card }}, to: field }}
  - id: mill
    effects: [ {{ draw: {{ player: active, from: deck, to: trash, count: 1 }} }} ]
  - id: mill_theirs
    effects: [ {{ draw: {{ player: opponent, from: deck, to: trash, count: 1 }} }} ]
  - id: mill_both
    effects:
      - draw: {{ player: active, from: deck, to: trash, count: 1 }}
      - draw: {{ player: opponent, from: deck, to: trash, count: 1 }}
  - id: draw_two
    effects: [ {{ draw: {{ player: active, from: deck, to: hand, count: 2 }} }} ]
  - id: pass_turn
    effects: [ {{ end_turn: {{}} }} ]
win_conditions:
{conditions}"
    )
}

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

fn loss(seat: u32, reason: &str) -> Loss {
    Loss {
        player: p(seat),
        reason: LossReason::WinCondition(WinConditionId::new(reason)),
    }
}

fn declared(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: p(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

/// The ruleset and a new Game of it in which seat 0 has the chief `chiefs[0]` and seat 1
/// `chiefs[1]`.
fn created(text: &str, chiefs: [&str; 2]) -> (DeclarativeRuleset, GameCreation) {
    let definition = load_ruleset_definition(text).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<DeckList> = chiefs
        .iter()
        .map(|chief| {
            let yaml = format!(
                "inputs:
  - input: chief
    cards:
      - {{ card: {chief}, count: 1 }}
  - input: main
    cards:
      - {{ card: scholar, count: 6 }}
"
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

/// Asserts that the transition that produced `state` and `events` ended the Game with exactly
/// `losses`, as its last Event, and that no draw from an empty zone happened in it.
fn assert_ended_with(state: &GameState, events: &[Event], losses: &[Loss], what: &str) {
    assert_eq!(
        events.last(),
        Some(&Event::GameEnded {
            losses: losses.to_vec()
        }),
        "{what}: {events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Event::DrawFromEmptyZone { .. })),
        "{what}: no card was drawn from an empty zone: {events:?}"
    );
    let outcome = state.outcome().unwrap_or_else(|| panic!("{what}: ended"));
    assert_eq!(outcome.losses(), losses, "{what}");
}

// ---- a deck at 0 loses

#[test]
fn a_player_whose_deck_reaches_0_cards_loses_in_the_transition_that_emptied_it() {
    let plain = ruleset_text("", EMPTIED);

    // The Draw Phase: seat 1 draws its last card at the start of Turn 2.
    let (ruleset, creation) = created(&plain, ["brim", "one_left"]);
    let opening = &creation.opening.state;
    assert_eq!(opening.outcome(), None, "a deck of 1 is no loss");
    let turn_2 = take(&ruleset, opening, &declared(0, "pass_turn", &[]));
    assert!(cards_in(&turn_2.state, 1, "deck").is_empty());
    assert_ended_with(
        &turn_2.state,
        turn_2.trace.events(),
        &[loss(1, "emptied")],
        "the Draw Phase",
    );
    assert_eq!(
        turn_2.state.outcome().map(|o| o.winners()),
        Some(&[p(0)][..])
    );

    // An ability's draw: the pawn that enters the field draws its controller's last card.
    let (ruleset, creation) = created(&plain, ["one_left", "brim"]);
    let opening = &creation.opening.state;
    let pawn = cards_in(opening, 0, "hand")[0];
    let played = take(&ruleset, opening, &declared(0, "deploy", &[pawn]));
    assert!(cards_in(&played.state, 0, "deck").is_empty());
    assert_ended_with(
        &played.state,
        played.trace.events(),
        &[loss(0, "emptied")],
        "an ability's draw",
    );

    // A draw to the trash, of the acting Player's deck and of the opponent's: the Player whose deck
    // it was loses, whoever acted.
    for (action, chiefs, loser) in [
        ("mill", ["one_left", "brim"], 0),
        ("mill_theirs", ["brim", "one_left"], 1),
    ] {
        let (ruleset, creation) = created(&plain, chiefs);
        let milled = take(&ruleset, &creation.opening.state, &declared(0, action, &[]));
        assert!(cards_in(&milled.state, loser, "deck").is_empty());
        assert_eq!(cards_in(&milled.state, loser, "trash").len(), 1);
        assert_ended_with(
            &milled.state,
            milled.trace.events(),
            &[loss(loser, "emptied")],
            action,
        );
    }

    // A move to the trash in a turn step: the End Phase moves seat 0's last card. The rest of the
    // transition still runs, and the Loss comes last.
    let moving = ruleset_text(
        " { move: { player: active, from: deck, to: trash, count: 1, position: top } } ",
        EMPTIED,
    );
    let (ruleset, creation) = created(&moving, ["one_left", "brim"]);
    let turn_2 = take(
        &ruleset,
        &creation.opening.state,
        &declared(0, "pass_turn", &[]),
    );
    assert!(cards_in(&turn_2.state, 0, "deck").is_empty());
    assert_ended_with(
        &turn_2.state,
        turn_2.trace.events(),
        &[loss(0, "emptied")],
        "a move in a turn step",
    );
}

#[test]
fn a_deck_of_1_card_does_not_lose() {
    let (ruleset, creation) = created(&ruleset_text("", EMPTIED), ["two_left", "one_left"]);
    let opening = &creation.opening.state;
    assert_eq!(opening.outcome(), None);
    assert_eq!(cards_in(opening, 1, "deck").len(), 1);

    let milled = take(&ruleset, opening, &declared(0, "mill", &[]));
    assert_eq!(cards_in(&milled.state, 0, "deck").len(), 1);
    assert_eq!(milled.state.outcome(), None);
    assert!(!milled
        .trace
        .events()
        .iter()
        .any(|event| matches!(event, Event::GameEnded { .. })));
}

#[test]
fn a_deck_emptied_by_setup_loses_at_creation() {
    let (_, creation) = created(&ruleset_text("", EMPTIED), ["brim", "none_left"]);
    let opening = &creation.opening.state;
    assert!(cards_in(opening, 1, "deck").is_empty());
    assert_ended_with(
        opening,
        creation.opening.trace.events(),
        &[loss(1, "emptied")],
        "setup",
    );
    assert_eq!(opening.outcome().map(|o| o.winners()), Some(&[p(0)][..]));
}

#[test]
fn both_decks_reaching_0_cards_in_one_transition_is_a_drawn_game() {
    let (ruleset, creation) = created(&ruleset_text("", EMPTIED), ["one_left", "one_left"]);
    let both = take(
        &ruleset,
        &creation.opening.state,
        &declared(0, "mill_both", &[]),
    );
    assert_ended_with(
        &both.state,
        both.trace.events(),
        &[loss(0, "emptied"), loss(1, "emptied")],
        "both decks",
    );
    let outcome = both.state.outcome().expect("the Game ended");
    assert!(outcome.is_drawn_game());
    assert!(outcome.winners().is_empty());
}

#[test]
fn a_player_meeting_two_defeat_conditions_has_one_loss() {
    // A draw of 2 from a deck of 1 empties the deck and finds it empty: both conditions hold, and
    // the reason is the first in declaration order.
    for (conditions, reason) in [
        (format!("{STARVED}{EMPTIED}"), "starved"),
        (format!("{EMPTIED}{STARVED}"), "emptied"),
    ] {
        let (ruleset, creation) = created(&ruleset_text("", &conditions), ["one_left", "brim"]);
        let drawn = take(
            &ruleset,
            &creation.opening.state,
            &declared(0, "draw_two", &[]),
        );
        let events = drawn.trace.events();
        assert!(events.contains(&Event::DrawFromEmptyZone {
            player: p(0),
            zone: zone("deck"),
        }));
        assert!(cards_in(&drawn.state, 0, "deck").is_empty());
        assert_eq!(
            events.last(),
            Some(&Event::GameEnded {
                losses: vec![loss(0, reason)]
            }),
            "{events:?}"
        );
    }
}

// ---- load errors

#[test]
fn zone_empty_of_an_undeclared_zone_is_a_dangling_reference() {
    let text = ruleset_text(
        "",
        "  - { id: emptied, when: { zone_empty: graveyard }, loser: owner }\n",
    );
    assert_eq!(
        load_ruleset_definition(&text),
        Err(LoadError::Definition(DefinitionError {
            path: DefinitionPath::root()
                .key("win_conditions")
                .id("emptied")
                .key("when")
                .key("zone_empty"),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "graveyard".to_string(),
            },
        }))
    );
}

#[test]
fn a_when_with_zone_empty_and_another_key_is_a_load_error() {
    for when in [
        "{ zone_empty: deck, draw_from_empty: deck }",
        "{ zone_empty: deck, eq: [1, 1] }",
    ] {
        let text = ruleset_text(
            "",
            &format!("  - {{ id: emptied, when: {when}, loser: owner }}\n"),
        );
        let Err(LoadError::Yaml(error)) = load_ruleset_definition(&text) else {
            panic!("`{when}` is not a syntax error");
        };
        assert_eq!(
            error.path,
            DefinitionPath::root()
                .key("win_conditions")
                .index(0)
                .key("when"),
            "{when}"
        );
        assert!(
            matches!(&error.kind, YamlErrorKind::Malformed { message }
                if message.contains("a `when` names one condition")),
            "{when}: {:?}",
            error.kind
        );
    }
}

#[test]
fn a_when_that_is_a_list_names_the_forms_it_expects() {
    let text = ruleset_text("", "  - { id: emptied, when: [deck], loser: owner }\n");
    let Err(LoadError::Yaml(error)) = load_ruleset_definition(&text) else {
        panic!("a list is not a `when`");
    };
    assert!(
        matches!(&error.kind, YamlErrorKind::Malformed { message }
            if message.contains("`draw_from_empty: <zone>`, `zone_empty: <zone>` or an expression")),
        "{:?}",
        error.kind
    );
}
