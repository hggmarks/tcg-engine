//! Acceptance tests for ticket #100: the Duel Golden Game (ADR-0045), a scripted Game on the real
//! Duel Ruleset, its real catalog and its real sample decks that holds a two-tribute summon, a tie,
//! damage to an attacker's owner from a higher DEF and a kill by direct attack. Its Event Trace
//! snapshot (ADR-0017) and the snapshot as each Player observed it (ADR-0031) change only by the
//! ignored test `regenerate_duel_golden_snapshots`, never by a normal run. Regenerated for the Duel
//! Ruleset v4 (ADR-0049), whose sets are face-down: the script is unchanged, and the snapshots show
//! the two sets as `CardMovedFaceDown` and the Concealed Card the opponent sees, and the attack on
//! the set Quarry Bear as a turn face-up before the comparison. Regenerated for the Duel Ruleset v5
//! (ADR-0050): the script and the two observed snapshots are unchanged, and only the `CardCreated`
//! lines of the cards the sample-deck swaps replaced differ in the Event Trace snapshot. Regenerated
//! for the Duel Ruleset v6 (ADR-0051): an attack only pushes, so the script has the defender's `Pass`
//! after each of its four attacks, and the snapshots show each push and the resolution of its item;
//! the cards and the Seed are unchanged, and the observed snapshots differ only in the cards the
//! swaps replaced and in the pushes and passes.
//!
//! Ticket #114 (ADR-0052) adds the second Duel Golden Game, `duel-flip-ambush` (Seed 134, 25 Actions):
//! a face-down set, a flip by an attack that fires a flip effect, and a trap that destroys the
//! attacker, with its own three snapshots, key-Event test, replay test and ignored regenerator,
//! `regenerate_duel_flip_ambush_golden_snapshots`. `duel-direct-kill` and its regenerator are kept
//! as they were.

mod common;

use common::golden::{
    action, assert_matches_snapshot, assert_replaying_the_record_reproduces, attack, decks,
    play_game, render, render_observed, GoldenGame, Played,
};
use tcg_engine::card_catalog::CardId;
use tcg_engine::declarative::{
    Action, BoundCard, CardInstanceId, DeclarativeRuleset, Event, ObservedEvent,
    ObservedTransition, StackItem, StackSource, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, CardTypeId, Face, FieldValue, ParamName, PlayerStateId, StateName, ZoneId,
};
use tcg_loader::{load_card_catalog, load_ruleset_definition};

const DUEL_RULESET: &str = include_str!("../../../rulesets/duel-ruleset/duel-ruleset.yaml");
const DUEL_CATALOG: &str = include_str!("../../../rulesets/duel-ruleset/duel-catalog.yaml");
const DUEL_DECK_A: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-a.yaml");
const DUEL_DECK_B: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-b.yaml");

const DIRECT_KILL_SNAPSHOT: &str = include_str!("golden/duel-direct-kill.trace");
const DIRECT_KILL_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/golden/duel-direct-kill.trace"
);
const DIRECT_KILL_OBSERVED_SNAPSHOTS: [&str; 2] = [
    include_str!("golden/duel-direct-kill.observed-by-player-0.trace"),
    include_str!("golden/duel-direct-kill.observed-by-player-1.trace"),
];
const DIRECT_KILL_OBSERVED_PATHS: [&str; 2] = [
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/duel-direct-kill.observed-by-player-0.trace"
    ),
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/duel-direct-kill.observed-by-player-1.trace"
    ),
];
const REGENERATE_DIRECT_KILL_COMMAND: &str =
    "cargo test -p tcg-loader --test duel_golden_game -- --ignored regenerate_duel_golden_snapshots";

/// The Seed of the Duel Golden Game, found by a throwaway search: a goal-driven bot played the
/// shipped Duel decks over the Seeds 0..3000, in forty variants of its choices, each Game asking
/// for a two-tribute summon, then a tie, then damage from a higher DEF, then a kill by direct
/// attack, and the shortest Game that holds all four and ends by that kill was kept. The search is
/// not committed: the script is the Game.
const DIRECT_KILL_SEED: u64 = 226;

