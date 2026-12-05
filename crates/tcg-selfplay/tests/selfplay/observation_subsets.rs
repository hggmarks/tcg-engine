//! The three observation Invariants over a fixed Seed subset of each ruleset (ticket #123,
//! ADR-0053): the 1,000-Seed tests run `Checks::EngineOnly`, and these four tests play Seeds
//! `0..N` of the Small, Effects, Response and Duel Rulesets under `Checks::On`: the twelve
//! Invariants, the observation replay included, which grows with the square of a Game's length
//! (ADR-0031).
//!
//! Each test also counts what its subset reached that the observation checks exist for (the
//! observation-coverage counts) and asserts the counts exactly, each field named when it is 0. A
//! count is taken by walking each Game once, linearly (ADR-0053): from `creation.opening.state`,
//! `transition` each recorded Action and observe per Viewer as needed. It never replays a prefix
//! for each step, so it does not grow with the square of a Game's length.
//!
//! Everything runs on the real rulesets, catalogs and sample decks.

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Answer, DecisionKind, DeclarativeRuleset, Event, GameState, ObservedEvent, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset};
use tcg_engine::ruleset_definition::Face;
use tcg_selfplay::{self_play, Checks, SelfPlayGame};

use crate::common::{
    decks, duel, duel_decks, effects, effects_decks, response, response_decks, small, MAX_STEPS,
};

/// The Seeds of the Small subset: `0..SMALL_OBSERVED_SEEDS`. See ADR-0053 for why this many.
const SMALL_OBSERVED_SEEDS: u64 = 100;
/// The Seeds of the Effects subset: at least the Small's (ADR-0053).
const EFFECTS_OBSERVED_SEEDS: u64 = 100;
/// The Seeds of the Response subset: ADR-0053.
const RESPONSE_OBSERVED_SEEDS: u64 = 100;
/// The Seeds of the Duel subset: at least the Response's, since the Duel holds the most hidden
/// constructs (ADR-0053).
const DUEL_OBSERVED_SEEDS: u64 = 100;

const _: () = assert!(
    EFFECTS_OBSERVED_SEEDS >= SMALL_OBSERVED_SEEDS,
    "a ruleset with more hidden constructs observes at least as many Seeds"
);
const _: () = assert!(
    DUEL_OBSERVED_SEEDS >= RESPONSE_OBSERVED_SEEDS,
    "a ruleset with more hidden constructs observes at least as many Seeds"
);
const _: () = assert!(
    SMALL_OBSERVED_SEEDS >= 100
        && EFFECTS_OBSERVED_SEEDS >= 100
        && RESPONSE_OBSERVED_SEEDS >= 100
        && DUEL_OBSERVED_SEEDS >= 100,
    "every subset has at least 100 Seeds"
);

fn viewers() -> [Viewer; 2] {
    [Viewer::Player(PlayerId(0)), Viewer::Player(PlayerId(1))]
}

/// Walks `game` once, linearly: from the Opening Position, each recorded Action is run through
/// `ruleset` and `step` sees the GameState before it, the Action, and the Events and GameState it
/// produced.
fn walk(
    ruleset: &DeclarativeRuleset,
    game: &SelfPlayGame,
    mut step: impl FnMut(&GameState, &Action, &[Event], &GameState),
) {
    let mut state = game.creation.opening.state.clone();
    for action in game.record.actions() {
        let transition = ruleset
            .transition(&state, action)
            .expect("a recorded Action is accepted");
        step(&state, action, transition.trace.events(), &transition.state);
        state = transition.state;
    }
}

/// Walks `game` once for each Viewer: the Opening Position, then each accepted transition, with
/// what the Viewer observed. `step` gets the Viewer, the Observed Events and the Observed
/// GameState after them, and the number of Concealed Cards in it.
fn walk_observed(
    ruleset: &DeclarativeRuleset,
    game: &SelfPlayGame,
    mut step: impl FnMut(Viewer, &[ObservedEvent], usize),
) {
    for viewer in viewers() {
        let empty = &game.creation.empty;
        let mut observer = ruleset.observer(viewer, empty, &[]).expect("the Observer");
        let events = ruleset
            .follow_events(&mut observer, empty, game.creation.opening.trace.events())
            .expect("the creation trace is followed");
        let opening = ruleset
            .observe(&observer, &game.creation.opening.state)
            .expect("the Opening Position is observed");
        step(viewer, &events, opening.concealed_cards().len());
        let mut state = game.creation.opening.state.clone();
        for action in game.record.actions() {
            let transition = ruleset
                .transition(&state, action)
                .expect("a recorded Action is accepted");
            let followed = ruleset
                .follow_transition(&mut observer, &state, action, &transition)
                .expect("the transition is followed");
            step(
                viewer,
                &followed.events,
                followed.state.concealed_cards().len(),
            );
            state = transition.state;
        }
    }
}

