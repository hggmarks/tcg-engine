# The effects of an action that Fizzles

Amends ADR-0037 (what a Fizzling item does), ADR-0074 (its open item of a Fizzling attack and its out-of-scope clause naming what clears the Battle then), ADR-0075, ADR-0076, ADR-0083, ADR-0084 and ADR-0085 (that the open item stays open) and ADR-0087 (where the `battle` effects end, and that the open item stays open). Builds on ADR-0086 (Lasting Effects) and ADR-0034 (a Card Choice with no candidate skips the rest of the `do`). Ticket [76] (#195) of the Phase L roadmap #187.

**Decision.** An action may list `on_fizzle` effects (`ActionDraft::on_fizzle`, `ActionDefinition::on_fizzle()`, the loader's key `on_fizzle`). When a Stack Item of that action Fizzles, the `Pass` applies `ItemFizzled { item }` and then runs them in place of `effects`, with the item's controller as the acting Player, then the Trigger Resolution and the win conditions, as for any other effects. Absent and empty are the same, and an action without them Fizzles as before: nothing happens. An item of an activated ability has none.

**No param is in scope.** A Fizzle means a Bound Card has left, so the effects name no param: a ref to one is `DanglingReference`, and a `rebind`, also inside an `if`, is `RebindOutsideWindowAction`. They write Player states, end Lasting Effects and do whatever else needs no card. They are checked after `effects`, step by step in the same way. `on_fizzle` on an action that no Response Window opens or lists is `OnFizzleInActionNeverPushed` at `actions[<id>].on_fizzle`, since only a pushed item can Fizzle, and `end_turn` and `advance_phase` are refused as in the `effects` of a pushed action. It needs no new Event and nothing new over the Wire Format: the Events it emits are the ones its effects emit, so the Format Version stays 1.

**Why the engine.** This is the case ADR-0074 left open: an attack whose attacker or target leaves in the window leaves the Battle states and the `battle` Lasting Effects set, and the ruleset's YAML could not clear them. A Fizzle runs no effects. `end_lasting` is refused in a Card Effect and is no cost step, so no response can end the effects in its place. A Card Effect that removes a chosen card cannot tell whether the attack binds it, so no YAML can end the `battle` effects exactly when the attack Fizzles. The roadmap's rule is that the engine gains only what the YAML proves it cannot say.

**Alternatives rejected.** A general "the battle ends" hook (ADR-0074 put it out of scope) would be a second way to say when a resolved attack is over; the attack's last effects already say it. The engine ending the `battle` effects itself would put a rule of one ruleset in the engine.

**Conflicts, amended in place.** ADR-0037, ADR-0074, ADR-0075, ADR-0076, ADR-0083, ADR-0084, ADR-0085 and ADR-0087 carry an `Amended by ADR-0088:` line under their titles and a marker where each statement stands. `docs/adr/open-items.md` marks ADR-0074's item of a Fizzling attack decided; its item of an overflow in a Battle sum stays open. `rulesets/formats.md`, `rulesets/leader-ruleset/` and `CONTEXT.md` state it.

**Amended phrases.**
- ADR-0037: "A Fizzling item does nothing"
- ADR-0074: "so the attack item cannot Fizzle"
- ADR-0075: "what clears the Battle when an attack Fizzles"

**Out of scope, by design.** `on_fizzle` for activated abilities; a general "battle ends" hook; effects of a Fizzle that read the cards the item bound.

**Status**: accepted
