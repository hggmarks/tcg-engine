# Phase Activates: activated abilities in an action phase, and once per Turn

Amended by ADR-0100: a [Once Per Turn] DON!! -X ability is refused a second time by the `where` of an action (marked where the clause stands).

Amended by ADR-0098: the Leader Ruleset is v13: the End Phase clears `ability_used` for both Players (marked where the clause stands).

Amended by ADR-0089: the Leader Ruleset is v10, in which an attack can Fizzle (marked where the clauses stand).

Amended by ADR-0088: the open item of a Fizzling attack is decided (marked where the clause stands).

Amended by ADR-0087: `rune_scribe` sets itself active only if it can be made active (marked where the clause stands).

Amended by ADR-0084: the Leader Ruleset is v7, in which a Stage has an activated ability too (marked where the clauses stand).

Amended by ADR-0083: a Character that leaves the Character area has its states reset, and the coverage table and the longest Game are re-measured over v6 (marked where the clauses stand).

Amended by ADR-0081: the Leader Ruleset is v5: the ids, the numbers of the v4 abilities and the names of the counts are those of ADR-0081 (marked where the clauses stand).

Amended by ADR-0080: the Test-Time Budget is 185 s of a normalised time (marked where the clause stands).

Amends ADR-0038 (an activated ability is usable only inside an open window and is always pushed, the check that rejects an Activate with no window open, the Legal Actions of an action phase and the out-of-scope clause), ADR-0075 (the Leader Ruleset is v3: its out-of-scope clause names [67], and its catalog, decks, Golden Game, net and test time are those of v3), ADR-0015 and ADR-0016 (the `count` of a `tap` cost takes only a ref), ADR-0018 (the Listing Order and how a phase lists its actions: the Phase Activates come after them), ADR-0023 (the triggers of an Activate are scanned after `ItemPushed`), ADR-0030 (the Activate is listed for the Player with Priority), ADR-0024 (a cost's `tap.count` is read directly), ADR-0069, ADR-0073 and ADR-0074 (their out-of-scope clauses name [67], and the Golden Game, the longest Game and the Observation Subset they restate are those of v3). Builds on ADR-0037 (the Stack and the Response Window), ADR-0041 (Player state), ADR-0051 (the Ability Condition, Reveal on Activate), ADR-0053 (the Observation Subset), ADR-0058 (the Test-Time Budget), ADR-0072 (the Draw Count) and ADR-0075 (the Active Zones, the pushed trigger). Ticket [67] (#170) of the Phase K roadmap #164. The Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v4 (`meta.version: 4`, the catalog's `ruleset_version: 4`): in Main the Active Player uses an activated ability of their Leader or of a creature of theirs on the Field, outside any window, with the cost steps that exist, and an ability may be used once per Turn. *(Amended by ADR-0081: creatures are Characters and the Field is the Character area.)* *(Amended by ADR-0084: in v7 the ability may be that of their Stage, in the Stage area.)* It widens `Action::Activate` and adds no engine variant: the Action's fields, its Wire Format, its Game Record entry, its Observed Action and Taken Action and `translate_action` are the types of ADR-0038, unchanged. No Event is added.

