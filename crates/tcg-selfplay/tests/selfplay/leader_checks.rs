//! Every check of the Leader Games (guardrail #220): `leader_game_checks` is the one function of
//! this module that the tests of `leader_games.rs` see, so no test runs one check and leaves another
//! out. Each check is private here, with its own failure tests; the coverage counts it reads,
//! `LeaderUse`, are `pub(crate)`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use tcg_engine::card_catalog::{CardEffect, CardId, TriggerMatcher};
use tcg_engine::declarative::{
    Action, ActiveChange, Answer, CardInstanceId, Continuation, DeclarativeRuleset, EffectSource,
    Event, GameRecord, GameState, LastingEffect, LossReason, StackSource,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::Ruleset;
use tcg_engine::ruleset_definition::{CardTypeId, FieldName, FieldValue, Initializer};
use tcg_selfplay::{state_failures, SelfPlayGame, Stateful, TriggerCapRejections};

use crate::common::{
    declared, edit, leader, leader_decks, ruleset_from, LEADER_CATALOG, LEADER_RULESET,
};
use crate::opening::keep_opening_hands;

/// What the Leader Games of the pinned Seeds exercised, counted from the Game Records, the creation
/// traces and the Event Traces only, as ADR-0045 counts the Duel's. Each is a count of occurrences
/// over all Games, except the two Losses, which count Games. Each is asserted at least 1.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LeaderUse {
    /// Characters played: `play_character` and, at the Character limit, `replace_character`
    /// Actions (ticket [73], ADR-0084).
    pub(crate) character_plays: usize,
    /// `attack` Actions of a Character on a Character.
    pub(crate) character_attacks_character: usize,
    /// `attack` Actions of a Character on a Leader.
    pub(crate) character_attacks_leader: usize,
    /// `attack` Actions of a Leader on a Character.
    pub(crate) leader_attacks_character: usize,
    /// `attack` Actions of a Leader on a Leader.
    pub(crate) leader_attacks_leader: usize,
    /// Resolved attacks whose Attack Power equals the defending power (which wins). The Attack Power
    /// is the attacker's `power`, with its [Your Turn] bonus if it has one, plus its
    /// `given_don_power`; the defending power is the target's `power`, each with its Lasting Effects.
    pub(crate) ties: usize,
    /// Resolved attacks whose Attack Power is below the defending power (which changes nothing but
    /// the attacker's tap).
    pub(crate) failed_attacks: usize,
    /// `CardMoved` Events from the Life area: a Life card moved by a hit, to its owner's Damage
    /// Area or, with [Banish], to their trash.
    pub(crate) life_cards_moved: usize,
    /// `give_don` Actions onto a Leader (ticket [64], ADR-0073).
    pub(crate) don_given_to_leader: usize,
    /// `give_don` Actions onto a Character.
    pub(crate) don_given_to_character: usize,
    /// Resolved attacks that won (the target went to the trash, a Life card moved, or the Life area
    /// was empty) whose attacker's power without its given DON!! cards (its `power` with any
    /// [Your Turn] bonus) is below the defending power and whose Attack Power is at least it: a given
    /// DON!! card that decided the comparison.
    pub(crate) given_don_decided_attacks: usize,
    /// `attack` Actions that defeated a Character with `given_don_power` above 0: it had given DON!!
    /// cards, which returned to its owner's cost area.
    pub(crate) hosts_with_given_don_defeated: usize,
    /// `CardMoved` Events from `given_don` to the cost area in a `pass_turn`: a given DON!! card
    /// returned in its owner's Refresh Phase.
    pub(crate) given_don_returned_at_refresh: usize,
    /// `block` Actions (ticket [65], ADR-0074).
    pub(crate) blocks: usize,
    /// Blocks after which the defender countered in the same Battle (ticket [72], ADR-0083).
    pub(crate) blocks_followed_by_counters: usize,
    /// A Battle's first `counter` with no `block` before it, while the defender had an active
    /// [Blocker]: the counter gave up the block (ticket [72]). A counter against an [Unblockable]
    /// attack gives up nothing: the Block Step was over already, so no Event ends it (ADR-0085).
    pub(crate) counters_that_ended_the_block_step: usize,
    /// `counter` Actions.
    pub(crate) counters: usize,
    /// Battles a counter, of either kind, decided: the attack resolved without a win, its Attack
    /// Power is at least its final target's base power and below that power with its Lasting
    /// Effects.
    pub(crate) counter_decided_battles: usize,
    /// Characters played (`play_character` or `replace_character`) whose Trigger Resolution fired an [On Play] ability (ticket [66],
    /// ADR-0075): Events after the play's own last Event (`recently_played`), a draw or a pause.
    pub(crate) on_play_fired: usize,
    /// `attack` Actions of a Leader whose Leader's [When Attacking] ability fired: Events after the
    /// push of the item.
    pub(crate) when_attacking_fired_by_leader: usize,
    /// `attack` Actions of a Character whose [When Attacking] ability fired. The end of the Block
    /// Step that [Unblockable] writes on the same matcher is not one (ADR-0085).
    pub(crate) when_attacking_fired_by_character: usize,
    /// Passes that resolved an attack and woke an [On K.O.] ability: a move from the DON!! deck to
    /// the cost area, which no other Event of such a Pass is.
    pub(crate) ko_fired_after_a_battle: usize,
    /// Answers that woke an [On K.O.] ability: the same move in the trace of an Answer.
    pub(crate) ko_fired_after_an_effect: usize,
    /// `CardMoved` Events from the Character area to the hand (ticket [72], ADR-0083).
    pub(crate) characters_returned_to_the_hand: usize,
    /// Characters played (`play_character` or `replace_character`) of a card that was returned to the hand earlier in the Game.
    pub(crate) returned_characters_played_again: usize,
    /// Moves of a Character from the Character area to the trash that are no K.O., those trashed for
    /// the Character limit included.
    pub(crate) characters_trashed_without_a_ko: usize,
    /// Those of a `grave_beetle`, which has [On K.O.]: it does not wake. The Character limit's
    /// trashings are among them.
    pub(crate) on_ko_not_woken: usize,
    /// `attack` Actions that resolved with a Leader attacker whose power read in the comparison held
    /// a [Your Turn] bonus: `oracle_brisel`, or a Leader of a Player who has a `banner_squire` in
    /// their Character area (a Leader attacker is always the Active Player's, so `own_turn` holds).
    pub(crate) own_turn_attacks: usize,
    /// `attack` Actions by a Character with `rush` on the Turn it was played (its `recently_played`
    /// was true).
    pub(crate) rush_attacks_on_the_turn_of_play: usize,
    /// `Activate` Actions of a Leader in Main, a Phase Activate (ticket [67], ADR-0076): nothing is
    /// pushed, so the trace holds no `ItemPushed`.
    pub(crate) phase_activates_by_leader: usize,
    /// `Activate` Actions of a Character in Main.
    pub(crate) phase_activates_by_character: usize,
    /// `Activate` Actions of a once-per-Turn ability (`keeper_odran`, `rune_scribe`) of a card whose
    /// ability was used on an earlier Turn: the End Phase cleared its state.
    pub(crate) once_per_turn_reused_on_a_later_turn: usize,
    /// `ItemFizzled` Events of an item whose source is the Action `attack`: a [Counter] Event card
    /// removed the attacker or the target (ADR-0089).
    pub(crate) fizzled_attacks: usize,
    /// `use_event_card` Actions, those of a [Main] Event card (ticket [76], ADR-0089).
    pub(crate) main_event_cards_used: usize,
    /// `counter_with_event_card` Actions, those of a [Counter] Event card.
    pub(crate) counter_event_cards_used: usize,
    /// Battles in which the defender countered with an Event card and with a Character, in either
    /// order.
    pub(crate) battles_with_event_card_and_character_counters: usize,
    /// Characters K.O.'d by `ember_volley`.
    pub(crate) event_card_kos: usize,
    /// Fizzled attacks whose attacker had left.
    pub(crate) battles_ended_by_a_leaving_attacker: usize,
    /// Fizzled attacks whose target had left.
    pub(crate) battles_ended_by_a_leaving_target: usize,
    /// Games lost by a hit on an empty Life area: exactly one Loss, for `life_out`.
    pub(crate) life_out_losses: usize,
    /// Games lost by a deck with no card left: exactly one Loss, for `deck_out`.
    pub(crate) deck_out_losses: usize,
    /// `PhaseBegan` Events of the Refresh Phase, the creation trace included (ticket [70],
    /// ADR-0081): one for each Turn of each Game.
    pub(crate) refresh_phases: usize,
    /// The same for the Draw Phase, which begins on the first Turn too and draws nothing there.
    pub(crate) draw_phases: usize,
    /// The same for the DON!! Phase.
    pub(crate) don_phases: usize,
    /// Characters moved from the Character area to the trash by a `replace_character` for the
    /// Character it trashes (ticket [73], ADR-0084).
    pub(crate) characters_trashed_for_the_limit: usize,
    /// Stages played: `CardMoved` Events into the Stage area in a `play_stage` or a
    /// `replace_stage`.
    pub(crate) stage_plays: usize,
    /// `CardMoved` Events from the Stage area to the trash in a `replace_stage`.
    pub(crate) stages_replaced: usize,
    /// `Activate` Actions of a Stage in Main.
    pub(crate) phase_activates_by_stage: usize,
    /// `attack` Actions that resolved with a Character attacker whose power read in the comparison
    /// held the [Your Turn] bonus of a Stage: its owner has a `banner_hall` in their Stage area.
    pub(crate) stage_modifier_attacks: usize,
    /// Hits on a Leader by a [Double Attack] attacker that found 2 or more Life cards: two move
    /// (ticket [74], ADR-0085).
    pub(crate) double_attack_hits_on_two_or_more_life_cards: usize,
    /// Those that found exactly 1: it moves and the Game goes on.
    pub(crate) double_attack_hits_on_exactly_one_life_card: usize,
    /// `CardMoved` Events from the Life area to the trash: a Life card banished.
    pub(crate) life_cards_banished: usize,
    /// Hits by an attacker with [Banish] and [Double Attack] that found 2 or more Life cards: both
    /// go to the trash.
    pub(crate) banish_double_attack_hits: usize,
    /// `attack` Actions of an [Unblockable] Character while the defender had an active [Blocker].
    pub(crate) unblockable_attacks_with_an_active_blocker: usize,
    /// `counter` Actions in the Battle of an [Unblockable] attacker.
    pub(crate) counters_against_unblockable_attacks: usize,
    /// `attack` Actions by a Character with `rush_character` on the Turn it was played.
    pub(crate) rush_character_attacks_on_the_turn_of_play: usize,
    /// Lasting Effects begun, by Duration (ticket [75], ADR-0087).
    pub(crate) battle_effects_begun: usize,
    pub(crate) turn_effects_begun: usize,
    pub(crate) opponents_next_turn_effects_begun: usize,
    pub(crate) own_next_turn_effects_begun: usize,
    /// Effects that add to a card's power.
    pub(crate) power_raised: usize,
    /// Effects that take from a card's power, those of `null_sage` excepted.
    pub(crate) power_lowered: usize,
    /// Effects of `null_sage`, which takes a card's power of that moment.
    pub(crate) power_set_to_0: usize,
    /// Effects begun, by prohibition.
    pub(crate) attack_prohibitions_begun: usize,
    pub(crate) block_prohibitions_begun: usize,
    pub(crate) become_active_prohibitions_begun: usize,
    pub(crate) be_koed_prohibitions_begun: usize,
    /// `counter` Actions that help a card other than the Battle's target.
    pub(crate) counters_for_another_card: usize,
    /// K.O.s that did not happen: an attack that wins on a Character that cannot be K.O.'d, and an
    /// [On Play] K.O. of `ash_viper` that chose one.
    pub(crate) kos_prevented: usize,
    /// Cards left rested by a prohibition: rested cards of the new Active Player that cannot be made
    /// active after a `pass_turn`, and an ability of `rune_scribe` used under it.
    pub(crate) untaps_prevented: usize,
    /// End Phases that end turn effects of both Players.
    pub(crate) end_phases_ending_turn_effects_of_both_players: usize,
    /// Transitions (creation included) that hold a draw from an empty `life_area` and a Loss for
    /// `deck_out` at once: the only way a Game of this ruleset could be drawn, so asserted 0.
    pub(crate) transitions_with_both_defeats: usize,
    /// Answers `Redraw(true)`: a Player returns their opening hand and draws as many (ticket
    /// [78]). With `redraws_declined`, two for each Game.
    pub(crate) redraws_taken: usize,
    /// Answers `Redraw(false)`: a Player keeps their opening hand.
    pub(crate) redraws_declined: usize,
    /// `DecisionPending` Events while a Life card is in a Damage Area: the owner of a damaged card
    /// is asked (ticket [77], ADR-0091).
    pub(crate) trigger_questions: usize,
    /// Those about a card with no [Trigger]: the only Answer takes it.
    pub(crate) trigger_questions_with_one_answer: usize,
    /// Answers that take a card with [Trigger] to the Hand.
    pub(crate) triggers_declined: usize,
    /// `CardMoved` Events from a Damage Area to a Trigger Area of a Character.
    pub(crate) triggers_used_by_characters: usize,
    /// The same of an Event card.
    pub(crate) triggers_used_by_event_cards: usize,
    /// [Trigger]s used on the first damage of a Battle that went on to deal a second one.
    pub(crate) triggers_used_on_the_first_damage_of_two: usize,
    /// `CardMoved` Events from a Trigger Area to a Character area.
    pub(crate) characters_played_by_a_trigger: usize,
    /// Transitions in which a Battle damaged a Life card without [Banish] and effects the damage
    /// woke resolved at the `battle_end` Moment (8-6-2): the Events after the Moment, those of a
    /// `spark_tender`, which the Moment itself wakes, the rest of the attack's own list and the end
    /// of the Game apart (ADR-0098).
    pub(crate) effects_that_waited_for_the_damage: usize,
    /// Ticket [80] (ADR-0096, ADR-0097, ADR-0098): the counts of the Moments and the timings. Lasting
    /// Effects a `dawn_cantor` begins at the start of its owner's Turn.
    pub(crate) turn_start_effects: usize,
    /// Cards a `forge_adept` draws at the start of its owner's Main Phase.
    pub(crate) main_start_effects: usize,
    /// `hearth_keeper`s set active by their [End of Your Turn].
    pub(crate) own_turn_end_effects: usize,
    /// Characters rested by the [End of Your Opponent's Turn] of a `dusk_reaper`.
    pub(crate) opponents_turn_end_effects: usize,
    /// Uses of a `spark_tender` at the end of a battle.
    pub(crate) battle_end_effects: usize,
    /// Lasting Effects an `ink_scholar` begins at the use of an Event card.
    pub(crate) event_card_used_effects: usize,
    /// [On Block] Card Choices of a `bramble_guard`.
    pub(crate) on_block_effects: usize,
    /// Uses of the [On Your Opponent's Attack] of a `vigil_owl`.
    pub(crate) on_opponents_attack_effects: usize,
    /// Attacks that Fizzle where a card left in the Attack Step: before any block or counter, and
    /// with no Pass.
    pub(crate) battles_ended_in_the_attack_step: usize,
    /// Attacks that Fizzle where a card left in the Block Step, with no Pass after the block.
    pub(crate) battles_ended_in_the_block_step: usize,
    /// Attacks on a `bulwark_tortoise` that its [Opponent's Turn] power decides: the attacker
    /// reaches its 3000 and not its 5000.
    pub(crate) opponents_turn_decided_attacks: usize,
    /// [Once Per Turn] effects used by a card of the Player who is not active.
    pub(crate) once_per_turn_used_in_the_opponents_turn: usize,
    /// Actions whose transition is another without `lost_when_moved`: a queued effect was lost with
    /// its card.
    pub(crate) effects_lost: usize,
    /// Ticket [81] (ADR-0100): `use_don_minus` Actions, the uses of a DON!! -X.
    pub(crate) don_minus_uses: usize,
    /// `CardMoved` Events from the cost area to the DON!! deck: a DON!! card paid from there.
    pub(crate) don_cards_returned_from_the_cost_area: usize,
    /// `CardMoved` Events from `given_don` to the DON!! deck: a DON!! card paid from a host.
    pub(crate) don_cards_returned_from_a_host: usize,
    /// DON!! -2 costs paid: two cards returned before the effect.
    pub(crate) don_minus_two_paid: usize,
    /// Attacks of a `gust_sparrow` whose [DON!! x1] [When Attacking] drew a card.
    pub(crate) don_condition_triggered_effects: usize,
    /// `Activate` Actions of an `anvil_smith`, whose ability is [DON!! x1].
    pub(crate) don_condition_activations: usize,
    /// Resolved attacks by or on a `tidal_ram` whose [DON!! x2] power held.
    pub(crate) don_condition_powered_battles: usize,
    /// DON!! cards placed rested: moved from the DON!! deck to the cost area and rested at once.
    pub(crate) don_cards_placed_rested: usize,
    /// DON!! cards an effect gave: `CardMoved` Events from the cost area to `given_don` in an Answer.
    pub(crate) rested_don_cards_given: usize,
    /// Resolved attacks of a Character whose type the [Your Turn] of a `ferry_captain` raised
    /// (ticket [82], ADR-0102).
    pub(crate) river_guild_powered_attacks: usize,
    /// Lasting Effects that a `cinder_censor` began on a blue Character of the opponent.
    pub(crate) blue_characters_lowered: usize,
    /// Lasting Effects that a `kennel_warden` began on a Character with "Hound" in its name.
    pub(crate) hounds_raised: usize,
    /// Lasting Effects that a `mirror_duelist` began on a Character of the opponent with the
    /// attribute slash.
    pub(crate) slash_characters_lowered: usize,
    /// Lasting Effects that a `prism_binder` began on a Character of two or more colours.
    pub(crate) multicolour_characters_raised: usize,
    /// Lasting Effects that a `margin_clerk` began on an `ink_scholar`.
    pub(crate) named_characters_raised: usize,
    /// Lasting Effects that a `guild_steward` began on a Character with a type including "guild".
    pub(crate) guild_characters_raised: usize,
}

