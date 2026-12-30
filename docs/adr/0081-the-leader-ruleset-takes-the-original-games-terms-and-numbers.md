# The Leader Ruleset takes the original game's terms and numbers

Amended by ADR-0091: `given_don_power` is read by a power threshold too (marked where the clause stands).

Amended by ADR-0087: the Leader Ruleset is v9: `battle_bonus` is gone and the Refresh Phase begins by ending effects (marked where the clauses stand).

Amended by ADR-0083: the Leader Ruleset is v6: `blocked` is `block_step_over` and the test of the rename is removed (marked where the clauses stand).

Amended by ADR-0082: the check page plays the Leader Ruleset, which its out-of-scope left to [71] (marked where the clause stands).

Amends ADR-0069 (the *original names* rule and the Start phase of the Leader Ruleset), ADR-0070 and ADR-0071 (the Life zone their `draw`s of the Leader Ruleset name), ADR-0072 (the zones and the count of the return of a Host's cards), ADR-0073 (+1 power per card, the `boosts` model and the return in the Start phase), ADR-0074 (the attack comparison, the Counter Values and the size of the powers), ADR-0075 (the Active Zones, the matchers, the threshold of `ash_viper`, the +1 modifiers and the names of the counts) and ADR-0076 (the ids, the numbers of the v4 abilities and the names of the counts). Builds on ADR-0070 (the Setup Count), ADR-0072 (the Draw Count), ADR-0080 (the Conformance Table and the Test-Time Budget). Ticket [70] (#189) of the Phase L roadmap #187. No engine, loader or wire change, no new Event; the Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v5 (`meta.version: 5`, the catalog's `ruleset_version: 5`). It takes the terms and the numbers of the game it follows; the card names stay our own, and no card name, character name or text of that game enters the repository. This replaces *written under original names* and the Start phase of ADR-0069. *(Amended by ADR-0083: it is v6 now, which changes four rules of play.)* Only names, numbers and the split of the phases change: **no rule of play changes**. The ruleset keeps its name and `meta.id: leader`.

**The ids.** The order in which zones, card types, params, alternatives, actions, inputs, catalog cards and deck entries are declared is unchanged, since it drives the Listing Order and what a Seed deals.

| Kind | v4 | v5 |
|---|---|---|
| zones | `field`, `leader_zone`, `life`, `mana_deck`, `mana_zone`, `boost_zone` | `character_area`, `leader_area`, `life_area`, `don_deck`, `cost_area`, `given_don` |
| card types | `creature`, `mana` | `character`, `don` |
| actions | `play_creature`, `boost` | `play_character`, `give_don` |
| input and card | `mana_deck`, `mana` | `don_deck`, `don` |
| instance state | `boosts` | `given_don_count`, and the new `given_don_power` |
| phases | `start` | `refresh`, `draw`, `don` |

`deck`, `hand`, `trash`, `leader`, `attack`, `block`, `counter`, `pass_turn`, `tapped`, `recently_played`, `ability_used`, `attacking`, `blocked`, `battle_bonus`, `first_turn_over`, `blocker`, `rush`, the window `battle`, `life_out` and `deck_out` stay. *(Amended by ADR-0083: v6 renames `blocked` to `block_step_over`.)* *(Amended by ADR-0087: `battle_bonus` is gone in v9.)* In prose: DON!! card, DON!! deck, cost area, give a DON!! card, given DON!! cards, Character area, Leader area, Life area, Refresh, Draw, DON!!, Main and End Phase, [On Play], [When Attacking], [On K.O.], [Your Turn], [Activate: Main], [Once Per Turn], [Rush] and [Blocker]. **`tapped` means rested**, and a card whose `tapped` is false is active; the engine's terms stay Tap and Untap. The game's *Event card* and its *[Trigger]* are always written so: **Event** and **Trigger** keep their engine meaning (`CONTEXT.md`).

**The scale.** Every Leader's and Character's `power` and every `counter` are multiplied by 1,000, and so are the numbers compared with or added to a power: the threshold of `ash_viper` (3 to 3000) and the `modify.amount` of `oracle_brisel` and `banner_squire` (1 to 1000). A cost, a `life`, a number of cards in a Hand, a number of cards drawn or rested and `given_don_count` are not powers and stay.

**Two Host states, and no `mul`.** A given DON!! card adds 1,000 to the attack comparison. The expression language has `add` and `sub` and no multiplication, so a Host keeps two int states, both init 0: `given_don_count` (the `boosts` of v4, read by the Draw Count that returns the cards) and `given_don_power` (what the comparison adds) *(Amended by ADR-0091: a power threshold reads it too, the [Trigger] of `reef_lancer`.)*. `give_don` adds 1 to the first and 1,000 to the second. Everything that resets one resets the other right after it: the Refresh Phase (the Character area, then the Leader area), a Character K.O.'d by an attack and one K.O.'d by `ash_viper`. `given_don_power` could be calculated from the count, so this is a deliberate exception to *derived values are calculated, not duplicated as mutable state*; a `mul` would be an engine addition, and the roadmap #187 adds to the engine only what the YAML proves it cannot say, which a second state does say. The exception is held by an Invariant of the net, `given_don_power == 1000 * given_don_count` on every Leader and Character, wherever it is, next to the one of ADR-0073 (the cards of `given_don` against the sum of the Hosts' counts), at the end of every self-play Game and after every step of the Golden Game.