/// Plays Seeds `0..seeds` under `Checks::On` and sums `count` over the Games. A Game that fails a
/// check is a failure line, never a panic, so the test reports every Seed.
fn play_observed_subset<U: Default>(
    ruleset: &DeclarativeRuleset,
    decks: &[DeckList],
    seeds: u64,
    mut count: impl FnMut(&DeclarativeRuleset, &SelfPlayGame, &mut U),
) -> (Vec<String>, U) {
    let mut failures = Vec::new();
    let mut used = U::default();
    for seed in 0..seeds {
        match self_play(ruleset, decks, Seed(seed), MAX_STEPS, Checks::On) {
            Ok(game) => count(ruleset, &game, &mut used),
            Err(failure) => failures.push(format!(
                "seed {}: failed after Action index {:?}: {:?}",
                failure.seed.0, failure.action_index, failure.kind
            )),
        }
    }
    (failures, used)
}

/// Fails, naming the field, for each count that is 0.
fn assert_each_at_least_one(ruleset: &str, seeds: u64, fields: &[(&str, usize)]) {
    for (name, count) in fields {
        assert!(
            *count >= 1,
            "observation-coverage count {name} is 0 over the {ruleset} Seeds 0..{seeds}: raise the subset"
        );
    }
}

// ---- Small

/// What the Small Games of the subset showed their Viewers (ADR-0053). The Small Ruleset has no
/// face-down card, so its hidden constructs are the cards a Viewer cannot see: a card that moves
/// where the Viewer does not see it, and a card that moves into the Viewer's sight.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct SmallObservationCoverage {
    /// `UnseenCardMoved` Observed Events, over both Viewers: a card moved among zones the Viewer
    /// does not see.
    unseen_card_moves_observed: usize,
    /// `CardMovedIntoSight` Observed Events, over both Viewers: a card the Viewer starts to see.
    cards_moved_into_sight_observed: usize,
}

fn small_coverage(
    ruleset: &DeclarativeRuleset,
    game: &SelfPlayGame,
    used: &mut SmallObservationCoverage,
) {
    walk_observed(ruleset, game, |_, events, _| {
        for event in events {
            match event {
                ObservedEvent::UnseenCardMoved { .. } => used.unseen_card_moves_observed += 1,
                ObservedEvent::CardMovedIntoSight { .. } => {
                    used.cards_moved_into_sight_observed += 1
                }
                _ => {}
            }
        }
    });
}

#[test]
fn small_self_play_keeps_every_observation_invariant_over_seeds_0_to_100() {
    let ruleset = small();
    let decks = decks(&ruleset);
    let (failures, used): (_, SmallObservationCoverage) =
        play_observed_subset(&ruleset, &decks, SMALL_OBSERVED_SEEDS, small_coverage);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_each_at_least_one(
        "Small",
        SMALL_OBSERVED_SEEDS,
        &[
            (
                "unseen_card_moves_observed",
                used.unseen_card_moves_observed,
            ),
            (
                "cards_moved_into_sight_observed",
                used.cards_moved_into_sight_observed,
            ),
        ],
    );
    assert_eq!(
        used,
        SmallObservationCoverage {
            unseen_card_moves_observed: 2033,
            cards_moved_into_sight_observed: 7244,
        },
        "the observation-coverage counts over the Small Seeds 0..100 are not the ones of ADR-0053's table"
    );
}

// ---- Effects

/// What the Effects Games of the subset decided: the Choices whose Observed Pending Decision and
/// Observed Answers the observation checks cover (ADR-0053).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct EffectsObservationCoverage {
    /// Option Choices decided: `Answer::Option` Actions in the records.
    option_choices_decided: usize,
    /// Card Choices decided: `Answer::Card` Actions in the records.
    card_choices_decided: usize,
}

fn effects_coverage(
    _: &DeclarativeRuleset,
    game: &SelfPlayGame,
    used: &mut EffectsObservationCoverage,
) {
    for action in game.record.actions() {
        if let Action::Answer { answer, .. } = action {
            match answer {
                Answer::Option(_) => used.option_choices_decided += 1,
                Answer::Card(_) => used.card_choices_decided += 1,
            }
        }
    }
}

#[test]
fn effects_self_play_keeps_every_observation_invariant_over_seeds_0_to_100() {
    let ruleset = effects();
    let decks = effects_decks(&ruleset);
    let (failures, used): (_, EffectsObservationCoverage) =
        play_observed_subset(&ruleset, &decks, EFFECTS_OBSERVED_SEEDS, effects_coverage);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_each_at_least_one(
        "Effects",
        EFFECTS_OBSERVED_SEEDS,
        &[
            ("option_choices_decided", used.option_choices_decided),
            ("card_choices_decided", used.card_choices_decided),
        ],
    );
    assert_eq!(
        used,
        EffectsObservationCoverage {
            option_choices_decided: 70,
            card_choices_decided: 123,
        },
        "the observation-coverage counts over the Effects Seeds 0..100 are not the ones of ADR-0053's table"
    );
}

