//! Acceptance test for ticket #126 (ADR-0056): over a subset of self-played Duel Games (Seeds 0 to
//! 19, both Viewers, every step), no object key of the JSON of an Observed Step names a Card
//! Instance Id, and every document reads back as an equal value. The subset must contain Concealed
//! Cards, or it would not exercise what the Wire Format hides. The Observed Steps are the engine's
//! (`DeclarativeRuleset::observed_step`), the ones the leak check compares.

#[path = "../../../tcg-wire/tests/common/observed_vocabulary.rs"]
mod vocabulary;

use tcg_engine::declarative::{DeclarativeRuleset, ObservedStep, Viewer};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Observations, Ruleset};
use tcg_selfplay::{self_play, self_play_observed, Checks, SelfPlayGame};
use tcg_wire::{read_observed_step, write_observed_step};

use crate::common::{duel, duel_decks, MAX_STEPS};

/// The Seeds of the subset: `0..OBSERVED_STEP_SEEDS`.
const OBSERVED_STEP_SEEDS: u64 = 20;

#[test]
fn no_card_instance_id_appears_in_a_self_play_observed_steps_json() {
    let ruleset = duel();
    let decks = duel_decks(&ruleset);
    let mut documents = 0usize;
    let mut concealed_cards = 0usize;
    for seed in 0..OBSERVED_STEP_SEEDS {
        let game = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::Off).expect("played");
        for seat in 0..2 {
            let viewer = Viewer::Player(PlayerId(seat));
            let mut observer = ruleset
                .observer(viewer, &game.creation.empty, &[])
                .expect("the Observer");
            let mut state = game.creation.opening.state.clone();
            let events = ruleset
                .follow_events(
                    &mut observer,
                    &game.creation.empty,
                    game.creation.opening.trace.events(),
                )
                .expect("the creation trace is followed");
            let observed = ruleset
                .observe(&observer, &state)
                .expect("the Opening Position is observed");
            let mut steps: Vec<ObservedStep> = vec![ruleset
                .observed_step(&observer, &state, events, None, observed)
                .expect("the Opening Position's Observed Step")];
            for action in game.record.actions() {
                let transition = ruleset
                    .transition(&state, action)
                    .expect("a recorded Action is accepted");
                let followed = ruleset
                    .follow_transition(&mut observer, &state, action, &transition)
                    .expect("the transition is followed");
                steps.push(
                    ruleset
                        .observed_step(
                            &observer,
                            &transition.state,
                            followed.events,
                            Some(followed.action),
                            followed.state,
                        )
                        .expect("the transition's Observed Step"),
                );
                state = transition.state;
            }
            assert_eq!(steps.len(), game.record.actions().len() + 1);
            for (index, step) in steps.iter().enumerate() {
                let what = format!("Seed {seed}, player {seat}, step {index}");
                let text = write_observed_step(step);
                vocabulary::assert_in_vocabulary(&text, &what);
                assert_eq!(read_observed_step(&text).as_ref(), Ok(step), "{what}");
                assert_eq!(write_observed_step(step), text, "{what}: deterministic");
                documents += 1;
                concealed_cards += step.state.concealed_cards().len();
            }
        }
    }
    assert!(documents > 0);
    assert!(
        concealed_cards >= 1,
        "the Duel subset holds at least one Concealed Card in an Observed Step ({documents} documents)"
    );
}

/// The Observed Steps of `game` as `self_play_observed` hands them over, rebuilt by an Observer
/// walk: for each step, the Opening Position and then each accepted Action, each Viewer in seat
/// order.
fn observed_steps_by_walking(
    ruleset: &DeclarativeRuleset,
    game: &SelfPlayGame,
) -> Vec<ObservedStep> {
    let viewers = [Viewer::Player(PlayerId(0)), Viewer::Player(PlayerId(1))];
    let mut observers: Vec<_> = viewers
        .iter()
        .map(|viewer| {
            ruleset
                .observer(*viewer, &game.creation.empty, &[])
                .expect("the Observer")
        })
        .collect();
    let mut state = game.creation.opening.state.clone();
    let mut steps = Vec::new();
    for observer in &mut observers {
        let events = ruleset
            .follow_events(
                observer,
                &game.creation.empty,
                game.creation.opening.trace.events(),
            )
            .expect("the creation trace is followed");
        let observed = ruleset
            .observe(observer, &state)
            .expect("the Opening Position is observed");
        steps.push(
            ruleset
                .observed_step(observer, &state, events, None, observed)
                .expect("the Opening Position's Observed Step"),
        );
    }
    for action in game.record.actions() {
        let transition = ruleset
            .transition(&state, action)
            .expect("a recorded Action is accepted");
        for observer in &mut observers {
            let followed = ruleset
                .follow_transition(observer, &state, action, &transition)
                .expect("the transition is followed");
            steps.push(
                ruleset
                    .observed_step(
                        observer,
                        &transition.state,
                        followed.events,
                        Some(followed.action),
                        followed.state,
                    )
                    .expect("the transition's Observed Step"),
            );
        }
        state = transition.state;
    }
    steps
}

#[test]
fn self_play_observed_hands_every_observed_step_and_changes_nothing() {
    let ruleset = duel();
    let decks = duel_decks(&ruleset);
    for seed in [0, 1, 7] {
        let mut handed: Vec<ObservedStep> = Vec::new();
        let observed = self_play_observed(&ruleset, &decks, Seed(seed), MAX_STEPS, &mut |step| {
            handed.push(step.clone());
        })
        .expect("played");

        // It plays the Game `self_play` plays with every check on, and nothing else.
        let plain = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::On).expect("played");
        assert!(observed == plain, "seed {seed}: the Game");

        // It hands over the Observed Steps an Observer walk builds, in order: per step, each
        // Viewer in seat order, the Opening Position first.
        let walked = observed_steps_by_walking(&ruleset, &observed);
        assert_eq!(
            handed.len(),
            2 * (observed.record.actions().len() + 1),
            "seed {seed}: two Viewers, the Opening Position and each accepted Action"
        );
        assert!(handed == walked, "seed {seed}: the Observed Steps");
    }
}
