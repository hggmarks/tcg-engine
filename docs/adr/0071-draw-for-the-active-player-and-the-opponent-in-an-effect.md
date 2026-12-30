# `draw` for the Active Player and the opponent in an effect

Amended by ADR-0091: the draw of a damage goes to the Damage Area (marked where the clauses stand).

Amended by ADR-0085: a damage of the Leader Ruleset may move the Life card to the trash, and a hit may make two such draws (marked where the clause stands).

Amended by ADR-0081: the Leader Ruleset's Life zone is `life_area` (marked where the clause stands).

Amended by ADR-0072: the `count` of a `draw` effect is an int Expression (marked where the clause stands).

Amends ADR-0023 (the `player` of a `draw` effect was `controller` alone, so `UnknownEffectPlayer` named every other value, and ADR-0041's note there that `draw` keeps its one selector) and ADR-0014 (only an automatic draw can lose). Builds on ADR-0041 (the selectors by context and `OpponentNeedsTwoPlayers`) and ADR-0014 (`draw_from_empty`). Ticket [63] (#166) of the Phase K roadmap #164. No Event, no wire shape and no observation changes; every shipped ruleset, catalog, deck, pin, Golden Game and Golden Record is unchanged.

**Decision.** The `player` of a `draw` in the `effects` of an action or of a Card Effect takes the selectors of a Player-state write that name one Player (ADR-0041): `active`, `opponent`, and `controller` where a `self` exists. In an action's `effects`, `active` is the Active Player and `opponent` is the acting Player's opponent (the Player-state selector of an action does the same); in a Card Effect, `controller` is the owner of `self`, `active` is the Active Player and `opponent` is the controller's opponent. `controller` in an action's effects stays `ControllerOutsideCardEffect`, `each` or any other value stays `UnknownEffectPlayer { player }`, and `opponent` in a ruleset that does not have exactly 2 Players is `OpponentNeedsTwoPlayers { players }`, at the path `.draw.player`, as for Player state.

**The model and the resolution.** `EffectPlayer` has three variants, `Controller`, `Active` and `Opponent` (was `Controller` alone). The resolution maps each to the `PlayerTarget` of the same name and takes the one Player with `expression::target_players`, the machinery a Player-state write already uses, so the two cannot disagree on who "the opponent" is. An empty `from` records the draw-from-empty fact for the Player who draws, as it does today, so `draw_from_empty` judges the right Player. No new Event: the cards move by `CardMoved`.

**Kept on purpose.** `EffectPlayer::Active` and the Card Effect forms of `active` and `opponent` have no consumer in v0, which uses only an action's `opponent`; they are kept, by decision of the ticket's brief, because all three selectors share one validation and one resolution arm with the Player-state selectors of ADR-0041, so a ruleset does not meet a selector that works in a write and not in a draw.

**Why.** The Leader Ruleset (ADR-0069) makes the defender of a winning attack on a Leader draw a Life card: `draw: { player: opponent, from: life, to: hand, count: 1 }` in the `attack` action's effects. *(Amended by ADR-0081: the zone is `life_area`, the Life area.)* *(Amended by ADR-0085: each damage is one `draw` of 1, to the trash for an attacker with `banish`, and an attacker with `double_attack` makes a second one.)* *(Amended by ADR-0091: the draw of a damage goes to the Damage Area, and the owner's answer says where the card goes.)* Nothing else in v0 needs it, and Phase K's cards (a hit that draws, a trigger that draws for the opponent) will.

**Why not the alternatives.** A new `move` target for a Player's top card would duplicate `draw` and lose `DrawFromEmptyZone`, the fact that makes a hit on an empty Life Zone a loss. A `draw` with a `player` selector of its own would duplicate the selectors of ADR-0041.

**Conflicts, amended in place.** ADR-0023 (the `draw` effect: "the only selector of a `draw` effect", and `UnknownEffectPlayer` for any other value, and the closing note of ADR-0041 that `draw` keeps its one selector) carries an `Amended by ADR-0071:` line under its title and a marker at each of them. ADR-0041 itself is unchanged: the note "`draw` keeps its one selector" stands in ADR-0023, where it is marked, and ADR-0041's own list of conflicts says what it amended then, which is history. ADR-0014 (*Considered and kept*: "Only Start-phase and later automatic draws can lose") carries an `Amended by ADR-0071:` line under its title and a marker at the clause. `rulesets/formats.md` and `CONTEXT.md` (*Controller*, *Draw*, *Draw Effect*, *Action Effect*) state the selectors of a `draw` effect and are updated.

**Amended phrases.**
- ADR-0023: "the only selector of a `draw` effect"
- ADR-0023: "`draw` keeps its one selector"
- ADR-0014: "Only Start-phase and later automatic draws can lose"

**Out of scope, by design.** `each` in a `draw` effect, a `draw` of several Players in one effect, a `count` that is an expression *(Amended by ADR-0072: the `count` of a `draw` effect is an int Expression, the Draw Count)*, and a draw that moves a card face-down.

**Status**: accepted
