//! The three observation Invariants over a fixed Seed subset of each ruleset (ticket #123,
//! ADR-0053): the 1,000-Seed tests run `Checks::EngineOnly`, and these five tests play Seeds
//! `0..N` of the Small, Effects, Response, Duel and (ticket [63], ADR-0069) Leader Rulesets under
//! `Checks::On`: the twelve
//! Invariants, the observation replay included, which grows with the square of a Game's length
//! (ADR-0031).
//!
//! Each test also counts what its subset reached that the observation checks exist for (the
//! observation-coverage counts) and asserts the counts exactly, each field named when it is 0. A
//! count is taken by walking each Game once, linearly (ADR-0053): from `creation.opening.state`,
//! `transition` each recorded Action and observe per Viewer as needed. It never replays a prefix
//! for each step, so it does not grow with the square of a Game's length.
//!
//! Every Observed Step each Viewer is handed and every Observed Legal Action in it is also written
//! and read back as an equal value over the Wire Format (ticket #127, ADR-0057; one write and one
//! read, ticket #140, ADR-0058): the same Observed Steps the hidden cards check built, handed over
//! by `self_play_observed`, so no Game is played twice for it.
//!
//! The Response, Duel and Leader subsets are played in `PARTS` Seed Ranges (ticket #188,
//! ADR-0080), one test each, so that they run side by side: the test over Seeds `0..100` joins them
//! and asserts the same counts as before.
//!
//! Everything runs on the real rulesets, catalogs and sample decks.

use std::ops::{AddAssign, Range};

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Answer, DecisionKind, DeclarativeRuleset, Event, GameState, ObservedEvent,
    ObservedStep, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset};
use tcg_engine::ruleset_definition::Face;
use tcg_selfplay::{self_play_observed, SelfPlayGame};
use tcg_wire::{
    read_observed_action, read_observed_step, write_observed_action, write_observed_step,
};

use crate::common::{
    decks, duel, duel_decks, effects, effects_decks, leader, leader_decks, response,
    response_decks, small, MAX_STEPS,
};
use crate::seed_range::{assert_ranges_cover_once, every_range, SeedRangeCache};

/// The Seeds of the Small subset: `0..SMALL_OBSERVED_SEEDS`. See ADR-0053 for why this many.
const SMALL_OBSERVED_SEEDS: u64 = 100;
/// The Seeds of the Effects subset: at least the Small's (ADR-0053).
const EFFECTS_OBSERVED_SEEDS: u64 = 100;
/// The Seeds of the Response subset: ADR-0053.
const RESPONSE_OBSERVED_SEEDS: u64 = 100;
/// The Seeds of the Duel subset: at least the Response's, since the Duel holds the most hidden
/// constructs (ADR-0053).
const DUEL_OBSERVED_SEEDS: u64 = 100;

/// The Seeds of the Leader subset: the Leader Ruleset hides one construct, the Life area (ADR-0069).
const LEADER_OBSERVED_SEEDS: u64 = 100;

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
        && DUEL_OBSERVED_SEEDS >= 100
        && LEADER_OBSERVED_SEEDS >= 100,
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

/// What the Wire Format round trips of a subset covered (ticket #127).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct WireRoundTrips {
    /// The Observed Steps written and read back: one per Viewer, per step of each Game.
    steps: usize,
    /// The Observed Legal Actions written and read back, in the Observed Steps.
    actions: usize,
    /// What `steps` must be: for each Game that ended, one Observed Step per Viewer (two) for the
    /// Opening Position and for each accepted Action.
    expected_steps: usize,
}

impl AddAssign for WireRoundTrips {
    fn add_assign(&mut self, other: Self) {
        self.steps += other.steps;
        self.actions += other.actions;
        self.expected_steps += other.expected_steps;
    }
}

/// The line of the first thing wrong with the round trip of an Observed Step, or `None`: it is
/// written and read back as an equal value (one write, one read, a value comparison). The bytes
/// are pinned on the golden Observed Steps (ADR-0056), not on every step of a Game (ADR-0058).
fn observed_step_round_trip_failure(step: &ObservedStep) -> Option<String> {
    match read_observed_step(&write_observed_step(step)) {
        Err(error) => Some(format!(
            "an Observed Step of {:?} does not read back: {error}",
            step.viewer
        )),
        Ok(read) => (read != *step).then(|| {
            format!(
                "an Observed Step of {:?} reads back as another value",
                step.viewer
            )
        }),
    }
}