/// The cards of the script, in the Opening Position of `DIRECT_KILL_SEED` with the Duel sample
/// decks (no Leader: Deck A numbers its 40 cards from 0 in file order, Deck B from 40).
/// Seat 0's Quarry Bear (set, then a tribute), Pebble Golem (a tribute), Abyss Leviathan (the
/// two-tribute summon, level 7, ATK 2600) and Cinder Ogre (ATK 1700, the tie).
const QUARRY_BEAR_0: CardInstanceId = CardInstanceId(23);
const PEBBLE_GOLEM_0: CardInstanceId = CardInstanceId(9);
const ABYSS_LEVIATHAN_0: CardInstanceId = CardInstanceId(32);
const CINDER_OGRE_0: CardInstanceId = CardInstanceId(24);
/// Seat 1's Reed Stalker (ATK 900, the attacker of the higher DEF) and Cinder Ogre (ATK 1700, the
/// tie).
const REED_STALKER_1: CardInstanceId = CardInstanceId(45);
const CINDER_OGRE_1: CardInstanceId = CardInstanceId(63);

fn duel() -> DeclarativeRuleset {
    let definition = load_ruleset_definition(DUEL_RULESET).expect("the Duel Ruleset loads");
    let catalog = load_card_catalog(&definition, DUEL_CATALOG).expect("the catalog loads");
    DeclarativeRuleset::new(definition, catalog)
}

fn duel_decks(ruleset: &DeclarativeRuleset) -> Vec<tcg_engine::deck_list::DeckList> {
    decks(ruleset, [DUEL_DECK_A, DUEL_DECK_B])
}

fn set(player: u32, card: CardInstanceId) -> Action {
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

fn tribute_summon_two(
    player: u32,
    card: CardInstanceId,
    tribute_1: CardInstanceId,
    tribute_2: CardInstanceId,
) -> Action {
    action(player, "tribute_summon_two", &[card, tribute_1, tribute_2])
}

fn direct_attack(player: u32, attacker: CardInstanceId) -> Action {
    action(player, "direct_attack", &[attacker])
}

/// The defender's Pass, which resolves the attack that was just pushed (ADR-0051).
fn pass(player: u32) -> Action {
    Action::Pass {
        player: PlayerId(player),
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
fn duel_direct_kill_script() -> Vec<Action> {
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

/// The Duel Golden Game: the Duel sample decks, `DIRECT_KILL_SEED`.
fn duel_direct_kill() -> GoldenGame {
    GoldenGame {
        name: "duel-direct-kill",
        seed: DIRECT_KILL_SEED,
        script: duel_direct_kill_script(),
    }
}

fn play_duel_direct_kill() -> Played {
    let ruleset = duel();
    play_game(&ruleset, &duel_decks(&ruleset), &duel_direct_kill())
}

fn render_duel_observed(game: &GoldenGame, seat: u32) -> String {
    let ruleset = duel();
    render_observed(&ruleset, &duel_decks(&ruleset), game, seat)
}

#[test]
fn the_duel_direct_kill_golden_game_matches_its_snapshot() {
    let played = play_duel_direct_kill();
    assert_eq!(played.steps.len(), duel_direct_kill_script().len());
    assert_matches_snapshot(
        "duel-direct-kill",
        DIRECT_KILL_SNAPSHOT,
        &render(&played),
        REGENERATE_DIRECT_KILL_COMMAND,
    );
}

#[test]
fn the_duel_direct_kill_golden_game_as_observed_by_each_player_matches_its_snapshot() {
    let game = duel_direct_kill();
    let observed: Vec<String> = (0..2)
        .map(|seat| render_duel_observed(&game, seat))
        .collect();
    for (seat, (actual, snapshot)) in observed
        .iter()
        .zip(DIRECT_KILL_OBSERVED_SNAPSHOTS)
        .enumerate()
    {
        assert_matches_snapshot(
            &format!("duel-direct-kill as observed by player {seat}"),
            snapshot,
            actual,
            REGENERATE_DIRECT_KILL_COMMAND,
        );
    }
    // The two Players do not see the same Game: what each observed differs (their hands).
    assert_ne!(
        DIRECT_KILL_OBSERVED_SNAPSHOTS[0],
        DIRECT_KILL_OBSERVED_SNAPSHOTS[1]
    );
}

/// The Events of the script's Action `action`, which must be in the script exactly once.
fn events_of<'a>(played: &'a Played, wanted: &Action) -> &'a [Event] {
    let mut found = played
        .steps
        .iter()
        .filter(|(taken, _)| taken == wanted)
        .map(|(_, events)| events.as_slice());
    let events = found.next().expect("the script holds the Action");
    assert!(found.next().is_none(), "the script holds the Action once");
    events
}

/// The Events of the resolution of the attack `wanted`, which must be in the script exactly once:
/// the trace of the Pass right after it, without its first Event, the `ItemResolved` of the attack
/// (an attack only pushes, ADR-0051).
fn resolution_of<'a>(played: &'a Played, wanted: &Action) -> &'a [Event] {
    let pushed = played
        .steps
        .iter()
        .position(|(taken, _)| taken == wanted)
        .expect("the script holds the attack");
    let (pass, events) = &played.steps[pushed + 1];
    assert!(
        matches!(pass, Action::Pass { .. }),
        "a Pass follows the attack"
    );
    let Some((Event::ItemResolved { item }, rest)) = events.split_first() else {
        panic!("a Pass starts with ItemResolved: {events:?}");
    };
    assert!(
        matches!(&item.source, StackSource::Action(id) if id.as_str() == "attack" || id.as_str() == "direct_attack"),
        "the Pass resolves the attack: {item:?}"
    );
    rest
}

