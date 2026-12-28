//! The correctness net over the Leader Ruleset (tickets [63] to [67], [70] and [72] to [74], ADR-0069, ADR-0073, ADR-0074, ADR-0075, ADR-0076, ADR-0081, ADR-0083, ADR-0084, ADR-0085): its sample decks are legal
//! through the engine's Deck List validation; the 1,000 pinned Seeds end with the nine engine
//! Invariants checked (`Checks::EngineOnly`, ADR-0053), counting what the Games exercised and pinning
//! their records and Event Traces (the Leader Self-Play Pin); every Character that leaves the
//! Character area, and every Stage that leaves the Stage area, ends that transition as a new card; no
//! Player ever has more than 5 Characters or more than 1 Stage in play; every hit on a Leader moves
//! as many Life cards as its damage and the Life area allow, to the hand or, with [Banish], to the
//! trash; Games replay exactly and are
//! deterministic from the same Seed; a hit on an empty Life area and a deck-out never fall in one
//! transition, so no Game is drawn; and the Duel Ruleset is frozen since this Phase.
//!
//! Everything runs on the real Leader Ruleset, catalog and sample decks. The Records of Seeds
//! `0..100` are replayed from the wire in `wire_replay.rs`, the observation Invariants over them in
//! `observation_subsets.rs`.

use std::collections::{BTreeMap, BTreeSet};

use tcg_engine::card_catalog::CardId;
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{Action, CardInstanceId, DeclarativeRuleset, Event, StackSource};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset_definition::{CardTypeId, FieldName, FieldValue, Initializer};
use tcg_selfplay::{self_play, Checks, SelfPlayGame, TriggerCapRejections};

use crate::common::{
    declared, digest_line, edit, fnv1a, leader, leader_decks, pin_difference,
    record_round_trip_failure, ruleset_from, DUEL_CATALOG, DUEL_DECK_A, DUEL_DECK_B, DUEL_RULESET,
    FNV_START, LEADER_CATALOG, LEADER_DECK_A, LEADER_DECK_B, LEADER_RULESET, MAX_STEPS,
};
use crate::seed_range::{
    assert_ranges_cover_once, every_range, seeds_of_range, SeedRangeCache, SeedRangePlay, PARTS,
};
use tcg_loader::load_deck_list;

/// The Seeds of the Leader Self-Play Pin: `0..PINNED_SEEDS`.
const PINNED_SEEDS: u64 = 1000;

/// The committed pin of the Game Records and Event Traces of the Seeds `0..PINNED_SEEDS` over the
/// Leader Ruleset, one `seed actions digest` line per Seed, in the format of the Small, Effects,
/// Response and Duel pins.
const DIGESTS: &str = include_str!("golden/leader-self-play-seeds-0-1000.digest");

const DIGESTS_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/selfplay/golden/leader-self-play-seeds-0-1000.digest"
);

#[test]
fn the_leader_sample_decks_are_legal() {
    let ruleset = leader();
    for (name, yaml) in [("A", LEADER_DECK_A), ("B", LEADER_DECK_B)] {
        // The engine's validation accepts the deck: one Leader, 50 Characters and Stages with at
        // most 4 copies of each, 10 DON!! cards.
        let deck = load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
            .unwrap_or_else(|error| panic!("deck {name} is not legal: {error:?}"));
        assert_eq!(deck.inputs().len(), 3);
    }

    // The same validation refuses a deck that is not legal, so the check above means something: a
    // fifth copy of a card, and a deck of 49 cards.
    let five_copies = edit(
        LEADER_DECK_A,
        "{ card: pebble_imp,    count: 4 }",
        "{ card: pebble_imp,    count: 5 }",
    );
    assert!(load_deck_list(ruleset.definition(), ruleset.catalog(), &five_copies).is_err());
    let short = edit(
        LEADER_DECK_A,
        "{ card: twin_boar,     count: 2 }",
        "{ card: twin_boar,     count: 1 }",
    );
    assert!(load_deck_list(ruleset.definition(), ruleset.catalog(), &short).is_err());

    // The catalog: Leaders of different life, at least 13 Characters that cost 1 to 6 (some cost
    // 1, so they can be played on Turn 1), with powers that tie with each other and with the Leaders.
    let (mut lives, mut costs, mut powers) = (Vec::new(), Vec::new(), Vec::new());
    let mut leader_powers = Vec::new();
    for card in ruleset.catalog().cards() {
        let int = |name: &str| match card.field(&FieldName::new(name)) {
            Some(FieldValue::Int(value)) => Some(*value),
            _ => None,
        };
        match card.card_type().as_str() {
            "leader" => {
                lives.extend(int("life"));
                leader_powers.extend(int("power"));
            }
            "character" => {
                costs.extend(int("cost"));
                powers.extend(int("power"));
            }
            _ => {}
        }
    }
    assert_eq!(lives.len(), 3);
    assert_ne!(lives[0], lives[1], "the Leaders differ in life");
    assert!(powers.len() >= 13);
    assert_eq!(costs.iter().min(), Some(&1));
    assert_eq!(costs.iter().max(), Some(&6));
    let tied = |value: &i64| powers.iter().filter(|power| *power == value).count() >= 2;
    assert!(powers.iter().any(tied), "some Character powers tie");
    assert!(
        powers.iter().any(|power| leader_powers.contains(power)),
        "a Character ties with a Leader"
    );
}

/// What the Leader Games of the pinned Seeds exercised, counted from the Game Records, the creation
/// traces and the Event Traces only, as ADR-0045 counts the Duel's. Each is a count of occurrences
/// over all Games, except the two Losses, which count Games. Each is asserted at least 1.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct LeaderUse {
    /// Characters played: `play_character` and, at the Character limit, `replace_character`
    /// Actions (ticket [73], ADR-0084).
    character_plays: usize,
    /// `attack` Actions of a Character on a Character.
    character_attacks_character: usize,
    /// `attack` Actions of a Character on a Leader.
    character_attacks_leader: usize,
    /// `attack` Actions of a Leader on a Character.
    leader_attacks_character: usize,
    /// `attack` Actions of a Leader on a Leader.
    leader_attacks_leader: usize,
    /// Resolved attacks whose Attack Power equals the defending power (which wins). The Attack Power
    /// is the attacker's `power`, with its [Your Turn] bonus if it has one, plus its
    /// `given_don_power`; the defending power is the target's `power` plus the Battle Bonus.
    ties: usize,
    /// Resolved attacks whose Attack Power is below the defending power (which changes nothing but
    /// the attacker's tap).
    failed_attacks: usize,
    /// `CardMoved` Events from the Life area: a Life card moved by a hit, to its owner's hand or,
    /// with [Banish], to their trash.
    life_cards_moved: usize,
    /// `give_don` Actions onto a Leader (ticket [64], ADR-0073).
    don_given_to_leader: usize,
    /// `give_don` Actions onto a Character.
    don_given_to_character: usize,
    /// Resolved attacks that won (the target went to the trash, a Life card moved, or the Life area
    /// was empty) whose attacker's power without its given DON!! cards (its `power` with any
    /// [Your Turn] bonus) is below the defending power and whose Attack Power is at least it: a given
    /// DON!! card that decided the comparison.
    given_don_decided_attacks: usize,
    /// `attack` Actions that defeated a Character with `given_don_power` above 0: it had given DON!!
    /// cards, which returned to its owner's cost area.
    hosts_with_given_don_defeated: usize,
    /// `CardMoved` Events from `given_don` to the cost area in a `pass_turn`: a given DON!! card
    /// returned in its owner's Refresh Phase.
    given_don_returned_at_refresh: usize,
    /// `block` Actions (ticket [65], ADR-0074).
    blocks: usize,
    /// Blocks after which the defender countered in the same Battle (ticket [72], ADR-0083).
    blocks_followed_by_counters: usize,
    /// A Battle's first `counter` with no `block` before it, while the defender had an active
    /// [Blocker]: the counter gave up the block (ticket [72]). A counter against an [Unblockable]
    /// attack gives up nothing: the Block Step was over already, so no Event ends it (ADR-0085).
    counters_that_ended_the_block_step: usize,
    /// `counter` Actions.
    counters: usize,
    /// Battles a counter decided: the attack resolved without a win, its Attack Power is at least
    /// its final target's base power and below that power plus the Battle Bonus.
    counter_decided_battles: usize,
    /// Characters played (`play_character` or `replace_character`) whose Trigger Resolution fired an [On Play] ability (ticket [66],
    /// ADR-0075): Events after the play's own last Event (`recently_played`), a draw or a pause.
    on_play_fired: usize,
    /// `attack` Actions of a Leader whose Leader's [When Attacking] ability fired: Events after the
    /// push of the item.
    when_attacking_fired_by_leader: usize,
    /// `attack` Actions of a Character whose [When Attacking] ability fired. The end of the Block
    /// Step that [Unblockable] writes on the same matcher is not one (ADR-0085).
    when_attacking_fired_by_character: usize,
    /// Passes that resolved an attack and woke an [On K.O.] ability: a move from the DON!! deck to
    /// the cost area, which no other Event of such a Pass is.
    ko_fired_after_a_battle: usize,
    /// Answers that woke an [On K.O.] ability: the same move in the trace of an Answer.
    ko_fired_after_an_effect: usize,
    /// `CardMoved` Events from the Character area to the hand (ticket [72], ADR-0083).
    characters_returned_to_the_hand: usize,
    /// Characters played (`play_character` or `replace_character`) of a card that was returned to the hand earlier in the Game.
    returned_characters_played_again: usize,
    /// Moves of a Character from the Character area to the trash that are no K.O., those trashed for
    /// the Character limit included.
    characters_trashed_without_a_ko: usize,
    /// Those of a `grave_beetle`, which has [On K.O.]: it does not wake. The Character limit's
    /// trashings are among them.
    on_ko_not_woken: usize,
    /// `attack` Actions that resolved with a Leader attacker whose power read in the comparison held
    /// a [Your Turn] bonus: `oracle_brisel`, or a Leader of a Player who has a `banner_squire` in
    /// their Character area (a Leader attacker is always the Active Player's, so `own_turn` holds).
    own_turn_attacks: usize,
    /// `attack` Actions by a Character with `rush` on the Turn it was played (its `recently_played`
    /// was true).
    rush_attacks_on_the_turn_of_play: usize,
    /// `Activate` Actions of a Leader in Main, a Phase Activate (ticket [67], ADR-0076): nothing is
    /// pushed, so the trace holds no `ItemPushed`.
    phase_activates_by_leader: usize,
    /// `Activate` Actions of a Character in Main.
    phase_activates_by_character: usize,
    /// `Activate` Actions of a once-per-Turn ability (`keeper_odran`, `rune_scribe`) of a card whose
    /// ability was used on an earlier Turn: the End Phase cleared its state.
    once_per_turn_reused_on_a_later_turn: usize,
    /// `ItemFizzled` Events of an item whose source is the Action `attack`: 0 over the 1,000 Seeds,
    /// asserted equal to 0. v8 still cannot Fizzle an attack (ADR-0075, ADR-0076, ADR-0083, ADR-0084, ADR-0085): the open item of
    /// ADR-0074 stays open, and a count above 0 would mean a bound card left while the window was
    /// open.
    fizzled_attacks: usize,
    /// Games lost by a hit on an empty Life area: exactly one Loss, for `life_out`.
    life_out_losses: usize,
    /// Games lost by a deck with no card left: exactly one Loss, for `deck_out`.
    deck_out_losses: usize,
    /// `PhaseBegan` Events of the Refresh Phase, the creation trace included (ticket [70],
    /// ADR-0081): one for each Turn of each Game.
    refresh_phases: usize,
    /// The same for the Draw Phase, which begins on the first Turn too and draws nothing there.
    draw_phases: usize,
    /// The same for the DON!! Phase.
    don_phases: usize,
    /// Characters moved from the Character area to the trash by a `replace_character` for the
    /// Character it trashes (ticket [73], ADR-0084).
    characters_trashed_for_the_limit: usize,
    /// Stages played: `CardMoved` Events into the Stage area in a `play_stage` or a
    /// `replace_stage`.
    stage_plays: usize,
    /// `CardMoved` Events from the Stage area to the trash in a `replace_stage`.
    stages_replaced: usize,
    /// `Activate` Actions of a Stage in Main.
    phase_activates_by_stage: usize,
    /// `attack` Actions that resolved with a Character attacker whose power read in the comparison
    /// held the [Your Turn] bonus of a Stage: its owner has a `banner_hall` in their Stage area.
    stage_modifier_attacks: usize,
    /// Hits on a Leader by a [Double Attack] attacker that found 2 or more Life cards: two move
    /// (ticket [74], ADR-0085).
    double_attack_hits_on_two_or_more_life_cards: usize,
    /// Those that found exactly 1: it moves and the Game goes on.
    double_attack_hits_on_exactly_one_life_card: usize,
    /// `CardMoved` Events from the Life area to the trash: a Life card banished.
    life_cards_banished: usize,
    /// Hits by an attacker with [Banish] and [Double Attack] that found 2 or more Life cards: both
    /// go to the trash.
    banish_double_attack_hits: usize,
    /// `attack` Actions of an [Unblockable] Character while the defender had an active [Blocker].
    unblockable_attacks_with_an_active_blocker: usize,
    /// `counter` Actions in the Battle of an [Unblockable] attacker.
    counters_against_unblockable_attacks: usize,
    /// `attack` Actions by a Character with `rush_character` on the Turn it was played.
    rush_character_attacks_on_the_turn_of_play: usize,
}

