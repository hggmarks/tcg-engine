# Conceding is an Action that is never listed

Amends ADR-0012 (that the win conditions are run after every accepted transition, and that a Game without a `turn` accepts no Action), ADR-0016, ADR-0023, ADR-0041 and ADR-0090 (when the win conditions are run), ADR-0027 (that a ruleset without a `turn` rejects every Action), ADR-0037 (when the win conditions are run, and the order of the checks), ADR-0014 (that a Game ends by a Win Condition, whose id is the reason of a Loss), ADR-0018 (that a Legal Action is exactly an Action `transition` accepts, and that only the Deciding Player can act), ADR-0019 (the Actions of a record), ADR-0029 (the variants of a Taken Action), ADR-0030 (the variants of an Observed Action), ADR-0033 (the variants of an Action and the order of its checks), ADR-0055 (the Action kinds), ADR-0056 (the Observed Action, the Taken Action and the shape of a loss), ADR-0061 (the buttons of the check page) and ADR-0083 (its out-of-scope clause naming conceding, and that the Win Conditions are judged at the end of every transition). Ticket [78] (#197) of the Phase L roadmap #187.

**Decision.** `Action::Concede { player }` is an engine Action of every ruleset. A Player takes it at any moment of a Game that is on: in either Player's Turn, in a Response Window, while a decision is pending and before the first Turn. It is checked for `GameOver` and `UnknownPlayer` and then accepted, before the `NotDecidingPlayer` check of every other Action. Its Event Trace is exactly one `GameEnded` with one Loss, of the conceding Player; applying it clears the Pending Decision and the Stack, and no Win Condition is evaluated. In a Game of more than two Players it ends the Game too, and every other Player wins (ADR-0014: elimination is not supported).

**It is never a Legal Action.** A policy picks among the Legal Actions, so a listed Concede would end self-play Games at random, and a client can offer it without a list. This is the one exception to ADR-0018's definition; the user decided it for this ticket. The candidate walk builds no Concede, so `legal_actions`, `listing_with_rejections` and the Observed Legal Actions never hold one.

**The reason of a loss** is now a `LossReason`: `WinCondition(WinConditionId)` or `Conceded`. A reserved Win Condition id was rejected: a ruleset may declare a Win Condition of any id, so a reserved word would be a rule hidden in the engine.

**The wire.** The Action, the Observed Action and the Taken Action have the kind `concede` with `player`. The `reason` of a Loss by a Win Condition is written as before, the id as a string; a concession is `{ "kind": "conceded" }`, and another `kind` is `UnknownKind`. Both are additive under Format Version 1 (ADR-0074, ADR-0086), and a Game Record holds a Concede as any Action. The derived `Debug` line of a Loss changes, so the test-side renderers of the frozen rulesets' pins and snapshots write it as before (the `Debug`-line convention of ADR-0017 and ADR-0033); no frozen pin, digest, snapshot or record changes.

**The Local Game** gains no method and no Session Error. `act` is still accepted only when the Human Seat decides (ADR-0060), a Concede included: a Concede of the Human Seat while a step is pending or the other seat decides is `not_your_decision`, and a Concede of the other seat is `other_seat`. So a client cannot concede through the Local Game while it waits for the policy; the engine and the Game Record can. The check page has a *Concede* button that sends the Human Seat's Concede.

**Conflicts, amended in place.** ADR-0012, ADR-0014, ADR-0016, ADR-0018, ADR-0019, ADR-0023, ADR-0027, ADR-0029, ADR-0030, ADR-0033, ADR-0037, ADR-0041, ADR-0055, ADR-0056, ADR-0061, ADR-0083 and ADR-0090 carry an `Amended by ADR-0093:` line under their titles and a marker where each statement stands.

**Amended phrases.**
- ADR-0012: "creation stops after setup"
- ADR-0014: "once per transition"
- ADR-0014: "is their reason"
- ADR-0018: "A Legal Action is exactly an Action `transition` accepts"
- ADR-0018: "only the Active Player can act"
- ADR-0018: "only the Deciding Player can act"
- ADR-0019: "an Answer or a Pass each"
- ADR-0027: "rejects every Action as `UnknownAction`"
- ADR-0029: "and a fourth, `Activate { player, card, ability }`"
- ADR-0030: "mirrors `Action`"
- ADR-0033: "at the end of every accepted transition"
- ADR-0037: "then per variant"
- ADR-0041: "after each accepted Action and Pass"
- ADR-0055: "`declared`, `answer`, `pass`, `activate`"
- ADR-0061: "the Observed Legal Actions as buttons"
- ADR-0083: "at the end of a transition and of Game creation"

**Out of scope, by design.** Elimination of one of more than two Players; a concession by a card effect, or an effect that forbids or replaces one; a timeout or a draw by agreement; conceding through the Local Game while the Human Seat does not decide.

**Status**: accepted
