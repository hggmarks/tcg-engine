# The Leader Ruleset v13: timings and conditions

Amended by ADR-0102: types, out of scope here, are done in v15 (marked where the clause stands).

Amended by ADR-0100: the Leader Ruleset is v14, with DON!! conditions and DON!! -X, and its figures are re-measured (marked where the clauses stand).

Amends ADR-0074 (an attack may end before the defender's Pass, in the Attack or the Block Step), ADR-0075 (On K.O. resolves at the end of its battle, before the Battle is cleared), ADR-0076 (the End Phase clears `ability_used` for both Players), ADR-0083 (its out-of-scope clause naming [On Block]), ADR-0087 (what comes first in the End and the Refresh Phase, when the `battle` effects end, where deck A lists two cards and its out-of-scope clause naming [80]), ADR-0089 (the steps of a fizzled attack and its out-of-scope clause naming [80]), ADR-0091 (the version, when an effect woken during the damage resolves, one count of the net and its out-of-scope clause naming [80]) and ADR-0094 (the version, the coverage table, the longest Game, the Observation Subset figures, the rare End Phase count and its out-of-scope clause naming [80]). Builds on ADR-0096 (Moments), ADR-0097 (the two matchers, lost triggers and `fizzles_after`), ADR-0076 (once per Turn is the ruleset's) and ADR-0080 (the Conformance Table and the Test-Time Budget). Ticket [80] (#199) of the Phase L roadmap #187. The Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v13 (`meta.version: 13`, the catalog's `ruleset_version: 13`). *(Amended by ADR-0100: it is v14.)* *(Amended by ADR-0102: it is v15)*

- `moments: [turn_start, main_start, own_turn_end, opponents_turn_end, battle_end, event_card_used]`. The Refresh Phase reaches `turn_start` after ending the `own_next_turn` effects and before the given DON!! cards return. The Main Phase's `moment` is `main_start`. The End Phase reaches `own_turn_end` and then `opponents_turn_end` before its other steps, so every [End of Your Turn] effect of the Turn player resolves before any [End of Your Opponent's Turn] effect, and both before the clean-up; it now clears `ability_used` for both Players, so a [Once Per Turn] ability used in the opponent's Turn is there again in the next one.
- The attack reaches `battle_end` after the damage or the K.O. and before the two `end_lasting`, and first of its `on_fizzle`. So an [On K.O.] woken by the battle resolves while the `battle` effects hold, before the Battle states are cleared.
- `use_event_card` moves the card and then reaches `event_card_used`; `counter_with_event_card` reaches it in its cost, after the move. In both the card's own effect resolves first and what reacts to the use second. A [Trigger] that runs a [Main] effect is no use of the card.
- `effects.lost_when_moved: true`: an automatic effect is lost if its card changes area before it resolves.
- The window `battle` has `fizzles_after: [attack, block]`: where the attacker or the target left in the Attack or the Block Step the attack Fizzles at once. A card that leaves in the Counter Step still waits for the defender's Pass (ADR-0089).

