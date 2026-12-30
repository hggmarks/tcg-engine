//! Acceptance tests for ticket [63] (ADR-0069): the Leader Golden Game `leader-life-out`, a scripted
//! Game on the real Leader Ruleset, its real catalog and its real sample decks that holds a Leader
//! attack, a Life card moved to the hand, a tie and ends by a winning hit on a Leader whose Life area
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
use tcg_engine::declarative::{
    Action, ActiveChange, CardInstanceId, DeclarativeRuleset, Event, LastingEffect, StackSource,
};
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

/// An `attack` of the script, with what the card types and powers of its two cards are, read at its
/// resolution (ADR-0074): the attack resolves in the Pass of its defender, so its target is the one
/// a `block` rebound, if any, and its comparison reads the power the counters gave it.
struct Fight {
    attacker: CardInstanceId,
    /// The card the attack resolves against: the declared target, or the blocker.
    target: CardInstanceId,
    attacker_is_leader: bool,
    target_is_leader: bool,
    /// The attacker's power plus its `given_don_power` at the time of the attack: what the comparison
    /// reads (ADR-0073, ADR-0081).
    attack_power: i64,
    target_power: i64,
    /// The power the Lasting Effects on the target give it when the attack resolves: what the
    /// counters for it added (ADR-0087).
    bonus: i64,
    /// The `given_don_count` of the target when the attack resolves.
    target_given_don: i64,
    /// The Events of the Pass that resolved the attack.
    resolution: Vec<Event>,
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
    let mut counts: BTreeMap<CardInstanceId, i64> = BTreeMap::new();
    let mut powers: BTreeMap<CardInstanceId, i64> = BTreeMap::new();
    let mut lasting: Vec<LastingEffect> = Vec::new();
    // The attack in its window: its attacker, its target and its attack power.
    let mut pending: Option<(CardInstanceId, CardInstanceId, i64)> = None;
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
                let (_, attacker_power) = facts(attacker);
                pending = Some((
                    *attacker,
                    *target,
                    attacker_power + powers.get(attacker).copied().unwrap_or(0),
                ));
            }
        }
        let resolves_the_attack = matches!(
            events.first(),
            Some(Event::ItemResolved { item })
                if matches!(&item.source, StackSource::Action(id) if id.as_str() == "attack")
        );
        if resolves_the_attack {
            let (attacker, target, attack_power) = pending
                .take()
                .expect("an attack resolves after it is declared");
            let (attacker_is_leader, _) = facts(&attacker);
            let (target_is_leader, target_power) = facts(&target);
            fights.push(Fight {
                attacker,
                target,
                attacker_is_leader,
                target_is_leader,
                attack_power,
                target_power,
                bonus: power_given(&lasting, target),
                target_given_don: counts.get(&target).copied().unwrap_or(0),
                resolution: events.clone(),
            });
        }
        for event in events {
            match event {
                Event::CardStateChanged {
                    card,
                    state,
                    value: FieldValue::Int(value),
                } if state.as_str() == "given_don_count" => {
                    counts.insert(*card, *value);
                }
                Event::CardStateChanged {
                    card,
                    state,
                    value: FieldValue::Int(value),
                } if state.as_str() == "given_don_power" => {
                    powers.insert(*card, *value);
                }
                Event::LastingEffectBegan { effect } => lasting.push(effect.clone()),
                Event::LastingEffectEnded { effect } => {
                    let at = lasting.iter().position(|held| held == effect);
                    lasting.remove(at.expect("an effect that ends was begun"));
                }
                Event::OpeningItemRebound { param, card, .. } if param.as_str() == "target" => {
                    if let Some((_, target, _)) = pending.as_mut() {
                        *target = *card;
                    }
                }
                _ => {}
            }
        }
    }
    fights
}

