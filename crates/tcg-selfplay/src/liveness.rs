//! The Liveness Check (guardrail #178, ADR-0077). Stub of the test checkpoint.

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::DeclarativeRuleset;
use tcg_engine::random::Seed;

use crate::harness::SelfPlayFailure;

/// Plays up to `max_steps` Actions with the Uniform Random Policy and checks Liveness in every
/// GameState reached.
pub fn check_liveness(
    ruleset: &DeclarativeRuleset,
    decks: &[DeckList],
    seed: Seed,
    max_steps: usize,
) -> Result<(), Box<SelfPlayFailure>> {
    let _ = (ruleset, decks, seed, max_steps);
    unimplemented!("guardrail #178: the Liveness Check is not written yet")
}