fn moved(card: CardInstanceId, player: u32, from: &str, to: &str) -> Event {
    Event::CardMoved {
        card,
        player: PlayerId(player),
        from: ZoneId::new(from),
        to: ZoneId::new(to),
    }
}

fn life_points(player: u32, value: i64) -> Event {
    Event::PlayerStateChanged {
        player: PlayerId(player),
        state: PlayerStateId::new("life_points"),
        value: FieldValue::Int(value),
    }
}

fn attacked(card: CardInstanceId) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("attacked"),
        value: FieldValue::Bool(true),
    }
}

/// The key Events of the Game, asserted outside the snapshot, so a script edit that stops short
/// of the two-tribute summon, of the tie, of the damage from a higher DEF or of the kill by direct
/// attack is caught here and not only by a diff.
#[test]
fn the_duel_direct_kill_golden_game_holds_a_two_tribute_summon_a_tie_damage_from_a_higher_def_and_a_kill_by_direct_attack(
) {
    let played = play_duel_direct_kill();

    // A summon with two tributes: both tributes go to the Graveyard as the cost, in parameter
    // order, then the Abyss Leviathan goes from the hand to the Monster Zone.
    let events = events_of(
        &played,
        &tribute_summon_two(0, ABYSS_LEVIATHAN_0, PEBBLE_GOLEM_0, QUARRY_BEAR_0),
    );
    let position = |wanted: &Event| {
        events
            .iter()
            .position(|event| event == wanted)
            .unwrap_or_else(|| panic!("the summon's trace holds {wanted:?}: {events:?}"))
    };
    let first_tribute = position(&moved(PEBBLE_GOLEM_0, 0, "monster_zone", "graveyard"));
    let second_tribute = position(&moved(QUARRY_BEAR_0, 0, "monster_zone", "graveyard"));
    let summoned = position(&moved(ABYSS_LEVIATHAN_0, 0, "hand", "monster_zone"));
    assert!(
        first_tribute < second_tribute && second_tribute < summoned,
        "the tributes are the cost, paid before the summon: {events:?}"
    );

    // A set puts the monster face-down in one Event: the Quarry Bear, in the first Action.
    let events = events_of(&played, &set(0, QUARRY_BEAR_0));
    assert_eq!(
        events.first(),
        Some(&Event::CardMovedFaceDown {
            card: QUARRY_BEAR_0,
            player: PlayerId(0),
            from: ZoneId::new("hand"),
            to: ZoneId::new("monster_zone"),
        })
    );

    // Damage to the attacker's owner from a higher DEF: the Reed Stalker (ATK 900) attacks the
    // set Quarry Bear (DEF 1100), which is turned face-up first (ADR-0049); no card moves, and
    // seat 1 alone loses the 200 difference.
    let events = resolution_of(&played, &attack(1, REED_STALKER_1, QUARRY_BEAR_0));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Event::CardMoved { .. })),
        "no card moves when the attacker's ATK is below the target's DEF: {events:?}"
    );
    assert_eq!(
        events,
        [
            attacked(REED_STALKER_1),
            Event::CardTurned {
                card: QUARRY_BEAR_0,
                face: Face::Up,
            },
            life_points(1, 3800)
        ],
        "seat 1 goes from 4000 to 3800 Life Points"
    );

    // A tie: ATK 1700 against ATK 1700 sends the target and then the attacker to the Graveyard,
    // and no Player loses Life Points.
    let events = resolution_of(&played, &attack(0, CINDER_OGRE_0, CINDER_OGRE_1));
    assert_eq!(
        events,
        [
            attacked(CINDER_OGRE_0),
            moved(CINDER_OGRE_1, 1, "monster_zone", "graveyard"),
            moved(CINDER_OGRE_0, 0, "monster_zone", "graveyard"),
        ],
        "a tie destroys the target and then the attacker, and costs neither Player Life Points"
    );

    // A kill by direct attack: the Pass that resolves the last attack takes seat 1 from 2,100 Life
    // Points to -500 and ends the Game with one Loss, seat 1's, for `life_out`.
    let (last_action, last_events) = played.steps.last().expect("the script has Actions");
    assert_eq!(*last_action, pass(1));
    let events = resolution_of(&played, &direct_attack(0, ABYSS_LEVIATHAN_0));
    assert_eq!(events, &last_events[1..]);
    assert_eq!(
        events[..events.len() - 1],
        [attacked(ABYSS_LEVIATHAN_0), life_points(1, -500)],
        "seat 1 is at 2,100 Life Points before the direct attack, so its 2,600 ATK kills"
    );
    let Some(Event::GameEnded { losses }) = events.last() else {
        panic!("the last Action ends the Game: {events:?}");
    };
    assert_eq!(losses.len(), 1, "one Loss: {losses:?}");
    assert_eq!(losses[0].player, PlayerId(1));
    assert_eq!(losses[0].reason.as_str(), "life_out");
    let outcome = played
        .final_state
        .outcome()
        .expect("the Duel Golden Game ends the Game");
    assert_eq!(outcome.winners(), [PlayerId(0)]);

    // It is the only Action that ends the Game, and the only direct attack.
    assert_eq!(
        played
            .steps
            .iter()
            .filter(|(_, events)| events
                .iter()
                .any(|event| matches!(event, Event::GameEnded { .. })))
            .count(),
        1
    );
    assert_eq!(
        played
            .steps
            .iter()
            .filter(|(taken, _)| matches!(taken, Action::Declared { action, .. } if action.as_str() == "direct_attack"))
            .count(),
        1
    );
}

