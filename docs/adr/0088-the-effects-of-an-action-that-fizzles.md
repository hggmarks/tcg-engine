# The effects of an action that Fizzles

Amended by ADR-0097: a Pass is not the only transition that runs `on_fizzle` (marked where the clause stands).

Amended by ADR-0096: the effects of an action that Fizzles may reach a Moment (marked where the clause stands).

Amends ADR-0037 (what a Fizzling item does), ADR-0074 (its open item of a Fizzling attack and its out-of-scope clause naming what clears the Battle then), ADR-0075, ADR-0076, ADR-0083, ADR-0084 and ADR-0085 (that the open item stays open) and ADR-0087 (where the `battle` effects end, and that the open item stays open). Builds on ADR-0086 (Lasting Effects) and ADR-0034 (a Card Choice with no candidate skips the rest of the `do`). Ticket [76] (#195) of the Phase L roadmap #187.

**Decision.** An action may list `on_fizzle` effects (`ActionDraft::on_fizzle`, `ActionDefinition::on_fizzle()`, the loader's key `on_fizzle`). When a Stack Item of that action Fizzles, the `Pass` applies `ItemFizzled { item }` and then runs them in place of `effects`, with the item's controller as the acting Player, then the Trigger Resolution and the win conditions, as for any other effects. *(Amended by ADR-0096: the list may reach a Moment, at which it waits)* *(Amended by ADR-0097: not only a Pass: where the window's `fizzles_after` checks the Opening Item, the transition that declared the attack or resolved the response runs them)* Absent and empty are the same, and an action without them Fizzles as before: nothing happens. An item of an activated ability has none.

**No param is in scope.** A Fizzle means a Bound Card has left, so the effects name no param: a ref to one is `DanglingReference`, and a `rebind`, also inside an `if`, is `RebindOutsideWindowAction`. They write Player states, end Lasting Effects and do whatever else needs no card. They are checked after `effects`, step by step in the same way. `on_fizzle` on an action that no Response Window opens or lists is `OnFizzleInActionNeverPushed` at `actions[<id>].on_fizzle`, since only a pushed item can Fizzle, and `end_turn` and `advance_phase` are refused as in the `effects` of a pushed action. It needs no new Event and nothing new over the Wire Format: the Events it emits are the ones its effects emit, so the Format Version stays 1.

**Why the engine.** This is the case ADR-0074 left open: an attack whose attacker or target leaves in the window would leave the Battle states and the `battle` Lasting Effects set, since a Fizzle runs none of the item's effects. #187 lets this ticket add to the engine only what the YAML proves it cannot say, and **this is not such a case**: the YAML can say it with keys that exist without `on_fizzle` (the first of the *Alternatives rejected*). That encoding costs two triggered effects on each of the 42 Leaders and Characters, every later one has to repeat them, and a card that forgets them leaves the Battle set with no error. `on_fizzle` is therefore an exception to that rule of #187, recorded on #195, for this key only; the rule stands for later tickets.

**Alternatives rejected.**

- *The encoding in the YAML*, which the review of PR #223 built and ran. It uses three Player states (`attack_no`, `target_no` and `battle_broken`), two instance states on Leaders and Characters (`attack_mark` and `target_mark`), reset wherever a Character leaves the Character area, and two triggered effects on every Leader and Character (`pushed: { action: attack, param: attacker }` and `param: target`), by which a card records that the current attack binds it. `block` marks the blocker too, and `undertow` and `vanishing_act` set `battle_broken` if the card they choose has the current mark. A response's `effects` may `end_lasting`, but no selector names the defender there (ADR-0051), so the encoding lets the attack end the effects itself: `counter_with_event_card` takes the defender's Leader as a second param and, while `battle_broken` is set, rebinds `attacker` and `target` to it, and the attack then does not Fizzle, skips its comparison and runs its last steps at the same defender's `Pass`. The review reports that its scripted cases pass and that the self-play ranges pass over Seeds 0..1000, with the net's recomputed comparison made to skip an attack rebound to one card. It is rejected for what it costs and for how it fails, not because it cannot be said.
- *A general "the battle ends" hook* (ADR-0074 put it out of scope) would be a second way to say when a resolved attack is over; the attack's last effects already say it.
- *The engine ending the `battle` effects itself* would put a rule of one ruleset in the engine.

**Conflicts, amended in place.** ADR-0037, ADR-0074, ADR-0075, ADR-0076, ADR-0083, ADR-0084, ADR-0085 and ADR-0087 carry an `Amended by ADR-0088:` line under their titles and a marker where each statement stands. `docs/adr/open-items.md` marks ADR-0074's item of a Fizzling attack decided; its item of an overflow in a Battle sum stays open. `rulesets/formats.md`, `rulesets/leader-ruleset/` and `CONTEXT.md` state it.

**Amended phrases.**
- ADR-0037: "A Fizzling item does nothing"
- ADR-0074: "so the attack item cannot Fizzle"
- ADR-0075: "what clears the Battle when an attack Fizzles"

**Out of scope, by design.** `on_fizzle` for activated abilities; a general "battle ends" hook; effects of a Fizzle that read the cards the item bound.

**Status**: accepted
