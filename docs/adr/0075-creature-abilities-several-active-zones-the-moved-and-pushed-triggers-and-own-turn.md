# Creature abilities: several Active Zones, the moved and pushed triggers and own_turn

Amends ADR-0023 (the `effects_active_zone()` accessor and the zone a `turn_start` trigger waits for, and the matchers gain `moved` and `pushed`), ADR-0024 (where a Field Modifier is active, and the one-key `effects` block), ADR-0025 (the zone of the carrier), ADR-0037 (the zone a window's abilities come from, which must be `public`), ADR-0038 (the zone an activated ability is used from, the `CardNotInZone` zone and the Legal Actions), ADR-0050 (several Active Zones are done, and the enter-style exception stays), ADR-0069, ADR-0073 and ADR-0074 (the Leader Ruleset is v3: its out-of-scope lists name "creature abilities ([66])" and several Active Zones, and the longest Game, the Golden Game, the Observation Subset and the test time they state are those of v2). Builds on ADR-0022 (the Card Effect envelope), ADR-0033 and ADR-0034 (Choices in a triggered `do`), ADR-0037 (the Response Window `battle` and the Stack), ADR-0041 (Player state), ADR-0047 and ADR-0050 (the enter-style exception), ADR-0058 (the Test-Time Budget) and ADR-0074 (the Opening Item and the open item of a Fizzling attack). Ticket [66] (#169) of the Phase K roadmap #164. The Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v3 (`meta.version: 3`, the catalog's `ruleset_version: 3`): creatures and Leaders may carry Card Effects (`effects: true` on `leader` and `creature`), and the ruleset's Active Zones are `leader_zone` and `field`. Three additions to the engine's format carry it, all of them additive: several Active Zones, two trigger matchers on Events that already exist, and one Expression. No Event is added, so `Event`, `ObservedEvent` and the Wire Format are unchanged.

**Several Active Zones.** The top-level `effects` block has two forms and exactly one of them: `{ active_zone: <zone> }`, as before, which every frozen ruleset keeps byte for byte, or `{ active_zones: [<zone>, ...] }`, a non-empty list. Both keys is `ActiveZoneFormsBoth` and neither is `ActiveZoneMissing`, at `effects`; an empty list is `ActiveZonesEmpty` at `effects.active_zones`; a repeated zone is `ActiveZoneRepeated { zone }` and an undeclared one is `DanglingReference`, at `effects.active_zones[i]`. The one-zone form is the list of one zone: `RulesetDefinition::effects_active_zones() -> &[ZoneId]` and `is_effects_active_zone(&ZoneId)` replace `effects_active_zone()`. Every Active Zone is equal. A Field Modifier is active while its carrier is in any of them; `modifier_sum` scans the carriers in Player Order, then the Active Zones in the order declared, then each zone's stored order, which is still a total order and so a deterministic one (additive modifiers commute anyway). A `turn_start` or `pushed` trigger is eligible while its card is in any of them; an activated ability is usable from any of them, and `Activate` from another zone is `CardNotInZone { param: self, zone }` naming the first Active Zone declared; `AbilitiesActiveZoneNotPublic { zone }` names the first Active Zone that is not `public`. Several Active Zones were left out by ADR-0050 for a flip effect, which no list of zones gives; they are put in here for a different need, a Leader and a creature that carry abilities in two zones.