#[test]
fn replaying_the_duel_direct_kill_golden_game_reproduces_it() {
    let ruleset = duel();
    let decks = duel_decks(&ruleset);
    assert_replaying_the_record_reproduces(&ruleset, &decks, &duel_direct_kill());
}

/// Rewrites the three snapshots of the Duel Golden Game: the Event Trace and the two observed
/// ones. Run it on purpose, and read the diff before committing it. It does not touch the Small,
/// Effects or Response files.
#[test]
#[ignore = "deliberate update: rewrites the Duel golden snapshots"]
fn regenerate_duel_golden_snapshots() {
    std::fs::write(DIRECT_KILL_PATH, render(&play_duel_direct_kill()))
        .expect("the Duel snapshot is written");
    for (seat, path) in DIRECT_KILL_OBSERVED_PATHS.iter().enumerate() {
        let seat = u32::try_from(seat).expect("a seat");
        std::fs::write(path, render_duel_observed(&duel_direct_kill(), seat))
            .expect("the observed Duel snapshot is written");
    }
}

// ---- The second Duel Golden Game: `duel-flip-ambush` (ticket #114, ADR-0052)

const FLIP_AMBUSH_SNAPSHOT: &str = include_str!("golden/duel-flip-ambush.trace");
const FLIP_AMBUSH_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/golden/duel-flip-ambush.trace"
);
const FLIP_AMBUSH_OBSERVED_SNAPSHOTS: [&str; 2] = [
    include_str!("golden/duel-flip-ambush.observed-by-player-0.trace"),
    include_str!("golden/duel-flip-ambush.observed-by-player-1.trace"),
];
const FLIP_AMBUSH_OBSERVED_PATHS: [&str; 2] = [
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/duel-flip-ambush.observed-by-player-0.trace"
    ),
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/duel-flip-ambush.observed-by-player-1.trace"
    ),
];
const REGENERATE_FLIP_AMBUSH_COMMAND: &str = "cargo test -p tcg-loader --test duel_golden_game -- --ignored regenerate_duel_flip_ambush_golden_snapshots";