impl LeaderUse {
    fn add(&mut self, other: LeaderUse) {
        self.character_plays += other.character_plays;
        self.character_attacks_character += other.character_attacks_character;
        self.character_attacks_leader += other.character_attacks_leader;
        self.leader_attacks_character += other.leader_attacks_character;
        self.leader_attacks_leader += other.leader_attacks_leader;
        self.ties += other.ties;
        self.failed_attacks += other.failed_attacks;
        self.life_cards_moved += other.life_cards_moved;
        self.don_given_to_leader += other.don_given_to_leader;
        self.don_given_to_character += other.don_given_to_character;
        self.given_don_decided_attacks += other.given_don_decided_attacks;
        self.hosts_with_given_don_defeated += other.hosts_with_given_don_defeated;
        self.given_don_returned_at_refresh += other.given_don_returned_at_refresh;
        self.blocks += other.blocks;
        self.blocks_followed_by_counters += other.blocks_followed_by_counters;
        self.counters_that_ended_the_block_step += other.counters_that_ended_the_block_step;
        self.counters += other.counters;
        self.counter_decided_battles += other.counter_decided_battles;
        self.on_play_fired += other.on_play_fired;
        self.when_attacking_fired_by_leader += other.when_attacking_fired_by_leader;
        self.when_attacking_fired_by_character += other.when_attacking_fired_by_character;
        self.ko_fired_after_a_battle += other.ko_fired_after_a_battle;
        self.ko_fired_after_an_effect += other.ko_fired_after_an_effect;
        self.characters_returned_to_the_hand += other.characters_returned_to_the_hand;
        self.returned_characters_played_again += other.returned_characters_played_again;
        self.characters_trashed_without_a_ko += other.characters_trashed_without_a_ko;
        self.on_ko_not_woken += other.on_ko_not_woken;
        self.own_turn_attacks += other.own_turn_attacks;
        self.rush_attacks_on_the_turn_of_play += other.rush_attacks_on_the_turn_of_play;
        self.phase_activates_by_leader += other.phase_activates_by_leader;
        self.phase_activates_by_character += other.phase_activates_by_character;
        self.once_per_turn_reused_on_a_later_turn += other.once_per_turn_reused_on_a_later_turn;
        self.fizzled_attacks += other.fizzled_attacks;
        self.life_out_losses += other.life_out_losses;
        self.deck_out_losses += other.deck_out_losses;
        self.refresh_phases += other.refresh_phases;
        self.draw_phases += other.draw_phases;
        self.don_phases += other.don_phases;
        self.characters_trashed_for_the_limit += other.characters_trashed_for_the_limit;
        self.stage_plays += other.stage_plays;
        self.stages_replaced += other.stages_replaced;
        self.phase_activates_by_stage += other.phase_activates_by_stage;
        self.stage_modifier_attacks += other.stage_modifier_attacks;
        self.double_attack_hits_on_two_or_more_life_cards +=
            other.double_attack_hits_on_two_or_more_life_cards;
        self.double_attack_hits_on_exactly_one_life_card +=
            other.double_attack_hits_on_exactly_one_life_card;
        self.life_cards_banished += other.life_cards_banished;
        self.banish_double_attack_hits += other.banish_double_attack_hits;
        self.unblockable_attacks_with_an_active_blocker +=
            other.unblockable_attacks_with_an_active_blocker;
        self.counters_against_unblockable_attacks += other.counters_against_unblockable_attacks;
        self.rush_character_attacks_on_the_turn_of_play +=
            other.rush_character_attacks_on_the_turn_of_play;
    }
}

/// The Card Definition of every card of the Game, read from the `CardCreated` Events of its
/// creation trace: no instance id is written in `leader_use`.
fn definitions_of(game: &SelfPlayGame) -> BTreeMap<CardInstanceId, CardId> {
    game.creation
        .opening
        .trace
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::CardCreated {
                card, definition, ..
            } => Some((*card, definition.clone())),
            _ => None,
        })
        .collect()
}

/// The owner of every card of the Game, read from the same `CardCreated` Events.
fn owners_of(game: &SelfPlayGame) -> BTreeMap<CardInstanceId, PlayerId> {
    game.creation
        .opening
        .trace
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::CardCreated { card, owner, .. } => Some((*card, *owner)),
            _ => None,
        })
        .collect()
}

/// What a hit on a Leader must do (ADR-0085), judged from the Life cards its defender had before the
/// Pass that resolves it and from that Pass's Events: it moves as many Life cards as its damage (2
/// with [Double Attack], 1 without) or as there were, if fewer, each to the trash with [Banish] and
/// to the hand without, and it draws from the empty Life area exactly when there was none. Each move
/// and draw is the defender's. `None` when the Events do that.
fn hit_failure(
    defender: PlayerId,
    life_before: usize,
    double_attack: bool,
    banish: bool,
    events: &[Event],
) -> Option<String> {
    let damage = if double_attack { 2 } else { 1 };
    let destination = if banish { "trash" } else { "hand" };
    // Each Life card that moved, by its Player and the zone it went to.
    let moved: Vec<(PlayerId, &str)> = events
        .iter()
        .filter_map(|event| match event {
            Event::CardMoved {
                player, from, to, ..
            } if from.as_str() == "life_area" => Some((*player, to.as_str())),
            _ => None,
        })
        .collect();
    // The Player of each draw from an empty Life area.
    let empty_draws: Vec<PlayerId> = events
        .iter()
        .filter_map(|event| match event {
            Event::DrawFromEmptyZone { player, zone } if zone.as_str() == "life_area" => {
                Some(*player)
            }
            _ => None,
        })
        .collect();
    let expected = vec![(defender, destination); life_before.min(damage)];
    let expected_draws = vec![defender; usize::from(life_before == 0)];
    (moved != expected || empty_draws != expected_draws).then(|| {
        format!(
            "a hit on {life_before} Life cards of {defender:?} moved {moved:?} with empty draws of \
             {empty_draws:?}, not {expected:?} with {expected_draws:?}"
        )
    })
}

#[test]
fn hit_failure_names_a_trace_that_does_not_deal_the_damage() {
    use tcg_engine::ruleset_definition::ZoneId;
    let zone = |id: &str| ZoneId::new(id);
    let (defender, attacker) = (PlayerId(1), PlayerId(0));
    let life_of = |player: PlayerId, to: &str| Event::CardMoved {
        card: CardInstanceId(1),
        player,
        from: zone("life_area"),
        to: zone(to),
    };
    let empty_of = |player: PlayerId| Event::DrawFromEmptyZone {
        player,
        zone: zone("life_area"),
    };
    let empty = empty_of(defender);
    let (hand, trash) = (life_of(defender, "hand"), life_of(defender, "trash"));

    // (Life cards before, [Double Attack], [Banish], the Events of the Pass, whether they hold).
    let cases = [
        (3, false, false, vec![hand.clone()], true),
        (3, true, false, vec![hand.clone(), hand.clone()], true),
        (1, true, false, vec![hand.clone()], true),
        (2, true, true, vec![trash.clone(), trash.clone()], true),
        (0, true, true, vec![empty.clone()], true),
        // One damage short, one too many, and none.
        (2, true, false, vec![hand.clone()], false),
        (3, false, false, vec![hand.clone(), hand.clone()], false),
        (1, false, false, vec![], false),
        // The wrong zone, for each keyword and for one of two cards.
        (3, false, true, vec![hand.clone()], false),
        (3, false, false, vec![trash.clone()], false),
        (3, true, true, vec![trash, hand.clone()], false),
        // The attacker's own Life card, alone or as the second, and an empty draw of the attacker.
        (3, false, false, vec![life_of(attacker, "hand")], false),
        (
            3,
            true,
            false,
            vec![hand.clone(), life_of(attacker, "hand")],
            false,
        ),
        (0, false, false, vec![empty_of(attacker)], false),
        // A second damage that draws from the empty Life area, a lost hit that draws nothing and
        // a loss judged twice.
        (1, true, false, vec![hand, empty.clone()], false),
        (0, false, false, vec![], false),
        (0, true, false, vec![empty.clone(), empty], false),
    ];
    for (life, double_attack, banish, events, holds) in cases {
        let failure = hit_failure(defender, life, double_attack, banish, &events);
        assert_eq!(
            failure.is_none(),
            holds,
            "{life} Life cards, {double_attack}, {banish}, {events:?}: {failure:?}"
        );
    }
}

