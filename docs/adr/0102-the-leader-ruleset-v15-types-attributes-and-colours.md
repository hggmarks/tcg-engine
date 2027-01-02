# The Leader Ruleset v15: types, attributes and colours

Amends ADR-0069 (each card of a main deck shares a colour with its Leader), ADR-0084 (the fields of a Stage card and what a main deck takes), ADR-0089 (the fields of an Event card and its out-of-scope "colours and types ([82])"), ADR-0091 (the version), ADR-0094 (the version), ADR-0098 (its out-of-scope "types ([82])") and ADR-0100 (the version, the coverage table, the longest Game, the Observation Subset figures, the Seed of its Game of its own, the test time and its out-of-scope "The types of cards ([82])"). Builds on ADR-0101 (the Enum, the Enum Set, the three operators, the Shared Value and the `where` of a scope), ADR-0087 (Lasting Effects), ADR-0016 (card params and expressions) and ADR-0080 (the Conformance Table and the Test-Time Budget). Ticket [82] (#201) of the Phase L roadmap #187. The Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v15 (`meta.version: 15`, the catalog's `ruleset_version: 15`).

**The vocabulary.** Three Enums. `colour`: red, green, blue, purple, black, yellow. `attribute`: slash, strike, ranged, special, wisdom, unknown, which stands for the printed "?". `card_trait`, the types: river_guild, forge_guild, tidefolk, wildkin, stoneborn, skyborne, emberfolk, grovekin, archivist, wayfarer. The colours and the attributes are those of the rules; the types are our own names. Every card but a DON!! card has the Enum Sets `colours` and `types`; a Leader and a Character have `attributes` too. A card with several values matches a question about any of them. `marshal_veyra` is red, `keeper_odran` blue and `oracle_brisel` red and blue.

**Deck colours, read as one in common.** The `main_deck` input `shares: { field: colours, with: leader }`. A card is legal when at least one of its colours is a colour of the Leader, so a red and blue card goes under a red Leader. The rules say a deck holds no card of a colour other than its Leader's; for a card of one colour the two readings are the same, and for a card of several this one follows how the rules count such a card as each of its colours. A DON!! card has no colour and the DON!! deck has no colour rule.

**A part of a type and a part of a name.** "A type including X" is written as a list of every declared type that holds the word X (`has_any`), so no operator reads the text of an Enum Value; a test holds the list against the Enum. "A card with X in its name" is `contains_text`, and a name in brackets is `eq`.

**Seven Characters** with our own names, each of cost 2, power 3000 and Counter Value 2000, one for each question:

| id | colour, type, attribute | text |
|---|---|---|
| `ferry_captain` | red, river_guild, strike | [Your Turn] your other Characters of type river_guild have +1000 power |
| `cinder_censor` | red, emberfolk, special | [On Play] a blue Character of an opponent has -2000 power during this turn |
| `kennel_warden` | red, wildkin, wisdom | [On Play] one of your Characters with "Hound" in its name has +2000 power during this turn |
| `mirror_duelist` | blue, wayfarer, slash | [On Play] a Character of an opponent with the attribute slash has -3000 power during this turn |
| `prism_binder` | blue, archivist, special | [On Play] one of your Characters of two or more colours has +2000 power during this turn |
| `margin_clerk` | blue, archivist, wisdom | [On Play] one of your [Ink Scholar] has +2000 power during this turn |
| `guild_steward` | blue, wayfarer, wisdom | [On Play] one of your Characters with a type including "guild" has +1000 power during this turn |

**The other cards.** Colours, types and attributes are printed in the catalog and no rule derives them. Every card of deck A's main deck is red or red and blue and every card of deck B's is blue or red and blue; a card of both sample decks is red and blue. The cards of neither sample deck are red, blue or both, so that the v12 decks of the Golden Game and of the scripted scenes stay legal. The test cards that the tests of this crate add to the catalog gained the three fields.

**The decks** stay at 50 and have different colours. Deck A (red) takes two each of `ferry_captain`, `cinder_censor` and `kennel_warden` in place of one copy each of `grave_beetle`, `pyre_keeper`, `dune_jackal`, `twin_boar`, `undertow` and `ember_volley`. Deck B (blue) takes two each of `mirror_duelist`, `prism_binder`, `margin_clerk` and `guild_steward` in place of the single `pebble_imp`, `quartz_golem` and `raider_wolf` and one copy each of `tinker_mole`, `grave_beetle`, `vanishing_act`, `hush_moth` and `frost_binder`.

**The net over v15.** `LeaderUse` gains seven counts, one for each of the seven Characters, each at least 1. Over the 1,000 pinned Seeds (the Uniform Random Policy, the decks as shipped; asserted whole):

| Count | Over Seeds 0..1000 |
|---|---|
| `character_plays` | 9,873 |
| `character_attacks_character` | 2,747 |
| `character_attacks_leader` | 8,345 |
| `leader_attacks_character` | 2,484 |
| `leader_attacks_leader` | 6,645 |
| `ties` | 3,687 |
| `failed_attacks` | 7,830 |
| `life_cards_moved` | 7,260 |
| `don_given_to_leader` | 28,258 |
| `don_given_to_character` | 37,885 |
| `given_don_decided_attacks` | 3,698 |
| `hosts_with_given_don_defeated` | 3,444 |
| `given_don_returned_at_refresh` | 47,007 |
| `blocks` | 215 |
| `blocks_followed_by_counters` | 70 |
| `counters_that_ended_the_block_step` | 533 |
| `counters` | 24,664 |
| `counter_decided_battles` | 3,339 |
| `on_play_fired` | 1,922 |
| `when_attacking_fired_by_leader` | 2,832 |
| `when_attacking_fired_by_character` | 595 |
| `ko_fired_after_a_battle` | 52 |
| `ko_fired_after_an_effect` | 9 |
| `characters_returned_to_the_hand` | 774 |
| `returned_characters_played_again` | 113 |
| `characters_trashed_without_a_ko` | 242 |
| `on_ko_not_woken` | 12 |
| `own_turn_attacks` | 151 |
| `rush_attacks_on_the_turn_of_play` | 175 |
| `phase_activates_by_leader` | 2,295 |
| `phase_activates_by_character` | 861 |
| `once_per_turn_reused_on_a_later_turn` | 1,486 |
| `fizzled_attacks` | 146 |
| `main_event_cards_used` | 921 |
| `counter_event_cards_used` | 1,317 |
| `battles_with_event_card_and_character_counters` | 972 |
| `event_card_kos` | 217 |
| `battles_ended_by_a_leaving_attacker` | 84 |
| `battles_ended_by_a_leaving_target` | 62 |
| `life_out_losses` | 1,000 |
| `deck_out_losses` | 0 |
| `refresh_phases` | 18,100 |
| `draw_phases` | 18,100 |
| `don_phases` | 18,100 |
| `characters_trashed_for_the_limit` | 167 |
| `stage_plays` | 2,586 |
| `stages_replaced` | 1,026 |
| `phase_activates_by_stage` | 1,480 |
| `stage_modifier_attacks` | 2,738 |
| `double_attack_hits_on_two_or_more_life_cards` | 195 |
| `double_attack_hits_on_exactly_one_life_card` | 59 |
| `life_cards_banished` | 200 |
| `banish_double_attack_hits` | 85 |
| `unblockable_attacks_with_an_active_blocker` | 6 |
| `counters_against_unblockable_attacks` | 138 |
| `rush_character_attacks_on_the_turn_of_play` | 6 |
| `battle_effects_begun` | 25,693 |
| `turn_effects_begun` | 2,140 |
| `opponents_next_turn_effects_begun` | 154 |
| `own_next_turn_effects_begun` | 118 |
| `power_raised` | 26,576 |
| `power_lowered` | 973 |
| `power_set_to_0` | 160 |
| `attack_prohibitions_begun` | 69 |
| `block_prohibitions_begun` | 124 |
| `become_active_prohibitions_begun` | 85 |
| `be_koed_prohibitions_begun` | 118 |
| `counters_for_another_card` | 13,167 |
| `kos_prevented` | 21 |
| `untaps_prevented` | 15 |
| `end_phases_ending_turn_effects_of_both_players` | 48 |
| `transitions_with_both_defeats` | 0 |
| `trigger_questions` | 7,060 |
| `trigger_questions_with_one_answer` | 6,159 |
| `triggers_declined` | 446 |
| `triggers_used_by_characters` | 273 |
| `triggers_used_by_event_cards` | 182 |
| `triggers_used_on_the_first_damage_of_two` | 10 |
| `characters_played_by_a_trigger` | 141 |
| `effects_that_waited_for_the_damage` | 144 |
| `redraws_taken` | 997 |
| `redraws_declined` | 1,003 |
| `turn_start_effects` | 579 |
| `main_start_effects` | 143 |
| `own_turn_end_effects` | 129 |
| `opponents_turn_end_effects` | 213 |
| `battle_end_effects` | 1,322 |
| `event_card_used_effects` | 137 |
| `on_block_effects` | 64 |
| `on_opponents_attack_effects` | 426 |
| `battles_ended_in_the_attack_step` | 24 |
| `battles_ended_in_the_block_step` | 15 |
| `opponents_turn_decided_attacks` | 27 |
| `once_per_turn_used_in_the_opponents_turn` | 1,033 |
| `effects_lost` | 10 |
| `don_minus_uses` | 448 |
| `don_cards_returned_from_the_cost_area` | 464 |
| `don_cards_returned_from_a_host` | 201 |
| `don_minus_two_paid` | 217 |
| `don_condition_triggered_effects` | 201 |
| `don_condition_activations` | 208 |
| `don_condition_powered_battles` | 160 |
| `don_cards_placed_rested` | 54 |
| `rested_don_cards_given` | 208 |
| `river_guild_powered_attacks` | 132 |
| `blue_characters_lowered` | 182 |
| `hounds_raised` | 17 |
| `slash_characters_lowered` | 69 |
| `multicolour_characters_raised` | 76 |
| `named_characters_raised` | 25 |
| `guild_characters_raised` | 74 |

No Game is drawn; the longest has 401 Actions (the Step Cap is 1,000 and `longest * 2 < MAX_STEPS`). The test with a main deck of 25 still ends 60 of 100 Games by `deck_out`. The Game of its own that ends a Turn with turn effects of both Players is now Seed 24. Over the Observation Subset (Seeds `0..100`) the 1,800 Life cards dealt unseen stay, `life_cards_asked_about_unseen` is 713, `life_cards_moved_to_a_hand_unseen` 672, `life_cards_moved_into_sight` 713, `triggers_revealed` 41, `life_cards_banished_into_sight` 36, `lasting_effects_seen_beginning` 5,664 and `lasting_effects_seen_ending` 5,376, and each of the seven cards is revealed to the opponent at least once.

The Leader Self-Play Pin and the Golden Record are re-taken: the version changed, and the catalog has new fields. The Golden Snapshot, the observed snapshots and the Golden Observed Steps are byte-identical: the Golden Game plays the v12 decks, and no Wire Format or observation holds an Enum Set.

**The test time.** The Test-Time Budget of ADR-0080 (185 s of the normalised time) is unchanged. On the development machine (12 threads), `selfplay-time-budget.sh` over the v15 `selfplay` binary measured 112.1 s of wall time at a reference of 19.6 s, **61.2 s normalised** (v14 had measured 58.5 s). The CI job `selfplay-time-budget` judges the pull request: on the CI runner it measured **152.3 s normalised** of the same 185 s (`main`: 144.2 s).

**Conflicts, amended in place.** ADR-0069, ADR-0084, ADR-0089, ADR-0091, ADR-0094, ADR-0098 and ADR-0100 carry an `Amended by ADR-0102:` line under their titles and a marker where each statement stands. `rulesets/leader-ruleset/` (the `.yaml`, the catalog, the decks, `leader-ruleset.md` and `conformance.md`), `rulesets/formats.md`, `rulesets/authoring-guide.md` and `CONTEXT.md` state v15.

**Amended phrases.** none

**Out of scope, by design.** A condition about another card in play that asks no question, one inside a continuous Modifier included, and a `where` on `count` cannot be written yet. One that asks the controller can: a triggered `do` that starts with a `choose_card` on `leader_area` with `where: has_any` reads "if your Leader has the type X", asks for the one candidate and skips the rest of the `do` when the Leader does not have the type (ADR-0034); no shipped card does. Also left: "up to" and refusing an optional cost, discarding and a search of a deck or a Hand ([83]); a changed `cost` of a card ([85]); a name, a type or an attribute a card gets from its text; an effect that changes the deck rules; showing types on the check page; any change to a frozen ruleset.

**Status**: accepted
