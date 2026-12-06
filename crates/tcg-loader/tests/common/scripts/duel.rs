//! The scripts of the two Duel Golden Games (ADR-0045, ADR-0052), defined once:
//! `duel_golden_game.rs` plays them against their snapshots and `golden_records.rs` against their
//! Golden Records (ADR-0055). Every item is used by both test binaries, so neither compiles dead
//! code.

use tcg_engine::declarative::{Action, Argument, CardInstanceId};
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::ActionId;

/// The name of the first Duel Golden Game: the stem of its snapshots and of its Golden Record.
pub const DIRECT_KILL_NAME: &str = "duel-direct-kill";

/// The Seed of the Duel Golden Game, found by a throwaway search: a goal-driven bot played the
/// shipped Duel decks over the Seeds 0..3000, in forty variants of its choices, each Game asking
/// for a two-tribute summon, then a tie, then damage from a higher DEF, then a kill by direct
/// attack, and the shortest Game that holds all four and ends by that kill was kept. The search is
/// not committed: the script is the Game.
pub const DIRECT_KILL_SEED: u64 = 226;

/// The cards of the script, in the Opening Position of `DIRECT_KILL_SEED` with the Duel sample
/// decks (no Leader: Deck A numbers its 40 cards from 0 in file order, Deck B from 40).
/// Seat 0's Quarry Bear (set, then a tribute), Pebble Golem (a tribute), Abyss Leviathan (the
/// two-tribute summon, level 7, ATK 2600) and Cinder Ogre (ATK 1700, the tie).
pub const QUARRY_BEAR_0: CardInstanceId = CardInstanceId(23);
pub const PEBBLE_GOLEM_0: CardInstanceId = CardInstanceId(9);
pub const ABYSS_LEVIATHAN_0: CardInstanceId = CardInstanceId(32);
pub const CINDER_OGRE_0: CardInstanceId = CardInstanceId(24);
/// Seat 1's Reed Stalker (ATK 900, the attacker of the higher DEF) and Cinder Ogre (ATK 1700, the
/// tie).
pub const REED_STALKER_1: CardInstanceId = CardInstanceId(45);
pub const CINDER_OGRE_1: CardInstanceId = CardInstanceId(63);

/// The name of the second Duel Golden Game.
pub const FLIP_AMBUSH_NAME: &str = "duel-flip-ambush";

/// The Seed of the second Duel Golden Game, found by a throwaway search: a goal-driven bot played
/// the shipped Duel decks over the Seeds 0..1000, in 96 variants of its weights, each Game asking
/// to set a flip monster face-down, to attack a face-down flip monster, to set `ambush_snare` and
/// to activate it in an attack's window, then to end by direct attacks; the shortest Game that
/// holds a face-down set, a flip by an attack that fires its flip effect and an attack that a trap
/// made Fizzle, and that ends, was kept (25 Actions). The search is not committed: the script is
/// the Game.
pub const FLIP_AMBUSH_SEED: u64 = 134;

/// The cards of the script, in the Opening Position of `FLIP_AMBUSH_SEED` with the Duel sample
/// decks. Seat 0's Burrow Mole (set face-down, attacked, then a tribute), Ambush Snare (set, then
/// activated), Ashen Minotaur (level 5, ATK 2000, the tribute summon and both direct attacks) and
/// Gale Hawk (ATK 1400, the attacker of the flip).
pub const BURROW_MOLE_0: CardInstanceId = CardInstanceId(13);
pub const AMBUSH_SNARE_0: CardInstanceId = CardInstanceId(0);
pub const ASHEN_MINOTAUR_0: CardInstanceId = CardInstanceId(26);
pub const GALE_HAWK_0: CardInstanceId = CardInstanceId(20);
/// Seat 1's Thorn Knight (ATK 1800, the attacker the snare sends away) and Lantern Seer (set
/// face-down, then flipped by the Gale Hawk's attack: its flip effect draws).
pub const THORN_KNIGHT_1: CardInstanceId = CardInstanceId(64);
pub const LANTERN_SEER_1: CardInstanceId = CardInstanceId(43);