/// The coverage counts of one Game, read from its record, its creation trace and its Event Traces
/// alone (never by replaying it), with the failures of `hit_failure` over its hits on a Leader.
fn leader_use(ruleset: &DeclarativeRuleset, game: &SelfPlayGame) -> (LeaderUse, Vec<String>) {
    let mut used = LeaderUse::default();
    let mut failures = Vec::new();
    let definitions = definitions_of(game);
    let owners = owners_of(game);
    // The zone of every card, from the `CardCreated` and `CardMoved` Events seen so far, and the
    // cards whose `recently_played` is true.
    let mut zones: BTreeMap<CardInstanceId, String> = BTreeMap::new();
    let mut recently_played: BTreeSet<CardInstanceId> = BTreeSet::new();
    for event in game.creation.opening.trace.events() {
        match event {
            Event::CardCreated { card, zone, .. } => {
                zones.insert(*card, zone.as_str().to_string());
            }
            Event::CardMoved { card, to, .. } => {
                zones.insert(*card, to.as_str().to_string());
            }
            _ => {}
        }
    }
    for events in std::iter::once(game.creation.opening.trace.events())
        .chain(game.traces.iter().map(|trace| trace.events()))
    {
        for event in events {
            if let Event::PhaseBegan { phase } = event {
                match phase.as_str() {
                    "refresh" => used.refresh_phases += 1,
                    "draw" => used.draw_phases += 1,
                    "don" => used.don_phases += 1,
                    _ => {}
                }
            }
        }
    }
    // The [Your Turn] bonus of a Leader that attacks (ADR-0075): Brisel's own +1000, and +1000 for
    // each `banner_squire` of its owner in the Character area. The attacker is the Active Player's,
    // so `own_turn` holds for it. The target is the opponent's: no such bonus of its owner is
    // active.
    let own_turn_bonus = |attacker: &CardInstanceId, zones: &BTreeMap<CardInstanceId, String>| {
        let mut bonus = i64::from(definitions[attacker].as_str() == "oracle_brisel");
        bonus += i64::try_from(
            zones
                .iter()
                .filter(|(card, zone)| {
                    zone.as_str() == "character_area"
                        && owners.get(*card) == owners.get(attacker)
                        && definitions[*card].as_str() == "banner_squire"
                })
                .count(),
        )
        .unwrap_or(0);
        bonus * POWER_PER_DON
    };
    // The [Your Turn] bonus of a Character that attacks (ticket [73]): +1000 for a `banner_hall` of
    // its owner in the Stage area.
    let stage_bonus = |attacker: &CardInstanceId, zones: &BTreeMap<CardInstanceId, String>| {
        let held = zones.iter().any(|(card, zone)| {
            zone.as_str() == "stage_area"
                && owners.get(card) == owners.get(attacker)
                && definitions[card].as_str() == "banner_hall"
        });
        if held {
            POWER_PER_DON
        } else {
            0
        }
    };
    // The Card Type of a card, from its Card Definition.
    let card_type = |card: &CardInstanceId| {
        ruleset
            .catalog()
            .card(&definitions[card])
            .expect("the card is in the catalog")
            .card_type()
            .as_str()
    };
    // Whether a card is a Leader, and its power, from its Card Definition: a Leader or a Character.
    let facts = |card: &CardInstanceId| {
        let definition = ruleset
            .catalog()
            .card(&definitions[card])
            .expect("the card is in the catalog");
        let power = match definition.field(&FieldName::new("power")) {
            Some(FieldValue::Int(power)) => *power,
            other => panic!("`power` is not an int: {other:?}"),
        };
        (definition.card_type().as_str() == "leader", power)
    };
    // The `given_don_power` of every card, from the `CardStateChanged` Events seen so far: a card
    // starts at 0.
    let mut given_power: BTreeMap<CardInstanceId, i64> = BTreeMap::new();
    // The Battle Bonus of the attacking Player, from the `PlayerStateChanged` Events seen so far: it
    // starts at 0 and the attack that resolves clears it (ADR-0074).
    let mut bonus: i64 = 0;
    // The Turn the Game is in (1 on the first, one more for each `pass_turn`), and the Turn each
    // once-per-Turn ability was last used in, by card.
    let mut turn: u64 = 1;
    let mut used_in_turn: BTreeMap<CardInstanceId, u64> = BTreeMap::new();
    // The cards that are rested, and those returned to a hand, from the Events seen so far; and
    // whether the current Battle was blocked and not yet countered.
    let mut rested: BTreeSet<CardInstanceId> = BTreeSet::new();
    let mut returned: BTreeSet<CardInstanceId> = BTreeSet::new();
    let mut blocked_uncountered = false;
    // Whether a card has the keyword that the bool field `name` states.
    let has = |card: &CardInstanceId, name: &str| {
        ruleset
            .catalog()
            .card(&definitions[card])
            .and_then(|definition| definition.field(&FieldName::new(name)))
            == Some(&FieldValue::Bool(true))
    };
    // [Unblockable] is no field but an effect on the card (ADR-0085): the one card that has it.
    let is_unblockable = |card: &CardInstanceId| definitions[card].as_str() == "mist_adder";
    // Whether the current Battle is that of an [Unblockable] attacker.
    let mut unblockable_battle = false;
    for (step, (action, trace)) in game.record.actions().iter().zip(&game.traces).enumerate() {
        if let Action::Activate { card, .. } = action {
            // A Phase Activate pushes nothing: no Activate of these Games is taken in a window.
            assert!(
                !trace
                    .events()
                    .iter()
                    .any(|event| matches!(event, Event::ItemPushed { .. })),
                "an Activate in Main pushes no item"
            );
            match card_type(card) {
                "leader" => used.phase_activates_by_leader += 1,
                "character" => used.phase_activates_by_character += 1,
                "stage" => used.phase_activates_by_stage += 1,
                other => panic!("{card:?} is activated and is a `{other}`"),
            }
            if matches!(definitions[card].as_str(), "keeper_odran" | "rune_scribe") {
                // Once per Turn: the ability is never used twice in one Turn, in any of the Games.
                if let Some(last) = used_in_turn.get(card) {
                    assert!(
                        *last < turn,
                        "{card:?} ({}) is used twice in Turn {turn}",
                        definitions[card].as_str()
                    );
                    used.once_per_turn_reused_on_a_later_turn += 1;
                }
                used_in_turn.insert(*card, turn);
            }
        }
        used.fizzled_attacks += trace
            .events()
            .iter()
            .filter(|event| {
                matches!(event, Event::ItemFizzled { item }
                    if matches!(&item.source, StackSource::Action(id) if id.as_str() == "attack"))
            })
            .count();
        used.life_cards_moved += trace
            .events()
            .iter()
            .filter(
                |event| matches!(event, Event::CardMoved { from, .. } if from.as_str() == "life_area"),
            )
            .count();
        used.life_cards_banished += moves(trace.events(), "life_area", "trash").count();
        // An `attack` Action only pushes its item; the attack happens in the Pass of the defender
        // that resolves it, whose trace begins with that item's `ItemResolved` (ADR-0051's method).
        // The item is the final one: its `target` is the blocker if the attack was blocked.
        if let Some(Event::ItemResolved { item }) = trace.events().first() {
            if matches!(&item.source, StackSource::Action(id) if id.as_str() == "attack") {
                let bound_card = |param: &str| {
                    item.bound
                        .iter()
                        .find(|bound| bound.param.as_str() == param)
                        .map(|bound| bound.card)
                        .unwrap_or_else(|| panic!("the attack item binds `{param}`"))
                };
                let (attacker, target) = (&bound_card("attacker"), &bound_card("target"));
                let ((attacker_leader, attacker_power), (target_leader, target_power)) =
                    (facts(attacker), facts(target));
                match (attacker_leader, target_leader) {
                    (false, false) => used.character_attacks_character += 1,
                    (false, true) => used.character_attacks_leader += 1,
                    (true, false) => used.leader_attacks_character += 1,
                    (true, true) => used.leader_attacks_leader += 1,
                }
                // The comparison: the Attack Power of the attacker against the target's base power
                // plus the Battle Bonus of the moment (ADR-0074).
                let bonus_of_turn = if attacker_leader {
                    own_turn_bonus(attacker, &zones)
                } else {
                    stage_bonus(attacker, &zones)
                };
                used.own_turn_attacks += usize::from(attacker_leader && bonus_of_turn > 0);
                used.stage_modifier_attacks += usize::from(!attacker_leader && bonus_of_turn > 0);
                let attacker_power = attacker_power + bonus_of_turn;
                let total_power = attacker_power + given_power.get(attacker).copied().unwrap_or(0);
                let defending_power = target_power + bonus;
                used.ties += usize::from(total_power == defending_power);
                used.failed_attacks += usize::from(total_power < defending_power);
                // A won attack shows in its Events: the target moved to the trash, a Life card
                // moved, or a draw from the empty Life area (a hit that ends the Game).
                let won = trace.events().iter().any(|event| match event {
                    Event::CardMoved { card, from, to, .. } => {
                        (card == target && to.as_str() == "trash") || from.as_str() == "life_area"
                    }
                    Event::DrawFromEmptyZone { zone, .. } => zone.as_str() == "life_area",
                    _ => false,
                });
                // The powers recomputed here are those the engine compared (ADR-0084).
                assert_eq!(
                    won,
                    total_power >= defending_power,
                    "seed {:?}, step {step}: the attack of {total_power} on {defending_power} \
                     does not end as the recomputed comparison says",
                    game.record.seed()
                );
                // A hit on a Leader deals its damage (ADR-0085), judged against the Life cards the
                // defender had before this Pass.
                if target_leader && total_power >= defending_power {
                    let life_before = zones
                        .iter()
                        .filter(|(card, zone)| {
                            zone.as_str() == "life_area" && owners.get(*card) == owners.get(target)
                        })
                        .count();
                    let (double_attack, banish) =
                        (has(attacker, "double_attack"), has(attacker, "banish"));
                    failures.extend(
                        hit_failure(
                            owners[target],
                            life_before,
                            double_attack,
                            banish,
                            trace.events(),
                        )
                        .map(|failure| {
                            format!("seed {:?}, step {step}: {failure}", game.record.seed())
                        }),
                    );
                    used.double_attack_hits_on_two_or_more_life_cards +=
                        usize::from(double_attack && life_before >= 2);
                    used.double_attack_hits_on_exactly_one_life_card +=
                        usize::from(double_attack && life_before == 1);
                    used.banish_double_attack_hits +=
                        usize::from(banish && double_attack && life_before >= 2);
                }
                used.given_don_decided_attacks += usize::from(
                    attacker_power < defending_power && total_power >= defending_power && won,
                );
                used.counter_decided_battles += usize::from(
                    total_power >= target_power && total_power < defending_power && !won,
                );
                used.ko_fired_after_a_battle += usize::from(trace.events().iter().any(|event| {
                    matches!(event, Event::CardMoved { from, to, .. }
                        if from.as_str() == "don_deck" && to.as_str() == "cost_area")
                }));
                let defeated = !target_leader
                    && trace.events().iter().any(|event| {
                        matches!(event, Event::CardMoved { card, to, .. }
                            if card == target && to.as_str() == "trash")
                    });
                used.hosts_with_given_don_defeated +=
                    usize::from(defeated && given_power.get(target).copied().unwrap_or(0) > 0);
            }
        }
        if matches!(action, Action::Answer { .. }) {
            used.ko_fired_after_an_effect += usize::from(trace.events().iter().any(|event| {
                matches!(event, Event::CardMoved { from, to, .. }
                    if from.as_str() == "don_deck" && to.as_str() == "cost_area")
            }));
        }
        // The Characters that left the Character area in this transition (ADR-0083).
        let knocked_out = knocked_out_in(action, trace.events(), &owners);
        for event in trace.events() {
            let Event::CardMoved { card, from, to, .. } = event else {
                continue;
            };
            if from.as_str() != "character_area" {
                continue;
            }
            match to.as_str() {
                "hand" => {
                    used.characters_returned_to_the_hand += 1;
                    returned.insert(*card);
                }
                "trash" if !knocked_out.contains(card) => {
                    used.characters_trashed_without_a_ko += 1;
                    used.on_ko_not_woken += usize::from(
                        definitions[card].as_str() == "grave_beetle"
                            && !moves_a_don_card_in(trace.events()),
                    );
                }
                _ => {}
            }
        }
        if let Some((player, id, arguments)) = declared(action) {
            match id.as_str() {
                "play_character" | "replace_character" => {
                    used.character_plays += 1;
                    let [tcg_engine::declarative::Argument::Card(card), ..] = arguments else {
                        panic!("a Character play names the card first: {arguments:?}");
                    };
                    used.returned_characters_played_again += usize::from(returned.contains(card));
                    // The play's own Events end with the played card's `recently_played`; a
                    // trigger's Events (a draw, a pause) follow it.
                    let own_end = trace.events().iter().position(|event| {
                        matches!(event, Event::CardStateChanged { card: of, state, .. }
                            if of == card && state.as_str() == "recently_played")
                    });
                    used.on_play_fired += usize::from(
                        own_end.is_some_and(|end| trace.events().len() > end.saturating_add(1)),
                    );
                    if let [_, tcg_engine::declarative::Argument::Card(trashed)] = arguments {
                        used.characters_trashed_for_the_limit +=
                            moves(trace.events(), "character_area", "trash")
                                .filter(|card| card == trashed)
                                .count();
                    }
                }
                "play_stage" | "replace_stage" => {
                    used.stage_plays += moves(trace.events(), "hand", "stage_area").count();
                    used.stages_replaced += moves(trace.events(), "stage_area", "trash").count();
                }
                "attack" => {
                    blocked_uncountered = false;
                    let [tcg_engine::declarative::Argument::Card(attacker), tcg_engine::declarative::Argument::Card(target)] =
                        arguments
                    else {
                        panic!("an `attack` names an attacker and a target: {arguments:?}");
                    };
                    // On the Turn it was played, a [Rush: Character] card without [Rush] attacks
                    // Characters alone (ADR-0085).
                    assert!(
                        !(has(attacker, "rush_character")
                            && !has(attacker, "rush")
                            && recently_played.contains(attacker)
                            && facts(target).0),
                        "seed {:?}, step {step}: {attacker:?} attacks a Leader on the Turn it was \
                         played",
                        game.record.seed()
                    );
                    // A when-attacking ability fires in the attack's own transition, after the
                    // push of the item. So does the end of the Block Step that [Unblockable] writes
                    // on the same matcher (ADR-0085), which is no [When Attacking] ability.
                    let ends_the_block_step = |event: &Event| {
                        matches!(event, Event::PlayerStateChanged { state, value, .. }
                            if state.as_str() == "block_step_over"
                                && *value == FieldValue::Bool(true))
                    };
                    let fired = trace
                        .events()
                        .iter()
                        .skip_while(|event| !matches!(event, Event::ItemPushed { .. }))
                        .skip(1)
                        .any(|event| !ends_the_block_step(event));
                    unblockable_battle = is_unblockable(attacker);
                    assert_eq!(
                        trace.events().iter().any(ends_the_block_step),
                        unblockable_battle,
                        "seed {:?}, step {step}: an `attack` ends the Block Step exactly when its \
                         attacker is [Unblockable]",
                        game.record.seed()
                    );
                    let had_a_blocker = zones.iter().any(|(card, zone)| {
                        zone.as_str() == "character_area"
                            && owners.get(card) != Some(&player)
                            && !rested.contains(card)
                            && has(card, "blocker")
                    });
                    used.unblockable_attacks_with_an_active_blocker +=
                        usize::from(unblockable_battle && had_a_blocker);
                    if facts(attacker).0 {
                        used.when_attacking_fired_by_leader += usize::from(fired);
                    } else {
                        used.when_attacking_fired_by_character += usize::from(fired);
                        used.rush_attacks_on_the_turn_of_play += usize::from(
                            definitions[attacker].as_str() == "spark_hound"
                                && recently_played.contains(attacker),
                        );
                        used.rush_character_attacks_on_the_turn_of_play += usize::from(
                            has(attacker, "rush_character") && recently_played.contains(attacker),
                        );
                    }
                }
                "give_don" => {
                    let [_, tcg_engine::declarative::Argument::Card(host)] = arguments else {
                        panic!("a `give_don` names a DON!! card and a host: {arguments:?}");
                    };
                    if facts(host).0 {
                        used.don_given_to_leader += 1;
                    } else {
                        used.don_given_to_character += 1;
                    }
                }
                "block" => {
                    used.blocks += 1;
                    blocked_uncountered = true;
                }
                "counter" => {
                    used.counters += 1;
                    used.counters_against_unblockable_attacks += usize::from(unblockable_battle);
                    used.blocks_followed_by_counters += usize::from(blocked_uncountered);
                    blocked_uncountered = false;
                    let ended_the_step = trace.events().iter().any(|event| {
                        matches!(event, Event::PlayerStateChanged { state, value, .. }
                            if state.as_str() == "block_step_over"
                                && *value == FieldValue::Bool(true))
                    });
                    let had_a_blocker = zones.iter().any(|(card, zone)| {
                        zone.as_str() == "character_area"
                            && owners.get(card) == Some(&player)
                            && !rested.contains(card)
                            && has(card, "blocker")
                    });
                    used.counters_that_ended_the_block_step +=
                        usize::from(ended_the_step && had_a_blocker);
                }
                "pass_turn" => {
                    turn += 1;
                    used.given_don_returned_at_refresh += trace
                        .events()
                        .iter()
                        .filter(|event| {
                            matches!(event, Event::CardMoved { from, to, .. }
                                if from.as_str() == "given_don" && to.as_str() == "cost_area")
                        })
                        .count();
                }
                _ => {}
            }
        }
        for event in trace.events() {
            match event {
                Event::CardMoved { card, to, .. } => {
                    zones.insert(*card, to.as_str().to_string());
                }
                Event::CardStateChanged {
                    card,
                    state,
                    value: FieldValue::Bool(value),
                } if state.as_str() == "recently_played" => {
                    if *value {
                        recently_played.insert(*card);
                    } else {
                        recently_played.remove(card);
                    }
                }
                Event::CardStateChanged {
                    card,
                    state,
                    value: FieldValue::Bool(value),
                } if state.as_str() == "tapped" => {
                    if *value {
                        rested.insert(*card);
                    } else {
                        rested.remove(card);
                    }
                }
                Event::CardStateChanged {
                    card,
                    state,
                    value: FieldValue::Int(value),
                } if state.as_str() == "given_don_power" => {
                    given_power.insert(*card, *value);
                }
                Event::PlayerStateChanged {
                    state,
                    value: FieldValue::Int(value),
                    ..
                } if state.as_str() == "battle_bonus" => bonus = *value,
                _ => {}
            }
        }
    }
    if let Some(outcome) = game.state.outcome() {
        if let [loss] = outcome.losses() {
            match loss.reason.as_str() {
                "life_out" => used.life_out_losses += 1,
                "deck_out" => used.deck_out_losses += 1,
                _ => {}
            }
        }
    }
    (used, failures)
}

