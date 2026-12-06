//! Acceptance tests for ticket #87: the Response Golden Game (ADR-0039), a scripted Game on the real
//! Response Ruleset, its real catalog and its real sample decks that holds a Fizzle and a response
//! to a response and ends in a Terminal Outcome. Its Event Trace snapshot (ADR-0017) and the
//! snapshot as each Player observed it (ADR-0031) change only by the ignored test
//! `regenerate_response_golden_snapshots`, never by a normal run.

mod common;
#[path = "common/scripts/response_fizzle.rs"]
mod response_fizzle_script;

use common::golden::{
    assert_matches_snapshot, assert_replaying_the_record_reproduces, render_observed,
};
use common::played::{decks, play_game, render, GoldenGame, Played};
use response_fizzle_script::{activate, fast_play, FIZZLE_FOX_0, FIZZLE_HARE_1, HARE_ABILITY};
use tcg_engine::declarative::{DeclarativeRuleset, Event, StackItem, StackSource};
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::ActionId;
use tcg_loader::{load_card_catalog, load_ruleset_definition};

const RESPONSE_RULESET: &str =
    include_str!("../../../rulesets/response-ruleset/response-ruleset.yaml");
const RESPONSE_CATALOG: &str =
    include_str!("../../../rulesets/response-ruleset/response-catalog.yaml");
const RESPONSE_DECK_A: &str = include_str!("../../../rulesets/response-ruleset/decks/deck-a.yaml");
const RESPONSE_DECK_B: &str = include_str!("../../../rulesets/response-ruleset/decks/deck-b.yaml");

const FIZZLE_SNAPSHOT: &str = include_str!("golden/response-fizzle.trace");
const FIZZLE_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/golden/response-fizzle.trace"
);
const FIZZLE_OBSERVED_SNAPSHOTS: [&str; 2] = [
    include_str!("golden/response-fizzle.observed-by-player-0.trace"),
    include_str!("golden/response-fizzle.observed-by-player-1.trace"),
];
const FIZZLE_OBSERVED_PATHS: [&str; 2] = [
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/response-fizzle.observed-by-player-0.trace"
    ),
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/response-fizzle.observed-by-player-1.trace"
    ),
];
const REGENERATE_FIZZLE_COMMAND: &str =
    "cargo test -p tcg-loader --test response_ruleset -- --ignored regenerate_response_golden_snapshots";

fn response() -> DeclarativeRuleset {
    let definition = load_ruleset_definition(RESPONSE_RULESET).expect("the Response Ruleset loads");
    let catalog = load_card_catalog(&definition, RESPONSE_CATALOG).expect("the catalog loads");
    DeclarativeRuleset::new(definition, catalog)
}

/// The Response Golden Game: the Response sample decks, `response_fizzle_script::SEED`.
fn response_fizzle() -> GoldenGame {
    GoldenGame {
        name: response_fizzle_script::NAME,
        seed: response_fizzle_script::SEED,
        script: response_fizzle_script::script(),
    }
}

fn response_decks(ruleset: &DeclarativeRuleset) -> Vec<tcg_engine::deck_list::DeckList> {
    decks(ruleset, [RESPONSE_DECK_A, RESPONSE_DECK_B])
}

fn play_response_fizzle() -> Played {
    let ruleset = response();
    play_game(&ruleset, &response_decks(&ruleset), &response_fizzle())
}

fn render_response_observed(game: &GoldenGame, seat: u32) -> String {
    let ruleset = response();
    render_observed(&ruleset, &response_decks(&ruleset), game, seat)
}

fn is_attack(item: &StackItem) -> bool {
    item.source == StackSource::Action(ActionId::new("attack"))
}

#[test]
fn the_response_fizzle_golden_game_matches_its_snapshot() {
    let played = play_response_fizzle();
    assert_eq!(played.steps.len(), response_fizzle_script::script().len());
    assert_matches_snapshot(
        "response-fizzle",
        FIZZLE_SNAPSHOT,
        &render(&played),
        REGENERATE_FIZZLE_COMMAND,
    );
}

#[test]
fn the_response_fizzle_golden_game_as_observed_by_each_player_matches_its_snapshot() {
    let game = response_fizzle();
    let observed: Vec<String> = (0..2)
        .map(|seat| render_response_observed(&game, seat))
        .collect();
    for (seat, (actual, snapshot)) in observed.iter().zip(FIZZLE_OBSERVED_SNAPSHOTS).enumerate() {
        assert_matches_snapshot(
            &format!("response-fizzle as observed by player {seat}"),
            snapshot,
            actual,
            REGENERATE_FIZZLE_COMMAND,
        );
    }
    // The two Players do not see the same Game: what each observed differs.
    assert_ne!(FIZZLE_OBSERVED_SNAPSHOTS[0], FIZZLE_OBSERVED_SNAPSHOTS[1]);
}

