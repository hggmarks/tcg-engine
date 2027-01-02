# The Leader Ruleset v14: DON!! conditions and DON!! -X

Amended by ADR-0102: the Leader Ruleset is v15, with types, attributes and colours, and its figures are re-measured (marked where the clauses stand).

Amends ADR-0073 (a given DON!! card also returns to the DON!! deck), ADR-0076 (a [Once Per Turn] DON!! -X ability is refused a second time by an action's `where`), ADR-0090 (a declared action lets a Player run a Named Card Effect), ADR-0091 (the version), ADR-0094 (the version) and ADR-0098 (the version, the coverage table, the longest Game, the Observation Subset figures, the Seed of its Game of its own, the test time and its out-of-scope clause naming [81]). Builds on ADR-0099 (the Drawn State), ADR-0090 and ADR-0091 (the Named Card Effect and `use_effect`), ADR-0038 (the cost of an activated effect takes no Choice), ADR-0081 (the two Host states) and ADR-0080 (the Conformance Table and the Test-Time Budget). Ticket [81] (#200) of the Phase L roadmap #187. The Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v14 (`meta.version: 14`, the catalog's `ruleset_version: 14`). *(Amended by ADR-0102: it is v15.)*

**[DON!! xX]**, a **DON!! Condition**, needs no new construct: it is a condition on the card's `given_don_count`, in the `while` of a continuous effect, the `if` of a triggered effect and the `if` of an activated one. A triggered effect reads it as it resolves, when it would activate. It holds in either Player's Turn, for as long as the cards stay given, though the power they add counts on the owner's Turn alone.

**DON!! -X**, **DON!! Minus**, is the int field `don_minus` of a Leader and a Character (0 for none), the Named Card Effect `don_minus` (`named_effects: [trigger, don_minus]`) and the action `use_don_minus: { card }` of the Main Phase:

- its `where` asks for a card with `don_minus` of at least 1 and `ability_used` false, and for X cards over the Player's cost area and given DON!! cards, so every refused use is a typed error with the GameState unchanged;
- its effects name the returned cards one by one by Card Choices, then `use_effect` the card's `don_minus`, whose first step, where the card prints [Once Per Turn], sets `ability_used`. So the whole cost is paid before the effect.
- A Choice is among the DON!! cards of the cost area, active or rested, and the hosts with given DON!! cards. A card of the cost area is set active and moved to the DON!! deck. For a host, one of its owner's given cards moves, set active by the `draw` (ADR-0099), and the host's `given_don_count` and `given_don_power` go down by 1 and 1,000. Given cards are alike, so a count per host is still enough (ADR-0073).

The cost is not the `cost` of an `activated` effect: that takes no Choice (ADR-0038), and the Player chooses which cards return. It has the shape of [Trigger] (a field, a named effect and `use_effect`), so the return steps are written once, in the ruleset, and not on each card. There are two return blocks, as no card prints more than DON!! -2 (`a_card_has_don_minus_exactly_when_it_has_the_named_effect` holds the field, the effect and that bound together). A DON!! -X of a triggered effect or of an Event card is not built: no card has one, and refusing an optional cost is [83].

**[Once Per Turn].** The `where` of `use_don_minus` refuses a card whose `ability_used` is true, whatever its DON!! -X says. A DON!! -X that is not [Once Per Turn] never sets the state, so it may be used again in the Turn. The state is one for each card, so a card may not print two [Once Per Turn] abilities, nor a [Once Per Turn] ability beside a DON!! -X that is not one: each would spend the other's use. No card does, and `a_card_prints_at_most_one_once_per_turn_ability_and_its_don_minus_is_it` holds it over the catalog.

**An [On K.O.] effect with a [DON!! xX] would read 0**, as a Character's given cards return before it moves to the trash. No card of the catalog has one; how such a card reads it is left open.

**Six Characters** with our own names, two copies of each over the two decks:

| id | cost, power | text |
|---|---|---|
| `tidal_ram` | 3, 3000 | [DON!! x2] +2000 power |
| `gust_sparrow` | 2, 3000 | [DON!! x1] [When Attacking], draw a card |
| `anvil_smith` | 2, 2000 | [DON!! x1] [Activate: Main] [Once Per Turn], a card from the DON!! deck to the cost area, rested |
| `storm_caller` | 4, 5000 | DON!! -1 [Once Per Turn], a Character of an opponent has -2000 power during this turn |
| `vault_warden` | 4, 4000 | DON!! -2 [Once Per Turn], draw 2 cards |
| `quartermaster` | 3, 3000 | [On Play] give 1 rested DON!! card to your Leader or one of your Characters |