/// The Characters that are K.O.'d in one transition, read from its Events and not from their
/// `knocked_out`: the target of the attack it resolves, if it moved to the trash, and, in an Answer,
/// a Character of the other Player that moved to the trash (`ash_viper` chooses an opponent's, and
/// `pyre_keeper`, which is no K.O., its controller's own).
fn knocked_out_in(
    action: &Action,
    events: &[Event],
    owners: &BTreeMap<CardInstanceId, PlayerId>,
) -> BTreeSet<CardInstanceId> {
    let target = match events.first() {
        Some(Event::ItemResolved { item }) if matches!(&item.source, StackSource::Action(id) if id.as_str() == "attack") => {
            item.bound
                .iter()
                .find(|bound| bound.param.as_str() == "target")
                .map(|bound| bound.card)
        }
        _ => None,
    };
    let answerer = match action {
        Action::Answer { player, .. } => Some(*player),
        _ => None,
    };
    events
        .iter()
        .filter_map(|event| match event {
            Event::CardMoved { card, from, to, .. }
                if from.as_str() == "character_area" && to.as_str() == "trash" =>
            {
                Some(*card)
            }
            _ => None,
        })
        .filter(|card| {
            target == Some(*card)
                || answerer.is_some_and(|player| owners.get(card) != Some(&player))
        })
        .collect()
}

