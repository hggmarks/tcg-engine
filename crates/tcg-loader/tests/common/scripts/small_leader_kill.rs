//! The script of the Small Ruleset's Leader-kill Golden Game (ADR-0017), defined once:
//! `small_ruleset_end_to_end.rs` and `effects_ruleset.rs` play it against their snapshots and
//! `golden_records.rs` against its Golden Record (ADR-0055). Every item is used by all three test
//! binaries, so none compiles dead code.

use tcg_engine::declarative::{Action, Argument, CardInstanceId};
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::ActionId;

/// The name of the Golden Game: the stem of its snapshot and of its Golden Record.
pub const NAME: &str = "small-leader-kill";

/// The Seed of the Leader-kill Golden Game. With it seat 0 opens with `goblin_scout` (1, cost 1,
/// power 1), `river_otter` (13, cost 2, power 3), `moss_sprite` (7, cost 1, power 2),
/// `thorn_boar` (35, cost 4, power 4) and `ash_drake`; it draws `thorn_boar` (34) on Turn 3,
/// `wind_hawk` (31) on Turn 5 and `shadow_cat` on Turn 7. Seat 1 opens with `moss_sprite` (63),
/// `sun_knight`, `stone_golem` (75), `river_otter` (72) and `ash_drake`; it draws `iron_guard`
/// (85) on Turn 2, `wind_hawk` (88) on Turn 4 and `shadow_cat` (80) on Turn 6.
pub const SEED: u64 = 9;

pub const LEADER_0: CardInstanceId = CardInstanceId(0);
pub const LEADER_1: CardInstanceId = CardInstanceId(61);
pub const GOBLIN_0: CardInstanceId = CardInstanceId(1);
pub const MOSS_0: CardInstanceId = CardInstanceId(7);
pub const OTTER_0: CardInstanceId = CardInstanceId(13);
pub const HAWK_0: CardInstanceId = CardInstanceId(31);
pub const BOAR_0: CardInstanceId = CardInstanceId(35);
pub const MOSS_1: CardInstanceId = CardInstanceId(63);
pub const OTTER_1: CardInstanceId = CardInstanceId(72);
pub const GOLEM_1: CardInstanceId = CardInstanceId(75);
pub const CAT_1: CardInstanceId = CardInstanceId(80);
pub const GUARD_1: CardInstanceId = CardInstanceId(85);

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

/// Seat 0 races seat 1's Leader (life 6) and seat 1 answers; the script is read turn by turn.
pub fn script() -> Vec<Action> {
    vec![
        // Turn 1, seat 0 (2 mana): two creatures.
        play(0, MOSS_0),
        play(0, GOBLIN_0),
        pass(0),
        // Turn 2, seat 1 (2 mana): `river_otter`.
        play(1, OTTER_1),
        pass(1),
        // Turn 3, seat 0 (4 mana): both creatures hit the Leader of seat 1 (6 to 4); then another
        // creature.
        attack(0, MOSS_0, LEADER_1),
        attack(0, GOBLIN_0, LEADER_1),
        play(0, OTTER_0),
        pass(0),
        // Turn 4, seat 1 (4 mana): its otter (power 3) kills the tapped moss sprite (power 2); then
        // two creatures.
        attack(1, OTTER_1, MOSS_0),
        play(1, GOLEM_1),
        play(1, MOSS_1),
        pass(1),
        // Turn 5, seat 0 (6 mana): the goblin (power 1) attacks the tapped otter (power 3) and
        // only taps; the otter hits the Leader (4 to 3); then two creatures.
        attack(0, GOBLIN_0, OTTER_1),
        attack(0, OTTER_0, LEADER_1),
        play(0, BOAR_0),
        play(0, HAWK_0),
        pass(0),
        // Turn 6, seat 1 (6 mana): the otter kills the tapped otter of seat 0, and two creatures
        // hit the Leader of seat 0 (5 to 3); then two creatures.
        attack(1, OTTER_1, OTTER_0),
        attack(1, GOLEM_1, LEADER_0),
        attack(1, MOSS_1, LEADER_0),
        play(1, CAT_1),
        play(1, GUARD_1),
        pass(1),
        // Turn 7, seat 0: three ready creatures take the Leader of seat 1 from 3 to 0.
        attack(0, GOBLIN_0, LEADER_1),
        attack(0, BOAR_0, LEADER_1),
        attack(0, HAWK_0, LEADER_1),
    ]
}
