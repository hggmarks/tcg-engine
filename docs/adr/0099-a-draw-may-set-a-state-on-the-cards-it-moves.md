# A draw may set a state on the cards it moves

Amends ADR-0023 (the keys of the `draw` Action Effect). Builds on ADR-0071 (the Player of a `draw`), ADR-0072 (the Draw Count) and ADR-0008 (Instance States). Ticket [81] (#200) of the Phase L roadmap #187, which asks the maintainer for every engine addition; the maintainer allowed this one, for this ticket and for this key only (comment on #200 of 2026-12-31).

**Decision.** The Action Effect `draw` takes an optional key, `set: { state, value }`: the **Drawn State** (`Effect::Draw.set`, `DrawnState`). For each card it moves, the draw emits `CardMoved` and then, when the card's type declares the state and the value differs, `CardStateChanged`, before the next card moves. A card whose type does not declare the state moves and nothing else happens to it. A draw of 0 cards, or of an empty zone, sets nothing.

- The state must be declared by some card type (else a dangling reference at `draw.set.state`), and every card type that declares it declares it with the type of `value` (else `StateValueTypeMismatch` at `draw.set.value`), as for the other writes of a state by name. Both are checked after the Draw Count.
- `value` is a literal scalar, as in `set_state`.
- Only the Action Effect has it: the `draw` of a Setup Step or of an automatic step refuses the key.
- No Event and no Wire Format changes: both Events exist, and a Viewer who cannot see the card is told nothing about its state.

**Why.** A `draw` is the one effect that moves cards without naming them, and two rules of the Leader Ruleset (ADR-0100) name the state a card arrives with and not the card: a DON!! card is placed rested, and a given DON!! card, which is marked rested, is active again when it returns to the DON!! deck.

**Why not the YAML alone.** Both rules can be written today: a Card Choice names one of the cards, which is then moved and has its state set. The Player would be asked to pick among DON!! cards that are alike, one Answer for each card, which adds a decision the game does not have to every Game Record, to the Legal Actions of a policy and to the screen of a Player. A decision that changes nothing is not a rule, so the engine takes the key.

**Why not the alternatives.** A state reset on every move into the DON!! deck would be a rule of a zone, which the engine does not have. A `set_state` over a zone after the draw would rest every card of the cost area, not the one placed.

**Amended phrases.** none

**Out of scope, by design.** A state on the `draw` of a Setup Step or of an automatic step, several states in one draw, a value read from an Expression, and a `set` on `move`, which names its card.

**Status**: accepted