/// The Seed of the second Duel Golden Game, found by a throwaway search: a goal-driven bot played
/// the shipped Duel decks over the Seeds 0..1000, in 96 variants of its weights, each Game asking
/// to set a flip monster face-down, to attack a face-down flip monster, to set `ambush_snare` and
/// to activate it in an attack's window, then to end by direct attacks; the shortest Game that
/// holds a face-down set, a flip by an attack that fires its flip effect and an attack that a trap
/// made Fizzle, and that ends, was kept (25 Actions). The search is not committed: the script is
/// the Game.
const FLIP_AMBUSH_SEED: u64 = 134;

/// The cards of the script, in the Opening Position of `FLIP_AMBUSH_SEED` with the Duel sample
/// decks. Seat 0's Burrow Mole (set face-down, attacked, then a tribute), Ambush Snare (set, then
/// activated), Ashen Minotaur (level 5, ATK 2000, the tribute summon and both direct attacks) and
/// Gale Hawk (ATK 1400, the attacker of the flip).
const BURROW_MOLE_0: CardInstanceId = CardInstanceId(13);
const AMBUSH_SNARE_0: CardInstanceId = CardInstanceId(0);
const ASHEN_MINOTAUR_0: CardInstanceId = CardInstanceId(26);
const GALE_HAWK_0: CardInstanceId = CardInstanceId(20);
/// Seat 1's Thorn Knight (ATK 1800, the attacker the snare sends away) and Lantern Seer (set
/// face-down, then flipped by the Gale Hawk's attack: its flip effect draws).
const THORN_KNIGHT_1: CardInstanceId = CardInstanceId(64);
const LANTERN_SEER_1: CardInstanceId = CardInstanceId(43);

/// The card seat 1 draws from the top of its deck when the Lantern Seer's flip effect runs (the
/// Seed's shuffle decides it).
const TOP_OF_SEAT_1_DECK: CardInstanceId = CardInstanceId(49);

fn set_trap(player: u32, card: CardInstanceId) -> Action {
    action(player, "set_trap", &[card])
}

fn tribute_summon_one(player: u32, card: CardInstanceId, tribute: CardInstanceId) -> Action {
    action(player, "tribute_summon_one", &[card, tribute])
}

/// The Activate of the first (and only) activated ability of `card`.
fn activate(player: u32, card: CardInstanceId) -> Action {
    Action::Activate {
        player: PlayerId(player),
        card,
        ability: 0,
    }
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
fn duel_flip_ambush_script() -> Vec<Action> {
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

/// The second Duel Golden Game: the Duel sample decks, `FLIP_AMBUSH_SEED`.
fn duel_flip_ambush() -> GoldenGame {
    GoldenGame {
        name: "duel-flip-ambush",
        seed: FLIP_AMBUSH_SEED,
        script: duel_flip_ambush_script(),
    }
}

fn play_duel_flip_ambush() -> Played {
    let ruleset = duel();
    play_game(&ruleset, &duel_decks(&ruleset), &duel_flip_ambush())
}

#[test]
fn the_duel_flip_ambush_golden_game_matches_its_snapshot() {
    let played = play_duel_flip_ambush();
    assert_eq!(played.steps.len(), duel_flip_ambush_script().len());
    assert_matches_snapshot(
        "duel-flip-ambush",
        FLIP_AMBUSH_SNAPSHOT,
        &render(&played),
        REGENERATE_FLIP_AMBUSH_COMMAND,
    );
}

#[test]
fn the_duel_flip_ambush_golden_game_as_observed_by_each_player_matches_its_snapshot() {
    let game = duel_flip_ambush();
    let observed: Vec<String> = (0..2)
        .map(|seat| render_duel_observed(&game, seat))
        .collect();
    for (seat, (actual, snapshot)) in observed
        .iter()
        .zip(FLIP_AMBUSH_OBSERVED_SNAPSHOTS)
        .enumerate()
    {
        assert_matches_snapshot(
            &format!("duel-flip-ambush as observed by player {seat}"),
            snapshot,
            actual,
            REGENERATE_FLIP_AMBUSH_COMMAND,
        );
    }
    // The two Players do not see the same Game: each holds the other's face-down cards as
    // Concealed Cards, and its own hand.
    assert_ne!(
        FLIP_AMBUSH_OBSERVED_SNAPSHOTS[0],
        FLIP_AMBUSH_OBSERVED_SNAPSHOTS[1]
    );
}

/// The Events of the Action number `number` (from 1) of the Game, which must be `wanted`.
fn step<'a>(played: &'a Played, number: usize, wanted: &Action) -> &'a [Event] {
    let (taken, events) = &played.steps[number - 1];
    assert_eq!(taken, wanted, "Action {number} of the script");
    events
}