fn action(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: PlayerId(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

pub fn attack(player: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    action(player, "attack", &[attacker, target])
}

pub fn set(player: u32, card: CardInstanceId) -> Action {
    action(player, "set_monster", &[card])
}

fn summon(player: u32, card: CardInstanceId) -> Action {
    action(player, "normal_summon", &[card])
}

fn to_battle(player: u32) -> Action {
    action(player, "to_battle", &[])
}

fn end_turn(player: u32) -> Action {
    action(player, "end_turn", &[])
}

pub fn tribute_summon_two(
    player: u32,
    card: CardInstanceId,
    tribute_1: CardInstanceId,
    tribute_2: CardInstanceId,
) -> Action {
    action(player, "tribute_summon_two", &[card, tribute_1, tribute_2])
}

pub fn direct_attack(player: u32, attacker: CardInstanceId) -> Action {
    action(player, "direct_attack", &[attacker])
}

/// The defender's Pass, which resolves the attack that was just pushed (ADR-0051).
pub fn pass(player: u32) -> Action {
    Action::Pass {
        player: PlayerId(player),
    }
}

fn set_trap(player: u32, card: CardInstanceId) -> Action {
    action(player, "set_trap", &[card])
}

fn tribute_summon_one(player: u32, card: CardInstanceId, tribute: CardInstanceId) -> Action {
    action(player, "tribute_summon_one", &[card, tribute])
}

/// The Activate of the first (and only) activated ability of `card`.
pub fn activate(player: u32, card: CardInstanceId) -> Action {
    Action::Activate {
        player: PlayerId(player),
        card,
        ability: 0,
    }
}

/// Every Turn that attacks goes to Battle first with `to_battle`. Seat 0 sets its Quarry Bear and
/// ends its Turn (it may not attack on the Game's first Turn), seat 1 goes to Battle and ends its
/// own without attacking. Seat 0 sets its Pebble Golem; seat 1 summons its Reed Stalker and
/// attacks the set Quarry Bear with it: ATK 900 against DEF 1100, so no monster is destroyed and
/// seat 1 loses the 200 difference. Seat 0 then summons its Abyss Leviathan with the Pebble Golem
/// and the Quarry Bear as tributes, attacks the Reed Stalker with it (seat 1 loses 1,700) and ends
/// its Turn. Seat 1 summons its Cinder Ogre; seat 0 summons its own and attacks the other with it:
/// ATK 1700 against ATK 1700, a tie that destroys both. Seat 1 has no monster left, so the Abyss
/// Leviathan attacks it directly for 2,600 and seat 1, at 2,100 Life Points, loses. Each attack is
/// answered by the other Player's Pass (no trap is set in this Game), which resolves it.
pub fn direct_kill_script() -> Vec<Action> {
    vec![
        set(0, QUARRY_BEAR_0),
        to_battle(0),
        end_turn(0),
        to_battle(1),
        end_turn(1),
        set(0, PEBBLE_GOLEM_0),
        to_battle(0),
        end_turn(0),
        summon(1, REED_STALKER_1),
        to_battle(1),
        attack(1, REED_STALKER_1, QUARRY_BEAR_0),
        pass(0),
        end_turn(1),
        tribute_summon_two(0, ABYSS_LEVIATHAN_0, PEBBLE_GOLEM_0, QUARRY_BEAR_0),
        to_battle(0),
        attack(0, ABYSS_LEVIATHAN_0, REED_STALKER_1),
        pass(1),
        end_turn(0),
        summon(1, CINDER_OGRE_1),
        end_turn(1),
        summon(0, CINDER_OGRE_0),
        to_battle(0),
        attack(0, CINDER_OGRE_0, CINDER_OGRE_1),
        pass(1),
        direct_attack(0, ABYSS_LEVIATHAN_0),
        pass(1),
    ]
}

/// Seat 0 sets its Burrow Mole face-down and its Ambush Snare, and ends its Turn. Seat 1 summons
/// its Thorn Knight and attacks the face-down Burrow Mole; seat 0 answers by activating the Snare
/// (it turns face-up, goes to the Graveyard as its cost and is pushed on the attack), seat 1 passes
/// and the Snare resolves, sending the Thorn Knight to the Graveyard, and seat 0 passes: the attack
/// Fizzles, the Mole still face-down. Seat 0 tributes the Mole for its Ashen Minotaur and attacks
/// directly (seat 1 goes from 4,000 to 2,000), then ends its Turn. Seat 1 sets its Lantern Seer
/// and ends its Turn; seat 0 summons its Gale Hawk and attacks the Seer with it: the Seer is turned
/// face-up, destroyed (ATK 1400 against DEF 800) and still draws a card, seat 1's flip effect. Seat
/// 0 then attacks directly with the Minotaur: seat 1 is at 0 Life Points and loses.
pub fn flip_ambush_script() -> Vec<Action> {
    vec![
        set(0, BURROW_MOLE_0),
        set_trap(0, AMBUSH_SNARE_0),
        to_battle(0),
        end_turn(0),
        summon(1, THORN_KNIGHT_1),
        to_battle(1),
        attack(1, THORN_KNIGHT_1, BURROW_MOLE_0),
        activate(0, AMBUSH_SNARE_0),
        pass(1),
        pass(0),
        end_turn(1),
        tribute_summon_one(0, ASHEN_MINOTAUR_0, BURROW_MOLE_0),
        to_battle(0),
        direct_attack(0, ASHEN_MINOTAUR_0),
        pass(1),
        end_turn(0),
        set(1, LANTERN_SEER_1),
        to_battle(1),
        end_turn(1),
        summon(0, GALE_HAWK_0),
        to_battle(0),
        attack(0, GALE_HAWK_0, LANTERN_SEER_1),
        pass(1),
        direct_attack(0, ASHEN_MINOTAUR_0),
        pass(1),
    ]
}
