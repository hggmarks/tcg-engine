# Attack keywords: damage card by card, [Unblockable] ends the Block Step, [Rush: Character] limits the target

Amended by ADR-0091: a damage goes to the Damage Area, and [Trigger], out of scope here, is done in v11 (marked where the clauses stand).

Amended by ADR-0089: Event cards, out of scope here, are done in v10 (marked where the clause stands).

Amended by ADR-0088: the open item of a Fizzling attack is decided (marked where the clause stands).

Amended by ADR-0087: the Leader Ruleset is v9, with Lasting Effects; the catalog, the coverage table, the longest Game, the Golden Game's Seed, the deck-out figure and the Observation Subset are re-measured (marked where the clauses stand).

Amends ADR-0069 (a hit moves one Life card, the two kinds of attacker the first Turn gates, and who may be attacked), ADR-0071 (the one `draw` of a winning attack on a Leader), ADR-0074 (what the defender may do and what sets `block_step_over`), ADR-0075 (the alternatives of `attacker` for Rush, the catalog and its out-of-scope "double hit; a hit that trashes the Life card"), ADR-0082 (no Life card in a document of the Human Seat), ADR-0083 (what ends the Block Step, the catalog and the number of the checks of the Leader Games) and ADR-0084 (the version, the coverage table, the longest Game, the Golden Game's Seed, the Observation Subset and its out-of-scope clause naming [74]). Builds on ADR-0024 and ADR-0025 (triggered Card Effects and Player state), ADR-0040 (the Invariants), ADR-0072 (the Draw Count), ADR-0080 (the Conformance Table and the Test-Time Budget) and ADR-0083 (a card that leaves the Character area is a new card). Ticket [74] (#193) of the Phase L roadmap #187. No engine, loader or wire change, no new Event and no Format Version change; the Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v8 (`meta.version: 8`, the catalog's `ruleset_version: 8`). *(Amended by ADR-0087: it is v9 now, `meta.version: 9`.)* It adds four attack keywords: [Double Attack], [Banish], [Unblockable] and [Rush: Character]. All four are written in the YAML alone.

