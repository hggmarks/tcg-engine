//! Acceptance tests for ticket #190 [71] (ADR-0082): the Local Game plays the Leader Ruleset, and
//! so does the check page. The session is the one of ADR-0060, unchanged; the Duel tests stay in
//! `local_game.rs`.
//!
//! The tests talk to the session as a client does: through documents only (an Observed Step out, an
//! Observed Action in, the Game Record at the end). A situation is found by a predicate over the
//! Human Seat's Observed Step, in a fixed range of Seeds ([`find`]), never by an Observed Card or
//! by one Seed, so that a test stays true where the rules change and the situation still exists.

use std::collections::BTreeSet;
use std::ops::Range;

use tcg_engine::declarative::{
    Action, ActiveChange, DecisionKind, DeclarativeRuleset, Loss, LossReason, ObservedAction,
    ObservedAnswer, ObservedArgument, ObservedCard, ObservedEvent, ObservedGameStateParts,
    ObservedPendingDecision, ObservedStackItem, ObservedStackSource, ObservedStep, ObservedZone,
    TakenAction, TakenArgument,
};
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::FieldValue;
use tcg_loader::{load_card_catalog, load_ruleset_definition};
use tcg_selfplay::verify_record;
use tcg_wasm::session::LocalGame;
use tcg_wire::{read_game_record, read_observed_step, write_observed_action, SessionErrorKind};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const DECK_A: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-a.yaml");
const DECK_B: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-b.yaml");

/// The most Actions of the Human Seat in one Game, so that a driver fails instead of hanging.
const STEP_CAP: usize = 2_000;

/// The Seeds of the tests that play whole Games: the first ten, which reach every situation these
/// tests name with the shipped decks.
const GAME_SEEDS: Range<u64> = 0..10;

/// The Seeds [`find`] looks through for a situation.
const SEARCH_SEEDS: Range<u64> = 0..100;

// ---- the driver

fn new_game(seed: u64, human: u32) -> LocalGame {
    LocalGame::new(
        RULESET,
        CATALOG,
        &[DECK_A, DECK_B],
        &seed.to_string(),
        &human.to_string(),
    )
    .expect("a Local Game")
}

fn read(document: &str) -> ObservedStep {
    read_observed_step(document).expect("an Observed Step document")
}

/// Every Observed Step document the session has for the Human Seat now, in order: the step of the
/// Human Seat's own last Action first, then one per Action of the policy.
fn drain(local: &mut LocalGame) -> Vec<String> {
    let mut steps = Vec::new();
    while let Some(step) = local.next_step().expect("next_step") {
        steps.push(step);
    }
    steps
}

/// The Human Seat takes `action`; the Observed Steps that follow.
fn act(local: &mut LocalGame, action: &ObservedAction) -> Vec<ObservedStep> {
    local
        .act(&write_observed_action(action))
        .expect("a listed Action is accepted");
    drain(local).iter().map(|step| read(step)).collect()
}

/// Plays the Game to its end, `choose` picking one of the Observed Legal Actions at every decision
/// of the Human Seat, and returns every Observed Step, each as its document and as read.
fn play(
    local: &mut LocalGame,
    choose: &mut dyn FnMut(&LocalGame, &ObservedStep) -> ObservedAction,
) -> Vec<(String, ObservedStep)> {
    let mut steps: Vec<(String, ObservedStep)> = Vec::new();
    for _ in 0..STEP_CAP {
        steps.extend(drain(local).into_iter().map(|document| {
            let step = read(&document);
            (document, step)
        }));
        let (_, last) = steps.last().expect("a step");
        if last.state.outcome().is_some() {
            return steps;
        }
        let action = choose(local, last);
        assert!(last.legal_actions.contains(&action), "a listed Action");
        local
            .act(&write_observed_action(&action))
            .expect("a listed Action is accepted");
    }
    panic!("the Game does not end within {STEP_CAP} Actions of the Human Seat");
}

/// A varied but fixed rule for whole Games: at the `n`th decision, in a window (the Stack is not
/// empty) the `n`th listed Action, round the list, so that blocks, counters and passes all happen;
/// else the first, so that the Game moves on.
fn vary_in_windows(step: &ObservedStep, n: usize) -> ObservedAction {
    let listed = &step.legal_actions;
    let at = if step.state.stack().is_empty() {
        0
    } else {
        n % listed.len()
    };
    listed.get(at).expect("an Observed Legal Action").clone()
}

/// The rule [`find`] plays: Pass in a window, so that attacks go through; else the first Observed
/// Legal Action, which plays Characters and gives DON!! cards before it attacks or ends the Turn.
fn pass_or_first(step: &ObservedStep) -> ObservedAction {
    step.legal_actions
        .iter()
        .find(|action| matches!(action, ObservedAction::Pass { .. }))
        .or_else(|| step.legal_actions.first())
        .expect("an Observed Legal Action")
        .clone()
}

/// The first decision of the Human Seat `human`, over [`SEARCH_SEEDS`] played by [`pass_or_first`],
/// whose Observed Step `is_it`: the session at that decision, and the step.
fn find(human: u32, is_it: &dyn Fn(&ObservedStep) -> bool) -> (LocalGame, ObservedStep) {
    for seed in SEARCH_SEEDS {
        let mut local = new_game(seed, human);
        for _ in 0..STEP_CAP {
            let last = read(drain(&mut local).last().expect("a step"));
            if last.state.outcome().is_some() {
                break;
            }
            if is_it(&last) {
                return (local, last);
            }
            local
                .act(&write_observed_action(&pass_or_first(&last)))
                .expect("a listed Action is accepted");
        }
    }
    panic!("no Seed of {SEARCH_SEEDS:?} has the situation for Human Seat {human}");
}

