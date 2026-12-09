//! The script of the Leader Golden Game `leader-life-out` (ticket [63], ADR-0069), defined once:
//! `leader_golden_game.rs` plays it against its snapshots, `golden_records.rs` against its Golden
//! Record (ADR-0055) and `golden_observed_steps.rs` against its Golden Observed Steps (ADR-0056).
//! Every item is used by all three test binaries, so none compiles dead code.

use tcg_engine::declarative::{Action, Argument, CardInstanceId};
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::ActionId;

/// The name of the Golden Game: the stem of its snapshots, of its Golden Record and of its
/// Golden Observed Steps.
pub const NAME: &str = "leader-life-out";

/// The Seed of the Golden Game, with the Leader sample decks: seat 0 Marshal Veyra (life 4), seat 1
/// Oracle Brisel (life 5). With it seat 0 opens with `mist_lynx` (33, cost 3, power 5) and
/// `ridge_bear` (37, cost 4, power 5) in its hand.
pub const SEED: u64 = 197;

pub const LEADER_0: CardInstanceId = CardInstanceId(0);
pub const LEADER_1: CardInstanceId = CardInstanceId(61);
/// The `mist_lynx` of seat 0, which it plays on Turn 3 (3 mana): its power is that of a Leader.
pub const CREATURE_A: CardInstanceId = CardInstanceId(33);
/// The `ridge_bear` of seat 0, which it plays on Turn 5 (5 mana).
pub const CREATURE_B: CardInstanceId = CardInstanceId(37);

fn action(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: PlayerId(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

fn play(player: u32, card: CardInstanceId) -> Action {
    action(player, "play_creature", &[card])
}

/// Ends the Turn of `player`.
fn pass(player: u32) -> Action {
    action(player, "pass_turn", &[])
}

fn attack(player: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    action(player, "attack", &[attacker, target])
}

/// The Actions of the Game, in order. Every one is accepted. Seat 0 takes the Leader of seat 1
/// (life 5) down with five hits that each move a Life card to the hand and a sixth that finds the
/// Life Zone empty; seat 1 hits the Leader of seat 0 twice meanwhile. The Seed and the script were
/// found by a search over the real Leader Ruleset (not committed: the script is the Game).
pub fn script() -> Vec<Action> {
    vec![
        // Turn 1, seat 0 (1 mana): nothing is played and no one attacks on a first Turn.
        pass(0),
        // Turn 2, seat 1: its own first Turn.
        pass(1),
        // Turn 3, seat 0: the Leader hits the Leader of seat 1, 5 against 5, a tie, which wins:
        // Life card 1 of 5 goes to the hand of seat 1. Then a creature.
        attack(0, LEADER_0, LEADER_1),
        play(0, CREATURE_A),
        pass(0),
        // Turn 4, seat 1: its Leader hits the Leader of seat 0 (Life card 1 of 4).
        attack(1, LEADER_1, LEADER_0),
        pass(1),
        // Turn 5, seat 0: a second creature, and the Leader and the first creature hit
        // (Life cards 2 and 3 of 5).
        play(0, CREATURE_B),
        attack(0, LEADER_0, LEADER_1),
        attack(0, CREATURE_A, LEADER_1),
        pass(0),
        // Turn 6, seat 1: its Leader hits again (Life card 2 of 4).
        attack(1, LEADER_1, LEADER_0),
        pass(1),
        // Turn 7, seat 0: three hits; the first two take Life cards 4 and 5, the third finds the
        // Life Zone of seat 1 empty and seat 1 loses by `life_out`.
        attack(0, CREATURE_A, LEADER_1),
        attack(0, LEADER_0, LEADER_1),
        attack(0, CREATURE_B, LEADER_1),
    ]
}
