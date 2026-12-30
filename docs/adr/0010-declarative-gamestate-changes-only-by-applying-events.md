# Declarative GameState changes only by applying Events

Amended by ADR-0092: when setup asks a Player, the Opening Position does not include the start of the first Turn (marked where the clause stands).

Amended by ADR-0047: the Events `CardMovedFaceDown` and `CardTurned` were added, and `CardMoved` lands its card face-up (marked below).

The declarative Ruleset's GameState has private fields, and the only function that changes it is `GameState::apply(&mut self, &Event)`. It checks the whole Event first, so on an error the state is unchanged (atomic). Engine Events are generic and know nothing about any ruleset: `CardCreated`, `CardMoved` *(Amended by ADR-0047: which lands its card face-up, and beside it `CardMovedFaceDown`, the same move face-down, and `CardTurned`, which turns a card in place: a card's Face changes only by these)* and `ZoneShuffled` *(Amended by ADR-0041: and `PlayerStateChanged`, the only Event that changes a Player's state, which a ruleset declares)*. Applying an Event Trace to the prior GameState (`apply_trace`) therefore reproduces the next GameState exactly. Game creation starts from an Empty GameState (Players by seat, the Active Player, the Random State of the Seed, empty zones, no Card Instances *(Amended by ADR-0041: and each Player's Player state at its `init`: the initial values are not created by an Event)*) and creates every Card Instance with a `CardCreated` Event too, so the Opening Position is a pure fold of the setup Event Trace over the Empty GameState, and creation returns both.

`ZoneShuffled` carries the full resulting order and the Random State after the shuffle, so `apply` needs no generator and replay is exact. The consequence is a rule for the future: **per-Player observations must never expose `random_state`, because it reveals future shuffles, nor the order of a hidden zone.** Hidden-information filtering is out of scope here and must respect this when it arrives. Card instance ids are assigned before the shuffle, in Deck List order, and `CardCreated` records each id's definition, so a future observation must also not let a Player link a hidden card's id to its definition (for example, through a deck to hand `CardMoved`).

`Action` and `Rejection` of the declarative Ruleset are empty enums until the first Action is added ([08]), so `transition` is `match *action {}`. There is no conflict with ADR-0002: a transition applies Events to a clone of the prior GameState, and `apply_trace` already does so. The Ruleset seam of ADR-0005 is unchanged, and creation stays off it.

**Status**: accepted

Amended by ADR-0041: the Event `PlayerStateChanged` was added, and the Empty GameState holds the initial Player state (both marked above).

Amended by ADR-0014: a `GameEnded` Event was added, the GameState holds an optional Terminal Outcome, and once it is set no Event applies. Amended by ADR-0012: the Opening Position includes the start of the first Turn when the ruleset has a turn, and `Action` and `Rejection` now have variants. *(Amended by ADR-0092: not when setup asks a Player: the Opening Position is then the position at the first question, and no Turn has begun.)* Events `TurnBegan`, `PhaseBegan`, `CardStateChanged` and `DrawFromEmptyZone` were added.
