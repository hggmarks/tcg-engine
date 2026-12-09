//! Acceptance tests for ticket [63] (ADR-0069): the Leader Golden Game `leader-life-out`, a scripted
//! Game on the real Leader Ruleset, its real catalog and its real sample decks that holds a Leader
//! attack, a Life card moved to the hand, a tie and ends by a winning hit on a Leader whose Life Zone
//! is empty. Its Event Trace snapshot (ADR-0017) and the snapshot as each Player observed it
//! (ADR-0031) change only by the ignored test `regenerate_leader_golden_snapshots`, never by a normal
//! run. Its Game Record (ADR-0055) is in `golden_records.rs` and its Observed Steps (ADR-0056) in
//! `golden_observed_steps.rs`; the three share the script of `common/scripts/leader.rs`.

mod common;
#[path = "common/scripts/leader.rs"]
mod leader_script;

use std::collections::BTreeMap;

use common::golden::{
    assert_matches_snapshot, assert_replaying_the_record_reproduces, render_observed,
};
use common::played::{decks, play_game, render, GoldenGame, Played};
use tcg_engine::card_catalog::CardId;
use tcg_engine::declarative::{Action, CardInstanceId, DeclarativeRuleset, Event};
use tcg_engine::ruleset_definition::{FieldName, FieldValue};
use tcg_loader::{load_card_catalog, load_ruleset_definition};

const LEADER_RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const LEADER_CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const LEADER_DECK_A: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-a.yaml");
const LEADER_DECK_B: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-b.yaml");

const SNAPSHOT: &str = include_str!("golden/leader-life-out.trace");
const SNAPSHOT_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/golden/leader-life-out.trace"
);
const OBSERVED_SNAPSHOTS: [&str; 2] = [
    include_str!("golden/leader-life-out.observed-by-player-0.trace"),
    include_str!("golden/leader-life-out.observed-by-player-1.trace"),
];
const OBSERVED_PATHS: [&str; 2] = [
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/leader-life-out.observed-by-player-0.trace"
    ),
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/leader-life-out.observed-by-player-1.trace"
    ),
];
const REGENERATE_COMMAND: &str =
    "cargo test -p tcg-loader --test leader_golden_game -- --ignored regenerate_leader_golden_snapshots";

fn leader() -> DeclarativeRuleset {
    let definition = load_ruleset_definition(LEADER_RULESET).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, LEADER_CATALOG).expect("the catalog loads");
    DeclarativeRuleset::new(definition, catalog)
}

fn leader_decks(ruleset: &DeclarativeRuleset) -> Vec<tcg_engine::deck_list::DeckList> {
    decks(ruleset, [LEADER_DECK_A, LEADER_DECK_B])
}

fn leader_life_out() -> GoldenGame {
    GoldenGame {
        name: leader_script::NAME,
        seed: leader_script::SEED,
        script: leader_script::script(),
    }
}

fn play_leader_life_out() -> Played {
    let ruleset = leader();
    play_game(&ruleset, &leader_decks(&ruleset), &leader_life_out())
}

fn render_leader_observed(seat: u32) -> String {
    let ruleset = leader();
    render_observed(&ruleset, &leader_decks(&ruleset), &leader_life_out(), seat)
}

#[test]
fn the_leader_life_out_golden_game_matches_its_snapshot() {
    let played = play_leader_life_out();
    assert_eq!(played.steps.len(), leader_script::script().len());
    assert_matches_snapshot(
        "leader-life-out",
        SNAPSHOT,
        &render(&played),
        REGENERATE_COMMAND,
    );
}

#[test]
fn the_leader_life_out_golden_game_as_observed_by_each_player_matches_its_snapshot() {
    for (seat, snapshot) in OBSERVED_SNAPSHOTS.iter().enumerate() {
        let seat_number = u32::try_from(seat).expect("a seat");
        assert_matches_snapshot(
            &format!("leader-life-out as observed by player {seat}"),
            snapshot,
            &render_leader_observed(seat_number),
            REGENERATE_COMMAND,
        );
    }
    // The two Players do not see the same Game: their hands, and the Life cards that came into
    // sight, differ.
    assert_ne!(OBSERVED_SNAPSHOTS[0], OBSERVED_SNAPSHOTS[1]);
}

