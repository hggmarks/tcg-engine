# Lasting Effects: durations and prohibitions that a ruleset declares and ends

Amends ADR-0024 (a derived read adds the Lasting Effects on the card), ADR-0029 (its table of observed Events gains two), ADR-0031 (the Relabelling renames the card of those two Events), ADR-0037 (durations are decided) and ADR-0056 (one member of the Observed GameState is absent when it is empty). Builds on ADR-0010 (the GameState changes only by applying Events), ADR-0018 (automatic steps), ADR-0043 (Amounts are Expressions) and ADR-0071 (the Player selectors of an effect). Ticket [75] (#194) of the Phase L roadmap #187; ADR-0087 is what the Leader Ruleset does with it.

**Decision.** The engine gains one concept, the **Lasting Effect**: what an effect does to one card until the ruleset ends it. The GameState keeps a list of them, in the order they began (`GameState::lasting_effects`), each with the card, the Player who controls it, its **Duration**, its change and the Turn it began in. The change either adds an amount to an int field (`modify`) or forbids a **Prohibition** to the card. Two Events change the list: `LastingEffectBegan { effect }` and `LastingEffectEnded { effect }`, which removes the first equal entry, so an effect needs no id: equal entries are interchangeable.

**Why a list and not card states.** Several effects with different ends and controllers may act on one card at once, and one stored value cannot say which part to take back when one ends. A stored sum would also be a derived value kept as mutable state. So a read is derived from the list: `modifier_sum` adds the amounts on (card, field), checked (`DerivedValueOverflow`), in a ruleset with or without an Active Zone. A Continuous Card Effect's `while` still reads base values only (ADR-0024).

**Durations and Prohibitions are ids the ruleset declares** (`durations`, `prohibitions`), and the ruleset says where each ends and where each forbids. An `end_lasting: { duration, controller, from_earlier_turns? }`, an effect of an action or an automatic step, ends the matching effects one Event each, in list order. `from_earlier_turns` leaves those begun in the current Turn, which is how "the end of the opponent's next Turn" is written for an effect begun in that opponent's own Turn. The Expression `{ prohibited: [ { ref }, <prohibition> ] }` reads a Prohibition, and `untap` takes `unless_prohibited`. The engine knows no battle, no K.O. and no block. A closed enum of durations in the engine was refused: the order in which effects end at a battle and at a Turn's end is a rule of the game, so it is in the YAML.

**Beginning.** `lasting: { card, duration, modify: { field, amount } }` or `{ card, duration, prohibit }`, an effect of an action or of a Card Effect, not of a cost or the setup. The amount is evaluated once, when the effect begins, and stored; an amount of 0 begins nothing. The controller is the acting Player of an action, or the owner of `self` in a Card Effect.

**A card that changes zone loses every Lasting Effect on it**, inside `GameState::apply` of `CardMoved` and `CardMovedFaceDown`, as `left` of a Bound Card is set there: there is no Event of its own.

**Load checks.** A duration or a prohibition that is not declared is a `DanglingReference` (to `Duration` or `Prohibition`), a repeated id a `DuplicateId`. The field of a `modify` is an int of every card type the ref may take (`LastingFieldNotInt`, or a `DanglingReference` to a field), the amount an int, and exactly one of `modify` and `prohibit` is given (`Malformed` at the loader; the draft holds an enum, so the engine cannot represent both). `end_lasting` in a Card Effect is `EndLastingInCardEffect`.

**Observation and Wire Format.** The Observed GameState holds the Lasting Effects of the cards the Viewer sees, concealed ones included, and the two Events are observed by the same rule as a `CardStateChanged`; a card that moves loses its entries in the Observed GameState too. The Relabelling renames their card. In the Wire Format, still Format Version 1, the Events are the kinds `lasting_effect_began` and `lasting_effect_ended` with `effect: { card, controller, duration, change, turn }`, `change` being `{ kind: "modify", field, amount }` or `{ kind: "prohibit", prohibition }`. The Observed GameState gains a last member `lasting_effects`, **written only when it is not empty** and read as empty when absent, so that every Observed Step of a ruleset without Lasting Effects, the frozen Golden Observed Steps included, is byte-identical.

**Conflicts, amended in place.** ADR-0024, ADR-0029, ADR-0031, ADR-0037 and ADR-0056 carry an `Amended by ADR-0086:` line under their titles and a marker where each statement stands.

**Amended phrases.**
- ADR-0024: "plus the amounts of the modifiers that are active at the moment of the read"
- ADR-0037: "replacement effects, layering, durations"

**Out of scope, by design.** A Lasting Effect on a Player state, a bool field or a whole zone; one begun by a Continuous Card Effect; setting a base value ([85]); switching effects off and gained keywords ([86]); *instead* effects ([87]); the Player's order of effects that end together ([84]), which here is the order they began.

**Status**: accepted
