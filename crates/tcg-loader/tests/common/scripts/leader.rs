//! The script of the Leader Golden Game `leader-life-out` (ticket [63], ADR-0069; boosting added by
//! ticket [64], ADR-0073; a Phase Activate added by ticket [67], ADR-0076), defined once: `leader_golden_game.rs` plays it against its snapshots,
//! `golden_records.rs` against its Golden Record (ADR-0055) and `golden_observed_steps.rs` against its
//! Golden Observed Steps (ADR-0056). Every item is used by all three test binaries, so none compiles
//! dead code.

use tcg_engine::declarative::{Action, Argument, CardInstanceId};
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::ActionId;

/// The name of the Golden Game: the stem of its snapshots, of its Golden Record and of its
/// Golden Observed Steps.
pub const NAME: &str = "leader-life-out";

/// The Seed of the Golden Game, with the Leader sample decks of v4 (ADR-0076): seat 0 Marshal Veyra
/// (life 4), seat 1 Keeper Odran (life 5). With it seat 0 holds `mist_lynx` (24, cost 3, power 5)
/// by Turn 3, a `glacier_elk` (36, cost 5, power 5) by Turn 5 and a `briar_stag` (17, counter 1) by
/// Turn 6, and seat 1 holds an `ember_ox` (89, cost 4, power 6) by Turn 4 and a `glacier_elk` (91) by
/// Turn 6. It was re-found over v3 because the decks changed (the abilities of the cards drawn are
/// not exercised by this script; `leader_abilities.rs` covers them). The v4 decks swap cards in
/// place, so the instance ids below name the same cards, but for `COUNTER_CARD`, a `rune_scribe`
/// (counter 1) now where a `briar_stag` (counter 1) was.
pub const SEED: u64 = 19;

pub const LEADER_0: CardInstanceId = CardInstanceId(0);
pub const LEADER_1: CardInstanceId = CardInstanceId(61);
/// The `mist_lynx` of seat 0, which it plays on Turn 3 (3 mana): its power is that of a Leader.
pub const CREATURE_A: CardInstanceId = CardInstanceId(24);
/// The `glacier_elk` of seat 0 (power 5, cost 5), which it plays on Turn 5 (5 mana).
pub const CREATURE_B: CardInstanceId = CardInstanceId(36);
/// The `ember_ox` of seat 1 (power 6), which it plays on Turn 4 (4 mana).
pub const OX: CardInstanceId = CardInstanceId(89);
/// The last mana card of seat 1's Mana Zone (the `glacier_elk` taps the first five), which it boosts the
/// `ember_ox` with on Turn 6.
pub const MANA_1: CardInstanceId = CardInstanceId(116);
/// The first mana card of seat 0's Mana Zone, which it boosts its Leader with on Turn 7.
pub const MANA_0: CardInstanceId = CardInstanceId(60);
/// The `glacier_elk` of seat 1 (power 5, a blocker), which it plays on Turn 6 (5 mana) and blocks
/// with on Turn 7.
pub const ELK: CardInstanceId = CardInstanceId(91);
/// The `briar_stag` of seat 0 (counter 1), which it counters the `ember_ox`'s attack with on Turn 6.
pub const COUNTER_CARD: CardInstanceId = CardInstanceId(17);

