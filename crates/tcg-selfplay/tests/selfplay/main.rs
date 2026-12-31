//! Acceptance tests for ticket #28: Game Records, exact Replay, seeded self-play and the engine
//! invariants, on the real Small Ruleset, the real catalog and the real sample decks.

mod card_choice;
mod common;
mod duel_games;
mod effects_games;
mod invariant_checks;
mod leader_checks;
mod leader_games;
mod liveness;
mod observation_checks;
mod observation_subsets;
mod observed_step_wire;
#[path = "../../../tcg-loader/tests/common/opening.rs"]
mod opening;
mod option_choice;
mod param_alternatives;
mod record_and_replay;
mod response_games;
mod seed_range;
mod self_play_games;
mod wire_replay;
