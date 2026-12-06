//! The script of the Response Golden Game (ADR-0039), defined once: `response_ruleset.rs` plays it
//! against its snapshots and `golden_records.rs` against its Golden Record (ADR-0055). Every item
//! is used by both test binaries, so neither compiles dead code.

use tcg_engine::declarative::{Action, Argument, CardInstanceId};
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::ActionId;

/// The name of the Golden Game: the stem of its snapshots and of its Golden Record.
pub const NAME: &str = "response-fizzle";

/// The Seed of the Response Golden Game, found by a throwaway search: a scripted bot played the
/// shipped Response decks over the Seeds 0..1000, in four variants of its choices, and the shortest
/// Game that holds a Fizzle of an attack and a Stack of depth 3 and ends was kept. The search is
/// not committed: the script is the Game.
pub const SEED: u64 = 294;

/// The cards of the script, in the Opening Position of `SEED` with the Response sample
/// decks (Deck A numbers its main deck from 1 in file order, Deck B from 62).
pub const FIZZLE_LEADER_0: CardInstanceId = CardInstanceId(0);
pub const FIZZLE_LEADER_1: CardInstanceId = CardInstanceId(61);
/// Seat 0's attackers, and the fast creature it answers with.
pub const FIZZLE_GOBLIN_0: CardInstanceId = CardInstanceId(2);
pub const FIZZLE_SPARROW_0: CardInstanceId = CardInstanceId(3);
pub const FIZZLE_MOSS_0: CardInstanceId = CardInstanceId(8);
pub const FIZZLE_FOX_0: CardInstanceId = CardInstanceId(10);
pub const FIZZLE_LAMP_0: CardInstanceId = CardInstanceId(30);
pub const FIZZLE_LAMP_0_SECOND: CardInstanceId = CardInstanceId(31);
pub const FIZZLE_IMP_0: CardInstanceId = CardInstanceId(46);
/// Seat 1's creatures: the Skittish Hare is the target of the attack that Fizzles.
pub const FIZZLE_MOSS_1: CardInstanceId = CardInstanceId(62);
pub const FIZZLE_SPARROW_1: CardInstanceId = CardInstanceId(65);
pub const FIZZLE_OTTER_1: CardInstanceId = CardInstanceId(71);
pub const FIZZLE_HARE_1: CardInstanceId = CardInstanceId(77);

/// The Ability Index of the Skittish Hare's one effect: the activated ability.
pub const HARE_ABILITY: u32 = 0;

fn action(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: PlayerId(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

fn attack(player: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    action(player, "attack", &[attacker, target])
}

/// Ends the Turn of `player`.
fn pass(player: u32) -> Action {
    action(player, "pass_turn", &[])
}

fn play(player: u32, card: CardInstanceId) -> Action {
    action(player, "play_creature", &[card])
}

pub fn fast_play(player: u32, card: CardInstanceId) -> Action {
    action(player, "fast_play", &[card])
}

fn window_pass(player: u32) -> Action {
    Action::Pass {
        player: PlayerId(player),
    }
}

pub fn activate(player: u32, card: CardInstanceId, ability: u32) -> Action {
    Action::Activate {
        player: PlayerId(player),
        card,
        ability,
    }
}

/// Seat 0 builds a board and attacks seat 1's Leader, seat 1 builds its own and attacks with its
/// Skittish Hare, which taps it. Then seat 0 attacks the tapped hare: seat 1 answers by activating
/// the hare, which sends it to its hand once it resolves (the Stack holds two items); seat 0
/// answers that with a Flash Fox (three items). Seat 1 passes and the fox resolves, seat 0 passes
/// and the hare returns to its hand, seat 1 passes and the attack, whose target has left,
/// Fizzles. Seat 0 then attacks seat 1's Leader until it is dead; seat 1 passes every window.
pub fn script() -> Vec<Action> {
    vec![
        play(0, FIZZLE_SPARROW_0),
        play(0, FIZZLE_LAMP_0),
        pass(0),
        play(1, FIZZLE_MOSS_1),
        play(1, FIZZLE_HARE_1),
        pass(1),
        attack(0, FIZZLE_SPARROW_0, FIZZLE_LEADER_1),
        window_pass(1),
        attack(0, FIZZLE_LAMP_0, FIZZLE_LEADER_1),
        window_pass(1),
        play(0, FIZZLE_GOBLIN_0),
        play(0, FIZZLE_MOSS_0),
        play(0, FIZZLE_LAMP_0_SECOND),
        play(0, FIZZLE_IMP_0),
        pass(0),
        attack(1, FIZZLE_MOSS_1, FIZZLE_LEADER_0),
        window_pass(0),
        attack(1, FIZZLE_HARE_1, FIZZLE_LEADER_0),
        window_pass(0),
        play(1, FIZZLE_SPARROW_1),
        play(1, FIZZLE_OTTER_1),
        pass(1),
        attack(0, FIZZLE_GOBLIN_0, FIZZLE_HARE_1),
        activate(1, FIZZLE_HARE_1, HARE_ABILITY),
        fast_play(0, FIZZLE_FOX_0),
        window_pass(1),
        window_pass(0),
        window_pass(1),
        attack(0, FIZZLE_SPARROW_0, FIZZLE_LEADER_1),
        window_pass(1),
        attack(0, FIZZLE_MOSS_0, FIZZLE_LEADER_1),
        window_pass(1),
        attack(0, FIZZLE_LAMP_0, FIZZLE_LEADER_1),
        window_pass(1),
        attack(0, FIZZLE_LAMP_0_SECOND, FIZZLE_LEADER_1),
        window_pass(1),
    ]
}