/// What seat `seat` observed of each Action of the Game, in script order.
fn observed_transitions(game: &GoldenGame, seat: u32) -> Vec<ObservedTransition> {
    let ruleset = duel();
    let created = ruleset
        .create_game(&duel_decks(&ruleset), Seed(game.seed))
        .expect("the sample decks create a game");
    let mut observer = ruleset
        .observer(Viewer::Player(PlayerId(seat)), &created.empty, &[])
        .expect("the Observer is built");
    ruleset
        .follow_events(
            &mut observer,
            &created.empty,
            created.opening.trace.events(),
        )
        .expect("the creation trace is followed");
    let mut state = created.opening.state;
    let mut observed = Vec::new();
    for action in &game.script {
        let transition = ruleset
            .transition(&state, action)
            .expect("the script's Action is accepted");
        observed.push(
            ruleset
                .follow_transition(&mut observer, &state, action, &transition)
                .expect("the transition is followed"),
        );
        state = transition.state;
    }
    observed
}

/// The Stack Item of `snare`'s ability, which binds the attacker of the attack below it: the
/// `self` card in the Graveyard (its cost moved it), the attacker where it stood.
fn snare_item(snare: CardInstanceId, attacker: CardInstanceId) -> StackItem {
    StackItem {
        controller: PlayerId(0),
        source: StackSource::Ability {
            card: snare,
            ability: 0,
        },
        bound: vec![
            BoundCard {
                param: ParamName::new("self"),
                card: snare,
                zone: ZoneId::new("graveyard"),
                left: false,
            },
            BoundCard {
                param: ParamName::new("attacker"),
                card: attacker,
                zone: ZoneId::new("monster_zone"),
                left: false,
            },
        ],
    }
}

/// An `attack` item of `controller` binding `attacker` and `target` in the Monster Zone, each with
/// whether it has `left`.
fn attack_item(
    controller: u32,
    attacker: (CardInstanceId, bool),
    target: (CardInstanceId, bool),
) -> StackItem {
    let bound = |param: &str, (card, left): (CardInstanceId, bool)| BoundCard {
        param: ParamName::new(param),
        card,
        zone: ZoneId::new("monster_zone"),
        left,
    };
    StackItem {
        controller: PlayerId(controller),
        source: StackSource::Action(ActionId::new("attack")),
        bound: vec![bound("attacker", attacker), bound("target", target)],
    }
}