// ---- reading an Observed Step

fn opponent_of(player: PlayerId) -> PlayerId {
    PlayerId(1 - player.0)
}

fn zone<'a>(step: &'a ObservedStep, player: PlayerId, name: &str) -> &'a ObservedZone {
    step.state
        .zones(player)
        .expect("a Player")
        .iter()
        .find(|zone| zone.zone().as_str() == name)
        .expect("a zone")
}

fn count(step: &ObservedStep, player: PlayerId, name: &str) -> usize {
    zone(step, player, name).count()
}

/// The Observed Cards of a zone the Viewer sees.
fn cards_in<'a>(step: &'a ObservedStep, player: PlayerId, name: &str) -> &'a [ObservedCard] {
    zone(step, player, name).cards().expect("a seen zone")
}

fn leader_of(step: &ObservedStep, player: PlayerId) -> ObservedCard {
    *cards_in(step, player, "leader_area")
        .first()
        .expect("a Leader")
}

/// The Derived Read of `field` of `card`.
fn derived(step: &ObservedStep, card: ObservedCard, field: &str) -> i64 {
    step.derived_reads
        .iter()
        .find(|(read, name, _)| *read == card && name.as_str() == field)
        .map(|(_, _, value)| *value)
        .expect("a Derived Read")
}

fn instance_state<'a>(step: &'a ObservedStep, card: ObservedCard, name: &str) -> &'a FieldValue {
    step.state
        .card(card)
        .expect("a Visible Card")
        .state()
        .iter()
        .find(|(state, _)| state.as_str() == name)
        .map(|(_, value)| value)
        .expect("an instance state")
}

fn is_rested(step: &ObservedStep, card: ObservedCard) -> bool {
    instance_state(step, card, "tapped") == &FieldValue::Bool(true)
}

/// The Attack Power of `card`: its `power` plus its `given_don_power` (ADR-0081).
fn attack_power(step: &ObservedStep, card: ObservedCard) -> i64 {
    let FieldValue::Int(given) = instance_state(step, card, "given_don_power") else {
        panic!("`given_don_power` is an int")
    };
    derived(step, card, "power") + given
}

/// The power the Lasting Effects of this battle give `card` (ADR-0087): what counters added to it.
fn battle_power(step: &ObservedStep, card: ObservedCard) -> i64 {
    step.state
        .lasting_effects()
        .iter()
        .filter(|effect| effect.card == card && effect.duration.as_str() == "battle")
        .map(|effect| match &effect.change {
            ActiveChange::Modify { amount, .. } => *amount,
            ActiveChange::Prohibit { .. } => 0,
        })
        .sum()
}

fn is_the_action(item: &ObservedStackItem, id: &str) -> bool {
    matches!(&item.source, ObservedStackSource::Action(action) if action.as_str() == id)
}

fn bound_card(item: &ObservedStackItem, param: &str) -> ObservedCard {
    item.bound
        .iter()
        .find(|bound| bound.param.as_str() == param)
        .and_then(|bound| bound.card)
        .expect("a bound card")
}

/// The attacker and the target, if the only Stack item is an attack of the opponent of `human`.
fn lone_attack_on(step: &ObservedStep, human: PlayerId) -> Option<(ObservedCard, ObservedCard)> {
    let [item] = step.state.stack() else {
        return None;
    };
    (item.controller != human && is_the_action(item, "attack"))
        .then(|| (bound_card(item, "attacker"), bound_card(item, "target")))
}

/// The attacker, if the only Stack item is an attack on the Leader of `human` that would win: its
/// Attack Power is at least the Leader's `power`.
fn winning_attack_on_the_leader(step: &ObservedStep, human: PlayerId) -> Option<ObservedCard> {
    let (attacker, target) = lone_attack_on(step, human)?;
    (target == leader_of(step, human)
        && attack_power(step, attacker) >= derived(step, target, "power"))
    .then_some(attacker)
}