**The Phase Activate.** An action phase may say `abilities: true` (`PhaseDraft::abilities`, `Phase::abilities()`, an unquoted bool, default false, read by the loader like a window's). A **Phase Activate** is an `Activate` taken by the Active Player while no window is open and the Stack is empty, in the current action phase if it has `abilities: true`. It **resolves at once, never on the Stack**, as a Declared Action that opens no window does: a face-down card turns face-up first (Reveal on Activate, ADR-0051), the costs are paid in order with `self` bound, then the `do` runs with `self` bound (`action_effects::run`), then the Trigger Resolution scans every Event, then the win conditions run. There is no `ItemPushed`, no `ItemResolved`, no Priority and no Fizzle: a cost that moved `self` does not stop the `do`, and `self` stays bound to the card whatever zone it is in. The path of an Activate in an open window is the code and the Events of ADR-0038, byte for byte.

**The checks, in order.** `GameOver`, `UnknownPlayer`, `NotDecidingPlayer` and `ActivateWhileDecisionPending` as before. Then the place: a window is open and its declaration lacks `abilities` is `AbilitiesNotInWindow { window }`; no window is open, the Stack is empty and the current phase has `abilities: true` is a Phase Activate and the checks go on; anything else is `ActivateWithoutWindow`. A non-empty Stack with no window open cannot happen, and it stays `ActivateWithoutWindow`, never a panic. Then `UnknownCard`, `NotAnActivatedAbility`, `NotCardOwner`, `CardNotInZone { zone: <first Active Zone> }`, `AbilityConditionNotMet`, `NoCardBelow` (always, for an Ability Param, in a Phase Activate: the Stack is empty) and the costs. `ActivateWithoutWindow`'s message is unchanged; its doc comment says what it covers now. `Rejection` gains no variant, and a rejection changes nothing and has no Events.

**The Legal Actions.** With no decision pending, no window open and an empty Stack, a Player lists the current phase's Declared Actions, as before, **then**, if the phase has `abilities: true`, the Activates of the Active Player's cards in any Active Zone, in ascending Card Instance Id and then Ability Index, each `consider`ed through `transition`, so the listing is exactly what is accepted (ADR-0018): an ability that is used up, an ability whose cost taps its own card while that card is tapped (`tinker_mole`) and an ability whose cost cannot be paid are not listed. The same loop lists the window's Activates, with `actor` and `abilities` read from the phase.

**Load checks.** `abilities: true` on an automatic phase is `AbilitiesInAutomaticPhase`, at `turn.phases[<id>].abilities`. On an action phase, in a ruleset with no Active Zone it is `AbilitiesWithoutActiveZone`, and with an Active Zone that is not `public` it is `AbilitiesActiveZoneNotPublic { zone }`, the first one declared that is not; both are the errors of a window, at the same path with the phase's key, checked after the Active Zones and after the windows. A Phase Activate pushes nothing, so the Stack does not need a public Active Zone, but `TakenAction::Activate` carries a plain Observed Card, which a Viewer sees only if the card is in a public zone, and the check of ADR-0038 guarantees it (a hand would hide it from the opponent). Reusing the errors keeps the rule in one place.

**Once per Turn is the ruleset's, not the engine's.** The Leader and the creature card types gain the bool instance state `ability_used` (init false). An ability that may be used once per Turn has `if: { eq: [ { ref: self.ability_used }, false ] }` and a `do` that starts with `set_state: { card: { ref: self }, state: ability_used, value: true }`; the End phase sets `ability_used` to false for the Active Player's cards in the Leader Zone and in the Field (two `set_state` steps) *(Amended by ADR-0081: the zones are `leader_area` and `character_area`.)*, so the ability is usable again on its controller's next Turn. *(Amended by ADR-0098: in v13 the End Phase does it for both Players, so the ability is usable again in the next Turn)* A second use in a Turn is `AbilityConditionNotMet { card, ability }`. It is exact because a Phase Activate's `do` runs in the transition that checks the `if`. In a window the `do` runs after a Pass, so a once-per-Turn ability in a window would need the state set by the cost, a card-state cost step; it is not built, and nothing needs it. There is no engine `once_per_turn` flag: the Ruleset owns rules (CLAUDE.md), and the state, the condition and the clearing are data a ruleset already has. A mole that taps itself as its cost needs no `ability_used`: its tap limits it. Instance state is not reset by a move between zones (the `CardMoved` Event changes no state), so a creature that died after using its ability keeps `ability_used` true in the Trash; nothing reads it there, and no rule of the ruleset returns a card from the Field to the Hand. *(Amended by ADR-0083: every effect that takes a Character out of the Character area resets its states before the move, so `ability_used` is false where it arrives, and `harbor_crane` returns a Character to the hand.)* *(Amended by ADR-0100: an ability whose cost is DON!! -X is no activated one: it is a Named Card Effect that the action `use_don_minus` runs, the `where` of the action reads `ability_used`, and the first step of the `do` of one that is [Once Per Turn] sets it.)*

**A literal `count` for `tap`.** The cost step `tap: { zone, count }` took `count` as a ref to a card's int (`{ ref: card.cost }`) and refused a literal (`rulesets/formats.md`, "a literal is not accepted yet"), so "tap 2 mana" could not be written for a Leader, which has no `cost`. `count` is now a **Tap Count**, as the `count` of a `draw` is a Draw Count (ADR-0072): an int Expression read when the cost is paid, so an unquoted integer, `{ ref: card.cost }`, `add`, `sub` and `count: { zone, player }` are accepted. `Cost::Tap.count` is a `TapCount` (a newtype over an `Expression`, `expression()`, exported like `DrawCount`) in place of a `ValueRef`, and `CostDraft::Tap.count` is an `ExpressionDraft` in place of a `RefDraft`; the loader reads it with the Expression visitor. The rules are the Draw Count's: an int literal below 1 is `InvalidCount` at `...cost[i].tap.count` (checked after `zone`, before the `tapped` state check), a non-int is `ExpressionTypeMismatch { expected: Int, found }`, a value of 0 at run time taps nothing, and a negative value refuses the Action with `Rejection::NegativeCount { value }`, the GameState unchanged. `{ ref: card.cost }` reads the same value as before (the same `ReadMode::Derived` read), so every shipped ruleset text, catalog, deck and pin of the frozen rulesets is unchanged. What changes is the load error of a wrong ref in a tap count: a text or bool ref is `ExpressionTypeMismatch` at `tap.count` where it was `ReferenceTypeMismatch`, and a bare card ref is `CardRefNotAValue` (the check of every Expression), which `crates/tcg-loader/tests/play_creature.rs` pins. The costs of an action and of an activated ability share it. A literal count was the alternative of a `Cost::TapFixed` variant, refused as a second way to say the same thing.

**The Leader Ruleset v4.** `main` has `abilities: true`; `battle` and every other phase do not. The catalog adds a Leader and two creatures, so it has three Leaders and twenty-four creatures: `keeper_odran` (power 5, life 5; once per Turn, cost `tap: { zone: mana_zone, count: 2 }`, draws a card for its controller), `tinker_mole` (cost 2, power 1, counter 2; cost `tap: { card: { ref: self } }`, moves a card from the Mana Deck to the Mana Zone, limited by its tap) and `rune_scribe` (cost 3, power 3, counter 1; once per Turn, cost `tap: { zone: mana_zone, count: 1 }`, untaps itself, so it may attack again *(Amended by ADR-0087: in v9 only if it can be made active; the cost is paid all the same)*). *(Amended by ADR-0081: in v5 the powers are 5000, 1000 and 3000 and the Counter Values 2000 and 1000, the costs rest cards of `cost_area` and the mole moves a card from `don_deck` to `cost_area`; `tap: { zone: mana_zone, count: 2 }` is `tap: { zone: cost_area, count: 2 }`.)* Deck B's Leader is `keeper_odran` (`oracle_brisel` stays in the catalog and its tests; its own-Turn bonus stays covered by `banner_squire`; life 5 keeps the Life counts), and each deck swaps two `copper_beetle` for `tinker_mole` and two `briar_stag` for `rune_scribe`, in place, so the instance ids of the Golden Game are those they were. `leader-ruleset.md` and `.yaml` mirror it (*Activate*, *Abilities*, the No-Game-is-drawn paragraph and *Not yet*).

**The net over v4.** `LeaderUse` gains `phase_activates_by_leader`, `phase_activates_by_creature` and `once_per_turn_reused_on_a_later_turn` (an Activate of a once-per-Turn ability of a card that used it on an earlier Turn), each asserted at least 1, and the check that no Activate of these Games pushes an item. The Golden Game `leader-life-out` keeps Seed 19 and its script, and gains one Action, Keeper Odran's ability on Turn 8, so it has 37 Actions; its Golden Snapshot, the two observed snapshots, the Golden Record, the Golden Observed Steps and the pin are re-taken (`CardCreated` now lists `ability_used`, so every Leader trace changes); no other Golden Game, record or pin changes. `leader_main_abilities.rs` tests each rule on scripted scenes, with the order of the checks of a Phase Activate as a table of each adjacent pair, both failing (guardrail #131). Over the 1,000 pinned Seeds (`LeaderUse`, the Uniform Random Policy, the decks as shipped; asserted whole): *(Amended by ADR-0081: v5 renames the counts (`creature` is `character`, `boost` is a given DON!! card, the Start return is the Refresh Phase's) and adds three phase counts; every value below is unchanged.)* *(Amended by ADR-0083: the table is re-measured over v6 in ADR-0083.)*