/// The key Events of the Game, asserted outside the snapshot, so a script edit that stops short
/// of the Fizzle, of the response to a response or of the end is caught here and not only by a
/// diff.
#[test]
fn the_response_fizzle_golden_game_holds_a_fizzle_and_a_response_to_a_response() {
    let ruleset = response();
    let decks = response_decks(&ruleset);
    let played = play_game(&ruleset, &decks, &response_fizzle());
    let events: Vec<&Event> = played.steps.iter().flat_map(|(_, events)| events).collect();

    // A Fizzle: an attack item whose bound target is the hare that left.
    let fizzled_attacks: Vec<&StackItem> = events
        .iter()
        .filter_map(|event| match event {
            Event::ItemFizzled { item } if is_attack(item) => Some(item),
            _ => None,
        })
        .collect();
    assert_eq!(fizzled_attacks.len(), 1, "one attack Fizzles");
    assert!(
        fizzled_attacks[0]
            .bound
            .iter()
            .any(|bound| bound.card == FIZZLE_HARE_1
                && bound.param.as_str() == "target"
                && bound.left),
        "the attack that Fizzles targeted the hare, which had left: {:?}",
        fizzled_attacks[0]
    );

    // The Stack is as deep as three items, read from the Events...
    let mut depth = 0_usize;
    let mut deepest = 0_usize;
    for event in &events {
        match event {
            Event::ItemPushed { .. } => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            Event::ItemResolved { .. } | Event::ItemFizzled { .. } => depth -= 1,
            _ => {}
        }
    }
    assert_eq!(deepest, 3, "the deepest Stack of the Game");
    assert_eq!(depth, 0, "every item left the Stack");

    // ...and in the GameState after the Action that pushes the third item: the attack, the hare's
    // ability and the Flash Fox.
    let fox_push = response_fizzle_script::script()
        .iter()
        .position(|action| *action == fast_play(0, FIZZLE_FOX_0))
        .expect("the script plays the Flash Fox as a response");
    let up_to_the_fox = GoldenGame {
        name: "response-fizzle-up-to-the-fox",
        seed: response_fizzle_script::SEED,
        script: response_fizzle_script::script()[..=fox_push].to_vec(),
    };
    let at_depth_3 = play_game(&ruleset, &decks, &up_to_the_fox);
    let stack = at_depth_3.final_state.stack();
    assert_eq!(stack.len(), 3);
    // Bottom to top: seat 0's attack, seat 1's hare ability, seat 0's `fast_play` of the fox.
    assert!(is_attack(&stack[0]) && stack[0].controller == PlayerId(0));
    assert!(
        matches!(
            stack[1].source,
            StackSource::Ability { card, ability } if card == FIZZLE_HARE_1 && ability == HARE_ABILITY
        ) && stack[1].controller == PlayerId(1)
    );
    assert_eq!(
        stack[2].source,
        StackSource::Action(ActionId::new("fast_play"))
    );
    assert_eq!(stack[2].controller, PlayerId(0));
    assert!(stack[2]
        .bound
        .iter()
        .any(|bound| bound.card == FIZZLE_FOX_0));

    // An ability was used and a fast creature was pushed as a response.
    assert!(
        played
            .steps
            .iter()
            .any(|(action, _)| *action == activate(1, FIZZLE_HARE_1, HARE_ABILITY)),
        "the script activates the hare"
    );
    assert!(events.iter().any(|event| matches!(
        event,
        Event::ItemPushed { item }
            if item.source == StackSource::Action(ActionId::new("fast_play"))
                && item.controller == PlayerId(0)
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        Event::ItemPushed { item }
            if matches!(item.source, StackSource::Ability { card, ability }
                if card == FIZZLE_HARE_1 && ability == HARE_ABILITY)
    )));

    // The Game ends in a Terminal Outcome: seat 0 wins by killing seat 1's Leader.
    let outcome = played
        .final_state
        .outcome()
        .expect("the Response Golden Game ends the Game");
    assert_eq!(outcome.winners(), [PlayerId(0)]);
    assert!(played.final_state.stack().is_empty());
}

#[test]
fn replaying_the_record_of_response_fizzle_reproduces_its_game() {
    let ruleset = response();
    let decks = response_decks(&ruleset);
    assert_replaying_the_record_reproduces(&ruleset, &decks, &response_fizzle());
}

/// Rewrites the three snapshots of the Response Golden Game: the Event Trace and the two observed
/// ones. Run it on purpose, and read the diff before committing it. It does not touch the Small or
/// Effects files.
#[test]
#[ignore = "deliberate update: rewrites the Response golden snapshots"]
fn regenerate_response_golden_snapshots() {
    std::fs::write(FIZZLE_PATH, render(&play_response_fizzle()))
        .expect("the Response snapshot is written");
    for (seat, path) in FIZZLE_OBSERVED_PATHS.iter().enumerate() {
        let seat = u32::try_from(seat).expect("a seat");
        std::fs::write(path, render_response_observed(&response_fizzle(), seat))
            .expect("the observed Response snapshot is written");
    }
}
