//! The script of the Small Ruleset's deck-out Golden Game (ADR-0017), defined once:
//! `small_ruleset_end_to_end.rs` plays it against its snapshot and `golden_records.rs` against its
//! Golden Record (ADR-0055).

use tcg_engine::declarative::Action;
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::ActionId;

/// The name of the Golden Game: the stem of its snapshot and of its Golden Record.
pub const NAME: &str = "small-deck-out";

/// The Seed of the deck-out Golden Game: nothing but passes, so any Seed would do.
pub const SEED: u64 = 1;

/// Ends the Turn of `player`.
fn pass(player: u32) -> Action {
    Action::Declared {
        player: PlayerId(player),
        action: ActionId::new("pass_turn"),
        arguments: Vec::new(),
    }
}

/// Both players pass, 91 times: seat 1 draws from an empty deck when Turn 92 begins.
pub fn script() -> Vec<Action> {
    (0..91).map(|pass_number| pass(pass_number % 2)).collect()
}
