//! Seeded self-play (ADR-0020): the Uniform Random Policy, the Step Cap and failure records.

use std::num::NonZeroU64;

use tcg_engine::declarative::{DeclarativeRuleset, GameRecord, Rejection, ReplayError};
use tcg_engine::policy::POLICY_STREAM;
use tcg_engine::random::{RandomState, Seed};
use tcg_engine::ruleset::{LegalActions, Ruleset};
use tcg_selfplay::{
    self_play, verify_record, Checks, FailureKind, SelfPlayFailure, TriggerCapRejections,
    FAILURE_RECORD_HEADING,
};
use tcg_wire::{read_game_record, write_game_record};

use crate::common::{
    assert_same_game_but_for_cap_rejections, decks, digest_line, edit, p, pass, pin_difference,
    record_round_trip_failure, ruleset_from, small, small_version_2, MAX_STEPS, SMALL_CATALOG,
    SMALL_RULESET,
};

/// The Seeds of the self-play pin: `0..PINNED_SEEDS`.
const PINNED_SEEDS: u64 = 1000;

/// The committed pin of the Game Records and Event Traces of the Seeds `0..PINNED_SEEDS`, one
/// `seed actions digest` line per Seed.
const DIGESTS: &str = include_str!("golden/self-play-seeds-0-1000.digest");

const DIGESTS_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/selfplay/golden/self-play-seeds-0-1000.digest"
);

#[test]
fn self_play_ends_every_game_over_1000_seeds_with_every_engine_invariant_holding() {
    let ruleset = small();
    let decks = decks(&ruleset);
    let mut failures = Vec::new();
    let mut longest = 0;
    let mut digests = Vec::new();
    let mut round_trips = 0;
    for seed in 0..PINNED_SEEDS {
        match self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::EngineOnly) {
            Ok(game) => {
                round_trips += 1;
                failures.extend(record_round_trip_failure(&ruleset, &game.record));
                if game.state.outcome().is_none() {
                    failures.push(format!("seed {seed}: the Game has no Terminal Outcome"));
                }
                longest = longest.max(game.record.actions().len());
                digests.push(digest_line(seed, &game));
            }
            Err(failure) => failures.push(failure.to_string()),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // Every Game Record of the 1,000 Seeds was written and read back as an equal value and the
    // same bytes.
    assert_eq!(
        round_trips,
        usize::try_from(PINNED_SEEDS).expect("a small count"),
        "the Game Records round-tripped over the Wire Format"
    );
    assert!(
        longest * 2 < MAX_STEPS,
        "the Step Cap of {MAX_STEPS} has no headroom over the longest Game ({longest} Actions)"
    );

    // The same Games, one pass: their Game Records and Event Traces are the pinned ones.
    if let Some(difference) = pin_difference(DIGESTS, &digests) {
        panic!(
            "{difference}\nIf the change is deliberate, run: cargo test -p tcg-selfplay --test selfplay -- --ignored regenerate_self_play_digests"
        );
    }
}

/// Rewrites the pin of the 1,000 Games. Run it by name when a rule or an Event's shape changes on
/// purpose, and read the diff before committing it.
#[test]
#[ignore = "deliberate update: rewrites the self-play pin"]
fn regenerate_self_play_digests() {
    let ruleset = small();
    let decks = decks(&ruleset);
    let mut text = String::new();
    for seed in 0..PINNED_SEEDS {
        let game = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::On)
            .expect("the Game is played");
        text.push_str(&digest_line(seed, &game));
    }
    std::fs::write(DIGESTS_PATH, text).expect("the self-play pin is written");
}