**Two trigger matchers, on Events that exist.** `moved: { from, to }` fires when a `CardMoved` Event moves the card itself from `from` to `to`, wherever the card is by then: it is an enter-style exception, the third (ADR-0023, ADR-0050), and for the same reason, a card that is defeated is in the Trash when its trigger is scanned. `pushed: { action, param }` fires when an `ItemPushed` Event pushes an item whose source is `StackSource::Action(action)` and binds the card to `param`, while the card is in an Active Zone; it never fires on an `OpeningItemRebound`, because a Rebind pushes nothing. Load checks, at the matcher: `DanglingReference` for the zones of `moved` (`on.moved.from`, `on.moved.to`) and for the action of `pushed`, then `TriggerActionNeverPushed { action }` at `on.pushed.action` (the action is in no window's `opened_by` or `actions`, so no item of it is ever pushed), then `UnknownTriggerParam { action, param }` at `on.pushed.param`. The loader reads both under `deny_unknown_fields`. **No new Event**, as the ticket's guidance asked: the YAML needed none, `ItemPushed` and `CardMoved` carry everything the matchers read.

**The `own_turn` Expression.** `own_turn: {}` is a bool Expression of a Card Effect only: it is true while a Turn is in progress (`GameState::turn_number()` is `Some`) and the Active Player is the owner of `self`. Elsewhere (an action, a win condition, a setup step) it is `OwnTurnOutsideCardEffect` at load. "During your Turn" is a Continuous Card Effect `while: { own_turn: {} }`; it is a derived read like any other (ADR-0024) and changes with the Turn alone. The Turn guard is there because the Active Player of a state with no Turn begun (the Empty GameState, or a ruleset with no turn) is not an owner of anything in play; `turn_number()` is `None` then.

**When each ability resolves.** On play is `enter: field`, as for every creature of the Effects Ruleset. **When attacking** is `pushed: { action: attack, param: attacker }`: it resolves in the attack's own transition, after the cost Events and the `ItemPushed`, before the defender has Priority, so a draw it makes is seen by the defender's window. **When K.O.'d** is `moved: { from: field, to: trash }`: a defeated card is moved by the attack item's effects, and the trigger is scanned then and runs after the whole action's Events, including the clearing of the Battle, from the Trash. A counter moves a card from the Hand, not the Field, so it never fires one. Both resolve under the Trigger Cap of 100 and by first in, first out, as ADR-0023 gives.

**Rush.** `creature` gains the bool field `rush`. The `attacker` param of `attack` has two alternatives instead of one for a creature: an untapped creature with `rush` false that is not `recently_played`, or an untapped creature with `rush` true; both need the acting Player's `first_turn_over`, so a Rush creature never attacks on its owner's own first Turn. The rejection is the same `NoAlternativeMatched { param: attacker, card }`.

**The catalog.** The Leaders each carry one ability: `marshal_veyra` draws a card when she attacks if she has 3 cards or fewer in her Hand, and `oracle_brisel` has +1 power during her own Turn. Six creatures are added, so the catalog has twenty-two: `spark_hound` (rush), `herald_finch` (on play: draw a card), `ash_viper` (on play: its controller chooses an opponent's creature of power 3 or less, which is defeated as an attack defeats it), `grave_beetle` (when K.O.'d: the first card of the Mana Deck goes to the Mana Zone), `raider_wolf` (when attacking: draw a card) and `banner_squire` (during your Turn: its owner's Leader has +1 power). Every older creature gains `rush: false`. Each sample deck swaps cards for 2 copies of each new creature and stays at 50 creatures with at most 4 copies each (the deck lists give the swaps).

**Open item stays open: a Fizzling attack.** ADR-0074 left to this ticket what clears the Battle when an attack Fizzles. v3 still cannot Fizzle an attack: no ability is usable in the window `battle` (nothing in the catalog is `activated`), the when-attacking triggers only draw, a when-K.O.'d trigger runs after the attack item has resolved, and a counter moves a card that no item binds. The item passes to the first ticket whose catalog lets a bound card leave while the window is open; `docs/adr/open-items.md` says so, and ADR-0074 is not amended for it because nothing is decided. The net checks it: `LeaderUse` gains `fizzled_attacks`, each `ItemFizzled` whose item has the source `attack`, asserted equal to 0 over the 1,000 Seeds, so a catalog change that makes it reachable is seen.

**The net over v3** (the checks of ADR-0069, ADR-0073 and ADR-0074, extended). `LeaderUse` gains seven counts of the abilities, each asserted at least 1, and `fizzled_attacks`. `ties` and `failed_attacks` compare the attacker's power with its own-Turn bonus (the Leader of `oracle_brisel`, and one for each `banner_squire` in its owner's Field). The Golden Game `leader-life-out` is re-found (Seed 19, 36 Actions, found by a search over the real Ruleset, not committed): the decks changed, so the same Seed deals other cards; its script keeps the shape (a tie that wins, a Life card to the hand, a counter, a deciding boost, a defeated boosted host and a blocker defeated in a creature's place) with a `briar_stag` as the counter and a `glacier_elk` as the second creature of seat 0. The pin, the Golden Snapshot, the observed snapshots, the Golden Record and the 37 Golden Observed Steps per Player are re-taken, and no other Golden Game, record or pin changes. `leader_abilities.rs` and `active_zones.rs` test each rule on scripted scenes.

**Coverage, counted over the 1,000 pinned Seeds** (`LeaderUse`, the Uniform Random Policy, the decks as shipped; asserted whole):

| Count | Defined as | Over Seeds 0..1000 |
|---|---|---|
| `creature_plays` | each `play_creature` Action | 12,950 |
| `creature_attacks_creature` | each `attack` by a creature on a creature | 6,441 |
| `creature_attacks_leader` | each `attack` by a creature on a Leader | 10,333 |
| `leader_attacks_creature` | each `attack` by a Leader on a creature | 3,837 |
| `leader_attacks_leader` | each `attack` by a Leader on a Leader | 5,919 |
| `ties` | each `attack` whose boosted power equals its defending power | 3,699 |
| `failed_attacks` | each `attack` whose boosted power is below its defending power | 11,478 |
| `life_cards_moved` | each `CardMoved` from the Life Zone | 7,202 |
| `boosts_onto_leader` | each `boost` Action on a Leader | 25,748 |
| `boosts_onto_creature` | each `boost` Action on a creature | 46,962 |
| `boost_decided_attacks` | each `attack` a boost turned from a loss into a win | 3,429 |
| `boosted_hosts_defeated` | each `attack` that defeated a creature with `boosts` above 0 | 4,922 |
| `boosted_cards_returned_at_start` | each `CardMoved` from the Boost Zone to the Mana Zone in a `pass_turn` | 52,370 |
| `blocks` | each `block` Action | 1,702 |
| `counters` | each `counter` Action | 19,622 |
| `counter_decided_battles` | each battle the counters turned from a win into a loss | 3,952 |
| `on_play_fired` | each `play_creature` whose Trigger Resolution fired an on-play ability | 772 |
| `when_attacking_fired_by_leader` | each `attack` of a Leader whose when-attacking ability fired | 2,687 |
| `when_attacking_fired_by_creature` | each `attack` of a creature whose when-attacking ability fired | 434 |
| `ko_fired_after_a_battle` | each Pass that resolved an attack and woke a when-K.O.'d ability | 76 |
| `ko_fired_after_an_effect` | each Answer that woke a when-K.O.'d ability (the defeat by `ash_viper`) | 12 |
| `own_turn_attacks` | each `attack` by a Leader whose power held an own-Turn bonus | 5,185 |
| `rush_attacks_on_the_turn_of_play` | each `attack` by a `rush` creature on the Turn it was played | 297 |
| `fizzled_attacks` | each `ItemFizzled` whose item is an `attack` | 0 |
| `life_out_losses` | Games with one Loss, for `life_out` | 1,000 |
| `deck_out_losses` | Games with one Loss, for `deck_out` | 0 |

Every count but the last two is at least 1, and `fizzled_attacks` is asserted 0. No Game is drawn; the longest has 423 Actions (the Step Cap is 1,000 and the test asserts `longest * 2 < MAX_STEPS`: 846 is below 1,000). The Games are about 7% longer than v2's (394): Veyra's and `raider_wolf`'s draws and the added creatures lengthen the hands and so the attacks. `deck_out` still does not happen under the policy, for the reason of ADR-0069. Over the Observation Subset (Seeds `0..100`) `LeaderObservationCoverage` is 1,800 `life_cards_dealt_unseen` and 734 each of `life_cards_moved_to_a_hand_unseen` and `life_cards_moved_into_sight`.

**The test time.** TIME

**Conflicts, amended in place.** ADR-0023 (the accessor and the `turn_start` zone), ADR-0024 (the active zone of a Field Modifier, the one-key block), ADR-0025 (the carrier's zone), ADR-0037 (the abilities' zone must be public), ADR-0038 (the zone of an activated ability, `CardNotInZone`, the Legal Actions) and ADR-0050 (several Active Zones "left out") carry an `Amended by ADR-0075:` line under their titles and a marker where each statement stands. ADR-0069 (the out-of-scope list: "creature abilities, several Active Zones and the `effects` block ([66])"), ADR-0073 ("creature abilities ([66], [67])" and "several Active Zones" out of scope) and ADR-0074 ("creature abilities ([66])" out of scope, the longest Game, the Golden Game, the Observation Subset and the test time) are marked: v2 is the rules of its ticket and the net is re-measured over v3 here. ADR-0022 (the envelope: no new shape), ADR-0033 and ADR-0034 (Choices in a triggered `do`), ADR-0047 (face-down arrival wakes no `enter`: it wakes no `moved` either, since `CardMovedFaceDown` is not a `CardMoved`), and ADR-0041 (the Duel has one Active Zone) are built on and unchanged. The Opening Item and the Rebind of ADR-0074 are unchanged. `rulesets/leader-ruleset/leader-ruleset.md` and `.yaml`, `rulesets/formats.md`, `rulesets/authoring-guide.md` and `CONTEXT.md` (*Active Zone*, *Activated Card Effect*, *Activate*, *Continuous Card Effect*, *Derived Read*, *Trigger Matcher*, *Expression*, *Response Window*, *Leader Ruleset*, *Leader Coverage Counts*; new *Own Turn*, *Moment*, *Rush*) state v3 and are updated or marked.

**Amended phrases.**
- ADR-0069: "creature abilities, several Active Zones and the `effects` block ([66])"
- ADR-0073: "creature abilities ([66], [67])"
- ADR-0074: "creature abilities ([66])"
- ADR-0074: "Seed 0, 36 Actions"
- ADR-0074: "the longest has 394 Actions"
- ADR-0074: "699 each of `life_cards_moved_to_a_hand_unseen`"
- ADR-0069: "394 over v2"
- ADR-0069: "699 and 699 over v2"
- ADR-0038: "only while the card is in the Active Zone"
- ADR-0024: "`RulesetDefinition::effects_active_zone`"
- ADR-0050: "Several Active Zones were considered and left out"

**Out of scope, by design.** Main-phase activated abilities and once per Turn ([67]); double hit; a hit that trashes the Life card; a revealed Life card's effect; abilities of non-creature cards; a new Event for "attack declared" or "defeated"; what clears the Battle when an attack Fizzles (still open, `docs/adr/open-items.md`); an Active Zone per card type.

**Status**: accepted