**The phase split.** The Start phase of v4 is three automatic phases, running the same steps in the same order: `refresh` (return the given DON!! cards, reset the Host states, untap, clear `recently_played`) *(Amended by ADR-0087: v9's `refresh` first ends the `own_next_turn` effects, and its untap skips a card under `become_active`)*, `draw` (nothing on the Game's first Turn, else draw 1) and `don` (on the Game's first Turn move 1 DON!! card, else 2). Each Turn has two more `PhaseBegan` Events, and no Player decides in any of them.

**The proof that no rule changed.** Over the 1,000 pinned Seeds, the winner, the loss reason and the number of Actions of every Game are those of v4: the FNV-1a of one line for each Game was taken on v4 before the change (commit `804da1c`) and is `30ee3e6dde1a46de` after it, with 399 wins for seat 0 and 601 for seat 1, 1,000 losses by `life_out`, 216,801 Actions and a longest Game of 449. `the_leader_games_end_as_they_did_before_the_rename` asserts it; a later ticket that changes a rule of play removes that test with its reason. *(Amended by ADR-0083: v6 changes rules of play, so the test and its data are removed; the figures of this paragraph are v5's.)* Every coverage count of ADR-0076 is unchanged under its new name (`character_plays`, `character_attacks_character`, `character_attacks_leader`, `leader_attacks_character`, `don_given_to_leader`, `don_given_to_character`, `given_don_decided_attacks`, `hosts_with_given_don_defeated`, `given_don_returned_at_refresh`, `when_attacking_fired_by_character`, `phase_activates_by_character`), and `refresh_phases`, `draw_phases` and `don_phases` are added, 19,597 each, the number of Start phases of v4. The Observation Subset's 1,800, 739 and 739 are unchanged. The Golden Game `leader-life-out` keeps Seed 19 and its 37 Actions, by the new ids. The Leader Self-Play Pin, the Golden Snapshot, the two observed snapshots, the Golden Record and the Golden Observed Steps are re-taken, because the ids, the numbers and the Events changed.

**The test time.** The Test-Time Budget of ADR-0080 holds and is unchanged. On the development machine (12 threads), `selfplay-time-budget.sh` over the v5 `selfplay` binary read 162.7 s of wall time at a reference of 27.6 s, **63 s normalised** against the budget of 185 s. The machine's reference times swung between 22.5 and 32.7 s in that run, so the figure is rough; at the 18 s that ADR-0080 gives for 12 copies here it would be 97 s. Run one after the other with 16 test threads, the v4 binary and the v5 binary took 132.2 and 139.1 s in one pair and 154.8 and 157.5 s in another, so v5 costs 2 to 5% more wall time: each Turn begins three phases where it began one. The CI job `selfplay-time-budget` judges the pull request: on its commit `ca61099` it read 80.2 s at a reference of 6,291 ms, **136.4 s normalised** of 185 s (AMD EPYC 9V45).

**Conflicts, amended in place.** ADR-0069, ADR-0070, ADR-0071, ADR-0072, ADR-0073, ADR-0074, ADR-0075 and ADR-0076 carry an `Amended by ADR-0081:` line under their titles and a marker where each statement stands: their terms and numbers are those of v0 to v4, and the Leader Ruleset's are now those of this ADR. ADR-0080 names no term or number this changes. `rulesets/leader-ruleset/` (the `.yaml`, the catalog, the decks, `leader-ruleset.md` and `conformance.md`), `rulesets/formats.md` (the Leader paragraph) and `CONTEXT.md` state v5 and are updated or marked. The Duel Ruleset's *original names* (ADR-0041) are its own and unchanged.

**Amended phrases.**
- ADR-0069: "written under original names"
- ADR-0069: "A Turn is Start (untap the Active Player's mana, field and Leader"
- ADR-0069: "A draw from the deck is made only by the Start phase of an `end_turn` transition"
- ADR-0069: "the Start phase of Turn 2 draws from the empty deck"
- ADR-0070: "`draw: { player: each, from: deck, to: life, count: { ref: leader.life } }`"
- ADR-0071: "`draw: { player: opponent, from: life, to: hand, count: 1 }`"
- ADR-0072: "count: { ref: target.boosts }"
- ADR-0073: "+1 power during its owner's Turn only"
- ADR-0073: "The Start phase begins with three steps"
- ADR-0073: "N is 1, with no catalog field"
- ADR-0074: "powers are at most 8 and counters at most 2"
- ADR-0074: "cost 1 or 2: 2; cost 3 or 4: 1; cost 5 or 6: 0"
- ADR-0075: "the ruleset's Active Zones are `leader_zone` and `field`"
- ADR-0075: "chooses an opponent's creature of power 3 or less"
- ADR-0076: "`tap: { zone: mana_zone, count: 2 }`"

**Out of scope, by design.** Any rule change; new cards; renaming anything in the engine, the loader or a frozen ruleset; the check page and `tcg-wasm` ([71]) *(Amended by ADR-0082: done: the check page and tests of `tcg-wasm` play the Leader Ruleset, with no change of its sources)*; deck defeat, K.O. and the order of block and counter ([72]) *(Amended by ADR-0083: done.)*; any new expression operator, `mul` included.

**Status**: accepted