**The decks** stay at 50. Deck A takes two each of `tidal_ram`, `storm_caller` and `quartermaster` in place of the single `raider_wolf` and one each of `quartz_golem`, `spark_hound`, `harbor_crane`, `shield_hymn` and `gale_piper`. Deck B takes two each of `gust_sparrow`, `anvil_smith` and `vault_warden` in place of the single `ash_viper` and one each of `pebble_imp`, `quartz_golem`, `spark_hound`, `harbor_crane` and `pyre_keeper`. The scripted scenes and the Golden Game of the earlier rules still play the v12 decks kept as fixtures (ADR-0098); the net plays the shipped decks, and `leader_don_effects` a test deck with the six cards.

**The net over v14.** The check `don_cards_are_conserved` holds in every state that each Player's 10 DON!! cards are in the DON!! deck, the cost area and the given DON!! cards alone, and that a card in the DON!! deck is active. A failure also names a DON!! -X whose effect begins after another number of returned cards than the card's `don_minus`, and the recomputed power of a comparison adds the 2000 of `tidal_ram`. `LeaderUse` gains nine counts, each at least 1. *(Amended by ADR-0102: over v15 every count is re-measured and seven are added; the table is ADR-0102's.)* Over the 1,000 pinned Seeds (the Uniform Random Policy, the decks as shipped; asserted whole):

| Count | Over Seeds 0..1000 |
|---|---|
| `character_plays` | 9,668 |
| `character_attacks_character` | 2,464 |
| `character_attacks_leader` | 7,645 |
| `leader_attacks_character` | 2,404 |
| `leader_attacks_leader` | 6,622 |
| `ties` | 3,378 |
| `failed_attacks` | 7,107 |
| `life_cards_moved` | 7,342 |
| `don_given_to_leader` | 28,569 |
| `don_given_to_character` | 35,443 |
| `given_don_decided_attacks` | 3,422 |
| `hosts_with_given_don_defeated` | 3,106 |
| `given_don_returned_at_refresh` | 45,357 |
| `blocks` | 232 |
| `blocks_followed_by_counters` | 84 |
| `counters_that_ended_the_block_step` | 613 |
| `counters` | 23,553 |
| `counter_decided_battles` | 3,192 |
| `on_play_fired` | 1,678 |
| `when_attacking_fired_by_leader` | 2,305 |
| `when_attacking_fired_by_character` | 780 |
| `ko_fired_after_a_battle` | 78 |
| `ko_fired_after_an_effect` | 10 |
| `characters_returned_to_the_hand` | 1,074 |
| `returned_characters_played_again` | 143 |
| `characters_trashed_without_a_ko` | 162 |
| `on_ko_not_woken` | 26 |
| `own_turn_attacks` | 128 |
| `rush_attacks_on_the_turn_of_play` | 173 |
| `phase_activates_by_leader` | 2,296 |
| `phase_activates_by_character` | 915 |
| `once_per_turn_reused_on_a_later_turn` | 1,473 |
| `fizzled_attacks` | 187 |
| `main_event_cards_used` | 1,207 |
| `counter_event_cards_used` | 1,736 |
| `battles_with_event_card_and_character_counters` | 1,178 |
| `event_card_kos` | 382 |
| `battles_ended_by_a_leaving_attacker` | 126 |
| `battles_ended_by_a_leaving_target` | 61 |
| `life_out_losses` | 1,000 |
| `deck_out_losses` | 0 |
| `refresh_phases` | 18,076 |
| `draw_phases` | 18,076 |
| `don_phases` | 18,076 |
| `characters_trashed_for_the_limit` | 88 |
| `stage_plays` | 2,529 |
| `stages_replaced` | 1,031 |
| `phase_activates_by_stage` | 1,474 |
| `stage_modifier_attacks` | 2,385 |
| `double_attack_hits_on_two_or_more_life_cards` | 290 |
| `double_attack_hits_on_exactly_one_life_card` | 86 |
| `life_cards_banished` | 228 |
| `banish_double_attack_hits` | 99 |
| `unblockable_attacks_with_an_active_blocker` | 11 |
| `counters_against_unblockable_attacks` | 148 |
| `rush_character_attacks_on_the_turn_of_play` | 18 |
| `battle_effects_begun` | 24,555 |
| `turn_effects_begun` | 1,783 |
| `opponents_next_turn_effects_begun` | 290 |
| `own_next_turn_effects_begun` | 122 |
| `power_raised` | 25,259 |
| `power_lowered` | 699 |
| `power_set_to_0` | 155 |
| `attack_prohibitions_begun` | 82 |
| `block_prohibitions_begun` | 225 |
| `become_active_prohibitions_begun` | 208 |
| `be_koed_prohibitions_begun` | 122 |
| `counters_for_another_card` | 12,159 |
| `kos_prevented` | 19 |
| `untaps_prevented` | 50 |
| `end_phases_ending_turn_effects_of_both_players` | 30 |
| `transitions_with_both_defeats` | 0 |
| `trigger_questions` | 7,114 |
| `trigger_questions_with_one_answer` | 6,127 |
| `triggers_declined` | 507 |
| `triggers_used_by_characters` | 295 |
| `triggers_used_by_event_cards` | 185 |
| `triggers_used_on_the_first_damage_of_two` | 18 |
| `characters_played_by_a_trigger` | 137 |
| `effects_that_waited_for_the_damage` | 145 |
| `redraws_taken` | 997 |
| `redraws_declined` | 1,003 |
| `turn_start_effects` | 614 |
| `main_start_effects` | 109 |
| `own_turn_end_effects` | 119 |
| `opponents_turn_end_effects` | 243 |
| `battle_end_effects` | 991 |
| `event_card_used_effects` | 90 |
| `on_block_effects` | 60 |
| `on_opponents_attack_effects` | 429 |
| `battles_ended_in_the_attack_step` | 18 |
| `battles_ended_in_the_block_step` | 14 |
| `opponents_turn_decided_attacks` | 24 |
| `once_per_turn_used_in_the_opponents_turn` | 865 |
| `effects_lost` | 19 |
| `don_minus_uses` | 448 |
| `don_cards_returned_from_the_cost_area` | 446 |
| `don_cards_returned_from_a_host` | 225 |
| `don_minus_two_paid` | 223 |
| `don_condition_triggered_effects` | 188 |
| `don_condition_activations` | 205 |
| `don_condition_powered_battles` | 169 |
| `don_cards_placed_rested` | 58 |
| `rested_don_cards_given` | 200 |

No Game is drawn; the longest has 429 Actions (the Step Cap is 1,000 and `longest * 2 < MAX_STEPS`). The test with a main deck of 25 ends 60 of 100 Games by `deck_out`. The Game of its own that ends a Turn with turn effects of both Players is now Seed 139. *(Amended by ADR-0102: over v15 the longest Game has 401 Actions and the Seed is 24.)* Over the Observation Subset (Seeds `0..100`) the 1,800 Life cards dealt unseen stay, `life_cards_asked_about_unseen` is 715, `life_cards_moved_to_a_hand_unseen` 672, `life_cards_moved_into_sight` 715, `triggers_revealed` 43, `life_cards_banished_into_sight` 58, `lasting_effects_seen_beginning` 5,224 and `lasting_effects_seen_ending` 4,944. *(Amended by ADR-0102: the Observation Subset figures are re-measured over v15, there.)*

The Leader Self-Play Pin, the Golden Record and the Golden Observed Steps are re-taken: the version changed, and the catalog has a new field. The Golden Snapshot and the two observed snapshots are byte-identical: the Golden Game plays the v12 decks and uses none of the new rules.

**The test time.** The Test-Time Budget of ADR-0080 (185 s of the normalised time) is unchanged. On the development machine (12 threads), `selfplay-time-budget.sh` over the v14 `selfplay` binary measured 79.9 s of wall time at a reference of 14.6 s, **58.5 s normalised** (v13 had measured 57.1 s). The CI job `selfplay-time-budget` judges the pull request. *(Amended by ADR-0102: the time is measured again over v15, there.)*

**Conflicts, amended in place.** ADR-0023 (by ADR-0099), ADR-0073, ADR-0076, ADR-0090, ADR-0091, ADR-0094 and ADR-0098 carry an `Amended by` line under their titles and a marker where each statement stands. `rulesets/leader-ruleset/` (the `.yaml`, the catalog, the decks, `leader-ruleset.md` and `conformance.md`), `rulesets/formats.md` and `CONTEXT.md` state v14.

**Amended phrases.** none

**Out of scope, by design.** The types of cards ([82]) *(Amended by ADR-0102: done in v15)*; "up to X" and refusing an optional cost ([83]); the order of simultaneous effects ([84]); a changed `cost` of a card ([85]); a cost that is replaced or lost ([87]); a DON!! -X of a triggered effect or of an Event card; a Choice in the `do` of an activated effect; any change to a frozen ruleset; the check page.

**Status**: accepted