/// The cards the Events move from the zone `from` to the zone `to`, in order.
fn moves<'a>(
    events: &'a [Event],
    from: &'a str,
    to: &'a str,
) -> impl Iterator<Item = CardInstanceId> + 'a {
    events.iter().filter_map(move |event| match event {
        Event::CardMoved {
            card,
            from: source,
            to: destination,
            ..
        } if source.as_str() == from && destination.as_str() == to => Some(*card),
        _ => None,
    })
}

/// Whether the Events move a card from the DON!! deck to the cost area, as the [On K.O.] ability of
/// `grave_beetle` does.
fn moves_a_don_card_in(events: &[Event]) -> bool {
    events.iter().any(|event| {
        matches!(event, Event::CardMoved { from, to, .. }
            if from.as_str() == "don_deck" && to.as_str() == "cost_area")
    })
}

/// The instance states of the Card Type `card_type` and their initial values, read from the
/// definition, so a state that the ruleset adds later is checked too. `knocked_out` is the one a
/// card keeps after it left the Character area by a K.O.
fn initial_states<'a>(
    ruleset: &'a DeclarativeRuleset,
    card_type: &str,
) -> Vec<(&'a str, FieldValue)> {
    ruleset
        .definition()
        .card_type(&CardTypeId::new(card_type))
        .unwrap_or_else(|| panic!("the Leader Ruleset has the Card Type `{card_type}`"))
        .instance_state()
        .iter()
        .map(|state| match state.init() {
            Initializer::Literal(value) => (state.name().as_str(), value.clone()),
            Initializer::FromField(field) => panic!(
                "`{}` starts at the field `{}`, which this check does not read",
                state.name().as_str(),
                field.as_str()
            ),
        })
        .collect()
}

/// The Invariant of a new card (ADR-0083, ADR-0084), over every transition of one Game: every
/// Character that a `CardMoved` took out of the Character area, and every Stage it took out of the
/// Stage area, ends the transition with its initial states, `knocked_out` excepted, and
/// `knocked_out` is true exactly for the K.O.s. The states are followed
/// from the `CardStateChanged` Events, and only the moved cards are read. A `grave_beetle` that is
/// trashed without a K.O. moves no DON!! card.
fn new_card_failures(ruleset: &DeclarativeRuleset, game: &SelfPlayGame) -> Vec<String> {
    let states_of_a_character = initial_states(ruleset, "character");
    let states_of_a_stage = initial_states(ruleset, "stage");
    let definitions = definitions_of(game);
    let owners = owners_of(game);
    let mut states: BTreeMap<(CardInstanceId, &str), &FieldValue> = BTreeMap::new();
    let mut failures = Vec::new();
    for (step, (action, trace)) in game.record.actions().iter().zip(&game.traces).enumerate() {
        let mut left = Vec::new();
        for event in trace.events() {
            match event {
                Event::CardStateChanged { card, state, value } => {
                    states.insert((*card, state.as_str()), value);
                }
                Event::CardMoved { card, from, .. } if from.as_str() == "character_area" => {
                    left.push((*card, &states_of_a_character));
                }
                Event::CardMoved { card, from, .. } if from.as_str() == "stage_area" => {
                    left.push((*card, &states_of_a_stage));
                }
                _ => {}
            }
        }
        let knocked_out = knocked_out_in(action, trace.events(), &owners);
        for (card, states_of_its_type) in left {
            for &(name, ref initial) in states_of_its_type {
                let expected = if name == "knocked_out" {
                    FieldValue::Bool(knocked_out.contains(&card))
                } else {
                    initial.clone()
                };
                let found = states.get(&(card, name)).copied().unwrap_or(initial);
                if *found != expected {
                    failures.push(format!(
                        "step {step}: {card:?} left its area with `{name}` {found:?}, not {expected:?}"
                    ));
                }
            }
            if !knocked_out.contains(&card)
                && definitions[&card].as_str() == "grave_beetle"
                && moves_a_don_card_in(trace.events())
            {
                failures.push(format!(
                    "step {step}: the [On K.O.] of {card:?} woke without a K.O."
                ));
            }
        }
    }
    failures
}

/// What one given DON!! card adds to its host's `given_don_power` (ADR-0081).
const POWER_PER_DON: i64 = 1000;

/// The most cards a Player may have in each area that has a limit (ticket [73], ADR-0084): 5
/// Characters and 1 Stage.
const AREA_LIMITS: [(&str, usize); 2] = [("character_area", 5), ("stage_area", 1)];

/// The Invariant of the area limits over one GameState: no Player has more cards in an area than its
/// limit. `None` when it holds.
fn area_limit_failure(state: &tcg_engine::declarative::GameState) -> Option<String> {
    for &player in state.player_order().players() {
        for (area, limit) in AREA_LIMITS {
            // A zone that is missing fails the check: it is never counted as empty.
            let Some(held) = state.zone(player, &tcg_engine::ruleset_definition::ZoneId::new(area))
            else {
                return Some(format!("Player {}: there is no zone `{area}`", player.0));
            };
            if held.len() > limit {
                return Some(format!(
                    "Player {}: `{area}` holds {} cards, more than {limit}",
                    player.0,
                    held.len()
                ));
            }
        }
    }
    None
}

/// `area_limit_failure` over every GameState of one Game: the Empty GameState with the Events applied
/// one by one, judged after each `CardMoved` into a limited area, the only way a count grows.
fn area_limit_failures(game: &SelfPlayGame) -> Vec<String> {
    let mut state = game.creation.empty.clone();
    let events = std::iter::once(game.creation.opening.trace.events())
        .chain(game.traces.iter().map(|trace| trace.events()))
        .flatten();
    for event in events {
        state
            .apply(event)
            .expect("the Event of a played Game applies");
        let enters = matches!(event, Event::CardMoved { to, .. }
            if AREA_LIMITS.iter().any(|(area, _)| to.as_str() == *area));
        if enters {
            if let Some(failure) = area_limit_failure(&state) {
                return vec![failure];
            }
        }
    }
    area_limit_failure(&state).into_iter().collect()
}

#[test]
fn area_limit_failure_names_a_state_with_a_sixth_character_or_a_second_stage() {
    let ruleset = leader();
    let creation = ruleset
        .create_game(&leader_decks(&ruleset), Seed(1))
        .expect("the decks create a game");
    let opening = creation.opening.state;
    let card_types = |card: &tcg_engine::declarative::CardInstanceId| {
        let definition = opening.card(*card).expect("the card exists").definition();
        ruleset
            .catalog()
            .card(definition)
            .expect("the card is in the catalog")
            .card_type()
            .as_str()
    };
    let player = PlayerId(0);
    let deck = tcg_engine::ruleset_definition::ZoneId::new("deck");
    for (area, limit, card_type) in [
        ("character_area", 5, "character"),
        ("stage_area", 1, "stage"),
    ] {
        let cards: Vec<CardInstanceId> = opening
            .zone(player, &deck)
            .expect("the deck exists")
            .iter()
            .filter(|card| card_types(card) == card_type)
            .copied()
            .take(limit + 1)
            .collect();
        assert_eq!(
            cards.len(),
            limit + 1,
            "the deck holds enough `{card_type}`"
        );
        let mut state = opening.clone();
        for (count, card) in (1..).zip(cards) {
            state
                .apply(&Event::CardMoved {
                    card,
                    player,
                    from: deck.clone(),
                    to: tcg_engine::ruleset_definition::ZoneId::new(area),
                })
                .expect("the arranged Event is accepted");
            let failure = area_limit_failure(&state);
            assert_eq!(
                failure.is_some(),
                count > limit,
                "{count} cards in `{area}`: {failure:?}"
            );
        }
    }
}

/// The Invariant of given DON!! cards (ADR-0073, ADR-0081): every Leader and Character, wherever it
/// is, has a `given_don_power` of 1000 times its `given_don_count`, and each Player's `given_don`
/// zone holds as many cards as the `given_don_count` of their Leader and of their Characters in the
/// Character area add up to. `None` when it holds.
fn given_don_failure(
    ruleset: &DeclarativeRuleset,
    state: &tcg_engine::declarative::GameState,
) -> Option<String> {
    let count = tcg_engine::ruleset_definition::StateName::new("given_don_count");
    let power = tcg_engine::ruleset_definition::StateName::new("given_don_power");
    for card in state.cards() {
        // A card the catalog does not hold fails the check: it cannot be judged.
        let Some(definition) = ruleset.catalog().card(card.definition()) else {
            return Some(format!(
                "{}: no Card Definition in the catalog",
                card.definition().as_str()
            ));
        };
        // A DON!! card and a Stage host nothing.
        if matches!(definition.card_type().as_str(), "don" | "stage") {
            continue;
        }
        match (card.state_value(&count), card.state_value(&power)) {
            (Some(FieldValue::Int(given)), Some(FieldValue::Int(added)))
                if *added == POWER_PER_DON * given => {}
            states => {
                return Some(format!(
                    "{}: `given_don_count` and `given_don_power` are {states:?}",
                    card.definition().as_str()
                ));
            }
        }
    }
    for &player in state.player_order().players() {
        let zone = |id: &str| {
            state
                .zone(player, &tcg_engine::ruleset_definition::ZoneId::new(id))
                .map(<[CardInstanceId]>::to_vec)
        };
        let (Some(leader), Some(characters), Some(given)) = (
            zone("leader_area"),
            zone("character_area"),
            zone("given_don"),
        ) else {
            return Some(format!(
                "Player {}: a zone of the hosts is missing",
                player.0
            ));
        };
        let mut sum: i64 = 0;
        for host in leader.into_iter().chain(characters) {
            // A host without the state fails the check: it is never counted as 0.
            match state.card(host).and_then(|card| card.state_value(&count)) {
                Some(FieldValue::Int(given)) => sum += given,
                other => {
                    return Some(format!(
                        "Player {}: the host {host:?} has the `given_don_count` {other:?}",
                        player.0
                    ));
                }
            }
        }
        let held = i64::try_from(given.len()).ok();
        if held != Some(sum) {
            return Some(format!(
                "Player {}: `given_don` holds {held:?} cards, their hosts' `given_don_count` add up to {sum}",
                player.0
            ));
        }
    }
    None
}