impl std::ops::AddAssign for LeaderUse {
    fn add_assign(&mut self, other: LeaderUse) {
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
        self.main_event_cards_used += other.main_event_cards_used;
        self.counter_event_cards_used += other.counter_event_cards_used;
        self.battles_with_event_card_and_character_counters +=
            other.battles_with_event_card_and_character_counters;
        self.event_card_kos += other.event_card_kos;
        self.battles_ended_by_a_leaving_attacker += other.battles_ended_by_a_leaving_attacker;
        self.battles_ended_by_a_leaving_target += other.battles_ended_by_a_leaving_target;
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
        self.battle_effects_begun += other.battle_effects_begun;
        self.turn_effects_begun += other.turn_effects_begun;
        self.opponents_next_turn_effects_begun += other.opponents_next_turn_effects_begun;
        self.own_next_turn_effects_begun += other.own_next_turn_effects_begun;
        self.power_raised += other.power_raised;
        self.power_lowered += other.power_lowered;
        self.power_set_to_0 += other.power_set_to_0;
        self.attack_prohibitions_begun += other.attack_prohibitions_begun;
        self.block_prohibitions_begun += other.block_prohibitions_begun;
        self.become_active_prohibitions_begun += other.become_active_prohibitions_begun;
        self.be_koed_prohibitions_begun += other.be_koed_prohibitions_begun;
        self.counters_for_another_card += other.counters_for_another_card;
        self.kos_prevented += other.kos_prevented;
        self.untaps_prevented += other.untaps_prevented;
        self.end_phases_ending_turn_effects_of_both_players +=
            other.end_phases_ending_turn_effects_of_both_players;
        self.transitions_with_both_defeats += other.transitions_with_both_defeats;
        self.redraws_taken += other.redraws_taken;
        self.redraws_declined += other.redraws_declined;
        self.trigger_questions += other.trigger_questions;
        self.trigger_questions_with_one_answer += other.trigger_questions_with_one_answer;
        self.triggers_declined += other.triggers_declined;
        self.triggers_used_by_characters += other.triggers_used_by_characters;
        self.triggers_used_by_event_cards += other.triggers_used_by_event_cards;
        self.triggers_used_on_the_first_damage_of_two +=
            other.triggers_used_on_the_first_damage_of_two;
        self.characters_played_by_a_trigger += other.characters_played_by_a_trigger;
        self.effects_that_waited_for_the_damage += other.effects_that_waited_for_the_damage;
        self.turn_start_effects += other.turn_start_effects;
        self.main_start_effects += other.main_start_effects;
        self.own_turn_end_effects += other.own_turn_end_effects;
        self.opponents_turn_end_effects += other.opponents_turn_end_effects;
        self.battle_end_effects += other.battle_end_effects;
        self.event_card_used_effects += other.event_card_used_effects;
        self.on_block_effects += other.on_block_effects;
        self.on_opponents_attack_effects += other.on_opponents_attack_effects;
        self.battles_ended_in_the_attack_step += other.battles_ended_in_the_attack_step;
        self.battles_ended_in_the_block_step += other.battles_ended_in_the_block_step;
        self.opponents_turn_decided_attacks += other.opponents_turn_decided_attacks;
        self.once_per_turn_used_in_the_opponents_turn +=
            other.once_per_turn_used_in_the_opponents_turn;
        self.effects_lost += other.effects_lost;
        self.don_minus_uses += other.don_minus_uses;
        self.don_cards_returned_from_the_cost_area += other.don_cards_returned_from_the_cost_area;
        self.don_cards_returned_from_a_host += other.don_cards_returned_from_a_host;
        self.don_minus_two_paid += other.don_minus_two_paid;
        self.don_condition_triggered_effects += other.don_condition_triggered_effects;
        self.don_condition_activations += other.don_condition_activations;
        self.don_condition_powered_battles += other.don_condition_powered_battles;
        self.don_cards_placed_rested += other.don_cards_placed_rested;
        self.rested_don_cards_given += other.rested_don_cards_given;
        self.river_guild_powered_attacks += other.river_guild_powered_attacks;
        self.blue_characters_lowered += other.blue_characters_lowered;
        self.hounds_raised += other.hounds_raised;
        self.slash_characters_lowered += other.slash_characters_lowered;
        self.multicolour_characters_raised += other.multicolour_characters_raised;
        self.named_characters_raised += other.named_characters_raised;
        self.guild_characters_raised += other.guild_characters_raised;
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

/// What a hit on a Leader must do (ADR-0085, ADR-0091), judged from the Life cards its defender had
/// before the Pass that resolves it and from the Events of the whole hit, that Pass and the Answers
/// up to the end of the Battle: it moves as many Life cards as its damage (2 with [Double Attack], 1
/// without) or as there were, if fewer, each to the trash with [Banish] and to the Damage Area
/// without, and it draws from the empty Life area exactly when there was none. Each move and draw is
/// the defender's. A card in the Damage Area goes to the Hand or to the Trigger Area, and from there
/// somewhere else, before the next one moves; only a Game that ends leaves the last one. `None` when
/// the Events do that.
fn hit_failure(
    defender: PlayerId,
    life_before: usize,
    double_attack: bool,
    banish: bool,
    events: &[Event],
) -> Option<String> {
    let damage = if double_attack { 2 } else { 1 };
    let destination = if banish { "trash" } else { "damage_area" };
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
    if moved != expected || empty_draws != expected_draws {
        return Some(format!(
            "a hit on {life_before} Life cards of {defender:?} moved {moved:?} with empty draws of \
             {empty_draws:?}, not {expected:?} with {expected_draws:?}"
        ));
    }
    // The card a damage set aside and that is not settled yet.
    let mut set_aside = None;
    for event in events {
        let Event::CardMoved { card, from, to, .. } = event else {
            continue;
        };
        if from.as_str() == "life_area" {
            if let Some(unsettled) = set_aside {
                return Some(format!(
                    "a damage comes before {unsettled:?}, the card of the one before, is settled"
                ));
            }
            set_aside = (to.as_str() == "damage_area").then_some(*card);
        } else if set_aside == Some(*card) {
            match (from.as_str(), to.as_str()) {
                ("damage_area", "trigger_area") => {}
                ("damage_area", "hand") | ("trigger_area", _) => set_aside = None,
                (from, to) => {
                    return Some(format!(
                        "{card:?} is set aside and moves from {from} to {to}"
                    ));
                }
            }
        }
    }
    let over = events
        .iter()
        .any(|event| matches!(event, Event::GameEnded { .. }));
    set_aside
        .filter(|_| !over)
        .map(|card| format!("the hit ends with {card:?} set aside and the Game going on"))
}

#[test]
fn hit_failure_names_a_trace_that_does_not_deal_the_damage() {
    use tcg_engine::ruleset_definition::{WinConditionId, ZoneId};
    let zone = |id: &str| ZoneId::new(id);
    let (defender, attacker) = (PlayerId(1), PlayerId(0));
    let step = |card: u32, player: PlayerId, from: &str, to: &str| Event::CardMoved {
        card: CardInstanceId(card),
        player,
        from: zone(from),
        to: zone(to),
    };
    let set = |card| step(card, defender, "life_area", "damage_area");
    let taken = |card| step(card, defender, "damage_area", "hand");
    let shown = |card| step(card, defender, "damage_area", "trigger_area");
    let spent = |card| step(card, defender, "trigger_area", "trash");
    let played = |card| step(card, defender, "trigger_area", "character_area");
    let banished = |card| step(card, defender, "life_area", "trash");
    let empty_of = |player: PlayerId| Event::DrawFromEmptyZone {
        player,
        zone: zone("life_area"),
    };
    let empty = empty_of(defender);
    let over = Event::GameEnded {
        losses: vec![tcg_engine::declarative::Loss {
            player: defender,
            reason: LossReason::WinCondition(WinConditionId::new("deck_out")),
        }],
    };

    // (Life cards before, [Double Attack], [Banish], the Events of the hit, whether they hold).
    let cases = [
        (3, false, false, vec![set(1), taken(1)], true),
        (
            3,
            true,
            false,
            vec![set(1), taken(1), set(2), taken(2)],
            true,
        ),
        (3, false, false, vec![set(1), shown(1), spent(1)], true),
        (3, false, false, vec![set(1), shown(1), played(1)], true),
        (1, true, false, vec![set(1), taken(1)], true),
        (2, true, true, vec![banished(1), banished(2)], true),
        (0, true, true, vec![empty.clone()], true),
        (
            3,
            true,
            false,
            vec![set(1), taken(1), set(2), over.clone()],
            true,
        ),
        // One damage short, one too many, and none.
        (2, true, false, vec![set(1), taken(1)], false),
        (
            3,
            false,
            false,
            vec![set(1), taken(1), set(2), taken(2)],
            false,
        ),
        (1, false, false, vec![], false),
        // The wrong zone, for each keyword and for one of two cards.
        (3, false, true, vec![set(1), taken(1)], false),
        (3, false, false, vec![banished(1)], false),
        (3, true, true, vec![banished(1), set(2), taken(2)], false),
        (
            3,
            false,
            false,
            vec![step(1, defender, "life_area", "hand")],
            false,
        ),
        // The attacker's own Life card, alone or as the second, and an empty draw of the attacker.
        (
            3,
            false,
            false,
            vec![step(1, attacker, "life_area", "damage_area")],
            false,
        ),
        (
            3,
            true,
            false,
            vec![
                set(1),
                taken(1),
                step(2, attacker, "life_area", "damage_area"),
            ],
            false,
        ),
        (0, false, false, vec![empty_of(attacker)], false),
        // A card that is not settled: before the second damage, at the end, and one that leaves the
        // Damage Area for another zone.
        (
            3,
            true,
            false,
            vec![set(1), set(2), taken(1), taken(2)],
            false,
        ),
        (3, false, false, vec![set(1)], false),
        (3, false, false, vec![set(1), shown(1)], false),
        (
            3,
            false,
            false,
            vec![set(1), step(1, defender, "damage_area", "trash")],
            false,
        ),
        // A second damage that draws from the empty Life area, a lost hit that draws nothing and
        // a loss judged twice.
        (1, true, false, vec![set(1), taken(1), empty.clone()], false),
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

/// A hit on a Leader that is not judged yet: the Battle goes on over the Answers.
struct Hit {
    defender: PlayerId,
    life_before: usize,
    double_attack: bool,
    banish: bool,
    events: Vec<Event>,
    /// The step of the Pass that resolved the attack.
    step: usize,
}

impl Hit {
    fn failure(&self, game: &SelfPlayGame) -> Option<String> {
        hit_failure(
            self.defender,
            self.life_before,
            self.double_attack,
            self.banish,
            &self.events,
        )
        .map(|failure| {
            format!(
                "seed {:?}, step {}: {failure}",
                game.record.seed(),
                self.step
            )
        })
    }
}

/// Whether `event` ends a Battle: the attacker's `attacking` becomes false.
fn ends_the_battle(event: &Event) -> bool {
    matches!(event, Event::PlayerStateChanged { state, value, .. }
        if state.as_str() == "attacking" && *value == FieldValue::Bool(false))
}

/// What the Lasting Effects of `lasting` add to the power of `card`.
fn modifiers(card: &CardInstanceId, lasting: &[LastingEffect]) -> i64 {
    lasting
        .iter()
        .filter(|effect| effect.card == *card)
        .map(|effect| match &effect.change {
            ActiveChange::Modify { amount, .. } => *amount,
            ActiveChange::Prohibit { .. } => 0,
        })
        .sum()
}

/// Whether a Lasting Effect of `lasting` puts `card` under the prohibition `name`.
fn prohibited(card: &CardInstanceId, name: &str, lasting: &[LastingEffect]) -> bool {
    lasting.iter().any(|effect| {
        effect.card == *card
            && matches!(&effect.change, ActiveChange::Prohibit { prohibition }
                if prohibition.as_str() == name)
    })
}

/// Whether one transition's Events hold both ways to lose: a draw from the empty Life area and a
/// Loss for `deck_out`.
fn hits_and_decks_out(events: &[Event]) -> bool {
    let hit = events.iter().any(|event| {
        matches!(event, Event::DrawFromEmptyZone { zone, .. } if zone.as_str() == "life_area")
    });
    let decked_out = events.iter().any(|event| {
        matches!(event, Event::GameEnded { losses }
        if losses.iter().any(|loss| {
            loss.reason
                .win_condition()
                .is_some_and(|id| id.as_str() == "deck_out")
        }))
    });
    hit && decked_out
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
            match event {
                Event::PhaseBegan { phase } => match phase.as_str() {
                    "refresh" => used.refresh_phases += 1,
                    "draw" => used.draw_phases += 1,
                    "don" => used.don_phases += 1,
                    _ => {}
                },
                Event::DecisionAnswered {
                    answer: Answer::Redraw(yes),
                    ..
                } => {
                    used.redraws_taken += usize::from(*yes);
                    used.redraws_declined += usize::from(!*yes);
                }
                _ => {}
            }
        }
    }
    used.transitions_with_both_defeats = std::iter::once(game.creation.opening.trace.events())
        .chain(game.traces.iter().map(|trace| trace.events()))
        .filter(|events| hits_and_decks_out(events))
        .count();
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
    // The values of the Enum Set `field` of a card, from its Card Definition (ticket [82]).
    let values = |card: &CardInstanceId, field: &str| -> Vec<&str> {
        ruleset
            .catalog()
            .card(&definitions[card])
            .and_then(|definition| definition.enum_set(&FieldName::new(field)))
            .unwrap_or_default()
            .iter()
            .map(|value| value.as_str())
            .collect()
    };
    let name_of = |card: &CardInstanceId| {
        let name = ruleset
            .catalog()
            .card(&definitions[card])
            .and_then(|definition| definition.field(&FieldName::new("name")));
        match name {
            Some(FieldValue::Text(name)) => name.as_str(),
            other => panic!("`name` is not a text: {other:?}"),
        }
    };
    // The [Your Turn] of `ferry_captain` (ADR-0102): each other captain of its owner in the Character
    // area gives a Character of type river_guild +1000. The attacker is the Active Player's.
    let captain_bonus = |attacker: &CardInstanceId, zones: &BTreeMap<CardInstanceId, String>| {
        if !values(attacker, "types").contains(&"river_guild") {
            return 0;
        }
        let captains = zones
            .iter()
            .filter(|(card, zone)| {
                *card != attacker
                    && zone.as_str() == "character_area"
                    && owners.get(*card) == owners.get(attacker)
                    && definitions[*card].as_str() == "ferry_captain"
            })
            .count();
        i64::try_from(captains).unwrap_or(0) * POWER_PER_DON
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
    // The Lasting Effects (ADR-0086), from the Events seen so far: begun, ended, and lost by a card
    // that moves.
    let mut lasting: Vec<LastingEffect> = Vec::new();
    // The card the current Battle's attack targets: the blocker once a block rebinds it.
    let mut battle_target: Option<CardInstanceId> = None;
    // The Card Definition of the card played or used last, while its Card Choice is pending.
    let mut asker: Option<CardId> = None;
    // The Turn the Game is in (1 on the first, one more for each `pass_turn`), and the Turn each
    // once-per-Turn ability was last used in, by card.
    let mut turn: u64 = 1;
    let mut used_in_turn: BTreeMap<CardInstanceId, u64> = BTreeMap::new();
    // The cards that are rested, and those returned to a hand, from the Events seen so far; and
    // whether the current Battle was blocked and not yet countered.
    let mut rested: BTreeSet<CardInstanceId> = BTreeSet::new();
    let mut returned: BTreeSet<CardInstanceId> = BTreeSet::new();
    let mut blocked_uncountered = false;
    // Whether the current Battle was countered by a Character, and by an Event card.
    let mut countered_by_character = false;
    let mut countered_by_event = false;
    // Whether a card has the keyword that the bool field `name` states.
    let has = |card: &CardInstanceId, name: &str| {
        ruleset
            .catalog()
            .card(&definitions[card])
            .and_then(|definition| definition.field(&FieldName::new(name)))
            == Some(&FieldValue::Bool(true))
    };
    // The X of the DON!! -X printed on a card, 0 for none.
    let printed_don_minus = |card: &CardInstanceId| {
        let field = ruleset
            .catalog()
            .card(&definitions[card])
            .and_then(|definition| definition.field(&FieldName::new("don_minus")));
        match field {
            Some(FieldValue::Int(x)) => *x,
            _ => 0,
        }
    };
    // How many DON!! cards the DON!! -X being paid has returned.
    let mut returning: Option<i64> = None;
    // [Unblockable] is no field but an effect on the card (ADR-0085): the one card that has it.
    let is_unblockable = |card: &CardInstanceId| definitions[card].as_str() == "mist_adder";
    // Whether the current Battle is that of an [Unblockable] attacker.
    let mut unblockable_battle = false;
    // The hit being dealt, and what the current Battle's damage did so far: the cards it set aside,
    // and whether a [Trigger] was used on the first of them.
    let mut hit: Option<Hit> = None;
    let mut damages = 0usize;
    let mut used_on_the_first_damage = false;
    // The card the pending question about a damaged Life card names.
    let mut asked_about: Option<CardInstanceId> = None;
    // The Active Player, and the part of the end of a Turn that is going on: a choice can end the
    // transition between a Moment and what it wakes.
    let mut active = game
        .creation
        .opening
        .trace
        .events()
        .iter()
        .find_map(|event| match event {
            Event::TurnBegan { player, .. } => Some(*player),
            _ => None,
        });
    let mut turn_end: Option<&str> = None;
    // Whether the current Battle was responded to, and whether its block resolved with no Pass
    // since.
    let mut responded = false;
    let mut block_resolved_open = false;
    for (step, (action, trace)) in game.record.actions().iter().zip(&game.traces).enumerate() {
        let answering = match action {
            Action::Answer {
                answer: Answer::Card(chosen),
                ..
            } => asker.take().map(|asking| (asking, *chosen)),
            _ => None,
        };
        let answering_as = |id: &str| {
            answering
                .as_ref()
                .is_some_and(|(asking, _)| asking.as_str() == id)
        };
        if let Some((_, chosen)) = &answering {
            let kos = answering_as("ash_viper")
                || answering_as("ember_volley")
                || answering_as("reef_lancer");
            used.kos_prevented += usize::from(kos && prohibited(chosen, "be_koed", &lasting));
            used.event_card_kos += usize::from(
                answering_as("ember_volley")
                    && moves(trace.events(), "character_area", "trash").any(|card| card == *chosen),
            );
        }
        // The [On Play] choices of ticket [82]: each reaches only the cards that have what it names.
        if let (Some((asking, chosen)), Action::Answer { player, .. }) = (&answering, action) {
            let own = owners.get(chosen) == Some(player);
            let colours = values(chosen, "colours");
            let choice = match asking.as_str() {
                "cinder_censor" => Some((
                    &mut used.blue_characters_lowered,
                    !own && colours.contains(&"blue"),
                )),
                "kennel_warden" => Some((
                    &mut used.hounds_raised,
                    own && name_of(chosen).contains("Hound"),
                )),
                "mirror_duelist" => Some((
                    &mut used.slash_characters_lowered,
                    !own && values(chosen, "attributes").contains(&"slash"),
                )),
                "prism_binder" => Some((
                    &mut used.multicolour_characters_raised,
                    own && colours.len() >= 2,
                )),
                "margin_clerk" => Some((
                    &mut used.named_characters_raised,
                    own && name_of(chosen) == "Ink Scholar",
                )),
                "guild_steward" => Some((
                    &mut used.guild_characters_raised,
                    own && values(chosen, "types")
                        .iter()
                        .any(|value| value.contains("guild")),
                )),
                _ => None,
            };
            if let Some((count, fits)) = choice {
                if !fits {
                    failures.push(format!(
                        "seed {:?}, step {step}: {asking:?} reaches {chosen:?}, which lacks what \
                         it names",
                        game.record.seed()
                    ));
                }
                *count += trace
                    .events()
                    .iter()
                    .filter(|event| {
                        matches!(event, Event::LastingEffectBegan { effect } if effect.card == *chosen)
                    })
                    .count();
            }
        }
        if let Action::Activate { card, .. } = action {
            used.don_condition_activations +=
                usize::from(definitions[card].as_str() == "anvil_smith");
        }
        if matches!(action, Action::Answer { .. }) {
            used.rested_don_cards_given += moves(trace.events(), "cost_area", "given_don").count();
        }
        used.don_cards_returned_from_the_cost_area +=
            moves(trace.events(), "cost_area", "don_deck").count();
        used.don_cards_returned_from_a_host +=
            moves(trace.events(), "given_don", "don_deck").count();
        if let Action::Activate { card, .. } = action {
            used.untaps_prevented += usize::from(
                definitions[card].as_str() == "rune_scribe"
                    && prohibited(card, "become_active", &lasting),
            );
        }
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
        for event in trace.events() {
            let Event::ItemFizzled { item } = event else {
                continue;
            };
            if !matches!(&item.source, StackSource::Action(id) if id.as_str() == "attack") {
                continue;
            }
            let left = |param: &str| {
                item.bound
                    .iter()
                    .any(|bound| bound.param.as_str() == param && bound.left)
            };
            used.fizzled_attacks += 1;
            used.battles_ended_by_a_leaving_attacker += usize::from(left("attacker"));
            used.battles_ended_by_a_leaving_target += usize::from(left("target"));
        }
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
                // The comparison: the Attack Power of the attacker against the target's power, each
                // with the Lasting Effects of the moment (ADR-0086).
                let bonus_of_turn = if attacker_leader {
                    own_turn_bonus(attacker, &zones)
                } else {
                    stage_bonus(attacker, &zones)
                };
                used.own_turn_attacks += usize::from(attacker_leader && bonus_of_turn > 0);
                used.stage_modifier_attacks += usize::from(!attacker_leader && bonus_of_turn > 0);
                // [DON!! x2] +2000 (ADR-0100), in either Player's Turn.
                let don_bonus = |card: &CardInstanceId| {
                    let given = given_power.get(card).copied().unwrap_or(0);
                    if definitions[card].as_str() == "tidal_ram" && given >= 2 * POWER_PER_DON {
                        2 * POWER_PER_DON
                    } else {
                        0
                    }
                };
                used.don_condition_powered_battles +=
                    usize::from(don_bonus(attacker) > 0 || don_bonus(target) > 0);
                let bonus_of_captains = if attacker_leader {
                    0
                } else {
                    captain_bonus(attacker, &zones)
                };
                used.river_guild_powered_attacks += usize::from(bonus_of_captains > 0);
                let attacker_power = attacker_power
                    + bonus_of_captains
                    + bonus_of_turn
                    + don_bonus(attacker)
                    + modifiers(attacker, &lasting);
                let total_power = attacker_power + given_power.get(attacker).copied().unwrap_or(0);
                // [Opponent's Turn] (ADR-0098): the target is not the Active Player's.
                let bonus_of_opponents_turn = if definitions[target].as_str() == "bulwark_tortoise"
                {
                    2 * POWER_PER_DON
                } else {
                    0
                };
                let defending_power = target_power
                    + bonus_of_opponents_turn
                    + don_bonus(target)
                    + modifiers(target, &lasting);
                used.opponents_turn_decided_attacks += usize::from(
                    bonus_of_opponents_turn > 0
                        && total_power >= defending_power - bonus_of_opponents_turn
                        && total_power < defending_power,
                );
                // What the defender's counters added to the target for this Battle.
                let countered: i64 = lasting
                    .iter()
                    .filter(|effect| {
                        effect.card == *target
                            && effect.duration.as_str() == "battle"
                            && effect.controller != owners[attacker]
                    })
                    .map(|effect| match &effect.change {
                        ActiveChange::Modify { amount, .. } => *amount,
                        ActiveChange::Prohibit { .. } => 0,
                    })
                    .sum();
                // A Character that cannot be K.O.'d stays after a lost battle (ADR-0087).
                let protected = !target_leader && prohibited(target, "be_koed", &lasting);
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
                let wins = total_power >= defending_power;
                used.kos_prevented += usize::from(protected && wins);
                assert_eq!(
                    won,
                    wins && !protected,
                    "seed {:?}, step {step}: the attack of {total_power} on {defending_power} \
                     does not end as the recomputed comparison says",
                    game.record.seed()
                );
                // A hit on a Leader deals its damage (ADR-0085), judged against the Life cards the
                // defender had before this Pass, over every transition up to the end of the Battle.
                if target_leader && total_power >= defending_power {
                    let life_before = zones
                        .iter()
                        .filter(|(card, zone)| {
                            zone.as_str() == "life_area" && owners.get(*card) == owners.get(target)
                        })
                        .count();
                    let (double_attack, banish) =
                        (has(attacker, "double_attack"), has(attacker, "banish"));
                    hit = Some(Hit {
                        defender: owners[target],
                        life_before,
                        double_attack,
                        banish,
                        events: Vec::new(),
                        step,
                    });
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
                    total_power >= defending_power - countered
                        && total_power < defending_power
                        && !won,
                );
                used.ko_fired_after_a_battle +=
                    usize::from(beetle_don_moves(trace.events(), &definitions) > 0);
                let defeated = !target_leader
                    && trace.events().iter().any(|event| {
                        matches!(event, Event::CardMoved { card, to, .. }
                            if card == target && to.as_str() == "trash")
                    });
                used.hosts_with_given_don_defeated +=
                    usize::from(defeated && given_power.get(target).copied().unwrap_or(0) > 0);
            }
        }
        // Not the Answers to the mulligan (guardrail #227): the last one runs Turn 1's DON!! Phase.
        if matches!(
            action,
            Action::Answer {
                answer: Answer::Card(_) | Answer::Option(_),
                ..
            }
        ) {
            used.ko_fired_after_an_effect +=
                usize::from(beetle_don_moves(trace.events(), &definitions) > 0);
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
                            && beetle_don_moves(trace.events(), &definitions) == 0,
                    );
                }
                _ => {}
            }
        }
        if matches!(action, Action::Pass { .. }) {
            block_resolved_open = false;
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
                    countered_by_character = false;
                    countered_by_event = false;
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
                    // push of the item and before what an [On Your Opponent's Attack] of the
                    // defender does, which a `vigil_owl` begins by setting its `ability_used`. So
                    // does the end of the Block Step that [Unblockable] writes on the same matcher
                    // (ADR-0085), which is no [When Attacking] ability.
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
                        .take_while(|event| !uses(event, "vigil_owl", &definitions))
                        .any(|event| !ends_the_block_step(event));
                    unblockable_battle = is_unblockable(attacker);
                    battle_target = Some(*target);
                    responded = false;
                    block_resolved_open = false;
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
                        used.don_condition_triggered_effects += usize::from(
                            definitions[attacker].as_str() == "gust_sparrow"
                                && moves(trace.events(), "deck", "hand").next().is_some(),
                        );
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
                "use_don_minus" => {
                    used.don_minus_uses += 1;
                    returning = Some(0);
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
                    responded = true;
                }
                "use_event_card" => used.main_event_cards_used += 1,
                "counter_with_event_card" => {
                    responded = true;
                    used.counter_event_cards_used += 1;
                    used.battles_with_event_card_and_character_counters +=
                        usize::from(countered_by_character && !countered_by_event);
                    countered_by_event = true;
                }
                "counter" => {
                    responded = true;
                    used.battles_with_event_card_and_character_counters +=
                        usize::from(countered_by_event && !countered_by_character);
                    countered_by_character = true;
                    used.counters += 1;
                    let [_, tcg_engine::declarative::Argument::Card(helped)] = arguments else {
                        panic!("a `counter` names a card and the card it helps: {arguments:?}");
                    };
                    used.counters_for_another_card += usize::from(battle_target != Some(*helped));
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
        if let Some(mut open) = hit.take() {
            open.events.extend(trace.events().iter().cloned());
            let over = trace
                .events()
                .iter()
                .any(|event| ends_the_battle(event) || matches!(event, Event::GameEnded { .. }));
            if over {
                failures.extend(open.failure(game));
            } else {
                hit = Some(open);
            }
        }
        // Effects that resolve at the end of a Battle that set a Life card aside waited for its
        // damage.
        let mut waiting_for_the_battle = false;
        let mut waited = false;
        let mut turn_effects_ended_of: BTreeSet<PlayerId> = BTreeSet::new();
        // The Main Phase of this transition began, and a `bramble_guard` became the target.
        let mut main_began = false;
        let mut bramble_blocked = false;
        for (at, event) in trace.events().iter().enumerate() {
            waited |= waiting_for_the_battle
                && !is_quiet_at_the_end_of_a_battle(trace.events(), at, &definitions);
            waiting_for_the_battle &= !ends_the_battle(event);
            match event {
                Event::MomentReached { moment, .. } => match moment.as_str() {
                    "main_start" => main_began = true,
                    "own_turn_end" => turn_end = Some("own_turn_end"),
                    "opponents_turn_end" => turn_end = Some("opponents_turn_end"),
                    "battle_end" => waiting_for_the_battle |= damages > 0,
                    _ => {}
                },
                Event::TurnBegan { player, .. } => {
                    active = Some(*player);
                    turn_end = None;
                }
                Event::ItemFizzled { item } if matches!(&item.source, StackSource::Action(id) if id.as_str() == "attack") =>
                {
                    used.battles_ended_in_the_attack_step +=
                        usize::from(!responded && !matches!(action, Action::Pass { .. }));
                    used.battles_ended_in_the_block_step += usize::from(block_resolved_open);
                }
                Event::ItemResolved { item } if matches!(&item.source, StackSource::Action(id) if id.as_str() == "attack") =>
                {
                    damages = 0;
                    used_on_the_first_damage = false;
                }
                Event::DecisionPending { .. } => {
                    used.on_block_effects += usize::from(bramble_blocked);
                    bramble_blocked = false;
                    asked_about = zones
                        .iter()
                        .find(|(_, zone)| zone.as_str() == "damage_area")
                        .map(|(card, _)| *card);
                    if let Some(card) = &asked_about {
                        used.trigger_questions += 1;
                        used.trigger_questions_with_one_answer +=
                            usize::from(!has(card, "trigger"));
                    }
                }
                Event::DecisionAnswered {
                    answer: Answer::Card(chosen),
                    ..
                } => {
                    if let Some(card) = asked_about.take() {
                        used.triggers_declined +=
                            usize::from(*chosen != card && has(&card, "trigger"));
                    }
                }
                Event::CardMoved { card, from, to, .. } => {
                    if to.as_str() == "don_deck" {
                        returning = returning.map(|returned| returned + 1);
                    }
                    match (from.as_str(), to.as_str()) {
                        ("life_area", "damage_area") => {
                            damages += 1;
                            used.triggers_used_on_the_first_damage_of_two +=
                                usize::from(damages == 2 && used_on_the_first_damage);
                        }
                        ("damage_area", "trigger_area") => {
                            match card_type(card) {
                                "character" => used.triggers_used_by_characters += 1,
                                "event_card" => used.triggers_used_by_event_cards += 1,
                                other => panic!("{card:?} is a `{other}` with a [Trigger]"),
                            }
                            used_on_the_first_damage |= damages == 1;
                        }
                        ("trigger_area", "character_area") => {
                            used.characters_played_by_a_trigger += 1;
                        }
                        _ => {}
                    }
                    zones.insert(*card, to.as_str().to_string());
                    lasting.retain(|effect| effect.card != *card);
                    used.main_start_effects +=
                        usize::from(main_began && from.as_str() == "deck" && to.as_str() == "hand");
                }
                Event::CardMovedFaceDown { card, to, .. } => {
                    zones.insert(*card, to.as_str().to_string());
                    lasting.retain(|effect| effect.card != *card);
                }
                Event::OpeningItemRebound { card, .. } => {
                    battle_target = Some(*card);
                    block_resolved_open = true;
                    bramble_blocked = definitions[card].as_str() == "bramble_guard";
                }
                Event::LastingEffectBegan { effect } => {
                    // The bonus that a `dawn_cantor` and an `ink_scholar` give themselves.
                    if effect.duration.as_str() == "turn"
                        && matches!(effect.change, ActiveChange::Modify { amount, .. } if amount > 0)
                    {
                        used.turn_start_effects +=
                            usize::from(definitions[&effect.card].as_str() == "dawn_cantor");
                        used.event_card_used_effects +=
                            usize::from(definitions[&effect.card].as_str() == "ink_scholar");
                    }
                    match effect.duration.as_str() {
                        "battle" => used.battle_effects_begun += 1,
                        "turn" => used.turn_effects_begun += 1,
                        "opponents_next_turn" => used.opponents_next_turn_effects_begun += 1,
                        "own_next_turn" => used.own_next_turn_effects_begun += 1,
                        other => panic!("the Leader Ruleset has no Duration `{other}`"),
                    }
                    match &effect.change {
                        ActiveChange::Modify { .. } if answering_as("null_sage") => {
                            used.power_set_to_0 += 1;
                        }
                        ActiveChange::Modify { amount, .. } => {
                            used.power_raised += usize::from(*amount > 0);
                            used.power_lowered += usize::from(*amount < 0);
                        }
                        ActiveChange::Prohibit { prohibition } => match prohibition.as_str() {
                            "attack" => used.attack_prohibitions_begun += 1,
                            "block" => used.block_prohibitions_begun += 1,
                            "become_active" => used.become_active_prohibitions_begun += 1,
                            "be_koed" => used.be_koed_prohibitions_begun += 1,
                            other => panic!("the Leader Ruleset has no prohibition `{other}`"),
                        },
                    }
                    lasting.push(effect.clone());
                }
                Event::LastingEffectEnded { effect } => {
                    if effect.duration.as_str() == "turn" {
                        turn_effects_ended_of.insert(effect.controller);
                    }
                    let at = lasting
                        .iter()
                        .position(|held| held == effect)
                        .unwrap_or_else(|| panic!("an effect that never began ends: {effect:?}"));
                    lasting.remove(at);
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
                    used.opponents_turn_end_effects +=
                        usize::from(*value && turn_end == Some("opponents_turn_end"));
                    used.don_cards_placed_rested += usize::from(
                        *value
                            && matches!(
                                at.checked_sub(1).map(|before| &trace.events()[before]),
                                Some(Event::CardMoved { card: moved, from, to, .. })
                                    if moved == card
                                        && from.as_str() == "don_deck"
                                        && to.as_str() == "cost_area"
                            ),
                    );
                    used.own_turn_end_effects += usize::from(
                        !*value
                            && turn_end == Some("own_turn_end")
                            && definitions[card].as_str() == "hearth_keeper"
                            && rested.contains(card),
                    );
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
                Event::CardStateChanged { card, .. } if sets_ability_used(event).is_some() => {
                    // A DON!! -X is paid in full before its effect, which begins here.
                    let printed = printed_don_minus(card);
                    if let Some(returned) = returning.filter(|_| printed > 0) {
                        if returned != printed {
                            failures.push(format!(
                                "seed {:?}, step {step}: {card:?} has DON!! -{printed} and its \
                                 effect begins after {returned} returns",
                                game.record.seed()
                            ));
                        }
                        used.don_minus_two_paid += usize::from(returned == 2);
                        returning = None;
                    }
                    used.battle_end_effects +=
                        usize::from(definitions[card].as_str() == "spark_tender");
                    used.on_opponents_attack_effects +=
                        usize::from(definitions[card].as_str() == "vigil_owl");
                    used.once_per_turn_used_in_the_opponents_turn +=
                        usize::from(active != owners.get(card).copied());
                }
                _ => {}
            }
        }
        used.effects_that_waited_for_the_damage += usize::from(waited);
        used.end_phases_ending_turn_effects_of_both_players +=
            usize::from(turn_effects_ended_of.len() == 2);
        // The cards the Refresh Phase of this `pass_turn` left rested.
        for event in trace.events() {
            if let Event::TurnBegan { player, .. } = event {
                used.untaps_prevented += rested
                    .iter()
                    .filter(|card| {
                        owners.get(*card) == Some(player)
                            && prohibited(card, "become_active", &lasting)
                    })
                    .count();
            }
        }
        if trace
            .events()
            .iter()
            .any(|event| matches!(event, Event::DecisionPending { .. }))
        {
            let set_aside = |area: &str| {
                zones
                    .iter()
                    .find(|(_, zone)| zone.as_str() == area)
                    .map(|(card, _)| definitions[card].clone())
            };
            // The card of a Choice inside a [Trigger] is in the Trigger Area; the question about a
            // damaged card asks for none.
            asker = match (set_aside("trigger_area"), set_aside("damage_area")) {
                (Some(using), _) => Some(using),
                (None, Some(_)) => None,
                (None, None) => declared(action).and_then(|(_, id, arguments)| {
                    match (id.as_str(), arguments.first()) {
                        (
                            "play_character"
                            | "replace_character"
                            | "use_event_card"
                            | "counter_with_event_card",
                            Some(tcg_engine::declarative::Argument::Card(card)),
                        ) => Some(definitions[card].clone()),
                        _ => None,
                    }
                }),
            };
        }
    }
    if let Some(open) = hit {
        failures.extend(open.failure(game));
    }
    if let Some(outcome) = game.state.outcome() {
        if let [loss] = outcome.losses() {
            match loss
                .reason
                .win_condition()
                .map_or("conceded", |id| id.as_str())
            {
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
/// a Character of the other Player that moved to the trash (`ash_viper`, `ember_volley` and
/// `reef_lancer` choose an opponent's, and `pyre_keeper` and the Character limit, which are no K.O.,
/// their controller's own).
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

/// The card whose `ability_used` the Event sets: a use of its [Once Per Turn] ability.
fn sets_ability_used(event: &Event) -> Option<CardInstanceId> {
    match event {
        Event::CardStateChanged {
            card,
            state,
            value: FieldValue::Bool(true),
        } if state.as_str() == "ability_used" => Some(*card),
        _ => None,
    }
}

/// Whether the Event is a use of the [Once Per Turn] ability of a card of Card Definition
/// `definition`.
fn uses(event: &Event, definition: &str, definitions: &BTreeMap<CardInstanceId, CardId>) -> bool {
    sets_ability_used(event).is_some_and(|card| definitions[&card].as_str() == definition)
}

/// Whether the Event at `at` is part of the ability of a `spark_tender`: the use of it, or the DON!!
/// card that it moves right after, or its draw from an empty DON!! deck.
fn is_of_a_spark_tender(
    events: &[Event],
    at: usize,
    definitions: &BTreeMap<CardInstanceId, CardId>,
) -> bool {
    let event = &events[at];
    if uses(event, "spark_tender", definitions) {
        return true;
    }
    let moves_a_don_card = match event {
        Event::CardMoved { from, to, .. } => {
            from.as_str() == "don_deck" && to.as_str() == "cost_area"
        }
        Event::DrawFromEmptyZone { zone, .. } => zone.as_str() == "don_deck",
        _ => false,
    };
    moves_a_don_card
        && at
            .checked_sub(1)
            .is_some_and(|before| uses(&events[before], "spark_tender", definitions))
}

/// Whether the Event at `at`, after the `battle_end` Moment, is no effect that waited for the
/// damage: it is a `spark_tender`'s, or the rest of the attack's own list, or the end of the Game.
fn is_quiet_at_the_end_of_a_battle(
    events: &[Event],
    at: usize,
    definitions: &BTreeMap<CardInstanceId, CardId>,
) -> bool {
    match &events[at] {
        Event::GameEnded { .. } | Event::LastingEffectEnded { .. } => true,
        Event::PlayerStateChanged { state, .. } => {
            matches!(state.as_str(), "attacking" | "block_step_over")
        }
        _ => is_of_a_spark_tender(events, at, definitions),
    }
}

/// The DON!! cards a `grave_beetle` moves by its [On K.O.] in one transition: the moves from the
/// DON!! deck to the cost area, those of a DON!! Phase and of a `spark_tender` apart. No other
/// effect of the catalog that an attack, a choice or a play can run moves one.
fn beetle_don_moves(events: &[Event], definitions: &BTreeMap<CardInstanceId, CardId>) -> usize {
    let mut don_phase = false;
    let mut moved = 0;
    for (at, event) in events.iter().enumerate() {
        match event {
            Event::PhaseBegan { phase } => don_phase = phase.as_str() == "don",
            Event::CardMoved { from, to, .. }
                if from.as_str() == "don_deck" && to.as_str() == "cost_area" =>
            {
                moved += usize::from(!don_phase && !is_of_a_spark_tender(events, at, definitions));
            }
            _ => {}
        }
    }
    moved
}

/// The initial value of the instance state `name` of a card of `card_type`, when it is a literal.
fn initial(ruleset: &DeclarativeRuleset, card_type: &CardTypeId, name: &str) -> Option<FieldValue> {
    ruleset
        .definition()
        .card_type(card_type)?
        .instance_state()
        .iter()
        .find(|state| state.name().as_str() == name)
        .and_then(|state| match state.init() {
            Initializer::Literal(value) => Some(value.clone()),
            Initializer::FromField(_) => None,
        })
}

/// The Leader Ruleset in which a queued trigger of a card that moved stays (ADR-0097).
static KEEPING_QUEUED_TRIGGERS: LazyLock<DeclarativeRuleset> = LazyLock::new(|| {
    let ruleset = edit(
        LEADER_RULESET,
        "lost_when_moved: true",
        "lost_when_moved: false",
    );
    ruleset_from(&ruleset, LEADER_CATALOG)
});

/// The Actions of a Game whose transition is another without `lost_when_moved`: a queued trigger
/// was lost with its card (ADR-0097). Only an Action that moves a card out of an Active Zone can be
/// one, when that card has a trigger that the move itself does not wake, so only those are run a
/// second time.
fn effects_lost(ruleset: &DeclarativeRuleset, game: &SelfPlayGame) -> usize {
    let definitions = definitions_of(game);
    let has_a_trigger_to_lose = |card: &CardInstanceId| {
        ruleset
            .catalog()
            .card(&definitions[card])
            .is_some_and(|card| {
                card.effects().iter().any(|effect| {
                    matches!(effect, CardEffect::Triggered(triggered)
                        if !matches!(triggered.matcher(), TriggerMatcher::Moved { .. }))
                })
            })
    };
    let can_lose = |events: &[Event]| {
        events.iter().any(|event| match event {
            Event::CardMoved { card, from, .. } | Event::CardMovedFaceDown { card, from, .. } => {
                ruleset.definition().is_effects_active_zone(from) && has_a_trigger_to_lose(card)
            }
            _ => false,
        })
    };
    let steps: Vec<bool> = game
        .traces
        .iter()
        .map(|trace| can_lose(trace.events()))
        .collect();
    // The GameState before each of those Actions, from the Empty GameState and the Events.
    let Some(last) = steps.iter().rposition(|&step| step) else {
        return 0;
    };
    let mut state = game.creation.empty.clone();
    let apply = |state: &mut GameState, events: &[Event]| {
        for event in events {
            state
                .apply(event)
                .expect("the Event of a played Game applies");
        }
    };
    apply(&mut state, game.creation.opening.trace.events());
    let mut lost = 0;
    for ((action, trace), &step) in game
        .record
        .actions()
        .iter()
        .zip(&game.traces)
        .zip(&steps)
        .take(last + 1)
    {
        if step {
            let other = KEEPING_QUEUED_TRIGGERS.transition(&state, action);
            lost += usize::from(!other.is_ok_and(|other| other.trace == *trace));
        }
        apply(&mut state, trace.events());
    }
    lost
}

/// The Invariant of a new card (ADR-0083, ADR-0084), over every transition of one Game: every
/// Character that a `CardMoved` took out of the Character area, and every Stage it took out of the
/// Stage area, ends the transition with its initial states, `knocked_out` excepted, and
/// `knocked_out` is true exactly for the K.O.s. The states are followed
/// from the `CardStateChanged` Events, and only the moved cards are read. A `grave_beetle` that is
/// trashed without a K.O. moves no DON!! card.
fn new_card_failures(ruleset: &DeclarativeRuleset, game: &SelfPlayGame) -> Vec<String> {
    let character = CardTypeId::new("character");
    let stage = CardTypeId::new("stage");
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
                    left.push((*card, &character));
                }
                Event::CardMoved { card, from, .. } if from.as_str() == "stage_area" => {
                    left.push((*card, &stage));
                }
                _ => {}
            }
        }
        let knocked_out = knocked_out_in(action, trace.events(), &owners);
        for (card, card_type) in left {
            // A state no Event has changed has the value it started with.
            let actual = |name: &str| {
                states
                    .get(&(card, name))
                    .map(|&value| value.clone())
                    .or_else(|| initial(ruleset, card_type, name))
            };
            // `knocked_out` is a state of a Character alone: a Stage has none.
            let exceptions: Vec<(&str, FieldValue)> = initial(ruleset, card_type, "knocked_out")
                .map(|_| {
                    let knocked_out = FieldValue::Bool(knocked_out.contains(&card));
                    ("knocked_out", knocked_out)
                })
                .into_iter()
                .collect();
            failures.extend(
                state_failures(
                    ruleset.definition(),
                    Stateful::Card(card_type),
                    actual,
                    &exceptions,
                )
                .into_iter()
                .map(|failure| format!("step {step}: {card:?} left its area, and {failure}")),
            );
            if !knocked_out.contains(&card)
                && definitions[&card].as_str() == "grave_beetle"
                && beetle_don_moves(trace.events(), &definitions) > 0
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

/// The zones an Event card may be in (ADR-0089, ADR-0091): it is used from the Hand and never in
/// play, and as a Life card it passes through the Damage Area and the Trigger Area.
const EVENT_CARD_ZONES: [&str; 6] = [
    "deck",
    "hand",
    "life_area",
    "trash",
    "damage_area",
    "trigger_area",
];

/// The Invariant of Event cards over one GameState: each is in one of `EVENT_CARD_ZONES`. The zones
/// are walked as the GameState holds them, so a zone the ruleset adds is judged too. `None` when it
/// holds.
fn event_card_zone_failure(ruleset: &DeclarativeRuleset, state: &GameState) -> Option<String> {
    for &player in state.player_order().players() {
        let Some(zones) = state.zones(player) else {
            return Some(format!("Player {}: there are no zones", player.0));
        };
        for held in zones {
            if EVENT_CARD_ZONES.contains(&held.zone().as_str()) {
                continue;
            }
            for &card in held.cards() {
                let card_type = state
                    .card(card)
                    .and_then(|instance| ruleset.catalog().card(instance.definition()))
                    .map(|definition| definition.card_type().as_str());
                if card_type == Some("event_card") {
                    return Some(format!(
                        "Player {}: the Event card {card:?} is in `{}`",
                        player.0,
                        held.zone().as_str()
                    ));
                }
            }
        }
    }
    None
}

/// The zones a hit sets its Life card aside in (ADR-0091).
const SET_ASIDE_ZONES: [&str; 2] = ["damage_area", "trigger_area"];

/// The cards in the Damage Areas and the Trigger Areas, each with its Player, or the first zone that
/// is missing.
fn set_aside_cards(state: &GameState) -> Result<Vec<(PlayerId, CardInstanceId)>, String> {
    let mut held = Vec::new();
    for &player in state.player_order().players() {
        for area in SET_ASIDE_ZONES {
            let Some(cards) =
                state.zone(player, &tcg_engine::ruleset_definition::ZoneId::new(area))
            else {
                return Err(format!("Player {}: there is no zone `{area}`", player.0));
            };
            held.extend(cards.iter().map(|&card| (player, card)));
        }
    }
    Ok(held)
}

/// The defender of the hit that waits for an Answer: the Player whose card is set aside while a
/// decision is pending.
fn defender_of_a_hit_in_progress(state: &GameState) -> Option<PlayerId> {
    state.pending_decision()?;
    set_aside_cards(state)
        .ok()?
        .first()
        .map(|&(player, _)| player)
}

/// The Invariant of the set-aside zones between two transitions (ADR-0091): at most one card is set
/// aside, and none when no decision is pending, unless the Game is over. `None` when it holds.
fn set_aside_failure(state: &GameState) -> Option<String> {
    let held = match set_aside_cards(state) {
        Ok(held) => held,
        Err(missing) => return Some(missing),
    };
    if state.outcome().is_some() {
        return None;
    }
    let most = usize::from(state.pending_decision().is_some());
    (held.len() > most).then(|| {
        format!(
            "{held:?} are set aside with {:?} pending",
            state.pending_decision().map(|pending| pending.kind())
        )
    })
}

/// The attacker of a Battle held open at its end: a decision is pending at the `battle_end` Moment,
/// whose Continuation goes on with the attack's list or with its `on_fizzle` (ADR-0096).
fn attacker_of_a_battle_held_at_its_end(state: &GameState) -> Option<PlayerId> {
    state
        .pending_decision()?
        .paused()
        .then
        .iter()
        .find_map(|then| match then {
            Continuation::Effects(frame) => match &frame.source {
                EffectSource::Action { action, player }
                | EffectSource::Fizzled { action, player }
                    if action.as_str() == "attack" =>
                {
                    Some(*player)
                }
                _ => None,
            },
            _ => None,
        })
}

/// The Invariant of a Battle between two transitions (ADR-0089, ADR-0091, ADR-0096): with an empty
/// Stack, the Game not over, no hit waiting for an Answer and no decision pending at the end of a
/// Battle, no Battle goes on, so both Players' `attacking` and `block_step_over` are false. While a
/// hit waits, the attacker, the Player other than the defender, is `attacking` still, and so is the
/// attacker of a Battle held at its end. It holds after an attack that resolved and after one that
/// Fizzled. `None` when it holds.
fn battle_rest_failure(state: &GameState) -> Option<String> {
    if !state.stack().is_empty() || state.outcome().is_some() {
        return None;
    }
    let attacker = attacker_of_a_battle_held_at_its_end(state).or_else(|| {
        let defender = defender_of_a_hit_in_progress(state)?;
        state
            .player_order()
            .players()
            .iter()
            .copied()
            .find(|&player| player != defender)
    });
    for &player in state.player_order().players() {
        if attacker == Some(player) {
            let attacking = state.player_state_value(
                player,
                &tcg_engine::ruleset_definition::PlayerStateId::new("attacking"),
            );
            if attacking != Some(&FieldValue::Bool(true)) {
                return Some(format!(
                    "Player {}: `attacking` is {attacking:?} while its Battle waits for an Answer",
                    player.0
                ));
            }
            continue;
        }
        for name in ["attacking", "block_step_over"] {
            let value = state.player_state_value(
                player,
                &tcg_engine::ruleset_definition::PlayerStateId::new(name),
            );
            if value != Some(&FieldValue::Bool(false)) {
                return Some(format!(
                    "Player {}: `{name}` is {value:?} with an empty Stack",
                    player.0
                ));
            }
        }
    }
    None
}

/// `area_limit_failure`, `lasting_effect_failure`, `battle_rest_failure`, `set_aside_failure`,
/// `event_card_zone_failure` and `don_cards_are_conserved` over the GameStates of one Game, in one walk: the Empty GameState with
/// the Events applied one by one. The area limits are judged after each `CardMoved` into a limited
/// area, the only way a count grows, and at the end; the Event card zones after each `CardMoved` into
/// another zone than theirs, the only way one gets there, and at the end; the Lasting Effects and the
/// Battle, the set-aside zones and the DON!! cards after the creation and after every Action. Each
/// Invariant gives its first failure.
fn state_walk_failures(ruleset: &DeclarativeRuleset, game: &SelfPlayGame) -> Vec<String> {
    let mut state = game.creation.empty.clone();
    let mut area = None;
    let mut lasting = None;
    let mut battle = None;
    let mut set_aside = None;
    let mut event_cards = None;
    let mut don = None;
    let traces = std::iter::once(game.creation.opening.trace.events())
        .chain(game.traces.iter().map(|trace| trace.events()));
    for events in traces {
        for event in events {
            state
                .apply(event)
                .expect("the Event of a played Game applies");
            let enters = matches!(event, Event::CardMoved { to, .. }
                if AREA_LIMITS.iter().any(|(limited, _)| to.as_str() == *limited));
            if enters {
                area = area.or_else(|| area_limit_failure(&state));
            }
            if matches!(event, Event::CardMoved { to, .. }
                if !EVENT_CARD_ZONES.contains(&to.as_str()))
            {
                event_cards = event_cards.or_else(|| event_card_zone_failure(ruleset, &state));
            }
        }
        lasting = lasting.or_else(|| lasting_effect_failure(&state));
        battle = battle.or_else(|| battle_rest_failure(&state));
        set_aside = set_aside.or_else(|| set_aside_failure(&state));
        don = don.or_else(|| don_cards_are_conserved(&state).err());
    }
    area.or_else(|| area_limit_failure(&state))
        .into_iter()
        .chain(lasting)
        .chain(battle)
        .chain(set_aside)
        .chain(don)
        .chain(event_cards.or_else(|| event_card_zone_failure(ruleset, &state)))
        .collect()
}

#[test]
fn area_limit_failure_names_a_state_with_a_sixth_character_or_a_second_stage() {
    let ruleset = leader();
    let creation = ruleset
        .create_game(&leader_decks(&ruleset), Seed(1))
        .expect("the decks create a game");
    let opening = keep_opening_hands(&ruleset, &creation.opening).0;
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
        // A DON!! card, a Stage and an Event card host nothing.
        if matches!(
            definition.card_type().as_str(),
            "don" | "stage" | "event_card"
        ) {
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

/// The DON!! cards of each Player (ADR-0100).
const DON_CARDS: i64 = 10;

/// The Invariant of the conservation of DON!! cards (ADR-0100): each Player has exactly 10 over the
/// DON!! deck, the cost area, the `given_don_count` of their Leader and the `given_don_count` of
/// their Characters in the Character area, and every card of their DON!! deck is active.
fn don_cards_are_conserved(state: &GameState) -> Result<(), String> {
    let count = tcg_engine::ruleset_definition::StateName::new("given_don_count");
    let tapped = tcg_engine::ruleset_definition::StateName::new("tapped");
    for &player in state.player_order().players() {
        let zone = |id: &str| {
            state
                .zone(player, &tcg_engine::ruleset_definition::ZoneId::new(id))
                .ok_or_else(|| format!("Player {}: no zone `{id}`", player.0))
        };
        let (deck, cost_area) = (zone("don_deck")?, zone("cost_area")?);
        for &card in deck {
            let rested = state.card(card).and_then(|card| card.state_value(&tapped));
            if rested != Some(&FieldValue::Bool(false)) {
                return Err(format!(
                    "Player {}: {card:?} of the DON!! deck has `tapped` {rested:?}",
                    player.0
                ));
            }
        }
        let mut held = i64::try_from(deck.len() + cost_area.len())
            .map_err(|error| format!("Player {}: {error}", player.0))?;
        for &host in zone("leader_area")?.iter().chain(zone("character_area")?) {
            match state.card(host).and_then(|card| card.state_value(&count)) {
                Some(FieldValue::Int(given)) => held += given,
                other => {
                    return Err(format!(
                        "Player {}: the host {host:?} has the `given_don_count` {other:?}",
                        player.0
                    ));
                }
            }
        }
        if held != DON_CARDS {
            return Err(format!(
                "Player {}: {held} DON!! cards over the four places, not {DON_CARDS}",
                player.0
            ));
        }
    }
    Ok(())
}

#[test]
fn don_cards_are_conserved_fails_on_a_lost_or_a_rested_don_card() {
    let ruleset = leader();
    let creation = ruleset
        .create_game(&leader_decks(&ruleset), Seed(1))
        .expect("the decks create a game");
    let opening = keep_opening_hands(&ruleset, &creation.opening).0;
    assert_eq!(don_cards_are_conserved(&opening), Ok(()));
    let player = PlayerId(0);
    let zone = |id: &str| tcg_engine::ruleset_definition::ZoneId::new(id);
    let top = *opening
        .zone(player, &zone("don_deck"))
        .and_then(<[CardInstanceId]>::last)
        .expect("the DON!! deck holds a card");
    let leader_card = opening
        .zone(player, &zone("leader_area"))
        .expect("the Leader area exists")[0];
    let after = |event: Event| {
        let mut state = opening.clone();
        state.apply(&event).expect("the arranged Event is accepted");
        don_cards_are_conserved(&state)
    };
    // A card that left the four places: given, with no host counting it.
    let lost = after(Event::CardMoved {
        card: top,
        player,
        from: zone("don_deck"),
        to: zone("given_don"),
    });
    assert!(lost.is_err_and(|failure| failure.contains("9 DON!! cards")));
    // A host that counts a card there is not.
    let counted = after(Event::CardStateChanged {
        card: leader_card,
        state: tcg_engine::ruleset_definition::StateName::new("given_don_count"),
        value: FieldValue::Int(1),
    });
    assert!(counted.is_err_and(|failure| failure.contains("11 DON!! cards")));
    // A rested card of the DON!! deck, which would be placed rested.
    let rested = after(Event::CardStateChanged {
        card: top,
        state: tcg_engine::ruleset_definition::StateName::new("tapped"),
        value: FieldValue::Bool(true),
    });
    assert!(rested.is_err_and(|failure| failure.contains("of the DON!! deck")));
}

/// The Invariant of the Battle (ADR-0074, ADR-0083): a Game that has ended has no Battle going on,
/// so every Player's `attacking` and `block_step_over` are at their init values in
/// the final GameState. The one exception is a Game that ended in an `attack` itself, by the
/// attacker's [When Attacking] draw of their last deck card: the last Action is that `attack` and
/// the only Loss is the attacker's `deck_out`. That attack never resolves, so the attacker's
/// `attacking` stays true. So does it in a Game that ended while a card was set aside, by the
/// defender's `deck_out` (ADR-0091): the attack's last effects never ran. `None` when it holds.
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
                    if loss.player == player && loss.reason.win_condition().is_some_and(|id| id.as_str() == "deck_out"))
            })
        })
        .or_else(|| {
            let defender = set_aside_cards(state).ok()?.first()?.0;
            state
                .outcome()
                .is_some_and(|outcome| {
                    matches!(outcome.losses(), [loss]
                        if loss.player == defender && loss.reason.win_condition().is_some_and(|id| id.as_str() == "deck_out"))
                })
                .then(|| {
                    state
                        .player_order()
                        .players()
                        .iter()
                        .copied()
                        .find(|&player| player != defender)
                })
                .flatten()
        });
    for &player in state.player_order().players() {
        let rest = (read(player, "attacking"), read(player, "block_step_over"));
        let expected = (
            Some(FieldValue::Bool(attacker == Some(player))),
            Some(FieldValue::Bool(false)),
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

/// The Invariant of Lasting Effects (ADR-0086, ADR-0087) over one GameState: each effect is on a
/// card of a Leader or Character area; one that lasts a battle is there only while the Stack holds
/// an attack, a hit waits for an Answer, or after the Game is over; one that lasts a Turn, only in the Turn it began; and one
/// that lasts until a later Turn, not past its end. `None` when it holds.
fn lasting_effect_failure(state: &GameState) -> Option<String> {
    let players = state.player_order().players();
    let now = u64::from(state.turn_number()?.get());
    let attacking = state
        .stack()
        .iter()
        .any(|item| matches!(&item.source, StackSource::Action(id) if id.as_str() == "attack"))
        || defender_of_a_hit_in_progress(state).is_some()
        || attacker_of_a_battle_held_at_its_end(state).is_some();
    for effect in state.lasting_effects() {
        let in_play = state
            .zone_of(effect.card)
            .is_some_and(|zone| matches!(zone.as_str(), "leader_area" | "character_area"));
        let began = u64::from(effect.turn.get());
        // The Player of Turn `n`: Turns alternate from the starting Player, seat 0.
        let player_of = |n: u64| {
            usize::try_from((n - 1) % 2)
                .ok()
                .and_then(|seat| players.get(seat).copied())
        };
        // The first Turn after the one it began in whose Player is, or is not, its controller.
        let next =
            |own: bool| (began + 1..).find(|&n| (player_of(n) == Some(effect.controller)) == own);
        let lives = match effect.duration.as_str() {
            "battle" => attacking || state.outcome().is_some(),
            "turn" => now == began,
            "opponents_next_turn" => next(false).is_some_and(|end| now <= end),
            "own_next_turn" => next(true).is_some_and(|start| now < start),
            _ => false,
        };
        if !in_play || !lives {
            return Some(format!(
                "Turn {now}: {effect:?} is on a card in {:?}",
                state.zone_of(effect.card)
            ));
        }
    }
    None
}

#[test]
fn battle_rest_failure_names_a_battle_left_set_with_an_empty_stack() {
    let ruleset = leader();
    let creation = ruleset
        .create_game(&leader_decks(&ruleset), Seed(1))
        .expect("the decks create a game");
    let mut opening = keep_opening_hands(&ruleset, &creation.opening).0;
    let zone = |id: &str| tcg_engine::ruleset_definition::ZoneId::new(id);
    let player = PlayerId(0);
    let apply = |state: &mut GameState, event: Event| {
        state.apply(&event).expect("the arranged Event is accepted");
    };
    let card = *opening
        .zone(player, &zone("deck"))
        .expect("the deck exists")
        .last()
        .expect("the deck holds a card");
    apply(
        &mut opening,
        Event::CardMoved {
            card,
            player,
            from: zone("deck"),
            to: zone("character_area"),
        },
    );
    assert_eq!(battle_rest_failure(&opening), None);

    for name in ["attacking", "block_step_over"] {
        for seat in [0, 1] {
            let mut left_set = opening.clone();
            apply(
                &mut left_set,
                Event::PlayerStateChanged {
                    player: PlayerId(seat),
                    state: tcg_engine::ruleset_definition::PlayerStateId::new(name),
                    value: FieldValue::Bool(true),
                },
            );
            assert!(
                battle_rest_failure(&left_set).is_some(),
                "`{name}` of seat {seat} with an empty Stack"
            );

            let leader_card = left_set
                .zone(PlayerId(1), &zone("leader_area"))
                .expect("the Leader area exists")[0];
            let bound = |param: &str, card, area: &str| tcg_engine::declarative::BoundCard {
                param: tcg_engine::ruleset_definition::ParamName::new(param),
                card,
                zone: zone(area),
                left: false,
            };
            let mut in_battle = left_set.clone();
            apply(
                &mut in_battle,
                Event::ItemPushed {
                    item: tcg_engine::declarative::StackItem {
                        controller: player,
                        source: StackSource::Action(tcg_engine::ruleset_definition::ActionId::new(
                            "attack",
                        )),
                        bound: vec![
                            bound("attacker", card, "character_area"),
                            bound("target", leader_card, "leader_area"),
                        ],
                    },
                },
            );
            assert_eq!(battle_rest_failure(&in_battle), None, "a Battle goes on");

            apply(
                &mut left_set,
                Event::GameEnded {
                    losses: vec![tcg_engine::declarative::Loss {
                        player,
                        reason: tcg_engine::declarative::LossReason::WinCondition(
                            tcg_engine::ruleset_definition::WinConditionId::new("deck_out"),
                        ),
                    }],
                },
            );
            assert_eq!(battle_rest_failure(&left_set), None, "the Game is over");
        }
    }
}

/// A GameState in which seat 0's attack on seat 1's Leader waits for seat 1's Answer about its
/// damaged Life card, with a battle effect on the attacker: reached by play from an arranged one.
fn a_state_with_a_question(ruleset: &DeclarativeRuleset) -> GameState {
    let creation = ruleset
        .create_game(&leader_decks(ruleset), Seed(1))
        .expect("the decks create a game");
    let mut state = keep_opening_hands(ruleset, &creation.opening).0;
    let zone = |id: &str| tcg_engine::ruleset_definition::ZoneId::new(id);
    let player = PlayerId(0);
    let attacker = state
        .cards()
        .iter()
        .find(|card| card.owner() == player && card.definition().as_str() == "harbor_crane")
        .expect("deck A holds a `harbor_crane`")
        .id();
    let from = state
        .zone_of(attacker)
        .expect("the card is in a zone")
        .clone();
    let target = state
        .zone(PlayerId(1), &zone("leader_area"))
        .expect("the Leader area exists")[0];
    for event in [
        Event::CardMoved {
            card: attacker,
            player,
            from,
            to: zone("character_area"),
        },
        Event::PlayerStateChanged {
            player,
            state: tcg_engine::ruleset_definition::PlayerStateId::new("first_turn_over"),
            value: FieldValue::Bool(true),
        },
        Event::LastingEffectBegan {
            effect: LastingEffect {
                card: attacker,
                controller: player,
                duration: tcg_engine::ruleset_definition::DurationId::new("battle"),
                change: ActiveChange::Modify {
                    field: FieldName::new("power"),
                    amount: 1,
                },
                turn: tcg_engine::turn::TurnNumber::new(1).expect("a Turn Number"),
            },
        },
    ] {
        state.apply(&event).expect("the arranged Event is accepted");
    }
    for action in [
        Action::Declared {
            player,
            action: tcg_engine::ruleset_definition::ActionId::new("attack"),
            arguments: vec![
                tcg_engine::declarative::Argument::Card(attacker),
                tcg_engine::declarative::Argument::Card(target),
            ],
        },
        Action::Pass {
            player: PlayerId(1),
        },
    ] {
        state = ruleset
            .transition(&state, &action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"))
            .state;
    }
    assert!(state.pending_decision().is_some(), "the owner is asked");
    state
}

#[test]
fn a_hit_waiting_for_an_answer_keeps_its_battle() {
    let state = a_state_with_a_question(&leader());
    assert!(state.stack().is_empty(), "the attack has resolved");
    assert_eq!(set_aside_failure(&state), None);
    assert_eq!(battle_rest_failure(&state), None);
    assert_eq!(lasting_effect_failure(&state), None);
}

#[test]
fn set_aside_failure_names_a_card_left_set_aside_with_nothing_pending() {
    let ruleset = leader();
    let creation = ruleset
        .create_game(&leader_decks(&ruleset), Seed(1))
        .expect("the decks create a game");
    let opening = keep_opening_hands(&ruleset, &creation.opening).0;
    let zone = |id: &str| tcg_engine::ruleset_definition::ZoneId::new(id);
    let player = PlayerId(0);
    let card = *opening
        .zone(player, &zone("deck"))
        .expect("the deck exists")
        .last()
        .expect("the deck holds a card");

    assert_eq!(set_aside_failure(&opening), None);
    for area in SET_ASIDE_ZONES {
        let mut state = opening.clone();
        state
            .apply(&Event::CardMoved {
                card,
                player,
                from: zone("deck"),
                to: zone(area),
            })
            .expect("the arranged Event is accepted");
        assert!(set_aside_failure(&state).is_some(), "a card in `{area}`");
        state
            .apply(&Event::GameEnded {
                losses: vec![tcg_engine::declarative::Loss {
                    player,
                    reason: tcg_engine::declarative::LossReason::WinCondition(
                        tcg_engine::ruleset_definition::WinConditionId::new("deck_out"),
                    ),
                }],
            })
            .expect("the arranged Event is accepted");
        assert_eq!(set_aside_failure(&state), None, "the Game is over");
    }
}

#[test]
fn event_card_zone_failure_names_an_event_card_in_play() {
    let ruleset = leader();
    let creation = ruleset
        .create_game(&leader_decks(&ruleset), Seed(1))
        .expect("the decks create a game");
    let opening = keep_opening_hands(&ruleset, &creation.opening).0;
    let player = PlayerId(0);
    let deck = tcg_engine::ruleset_definition::ZoneId::new("deck");
    let card = *opening
        .zone(player, &deck)
        .expect("the deck exists")
        .iter()
        .find(|&&card| {
            let definition = opening.card(card).expect("the card exists").definition();
            let card_type = ruleset
                .catalog()
                .card(definition)
                .expect("the card is in the catalog")
                .card_type();
            card_type.as_str() == "event_card"
        })
        .expect("the deck of seat 0 holds an Event card");

    let mut refused = 0;
    let mut allowed = 0;
    for zone in ruleset.definition().zones() {
        let mut state = opening.clone();
        if zone.id() != &deck {
            state
                .apply(&Event::CardMoved {
                    card,
                    player,
                    from: deck.clone(),
                    to: zone.id().clone(),
                })
                .expect("the arranged Event is accepted");
        }
        let may_hold = [
            "deck",
            "hand",
            "life_area",
            "trash",
            "damage_area",
            "trigger_area",
        ]
        .contains(&zone.id().as_str());
        assert_eq!(
            event_card_zone_failure(&ruleset, &state).is_none(),
            may_hold,
            "an Event card in `{}`",
            zone.id().as_str()
        );
        if may_hold {
            allowed += 1;
        } else {
            refused += 1;
        }
    }
    assert_eq!(allowed, 6, "each zone an Event card may be in is declared");
    assert!(refused >= 1, "some zone is refused");
}

#[test]
fn lasting_effect_failure_names_an_effect_that_outlives_its_duration() {
    let ruleset = leader();
    let creation = ruleset
        .create_game(&leader_decks(&ruleset), Seed(1))
        .expect("the decks create a game");
    let mut opening = keep_opening_hands(&ruleset, &creation.opening).0;
    let zone = |id: &str| tcg_engine::ruleset_definition::ZoneId::new(id);
    let player = PlayerId(0);
    let card = *opening
        .zone(player, &zone("deck"))
        .expect("the deck exists")
        .last()
        .expect("the deck holds a card");
    let effect = |controller: u32, duration: &str| LastingEffect {
        card,
        controller: PlayerId(controller),
        duration: tcg_engine::ruleset_definition::DurationId::new(duration),
        change: ActiveChange::Modify {
            field: FieldName::new("power"),
            amount: 1,
        },
        turn: tcg_engine::turn::TurnNumber::new(1).expect("a Turn Number"),
    };
    let with = |state: &GameState, effect: LastingEffect| {
        let mut state = state.clone();
        state
            .apply(&Event::LastingEffectBegan { effect })
            .expect("the arranged Event is accepted");
        lasting_effect_failure(&state).is_some()
    };

    assert_eq!(lasting_effect_failure(&opening), None);
    assert!(with(&opening, effect(0, "turn")), "a card out of play");
    opening
        .apply(&Event::CardMoved {
            card,
            player,
            from: zone("deck"),
            to: zone("character_area"),
        })
        .expect("the arranged Event is accepted");
    assert!(!with(&opening, effect(0, "turn")));
    assert!(
        with(&opening, effect(0, "battle")),
        "no attack on the Stack"
    );

    // Turn by Turn, begun in Turn 1: whether each effect is past its Duration.
    let mut state = opening;
    for (turn, cases) in [
        // (controller, Duration, whether it is past)
        (
            2,
            [
                (0, "turn", true),
                (0, "own_next_turn", false),
                (1, "opponents_next_turn", false),
            ],
        ),
        (
            3,
            [
                (0, "own_next_turn", true),
                (1, "opponents_next_turn", false),
                (0, "opponents_next_turn", true),
            ],
        ),
        (
            4,
            [
                (1, "opponents_next_turn", true),
                (1, "own_next_turn", true),
                (0, "turn", true),
            ],
        ),
    ] {
        state
            .apply(&Event::TurnBegan {
                player: PlayerId((turn - 1) % 2),
                turn: tcg_engine::turn::TurnNumber::new(turn).expect("a Turn Number"),
            })
            .expect("the arranged Event is accepted");
        for (controller, duration, past) in cases {
            assert_eq!(
                with(&state, effect(controller, duration)),
                past,
                "Turn {turn}: {duration} of seat {controller}"
            );
        }
    }
}

/// Every check of the Leader Games over one Game, for each caller that plays them: the coverage
/// counts `leader_use` reads, with the assertions it makes on the way, and every failure, each
/// naming its Seed.
pub(crate) fn leader_game_checks(
    ruleset: &DeclarativeRuleset,
    seed: u64,
    game: &SelfPlayGame,
) -> (LeaderUse, Vec<String>) {
    let (mut counts, mut failures) = leader_use(ruleset, game);
    counts.effects_lost = effects_lost(ruleset, game);
    failures.extend(
        given_don_failure(ruleset, &game.state)
            .into_iter()
            .chain(battle_failure(game.record.actions().last(), &game.state))
            .chain(new_card_failures(ruleset, game))
            .chain(state_walk_failures(ruleset, game))
            .map(|failure| format!("seed {seed}: {failure}")),
    );
    (counts, failures)
}

/// The Game of `seed` cut right after setup, `redraws` being the two Players' Answers in seat
/// order: the record, the creation and the two Event Traces, and no Action of Turn 1.
fn cut_after_setup(ruleset: &DeclarativeRuleset, seed: u64, redraws: [bool; 2]) -> SelfPlayGame {
    let decks = leader_decks(ruleset);
    let creation = ruleset
        .create_game(&decks, Seed(seed))
        .expect("the Game is created");
    let mut state = creation.opening.state.clone();
    let mut actions = Vec::new();
    let mut traces = Vec::new();
    for (player, redraw) in [PlayerId(0), PlayerId(1)].into_iter().zip(redraws) {
        let action = Action::Answer {
            player,
            answer: Answer::Redraw(redraw),
        };
        let transition = ruleset
            .transition(&state, &action)
            .expect("the Answer is legal");
        actions.push(action);
        traces.push(transition.trace);
        state = transition.state;
    }
    let meta = ruleset.definition().meta();
    let record = GameRecord::from_parts(
        meta.id().clone(),
        meta.version(),
        meta.content_hash(),
        ruleset.catalog().meta().clone(),
        decks,
        Seed(seed),
        actions,
    );
    SelfPlayGame {
        record,
        creation,
        traces,
        state,
        trigger_cap_rejections: TriggerCapRejections::NotMeasured,
    }
}

/// Guardrail #227: what setup alone does raises no coverage count. The transition that takes the
/// last Answer of the mulligan also begins Turn 1 and runs its Refresh, Draw and DON!! Phases, so
/// right after it the redraws and those three Phases are the only counts.
#[test]
fn setup_alone_raises_only_the_redraw_counts_and_the_phases_of_turn_1() {
    let ruleset = leader();
    for seed in 0..10 {
        for redraws in [[false, false], [false, true], [true, false], [true, true]] {
            let game = cut_after_setup(&ruleset, seed, redraws);
            let (used, failures) = leader_game_checks(&ruleset, seed, &game);
            assert!(failures.is_empty(), "{}", failures.join("\n"));
            let taken = redraws.into_iter().filter(|redraw| *redraw).count();
            let only = LeaderUse {
                redraws_taken: taken,
                redraws_declined: redraws.len() - taken,
                refresh_phases: 1,
                draw_phases: 1,
                don_phases: 1,
                ..LeaderUse::default()
            };
            assert_eq!(used, only, "seed {seed}, {redraws:?}");
        }
    }
}