/// The key Events of the Game, asserted outside the snapshots, so a script edit that stops short
/// of the face-down set, of the flip by an attack and its flip effect, or of the trap that
/// destroys the attacker is caught here and not only by a diff.
#[test]
fn the_duel_flip_ambush_golden_game_holds_a_face_down_set_a_flip_by_an_attack_that_fires_a_flip_effect_and_a_trap_that_destroys_the_attacker(
) {
    let played = play_duel_flip_ambush();
    let game = duel_flip_ambush();

    // Action 1, a face-down set: the Burrow Mole goes from the hand to the Monster Zone face-down
    // in one Event, the first of the Action.
    let events = step(&played, 1, &set(0, BURROW_MOLE_0));
    assert_eq!(
        events.first(),
        Some(&Event::CardMovedFaceDown {
            card: BURROW_MOLE_0,
            player: PlayerId(0),
            from: ZoneId::new("hand"),
            to: ZoneId::new("monster_zone"),
        })
    );

    // What each Player observed of that set: the owner holds a Visible Card that is face-down,
    // with its definition; the opponent holds a Concealed Card of the monster type that has no
    // definition (ADR-0048).
    let owner_view = &observed_transitions(&game, 0)[0];
    let [ObservedEvent::CardMovedFaceDown {
        card: handle,
        player,
        from,
        to,
    }, ..] = owner_view.events.as_slice()
    else {
        panic!(
            "the owner observes a face-down move: {:?}",
            owner_view.events
        );
    };
    assert_eq!(
        (*player, from.as_str(), to.as_str()),
        (PlayerId(0), "hand", "monster_zone")
    );
    let seen = owner_view
        .state
        .card(*handle)
        .expect("the owner holds the set card as a Visible Card");
    assert_eq!(seen.definition(), &CardId::new("burrow_mole"));
    assert_eq!(seen.face(), Face::Down);
    assert!(owner_view.state.concealed_card(*handle).is_none());

    let opponent_view = &observed_transitions(&game, 1)[0];
    let [ObservedEvent::ConcealedCardMovedIntoSight {
        card: handle,
        player,
        from,
        to,
        card_type,
        ..
    }, ..] = opponent_view.events.as_slice()
    else {
        panic!(
            "the opponent observes a Concealed Card coming into sight: {:?}",
            opponent_view.events
        );
    };
    assert_eq!(
        (*player, from.as_str(), to.as_str()),
        (PlayerId(0), "hand", "monster_zone")
    );
    assert_eq!(card_type, &CardTypeId::new("monster"));
    let concealed = opponent_view
        .state
        .concealed_card(*handle)
        .expect("the opponent holds the set card as a Concealed Card");
    assert_eq!(concealed.card_type(), &CardTypeId::new("monster"));
    assert_eq!(concealed.face(), Face::Down);
    assert!(opponent_view.state.card(*handle).is_none());
    assert!(
        opponent_view
            .state
            .cards()
            .iter()
            .all(|card| card.definition() != &CardId::new("burrow_mole")),
        "no Visible Card of the opponent is the Burrow Mole"
    );

    // Action 7 only pushes the attack of the Thorn Knight on the face-down Burrow Mole; action 8
    // is the Snare's Activate: the face-down trap is turned face-up first, then its cost moves it
    // to the Graveyard, then its item is pushed, binding itself (in the Graveyard) and the
    // attacker of the attack below it.
    assert_eq!(
        step(&played, 8, &activate(0, AMBUSH_SNARE_0)),
        [
            Event::CardTurned {
                card: AMBUSH_SNARE_0,
                face: Face::Up,
            },
            moved(AMBUSH_SNARE_0, 0, "spell_trap_zone", "graveyard"),
            Event::ItemPushed {
                item: snare_item(AMBUSH_SNARE_0, THORN_KNIGHT_1),
            },
        ]
    );

    // Action 9, the Snare resolves: the attacker goes to the Graveyard, and nothing else.
    assert_eq!(
        step(&played, 9, &pass(1)),
        [
            Event::ItemResolved {
                item: snare_item(AMBUSH_SNARE_0, THORN_KNIGHT_1),
            },
            moved(THORN_KNIGHT_1, 1, "monster_zone", "graveyard"),
        ]
    );

    // Action 10, the attack Fizzles: its attacker has left, so nothing of it happens (the
    // face-down Burrow Mole is not turned, no Life Points change).
    assert_eq!(
        step(&played, 10, &pass(0)),
        [Event::ItemFizzled {
            item: attack_item(1, (THORN_KNIGHT_1, true), (BURROW_MOLE_0, false)),
        }]
    );

    // Action 23, a flip by an attack: the Gale Hawk (ATK 1400) resolves against the face-down
    // Lantern Seer (DEF 800). Its Events, in order: the attacker becomes `attacked`, the Seer is
    // turned face-up before anything is compared, the Seer is destroyed, and then its flip effect
    // runs: its controller, seat 1, draws a card from its deck to its hand. No Life Points change.
    let events = step(&played, 23, &pass(1));
    let [Event::ItemResolved { item }, resolved @ ..] = events else {
        panic!("a Pass starts with ItemResolved: {events:?}");
    };
    assert_eq!(
        item,
        &attack_item(0, (GALE_HAWK_0, false), (LANTERN_SEER_1, false))
    );
    let [attacked_event, turned, destroyed, Event::CardMoved {
        card: drawn,
        player,
        from,
        to,
    }] = resolved
    else {
        panic!("the resolution has four Events: {resolved:?}");
    };
    assert_eq!(attacked_event, &attacked(GALE_HAWK_0));
    assert_eq!(
        turned,
        &Event::CardTurned {
            card: LANTERN_SEER_1,
            face: Face::Up,
        }
    );
    assert_eq!(
        destroyed,
        &moved(LANTERN_SEER_1, 1, "monster_zone", "graveyard")
    );
    assert_eq!(
        (*player, from.as_str(), to.as_str()),
        (PlayerId(1), "deck", "hand")
    );
    assert_eq!(*drawn, TOP_OF_SEAT_1_DECK);

    // Action 25, the last: the Minotaur's direct attack takes seat 1 from 2,000 to 0 Life Points
    // and ends the Game with one Loss, seat 1's, for `life_out`; seat 0 wins.
    let (last_action, last_events) = played.steps.last().expect("the script has Actions");
    assert_eq!(*last_action, pass(1));
    let events = step(&played, 25, &pass(1));
    assert_eq!(events, last_events.as_slice());
    let [Event::ItemResolved { item }, resolved @ ..] = events else {
        panic!("a Pass starts with ItemResolved: {events:?}");
    };
    assert!(
        matches!(&item.source, StackSource::Action(id) if id.as_str() == "direct_attack"),
        "the Pass resolves the direct attack: {item:?}"
    );
    assert_eq!(
        resolved[..resolved.len() - 1],
        [attacked(ASHEN_MINOTAUR_0), life_points(1, 0)],
        "seat 1 is at 2,000 Life Points before the last direct attack, so its 2,000 ATK kills"
    );
    let Some(Event::GameEnded { losses }) = resolved.last() else {
        panic!("the last Action ends the Game: {events:?}");
    };
    assert_eq!(losses.len(), 1, "one Loss: {losses:?}");
    assert_eq!(losses[0].player, PlayerId(1));
    assert_eq!(losses[0].reason.as_str(), "life_out");
    let outcome = played
        .final_state
        .outcome()
        .expect("the second Duel Golden Game ends the Game");
    assert_eq!(outcome.winners(), [PlayerId(0)]);
    assert_eq!(outcome.losses(), losses.as_slice());

    // It is the only Action that ends the Game, and the only attack that Fizzles.
    assert_eq!(
        played
            .steps
            .iter()
            .filter(|(_, events)| events
                .iter()
                .any(|event| matches!(event, Event::GameEnded { .. })))
            .count(),
        1
    );
    assert_eq!(
        played
            .steps
            .iter()
            .flat_map(|(_, events)| events)
            .filter(|event| matches!(event, Event::ItemFizzled { .. }))
            .count(),
        1
    );
}

#[test]
fn replaying_the_duel_flip_ambush_golden_game_reproduces_it() {
    let ruleset = duel();
    let decks = duel_decks(&ruleset);
    assert_replaying_the_record_reproduces(&ruleset, &decks, &duel_flip_ambush());
}

/// Rewrites the three snapshots of the second Duel Golden Game: the Event Trace and the two
/// observed ones. Run it on purpose, and read the diff before committing it. It does not touch the
/// `duel-direct-kill`, Small, Effects or Response files.
#[test]
#[ignore = "deliberate update: rewrites the duel-flip-ambush golden snapshots"]
fn regenerate_duel_flip_ambush_golden_snapshots() {
    std::fs::write(FLIP_AMBUSH_PATH, render(&play_duel_flip_ambush()))
        .expect("the duel-flip-ambush snapshot is written");
    for (seat, path) in FLIP_AMBUSH_OBSERVED_PATHS.iter().enumerate() {
        let seat = u32::try_from(seat).expect("a seat");
        std::fs::write(path, render_duel_observed(&duel_flip_ambush(), seat))
            .expect("the observed duel-flip-ambush snapshot is written");
    }
}
