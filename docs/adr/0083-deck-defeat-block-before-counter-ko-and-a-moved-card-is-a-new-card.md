# Deck defeat, block before counter, K.O. and a moved card is a new card

Amended by ADR-0098: [On Block], out of scope here, is done in v13 (marked where the clause stands).

Amended by ADR-0094: in v12 a mulligan puts cards back into a Deck during setup (marked where the clause stands).

Amended by ADR-0093: conceding, out of scope here, is done, and a Concede ends the Game without judging the Win Conditions (marked where the clauses stand).

Amended by ADR-0092: the Win Conditions are not judged while setup waits for a Player (marked where the clause stands).

Amended by ADR-0089: a [Counter] Event card is a counter too (marked where the clause stands).

Amended by ADR-0088: the open item of a Fizzling attack is decided (marked where the clause stands).

Amended by ADR-0087: the Leader Ruleset is v9: "cannot be K.O.'d" and the choice of the card a counter helps, out of scope here, are done, and `battle_bonus` is gone (marked where the clauses stand).

Amended by ADR-0085: the Leader Ruleset is v8: an [Unblockable] attack has no Block Step and the catalog has thirty-one Characters (marked where the clauses stand).

Amended by ADR-0084: the Leader Ruleset is v7, with the limit of Characters and Stage cards; the coverage table, the longest Game, the Golden Game, the deck-out figure and the Observation Subset are re-measured (marked where the clauses stand).

