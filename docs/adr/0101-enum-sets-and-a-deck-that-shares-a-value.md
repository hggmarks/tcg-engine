# Enum sets, and a deck that shares a value

Amends ADR-0004 (decision 1: enums and the enum set are built, an enum set is a kind of definition field and no kind of value, and a single enum value is still unsupported), ADR-0009 (a catalog gives a list for an enum set, a Deck Input may `shares`, and the check orders of a catalog and a Deck List grow), ADR-0016 (three operators join its expression list) and ADR-0025 (a Modifier Scope may carry a per-target `where`). Builds on ADR-0008 (drafts and engine-owned validation), ADR-0015 (card params) and ADR-0024 (derived reads). Ticket [82] (#201) of the Phase L roadmap #187. The Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** A card may have several values of a closed list, a rule or an effect may ask for any of them, and a deck may be held to the values of one card of it. No term of any game enters the engine.

**Enums.** A ruleset has an optional top-level list `enums: [{ id, values }]`. An **Enum** is a closed list of **Enum Values**: at least one, each an id of the identifier grammar, none twice.

**Enum sets.** A card type field `{ name, type: enum_set, of: <enum id> }` is an **Enum Set**: immutable definition data, kept apart from the field values. It is not a `FieldValue`, so no instance state, Player state, Event, observation or Wire Format form changes; an instance state or a Player state of the type stays `UnsupportedFieldType`, and so does `enum`, a single value, everywhere. A catalog gives it as a list of Enum Values: not empty, each one of the Enum and none twice. A `CardDefinition` keeps each list in the order the Enum declares, whatever the file's (`enum_sets`, `enum_set(name)`); `fields()` and `field()` stay the values alone.

**Three operators**, each allowed wherever `is_card_type` is, win conditions included:

| Operator | Gives |
|---|---|
| `has_any: [<set ref>, [<value>, ..]]` | bool: the card holds at least one of the values; the list is not empty, each a value of the Enum, none twice |
| `value_count: <set ref>` | int: how many values the card holds |
| `contains_text: [<expression>, <text>]` | bool: the text the expression gives holds the given text, which is not empty; the match is of the exact characters |

A **set ref**, `{ ref: <param>.<name> }`, resolves to an Enum Set of one Enum on every card type the param may be, as a value ref does (ADR-0016); narrowing by `is_card_type` applies, and an alternative's `where` reads the param as the card type of that alternative. A card type that declares the name as an Enum Set and as an instance state makes the ref ambiguous. An Enum Set is not a value: a ref to it anywhere else is `EnumSetNotAValue`. No modifier changes an Enum Set, so it is read alike with base values and with derived ones.

Every other place that names a field knows nothing of an Enum Set and answers as for a field the card type lacks: `modify.field` of a Continuous Card Effect is `UnknownModifyField`, the field of a lasting `modify` and a Setup Count are a dangling `FieldOrInstanceState`, and a `from_field` is `FromFieldMissing`.

**A deck that shares a value.** A Deck Input may have `shares: { field, with }`: each of its cards holds at least one value of the Enum Set `field` that the one card of the input `with` holds. `with` is a declared input, not this one, of `size: 1`; `field` is an Enum Set of one Enum on every card type of both inputs. A card with one value is legal beside a card with several that include it, and a card with several is legal when one of them is shared.

**A per-target `where`.** A Modifier Scope may carry `where`, a bool expression with exactly one name in scope, `target`, the card the modifier may reach. It has no `self`; a Player is named as in any Card Effect, read for the carrier (`player: controller`, `opponent`, `active`, `own_turn`). It is read with **base values**, as a `while` is (ADR-0024), so a derived read still never needs a derived read, which was ADR-0025's reason to hold no expression. It runs after the filters of zone, card type, owner and self, and before the `while`.

**Check orders**, the first error winning (also in `rulesets/formats.md`):

- *Ruleset:* the zones, then the `enums`, each its id against the grammar, then against the earlier ones, then its values not empty, then each value against the grammar and the earlier ones; then the card types. A field: its name as before (grammar, repeat, reserved), then its type supported, then `of` there for an `enum_set` (`EnumSetWithoutEnum`) and for no other type (`OfOutsideEnumSet`), then `of` declared. Once every Deck Input is valid, and before setup, the `shares` of each in declared order, so that `with` may be a later input: `with` declared, then not the input itself (`SharesWithItself`), then of size 1 (`SharesWithSeveralCards`), then `field` on each card type of this input and then of `with`'s, in declared order: a declared value or instance state (`NotAnEnumSet`), no field or state of that name, `face` included (`DanglingReference`), or of another Enum (`InconsistentReference`).
- *Operators:* the operands in order, each with its own errors, and then the type rule of the operator (ADR-0016). `has_any`: the set ref, then the list not empty, then each value, unknown to the Enum and then repeated. `contains_text`: the errors of the text expression, then the empty text (`EmptyText`), then the type the expression gives (`ExpressionTypeMismatch`).
- *Modifier Scope:* `zone`, `card_type`, `owner`, `where`, then `modify`.
- *Catalog, per field of a card:* repeat, unknown name, shape (`EnumSetExpected`, `ValueExpected`), then the value's type, or for a set: empty (`EmptyEnumSet`), then each value, unknown to the Enum and then repeated. The missing fields come last, values and sets together, in the order the card type declares them.
- *Deck List:* every check of ADR-0009, the missing inputs included, and then the `shares`, over the ruleset's inputs in their order and each input's entries in file order: `NoSharedValue { card, field, with }` names the first card that shares none.

The loader reads the new keys strictly, as the others: an unknown key or a wrong shape is a syntax error, and a null `of` or `shares` is no absent key. The engine checks what the values mean.

**Amended phrases.**
- ADR-0025: "There is no per-target `where`"

**Out of scope, by design.** A single `enum` value; `or`; a `where` on `count` and a search of a deck or a Hand ([83]); a changed `cost` of a card ([85]); a name, a type or an attribute a card gets from its text; an effect that changes the deck rules; an Enum Set that changes during a Game; any change to a frozen ruleset; the check page.

**Status**: accepted