/// The Card Definition of every card of the Game, read from the `CardCreated` Events of its
/// creation trace: no instance id is written here.
fn definitions_of(played: &Played) -> BTreeMap<CardInstanceId, CardId> {
    played
        .creation
        .iter()
        .filter_map(|event| match event {
            Event::CardCreated {
                card, definition, ..
            } => Some((*card, definition.clone())),
            _ => None,
        })
        .collect()
}

/// An `attack` of the script, with what the card types and powers of its two cards are.
struct Fight {
    attacker_is_leader: bool,
    target_is_leader: bool,
    /// The attacker's power plus its `boosts` at the time of the attack: what the comparison reads
    /// (ADR-0073).
    attacker_boosted_power: i64,
    target_power: i64,
}

fn fights(ruleset: &DeclarativeRuleset, played: &Played) -> Vec<Fight> {
    let definitions = definitions_of(played);
    let facts = |card: &CardInstanceId| {
        let definition = ruleset
            .catalog()
            .card(&definitions[card])
            .expect("the card is in the catalog");
        let power = match definition.field(&FieldName::new("power")) {
            Some(FieldValue::Int(power)) => *power,
            other => panic!("`power` is not an int: {other:?}"),
        };
        (definition.card_type().as_str() == "leader", power)
    };
    let mut boosts: BTreeMap<CardInstanceId, i64> = BTreeMap::new();
    let mut fights = Vec::new();
    for (action, events) in &played.steps {
        if let Action::Declared {
            action, arguments, ..
        } = action
        {
            if action.as_str() == "attack" {
                let [tcg_engine::declarative::Argument::Card(attacker), tcg_engine::declarative::Argument::Card(target)] =
                    arguments.as_slice()
                else {
                    panic!("an attack names an attacker and a target: {arguments:?}");
                };
                let (attacker_is_leader, attacker_power) = facts(attacker);
                let (target_is_leader, target_power) = facts(target);
                fights.push(Fight {
                    attacker_is_leader,
                    target_is_leader,
                    attacker_boosted_power: attacker_power
                        + boosts.get(attacker).copied().unwrap_or(0),
                    target_power,
                });
            }
        }
        for event in events {
            if let Event::CardStateChanged {
                card,
                state,
                value: FieldValue::Int(value),
            } = event
            {
                if state.as_str() == "boosts" {
                    boosts.insert(*card, *value);
                }
            }
        }
    }
    fights
}

/// The key Events of the Game, asserted outside the snapshot, so a script edit that stops short of
/// the Leader attack, of the Life card to the hand, of the tie or of the hit on an empty Life Zone
/// is caught here and not only by a diff.
#[test]
fn the_leader_life_out_golden_game_holds_a_leader_attack_a_life_card_to_the_hand_a_tie_and_a_hit_on_an_empty_life_zone(
) {
    let ruleset = leader();
    let played = play_leader_life_out();
    let fights = fights(&ruleset, &played);

    // A Leader attack: a Leader is the attacker, and its target is a Leader.
    assert!(
        fights
            .iter()
            .any(|fight| fight.attacker_is_leader && fight.target_is_leader),
        "a Leader attacks a Leader"
    );

    // A Life card to the hand: a hit on a Leader moves a card from the Life Zone to the hand.
    assert!(
        played.steps.iter().any(|(_, events)| {
            events.iter().any(|event| matches!(
            event,
            Event::CardMoved { from, to, .. } if from.as_str() == "life" && to.as_str() == "hand"
        ))
        }),
        "a Life card moves to the hand"
    );

    // A tie: an attack whose boosted power equals the target's, which wins.
    assert!(
        fights
            .iter()
            .any(|fight| fight.attacker_boosted_power == fight.target_power),
        "an attack ties"
    );

    // The last Action is a winning hit on a Leader whose Life Zone is empty: seat 1 or seat 0 loses by
    // `life_out`, with one Loss, and no Life card moves in that Action.
    let (last_action, last_events) = played.steps.last().expect("the script has Actions");
    assert!(matches!(
        last_action,
        Action::Declared { action, .. } if action.as_str() == "attack"
    ));
    let last_fight = fights.last().expect("the script attacks");
    assert!(last_fight.target_is_leader);
    assert!(last_fight.attacker_boosted_power >= last_fight.target_power);
    assert!(last_events.iter().any(|event| matches!(
        event,
        Event::DrawFromEmptyZone { zone, .. } if zone.as_str() == "life"
    )));
    assert!(!last_events.iter().any(|event| matches!(
        event,
        Event::CardMoved { from, .. } if from.as_str() == "life"
    )));
    let Some(Event::GameEnded { losses }) = last_events.last() else {
        panic!("the last Action ends the Game: {last_events:?}");
    };
    assert_eq!(losses.len(), 1, "one Loss: {losses:?}");
    assert_eq!(losses[0].reason.as_str(), "life_out");
    let outcome = played
        .final_state
        .outcome()
        .expect("the Leader Golden Game ends the Game");
    assert_eq!(outcome.losses(), losses.as_slice());
    assert!(!outcome.is_drawn_game());

    // It is the only Action that ends the Game.
    assert_eq!(
        played
            .steps
            .iter()
            .filter(|(_, events)| events
                .iter()
                .any(|event| matches!(event, Event::GameEnded { .. })))
            .count(),
        1
    );
}

