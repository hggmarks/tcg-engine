# The Character limit and Stage cards

Amended by ADR-0102: the Leader Ruleset is v15: a Stage card has colours and types, and a main deck holds only cards of a colour of its Leader (marked where the clauses stand).

Amended by ADR-0091: [Trigger], out of scope here, is done in v11 (marked where the clauses stand).

Amended by ADR-0089: the Leader Ruleset is v10, with Event cards (marked where the clauses stand).

Amended by ADR-0088: the open item of a Fizzling attack is decided (marked where the clause stands).

Amended by ADR-0087: durations, out of scope here, are done in v9 (marked where the clause stands).

Amended by ADR-0085: the Leader Ruleset is v8, with the attack keywords; the coverage table, the longest Game, the Golden Game and the Observation Subset are re-measured (marked where the clauses stand).

Amends ADR-0069 (the decks of creatures only, and its out-of-scope "non-creature cards" and "a field limit"), ADR-0075 (two Active Zones, Card Effects on creatures and Leaders only, and its out-of-scope "abilities of non-creature cards"), ADR-0076 (a Phase Activate of a Leader or a creature only, and its out-of-scope "abilities of a card that is neither a Leader nor a creature") and ADR-0083 (the version, the coverage table, the longest Game, the Golden Game's Seed, the deck-out figure, the Observation Subset and its out-of-scope clause naming [73]). Builds on ADR-0018 (the Legal Actions and the Listing Order), ADR-0042 (the Zone Count; a zone has no capacity), ADR-0072 (the Draw Count), ADR-0075 (the Active Zones), ADR-0076 (the Phase Activate), ADR-0080 (the Conformance Table and the Test-Time Budget) and ADR-0083 (a card that leaves the Character area is a new card). Ticket [73] (#192) of the Phase L roadmap #187. No engine, loader or wire change, no new Event and no Format Version change; the Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v7 (`meta.version: 7`, the catalog's `ruleset_version: 7`). *(Amended by ADR-0085: it is v8 now, `meta.version: 8`.)* It takes two limits of the game it follows: a Player has at most 5 Characters in the Character area and at most 1 Stage card in the Stage area, and playing one beyond a limit means trashing one of their own as it is played. Both are written in the YAML alone.

**A limit is a `where` over a Zone Count and an action that replaces.** Each limit is a pair of Main Phase actions whose `where` conditions exclude each other. `play_character` needs `lt: [ { count: { zone: character_area, player: active } }, 5 ]`; `replace_character: { card, trashed }` needs `gte` of the same count and names a Character of the Player in the Character area to trash. `play_stage` needs an empty Stage area; `replace_stage: { card, replaced }` names the Stage in play, and has no candidate without one, so it needs no `where` of its own. A listed play is therefore always a whole play, and no state ever holds a sixth Character or a second Stage.

Three other ways were refused:
- **A Choice after the play** (play the card, then ask which to trash) would leave a sixth Character in play, or a play half made, in the state that waits for the Answer, where the source never has one.
- **A zone `capacity` key** would be a rule in the engine; ADR-0042 already refuses it, and a capacity can refuse a move but cannot say which card to trash.
- **An optional param** of `play_character`, asked for only when the area is full, is not something the format has.

**What `replace_character` does, in order.** The cost is paid first, so the DON!! cards that the trashed Character returns, rested, pay nothing of this play. Its given DON!! cards go back to the cost area (the Draw Count reads `given_don_count` before the reset), its states are reset as ADR-0083 says, with `knocked_out` false, it goes to the trash, and then the new Character enters and is `recently_played`. Trashing for the limit is rule processing and no K.O., so [On K.O.] does not wake. The new Character's [On Play] resolves after the Action, like any other.

