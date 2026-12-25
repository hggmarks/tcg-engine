//! The Liveness Check over the rulesets the loader tests build (guardrail #178, ADR-0077). A test
//! file includes it with `#[path = "common/liveness.rs"] mod liveness;` and calls [`assert_live`]
//! where it creates or replays a Game; `tests/liveness_calls.rs` checks that each such file does.

use std::ops::Range;

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::DeclarativeRuleset;
use tcg_engine::random::Seed;
use tcg_selfplay::check_liveness;

const SEEDS: Range<u64> = 0..2;
const MAX_STEPS: usize = 30;

/// Panics with the Failure Report when `ruleset`, played from `decks`, is not live within
/// `MAX_STEPS` Actions from one of `SEEDS`.
pub fn assert_live(ruleset: &DeclarativeRuleset, decks: &[DeckList]) {
    for seed in SEEDS {
        if let Err(failure) = check_liveness(ruleset, decks, Seed(seed), MAX_STEPS) {
            panic!("the ruleset is not live\n{failure}");
        }
    }
}
