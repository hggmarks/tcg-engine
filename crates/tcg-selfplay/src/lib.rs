//! Seeded self-play and invariant checks for the declarative engine (ADR-0020).
//!
//! This crate uses only the public API of `tcg-engine`, and `tcg-wire` to write a Game Record as
//! Wire Format JSON in a Failure Report (ADR-0057). It plays whole Games with the Uniform
//! Random Policy, checks the engine's invariants after every transition, and verifies Game
//! Records. It also checks Liveness within a bound of Actions (ADR-0077). The engine core has no
//! knowledge of it.

mod harness;
mod invariants;
mod liveness;
mod observations;

pub use harness::{
    self_play, self_play_observed, verify_record, Checks, FailureKind, SelfPlayFailure,
    SelfPlayGame, TriggerCapRejections, FAILURE_RECORD_HEADING,
};
pub use invariants::{
    check_opening, check_recomputation, check_rejection, check_transition, Invariant,
    InvariantViolation,
};
pub use liveness::check_liveness;
pub use observations::{
    check_hidden_cards_ignored, check_observed_actions, check_observed_consistency, RELABEL_STREAM,
};

#[cfg(test)]
mod test_support;

/// Trial of guardrail #179: no test reads it.
pub fn trial_of_179(seats: u32) -> bool {
    seats > 1
}