**The Stage.** The card type `stage` has the fields `name` and `cost`, the one instance state `tapped` and `effects: true`. *(Amended by ADR-0102: and, in v15, the Enum Sets `colours` and `types`.)* It has no power, so it neither attacks nor is attacked; no `blocker` and no `counter`, so it neither blocks nor counters; and no `given_don_count`, so it takes no DON!! card. No param of those actions admits it, so each is a typed Rejection. A Stage lives in the new public, unordered zone `stage_area`, enters it active, and is untapped by its owner's Refresh Phase. `replace_stage` pays the cost, sets the old Stage active, as a new card has it, moves it to the trash and moves the new one in. `main_deck` takes `character` and `stage` cards, at most 4 of each, 50 in all *(Amended by ADR-0102: in v15 each of them shares a colour with the Leader.)* *(Amended by ADR-0089: and, in v10, `event_card` cards)*. **The Stage area is the third Active Zone**, after `leader_area` and `character_area`, so a Stage's continuous and [Activate: Main] effects act from there, and only from there.

**Two Stages, one of each kind of effect.** `banner_hall` (cost 2): [Your Turn], its owner's Characters have +1000 power. `archive_tower` (cost 1): [Activate: Main], its cost rests itself and 1 DON!! card, and its controller draws a card. Its own rest limits it to once between two Refresh Phases, so it has no `ability_used`. Each sample deck takes 2 of each: deck A in place of two `mist_lynx` and two `tide_warden`, deck B in place of two `mist_lynx` and two `glacier_elk`. No Stage has [On Play] or [Once Per Turn], and nothing K.O.s or moves a Stage.

**The net over v7.** `LeaderUse` gains `characters_trashed_for_the_limit`, `stage_plays`, `stages_replaced`, `phase_activates_by_stage` and `stage_modifier_attacks` (an `attack` by a Character whose Attack Power held the bonus of a `banner_hall`), each at least 1. `character_plays`, `characters_returned_to_the_hand`, `returned_characters_played_again` and `on_play_fired` count `replace_character` too. A new check holds over every GameState of every Game: no Player has more than 5 cards in the Character area or 1 in the Stage area. The Invariant of a new card (ADR-0083) holds for a Stage that leaves the Stage area too. The comparison the net recomputes for an attack now adds `banner_hall`'s bonus to a Character attacker; over the 1,000 Seeds it gives the engine's result for every attack. Over the 1,000 pinned Seeds (`LeaderUse`, the Uniform Random Policy, the decks as shipped; asserted whole): *(Amended by ADR-0085: the table is re-measured over v8 in ADR-0085.)*

| Count | Over Seeds 0..1000 |
|---|---|
| `character_plays` | 13,196 |
| `character_attacks_character` | 5,937 |
| `character_attacks_leader` | 10,372 |
| `leader_attacks_character` | 3,754 |
| `leader_attacks_leader` | 6,440 |
| `ties` | 3,989 |
| `failed_attacks` | 11,845 |
| `life_cards_moved` | 7,181 |
| `don_given_to_leader` | 26,213 |
| `don_given_to_character` | 44,957 |
| `given_don_decided_attacks` | 3,604 |
| `hosts_with_given_don_defeated` | 4,647 |
| `given_don_returned_at_refresh` | 51,932 |
| `blocks` | 1,118 |
| `blocks_followed_by_counters` | 432 |
| `counters_that_ended_the_block_step` | 1,303 |
| `counters` | 21,238 |
| `counter_decided_battles` | 4,844 |
| `on_play_fired` | 1,258 |
| `when_attacking_fired_by_leader` | 2,739 |
| `when_attacking_fired_by_character` | 527 |
| `ko_fired_after_a_battle` | 70 |
| `ko_fired_after_an_effect` | 7 |
| `characters_returned_to_the_hand` | 225 |
| `returned_characters_played_again` | 54 |
| `characters_trashed_without_a_ko` | 797 |
| `on_ko_not_woken` | 45 |
| `own_turn_attacks` | 723 |
| `rush_attacks_on_the_turn_of_play` | 332 |
| `phase_activates_by_leader` | 2,128 |
| `phase_activates_by_character` | 858 |
| `once_per_turn_reused_on_a_later_turn` | 1,326 |
| `fizzled_attacks` | 0 |
| `life_out_losses` | 1,000 |
| `deck_out_losses` | 0 |
| `refresh_phases`, `draw_phases`, `don_phases` | 19,317 each |
| `characters_trashed_for_the_limit` | 619 |
| `stage_plays` | 2,510 |
| `stages_replaced` | 951 |
| `phase_activates_by_stage` | 1,481 |
| `stage_modifier_attacks` | 4,031 |

