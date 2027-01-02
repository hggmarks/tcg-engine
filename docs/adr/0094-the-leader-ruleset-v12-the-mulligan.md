# The Leader Ruleset v12: the mulligan

Amended by ADR-0102: the Leader Ruleset is v15 (marked where the clause stands).

Amended by ADR-0100: the Leader Ruleset is v14 (marked where the clause stands).

Amended by ADR-0098: the Leader Ruleset is v13; its figures are re-measured (marked where the clauses stand).

Amends ADR-0069 (its out-of-scope clause naming the mulligan, the order of setup, and that a card is drawn from a deck in a Turn only), ADR-0083 (that nothing puts a card back into a Deck, which holds after setup only), ADR-0087 (that the End Phases that end `turn` effects of both Players are at least 1 over the pinned Seeds) and ADR-0091 (the version, the coverage table, the longest Game, the deck-out figure, the Observation Subset figures and its out-of-scope clause naming [78]). Builds on ADR-0092 (the redraw), ADR-0093 (conceding), ADR-0070 (the Life cards) and ADR-0080 (the Conformance Table and the Test-Time Budget). Ticket [78] (#197) of the Phase L roadmap #187. The Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v12 (`meta.version: 12`, the catalog's `ruleset_version: 12`). *(Amended by ADR-0098: it is v13 now)* *(Amended by ADR-0100: it is v14)* *(Amended by ADR-0102: it is v15)* Its setup has `redraw: { player: each, from: deck, to: hand }` between the opening draw and the Life cards: each Player, Player 0 first, may once take a mulligan, returning the five cards to the Deck, which is shuffled, and drawing five. Player 1 decides after Player 0's choice is public, and before any Life card is dealt. Player 0 always starts. The cards and the decks do not change. A Player may concede at any moment (ADR-0093). The Conformance Table's 1-2-3, 1-2-4 and 5-2-1-6 are `done`.

**Keeping changes nothing.** A Player who keeps draws nothing from the Random State, so a Game in which both keep has the hands, the Life cards and the Card Instance Ids of v11. The tests of the Leader Ruleset answer "keep" for both Players through one shared helper and keep their Seeds and expected values. The Uniform Random Policy draws once for each of the two Answers, so every Game it plays differs from v11's.

**The net over v12.** `LeaderUse` gains `redraws_taken` and `redraws_declined`, each at least 1, together two for each Game. What setup does raises no other count: the last Answer to the mulligan runs Turn 1's Refresh, Draw and DON!! Phases, so those three are counted right after setup and `ko_fired_after_an_effect`, which reads a move from the DON!! deck after an Answer, leaves out the Answers to the mulligan (guardrail #227). Over the 1,000 pinned Seeds (`LeaderUse`, the Uniform Random Policy, the decks as shipped; asserted whole): *(Amended by ADR-0098: the counts, the longest Game, the deck-out figure and the Observation Subset figures here are those of v12; ADR-0098 has those of v13)*

| Count | Over Seeds 0..1000 |
|---|---|
| `character_plays` | 9,878 |
| `character_attacks_character` | 2,613 |
| `character_attacks_leader` | 7,476 |
| `leader_attacks_character` | 2,273 |
| `leader_attacks_leader` | 6,176 |
| `ties` | 3,213 |
| `failed_attacks` | 6,702 |
| `life_cards_moved` | 7,190 |
| `don_given_to_leader` | 25,714 |
| `don_given_to_character` | 33,770 |
| `given_don_decided_attacks` | 2,965 |
| `hosts_with_given_don_defeated` | 2,993 |
| `given_don_returned_at_refresh` | 42,357 |
| `blocks` | 348 |
| `blocks_followed_by_counters` | 103 |
| `counters_that_ended_the_block_step` | 729 |
| `counters` | 19,973 |
| `counter_decided_battles` | 2,689 |
| `on_play_fired` | 1,616 |
| `when_attacking_fired_by_leader` | 1,919 |
| `when_attacking_fired_by_character` | 646 |
| `ko_fired_after_a_battle` | 74 |
| `ko_fired_after_an_effect` | 23 |
| `characters_returned_to_the_hand` | 988 |
| `returned_characters_played_again` | 175 |
| `characters_trashed_without_a_ko` | 248 |
| `on_ko_not_woken` | 21 |
| `own_turn_attacks` | 258 |
| `rush_attacks_on_the_turn_of_play` | 305 |
| `phase_activates_by_leader` | 2,073 |
| `phase_activates_by_character` | 749 |
| `once_per_turn_reused_on_a_later_turn` | 1,256 |
| `fizzled_attacks` | 154 |
| `main_event_cards_used` | 1,045 |
| `counter_event_cards_used` | 1,936 |
| `battles_with_event_card_and_character_counters` | 1,252 |
| `event_card_kos` | 319 |
| `battles_ended_by_a_leaving_attacker` | 104 |
| `battles_ended_by_a_leaving_target` | 50 |
| `life_out_losses` | 1,000 |
| `deck_out_losses` | 0 |
| `refresh_phases` | 17,314 |
| `draw_phases` | 17,314 |
| `don_phases` | 17,314 |
| `characters_trashed_for_the_limit` | 126 |
| `stage_plays` | 2,408 |
| `stages_replaced` | 908 |
| `phase_activates_by_stage` | 1,310 |
| `stage_modifier_attacks` | 2,443 |
| `double_attack_hits_on_two_or_more_life_cards` | 286 |
| `double_attack_hits_on_exactly_one_life_card` | 106 |
| `life_cards_banished` | 286 |
| `banish_double_attack_hits` | 85 |
| `unblockable_attacks_with_an_active_blocker` | 31 |
| `counters_against_unblockable_attacks` | 278 |
| `rush_character_attacks_on_the_turn_of_play` | 49 |
| `battle_effects_begun` | 21,325 |
| `turn_effects_begun` | 466 |
| `opponents_next_turn_effects_begun` | 227 |
| `own_next_turn_effects_begun` | 100 |
| `power_raised` | 21,325 |
| `power_lowered` | 110 |
| `power_set_to_0` | 140 |
| `attack_prohibitions_begun` | 66 |
| `block_prohibitions_begun` | 216 |
| `become_active_prohibitions_begun` | 161 |
| `be_koed_prohibitions_begun` | 100 |
| `counters_for_another_card` | 10,513 |
| `kos_prevented` | 10 |
| `untaps_prevented` | 33 |
| `end_phases_ending_turn_effects_of_both_players` | 0 |
| `transitions_with_both_defeats` | 0 |
| `redraws_taken` | 997 |
| `redraws_declined` | 1,003 |
| `trigger_questions` | 6,904 |
| `trigger_questions_with_one_answer` | 5,922 |
| `triggers_declined` | 487 |
| `triggers_used_by_characters` | 270 |
| `triggers_used_by_event_cards` | 225 |
| `triggers_used_on_the_first_damage_of_two` | 16 |
| `characters_played_by_a_trigger` | 143 |
| `effects_that_waited_for_the_damage` | 150 |

No Game is drawn; the longest has 350 Actions (the Step Cap is 1,000 and `longest * 2 < MAX_STEPS`). The test with a main deck of 25 ends 60 of 100 Games by `deck_out`. Over the Observation Subset (Seeds `0..100`) the 1,800 Life cards dealt unseen stay, `life_cards_asked_about_unseen` is 683, `life_cards_moved_to_a_hand_unseen` 626, `life_cards_moved_into_sight` 683, `triggers_revealed` 57, `life_cards_banished_into_sight` 76, `lasting_effects_seen_beginning` 4,502 and `lasting_effects_seen_ending` 4,264.

**The rare count.** No pinned Seed ends a Turn with `turn` effects of both Players any more: the count was 1 over v11 and is 0 over v12, a change of the policy's stream and of no rule. The decks were not reordered to bring it back, as that would change the hands every arranged test reads. It is asserted at least 1 in a Game of its own, Seed 6163, with every check of the Leader Games; the 1,000 Seeds still assert its exact value. *(Amended by ADR-0098: it is at least 1 over the pinned Seeds again, and that Game is Seed 62)*

A concession is in no Legal Action, so self-play never concedes; a test of its own concedes, for both Players, in every state of five Games.

The Leader Self-Play Pin, the Golden Snapshot, the two observed snapshots, the Golden Record and the Golden Observed Steps are re-taken. The Golden Game keeps its Seed 729 and its ids and begins with the two Answers that keep the hands. The test of the Local Game in `tcg-wasm` plays the same Seeds.

**The test time.** The Test-Time Budget of ADR-0080 (185 s of the normalised time) is unchanged. On the development machine (12 threads), `selfplay-time-budget.sh` over the v12 `selfplay` binary measured 116.4 s of wall time at a reference of 23.1 s, **53.9 s normalised** (v11 had measured 53.9 s). The CI job `selfplay-time-budget` judges the pull request.

**Conflicts, amended in place.** ADR-0069, ADR-0083, ADR-0087 and ADR-0091 carry an `Amended by ADR-0094:` line under their titles and a marker where each statement stands. `rulesets/leader-ruleset/` (the `.yaml`, the catalog, `leader-ruleset.md` and `conformance.md`), `rulesets/formats.md` and `CONTEXT.md` state v12.

**Amended phrases.**
- ADR-0069: "a mulligan;"
- ADR-0069: "every Player draws 5"
- ADR-0069: "for its new Active Player alone"
- ADR-0091: "The mulligan and conceding ([78])"

**Out of scope, by design.** Choosing who starts; effects at the start of the Game; abilities that react to using an Event card ([80]) *(Amended by ADR-0098: done in v13)*; discarding ([83]); any change to a frozen ruleset.

**Status**: accepted