**The keywords** are written with what the engine already had and the two ADRs before this one: [End of Your Turn] is `moment: { id: own_turn_end, player: controller }`; [End of Your Opponent's Turn] `{ id: opponents_turn_end, player: opponent }`; [On Block] `rebound: { param: target }`, woken after the block took effect, so a blocker that leaves is the target that left; [On Your Opponent's Attack] `pushed: { action: attack, by: opponent }`; [Opponent's Turn] `eq: [ { own_turn: {} }, false ]`.

**Ten Characters** with our own names, each with one timing or condition:

| id | cost, power | text |
|---|---|---|
| `bramble_guard` | 4, 4000 | [Blocker]. [On Block], a Character of an opponent of cost 3 or less returns to its owner's Hand |
| `squall_kite` | 4, 4000 | [When Attacking], a Character of an opponent of cost 2 or less returns to its owner's Hand |
| `vigil_owl` | 3, 3000 | [On Your Opponent's Attack] [Once Per Turn], with 4 cards or fewer in Hand, a Character of an opponent has -1000 power during this turn |
| `hearth_keeper` | 3, 3000 | [Blocker]. [End of Your Turn], it becomes active |
| `dusk_reaper` | 4, 5000 | [End of Your Opponent's Turn], rest an active Character of an opponent of cost 3 or less |
| `dawn_cantor` | 2, 2000 | at the start of your Turn, +1000 power during this turn |
| `forge_adept` | 3, 4000 | at the start of your Main Phase, with 2 cards or fewer in Hand, draw a card |
| `bulwark_tortoise` | 3, 3000 | [Opponent's Turn] +2000 power |
| `spark_tender` | 2, 2000 | [Once Per Turn] at the end of a battle, a card from the DON!! deck to the cost area |
| `ink_scholar` | 2, 3000 | when you use an Event card, +1000 power during this turn |

**The decks** stay at 50. Deck A takes two each of `bramble_guard`, `squall_kite`, `vigil_owl`, `dawn_cantor` and `spark_tender` in place of one each of `thistle_fox`, `dusk_moth`, `tide_warden`, `glacier_elk`, `cinder_shrike`, `herald_finch`, `banner_squire` and `mist_adder` and both `pebble_imp`, so its list no longer has `pebble_imp` before `tinker_mole` and `rune_scribe`. Deck B takes two each of `hearth_keeper`, `dusk_reaper`, `forge_adept`, `bulwark_tortoise` and `ink_scholar` in place of one each of `dusk_moth`, `lantern_newt`, `rune_scribe`, `glacier_elk`, `ember_ox`, `cinder_wyrm`, `hollow_titan`, `cinder_shrike`, `dune_jackal` and `twin_boar`. `cinder_shrike` is in neither deck any more; [Banish] is played by `storm_maw`.

**The tests of the earlier rules** (the scripted scenes and the Golden Game at Seed 729) play the decks of v12, kept as fixtures of `tcg-loader` (`tests/fixtures/leader-deck-a-v12.yaml`, `-b-v12.yaml`), so they keep their cards and their Seeds under the v13 rules; the net plays the shipped decks, and `leader_timings` a test deck that holds the ten new Characters (it loads the shipped decks only in its catalog test). So no Leader golden holds a v13 card, a pause with something in `then`, or an attack that Fizzles. The Leader Self-Play Pin over the shipped decks, the Observation Subset and `leader_timings` cover them. The two tests that are about the shipped decks, `the_leader_ruleset_and_its_sample_decks_load` and `the_catalog_has_two_event_cards_of_each_kind_and_both_decks_play_them`, load the shipped decks.

**A spent use.** A [Once Per Turn] ability is used when it resolves, before its first Card Choice. `vigil_owl` with no Character to choose and `spark_tender` with an empty DON!! deck spend their use of the Turn and do nothing else, and are not woken again in that Turn: the ability resolved once.

**No Game is drawn.** None of the new effects draws from a deck in a transition that also deals damage: those of the end of a battle, of a block and of an opponent's attack move a DON!! card, return a Character or change a card, and `forge_adept` draws at the start of a Main Phase.

**The net over v13.** `LeaderUse` gains a count of the effects each Moment woke (`turn_start_effects`, `main_start_effects`, `own_turn_end_effects`, `opponents_turn_end_effects`, `battle_end_effects`, `event_card_used_effects`), `on_block_effects`, `on_opponents_attack_effects`, `battles_ended_in_the_attack_step`, `battles_ended_in_the_block_step`, `opponents_turn_decided_attacks`, `once_per_turn_used_in_the_opponents_turn` and `effects_lost`, each at least 1. An effect is lost where a ruleset without `lost_when_moved` fires more: that second transition runs only for a step that moves out of an Active Zone a card with a triggered effect that the move does not wake itself. Counts that named an effect by its position in a trace name it now: `effects_that_waited_for_the_damage` counts what follows `battle_end` in an attack that dealt damage, the effects of the Moment itself left out; the [On K.O.] counts read the moves from the DON!! deck outside the DON!! Phase and `spark_tender`; the [When Attacking] counts stop at the first `vigil_owl`. Over the 1,000 pinned Seeds (`LeaderUse`, the Uniform Random Policy, the decks as shipped; asserted whole): *(Amended by ADR-0100: the counts of the table below, the longest Game, the Observation Subset figures, the Seed of the Game of its own and the measured test time are those of v13; ADR-0100 has those of v14)*

| Count | Over Seeds 0..1000 |
|---|---|
| `character_plays` | 9,863 |
| `character_attacks_character` | 2,473 |
| `character_attacks_leader` | 7,606 |
| `leader_attacks_character` | 2,283 |
| `leader_attacks_leader` | 6,620 |
| `ties` | 3,455 |
| `failed_attacks` | 6,985 |
| `life_cards_moved` | 7,335 |
| `don_given_to_leader` | 28,679 |
| `don_given_to_character` | 35,588 |
| `given_don_decided_attacks` | 3,462 |
| `hosts_with_given_don_defeated` | 3,054 |
| `given_don_returned_at_refresh` | 45,450 |
| `blocks` | 316 |
| `blocks_followed_by_counters` | 112 |
| `counters_that_ended_the_block_step` | 798 |
| `counters` | 22,629 |
| `counter_decided_battles` | 3,127 |
| `on_play_fired` | 1,727 |
| `when_attacking_fired_by_leader` | 2,250 |
| `when_attacking_fired_by_character` | 782 |
| `ko_fired_after_a_battle` | 65 |
| `ko_fired_after_an_effect` | 20 |
| `characters_returned_to_the_hand` | 1,117 |
| `returned_characters_played_again` | 171 |
| `characters_trashed_without_a_ko` | 284 |
| `on_ko_not_woken` | 26 |
| `own_turn_attacks` | 154 |
| `rush_attacks_on_the_turn_of_play` | 341 |
| `phase_activates_by_leader` | 2,329 |
| `phase_activates_by_character` | 744 |
| `once_per_turn_reused_on_a_later_turn` | 1,518 |
| `fizzled_attacks` | 172 |
| `main_event_cards_used` | 1,226 |
| `counter_event_cards_used` | 1,966 |
| `battles_with_event_card_and_character_counters` | 1,301 |
| `event_card_kos` | 391 |
| `battles_ended_by_a_leaving_attacker` | 119 |
| `battles_ended_by_a_leaving_target` | 53 |
| `life_out_losses` | 1,000 |
| `deck_out_losses` | 0 |
| `refresh_phases` | 18,087 |
| `draw_phases` | 18,087 |
| `don_phases` | 18,087 |
| `characters_trashed_for_the_limit` | 140 |
| `stage_plays` | 2,536 |
| `stages_replaced` | 995 |
| `phase_activates_by_stage` | 1,387 |
| `stage_modifier_attacks` | 2,633 |
| `double_attack_hits_on_two_or_more_life_cards` | 273 |
| `double_attack_hits_on_exactly_one_life_card` | 79 |
| `life_cards_banished` | 193 |
| `banish_double_attack_hits` | 84 |
| `unblockable_attacks_with_an_active_blocker` | 15 |
| `counters_against_unblockable_attacks` | 139 |
| `rush_character_attacks_on_the_turn_of_play` | 20 |
| `battle_effects_begun` | 24,020 |
| `turn_effects_begun` | 1,557 |
| `opponents_next_turn_effects_begun` | 274 |
| `own_next_turn_effects_begun` | 104 |
| `power_raised` | 24,688 |
| `power_lowered` | 486 |
| `power_set_to_0` | 174 |
| `attack_prohibitions_begun` | 76 |
| `block_prohibitions_begun` | 229 |
| `become_active_prohibitions_begun` | 198 |
| `be_koed_prohibitions_begun` | 104 |
| `counters_for_another_card` | 11,699 |
| `kos_prevented` | 13 |
| `untaps_prevented` | 48 |
| `end_phases_ending_turn_effects_of_both_players` | 31 |
| `transitions_with_both_defeats` | 0 |
| `trigger_questions` | 7,142 |
| `trigger_questions_with_one_answer` | 6,133 |
| `triggers_declined` | 497 |
| `triggers_used_by_characters` | 291 |
| `triggers_used_by_event_cards` | 221 |
| `triggers_used_on_the_first_damage_of_two` | 14 |
| `characters_played_by_a_trigger` | 150 |
| `effects_that_waited_for_the_damage` | 159 |
| `redraws_taken` | 997 |
| `redraws_declined` | 1,003 |
| `turn_start_effects` | 580 |
| `main_start_effects` | 118 |
| `own_turn_end_effects` | 145 |
| `opponents_turn_end_effects` | 140 |
| `battle_end_effects` | 1,121 |
| `event_card_used_effects` | 88 |
| `on_block_effects` | 47 |
| `on_opponents_attack_effects` | 397 |
| `battles_ended_in_the_attack_step` | 10 |
| `battles_ended_in_the_block_step` | 12 |
| `opponents_turn_decided_attacks` | 32 |
| `once_per_turn_used_in_the_opponents_turn` | 892 |
| `effects_lost` | 16 |

No Game is drawn; the longest has 391 Actions (the Step Cap is 1,000 and `longest * 2 < MAX_STEPS`). The test with a main deck of 25 ends 60 of 100 Games by `deck_out`. Over the Observation Subset (Seeds `0..100`) the 1,800 Life cards dealt unseen stay, `life_cards_asked_about_unseen` is 724, `life_cards_moved_to_a_hand_unseen` 665, `life_cards_moved_into_sight` 724, `triggers_revealed` 59, `life_cards_banished_into_sight` 40, `lasting_effects_seen_beginning` 5,280 and `lasting_effects_seen_ending` 4,934.

`end_phases_ending_turn_effects_of_both_players`, which ADR-0094 asserted in a Game of its own, is at least 1 over the pinned Seeds again; the Game of its own stays, now Seed 62.

The Leader Self-Play Pin, the Golden Snapshot, the two observed snapshots, the Golden Record and the Golden Observed Steps are re-taken: the version changed, and the traces hold the new Events. The test of the Local Game in `tcg-wasm` plays the same Seeds.

**Two checks of the tests** (guardrails #214 and #215, `docs/guardrails.md`). `tcg_selfplay::checks::state_failures` reads every state of a card or a Player from the definition, so a state that a new card forgets to reset fails; `never_together` fails when either side of a "never both" check never happened.

**The test time.** The Test-Time Budget of ADR-0080 (185 s of the normalised time) is unchanged. On the development machine (12 threads, with other sessions running), `selfplay-time-budget.sh` over the v13 `selfplay` binary measured 226.2 s of wall time at a reference of 42.4 s, **57.1 s normalised** (v12 had measured 53.9 s). The CI job `selfplay-time-budget` judges the pull request.

**Conflicts, amended in place.** ADR-0074, ADR-0075, ADR-0076, ADR-0083, ADR-0087, ADR-0089, ADR-0091 and ADR-0094 carry an `Amended by ADR-0098:` line under their titles and a marker where each statement stands. `rulesets/leader-ruleset/` (the `.yaml`, the catalog, the decks, `leader-ruleset.md` and `conformance.md`), `rulesets/formats.md` and `CONTEXT.md` state v13.

**Amended phrases.**
- ADR-0075: "including the clearing of the Battle, from the Trash"
- ADR-0076: "sets `ability_used` to false for the Active Player's cards"
- ADR-0089: "runs the four steps that end a resolved attack"
- ADR-0091: "waits until the whole attack has finished"

**Out of scope, by design.** The Player's order of simultaneous effects ([84]); DON!! conditions ([81]) *(Amended by ADR-0100: done in v14)*; types ([82]) *(Amended by ADR-0102: done in v15)*; "up to", optional costs and discarding ([83]); effects at the start of the Game; any change to a frozen ruleset; the check page.

**Status**: accepted