| Count | Over Seeds 0..1000 |
|---|---|
| `creature_plays` | 13,744 |
| `creature_attacks_creature` | 7,525 |
| `creature_attacks_leader` | 10,930 |
| `leader_attacks_creature` | 4,328 |
| `leader_attacks_leader` | 6,180 |
| `ties` | 4,358 |
| `failed_attacks` | 13,239 |
| `life_cards_moved` | 7,145 |
| `boosts_onto_leader` | 26,643 |
| `boosts_onto_creature` | 49,486 |
| `boost_decided_attacks` | 3,646 |
| `boosted_hosts_defeated` | 5,377 |
| `boosted_cards_returned_at_start` | 55,387 |
| `blocks` | 1,828 |
| `counters` | 21,755 |
| `counter_decided_battles` | 4,909 |
| `on_play_fired` | 789 |
| `when_attacking_fired_by_leader` | 2,976 |
| `when_attacking_fired_by_creature` | 435 |
| `ko_fired_after_a_battle` | 82 |
| `ko_fired_after_an_effect` | 7 |
| `own_turn_attacks` | 692 |
| `rush_attacks_on_the_turn_of_play` | 307 |
| `phase_activates_by_leader` | 2,082 |
| `phase_activates_by_creature` | 866 |
| `once_per_turn_reused_on_a_later_turn` | 1,309 |
| `fizzled_attacks` | 0 |
| `life_out_losses` | 1,000 |
| `deck_out_losses` | 0 |