/// The same for each Observed Legal Action of the step, with the number of them.
fn observed_actions_round_trip_failures(step: &ObservedStep) -> (usize, Vec<String>) {
    let mut failures = Vec::new();
    for (index, action) in step.legal_actions.iter().enumerate() {
        let failure = match read_observed_action(&write_observed_action(action)) {
            Err(error) => Some(format!("does not read back: {error}")),
            Ok(read) => (read != *action).then(|| "reads back as another value".to_owned()),
        };
        failures.extend(failure.map(|failure| {
            format!(
                "an Observed Legal Action {index} of {:?} {failure}",
                step.viewer
            )
        }));
    }
    (step.legal_actions.len(), failures)
}

/// Plays `seeds` under `Checks::On` and sums `count` over the Games. Each Observed Step
/// the Game hands over, and each Observed Legal Action in it, is written and read back over the
/// Wire Format. A Game that fails a check is a failure line, never a panic, so the test reports
/// every Seed; so is a round trip that fails.
fn play_observed_subset<U: Default>(
    ruleset: &DeclarativeRuleset,
    decks: &[DeckList],
    seeds: Range<u64>,
    mut count: impl FnMut(&DeclarativeRuleset, &SelfPlayGame, &mut U),
) -> (Vec<String>, U, WireRoundTrips) {
    let mut failures = Vec::new();
    let mut used = U::default();
    let mut wire = WireRoundTrips::default();
    for seed in seeds {
        let mut each_step = |step: &ObservedStep| {
            wire.steps += 1;
            failures.extend(
                observed_step_round_trip_failure(step)
                    .map(|failure| format!("seed {seed}: {failure}")),
            );
            let (actions, action_failures) = observed_actions_round_trip_failures(step);
            wire.actions += actions;
            failures.extend(
                action_failures
                    .into_iter()
                    .map(|failure| format!("seed {seed}: {failure}")),
            );
        };
        match self_play_observed(ruleset, decks, Seed(seed), MAX_STEPS, &mut each_step) {
            Ok(game) => {
                wire.expected_steps += 2 * (game.record.actions().len() + 1);
                count(ruleset, &game, &mut used);
            }
            Err(failure) => failures.push(failure.to_string()),
        }
    }
    (failures, used, wire)
}

/// What one Seed Range of a subset gave: its failures, its coverage counts and its round trips.
type SubsetRange<U> = (Vec<String>, U, WireRoundTrips);

/// Asserts that no Game of one Seed Range of a subset failed a check or a round trip, and that every
/// step went over the wire. The coverage counts are of the whole subset, so the joining test asserts
/// them.
fn assert_subset_range_holds<U>(ruleset: &str, range: &SubsetRange<U>) {
    let (failures, _, wire) = range;
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_round_tripped_every_step(ruleset, *wire);
}

/// The `PARTS` Seed Ranges of a subset as one: the failures in Seed order, the counts summed.
fn joined<U: Default + Copy + AddAssign>(
    range: fn(usize) -> &'static SubsetRange<U>,
) -> SubsetRange<U> {
    let mut all = SubsetRange::<U>::default();
    for (failures, used, wire) in every_range(range) {
        all.0.extend(failures.iter().cloned());
        all.1 += *used;
        all.2 += *wire;
    }
    all
}

/// Asserts that every Viewer's every step went over the wire, and that there was something to say:
/// the Observed Legal Actions were not all empty lists.
fn assert_round_tripped_every_step(ruleset: &str, wire: WireRoundTrips) {
    assert_eq!(
        wire.steps, wire.expected_steps,
        "the {ruleset} Observed Steps handed over are two for the Opening Position and for each accepted Action of each Game"
    );
    assert!(
        wire.actions > 0,
        "no Observed Legal Action of the {ruleset} subset went over the wire"
    );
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
    let (failures, used, wire): (_, SmallObservationCoverage, _) =
        play_observed_subset(&ruleset, &decks, 0..SMALL_OBSERVED_SEEDS, small_coverage);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_round_tripped_every_step("Small", wire);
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
                Answer::Redraw(_) => panic!("the Effects Ruleset asks no redraw"),
            }
        }
    }
}