#[test]
fn self_play_picks_the_legal_action_the_seeded_policy_draws() {
    let ruleset = small();
    let decks = decks(&ruleset);
    for seed in 0..5 {
        let game = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::On)
            .expect("the Game is played");

        // The policy has its own generator, derived from the Seed with the documented constant.
        let mut policy = RandomState::from_seed(Seed(seed ^ POLICY_STREAM));
        let mut state = game.creation.opening.state.clone();
        for (index, action) in game.record.actions().iter().enumerate() {
            let legal = ruleset.legal_actions(&state);
            let bound = NonZeroU64::new(u64::try_from(legal.len()).expect("a small listing"))
                .expect("an unfinished Game has a Legal Action");
            let drawn = usize::try_from(policy.next_below(bound)).expect("a small index");
            assert_eq!(
                action, &legal[drawn],
                "seed {seed}, Action index {index}: not the Action the policy draws"
            );
            state = ruleset
                .transition(&state, action)
                .expect("the Action is accepted")
                .state;
        }
        assert!(state.outcome().is_some());
    }
}

#[test]
fn self_play_with_the_same_seed_is_deterministic() {
    let ruleset = small();
    let decks = decks(&ruleset);
    let first = self_play(&ruleset, &decks, Seed(7), MAX_STEPS, Checks::On).expect("played");
    let second = self_play(&ruleset, &decks, Seed(7), MAX_STEPS, Checks::On).expect("played");
    assert!(first.record == second.record, "records");
    assert!(first.creation == second.creation, "creation");
    assert!(first.traces == second.traces, "Event Traces");
    assert!(first.state == second.state, "final GameState");

    // The invariant checks only read: switching them off changes nothing.
    let unchecked = self_play(&ruleset, &decks, Seed(7), MAX_STEPS, Checks::Off).expect("played");
    assert_same_game_but_for_cap_rejections(&first, &unchecked, "the same Game with checks off");
    assert_eq!(
        unchecked.trigger_cap_rejections,
        TriggerCapRejections::NotMeasured
    );

    let other = self_play(&ruleset, &decks, Seed(8), MAX_STEPS, Checks::On).expect("played");
    assert_ne!(first.record.actions(), other.record.actions());
}

/// A Game of seed 4 stopped by a Step Cap of 5.
fn capped() -> Box<SelfPlayFailure> {
    let ruleset = small();
    self_play(&ruleset, &decks(&ruleset), Seed(4), 5, Checks::On)
        .expect_err("5 Actions do not end a Game")
}

#[test]
fn reaching_the_step_cap_is_a_failure() {
    let failure = capped();
    assert_eq!(failure.kind, FailureKind::StepCapReached { max_steps: 5 });
    assert_eq!(failure.seed, Seed(4));
    assert_eq!(failure.action_index, Some(4));
    assert_eq!(failure.record.actions().len(), 5);
    assert_eq!(failure.record.seed(), Seed(4));
}

#[test]
fn a_game_that_ends_on_its_last_allowed_step_is_not_a_failure() {
    let ruleset = small();
    let decks = decks(&ruleset);
    let full = self_play(&ruleset, &decks, Seed(4), MAX_STEPS, Checks::On).expect("played");
    let n = full.record.actions().len();
    assert!(n > 2, "the Game of seed 4 is longer than 2 Actions");

    // The cap fails only a Game that has not ended after `max_steps` accepted Actions.
    let exact = self_play(&ruleset, &decks, Seed(4), n, Checks::On).expect("ends on the last step");
    assert!(exact == full, "a cap of n gives the full Game");

    let short =
        self_play(&ruleset, &decks, Seed(4), n - 1, Checks::On).expect_err("one step short");
    assert_eq!(short.kind, FailureKind::StepCapReached { max_steps: n - 1 });
    assert_eq!(short.action_index, Some(n - 2));
    assert_eq!(short.record.actions().len(), n - 1);

    let none = self_play(&ruleset, &decks, Seed(4), 0, Checks::On).expect_err("no step is allowed");
    assert_eq!(none.kind, FailureKind::StepCapReached { max_steps: 0 });
    assert_eq!(none.action_index, None);
    assert!(none.record.actions().is_empty());
}

