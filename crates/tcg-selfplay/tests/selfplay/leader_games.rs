//! The correctness net over the Leader Ruleset (tickets [63] to [67], [70] and [72] to [78], ADR-0069, ADR-0073, ADR-0074, ADR-0075, ADR-0076, ADR-0081, ADR-0083, ADR-0084, ADR-0085, ADR-0087, ADR-0089, ADR-0091, ADR-0094): its sample decks are legal
//! through the engine's Deck List validation; the 1,000 pinned Seeds end with the nine engine
//! Invariants checked (`Checks::EngineOnly`, ADR-0053), counting what the Games exercised and pinning
//! their records and Event Traces (the Leader Self-Play Pin); every Character that leaves the
//! Character area, and every Stage that leaves the Stage area, ends that transition as a new card; no
//! Player ever has more than 5 Characters or more than 1 Stage in play; every hit on a Leader moves
//! as many Life cards as its damage and the Life area allow, to the damage area, where their owner
//! takes each or uses its [Trigger] (ADR-0091), or, with [Banish], to the trash; Games replay exactly and are
//! deterministic from the same Seed; a hit on an empty Life area and a deck-out never fall in one
//! transition, so no Game is drawn; and the Duel Ruleset is frozen since this Phase.
//!
//! Everything runs on the real Leader Ruleset, catalog and sample decks. The Records of Seeds
//! `0..100` are replayed from the wire in `wire_replay.rs`, the observation Invariants over them in
//! `observation_subsets.rs`.

use std::sync::LazyLock;
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{Action, Event, Loss, LossReason};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::Ruleset;
use tcg_engine::ruleset_definition::{FieldName, FieldValue, PlayerStateId};

use tcg_selfplay::{never_together, self_play, Checks, TriggerCapRejections};