fn action(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: PlayerId(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

fn play(player: u32, card: CardInstanceId) -> Action {
    action(player, "play_character", &[card])
}

/// Ends the Turn of `player`.
fn pass(player: u32) -> Action {
    action(player, "pass_turn", &[])
}

/// A Phase Activate (ADR-0076): `player` uses the ability at `ability` of `card` in Main.
fn activate(player: u32, card: CardInstanceId, ability: u32) -> Action {
    Action::Activate {
        player: PlayerId(player),
        card,
        ability,
    }
}

fn attack(player: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    action(player, "attack", &[attacker, target])
}

fn boost(player: u32, mana: CardInstanceId, host: CardInstanceId) -> Action {
    action(player, "give_don", &[mana, host])
}

fn block(player: u32, blocker: CardInstanceId) -> Action {
    action(player, "block", &[blocker])
}

fn counter(player: u32, card: CardInstanceId) -> Action {
    action(player, "counter", &[card])
}

/// A Pass in the window of an attack (ADR-0037): it resolves the top item of the Stack.
fn window_pass(player: u32) -> Action {
    Action::Pass {
        player: PlayerId(player),
    }
}

/// The Actions of the Game, in order. Every one is accepted. Every attack opens the window `battle`
/// for its defender (ADR-0074), and the attack resolves in the Pass of the defender once the stack
/// above it is resolved: the attacker's own Pass resolves a block or a counter. Seat 0 takes the
/// Leader of seat 1 (life 5) down with five hits that each move a Life card to the hand and a sixth
/// that finds the Life Zone empty; on the way the `ember_ox` (power 6) of seat 1 hits the Leader of
/// seat 0 despite a counter, the boosted `ember_ox` is defeated by a boost that decides the
/// comparison, and the `glacier_elk` of seat 1 blocks an attack and is defeated in the creature's
/// place. The Seed and the script were found by a search over the real Leader Ruleset (not
/// committed: the script is the Game).
pub fn script() -> Vec<Action> {
    vec![
        // Turn 1, seat 0 (1 mana): nothing is played and no one attacks on a first Turn.
        pass(0),
        // Turn 2, seat 1: its own first Turn.
        pass(1),
        // Turn 3, seat 0: the Leader hits the Leader of seat 1, 5 against 5, a tie, which wins:
        // Life card 1 of 5 goes to the hand of seat 1 when seat 1 passes. Then a creature.
        attack(0, LEADER_0, LEADER_1),
        window_pass(1),
        play(0, CREATURE_A),
        pass(0),
        // Turn 4, seat 1: the `ember_ox`, power 6.
        play(1, OX),
        pass(1),
        // Turn 5, seat 0: a second creature, and the Leader and the first creature hit
        // (Life cards 2 and 3 of 5).
        play(0, CREATURE_B),
        attack(0, LEADER_0, LEADER_1),
        window_pass(1),
        attack(0, CREATURE_A, LEADER_1),
        window_pass(1),
        pass(0),
        // Turn 6, seat 1: the `glacier_elk`, a blocker (5 of 6 mana), then the `ember_ox` hits the
        // Leader of seat 0, 6 against 5. Seat 0 counters with a `briar_stag` (counter 1): its Pass
        // resolves the counter, and 6 against 5 + 1 is a tie, which wins (Life card 1 of 4). The
        // attack taps the `ember_ox`, and seat 1 boosts it with its last mana card: boosts 1.
        play(1, ELK),
        attack(1, OX, LEADER_0),
        counter(0, COUNTER_CARD),
        window_pass(1),
        window_pass(0),
        boost(1, MANA_1, OX),
        pass(1),
        // Turn 7, seat 0: the Leader is boosted with a mana card, 5 + 1 = 6, which decides: 5 alone
        // would lose to the `ember_ox`'s 6. Seat 1 does not block. The tapped, boosted `ember_ox` is
        // defeated and its boosted card returns to seat 1's Mana Zone, tapped. The first creature
        // hits the Leader of seat 1, which blocks with the `glacier_elk`: the target becomes the
        // `glacier_elk`, 5 against 5, a tie, and it is defeated. The second creature hits the Leader
        // of seat 1 (Life card 4 of 5).
        boost(0, MANA_0, LEADER_0),
        attack(0, LEADER_0, OX),
        window_pass(1),
        attack(0, CREATURE_A, LEADER_1),
        block(1, ELK),
        window_pass(0),
        window_pass(1),
        attack(0, CREATURE_B, LEADER_1),
        window_pass(1),
        pass(0),
        // Turn 8, seat 1: Keeper Odran's ability, in Main: 2 mana are tapped and seat 1 draws a card
        // (a Phase Activate, ADR-0076: nothing goes on the Stack).
        activate(1, LEADER_1, 0),
        pass(1),
        // Turn 9, seat 0: the Start returned the card that boosted the Leader. The Leader hits the
        // Leader of seat 1 (Life card 5 of 5), then the first creature hits its Life Zone, which is
        // empty: seat 1 loses by `life_out`, when it passes.
        attack(0, LEADER_0, LEADER_1),
        window_pass(1),
        attack(0, CREATURE_A, LEADER_1),
        window_pass(1),
    ]
}