/// The Small Ruleset with no Action that can be taken at the start: the Game is on and nothing can
/// be done.
fn impossible_ruleset() -> DeclarativeRuleset {
    // `play_creature` and `pass_turn` get `where: false`; `attack` has no attacker at the start. None
    // can be taken at the start: the Game is on and nothing can be done. (The Phase
    // cannot list no action: ADR-0027 asks one that ends the Turn.)
    let never = "card_type: creature, where: false }";
    let impossible_play = edit(
        SMALL_RULESET,
        "card_type: creature }\n    # Taps",
        &format!("{never}\n    # Taps"),
    );
    let impossible = edit(
        &impossible_play,
        "  - id: pass_turn\n    effects:",
        &format!(
            "  - id: pass_turn\n    params:\n      - {{ name: card, zone: hand, {never}\n    effects:"
        ),
    );
    ruleset_from(&impossible, SMALL_CATALOG)
}

#[test]
fn a_game_without_a_legal_action_is_a_failure() {
    let ruleset = impossible_ruleset();
    let decks = decks(&ruleset);
    let failure = self_play(&ruleset, &decks, Seed(5), MAX_STEPS, Checks::On)
        .expect_err("there is no Legal Action");
    assert_eq!(failure.kind, FailureKind::NoLegalAction);
    assert_eq!(failure.seed, Seed(5));
    assert_eq!(failure.action_index, None);
    assert!(failure.record == GameRecord::new(&ruleset, &decks, Seed(5)));
}

#[test]
fn a_failure_record_reproduces_the_failure() {
    let ruleset = small();
    let decks = decks(&ruleset);
    let failure = capped();

    // The record of the failure is the first 5 Actions of the full Game, because the policy is
    // seeded; replaying it gives the GameState the failure stopped in.
    let full = self_play(&ruleset, &decks, Seed(4), MAX_STEPS, Checks::On).expect("played");
    let mut prefix = GameRecord::new(&ruleset, &decks, Seed(4));
    for action in &full.record.actions()[..5] {
        prefix.push_accepted(action.clone());
    }
    assert!(failure.record == prefix, "the failure record is the prefix");

    let replay = ruleset.replay(&failure.record).expect("the record replays");
    assert!(replay.state.outcome().is_none());
    assert_eq!(replay.traces.len(), 5);
    assert!(replay.traces == full.traces[..5], "Event Traces");

    // `verify_record` replays with the invariant checks on: a record that fails nothing is Ok and
    // gives exactly what the self-play of the same Game gave.
    let verified = verify_record(&ruleset, &full.record).expect("a good record verifies");
    assert!(verified.creation == full.creation, "creation");
    assert!(verified.traces == full.traces, "Event Traces");
    assert!(verified.state == full.state, "final GameState");
    let verified_prefix = verify_record(&ruleset, &failure.record).expect("a good record verifies");
    assert!(
        verified_prefix.state == replay.state,
        "the stopped GameState"
    );
}

#[test]
fn verify_record_reports_a_record_of_another_ruleset() {
    let failure = verify_record(&small_version_2(), &capped().record)
        .expect_err("the record is of version 1");
    assert_eq!(failure.seed, Seed(4));
    assert_eq!(failure.action_index, None);
    match failure.kind {
        FailureKind::Replay(ReplayError::RulesetMismatch {
            record_version,
            ruleset_version,
            ..
        }) => {
            assert_eq!(record_version.get(), 1);
            assert_eq!(ruleset_version.get(), 2);
        }
        other => panic!("expected a RulesetMismatch, got {other:?}"),
    }
}

