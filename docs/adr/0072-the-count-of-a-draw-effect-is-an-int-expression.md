# The count of a draw effect is an int Expression

Amended by ADR-0081: the Leader Ruleset returns a Host's given DON!! cards from `given_don` to `cost_area` by `given_don_count` (marked where the clauses stand).

Amends ADR-0071 (its out-of-scope clause leaves "a `count` that is an expression" out), ADR-0070 (the `count` of "the `draw` of an action or a Card Effect" stays an unquoted integer of at least 1) and ADR-0023 (the `count` of the `draw` effect is "an unquoted positive integer"). Builds on ADR-0043 (an Amount is an int Expression), ADR-0013 (`InvalidCount`) and ADR-0071 (the `player` of a `draw` effect). Ticket [64] (#167) of the Phase K roadmap #164. No Event, no wire shape and no observation changes; every shipped ruleset, catalog, deck, pin, Golden Game and Golden Record other than the Leader Ruleset's is unchanged, and the Small, Effects, Response and Duel Rulesets keep literal counts.

**Decision.** The `count` of a `draw` in the `effects` of an action or of a Card Effect is a **Draw Count**: an int Expression, read when the draw runs, as the `amount` of an `add_state` is (ADR-0043): a literal, a ref, `count: { zone, player }`, `add` and `sub`. A literal below 1 is `InvalidCount` at load, as a literal 0 always was; an Expression that is not an int is `ExpressionTypeMismatch { expected: Int, found }`; every other check is the one of an `add_state` amount. The path is `.draw.count`, checked after `from` and `to`, in an action and in a Card Effect (the catalog path wraps it as before). At run time a value of 0 draws nothing, with no Event and no draw-from-empty fact; a negative value refuses the Action with `Rejection::NegativeCount { value }` (whose doc now says "a cost or a `draw` effect"), the GameState unchanged and no Events; a positive value is drawn as before, `u32::try_from(value)` saturating at `u32::MAX` so no input panics; an overflow in `add` or `sub` is `ArithmeticOverflow`.

**The model.** `Effect::Draw.count` is a `DrawCount` (was a `NonZeroU32`): a newtype over an `Expression` with `expression()`, as `Amount` is. The draft's `EffectDraft::Draw.count` is an `ExpressionDraft` (was a `u32`); the loader reads it with the Expression visitor, so a quoted `"1"` is a text (a type mismatch) and a float is a format error, where both were format errors before. The setup `draw` (a Setup Count, ADR-0070) and the automatic `draw` and `move` steps keep their own counts, which stay unquoted integers of at least 1 (or a Setup Count in setup).

**Why.** The Leader Ruleset v1 (ADR-0073) returns the cards a defeated Host carries to its owner's Mana Zone with `draw: { player: opponent, from: boost_zone, to: mana_zone, count: { ref: target.boosts } }` *(Amended by ADR-0081: it is `from: given_don, to: cost_area, count: { ref: target.given_don_count }`.)*. Without an Expression count the return would be a ladder of ten `if` effects, one per possible count, bound to the size of the mana deck. The count is read from the attack's own target, so no new primitive and no new Event is needed.

**Why not the alternatives.** A `move` of several cards would duplicate `draw` and lose `DrawFromEmptyZone`. An Expression count in automatic and setup steps would widen what ADR-0070 kept narrow without a rule that needs it: the Start return of ADR-0073 uses a literal count of 10, the size of the mana deck, and a definition-level test guards it. *(Amended by ADR-0081: it is the return of the Refresh Phase, and 10 is the size of the DON!! deck.)*

**Conflicts, amended in place.** ADR-0071 (*Out of scope, by design*: "a `count` that is an expression"), ADR-0070 (*Decision*: "and of the `draw` of an action or a Card Effect, stays an unquoted integer of at least 1") and ADR-0023 (*The `draw` effect*: "`count` an unquoted positive integer") carry an `Amended by ADR-0072:` line under their title and a marker where each clause stands. `rulesets/formats.md`, `rulesets/authoring-guide.md` and `CONTEXT.md` (*Draw Effect*, new *Draw Count*) state the count of a `draw` effect and are updated or marked. ADR-0013 (`InvalidCount` covers the `count` of a draw and of a move) is unchanged: a literal below 1 still raises it.

**Amended phrases.**
- ADR-0071: "a `count` that is an expression"
- ADR-0070: "and of the `draw` of an action or a Card Effect, stays an unquoted integer of at least 1"
- ADR-0023: "`count` an unquoted positive integer"

**Out of scope, by design.** An Expression count in a setup or automatic step, a `draw` of several Players in one effect, and a cap on the count.

**Status**: accepted
