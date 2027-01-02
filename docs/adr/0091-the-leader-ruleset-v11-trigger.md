# The Leader Ruleset v11: [Trigger]

Amended by ADR-0102: the Leader Ruleset is v15 (marked where the clause stands).

Amended by ADR-0100: the Leader Ruleset is v14 (marked where the clause stands).

Amended by ADR-0098: the Leader Ruleset is v13: a woken effect resolves at the end of its battle (marked where the clauses stand).

Amended by ADR-0094: the version, the net's figures and the mulligan and conceding, out of scope there, are v12's (marked where the clauses stand).

Amends ADR-0069 (what a hit does with the Life card, what the other Player sees of it, that only the Start phase and an attack draw, and its out-of-scope "a revealed Life card's effect"), ADR-0071 (the one draw of a damage), ADR-0074 (that an attack on a Leader ends with the defender's Pass), ADR-0075 (its out-of-scope "a revealed Life card's effect"), ADR-0081 (that the attack comparison alone reads `given_don_power`), ADR-0082 (the Life cards a document of the Human Seat may hold), ADR-0084 (its out-of-scope clause naming [77]), ADR-0085 (the draw of a damage, the check of the Local Game test and its out-of-scope clause naming [77]), ADR-0087 (the Golden Game's Seed) and ADR-0089 (the version, where an Event card may be, the coverage table, the longest Game, the deck-out figure, the Observation Subset, the Golden Game's Seed and its out-of-scope clause naming [77]). Builds on ADR-0090 (a Choice in the effects of an action, and Use Effect), ADR-0034 (a Card Choice), ADR-0070 (the Life cards) and ADR-0080 (the Conformance Table and the Test-Time Budget). Ticket [77] (#196) of the Phase L roadmap #187. The Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v11 (`meta.version: 11`, the catalog's `ruleset_version: 11`). *(Amended by ADR-0094: the current version is v12.)* *(Amended by ADR-0098: it is v13)* *(Amended by ADR-0100: it is v14)* *(Amended by ADR-0102: it is v15)* It gains the zones `damage_area` (`owner`, ordered) and `trigger_area` (`public`, ordered), the field `trigger: bool` of `character`, `stage` and `event_card`, and `named_effects: [trigger]`.

**Every damage asks.** A damage moves the Life card to the Damage Area, and then a Card Choice asks its owner to pick their Leader, which takes the card to the hand, or the card itself, which uses its [Trigger] and is a candidate only when its `trigger` is true. The question is asked on every damage, with one answer for a card without [Trigger], so that the other Player sees the same of a declined [Trigger] and of no [Trigger]. It is one Card Choice and no Option Choice: an option cannot have a condition.

**A used [Trigger]** moves the card to the Trigger Area, which reveals it, runs its Named Card Effect `trigger` in place, and then moves what is still in the Trigger Area to the trash, so an effect that moved the card itself is respected. A card's [Trigger] may run its own [Main] or [Counter] effect where its text says so; the named effect repeats those steps.

**More than one damage.** The first card is settled, its [Trigger] included, before the second one moves. The second damage of [Double Attack] is dealt while a Life card is left, also when the first [Trigger] took the attacker out of play. With [Banish] the card goes to the trash and nothing is asked. A damage to a Leader with no Life card asks nothing and loses. An effect woken during the damage waits until the whole attack has finished. *(Amended by ADR-0098: in v13 until `battle_end`, before the `battle` effects end)*

**A power threshold** counts the given DON!! cards of a Character on its owner's Turn. A [Trigger] runs on the attacker's Turn, so `reef_lancer` reads `power` plus `given_don_power`; `ash_viper` and `ember_volley` resolve only on their controller's Turn and read `power`.

**The cards.** Two Characters with [Trigger] are new, with our own names: `tide_herald` (cost 3, [On Play] draw 1; [Trigger] play this card) and `reef_lancer` (cost 4; [Trigger] K.O. an opponent's Character of 4000 power or less). The Event cards `scouts_ledger` and `shield_hymn` get [Trigger], each with its own text repeated. Deck A takes two each of `tide_herald` and `reef_lancer` in place of one each of `ash_viper`, `frost_weaver`, `chain_warden` and `stone_ward`; deck B in place of one each of `rune_scribe`, `ash_viper`, `banner_squire` and `cairn_wisp`. Each deck keeps two of each Stage.

**The net over v11.** `LeaderUse` gains `trigger_questions`, `trigger_questions_with_one_answer`, `triggers_declined`, `triggers_used_by_characters`, `triggers_used_by_event_cards`, `triggers_used_on_the_first_damage_of_two`, `characters_played_by_a_trigger` and `effects_that_waited_for_the_damage`, each at least 1. *(Amended by ADR-0098: since v13 the last counts what follows `battle_end`, the effects of the Moment itself left out)* The check on where an Event card may be now allows the Damage Area and the Trigger Area too. Over the 1,000 pinned Seeds (`LeaderUse`, the Uniform Random Policy, the decks as shipped; asserted whole): *(Amended by ADR-0094: the counts, the longest Game, the deck-out figure and the Observation Subset figures here are those of v11; ADR-0094 has those of v12.)*

| Count | Over Seeds 0..1000 |
|---|---|
| `character_plays` | 10,009 |
| `character_attacks_character` | 2,716 |
| `character_attacks_leader` | 7,642 |
| `leader_attacks_character` | 2,354 |
| `leader_attacks_leader` | 6,393 |
| `ties` | 3,296 |
| `failed_attacks` | 6,992 |
| `life_cards_moved` | 7,354 |
| `don_given_to_leader` | 26,441 |
| `don_given_to_character` | 34,654 |
| `given_don_decided_attacks` | 2,978 |
| `hosts_with_given_don_defeated` | 3,099 |
| `given_don_returned_at_refresh` | 43,629 |
| `blocks` | 362 |
| `blocks_followed_by_counters` | 109 |
| `counters_that_ended_the_block_step` | 799 |
| `counters` | 20,535 |
| `counter_decided_battles` | 2,778 |
| `on_play_fired` | 1,713 |
| `when_attacking_fired_by_leader` | 2,043 |
| `when_attacking_fired_by_character` | 663 |
| `ko_fired_after_a_battle` | 81 |
| `ko_fired_after_an_effect` | 18 |
| `characters_returned_to_the_hand` | 999 |
| `returned_characters_played_again` | 175 |
| `characters_trashed_without_a_ko` | 289 |
| `on_ko_not_woken` | 31 |
| `own_turn_attacks` | 323 |
| `rush_attacks_on_the_turn_of_play` | 296 |
| `phase_activates_by_leader` | 2,182 |
| `phase_activates_by_character` | 705 |
| `once_per_turn_reused_on_a_later_turn` | 1,340 |
| `fizzled_attacks` | 158 |
| `main_event_cards_used` | 1,078 |
| `counter_event_cards_used` | 1,994 |
| `battles_with_event_card_and_character_counters` | 1,244 |
| `event_card_kos` | 320 |
| `battles_ended_by_a_leaving_attacker` | 115 |
| `battles_ended_by_a_leaving_target` | 43 |
| `life_out_losses` | 1,000 |
| `deck_out_losses` | 0 |
| `refresh_phases` | 17,612 |
| `draw_phases` | 17,612 |
| `don_phases` | 17,612 |
| `characters_trashed_for_the_limit` | 137 |
| `stage_plays` | 2,405 |
| `stages_replaced` | 919 |
| `phase_activates_by_stage` | 1,295 |
| `stage_modifier_attacks` | 2,579 |
| `double_attack_hits_on_two_or_more_life_cards` | 292 |
| `double_attack_hits_on_exactly_one_life_card` | 118 |
| `life_cards_banished` | 249 |
| `banish_double_attack_hits` | 65 |
| `unblockable_attacks_with_an_active_blocker` | 12 |
| `counters_against_unblockable_attacks` | 280 |
| `rush_character_attacks_on_the_turn_of_play` | 30 |
| `battle_effects_begun` | 21,944 |
| `turn_effects_begun` | 467 |
| `opponents_next_turn_effects_begun` | 286 |
| `own_next_turn_effects_begun` | 114 |
| `power_raised` | 21,944 |
| `power_lowered` | 133 |
| `power_set_to_0` | 135 |
| `attack_prohibitions_begun` | 95 |
| `block_prohibitions_begun` | 199 |
| `become_active_prohibitions_begun` | 191 |
| `be_koed_prohibitions_begun` | 114 |
| `counters_for_another_card` | 10,777 |
| `kos_prevented` | 19 |
| `untaps_prevented` | 46 |
| `end_phases_ending_turn_effects_of_both_players` | 1 |
| `transitions_with_both_defeats` | 0 |
| `trigger_questions` | 7,105 |
| `trigger_questions_with_one_answer` | 6,146 |
| `triggers_declined` | 502 |
| `triggers_used_by_characters` | 244 |
| `triggers_used_by_event_cards` | 213 |
| `triggers_used_on_the_first_damage_of_two` | 14 |
| `characters_played_by_a_trigger` | 128 |
| `effects_that_waited_for_the_damage` | 132 |

No Game is drawn; the longest has 373 Actions (the Step Cap is 1,000 and `longest * 2 < MAX_STEPS`). The test with a main deck of 25 ends 56 of 100 Games by `deck_out`. Over the Observation Subset (Seeds `0..100`) the 1,800 Life cards dealt unseen stay, `life_cards_asked_about_unseen` is 727, `life_cards_moved_to_a_hand_unseen` 682, `life_cards_moved_into_sight` 727, `triggers_revealed` 45, `life_cards_banished_into_sight` 36, `lasting_effects_seen_beginning` 4,600 and `lasting_effects_seen_ending` 4,318.

The Leader Self-Play Pin, the Golden Game, the Golden Snapshot, the two observed snapshots, the Golden Record and the Golden Observed Steps are re-taken, because the decks, the zones and the version changed. The Golden Game keeps the shape of its script, found again at Seed 729 (it was Seed 2611), with one more Answer per damage. The test of the Local Game in `tcg-wasm` plays the same Seeds.

**The test time.** The Test-Time Budget of ADR-0080 (185 s of the normalised time) is unchanged. On the development machine (12 threads), `selfplay-time-budget.sh` over the v11 `selfplay` binary measured 83.3 s of wall time at a reference of 16.5 s, **53.9 s normalised** (v10 had measured 52.5 s). The CI job `selfplay-time-budget` judges the pull request.

**Conflicts, amended in place.** ADR-0069, ADR-0071, ADR-0074, ADR-0075, ADR-0081, ADR-0082, ADR-0084, ADR-0085, ADR-0087 and ADR-0089 carry an `Amended by ADR-0091:` line under their titles and a marker where each statement stands. `rulesets/leader-ruleset/` (the `.yaml`, the catalog, the decks, `leader-ruleset.md` and `conformance.md`), `rulesets/formats.md` and `CONTEXT.md` state v11.

**Amended phrases.**
- ADR-0075: "a revealed Life card's effect"
- ADR-0081: "what the comparison adds"
- ADR-0089: "[Trigger] on an Event card ([77])"
- ADR-0089: "an Event card is only ever in the deck, the hand, the Life area or the trash"

**Out of scope, by design.** The mulligan and conceding ([78]); effects that react to using an Event card or to a [Trigger] ([80]) *(Amended by ADR-0098: the Event card is done in v13; no effect reacts to a [Trigger])*; "up to" and looking at or revealing cards ([83]); ordering simultaneous effects ([84]); replacement effects ([87]); any change to a frozen ruleset. *(Amended by ADR-0094: the mulligan and conceding are done in v12.)*

**Status**: accepted