/// The listed Actions of `id` with one card argument, each with that card.
fn listed(step: &ObservedStep, id: &str) -> Vec<(ObservedAction, ObservedCard)> {
    step.legal_actions
        .iter()
        .filter_map(|action| match action {
            ObservedAction::Declared {
                action: declared,
                arguments,
                ..
            } if declared.as_str() == id => match arguments.as_slice() {
                [ObservedArgument::Card(card)] => Some((action.clone(), *card)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn pass_of(human: PlayerId) -> ObservedAction {
    ObservedAction::Pass { player: human }
}

/// Whether `step` is the step of `human` taking the declared action `id` with the one card `card`.
fn took(step: &ObservedStep, human: PlayerId, id: &str, card: ObservedCard) -> bool {
    matches!(
        &step.taken,
        Some(TakenAction::Declared { player, action, arguments })
            if *player == human
                && action.as_str() == id
                && arguments.as_slice() == [TakenArgument::Card(card)]
    )
}

fn passed(step: &ObservedStep, player: PlayerId) -> bool {
    step.taken == Some(TakenAction::Pass { player })
}

/// The first of `steps` whose Taken Action is the Pass of `player`.
fn step_of_the_pass_of(steps: &[ObservedStep], player: PlayerId) -> &ObservedStep {
    steps
        .iter()
        .find(|step| passed(step, player))
        .expect("the step of that Pass")
}

// ---- a Game to its end

#[test]
fn a_local_game_of_the_leader_ruleset_reaches_its_terminal_outcome_and_a_record_that_verifies() {
    let definition = load_ruleset_definition(RULESET).expect("the Leader Ruleset");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the Leader catalog");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    for seed in GAME_SEEDS {
        for human in 0..2_u32 {
            let mut local = new_game(seed, human);
            let mut decisions = 0_usize;
            let steps = play(&mut local, &mut |session, step| {
                let early = session.record().expect_err("the Game is on");
                assert_eq!(early.kind, SessionErrorKind::RecordUnavailable);
                decisions += 1;
                vary_in_windows(step, decisions)
            });
            assert!(decisions > 0, "seed {seed}, Human Seat {human}");
            let (_, last) = steps.last().expect("a step");
            let outcome = last.state.outcome().expect("a Terminal Outcome");
            assert!(last.legal_actions.is_empty(), "seed {seed}, seat {human}");

            let record = local.record().expect("the Game has ended");
            let record = read_game_record(&record, &ruleset).expect("the record reads");
            let replay = verify_record(&ruleset, &record)
                .unwrap_or_else(|failure| panic!("seed {seed}: {failure}"));
            assert_eq!(
                replay.state.outcome(),
                Some(outcome),
                "seed {seed}, Human Seat {human}"
            );
        }
    }
}

// ---- before the first Turn, and conceding (ticket [78])

/// The Human Seat concedes at the decision it is at: the Game ends with its Loss alone, and the
/// record ends with its concession and verifies.
fn assert_the_human_seat_concedes(mut local: LocalGame, human: PlayerId) {
    let concede = |player| ObservedAction::Concede { player };
    let error = local
        .act(&write_observed_action(&concede(opponent_of(human))))
        .expect_err("a Viewer concedes for itself alone");
    assert_eq!(error.kind, SessionErrorKind::OtherSeat);

    let steps = act(&mut local, &concede(human));
    let [step] = steps.as_slice() else {
        panic!("one step, of the concession: {steps:?}")
    };
    assert_eq!(step.taken, Some(TakenAction::Concede { player: human }));
    let loss = Loss {
        player: human,
        reason: LossReason::Conceded,
    };
    assert_eq!(
        step.events,
        [ObservedEvent::GameEnded {
            losses: vec![loss.clone()]
        }]
    );
    let outcome = step.state.outcome().expect("a Terminal Outcome");
    assert_eq!(outcome.winners(), [opponent_of(human)]);
    assert_eq!(outcome.losses(), [loss]);
    assert!(step.state.pending_decision().is_none());
    assert!(step.legal_actions.is_empty());

    let definition = load_ruleset_definition(RULESET).expect("the Leader Ruleset");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the Leader catalog");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let record = local.record().expect("the Game has ended");
    let record = read_game_record(&record, &ruleset).expect("the record reads");
    assert_eq!(
        record.actions().last(),
        Some(&Action::Concede { player: human })
    );
    let replay = verify_record(&ruleset, &record).unwrap_or_else(|failure| panic!("{failure}"));
    assert_eq!(replay.state.outcome(), Some(outcome));

    let error = local
        .act(&write_observed_action(&concede(human)))
        .expect_err("the Game is over");
    assert_eq!(error.kind, SessionErrorKind::GameOver);
}

#[test]
fn the_human_seat_answers_the_mulligan_and_may_concede() {
    for human in [PlayerId(0), PlayerId(1)] {
        let answers = [false, true].map(|yes| ObservedAction::Answer {
            player: human,
            answer: ObservedAnswer::Redraw(yes),
        });
        // The Game waits for the Human Seat before any Turn: for seat 1, after the policy's answer
        // for seat 0.
        let at_the_question = || {
            let mut local = new_game(0, human.0);
            let last = read(drain(&mut local).last().expect("a step"));
            assert_eq!(
                last.state.pending_decision(),
                Some(&ObservedPendingDecision {
                    decider: human,
                    kind: DecisionKind::Redraw,
                })
            );
            assert_eq!(last.state.turn_number(), None);
            assert_eq!(last.legal_actions, answers);
            (local, last)
        };

        let (local, _) = at_the_question();
        assert_the_human_seat_concedes(local, human);

        let (mut local, asked) = at_the_question();
        let old: BTreeSet<ObservedCard> = cards_in(&asked, human, "hand").iter().copied().collect();
        local
            .act(&write_observed_action(&answers[1]))
            .expect("a listed Action is accepted");
        // While a step waits to be handed over, the Human Seat cannot concede either: the session
        // takes an Action of the Human Seat only at its decision.
        let error = local
            .act(&write_observed_action(&ObservedAction::Concede {
                player: human,
            }))
            .expect_err("a step is pending");
        assert_eq!(error.kind, SessionErrorKind::NotYourDecision);
        // The Game goes on.
        let steps: Vec<ObservedStep> = drain(&mut local).iter().map(|step| read(step)).collect();
        let first = steps.first().expect("the step of the Answer");
        assert_eq!(
            first.taken,
            Some(TakenAction::Answer {
                player: human,
                answer: ObservedAnswer::Redraw(true),
            })
        );
        let new: BTreeSet<ObservedCard> = cards_in(first, human, "hand").iter().copied().collect();
        assert_eq!((old.len(), new.len()), (5, 5), "Human Seat {human:?}");
        assert!(old.is_disjoint(&new), "Human Seat {human:?}");

        // It may concede at a later decision too.
        let last = steps.last().expect("a step");
        assert!(last.state.outcome().is_none());
        assert!(last.state.turn_number().is_some());
        assert_the_human_seat_concedes(local, human);
    }
}

// ---- the opponent's attack, answered by the Human Seat

/// Whether blocking with `card` asks its Player a question first: the [On Block] of `bramble_guard`
/// (ADR-0098).
fn asks_on_block(step: &ObservedStep, card: ObservedCard) -> bool {
    step.state
        .card(card)
        .is_some_and(|visible| visible.definition().as_str() == "bramble_guard")
}

#[test]
fn the_human_seat_answers_an_attack_with_a_block() {
    let human = PlayerId(0);
    // Both ways a blocked attack ends: the blocker is K.O.'d, and it holds.
    for wins in [true, false] {
        let (mut local, decision) = find(human.0, &|step| {
            let Some((attacker, _)) = lone_attack_on(step, human) else {
                return false;
            };
            listed(step, "block").iter().any(|(_, blocker)| {
                !asks_on_block(step, *blocker)
                    && (attack_power(step, attacker) >= derived(step, *blocker, "power")) == wins
            })
        });
        let (attacker, first_target) = lone_attack_on(&decision, human).expect("an attack");
        let (block, blocker) = listed(&decision, "block")
            .into_iter()
            .find(|(_, blocker)| {
                !asks_on_block(&decision, *blocker)
                    && (attack_power(&decision, attacker) >= derived(&decision, *blocker, "power"))
                        == wins
            })
            .expect("a block");
        assert_ne!(first_target, blocker);

        let steps = act(&mut local, &block);
        assert!(took(&steps[0], human, "block", blocker), "{steps:?}");
        let [attack, response] = steps[0].state.stack() else {
            panic!(
                "the Stack is the attack and the block: {:?}",
                steps[0].state
            )
        };
        assert!(is_the_action(attack, "attack"));
        assert!(is_the_action(response, "block"));
        assert_eq!(response.controller, human);
        assert_eq!(bound_card(response, "blocker"), blocker);

        let resolved = step_of_the_pass_of(&steps, opponent_of(human));
        assert_eq!(
            lone_attack_on(resolved, human),
            Some((attacker, blocker)),
            "the blocker is the attack's target"
        );
        assert!(is_rested(resolved, blocker));

        let before = steps.last().expect("a step");
        let ko = attack_power(before, attacker) >= derived(before, blocker, "power");
        assert_eq!(ko, wins);
        let life = count(before, human, "life_area");
        let steps = act(&mut local, &pass_of(human));
        let after = &steps[0];
        assert!(passed(after, human));
        assert!(after.state.stack().is_empty());
        assert_eq!(count(after, human, "life_area"), life);
        assert_eq!(cards_in(after, human, "trash").contains(&blocker), ko);
        assert_eq!(
            cards_in(after, human, "character_area").contains(&blocker),
            !ko
        );
    }
}

/// The listed `counter` Actions of `human` that help their own Leader, each with the card countered
/// with.
fn counters_for_the_leader(
    step: &ObservedStep,
    human: PlayerId,
) -> Vec<(ObservedAction, ObservedCard)> {
    let leader = leader_of(step, human);
    step.legal_actions
        .iter()
        .filter_map(|action| match action {
            ObservedAction::Declared {
                action: declared,
                arguments,
                ..
            } if declared.as_str() == "counter" => match arguments.as_slice() {
                [ObservedArgument::Card(card), ObservedArgument::Card(helped)]
                    if *helped == leader =>
                {
                    Some((action.clone(), *card))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn the_human_seat_answers_an_attack_with_a_counter() {
    let human = PlayerId(0);
    let attacker_player = opponent_of(human);
    /// The counter card that stops the winning attack, with the Action that plays it.
    fn stopping_counter(
        step: &ObservedStep,
        human: PlayerId,
    ) -> Option<(ObservedAction, ObservedCard)> {
        let attacker = winning_attack_on_the_leader(step, human)?;
        let defending = derived(step, leader_of(step, human), "power");
        counters_for_the_leader(step, human)
            .into_iter()
            .find(|(_, card)| {
                attack_power(step, attacker) < defending + derived(step, *card, "counter")
            })
    }
    let (mut local, decision) = find(human.0, &|step| stopping_counter(step, human).is_some());
    let (counter, card) = stopping_counter(&decision, human).expect("a counter");
    let value = derived(&decision, card, "counter");
    let hand = count(&decision, human, "hand");

    let steps = act(&mut local, &counter);
    let played = &steps[0];
    assert!(
        matches!(
            &played.taken,
            Some(TakenAction::Declared { player, action, arguments })
                if *player == human
                    && action.as_str() == "counter"
                    && arguments.as_slice()
                        == [
                            TakenArgument::Card(card),
                            TakenArgument::Card(leader_of(played, human)),
                        ]
        ),
        "{played:?}"
    );
    assert!(cards_in(played, human, "trash").contains(&card));
    assert!(!cards_in(played, human, "hand").contains(&card));
    assert_eq!(count(played, human, "hand"), hand - 1);

    let resolved = step_of_the_pass_of(&steps, attacker_player);
    let leader = leader_of(resolved, human);
    assert_eq!(battle_power(resolved, leader), value);

    let before = steps.last().expect("a step");
    assert!(lone_attack_on(before, human).is_some());
    let life = count(before, human, "life_area");
    let hand = count(before, human, "hand");
    let steps = act(&mut local, &pass_of(human));
    let after = &steps[0];
    assert!(passed(after, human));
    assert!(after.state.stack().is_empty());
    assert_eq!(count(after, human, "life_area"), life);
    assert_eq!(count(after, human, "hand"), hand);
    assert_eq!(battle_power(after, leader), 0);
}

#[test]
fn the_human_seat_answers_an_attack_with_a_pass() {
    let human = PlayerId(0);
    let (mut local, decision) = find(human.0, &|step| {
        winning_attack_on_the_leader(step, human).is_some() && count(step, human, "life_area") >= 1
    });
    let life = count(&decision, human, "life_area");
    let hand = count(&decision, human, "hand");

    // The Pass resolves the attack up to the question about the Life Card it moved (ADR-0091).
    let steps = act(&mut local, &pass_of(human));
    let asked = &steps[0];
    assert!(passed(asked, human));
    assert!(asked.state.stack().is_empty());
    assert!(asks_about_a_damaged_card(asked, human));
    assert_eq!(count(asked, human, "life_area"), life - 1);
    assert_eq!(count(asked, human, "hand"), hand);
    let seen: Vec<ObservedCard> = asked
        .events
        .iter()
        .filter_map(|event| match event {
            ObservedEvent::CardMovedIntoSight {
                card,
                player,
                from,
                to,
                ..
            } if *player == human
                && from.as_str() == "life_area"
                && to.as_str() == "damage_area" =>
            {
                Some(*card)
            }
            _ => None,
        })
        .collect();
    let [life_card] = seen.as_slice() else {
        panic!("one Life Card comes into sight: {:?}", asked.events)
    };

    // Naming its Leader, the Human Seat takes the card.
    let takes = ObservedAction::Answer {
        player: human,
        answer: ObservedAnswer::Card(TakenArgument::Card(leader_of(asked, human))),
    };
    let steps = act(&mut local, &takes);
    let after = &steps[0];
    assert_eq!(count(after, human, "hand"), hand + 1);
    assert!(cards_in(after, human, "hand").contains(life_card));
}

// ---- an activated ability in the Main Phase

#[test]
fn the_human_seat_uses_an_activated_ability_in_the_main_phase() {
    // Human Seat 1 plays deck B, whose Leader is Keeper Odran: [Activate: Main] [Once Per Turn], it
    // rests 2 DON!! cards and draws a card.
    let human = PlayerId(1);
    let ability_of = |step: &ObservedStep| ObservedAction::Activate {
        player: human,
        card: leader_of(step, human),
        ability: 0,
    };
    let dons = |step: &ObservedStep, rested: bool| {
        cards_in(step, human, "cost_area")
            .iter()
            .filter(|don| is_rested(step, **don) == rested)
            .count()
    };
    // 4 active DON!! cards, so that 2 are left after the cost: only [Once Per Turn] then keeps the
    // ability off the list.
    let (mut local, decision) = find(human.0, &|step| {
        step.state
            .phase()
            .is_some_and(|phase| phase.as_str() == "main")
            && step.state.stack().is_empty()
            && step.legal_actions.contains(&ability_of(step))
            && dons(step, false) >= 4
    });
    let leader = leader_of(&decision, human);
    let ability = ability_of(&decision);
    let turn = decision.state.turn_number();

    let steps = act(&mut local, &ability);
    let [after] = steps.as_slice() else {
        panic!("the ability resolves at once: {steps:?}")
    };
    assert_eq!(
        after.taken,
        Some(TakenAction::Activate {
            player: human,
            card: leader,
            ability: 0,
        })
    );
    assert!(after.state.stack().is_empty());
    assert_eq!(dons(after, true), dons(&decision, true) + 2);
    assert_eq!(
        count(after, human, "cost_area"),
        count(&decision, human, "cost_area")
    );
    assert_eq!(
        count(after, human, "hand"),
        count(&decision, human, "hand") + 1
    );
    assert_eq!(
        count(after, human, "deck"),
        count(&decision, human, "deck") - 1
    );
    assert_eq!(
        instance_state(after, leader, "ability_used"),
        &FieldValue::Bool(true)
    );
    assert!(dons(after, false) >= 2, "the cost could be paid again");

    let mut last = after.clone();
    for _ in 0..STEP_CAP {
        if last.state.turn_number() != turn || last.state.outcome().is_some() {
            return;
        }
        assert!(!last.legal_actions.contains(&ability), "{last:?}");
        let next = pass_or_first(&last);
        last = act(&mut local, &next).pop().expect("a step");
    }
    panic!("the Turn does not end");
}

// ---- the Human Seat's documents reveal nothing hidden

/// The zones the Human Seat `human` sees as a count only.
fn unseen_zones(human: PlayerId) -> [(PlayerId, &'static str); 8] {
    let opponent = opponent_of(human);
    [
        (human, "life_area"),
        (opponent, "life_area"),
        (opponent, "damage_area"),
        (opponent, "hand"),
        (human, "deck"),
        (opponent, "deck"),
        (human, "don_deck"),
        (opponent, "don_deck"),
    ]
}

/// The zones of `player` in the text of a document, its whitespace removed.
fn zones_text(compact: &str, player: PlayerId) -> &str {
    let opening = format!("{{\"player\":{},\"zones\":[", player.0);
    let (_, rest) = compact.split_once(&opening).expect("the zones of a Player");
    // They end where the next Player's begin, or where the Visible Cards do.
    let end = rest
        .find("{\"player\":")
        .into_iter()
        .chain(rest.find("\"cards\":[{\"card\":"))
        .min()
        .expect("what follows the zones");
    &rest[..end]
}

/// Asserts that the document of one step of the Human Seat holds a count and no card for every zone
/// of [`unseen_zones`], both as read and as written.
fn assert_the_unseen_zones_are_counts(document: &str, step: &ObservedStep, human: PlayerId) {
    let compact: String = document.split_whitespace().collect();
    for (player, name) in unseen_zones(human) {
        let zone = zone(step, player, name);
        let count = zone.unseen_count().expect("a count only");
        assert_eq!(zone.cards(), None);
        let text = zones_text(&compact, player);
        let written = format!("{{\"kind\":\"unseen\",\"zone\":\"{name}\",\"count\":{count}}}");
        assert!(text.contains(&written), "{name} of {player:?}: {text}");
        let seen = format!("\"kind\":\"seen\",\"zone\":\"{name}\"");
        assert!(!text.contains(&seen), "{name} of {player:?}: {text}");
    }
}

/// The card a card argument of a Taken Action or of an Answer names. No card of the Leader Ruleset
/// is answered or taken unseen.
fn named_card(argument: TakenArgument) -> ObservedCard {
    match argument {
        TakenArgument::Card(card) => card,
        TakenArgument::HiddenCard => panic!("a hidden card is taken"),
    }
}

/// Asserts that the Visible Cards of `step` are the cards of the zones it sees, that there is no
/// Concealed Card, and that every card the step's lists and its Taken Action name is a Visible
/// Card, but for one: the card an Answer chose that the step's events moved out of sight, a
/// Character `harbor_crane` returned to the other Player's Hand (ADR-0083) or a DON!! card that a
/// DON!! -X returned to a DON!! deck (ADR-0100).
fn assert_only_visible_cards_are_named(step: &ObservedStep) {
    // Every member of the Observed GameState is named here with no `..`, so that a new one does not
    // compile until this check says whether it names a card (guardrail #222).
    let ObservedGameStateParts {
        viewer: _,
        player_order: _,
        active_player: _,
        turn_number: _,
        phase: _,
        outcome: _,
        // A Pending Decision names no card.
        pending: _,
        stack: _,
        player_state: _,
        zones: _,
        cards: _,
        concealed: _,
        lasting_effects,
    } = step.state.to_parts();
    let mut in_seen_zones = BTreeSet::new();
    for &player in step.state.players() {
        for zone in step.state.zones(player).expect("a Player") {
            in_seen_zones.extend(zone.cards().unwrap_or_default().iter().copied());
        }
    }
    let visible: BTreeSet<ObservedCard> = step.state.cards().iter().map(|c| c.card()).collect();
    assert_eq!(visible, in_seen_zones);
    assert!(step.state.concealed_cards().is_empty());

    let mut named = Vec::new();
    for action in &step.legal_actions {
        match action {
            ObservedAction::Declared { arguments, .. } => {
                named.extend(arguments.iter().map(|argument| match argument {
                    ObservedArgument::Card(card) => *card,
                }));
            }
            ObservedAction::Activate { card, .. } => named.push(*card),
            ObservedAction::Answer {
                answer: ObservedAnswer::Card(argument),
                ..
            } => named.push(named_card(*argument)),
            ObservedAction::Answer { .. }
            | ObservedAction::Pass { .. }
            | ObservedAction::Concede { .. } => {}
        }
    }
    match &step.taken {
        Some(TakenAction::Declared { arguments, .. }) => {
            named.extend(arguments.iter().copied().map(named_card));
        }
        Some(TakenAction::Activate { card, .. }) => named.push(*card),
        Some(TakenAction::Answer {
            answer: ObservedAnswer::Card(argument),
            ..
        }) => {
            let chosen = named_card(*argument);
            let returned_out_of_sight = step.events.iter().any(|event| {
                matches!(event, ObservedEvent::CardMovedOutOfSight { card, .. } if *card == chosen)
            });
            if !returned_out_of_sight {
                named.push(chosen);
            }
        }
        Some(
            TakenAction::Answer { .. } | TakenAction::Pass { .. } | TakenAction::Concede { .. },
        )
        | None => {}
    }
    named.extend(step.derived_reads.iter().map(|(card, _, _)| *card));
    named.extend(lasting_effects.iter().map(|effect| effect.card));
    for item in step.state.stack() {
        named.extend(item.bound.iter().filter_map(|bound| bound.card));
        if let ObservedStackSource::Ability { card, .. } = &item.source {
            named.extend(*card);
        }
    }
    for card in named {
        assert!(visible.contains(&card), "{card:?} is not a Visible Card");
    }
}

/// Whether `step` resolves an attack of a [Banish] attacker, `cinder_shrike` or `storm_maw`, by the
/// Player who is not `defender` (ADR-0085).
fn resolves_a_banish_attack_on(step: &ObservedStep, defender: PlayerId) -> bool {
    step.events.iter().any(|event| {
        matches!(event, ObservedEvent::ItemResolved { item }
        if is_the_action(item, "attack")
            && item.controller == opponent_of(defender)
            && item
                .bound
                .first()
                .and_then(|bound| bound.card)
                .and_then(|attacker| step.state.card(attacker))
                .is_some_and(|attacker| {
                    ["cinder_shrike", "storm_maw"].contains(&attacker.definition().as_str())
                }))
    })
}

/// Asserts that no event of `step` puts a named card into a zone of [`unseen_zones`], that a card
/// of a Life area is named only as it goes to the Human Seat's Damage Area or as a [Banish] hit sends
/// it to its owner's trash, and that a card leaves sight only as a Character of the other Player returned
/// to their Hand (ADR-0083) or as a DON!! card of either Player returned to their DON!! deck by a
/// DON!! -X (ADR-0100).
fn assert_no_event_names_a_hidden_card(step: &ObservedStep, human: PlayerId) {
    let unseen = unseen_zones(human);
    let hidden = |player: PlayerId, name: &str| unseen.contains(&(player, name));
    for event in &step.events {
        match event {
            ObservedEvent::CardCreated { owner, zone, .. } => {
                assert!(!hidden(*owner, zone.as_str()), "{event:?}");
            }
            ObservedEvent::CardMovedIntoSight {
                player, from, to, ..
            } => {
                assert!(!hidden(*player, to.as_str()), "{event:?}");
                if from.as_str() == "life_area" {
                    if to.as_str() == "trash" {
                        assert!(resolves_a_banish_attack_on(step, *player), "{event:?}");
                    } else {
                        assert_eq!((*player, to.as_str()), (human, "damage_area"), "{event:?}");
                    }
                }
            }
            ObservedEvent::CardMoved {
                player, from, to, ..
            } => {
                assert!(!hidden(*player, from.as_str()), "{event:?}");
                assert!(!hidden(*player, to.as_str()), "{event:?}");
            }
            ObservedEvent::ZoneShuffled { player, zone, .. } => {
                assert!(!hidden(*player, zone.as_str()), "{event:?}");
            }
            ObservedEvent::CardMovedOutOfSight {
                player, from, to, ..
            } => {
                if to.as_str() == "don_deck" {
                    assert!(
                        ["cost_area", "given_don"].contains(&from.as_str()),
                        "{event:?}"
                    );
                } else {
                    assert_eq!(
                        (*player, from.as_str(), to.as_str()),
                        (opponent_of(human), "character_area", "hand"),
                        "{event:?}"
                    );
                }
            }
            ObservedEvent::CardMovedFaceDown { .. }
            | ObservedEvent::CardMovedFaceDownIntoSight { .. }
            | ObservedEvent::ConcealedCardMovedIntoSight { .. }
            | ObservedEvent::CardMovedFaceDownConcealed { .. }
            | ObservedEvent::CardTurned { .. }
            | ObservedEvent::CardTurnedConcealed { .. }
            | ObservedEvent::ConcealedCardTurnedFaceUp { .. }
            | ObservedEvent::ConcealedCardMovedFaceUp { .. } => {
                panic!("no card of the Leader Ruleset turns or leaves sight: {event:?}")
            }
            _ => {}
        }
    }
}

#[test]
fn the_human_seats_documents_reveal_no_life_card_and_no_card_of_the_opponents_hand() {
    // What the run must have seen, so that it cannot pass for having had nothing to hide.
    let (mut own_life_taken, mut opponents_life_taken, mut opponents_hand) = (0, 0, 0);
    let mut returned_out_of_sight = 0;
    let mut don_returned_out_of_sight = 0;
    let mut banished_into_sight = 0;
    for seed in GAME_SEEDS {
        for seat in 0..2_u32 {
            let human = PlayerId(seat);
            let opponent = opponent_of(human);
            let mut decisions = 0_usize;
            let documents = play(&mut new_game(seed, seat), &mut |_, step| {
                decisions += 1;
                vary_in_windows(step, decisions)
            });
            let mut previous: Option<&ObservedStep> = None;
            for (document, step) in &documents {
                assert_the_unseen_zones_are_counts(document, step, human);
                assert_only_visible_cards_are_named(step);
                assert_no_event_names_a_hidden_card(step, human);
                // The events are all that changed: a card they name is one of a seen zone, and a
                // hidden zone only gains and loses a count.
                if let Some(previous) = &previous {
                    assert_eq!(
                        previous.state.apply_events(&step.events).as_ref(),
                        Ok(&step.state),
                        "seed {seed}, Human Seat {seat}"
                    );
                }
                for event in &step.events {
                    match event {
                        ObservedEvent::CardMovedIntoSight {
                            player, from, to, ..
                        } if *player == human
                            && from.as_str() == "life_area"
                            && to.as_str() == "damage_area" =>
                        {
                            own_life_taken += 1;
                        }
                        ObservedEvent::CardMovedIntoSight { from, to, .. }
                            if from.as_str() == "life_area" && to.as_str() == "trash" =>
                        {
                            banished_into_sight += 1;
                        }
                        ObservedEvent::UnseenCardMoved { player, from, to }
                            if *player == opponent
                                && from.as_str() == "damage_area"
                                && to.as_str() == "hand" =>
                        {
                            opponents_life_taken += 1;
                        }
                        ObservedEvent::CardMovedOutOfSight { from, to, .. }
                            if from.as_str() == "character_area" && to.as_str() == "hand" =>
                        {
                            returned_out_of_sight += 1;
                        }
                        ObservedEvent::CardMovedOutOfSight { to, .. }
                            if to.as_str() == "don_deck" =>
                        {
                            don_returned_out_of_sight += 1;
                        }
                        _ => {}
                    }
                }
                opponents_hand = opponents_hand.max(count(step, opponent, "hand"));
                previous = Some(step);
            }
        }
    }
    assert!(own_life_taken >= 1);
    assert!(opponents_life_taken >= 1);
    assert!(opponents_hand >= 1);
    assert!(returned_out_of_sight >= 1);
    assert!(don_returned_out_of_sight >= 1);
    assert!(banished_into_sight >= 1);
}

// ---- a damaged Life card, and its [Trigger]

/// Whether `step` moves a card of `player` into sight from their Damage Area to their Trigger Area:
/// that card.
fn reveals_a_trigger(step: &ObservedStep, player: PlayerId) -> Option<ObservedCard> {
    step.events.iter().find_map(|event| match event {
        ObservedEvent::CardMovedIntoSight {
            card,
            player: owner,
            from,
            to,
            ..
        } if *owner == player
            && from.as_str() == "damage_area"
            && to.as_str() == "trigger_area" =>
        {
            Some(*card)
        }
        _ => None,
    })
}

/// Whether the owner of `player`'s Damage Area is asked about the card in it, as `step` shows it.
fn asks_about_a_damaged_card(step: &ObservedStep, player: PlayerId) -> bool {
    step.state
        .pending_decision()
        .is_some_and(|pending| pending.decider == player)
        && count(step, player, "damage_area") == 1
}

#[test]
fn a_damaged_life_card_is_seen_by_its_owner_alone_until_its_trigger_is_used() {
    // The owner: asked about a card with [Trigger], it sees it in its Damage Area.
    let human = PlayerId(0);
    let (mut local, decision) = find(human.0, &|step| {
        asks_about_a_damaged_card(step, human) && step.legal_actions.len() == 2
    });
    let [card] = cards_in(&decision, human, "damage_area") else {
        panic!("one card is damaged: {decision:?}")
    };
    let card = *card;
    let uses = ObservedAction::Answer {
        player: human,
        answer: ObservedAnswer::Card(TakenArgument::Card(card)),
    };
    assert!(decision.legal_actions.contains(&uses), "{decision:?}");
    let steps = act(&mut local, &uses);
    assert!(
        steps[0].events.iter().any(|event| matches!(
            event,
            ObservedEvent::CardMoved { card: moved, from, to, .. }
                if *moved == card
                    && from.as_str() == "damage_area"
                    && to.as_str() == "trigger_area"
        )),
        "{:?}",
        steps[0].events
    );

    // The other Player: a count while the owner is asked, and the card from the reveal on.
    let owner = opponent_of(human);
    for seed in SEARCH_SEEDS {
        let steps = play(&mut new_game(seed, human.0), &mut |_, step| {
            pass_or_first(step)
        });
        for pair in steps.windows(2) {
            let [(document, pending), (_, answered)] = pair else {
                unreachable!("a window of 2")
            };
            let Some(card) = asks_about_a_damaged_card(pending, owner)
                .then(|| reveals_a_trigger(answered, owner))
                .flatten()
            else {
                continue;
            };
            assert_the_unseen_zones_are_counts(document, pending, human);
            assert_eq!(zone(pending, owner, "damage_area").cards(), None);
            assert!(answered.state.card(card).is_some(), "a Visible Card");
            return;
        }
    }
    panic!("no Seed of {SEARCH_SEEDS:?} has the other Player use a [Trigger]");
}

// ---- the check page

/// The files of the Leader Ruleset the check page fetches, as paths from `www/`, in the order
/// `new LocalGame` takes them: the ruleset, the catalog, the Deck List of each seat.
const PAGE_FILES: [&str; 4] = [
    "../../../rulesets/leader-ruleset/leader-ruleset.yaml",
    "../../../rulesets/leader-ruleset/leader-catalog.yaml",
    "../../../rulesets/leader-ruleset/decks/deck-a.yaml",
    "../../../rulesets/leader-ruleset/decks/deck-b.yaml",
];

/// The paths the script of the page fetches: each `RULESETS + '..'` of it below its `RULESETS`
/// constant, in the order written.
fn page_paths(script: &str) -> Vec<String> {
    let quoted_after = |text: &str| text.split_once('\'').map(|(held, _)| held.to_owned());
    let Some(base) = script
        .split_once("const RULESETS = '")
        .and_then(|(_, rest)| quoted_after(rest))
    else {
        return Vec::new();
    };
    script
        .split("RULESETS + '")
        .skip(1)
        .filter_map(quoted_after)
        .map(|file| format!("{base}{file}"))
        .collect()
}

/// What is wrong with the check page: its script fetches other files than [`PAGE_FILES`], or the
/// script or the document names the Duel.
fn page_violations(script: &str, document: &str) -> Vec<String> {
    let mut violations = Vec::new();
    let paths = page_paths(script);
    if paths != PAGE_FILES {
        violations.push(format!("main.js fetches {paths:?}"));
    }
    for (name, text) in [("main.js", script), ("index.html", document)] {
        for (at, line) in text.lines().enumerate() {
            if line.to_lowercase().contains("duel") {
                violations.push(format!("{name}:{} names the Duel", at + 1));
            }
        }
    }
    violations
}

#[test]
fn the_check_page_violations_are_named() {
    let good = "const RULESETS = '../../../rulesets/leader-ruleset/';\n\
        const FILES = {\n\
        ruleset: RULESETS + 'leader-ruleset.yaml',\n\
        catalog: RULESETS + 'leader-catalog.yaml',\n\
        decks: [RULESETS + 'decks/deck-a.yaml', RULESETS + 'decks/deck-b.yaml'],\n\
        };\n";
    assert_eq!(
        page_violations(good, "<p>Plays the Leader Ruleset.</p>"),
        Vec::<String>::new()
    );
    // The decks the other way round: seat 0 would play deck B.
    let swapped = good
        .replace("deck-a", "deck-x")
        .replace("deck-b", "deck-a")
        .replace("deck-x", "deck-b");
    assert_eq!(
        page_violations(&swapped, ""),
        [format!(
            "main.js fetches {:?}",
            [PAGE_FILES[0], PAGE_FILES[1], PAGE_FILES[3], PAGE_FILES[2]]
        )]
    );
    assert_eq!(
        page_violations(good, "<h1>Page</h1>\n<p>Plays the shipped Duel.</p>"),
        ["index.html:2 names the Duel"]
    );
    let commented = format!("{good}// was duel-ruleset\n");
    assert_eq!(
        page_violations(&commented, ""),
        ["main.js:7 names the Duel"]
    );
}

#[test]
fn the_check_page_plays_the_shipped_leader_files() {
    let page = concat!(env!("CARGO_MANIFEST_DIR"), "/www");
    let text = |path: &str| {
        std::fs::read_to_string(format!("{page}/{path}"))
            .unwrap_or_else(|error| panic!("{path}, from www/, is readable: {error}"))
    };
    let script = text("main.js");
    assert_eq!(
        page_violations(&script, &text("index.html")),
        Vec::<String>::new()
    );
    let files: Vec<String> = page_paths(&script).iter().map(|path| text(path)).collect();
    let [ruleset, catalog, deck_a, deck_b] = files.as_slice() else {
        panic!("four files: {}", files.len())
    };
    // The shipped files, and a Game starts from them in the page's order.
    assert_eq!(
        [ruleset, catalog, deck_a, deck_b],
        [RULESET, CATALOG, DECK_A, DECK_B]
    );
    let mut local = LocalGame::new(ruleset, catalog, &[deck_a, deck_b], "0", "0")
        .expect("the page's files make a Local Game");
    assert!(!drain(&mut local).is_empty());
}
