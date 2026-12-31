# A Choice in the effects of an action, and Use Effect

Amended by ADR-0100: a declared action of the Leader Ruleset lets a Player run a Named Card Effect (marked where the clause stands).

Amended by ADR-0096: a Paused Resolution has a fifth source and holds what waits, and a Moment resolves triggers before an action has finished (marked where the clauses stand).

Amended by ADR-0093: a Concede ends the Game without judging the win conditions (marked where the clause stands).

Amended by ADR-0092: a Paused Resolution may be one of setup, and a setup pause that does not fit is `PausedEffectMismatch`, and the win conditions are not judged at a pause of setup (marked where the clauses stand).

Amends ADR-0018 (where the option count of a pending decision is read), ADR-0022 (the shapes of a Card Effect), ADR-0023 (that the win check of an action comes after its triggers), ADR-0031 (what a Relabelling renames in a Paused Resolution), ADR-0033 (where a Choice is allowed, what a Paused Resolution holds, and how the loop resumes), ADR-0034 (where a Card Choice is allowed, and whose card `self` is on resume), ADR-0035 (where the net reads the option of an Answer from), ADR-0037 (a Choice in the effects of an action that a Pass runs), ADR-0038 (that a Choice stays inside triggered `do`s) and ADR-0074 (the load checks of a `rebind`). Builds on ADR-0088 (the effects of an action that Fizzles). Ticket [77] (#196) of the Phase L roadmap #187.

**Permission.** The roadmap #187 lets a concept into the engine only when the Ruleset YAML cannot say a rule. For this ticket the maintainer's answer on #196 (option 1, 2026-12-29) allows exactly two additions: the attack asks, and runs the [Trigger] in place. The two options refused there were a triggered effect that goes to the front of the Trigger Queue, and doing it in the YAML alone. The rule of #187 is unchanged for later tickets.

**A Choice in the effects of an action.** `choose_one` and `choose_card` are allowed anywhere in an action's `effects`, inside an `if` or an option too, whether the effects run when the action is declared or when its Stack Item resolves at a Pass. They stay refused in a `cost`, in `on_fizzle` and in an activated `do`. The controller of such a Choice is the acting Player, so `decider: opponent` needs exactly 2 Players. A chosen name is unique in scope: it differs from the action's params and from the names bound before it that are still in scope, as ADR-0034 has it, so sibling lists may reuse one. A `rebind`'s card is a param of the action and never a name a Card Choice binds: it is `DanglingReference` at `rebind.card`, checked after `RebindOutsideWindowAction` and before the checks of the window's openers, so what is rebound has passed `PushedCardNotPublic`. A Card Choice with no candidate skips the rest of the action's whole `effects`. `end_turn` and `advance_phase` are refused inside an option, as they are inside an `if`.

**The pause of an action.** It is a pause as ADR-0033 has it, with one difference: no trigger has scanned anything yet, so the queue is empty, the Trigger Cap count is 0 and `unscanned` holds every Event of the transition up to the pause. The triggers of the whole transition therefore fire after the last effect of the action, in the order an unpaused action gives. *(Amended by ADR-0096: but not those a `moment` before the Choice already resolved)* The win conditions are judged at the end of the pausing transition as at the end of any other. *(Amended by ADR-0092: but not of one that leaves setup waiting. Amended by ADR-0093: nor of a Concede.)*

**The Paused Resolution** holds `source: EffectSource` (`Trigger(QueuedTrigger)`, `Action { action, player }`, `Named { card, effect }`), `at`, `queue`, `unscanned`, `resolutions`, `bound` and `outer: Vec<PausedFrame>`, the lists that wait at a `use_effect` for the one inside them, outermost first. *(Amended by ADR-0092: there is a fourth source, `Setup { player }`, of a pause of setup.)* Resuming runs the paused list and then each outer list after its `use_effect`, innermost first. A pause that does not fit the ruleset is `PausedEffectMismatch` for the effects of an action, and `CardDataMismatch`, which names the card, for a trigger or a Named Card Effect. *(Amended by ADR-0092: a pause of setup that does not fit is `PausedEffectMismatch` too.)* *(Amended by ADR-0096: a fifth source is `Fizzled { action, player }`, and `then` holds what waits once the queue is empty.)*

**Use Effect.** A **Named Card Effect** is a fourth shape of a Card Effect, `named: { name, do }`: no Event wakes it and no Player activates it. *(Amended by ADR-0100: in the Leader Ruleset the Player also runs one by the declared action `use_don_minus`, whose effects end with a `use_effect`; it is still no activated effect.)* Its name is one of the ruleset's `named_effects`, a card has at most one of a name (`DuplicateNamedEffect`), and its `do` is checked as a triggered one. The Action Effect `use_effect: { card, effect }` runs it in place, with `self` bound to the card and its owner as the controller; a card without that effect does nothing. It is allowed only in the `effects` of an action (`UseEffectOutsideAction`), so a Named Card Effect runs no other and nothing recurses. Running one is no trigger: it takes nothing from the Trigger Cap, and what its Events wake waits with everything else until the action has finished. *(Amended by ADR-0096: or until its next Moment)* A Choice inside it pauses both lists.

**No new Event and no new Wire Format.** The Events of a Named Card Effect are the Events of its effects, and Format Version 1 does not change. The `Debug` text of the Event `DecisionPending` shows the new fields, so the test-side renderers of the frozen rulesets' Golden Games and pins write it in its former shape; no frozen pin, golden or record changes.

**Conflicts, amended in place.** ADR-0018, ADR-0022, ADR-0023, ADR-0031, ADR-0033, ADR-0034, ADR-0035, ADR-0037, ADR-0038 and ADR-0074 carry an `Amended by ADR-0090:` line under their titles and a marker where each statement stands. `rulesets/formats.md` and `CONTEXT.md` state the two additions.

**Amended phrases.**
- ADR-0033: "It is allowed only in a Triggered Card Effect"
- ADR-0037: "A Choice in a pushed action's effects is the existing"
- ADR-0038: "a Choice stays inside triggered `do`s"

**Out of scope, by design.** A general "activate this card's effect" from a Card Effect; `use_effect` in a Card Effect; a new Expression; a condition on an option of an Option Choice; a change to the shape of a Choice. A Choice that names a face-down zone of a Deciding Player who cannot see it stays refused, and ADR-0034's open item on a peek stays open for [83].

**Status**: accepted
