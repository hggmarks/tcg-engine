//! Replay from the wire (ticket #127, ADR-0057): over Seeds 0..100 of the Small, Effects and (ticket [63],
//! ADR-0069) Leader Rulesets, a Game Record written as Wire Format JSON and read back replays with `verify_record`
//! to the same creation, the same Event Traces and the same final GameState as the Game that was
//! played. The Games are played with `Checks::Off`, which is cheap; `verify_record` runs every
//! Invariant on the replay. The Response and Duel Rulesets run the same assertions inside their
//! Seed Ranges (`replay_from_wire_failure` in `common.rs`, ticket #140, ADR-0058), where
//! `verify_record` already ran on Seeds 0..100, so they are not played twice for it.
//!
//! The Leader Games are replayed in `PARTS` Seed Ranges (ticket #188, ADR-0080), one test each; the
//! test over Seeds `0..100` joins them.

use std::ops::Range;

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::DeclarativeRuleset;
use tcg_engine::random::Seed;
use tcg_selfplay::{self_play, verify_record, Checks};
use tcg_wire::{read_game_record, write_game_record};

use crate::common::{decks, effects, effects_decks, leader, leader_decks, small, MAX_STEPS};
use crate::seed_range::{assert_ranges_cover_once, every_range, SeedRangeCache};

/// The Seeds replayed from the wire: `0..REPLAYED_SEEDS`.
const REPLAYED_SEEDS: u64 = 100;

/// Replays each Seed of `seeds` from its JSON, and gives the number of Games replayed.
fn assert_replays_from_json(
    name: &str,
    ruleset: &DeclarativeRuleset,
    decks: &[DeckList],
    seeds: Range<u64>,
) -> u64 {
    let mut replayed = 0;
    for seed in seeds {
        let game = self_play(ruleset, decks, Seed(seed), MAX_STEPS, Checks::Off)
            .unwrap_or_else(|failure| panic!("{name}: {failure}"));
        let text = write_game_record(&game.record);
        let record = read_game_record(&text, ruleset)
            .unwrap_or_else(|error| panic!("{name} seed {seed}: the JSON does not read: {error}"));
        let replay = verify_record(ruleset, &record)
            .unwrap_or_else(|failure| panic!("{name} seed {seed}: {failure}"));
        assert!(
            replay.creation == game.creation,
            "{name} seed {seed}: creation"
        );
        assert!(
            replay.traces == game.traces,
            "{name} seed {seed}: Event Traces"
        );
        assert!(
            replay.state == game.state,
            "{name} seed {seed}: final GameState"
        );
        replayed += 1;
    }
    replayed
}

#[test]
fn small_records_read_from_json_replay_with_verify_record_over_seeds_0_to_100() {
    let ruleset = small();
    assert_replays_from_json("Small", &ruleset, &decks(&ruleset), 0..REPLAYED_SEEDS);
}

#[test]
fn effects_records_read_from_json_replay_with_verify_record_over_seeds_0_to_100() {
    let ruleset = effects();
    assert_replays_from_json(
        "Effects",
        &ruleset,
        &effects_decks(&ruleset),
        0..REPLAYED_SEEDS,
    );
}

/// The number of Games each Seed Range of the Leader Ruleset replayed.
static LEADER_RANGES: SeedRangeCache<u64> = SeedRangeCache::new(REPLAYED_SEEDS);

fn leader_range(part: usize) -> &'static u64 {
    LEADER_RANGES.get(part, |seeds| {
        let ruleset = leader();
        assert_replays_from_json("Leader", &ruleset, &leader_decks(&ruleset), seeds)
    })
}

#[test]
fn leader_records_read_from_json_replay_with_verify_record_over_seeds_0_to_25() {
    assert_eq!(*leader_range(0), 25, "the Games replayed");
}

#[test]
fn leader_records_read_from_json_replay_with_verify_record_over_seeds_25_to_50() {
    assert_eq!(*leader_range(1), 25, "the Games replayed");
}

#[test]
fn leader_records_read_from_json_replay_with_verify_record_over_seeds_50_to_75() {
    assert_eq!(*leader_range(2), 25, "the Games replayed");
}

#[test]
fn leader_records_read_from_json_replay_with_verify_record_over_seeds_75_to_100() {
    assert_eq!(*leader_range(3), 25, "the Games replayed");
}

#[test]
fn leader_records_read_from_json_replay_with_verify_record_over_seeds_0_to_100() {
    assert_ranges_cover_once(REPLAYED_SEEDS);
    let replayed: u64 = every_range(leader_range).into_iter().sum();
    assert_eq!(replayed, REPLAYED_SEEDS, "the Games replayed");
}