No Game is drawn; the longest has 465 Actions (the Step Cap is 1,000 and `longest * 2 < MAX_STEPS`: 930 is below 1,000). *(Amended by ADR-0085: 389 over v8.)* The test with a main deck of 25, whose decks hold no Stage, ends 81 of 100 Games by `deck_out`, where it ended 79: the Character limit and the two new actions change what the policy picks. Over the Observation Subset (Seeds `0..100`) `life_cards_moved_to_a_hand_unseen` and `life_cards_moved_into_sight` go from 731 to 724; the 1,800 Life cards dealt unseen stay. *(Amended by ADR-0085: 639 over v8, and 132 more come into sight in the trash.)*

The Leader Self-Play Pin, the Golden Game, the Golden Snapshot, the two observed snapshots, the Golden Record and the Golden Observed Steps are re-taken, because the zones, the decks, the actions and the version changed. The Golden Game keeps the shape of its script, found again at Seed 1324 (37 Actions; it was Seed 161). *(Amended by ADR-0085: Seed 624 over v8, 40 Actions.)*

One test of `tcg-wasm` held a claim that was too narrow since `harbor_crane` (ADR-0083): that no card a Local Game shows leaves sight. A Character of the opponent returned to the hand does, and Seeds `0..10` met the case only with the v7 decks. The check now allows exactly that move and asserts that it happens.

**The test time.** The Test-Time Budget of ADR-0080 (185 s of the normalised time) is unchanged. On the development machine (12 threads), `selfplay-time-budget.sh` over the v7 `selfplay` binary measured 88.8 s of wall time at a reference of 15.7 s, **60.6 s normalised**. The binary of v6 (commit `115c1b9`) had measured 93.6 s on the same day, so the new counts and the check of the two limits cost nothing that the measure can tell from its noise. The check applies the Events of each Game a second time, which is 0.2 s of CPU over the 1,000 Games. The CI job `selfplay-time-budget` judges the pull request.

**Conflicts, amended in place.** ADR-0069, ADR-0075, ADR-0076 and ADR-0083 carry an `Amended by ADR-0084:` line under their titles and a marker where each statement stands. ADR-0042 is built on: it refuses the `capacity` key this ticket does not add. ADR-0081 lists the ids v5 renamed and ADR-0074 names no zone or card type a Stage joins; both are unchanged. The open item of a Fizzling attack stays open (`docs/adr/open-items.md`) *(Amended by ADR-0088: decided since.)*: the two replacing actions are Main Phase actions, so no bound card can leave while the window is open. `rulesets/leader-ruleset/` (the `.yaml`, the catalog, the decks, `leader-ruleset.md` and `conformance.md`), `rulesets/formats.md` and `CONTEXT.md` (*Active Zone*, *Character*, *Moment*, *Golden Game*, *Leader Ruleset*, *Leader Coverage Counts*; new *Stage* and *Character Limit*) state v7.

**Amended phrases.**
- ADR-0069: "a deck of 50 creatures (at most 4 of each"
- ADR-0069: "non-creature cards; a field limit"
- ADR-0075: "creatures and Leaders may carry Card Effects"
- ADR-0075: "abilities of non-creature cards"
- ADR-0076: "in Main the Active Player uses an activated ability of their Leader or"
- ADR-0076: "neither a Leader nor a creature"
- ADR-0083: "the limit of Characters and Stage cards ([73])"
- ADR-0083: "found again at Seed 161"
- ADR-0083: "go from 739 to 731"

**Out of scope, by design.** Event cards ([76]); attack keywords ([74]) *(Amended by ADR-0085: done in v8.)* *(Amended by ADR-0089: Event cards are done in v10.)*; durations ([75]) *(Amended by ADR-0087: done in v9)*; [Trigger] ([77]) *(Amended by ADR-0091: done in v11.)*; a Stage with [Once Per Turn] or [On Play]; an effect that K.O.s or moves a Stage; replacement effects ([87]); a zone capacity in the engine.

**Status**: accepted
