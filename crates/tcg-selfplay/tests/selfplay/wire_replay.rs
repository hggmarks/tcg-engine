//! Replay from the wire (ticket #127, ADR-0057): over Seeds 0..100 of the Small, Effects and (ticket [63],
//! ADR-0069) Leader Rulesets, a Game Record written as Wire Format JSON and read back replays with `verify_record`
//! to the same creation, the same Event Traces and the same final GameState as the Game that was
//! played. The Games are played with `Checks::Off`, which is cheap; `verify_record` runs every
//! Invariant on the replay. The Response and Duel Rulesets run the same assertions inside their
//! Seed Ranges (`replay_from_wire_failure` in `common.rs`, ticket #140, ADR-0058), where
//! `verify_record` already ran on Seeds 0..100, so they are not played twice for it.

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::DeclarativeRuleset;
use tcg_engine::random::Seed;
use tcg_selfplay::{self_play, verify_record, Checks};
use tcg_wire::{read_game_record, write_game_record};

use crate::common::{decks, effects, effects_decks, leader, leader_decks, small, MAX_STEPS};

/// The Seeds replayed from the wire: `0..REPLAYED_SEEDS`.
const REPLAYED_SEEDS: u64 = 100;

fn assert_replays_from_json(name: &str, ruleset: &DeclarativeRuleset, decks: &[DeckList]) {
    for seed in 0..REPLAYED_SEEDS {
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
    }
}

#[test]
fn small_records_read_from_json_replay_with_verify_record_over_seeds_0_to_100() {
    let ruleset = small();
    assert_replays_from_json("Small", &ruleset, &decks(&ruleset));
}

#[test]
fn effects_records_read_from_json_replay_with_verify_record_over_seeds_0_to_100() {
    let ruleset = effects();
    assert_replays_from_json("Effects", &ruleset, &effects_decks(&ruleset));
}

#[test]
fn leader_records_read_from_json_replay_with_verify_record_over_seeds_0_to_100() {
    let ruleset = leader();
    assert_replays_from_json("Leader", &ruleset, &leader_decks(&ruleset));
}