/// A card's `power` from its Card Definition.
fn power_of(
    ruleset: &DeclarativeRuleset,
    definitions: &BTreeMap<CardInstanceId, CardId>,
    card: &CardInstanceId,
) -> i64 {
    let definition = ruleset
        .catalog()
        .card(&definitions[card])
        .expect("the card is in the catalog");
    match definition.field(&FieldName::new("power")) {
        Some(FieldValue::Int(power)) => *power,
        other => panic!("`power` is not an int: {other:?}"),
    }
}

/// Boosting (ticket [64], ADR-0073), asserted outside the snapshot: the script holds a `boost` whose
/// card decides a comparison (the attacker's base power is below its target's, the boosted power is
/// not), a boosted creature defeated, which returns as many cards to its owner's Mana Zone as its
/// `boosts`, and a Start that returns boosted cards, and still ends by `life_out`.
#[test]
fn the_leader_life_out_golden_game_holds_a_deciding_boost_a_defeated_boosted_host_and_a_start_return(
) {
    let ruleset = leader();
    let played = play_leader_life_out();
    let definitions = definitions_of(&played);
    let mut boosts: BTreeMap<CardInstanceId, i64> = BTreeMap::new();
    let (mut boost_steps, mut deciding, mut defeated, mut returned_at_start) = (0, 0, 0, 0);
    for (action, events) in &played.steps {
        let Action::Declared {
            action: id,
            arguments,
            ..
        } = action
        else {
            continue;
        };
        let returned = events
            .iter()
            .filter(|event| {
                matches!(event, Event::CardMoved { from, to, .. }
                    if from.as_str() == "boost_zone" && to.as_str() == "mana_zone")
            })
            .count();
        match id.as_str() {
            "boost" => boost_steps += 1,
            "pass_turn" => returned_at_start += usize::from(returned > 0),
            "attack" => {
                let [tcg_engine::declarative::Argument::Card(attacker), tcg_engine::declarative::Argument::Card(target)] =
                    arguments.as_slice()
                else {
                    panic!("an attack names an attacker and a target: {arguments:?}");
                };
                let base = power_of(&ruleset, &definitions, attacker);
                let boosted = base + boosts.get(attacker).copied().unwrap_or(0);
                let target_power = power_of(&ruleset, &definitions, target);
                deciding += usize::from(base < target_power && boosted >= target_power);
                let target_boosts = boosts.get(target).copied().unwrap_or(0);
                let trashed = events.iter().any(|event| {
                    matches!(event, Event::CardMoved { card, to, .. }
                        if card == target && to.as_str() == "trash")
                });
                if trashed && target_boosts > 0 {
                    defeated += 1;
                    assert_eq!(
                        i64::try_from(returned).expect("a small count"),
                        target_boosts,
                        "a defeated host returns as many cards as its `boosts`"
                    );
                }
            }
            _ => {}
        }
        for event in events {
            if let Event::CardStateChanged {
                card,
                state,
                value: FieldValue::Int(value),
            } = event
            {
                if state.as_str() == "boosts" {
                    boosts.insert(*card, *value);
                }
            }
        }
    }
    assert!(boost_steps >= 1, "the script boosts");
    assert!(deciding >= 1, "a boost decides a comparison");
    assert!(defeated >= 1, "a boosted creature is defeated");
    assert!(returned_at_start >= 1, "a Start returns boosted cards");
}