use crate::common::{
    digest_line, edit, fnv1a, leader, leader_decks, pin_difference, record_round_trip_failure,
    ruleset_from, steps, DUEL_CATALOG, DUEL_DECK_A, DUEL_DECK_B, DUEL_RULESET, FNV_START,
    LEADER_CATALOG, LEADER_DECK_A, LEADER_DECK_B, LEADER_RULESET, MAX_STEPS,
};
use crate::leader_checks::{leader_game_checks, LeaderUse};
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
        // The engine's validation accepts the deck: one Leader, 50 Characters, Stages and Event
        // cards with at most 4 copies of each, 10 DON!! cards.
        let deck = load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
            .unwrap_or_else(|error| panic!("deck {name} is not legal: {error:?}"));
        assert_eq!(deck.inputs().len(), 3);
    }

    // The same validation refuses a deck that is not legal, so the check above means something: a
    // fifth copy of a card, and a deck of 49 cards.
    let five_copies = edit(
        LEADER_DECK_A,
        "{ card: rune_scribe,   count: 2 }",
        "{ card: rune_scribe,   count: 5 }",
    );
    assert!(load_deck_list(ruleset.definition(), ruleset.catalog(), &five_copies).is_err());
    let short = edit(
        LEADER_DECK_A,
        "{ card: tinker_mole,   count: 2 }",
        "{ card: tinker_mole,   count: 1 }",
    );
    assert!(load_deck_list(ruleset.definition(), ruleset.catalog(), &short).is_err());

    // The two decks have different colours (ticket [82]): their Leaders are red and blue.
    for (name, yaml, colour) in [("A", LEADER_DECK_A, "red"), ("B", LEADER_DECK_B, "blue")] {
        let deck = load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
            .unwrap_or_else(|error| panic!("deck {name} is not legal: {error:?}"));
        let leader = ruleset
            .catalog()
            .card(deck.inputs()[0].entries()[0].card())
            .expect("the Leader is in the catalog");
        let colours: Vec<&str> = leader
            .enum_set(&FieldName::new("colours"))
            .expect("a Leader has colours")
            .iter()
            .map(|value| value.as_str())
            .collect();
        assert_eq!(colours, [colour], "deck {name}");
    }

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
                play.used.counts += counts;
                play.failures.extend(failures);
                match game.state.outcome() {
                    None => play
                        .failures
                        .push(format!("seed {seed}: the Game has no Terminal Outcome")),
                    Some(outcome) => {
                        play.used.drawn += usize::from(outcome.is_drawn_game());
                        for loss in outcome.losses() {
                            match loss
                                .reason
                                .win_condition()
                                .map_or("conceded", |id| id.as_str())
                            {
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
        used += play.used.counts;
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
        ("battle_effects_begun", used.battle_effects_begun),
        ("turn_effects_begun", used.turn_effects_begun),
        (
            "opponents_next_turn_effects_begun",
            used.opponents_next_turn_effects_begun,
        ),
        (
            "own_next_turn_effects_begun",
            used.own_next_turn_effects_begun,
        ),
        ("power_raised", used.power_raised),
        ("power_lowered", used.power_lowered),
        ("power_set_to_0", used.power_set_to_0),
        ("attack_prohibitions_begun", used.attack_prohibitions_begun),
        ("block_prohibitions_begun", used.block_prohibitions_begun),
        (
            "become_active_prohibitions_begun",
            used.become_active_prohibitions_begun,
        ),
        (
            "be_koed_prohibitions_begun",
            used.be_koed_prohibitions_begun,
        ),
        ("counters_for_another_card", used.counters_for_another_card),
        ("kos_prevented", used.kos_prevented),
        ("untaps_prevented", used.untaps_prevented),
        (
            "end_phases_ending_turn_effects_of_both_players",
            used.end_phases_ending_turn_effects_of_both_players,
        ),
        // Ticket [76] (ADR-0089): Event cards, and the battles they end with no comparison.
        ("main_event_cards_used", used.main_event_cards_used),
        ("counter_event_cards_used", used.counter_event_cards_used),
        (
            "battles_with_event_card_and_character_counters",
            used.battles_with_event_card_and_character_counters,
        ),
        ("event_card_kos", used.event_card_kos),
        (
            "battles_ended_by_a_leaving_attacker",
            used.battles_ended_by_a_leaving_attacker,
        ),
        (
            "battles_ended_by_a_leaving_target",
            used.battles_ended_by_a_leaving_target,
        ),
        ("fizzled_attacks", used.fizzled_attacks),
        // Ticket [77] (ADR-0091): [Trigger].
        ("trigger_questions", used.trigger_questions),
        (
            "trigger_questions_with_one_answer",
            used.trigger_questions_with_one_answer,
        ),
        ("triggers_declined", used.triggers_declined),
        (
            "triggers_used_by_characters",
            used.triggers_used_by_characters,
        ),
        (
            "triggers_used_by_event_cards",
            used.triggers_used_by_event_cards,
        ),
        (
            "triggers_used_on_the_first_damage_of_two",
            used.triggers_used_on_the_first_damage_of_two,
        ),
        (
            "characters_played_by_a_trigger",
            used.characters_played_by_a_trigger,
        ),
        (
            "effects_that_waited_for_the_damage",
            used.effects_that_waited_for_the_damage,
        ),
        // Ticket [78]: the mulligan.
        ("redraws_taken", used.redraws_taken),
        ("redraws_declined", used.redraws_declined),
        // Ticket [80]: the Moments and the timings.
        ("turn_start_effects", used.turn_start_effects),
        ("main_start_effects", used.main_start_effects),
        ("own_turn_end_effects", used.own_turn_end_effects),
        (
            "opponents_turn_end_effects",
            used.opponents_turn_end_effects,
        ),
        ("battle_end_effects", used.battle_end_effects),
        ("event_card_used_effects", used.event_card_used_effects),
        ("on_block_effects", used.on_block_effects),
        (
            "on_opponents_attack_effects",
            used.on_opponents_attack_effects,
        ),
        (
            "battles_ended_in_the_attack_step",
            used.battles_ended_in_the_attack_step,
        ),
        (
            "battles_ended_in_the_block_step",
            used.battles_ended_in_the_block_step,
        ),
        (
            "opponents_turn_decided_attacks",
            used.opponents_turn_decided_attacks,
        ),
        (
            "once_per_turn_used_in_the_opponents_turn",
            used.once_per_turn_used_in_the_opponents_turn,
        ),
        ("effects_lost", used.effects_lost),
        ("don_minus_uses", used.don_minus_uses),
        (
            "don_cards_returned_from_the_cost_area",
            used.don_cards_returned_from_the_cost_area,
        ),
        (
            "don_cards_returned_from_a_host",
            used.don_cards_returned_from_a_host,
        ),
        ("don_minus_two_paid", used.don_minus_two_paid),
        (
            "don_condition_triggered_effects",
            used.don_condition_triggered_effects,
        ),
        ("don_condition_activations", used.don_condition_activations),
        (
            "don_condition_powered_battles",
            used.don_condition_powered_battles,
        ),
        ("don_cards_placed_rested", used.don_cards_placed_rested),
        ("rested_don_cards_given", used.rested_don_cards_given),
        // Ticket [82] (ADR-0102): the effects that name a type, a colour, a card name or an
        // attribute.
        (
            "river_guild_powered_attacks",
            used.river_guild_powered_attacks,
        ),
        ("blue_characters_lowered", used.blue_characters_lowered),
        ("hounds_raised", used.hounds_raised),
        ("slash_characters_lowered", used.slash_characters_lowered),
        (
            "multicolour_characters_raised",
            used.multicolour_characters_raised,
        ),
        ("named_characters_raised", used.named_characters_raised),
        ("guild_characters_raised", used.guild_characters_raised),
    ] {
        assert!(
            count >= 1,
            "coverage count {name} is 0 over Seeds 0..1000: {used:?}"
        );
    }
    // Every Game ends in a Loss, by one reason, and none is drawn.
    assert_eq!(life_out, used.life_out_losses);
    assert_eq!(deck_out, used.deck_out_losses);
    assert_eq!(
        life_out + deck_out,
        usize::try_from(PINNED_SEEDS).expect("a small count")
    );
    assert_eq!(drawn, 0, "no Game of this ruleset is drawn");
    // Every Game asks each of its two Players once whether to redraw.
    assert_eq!(
        used.redraws_taken + used.redraws_declined,
        usize::try_from(2 * PINNED_SEEDS).expect("a small count")
    );

    // The summed counts are exactly the ones ADR-0102 measured, so a broken sum over the Seed Ranges
    // fails here and not only a count of 0. If the decks or the policy change on purpose, update the
    // values with the pin.
    assert_eq!(
        used,
        LeaderUse {
            character_plays: 9873,
            character_attacks_character: 2747,
            character_attacks_leader: 8345,
            leader_attacks_character: 2484,
            leader_attacks_leader: 6645,
            ties: 3687,
            failed_attacks: 7830,
            life_cards_moved: 7260,
            don_given_to_leader: 28258,
            don_given_to_character: 37885,
            given_don_decided_attacks: 3698,
            hosts_with_given_don_defeated: 3444,
            given_don_returned_at_refresh: 47007,
            blocks: 215,
            // Ticket [72] (ADR-0083): the two counts of the Block Step. Every count of this list is
            // re-measured over v15 (ADR-0102).
            blocks_followed_by_counters: 70,
            counters_that_ended_the_block_step: 533,
            counters: 24664,
            counter_decided_battles: 3339,
            // Ticket [66]: the counts of abilities (ADR-0075); ticket [72] adds those of a Character
            // that leaves the Character area (ADR-0083).
            on_play_fired: 1922,
            when_attacking_fired_by_leader: 2832,
            when_attacking_fired_by_character: 595,
            ko_fired_after_a_battle: 52,
            ko_fired_after_an_effect: 9,
            characters_returned_to_the_hand: 774,
            returned_characters_played_again: 113,
            characters_trashed_without_a_ko: 242,
            on_ko_not_woken: 12,
            own_turn_attacks: 151,
            rush_attacks_on_the_turn_of_play: 175,
            // Ticket [67]: the counts of Main-phase abilities (ADR-0076).
            phase_activates_by_leader: 2295,
            phase_activates_by_character: 861,
            once_per_turn_reused_on_a_later_turn: 1486,
            // Ticket [76] (ADR-0088, ADR-0089): the attacks that Fizzle and the counts of Event
            // cards.
            fizzled_attacks: 146,
            main_event_cards_used: 921,
            counter_event_cards_used: 1317,
            battles_with_event_card_and_character_counters: 972,
            event_card_kos: 217,
            battles_ended_by_a_leaving_attacker: 84,
            battles_ended_by_a_leaving_target: 62,
            life_out_losses: 1000,
            // The shipped decks of 50 cards give no deck-out. The Loss is covered over Seeds by
            // `leader_self_play_with_a_main_deck_of_25_ends_games_by_deck_out_over_seeds_0_to_100`
            // (ADR-0083).
            deck_out_losses: 0,
            // Ticket [70] (ADR-0081): the Start phase is three phases, each begun once for each Turn
            // of each Game.
            refresh_phases: 18100,
            draw_phases: 18100,
            don_phases: 18100,
            // Ticket [73] (ADR-0084): the counts of the Character limit and of Stage cards.
            characters_trashed_for_the_limit: 167,
            stage_plays: 2586,
            stages_replaced: 1026,
            phase_activates_by_stage: 1480,
            stage_modifier_attacks: 2738,
            // Ticket [74] (ADR-0085): the counts of the attack keywords.
            double_attack_hits_on_two_or_more_life_cards: 195,
            double_attack_hits_on_exactly_one_life_card: 59,
            life_cards_banished: 200,
            banish_double_attack_hits: 85,
            unblockable_attacks_with_an_active_blocker: 6,
            counters_against_unblockable_attacks: 138,
            rush_character_attacks_on_the_turn_of_play: 6,
            // Ticket [75] (ADR-0087): the counts of Lasting Effects, measured with the pin.
            battle_effects_begun: 25693,
            turn_effects_begun: 2140,
            opponents_next_turn_effects_begun: 154,
            own_next_turn_effects_begun: 118,
            power_raised: 26576,
            power_lowered: 973,
            power_set_to_0: 160,
            attack_prohibitions_begun: 69,
            block_prohibitions_begun: 124,
            become_active_prohibitions_begun: 85,
            be_koed_prohibitions_begun: 118,
            counters_for_another_card: 13167,
            kos_prevented: 21,
            untaps_prevented: 15,
            end_phases_ending_turn_effects_of_both_players: 48,
            transitions_with_both_defeats: 0,
            // Ticket [77] (ADR-0091): the counts of [Trigger], measured with the pin.
            trigger_questions: 7060,
            trigger_questions_with_one_answer: 6159,
            triggers_declined: 446,
            triggers_used_by_characters: 273,
            triggers_used_by_event_cards: 182,
            triggers_used_on_the_first_damage_of_two: 10,
            characters_played_by_a_trigger: 141,
            effects_that_waited_for_the_damage: 144,
            // Ticket [78] (ADR-0094): the counts of the mulligan, measured with the pin.
            redraws_taken: 997,
            redraws_declined: 1003,
            // Ticket [80] (ADR-0098): measured with the pin.
            turn_start_effects: 579,
            main_start_effects: 143,
            own_turn_end_effects: 129,
            opponents_turn_end_effects: 213,
            battle_end_effects: 1322,
            event_card_used_effects: 137,
            on_block_effects: 64,
            on_opponents_attack_effects: 426,
            battles_ended_in_the_attack_step: 24,
            battles_ended_in_the_block_step: 15,
            opponents_turn_decided_attacks: 27,
            once_per_turn_used_in_the_opponents_turn: 1033,
            effects_lost: 10,
            // Ticket [81] (ADR-0100): the counts of DON!! conditions and DON!! -X, measured with the
            // pin.
            don_minus_uses: 448,
            don_cards_returned_from_the_cost_area: 464,
            don_cards_returned_from_a_host: 201,
            don_minus_two_paid: 217,
            don_condition_triggered_effects: 201,
            don_condition_activations: 208,
            don_condition_powered_battles: 160,
            don_cards_placed_rested: 54,
            rested_don_cards_given: 208,
            // Ticket [82] (ADR-0102): the effects that name a type, a colour, a card name or an
            // attribute.
            river_guild_powered_attacks: 132,
            blue_characters_lowered: 182,
            hounds_raised: 17,
            slash_characters_lowered: 69,
            multicolour_characters_raised: 76,
            named_characters_raised: 25,
            guild_characters_raised: 74,
        },
        "the coverage counts over Seeds 0..1000 are not the ones of ADR-0102's table"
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

/// A Seed whose Game ends a Turn with turn effects of both Players: the first one with the v15 decks
/// (ADR-0102). `vigil_owl` gives the Player who is not active a turn effect (ADR-0098).
const BOTH_PLAYERS_TURN_EFFECTS_SEED: u64 = 24;

#[test]
fn leader_self_play_ends_turn_effects_of_both_players_in_one_end_phase() {
    let ruleset = leader();
    let decks = leader_decks(&ruleset);
    let seed = BOTH_PLAYERS_TURN_EFFECTS_SEED;
    let game = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::On)
        .unwrap_or_else(|failure| panic!("{failure}"));
    let (used, failures) = leader_game_checks(&ruleset, seed, &game);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(
        used.end_phases_ending_turn_effects_of_both_players >= 1,
        "Seed {seed} ends no Turn with turn effects of both Players: {used:?}"
    );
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
    let ShortDeckGames {
        failures,
        deck_out,
        life_out,
        drawn,
        used,
    } = &*SHORT_DECK_GAMES;
    let (deck_out, life_out, drawn) = (*deck_out, *life_out, *drawn);
    println!("main deck of 25, Seeds 0..100: {deck_out} deck_out losses, {life_out} life_out");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(drawn, 0, "no Game is drawn");
    assert_eq!(deck_out + life_out, 100, "every Game ends in one Loss");
    assert_eq!(
        never_together(deck_out, life_out, used.transitions_with_both_defeats),
        Vec::<String>::new(),
        "a hit on an empty Life area and an emptied deck, over these Games"
    );
    assert_eq!(deck_out, 60, "the deck-outs over Seeds 0..100 are pinned");
}

/// What the Games of the main deck of 25 showed.
struct ShortDeckGames {
    failures: Vec<String>,
    deck_out: usize,
    life_out: usize,
    drawn: usize,
    used: LeaderUse,
}

static SHORT_DECK_GAMES: LazyLock<ShortDeckGames> = LazyLock::new(play_short_deck_games);

/// Plays the Seeds `0..100` with a main deck of 25 cards.
fn play_short_deck_games() -> ShortDeckGames {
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
    let mut used = LeaderUse::default();
    for seed in 0..100 {
        let game = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::EngineOnly)
            .unwrap_or_else(|failure| panic!("{failure}"));
        let (counts, found) = leader_game_checks(&ruleset, seed, &game);
        used += counts;
        failures.extend(found);
        match game.state.outcome() {
            None => failures.push(format!("seed {seed}: the Game has no Terminal Outcome")),
            Some(outcome) => {
                drawn += usize::from(outcome.is_drawn_game());
                for loss in outcome.losses() {
                    match loss
                        .reason
                        .win_condition()
                        .map_or("conceded", |id| id.as_str())
                    {
                        "deck_out" => deck_out += 1,
                        "life_out" => life_out += 1,
                        other => failures.push(format!("seed {seed}: unknown reason `{other}`")),
                    }
                }
            }
        }
    }
    ShortDeckGames {
        failures,
        deck_out,
        life_out,
        drawn,
        used,
    }
}

/// No Game of this ruleset is drawn: a drawn Game needs two Players to lose in one transition. A
/// deck is emptied only by a draw of the Player who acts or whose Turn begins (the Draw Phase, an
/// [On Play] or [When Attacking] draw, `pyre_keeper` in the `Answer` to its Card Choice,
/// `keeper_odran`), and a draw from an empty `life_area` is made by the Pass that resolves a winning
/// `attack`, which draws from no deck. So no transition holds both, and each holds one Player's loss
/// at most. This test shows it over the 1,000 Seeds of the shipped decks, where a hit on an empty
/// Life area happens and no Game ends by a deck-out. The absence of both at once means something
/// only where both happen, so `never_together` also reads the Games of the main deck of 25, where
/// both Losses happen.
#[test]
fn a_hit_and_a_deck_out_never_fall_in_one_transition() {
    let plays: Vec<&SeedRangePlay<LeaderRangeUse>> = every_range(seed_range);
    let both: usize = plays
        .iter()
        .map(|play| play.used.counts.transitions_with_both_defeats)
        .sum();
    let drawn: usize = plays.iter().map(|play| play.used.drawn).sum();
    let life_out: usize = plays.iter().map(|play| play.used.losses.0).sum();
    assert!(life_out >= 1, "a hit on an empty Life area happens");
    let short = &*SHORT_DECK_GAMES;
    let short_both = short.used.transitions_with_both_defeats;
    assert_eq!(
        never_together(short.deck_out, short.life_out + life_out, both + short_both),
        Vec::<String>::new(),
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

// ---- conceding (ticket [78])

/// In every state of a Game in which it is still on, setup included, both Players may concede: the
/// Game ends with their Loss alone.
#[test]
fn a_concession_is_accepted_in_every_state_of_a_leader_game() {
    let ruleset = leader();
    let decks = leader_decks(&ruleset);
    // By a Player who is not the Deciding Player, with a decision pending, in a Battle, and before
    // the first Turn.
    let (mut not_deciding, mut pending, mut in_battle, mut before_turn_1) = (0, 0, 0, 0);
    for seed in 0..5 {
        let game = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::Off).expect("played");
        let states = std::iter::once(game.creation.opening.state.clone())
            .chain(steps(&ruleset, &game).into_iter().map(|step| step.next));
        for state in states.filter(|state| state.outcome().is_none()) {
            let attacking = state
                .player_state_value(state.active_player(), &PlayerStateId::new("attacking"))
                == Some(&FieldValue::Bool(true));
            for player in [PlayerId(0), PlayerId(1)] {
                let transition = ruleset
                    .transition(&state, &Action::Concede { player })
                    .unwrap_or_else(|rejection| panic!("Seed {seed}: {rejection:?}\n{state:?}"));
                assert_eq!(
                    transition.trace.events(),
                    [Event::GameEnded {
                        losses: vec![Loss {
                            player,
                            reason: LossReason::Conceded,
                        }]
                    }],
                    "Seed {seed}"
                );
                let outcome = transition.state.outcome().expect("the Game has ended");
                assert_eq!(outcome.winners(), [PlayerId(1 - player.0)], "Seed {seed}");
                assert!(transition.state.pending_decision().is_none(), "Seed {seed}");
                assert!(transition.state.stack().is_empty(), "Seed {seed}");
                not_deciding += usize::from(player != state.deciding_player());
                pending += usize::from(state.pending_decision().is_some());
                in_battle += usize::from(attacking);
                before_turn_1 += usize::from(state.turn_number().is_none());
            }
        }
    }
    for (name, count) in [
        ("by a Player who is not deciding", not_deciding),
        ("with a decision pending", pending),
        ("in a Battle", in_battle),
        ("before the first Turn", before_turn_1),
    ] {
        assert!(count >= 1, "no concession {name}");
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