/// The Invariant of the Battle (ADR-0074, ADR-0083): a Game that has ended has no Battle going on,
/// so every Player's `attacking`, `block_step_over` and `battle_bonus` are at their init values in
/// the final GameState. The one exception is a Game that ended in an `attack` itself, by the
/// attacker's [When Attacking] draw of their last deck card: the last Action is that `attack` and
/// the only Loss is the attacker's `deck_out`. That attack never resolves, so the attacker's
/// `attacking` stays true. `None` when it holds.
fn battle_failure(
    last: Option<&Action>,
    state: &tcg_engine::declarative::GameState,
) -> Option<String> {
    let read = |player, name: &str| {
        state
            .player_state_value(
                player,
                &tcg_engine::ruleset_definition::PlayerStateId::new(name),
            )
            .cloned()
    };
    let attacker = last
        .and_then(declared)
        .and_then(|(player, id, _)| (id.as_str() == "attack").then_some(player))
        .filter(|&player| {
            state.outcome().is_some_and(|outcome| {
                matches!(outcome.losses(), [loss]
                    if loss.player == player && loss.reason.as_str() == "deck_out")
            })
        });
    for &player in state.player_order().players() {
        let rest = (
            read(player, "attacking"),
            read(player, "block_step_over"),
            read(player, "battle_bonus"),
        );
        let expected = (
            Some(FieldValue::Bool(attacker == Some(player))),
            Some(FieldValue::Bool(false)),
            Some(FieldValue::Int(0)),
        );
        if rest != expected {
            return Some(format!(
                "Player {}: the Battle states at the end of the Game are {rest:?}",
                player.0
            ));
        }
    }
    None
}

/// Whether one transition's Events hold both ways to lose: a draw from the empty Life area and a
/// Loss for `deck_out`.
fn hits_and_decks_out(events: &[Event]) -> bool {
    let hit = events.iter().any(|event| {
        matches!(event, Event::DrawFromEmptyZone { zone, .. } if zone.as_str() == "life_area")
    });
    let decked_out = events.iter().any(|event| {
        matches!(event, Event::GameEnded { losses }
            if losses.iter().any(|loss| loss.reason.as_str() == "deck_out"))
    });
    hit && decked_out
}

/// Every check of the Leader Games over one Game, for each caller that plays them: the coverage
/// counts `leader_use` reads, with the assertions it makes on the way, and every failure, each
/// naming its Seed.
fn leader_game_checks(
    ruleset: &DeclarativeRuleset,
    seed: u64,
    game: &SelfPlayGame,
) -> (LeaderUse, Vec<String>) {
    let (counts, mut failures) = leader_use(ruleset, game);
    failures.extend(
        given_don_failure(ruleset, &game.state)
            .into_iter()
            .chain(battle_failure(game.record.actions().last(), &game.state))
            .chain(new_card_failures(ruleset, game))
            .chain(area_limit_failures(game))
            .map(|failure| format!("seed {seed}: {failure}")),
    );
    (counts, failures)
}

/// What the Games of one Leader Seed Range gave beyond the shared `SeedRangePlay`: the coverage
/// counts, the drawn Games, the Losses by reason and the transitions that would end in a draw.
#[derive(Debug, Default, Clone)]
struct LeaderRangeUse {
    /// The coverage counts of the range's Games, summed.
    counts: LeaderUse,
    /// The Games of the range that ended in a drawn Game.
    drawn: usize,
    /// The Losses of the range's Games for `life_out`, then for `deck_out`.
    losses: (usize, usize),
    /// The transitions (creation included) that hold a draw from an empty `life_area` and a Loss for
    /// `deck_out` at once: the only way a Game of this ruleset could be drawn.
    transitions_with_both_defeats: usize,
}

/// Plays every Seed of the Seed Range `seeds` under `Checks::EngineOnly` (the nine engine
/// Invariants; the observation Invariants run over a Seed subset, ADR-0053) and checks each Game.
/// Failures are collected as data, never raised, so the part test reports its own lines.
fn play_seed_range(seeds: std::ops::Range<u64>) -> SeedRangePlay<LeaderRangeUse> {
    let ruleset = leader();
    let decks = leader_decks(&ruleset);
    let mut play = SeedRangePlay {
        failures: Vec::new(),
        longest: 0,
        digests: Vec::new(),
        used: LeaderRangeUse::default(),
        round_trips: 0,
    };
    for seed in seeds {
        match self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::EngineOnly) {
            Ok(game) => {
                play.round_trips += 1;
                play.failures
                    .extend(record_round_trip_failure(&ruleset, &game.record));
                let (counts, failures) = leader_game_checks(&ruleset, seed, &game);
                play.used.counts.add(counts);
                play.failures.extend(failures);
                for events in std::iter::once(game.creation.opening.trace.events())
                    .chain(game.traces.iter().map(|trace| trace.events()))
                {
                    play.used.transitions_with_both_defeats +=
                        usize::from(hits_and_decks_out(events));
                }
                match game.state.outcome() {
                    None => play
                        .failures
                        .push(format!("seed {seed}: the Game has no Terminal Outcome")),
                    Some(outcome) => {
                        play.used.drawn += usize::from(outcome.is_drawn_game());
                        for loss in outcome.losses() {
                            match loss.reason.as_str() {
                                "life_out" => play.used.losses.0 += 1,
                                "deck_out" => play.used.losses.1 += 1,
                                other => play
                                    .failures
                                    .push(format!("seed {seed}: unknown reason `{other}`")),
                            }
                        }
                    }
                }
                if game.trigger_cap_rejections != TriggerCapRejections::Counted(0) {
                    play.failures.push(format!(
                        "seed {seed}: {}, but no shipped deck lists a card that reaches the cap",
                        game.trigger_cap_rejections
                    ));
                }
                play.longest = play.longest.max(game.record.actions().len());
                play.digests.push(digest_line(seed, &game));
            }
            Err(failure) => play.failures.push(failure.to_string()),
        }
    }
    play
}

/// The Seed Ranges of the pinned Seeds, one write-once cache shared by the part tests and the
/// joining test (ADR-0040, ADR-0053's shared helper).
static SEED_RANGES: SeedRangeCache<SeedRangePlay<LeaderRangeUse>> =
    SeedRangeCache::new(PINNED_SEEDS);

fn seed_range(part: usize) -> &'static SeedRangePlay<LeaderRangeUse> {
    SEED_RANGES.get(part, play_seed_range)
}

/// The part tests assert, for every Game of their Seed Range: a Terminal Outcome, a Game Record that
/// round-trips over the Wire Format, `TriggerCapRejections::Counted(0)` and no `FailureKind`.
fn assert_seed_range_holds(part: usize) {
    let play = seed_range(part);
    assert!(
        play.failures.is_empty(),
        "Seeds {:?}:\n{}",
        seeds_of_range(PINNED_SEEDS, part),
        play.failures.join("\n")
    );
}

/// The part tests below are written by hand for four Seed Ranges: changing `PARTS` means renaming
/// them (ADR-0040).
const _: () = assert!(
    PARTS == 4,
    "the part tests are written for four Seed Ranges: add or remove part tests and rename them"
);

#[test]
fn leader_self_play_ends_every_game_over_seeds_0_to_250_with_every_engine_invariant_holding() {
    assert_seed_range_holds(0);
}

#[test]
fn leader_self_play_ends_every_game_over_seeds_250_to_500_with_every_engine_invariant_holding() {
    assert_seed_range_holds(1);
}

#[test]
fn leader_self_play_ends_every_game_over_seeds_500_to_750_with_every_engine_invariant_holding() {
    assert_seed_range_holds(2);
}

#[test]
fn leader_self_play_ends_every_game_over_seeds_750_to_1000_with_every_engine_invariant_holding() {
    assert_seed_range_holds(3);
}

#[test]
fn the_leader_seed_ranges_cover_seeds_0_to_1000_once() {
    assert_ranges_cover_once(PINNED_SEEDS);
}

