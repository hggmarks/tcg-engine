# The Leader Ruleset v9: effects that last, prohibitions and a counter that names its card

Amended by ADR-0098: the Leader Ruleset is v13, with the timings (marked where the clauses stand).

Amended by ADR-0094: the rare End Phase count is no longer at least 1 over the pinned Seeds (marked where the clause stands).

Amended by ADR-0091: the Golden Game is found again (marked where the clauses stand).

Amended by ADR-0089: the Leader Ruleset is v10, with Event cards; the figures of the net and the Seeds are re-measured (marked where the clauses stand).

Amended by ADR-0088: an attack that Fizzles ends the `battle` effects too, and the open item of a Fizzling attack is decided (marked where the clauses stand).

Amends ADR-0069 (who may attack), ADR-0073 (the attack comparison and the first step of the Refresh Phase), ADR-0074 (the Battle states, what a counter does, the card it helps and the block's condition), ADR-0075 (the alternatives of `attacker` and what `ash_viper` does), ADR-0076 (what `rune_scribe` does), ADR-0081 (the id `battle_bonus` and the steps of the Refresh Phase), ADR-0083 (the version, the reset of the Battle Bonus and its out-of-scope clause naming [75]), ADR-0084 (its out-of-scope clause naming [75]) and ADR-0085 (the version, the catalog, the coverage table, the longest Game, the Golden Game's Seed, the deck-out figure, the Observation Subset and its out-of-scope clause naming [75]). Builds on ADR-0086 (Lasting Effects), ADR-0034 (a Card Choice with no candidate skips the rest of the `do`), ADR-0080 (the Conformance Table and the Test-Time Budget) and ADR-0083 (a card that leaves the Character area is a new card). Ticket [75] (#194) of the Phase L roadmap #187. The Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v9 (`meta.version: 9`, the catalog's `ruleset_version: 9`). *(Amended by ADR-0089: it is v10, with Event cards.)* It declares the Durations `battle`, `turn`, `opponents_next_turn` and `own_next_turn` and the Prohibitions `attack`, `block`, `become_active` and `be_koed`, and writes in its YAML where each ends and where each forbids.

**Where effects end.** The attack's last effects end the `battle` effects, the attacker's first. *(Amended by ADR-0088: an attack that Fizzles ends them by its `on_fizzle` effects, in the same order.)* *(Amended by ADR-0098: since v13 the attack first reaches `battle_end`, the End Phase reaches `own_turn_end` and `opponents_turn_end` before it ends effects, and the Refresh Phase reaches `turn_start` right after the `own_next_turn` effects end)* The End Phase ends, in this order, the other Player's `opponents_next_turn` effects begun in an earlier Turn, the Active Player's `turn` effects and the other Player's. The Refresh Phase first ends the Active Player's `own_next_turn` effects, then does what it did, and its untap skips a card under `become_active`. "Your opponent's next Turn", for an effect begun in that opponent's Turn, is read as the Turn after the current one. Among one Player's effects that end together the order is the order they began; [84] gives the Player the choice.

**A counter names the card it helps** (user, 2026-12-26: the defender chooses). The action has a second param, `helped`, the defender's Leader or a Character of theirs, and its effect is `lasting` on it, `duration: battle`, `power` plus the Counter Value. `battle_bonus` is gone and the comparison reads `target.power`.

**"Cannot be K.O.'d" is in this ticket** (user, 2026-12-26). The attack's Character branch and `ash_viper` K.O. only a card not under `be_koed`; another effect may still trash it, and `grave_beetle`'s [On K.O.] does not wake. `rune_scribe` sets itself active only if not under `become_active`, its cost paid all the same. The `tapped: false` of a card that leaves the Character area is the reset of a new card and no "made active", so it has no guard. An attacker is not under `attack`, a blocker not under `block`.

**Set power to 0** is YAML alone: `if` the power is above 0, modify it by `0` minus it. `null_sage` needs only `power`, since an opponent's given DON!! cards add nothing in its controller's Turn; a card that sets the Turn Player's own card to 0 would have to count `given_don_power` too.

**The effects of one list run one after another**, so no card is asked to rest and to become active at once (conformance 1-3-8, different on purpose).

**Eight Characters** make thirty-nine, each with one ability: `gale_piper` ([When Attacking], itself +1000, `battle`), `frost_weaver` ([On Play], an opponent's Character -2000, `turn`), `null_sage` ([On Play], an opponent's Character to power 0, `turn`), `hush_moth` ([When Attacking], an opponent's Character cannot block, `turn`), `chain_warden` ([On Play], cannot attack, `opponents_next_turn`), `frost_binder` ([On Play], cannot be made active, `opponents_next_turn`), `stone_ward` ([On Play], one of its controller's Characters cannot be K.O.'d, `own_next_turn`) and `cairn_wisp` ([On K.O.], an opponent's Character -1000, `turn`, which is how the Player whose Turn it is not gets a `turn` effect). Deck A takes two each of `gale_piper`, `frost_weaver`, `chain_warden` and `stone_ward` in place of two `glacier_elk` and one each of `pebble_imp`, `dusk_moth`, `quartz_golem`, `tide_warden`, `raider_wolf` and `storm_maw`. Deck B takes two each of the other four in place of one `reed_heron`, `briar_stag`, `mist_lynx`, `ridge_bear`, two `thunder_roc`, one `dusk_moth` and one `glacier_elk`. Both stay at 50, with blockers in each. Deck A also lists `tinker_mole` and `rune_scribe` right after `pebble_imp`: *(Amended by ADR-0098: v13's deck A has no `pebble_imp`)* the order of a list places the Life Cards, and the scripts of the tests need their cards out of the Life area. *(Amended by ADR-0089: the deck is shuffled, so the order of a list places the Life Cards only for a given Seed.)*

**The net over v9.** `LeaderUse` gains the effects begun by Duration, the power raised, lowered and set to 0, each Prohibition begun, the counters for another card than the one attacked, the K.O.s and untaps prevented and the End Phases that end `turn` effects of both Players, each at least 1. *(Amended by ADR-0094: since v12 the last of these is 0 over the pinned Seeds and is asserted at least 1 in the Game of Seed 6163.)* A new check, `lasting_effect_failure`, holds over every GameState: each effect is on a card in the Leader or Character area, a `battle` effect only while an attack is on the Stack (or the Game is over), a `turn` effect only in its own Turn and the other two not past their end. It walks the states once together with the area limits (`state_walk_failures`). The checks are private to the module `leader_checks`, whose one entry is `leader_game_checks`, and `LeaderUse` is `pub(crate)` (guardrail #220). The two checks over a whole Observed GameState destructure its parts, so that a new member fails to compile there (guardrail #222). Over the 1,000 pinned Seeds (`LeaderUse`, the Uniform Random Policy, the decks as shipped; asserted whole): *(Amended by ADR-0089: the counts, the longest Game, the Observation Subset figures and the Seeds below are those of v9; ADR-0089 has those of v10.)*

| Count | Over Seeds 0..1000 |
|---|---|
| `character_plays` | 10,435 |
| `character_attacks_character` | 3,476 |
| `character_attacks_leader` | 8,335 |
| `leader_attacks_character` | 2,623 |
| `leader_attacks_leader` | 5,965 |
| `ties` | 3,334 |
| `failed_attacks` | 7,647 |
| `life_cards_moved` | 7,237 |
| `don_given_to_leader` | 24,764 |
| `don_given_to_character` | 36,629 |
| `given_don_decided_attacks` | 3,115 |
| `hosts_with_given_don_defeated` | 3,735 |
| `given_don_returned_at_refresh` | 43,281 |
| `blocks` | 340 |
| `blocks_followed_by_counters` | 99 |
| `counters_that_ended_the_block_step` | 776 |
| `counters` | 22,721 |
| `counter_decided_battles` | 2,410 |
| `on_play_fired` | 1,852 |
| `when_attacking_fired_by_leader` | 2,721 |
| `when_attacking_fired_by_character` | 692 |
| `ko_fired_after_a_battle` | 75 |
| `ko_fired_after_an_effect` | 10 |
| `characters_returned_to_the_hand` | 205 |
| `returned_characters_played_again` | 51 |
| `characters_trashed_without_a_ko` | 342 |
| `on_ko_not_woken` | 24 |
| `own_turn_attacks` | 509 |
| `rush_attacks_on_the_turn_of_play` | 272 |
| `phase_activates_by_leader` | 2,012 |
| `phase_activates_by_character` | 714 |
| `once_per_turn_reused_on_a_later_turn` | 1,219 |
| `fizzled_attacks` | 0 |
| `life_out_losses` | 1,000 |
| `deck_out_losses` | 0 |
| `refresh_phases`, `draw_phases`, `don_phases` | 17,183 each |
| `characters_trashed_for_the_limit` | 199 |
| `stage_plays` | 2,343 |
| `stages_replaced` | 890 |
| `phase_activates_by_stage` | 1,242 |
| `stage_modifier_attacks` | 2,723 |
| `double_attack_hits_on_two_or_more_life_cards` | 345 |
| `double_attack_hits_on_exactly_one_life_card` | 141 |
| `life_cards_banished` | 321 |
| `banish_double_attack_hits` | 60 |
| `unblockable_attacks_with_an_active_blocker` | 40 |
| `counters_against_unblockable_attacks` | 548 |
| `rush_character_attacks_on_the_turn_of_play` | 51 |
| `battle_effects_begun` | 22,957 |
| `turn_effects_begun` | 618 |
| `opponents_next_turn_effects_begun` | 292 |
| `own_next_turn_effects_begun` | 199 |
| `power_raised` | 22,957 |
| `power_lowered` | 269 |
| `power_set_to_0` | 115 |
| `attack_prohibitions_begun` | 152 |
| `block_prohibitions_begun` | 234 |
| `become_active_prohibitions_begun` | 140 |
| `be_koed_prohibitions_begun` | 199 |
| `counters_for_another_card` | 13,065 |
| `kos_prevented` | 29 |
| `untaps_prevented` | 23 |
| `end_phases_ending_turn_effects_of_both_players` | 1 |

No Game is drawn; the longest has 391 Actions (the Step Cap is 1,000 and `longest * 2 < MAX_STEPS`: 782 is below 1,000). The test with a main deck of 25 ends 67 of 100 Games by `deck_out` (81 over v8). Over the Observation Subset (Seeds `0..100`) `life_cards_moved_to_a_hand_unseen` and `life_cards_moved_into_sight` go from 639 to 721, `life_cards_banished_into_sight` from 132 to 56, the 1,800 Life cards dealt unseen stay, and the new `lasting_effects_seen_beginning` is 4,936 and `lasting_effects_seen_ending` 4,640 (an effect ends without an Event when its card moves). The relabelling digests of the harness leave the new, empty list out of the hashed text, so their pinned values stand.

The Leader Self-Play Pin, the Golden Game, the Golden Snapshot, the two observed snapshots, the Golden Record and the Golden Observed Steps are re-taken, because the decks, the states and the version changed. The Golden Game keeps the shape of its script, found again at Seed 1209 (40 Actions; it was Seed 624). *(Amended by ADR-0089: Seed 2611 over v10, and the test of the Local Game plays Seeds `0..10`.)* *(Amended by ADR-0091: Seed 729 over v11.)* Its counter names the Leader that is attacked. The test of the Local Game in `tcg-wasm` plays Seeds `30..40` (it was `0..10`), which reach each situation it looks for under these decks.

**The test time.** The Test-Time Budget of ADR-0080 (185 s of the normalised time) is unchanged. On the development machine (12 threads, with other sessions running), `selfplay-time-budget.sh` over the v9 `selfplay` binary measured 130.3 s of wall time at a reference of 28.6 s, **48.8 s normalised** (another run on the same machine, more heavily loaded, gave 61.5 s; v8 had measured 50.9 s). The new counts are read from the records and traces already walked, and the new check shares the one walk over the states of the area limits, so no Game is replayed once more. The CI job `selfplay-time-budget` judges the pull request.

**Conflicts, amended in place.** ADR-0069, ADR-0073, ADR-0074, ADR-0075, ADR-0076, ADR-0081, ADR-0083, ADR-0084 and ADR-0085 carry an `Amended by ADR-0087:` line under their titles and a marker where each statement stands. ADR-0080 names no rule this changes. Both open items of ADR-0074, the Fizzling attack and the overflow in a Battle sum, stay open (`docs/adr/open-items.md` has a *Still open* line for each). *(Amended by ADR-0088: the Fizzling attack is decided; the overflow stays open.)* `rulesets/leader-ruleset/` (the `.yaml`, the catalog, the decks, `leader-ruleset.md` and `conformance.md`), `rulesets/formats.md` and `CONTEXT.md` state v9.

**Amended phrases.**
- ADR-0073: "v2's right side is"
- ADR-0074: "the effects add its `counter` to `battle_bonus`"
- ADR-0074: "a duration for the Battle Bonus"
- ADR-0076: "untaps itself, so it may attack again"
- ADR-0083: "a choice of the card a counter helps ([75])"
- ADR-0084: "durations ([75])"
- ADR-0085: "found again at Seed 624 (40 Actions"

**Out of scope, by design.** Event cards ([76]) *(Amended by ADR-0089: done in v10.)*; end-of-Turn and [On Block] timings ([80]) *(Amended by ADR-0098: done in v13)*; the Player's order of simultaneous effects ([84]); setting a base value or a cost ([85]); switching effects off and gained keywords ([86]); *instead* effects ([87]); any change to a frozen ruleset; the check page.

**Status**: accepted
