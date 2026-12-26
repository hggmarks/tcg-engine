# Boosting with mana: a host count and a Boost Zone

Amended by ADR-0080: the budget and what a run over it requires (marked where the clauses stand).

Amended by ADR-0076: the Leader Ruleset is v4, with activated abilities used in Main, which finishes the creature-abilities item of its out-of-scope list (marked where the clause stands).

Amended by ADR-0075: the Leader Ruleset is v3, with creature abilities and several Active Zones; the longest Game and the table are re-measured over v3 (marked where the clauses stand).

Amended by ADR-0074: the Leader Ruleset is v2, whose attack resolves in the defender's Pass and compares the boosted power with the target's `power` plus the Battle Bonus; the Golden Game, the coverage table, the longest Game and the Observation Subset are re-measured over v2 (marked where each stands).

Amends ADR-0069 (the rules of v0, its coverage table, the length of its longest Game and its Golden Game are those of `meta.version: 0`). Builds on ADR-0072 (the Draw Count), ADR-0071 (`draw` for the opponent in an effect), ADR-0070 (the Setup Count), ADR-0043 (Amounts and comparisons are Expressions), ADR-0058 (the Test-Time Budget) and ADR-0053 (the Observation Subset). Ticket [64] (#167) of the Phase K roadmap #164. No Event, no wire shape and no observation changes; the Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v1 (`meta.version: 1`, the catalog's `ruleset_version: 1`) *(Amended by ADR-0074: v2, `meta.version: 2` and `ruleset_version: 2`, adds blockers and counters)*: a Player may **boost**. In Main, the Active Player moves one untapped mana card of their Mana Zone to their **Boost Zone** and counts it on a **Host**, their Leader or one of their creatures on the Field, one card per Action and any number of times. Each attached card gives its Host **+1 power during its owner's Turn only**. At the owner's Start every attached card goes back to their Mana Zone and is untapped with the rest; when a Host is defeated, as many cards as its count go back to its owner's Mana Zone tapped. Every power comparison of an attack reads the boosted power.

**The model, in the YAML alone.** No engine concept is added for the rule itself: a count on the Host, a zone for the cards, and the comparison read.
- The zone `boost_zone` (`visibility: public`, `ordered: true`; its top is its last card) and the instance state `boosts` (`int`, init 0) on `leader` and `creature`.
- The action `boost` in Main (`actions: [play_creature, boost, attack, pass_turn]`): params `card` (a `mana` card of `mana_zone`) and `host` (`one_of` a `leader` of `leader_zone` and a `creature` of `field`, both the acting Player's); cost `tap: { card: { ref: card } }`; effects `move` the card to `boost_zone` and `add_state` 1 to the Host's `boosts`.
- The Start phase begins with three steps, before the `untap`: `move: { player: active, from: boost_zone, to: mana_zone, count: 10, position: top }`, then `set_state` of `boosts` to 0 on `field` and on `leader_zone`, so the returned cards are untapped by the untap that follows.
- `attack` reads `gte: [{ add: [{ ref: attacker.power }, { ref: attacker.boosts }] }, { ref: target.power }]` in both branches, the only power read of the ruleset *(Amended by ADR-0074: v2's right side is `{ add: [{ ref: target.power }, { ref: player.battle_bonus, player: active }] }`, and the attack resolves in the defender's Pass)*. The attacker's owner is always the Active Player and the target's never is, so this is exactly "+1 during its owner's Turn only", and the target's `boosts` are not added.
- A defeated creature runs, before its `move` to the trash, `draw: { player: opponent, from: boost_zone, to: mana_zone, count: { ref: target.boosts } }` (ADR-0072) and `set_state` of its `boosts` to 0: a `move` keeps the instance state, so the reset comes first. The returned cards were tapped by the cost and land tapped.
- The Boost Zone's count is the sum of the `boosts` of the Player's Leader and creatures on the Field; the net checks it.

**N is 1, with no catalog field.** Powers are 1 to 8 and the language has no multiplication, so a per-card boost value would need a field the comparison cannot multiply by the count. `+1` per card is `add` of the count.

**Why no Field Modifier, and ADR-0024 and ADR-0025 are not amended.** A Field Modifier adds to a field of the card it reaches while its carrying card is in the single Active Zone. The Leader is in `leader_zone`, outside the Active Zone until [66], and every catalog card would have to carry the modifier. `modify.amount` therefore stays an unquoted integer: ADR-0024 (what a Field Modifier is), ADR-0025 and the rest of the *Field Modifier* and *Derived Read* entries of `CONTEXT.md` are unchanged and need no marker. The boost is read where the rule needs it, in the attack comparison.

**The Start return is a literal count of 10, with a guard.** The automatic `move` takes a literal `count` and moves the cards there are, so 10, the size of the `mana_deck` input, is the most a Boost Zone can hold. No Expression count stands in an automatic or setup step (ADR-0070, ADR-0072). The test `the_start_return_moves_as_many_cards_as_the_mana_deck_holds` reads the definition and fails if the count is below the input's size, so a change of the mana deck cannot strand cards in the Boost Zone silently.

**Rejections.** `boost` is refused with a typed error and the GameState unchanged: a tapped mana card `CardAlreadyTapped`, a mana card of the opponent `NotCardOwner`, a card that is not in `mana_zone` (the Boost Zone, the Mana Deck) `CardNotInZone`, a Host that is the opponent's, a creature in the Hand or a mana card `NoAlternativeMatched { param: host }` (the param has two alternatives), a Player who is not the Active Player `NotDecidingPlayer`. `boost` is listed by Main only.

**The net over v1** (the checks of ADR-0069, extended). `LeaderUse` gains `boosts_onto_leader`, `boosts_onto_creature`, `boost_decided_attacks` (a won `attack` whose attacker's base power is below its target's and whose boosted power is not), `boosted_hosts_defeated` (an `attack` that defeated a creature whose `boosts` was above 0) and `boosted_cards_returned_at_start` (each `CardMoved` from the Boost Zone to the Mana Zone in a `pass_turn`), each asserted at least 1; `ties` and `failed_attacks` compare the boosted power, tracked from the `boosts` state Events. At the end of every self-play Game, and after every step of the Golden Game, each Player's Boost Zone holds as many cards as their Hosts' `boosts` add up to. The Golden Game `leader-life-out` is re-found by a search (Seed 0, 21 Actions *(Amended by ADR-0074: v2's script is Seed 0, 36 Actions, with a block and a counter)* *(Amended by ADR-0075: v3's script is Seed 19, 36 Actions)* *(Amended by ADR-0076: v4's script is Seed 19, 37 Actions)*): seat 0's Leader, boosted once, beats seat 1's boosted `ember_ox` (5 + 1 against 6), which is tapped, returns its card tapped, and the Start of Turn 9 returns the card that boosted the Leader; seat 0 then empties seat 1's Life Zone and seat 1 loses by `life_out`. The pin, the Golden Snapshot, the observed snapshots, the Golden Record and the 22 Golden Observed Steps per Player are re-taken *(Amended by ADR-0074: 37 over v2)* *(Amended by ADR-0076: 38 over v4)*.

**Coverage, counted over the 1,000 pinned Seeds** *(Amended by ADR-0075: re-measured over v1 here, over v2 in ADR-0074 and over v3 in ADR-0075)* (`LeaderUse`, the Uniform Random Policy, the decks as shipped; asserted whole):

| Count | Defined as | Over Seeds 0..1000 |
|---|---|---|
| `creature_plays` | each `play_creature` Action | 14,356 |
| `creature_attacks_creature` | each `attack` by a creature on a creature | 5,405 |
| `creature_attacks_leader` | each `attack` by a creature on a Leader | 8,833 |
| `leader_attacks_creature` | each `attack` by a Leader on a creature | 2,447 |
| `leader_attacks_leader` | each `attack` by a Leader on a Leader | 4,617 |
| `ties` | each `attack` whose boosted power equals its target's power | 4,833 |
| `failed_attacks` | each `attack` whose boosted power is below its target's power | 6,919 |
| `life_cards_moved` | each `CardMoved` from the Life Zone | 7,355 |
| `boosts_onto_leader` | each `boost` Action on a Leader | 13,208 |
| `boosts_onto_creature` | each `boost` Action on a creature | 29,869 |
| `boost_decided_attacks` | each `attack` a boost turned from a loss into a win | 2,216 |
| `boosted_hosts_defeated` | each `attack` that defeated a creature with `boosts` above 0 | 4,078 |
| `boosted_cards_returned_at_start` | each `CardMoved` from the Boost Zone to the Mana Zone in a `pass_turn` | 27,379 |
| `life_out_losses` | Games with one Loss, for `life_out` | 1,000 |
| `deck_out_losses` | Games with one Loss, for `deck_out` | 0 |

Every count but the last is at least 1. No Game is drawn; the longest has 239 Actions *(Amended by ADR-0074: 394 over v2, with every count re-measured in its table)* *(Amended by ADR-0075: 423 over v3, in ADR-0075's table)* *(Amended by ADR-0076: 449 over v4, in ADR-0076's table)* (the Step Cap is 1,000 and the test asserts `longest * 2 < MAX_STEPS`: 478 is below 1,000). The Uniform Random Policy boosts often, so Games are about 50% longer than v0's and plays and attacks are fewer: a Player spends mana on boosts. `deck_out` still does not happen under the policy, for the reason of ADR-0069, and the two scripted tests cover it. Over the Observation Subset (Seeds `0..100`) `LeaderObservationCoverage` is 1,800 `life_cards_dealt_unseen` and 730 each of `life_cards_moved_to_a_hand_unseen` and `life_cards_moved_into_sight` *(Amended by ADR-0074: 699 each over v2)* *(Amended by ADR-0076: 739 each over v4)*.

**The test time.** Measured as in ADR-0058: warm, twice, the minimum kept, `cargo test -p tcg-selfplay --test selfplay` on the development machine, which also runs other sessions: 122.3 s and 128.7 s, the minimum **122.3 s**, against **122.9 s** after ADR-0069's v0 net. The longer Games cost about what the fewer plays and attacks saved, so the **Test-Time Budget stays 145 s** *(Amended by ADR-0074: raised to 175 s over v2)* *(Amended by ADR-0080: it is 185 s of the time normalised by the Reference Workload)* (`crates/tcg-selfplay/tests/selfplay-time-budget.txt`); ADR-0058 and ADR-0069 are not amended for it. The CI job `selfplay-time-budget` measured **85 s** on 620d892 and **131 s** on 70a70c8 (both this ticket's pull request, against 145 s). Over runs on unchanged code the job's measure spans 67 to 92 s on `main` (67, 82 and 92 s on three runs, the 82 s one against the old 125 s budget) and 59 to 91 s on ticket [63]'s pull requests (v0: 59, 72 and 91 s), so a jump of 46 s between two commits of the same ticket is within the noise of the shared runner and no cost of the code. The budget is not raised for it, and a run over 145 s is answered by raising the budget by an ADR (ADR-0058), not by re-running the job. *(Amended by ADR-0080: or by making the tests cheaper.)*

**Conflicts, amended in place.** ADR-0069 (the *rules of v0*: "Main (`play_creature`, `attack`, `pass_turn`)"; the *Leader Ruleset* `meta.id: leader`, `meta.version: 0`; the *Golden Game*: "Seed 197, 16 Actions"; the script's "seat 1's Leader hits seat 0's twice" and "17 steps per Player"; the coverage table, "the longest has 156 Actions" and "Games of at most 156 Actions"; the 701 and 701 of the Observation Subset, now 730 and 730) carries an `Amended by ADR-0073:` line under its title and a marker where each stands: v0 is the rules of that ticket, and the table and the Game are re-measured over v1 here. ADR-0071 (the `draw` for the opponent is the one of the Leader hit) and ADR-0072 (the Draw Count) are built on, not amended. `rulesets/leader-ruleset/leader-ruleset.md` (*Boosting*, *Boost*, *Zones*, *Cards*, *Turn*, *Attack*, *Glossary*), `rulesets/formats.md` (the Leader paragraph) and `CONTEXT.md` (*Leader Ruleset*, *Leader Coverage Counts*; new *Boost*, *Boost Zone*, *Host*, *Boosted Power*) state v1 and are updated or marked.

**Amended phrases.**
- ADR-0069: "`meta.id: leader`, `meta.version: 0`"
- ADR-0069: "Main (`play_creature`, `attack`, `pass_turn`)"
- ADR-0069: "Seed 197, 16 Actions"
- ADR-0069: "the longest has 156 Actions"
- ADR-0069: "17 steps per Player"
- ADR-0069: "seat 1's Leader hits seat 0's twice"
- ADR-0069: "701 `life_cards_moved_to_a_hand_unseen` and 701 `life_cards_moved_into_sight`"
- ADR-0069: "Games of at most 156 Actions"

**Out of scope, by design.** Blockers and the counter step ([65]) *(Amended by ADR-0074: done in v2)*; creature abilities ([66], [67]) *(Amended by ADR-0075: [66] is done in v3)* *(Amended by ADR-0076: [67] is done in v4)*; boosting in the opponent's Turn; moving attached cards between hosts; a boost Field Modifier or an Expression `modify.amount`; multiplication; Expression counts in setup or automatic steps; several Active Zones *(Amended by ADR-0075: done in v3)*; and a rule that says which attached card belongs to which Host.

**Status**: accepted