/// The last step: the coverage counts summed over every Seed Range, and the Leader Self-Play Pin
/// compared whole over the digest lines of all 1,000 Seeds in Seed order. It reads the Seed Ranges
/// through the same cache as the part tests (ADR-0040), so each range is played once per process.
#[test]
fn leader_self_play_covers_every_leader_use_and_matches_the_pin_over_1000_seeds() {
    let plays: Vec<&SeedRangePlay<LeaderRangeUse>> = every_range(seed_range);
    for (part, play) in plays.iter().enumerate() {
        assert!(
            play.failures.is_empty(),
            "the Seeds {:?} have failures, listed by the part test for that Seed Range",
            seeds_of_range(PINNED_SEEDS, part)
        );
    }
    let longest = plays.iter().map(|play| play.longest).max().unwrap_or(0);
    // Every Game Record of the 1,000 Seeds was written and read back (the part tests list any
    // failure), so a range that skipped its round trips fails here.
    assert_eq!(
        plays.iter().map(|play| play.round_trips).sum::<usize>(),
        usize::try_from(PINNED_SEEDS).expect("a small count"),
        "the Game Records round-tripped over the Wire Format"
    );
    let mut used = LeaderUse::default();
    let mut digests = Vec::new();
    let (mut drawn, mut life_out, mut deck_out) = (0, 0, 0);
    for play in &plays {
        used.add(play.used.counts);
        digests.extend(play.digests.iter().cloned());
        drawn += play.used.drawn;
        life_out += play.used.losses.0;
        deck_out += play.used.losses.1;
    }
    // Reported, not asserted: the Losses by reason, the drawn Games, the longest Game in Actions,
    // and every count.
    println!(
        "leader self-play, Seeds 0..{PINNED_SEEDS}: {life_out} life_out losses, {deck_out} deck_out losses, {drawn} drawn Games, longest {longest} Actions; {used:?}"
    );
    assert!(
        longest * 2 < MAX_STEPS,
        "the Step Cap of {MAX_STEPS} has no headroom over the longest Game ({longest} Actions)"
    );

    // The Uniform Random Policy reaches every count of this list over the 1,000 Games. A count of 0
    // means the sample decks stopped reaching a rule; change the decks, not the policy. `deck_out`
    // is not on the list: the shipped decks give no deck-out over these Seeds, and
    // `leader_self_play_with_a_main_deck_of_25_ends_games_by_deck_out_over_seeds_0_to_100` covers it
    // (ADR-0083).
    for (name, count) in [
        ("character_plays", used.character_plays),
        (
            "character_attacks_character",
            used.character_attacks_character,
        ),
        ("character_attacks_leader", used.character_attacks_leader),
        ("leader_attacks_character", used.leader_attacks_character),
        ("leader_attacks_leader", used.leader_attacks_leader),
        ("ties", used.ties),
        ("failed_attacks", used.failed_attacks),
        ("life_cards_moved", used.life_cards_moved),
        ("don_given_to_leader", used.don_given_to_leader),
        ("don_given_to_character", used.don_given_to_character),
        ("given_don_decided_attacks", used.given_don_decided_attacks),
        (
            "hosts_with_given_don_defeated",
            used.hosts_with_given_don_defeated,
        ),
        (
            "given_don_returned_at_refresh",
            used.given_don_returned_at_refresh,
        ),
        ("blocks", used.blocks),
        (
            "blocks_followed_by_counters",
            used.blocks_followed_by_counters,
        ),
        (
            "counters_that_ended_the_block_step",
            used.counters_that_ended_the_block_step,
        ),
        ("counters", used.counters),
        ("counter_decided_battles", used.counter_decided_battles),
        ("on_play_fired", used.on_play_fired),
        (
            "when_attacking_fired_by_leader",
            used.when_attacking_fired_by_leader,
        ),
        (
            "when_attacking_fired_by_character",
            used.when_attacking_fired_by_character,
        ),
        ("ko_fired_after_a_battle", used.ko_fired_after_a_battle),
        ("ko_fired_after_an_effect", used.ko_fired_after_an_effect),
        (
            "characters_returned_to_the_hand",
            used.characters_returned_to_the_hand,
        ),
        (
            "returned_characters_played_again",
            used.returned_characters_played_again,
        ),
        (
            "characters_trashed_without_a_ko",
            used.characters_trashed_without_a_ko,
        ),
        ("on_ko_not_woken", used.on_ko_not_woken),
        ("own_turn_attacks", used.own_turn_attacks),
        (
            "rush_attacks_on_the_turn_of_play",
            used.rush_attacks_on_the_turn_of_play,
        ),
        ("phase_activates_by_leader", used.phase_activates_by_leader),
        (
            "phase_activates_by_character",
            used.phase_activates_by_character,
        ),
        (
            "once_per_turn_reused_on_a_later_turn",
            used.once_per_turn_reused_on_a_later_turn,
        ),
        ("life_out_losses", used.life_out_losses),
        ("refresh_phases", used.refresh_phases),
        ("draw_phases", used.draw_phases),
        ("don_phases", used.don_phases),
        (
            "characters_trashed_for_the_limit",
            used.characters_trashed_for_the_limit,
        ),
        ("stage_plays", used.stage_plays),
        ("stages_replaced", used.stages_replaced),
        ("phase_activates_by_stage", used.phase_activates_by_stage),
        ("stage_modifier_attacks", used.stage_modifier_attacks),
        (
            "double_attack_hits_on_two_or_more_life_cards",
            used.double_attack_hits_on_two_or_more_life_cards,
        ),
        (
            "double_attack_hits_on_exactly_one_life_card",
            used.double_attack_hits_on_exactly_one_life_card,
        ),
        ("life_cards_banished", used.life_cards_banished),
        ("banish_double_attack_hits", used.banish_double_attack_hits),
        (
            "unblockable_attacks_with_an_active_blocker",
            used.unblockable_attacks_with_an_active_blocker,
        ),
        (
            "counters_against_unblockable_attacks",
            used.counters_against_unblockable_attacks,
        ),
        (
            "rush_character_attacks_on_the_turn_of_play",
            used.rush_character_attacks_on_the_turn_of_play,
        ),
    ] {
        assert!(
            count >= 1,
            "coverage count {name} is 0 over Seeds 0..1000: {used:?}"
        );
    }
    // No attack Fizzles (ADR-0075): the open item of ADR-0074 stays open until a catalog lets a
    // bound card leave while the window `battle` is open.
    assert_eq!(used.fizzled_attacks, 0, "no attack Fizzles in v8");
    // Every Game ends in a Loss, by one reason, and none is drawn.
    assert_eq!(life_out, used.life_out_losses);
    assert_eq!(deck_out, used.deck_out_losses);
    assert_eq!(
        life_out + deck_out,
        usize::try_from(PINNED_SEEDS).expect("a small count")
    );
    assert_eq!(drawn, 0, "no Game of this ruleset is drawn");

    // The summed counts are exactly the ones ADR-0085 measured, so a broken sum over the Seed Ranges
    // fails here and not only a count of 0. If the decks or the policy change on purpose, update the
    // values with the pin.
    assert_eq!(
        used,
        LeaderUse {
            character_plays: 12256,
            character_attacks_character: 5162,
            character_attacks_leader: 9537,
            leader_attacks_character: 3334,
            leader_attacks_leader: 6256,
            ties: 3822,
            failed_attacks: 10873,
            life_cards_moved: 7099,
            don_given_to_leader: 24780,
            don_given_to_character: 40944,
            given_don_decided_attacks: 3418,
            hosts_with_given_don_defeated: 4199,
            given_don_returned_at_refresh: 47514,
            blocks: 935,
            // Ticket [72] (ADR-0083): the two counts of the Block Step. Every count of this list is
            // re-measured over v8 (ADR-0085).
            blocks_followed_by_counters: 363,
            counters_that_ended_the_block_step: 1101,
            counters: 20043,
            counter_decided_battles: 4644,
            // Ticket [66]: the counts of abilities (ADR-0075); ticket [72] adds those of a Character
            // that leaves the Character area (ADR-0083).
            on_play_fired: 1194,
            when_attacking_fired_by_leader: 2365,
            when_attacking_fired_by_character: 392,
            ko_fired_after_a_battle: 64,
            ko_fired_after_an_effect: 10,
            characters_returned_to_the_hand: 227,
            returned_characters_played_again: 60,
            characters_trashed_without_a_ko: 664,
            on_ko_not_woken: 45,
            own_turn_attacks: 645,
            rush_attacks_on_the_turn_of_play: 311,
            // Ticket [67]: the counts of Main-phase abilities (ADR-0076).
            phase_activates_by_leader: 2054,
            phase_activates_by_character: 819,
            once_per_turn_reused_on_a_later_turn: 1282,
            fizzled_attacks: 0,
            life_out_losses: 1000,
            // The shipped decks of 50 cards give no deck-out. The Loss is covered over Seeds by
            // `leader_self_play_with_a_main_deck_of_25_ends_games_by_deck_out_over_seeds_0_to_100`
            // (ADR-0083).
            deck_out_losses: 0,
            // Ticket [70] (ADR-0081): the Start phase is three phases, each begun once for each Turn
            // of each Game.
            refresh_phases: 18364,
            draw_phases: 18364,
            don_phases: 18364,
            // Ticket [73] (ADR-0084): the counts of the Character limit and of Stage cards.
            characters_trashed_for_the_limit: 480,
            stage_plays: 2274,
            stages_replaced: 816,
            phase_activates_by_stage: 1260,
            stage_modifier_attacks: 3366,
            // Ticket [74] (ADR-0085): the counts of the attack keywords.
            double_attack_hits_on_two_or_more_life_cards: 453,
            double_attack_hits_on_exactly_one_life_card: 145,
            life_cards_banished: 466,
            banish_double_attack_hits: 135,
            unblockable_attacks_with_an_active_blocker: 66,
            counters_against_unblockable_attacks: 429,
            rush_character_attacks_on_the_turn_of_play: 70,
        },
        "the coverage counts over Seeds 0..1000 are not the ones of ADR-0085's table"
    );

    // The same Games, played once: their Game Records and Event Traces are the pinned ones.
    if let Some(difference) = pin_difference(DIGESTS, &digests) {
        panic!(
            "{difference}\nIf the change is deliberate, run: cargo test -p tcg-selfplay --test selfplay -- --ignored regenerate_leader_self_play_digests\n(coverage so far: {used:?}, longest Game {longest} Actions)"
        );
    }
}

/// Rewrites the pin of the 1,000 Leader Games. Run it by name when a rule, an Event's shape or a
/// shipped Leader deck changes on purpose, and read the diff before committing it. It writes that
/// one file.
#[test]
#[ignore = "deliberate update: rewrites the Leader self-play pin"]
fn regenerate_leader_self_play_digests() {
    let ruleset = leader();
    let decks = leader_decks(&ruleset);
    let mut text = String::new();
    for seed in 0..PINNED_SEEDS {
        let game = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::On)
            .expect("the Game is played");
        text.push_str(&digest_line(seed, &game));
    }
    std::fs::write(DIGESTS_PATH, text).expect("the Leader self-play pin is written");
}

/// The main deck of both Players in the deck-out Games: 25 shipped cards, most of which draw.
const SHORT_MAIN_DECK: [(&str, u32); 7] = [
    ("herald_finch", 4),
    ("pyre_keeper", 4),
    ("raider_wolf", 4),
    ("harbor_crane", 4),
    ("tinker_mole", 4),
    ("pebble_imp", 4),
    ("thistle_fox", 1),
];

/// A deck-out over Seeds (ADR-0083). The shipped decks of 50 cards give none over the pinned Seeds,
/// so this plays the real Leader Ruleset with one edit of its text, a main deck of 25 cards, over
/// the shipped catalog, with the same engine Invariants and every check of the Leader Games
/// (`leader_game_checks`). Every Game ends, none is drawn, and the count of deck-outs is pinned.
#[test]
fn leader_self_play_with_a_main_deck_of_25_ends_games_by_deck_out_over_seeds_0_to_100() {
    let text = edit(
        LEADER_RULESET,
        "size: 50, max_copies: 4",
        "size: 25, max_copies: 4",
    );
    let ruleset = ruleset_from(&text, LEADER_CATALOG);
    let main_deck: String = SHORT_MAIN_DECK
        .iter()
        .map(|(id, count)| format!("      - {{ card: {id}, count: {count} }}\n"))
        .collect();
    let decks: Vec<DeckList> = ["marshal_veyra", "keeper_odran"]
        .iter()
        .map(|leader| {
            let yaml = format!(
                "inputs:
  - input: leader
    cards:
      - {{ card: {leader}, count: 1 }}
  - input: main_deck
    cards:
{main_deck}  - input: don_deck
    cards:
      - {{ card: don, count: 10 }}
"
            );
            load_deck_list(ruleset.definition(), ruleset.catalog(), &yaml)
                .expect("the short deck is legal")
        })
        .collect();

    let mut failures = Vec::new();
    let (mut deck_out, mut life_out, mut drawn) = (0, 0, 0);
    let mut transitions_with_both_defeats = 0;
    for seed in 0..100 {
        let game = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::EngineOnly)
            .unwrap_or_else(|failure| panic!("{failure}"));
        failures.extend(leader_game_checks(&ruleset, seed, &game).1);
        transitions_with_both_defeats += std::iter::once(game.creation.opening.trace.events())
            .chain(game.traces.iter().map(|trace| trace.events()))
            .filter(|events| hits_and_decks_out(events))
            .count();
        match game.state.outcome() {
            None => failures.push(format!("seed {seed}: the Game has no Terminal Outcome")),
            Some(outcome) => {
                drawn += usize::from(outcome.is_drawn_game());
                for loss in outcome.losses() {
                    match loss.reason.as_str() {
                        "deck_out" => deck_out += 1,
                        "life_out" => life_out += 1,
                        other => failures.push(format!("seed {seed}: unknown reason `{other}`")),
                    }
                }
            }
        }
    }
    println!("main deck of 25, Seeds 0..100: {deck_out} deck_out losses, {life_out} life_out");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(drawn, 0, "no Game is drawn");
    assert_eq!(deck_out + life_out, 100, "every Game ends in one Loss");
    assert!(deck_out >= 1, "no Game ended by a deck-out");
    assert!(
        life_out >= 1,
        "no Game ended by a hit on an empty Life area"
    );
    assert_eq!(
        transitions_with_both_defeats, 0,
        "no transition hits an empty Life area and empties a deck"
    );
    assert_eq!(deck_out, 81, "the deck-outs over Seeds 0..100 are pinned");
}

