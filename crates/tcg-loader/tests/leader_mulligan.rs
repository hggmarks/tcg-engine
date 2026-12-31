//! Acceptance tests for ticket #197 [78] in the Leader Ruleset (`rulesets/leader-ruleset/`): the
//! mulligan. After the opening draw and before the Life cards are dealt, each Player may once
//! return their whole hand, shuffle and draw 5 again, the starting Player first.
//!
//! The tests load the real ruleset with the real catalog and the v12 sample decks, kept as fixtures
//! (ADR-0098): seat 0 plays deck A,
//! whose Leader has 4 life, and seat 1 deck B, whose Leader has 5.

#[path = "common/liveness.rs"]
mod liveness;
#[path = "common/opening.rs"]
mod opening;

use opening::keep_opening_hands;

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Answer, CardInstanceId, DecisionKind, DeclarativeRuleset, EffectPath, EffectSource,
    Event, GameState, PausedResolution,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Ruleset, Transition};
use tcg_engine::ruleset_definition::{MomentId, PhaseId, ZoneId};
use tcg_engine::turn::TurnNumber;
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const DECK_A: &str = include_str!("fixtures/leader-deck-a-v12.yaml");
const DECK_B: &str = include_str!("fixtures/leader-deck-b-v12.yaml");

/// The setup step of the mulligan, between the opening draw and the Life cards.
const STEP: &str = "  - redraw: { player: each, from: deck, to: hand }\n";

/// The index of that step in the ruleset's `setup`: after the shuffle and the draw.
const REDRAW_STEP: u32 = 2;

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn load(ruleset_yaml: &str) -> (DeclarativeRuleset, Vec<DeckList>) {
    let definition = load_ruleset_definition(ruleset_yaml).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<DeckList> = [DECK_A, DECK_B]
        .iter()
        .map(|yaml| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                .expect("the sample deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    (ruleset, decks)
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
        .zone(p(seat), &ZoneId::new(zone_id))
        .expect("the zone exists")
        .to_vec()
}

/// Asserts that the Game waits for the mulligan of `seat` before any Turn and any Life card.
fn assert_waits_for(ruleset: &DeclarativeRuleset, state: &GameState, seat: u32) {
    let pending = state.pending_decision().expect("a question");
    assert_eq!(pending.decider(), p(seat));
    assert_eq!(pending.kind(), DecisionKind::Redraw);
    assert_eq!(
        pending.paused(),
        &PausedResolution {
            source: EffectSource::Setup { player: p(seat) },
            at: EffectPath {
                branches: vec![],
                choice: REDRAW_STEP,
            },
            queue: vec![],
            unscanned: vec![],
            resolutions: 0,
            bound: vec![],
            outer: vec![],
            then: vec![],
        }
    );
    assert_eq!(state.deciding_player(), p(seat));
    assert_eq!(state.active_player(), p(0));
    assert_eq!(state.turn_number(), None);
    assert_eq!(state.phase(), None);
    assert_eq!(state.outcome(), None);
    for player in 0..2 {
        assert!(cards(state, player, "life_area").is_empty());
        assert_eq!(cards(state, player, "hand").len(), 5);
    }
    assert_eq!(
        ruleset.legal_actions(state),
        [redraw(seat, false), redraw(seat, true)]
    );
}

// ---- the mulligan

#[test]
fn game_creation_waits_for_each_players_redraw_decision_before_life_and_turn_1() {
    let (ruleset, decks) = load(RULESET);
    assert_eq!(ruleset.definition().meta().version().get(), 14);
    let creation = ruleset
        .create_game(&decks, Seed(1))
        .expect("the decks create a game");
    let opening = &creation.opening.state;
    assert_waits_for(&ruleset, opening, 0);
    let trace = creation.opening.trace.events();
    assert!(matches!(
        trace.last(),
        Some(Event::DecisionPending {
            decider: PlayerId(0),
            kind: DecisionKind::Redraw,
            ..
        })
    ));
    assert!(!trace
        .iter()
        .any(|event| matches!(event, Event::TurnBegan { .. } | Event::PhaseBegan { .. })));

    // Player 0 takes a mulligan: 5 cards again, the deck as large as before.
    let first = take(&ruleset, opening, &redraw(0, true));
    assert_waits_for(&ruleset, &first.state, 1);
    assert_ne!(cards(&first.state, 0, "hand"), cards(opening, 0, "hand"));
    assert_eq!(
        cards(&first.state, 0, "deck").len(),
        cards(opening, 0, "deck").len()
    );
    assert_ne!(first.state.random_state(), opening.random_state());

    // Player 1 keeps: the Life cards are dealt from the top of each deck and Turn 1 begins.
    let second = take(&ruleset, &first.state, &redraw(1, false));
    let state = &second.state;
    assert!(state.pending_decision().is_none());
    assert_eq!(state.turn_number(), Some(TurnNumber::FIRST));
    assert_eq!(state.phase(), Some(&PhaseId::new("main")));
    assert_eq!(state.active_player(), p(0));
    assert_eq!(state.outcome(), None);
    for (seat, life) in [(0, 4), (1, 5)] {
        let dealt: Vec<CardInstanceId> = cards(&first.state, seat, "deck")
            .into_iter()
            .rev()
            .take(life)
            .collect();
        assert_eq!(cards(state, seat, "life_area"), dealt, "seat {seat}");
    }
    assert_eq!(cards(state, 1, "hand"), cards(&first.state, 1, "hand"));
    assert!(matches!(
        second.trace.events().first(),
        Some(Event::DecisionAnswered {
            player: PlayerId(1),
            answer: Answer::Redraw(false),
        })
    ));
    // The Main Phase begins and reaches its Moment, at which nothing of this Game reacts.
    assert_eq!(
        second.trace.events().last_chunk(),
        Some(&[
            Event::PhaseBegan {
                phase: PhaseId::new("main")
            },
            Event::MomentReached {
                player: PlayerId(0),
                moment: MomentId::new("main_start"),
            },
        ])
    );
}

#[test]
fn keeping_both_hands_gives_the_position_of_the_ruleset_without_the_redraw() {
    let (ruleset, decks) = load(RULESET);
    assert_eq!(RULESET.matches(STEP).count(), 1, "the step is one line");
    let (without, without_decks) = load(&RULESET.replace(STEP, ""));
    for seed in 0..5 {
        let creation = ruleset
            .create_game(&decks, Seed(seed))
            .expect("the decks create a game");
        let (kept, events) = keep_opening_hands(&ruleset, &creation.opening);
        let plain = without
            .create_game(&without_decks, Seed(seed))
            .expect("the decks create a game");
        // The zones, the cards, the Random State and all the rest.
        assert_eq!(kept, plain.opening.state, "seed {seed}");
        let facts: Vec<&Event> = events
            .iter()
            .filter(|event| {
                !matches!(
                    event,
                    Event::DecisionPending { .. } | Event::DecisionAnswered { .. }
                )
            })
            .collect();
        assert_eq!(
            facts,
            plain.opening.trace.events().iter().collect::<Vec<_>>(),
            "seed {seed}"
        );
    }
}
