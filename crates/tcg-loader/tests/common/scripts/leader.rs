//! The script of the Leader Golden Game `leader-life-out` (ticket [63], ADR-0069; given DON!! cards
//! added by ticket [64], ADR-0073; a Phase Activate added by ticket [67], ADR-0076; the terms and
//! numbers of ADR-0081; the card a counter names; the Answers that take each damaged Life card and the
//! Seed and the ids of ticket [77], ADR-0091; the two Answers that keep the opening hands (ADR-0092);
//! and, since v13, the decks kept as fixtures of this crate (ADR-0098)), defined once:
//! `leader_golden_game.rs` plays it against its snapshots,
//! `golden_records.rs` against its Golden Record (ADR-0055) and `golden_observed_steps.rs` against its
//! Golden Observed Steps (ADR-0056). Every item is used by all three test binaries, so none compiles
//! dead code.

use tcg_engine::declarative::{Action, Answer, Argument, CardInstanceId};
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::ActionId;

/// The name of the Golden Game: the stem of its snapshots, of its Golden Record and of its
/// Golden Observed Steps.
pub const NAME: &str = "leader-life-out";

/// The Seed of the Golden Game, with the Leader sample decks of v11, which v12 keeps (ADR-0091,
/// ADR-0094) and which the fixtures of this crate hold since v13 (ADR-0098): seat 0 Marshal Veyra
/// (life 4), seat 1 Keeper Odran (life 5). With it seat 0 holds a `dune_jackal` (31, cost 3, power
/// 4000) by Turn 3, a `pyre_keeper` (23, cost 4, power 5000) by Turn 5 and a `rune_scribe` (6,
/// counter 1000) by Turn 6, and seat 1 holds an `ember_ox` (72, cost 4, power 6000) by Turn 4 and a
/// `glacier_elk` (71) by Turn 6. It was re-found, with the ids of the script's cards, because the
/// decks of v11 swap cards for the Characters with [Trigger]; the script has the shape of v10's, with
/// an Answer after each hit that moves a Life card.
pub const SEED: u64 = 729;

pub const LEADER_0: CardInstanceId = CardInstanceId(0);
pub const LEADER_1: CardInstanceId = CardInstanceId(61);
/// The `dune_jackal` of seat 0, which it plays on Turn 3 (3 DON!! cards): with a given DON!! card
/// its power is that of a Leader.
pub const CHARACTER_A: CardInstanceId = CardInstanceId(31);
/// The `pyre_keeper` of seat 0 (power 5000, cost 4), which it plays on Turn 5 (4 of 5 DON!! cards).
/// Its [On Play] finds no Character of cost 2 or less, so it asks nothing.
pub const CHARACTER_B: CardInstanceId = CardInstanceId(23);
/// The `ember_ox` of seat 1 (power 6000), which it plays on Turn 4 (4 DON!! cards).
pub const OX: CardInstanceId = CardInstanceId(72);
/// The last DON!! card of seat 1's cost area (the `glacier_elk` rests the first five), which it gives
/// to the `ember_ox` on Turn 6.
pub const DON_1: CardInstanceId = CardInstanceId(116);
/// The first DON!! card of seat 0's cost area, which it gives to its Leader on Turn 7.
pub const DON_0: CardInstanceId = CardInstanceId(60);
/// The second DON!! card of seat 0's cost area, which it gives to the `dune_jackal` on Turns 7 and 9.
pub const DON_2: CardInstanceId = CardInstanceId(59);
/// The fifth DON!! card of seat 0's cost area (the `pyre_keeper` rests the first four), which it
/// gives to the `dune_jackal` on Turn 5.
pub const DON_3: CardInstanceId = CardInstanceId(56);
/// The `glacier_elk` of seat 1 (power 5000, a blocker), which it plays on Turn 6 (5 DON!! cards)
/// and blocks with on Turn 7.
pub const ELK: CardInstanceId = CardInstanceId(71);
/// The `rune_scribe` of seat 0 (counter 1000), which it counters the `ember_ox`'s attack with on Turn 6.
pub const COUNTER_CARD: CardInstanceId = CardInstanceId(6);