/// The key Events of the Game, asserted outside the snapshot, so a script edit that stops short of
/// the Leader attack, of the Life card to the hand, of the tie or of the hit on an empty Life area
/// is caught here and not only by a diff.
#[test]
fn the_leader_life_out_golden_game_holds_a_leader_attack_a_life_card_to_the_hand_a_tie_and_a_hit_on_an_empty_life_area(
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

    // A Life card to the hand: a hit on a Leader moves a card from the Life area to the damage area,
    // and from there, once its owner takes it, to the hand (ADR-0091).
    assert!(
        played.steps.iter().any(|(_, events)| {
            events.iter().any(|event| matches!(
            event,
            Event::CardMoved { from, to, .. } if from.as_str() == "damage_area" && to.as_str() == "hand"
        ))
        }),
        "a Life card moves to the hand"
    );

    // A tie: an attack whose attack power equals the target's, with what the counters gave, which wins.
    assert!(
        fights
            .iter()
            .any(|fight| fight.attack_power == fight.target_power + fight.bonus),
        "an attack ties"
    );

    // The last Action is the Pass of the defender that resolves a winning hit on a Leader whose Life
    // area is empty: seat 1 or seat 0 loses by `life_out`, with one Loss, and no Life card moves in
    // that Action.
    let (last_action, last_events) = played.steps.last().expect("the script has Actions");
    assert!(matches!(last_action, Action::Pass { .. }));
    let last_fight = fights.last().expect("the script attacks");
    assert_eq!(&last_fight.resolution, last_events);
    assert!(last_fight.target_is_leader);
    assert!(last_fight.attack_power >= last_fight.target_power + last_fight.bonus);
    assert!(last_events.iter().any(|event| matches!(
        event,
        Event::DrawFromEmptyZone { zone, .. } if zone.as_str() == "life_area"
    )));
    assert!(!last_events.iter().any(|event| matches!(
        event,
        Event::CardMoved { from, .. } if from.as_str() == "life_area"
    )));
    let Some(Event::GameEnded { losses }) = last_events.last() else {
        panic!("the last Action ends the Game: {last_events:?}");
    };
    assert_eq!(losses.len(), 1, "one Loss: {losses:?}");
    assert_eq!(
        losses[0].reason.win_condition().map(|id| id.as_str()),
        Some("life_out")
    );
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

/// The power the Lasting Effects of `lasting` give `card` in all.
fn power_given(lasting: &[LastingEffect], card: CardInstanceId) -> i64 {
    lasting
        .iter()
        .filter(|effect| effect.card == card)
        .map(|effect| match &effect.change {
            ActiveChange::Modify { amount, .. } => *amount,
            ActiveChange::Prohibit { .. } => 0,
        })
        .sum()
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

/// Given DON!! cards (ticket [64], ADR-0073, ADR-0081), asserted outside the snapshot: the script
/// holds a `give_don` whose card decides a comparison (the attacker's base power is below what it is
/// compared with, its attack power is not), a K.O.'d host with given DON!! cards, which returns as many
/// cards to its owner's cost area as its `given_don_count`, and a Refresh Phase that returns given
/// DON!! cards, and still ends by `life_out`.
#[test]
fn the_leader_life_out_golden_game_holds_a_deciding_don_card_a_defeated_host_with_given_don_and_a_refresh_return(
) {
    let ruleset = leader();
    let played = play_leader_life_out();
    let definitions = definitions_of(&played);
    let (mut give_steps, mut returned_at_refresh) = (0, 0);
    for (action, events) in &played.steps {
        let Action::Declared { action: id, .. } = action else {
            continue;
        };
        let returned = events.iter().any(|event| {
            matches!(event, Event::CardMoved { from, to, .. }
                if from.as_str() == "given_don" && to.as_str() == "cost_area")
        });
        match id.as_str() {
            "give_don" => give_steps += 1,
            "pass_turn" => returned_at_refresh += usize::from(returned),
            _ => {}
        }
    }
    let (mut deciding, mut defeated) = (0, 0);
    for fight in fights(&ruleset, &played) {
        let base = power_of(&ruleset, &definitions, &fight.attacker);
        let defending = fight.target_power + fight.bonus;
        deciding += usize::from(base < defending && fight.attack_power >= defending);
        let trashed = fight.resolution.iter().any(|event| {
            matches!(event, Event::CardMoved { card, to, .. }
                if *card == fight.target && to.as_str() == "trash")
        });
        if trashed && fight.target_given_don > 0 {
            defeated += 1;
            let returned = fight
                .resolution
                .iter()
                .filter(|event| {
                    matches!(event, Event::CardMoved { from, to, .. }
                        if from.as_str() == "given_don" && to.as_str() == "cost_area")
                })
                .count();
            assert_eq!(
                i64::try_from(returned).expect("a small count"),
                fight.target_given_don,
                "a defeated host returns as many cards as its `given_don_count`"
            );
        }
    }
    assert!(give_steps >= 1, "the script gives a DON!! card");
    assert!(deciding >= 1, "a given DON!! card decides a comparison");
    assert!(defeated >= 1, "a host with given DON!! cards is defeated");
    assert!(
        returned_at_refresh >= 1,
        "a Refresh Phase returns given DON!! cards"
    );
}

/// Blockers and counters (ticket [65], ADR-0074), asserted outside the snapshot: the script holds a
/// `block`, whose resolution rebinds the attack's target, and a `counter`, whose resolution gives a
/// card more power during this battle, and every attack the script makes resolves in the Pass of its defender (an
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
                Event::LastingEffectBegan { effect }
                    if effect.duration.as_str() == "battle"
                        && matches!(effect.change, ActiveChange::Modify { amount, .. } if amount > 0) =>
                {
                    raised += 1;
                }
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
    assert!(raised >= 1, "a counter gives a card more power");
    let attacks = played
        .steps
        .iter()
        .filter(|(action, _)| {
            matches!(action, Action::Declared { action, .. } if action.as_str() == "attack")
        })
        .count();
    assert_eq!(
        attacks_resolved, attacks,
        "every attack of the script resolves in a Pass"
    );
}

/// After every Action of the Game, each Player's `given_don` zone holds as many cards as the
/// `given_don_count` of their Leader and of their Characters in the Character area add up to, and
/// every Leader and Character, wherever it is, has a `given_don_power` of 1000 times its
/// `given_don_count` (ADR-0081).
#[test]
fn the_given_don_cards_match_their_hosts_after_every_step_of_the_leader_golden_game() {
    use tcg_engine::ruleset::Ruleset;
    use tcg_engine::ruleset_definition::{StateName, ZoneId};

    let ruleset = leader();
    let decks = leader_decks(&ruleset);
    let created = ruleset
        .create_game(&decks, tcg_engine::random::Seed(leader_script::SEED))
        .expect("the decks create a game");
    let (count, power) = (
        StateName::new("given_don_count"),
        StateName::new("given_don_power"),
    );
    let check = |state: &tcg_engine::declarative::GameState, step: usize| {
        for card in state.cards() {
            let definition = ruleset
                .catalog()
                .card(card.definition())
                .expect("the card is in the catalog");
            // A DON!! card, a Stage and an Event card host nothing.
            if matches!(
                definition.card_type().as_str(),
                "don" | "stage" | "event_card"
            ) {
                continue;
            }
            let (Some(FieldValue::Int(given)), Some(FieldValue::Int(added))) =
                (card.state_value(&count), card.state_value(&power))
            else {
                panic!("after step {step}: a host without its two int states: {card:?}");
            };
            assert_eq!(
                *added,
                1000 * given,
                "after step {step}: `given_don_power` against `given_don_count` of {card:?}"
            );
        }
        for &player in state.player_order().players() {
            let zone = |id: &str| {
                state
                    .zone(player, &ZoneId::new(id))
                    .expect("the zone exists")
                    .to_vec()
            };
            let sum: i64 = zone("leader_area")
                .into_iter()
                .chain(zone("character_area"))
                .map(|host| {
                    // A host without the state fails: it is never counted as 0.
                    match state.card(host).and_then(|card| card.state_value(&count)) {
                        Some(FieldValue::Int(given)) => *given,
                        other => panic!("after step {step}: {host:?} has the count {other:?}"),
                    }
                })
                .sum();
            assert_eq!(
                i64::try_from(zone("given_don").len()).ok(),
                Some(sum),
                "after step {step}, Player {}: `given_don` cards against the hosts' `given_don_count`",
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