/// No Game of this ruleset is drawn: a drawn Game needs two Players to lose in one transition. A
/// deck is emptied only by a draw of the Player who acts or whose Turn begins (the Draw Phase, an
/// [On Play] or [When Attacking] draw, `pyre_keeper` in the `Answer` to its Card Choice,
/// `keeper_odran`), and a draw from an empty `life_area` is made by the Pass that resolves a winning
/// `attack`, which draws from no deck. So no transition holds both, and each holds one Player's loss
/// at most. This test shows it over the 1,000 Seeds of the shipped decks, where a hit on an empty
/// Life area happens and no Game ends by a deck-out. The absence of both at once means something
/// only where both happen:
/// `leader_self_play_with_a_main_deck_of_25_ends_games_by_deck_out_over_seeds_0_to_100` asserts it
/// too.
#[test]
fn a_hit_and_a_deck_out_never_fall_in_one_transition() {
    let plays: Vec<&SeedRangePlay<LeaderRangeUse>> = every_range(seed_range);
    let both: usize = plays
        .iter()
        .map(|play| play.used.transitions_with_both_defeats)
        .sum();
    let drawn: usize = plays.iter().map(|play| play.used.drawn).sum();
    let life_out: usize = plays.iter().map(|play| play.used.losses.0).sum();
    assert!(life_out >= 1, "a hit on an empty Life area happens");
    assert_eq!(
        both, 0,
        "no transition hits an empty Life area and empties a deck"
    );
    assert_eq!(drawn, 0, "no Game is drawn");
}

#[test]
fn leader_self_play_is_deterministic_from_the_same_seed() {
    let ruleset = leader();
    let decks = leader_decks(&ruleset);
    for seed in [0, 1, 7, 42] {
        let play = || {
            self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::On)
                .expect("the Game is played")
        };
        let (first, second) = (play(), play());
        assert_eq!(first.record, second.record, "Seed {seed}: the record");
        assert_eq!(first.creation, second.creation, "Seed {seed}: the creation");
        assert_eq!(
            first.traces, second.traces,
            "Seed {seed}: every Event Trace"
        );
        assert_eq!(
            first.state, second.state,
            "Seed {seed}: the final GameState"
        );
    }

    // Another Seed plays another Game.
    let one = self_play(&ruleset, &decks, Seed(0), MAX_STEPS, Checks::On).expect("played");
    let other = self_play(&ruleset, &decks, Seed(1), MAX_STEPS, Checks::On).expect("played");
    assert_ne!(one.record.actions(), other.record.actions());
}

#[test]
fn replay_reproduces_a_leader_game() {
    let ruleset = leader();
    let decks = leader_decks(&ruleset);
    for seed in [0, 3, 11] {
        let game = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::On).expect("played");
        let replay = ruleset
            .replay(&game.record)
            .expect("the record of a self-played Game replays");
        assert_eq!(replay.creation, game.creation, "Seed {seed}: the creation");
        assert_eq!(replay.traces, game.traces, "Seed {seed}: every Event Trace");
        assert_eq!(replay.state, game.state, "Seed {seed}: the final GameState");
        assert!(
            replay.state.outcome().is_some(),
            "Seed {seed}: the Terminal Outcome is reproduced"
        );
        assert_eq!(replay.state.outcome(), game.state.outcome());
    }
}

// ---- the Duel Ruleset is frozen since Phase K (ADR-0069)

/// The frozen Duel Ruleset (Phase K, ADR-0069): the files that make it up, then the files that pin
/// its Games, each with the FNV-1a digest of its bytes. Rule decisions go to the Leader Ruleset from
/// ticket [63] on, so none of these changes. The pinned files are the Golden Snapshots, the Golden
/// Records and the self-play pin, so regenerating one of them by accident (which would leave it
/// matching itself) changes a digest here; the 52 Golden Observed Steps are pinned as one digest
/// (`DUEL_OBSERVED_STEPS_DIGEST`). The digests are those of the files on `main` before ticket [63].
const DUEL_RULESET_FREEZE: [(&str, &str, u64); 14] = [
    (
        "rulesets/duel-ruleset/duel-ruleset.yaml",
        DUEL_RULESET,
        0x16b2_3506_50fc_d2c8,
    ),
    (
        "rulesets/duel-ruleset/duel-ruleset.md",
        include_str!("../../../../rulesets/duel-ruleset/duel-ruleset.md"),
        0xca68_1735_6d03_4756,
    ),
    (
        "rulesets/duel-ruleset/duel-catalog.yaml",
        DUEL_CATALOG,
        0x7357_2510_1e90_9ae6,
    ),
    (
        "rulesets/duel-ruleset/decks/deck-a.yaml",
        DUEL_DECK_A,
        0xbca1_75b3_6783_5f34,
    ),
    (
        "rulesets/duel-ruleset/decks/deck-b.yaml",
        DUEL_DECK_B,
        0x740d_76eb_4d97_8fca,
    ),
    (
        "crates/tcg-loader/tests/golden/duel-direct-kill.trace",
        include_str!("../../../tcg-loader/tests/golden/duel-direct-kill.trace"),
        0xc27f_eb19_8335_443a,
    ),
    (
        "crates/tcg-loader/tests/golden/duel-direct-kill.observed-by-player-0.trace",
        include_str!(
            "../../../tcg-loader/tests/golden/duel-direct-kill.observed-by-player-0.trace"
        ),
        0x87a6_45c2_a7c5_6fa2,
    ),
    (
        "crates/tcg-loader/tests/golden/duel-direct-kill.observed-by-player-1.trace",
        include_str!(
            "../../../tcg-loader/tests/golden/duel-direct-kill.observed-by-player-1.trace"
        ),
        0x1b58_1471_5ea7_97e7,
    ),
    (
        "crates/tcg-loader/tests/golden/duel-direct-kill.record.json",
        include_str!("../../../tcg-loader/tests/golden/duel-direct-kill.record.json"),
        0x0ba4_aa4b_212e_bb8c,
    ),
    (
        "crates/tcg-loader/tests/golden/duel-flip-ambush.trace",
        include_str!("../../../tcg-loader/tests/golden/duel-flip-ambush.trace"),
        0x1a5e_5fc5_fd55_c1f5,
    ),
    (
        "crates/tcg-loader/tests/golden/duel-flip-ambush.observed-by-player-0.trace",
        include_str!(
            "../../../tcg-loader/tests/golden/duel-flip-ambush.observed-by-player-0.trace"
        ),
        0x76d7_0231_c5cd_c982,
    ),
    (
        "crates/tcg-loader/tests/golden/duel-flip-ambush.observed-by-player-1.trace",
        include_str!(
            "../../../tcg-loader/tests/golden/duel-flip-ambush.observed-by-player-1.trace"
        ),
        0xd7a1_332e_0ea7_318d,
    ),
    (
        "crates/tcg-loader/tests/golden/duel-flip-ambush.record.json",
        include_str!("../../../tcg-loader/tests/golden/duel-flip-ambush.record.json"),
        0x1d66_f724_dc09_b1cb,
    ),
    (
        "crates/tcg-selfplay/tests/selfplay/golden/duel-self-play-seeds-0-1000.digest",
        include_str!("golden/duel-self-play-seeds-0-1000.digest"),
        0x30cd_e332_609c_33f9,
    ),
];

/// The directory of the Duel's Golden Observed Steps, and the digest of its files: for each file, in
/// the order of its path relative to the directory (`player-0/00.json` first), the FNV-1a, chained
/// from the start, of the path, a newline, the bytes of the file and a newline.
const DUEL_OBSERVED_STEPS_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../tcg-loader/tests/golden/duel-flip-ambush.observed-steps"
);
const DUEL_OBSERVED_STEPS_DIGEST: u64 = 0x008a_76be_707e_c431;

/// The sorted names of the entries of the directory `path`.
fn sorted_names(path: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(path)
        .unwrap_or_else(|error| panic!("{} cannot be read: {error}", path.display()))
        .map(|entry| {
            entry
                .expect("an entry of the directory")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

fn observed_steps_digest(directory: &str) -> (usize, u64) {
    let root = std::path::Path::new(directory);
    let (mut hash, mut files) = (FNV_START, 0);
    for player in sorted_names(root) {
        for name in sorted_names(&root.join(&player)) {
            let bytes = std::fs::read(root.join(&player).join(&name))
                .expect("a Golden Observed Step is read");
            for part in [format!("{player}/{name}").as_bytes(), b"\n", &bytes, b"\n"] {
                hash = fnv1a(hash, part);
            }
            files += 1;
        }
    }
    (files, hash)
}

#[test]
fn the_duel_ruleset_is_frozen_since_phase_k() {
    let changed: Vec<String> = DUEL_RULESET_FREEZE
        .iter()
        .filter_map(|(name, text, pinned)| {
            let digest = fnv1a(FNV_START, text.as_bytes());
            (digest != *pinned)
                .then(|| format!("{name}: digest {digest:016x}, pinned {pinned:016x}"))
        })
        .collect();
    assert!(
        changed.is_empty(),
        "the Duel Ruleset is frozen since Phase K (ADR-0069), and its Games with it, but these changed:\n{}",
        changed.join("\n")
    );

    let (files, digest) = observed_steps_digest(DUEL_OBSERVED_STEPS_DIR);
    assert_eq!(files, 52, "the Duel Golden Observed Steps are 52 files");
    assert_eq!(
        digest, DUEL_OBSERVED_STEPS_DIGEST,
        "the Duel Golden Observed Steps are frozen since Phase K (ADR-0069), but their digest is {digest:016x}"
    );
}