#[test]
fn effects_self_play_keeps_every_observation_invariant_over_seeds_0_to_100() {
    let ruleset = effects();
    let decks = effects_decks(&ruleset);
    let (failures, used, wire): (_, EffectsObservationCoverage, _) = play_observed_subset(
        &ruleset,
        &decks,
        0..EFFECTS_OBSERVED_SEEDS,
        effects_coverage,
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_round_tripped_every_step("Effects", wire);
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

impl AddAssign for ResponseObservationCoverage {
    fn add_assign(&mut self, other: Self) {
        self.stack_items_pushed += other.stack_items_pushed;
        self.fizzles += other.fizzles;
    }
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

static RESPONSE_RANGES: SeedRangeCache<SubsetRange<ResponseObservationCoverage>> =
    SeedRangeCache::new(RESPONSE_OBSERVED_SEEDS);

fn response_range(part: usize) -> &'static SubsetRange<ResponseObservationCoverage> {
    RESPONSE_RANGES.get(part, |seeds| {
        let ruleset = response();
        let decks = response_decks(&ruleset);
        play_observed_subset(&ruleset, &decks, seeds, response_coverage)
    })
}

#[test]
fn response_self_play_keeps_every_observation_invariant_over_seeds_0_to_25() {
    assert_subset_range_holds("Response", response_range(0));
}

#[test]
fn response_self_play_keeps_every_observation_invariant_over_seeds_25_to_50() {
    assert_subset_range_holds("Response", response_range(1));
}

#[test]
fn response_self_play_keeps_every_observation_invariant_over_seeds_50_to_75() {
    assert_subset_range_holds("Response", response_range(2));
}

#[test]
fn response_self_play_keeps_every_observation_invariant_over_seeds_75_to_100() {
    assert_subset_range_holds("Response", response_range(3));
}

#[test]
fn response_self_play_keeps_every_observation_invariant_over_seeds_0_to_100() {
    assert_ranges_cover_once(RESPONSE_OBSERVED_SEEDS);
    let (failures, used, wire) = joined(response_range);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_round_tripped_every_step("Response", wire);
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

impl AddAssign for DuelObservationCoverage {
    fn add_assign(&mut self, other: Self) {
        self.concealed_cards_observed += other.concealed_cards_observed;
        self.concealed_cards_turned_face_up += other.concealed_cards_turned_face_up;
        self.face_down_traps_activated += other.face_down_traps_activated;
        self.face_down_card_choice_candidates += other.face_down_card_choice_candidates;
    }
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

static DUEL_RANGES: SeedRangeCache<SubsetRange<DuelObservationCoverage>> =
    SeedRangeCache::new(DUEL_OBSERVED_SEEDS);

fn duel_range(part: usize) -> &'static SubsetRange<DuelObservationCoverage> {
    DUEL_RANGES.get(part, |seeds| {
        let ruleset = duel();
        let decks = duel_decks(&ruleset);
        play_observed_subset(&ruleset, &decks, seeds, duel_coverage)
    })
}

#[test]
fn duel_self_play_keeps_every_observation_invariant_over_seeds_0_to_25() {
    assert_subset_range_holds("Duel", duel_range(0));
}

#[test]
fn duel_self_play_keeps_every_observation_invariant_over_seeds_25_to_50() {
    assert_subset_range_holds("Duel", duel_range(1));
}

#[test]
fn duel_self_play_keeps_every_observation_invariant_over_seeds_50_to_75() {
    assert_subset_range_holds("Duel", duel_range(2));
}

#[test]
fn duel_self_play_keeps_every_observation_invariant_over_seeds_75_to_100() {
    assert_subset_range_holds("Duel", duel_range(3));
}

#[test]
fn duel_self_play_keeps_every_observation_invariant_over_seeds_0_to_100() {
    assert_ranges_cover_once(DUEL_OBSERVED_SEEDS);
    let (failures, used, wire) = joined(duel_range);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_round_tripped_every_step("Duel", wire);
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

// ---- Leader

/// What the Leader Games of the subset hid and revealed (ADR-0069): the Life area is hidden for both
/// Players, so a card that moves into it or out of it is an unseen move to a Viewer that does not
/// own the hand, and comes into sight when it enters its owner's hand, or the trash, where [Banish]
/// sends it and both Players see it (ADR-0085).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct LeaderObservationCoverage {
    /// `UnseenCardMoved` Observed Events into the Life area, over both Viewers: the Life cards dealt
    /// at setup, which no Viewer sees.
    life_cards_dealt_unseen: usize,
    /// `UnseenCardMoved` Observed Events from the Life area to the Damage Area: the Viewer is not
    /// the owner of the card a hit set aside, and the owner's question is pending, so the
    /// Observation Invariants, the leak check among them, judged a pending question.
    life_cards_asked_about_unseen: usize,
    /// `UnseenCardMoved` Observed Events from the Damage Area to a hand: the Viewer is not the owner
    /// of the card that was taken.
    life_cards_moved_to_a_hand_unseen: usize,
    /// `CardMovedIntoSight` Observed Events from the Life area to the Damage Area: the owner sees
    /// the card it is asked about.
    life_cards_moved_into_sight: usize,
    /// `CardMovedIntoSight` Observed Events from the Damage Area to the Trigger Area: a used
    /// [Trigger] shows its card to the other Viewer.
    triggers_revealed: usize,
    /// `CardMovedIntoSight` Observed Events from the Life area to the trash, over both Viewers: each
    /// banished Life card counts twice.
    life_cards_banished_into_sight: usize,
    /// `LastingEffectBegan` Observed Events, over both Viewers: the effects a Viewer saw begin, on a
    /// card it sees (ADR-0086).
    lasting_effects_seen_beginning: usize,
    /// `LastingEffectEnded` Observed Events, over both Viewers.
    lasting_effects_seen_ending: usize,
    /// `CardMovedIntoSight` Observed Events from a hand to the Character area, by card of
    /// [`REVEALED_CARDS`]: the other Viewer learns the card only when it is played (ticket [82]).
    type_and_colour_cards_revealed: [usize; 7],
}

/// The seven Characters of ticket [82], in the order of `type_and_colour_cards_revealed`.
const REVEALED_CARDS: [&str; 7] = [
    "ferry_captain",
    "cinder_censor",
    "kennel_warden",
    "mirror_duelist",
    "prism_binder",
    "margin_clerk",
    "guild_steward",
];

impl AddAssign for LeaderObservationCoverage {
    fn add_assign(&mut self, other: Self) {
        self.life_cards_dealt_unseen += other.life_cards_dealt_unseen;
        self.life_cards_asked_about_unseen += other.life_cards_asked_about_unseen;
        self.life_cards_moved_to_a_hand_unseen += other.life_cards_moved_to_a_hand_unseen;
        self.life_cards_moved_into_sight += other.life_cards_moved_into_sight;
        self.triggers_revealed += other.triggers_revealed;
        self.life_cards_banished_into_sight += other.life_cards_banished_into_sight;
        self.lasting_effects_seen_beginning += other.lasting_effects_seen_beginning;
        self.lasting_effects_seen_ending += other.lasting_effects_seen_ending;
        for (count, more) in self
            .type_and_colour_cards_revealed
            .iter_mut()
            .zip(other.type_and_colour_cards_revealed)
        {
            *count += more;
        }
    }
}

fn leader_coverage(
    ruleset: &DeclarativeRuleset,
    game: &SelfPlayGame,
    used: &mut LeaderObservationCoverage,
) {
    let life = tcg_engine::ruleset_definition::ZoneId::new("life_area");
    let hand = tcg_engine::ruleset_definition::ZoneId::new("hand");
    let trash = tcg_engine::ruleset_definition::ZoneId::new("trash");
    let damage = tcg_engine::ruleset_definition::ZoneId::new("damage_area");
    let trigger = tcg_engine::ruleset_definition::ZoneId::new("trigger_area");
    walk_observed(ruleset, game, |_, events, _| {
        for event in events {
            if let ObservedEvent::CardMovedIntoSight { to, definition, .. } = event {
                if to.as_str() == "character_area" {
                    for (count, id) in used
                        .type_and_colour_cards_revealed
                        .iter_mut()
                        .zip(REVEALED_CARDS)
                    {
                        *count += usize::from(definition.as_str() == id);
                    }
                }
            }
            match event {
                ObservedEvent::UnseenCardMoved { to, .. } if to == &life => {
                    used.life_cards_dealt_unseen += 1;
                }
                ObservedEvent::UnseenCardMoved { from, to, .. } if from == &life => {
                    assert_eq!(
                        to, &damage,
                        "a Life card moves unseen only into a Damage Area"
                    );
                    used.life_cards_asked_about_unseen += 1;
                }
                ObservedEvent::UnseenCardMoved { from, to, .. } if from == &damage => {
                    assert_eq!(to, &hand, "a damaged card moves unseen only into a hand");
                    used.life_cards_moved_to_a_hand_unseen += 1;
                }
                ObservedEvent::CardMovedIntoSight { from, to, .. }
                    if from == &life && to == &damage =>
                {
                    used.life_cards_moved_into_sight += 1;
                }
                ObservedEvent::CardMovedIntoSight { from, to, .. } if from == &life => {
                    assert_eq!(
                        to, &trash,
                        "a Life card comes into sight in a Damage Area or the trash"
                    );
                    used.life_cards_banished_into_sight += 1;
                }
                ObservedEvent::CardMovedIntoSight { from, to, .. }
                    if from == &damage && to == &trigger =>
                {
                    used.triggers_revealed += 1;
                }
                ObservedEvent::LastingEffectBegan { .. } => {
                    used.lasting_effects_seen_beginning += 1;
                }
                ObservedEvent::LastingEffectEnded { .. } => {
                    used.lasting_effects_seen_ending += 1;
                }
                _ => {}
            }
        }
    });
}

static LEADER_RANGES: SeedRangeCache<SubsetRange<LeaderObservationCoverage>> =
    SeedRangeCache::new(LEADER_OBSERVED_SEEDS);

fn leader_range(part: usize) -> &'static SubsetRange<LeaderObservationCoverage> {
    LEADER_RANGES.get(part, |seeds| {
        let ruleset = leader();
        let decks = leader_decks(&ruleset);
        play_observed_subset(&ruleset, &decks, seeds, leader_coverage)
    })
}

#[test]
fn leader_self_play_keeps_every_observation_invariant_over_seeds_0_to_25() {
    assert_subset_range_holds("Leader", leader_range(0));
}

#[test]
fn leader_self_play_keeps_every_observation_invariant_over_seeds_25_to_50() {
    assert_subset_range_holds("Leader", leader_range(1));
}

#[test]
fn leader_self_play_keeps_every_observation_invariant_over_seeds_50_to_75() {
    assert_subset_range_holds("Leader", leader_range(2));
}

#[test]
fn leader_self_play_keeps_every_observation_invariant_over_seeds_75_to_100() {
    assert_subset_range_holds("Leader", leader_range(3));
}

#[test]
fn leader_self_play_keeps_every_observation_invariant_over_seeds_0_to_100() {
    assert_ranges_cover_once(LEADER_OBSERVED_SEEDS);
    let (failures, used, wire) = joined(leader_range);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_round_tripped_every_step("Leader", wire);
    assert_each_at_least_one(
        "Leader",
        LEADER_OBSERVED_SEEDS,
        &[
            ("life_cards_dealt_unseen", used.life_cards_dealt_unseen),
            (
                "life_cards_asked_about_unseen",
                used.life_cards_asked_about_unseen,
            ),
            (
                "life_cards_moved_to_a_hand_unseen",
                used.life_cards_moved_to_a_hand_unseen,
            ),
            (
                "life_cards_moved_into_sight",
                used.life_cards_moved_into_sight,
            ),
            (
                "life_cards_banished_into_sight",
                used.life_cards_banished_into_sight,
            ),
            ("triggers_revealed", used.triggers_revealed),
            (
                "lasting_effects_seen_beginning",
                used.lasting_effects_seen_beginning,
            ),
            (
                "lasting_effects_seen_ending",
                used.lasting_effects_seen_ending,
            ),
        ],
    );
    for (id, count) in REVEALED_CARDS
        .into_iter()
        .zip(used.type_and_colour_cards_revealed)
    {
        assert!(count >= 1, "no Viewer saw a `{id}` come into play");
    }
    // Each of the 100 Games deals 4 + 5 Life cards, and each of the two Viewers sees every one of
    // them as an unseen move: 100 * 9 * 2.
    assert_eq!(
        used.life_cards_dealt_unseen,
        usize::try_from(LEADER_OBSERVED_SEEDS).expect("a small count") * 9 * 2
    );
    assert_eq!(
        used,
        LeaderObservationCoverage {
            life_cards_dealt_unseen: 1800,
            life_cards_asked_about_unseen: 715,
            life_cards_moved_to_a_hand_unseen: 672,
            life_cards_moved_into_sight: 715,
            triggers_revealed: 43,
            life_cards_banished_into_sight: 58,
            lasting_effects_seen_beginning: 5224,
            lasting_effects_seen_ending: 4944,
            // Re-taken with the other counts once the seven cards exist.
            type_and_colour_cards_revealed: [0; 7],
        },
        "the observation-coverage counts over the Leader Seeds 0..100 are not the ones of ADR-0100's table"
    );
}