Amends ADR-0014 (a third form of a Win Condition's `when`, `zone_empty`, which holds on the GameState and needs no draw), ADR-0069 (`deck_out` is the empty deck itself, its two scripted tests and what the net covers of it), ADR-0074 (the state `blocked` is `block_step_over`, no block follows a counter, a block no longer resets the Battle Bonus, and the net's Battle check has one exception), ADR-0075 (On K.O. wakes for a K.O. only, and the catalog), ADR-0076 (a Character that leaves the Character area has its states reset, and the coverage table and the longest Game) and ADR-0081 (the id `blocked`, the version and the test of the rename). Builds on ADR-0012 (a `move` from an empty zone emits no fact), ADR-0014 (when Win Conditions are judged), ADR-0023 (triggers), ADR-0034 (a Card Choice with no candidate skips the rest of the `do`), ADR-0042 (the Zone Count), ADR-0074 (the Rebind and the Battle), ADR-0080 (the Conformance Table and the Test-Time Budget) and ADR-0081 (the terms and the numbers). Ticket [72] (#191) of the Phase L roadmap #187. No wire change, no new Event and no Format Version change; the Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v6 (`meta.version: 6`, the catalog's `ruleset_version: 6`). *(Amended by ADR-0084: it is v7 now, `meta.version: 7`.)* *(Amended by ADR-0087: it is v9 now.)* It takes four rules of the game it follows that v5 did differently. One needs the engine; three are written in the YAML.

**`zone_empty`, the one engine addition.** A Win Condition's `when` has a third form, `zone_empty: <zone>` (`WinConditionWhen::ZoneEmpty(ZoneId)`, `WinConditionWhenDraft::ZoneEmpty`). With `loser: owner` it holds for Player P iff P's zone of that id holds no card in the GameState the transition produced, whatever emptied it: a draw of the last card, a `move`, a setup step. An undeclared zone is `DanglingReference` at `win_conditions[<id>].when.zone_empty`. It reads no Event, takes no expression and is judged with the other forms, so a Player still has one Loss, the first condition declared, and every Player losing together is a drawn Game. `deck_out` is `zone_empty: deck`. The other forms could not say it: `draw_from_empty` needs a draw from the zone once it is empty, which the defeat does not wait for, and a Zone Count (`count: { zone, player }`) is not allowed in a Win Condition, which has no acting Player for `active` or `opponent` to name and judges a Subject or a Player state. One closed form is smaller than opening `count` to Win Conditions with a selector of their own.

**Judged once per transition.** Win Conditions are still judged once, at the end of a transition and of Game creation (ADR-0014), while the source applies a defeat at once, even in the middle of an effect (row 9-1-2 of the Conformance Table, *different on purpose*). *(Amended by ADR-0092: not while setup waits for a Player, then once in the transition that completes setup. Amended by ADR-0093: and not after a Concede.)* No card of the ruleset can tell the two apart: nothing puts a card back into a deck, so a deck found empty at the end of a transition was empty from the moment it was emptied, and no transition can empty one Player's deck and defeat the other, so which defeat came first is never asked. *(Amended by ADR-0094: after setup nothing puts a card back into a Deck. A mulligan does during setup, where the conclusion holds too: no Win Condition is judged between the return and the redraw.)* The rest of a transition still runs: a `pass_turn` whose Draw Phase takes the last card still runs the DON!! Phase. A [When Attacking] draw of the last card ends the Game in the attack's own transition, before the attack resolves: `GameEnded` clears the Stack and the attacker's `attacking` stays true, which nothing can read, as the Game is over. That is not the open item of a Fizzling attack (ADR-0074), where the Game goes on.

**The Block Step, in the YAML.** The source has the block before the counters. The attacker's Player state `blocked` is now `block_step_over`: the block's cost sets it, as before, and so does the counter's cost, and `block`'s `where` reads it false. A block after a counter is therefore refused (`WhereConditionNotMet`). No Action declines the block: the defender's first counter, or the Pass that resolves the attack, declines it, so no Action is added and a defender who does neither still has the Block Step. *(Amended by ADR-0089: in v10 a counter is a Character or a [Counter] Event card, and the Event card's cost sets `block_step_over` too.)* *(Amended by ADR-0085: but not against an [Unblockable] attacker, whose card's effect sets `block_step_over` as the attack is declared.)* `block` no longer sets `battle_bonus` to 0, since no counter can come before it. *(Amended by ADR-0087: there is no `battle_bonus` in v9.)*

**K.O., in the YAML.** A Character has the instance state `knocked_out` (bool, init false). The attack's Character branch and `ash_viper` set it true; `harbor_crane` and `pyre_keeper`, which take a Character out without a K.O., set it false. `grave_beetle`'s trigger stays `moved: { from: character_area, to: trash }` and gains `if: { eq: [ { ref: self.knocked_out }, true ] }`. The engine has no K.O. and no new matcher: a move is a move, and the ruleset records why it was made. A counter moves a card from the hand, which the matcher never read.

**A moved card is a new card, in the YAML.** The source treats a card that leaves the field as a new card where it arrives. The engine keeps instance state across a `CardMoved`, so every effect that takes a Character out of the Character area first returns its given DON!! cards rested and sets `given_don_count`, `given_don_power`, `tapped`, `recently_played` and `ability_used` to their initial values and `knocked_out` to what happened, and only then moves the card. The order matters twice: the Draw Count of the return reads `given_don_count` before the reset, and the [On K.O.] trigger reads `self.knocked_out` after the move, so nothing may clear it after the move. `set_state` emits only on a change, so a K.O. of a card with every state at its initial value adds one `CardStateChanged`. `knocked_out` is the one state a card keeps in the trash: **a ticket that takes a card out of the trash must clear it**. The engine gets no reset step: the states are the ruleset's, and it can name each. An opponent stops seeing a Character returned to the hand (`hand` is visible to its owner), states and all.

**Two Characters, so the rules are reachable.** v5 had no way to take a Character out of the Character area but a K.O. `harbor_crane` ([On Play], its controller chooses one of their Characters of cost 3 or less, which returns to their hand) and `pyre_keeper` ([On Play], its controller chooses one of their Characters of cost 2 or less, which is trashed, no K.O., then draws 2) are both cost 4, power 5000, Counter Value 1000, so neither can choose itself. With no candidate nothing is asked and the rest of the `do` is skipped (ADR-0034), `pyre_keeper`'s draw included. The catalog has twenty-six Characters. *(Amended by ADR-0085: v8 has thirty-one.)* Deck A swaps two `lantern_newt` and two `cinder_wyrm` for two of each new card; deck B swaps two `reed_heron` and two `ridge_bear`. The ids `life_out` and `deck_out` stay.

**Deck-outs under the Uniform Random Policy.** Over the 1,000 pinned Seeds the shipped decks give none: every Game ends by `life_out` long before a deck of 50 is empty. A search among legal pairs of 50-card decks of the catalog that draw as much as they can gave 2 deck-outs in 1,000 Games (Seeds 634 and 863, `keeper_odran` against itself), too rare and too fragile to pin. With the `main_deck` size edited, 100 Seeds of a draw-heavy deck gave 99 deck-outs at 20 cards, 79 at 25 and 46 at 30. So the shipped ruleset and decks stay as they are, since a smaller deck would be a change of rule, and one test of the net, `leader_self_play_with_a_main_deck_of_25_ends_games_by_deck_out_over_seeds_0_to_100`, plays the real ruleset text with that one value edited (asserted to match once), the shipped catalog and two decks of 25 shipped cards, under the engine Invariants and the three checks of the Leader Games. Every Game ends, none is drawn, no transition holds both a hit on an empty Life area and a deck-out, and 79 end by `deck_out`, pinned. *(Amended by ADR-0084: 81 over v7, and the checks of the Leader Games are four, with that of the limits of Characters and Stage cards.)* *(Amended by ADR-0085: they are those one helper runs, for the Seed Ranges and for this test.)*

**The net over v6.** `LeaderUse` gains `blocks_followed_by_counters`, `counters_that_ended_the_block_step` (a counter in a Battle whose defender still had an active [Blocker] and had not blocked), `characters_returned_to_the_hand`, `returned_characters_played_again`, `characters_trashed_without_a_ko` and `on_ko_not_woken`, each at least 1. A new check, the Invariant of a new card, holds over every transition: a Character that leaves the Character area ends the transition with its initial states (the names and the values read from the Card Type, so a state added later is checked too), `knocked_out` excepted, which is true exactly for the K.O.s, read from the Events and not from the state; a `grave_beetle` trashed without a K.O. moves no DON!! card. `battle_failure` allows `attacking` to stay true only if the last Action is that `attack` and the only Loss is that Player's `deck_out`. Over the 1,000 pinned Seeds (`LeaderUse`, the Uniform Random Policy, the decks as shipped; asserted whole): *(Amended by ADR-0084: the table is re-measured over v7 in ADR-0084.)*

| Count | Over Seeds 0..1000 |
|---|---|
| `character_plays` | 13,585 |
| `character_attacks_character` | 7,126 |
| `character_attacks_leader` | 10,845 |
| `leader_attacks_character` | 4,129 |
| `leader_attacks_leader` | 6,364 |
| `ties` | 4,302 |
| `failed_attacks` | 13,090 |
| `life_cards_moved` | 7,105 |
| `don_given_to_leader` | 27,096 |
| `don_given_to_character` | 49,516 |
| `given_don_decided_attacks` | 3,697 |
| `hosts_with_given_don_defeated` | 5,325 |
| `given_don_returned_at_refresh` | 55,322 |
| `blocks` | 1,511 |
| `blocks_followed_by_counters` | 614 |
| `counters_that_ended_the_block_step` | 1,670 |
| `counters` | 23,264 |
| `counter_decided_battles` | 5,239 |
| `on_play_fired` | 1,205 |
| `when_attacking_fired_by_leader` | 3,264 |
| `when_attacking_fired_by_character` | 448 |
| `ko_fired_after_a_battle` | 56 |
| `ko_fired_after_an_effect` | 13 |
| `characters_returned_to_the_hand` | 222 |
| `returned_characters_played_again` | 57 |
| `characters_trashed_without_a_ko` | 170 |
| `on_ko_not_woken` | 20 |
| `own_turn_attacks` | 672 |
| `rush_attacks_on_the_turn_of_play` | 331 |
| `phase_activates_by_leader` | 2,191 |
| `phase_activates_by_character` | 858 |
| `once_per_turn_reused_on_a_later_turn` | 1,451 |
| `fizzled_attacks` | 0 |
| `life_out_losses` | 1,000 |
| `deck_out_losses` | 0 |
| `refresh_phases`, `draw_phases`, `don_phases` | 19,608 each |

No Game is drawn; the longest has 452 Actions (the Step Cap is 1,000 and `longest * 2 < MAX_STEPS`: 904 is below 1,000). *(Amended by ADR-0084: 465 over v7.)* `on_play_fired` rises because four more cards of each deck have an [On Play] ability. Over the Observation Subset (Seeds `0..100`) `life_cards_moved_to_a_hand_unseen` and `life_cards_moved_into_sight` go from 739 to 731; the 1,800 Life cards dealt unseen stay. *(Amended by ADR-0084: 724 over v7.)* The Leader Self-Play Pin, the Golden Game, the Golden Snapshot, the two observed snapshots, the Golden Record and the Golden Observed Steps are re-taken, because the decks, the states and the rules changed; the Golden Game keeps the shape of its script, found again at Seed 161 (37 Actions). *(Amended by ADR-0084: Seed 1324 over v7, 37 Actions.)* `the_leader_games_end_as_they_did_before_the_rename` and its data are removed, as ADR-0081 said a ticket that changes a rule of play does.

**The test time.** The Test-Time Budget of ADR-0080 (185 s of the normalised time) is unchanged. On the development machine (12 threads), `selfplay-time-budget.sh` over the v6 `selfplay` binary measured 92.2 s of wall time at a reference of 21.7 s, **45.5 s normalised**; the reference read 28.2 s before the run and 15.1 s after, so the figure is rough and is not compared with ADR-0081's. The new test with a main deck of 25 is part of the binary. The CI job `selfplay-time-budget` judges the pull request: on its commit `df5665d` it read 85.4 s of wall time at a reference of 6,483 ms, **140.8 s normalised** of 185 s.

**Conflicts, amended in place.** ADR-0014 (the forms of `when`, "only a `draw` can cause a loss" and what can lose at creation), ADR-0069 (`deck_out`, its scripted tests, the figures of the net), ADR-0074 (the block, the counter, the three states, the net's Battle check), ADR-0075 (When K.O.'d, the catalog), ADR-0076 (instance state across a move, the figures of the net) and ADR-0081 (the id `blocked`, v5, the rename test) carry an `Amended by ADR-0083:` line under their titles and a marker where each statement stands. ADR-0016 names no form of `when` and is unchanged. ADR-0012, ADR-0023, ADR-0034 and ADR-0042 are built on and unchanged. The open item of a Fizzling attack stays open (`docs/adr/open-items.md`) *(Amended by ADR-0088: decided since.)*: neither new card can act while the Stack holds an attack, and `fizzled_attacks` stays asserted 0. `rulesets/leader-ruleset/` (the `.yaml`, the catalog, the decks, `leader-ruleset.md` and `conformance.md`), `rulesets/formats.md`, `rulesets/authoring-guide.md` and `CONTEXT.md` (*Win Condition*, *Battle*, *Battle Bonus*, *Blocker*, *Counter*, *Moment*, *Once-per-Turn Ability*, *Given DON!! Cards*, *Golden Game*, *Leader Ruleset*, *Leader Coverage Counts*; new *Block Step* and *K.O.*) state v6.

**Amended phrases.**
- ADR-0014: "only a `draw` can cause a loss"
- ADR-0069: "A draw from an empty deck loses by `deck_out`"
- ADR-0069: "two scripted tests of `crates/tcg-loader/tests/leader_ruleset.rs` cover the rule instead"
- ADR-0074: "before a block it is lost, after it the blocker has it"
- ADR-0074: "not yet blocked (`blocked` of `active` false)"
- ADR-0075: "**When K.O.'d** is `moved: { from: field, to: trash }`"
- ADR-0076: "keeps `ability_used` true in the Trash"
- ADR-0076: "no rule of the ruleset returns a card from the Field to the Hand"

**Out of scope, by design.** Any change to a frozen ruleset; the limit of Characters and Stage cards ([73]) *(Amended by ADR-0084: done in v7.)*; "cannot be K.O.'d" and a choice of the card a counter helps ([75]) *(Amended by ADR-0087: done in v9)*; "up to 1" choices ([83]); conceding ([78]) *(Amended by ADR-0093: done.)*; [On Block] ([80]) *(Amended by ADR-0098: done in v13)*; a K.O., a reset or a "decline the block" of the engine.

**Status**: accepted