#[test]
fn verify_record_reports_the_last_accepted_action_of_a_rejected_record() {
    let ruleset = small();
    let decks = decks(&ruleset);

    // The full Game of seed 2 plus one Action the ended Game rejects: the last accepted Action
    // is the last one of the Game.
    let full = self_play(&ruleset, &decks, Seed(2), MAX_STEPS, Checks::On).expect("played");
    let n = full.record.actions().len();
    let mut longer = full.record.clone();
    longer.push_accepted(pass(0));
    let failure = verify_record(&ruleset, &longer).expect_err("the extra Action is rejected");
    assert_eq!(
        failure.kind,
        FailureKind::Replay(ReplayError::ActionRejected {
            index: n,
            rejection: Rejection::GameOver,
        })
    );
    assert_eq!(failure.action_index, Some(n - 1));
    assert_eq!(failure.seed, Seed(2));

    // A record whose first Action is rejected has no accepted Action.
    let mut first = GameRecord::new(&ruleset, &decks, Seed(2));
    first.push_accepted(pass(1));
    let failure = verify_record(&ruleset, &first).expect_err("the first Action is rejected");
    assert_eq!(
        failure.kind,
        FailureKind::Replay(ReplayError::ActionRejected {
            index: 0,
            rejection: Rejection::NotDecidingPlayer {
                player: p(1),
                deciding: p(0),
            },
        })
    );
    assert_eq!(failure.action_index, None);
}

#[test]
fn observing_never_changes_a_game() {
    // The same Seed gives the same Game with every check on, with the engine's checks only, and
    // with none: observing only reads.
    let ruleset = small();
    let decks = decks(&ruleset);
    for seed in [7, 8, 9] {
        let on = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::On).expect("played");
        let engine_only =
            self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::EngineOnly).expect("played");
        let off = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::Off).expect("played");
        assert!(on == engine_only, "seed {seed}: On and EngineOnly");
        assert_same_game_but_for_cap_rejections(&on, &off, &format!("seed {seed}: On and Off"));
    }
}

/// The Game Record in the report of `failure`: the report is the failure line, the heading
/// [`FAILURE_RECORD_HEADING`] on a line of its own, and the record as Wire Format JSON, read with
/// `ruleset`.
fn record_in_report(
    failure: &SelfPlayFailure,
    ruleset: &DeclarativeRuleset,
    first_line: &str,
) -> GameRecord {
    let report = failure.to_string();
    let heading = format!("{first_line}\n{FAILURE_RECORD_HEADING}\n");
    let json = report
        .strip_prefix(&heading)
        .unwrap_or_else(|| panic!("the report does not start with its two lines:\n{report}"));
    assert_eq!(
        json,
        write_game_record(&failure.record),
        "everything after the heading is the record's JSON"
    );
    read_game_record(json, ruleset).expect("the JSON of the report reads back")
}

#[test]
fn a_self_play_failures_report_holds_its_record_as_wire_format_json() {
    // A Step Cap of 5 on Seed 4.
    let ruleset = small();
    let failure = capped();
    let record = record_in_report(
        &failure,
        &ruleset,
        "seed 4: failed after Action index Some(4): StepCapReached { max_steps: 5 }",
    );
    assert!(record == failure.record, "the record read from the report");
    // The record replays anywhere: it verifies to the GameState the failure stopped in, which has
    // not ended.
    let replay = verify_record(&ruleset, &record).expect("the record of a step cap verifies");
    assert!(replay.state.outcome().is_none());
    assert_eq!(replay.traces.len(), 5);

    // No Legal Action, at the Opening Position.
    let ruleset = impossible_ruleset();
    let failure = self_play(&ruleset, &decks(&ruleset), Seed(5), MAX_STEPS, Checks::On)
        .expect_err("there is no Legal Action");
    let record = record_in_report(
        &failure,
        &ruleset,
        "seed 5: failed after Action index None: NoLegalAction",
    );
    assert!(record == failure.record, "the record read from the report");
    let replay = ruleset.replay(&record).expect("the record replays");
    assert!(replay.state.outcome().is_none());
    assert!(ruleset.legal_actions(&replay.state).is_empty());
}
