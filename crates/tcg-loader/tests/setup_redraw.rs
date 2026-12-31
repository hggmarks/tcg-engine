//! Acceptance tests for ticket #197 [78]: the Setup Step `redraw`, on a ruleset of this file.
//! Each selected Player, in seat order, is asked whether to redraw: Game creation waits for the
//! Answer, and after the last one the rest of setup, the first Turn and the win conditions run.
//!
//! Two Players, a `chief` whose `keeps` counts the cards the step after the `redraw` puts into the
//! reserve, and 12 `pawn` in a deck that is not shuffled, so its top is its last card. Seat 0 holds
//! the cards 0 (chief) and 1 to 12, seat 1 the cards 13 (chief) and 14 to 25: each opens with its
//! top 5 cards in hand.

#[path = "common/liveness.rs"]
mod liveness;
#[path = "common/opening.rs"]
mod opening;

use opening::keep_opening_hands;

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Answer, Branch, BranchKind, CardInstanceId, DecisionKind, DeclarativeRuleset,
    EffectPath, EffectSource, Event, GameCreation, GameCreationError, GameState, Loss, LossReason,
    ObservedAction, ObservedAnswer, ObservedCard, ObservedEvent, PausedResolution, Rejection,
    TakenAction, Viewer,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset, Transition};
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, FieldValue, PhaseId, PlayerStateId,
    ReferenceTarget, WinConditionId, ZoneId,
};
use tcg_engine::turn::TurnNumber;
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, LoadError, YamlErrorKind,
};

const RULESET: &str = "
meta: { id: redrawn, version: 1 }

parameters:
  players: 2
  starting_player: 0

zones:
  - { id: deck,       visibility: hidden, ordered: true }
  - { id: hand,       visibility: owner,  ordered: false }
  - { id: reserve,    visibility: hidden, ordered: true }
  - { id: chief_zone, visibility: public, ordered: false }

card_types:
  - id: chief
    fields:
      - { name: name,  type: text }
      - { name: keeps, type: int }
    instance_state: []
    effects: false
  - id: unit
    fields:
      - { name: name, type: text }
    instance_state: []
    effects: false

inputs:
  - { id: chief,     card_types: [chief], size: 1,  zone: chief_zone }
  - { id: main_deck, card_types: [unit],  size: 12, max_copies: 12, zone: deck }

player_state:
  - { id: points, type: int, init: 0 }

setup:
  - draw: { player: each, from: deck, to: hand, count: 5 }
  - redraw: { player: each, from: deck, to: hand }
  - draw: { player: each, from: deck, to: reserve, count: { ref: chief.keeps } }

turn:
  phases:
    - id: start
      automatic:
        - add_state: { player: active, state: points, amount: 1 }
    - id: main
      actions: [pass_turn]

actions:
  - id: pass_turn
    effects: [ { end_turn: {} } ]

win_conditions:
  - id: reserve_out
    when: { zone_empty: reserve }
    loser: owner
";

const CATALOG: &str = "
meta: { ruleset: redrawn, ruleset_version: 1 }

