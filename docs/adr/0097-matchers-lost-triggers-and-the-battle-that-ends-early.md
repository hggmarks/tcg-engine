# Two Trigger Matchers, triggers lost with a move and an Opening Item that Fizzles at once

Amends ADR-0022 (the list of Trigger Matchers), ADR-0023 (the matchers, and that an enqueued trigger fires even if its card has moved), ADR-0037 (when a Stack Item Fizzles, and that `ItemFizzled` is the first Event of a Pass), ADR-0050 (that a trigger is eligible at scan time whatever moves after), ADR-0075 (the matcher `pushed` has a second form) and ADR-0088 (a Pass is not the only transition that runs `on_fizzle`). Builds on ADR-0074 (the Opening Item and the Rebind) and ADR-0096 (Moments and Continuations). Ticket [80] (#199) of the Phase L roadmap #187.

**Why the engine.** A card could react to a pushed Action only by being bound by it, nothing named the card a Rebind put into an item, a queued trigger could not be dropped, and an item whose card left could end only at a Pass, after the defender had had another turn to respond. Every addition is opt-in by the ruleset, so the frozen rulesets behave as they did.

**`pushed: { action, by: controller | opponent }`** is woken by an `ItemPushed` of that Action whose controller is the carrying card's owner, or their opponent, while the card is in an Active Zone (`TriggerMatcher::PushedBy`). A `pushed` has exactly one of `param` and `by` (`PushedNeedsParamOrBy`).

**`rebound: { param }`** is woken by the `OpeningItemRebound` of that param to the carrying card, while it is in an Active Zone (`TriggerMatcher::Rebound`). The param is one of an action that opens a Response Window (`ReboundParamNotInOpener`).

**`effects: { .., lost_when_moved: true }`** (a bool, default false; `RulesetDefinition::triggers_lost_when_moved()`). When a `CardMoved` or a `CardMovedFaceDown` is scanned, the queued triggers of that card are dropped before the triggers the Event wakes are added. So a trigger that the move itself wakes, such as an [On K.O.], stays, and is lost only if the card moves again. A dropped trigger does not count toward the Trigger Cap. A trigger that already fired is not touched.

**`windows: [{ .., fizzles_after: [<action>, ...] }]`** (`Window::fizzles_after()`, default empty; each action is one the window opens with or lists, else `FizzlesAfterOutsideWindow`). After an opener in the list is pushed, or a response in the list resolves or Fizzles, what waits (ADR-0096) starts with the check of the Opening Item (`Continuation::OpeningItem`): once the triggers have resolved, if the Opening Item is alone on the Stack and Fizzles, it does so in that same transition, with `ItemFizzled`, the `on_fizzle` list of its action and the triggers that wakes. Otherwise nothing happens, and it waits for the Pass. So `ItemFizzled` is no longer always the first Event of a Pass. A response that is not listed leaves a gone card to the Pass, as ADR-0037 has it.

**Alternatives rejected.** *The engine checking the Opening Item after every response*: the Counter Step of the Leader Ruleset goes on until the defender's Pass (ADR-0089), so the check is the ruleset's choice. *Dropping queued triggers in every ruleset*: it would change the frozen rulesets' behaviour.

**Conflicts, amended in place.** ADR-0022, ADR-0023, ADR-0037, ADR-0050, ADR-0075 and ADR-0088 carry an `Amended by ADR-0097:` line under their titles and a marker where each statement stands. `rulesets/formats.md` and `CONTEXT.md` state the additions.

**Amended phrases.**
- ADR-0023: "a trigger once enqueued fires even if its card has moved since"
- ADR-0037: "`ItemFizzled { item }` takes the place of `ItemResolved`"
- ADR-0088: "When a Stack Item of that action Fizzles, the `Pass` applies"

**Out of scope, by design.** `fizzles_after` for a Phase Activate, which pushes nothing; a matcher for an item that resolved or Fizzled; replacement effects ([87]).

**Status**: accepted
