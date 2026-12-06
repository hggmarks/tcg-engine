//! The script of the Effects Golden Game `effects-aura-combat` (ADR-0026), defined once, with the
//! test cards and the deck it is played with: `set_modifiers.rs` plays it against its snapshot and
//! `golden_records.rs` against its Golden Record (ADR-0055). Its Actions depend on the Opening
//! Position of its Seed (a script reads the cards it needs from the hands), so `script` takes it.
//! Every item is used by both test binaries, so neither compiles dead code.

use tcg_engine::declarative::{Action, Argument, CardInstanceId, GameState};
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::{ActionId, ZoneId};

/// The name of the Golden Game: the stem of its snapshot and of its Golden Record.
pub const NAME: &str = "effects-aura-combat";

/// The Seed of the golden Game: seat 0 has two `goblin_scout` and a `banner_bearer` in its opening
/// hand and seat 1 a `moss_sprite`.
pub const SEED: u64 = 244;

/// The first line of the Golden Snapshot of the Game and what follows it up to the creation trace.
pub fn header() -> String {
    format!(
        "# {NAME} | seed {SEED} | seat 0 deck of the aura tests, seat 1 the same with a frail leader\n== creation\n"
    )
}

/// The cards only these tests need, appended to the text of the real catalog.
pub const TEST_CARDS: &str = "
  - { id: pit_brute, type: creature, fields: { name: \"Pit Brute\", cost: 2, power: 4 } }
  - { id: proud_recruit, type: creature, fields: { name: \"Proud Recruit\", cost: 1, power: 2 }, effects: [ { on: { enter: field }, if: { gte: [ { ref: self.power }, 3 ] }, do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ] } ] }
  - { id: titan_aura, type: creature, fields: { name: \"Titan Aura\", cost: 1, power: 0 }, effects: [ { while: true, scope: { zone: field, card_type: creature }, modify: { field: power, amount: 9223372036854775807 } } ] }
  - { id: drill_sergeant, type: creature, fields: { name: \"Drill Sergeant\", cost: 1, power: 1 }, effects: [ { while: { eq: [ { ref: self.tapped }, true ] }, scope: { zone: field, card_type: creature }, modify: { field: power, amount: 1 } } ] }
  - { id: tithe_collector, type: creature, fields: { name: \"Tithe Collector\", cost: 1, power: 1 }, effects: [ { while: true, scope: { zone: hand, card_type: creature }, modify: { field: cost, amount: -1 } } ] }
  - { id: proud_aura, type: creature, fields: { name: \"Proud Aura\", cost: 1, power: 2 }, effects: [ { while: true, scope: { zone: field, card_type: creature, include_self: true }, modify: { field: power, amount: 1 } }, { on: { enter: field }, if: { gte: [ { ref: self.power }, 3 ] }, do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ] } ] }
  - { id: exit_aura, type: creature, fields: { name: \"Exit Aura\", cost: 1, power: 2 }, effects: [ { while: true, scope: { zone: field, card_type: creature, include_self: true }, modify: { field: power, amount: 1 } }, { on: { enter: trash }, if: { gte: [ { ref: self.power }, 3 ] }, do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ] } ] }
  - { id: frail_leader, type: leader, fields: { name: \"Frail Leader\", power: 2, life: 1 } }
";

/// The deck of a seat: 1 Leader, 50 creatures (at most 4 of each), 10 mana.
pub fn deck_yaml(leader: &str) -> String {
    format!(
        "
inputs:
  - input: leader
    cards:
      - {{ card: {leader}, count: 1 }}
  - input: main_deck
    cards:
      - {{ card: banner_bearer, count: 4 }}
      - {{ card: dread_herald, count: 4 }}
      - {{ card: rally_captain, count: 4 }}
      - {{ card: battle_veteran, count: 4 }}
      - {{ card: goblin_scout, count: 4 }}
      - {{ card: moss_sprite, count: 4 }}
      - {{ card: river_otter, count: 4 }}
      - {{ card: ember_hound, count: 1 }}
      - {{ card: pit_brute, count: 3 }}
      - {{ card: proud_recruit, count: 4 }}
      - {{ card: titan_aura, count: 3 }}
      - {{ card: drill_sergeant, count: 4 }}
      - {{ card: tithe_collector, count: 4 }}
      - {{ card: proud_aura, count: 3 }}
  - input: mana_deck
    cards:
      - {{ card: mana, count: 10 }}
"
    )
}

/// The cards of `player`'s `zone` whose Card Definition is `definition`, in stored order.
pub fn find_all(
    state: &GameState,
    player: u32,
    zone_id: &str,
    definition: &str,
) -> Vec<CardInstanceId> {
    state
        .zone(PlayerId(player), &ZoneId::new(zone_id))
        .expect("the zone exists")
        .iter()
        .copied()
        .filter(|&card| {
            state
                .card(card)
                .is_some_and(|instance| instance.definition().as_str() == definition)
        })
        .collect()
}

/// The first card of `player`'s `zone` whose Card Definition is `definition`.
pub fn find(state: &GameState, player: u32, zone_id: &str, definition: &str) -> CardInstanceId {
    *find_all(state, player, zone_id, definition)
        .first()
        .unwrap_or_else(|| panic!("seat {player} has no `{definition}` in `{zone_id}`"))
}

/// The first and the second card of `player`'s `zone` whose Card Definition is `definition`.
pub fn find_two(
    state: &GameState,
    player: u32,
    zone_id: &str,
    definition: &str,
) -> (CardInstanceId, CardInstanceId) {
    match find_all(state, player, zone_id, definition)[..] {
        [first, second, ..] => (first, second),
        _ => panic!("seat {player} has fewer than two `{definition}` in `{zone_id}`"),
    }
}

pub fn action(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: PlayerId(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

pub fn play(player: u32, card: CardInstanceId) -> Action {
    action(player, "play_creature", &[card])
}

pub fn pass(player: u32) -> Action {
    action(player, "pass_turn", &[])
}

pub fn attack(player: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    action(player, "attack", &[attacker, target])
}

pub fn script(
    opening: &GameState,
) -> (
    Vec<Action>,
    CardInstanceId,
    CardInstanceId,
    CardInstanceId,
    CardInstanceId,
) {
    let banner = find(opening, 0, "hand", "banner_bearer");
    let (first, second) = find_two(opening, 0, "hand", "goblin_scout");
    let moss = find(opening, 1, "hand", "moss_sprite");
    let leader_0 = find(opening, 0, "leader_zone", "captain_ardel");
    let leader_1 = find(opening, 1, "leader_zone", "frail_leader");
    let script = vec![
        play(0, banner),
        pass(0),
        play(1, moss),
        pass(1),
        play(0, first),
        play(0, second),
        pass(0),
        attack(1, moss, leader_0),
        pass(1),
        attack(0, first, moss),
        attack(0, second, leader_1),
    ];
    (script, moss, first, second, leader_1)
}
