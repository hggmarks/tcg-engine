//! The script of the Leader Golden Game `leader-life-out` (ticket [63], ADR-0069), defined once:
//! `leader_golden_game.rs` plays it against its snapshots, `golden_records.rs` against its Golden
//! Record (ADR-0055) and `golden_observed_steps.rs` against its Golden Observed Steps (ADR-0056).
//! Every item is used by all three test binaries, so none compiles dead code.

use tcg_engine::declarative::Action;

/// The name of the Golden Game: the stem of its snapshots, of its Golden Record and of its
/// Golden Observed Steps.
pub const NAME: &str = "leader-life-out";

/// The Seed of the Golden Game, with the Leader sample decks: seat 0 Marshal Veyra (life 4), seat 1
/// Oracle Tamsin (life 5).
///
/// Written at the green step of ticket [63]: the Seed and the script are found by a throwaway search
/// over the real Leader Ruleset (not committed: the script is the Game), for the shortest Game that
/// holds a Leader attack, a Life card moved to the hand, a tie and ends by a winning hit on a Leader
/// whose Life Zone is empty. Until then the script is empty, and the tests of the Game fail.
pub const SEED: u64 = 0;

/// The Actions of the Game, in order. Every one is accepted.
pub fn script() -> Vec<Action> {
    Vec::new()
}