Every count but the last two is at least 1, and `fizzled_attacks` is asserted 0. *(Amended by ADR-0089: in v10 it is asserted at least 1.)* `own_turn_attacks` falls from 5,185 to 692 because deck B no longer has `oracle_brisel`: only `banner_squire` gives the bonus now. No Game is drawn; the longest has 449 Actions (the Step Cap is 1,000 and `longest * 2 < MAX_STEPS`: 898 is below 1,000), against 423 over v3. *(Amended by ADR-0083: 452 over v6, and 731 over the Observation Subset.)* The Observation Subset is re-taken (`life_cards_moved_to_a_hand_unseen` and `life_cards_moved_into_sight` go from 734 to 739 over the Seeds 0..100; the 1,800 Life cards dealt unseen stay).

**The open item of a Fizzling attack stays open.** A Phase Activate needs an empty Stack, so no ability is usable in the window `battle`, and a Phase Activate pushes nothing, so no item of it Fizzles. v4 still cannot Fizzle an attack; `docs/adr/open-items.md` says so and `fizzled_attacks` stays asserted 0. *(Amended by ADR-0088: decided: the attack's `on_fizzle` effects, and the Leader Ruleset v10 can Fizzle an attack.)* *(Amended by ADR-0089: in v10 `fizzled_attacks` is asserted at least 1.)*

**The test time.** Measured as in ADR-0058 and ADR-0075: warm, twice, the minimum kept, `cargo test -p tcg-selfplay --test selfplay` on the development machine, which also runs other sessions (so the figures are inflated): 244 s and 213 s, the minimum **213 s**, against **185 s** after ADR-0075's v3 net, which is 15% more. The Games are about 6% longer in Actions (the longest has 449 against 423), the Leader and creature abilities of the decks are scanned for each Legal Actions list (the Phase Activates are legal in every Main), and the Leader pin is the same 1,000 Games. ADR-0075 measured 144 s on the CI runner for 185 s here, a factor of 0.78, so 213 s here would be about 166 s on the runner, under the 175 s budget. The **Test-Time Budget stays 175 s** *(Amended by ADR-0080: it is 185 s of the time normalised by the Reference Workload)* (`crates/tcg-selfplay/tests/selfplay-time-budget.txt`, unchanged); ADR-0058 and ADR-0074 are not amended for it. If the CI job of the pull request reports more than 175 s, the budget is raised by a follow-up ADR with that measurement. *(Amended by ADR-0080: a later job measured 180 s, on PR #186, and ADR-0080 is that follow-up.)*

**Conflicts, amended in place.** ADR-0038 (*Where it can be used*, the load checks of a window's `abilities`, the order of the checks of *The Action*, *Always pushed*, *The Legal Actions*, *Public* (b) and the out-of-scope clause) carries an `Amended by ADR-0076:` line under its title and a marker where each statement stands; its open item "abilities in the Action phase" in `docs/adr/open-items.md` is decided here. ADR-0075 (the Leader Ruleset is v3, the catalog of twenty-two creatures, the out-of-scope clause naming [67], the net) and ADR-0069, ADR-0073 and ADR-0074 (their out-of-scope clauses naming [67]) carry the line and the markers. ADR-0027 (how a Turn is left) is not touched: a Phase Activate leaves the phase as it is. ADR-0037, ADR-0041, ADR-0051 and ADR-0058 are built on and unchanged. `rulesets/leader-ruleset/leader-ruleset.md` and `.yaml`, `rulesets/formats.md`, `rulesets/authoring-guide.md` and `CONTEXT.md` (*Activated Card Effect*, *Activate*, *Listing Order*, *Leader Ruleset*, *Leader Coverage Counts*, *Golden Game*, *Moment*; new *Phase Activate*, *Once-per-Turn Ability*) state v4 and are updated or marked. The frozen `rulesets/response-ruleset/response-ruleset.md`, which says an ability is "always pushed", is the Response Ruleset's rule, which is unchanged.

**Amended phrases.**
- ADR-0015: "`tap.count` takes only a ref"
- ADR-0015: "`tap.count` still takes only a ref"
- ADR-0015: "`tap.count` needs an int value"
- ADR-0016: "literals in `tap.count` are not part of it"
- ADR-0018: "for each action the current phase lists, every way to bind the params in order"
- ADR-0018: "Actions come in the order the current Action Phase lists its `actions`"
- ADR-0023: "scanned after its cost Events and `ItemPushed`"
- ADR-0030: "listed after the Declared Actions for the Player with Priority"
- ADR-0024: "a cost's `tap.count` directly"
- ADR-0069: "v3's script is Seed 19, 36 Actions"
- ADR-0069: "423 over v3"
- ADR-0069: "734 and 734 over v3"
- ADR-0074: "Seed 19, 36 Actions over v3"
- ADR-0074: "734 each over v3"
- ADR-0075: "the longest has 423 Actions"
- ADR-0075: "the longest has 423 against 394"
- ADR-0038: "only inside an open window"
- ADR-0038: "any ability that skips the Stack"
- ADR-0038: "the Stack is empty, any action phase included"
- ADR-0069: "activated abilities ([67])"
- ADR-0074: "activated abilities in Main ([67])"
- ADR-0075: "Main-phase activated abilities and once per Turn ([67])"

**Out of scope, by design.** Activated abilities in the opponent's Turn; quick-play; negation; any other window (`battle` keeps no abilities); abilities of a card that is neither a Leader nor a creature *(Amended by ADR-0084: a Stage has one in v7.)*; a new Action variant or Event; a card-state cost step (so no once-per-Turn ability in a window); an engine `once_per_turn` flag; a Phase Activate with an Ability Param.

**Status**: accepted