/// Blockers and counters (ticket [65], ADR-0074), asserted outside the snapshot: the script holds a
/// `block`, whose resolution rebinds the attack's target, and a `counter`, whose resolution raises the
/// Battle Bonus above 0, and every attack the script makes resolves in the Pass of its defender (an
/// `ItemResolved` of the attack item that begins a trace).
#[test]
fn the_leader_life_out_golden_game_holds_a_block_and_a_counter() {
    let played = play_leader_life_out();
    let (mut blocks, mut counters, mut rebound, mut raised, mut attacks_resolved) = (0, 0, 0, 0, 0);
    for (action, events) in &played.steps {
        if let Action::Declared { action: id, .. } = action {
            match id.as_str() {
                "block" => blocks += 1,
                "counter" => counters += 1,
                _ => {}
            }
        }
        for event in events {
            match event {
                Event::OpeningItemRebound { param, .. } if param.as_str() == "target" => {
                    rebound += 1;
                }
                Event::PlayerStateChanged {
                    state,
                    value: FieldValue::Int(bonus),
                    ..
                } if state.as_str() == "battle_bonus" && *bonus > 0 => raised += 1,
                _ => {}
            }
        }
        if let Some(Event::ItemResolved { item }) = events.first() {
            attacks_resolved += usize::from(matches!(
                &item.source,
                tcg_engine::declarative::StackSource::Action(id) if id.as_str() == "attack"
            ));
        }
    }
    assert!(blocks >= 1, "the script blocks");
    assert!(rebound >= blocks, "each block rebinds the attack's target");
    assert!(counters >= 1, "the script counters");
    assert!(raised >= 1, "a counter raises the Battle Bonus");
    assert!(attacks_resolved >= 1, "an attack resolves in a Pass");
}

/// After every Action of the Game, each Player's Boost Zone holds as many cards as the `boosts` of
/// their Leader and creatures on the Field add up to.
#[test]
fn the_boost_zone_matches_the_hosts_after_every_step_of_the_leader_golden_game() {
    use tcg_engine::ruleset::Ruleset;
    use tcg_engine::ruleset_definition::{StateName, ZoneId};

    let ruleset = leader();
    let decks = leader_decks(&ruleset);
    let created = ruleset
        .create_game(&decks, tcg_engine::random::Seed(leader_script::SEED))
        .expect("the decks create a game");
    let boosts = StateName::new("boosts");
    let check = |state: &tcg_engine::declarative::GameState, step: usize| {
        for &player in state.player_order().players() {
            let zone = |id: &str| {
                state
                    .zone(player, &ZoneId::new(id))
                    .expect("the zone exists")
                    .to_vec()
            };
            let sum: i64 = zone("leader_zone")
                .into_iter()
                .chain(zone("field"))
                .filter_map(|host| match state.card(host)?.state_value(&boosts)? {
                    FieldValue::Int(count) => Some(*count),
                    _ => None,
                })
                .sum();
            assert_eq!(
                i64::try_from(zone("boost_zone").len()).ok(),
                Some(sum),
                "after step {step}, Player {}: Boost Zone cards against the hosts' `boosts`",
                player.0
            );
        }
    };
    let mut state = created.opening.state;
    check(&state, 0);
    for (index, action) in leader_script::script().iter().enumerate() {
        state = ruleset
            .transition(&state, action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"))
            .state;
        check(&state, index + 1);
    }
}

#[test]
fn replaying_the_leader_life_out_golden_game_reproduces_it() {
    let ruleset = leader();
    let decks = leader_decks(&ruleset);
    assert_replaying_the_record_reproduces(&ruleset, &decks, &leader_life_out());
}

/// Rewrites the three snapshots of the Leader Golden Game: the Event Trace and the two observed
/// ones. Run it on purpose, and read the diff before committing it. It does not touch any other
/// Golden Game.
#[test]
#[ignore = "deliberate update: rewrites the Leader golden snapshots"]
fn regenerate_leader_golden_snapshots() {
    std::fs::write(SNAPSHOT_PATH, render(&play_leader_life_out()))
        .expect("the Event Trace snapshot is written");
    for (seat, path) in OBSERVED_PATHS.iter().enumerate() {
        let seat = u32::try_from(seat).expect("a seat");
        std::fs::write(path, render_leader_observed(seat))
            .expect("the observed snapshot is written");
    }
}