// ---- Response

/// What the Response Games of the subset pushed and resolved on the public Stack (ADR-0053).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ResponseObservationCoverage {
    /// `ItemPushed` Events: a Stack Item every Viewer observes.
    stack_items_pushed: usize,
    /// `ItemFizzled` Events: an item popped without its effects.
    fizzles: usize,
}

fn response_coverage(
    ruleset: &DeclarativeRuleset,
    game: &SelfPlayGame,
    used: &mut ResponseObservationCoverage,
) {
    walk(ruleset, game, |_, _, events, _| {
        for event in events {
            match event {
                Event::ItemPushed { .. } => used.stack_items_pushed += 1,
                Event::ItemFizzled { .. } => used.fizzles += 1,
                _ => {}
            }
        }
    });
}

#[test]
fn response_self_play_keeps_every_observation_invariant_over_seeds_0_to_100() {
    let ruleset = response();
    let decks = response_decks(&ruleset);
    let (failures, used): (_, ResponseObservationCoverage) =
        play_observed_subset(&ruleset, &decks, RESPONSE_OBSERVED_SEEDS, response_coverage);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_each_at_least_one(
        "Response",
        RESPONSE_OBSERVED_SEEDS,
        &[
            ("stack_items_pushed", used.stack_items_pushed),
            ("fizzles", used.fizzles),
        ],
    );
    assert_eq!(
        used,
        ResponseObservationCoverage {
            stack_items_pushed: 2144,
            fizzles: 16,
        },
        "the observation-coverage counts over the Response Seeds 0..100 are not the ones of ADR-0053's table"
    );
}

// ---- Duel

/// What the Duel Games of the subset hid and revealed (ADR-0048, ADR-0051, ADR-0053).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct DuelObservationCoverage {
    /// Observed GameStates, one per Viewer and per step, the Opening Position included, that hold
    /// at least one Concealed Card.
    concealed_cards_observed: usize,
    /// `ConcealedCardTurnedFaceUp` Observed Events: the opponent of a card's owner sees it turn up.
    concealed_cards_turned_face_up: usize,
    /// `Action::Activate` of a card that is face-down in the GameState it is activated in: a trap
    /// that the Activate turns face-up (ADR-0051).
    face_down_traps_activated: usize,
    /// The face-down cards among the Candidates of the Card Choices asked, counted at each
    /// `DecisionPending` of a Card Choice from the Answers that are Legal Actions then.
    face_down_card_choice_candidates: usize,
}

fn duel_coverage(
    ruleset: &DeclarativeRuleset,
    game: &SelfPlayGame,
    used: &mut DuelObservationCoverage,
) {
    walk_observed(ruleset, game, |_, events, concealed| {
        used.concealed_cards_observed += usize::from(concealed > 0);
        used.concealed_cards_turned_face_up += events
            .iter()
            .filter(|event| matches!(event, ObservedEvent::ConcealedCardTurnedFaceUp { .. }))
            .count();
    });
    let face_down = |state: &GameState, card| {
        state
            .card(card)
            .is_some_and(|instance| instance.face() == Face::Down)
    };
    walk(ruleset, game, |prior, action, events, next| {
        if let Action::Activate { card, .. } = action {
            used.face_down_traps_activated += usize::from(face_down(prior, *card));
        }
        let asks_a_card = events.iter().any(|event| {
            matches!(
                event,
                Event::DecisionPending {
                    kind: DecisionKind::Card,
                    ..
                }
            )
        });
        if asks_a_card {
            used.face_down_card_choice_candidates += ruleset
                .legal_actions(next)
                .iter()
                .filter(|candidate| {
                    matches!(
                        candidate,
                        Action::Answer { answer: Answer::Card(card), .. } if face_down(next, *card)
                    )
                })
                .count();
        }
    });
}

#[test]
fn duel_self_play_keeps_every_observation_invariant_over_seeds_0_to_100() {
    let ruleset = duel();
    let decks = duel_decks(&ruleset);
    let (failures, used): (_, DuelObservationCoverage) =
        play_observed_subset(&ruleset, &decks, DUEL_OBSERVED_SEEDS, duel_coverage);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_each_at_least_one(
        "Duel",
        DUEL_OBSERVED_SEEDS,
        &[
            ("concealed_cards_observed", used.concealed_cards_observed),
            (
                "concealed_cards_turned_face_up",
                used.concealed_cards_turned_face_up,
            ),
            ("face_down_traps_activated", used.face_down_traps_activated),
            (
                "face_down_card_choice_candidates",
                used.face_down_card_choice_candidates,
            ),
        ],
    );
    assert_eq!(
        used,
        DuelObservationCoverage {
            concealed_cards_observed: 25336,
            concealed_cards_turned_face_up: 1589,
            face_down_traps_activated: 473,
            face_down_card_choice_candidates: 189,
        },
        "the observation-coverage counts over the Duel Seeds 0..100 are not the ones of ADR-0053's table"
    );
}
