//! The scripts of the two Effects Golden Games (ADR-0026, ADR-0035), defined once:
//! `effects_ruleset.rs` plays them against their snapshots and `golden_records.rs` against their
//! Golden Records (ADR-0055). Every item is used by both test binaries, so neither compiles dead
//! code.

use tcg_engine::declarative::{Action, Answer, Argument, CardInstanceId};
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::ActionId;

/// The name of the Leader-kill Golden Game: the stem of its snapshots and of its Golden Record.
pub const LEADER_KILL_NAME: &str = "effects-leader-kill";

/// The Seed of the Effects Leader-kill Golden Game (the Small Ruleset's has the same).
pub const LEADER_KILL_SEED: u64 = 9;

/// The cards of the Effects Ruleset's own Leader-kill script, in the Opening Position of Seed 9
/// with the Effects sample decks (Deck A numbers its main deck from 1 in file order, Deck B from
/// 62: seat 1's Leader is 61).
pub const EFFECTS_LEADER_1: CardInstanceId = CardInstanceId(61);
pub const EFFECTS_GOBLIN_0: CardInstanceId = CardInstanceId(1);
pub const EFFECTS_MOSS_0: CardInstanceId = CardInstanceId(7);
pub const EFFECTS_OTTER_0: CardInstanceId = CardInstanceId(13);
pub const EFFECTS_CAT_0: CardInstanceId = CardInstanceId(22);
pub const EFFECTS_LAMP_0: CardInstanceId = CardInstanceId(31);
pub const EFFECTS_DAWN_0: CardInstanceId = CardInstanceId(34);
pub const EFFECTS_BANNER_0: CardInstanceId = CardInstanceId(48);

/// The name of the pausing Golden Game.
pub const PAUSING_NAME: &str = "effects-pausing";

/// The Seed of the Effects pausing Golden Game, found by a search over the Seeds that played a
/// scripted bot at the shipped Effects decks and kept the shortest Game that holds the three
/// Choices below and ends. The search is not committed: the script is the Game.
pub const PAUSING_SEED: u64 = 204;

/// The cards of the pausing Golden Game's script: their Card Instance Ids in the Opening Position of
/// Seed 204 with the shipped Effects decks (Deck A numbers its main deck from 1 in file order,
/// Deck B from 62, so seat 1's Leader is 61). The number in a name is the card's position among
/// the copies of its definition in its deck.
pub const PAUSING_LEADER_0: CardInstanceId = CardInstanceId(0);
pub const PAUSING_GOBLIN_0: CardInstanceId = CardInstanceId(1);
pub const PAUSING_GOBLIN_3: CardInstanceId = CardInstanceId(4);
pub const PAUSING_OWL_0: CardInstanceId = CardInstanceId(11);
pub const PAUSING_OTTER_0: CardInstanceId = CardInstanceId(13);
pub const PAUSING_GOLEM_3: CardInstanceId = CardInstanceId(20);
pub const PAUSING_CAT_1: CardInstanceId = CardInstanceId(22);
pub const PAUSING_DAWN_1: CardInstanceId = CardInstanceId(34);
pub const PAUSING_LEADER_1: CardInstanceId = CardInstanceId(61);
pub const PAUSING_HOUND_0: CardInstanceId = CardInstanceId(66);
pub const PAUSING_VINE_1: CardInstanceId = CardInstanceId(83);
pub const PAUSING_LEECH_1: CardInstanceId = CardInstanceId(85);

fn action(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: PlayerId(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

/// Ends the Turn of `player`.
fn pass(player: u32) -> Action {
    action(player, "pass_turn", &[])
}

pub fn play(player: u32, card: CardInstanceId) -> Action {
    action(player, "play_creature", &[card])
}

fn attack(player: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    action(player, "attack", &[attacker, target])
}

fn answer(player: u32, answer: Answer) -> Action {
    Action::Answer {
        player: PlayerId(player),
        answer,
    }
}

/// Seat 0 races seat 1's Leader (life 6) with the Effects sample decks while seat 1 only passes.
/// Playing the Lamp Keeper is a trigger resolution (its `enter` trigger draws a card), and the
/// Banner Bearer, an aura, is in the field when the last four attacks land.
pub fn leader_kill_script() -> Vec<Action> {
    vec![
        play(0, EFFECTS_GOBLIN_0),
        play(0, EFFECTS_MOSS_0),
        pass(0),
        pass(1),
        play(0, EFFECTS_OTTER_0),
        play(0, EFFECTS_DAWN_0),
        attack(0, EFFECTS_GOBLIN_0, EFFECTS_LEADER_1),
        attack(0, EFFECTS_MOSS_0, EFFECTS_LEADER_1),
        pass(0),
        pass(1),
        play(0, EFFECTS_LAMP_0),
        play(0, EFFECTS_BANNER_0),
        play(0, EFFECTS_CAT_0),
        attack(0, EFFECTS_GOBLIN_0, EFFECTS_LEADER_1),
        attack(0, EFFECTS_MOSS_0, EFFECTS_LEADER_1),
        attack(0, EFFECTS_OTTER_0, EFFECTS_LEADER_1),
        attack(0, EFFECTS_DAWN_0, EFFECTS_LEADER_1),
    ]
}

/// The pausing Golden Game: the Effects sample decks and Seed 204, 23 Actions, with the three kinds
/// of Choice in it, each answered through `Action::Answer`:
///
/// - `curious_owl`, an Option Choice of seat 0, answered with option 0 (draw);
/// - `mind_leech`, played by seat 1, a Card Choice decided by its opponent, seat 0, who moves its
///   own `goblin_scout` to its trash;
/// - `snare_vine`, played by seat 1 while seat 0 has creatures in the field, a Card Choice decided
///   by its controller, who taps seat 0's first `goblin_scout`.
///
/// Seat 0 then kills seat 1's Leader (life 6) with four attackers in the last Turn.
pub fn pausing_script() -> Vec<Action> {
    vec![
        // Turn 1, seat 0: `curious_owl` pauses for its Option Choice.
        play(0, PAUSING_OWL_0),
        answer(0, Answer::Option(0)),
        play(0, PAUSING_GOBLIN_0),
        pass(0),
        // Turn 2, seat 1: `mind_leech` pauses for seat 0, the opponent, to choose a creature of
        // its own hand.
        play(1, PAUSING_LEECH_1),
        answer(0, Answer::Card(PAUSING_GOBLIN_3)),
        pass(1),
        // Turn 3, seat 0.
        play(0, PAUSING_OTTER_0),
        play(0, PAUSING_DAWN_1),
        attack(0, PAUSING_GOBLIN_0, PAUSING_LEADER_1),
        attack(0, PAUSING_OWL_0, PAUSING_LEADER_1),
        pass(0),
        // Turn 4, seat 1: `snare_vine` pauses for its controller, who taps a creature in seat 0's
        // field.
        play(1, PAUSING_VINE_1),
        answer(1, Answer::Card(PAUSING_GOBLIN_0)),
        play(1, PAUSING_HOUND_0),
        attack(1, PAUSING_LEECH_1, PAUSING_LEADER_0),
        pass(1),
        // Turn 5, seat 0: the last attacks land on seat 1's Leader.
        play(0, PAUSING_GOLEM_3),
        play(0, PAUSING_CAT_1),
        attack(0, PAUSING_GOBLIN_0, PAUSING_LEADER_1),
        attack(0, PAUSING_OWL_0, PAUSING_LEADER_1),
        attack(0, PAUSING_OTTER_0, PAUSING_LEADER_1),
        attack(0, PAUSING_DAWN_1, PAUSING_LEADER_1),
    ]
}