fn action(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: PlayerId(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

/// Keeps the opening hand: the Answer of `player` to the mulligan of setup (ADR-0092).
fn keep(player: u32) -> Action {
    Action::Answer {
        player: PlayerId(player),
        answer: Answer::Redraw(false),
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

fn counter(player: u32, card: CardInstanceId, helped: CardInstanceId) -> Action {
    action(player, "counter", &[card, helped])
}

/// A Pass in the window of an attack (ADR-0037): it resolves the top item of the Stack.
fn window_pass(player: u32) -> Action {
    Action::Pass {
        player: PlayerId(player),
    }
}

/// The owner of a damaged Life card takes it: their Answer names their Leader (ADR-0091).
fn take(player: u32, leader: CardInstanceId) -> Action {
    Action::Answer {
        player: PlayerId(player),
        answer: Answer::Card(leader),
    }
}

/// The Actions of the Game, in order. Every one is accepted. Every attack opens the window `battle`
/// for its defender (ADR-0074), and the attack resolves in the Pass of the defender once the stack
/// above it is resolved: the attacker's own Pass resolves a block or a counter. A hit that moves a
/// Life card then asks its owner, who takes it every time (ADR-0091). Seat 0 takes the
/// Leader of seat 1 (life 5) down with five hits that each move a Life card to the hand and a sixth
/// that finds the Life area empty; on the way the `ember_ox` (power 6000) of seat 1 hits the Leader of
/// seat 0 despite a counter, the `ember_ox` with a given DON!! card is defeated by a given DON!! card
/// that decides the comparison, and the `glacier_elk` of seat 1 blocks an attack and is defeated in
/// the Character's place. The Seed and the script were found by a search over the real Leader Ruleset (not
/// committed: the script is the Game).
pub fn script() -> Vec<Action> {
    vec![
        // Before Turn 1: both Players keep their opening hands, seat 0 first.
        keep(0),
        keep(1),
        // Turn 1, seat 0 (1 DON!! card): nothing is played and no one attacks on a first Turn.
        pass(0),
        // Turn 2, seat 1: its own first Turn.
        pass(1),
        // Turn 3, seat 0: the Leader hits the Leader of seat 1, 5000 against 5000, a tie, which wins:
        // Life card 1 of 5 goes to the hand of seat 1 when seat 1 passes. Then a Character.
        attack(0, LEADER_0, LEADER_1),
        window_pass(1),
        take(1, LEADER_1),
        play(0, CHARACTER_A),
        pass(0),
        // Turn 4, seat 1: the `ember_ox`, power 6000.
        play(1, OX),
        pass(1),
        // Turn 5, seat 0: a second Character, a DON!! card to the first (4000 + 1000), and the
        // Leader and the first Character hit (Life cards 2 and 3 of 5).
        play(0, CHARACTER_B),
        give_don(0, DON_3, CHARACTER_A),
        attack(0, LEADER_0, LEADER_1),
        window_pass(1),
        take(1, LEADER_1),
        attack(0, CHARACTER_A, LEADER_1),
        window_pass(1),
        take(1, LEADER_1),
        pass(0),
        // Turn 6, seat 1: the `glacier_elk`, a blocker (5 of 6 DON!! cards), then the `ember_ox` hits
        // the Leader of seat 0, 6000 against 5000. Seat 0 counters with a `rune_scribe` (counter
        // 1000): its Pass resolves the counter, and 6000 against 5000 + 1000 is a tie, which wins
        // (Life card 1 of 4). The attack rests the `ember_ox`, and seat 1 gives it its last DON!!
        // card: `given_don_count` 1.
        play(1, ELK),
        attack(1, OX, LEADER_0),
        counter(0, COUNTER_CARD, LEADER_0),
        window_pass(1),
        window_pass(0),
        take(0, LEADER_0),
        give_don(1, DON_1, OX),
        pass(1),
        // Turn 7, seat 0: the Leader is given a DON!! card, 5000 + 1000 = 6000, which decides: 5000
        // alone would lose to the `ember_ox`'s 6000. Seat 1 does not block. The rested `ember_ox` is
        // K.O.'d and its given DON!! card returns to seat 1's cost area, rested. The first Character,
        // given a DON!! card, hits the Leader of seat 1, which blocks with the `glacier_elk`: the
        // target becomes the `glacier_elk`, 5000 against 5000, a tie, and it is K.O.'d. The second
        // Character hits the Leader of seat 1 (Life card 4 of 5).
        give_don(0, DON_0, LEADER_0),
        attack(0, LEADER_0, OX),
        window_pass(1),
        give_don(0, DON_2, CHARACTER_A),
        attack(0, CHARACTER_A, LEADER_1),
        block(1, ELK),
        window_pass(0),
        window_pass(1),
        attack(0, CHARACTER_B, LEADER_1),
        window_pass(1),
        take(1, LEADER_1),
        pass(0),
        // Turn 8, seat 1: Keeper Odran's ability, in the Main Phase: 2 DON!! cards are rested and
        // seat 1 draws a card (a Phase Activate, ADR-0076: nothing goes on the Stack).
        activate(1, LEADER_1, 0),
        pass(1),
        // Turn 9, seat 0: the Refresh Phase returned the given DON!! cards. The Leader hits the
        // Leader of seat 1 (Life card 5 of 5), then the first Character, given a DON!! card again,
        // hits it with its Life area empty: seat 1 loses by `life_out`, when it passes.
        attack(0, LEADER_0, LEADER_1),
        window_pass(1),
        take(1, LEADER_1),
        give_don(0, DON_2, CHARACTER_A),
        attack(0, CHARACTER_A, LEADER_1),
        window_pass(1),
    ]
}