cards:
  - { id: elder,  type: chief, fields: { name: \"Elder\",  keeps: 2 } }
  - { id: bare,   type: chief, fields: { name: \"Bare\",   keeps: 0 } }
  - { id: owing,  type: chief, fields: { name: \"Owing\",  keeps: -2 } }
  - { id: greedy, type: chief, fields: { name: \"Greedy\", keeps: 10 } }
  - { id: pawn,   type: unit,  fields: { name: \"Pawn\" } }
";

/// The index of the `redraw` step in the ruleset's `setup`.
const REDRAW_STEP: u32 = 1;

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

fn decks_of(ruleset: &DeclarativeRuleset, chiefs: [&str; 2]) -> Vec<DeckList> {
    chiefs
        .iter()
        .map(|chief| {
            let yaml = format!(
                "inputs:\n  - input: chief\n    cards:\n      - {{ card: {chief}, count: 1 }}\n  \
                 - input: main_deck\n    cards:\n      - {{ card: pawn, count: 12 }}\n"
            );
            load_deck_list(ruleset.definition(), ruleset.catalog(), &yaml)
                .expect("the deck is legal")
        })
        .collect()
}

/// The Game of `ruleset_yaml` with the chiefs `chiefs` for seat 0 and seat 1.
fn create_with(
    ruleset_yaml: &str,
    chiefs: [&str; 2],
    seed: u64,
) -> (DeclarativeRuleset, Result<GameCreation, GameCreationError>) {
    let ruleset = ruleset_of(ruleset_yaml);
    let decks = decks_of(&ruleset, chiefs);
    let creation = ruleset.create_game(&decks, Seed(seed));
    if creation.is_ok() {
        liveness::assert_live(&ruleset, &decks);
    }
    (ruleset, creation)
}

fn created() -> (DeclarativeRuleset, GameCreation) {
    let (ruleset, creation) = create_with(RULESET, ["elder", "elder"], 1);
    (ruleset, creation.expect("the decks create a game"))
}

fn redraw(player: u32, yes: bool) -> Action {
    Action::Answer {
        player: p(player),
        answer: Answer::Redraw(yes),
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

fn cards(state: &GameState, seat: u32, zone_id: &str) -> Vec<CardInstanceId> {
    state
        .zone(p(seat), &zone(zone_id))
        .expect("the zone exists")
        .to_vec()
}

fn ids(numbers: &[u32]) -> Vec<CardInstanceId> {
    numbers.iter().copied().map(CardInstanceId).collect()
}

fn moved(card: CardInstanceId, seat: u32, from: &str, to: &str) -> Event {
    Event::CardMoved {
        card,
        player: p(seat),
        from: zone(from),
        to: zone(to),
    }
}

/// The pause of the `redraw` step of `seat`: nothing but its source and the step it is at.
fn setup_pause(seat: u32) -> PausedResolution {
    setup_pause_at(seat, REDRAW_STEP)
}

/// The pause of `seat` at the `redraw` step of index `step` in `setup`.
fn setup_pause_at(seat: u32, step: u32) -> PausedResolution {
    PausedResolution {
        source: EffectSource::Setup { player: p(seat) },
        at: EffectPath {
            branches: vec![],
            choice: step,
        },
        queue: vec![],
        unscanned: vec![],
        resolutions: 0,
        bound: vec![],
        outer: vec![],
        then: vec![],
    }
}

fn pending_for(seat: u32) -> Event {
    Event::DecisionPending {
        decider: p(seat),
        kind: DecisionKind::Redraw,
        paused: setup_pause(seat),
    }
}

fn answered(seat: u32, yes: bool) -> Event {
    Event::DecisionAnswered {
        player: p(seat),
        answer: Answer::Redraw(yes),
    }
}

/// The Events of a redraw of `seat` from `state`: the cards of `to` go back onto the deck, bottom
/// first, the deck is shuffled with the Random State of the Game, and as many cards are drawn from
/// its top.
fn redraw_events(state: &GameState, seat: u32) -> Vec<Event> {
    let returned = cards(state, seat, "hand");
    let mut order = cards(state, seat, "deck");
    order.extend(returned.iter().copied());
    let mut random_state = state.random_state().clone();
    random_state.shuffle(&mut order);
    let mut events: Vec<Event> = returned
        .iter()
        .map(|card| moved(*card, seat, "hand", "deck"))
        .collect();
    events.push(Event::ZoneShuffled {
        player: p(seat),
        zone: zone("deck"),
        order: order.clone(),
        random_state,
    });
    events.extend(
        order
            .iter()
            .rev()
            .take(returned.len())
            .map(|card| moved(*card, seat, "deck", "hand")),
    );
    events
}

/// The end of creation from `state`, a GameState in which every Player has answered: each Player's
/// two reserve cards, then the first Turn.
fn rest_of_setup(state: &GameState) -> Vec<Event> {
    let mut events = Vec::new();
    for seat in 0..2 {
        events.extend(
            cards(state, seat, "deck")
                .iter()
                .rev()
                .take(2)
                .map(|card| moved(*card, seat, "deck", "reserve")),
        );
    }
    events.extend([
        Event::TurnBegan {
            player: p(0),
            turn: TurnNumber::FIRST,
        },
        Event::PhaseBegan {
            phase: PhaseId::new("start"),
        },
        Event::PlayerStateChanged {
            player: p(0),
            state: PlayerStateId::new("points"),
            value: FieldValue::Int(1),
        },
        Event::PhaseBegan {
            phase: PhaseId::new("main"),
        },
    ]);
    events
}

// ---- the redraw

#[test]
fn a_redraw_returns_the_whole_hand_shuffles_and_draws_as_many() {
    let (ruleset, creation) = created();
    let opening = &creation.opening.state;
    assert_eq!(cards(opening, 0, "hand"), ids(&[12, 11, 10, 9, 8]));
    assert_eq!(
        creation.opening.trace.events().last(),
        Some(&pending_for(0))
    );

    let first = take(&ruleset, opening, &redraw(0, true));
    // The five cards go back bottom first, one shuffle, five draws from the top, the next question.
    let mut expected = vec![answered(0, true)];
    expected.extend(redraw_events(opening, 0));
    expected.push(pending_for(1));
    assert_eq!(expected.len(), 13);
    assert_eq!(first.trace.events(), expected);
    assert_eq!(cards(&first.state, 0, "hand").len(), 5);
    assert_eq!(cards(&first.state, 0, "deck").len(), 7);
    assert_ne!(first.state.random_state(), opening.random_state());
    for zone_id in ["deck", "hand", "reserve", "chief_zone"] {
        assert_eq!(
            cards(&first.state, 1, zone_id),
            cards(opening, 1, zone_id),
            "seat 1's `{zone_id}` is untouched"
        );
    }

    // The last Answer's transition holds the rest of setup and the first Turn.
    let second = take(&ruleset, &first.state, &redraw(1, true));
    let mut expected = vec![answered(1, true)];
    expected.extend(redraw_events(&first.state, 1));
    let redrawn = first
        .state
        .apply_trace(&expected)
        .expect("the redraw applies");
    expected.extend(rest_of_setup(&redrawn));
    assert_eq!(second.trace.events(), expected);
    assert!(second.state.pending_decision().is_none());

    // It asks even when `to` is empty, and then only shuffles.
    let empty_handed = edit(
        RULESET,
        "  - draw: { player: each, from: deck, to: hand, count: 5 }\n",
        "",
    );
    let (ruleset, creation) = create_with(&empty_handed, ["elder", "elder"], 1);
    let opening = creation.expect("the decks create a game").opening.state;
    let pending = opening.pending_decision().expect("a question");
    assert_eq!(
        (pending.decider(), pending.kind()),
        (p(0), DecisionKind::Redraw)
    );
    let first = take(&ruleset, &opening, &redraw(0, true));
    let [answer, shuffle, Event::DecisionPending { decider, .. }] = first.trace.events() else {
        panic!(
            "an Answer, a shuffle and a question: {:?}",
            first.trace.events()
        )
    };
    assert_eq!(answer, &answered(0, true));
    assert_eq!([shuffle.clone()].as_slice(), redraw_events(&opening, 0));
    assert_eq!(*decider, p(1));
}

#[test]
fn each_player_is_asked_to_redraw_once() {
    for (zero, one) in [(false, false), (false, true), (true, false), (true, true)] {
        let what = format!("answers {zero} and {one}");
        let (ruleset, creation) = created();
        let opening = &creation.opening.state;
        assert_eq!(
            opening.pending_decision().expect("a question").paused(),
            &setup_pause(0),
            "{what}"
        );
        let first = take(&ruleset, opening, &redraw(0, zero));
        let pending = first.state.pending_decision().expect("a second question");
        assert_eq!(pending.paused(), &setup_pause(1), "{what}");
        assert_eq!(pending.decider(), p(1), "{what}");
        let second = take(&ruleset, &first.state, &redraw(1, one));
        assert!(second.state.pending_decision().is_none(), "{what}");
        let questions = creation
            .opening
            .trace
            .events()
            .iter()
            .chain(first.trace.events())
            .chain(second.trace.events())
            .filter(|event| matches!(event, Event::DecisionPending { .. }))
            .count();
        assert_eq!(questions, 2, "{what}");
        for yes in [false, true] {
            assert_eq!(
                ruleset.transition(&second.state, &redraw(0, yes)).err(),
                Some(Rejection::NoDecisionPending),
                "{what}"
            );
        }
    }

    // `active` asks the starting Player alone, and setup goes on to its end.
    const STEP: &str = "  - redraw: { player: each, from: deck, to: hand }\n";
    let starting_player = edit(
        RULESET,
        STEP,
        "  - redraw: { player: active, from: deck, to: hand }\n",
    );
    let (ruleset, creation) = create_with(&starting_player, ["elder", "elder"], 1);
    let opening = creation.expect("the decks create a game").opening.state;
    assert_eq!(
        opening.pending_decision().expect("a question").paused(),
        &setup_pause(0)
    );
    let only = take(&ruleset, &opening, &redraw(0, false));
    let mut expected = vec![answered(0, false)];
    expected.extend(rest_of_setup(&opening));
    assert_eq!(only.trace.events(), expected);
    assert!(only.state.pending_decision().is_none());

    // Two `redraw` steps ask both Players, then both again, each pause at its own step.
    let twice = edit(RULESET, STEP, &format!("{STEP}{STEP}"));
    let (ruleset, creation) = create_with(&twice, ["elder", "elder"], 1);
    let mut state = creation.expect("the decks create a game").opening.state;
    for (seat, step) in [
        (0, REDRAW_STEP),
        (1, REDRAW_STEP),
        (0, REDRAW_STEP + 1),
        (1, REDRAW_STEP + 1),
    ] {
        let pending = state.pending_decision().expect("a question");
        assert_eq!(pending.paused(), &setup_pause_at(seat, step));
        assert_eq!(state.turn_number(), None);
        state = take(&ruleset, &state, &redraw(seat, true)).state;
    }
    assert!(state.pending_decision().is_none());
    assert_eq!(state.turn_number(), Some(TurnNumber::FIRST));
    for seat in 0..2 {
        assert_eq!(cards(&state, seat, "hand").len(), 5);
        assert_eq!(cards(&state, seat, "reserve").len(), 2);
    }
}

#[test]
fn only_the_asked_player_answers_a_redraw() {
    let (ruleset, creation) = created();
    let state = creation.opening.state;
    let before = state.clone();
    let rejected = |action: Action| ruleset.transition(&state, &action).err();

    assert_eq!(
        rejected(redraw(1, false)),
        Some(Rejection::NotDecidingPlayer {
            player: p(1),
            deciding: p(0),
        })
    );
    assert_eq!(
        rejected(Action::Declared {
            player: p(0),
            action: ActionId::new("pass_turn"),
            arguments: vec![],
        }),
        Some(Rejection::DeclaredWhileDecisionPending)
    );
    assert_eq!(
        rejected(Action::Pass { player: p(0) }),
        Some(Rejection::PassWhileDecisionPending)
    );
    assert_eq!(
        rejected(Action::Activate {
            player: p(0),
            card: CardInstanceId(1),
            ability: 0,
        }),
        Some(Rejection::ActivateWhileDecisionPending)
    );
    for answer in [Answer::Option(0), Answer::Card(CardInstanceId(12))] {
        assert_eq!(
            rejected(Action::Answer {
                player: p(0),
                answer,
            }),
            Some(Rejection::WrongAnswerKind {
                kind: DecisionKind::Redraw
            })
        );
    }
    assert_eq!(state, before);
}

#[test]
fn a_setup_pause_that_is_not_at_a_redraw_is_a_paused_effect_mismatch() {
    let (ruleset, creation) = created();
    // The same question, held at the draw step, held as a question of another kind, held inside a
    // nested list, and held with a source that names the Player who does not decide.
    let in_a_branch = PausedResolution {
        at: EffectPath {
            branches: vec![Branch {
                effect: 0,
                into: BranchKind::Then,
            }],
            choice: REDRAW_STEP,
        },
        ..setup_pause(0)
    };
    let at_the_draw = PausedResolution {
        at: EffectPath {
            branches: vec![],
            choice: 0,
        },
        ..setup_pause(0)
    };
    for (kind, paused) in [
        (DecisionKind::Redraw, at_the_draw),
        (DecisionKind::Option, setup_pause(0)),
        (DecisionKind::Redraw, in_a_branch),
        (DecisionKind::Redraw, setup_pause(1)),
    ] {
        let mut state = creation.opening.state.clone();
        state
            .apply(&answered(0, false))
            .expect("the question is answered");
        state
            .apply(&Event::DecisionPending {
                decider: p(0),
                kind,
                paused: paused.clone(),
            })
            .expect("a question");
        let before = state.clone();
        assert_eq!(
            ruleset.transition(&state, &redraw(0, false)).err(),
            Some(Rejection::PausedEffectMismatch),
            "{kind:?} {paused:?}"
        );
        assert_eq!(state, before);
    }
}

#[test]
fn a_setup_that_cannot_be_completed_after_an_answer_is_a_typed_rejection() {
    // Game creation excludes this, so the GameState is arranged by hand: seat 0 has answered, the
    // deck of seat 1 is gone, and seat 1 is asked.
    let (ruleset, creation) = created();
    let mut state = creation.opening.state;
    state
        .apply(&answered(0, false))
        .expect("the question is answered");
    for card in cards(&state, 1, "deck") {
        state
            .apply(&moved(card, 1, "deck", "hand"))
            .expect("the arranged Event is accepted");
    }
    state.apply(&pending_for(1)).expect("a question");
    let before = state.clone();
    // The step after the `redraw` draws from that deck.
    assert_eq!(
        ruleset.transition(&state, &redraw(1, false)).err(),
        Some(Rejection::SetupNotCompleted { step: 2 })
    );
    assert_eq!(state, before);
}

#[test]
fn two_runs_with_a_redraw_give_the_same_state_and_trace() {
    let run = |seed: u64| {
        let (ruleset, creation) = create_with(RULESET, ["elder", "elder"], seed);
        let creation = creation.expect("the decks create a game");
        let first = take(&ruleset, &creation.opening.state, &redraw(0, true));
        let second = take(&ruleset, &first.state, &redraw(1, true));
        (creation, first, second)
    };
    assert_eq!(run(7), run(7));
    assert_ne!(
        cards(&run(7).2.state, 0, "hand"),
        cards(&run(8).2.state, 0, "hand")
    );
}

// ---- what the opponent sees

#[test]
fn the_opponent_sees_a_redraw_and_no_card() {
    let (ruleset, creation) = created();
    let opening = &creation.opening.state;
    let mut observers: Vec<_> = (0..2)
        .map(|seat| {
            let mut observer = ruleset
                .observer(Viewer::Player(p(seat)), &creation.empty, &[])
                .expect("an Observer");
            ruleset
                .follow_events(
                    &mut observer,
                    &creation.empty,
                    creation.opening.trace.events(),
                )
                .expect("the creation is followed");
            observer
        })
        .collect();
    let previous: Vec<_> = observers
        .iter()
        .map(|observer| ruleset.observe(observer, opening).expect("observed"))
        .collect();
    let old_hand: Vec<ObservedCard> = previous[0]
        .zones(p(0))
        .expect("seat 0")
        .iter()
        .find(|held| held.zone() == &zone("hand"))
        .expect("the hand")
        .cards()
        .expect("its owner sees it")
        .to_vec();

    let answer = redraw(0, true);
    let listed = [false, true].map(|yes| ObservedAction::Answer {
        player: p(0),
        answer: ObservedAnswer::Redraw(yes),
    });
    assert_eq!(
        ruleset.observed_legal_actions(&observers[0], opening),
        Ok(listed.to_vec())
    );
    assert_eq!(
        ruleset.observed_legal_actions(&observers[1], opening),
        Ok(vec![])
    );
    assert_eq!(
        ruleset.translate_action(&observers[0], &listed[1]),
        Ok(answer.clone())
    );

    let transition = take(&ruleset, opening, &answer);
    let observed: Vec<_> = observers
        .iter_mut()
        .map(|observer| {
            ruleset
                .follow_transition(observer, opening, &answer, &transition)
                .expect("the transition is followed")
        })
        .collect();

    // The opponent: who redrew and how many cards went and came, and no card.
    let unseen = |from: &str, to: &str| ObservedEvent::UnseenCardMoved {
        player: p(0),
        from: zone(from),
        to: zone(to),
    };
    let taken = TakenAction::Answer {
        player: p(0),
        answer: ObservedAnswer::Redraw(true),
    };
    let answered = ObservedEvent::DecisionAnswered {
        player: p(0),
        answer: ObservedAnswer::Redraw(true),
    };
    let shuffled = ObservedEvent::UnseenZoneShuffled {
        player: p(0),
        zone: zone("deck"),
    };
    let asked = ObservedEvent::DecisionPending {
        decider: p(1),
        kind: DecisionKind::Redraw,
    };
    let mut expected = vec![answered.clone()];
    expected.extend(std::iter::repeat_n(unseen("hand", "deck"), 5));
    expected.push(shuffled.clone());
    expected.extend(std::iter::repeat_n(unseen("deck", "hand"), 5));
    expected.push(asked.clone());
    assert_eq!(observed[1].action, taken);
    assert_eq!(observed[1].events, expected);

    // The owner: the same, with its old cards leaving sight and five new Observed Cards coming.
    assert_eq!(observed[0].action, taken);
    let events = &observed[0].events;
    assert_eq!(events.len(), 13);
    assert_eq!(events[0], answered);
    for (event, old) in events[1..6].iter().zip(&old_hand) {
        assert_eq!(
            event,
            &ObservedEvent::CardMovedOutOfSight {
                card: *old,
                player: p(0),
                from: zone("hand"),
                to: zone("deck"),
            }
        );
    }
    assert_eq!(events[6], shuffled);
    for event in &events[7..12] {
        let ObservedEvent::CardMovedIntoSight { card, player, .. } = event else {
            panic!("a card comes into sight: {event:?}")
        };
        assert_eq!(*player, p(0));
        assert!(!old_hand.contains(card), "a new Observed Card: {card:?}");
    }
    assert_eq!(events[12], asked);

    // Both see the same question, and apply their Events to the state they held.
    assert_eq!(
        observed[0].state.pending_decision(),
        observed[1].state.pending_decision()
    );
    for (before, after) in previous.iter().zip(&observed) {
        assert_eq!(before.apply_events(&after.events), Ok(after.state.clone()));
    }
}

// ---- creation

#[test]
fn a_setup_that_would_fail_after_a_redraw_fails_game_creation() {
    let error = |ruleset_yaml: &str, chiefs: [&str; 2]| {
        create_with(ruleset_yaml, chiefs, 1)
            .1
            .expect_err("creation fails")
    };
    // Seven cards are left after the hand, and the step after the `redraw` draws ten.
    for (chiefs, seat) in [(["greedy", "elder"], 0), (["elder", "greedy"], 1)] {
        assert_eq!(
            error(RULESET, chiefs),
            GameCreationError::SetupDrawFromEmptyZone {
                step: 2,
                player: p(seat),
                zone: zone("deck"),
            }
        );
    }
    // A negative Setup Count.
    assert_eq!(
        error(RULESET, ["elder", "owing"]),
        GameCreationError::SetupCountNegative {
            step: 2,
            player: p(1),
            value: -2,
        }
    );
    // An overflow in the start of the first Turn.
    let full = edit(
        RULESET,
        "{ id: points, type: int, init: 0 }",
        "{ id: points, type: int, init: 9223372036854775807 }",
    );
    assert_eq!(
        error(&full, ["elder", "elder"]),
        GameCreationError::PlayerStateOverflow {
            player: p(0),
            state: PlayerStateId::new("points"),
        }
    );
}

#[test]
fn no_win_condition_is_judged_until_setup_is_complete() {
    // At both questions both reserves are empty: the step that fills them comes after.
    let (ruleset, creation) = created();
    let opening = creation.opening.state.clone();
    assert!(cards(&opening, 0, "reserve").is_empty());
    assert!(opening.outcome().is_none());
    let (state, events) = keep_opening_hands(&ruleset, &creation.opening);
    assert!(state.outcome().is_none());
    assert!(!events
        .iter()
        .any(|event| matches!(event, Event::GameEnded { .. })));

    // Seat 1's reserve stays empty: it loses in the transition that completes setup, not before.
    let (ruleset, creation) = create_with(RULESET, ["elder", "bare"], 1);
    let opening = creation.expect("the decks create a game").opening.state;
    assert!(opening.outcome().is_none());
    let first = take(&ruleset, &opening, &redraw(0, false));
    assert!(first.state.outcome().is_none());
    assert_eq!(first.trace.events(), [answered(0, false), pending_for(1)]);
    let second = take(&ruleset, &first.state, &redraw(1, false));
    let loss = Loss {
        player: p(1),
        reason: LossReason::WinCondition(WinConditionId::new("reserve_out")),
    };
    assert_eq!(
        second.trace.events().last(),
        Some(&Event::GameEnded {
            losses: vec![loss.clone()]
        })
    );
    assert_eq!(
        second
            .trace
            .events()
            .iter()
            .filter(|event| matches!(event, Event::GameEnded { .. }))
            .count(),
        1
    );
    let outcome = second.state.outcome().expect("the Game has ended");
    assert_eq!(outcome.winners(), [p(0)]);
    assert_eq!(outcome.losses(), [loss]);
    assert_eq!(
        second.state.turn_number(),
        Some(TurnNumber::FIRST),
        "the first Turn began in the same transition"
    );
    assert!(ruleset.legal_actions(&second.state).is_empty());
}

// ---- load errors

#[test]
fn the_zones_and_the_player_of_a_redraw_are_checked() {
    const STEP: &str = "redraw: { player: each, from: deck, to: hand }";
    let at = |key: &str| {
        DefinitionPath::root()
            .key("setup")
            .index(1)
            .key("redraw")
            .key(key)
    };
    let definition_error = |step: &str| match load_ruleset_definition(&edit(RULESET, STEP, step)) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error for `{step}`, got {other:?}"),
    };
    for selector in ["nobody", "controller", "opponent"] {
        assert_eq!(
            definition_error(&format!(
                "redraw: {{ player: {selector}, from: deck, to: hand }}"
            )),
            DefinitionError {
                path: at("player"),
                kind: DefinitionErrorKind::UnknownPlayerSelector {
                    selector: selector.to_string(),
                },
            }
        );
    }
    let dangling = |key: &str| DefinitionError {
        path: at(key),
        kind: DefinitionErrorKind::DanglingReference {
            target: ReferenceTarget::Zone,
            id: "nowhere".to_string(),
        },
    };
    assert_eq!(
        definition_error("redraw: { player: each, from: nowhere, to: hand }"),
        dangling("from")
    );
    assert_eq!(
        definition_error("redraw: { player: each, from: deck, to: nowhere }"),
        dangling("to")
    );
    assert_eq!(
        definition_error("redraw: { player: each, from: chief_zone, to: hand }"),
        DefinitionError {
            path: at("from"),
            kind: DefinitionErrorKind::ZoneNotOrdered {
                zone: "chief_zone".to_string(),
            },
        }
    );

    let yaml_error = |from: &str, to: &str| match load_ruleset_definition(&edit(RULESET, from, to))
    {
        Err(LoadError::Yaml(error)) => error,
        other => panic!("expected a YAML error for `{to}`, got {other:?}"),
    };
    let unknown = |key: &str| YamlErrorKind::UnknownKey {
        key: key.to_string(),
    };
    // It has no `count`.
    let error = yaml_error(
        STEP,
        "redraw: { player: each, from: deck, to: hand, count: 5 }",
    );
    assert_eq!((error.kind, error.path), (unknown("count"), at("count")));
    // It is a Setup Step only.
    let error = yaml_error(
        "        - add_state: { player: active, state: points, amount: 1 }\n",
        "        - redraw: { player: active, from: deck, to: hand }\n",
    );
    assert_eq!(
        (error.kind, error.path),
        (
            unknown("redraw"),
            DefinitionPath::root()
                .key("turn")
                .key("phases")
                .index(0)
                .key("automatic")
                .index(0)
        )
    );
    let error = yaml_error(
        "    effects: [ { end_turn: {} } ]",
        "    effects: [ { redraw: { player: active, from: deck, to: hand } } ]",
    );
    assert_eq!(
        (error.kind, error.path),
        (
            unknown("redraw"),
            DefinitionPath::root()
                .key("actions")
                .index(0)
                .key("effects")
                .index(0)
        )
    );
}