**Damage is taken card by card.** A winning attack on a Leader is one `draw` of 1 card from `life_area`, to `hand`, or to `trash` for an attacker with `banish`. *(Amended by ADR-0091: not to `hand` but to the Damage Area, from which the owner's answer moves it; [Banish] is unchanged.)* An attacker with `double_attack` then makes a second `draw` of 1, under `if` a Life card is left. So the defender is judged once, before the damage: a hit on an empty Life area draws from an empty zone and loses (`life_out`), and a hit of two damage on exactly 1 Life card moves it and the Game goes on. The user took this reading of rule 7-1-4-1-1 of the game we follow (ticket, roadmap #187). Ticket [77], which asks a question on each card, finds one move for each.

**[Unblockable] is an effect, not a field.** The card has a triggered effect `on: { pushed: { action: attack, param: attacker } }` that sets the controller's `block_step_over`, which `block`'s `where` already reads. The attack clears it as it resolves. `block`'s `where` cannot see the attack item on the Stack, so it cannot ask what the attacker is, and a cost's `set_state` takes a literal only and a cost has no `if`, so the attack's cost cannot write the attacker's value either.

**[Rush: Character] is a third alternative of `attacker`, and narrows the target.** `character` gains `rush_character`. `attacker` has an alternative for a Character with it, and the Leader alternative of `target` is split in two: `attacker.recently_played` is false, or `attacker.rush` is true. So `rush` wins when a card has both, and the Rejection of a [Rush: Character] attack on a Leader on the Turn of play is the `target`'s. `leader` gains `rush` (false on all three) and the state `recently_played` (never set), because a `where` reads a ref of the attacker on whichever Card Type it is, and `is_card_type` does not narrow one.

**Refused alternatives.**
- **A `draw` of `count: 2`** would move two cards in one effect. The empty-zone rule would then depend on how many cards the zone holds, and [77] could not stop between the two.
- **A second window, or an attack action, for [Unblockable]:** every matcher on `pushed: { action: attack }` would miss the new action.
- **An expression as a cost's `set_state` value** is a change of the format for one keyword.
- **A 0 or 1 int field** for [Unblockable] puts a number that stands for a bool on every card of the catalog.
- **The target before the attacker** in `attack`'s params, so that the target's `where` were asked of the attacker: it reorders a public Action.

**Two consequences.** A card with [Unblockable] and a [When Attacking] ability has two simultaneous effects, for [84], which lets the Player order them. A rule that switches keywords off ([86]) has to cover the fields and this effect.

**Five Characters.** `mist_adder` (cost 2, power 3000, Counter 2000, [Unblockable]), `cinder_shrike` (3, 4000, 1000, [Banish]), `dune_jackal` (3, 4000, 1000, [Rush: Character]), `twin_boar` (5, 6000, 0, [Double Attack]) and `storm_maw` (6, 7000, 0, [Double Attack] and [Banish]) make thirty-one Characters. *(Amended by ADR-0087: v9 has thirty-nine.)* Both sample decks take 2 of each, but deck B holds no `storm_maw`; each stays at 50.

**The net over v8.** `LeaderUse` gains `double_attack_hits_on_two_or_more_life_cards`, `double_attack_hits_on_exactly_one_life_card`, `life_cards_banished`, `banish_double_attack_hits` (both keywords and 2 or more Life cards), `unblockable_attacks_with_an_active_blocker`, `counters_against_unblockable_attacks` and `rush_character_attacks_on_the_turn_of_play`, each at least 1. A new check, `hit_failure`, holds over every resolved hit on a Leader, computed from the Life cards that the earlier Events leave in the defender's Life area and from the Events of the Pass: the cards moved are the smaller of the damage and the Life cards, to the trash iff the attacker has [Banish], `DrawFromEmptyZone` iff there was no Life card, and each move and draw the defender's; a test shows that a wrong trace makes it fail. The net names [Unblockable] by the definition `mist_adder`, and checks that an attack ends the Block Step exactly when its attacker is that card. One helper runs every check of the Leader Games on a Game, for the Seed Ranges and for the test with a main deck of 25. The comparison of the Observation Subset gains `life_cards_banished_into_sight`. Over the 1,000 pinned Seeds (`LeaderUse`, the Uniform Random Policy, the decks as shipped; asserted whole):

| Count | Over Seeds 0..1000 |
|---|---|
| `character_plays` | 12,256 |
| `character_attacks_character` | 5,162 |
| `character_attacks_leader` | 9,537 |
| `leader_attacks_character` | 3,334 |
| `leader_attacks_leader` | 6,256 |
| `ties` | 3,822 |
| `failed_attacks` | 10,873 |
| `life_cards_moved` | 7,099 |
| `don_given_to_leader` | 24,780 |
| `don_given_to_character` | 40,944 |
| `given_don_decided_attacks` | 3,418 |
| `hosts_with_given_don_defeated` | 4,199 |
| `given_don_returned_at_refresh` | 47,514 |
| `blocks` | 935 |
| `blocks_followed_by_counters` | 363 |
| `counters_that_ended_the_block_step` | 1,101 |
| `counters` | 20,043 |
| `counter_decided_battles` | 4,644 |
| `on_play_fired` | 1,194 |
| `when_attacking_fired_by_leader` | 2,365 |
| `when_attacking_fired_by_character` | 392 |
| `ko_fired_after_a_battle` | 64 |
| `ko_fired_after_an_effect` | 10 |
| `characters_returned_to_the_hand` | 227 |
| `returned_characters_played_again` | 60 |
| `characters_trashed_without_a_ko` | 664 |
| `on_ko_not_woken` | 45 |
| `own_turn_attacks` | 645 |
| `rush_attacks_on_the_turn_of_play` | 311 |
| `phase_activates_by_leader` | 2,054 |
| `phase_activates_by_character` | 819 |
| `once_per_turn_reused_on_a_later_turn` | 1,282 |
| `fizzled_attacks` | 0 |
| `life_out_losses` | 1,000 |
| `deck_out_losses` | 0 |
| `refresh_phases`, `draw_phases`, `don_phases` | 18,364 each |
| `characters_trashed_for_the_limit` | 480 |
| `stage_plays` | 2,274 |
| `stages_replaced` | 816 |
| `phase_activates_by_stage` | 1,260 |
| `stage_modifier_attacks` | 3,366 |
| `double_attack_hits_on_two_or_more_life_cards` | 453 |
| `double_attack_hits_on_exactly_one_life_card` | 145 |
| `life_cards_banished` | 466 |
| `banish_double_attack_hits` | 135 |
| `unblockable_attacks_with_an_active_blocker` | 66 |
| `counters_against_unblockable_attacks` | 429 |
| `rush_character_attacks_on_the_turn_of_play` | 70 |

No Game is drawn; the longest has 389 Actions (the Step Cap is 1,000 and `longest * 2 < MAX_STEPS`: 778 is below 1,000). *(Amended by ADR-0087: 391 over v9, with every count re-measured in its table.)* The test with a main deck of 25 ends 81 of 100 Games by `deck_out`, as before. Over the Observation Subset (Seeds `0..100`) `life_cards_moved_to_a_hand_unseen` and `life_cards_moved_into_sight` go from 724 to 639, the new `life_cards_banished_into_sight` is 132 and the 1,800 Life cards dealt unseen stay. *(Amended by ADR-0087: 721, 721 and 56 over v9; and 67 of 100 end by `deck_out`.)*

The Leader Self-Play Pin, the Golden Game, the Golden Snapshot, the two observed snapshots, the Golden Record and the Golden Observed Steps are re-taken, because the decks, the cards and the version changed. The Golden Game keeps the shape of its script, found again at Seed 624 (40 Actions; it was Seed 1324 and 37). *(Amended by ADR-0087: Seed 1209 over v9, 40 Actions.)* Its attacking Character is `dune_jackal`, given a DON!! card for each attack on a Leader, since deck A holds no Character of cost 3 or less with the power the script needs.

One test of `tcg-wasm` held a claim that was too narrow since [Banish]: that no Life card is in a document of the Human Seat. A banished one is in the trash, which is public. The check now allows exactly that move, of a `cinder_shrike` or `storm_maw` hit, and asserts that it happens. *(Amended by ADR-0091: and, since v11, the Human Seat's own damaged Life card.)*

**The test time.** The Test-Time Budget of ADR-0080 (185 s of the normalised time) is unchanged. On the development machine (12 threads), `selfplay-time-budget.sh` over the v8 `selfplay` binary measured 143.7 s of wall time at a reference of 30.2 s, **50.9 s normalised** (v7 had measured 60.6 s). The new counts and `hit_failure` are read from the records and traces already walked, with no replay. The CI job `selfplay-time-budget` judges the pull request.

**Conflicts, amended in place.** ADR-0069, ADR-0071, ADR-0074, ADR-0075, ADR-0082, ADR-0083 and ADR-0084 carry an `Amended by ADR-0085:` line under their titles and a marker where each statement stands. ADR-0076 states no rule of a hit, a block or a Rush and is unchanged. The open item of a Fizzling attack stays open (`docs/adr/open-items.md`) *(Amended by ADR-0088: decided since.)*: the [Unblockable] effect only sets a state, and the second Life card moves as the attack resolves, so no bound card can leave while the window is open. `rulesets/leader-ruleset/` (the `.yaml`, the catalog, the decks, `leader-ruleset.md` and `conformance.md`), `rulesets/formats.md` and `CONTEXT.md` (*Leader Ruleset*, *Life Area*, *Life Card*, *Block Step*, *Blocker*, *Rush*, *Golden Game*, *Leader Coverage Counts*, *Observation Coverage Counts*; new *Double Attack*, *Banish*, *Unblockable* and *Rush: Character*) state v8.

**Amended phrases.**
- ADR-0069: "a Life card moved to its owner's hand, or, with the Life Zone empty"
- ADR-0071: "makes the defender of a winning attack on a Leader draw a Life card"
- ADR-0074: "the block's cost and the counter's cost set"
- ADR-0075: "two alternatives instead of one for a creature"
- ADR-0075: "double hit; a hit that trashes the Life card"
- ADR-0082: "no Life card and no card of the opponent's Hand"
- ADR-0083: "a defender who does neither still has the Block Step"
- ADR-0083: "`pyre_keeper`'s draw included. The catalog has twenty-six Characters"
- ADR-0083: "the checks of the Leader Games are four"
- ADR-0084: "found again at Seed 1324"
- ADR-0084: "go from 731 to 724"
- ADR-0084: "attack keywords ([74])"

**Out of scope, by design.** [Trigger] ([77]) *(Amended by ADR-0091: done in v11.)*; durations, gained keywords and prohibitions ([75]) *(Amended by ADR-0087: durations and prohibitions are done in v9; gained keywords stay out)*; Event cards ([76]) *(Amended by ADR-0089: done in v10.)*; the Player's order of simultaneous effects ([84]); switching keywords off ([86]); a shipped Leader with a keyword; any change to a frozen ruleset.

**Status**: accepted
