//! The script of the Leader Golden Game `leader-life-out` (ticket [63], ADR-0069; given DON!! cards
//! added by ticket [64], ADR-0073; a Phase Activate added by ticket [67], ADR-0076; the terms and
//! numbers of ADR-0081), defined once: `leader_golden_game.rs` plays it against its snapshots,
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
/// (life 4), seat 1 Keeper Odran (life 5). With it seat 0 holds `mist_lynx` (24, cost 3, power 5000)
/// by Turn 3, a `glacier_elk` (36, cost 5, power 5000) by Turn 5 and a `briar_stag` (17, counter
/// 1000) by Turn 6, and seat 1 holds an `ember_ox` (89, cost 4, power 6000) by Turn 4 and a
/// `glacier_elk` (91) by Turn 6. It was re-found over v3 because the decks changed (the abilities of
/// the cards drawn are not exercised by this script; `leader_abilities.rs` covers them). The v4 decks
/// swap cards in place, so the instance ids below name the same cards, but for `COUNTER_CARD`, a
/// `rune_scribe` (counter 1000) now where a `briar_stag` (counter 1000) was. Version 5 (ADR-0081)
/// renames and scales and moves no card, so the Seed and the ids are those of v4.
pub const SEED: u64 = 19;

pub const LEADER_0: CardInstanceId = CardInstanceId(0);
pub const LEADER_1: CardInstanceId = CardInstanceId(61);
/// The `mist_lynx` of seat 0, which it plays on Turn 3 (3 DON!! cards): its power is that of a
/// Leader.
pub const CHARACTER_A: CardInstanceId = CardInstanceId(24);
/// The `glacier_elk` of seat 0 (power 5000, cost 5), which it plays on Turn 5 (5 DON!! cards).
pub const CHARACTER_B: CardInstanceId = CardInstanceId(36);
/// The `ember_ox` of seat 1 (power 6000), which it plays on Turn 4 (4 DON!! cards).
pub const OX: CardInstanceId = CardInstanceId(89);
/// The last DON!! card of seat 1's cost area (the `glacier_elk` rests the first five), which it gives
/// to the `ember_ox` on Turn 6.
pub const DON_1: CardInstanceId = CardInstanceId(116);
/// The first DON!! card of seat 0's cost area, which it gives to its Leader on Turn 7.
pub const DON_0: CardInstanceId = CardInstanceId(60);
/// The `glacier_elk` of seat 1 (power 5000, a blocker), which it plays on Turn 6 (5 DON!! cards)
/// and blocks with on Turn 7.
pub const ELK: CardInstanceId = CardInstanceId(91);
/// The `briar_stag` of seat 0 (counter 1000), which it counters the `ember_ox`'s attack with on Turn 6.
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

/// A Phase Activate (ADR-0076): `player` uses the ability at `ability` of `card` in the Main Phase.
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

fn give_don(player: u32, don: CardInstanceId, host: CardInstanceId) -> Action {
    action(player, "give_don", &[don, host])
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
/// that finds the Life area empty; on the way the `ember_ox` (power 6000) of seat 1 hits the Leader of
/// seat 0 despite a counter, the `ember_ox` with a given DON!! card is defeated by a given DON!! card
/// that decides the comparison, and the `glacier_elk` of seat 1 blocks an attack and is defeated in
/// the Character's place. The Seed and the script were found by a search over the real Leader Ruleset (not
/// committed: the script is the Game).
pub fn script() -> Vec<Action> {
    vec![
        // Turn 1, seat 0 (1 DON!! card): nothing is played and no one attacks on a first Turn.
        pass(0),
        // Turn 2, seat 1: its own first Turn.
        pass(1),
        // Turn 3, seat 0: the Leader hits the Leader of seat 1, 5000 against 5000, a tie, which wins:
        // Life card 1 of 5 goes to the hand of seat 1 when seat 1 passes. Then a Character.
        attack(0, LEADER_0, LEADER_1),
        window_pass(1),
        play(0, CHARACTER_A),
        pass(0),
        // Turn 4, seat 1: the `ember_ox`, power 6000.
        play(1, OX),
        pass(1),
        // Turn 5, seat 0: a second Character, and the Leader and the first Character hit
        // (Life cards 2 and 3 of 5).
        play(0, CHARACTER_B),
        attack(0, LEADER_0, LEADER_1),
        window_pass(1),
        attack(0, CHARACTER_A, LEADER_1),
        window_pass(1),
        pass(0),
        // Turn 6, seat 1: the `glacier_elk`, a blocker (5 of 6 DON!! cards), then the `ember_ox` hits
        // the Leader of seat 0, 6000 against 5000. Seat 0 counters with a `briar_stag` (counter
        // 1000): its Pass resolves the counter, and 6000 against 5000 + 1000 is a tie, which wins
        // (Life card 1 of 4). The attack rests the `ember_ox`, and seat 1 gives it its last DON!!
        // card: `given_don_count` 1.
        play(1, ELK),
        attack(1, OX, LEADER_0),
        counter(0, COUNTER_CARD),
        window_pass(1),
        window_pass(0),
        give_don(1, DON_1, OX),
        pass(1),
        // Turn 7, seat 0: the Leader is given a DON!! card, 5000 + 1000 = 6000, which decides: 5000
        // alone would lose to the `ember_ox`'s 6000. Seat 1 does not block. The rested `ember_ox` is
        // K.O.'d and its given DON!! card returns to seat 1's cost area, rested. The first Character
        // hits the Leader of seat 1, which blocks with the `glacier_elk`: the target becomes the
        // `glacier_elk`, 5000 against 5000, a tie, and it is K.O.'d. The second Character hits the
        // Leader of seat 1 (Life card 4 of 5).
        give_don(0, DON_0, LEADER_0),
        attack(0, LEADER_0, OX),
        window_pass(1),
        attack(0, CHARACTER_A, LEADER_1),
        block(1, ELK),
        window_pass(0),
        window_pass(1),
        attack(0, CHARACTER_B, LEADER_1),
        window_pass(1),
        pass(0),
        // Turn 8, seat 1: Keeper Odran's ability, in the Main Phase: 2 DON!! cards are rested and
        // seat 1 draws a card (a Phase Activate, ADR-0076: nothing goes on the Stack).
        activate(1, LEADER_1, 0),
        pass(1),
        // Turn 9, seat 0: the Refresh Phase returned the DON!! card given to the Leader. The Leader
        // hits the Leader of seat 1 (Life card 5 of 5), then the first Character hits it with its
        // Life area empty: seat 1 loses by `life_out`, when it passes.
        attack(0, LEADER_0, LEADER_1),
        window_pass(1),
        attack(0, CHARACTER_A, LEADER_1),
        window_pass(1),
    ]
}
