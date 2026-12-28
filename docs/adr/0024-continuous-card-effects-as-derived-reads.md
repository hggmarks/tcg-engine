# Continuous Card Effects as derived reads

Amended by ADR-0086: a derived read also adds the amounts of the Lasting Effects on the card (marked where the clause stands).

Amended by ADR-0076: a cost's `tap.count` is a Tap Count, an Expression read through `evaluate` (marked where the clause stands).

Amended by ADR-0075: a ruleset may declare several Active Zones, `effects_active_zone` becomes `effects_active_zones`, and a Field Modifier is active, and a carrier scanned, in any of them (marked where the clauses stand).

Amended by ADR-0025: the open item "set scopes are not decided here" is decided there (marked where it stands in *Out of scope, by design*; found by the open-item registry, ADR-0058).

**The decision.** A Continuous Card Effect (`while`, `modify: { field, amount }`) is a **derived read**: nothing is written to the GameState and no Event is emitted for a Field Modifier. Every read of an int field of a card through a ref resolves to the field's base value plus the amounts of the modifiers that are active at the moment of the read *(Amended by ADR-0086: and plus the amounts of the Lasting Effects on the card on that field, in a ruleset with or without an Active Zone)* (CLAUDE.md: derived values are calculated, not duplicated). A replay of Events therefore reproduces the state exactly, and the modifier can never disagree with the state it comes from.

**Where it lives.** `expression::read` is the one place a ref is resolved. Every read path of the ruleset goes through it: `where`, `if` and the combat `gte`/`lte` through `evaluate`, and a cost's `tap.count` directly *(Amended by ADR-0076: `tap.count` is a Tap Count, an int Expression read through `evaluate`)*. It becomes the derived read: for an int field it returns the base value `checked_add` the sum of `declarative::modifiers::modifier_sum`; a non-int field and an instance state (`CardValue::State`) are read as before, because instance states are not modifiable in this phase. No call site changes.

**The seam for [19].** `modifier_sum(ruleset, state, card, field)` takes the whole GameState and the card being read, not the card's own definition. Today its body scans the Card Effects of that card's definition; ticket [19] (set-scoped modifiers) widens only that body, to the modifiers of other cards that scope over `card`, without touching `expression::read` or any caller. A modifier is active while its carrying card is in the ruleset's active zone *(Amended by ADR-0075: in any of its Active Zones)* and its `while` holds; additive modifiers commute, so no ordering rule is needed among them.

**`while` reads base values only.** This settles the question of the review of #49: when a `while` reads the very field its own `modify` changes (`while: { gte: [ self.power, 3 ] }`, `modify: { field: power, amount: -1 }`), the condition sees the base value. Reading derived values would make the derived read circular (the modifier's activity would depend on the value it changes). `expression` has a private read mode, `Derived` or `Base`, threaded through `evaluate`; `holds` and `read` are derived, `holds_base` is what `modifier_sum` evaluates a `while` with, and it never re-enters `modifier_sum`, so there is no recursion. A `while` that reads another card's modified field would also see its base value; only `self` is in scope today.

**Checked arithmetic.** The derived value and the sum of modifiers use `checked_add`; an overflow in either direction is the typed `Rejection::DerivedValueOverflow { card, field }`, never a panic or a wrap *(Amended by ADR-0032: except in the `where` of one of several alternatives of a param, where the overflow means that alternative does not fit and binding tries the next)*. Like every rejection it leaves the GameState untouched (ADR-0002) and emits no Event.

**The active zone.** Where Card Effects act is declared by the ruleset, not fixed by the engine: an optional top-level block `effects: { active_zone: <zone> }` (`RulesetDraft::effects`, `EffectsDraft`; `RulesetDefinition::effects_active_zone`). The zone must be declared (`DanglingReference` at `effects.active_zone`), the loader rejects an unknown key and a missing `active_zone`. *(Amended by ADR-0075: the block is `active_zone` or `active_zones: [<zone>, ...]`, exactly one of the two; the accessor is `effects_active_zones()`; the other key together is `ActiveZoneFormsBoth`, neither is `ActiveZoneMissing`.)* With no block no modifier is ever active: lenient, no new required key. The Effects Ruleset declares `field`.

**Partial lift of ADR-0022.** The rejection of a continuous Card Effect is lifted: `card_catalog::validate::unsupported` returns `None` for it, `CardDefinition::effects()` holds it, and the error `UnsupportedContinuousCardEffect` is deleted (ADR-0022's `UnsupportedEffect` is the precedent). The triggered rejection is unchanged. There is no set-scoped syntax yet, so nothing representable needs a new rejection here; ticket [19] introduces its own surface (the grammar and the rejection of what it does not support). The checks of the envelope (shape, `while` as a bool in the scope of `self`, `modify` of an int field) are unchanged.

**Out of scope, by design.** Non-additive modifiers (set-to-X, granting abilities) and layering, modifying instance states, and set scopes are not decided here. *(Amended by ADR-0025: set scopes are decided there, in the Modifier Scope of a Continuous Card Effect.)* Conflict with an older ADR: none beyond the lift above; ADR-0002, ADR-0010 and ADR-0015/0016 are untouched (no Event, no new state, the same refs).

**Amended by ADR-0032:** the overflow exception marked under *Checked arithmetic*.

**Realized by ADR-0025:** the widening of `modifier_sum` predicted above (set-scoped modifiers) is ADR-0025.

**Status**: accepted
