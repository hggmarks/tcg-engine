# TCG Engine

The domain context for a generic, deterministic Trading Card Game runtime.

## Core Runtime Concepts

**Game**:
A single bounded execution of a ruleset involving an ordered set of Players.
_Avoid_: Match

**Runtime**:
The game-agnostic execution boundary that validates player intent and produces the next game state.

**GameState**:
The complete state of one running game at a point in time.

**Ruleset**:
The game-specific definition of legal actions and state transitions that the generic Runtime invokes.
_Avoid_: Ruleset for the typed data model; that is the RulesetDefinition.

**Action**:
A description of player or system intent, without execution logic.

**Event Trace**:
The ordered record of Events produced while an accepted Action changes a GameState, or while Game creation sets up the opening position. Applying it to the prior GameState reproduces the next one.

**Deterministic Execution**:
Execution where the same initial GameState, **Random State**, and Action sequence produce the same Event Trace and final GameState.

**Random State**:
The seeded pseudo-random generator state held inside a GameState, and the engine's only source of randomness *(Amended by ADR-0059: of game execution; the Uniform Random Policy, a caller, draws from a separate `RandomState` of its own that no transition reads)*; it is a plain value advanced explicitly, never a hidden global.

**Seed**:
The 64-bit value from which a Random State is created; the same Seed always yields the same sequence.

**Toy Ruleset**:
The intentionally small, game-agnostic proving scenario used to validate the first Runtime increment.

**Turn**:
A period of play owned by one active Player, ending when the rules accept that Player's `PassTurn` Action. *(Amended by ADR-0042: it has one or more Action Phases, in each of which the Game waits for the Player in turn, and it ends through End Turn from any of them.)*

**Turn Number**:
The 1-based count of Turns since the Game began. Every accepted `PassTurn` increments it. The declarative GameState holds it as an optional value (absent until the first Turn begins), and the First Turn condition is true when it is 1.

**PassTurn**:
An Action by the Active Player that ends their Turn, makes the next Player in the cyclic Player Order active and increments the Turn Number.

**TurnPassed**:
The Toy Ruleset's Event fact (the declarative Ruleset uses TurnBegan) that an accepted PassTurn ended a Turn, including the previous and next Active Player and the resulting Turn Number.

**State Transition**:
The atomic application of one Action to a GameState, yielding either a new GameState and Event Trace or an error with no state change.

**Rejection**:
The typed error a Ruleset returns for an Action it does not accept; the GameState is unchanged and no Events are produced.

**Unknown Player**:
A Rejection: an Action names a Player who is not in the Player Order.

**Not Active Player**:
A Rejection of the Toy Ruleset: the Player performing an Action is not the Active Player. The declarative Ruleset's is the more general Not Deciding Player.

**Self-Target**:
A Rejection: a DealDamage Action whose source and target are the same Player.

**Non-Positive Amount**:
A Rejection: a DealDamage Action whose amount is zero or negative.

**LifeTotal Underflow**:
A Rejection: a DealDamage Action that would take the target's LifeTotal below the minimum representable value.

**Turn Number Overflow**:
A Rejection: a PassTurn Action that would take the Turn Number above the maximum representable value.

**Domain Fact**:
Information that defines the game at a point in time and is therefore eligible to belong in GameState or its Event Trace.

**Legality**:
The Ruleset's determination that an Action is permitted in the current GameState. In the declarative Ruleset it includes that the Action's Player is the Deciding Player, and that a Declared Action is taken only while no decision is pending and an Answer only while one is (ADR-0033). *(Amended by ADR-0093: but for a Concede, which is permitted to either Player at any moment of a Game that is on, while a decision is pending too.)*

**Player Order**:
The canonical, ordered membership of Players in a GameState, used to determine cyclic turn succession.

**Active Player**:
The Player whose turn currently owns the next legal turn action.

**Player**:
A participant identified by a strongly typed identity and positioned in the immutable Player Order.

**PlayerState**:
The domain facts owned by one Player during a Game. In the Toy Ruleset it is typed: that Player's identity and LifeTotal. *(Amended by ADR-0041: the declarative Ruleset has a generic counterpart, the values of the ruleset's Player-State Schemas held by the GameState in Player order, each Player's list in the order of the schemas; `GameState::player_state(player)` and `player_state_value(player, state)` read it, and the Event `PlayerStateChanged` is the only way it changes. It is fully public.)*

**Player-State Schema**:
The id, Field Type (`int` or `bool`) and initial value (`init`) of one value every Player holds, declared by the ruleset's top-level `player_state` list (ADR-0041), beside the Instance-State Schemas of the card types. The engine names none: Life Points are a ruleset notion. Every Player starts with each at its `init`, in the Empty GameState; an absent `player_state` means none.

**Player Ref**:
`{ ref: player.<id>, player: <selector> }`: an expression that reads one Player's value of the Player state `<id>` (ADR-0041). The one expression map with two keys; `player` is a reserved id (`ReservedId`) so the ref cannot be a param. Without the `player:` key it is `MissingPlayerSelector`; the selectors depend on the context (see Player Selector).

**PlayerStateChanged**:
The Event that the Player state `state` of `player` changed to `value`. Emitted only when the value actually changes, one per Player in seat order for `each`; applying it needs the Player, the state and a value of the type of the current one (`UnknownPlayer`, `UnknownPlayerState`, `PlayerStateTypeMismatch`). Observed in full (ADR-0041).

**LifeTotal**:
A signed numeric measure of a Player's remaining life; it may become negative without ending the Game.

**DealDamage**:
An Action by the Active Player that reduces the opposing Player's LifeTotal by a positive amount.

**DamageDealt**:
The Event fact that an accepted DealDamage Action reduced a target Player's LifeTotal, including source, target, amount, and resulting LifeTotal.

**Terminal Outcome**:
How a Game ended. In the declarative Ruleset it is `GameState::outcome()`, absent while the Game is on, and holds the Losses and the winners: the Players who did not lose. It is set by applying `GameEnded` (ADR-0014). The Toy Ruleset has none.

## Ruleset Definitions

**RulesetDefinition**:
The validated, typed data model of a ruleset's structure: meta, parameters, zones, card types and deck inputs. It is data, not behavior; the Ruleset is the behavioral seam.
_Avoid_: Ruleset (for this model)

**Ruleset Draft**:
The plain, unchecked data a frontend fills (strings for ids, no invariants) and hands to `RulesetDefinition::validate`.

**Loader**:
The component that turns file text into a Ruleset Draft and checks syntax only; every semantic check belongs to the engine. It also computes the **Content Hash** of the text it is given and fills the draft with it (ADR-0054).

**Definition Path**:
The location of an element in a Ruleset Definition, Card Catalog or Deck List, such as `card_types[creature].fields[cost]` or `inputs[1].cards[3]`; semantic errors address declarations by id and references (deck list elements) by position, syntax errors by position.

**Zone**:
A named place where cards are held, with a Visibility and an ordered flag. A shuffle, a draw and a move step that take cards from the Top take them only from an ordered zone, which validation enforces (ADR-0013); a destination may be unordered. A `move` effect of an action takes a named card from any zone.

**Visibility**:
Who may see a Zone's cards: `public` every Viewer, `owner` only the Zone's owner, `hidden` nobody, its owner included. A Viewer who cannot see a zone still sees its card count (ADR-0004, ADR-0028). To see a card is to hold an Observed Card for it, which is to be in a zone one sees; it is not to know its Card Definition: a face-down card of another Player in a public zone is seen and not known (a Concealed Card, ADR-0048).

**Card Type**:
A kind of card with a Field Schema list, an Instance-State Schema list and an effects flag.

**Field Schema**:
The name and Field Type of one immutable definition field of a Card Type. *(Amended by ADR-0101: a field of an Enum Set also names its Enum, `of`.)*

**Field Type**:
One of the closed set of field data types. `int`, `bool` and `text` are supported; `enum` and `enum set` are recognized but rejected as unsupported. *(Amended by ADR-0101: `enum set` is supported for a definition field, which is then an Enum Set; `enum`, a single value, is still unsupported, and an instance state or a Player state of either type is still rejected.)*

**Enum**:
A closed list of Enum Values a ruleset declares in `enums` (ADR-0101): an id and at least one value, none twice. The Leader Ruleset has `colour`, `attribute` and `card_trait` (ADR-0102).

**Enum Value**:
One value of an Enum, named by an Identifier. It is data of the ruleset, and the engine gives it no meaning (ADR-0101).

**Enum Set**:
The values of one Enum that a Card Definition holds in a field of type `enum_set`: at least one, none twice, kept in the order the Enum declares (ADR-0101). It is immutable definition data and no FieldValue. It is asked about with `has_any` (does it hold any of these values) and `value_count` (how many it holds), through a set ref, `{ ref: <param>.<name> }`.

**Instance-State Schema**:
The name, Field Type and Initializer of one value that changes during a Game and belongs to a card instance.

**Initializer**:
How an instance-state value starts: a literal of the declared type, or the value of a same-typed field of the same Card Type (`from_field`).

**Deck Input**:
A declared source of cards for a Game: the allowed Card Types (at least one, without repeats), a size of at least 1, an optional Copy Limit and the destination Zone. *(Amended by ADR-0101: and it may have a `shares`, a Shared Value.)*

**Shared Value**:
`shares: { field, with }` of a Deck Input (ADR-0101): each card of the input holds at least one value of the Enum Set `field` that the card of the input `with`, an input of size 1, holds. In the Leader Ruleset each card of the main deck shares a colour with the Leader (ADR-0102). A card that shares none refuses the Deck List (`NoSharedValue`).

**Player Position**:
A 0-based position in the Player Order, such as the starting player.

**FieldValue**:
A value of one of the supported Field Types: a bool, an integer or a text. Its kind comes from the YAML scalar, so `5` is an integer and `"5"` is a text; int values have no minimum or maximum yet. *(Amended by ADR-0101: an Enum Set is no FieldValue.)*

**Player Count**:
The number of Players in a Game, as the ruleset's `parameters.players`; at least 1.

## Card Catalogs and Deck Lists

**Identifier**:
A declared name (ruleset id, zone, card type, field name, instance-state name, Deck Input, card) matching `[a-z][a-z0-9_]*` and not `true`, `false` or `null`, whether or not the YAML scalar is quoted. The engine checks it; a reference that breaks it fails as a dangling reference, except the text of a Ref, which fails as `InvalidReference` (ADR-0015).

**Card Catalog**:
The validated, typed set of Card Definitions of one ruleset id and version, in file order. It is built only by `CardCatalog::validate` against an already loaded Ruleset Definition (stage 2 of loading). Its `CatalogMeta` holds the ruleset id and version it targets and the **Content Hash** of the catalog file *(Amended by ADR-0054: the Content Hash is new)*.

**Card Definition**:
The immutable definition of a card: its Card Id, its Card Type and one FieldValue per field of that type, kept in the schema order of the type, and its Card Effects, of any of three shapes (ADR-0022, ADR-0023, ADR-0024; *Amended by ADR-0038: the third shape is the activated one*). It is distinct from a card instance, which is runtime state. *(Amended by ADR-0090: and a fourth, the named one.)* *(Amended by ADR-0101: and it keeps each Enum Set of its card type, apart from the field values.)*

**Card Id**:
The Identifier of a Card Definition, unique within its Card Catalog.

**Deck List**:
The validated, typed cards one Player provides for every Deck Input of a ruleset. It is Game input, built only by `DeckList::validate`, so a Deck List is always legal. It keeps its inputs in the ruleset's input order and the entries of each input in file order. *(Amended by ADR-0101: a legal Deck List meets every Shared Value too.)*

**Deck Entry**:
A Card Id and a count of at least 1 in a Deck List. A card is listed once per input; entries are never summed.

**Copy Limit**:
A Deck Input's optional `max_copies`: the most copies of one Card Definition an input may hold. It is at least 1 and at most the input's size; an absent key means no limit.

## Declarative Games

**Declarative Ruleset**:
The Ruleset that interprets a RulesetDefinition and a Card Catalog. Its GameState changes only by Event Application. Its Action is a Declared Action (a Player, an Action Definition id and one Argument per Action Parameter), an Answer (a Player and an Answer) a Pass *(Amended by ADR-0037)* or an Activate *(Amended by ADR-0038)*, and its Rejection is one of Game Over (checked before every other), Unknown Player, Not Deciding Player, Declared While Decision Pending, Pass While Decision Pending, Pass Without Window, Action Not In Window, Card Already Tapped *(the last four added by ADR-0037)*, Activate While Decision Pending, Activate Without Window, Abilities Not In Window, Not An Activated Ability *(the last four added by ADR-0038)*, No Decision Pending, Option Out Of Range, Wrong Answer Kind, Card Not Candidate, ChoiceOutsideTriggeredEffect (an internal inconsistency: a ruleset action's effects paused) *(Amended by ADR-0090: an action's effects may pause; it is for effects that cannot, and Paused Effect Mismatch (`PausedEffectMismatch`) is the inconsistency of a pause of an action that has no card to name.)*, Unknown Action, Action Not In Current Phase, Argument Count Mismatch, Unknown Card, Card Bound Twice *(added by ADR-0044)*, Not Card Owner, Not Opponent Card, Card Not In Zone, Wrong Card Type, Where Condition Not Met, No Alternative Matched, Negative Count, Not Enough Untapped Cards, State Overflow, Turn Number Overflow, EventRejected, CardDataMismatch, ExpressionTypeMismatch or UnboundParam (ADR-0012, ADR-0014, ADR-0015, ADR-0016). It lists its Legal Actions, filtered through its own `transition` (ADR-0018). *(Amended by ADR-0093: or a Concede, which either Player may take at any time and which is never listed.)* *(Amended by ADR-0092: setup may pause too, with an Answer to it; the Rejections include Setup Not Completed (`SetupNotCompleted`); and Paused Effect Mismatch is also the inconsistency of a setup pause: at a step that is not a `redraw`, inside a branch, or naming a Player who is not the Deciding Player.)*

**EventRejected**:
A declarative Rejection for an internal inconsistency: an Event the Ruleset generated was rejected because the GameState does not fit this Ruleset. It is never expected.

**CardDataMismatch**:
A declarative Rejection for an internal inconsistency: a card's definition is missing from the catalog, or a Ref reads a value the card does not have or of another type. It is never expected, and it is only for card data.

**ExpressionTypeMismatch**:
A declarative Rejection for an internal inconsistency: an Expression evaluated to a value of another type than its operator or slot needs. Validation guarantees the types, so it is never expected. *(Its load-time counterpart, the Definition Error `ExpressionTypeMismatch { expected, found }`, is reported at the operand or slot of the wrong type: since ADR-0043 also at a non-int operand of `add` or `sub`, and at an `amount` that is not an int.)*

**UnboundParam**:
A declarative Rejection for an internal inconsistency: a Ref names a parameter that no Argument was bound to. Validation guarantees every Ref names a parameter of its action, so it is never expected.

**Seat**:
A Player's 0-based position in the Player Order. `PlayerId(n)` sits at seat `n`, and Deck List `n` belongs to seat `n`.

**Setup**:
The Setup Steps of a ruleset, run once after the cards of the Deck Lists are placed. Absent means no steps. *(Amended by ADR-0092: a Setup Step may ask a Player, the redraw; setup then waits and goes on in the transition of the Answer.)*

**Setup Step**:
One entry of the ruleset's `setup`: a single-key map naming a primitive (`shuffle` or `draw`, *Amended by ADR-0041: or `set_state` or `add_state` of a Player state*) and its arguments. *(Amended by ADR-0092: or `redraw`.)*

**Shuffle**:
A Setup Step that reorders a zone of each selected Player with the GameState's Random State. It emits one `ZoneShuffled` per Player, even for a zone of 0 or 1 cards.

**Draw**:
A step that moves `count` cards, one at a time, from the Top of an explicit `from` zone onto the Top of an explicit `to` zone. As a Setup Step, drawing from an empty zone fails Game creation. In an Automatic Step it draws nothing more for that Player and emits one `DrawFromEmptyZone` per Player, and the transition succeeds. *(Amended by ADR-0070: as a Setup Step its `count` may be a Setup Count; amended by ADR-0071: an Action Effect `draw` takes `player: controller`, `active` or `opponent`.)*

**Redraw**:
The Setup Step `redraw: { player, from, to }` (ADR-0092): each selected Player is asked, in seat order, once, whether to redraw. On yes every card of `to` goes back onto `from`, the bottom card first, `from` is shuffled with the Game's Random State and as many cards as were returned are drawn onto `to`; on no nothing happens. The Leader Ruleset calls it the mulligan; the engine does not.

**Player Selector**:
The value of a step's `player` key, accepted by Setup Steps and Automatic Steps alike. `each` is every Player in seat order, and a step runs fully for one Player before the next. `active` is the Active Player of the GameState (the starting Player during setup). *(Amended by ADR-0041: a `player:` key also selects the Players of a Player-state write and the Player of a Player Ref, and the selectors depend on the context. Setup and automatic steps: `each`, `active`. Actions (param `where`, costs, effects): a read takes `active` and `opponent`, the acting Player's opponent; a write takes those plus `each`; `controller` is `ControllerOutsideCardEffect`. Card Effects (a triggered `if` and `do`, an activated ability, a continuous `while`): a read takes `controller`, `opponent`, the controller's opponent, and `active`; a write takes those plus `each`. Any other selector is `UnknownPlayerSelector`, and `opponent` needs exactly 2 Players, `OpponentNeedsTwoPlayers`.)*

**Top**:
The end of a zone's list. Placing a card appends it, so the first card placed is at the bottom; a draw takes the last card.

**Card Instance**:
A card in a running Game: owner, Card Definition, mutable instance state, initialized per the card type's schema in schema order, and its Face. It does not store its location, which is derived from the zones.

**Face**:
Which way a Card Instance faces, `Up` or `Down` (`ruleset_definition::Face`, `CardInstance::face()`, ADR-0047). Every card is created `Up`; the Face changes only by the Events `CardMovedFaceDown` and `CardTurned` (a `CardMoved` lands its card face-up). It is the engine's, not an instance state a ruleset declares: `<card>.face` reads it as the text `"up"` or `"down"` in any expression, and a card type may not declare a field or an instance state named `face` (`ReservedName`). A face-down card exists only in a `public` zone, as far as the steps go (`move ... face: down` into a non-public zone is `FaceDownIntoNonPublicZone`); the `turn` step has no zone check.

**CardMovedFaceDown**:
The Event that a card left `from` and went onto the Top of `to` **face-down**, atomically, both zones of the same Player (ADR-0047): `CardMoved` with the Face `Down`, so the identity of the card never shows between a move and a turn. Like `CardMoved` it makes every Stack Item that bound the card Fizzle. A `move: { card, to, face: down }` step emits it.

**CardTurned**:
The Event that a card turned in place to a Face (`CardTurned { card, face }`, ADR-0047). It is no move: no Stack Item Fizzles and no zone changes. A `turn: { card, face }` step emits it only for a Face that changes; applying it to the Face the card has is accepted and changes nothing.

**Card Instance Id**:
The identity of a Card Instance, dense from 0 in creation order: seat 0 first, then for each seat the Deck Inputs in ruleset order, the Deck List entries in file order, each entry `count` times.

**CardCreated**:
The Event that a Card Instance came into being on the Top of its owner's zone.

**CardMoved**:
The Event that a card left `from`, wherever it was in that list, and went onto the Top of `to`; both zones belong to the same Player. An action's `move` takes `from` from the GameState (`GameState::zone_of`), the zone that holds the card.

**ZoneShuffled**:
The Event that a zone was reordered. It carries the complete resulting order and the Random State after the shuffle, so replay is exact. Observations must never expose its Random State, nor the order of a hidden zone (ADR-0010).

**Apply Error**:
The typed error `GameState::apply` returns for an Event that does not fit the GameState; the state is unchanged. Its `UnknownPlayer` is not the Action Rejection of the same name.

**Event Application**:
`GameState::apply`, the single atomic function through which a declarative GameState changes. A rejected Event leaves the state unchanged.

**Empty GameState**:
The state Game creation starts from: Players by seat, the Active Player, the Random State of the Seed, every zone empty, no Card Instances and each Player's Player state at the `init` of its Player-State Schemas (ADR-0041): no Event creates the initial values.

**Opening Position**:
The GameState after Game creation: cards placed, setup run, and, if the ruleset has a turn, the first Turn has begun and waits in its first Action Phase. Without a turn, no Turn has begun. Win conditions are evaluated at the end of creation, so it may already hold a Terminal Outcome. *(Amended by ADR-0092: when setup asks a Player, it is the position at the first question: a Pending Decision, no Turn and no phase. The first Turn then begins in the transition that takes the last Answer, and the win conditions are evaluated at the end of that transition, not while setup waits.)*

**Game Creation**:
`DeclarativeRuleset::create_game`: from one Deck List per seat and a Seed it returns the Empty GameState and the Opening Position with its setup Event Trace. It is not on the Ruleset seam (ADR-0005). *(Amended by ADR-0092: it runs setup up to the first question a Player is asked, whose `DecisionPending` is then the last Event of the setup trace. Before it returns such a position it runs the rest of setup on a copy, every remaining question answered no, and fails as it would have if that fails.)*

## The Turn Cycle

**Phase**:
One segment of a Turn, addressed by a Phase Id unique among the phases. It is either an Automatic Phase or an Action Phase *(Amended by ADR-0042: a Turn has one or more of the latter)*.

**Automatic Phase**:
A phase with an `automatic` list of Automatic Steps, run in order when the phase begins.

**Action Phase**:
A phase with `actions` where the Game waits for the Active Player. A turn has exactly one (ADR-0012) *(Superseded by ADR-0042: one or more; no action phase is `NoActionPhase`)*. The Game leaves it through End Turn, or through Advance Phase to the next one, so each lists at least one action that ends the Turn, and every declared action is listed by some action phase or by a Response Window (ADR-0027: `NoTurnEndingAction`, `UnlistedAction`; *Amended by ADR-0037: a window's `actions` list an action too, and while a window is open the Game waits in this phase for the Player with Priority*). Each action phase lists its own actions: an action of another one is Action Not In Current Phase.

**Automatic Step**:
One entry of an Automatic Phase: a single-key map naming a primitive (Untap, Set State, Draw, Move) or an If Step *(Amended by ADR-0041: Set State without `zone` and Add State write Player state)*. *(Amended by ADR-0086: or End Lasting, which ends Lasting Effects, and an Untap may skip the cards under a Prohibition.)*

**Untap**:
An Automatic Step that sets `tapped` to false on the cards of the listed zones of each selected Player. Like Set State, it touches only cards whose card type declares the state, and emits `CardStateChanged` only for a value that changes. *(Amended by ADR-0086: with `unless_prohibited: <prohibition>` it skips the cards under that Prohibition.)*

**Set State**:
An Automatic Step that sets an instance state to a value on every card of a zone of each selected Player whose card type declares it.

**Move**:
An Automatic Step that moves up to `count` cards, one at a time, from the Top of an ordered `from` zone onto the Top of `to`. It moves the cards there are (that is how the mana deck runs out) and emits no fact for a missing card. `position` is `top`, the Top of the source zone.

**Condition**:
What an automatic If Step tests when it runs. The only one is First Turn. (The `if` of an Action Effect and the `where` of a param test an Expression instead, which has a First Turn of its own, ADR-0042.)

**First Turn**:
The Condition that holds when the Turn Number is 1, the Game's first Turn; the Small Ruleset uses it so that the starting Player skips the Start-phase draw on that Turn only. *(Amended by ADR-0042: `first_turn: {}` is also a bool Expression with the same meaning, so a `where` can say "not on Turn 1" as `eq: [{ first_turn: {} }, false]`; the Condition is unchanged, and neither is allowed in a win condition.)*

**If Step**:
An Automatic Step `if: <condition>` with a `then` list and an optional `else` list of Automatic Steps, run according to the Condition at the moment the step runs.

**Action Definition**:
A declared action of the ruleset: an id, a list of Action Parameters, a list of Costs and a list of Action Effects. An action without parameters or costs (`pass_turn`) is valid.

**Action Parameter**:
A card an Action supplies: a name unique within its action and one or more Param Alternatives. Written as `{ name, zone, card_type, owner?, where? }` (one alternative) or `{ name, one_of: [...] }`. Arguments bind to parameters by position; the card must fit one of the alternatives. *(Amended by ADR-0044: and the card parameters of a Declared Action are Distinct Card Parameters: one card fills at most one of them.)*

**Param Alternative**:
One way to fill an Action Parameter: `{ zone, card_type, owner?, where? }`. The card is an instance of that card type in that zone of its owner, who is the acting Player (`owner` absent) or an Opponent (`owner: opponent`), and the Where Condition holds. The first alternative the card fits binds it; an alternative whose Where Condition overflows a derived read does not fit (ADR-0032). A parameter's possible card types are those of its alternatives, in order, each once; a Ref to it must resolve on every one of them.

**Where Condition**:
The bool Expression `where` of a Param Alternative. It reads its own parameter, typed as that alternative's card type alone, and the parameters declared before it, on the GameState before the costs are paid. If it overflows a derived read, the alternative does not fit when the parameter has several alternatives, and the overflow itself (`DerivedValueOverflow`) is the Rejection when it has one (ADR-0032); *(Amended by ADR-0043: the same for an `add` or `sub` that overflows, `ArithmeticOverflow`)*.

**Opponent**:
Any Player other than the acting Player. With two Players it is the other one; the engine does not assume two.

**Expression**:
A literal scalar, a Value Ref *(Amended by ADR-0041: or a Player Ref)*, or one operator over Expressions: `eq: [a, b]` (same type), `gte: [a, b]` and `lte: [a, b]` (ints), `and: [e, ...]` (bools; `and: []` holds) and `is_card_type: [<card ref>, <card type id>]` *(Amended by ADR-0042: and `count: { zone, player }`, the Zone Count, an int, and `first_turn: {}`, a bool)* *(Amended by ADR-0043: and `gt: [a, b]` and `lt: [a, b]` (ints, bool), `add: [a, b]` and `sub: [a, b]` (two int Expressions, int, checked: an overflow is Arithmetic Overflow); no `or`, `not` or multiplication)*. The types are the Field Types and the operators give bool, except `count`, `add` and `sub`, which give an int; a Card Ref is not a value. Checked at load, depth-first and left to right. *(Amended by ADR-0075: and `own_turn: {}`, a bool Expression allowed only in a Card Effect, where it is true while a Turn is in progress and the Active Player owns `self`; anywhere else it is `OwnTurnOutsideCardEffect`. It is not a Condition and not allowed in a win condition.)* *(Amended by ADR-0086: and `prohibited: [<card ref>, <prohibition id>]`, a bool, true while a Lasting Effect forbids the Prohibition to the card.)* *(Amended by ADR-0101: and `has_any: [<set ref>, [<value>, ..]]`, a bool; `value_count: <set ref>`, an int; and `contains_text: [<expression>, <text>]`, a bool, true when the text the expression gives holds that text, character for character.)*

**Subject**:
The card type an expression Win Condition is about: the first name of its Refs (`leader` in `leader.current_life`). The expression must read exactly one *(a Player-state condition has none: it reads no card)*.

**Amount**:
What an `add_state` of an action, a cost or a Card Effect adds: an int Expression (ADR-0043; *Amended by ADR-0043:* ADR-0041's mini-language of a literal, a ref or `sub` of two is gone, and `AmountDraft` and `AmountOperand` with it). Any int Expression is one: a literal, a card's field (read with its active Field Modifiers), an instance state, a Player's state, a `count`, `add` and `sub`. Evaluated when the `add_state` runs; once for all the targets of a Player-state write. A non-int one is `ExpressionTypeMismatch { expected: Int, found }` at the amount. In a setup or an automatic step the Amount is an int literal (`InvalidAmount` otherwise).

**Add State**:
The Action Effect `add_state: { card, state, amount }`. It adds the integer `amount` *(Amended by ADR-0041: an Amount, a literal, a ref to an int or `sub` of two, evaluated when the effect runs; Amended by ADR-0043: an int Expression)* to an int instance state with checked arithmetic: an overflow in either direction is a State Overflow Rejection, and a sum equal to the current value emits no Event.

**If Effect**:
The Action Effect `if: <expression>`, `then: [effects]` and an optional `else: [effects]`, siblings of one list element, run by the Expression at the moment the effect runs. When the condition is exactly `is_card_type: [<param>, T]` it narrows the parameter's possible card types: in `then` to those that are also T (an intersection, in the parameter's order; none is a load error, Impossible Card Type, ADR-0032), in `else` to the others (unchanged if removing T would leave none).

**Argument**:
The value an Action supplies for one Action Parameter; today only a Card Instance Id.

**Ref**:
A reference inside an Action Definition to a parameter *(Amended by ADR-0041: or, with a `player:` key, a Player Ref `player.<id>`)*: `<param>` is a Card Ref (the card) and `<param>.<name>` is a Value Ref (a field of the card's definition or one of its instance states). The name is resolved at load against every possible card type of the parameter to a field or a state, of one kind and one type on all of them (`InconsistentReference` otherwise), and a name that is both is an `AmbiguousReference`. A Ref is also type-checked at load against the slot that holds it. In an expression Win Condition the first name is a card type id, the Subject.

**Cost**:
What an action pays before its effects run *(Amended by ADR-0041: a cost may also be `set_state` or `add_state` of a Player state)*: Tap (`tap: { zone, count }`), Tap Card (`tap: { card: { ref: <param> } }`: the one card, which must be untapped, else `CardAlreadyTapped { card }`; every card type its param may take declares a bool `tapped`, else `TapCardWithoutTappedState { card_type }`) and a `move` cost (`move: { card: { ref: <param> }, to: <zone> }`, with the semantics and the load checks of the `move` effect). For a pushed action the cost is paid at once and the effects wait on the Stack (ADR-0037). Paying is atomic: the whole transition runs on a clone of the GameState (ADR-0002).

**Tap**:
The Cost `tap: { zone, count }`. It needs `count` (a Value Ref to an int, so `tap.count` takes a Ref and no literal yet) untapped cards in that zone of the acting Player and taps the first `count` of them in zone list order, bottom first, even in an unordered zone. An untapped card is one whose card type declares `tapped` and whose value is false. A count of 0 taps nothing. *(Amended by ADR-0076: `count` is a Tap Count, an int Expression, a literal included, so `tap.count` is no longer only a Ref)*

**Action Effect**:
What an action does once its costs are paid, built from engine primitives: End Turn, `move: { card, to }` (the card goes from the zone it is in onto the Top of `to`, a zone of its owner), `set_state: { card, state, value }` (an Event only if the value changes), Advance Phase *(ADR-0042)*, Add State *(Amended by ADR-0041: `set_state` and `add_state` take `player: <selector>` in place of `card` to write a Player state, emitting `PlayerStateChanged`)*, **Draw Effect** (only in a Card Effect) *(Amended by ADR-0071: an action's effects may hold a Draw Effect too, with `player: active` or `opponent`, and a Card Effect's takes `controller`, `active` or `opponent`; the Leader Ruleset's `attack` reaches `life_out` that way)* and If Effect. Distinct from a **Card Effect**: an ability a Card Definition carries. The `do` of a triggered Card Effect is a list of Action Effects, except End Turn and Advance Phase. *(Amended by ADR-0086: and `lasting`, which begins a Lasting Effect, in an action or a Card Effect, and `end_lasting`, which ends them, in an action only.)* *(Amended by ADR-0090: and **Use Effect**, in an action only; an action's `effects` may hold a Choice.)*

**Card Effect**:
An ability carried by a Card Definition, one element of its `effects` list, allowed only on a card type declared `effects: true` (`EffectsNotAllowed` otherwise). It has one of three shapes, the **Card Effect envelope** *(Amended by ADR-0038: three shapes, not two)*: a **Triggered Card Effect** (`on`, optional `if`, `do`), a **Continuous Card Effect** (`while`, `modify`) or an **Activated Card Effect** (`activated`). An element with keys of two shapes is `MixedCardEffectShapes`, one with none of `on`, `while` and `activated` is `MissingCardEffectShape`. The position of an effect in the card's `effects`, counting every shape, is its **Ability Index** when it is activated. The envelope is validated by the engine against the Ruleset Definition. A Triggered Card Effect executes (ADR-0023), a Continuous one is a Derived Read (ADR-0024, ADR-0025) and an Activated one is used with `Action::Activate` (ADR-0038). Distinct from an Action Effect, which an action performs. *(Amended by ADR-0090: and a fourth shape, the **Named Card Effect** (`named: { name, do }`), which no Event wakes; an element with none of `on`, `while`, `activated` and `named` has no shape.)*

**Triggered Card Effect**:
A Card Effect `on: <Trigger Matcher>`, optional `if: <Expression>` and `do: [<Action Effects>]` with at least one effect (`MissingDo`, `EmptyDo`). When an Event matches the matcher it is enqueued, and when it fires its effects run if the condition holds (**Trigger Resolution**, below). `end_turn` anywhere in `do`, nested in an `if` effect included, is `EndTurnInCardEffect`. Its condition is checked with `self` as the only name in scope (a Self Ref); its effects with `self` and the Bound Names of the Card Choices before them (ADR-0034).

**Activated Card Effect**:
A Card Effect `activated: { if?, params?, cost?, do }` (ADR-0038; `ActivatedCardEffect::costs()`, `body()`; *Amended by ADR-0051: and `condition()` and `params()`, see Ability Condition and Ability Param*): an ability the card's controller uses as a response. `cost` is optional (none by default) and takes the action cost steps (`tap: { zone, count }`, `tap: { card }`, `move: { card, to }`) with `self` as the only name in scope, `ref: self` included; `do` has at least one effect (`MissingDo`, `EmptyDo`, at `activated.do`) with `self` *(Amended by ADR-0051: and the Ability Params)* in scope and no Choice, also nested in an `if` (`InvalidCardEffect { ChoiceOutsideTriggeredEffect }` at `activated.do[j].choose_one` or `.choose_card`); `end_turn` in it is `EndTurnInCardEffect`; an unknown cost step is the loader's unknown-key error at `activated.cost[i]`. It is usable only by the card's owner, only while the card is in the Active Zone, only inside an open Response Window whose declaration has `abilities: true`, and is always pushed (see Activate). `activated` beside `on`, `if`, `do`, `while`, `modify` or `scope` is `MixedCardEffectShapes` *(Amended by ADR-0051: the `if` and `do` of the envelope, not the ones inside `activated`)*. Inert for triggers and modifiers. *(Amended by ADR-0075: "only while the card is in the Active Zone" is in any of the Active Zones, when a ruleset has several.)* *(Amended by ADR-0076: it is also usable, by the Active Player, with no window open and the Stack empty, in an action phase whose declaration has `abilities: true`, and then it resolves at once instead of being pushed (see Phase Activate); its `tap: { zone, count }` cost takes an unquoted integer `count` as well as a ref.)*

**Named Card Effect**:
The fourth shape of a Card Effect, `named: { name, do }` (ADR-0090; `NamedCardEffect::name()`, `body()`): effects a card carries under a name that the Ruleset Definition declares in its `named_effects` list. No Event wakes it, it modifies nothing and no Player activates it: it runs only when a Use Effect names it. Its `do` is checked as that of a Triggered Card Effect, with `self` the only name in scope, and may hold Choices. A name the ruleset does not declare is a dangling reference, and two of one name on a card are `DuplicateNamedEffect`. It may repeat the `do` of another effect of the card, which is how a card's [Trigger] says to use its own [Main] or [Counter] effect. *(Amended by ADR-0100: in the Leader Ruleset a Player also runs `don_minus` by the declared action `use_don_minus`, whose effects end with a Use Effect.)*

**Use Effect**:
The Action Effect `use_effect: { card, effect }` (ADR-0090): the Named Card Effect `effect` of the card that `card` refers to runs here, before the effect after it, with `self` bound to that card and its owner as the controller. It is allowed only in the `effects` of an action, an `if` or an option there included (`UseEffectOutsideAction` elsewhere, so no effect uses another). A card without that Named Card Effect does nothing. It is no Triggered Card Effect: nothing is queued, it adds nothing to the Trigger Cap count, and the triggers its Events wake resolve after the whole action. *(Amended by ADR-0096: or at its next Moment.)* A Card Choice of it with no Candidate ends that `do` alone.

**Ability Index**:
The position of an Activated Card Effect among all the effects of its card's definition, whatever their shapes: a card with `[triggered, activated]` has its one ability at index 1. A plain `u32` in `Action::Activate` and in `StackSource::Ability` (ADR-0038).

**Activate**:
`Action::Activate { player, card, ability }`, the fourth engine Action (ADR-0038): the Player with Priority uses the ability at Ability Index `ability` of `card`. The checks run in this order after Game Over, Unknown Player and Not Deciding Player: `ActivateWhileDecisionPending`, `ActivateWithoutWindow` (the Stack is empty, the Action phase included), `AbilitiesNotInWindow { window }`, `UnknownCard { param: self }`, `NotAnActivatedAbility { card, ability }` (out of range or not activated), `NotCardOwner { param: self, .. }`, `CardNotInZone { param: self, zone: <Active Zone> }`, *(amended by ADR-0051: then `AbilityConditionNotMet { card, ability }`, then per Ability Param `NoCardBelow { param, below }`,)* then each cost in order (`CardAlreadyTapped`, `NotEnoughUntappedCards`, ...). *(Amended by ADR-0051: A face-down card is turned face-up first, see Reveal on Activate.)* The costs are paid at once with `self` bound to the card, then `ItemPushed` pushes an item with source `StackSource::Ability` and `self` *(amended by ADR-0051: and the Ability Params, in that order)* bound, each in the zone the card is in once the cost was paid, then the Trigger Resolution scans the Events. It resolves or Fizzles like any item. *(Amended by ADR-0075: `CardNotInZone { param: self, zone }` names the first Active Zone the ruleset declares, and a card in any Active Zone passes.)* *(Amended by ADR-0076: the Player is the Player with Priority in an open window, or, in a Phase Activate, the Active Player in an action phase with `abilities: true`; the check after `ActivateWhileDecisionPending` is: a window is open and it lacks `abilities` is `AbilitiesNotInWindow`, no window is open and the Stack is empty and the phase has `abilities: true` is a Phase Activate, anything else is `ActivateWithoutWindow`, whose text is unchanged; a Phase Activate pays the costs and runs the `do` at once with `self` bound, and pushes no item.)*

**Reveal on Activate**:
The engine rule (ADR-0051) that an Activate on a face-down card turns it face-up as the first Event of the transition, `CardTurned { card, face: Up }`, before its costs and its `ItemPushed`, since the Stack is public *(Amended by ADR-0076: a Phase Activate reveals first too, before its costs, but has no `ItemPushed` and never reaches the Stack)*. Everything is validated before it, so a rejection has no Events. The owner observes `CardTurned`, any other Viewer `ConcealedCardTurnedFaceUp` with the definition, before the Observed `ItemPushed`. A face-up card has nothing to reveal.

**Phase Activate**:
An `Action::Activate` taken by the Active Player while no window is open and the Stack is empty, in an action phase whose declaration has `abilities: true` (ADR-0076; `Phase::abilities()`, `current_phase_allows_abilities`). It pays the costs in order with `self` bound to the card, then runs the ability's `do` at once, in the same transition, then the Trigger Resolution and the win conditions: no `ItemPushed`, no Priority, no new Event and no Fizzle (a cost that moves `self` does not stop the `do`). The window path, an Activate by the Player with Priority in an open window, is unchanged. Its rejections are those of Activate: `AbilitiesNotInWindow` in a window without `abilities`, `ActivateWithoutWindow` in a phase without them, and `NoCardBelow` for an Ability Param, always, since the Stack is empty. The phase key is `abilities`, default false, on an action phase only (`AbilitiesInAutomaticPhase` at `turn.phases[<id>].abilities` otherwise), with the load checks `AbilitiesWithoutActiveZone` and `AbilitiesActiveZoneNotPublic { zone }` of a window.

**Once-per-Turn Ability**:
In the Leader Ruleset (ADR-0076), written [Once Per Turn], an activated ability its card's controller may use once in a Turn, written in the ruleset and not known to the engine: the card type has a bool instance state `ability_used` (init false), the ability's `if` is `eq: [{ ref: self.ability_used }, false]`, the first step of its `do` is `set_state: { card: { ref: self }, state: ability_used, value: true }`, and the End Phase sets `ability_used` to false for the Active Player's cards in the Leader area and the Character area. *(Amended by ADR-0098: in v13 for both Players, so an ability used in the opponent's Turn is there again in the next one.)* A second use is `AbilityConditionNotMet { card, ability }`. A Character that leaves the Character area has `ability_used` set to false, so where it arrives it is a new card (ADR-0083). It is exact for a Phase Activate, whose `do` runs in the transition that checks the `if`; in a window the `do` would run later, after a Pass, so a once-per-Turn ability in a window would need the state set by the cost, a card-state cost step that is not built. *(Amended by ADR-0100: an ability whose cost is DON!! -X is a Named Card Effect, the `where` of `use_don_minus` reads `ability_used`, and a second use of a [Once Per Turn] one is `NoAlternativeMatched`. A DON!! -X that is not [Once Per Turn] never sets the state. The state is one for each card, so a card may not print two [Once Per Turn] abilities, nor a [Once Per Turn] ability beside a DON!! -X that is not one.)*

**Ability Param**:
An element of an Activated Card Effect's `params`: `{ name, from_item_below: <param> }` (`AbilityParam`, `name()`, `from_item_below()`, ADR-0051). At activation it is bound to the card that the Item Below binds to `<param>`, and the new item binds it after `self`, in the zone it is in once the costs were paid, so it is a Bound Card: shown on the Observed Stack Item and a cause of Fizzle when it has left. It is bound, never chosen: an ability param of the `zone` or `one_of` form is `AbilityParamNotFromItemBelow`, a `from_item_below` on an action's param is `FromItemBelowOutsideActivatedAbility`, `self` and `player` are `ReservedId`. The `do` reads it; the `if` and the `cost` do not (`DanglingReference`). Its card type is not known at load time, so a field read is checked against every card type.

**Item Below**:
The Stack Item directly below the one an Activate pushes: the top item at the moment of the Activate. An Ability Param binds a card of it; an ability is listed only when the Item Below binds the named param to a card that has not `left` (else `NoCardBelow`).

**Ability Condition**:
The optional `if` of an Activated Card Effect (`ActivatedCardEffect::condition()`, ADR-0051): a bool expression read with only `self` in scope before the costs; `None` always holds. When it does not, the Activate is `AbilityConditionNotMet { card, ability }`, checked after the zone and before the Ability Params. A non-bool `if` is `ExpressionTypeMismatch` at `activated.if`. The Duel's traps carry `if: set_this_turn is false`.

**Continuous Card Effect**:
A Card Effect `while: <Expression>` with `modify: { field, amount }` (`MissingModify`, at `modify`) and an optional `scope`. `while` is required: an always-on effect writes `while: true`, and `scope` and `modify` with no `while` is `MissingCardEffectShape`; a `scope` beside `on`, `if`, `do` or `activated` is `MixedCardEffectShapes`. Its Field Modifier is active while the carrying card is in the Active Zone and the condition, a bool Expression checked in the scope of `self` (the carrier), holds; the condition reads base values only (ADR-0024). With no `scope` the modifier reaches the carrying card alone; with one it reaches the cards of a **Modifier Scope** (ADR-0025). *(Amended by ADR-0075: "in the Active Zone" is in any of the Active Zones.)*

**Modifier Scope**:
`scope: { zone, card_type, owner?, include_self? }` of a Continuous Card Effect: a filter, not an Expression, naming the cards its Field Modifier reaches (ADR-0025). `zone` (a declared zone, `DanglingReference` at `scope.zone`) and `card_type` (a declared card type, `DanglingReference` at `scope.card_type`) are required; `owner` is absent (the carrying card's owner, `ScopeOwner::Controller`) or `opponent` (any Player other than the carrying card's owner, `ScopeOwner::Opponent`; any other text is `UnknownOwner` at `scope.owner`); `include_self` is absent or false (the carrier is not a target) or true; it matters only when `owner` is absent (with `owner: opponent` it is accepted and changes nothing). The `owner` key has two bases: a param's is relative to the acting Player, a Modifier Scope's to the carrier's owner. A card is **reached** when it is in `zone` of its owner, its Card Definition's type is `card_type`, its owner stands in the `owner` relation to the carrier's owner, and it is not the carrier unless `include_self`. The match reads no field, so a Derived Read never recurses. The scope's `card_type` needs no `effects: true` (targets carry nothing), and `modify.field` is checked against the scope's card type, not the carrier's (`UnknownModifyField`, `ModifyFieldNotInt`, at `modify.field`). The scope is checked after `while` and before `modify`: zone, card type, then owner. *(Amended by ADR-0101: a scope may also carry `where`, a bool Expression whose one name is `target`, the card the modifier may reach. It is checked after `owner` and before `modify`, runs after the filters above and reads base values only, so a Derived Read still never needs a Derived Read.)*

**Trigger Matcher**:
What a Triggered Card Effect matches among Events, the single key of `on`: `enter: <zone>` (the card enters a declared zone, `DanglingReference` if the zone does not exist), `turn_start: {}` (the controller's Turn began) or `turned_face_up: {}` *(Amended by ADR-0050)* (the card itself was turned face-up: its own `CardTurned` to `up`, as a **Flip Effect** is, never a `CardMoved` nor a `CardMovedFaceDown` nor a turn to `down`). `enter` matches a `CardMoved` Event only, never `CardCreated`, so Game creation fires nothing, and never a `CardMovedFaceDown` (ADR-0047). Any other key is `UnknownTriggerMatcher`: the loader keeps it as `Other` and the engine rejects it. *(Amended by ADR-0075: and `moved: { from, to }` (the card itself moved from `from` to `to` by a `CardMoved`, wherever it is, as `enter` is) and `pushed: { action, param }` (an `ItemPushed` whose source is that Action pushed an item that binds the card to `param`, only while the card is in an Active Zone, and never on an `OpeningItemRebound`); they match existing Events and add none. `DanglingReference` at `on.moved.from` and `on.moved.to`, `TriggerActionNeverPushed` and `UnknownTriggerParam` at `on.pushed.action` and `on.pushed.param`.)* *(Amended by ADR-0096: and `moment: { id, player? }`, woken by a `MomentReached` of that Moment while the card is in an Active Zone; `player` is `controller` or `opponent`, relative to the card's owner, and without it either Player's.)* *(Amended by ADR-0097: `pushed` also has the form `{ action, by }`, woken by an item of that Action that the card's controller or their opponent pushed, exactly one of `param` and `by` (`PushedNeedsParamOrBy`); and `rebound: { param }` is woken by the `OpeningItemRebound` of that param to the card, while it is in an Active Zone (`ReboundParamNotInOpener`).)*

**Flip Effect**:
A Triggered Card Effect on `turned_face_up: {}` (ADR-0050): it fires when its own card is turned face-up, by a Flip Summon or by an attack on it, wherever the card is when the `CardTurned` is scanned. The Duel's are `lantern_seer` (its controller draws 1 card) and `burrow_mole` (its controller chooses a monster of the opponent's Monster Zone, a face-down one included by handle, and sends it to the Graveyard).

**Self Ref**:
`self`, the carrying card, the name in the scope of a Card Effect's `if`, `while`, `do` and, for an Activated Card Effect, `cost` *(Amended by ADR-0038)* from the start, typed as the card's own card type (exactly one possible card type). The Bound Names of Card Choices join it after their Choice (ADR-0034). `{ ref: self }` is a Card Ref and `{ ref: self.power }` a Value Ref, resolved by the machinery of Refs and Expressions (ADR-0015, ADR-0016); any name that is neither `self` nor a Bound Name in scope is a dangling reference to a param.

**Field Modifier**:
`modify: { field, amount }` of a Continuous Card Effect: an additive integer on a field of the Card Definition of the card it reaches (the carrying card, or the cards of its Modifier Scope), not on its instance state. The field must be declared by the card type it reaches (`UnknownModifyField`, an instance state included) and be an int (`ModifyFieldNotInt`); `amount` is an unquoted integer. It is **active** while its carrying card is in the Active Zone *(Amended by ADR-0075: in any of the Active Zones)* and its `while` holds, and then adds `amount` to every Derived Read of the field; additive modifiers commute. *(Amended by ADR-0086: a Lasting Effect that modifies a field adds to the same Derived Read; it is not a Field Modifier, which only a Continuous Card Effect has.)*

**Lasting Effect**:
What an effect does to one card until the ruleset ends it (ADR-0086): a `modify` of an int field by an amount evaluated once, or a Prohibition; with the Player who controls it (the acting Player of an action, or the owner of the carrying card), its Duration and the Turn it began in (`LastingEffect`, `GameState::lasting_effects`, in the order they began). The Events `LastingEffectBegan` and `LastingEffectEnded` change the list. A card that changes zone loses every Lasting Effect on it, with no Event.

**Duration**:
An id a ruleset declares (`durations`) that says when a Lasting Effect ends; the engine gives it no meaning, and an `end_lasting` of the ruleset ends the effects of one Duration and one controller (ADR-0086). The Leader Ruleset's are `battle` (the Battle that is resolving), `turn` (this Turn), `opponents_next_turn` (the end of the next Turn of the controller's opponent) and `own_next_turn` (the start of the controller's next Turn).

**Prohibition**:
An id a ruleset declares (`prohibitions`) for something a Lasting Effect forbids a card (`prohibit`); the ruleset reads it where the rule it forbids is written, by the Expression `prohibited` or by `unless_prohibited` of an Untap (ADR-0086). The Leader Ruleset's are `attack`, `block`, `become_active` and `be_koed`. A Prohibition wins over what would otherwise allow the thing.

**Derived Read**:
The value a ref gives for an int field of a card: the base value plus the amounts of the active Field Modifiers, computed at read time by `expression::read` and stored nowhere, with no Event (ADR-0024). Instance states are read as stored. A Viewer asks for one through `DeclarativeRuleset::derived_read(observer, state, observed_card, field)`, for an int field of a card it sees; it is not a method of the `Observations` trait, and its errors come in this order: `UnknownViewer`, `UnknownObservedCard`, `ObserverOutOfStep` (the card is absent or in an unseen zone), `ConcealedCard` (the card is a Concealed Card, whose definition the Viewer does not know, ADR-0048), `NotAnIntField`, and a `DerivedValueOverflow` naming the Observed Card (ADR-0028). An overflow is `DerivedValueOverflow`. The `while` of a Field Modifier is evaluated with **base values only**, so a derived read never needs another derived read. `modifier_sum(ruleset, state, card, field)` is the one seam: it adds the own modifiers of `card` (no scope, `card` in the Active Zone) and then scans the carriers in the Active Zone, in Player Order and stored zone order, for the set-scoped modifiers whose Modifier Scope reaches `card` (ADR-0025); `expression::read` and its callers are unchanged. *(Amended by ADR-0075: `modifier_sum` adds the own modifiers of `card` when it is in any Active Zone and scans the carriers over every Active Zone, in Player Order, then the Active Zones in the order declared, then stored zone order.)* *(Amended by ADR-0086: and plus the amounts of the Lasting Effects on the card on that field, in a ruleset with or without an Active Zone.)*

**Active Zone**:
`effects: { active_zone: <zone> }` of a ruleset, the zone where Card Effects act (`RulesetDefinition::effects_active_zone`; `DanglingReference` at `effects.active_zone` if undeclared). The Effects Ruleset's is `field` and the Duel Ruleset's, since v3, is `spell_trap_zone` (ADR-0044). A Field Modifier is active only while its **carrier** is there (ADR-0024); a Modifier Scope names the zone its **targets** are in, which may be any declared zone (ADR-0025). A `turn_start` trigger fires only while its card is there, while `enter: <zone>` fires on arrival in the matcher's own zone, whichever it is (the enter exception, ADR-0023 *(Amended by ADR-0050: the exception is now two: `turned_face_up` too fires wherever its card is when the `CardTurned` is scanned)* *(Amended by ADR-0075: the exception is now three: `moved` too fires wherever its card is when the `CardMoved` is scanned)*). Absent means no Card Effect is ever active: no modifier applies and no trigger is eligible, `enter` included. *(Amended by ADR-0075: the block is `effects: { active_zone: <zone> }` or `effects: { active_zones: [<zone>, ...] }`, exactly one of the two keys, and the ruleset has one Active Zone or several, every one equal (`RulesetDefinition::effects_active_zones`, `is_effects_active_zone`, which replace `effects_active_zone`); `ActiveZoneFormsBoth`, `ActiveZoneMissing`, `ActiveZonesEmpty` and `ActiveZoneRepeated` are its load errors. "There" is any of them: the Leader Ruleset v3's are `leader_zone` and `field`.)* *(Amended by ADR-0081: the Leader Ruleset's are `leader_area` and `character_area`.)* *(Amended by ADR-0084: the Leader Ruleset v7's are `leader_area`, `character_area` and `stage_area`.)* *(Amended by ADR-0096: a `moment` trigger too fires only while its card is there.)* *(Amended by ADR-0097: so do `pushed` and `rebound`; `effects: { .., lost_when_moved: true }` also drops the queued triggers of a card when it moves.)*

**Effects Ruleset**:
The ruleset of Phase C (`rulesets/effects-ruleset/`, id `effects`), derived from the Small Ruleset, which is frozen. *(Amended by ADR-0037: it is itself frozen since Phase F, by the digest test `the_effects_ruleset_is_frozen_since_phase_f`; the Response Ruleset is derived from it.)* It differs by `meta`, by `effects: true` on `creature` and by `effects.active_zone: field`; its catalog adds nine creatures that carry a triggered Card Effect (one of them, `pyre_imp`, a bounded cascade, one, `curious_owl`, an Option Choice, and two, `snare_vine` and `mind_leech`, Card Choices), two that carry a continuous one on themselves and three auras (a continuous one over a Modifier Scope). Its sample decks play all of them but `restless_shade`, which exists only to reach the Trigger Cap; `curious_owl`, `snare_vine` and `mind_leech` joined both decks, two copies each, in place of vanilla creatures (ADR-0035).

**Trigger Resolution**:
After an action's costs and effects (for a pushed action or an Activate after its costs and `ItemPushed` *(Amended by ADR-0038: an Activate)* *(Amended by ADR-0076: a Phase Activate pushes nothing: after its costs and the Events of its `do`)*, for a Pass after `ItemResolved` and the item's effects, ADR-0037), the Events of the transition are scanned in order from the first, costs included; an Event that matches a Trigger Matcher enqueues that trigger, first in first out, in the canonical order (cards of the Active Player first, then seat order, then `state.cards()` order, then the order of the card's `effects`). A trigger fires by reading its `if` and running its `do` until its end or a Choice; the Events it emits are scanned in turn, so a **cascade** queues behind the triggers already waiting. Eligibility is decided when an Event is scanned: an enqueued trigger fires even if its card has moved *(Amended by ADR-0050: so a monster that an attack turns face-up and destroys still resolves its flip effect, and its controller, the owner of the card, is the decider of a Choice it pauses at, whoever's Turn it is)*. A Resolution runs from the Action that wakes the first trigger until the queue is empty, and **spans the pauses** a Choice makes: the Events of a paused `do` are scanned only after the `do` completes, together with those after the pause, so a pause changes no order. Resolution runs only in a transition, never in Game creation, and before the win check, which runs once on the final state of every accepted transition, a pausing one included (ADR-0023, ADR-0033). *(Amended by ADR-0092: not of one that leaves setup waiting. Amended by ADR-0093: and not of a Concede.)* *(Amended by ADR-0090: the `effects` of an action, and a Named Card Effect they use, may pause too; that pause carries every Event of the transition so far as not yet scanned, so no trigger resolves until the whole action has run.)* *(Amended by ADR-0096: a Resolution also runs at each **Resolution Point**, before the next step or effect, and it ends only when nothing waits in its `then`; the Trigger Cap counts across all of them.)* *(Amended by ADR-0097: where the ruleset says `lost_when_moved`, a queued trigger is dropped when its card moves, before the move wakes its own, and a dropped trigger does not count toward the cap.)*

**Response Window**:
A window a ruleset declares with `windows: [{ id, opened_by, actions, abilities? }]` (`Window`, `WindowId`, `RulesetDefinition::windows()`; `abilities` is a bool, default false, `Window::abilities()`, *added by ADR-0038*: whether the Player with Priority may also use the activated abilities of their cards in the Active Zone, which are pushed too; `AbilitiesWithoutActiveZone` at `windows[<id>].abilities` if the ruleset declares no Active Zone, `AbilitiesActiveZoneNotPublic { zone }` there if the Active Zone is not `public`). An action named in `opened_by`, taken outside a window, is pushed and opens it; while it is open every action taken is pushed, and the Player with Priority may take only the window's `actions`, or Pass *(Amended by ADR-0038: or, if the window has `abilities: true`, Activate)*. A window is open exactly while the Stack is not empty, so it is derived: the open window is the one whose `opened_by` holds the source action of the bottom Stack Item. Windows need exactly 2 Players (`WindowsNeedTwoPlayers`) (ADR-0037). *(Amended by ADR-0051: the Duel has one, `attack_response`, opened by `attack` and `direct_attack`, with `abilities: true` and no `actions`.)* *(Amended by ADR-0074: the Leader Ruleset v2 has one, `battle`, opened by `attack`, with `actions: [block, counter]`: only the defender responds, and the attacker's only Legal Action is `Pass`.)* *(Amended by ADR-0075: the abilities of a card in any Active Zone, and `AbilitiesActiveZoneNotPublic` names the first Active Zone that is not `public`.)* *(Amended by ADR-0097: `fizzles_after: [<action>, ...]` (`Window::fizzles_after()`, default empty, `FizzlesAfterOutsideWindow`) names the actions of the window after which, once their triggers resolved, the Opening Item left alone on the Stack Fizzles if a card it bound has left, with no Pass.)* *(Amended by ADR-0098: the Leader Ruleset v13's `battle` has `fizzles_after: [attack, block]`.)*

**Stack**:
`GameState::stack()`, the Stack Items waiting to resolve, bottom first. Resolution is last in, first out. A Terminal Outcome clears it (ADR-0037). Its bottom item is the Opening Item *(added by ADR-0074)*.

**Stack Item**:
`StackItem { controller, source, bound }`: a pushed action *(Amended by ADR-0038: or an activated ability)* waiting to resolve, its controller (the Player who took it), its Stack Source and its Bound Cards in param order *(Amended by ADR-0051: for an ability, `self` then its Ability Params)*. `fizzles()` is true when any Bound Card has `left` (ADR-0037). *(Amended by ADR-0074: its Bound Cards are those of the push, except that a Rebind may replace one of the Opening Item.)*

**Stack Source**:
What put a Stack Item on the Stack: `StackSource::Action(ActionId)`, or `StackSource::Ability { card, ability }` *(Amended by ADR-0038: the second variant, which ADR-0037 announced)*, the card and Ability Index of the activated ability whose effects the item holds; the card is also bound as `self`. It is not `#[non_exhaustive]`, so every `match` on it shows where a source must be handled (ADR-0037). An observed source is an `ObservedStackSource` (see Observed Stack Item).

**Bound Card**:
`BoundCard { param, card, zone, left }`: a card a pushed action bound *(Amended by ADR-0038: or the card of an ability, as `self`; amended by ADR-0051: or an Ability Param's card)*, the zone it was in once the cost was paid (the bound-from zone unless the cost moved it), and `left`, set on every Stack Item that binds a card when it moves, even if it comes back: state, not history. An Observed Bound Card shows `None` for a card that left (ADR-0037). *(Amended by ADR-0074: a Rebind replaces a Bound Card of the Opening Item after the push, `OpeningItemRebound { param, card, zone }`, with `left` false.)*

**Push**:
Taking an action as a pushed one: its params are bound and its cost paid at once, in its own transition with the cost Events as before, then `ItemPushed { item }` is applied instead of the effects, then the Trigger Resolution (ADR-0037).

**Observed Stack Item**:
`ObservedStackItem { controller, source, bound }` (ADR-0037): the Stack is fully public. `source` is an `ObservedStackSource`: `Action(ActionId)`, or `Ability { card: Option<ObservedCard>, ability }` (ADR-0038), whose card is `None` once the `self` Bound Card has `left`, because a handle names a card only while the Viewer sees it; the source never shows a card that went to a zone the Viewer cannot see. Each `ObservedBoundCard { param, zone, card: Option<ObservedCard> }` is `None` once its card has left.

**Pass**:
`Action::Pass { player }`, the Action of the Player with Priority that resolves the top Stack Item. Its trace is `ItemResolved` (or `ItemFizzled`, then no effects), the item's effect Events, the Trigger Resolution, the pause if any, then the win conditions. Rejected as `PassWhileDecisionPending` while a decision is pending and `PassWithoutWindow` with no window open (ADR-0037). *(Amended by ADR-0088: after `ItemFizzled` the `on_fizzle` effects of the item's action, if it has any, follow in place of the effect Events.)* *(Amended by ADR-0090: the item's effects may pause, before the Trigger Resolution.)*

**Priority**:
The Player who may respond (with a window action or, with `abilities: true`, an ability) or pass while a window is open: the first Player in seat order other than the controller of the top Stack Item, the rule of `decider: opponent`; `GameState::priority()`, `None` when the Stack is empty. Derived, never stored. It applies only while no decision is pending (ADR-0037). *(Amended by ADR-0074: in the window `battle` the defender holds it after the attack is pushed, and the attacker after a response of the defender, when their only Legal Action is `Pass`; the rule is unchanged.)*

**Unanswered Window**:
An attack Response Window that closed with the opponent passing and no response pushed: in a Game's traces, a `Pass` that resolves or fizzles an `attack` item which the Action just before it pushed (ADR-0039). It is read from the Event Traces and the Game Record only, since the harness exposes no listings: it proves that the window closed with no response, not that a response was available. It is one of the five coverage counts of the Response self-play pass, each asserted at least 1 over the 1,000 pinned Seeds *(Amended by ADR-0040: asserted by the test that sums the counts of the Seed Ranges)*.

**Fizzle**:
A Stack Item whose Bound Card has left does nothing when it resolves: all or nothing, its cost is not refunded, `ItemFizzled { item }` is the first Event of the Pass in the place of `ItemResolved`, and `where` conditions are not read again (ADR-0037). *(Amended by ADR-0088: an action may list **`on_fizzle`** effects, which run after `ItemFizzled` in place of its `effects`, with the item's controller as the acting Player; no param is in scope in them, since a Bound Card has left. An item of an action without them does nothing, and an item of an ability has none.)* *(Amended by ADR-0097: where the window's `fizzles_after` checks the Opening Item, `ItemFizzled` comes in the transition that declared it or resolved a response, not only as the first Event of a Pass.)*

**Response Ruleset**:
The ruleset of Phase F (`rulesets/response-ruleset/`, id `response`), a copy of the Effects Ruleset with a `holding` zone, a `fast` field on creatures, `attack` tapping its attacker as a cost, `fast_play` and the `attack_response` window, which has `abilities: true` *(added by ADR-0038)*; two fast creatures, `swift_sparrow` and `flash_fox`, and two `skittish_hare`s, an activated ability that pays 1 mana and returns the hare to the hand *(added by ADR-0038)*, are in both sample decks. Rule decisions are made here from Phase F's ticket [34] (ADR-0037). *(Amended by ADR-0041: it is frozen since Phase G, by the digest test `the_response_ruleset_is_frozen_since_phase_g`, and the Duel Ruleset is the current one; its own `.md` says nothing of this, being frozen.)* *(Amended by ADR-0069: from Phase K's ticket [63] the Leader Ruleset is the current one; the Duel Ruleset is frozen too.)*

**Duel Ruleset**:
The second, independent ruleset (`rulesets/duel-ruleset/`, `meta.id: duel`), written from scratch with original names (ADR-0041, ticket [39]): two Players with 4000 Life Points (the Player state `life_points`) and a deck of 40 monsters of level 1 to 4 *(Amended by ADR-0044: monsters of level 1 to 8 and spells)*, a Turn of Draw (the starting Player skips Turn 1's draw), Main (Normal Summon once per Turn, `to_battle`, End Turn), Battle (Direct Attack once per monster per Turn for its ATK, End Turn) and End, and a loss at 0 Life Points or on a draw from an empty deck *(Amended by ADR-0042: v1, `meta.version: 2`: a Normal Summon only while the Monster Zone holds at most 2 monsters, and a Direct Attack only while the opponent's Monster Zone is empty and not on Turn 1)*. It has no Response Window and no Active Zone *(Amended by ADR-0044: v3 has an Active Zone, `spell_trap_zone`, for its spells; amended by ADR-0051: v6 has a Response Window, `attack_response`)*. It is the current ruleset, where rule decisions are mirrored from Phase G's ticket [39] (ADR-0041). The v0 rules (`meta.version: 1`) left out what ticket [40] (phases, capacity, no Turn-1 attack) added, which v1 has (ADR-0042); [41] (positions and combat) and [42] (tributes and spells) are still to come, as its `.md` says *(Amended by ADR-0044: v3 has [42]'s rules)*. *(Amended by ADR-0043: v2, `meta.version: 3`, has [41]'s rules: Main also lists Set Monster and Change Position, Battle also lists Attack, and a Direct Attack needs an attack-position attacker; [42] is still to come.)* *(Amended by ADR-0044: v3, `meta.version: 4`, has [42]'s rules: Main also lists the four tribute summons and sets and Play Spell, the zone Spell/Trap Zone and the card type spell exist, and the main deck admits monsters and spells; its terms are in the Duel glossary of `duel-ruleset.md`.)* *(Amended by ADR-0050: v5, `meta.version: 6`, adds flip effects: the card type `monster` is `effects: true`, the catalog gains `lantern_seer` and `burrow_mole` (Flip Effects) and each sample deck swaps four lines for them in place; the Active Zone is still `spell_trap_zone`.)* *(Amended by ADR-0051: v6, `meta.version: 7`, adds normal traps: the card type `trap`, the Main action `set_trap`, the window `attack_response`, the catalog gains `ambush_snare` and `rallying_cry` and each sample deck swaps four lines for them in place; the main deck admits `[monster, spell, trap]`.)* *(Amended by ADR-0069: it is frozen since Phase K's ticket [63], by the digest test `the_duel_ruleset_is_frozen_since_phase_k`, and rule decisions are mirrored in the Leader Ruleset from there on; its own `.md` says nothing of this, being frozen.)*

**Leader Ruleset**:
The ruleset of Phase K (`rulesets/leader-ruleset/`, `meta.id: leader`, `meta.version: 0`, ADR-0069, ticket [63]), the current ruleset where rule decisions are mirrored: the Small Ruleset's game under original names, with a Leader that attacks and is attacked, a Life Zone, a first Turn without attacks and a one-card first mana move. Each Player has a Leader (power 5, `life` 4 or 5), 50 creatures of cost 1 to 6, 10 mana cards, a hand of 5 and a Life Zone of as many cards as the Leader's `life` (a Setup Count). A winning attack on a Leader moves the top Life Card of its Player to that Player's hand; a winning attack on a Leader whose Life Zone is empty loses (`life_out`), and a draw from an empty deck loses (`deck_out`). No Game is drawn. *(Amended by ADR-0073: v1, `meta.version: 1`, adds boosting with mana, ticket [64]: the zone `boost_zone`, the instance state `boosts` on Leaders and creatures and the Main action `boost`; its terms are the Boost, the Boost Zone, the Host and the Boosted Power below.)* *(Amended by ADR-0074: v2, `meta.version: 2`, adds blockers and counters, ticket [65]: each attack opens the window `battle` for the defender; its terms are the Battle, the Battle Bonus, the Blocker and the Counter below, and the Opening Item and the Rebind.)* *(Amended by ADR-0075: v3, `meta.version: 3`, adds creature abilities, ticket [66]: the Active Zones `leader_zone` and `field`, the field `rush`, twenty-two creatures, an ability on both Leaders; its terms are the Own Turn, the Moment and Rush below.)* *(Amended by ADR-0076: v4, `meta.version: 4`, adds activated abilities used in Main, ticket [67]: the phase `main` has `abilities: true`, the instance state `ability_used` on Leaders and creatures, a third Leader `keeper_odran` and twenty-four creatures; its terms are the Phase Activate and the Once-per-Turn Ability below.)* *(Amended by ADR-0081: v5, `meta.version: 5`, takes the terms and the numbers of the game it follows, with our own card names, ticket [70]: power and counter are multiplied by 1,000, the phases `refresh`, `draw` and `don` run what `start` ran, and the zones, the card types `character` and `don` and the actions `play_character` and `give_don` have the new names; no rule of play changes. Its terms are the Character, the DON!! Card, the Life Area, Give a DON!! Card, the Given DON!! Cards, the Host and the Attack Power below.)* *(Amended by ADR-0083: v6, `meta.version: 6`, ticket [72]: a Player whose deck has no card left loses (`deck_out` is `zone_empty: deck`), with or without a draw from the empty deck; the block comes before the counters; only a K.O. wakes [On K.O.]; and a Character that leaves the Character area is a new card where it arrives (the instance state `knocked_out`). Two new Characters, `harbor_crane` and `pyre_keeper`, make twenty-six. Its terms are the Block Step and the K.O. below.)* *(Amended by ADR-0084: v7, `meta.version: 7`, ticket [73]: a Player has at most 5 Characters and 1 Stage, and plays another only by trashing one of theirs (`replace_character`, `replace_stage`); it adds the card type `stage`, the zone `stage_area`, a third Active Zone, and the Stages `banner_hall` and `archive_tower`, 2 of each in both decks. Its terms are the Stage and the Character Limit below.)* *(Amended by ADR-0085: v8, `meta.version: 8`, ticket [74]: the attack keywords [Double Attack], [Banish], [Unblockable] and [Rush: Character]. A winning attack on a Leader deals damage card by card: one Life Card, or two with [Double Attack], to its owner's hand, or to the trash with [Banish]. Five new Characters make thirty-one. Its terms are Double Attack, Banish, Unblockable and Rush: Character below.)* *(Amended by ADR-0087: v9, `meta.version: 9`, ticket [75]: effects that last a battle, a Turn or until a later Turn (the Durations `battle`, `turn`, `opponents_next_turn` and `own_next_turn`, the Prohibitions `attack`, `block`, `become_active` and `be_koed`); a counter names the card it helps; `battle_bonus` is gone. Eight new Characters make thirty-nine.)* *(Amended by ADR-0089: v10, `meta.version: 10`, ticket [76]: Event cards with [Main] or [Counter], the card type `event_card` in the main deck, five of them, and an attack whose attacker or target left Fizzles, with no comparison. Its terms are the Event card above and the Counter Step below.)* *(Amended by ADR-0091: v11, `meta.version: 11`, ticket [77]: [Trigger]. A hit moves each Life card it takes to the Damage Area and asks its owner; it adds the zones `damage_area` and `trigger_area`, the field `trigger`, the named effect `trigger`, and the Characters `tide_herald` and `reef_lancer`, forty-one in all. Its terms are the Trigger ([Trigger] of a Life card), the Damage Area and the Trigger Area below.)* *(Amended by ADR-0094: v12, `meta.version: 12`, ticket [78]: each Player may take a mulligan, returning the five cards to the Deck, which is shuffled, and drawing five, Player 0 first and before the Life cards are dealt; a Player may concede at any moment. Its terms are the Redraw and Concede.)* *(Amended by ADR-0098: v13, `meta.version: 13`, ticket [80]: timings and conditions, the Moments, a lost automatic effect and a Battle that ends where a card left; ten new Characters make fifty-one. Its terms are the Timing, the Moment, the Resolution Point and the Continuation below; the Moment named above for v3 is the Timing.)* *(Amended by ADR-0100: v14, `meta.version: 14`, ticket [81]: DON!! Conditions, DON!! Minus and effects that place or give a rested DON!! card; six new Characters.)* *(Amended by ADR-0102: v15, `meta.version: 15`, ticket [82]: the Enums `colour`, `attribute` and `card_trait`; every card but a DON!! card has colours and types, and a Leader and a Character have attributes; each card of the main deck shares a colour with the Leader; seven new Characters make sixty-four.)*

**Character**:
A card of the card type `character` of the Leader Ruleset: it is played to the Character area, attacks, blocks and counters. The frozen rulesets and the fixtures say creature or monster for their own. A Player has at most 5 in the Character area (the Character Limit).

**DON!! Card**:
A card of the card type `don` of the Leader Ruleset, 10 per Player in the DON!! deck (`don_deck`): the DON!! Phase places them in the cost area (`cost_area`), where one is rested to pay a cost or given to a Host. In the Leader Ruleset a card is **rested** when its instance state `tapped` is true and **active** when it is false; the engine's terms stay Tap and Untap. Ids say `don`, prose says DON!!. An effect may place one rested (Drawn State), a rested one may be given by an effect, and a DON!! Minus returns some to the DON!! deck, active.

**Stage**:
A card of the card type `stage` of the Leader Ruleset (ADR-0084): it is played for its cost to the Stage area (`stage_area`), of which a Player has one, and its effects act from there, the third Active Zone. It has no power, Counter Value or given DON!! cards, so it cannot attack, block, be attacked, counter or be given a DON!! card. Playing one with a Stage in play trashes that one (`replace_stage`).

**Character Limit**:
The rule that a Player has at most 5 Characters in the Character area (ADR-0084). With 5, a Character is played only by `replace_character`, which trashes one of the Player's own as the new one is played. That trashing is rule processing and not a K.O. A limit is a `where` over a Zone Count in the ruleset, known to neither the engine nor a zone; the Stage area's limit of 1 is written the same way.

**Event card**:
The game's cards of the type event, and their **[Trigger]**, are always written *Event card* and *[Trigger]*; **Event** and **Trigger** alone keep their engine meaning. In the Leader Ruleset (ADR-0089) an Event card is a card of the card type `event_card`, used from the hand by paying its cost: it goes to the trash and then has its effect, a Triggered Card Effect on its move from the hand to the trash. It is never in play. An Event card with **[Main]** is used by the Active Player in the Main Phase (`use_event_card`), one with **[Counter]** by the defender in the window `battle` (`counter_with_event_card`), where its effect resolves as the card is used. A card's [Trigger] is used only as a Life card (see Trigger ([Trigger] of a Life card)). *(Amended by ADR-0098: using one, from the hand, reaches the Moment `event_card_used` after the card's own effect; a [Trigger] that runs a [Main] effect is no use of it.)*

**Life Area**:
The hidden, ordered zone `life_area` of a Player in the Leader Ruleset that holds its Life Cards, face-down and unseen by both Players: each sees its count, and a card's identity comes into its owner's sight when a hit moves it to the Damage Area (ADR-0091), or into both Players' sight when a [Banish] hit moves it to the trash. The top is the last card dealt. A Life area at 0 is not a loss: the hit that finds it empty is (`draw_from_empty: life_area`).

**Life Card**:
A card of a Life area, dealt at setup from the top of the deck, as many as the `life` of the Player's Leader. A hit takes them from the top one at a time: one, or two with [Double Attack]. Each one a hit takes goes to the Damage Area, where its owner takes it or uses its [Trigger] (ADR-0091); [Banish] sends it to the trash with nothing asked.

**Trigger ([Trigger] of a Life card)**:
The game's keyword, written [Trigger]: the effect a Life card may have when a hit takes it. It is not a Triggered Card Effect and no Event wakes it. In the Leader Ruleset (ADR-0091) it is the Named Card Effect `trigger`, on a card whose bool field `trigger` is true. Each hit that moves a Life card to the Damage Area asks its owner: naming their Leader takes the card to their Hand, unrevealed; naming the card, which only one with `trigger` can be, moves it to the Trigger Area, uses its [Trigger] there and then trashes it, unless the effect moved it.

**Damage Area**:
The zone `damage_area` of a Player in the Leader Ruleset (ADR-0091), owner-visible and ordered: it holds the Life card a hit took while its owner decides about its [Trigger]. It is empty between two transitions except while that question is pending. The other Player sees only that a card moved.

**Trigger Area**:
The public, ordered zone `trigger_area` of a Player in the Leader Ruleset (ADR-0091): a Life card whose [Trigger] is used is there, revealed, while the [Trigger] runs. It stands for the game's being in no area: no card effect of the catalog names it.

**Give a DON!! Card**:
The Main Phase action `give_don: { card, host }` of the Leader Ruleset (ADR-0073, ADR-0081): the Active Player rests one active DON!! card of their cost area (the cost), moves it to their Given DON!! Cards and adds 1 to the `given_don_count` and 1,000 to the `given_don_power` of a Host. One card per Action, any number of times. It is rejected, with the GameState unchanged, for a rested DON!! card (`CardAlreadyTapped`), a card that is not the acting Player's DON!! card in the cost area (`NotCardOwner`, `CardNotInZone`) and a host that is not the Leader or a Character in the Character area of the acting Player (`NoAlternativeMatched` at `host`). A Card Effect may give a rested DON!! card too (`quartermaster`, ADR-0100), which pays nothing.

**Given DON!! Cards**:
The public, ordered zone `given_don` of a Player in the Leader Ruleset that holds the DON!! cards given to their Hosts; the top is the last card. Its count is the sum of the `given_don_count` of the Player's Hosts, an Invariant the net checks. Its cards return to their owner's cost area active in their owner's Refresh Phase (its first step) and, rested, as many as the `given_don_count` of a Host that leaves the Character area, K.O.'d, returned to the hand or trashed (ADR-0083). A DON!! Minus also returns one, active, to the DON!! deck and lowers the count of the Host the Player names (ADR-0100).

**Host**:
A Leader of a Player, or a Character of a Player in the Character area, that can be given a DON!! card. It counts its given cards in the instance state `given_don_count` (an int, init 0) and adds their power, 1,000 each, in `given_don_power` (an int, init 0): the two change together, so `given_don_power` is 1,000 times `given_don_count`, an Invariant the net checks. They are two states because the expression language has no multiplication (ADR-0081), a deliberate exception to calculating derived values. Given cards belong to no card instance: only the counts and the zone's cards exist, and which card was given to which Host is not kept. A DON!! Condition reads its count, and a DON!! Minus lowers it.

**Drawn State**:
The optional `set: { state, value }` of a Draw Effect (`Effect::Draw.set`, `DrawnState`, ADR-0099): each card the draw moves has that Instance State set, right after its `CardMoved`, where its card type declares the state and the value differs. A literal value; the `draw` of a Setup Step or of an automatic step has none.

**DON!! Condition** ([DON!! xX]):
A condition of a card's effect on the DON!! cards given to it: its `given_don_count` is at least X (ADR-0100). It stands in the `while` of a continuous effect, the `if` of a triggered one, read as it resolves, and the `if` of an activated one. It holds in either Player's Turn.

**DON!! Minus** (DON!! -X):
A cost of an effect in the Leader Ruleset: X DON!! cards that the Player chooses return to the DON!! deck, active, each from the cost area or from the given DON!! cards of a Host (ADR-0100). A Leader or Character with it has the field `don_minus` above 0 and the Named Card Effect `don_minus`, run by the Main Phase action `use_don_minus` once the cards have returned. It cannot be paid with fewer than X.

**Boosted Power**:
The `power` of an attacker plus its `boosts`, read in the attack comparison, the only power read of the Leader Ruleset: `gte: [{ add: [{ ref: attacker.power }, { ref: attacker.boosts }] }, { ref: target.power }]`. The attacker is always the Active Player's and the target never is, so a boost counts during its owner's Turn only; the target's `boosts` are never added. It is not a Field Modifier (ADR-0073): `modify.amount` stays an unquoted integer. *(Amended by ADR-0074: in v2 the attack compares it with the target's `power` plus the Battle Bonus, which the Counter adds to, and it resolves in the defender's Pass; the Boosted Power is still the attacker's side only.)* *(Amended by ADR-0081: it is the Attack Power below: the state the comparison adds is `given_don_power`, and `boosts` is `given_don_count`.)* *(Amended by ADR-0091: it is not the only power read: the [Trigger] of `reef_lancer` reads the power and the given DON!! cards too.)*

**Attack Power**:
The `power` of an attacker plus its `given_don_power`, read in the attack comparison, the only read of `given_don_power` (`ash_viper`'s choice reads a base `power` too): `gte: [{ add: [{ ref: attacker.power }, { ref: attacker.given_don_power }] }, { add: [{ ref: target.power }, { ref: player.battle_bonus, player: active }] }]`. Each given DON!! card adds 1,000 (ADR-0081). The attacker is always the Active Player's and the target never is, so a given DON!! card counts during its owner's Turn only. It is not a Field Modifier (ADR-0073): `modify.amount` stays an unquoted integer. *(Amended by ADR-0087: the right side of the comparison is `{ ref: target.power }`, whose Derived Read holds what the counters gave.)* *(Amended by ADR-0091: a power threshold that can resolve on the owner's Turn reads `given_don_power` too, as the [Trigger] of `reef_lancer` does.)* *(Amended by ADR-0100: a DON!! Condition reads the count of given DON!! cards in either Player's Turn.)*

**Opening Item**:
The bottom item of the Stack, the one whose Action opened the window (ADR-0074). It stays below every response until the last Pass, so it is the item a Rebind changes: a block rebinds the attack's `target`. *(Amended by ADR-0097: or until it Fizzles, left alone, where the window's `fizzles_after` says so.)*

**Rebind**:
The Action Effect `rebind: { param, card: { ref } }` (`Effect::Rebind`, ADR-0074), only meaningful in an action a Response Window lists in its `actions` and that no window opens and no phase lists: it replaces the Bound Card of `param` in the Opening Item by the given card, in the card's current zone and not `left`, and emits `OpeningItemRebound { param, card, zone }` (`ApplyError::RebindParamNotBound`, `StackEmpty`, `CardNotInZone`). It is checked when the ruleset loads: `RebindOutsideWindowAction` (also in a Card Effect, `InvalidCardEffect`), `RebindParamNotInOpener` and `RebindCardTypeMismatch`. *(Amended by ADR-0090: the card is a param of the action, never a name a Card Choice binds.)*

**Battle**:
In the Leader Ruleset (ADR-0074, ADR-0083), the three Player states `attacking`, `block_step_over` and `battle_bonus` of the attacking Player, who is the Active Player, from the attack's cost to its resolution, when its last effects clear them in the order `battle_bonus`, `block_step_over`, `attacking`. It is kept on the attacker, not on the defending card, because no effect of a defender's response can write the defender's state (ADR-0051). A Game that ends before the attack resolves (a [When Attacking] draw of the last card of the deck) leaves `attacking` set, which nothing can read. *(Amended by ADR-0087: v9 has two Battle states, `attacking` and `block_step_over`, and no `battle_bonus`; the attack's last effects end the `battle` Lasting Effects, the attacker's first, then clear the two states.)* *(Amended by ADR-0089: or to its Fizzle, when its attacker or target left in the window: the attack's `on_fizzle` effects run the same last steps.)* *(Amended by ADR-0098: in v13 the attack first reaches the Moment `battle_end`, and a Battle ends at once where its attacker or target left in the Attack or the Block Step.)*

**Battle Bonus**:
`battle_bonus`, the Counter Values added to the defending card. The comparison reads the defending power, the target's `power` plus it. A Block comes before every Counter (ADR-0083), so the counters apply to the card that defends. *(Amended by ADR-0087: gone in v9. A counter is a Lasting Effect of Duration `battle` on the card it names, and the comparison reads that card's `power`.)*

**Block Step**:
The part of a Battle window in which the defender may still block (ADR-0083): the Player state `block_step_over` of the attacker is false. A Block, a Counter or the Pass that resolves the attack ends it, and an attacker with [Unblockable] ends it as the attack is declared; no Action declines the block. *(Amended by ADR-0089: a [Counter] Event card ends it too. The part of the Battle window after it is the **Counter Step**: the defender may counter until their Pass, also when the attacker or the target has left.)* *(Amended by ADR-0098: the Battle, and so the step, ends at once where the attacker or the target leaves in it.)*

**K.O.**:
A Character leaving the Character area for the trash because a battle defeated it or an effect says it is K.O.'d (ADR-0083): the instance state `knocked_out` is true in the trash, and [On K.O.] runs. Trashing a Character any other way is not a K.O. It is the Leader Ruleset's, not the engine's. *(Amended by ADR-0087: a Character under the Prohibition `be_koed` is not K.O.'d, by a battle or by an effect; another effect may still trash it.)*

**Blocker**:
A Character of the Leader Ruleset with [Blocker] (the bool field `blocker` true). The Block action rests an active one of the defender's Character area, at most once per Battle and only in the Block Step, and Rebinds the attack's `target` to it. An attack by a card with [Unblockable] has no Block Step, so no Blocker blocks it. *(Amended by ADR-0087: nor does one under the Prohibition `block`.)*

**Counter**:
The action of the Leader Ruleset that moves a Character with a Counter Value above 0 from the defender's hand to its trash and adds the value to the Battle Bonus, any number of times per Battle, and ends the Block Step (ADR-0083). **Counter Value** is the `counter` field of a Character: 2000 for a cost of 1 or 2, 1000 for 3 or 4 and 0 for 5 or 6, which cannot counter. *(Amended by ADR-0087: the defender names the Leader or a Character of theirs that the card helps, any of them; it has the Counter Value more power during this battle.)* *(Amended by ADR-0089: a [Counter] Event card is also a way to counter, any number of times and in any order with this action; an Event card has no Counter Value.)*

**Own Turn**:
`own_turn: {}` (ADR-0075), a bool Expression of a Card Effect (`Expression::OwnTurn`): a Turn is in progress (`GameState::turn_number` is `Some`) and the Active Player is the owner of `self`. It is how "during your Turn" is written, as `while: { own_turn: {} }`; outside a Card Effect it is `OwnTurnOutsideCardEffect` at load. It reads no card state, so a Continuous Card Effect that uses it changes with the Turn alone. *(Amended by ADR-0098: [Opponent's Turn] is written as its negation, `eq: [ { own_turn: {} }, false ]`.)*

**Timing** (of an ability):
When a creature's or a Leader's triggered ability runs, in the Leader Ruleset v3 (ADR-0075), written with an existing trigger matcher: **On Play** is `on: { enter: field }`; **When Attacking** is `on: { pushed: { action: attack, param: attacker } }`, which runs in the attack's own transition, after its cost Events and the `ItemPushed`, before the defender has Priority; **When K.O.'d** is `on: { moved: { from: field, to: trash } }`, which runs after the attack item's effects, from the Trash, whatever moved the card; **During your Turn** is a Continuous Card Effect with `while: { own_turn: {} }`. *(Amended by ADR-0076: v4 adds **In Main**, an activated ability that the Active Player uses in Main and that resolves at once, see Phase Activate.)* *(Amended by ADR-0081: the moments are written [On Play], [When Attacking], [On K.O.], [Your Turn] and, for In Main, [Activate: Main], and their matchers are `enter: character_area` and `moved: { from: character_area, to: trash }`.)* *(Amended by ADR-0083: [On K.O.] runs only for a K.O., not for every move from the Character area to the trash: its trigger reads `knocked_out`.)* *(Amended by ADR-0084: in v7 a Stage has [Your Turn] and [Activate: Main] effects too; no Stage has a triggered ability.)* *(Amended by ADR-0096: this entry was named Moment, which is now the engine's term below.)* *(Amended by ADR-0098: v13 adds [End of Your Turn], `moment: { id: own_turn_end, player: controller }`; [End of Your Opponent's Turn], `{ id: opponents_turn_end, player: opponent }`; [On Block], `rebound: { param: target }`, after the block took effect; [On Your Opponent's Attack], `pushed: { action: attack, by: opponent }`; [Opponent's Turn]; and the effects at the start of a Turn or of a Main Phase, at the end of a battle and on the use of an Event card.)*

**Moment**:
A point of the rules that a ruleset names in `moments: [<id>, ...]` and reaches with `moment: <id>`: a step of an automatic phase, an effect or a cost of an action, or the key of an action phase (ADR-0096). The engine gives the ids no meaning. Reaching one emits `Event::MomentReached { player, moment }`, a public fact that changes no state, which the Trigger Matcher `moment` reads. The Leader Ruleset v13 has `turn_start`, `main_start`, `own_turn_end`, `opponents_turn_end`, `battle_end` and `event_card_used` (ADR-0098). A Moment that Turn 1 reaches inside setup wakes nothing.

**Resolution Point**:
Where a list or the Turn cycle stops for the triggers woken so far: after a `moment` step or effect, the queue drains, cascades included, pausing at Choices as usual, before the next step or effect runs (ADR-0096). A `moment` in a cost is none.

**Continuation**:
What waits for a Resolution Point, held in the `then` of the Resolution and of a Paused Resolution, the last one first (ADR-0096): `Effects`, the rest of an action's list after its `moment`; `Turn`, the rest of the Turn cycle from a step of a phase, up to the next action phase or the next Turn; or `OpeningItem`, the check of the Opening Item (ADR-0097).

**Rush**:
The bool field `rush` of a Character of the Leader Ruleset, written [Rush] (ADR-0075): a Character with it may attack on the Turn it was played, a rested Character or the Leader, where a Character with neither it nor [Rush: Character] may not. Its `attacker` alternative does not read `recently_played`; the first Leader alternative of `target` does, and a [Rush] attacker passes by the second. `attack` has an alternative for each kind of attacker, among them one that needs `rush` false and `recently_played` false, one that needs `rush` true and one that needs `rush_character` true; each needs `tapped` false (active) and the Player's `first_turn_over`.

**Double Attack**:
The bool field `double_attack` of a Leader or a Character of the Leader Ruleset, written [Double Attack] (ADR-0085): a winning attack on a Leader by it deals two damage, one Life Card after the other. Whether the Player is defeated is judged once, before the damage: a hit on an empty Life area loses, and a hit on a Life area of exactly 1 card moves that card and the Game goes on. The first card is settled, its [Trigger] run to its end if it is used, before the second moves (ADR-0091).

**Banish**:
The bool field `banish` of a Leader or a Character of the Leader Ruleset, written [Banish] (ADR-0085): the Life Cards that its hit moves go to their owner's trash, which is public, instead of being taken: nothing is asked about them (ADR-0091).

**Unblockable**:
A keyword of the Leader Ruleset, written [Unblockable] (ADR-0085): it is not a field but a triggered effect of the card that ends the Block Step as its attack is declared, by setting the attacker's `block_step_over`. Counters still apply.

**Rush: Character**:
The bool field `rush_character` of a Character of the Leader Ruleset, written [Rush: Character] (ADR-0085): on the Turn it was played it may attack a rested Character of the opponent, and not the Leader. From its next Turn it attacks as any Character does. A card that also has [Rush] is not limited.

**Draw Count**:
The `count` of a `draw` Action Effect (`DrawCount`, ADR-0072): an int Expression read when the draw runs, as an Amount is. A literal below 1 is `InvalidCount` at load, a non-int is `ExpressionTypeMismatch`; at run time a value of 0 draws nothing (no Event, no draw-from-empty fact) and a negative one refuses the Action (`NegativeCount`). The Leader Ruleset returns the given DON!! cards of a Host that leaves the Character area with `count: { ref: target.given_don_count }`, or `chosen.given_don_count`. The `count` of a setup `draw` is a Setup Count and that of an automatic step stays an unquoted positive integer.

**Tap Count**:
The `count` of a `tap: { zone, count }` Cost (`TapCount`, `CostDraft::Tap.count` an `ExpressionDraft`, ADR-0076, after Draw Count): an int Expression read when the cost is paid, so an unquoted integer (`count: 2`), `{ ref: card.cost }` and any other int Expression are accepted. A literal below 1 is `InvalidCount` at load, a non-int is `ExpressionTypeMismatch`; at run time a value of 0 taps nothing and a negative one refuses the Action (`NegativeCount`). The Leader Ruleset writes `count: 2` and `count: 1` for the cost of an ability of a Leader, which has no `cost`.

**Setup Count**:
The `count` of a `draw` in `setup` (ADR-0070): an unquoted integer of at least 1, or `{ ref: <card type>.<int field> }`, the value of that field of the drawing Player's one card of that card type, read as a `ref` reads it, with the active Field Modifiers. It is checked after `from` and `to` (`SetupCountNotOneCard` when the card type is not one card of a Player). At creation a count of 0 moves nothing, a negative one is `SetupCountNegative` and a read that fails is `SetupCountRejected`. It stands in `setup` only.

**Arithmetic Overflow**:
The Rejection `ArithmeticOverflow`: an `add` or a `sub` Expression whose result does not fit an int (ADR-0041 for `sub` in an Amount, widened by ADR-0043 to `add` and `sub` anywhere). It leaves the GameState untouched and emits no Event; in the `where` of one of several alternatives the alternative does not fit, with one alternative it is the Rejection (ADR-0032, ADR-0043).

**End Turn In Pushed Action**:
A Definition Error at an `end_turn` in the effects of a pushed action (one a Response Window lists or opens), at its own path, such as `actions[x].effects[1]`: its effects run on a Pass, which does not leave the Action phase (ADR-0037; *Amended by ADR-0042: any action phase*).

**Pushed Card Not Public**:
A Definition Error at a card param of a pushed action, or at its `one_of[i]` alternative, whose card is not in a `public` zone once the costs are paid: the zone is the `to` of the param's last `move` cost if it has one, else the zone of the alternative. `PushedCardNotPublic { param, zone }` with that zone. The Stack is public, so the bound cards must be seen by every Player (ADR-0037). *(Amended by ADR-0038: the same error is reported for the `self` of an activated ability whose last `move: self` cost ends in a zone that is not `public`, at `cards[x].effects[i].activated.cost[k].move.to`, wrapped in `InvalidCardEffect`.)*

**Duplicate Window Opener**:
A Definition Error at an action named in the `opened_by` of two Response Windows, or twice in one, at the later one (`windows[second].opened_by[0]`); `first` is the earlier (ADR-0037).

**Stack Not Empty**:
The Apply Error of a `TurnBegan` or `PhaseBegan` while the Stack holds an item: a window closes before the Turn goes on (ADR-0037). Its siblings are `StackEmpty` (an item resolves on an empty Stack), `NotTopItem` and `FizzleMismatch` (the item's Fizzle state does not fit the Event, or an `ItemPushed` of an item that already has a card that left).

**Trigger Cap**:
The hard limit of trigger resolutions in one Resolution: 100, counted across its pauses (the Paused Resolution carries the count, which an Answer does not reset). Every trigger taken from the queue counts, one whose `if` is false included. The 101st rejects the whole transition, the Action or Answer that would take it, with `Rejection::TriggerCapExceeded { cap }`; the input GameState is untouched (ADR-0023, ADR-0033).

**Controller**:
The owner of `self`, the carrying card: the Player a Draw Effect in a Card Effect draws for (`player: controller`). Outside a Card Effect there is no `self`, so an action's `draw` with `controller` is `ControllerOutsideCardEffect`. *(Amended by ADR-0071: a Draw Effect also takes `active` and `opponent`, in an action too; only `controller` needs a `self`.)* *(Amended by ADR-0090: in the `effects` of an action, the controller of a Choice is the acting Player.)*

**Choice**:
An Action Effect that asks a Player to decide, which pauses the Resolution until the Deciding Player answers (ADR-0033). Only a Triggered Card Effect's `do` may hold one, also nested in an `if` there and inside an option of another Choice: anywhere else (a ruleset action's effects, a Continuous Card Effect, an Activated Card Effect's `cost` or `do` *(Amended by ADR-0038)*, a setup or turn step) it is a typed load error. There are two: the Option Choice and the Card Choice (ADR-0034). A Choice found on a straight run always pauses, except a Card Choice with no Candidate, which skips the rest of its whole `do`. *(Amended by ADR-0090: the `effects` of an action may hold one too, not its `cost` or `on_fizzle`, and so may the `do` of a Named Card Effect.)*

**Option Choice**:
The Choice `choose_one: { decider, options: [[effects], ...] }`: the Decider picks one of at least two effect lists (`TooFewOptions { found }` at `choose_one.options`; an unknown decider is `UnknownDecider` at `choose_one.decider`; where no Choice may be (see Choice) `ChoiceOutsideTriggeredEffect` at `choose_one`), and the chosen list runs. An option may be empty, and no option has a label. The effects of an option are checked like those of a `do`, at `choose_one.options[k][i]`; `end_turn` and `advance_phase` there are `EndTurnInIfEffect` and `AdvancePhaseInIfEffect` (ADR-0090). The **"may" pattern** is an Option Choice with an empty option, a pattern and not a keyword: `choose_one` with `[[draw], []]` is "you may draw". `curious_owl` is one.

**Card Choice**:
The Choice `choose_card: { name, decider, zone, card_type, owner?, where? }` or `{ name, decider, one_of: [...] }` (ADR-0034): the Decider picks one card from the Candidates. The spec is an Action Param read by the Param machinery (ADR-0015, ADR-0016, ADR-0032): the same `one_of`, `where` and narrowing, and `owner` is relative to the **controller**, whoever decides (absent is the controller's zone, `opponent` the controller's opponent). `name` is a Bound Name. Same placement rules as the Option Choice (`ChoiceOutsideTriggeredEffect` at `choose_card`). The checks run in this order: outside a Card Effect, the name (`InvalidId`, then `DuplicateChoiceName` at `choose_card.name`), the decider (`UnknownDecider`), the param (as for an action), then **the Decider sees every Candidate**, alternative by alternative: its zone is `public`, or `owner` with the owner the Decider (`owner` absent and `decider: controller`, or `owner: opponent` and `decider: opponent`); otherwise `DeciderCannotSeeZone { zone }` at `choose_card.zone` or `choose_card.one_of[i].zone`. A `hidden` zone is never seen: choosing from an unseen zone is a peek, out of scope. `snare_vine` and `mind_leech` are the catalog's. The loader reads the keys of a param plus `decider`, refusing unknown keys. In the `effects` of an action (ADR-0090) the controller is the acting Player, `name` also differs from the action's params, and a Choice with no Candidate skips the rest of the action's whole `effects`.

**Candidate**:
A card a Card Choice can be answered with: `candidates(ruleset, state, controller, scope, param)` in `arguments.rs`, which is the cards of `candidate_cards` that `bind_param` accepts, with the controller as the acting Player, in ascending Card Instance Id (ADR-0018). Evaluated when the Choice is reached, on the GameState of that moment with `self` and the earlier Bound Names in scope, and recomputed when the Answer arrives; never stored. With none the Choice asks nobody and the rest of the whole `do` is skipped, with no Event; with one it is still asked (ADR-0034).

**Bound Name**:
The name a Card Choice binds: a Card Ref, and its fields and instance states Value Refs, for the effects after the Choice in the same list and everything nested in them, not after the enclosing `if` or option ends. Names are unique in scope, `self` included (`DuplicateChoiceName`); siblings (`then` and `else`, two options) may reuse one; a Ref to an unbound or out-of-scope name is the usual dangling reference. A straight run never binds one: the Choice pauses, and the name is bound when the Answer resumes the `do`. A Paused Resolution keeps the names in scope at its Choice as `bound: Vec<BoundName>` (`BoundName { name, card }`, binding order, `self` left out), and a resume rebuilds the scope of each list from the Card Choices before its path, so a name bound inside a branch never reaches the list that follows it (ADR-0034). In the `effects` of an action the action's params are in scope beside the chosen names (ADR-0090).

**Decider**:
Whom a Choice asks: `controller` (the owner of `self`; in the `effects` of an action, the acting Player, ADR-0090) or `opponent` (the controller's opponent, the other Player), which is defined for exactly 2 Players: with another player count `OpponentDeciderNeedsTwoPlayers { players }` at `choose_one.decider` or `choose_card.decider` (ADR-0033, ADR-0034).

**Pending Decision**:
The decision a Resolution is paused at, held by the GameState: the Decider, the kind of decision (`DecisionKind::Option` or `DecisionKind::Card`, which stores no candidates) and the Paused Resolution. It is stored by applying `DecisionPending`, cleared by `DecisionAnswered` or by `GameEnded`, and `pending_decision()` reads it. While it is held only `DecisionAnswered` and `GameEnded` apply (ADR-0033). *(Amended by ADR-0092: or `DecisionKind::Redraw`, the question of a `redraw` Setup Step: no Resolution is paused then, and the Paused Resolution names the Player asked and the step, with everything else empty.)*

**Paused Resolution**:
What the engine needs to go on once a decision is answered, `PausedResolution { source, at, queue, unscanned, resolutions, bound, outer }` (ADR-0033, ADR-0090): the list that holds the Choice (an `EffectSource`: the `do` of a queued trigger, the `effects` of an action with its acting Player, or the `do` of a Named Card Effect of a card), the Effect Path of the Choice, the triggers still queued (front first), the Events not yet scanned by a trigger (those the paused `do` emitted; for the pause of an action, every Event of the transition so far), the Trigger Cap count so far (the paused trigger included; 0 in an action's pause), the Bound Names in scope at the Choice (for an action, its params in param order, then the names chosen) and the lists that wait for `source`, outermost first, each a `PausedFrame { source, at, bound }`, empty unless `source` runs inside a Use Effect. Never observed: no Observed GameState, Observed Event or Taken Action carries it. *(Amended by ADR-0092: the `EffectSource` may also be `Setup { player }`, the Player a `redraw` Setup Step asks; `at.choice` is then the index of the step and every other member is empty.)* *(Amended by ADR-0096: it also holds `then`, the Continuations that wait once the queue is empty, and the `EffectSource` may also be `Fizzled { action, player }`, the `on_fizzle` of an action.)*

**Setup Not Completed**:
The Rejection `SetupNotCompleted { step }` of the Answer to a redraw after which the rest of setup cannot be run (ADR-0092): the GameState is unchanged. Game creation runs the rest of setup on a copy first, so it takes a ruleset in which a redraw changes what a later step reads.

**Effect Path**:
The position of a Choice in the `do` of a Triggered Card Effect: `EffectPath { branches, choice }`, the branches entered from the `do` outermost first (`Branch { effect, into }`: the index of an `if` or Choice in its list, and `Then`, `Else` or `Option(k)`), then the index of the Choice in the innermost list. A resume follows it and never reads an `if` on it again. A list may also be the `effects` of an action or the `do` of a Named Card Effect (ADR-0090); in a `PausedFrame` the path leads to the `use_effect` that is paused.

**Deciding Player**:
The Player who acts next, derived and never stored: the Decider while a decision is pending, otherwise the Player with Priority while a Response Window is open, otherwise the Active Player. `GameState::deciding_player()`. While a decision is pending the Answers are the only Legal Actions, listed for the Deciding Player: in option index order for an Option Choice, one per Candidate in ascending Card Instance Id for a Card Choice (ADR-0033, ADR-0034). *(Amended by ADR-0092: a pending redraw lists `Redraw(false)`, then `Redraw(true)`. Amended by ADR-0093: a Concede is accepted from any Player, the Deciding Player or not, and is never listed.)*

**Answer**:
The Action of the Deciding Player that settles the pending decision: `Action::Answer { player, answer }` with `Answer::Option(index)`, the index of the option picked, counted from 0, or `Answer::Card(id)`, the card picked in a Card Choice. Its Event Trace starts with `DecisionAnswered`. A Declared Action while a decision is pending is `DeclaredWhileDecisionPending`, an Answer with none pending `NoDecisionPending`, an Answer of the other kind `WrongAnswerKind { kind }` (the pending one), an index past the last option `OptionOutOfRange { index, options }`, a card that is not a Candidate (an unknown id included) `CardNotCandidate { card }`, and an Action of any other Player `NotDecidingPlayer { player, deciding }`. The checks run in this order: `GameOver`, `UnknownPlayer`, `NotDecidingPlayer`; then for a Declared Action `DeclaredWhileDecisionPending` and the checks of ADR-0015 (with a window open `ActionNotInWindow` in place of the phase check, ADR-0037); for a Pass `PassWhileDecisionPending`, then `PassWithoutWindow`; for an Answer `NoDecisionPending`, the kind (`WrongAnswerKind`), `OptionOutOfRange` or `CardNotCandidate`, then the rejections of running it (the Trigger Cap among them). A Rejection leaves the GameState untouched and emits no Event. *(Amended by ADR-0092: or `Answer::Redraw(bool)`, the answer to a pending redraw: `true` redraws. Amended by ADR-0093: a Concede is checked for `GameOver` and `UnknownPlayer` only, before `NotDecidingPlayer`.)*

**Concede**:
The Action by which a Player gives the Game up, `Action::Concede { player }` (ADR-0093). It is accepted from any Player at any moment of a Game that is on, in a Battle, while a decision is pending and before the first Turn; it is never a Legal Action. It ends the Game with one Loss, whose Loss Reason is that the Player conceded, and every other Player wins. No Win Condition is evaluated and nothing pending resolves.

**Draw Effect**:
The Action Effect `draw: { player, from, to, count }`, only meaningful in a Card Effect *(Amended by ADR-0071: an action's effects may hold a Draw Effect too, with `player: active` or `opponent`, and a Card Effect's takes `controller`, `active` or `opponent`; the Leader Ruleset's `attack` reaches `life_out` that way)*: moves `count` cards one at a time from the Top of `from` (an ordered zone) onto the Top of `to`; an empty `from` emits `DrawFromEmptyZone` and stops, which is how a trigger reaches the `draw_from_empty` win conditions (ADR-0014). *(Amended by ADR-0072: its `count` is an int Expression, the Draw Count.)* *(Amended by ADR-0099: it takes an optional `set: { state, value }` too, the Drawn State.)*

**End Turn**:
The effect `end_turn: {}`. It runs every phase after the current one, then the next Player in seat order begins Turn n+1 and their phases run until the Action Phase, all in the same transition *(Amended by ADR-0096: where a `moment` on the way asks a Player, the transition ends at the question and the Answer goes on with the Turn.)* *(Amended by ADR-0042: it enters the automatic phases after the current one and passes over the later Action Phases without a `PhaseBegan`; a Turn begins in its first Action Phase)*. In an action it is only the last top-level effect, never inside an If Effect (ADR-0027); an action whose effects end with it is an action that ends the Turn. A Card Effect has no End Turn at all (ADR-0022).

**Action** (declarative):
A Player, the id of an Action Definition they take and one Argument per Action Parameter, in parameter order (`Action::Declared`). It is one of four engine Actions: a Declared Action, an Answer, a Pass (`Action::Pass { player }`, ADR-0037) and an Activate (`Action::Activate { player, card, ability }`, ADR-0038). It is distinct from the Action Definition it names. *(Amended by ADR-0093: there is a fifth engine Action, a Concede (`Action::Concede { player }`).)*

**TurnBegan**:
The Event that a Turn began for a Player with a Turn Number: it sets the Active Player and the Turn Number and clears the phase. Applying it does not check the sequence of Turn Numbers.

**PhaseBegan**:
The Event that a phase of the Turn in progress began; it requires a Turn in progress.

**CardStateChanged**:
The Event that an instance state of a card changed to a value of the same type as before.

**DrawFromEmptyZone**:
The Event that a draw found its source zone empty. It changes nothing and is emitted once per Player per draw step; the `draw_from_empty` Win Condition reads it.

**Unknown Action**:
A Rejection: the Action names an action the ruleset does not declare.

**Action Not In Current Phase**:
A Rejection: the action is declared but the current phase does not list it, because the current phase is absent, unknown to the ruleset or not an Action Phase (the Action Phase lists every declared action, ADR-0027; *Amended by ADR-0042: with several Action Phases, also an action that only another Action Phase lists*). *(Amended by ADR-0037: a window's `actions` are listed by no phase, so this is also the Rejection of such an action taken with no window open; with a window open the Rejection is Action Not In Window.)*

**End Turn In If Effect**:
A Definition Error at the `end_turn` of an action that is inside an `if` effect, `then` or `else`, at any depth, even when the `if` is the last effect (ADR-0027). Distinct from End Turn In Card Effect. *(Amended by ADR-0090: an option of an Option Choice of an action is refused the same way.)*

**End Turn Not Last**:
A Definition Error at a top-level `end_turn` of an action that another effect follows; for `[end_turn, end_turn]` the first one (ADR-0027).

**Advance Phase**:
The Action Effect `advance_phase: {}` (ADR-0042): moves to the next Action Phase of the Turn, entering each phase after the current one in order, running the automatic ones, and stopping at the first Action Phase. It emits no new kind of Event: the `PhaseBegan` of each phase it enters, followed by the step Events of each automatic one; the Turn, the Turn Number and the Active Player do not change, and there is no going back. Like End Turn it is only the last top-level effect of an action, never in an `if`, a pushed action or a Card Effect.

**Advance Phase Not Last**:
A Definition Error at a top-level `advance_phase` that another effect follows, at its own path (ADR-0042). Like End Turn Not Last, in the same walk.

**Advance Phase In If Effect**:
A Definition Error at an `advance_phase` inside an `if` effect, at any depth, at its own path (ADR-0042). *(Amended by ADR-0090: and inside an option of an Option Choice of an action.)*

**Advance Phase In Pushed Action**:
A Definition Error at an `advance_phase` in the effects of a pushed action, at its own path (ADR-0042); the counterpart of End Turn In Pushed Action.

**Advance Phase In Card Effect**:
A Catalog Error at an `advance_phase` anywhere in a Card Effect's `do` (`CatalogErrorKind::AdvancePhaseInCardEffect`, ADR-0042); the counterpart of End Turn In Card Effect.

**Advance Phase From Last Action Phase**:
A Definition Error at the last Action Phase, such as `turn.phases[battle]`, when it lists an action that ends with `advance_phase`: no Action Phase follows (ADR-0042). The same case at runtime is the defensive Rejection No Later Action Phase.

**No Later Action Phase**:
A Rejection of an `advance_phase` with no Action Phase after the current one. Load checking makes it unreachable; it is a typed error rather than a panic, with no Event (ADR-0042).

**No Action Phase**:
A Definition Error at `turn.phases` when no phase has `actions`, so the Game would never wait for a Player (ADR-0042). It replaces the removed `InvalidActionPhaseCount`.

**Zone Count**:
The int Expression `count: { zone, player }`: the number of cards in that Player's zone, derived from the GameState when evaluated and never stored (ADR-0042). `player` is required and takes the selectors of a Player Ref (`active`, `opponent`, and `controller` in a Card Effect). An unknown zone is a Dangling Reference at `count.zone`; a missing selector is Missing Player Selector at `count`. Not allowed in a win condition, at any depth *(Amended by ADR-0043: it is allowed in an Amount, as an operand of `add` and `sub`)*.

**Operator Not In Win Condition**:
A Definition Error at a `count` or a `first_turn` in the `when` of a win condition, at the operator's own path (ADR-0042); `operator` names which. *(Amended by ADR-0043: also when it nests under `add`, `sub`, `gt` or `lt`, at the nested operator's own path.)*

**Count Overflow**:
A defensive Rejection: the number of cards in a zone does not fit an int (ADR-0042). Never reached with real zones.

**No Turn Ending Action**:
A Definition Error at an Action Phase when none of the actions it lists ends the Turn (including an empty list), so the Game could wait there forever (ADR-0027; per Action Phase since ADR-0042).

**Unlisted Action**:
A Definition Error at an action that no phase lists and no Response Window lists in its `actions`; without a `turn` or a window every action is one (ADR-0027, ADR-0037). Being in a window's `opened_by` lists nothing. Where the Rejection Action Not In Current Phase is about the Game, this is about the ruleset.

**Argument Count Mismatch**:
A Rejection: the Action has a different number of Arguments than the action has Action Parameters.

**Unknown Card**:
A Rejection: an Argument names a Card Instance Id that does not exist.

**Distinct Card Parameters**:
The rule that the card parameters of one Declared Action (a phase's or a window's) are filled by different Card Instances, in every ruleset and with no opt-out (ADR-0044). Binding checks it per parameter, in order, right after Unknown Card and before the owner, zone, card type and `where` checks; a card that fails it is refused with Card Bound Twice. A Card Choice binds one parameter and an Activate binds only `self` *(Amended by ADR-0051: and its Ability Params, derived from the Item Below, never chosen)*, so neither is concerned. The listing keeps building every way to fill the parameters and keeps what `transition` accepts, so a repeating candidate is in `listing_with_rejections` and not in `legal_actions`; two parameters that take the same cards in a different order are two Legal Actions.

**Card Bound Twice**:
The Rejection `CardBoundTwice { param, card, first }`: the Argument for `param` is a card that the earlier parameter `first` already holds (ADR-0044). The GameState is unchanged and no Event is produced.

**Not Card Owner**:
A Rejection: the card of an Argument belongs to another Player than the acting one, for a parameter that takes the acting Player's cards.

**Not Opponent Card**:
A Rejection: the card of an Argument belongs to the acting Player, for a parameter with `owner: opponent`.

**Card Not In Zone**:
A Rejection: the card of an Argument is not in the parameter's zone of its owner.

**Wrong Card Type**:
A Rejection: the card of an Argument is not of the parameter's card type.

**Where Condition Not Met**:
A Rejection: the card of an Argument has the owner, zone and card type of a parameter with one alternative, but its Where Condition does not hold.

**No Alternative Matched**:
A Rejection: the parameter has several alternatives and the card of the Argument fits none. For one alternative the Rejection is the first check that fails, in the order owner, zone, card type, where.

**Impossible Card Type**:
A load error (`ImpossibleCardType`), not a Rejection: the `is_card_type` of an `if` condition tests a Ref for a card type none of the Ref's possible card types is, so narrowing would leave it none. It is reported at the test, `...if.is_card_type` (ADR-0032).

**State Overflow**:
A Rejection: an Add State would take an int instance state beyond what an int can hold, in either direction. The GameState is unchanged.

**Negative Count**:
A Rejection: a Cost's count resolved to a negative value. *(Amended by ADR-0072: or the Draw Count of a `draw` effect.)*

**Not Enough Untapped Cards**:
A Rejection: a Tap Cost needs more untapped cards in the zone than the acting Player has.

## Legal Actions

**Legal Action**:
An Action the Ruleset's `transition` accepts in a GameState, nothing more and nothing less: an Action that fails for any reason, an internal inconsistency included, is not legal. After the Game has ended no Action is legal (ADR-0018). *(Amended by ADR-0044: an Action that names one card for two card parameters is not legal: it is refused with Card Bound Twice.)* *(Amended by ADR-0093: with one exception, a Concede: `transition` accepts it, and it is not a Legal Action.)*

**Legal Action Listing**:
The optional `LegalActions` capability of a Ruleset: `legal_actions(state)` returns every Legal Action of the GameState exactly once, as a `Vec` with no error type and no Player parameter, each Action carrying its Player. It is separate from `Ruleset` so a Ruleset with an unbounded set of Actions, like the Toy Ruleset, need not implement it. `Runtime::legal_actions` forwards to it (ADR-0018).

**Listing with Rejections**:
`DeclarativeRuleset::listing_with_rejections(state)`: every candidate Action of the GameState in Listing Order, each with the Rejection `transition` gave it, or none when `transition` accepts it. Its accepted candidates, in order, are exactly `legal_actions(state)`: both go through one candidate walk, and `legal_actions` keeps no rejected candidate, so its cost is unchanged. Self-play uses it to see which candidates the Trigger Cap refused (ADR-0026).

**Listing Order**:
The order of a Legal Action Listing in the Declarative Ruleset: while a Response Window is open `Pass`, then the actions in the order the window lists them (ADR-0037), then, if it has `abilities: true`, each Activate of the Player with Priority in ascending Card Instance Id, then Ability Index (ADR-0038); otherwise the actions in the order the current Action Phase lists them; for one action the argument lists in lexicographic order, param by param, each by ascending Card Instance Id whatever the zone. A card that fits several alternatives of a param is one candidate (ADR-0018). The listing visits only the cards of the zones a param names, which gives the same order (ADR-0021). *(Amended by ADR-0076: with no decision pending, no window open and an empty Stack, the actions of the current phase, then, if it has `abilities: true`, each Activate of the Active Player in ascending Card Instance Id, then Ability Index.)* *(Amended by ADR-0092: the Answers to a pending redraw are `Redraw(false)`, then `Redraw(true)`.)*

## Observations

**Observations**:
The optional capability of a Ruleset whose GameState a Viewer can observe, a trait beside `LegalActions` that the Declarative Ruleset implements and the Toy Ruleset does not (a `compile_fail` doctest pins it). `observer(viewer, empty, events)` builds an Observer by folding Events applied to the Empty GameState; `observe(observer, state)` gives the Observed GameState. `Ruleset` is unchanged, there is no serde and no I/O (ADR-0028).

**Viewer**:
Who observes. Its only kind is a Player of the Game (`Viewer::Player`); a Spectator is a later, additive kind (the enum is non-exhaustive) *(Amended by ADR-0056: the Wire Format has the kind `player` only; a Viewer added later is written `unsupported`, which the reader rejects, and needs a kind of its own)*.

**Observation**:
What a Viewer is given of a Game: an Observed GameState and, for each accepted transition, Observed Events and an Observed Transition (ADR-0028, ADR-0029). It holds base facts only; Derived Reads are asked beside it, never stored in it (ADR-0028).

**Observed GameState**:
A GameState as one Viewer sees it: always the Players, *(Amended by ADR-0041: every Player's Player state in Player order, `player_state(player)`, fully public to every Viewer)* the Active Player, the Turn Number, the phase, the Terminal Outcome, the Observed Pending Decision, the Stack (`stack()`, each Observed Stack Item) with the Player with Priority (`priority()`; `deciding_player()` is the Decider, else the Player with Priority, else the Active Player) and the card count of every zone; for each zone the Viewer sees, its Observed Cards bottom first; for the Visible Cards, their facts, and for the Concealed Cards theirs (`concealed_cards()`, `concealed_card(handle)`; a held handle is in exactly one of `cards()` and `concealed_cards()`, ADR-0048). Never the Random State, never the order of a zone the Viewer cannot see, never a Card Instance Id. *(Amended by ADR-0086: and the Lasting Effects on the cards the Viewer sees (`lasting_effects()`), each with its card as the Viewer sees it.)*

**Observer**:
One Viewer's pure fold of the Events applied to the Empty GameState: it holds the mapping between Observed Cards and Card Instances (`card_instance`, `observed_card`) and is never shown to the Viewer. It changes no GameState, Event, Game Record or snapshot. A card appears (takes the next handle) when a `CardCreated` puts it, or a `CardMoved` brings it from a zone the Viewer cannot see, into a zone the Viewer sees; it disappears (its handle is retired, never reused) when a `CardMoved` takes it from a seen zone to an unseen one; otherwise it keeps its handle; a `CardMovedFaceDown` is a move for this rule, and a `CardTurned` changes no handle (ADR-0048). Every other Event leaves the mapping alone.

**Observed Card**:
A Viewer's handle (`ObservedCard(u32)`) for a card it has been shown, in place of the Card Instance Id. Dense from 0 per Viewer, in the order cards become visible, in Event order, so by creation-trace order, not by id or zone. A handle names the card only while the Viewer sees it, that is while it is in a zone the Viewer sees; a Concealed Card has a handle too, which survives a turn and a `CardMoved` between public zones (ADR-0048).

**Visible Card**:
A card the Viewer knows, in an Observed GameState: its Observed Card, owner, Card Definition, instance state as stored and Face (`face()`; `Down` only for a card of the Viewer's own, since any other face-down card of a public zone is a Concealed Card); the fields of its definition come from the catalog and no derived value is held.

**Concealed Card**:
A face-down card in a `public` zone, as a Viewer other than its owner observes it (ADR-0048): its Observed Card, owner, card type, face (always `Down`) and instance state, never its Card Definition or its fields; `ConcealedCard`, in `concealed_cards()` of the Observed GameState. The Viewer holds a handle for it and sees its zone, so it is a candidate, a bound card and a target by handle; a Derived Read of it is `ConcealedCard`. Its owner observes the same card as a Visible Card with its face. One predicate decides it everywhere: the card is `Down`, its zone is `public` and the Viewer is not the owner. The Observed Events that reveal it carry its definition (`ConcealedCardTurnedFaceUp`, `ConcealedCardMovedFaceUp`) and a card the Viewer knew that becomes concealed carries its card type (`CardTurnedConcealed`, `CardMovedFaceDownConcealed`); a Concealed Card is a Hidden Card of the opponent of its owner until it is revealed.

**Observed Zone**:
One zone as a Viewer sees it: its count always, and its Observed Cards, bottom first, only when the Viewer sees the zone (`cards()` is `None` otherwise).

**Observed Event**:
One Event as a Viewer observes it, in trace order: `CardCreated`/`UnseenCardCreated`, `CardMoved`, `CardMovedIntoSight` (a card the Viewer starts to see, with its Card Definition and its instance state at that point of the trace), `CardMovedOutOfSight` (its Observed Card is retired), `UnseenCardMoved`, *(ADR-0048: the face-down ones: `CardMovedFaceDown`, `CardMovedFaceDownIntoSight`, `ConcealedCardMovedIntoSight`, `CardMovedFaceDownConcealed`, `CardTurned`, `CardTurnedConcealed`, `ConcealedCardTurnedFaceUp` and `ConcealedCardMovedFaceUp`)* `ZoneShuffled` (the new order of Observed Cards, for a zone the Viewer sees) and `UnseenZoneShuffled`, `CardStateChanged` (only for a card the Viewer sees; none otherwise), `PlayerStateChanged` *(ADR-0041: in full, the same for every Viewer, naming no card)*, `TurnBegan`, `PhaseBegan`, `DrawFromEmptyZone`, `GameEnded`, `DecisionPending` (the decider and the kind, never the Paused Resolution), `DecisionAnswered` (the Player and the Observed Answer) and `ItemPushed`, `ItemResolved` and `ItemFizzled` (the whole Observed Stack Item; an ability's source shows its card as an Observed Card, `None` once the card left, *ADR-0038*) *(Amended by ADR-0074: and `OpeningItemRebound { param, card, zone }`, wire kind `opening_item_rebound`, whose card is an Observed Card)*. No variant carries a Card Instance Id or a Random State. `ObservedGameState::apply` folds them; `follow_events` and `follow_transition` of the Declarative Ruleset produce them (ADR-0029). *(Amended by ADR-0056: every variant has a Wire Format, an object tagged by `kind`, the snake_case of the variant (`card_created`, `unseen_card_created`, .. `item_fizzled`), then its fields in declaration order under their Rust names, `decision` for the `kind` of a `DecisionPending`.)* *(Amended by ADR-0086: and `LastingEffectBegan` and `LastingEffectEnded`, for a card the Viewer sees, as `CardStateChanged` is.)* *(Amended by ADR-0096: and `MomentReached`, the same for every Viewer, wire kind `moment_reached`.)*

**Observed Transition**:
What a Viewer is given of one accepted transition, mirroring `Transition`: the Taken Action, the Observed Events in trace order and the next Observed GameState. Built by `follow_transition`, which folds the transition's Event Trace into the Observer and fails whole or not at all (ADR-0029).

**Taken Action**:
The Action of a transition as a Viewer observes it taken: for a Declared Action the acting Player, the action id and each card argument as a `TakenArgument` (the Observed Card the Viewer holds after the transition, else the one it held before (now retired), else `HiddenCard`), `TakenAction::Declared`; for an Answer the Player and its `ObservedAnswer`, `TakenAction::Answer`; for a Pass the Player, `TakenAction::Pass`; for an Activate the Player, the card as a plain Observed Card (it was in the public Active Zone) and the Ability Index, `TakenAction::Activate` *(ADR-0038)*; where a card an Answer names follows the same rule as a card argument (the Observed `DecisionAnswered` does not: it reads the Viewer's sight at its own Event, so the two differ for a card the Viewer first sees in the same transition). It is not an Action the Viewer can take (ADR-0029, ADR-0033). *(Amended by ADR-0056: it has a Wire Format, shaped as an Observed Action; a `TakenArgument` is `{ kind: card, card }` or `{ kind: hidden_card }`.)* *(Amended by ADR-0093: and for a Concede the Player, `TakenAction::Concede`.)*

**Observed Pending Decision**:
What every Viewer sees of a pending decision: `ObservedPendingDecision { decider, kind }`, read through `pending_decision()` of the Observed GameState, which also offers `deciding_player()`. Never the Paused Resolution (ADR-0033), so it does not tell a Viewer whether the Life card a question is about has [Trigger] (ADR-0091).

**Observed Answer**:
An Answer as a Viewer observes it: `ObservedAnswer::Option(index)`, or `ObservedAnswer::Card(TakenArgument)` for a Card Choice, in the Taken Action of an Answer, in `ObservedEvent::DecisionAnswered { player, answer }` and in an Observed Action. Every Viewer sees every Answer, a card as far as it sees the card: in the Observed `DecisionAnswered` by the handle the Viewer holds at that Event, else `HiddenCard` (so `follow_events` gives the same Observed Events however a trace is sliced); in the Taken Action by the Taken Action rule, its handle after the transition, else before, else `HiddenCard` (ADR-0033, ADR-0034). A `HiddenCard` is never in an Observed Action the Viewer takes: `translate_action` refuses it as `AnswerNamesHiddenCard`. *(Amended by ADR-0092: or `ObservedAnswer::Redraw(bool)`, which every Viewer sees as it is: that a Player redrew is public, and which cards is not.)*

**Observed Apply Error**:
The `ObservedApplyError` of applying an Observed Event to an Observed GameState: `GameAlreadyEnded` once the Terminal Outcome is set, and `EventDoesNotFit` for every other misfit (an unknown Player, zone, card or state, a zone seen or unseen the wrong way, a card not in its source zone or visible already, a count below zero, an order that is not a permutation, a value of the wrong type, a draw from a zone that is not empty, a phase before any Turn, bad losses). Atomic; it needs no Ruleset and no Observer (ADR-0029).

**Unknown Viewer**:
The `ObservationError` for a Viewer that is not a Player of the Game, never a panic.

**Observed Action**:
An Action as a Viewer expresses it (ADR-0030): the engine Action with an Observed Card for each card argument. `ObservedAction::Declared { player, action, arguments }`, each argument an `ObservedArgument::Card`, `ObservedAction::Answer { player, answer }` with an `ObservedAnswer` (ADR-0033, ADR-0034), `ObservedAction::Pass { player }` (ADR-0037) or `ObservedAction::Activate { player, card, ability }` with an Observed Card (ADR-0038). *(Amended by ADR-0056: it has a Wire Format, the **Observed Action document**, `{ format_version, action }`; a read one becomes an engine Action only through `translate_action`, which checks its handles against the Observer, and the reader checks no more than shape and grammar.)* *(Amended by ADR-0093: or `ObservedAction::Concede { player }`, which is never among the Observed Legal Actions.)*

**Observed Legal Actions**:
The Legal Actions (ADR-0018) whose Player is the Viewer, each card argument as its Observed Card and each Answer as its option index or, for a Card Choice, as the Observed Card of its candidate (a missing handle is `ObserverOutOfStep`) *(Amended by ADR-0092: or, for a redraw, as `Redraw(bool)`)*, in the **Observed Listing Order** (ADR-0048): the engine's Listing Order, with each run of the same Declared action id, or of Answers, stable-sorted by the cards of its Actions, a Visible Card by Card Instance Id and then a Concealed Card by handle, so that the order tells the Viewer nothing of a Concealed Card but its handle; the engine's order exactly when no Concealed Card is listed: `DeclarativeRuleset::observed_legal_actions(observer, state)`. A Viewer that is not the Deciding Player gets an empty list; the Player with Priority gets `Pass` first, and its Activates last.

**Translating an Observed Action**:
Turning an Observed Action back into the engine Action through the Observer's mapping: `DeclarativeRuleset::translate_action(observer, action)`. It checks only the Player and the handles; the action id, the arity and the legality stay with `transition`.

**Action Of Another Player**:
The `ObservationError` for an Observed Action whose Player is not the Viewer, checked before any handle.

**Legal Action Names Unseen Card**:
The `ObservationError` for a Legal Action of the Viewer that names a card in a zone the Viewer cannot see; listing it would expose the card. It names the action, never the card. No shipped ruleset produces one.

**Unknown Observed Card**:
The `ObservationError` for an Observed Card the Viewer does not hold now: never given, or retired.

**Observer Out Of Step**:
The `ObservationError` for Events or a GameState that do not fit the Observer or the Ruleset: a `CardCreated` of a card that already has a handle; a move out of a zone the Viewer sees of a card with no handle, or out of an unseen zone of a card that holds one; a zone the Ruleset does not declare; a seen card without a handle, or a handle without a seen card; a card missing from the GameState or the catalog; an Event of a trace that does not apply to the GameState it is followed from, or a transition whose GameState is not the one its trace leads to (ADR-0029). In `observed_legal_actions`, a seen card without a handle or a card missing from the GameState; a card in an unseen zone is Legal Action Names Unseen Card instead (ADR-0030). An internal inconsistency, never expected from a Game followed from its Empty GameState, and an error rather than a panic.

## Ending the Game

**Win Condition**:
A declared rule `{ id, when, loser }` of the ruleset's `win_conditions`. When its `when` holds for a Player, that Player is a loser of the Game, and the id is the reason. A `when` is `draw_from_empty: <zone>` (holds for a Player when a draw of theirs in the transition found the zone empty) or an Expression about one Subject (holds for a Player when some card instance of the Subject owned by them, in any zone, in `state.cards()` order, makes it true in the GameState the transition produced) *(Amended by ADR-0041: or a Player-state condition, an Expression whose refs are Player Refs without a `player:` key, which holds for a Player when it is true reading that Player's own Player state in the GameState the transition produced; a `player:` key there is `PlayerSelectorInWinCondition`, and mixing a Subject with Player state is `MixedWinConditionSubject`)*. The only `loser` is `owner`: the Player the condition holds for, for an expression the owner of that card instance *(for a Player-state condition, the Player whose state is read)*. Absent means the Game never ends. *(Amended by ADR-0083: or `zone_empty: <zone>` (`WinConditionWhen::ZoneEmpty`), which holds for a Player who has no card in their zone of that id in the GameState the transition produced, whatever emptied it; an undeclared zone is a Dangling Reference at `when.zone_empty`.)* *(Amended by ADR-0092: not evaluated while setup waits for a Player. Amended by ADR-0093: a Concede ends the Game without one, so a Game of a ruleset that declares none can end too.)*

**Loss**:
A Player who lost and the Win Condition id that made them lose. A Player has at most one Loss: for each Player in seat order, the first Win Condition in declaration order that holds for them is their reason. *(Amended by ADR-0093: the reason is a Loss Reason: the id of a Win Condition, or that the Player conceded.)*

**Loss Reason**:
`LossReason`: why a Player lost (ADR-0093): `WinCondition(id)`, the Win Condition that held for them, or `Conceded`.

**Drawn Game**:
A Game in which every Player lost in the same transition, so it has no winner: the Terminal Outcome has no winners. It is not the Draw step; In the Small Ruleset deck-out alone cannot cause it, because only the Active Player draws.

**DecisionPending**:
The Event that a Resolution paused for a decision, `DecisionPending { decider, kind, paused }`. It is the last Event of the trace of the transition that pauses, before `GameEnded` if the same transition ends the Game; applying it stores the Pending Decision. `DecisionPending` while one is pending is `ApplyError::DecisionAlreadyPending`, and any Event but `DecisionAnswered` and `GameEnded` while one is pending is `ApplyError::DecisionPending` (ADR-0033). *(Amended by ADR-0092: setup pauses with it too, as the last Event of the creation trace or of the trace of an Answer.)*

**DecisionAnswered**:
The Event that the Deciding Player answered, `DecisionAnswered { player, answer }`. It is the first Event of the trace of an Answer; applying it clears the Pending Decision. With none pending it is `ApplyError::NoDecisionPending`, and from a Player who is not the decider `ApplyError::AnswerFromAnotherPlayer { player, decider }` (ADR-0033).

**GameEnded**:
The Event that the Game ended, with its Losses in seat order. Applying it sets the Terminal Outcome and clears any Pending Decision; no Event applies after it, and it is the last Event of the trace that emits it, after a `DecisionPending` of the same transition. A `GameEnded` without a Loss, with a Player twice or out of seat order, or with a Player not in the Game is an Apply Error.

**Game Over**:
A Rejection: the Game has ended, so every Action is rejected, whoever takes it and whatever it is. It is checked before Unknown Player.

## Golden Games

**Golden Game**:
A Game played from a Seed, the two sample decks (deck A at seat 0, deck B at seat 1) and a literal list of Actions written in the test source. It has no policy and tries nothing: every Action is accepted or the test fails. The Small Ruleset has two, one ending by deck-out and one by a Leader kill, and they are frozen since Phase C: a pinned digest asserts that their snapshots and the Small self-play pin did not change. The Effects Ruleset has two, a Leader kill played with its own sample decks that includes a trigger resolution (ADR-0026) and the **Pausing Golden Game** (ADR-0035). The Response Ruleset has one, the **Response Golden Game** (ADR-0039), whose script holds Passes and Activates. *(Amended by ADR-0045: the Duel Ruleset has one, the **Duel Golden Game**; amended by ADR-0052: it has two, `duel-direct-kill` and `duel-flip-ambush`.)* *(Amended by ADR-0055: there are eight in all, `small-deck-out`, `small-leader-kill`, `effects-leader-kill`, `effects-pausing`, `effects-aura-combat`, `response-fizzle`, `duel-direct-kill` and `duel-flip-ambush`, the eight Golden Snapshots no Player observed; `effects-aura-combat`, added with the continuous Card Effects (ADR-0025, ticket #52) and not named by an ADR before, is played with the Effects ruleset and its catalog with the test cards of `set_modifiers.rs` appended. Each has a **Golden Record**.)* *(Amended by ADR-0069: there are nine in all, with `leader-life-out`, the Golden Game of the Leader Ruleset, whose Golden Snapshot, two observed snapshots, Golden Record and Golden Observed Steps are new files.)* *(Amended by ADR-0076: the script of `leader-life-out` holds a Phase Activate, Keeper Odran's ability, and its Golden Snapshot, observed snapshots, Golden Record and Golden Observed Steps are re-taken.)* *(Amended by ADR-0081: `leader-life-out` keeps its Seed and its Actions, by the new ids, and its files are re-taken for the new terms and numbers.)* *(Amended by ADR-0083: with the v6 decks `leader-life-out` has the Seed 161 and other ids, with the same shape of script, and its files are re-taken.)* *(Amended by ADR-0084: with the v7 decks `leader-life-out` has the Seed 1324 and other ids, with the same shape of script, and its files are re-taken.)* *(Amended by ADR-0085: with the v8 decks `leader-life-out` has the Seed 624 and other ids; its attacking Character is given a DON!! card for each attack on a Leader, it has 40 Actions, and its files are re-taken.)* *(Amended by ADR-0087: with the v9 decks `leader-life-out` has the Seed 1209 and other ids, a counter names the card it helps, it has 40 Actions, and its files are re-taken.)* *(Amended by ADR-0089: with the v10 decks it has the Seed 2611 and other ids, and its files are re-taken.)* *(Amended by ADR-0091: with the v11 decks it has the Seed 729 and other ids, its script answers each damage, and its files are re-taken.)* *(Amended by ADR-0094: with v12 `leader-life-out` keeps its Seed 729 and its ids, its script begins with the two Answers that keep the hands, and its files are re-taken.)* *(Amended by ADR-0098: since v13 `leader-life-out` plays the decks of v12, kept as fixtures, with its Seed 729 and its ids, and its files are re-taken.)*

**Pausing Golden Game**:
The Effects Ruleset's second Golden Game (`effects-pausing`, Seed 204, the shipped Effects decks, 23 Actions): its script holds `Action::Answer`s for an Option Choice (`curious_owl`), a Card Choice decided by the controller (`snare_vine`) and a Card Choice decided by the controller's opponent (`mind_leech`), and ends in a Leader kill. It has the Event Trace snapshot `effects-pausing.trace` and the two observed snapshots `effects-pausing.observed-by-player-0.trace` and `-1.trace`, rewritten together by the ignored test `regenerate_pausing_golden_snapshots`. An Answer is written `== action N: player P answer option I` or `answer card C` in the Event Trace snapshot (ADR-0035).

**Response Golden Game**:
The Response Ruleset's Golden Game (`response-fizzle`, Seed 294, the shipped Response decks, 36 Actions), after the Pausing Golden Game's pattern (ADR-0039). Its script has seat 1 attack with its `skittish_hare`, which taps it; seat 0 attacks the tapped hare, seat 1 activates the hare (Stack depth 2), seat 0 answers with `fast_play` of `flash_fox` (depth 3), and three Passes resolve the fox, the ability and then the attack, which Fizzles because the hare has left; seat 0 then kills seat 1's Leader. It has the Event Trace snapshot `response-fizzle.trace` and the two observed snapshots `response-fizzle.observed-by-player-0.trace` and `-1.trace`, written together, and alone, by the ignored test `regenerate_response_golden_snapshots`. A Pass is written `== action N: player P pass` and an Activate `== action N: player P activate card C ability A`. The script is kept exactly as the throwaway search found it, plays the Game does not need included.

**Duel Golden Game**:
The Duel Ruleset's Golden Game (`duel-direct-kill`, Seed 226, the shipped Duel decks, 22 Actions *(Amended by ADR-0051: 26, each attack is followed by the defender's Pass)*), after the Response Golden Game's pattern (ADR-0045). Its script holds a two-tribute summon (`tribute_summon_two` of `abyss_leviathan` with `pebble_golem` and `quarry_bear` as tributes), damage to an attacker's owner from a higher DEF (seat 1's `reed_stalker`, ATK 900, against the set `quarry_bear`, DEF 1100), a tie (two `cinder_ogre`, ATK 1700 each, both destroyed) and a kill by `direct_attack` (seat 1 from 2,100 Life Points to -500, one `life_out` Loss). It has the Event Trace snapshot `duel-direct-kill.trace` and the two observed snapshots `duel-direct-kill.observed-by-player-0.trace` and `-1.trace`, written together, and alone, by the ignored test `regenerate_duel_golden_snapshots`. The script holds only Declared Actions and is kept exactly as the throwaway search found it, plays the Game does not need included *(Amended by ADR-0051: and the defender's `Pass` after each of its four attacks, the only additions)*. *(Amended by ADR-0052: the Duel has a second Golden Game, `duel-flip-ambush`, Seed 134, the shipped Duel decks, 25 Actions, whose script holds Declared Actions, an Activate and Passes. Seat 0 sets a face-down `burrow_mole` and `ambush_snare`; seat 1's `thorn_knight` attacks the Mole, seat 0 activates the Snare (it turns face-up, goes to the Graveyard as its cost and is pushed), the Snare resolves and sends the attacker to the Graveyard, and the attack Fizzles; later seat 0's `gale_hawk` attacks seat 1's face-down `lantern_seer`, which turns up, is destroyed and still draws; a direct attack ends the Game. It has the Event Trace snapshot `duel-flip-ambush.trace` and the two observed snapshots `duel-flip-ambush.observed-by-player-0.trace` and `-1.trace`, written together, and alone, by the ignored `regenerate_duel_flip_ambush_golden_snapshots`; the observed ones show each Player's Concealed Cards. `regenerate_duel_golden_snapshots` still writes only the three `duel-direct-kill` files. The script is kept exactly as the throwaway search found it.)*

**Golden Snapshot**:
The committed text file (`crates/tcg-loader/tests/golden/*.trace`) holding the Event Trace of a Golden Game: a header line (name, Seed and decks), the creation trace, the trace of each Action under a line naming it, and an `== outcome` line with the Terminal Outcome, with one `Debug` line per Event. A test compares it byte for byte with the trace the Game produces now. It changes only by a deliberate update, an ignored regenerator test (`regenerate_golden_snapshots` for the Small Golden Games, `regenerate_golden_snapshot` for the Effects Leader-kill; the observed, pausing, Response and Duel Golden Games have their own, `regenerate_duel_golden_snapshots` for the Duel one and, since ADR-0052, `regenerate_duel_flip_ambush_golden_snapshots` for its second; ADR-0017, ADR-0031, ADR-0035, ADR-0039, ADR-0045), and it is not a serialization format *(Amended by ADR-0055: the Golden Record, a Game Record in the Wire Format, is the serialization of the same Game)*.

**Wire Format**:
The text form of an engine value that crosses a boundary: canonical JSON, written and read by the `tcg-wire` crate, with the engine itself holding no serialization (ADR-0055). The first Wire Format covers the Game Record and the Action *(Amended by ADR-0056: and the **Observed Step document** and the **Observed Action document**, which hold only observation values and never a Card Instance Id; amended by ADR-0060: and the **Session Error**, and `read_seed` reads a Seed as bare text)*. It is canonical (the same value always writes the same bytes: fixed field order, no maps, one pretty layout, a final newline), 64-bit values are decimal strings (*Amended by ADR-0056: a signed one, `i64`, as `0|-?[1-9][0-9]*`*) and `u32` values numbers, a Content Hash is 64 lowercase hexadecimal digits, an absent value is `null` and an enum without fields is a snake_case string *(ADR-0056)*, and reading never panics: an invalid document is a typed `WireError` naming the path. The shape is in `rulesets/formats.md`. Its correctness net (ADR-0057): every Game Record of the four 1,000-Seed runs *(Amended by ADR-0069: five, with the Leader Ruleset's)* round-trips to an equal value and the same bytes, and every self-played Observed Step and Observed Legal Action of the observation subsets round-trips to an equal value *(Amended by ADR-0058: one write, one read and a value comparison; the bytes are pinned on the golden Observed Steps and Golden Records)*, records read from JSON replay with `verify_record` over Seeds `0..100` *(Amended by ADR-0058: for the Response and Duel Rulesets this runs inside their Seed Ranges, `replay_from_wire_failure`, and `wire_replay.rs` keeps the Small and Effects Rulesets)*, mutant tests reject a changed Content Hash, Format Version or field name, and a table test per first-error-wins chain (guardrail #131) has a row for each adjacent pair of checks, both failing.

**Format Version**:
The number in the first field of every Wire Format document, `format_version`. Only `1` exists; any other value is `UnsupportedFormatVersion`, checked before anything else of the document (ADR-0055). No migration between versions exists.

**Observed Step document**:
The Wire Format document of an Observed Step (ADR-0056): an object with `format_version`, `viewer`, `events` (the Observed Events, each tagged by a `kind` that is the snake_case of its variant), `taken` (the Taken Action, or `null` at the Opening Position), `state` (the Observed GameState, without its viewer and without the winners and the Concealed Cards' face, which are derived), `derived_reads` (`{ card, field, value }`, the value an `i64` decimal string) and `legal_actions` (Observed Actions). It names every card by its Observed Card, never by a Card Instance Id. `write_observed_step` and `read_observed_step` in `tcg-wire`; the committed ones are the **Golden Observed Steps** of `duel-flip-ambush`, one directory per Player, `crates/tcg-loader/tests/golden/duel-flip-ambush.observed-steps/player-<p>/<nn>.json`, `00` the Opening Position then one per Transition, written by the ignored `regenerate_golden_observed_steps`.

**Observed Action document**:
The Wire Format document of an Observed Action, what a Viewer sends (ADR-0056): `{ format_version, action }`. `write_observed_action` and `read_observed_action` in `tcg-wire`.

**Local Game**:
A Game in which one person plays the Human Seat against the Uniform Random Policy (ADR-0060): `tcg_wasm::session::LocalGame`, plain Rust over documents that does not name JavaScript (its **WASM Binding** exports it). It owns the GameState, one Observer per Player and the policy, and returns only text: `next_step()` the Human Seat's next Observed Step document (the Opening Position first, then one per transition, the policy's included; it plays one policy Action per call when another seat decides, and returns nothing when the Human Seat decides or the Game is over), `act(observed_action_json)` the Human Seat's Action (accepted only when no step is pending and the Human Seat decides) and `record()` the Game Record document, only once the Game has a Terminal Outcome (it holds the Seed, which reveals every deck order). Every method is all-or-nothing: on a Session Error the session is what it was. It plays any ruleset it is given: its tests play the Duel Ruleset (`tests/local_game.rs`, frozen) and the Leader Ruleset (`tests/local_game_leader.rs`, ADR-0082).

**Human Seat**:
The one seat of a Local Game that a person plays (ADR-0060); every other seat is played by the Uniform Random Policy. It is a Player of the Game, chosen at creation and given as the decimal text of its Player id, with the rules of a Seed within a `u32` (`read_player_id`; `wire` at `human_seat` when it does not read, `unknown_seat` when it is no seat of the Game; ADR-0061). A Local Game has one.

**WASM Binding**:
The JavaScript-visible Local Game, `tcg_wasm::bindings` (ADR-0061): the class `LocalGame` with `new LocalGame(rulesetYaml, catalogYaml, deckYamls, seed, humanSeat)` (`deckYamls` a `string[]`), `nextStep()`, `act(observedActionJson)` and `record()`, and the function `formatVersion()`. Text in, text out (an absent value is `undefined`), and a Session Error thrown as its document's text, the only value a caller catches. It converts types and nothing else: no rule, no branch on game data, no `JsValue` beyond strings. Built with `wasm-bindgen-cli` pinned like the crate (`=0.2.130`), played by the Node smoke test (a Duel and a Game of the Leader Ruleset) and the unstyled check page `crates/tcg-wasm/www/`, which plays the Leader Ruleset, the current phase's (ADR-0082).

**Session Error**:
What a Local Game call reports when it fails (ADR-0060): `{ format_version, kind, path, message }`, `path` a definition or wire path or `null`, `message` for people. The twelve kinds are `wire`, `load`, `deck`, `creation`, `unknown_seat`, `not_your_decision`, `other_seat`, `unseen_card`, `rejected`, `game_over`, `record_unavailable` and `engine_fault`. `write_session_error` and `read_session_error` in `tcg-wire`; the document is read with every rule of ADR-0055 and its reader is in the generated error-order tables.

**Golden Record**:
The committed JSON Game Record of a Golden Game, `crates/tcg-loader/tests/golden/<name>.record.json`, next to its Golden Snapshot. A test reads it, writes it back byte for byte and replays what was read to the Golden Snapshot; only the ignored test `regenerate_golden_records` writes the eight (ADR-0055). *(Amended by ADR-0069: the nine, with `leader-life-out`.)*

## Self-Play and Replay

**Game Record**:
What is needed to play a Game again: the ruleset id, version and **Content Hash**, the catalog identity (`CatalogMeta`: the ruleset id and version it targets, and its own Content Hash), the Deck Lists (a Deck List has no id, so its identity is its value, one per Seat), the Seed and the accepted Actions in order. It is an in-memory value with no serialization (ADR-0019) *(Amended by ADR-0054: it holds both Content Hashes; it had no content hash; amended by ADR-0055: it has a Wire Format, canonical JSON in `tcg-wire`, and `GameRecord::from_parts` builds one from its parts without validating anything; the engine itself has no serialization)*.

**Replay**:
`DeclarativeRuleset::replay(&record)`: it checks the ruleset id and version, then the ruleset Content Hash, then the catalog identity, then the catalog Content Hash *(Amended by ADR-0054: the two Content Hash checks are new; it checked the two identities only)*, then re-runs Game creation and each Action. It returns the creation, one Event Trace per Action and the final GameState, which equal those of the original Game, or a `ReplayError` (a mismatch of any of the four, a creation error, or the index of a rejected Action) (ADR-0019).

**Content Hash**:
The SHA-256 of the exact bytes of a ruleset file or a catalog file, as the text the loader is given: no normalisation, so a comment or whitespace edit changes it. `tcg-loader` computes it (`content_hash(text)`, a pinned `sha2`); the engine stores it as an opaque 32-byte `ContentHash` in the definition's `Meta` and in `CatalogMeta`, and never computes one. It is a required field of `MetaDraft` and `CatalogMetaDraft`, so a definition cannot be built without one, and the loader's parse functions always fill it. A Game Record holds both, and Replay rejects a record whose ruleset or catalog has the same identity but another Content Hash. A Deck List has none (a record holds it by value) (ADR-0054).

**Self-Play**:
Playing a whole Game with a policy that picks every Action, from one Seed, until the Game has a Terminal Outcome. It lives in the crate `tcg-selfplay` and not in the engine (ADR-0020) *(Amended by ADR-0059: the harness still does, but the policy it plays with is the engine's `tcg_engine::policy::UniformRandomPolicy`)* *(Amended by ADR-0057: `self_play_observed` is the same Game with `Checks::On` that also hands a caller the Observed Steps the hidden-cards check builds, per step each live Viewer in seat order, so the Wire Format round trips of Observed Steps play no Game twice; `self_play` and `verify_record` hand over none)*.

**Uniform Random Policy**:
The self-play policy that picks one of the Legal Actions, in Listing Order, uniformly. It draws from its own Random State, derived from the Seed with a fixed constant, and never from the GameState's (ADR-0020) *(Amended by ADR-0059: it is the engine's `tcg_engine::policy::UniformRandomPolicy`, built by `for_seed` and drawing with `choose` over a slice of Legal Actions; Self-Play uses it, and so does the **Local Game** (ADR-0060: one policy for the whole Game, which draws once per accepted decision of every seat, the Human Seat's included, and discards that pick, so the policy seats play the Game Self-Play plays); it is a caller of the engine, not part of executing an Action, and an empty listing draws nothing)*.

**Seed Range**:
A contiguous, equal share of the 1,000 pinned Response Seeds (`0..250`, `250..500`, `500..750`, `750..1000`), played by one test under `Checks::On` with every Invariant (ADR-0040) *(Amended by ADR-0053: under `Checks::EngineOnly`, the nine engine Invariants; the three observation Invariants run over the Seeds `0..100` of each ruleset, the **Observation Subset**)* *(Amended by ADR-0045: the 1,000 pinned Duel Seeds are split into the same four ranges, with the same mechanism duplicated in `duel_games.rs`; amended by ADR-0046: so are the 1,000 pinned Effects Seeds, in `effects_games.rs`, the mechanism duplicated a third time and not extracted *(Superseded by ADR-0053: one shared helper, `tests/selfplay/seed_range.rs`, holds `seeds_of_range`, the write-once cache and `SeedRangePlay<U>`, and the three files use it)*)*. A Seed Range is a pure function of its Seeds, computed at most once per test process and cached in a write-once `OnceLock` *(amended by ADR-0053: of the shared helper's `SeedRangeCache`)*; the part test of the range and the test that joins the ranges both read it, in Seed order. The joining test sums the five coverage counts and compares the Response Self-Play Pin whole *(Amended by ADR-0045: the Duel's joining test sums the ten Duel Coverage Counts *(amended by ADR-0052: seventeen)* and compares the Duel Self-Play Pin whole; amended by ADR-0046: the Effects joining test sums the eight Effects counts, asserts them exactly, and compares the Effects Self-Play Pin whole)*. *(Amended by ADR-0069: the 1,000 pinned Leader Seeds are split into the same four ranges, in `leader_games.rs`, with the shared helper; the Leader joining test sums the ten Leader Coverage Counts and compares the Leader Self-Play Pin whole.)* Test scaffolding only: no engine or harness state. *(Amended by ADR-0080: the Seeds `0..100` of the Response, Duel and Leader Observation Subsets and of the Leader replay from the wire are split the same way, into four Seed Ranges of 25; a joining test asks for the ranges from the last to the first.)*

**Duel Coverage Counts**:
What the Duel Games of the 1,000 pinned Seeds exercised, counted from the Game Records and the Event Traces only, never by replaying (ADR-0045), in `DuelUse` of `duel_games.rs`. Eight are the ticket's: `one_tribute_summons` and `two_tribute_summons` (each `tribute_summon_one` and `tribute_summon_two` Action), `ties` (an `attack` whose trace sends both its attacker and its target to the Graveyard), `higher_def_damage` (an `attack` whose trace changes the Life Points of the attacker's owner and moves no card), `direct_attacks`, `spells_resolved` (each card that goes from the Spell/Trap Zone to the Graveyard), and `life_point_wins` and `deck_out_wins` (Games with exactly one Loss, for `life_out` or `deck_out`; a drawn Game counts in neither). `sets` and `position_changes` carry over from ticket [41]. Each is asserted at least 1, named in its message when it is 0, and the whole `DuelUse` struct is asserted equal to the measured values *(amended by ADR-0053: the Games are played under `Checks::EngineOnly`; the values are unchanged)*. *(Amended by ADR-0052: seventeen, not ten: the ten above and seven over hidden cards, counted from the Game Records, the creation traces and the Event Traces: `flip_summons` (each `flip_summon` Action); `defenders_turned_up_by_attacks` (each `attack` item that resolves whose target is turned face-up in the trace of its Pass); `flip_effects_resolved` (a `CardTurned` face-up of a `lantern_seer` followed by its owner's draw, or of a `burrow_mole` followed by its owner's Card Choice being asked, not answered); `traps_set` (each `set_trap` Action); `traps_resolved` (each `ItemResolved` of an activated-ability item); `traps_fizzled_as_their_attacker_left` (each `ItemFizzled` of an activated-ability item whose `attacker` Bound Card has left); `traps_answered_by_traps` (each activated-ability item pushed on another one with the Stack at depth 3 or more). The ticket's text said fifteen: ADR-0045's eight plus seven, but `DuelUse` already held ten.)*

**Leader Coverage Counts**:
What the Leader Games of the 1,000 pinned Seeds exercised, counted from the Game Records and the Event Traces only, never by replaying (ADR-0069), in `LeaderUse` of `leader_games.rs`: `creature_plays`, `creature_attacks_creature`, `creature_attacks_leader`, `leader_attacks_creature`, `leader_attacks_leader`, `ties` (an `attack` whose attacker's power equals its target's), `failed_attacks` (an `attack` whose attacker's power is below its target's), `life_cards_moved` (each `CardMoved` from the Life Zone), and `life_out_losses` and `deck_out_losses` (Games with exactly one Loss, for `life_out` or `deck_out`). Each is asserted at least 1 but `deck_out_losses`, which is 0 under the Uniform Random Policy (a Game of at most 156 Actions ends by `life_out` long before a deck of 50 is empty; two scripted tests cover `deck_out`), and the whole `LeaderUse` struct is asserted equal to the measured values of ADR-0069's table. *(Amended by ADR-0073: v1 adds `boosts_onto_leader`, `boosts_onto_creature`, `boost_decided_attacks` (a won `attack` whose attacker's base power is below its target's and whose boosted power is not), `boosted_hosts_defeated` and `boosted_cards_returned_at_start`, each at least 1; `ties` and `failed_attacks` compare the Boosted Power; the longest Game is 239 Actions; the table is ADR-0073's.)* *(Amended by ADR-0074: v2 reads each attack from the `Pass` that resolves its item, with its final `target`; `ties` and `failed_attacks` compare the defending power, the target's `power` plus the Battle Bonus; it adds `blocks`, `counters` and `counter_decided_battles` (a battle whose attacker's boosted power is at least the target's base `power` and below its defending power), each at least 1, and the check `battle_failure`; the longest Game is 394 Actions; the table is ADR-0074's.)* *(Amended by ADR-0075: v3 adds `on_play_fired`, `when_attacking_fired_by_leader`, `when_attacking_fired_by_creature`, `ko_fired_after_a_battle`, `ko_fired_after_an_effect`, `own_turn_attacks` and `rush_attacks_on_the_turn_of_play`, each at least 1, and `fizzled_attacks`, asserted 0; `ties` and `failed_attacks` compare the attacker's power with its own-Turn bonus; the longest Game is 423 Actions; the table is ADR-0075's.)* *(Amended by ADR-0076: v4 adds `phase_activates_by_leader`, `phase_activates_by_creature` and `once_per_turn_reused_on_a_later_turn`, each at least 1, and the other counts are re-measured over the v4 decks; the longest Game is 449 Actions; the table is ADR-0076's.)* *(Amended by ADR-0081: the counts are named `character_plays`, `character_attacks_character`, `character_attacks_leader`, `leader_attacks_character`, `don_given_to_leader`, `don_given_to_character`, `given_don_decided_attacks` (the Attack Power decides), `hosts_with_given_don_defeated`, `given_don_returned_at_refresh`, `when_attacking_fired_by_character` and `phase_activates_by_character`, a Life card moves from the Life area, and it adds `refresh_phases`, `draw_phases` and `don_phases`; every other value is that of v4, and `the_leader_games_end_as_they_did_before_the_rename` compares each Game's outcome.)* *(Amended by ADR-0083: v6 adds `blocks_followed_by_counters`, `counters_that_ended_the_block_step` (a counter in a Battle whose defender still had an active [Blocker]), `characters_returned_to_the_hand`, `returned_characters_played_again`, `characters_trashed_without_a_ko` and `on_ko_not_woken`, each at least 1; `deck_out_losses` stays 0 with the shipped decks, and `leader_self_play_with_a_main_deck_of_25_ends_games_by_deck_out_over_seeds_0_to_100` covers deck-outs; the longest Game is 452 Actions; `the_leader_games_end_as_they_did_before_the_rename` is removed with its data; the table is ADR-0083's.)* *(Amended by ADR-0084: v7 adds `characters_trashed_for_the_limit`, `stage_plays`, `stages_replaced`, `phase_activates_by_stage` and `stage_modifier_attacks`, each at least 1, and the check that no GameState holds more than 5 Characters or 1 Stage of a Player; the longest Game is 465 Actions; the table is ADR-0084's.)* *(Amended by ADR-0085: v8 adds `double_attack_hits_on_two_or_more_life_cards`, `double_attack_hits_on_exactly_one_life_card`, `life_cards_banished`, `banish_double_attack_hits`, `unblockable_attacks_with_an_active_blocker`, `counters_against_unblockable_attacks` and `rush_character_attacks_on_the_turn_of_play`, each at least 1, and the check `hit_failure` of every resolved hit on a Leader; the longest Game is 389 Actions; the table is ADR-0085's.)* *(Amended by ADR-0087: v9 adds `battle_effects_begun`, `turn_effects_begun`, `opponents_next_turn_effects_begun`, `own_next_turn_effects_begun`, `power_raised`, `power_lowered`, `power_set_to_0`, `attack_prohibitions_begun`, `block_prohibitions_begun`, `become_active_prohibitions_begun`, `be_koed_prohibitions_begun`, `counters_for_another_card`, `kos_prevented`, `untaps_prevented` and `end_phases_ending_turn_effects_of_both_players`, each at least 1, and the check `lasting_effect_failure` over every state; the longest Game is 391 Actions; the table is ADR-0087's. `LeaderUse` is now in `leader_checks.rs`.)* *(Amended by ADR-0089: v10 adds `main_event_cards_used`, `counter_event_cards_used`, `battles_with_event_card_and_character_counters`, `event_card_kos`, `battles_ended_by_a_leaving_attacker` and `battles_ended_by_a_leaving_target`, each at least 1 as `fizzled_attacks` now is, and the checks that no Battle state is set while the Stack is empty and that an Event card is only in the deck, the hand, the Life area or the trash; the longest Game is 348 Actions; the table is ADR-0089's.)* *(Amended by ADR-0091: v11 adds `trigger_questions`, `trigger_questions_with_one_answer`, `triggers_declined`, `triggers_used_by_characters`, `triggers_used_by_event_cards`, `triggers_used_on_the_first_damage_of_two`, `characters_played_by_a_trigger` and `effects_that_waited_for_the_damage`, each at least 1; an Event card may be in the Damage Area or the Trigger Area too; the longest Game is 373 Actions; the table is ADR-0091's.)* *(Amended by ADR-0094: v12 adds `redraws_taken` and `redraws_declined`, each at least 1; the longest Game is 350 Actions; no pinned Seed ends a Turn with `turn` effects of both Players, so `end_phases_ending_turn_effects_of_both_players` is 0 over the pinned Seeds and asserted at least 1 in a Game of its own, Seed 6163; setup alone raises no count but the redraws and Turn 1's three phases; the table is ADR-0094's.)* *(Amended by ADR-0098: v13 adds `turn_start_effects`, `main_start_effects`, `own_turn_end_effects`, `opponents_turn_end_effects`, `battle_end_effects`, `event_card_used_effects`, `on_block_effects`, `on_opponents_attack_effects`, `battles_ended_in_the_attack_step`, `battles_ended_in_the_block_step`, `opponents_turn_decided_attacks`, `once_per_turn_used_in_the_opponents_turn` and `effects_lost`, each at least 1, as `end_phases_ending_turn_effects_of_both_players` is again; the longest Game is 391 Actions; the table is ADR-0098's.)* *(Amended by ADR-0100: v14 adds `don_minus_uses`, `don_cards_returned_from_the_cost_area`, `don_cards_returned_from_a_host`, `don_minus_two_paid`, `don_condition_triggered_effects`, `don_condition_activations`, `don_condition_powered_battles`, `don_cards_placed_rested` and `rested_don_cards_given`; the table is ADR-0100's.)* *(Amended by ADR-0102: v15 adds `river_guild_powered_attacks`, `blue_characters_lowered`, `hounds_raised`, `slash_characters_lowered`, `multicolour_characters_raised`, `named_characters_raised` and `guild_characters_raised`, each at least 1, one for each card of ticket [82] that asks about a type, a colour, a card name or an attribute; the table is ADR-0102's.)*

**Effects Coverage Counts**:
What the Effects Games of the 1,000 pinned Seeds exercised, in `EffectsCoverage` of `effects_games.rs` (ADR-0026, ADR-0035, ADR-0046): in how many Games a card with a triggered effect was played, an aura was in the field and a self-continuous card was in the field (997, 770 and 819), and the five Choice counts (706 Card Choices answered by the owner of the carrying card, 738 by the opponent, 406 Option Choices answered with a non-empty option, 401 with an empty one, 95 Card Choices skipped for want of a candidate). Each Seed Range gives its own counts and the joining test sums them and asserts them exactly, the whole struct at once; it replaces the minimums of 900, 650 and 700 Games and the "at least 1" of the Choice counts. *(Amended by ADR-0053: the Games are played under `Checks::EngineOnly`; the values are unchanged.)* *(Amended by ADR-0091: the Leader's adds `life_cards_asked_about_unseen` and `triggers_revealed`, and counts a Life card into sight and to a hand unseen by its moves through the Damage Area.)*

**Observation Subset**:
The Seeds `0..N` of one ruleset, played under `Checks::On` by one test, so that the three observation Invariants (the observation replay grows with the square of a Game's length, ADR-0031) run on every ruleset while the 1,000-Seed tests run `Checks::EngineOnly` (ADR-0053). `N` is 100 for the Small, Effects, Response and Duel Rulesets *(Amended by ADR-0069: and the Leader Ruleset)*, measured. The 1,000-Seed tests of the Response and Duel Rulesets also call `verify_record` on Seeds `0..100`, which always runs every Invariant: an unchanged per-Game assertion that overlaps the subset. *(Amended by ADR-0058: that assertion is the replay from the wire, on the record read back from JSON.)* *(Amended by ADR-0080: the Response, Duel and Leader subsets are each played as four Seed Ranges, one test each, so that they run side by side, and the test over Seeds `0..100` joins them.)*

**Observation Coverage Counts**:
What the Games of an Observation Subset reached that the observation checks exist for (ADR-0053), counted by walking each Game once, linearly, never by replaying a prefix for each step: from `creation.opening.state`, `transition` each recorded Action and observe per Viewer as needed. One struct per ruleset in `observation_subsets.rs`, asserted equal to the ADR's table, each field also asserted at least 1 and named when it is 0. Small: `unseen_card_moves_observed` and `cards_moved_into_sight_observed` (Observed Events; the Small Ruleset has no face-down card and so no Concealed Card). Effects: `option_choices_decided` and `card_choices_decided`. Response: `stack_items_pushed` and `fizzles`. Duel: `concealed_cards_observed` (Observed GameStates holding a Concealed Card), `concealed_cards_turned_face_up`, `face_down_traps_activated` and `face_down_card_choice_candidates`. *(Amended by ADR-0069: Leader: `life_cards_dealt_unseen`, `life_cards_moved_to_a_hand_unseen` and `life_cards_moved_into_sight`, in `LeaderObservationCoverage`; the Life Zone is the one hidden construct.)* *(Amended by ADR-0081: the Life Zone is the Life Area.)* *(Amended by ADR-0085: the Leader's adds `life_cards_banished_into_sight`, a Life Card a [Banish] hit sends to the trash, seen by both Viewers.)* *(Amended by ADR-0087: the Leader's adds `lasting_effects_seen_beginning` and `lasting_effects_seen_ending`.)*

**Self-Play Pin**:
There is one per ruleset, three in all *(Amended by ADR-0045: four, with the **Duel Self-Play Pin**, `duel-self-play-seeds-0-1000.digest`, written only by the ignored `regenerate_duel_self_play_digests`)*: `crates/tcg-selfplay/tests/selfplay/golden/self-play-seeds-0-1000.digest` for the Small Ruleset, `effects-self-play-seeds-0-1000.digest` for the Effects Ruleset and `response-self-play-seeds-0-1000.digest` for the Response Ruleset (the **Response Self-Play Pin**, ADR-0039), written only by the ignored tests `regenerate_self_play_digests`, `regenerate_effects_self_play_digests` and `regenerate_response_self_play_digests`. Each is the committed text file: one line `seed actions digest` per Seed 0..1000, where `actions` is the number of accepted Actions and `digest` is a 64-bit FNV-1a, in hex, of the `Debug` lines of the creation trace, of each accepted Action followed by the Events of its trace, and of the Terminal Outcome. The 1,000-seed self-play test compares it byte for byte in the same pass that plays the Games *(amended by ADR-0053: under `Checks::EngineOnly`; the pins are byte-identical)*, and reports the first Seed that differs *(Amended by ADR-0040: the Response pin is compared whole by the test that joins the Seed Ranges, over the Games the Seed Range tests played; amended by ADR-0045: so is the Duel pin; amended by ADR-0046: so is the Effects pin, and the Small pin alone is still compared in the pass that plays its Games)*; only its ignored test rewrites it, so a change to a Game Record or an Event Trace is always a deliberate, reviewed diff, like a Golden Snapshot (ADR-0017, ADR-0021). *(Amended by ADR-0069: five, with the **Leader Self-Play Pin**, `leader-self-play-seeds-0-1000.digest`, written only by the ignored `regenerate_leader_self_play_digests`, and compared whole by the test that joins the Leader Seed Ranges.)*

**Invariant**:
A property that holds in every GameState and across every transition: no card gained or lost, each instance in exactly one zone, ordered zones keep their order rules, instances carry only the states their type declares, event-sourced consistency, an ended Game has no Legal Actions, and the Turn and Active Player are consistent (ADR-0020); and, since the Effects Ruleset, derived reads do not leak into stored state (the Recomputed GameState equals the engine's) and a rejected Action leaves the GameState intact (ADR-0026). Since Observations there are three more, checked for every Viewer: observations stay consistent, observations ignore hidden cards and observed actions round-trip (ADR-0031). The twelve are checked with `Checks::On`; `Checks::EngineOnly` checks the nine engine ones and does not observe (it exists so that the example can measure the cost of observing *(amended by ADR-0053: and it is what the four 1,000-Seed tests run *(Amended by ADR-0069: five, with the Leader's)*; the three observation Invariants run under `Checks::On` over the Observation Subset of each ruleset)*); `Checks::Off` checks none. The same Seed gives the same Game under all three.

**Invariant Violation**:
One violated Invariant with a detail naming the first offender, and, for the three over Observations, the Viewer whose Observations violate it (`viewer: Option<Viewer>`, `None` for the nine engine Invariants). A step reports at most one per Invariant, and per Viewer for the observation ones, ordered by Invariant and then by seat (ADR-0020, ADR-0031).

**Recomputed GameState**:
The fold of every Event of a Game, in order, onto the Empty GameState, with nothing the engine carried forward. Self-play and verification keep one and check that it equals the engine's GameState at the Opening Position and after every transition (`DerivedReadsDoNotLeak`). It differs from event-sourced consistency, which folds from the engine's own prior GameState and so cannot see a value carried outside an Event (ADR-0026). When the two differ, the violation names the first part that differs: the Turn Number, the Active Player, the phase (both values, ADR-0036), the Terminal Outcome, the Pending Decision, *(Amended by ADR-0041: a Player's Player state, naming the state and both values,)* then the cards and zones.

**Observed Step**:
What one Viewer observes at one step of a Game, the Opening Position or one accepted transition: its Observed Events (of the creation trace, or of the transition), the Taken Action (absent at the Opening Position), the Observed GameState after the step, its Derived Reads (for every Visible Card in handle order, every int field of its Card Definition in catalog order, through `derived_read`) and its Observed Legal Actions at the end of the step (ADR-0048). The leak check compares the real one with the one of the Relabelled Game (ADR-0031). *(Amended by ADR-0056: it is the engine's, `ObservedStep`, built by `DeclarativeRuleset::observed_step`, and it has a Wire Format, the **Observed Step document**: `format_version`, `viewer`, `events`, `taken`, `state`, `derived_reads`, `legal_actions`. A client receives one per Transition and one for the Opening Position.)*

**Hidden Cards**:
Of a Viewer at a step: the cards whose identity was never revealed to the Viewer by any Event of the Game so far, the step's own trace included. A card's identity is revealed when it is in a zone the Viewer sees while it is face-up or the Viewer owns it: at its `CardCreated`; at a `CardMoved` known at `from` or landing in a seen `to`; at a `CardMovedFaceDown` known at `from`, or owned by the Viewer; at a `CardTurned` known where it is, with the new Face (ADR-0048). A Concealed Card is hidden until it is revealed. They are computed by the harness from the Events and the zones' Visibility (ADR-0028's meaning), never from the Observer, so that the check does not trust what it tests. A card seen in the middle of a trace and gone again is not hidden (ADR-0031). The harness folds them as the Events arrive, step by step, and does not read the earlier Events of the Game again (`HiddenCardsFold`, ADR-0080).

**Relabelling**:
The permutation the leak check applies to the Hidden Cards of a Viewer *(Amended by ADR-0041: it leaves `PlayerStateChanged` unchanged, which names no card)*, built fresh per step and per Viewer, in the creation trace, every trace so far and the step's Action: the definitions are shuffled among the Hidden Cards of the same card type, one shuffle per card type, each with the state of its `CardCreated` (ADR-0048: before, across all card types with the state left behind; a Concealed Card shows its card type and its state), the ids are shuffled within the classes of Hidden Cards created with the same owner in the same zone (so the apply rules still hold), and in each shuffle of a zone the Viewer cannot see the positions that hold Hidden Cards are shuffled among themselves, one carried in the `unscanned` Events of a Paused Resolution included (ADR-0036). It draws from `RandomState::from_seed(Seed(seed.0 ^ RELABEL_STREAM))`, one per Game, never from the GameState's or the policy's generator, so verifying a record reproduces it (ADR-0031). *(Amended by ADR-0090: the `source` of a Paused Resolution and its `outer` frames, with their bound cards, go through the same permutation.)*

**Relabelled Game**:
The Game of the relabelled Events: they are folded from the Empty GameState, a fresh Observer follows them from the Empty GameState, and the relabelled Action and step are followed last. Its Observed Step must equal the real one. Built per step, so it costs O(steps squared) per Game (ADR-0031).

**Trigger Cap Rejection**:
A candidate Action that the Trigger Cap refused (`TriggerCapExceeded`, ADR-0023) while a GameState was listed with rejections. Self-play counts them per Game (`trigger_cap_rejections`, a `TriggerCapRejections`: `Counted(n)`, zero included, with checks on, and `NotMeasured` with `Checks::Off`, whose listings never see a refused candidate, so that "none seen" is never confused with "not measured" *(ADR-0036)*) and checks that each leaves the GameState intact (`RejectionLeavesStateIntact`). It is a counted outcome, never a Self-Play Failure: `pass_turn` is always listed, so the cap cannot leave a Game without a Legal Action (ADR-0026). *(Amended by ADR-0033: while a decision is pending it can. Amended by ADR-0037: so it can while a window is open, when the cap refuses the Pass and every window action; the Game then reports `NoLegalAction`, a Self-Play Failure like any other, with no special rule.)*

**Step Cap**:
The most Actions a self-played Game may accept. A Game that has not ended after that many is a Self-Play Failure; one that ends on its last allowed Action is not.

**Test-Time Budget**:
The most seconds the `selfplay` test binary (`cargo test -p tcg-selfplay --test selfplay`, already built) may take on the CI runner, committed in `crates/tcg-selfplay/tests/selfplay-time-budget.txt` and enforced by the CI job `selfplay-time-budget` through `.github/scripts/selfplay-time-budget.sh`, which fails and prints the measured time against the budget when the binary passes it (guardrail #138, ADR-0058). It was measured on the CI runner after the test profile and the round trips were made cheaper, with about 1.5 times margin. Raising it means changing the file, with the reason in an ADR. *(Amended by ADR-0069: it is 145 s since ticket [63], the Leader Ruleset's net having been added to the binary.)* *(Amended by ADR-0074: it is 175 s since ticket [65], the battle windows having lengthened the Leader Games.)* *(Amended by ADR-0080: it is 185 s since ticket [69], and it is compared with a normalised time, the measured one scaled by the reference time committed beside the budget over the one the Reference Workload takes around the run; the script runs the binary with 16 test threads. Its margin is not about 1.5 times: it is 1.36 times the median and 1.34 times the worst of the first three runs of the PR of ticket [69].)*

**Conformance Table**:
`rulesets/leader-ruleset/conformance.md`: one row for each section of the Comprehensive Rules, version 1.2.2, that states a rule of play (a row stands for the subsections of its section until one of them has its own), by section number and in this repository's words, with one of three statuses: done (the rule holds and the named tests show it), different on purpose (with the reason) or deferred (with the roadmap ticket that owns it). The numbers of the sections without a row are listed below it. `tests/conformance_table.rs` checks its shape and that every test a row names exists and runs (ticket #188, ADR-0080).

**Reference Workload**:
A fixed piece of work that uses nothing of this repository, `crates/tcg-selfplay/examples/reference_workload.rs`, timed on the CI runner one copy per core just before and just after the `selfplay` test binary, so that a slow runner is not read as slow code. Changing it, or the profile `cargo test` builds it with, invalidates the Test-Time Budget (ticket #188, ADR-0080).

**Open-Item Registry**:
`docs/adr/open-items.md`: one bullet per open item an ADR names, `- ADR-NNNN: "<verbatim quote>"`, followed by ` — decided by ADR-MMMM` once an ADR decides it (guardrail #132, ADR-0058). `tests/adr_open_items.rs` fails when a decided item's ADR-NNNN has no `Amended by ADR-MMMM`, when the quote is not in ADR-NNNN, when either ADR does not exist, or when a bullet is malformed. The registry is not an ADR: the ADR tests only read files named with four digits and a `-`.

**Marker**:
The parenthesis an amendment adds to an older ADR clause where it stands, `*(Amended by ADR-NNNN: ...)*` (`Superseded by` and the lowercase forms too; they nest). The text of the clause is kept. The ADR text test (guardrail #135, ADR-0058) removes every marker, with its `*` emphasis and one preceding space, from the text at the merge base with `origin/main` and from the text now, and fails on a line of the base that no line of the head matches, in order, or whose markers do not all survive: a line may only gain a marker, nested markers inside a marker at any depth, or new lines. A marker survives as a head marker of the same kind and ADR number with equal own text (nested markers removed), in which every marker nested in the base marker survives, in order, among the head marker's: the rule applies at every depth, so a marker may gain markers at any depth and is never deleted, reworded or reordered.

**Failure Report**:
The text of a Self-Play Failure, `Display for SelfPlayFailure` in `tcg-selfplay` (ADR-0057): the failure on one line (`seed N: failed after Action index I: Kind`), the heading `Game Record (Wire Format):` (`FAILURE_RECORD_HEADING`), and the failure's Game Record as Wire Format JSON. `tcg_wire::read_game_record` reads the text after the heading back to the record, so a failure found on one machine replays on any other (`verify_record`). The 1,000-Seed tests and the examples print it.

**Self-Play Failure**:
What self-play or the verification of a record reports instead of a Game *(Amended by ADR-0077: the Liveness Check reports it too, for a creation error, no Legal Action of the Deciding Player or a rejected Legal Action)*: the Seed, the index of the last accepted Action (absent at the Opening Position), a Game Record that reproduces it and its kind (an Invariant Violation, the Step Cap, no Legal Action, a Legal Action that was rejected, a creation error, or a replay error) *(Amended by ADR-0057: its report is the **Failure Report**, which holds the record as Wire Format JSON)*. What the record reproduces depends on the kind: for an Invariant Violation, verifying it fails with the same violation at the same index; for `RejectionLeavesStateIntact`, which is found while listing, it replays to the GameState in which the Action was rejected; for the Step Cap and no Legal Action, it verifies and replays to the GameState the failure stopped in; for a rejected Legal Action, it replays to the GameState in which that Action is rejected; for a creation error, replaying it fails with the creation error.

**Liveness**:
A property of a ruleset's Games: in every GameState the Game is over, or the Deciding Player has at least one Legal Action and each listed Action is accepted. A GameState of a Game that is on where nobody can act is stuck. A ruleset without a `turn` section has no Action and so is never live (only a Game over at creation passes). It is not one of the Invariants (guardrail #178, ADR-0077). *(Amended by ADR-0092: with a `redraw` Setup Step it has the Answers to it, and only a Game over when setup completes passes.)*

**Liveness Check**:
`check_liveness(ruleset, decks, seed, max_steps)` in `tcg-selfplay`: it plays up to `max_steps` Actions with the Uniform Random Policy, the same Game as self-play of that Seed, and checks Liveness in every GameState reached, the last one included. Reaching the bound is a success, not the Step Cap, and a failure is a Self-Play Failure. It checks no Invariant, and it proves nothing about a GameState it does not reach. The loader tests run it on the rulesets they build through `assert_live` (Seeds 0..2, 30 steps), except on a ruleset without a `turn` section; `tests/liveness_calls.rs` checks that each of their files that creates or replays a Game, by one of the calls it lists (`CREATING_CALLS`), calls `assert_live` or is exempt with a reason; a helper that is not in the list is not seen (ADR-0077).

**Top Back-Link Line**:
A line of an ADR that, once its leading `*` characters are stripped, begins `Amended by ADR-` or `Superseded by ADR-`, as opposed to an inline Marker. A new one stands in the top block of the ADR, the blank lines and Top Back-Link Lines right after its title; one new against the merge base that stands below the first other line fails (guardrail #156, ADR-0064). An old trailing one is never checked (`misplaced_back_link_lines`, `tests/adr_back_links.rs`).

**Source-Text Check**:
A `#[test]` that reads a Rust or Markdown text (a source, an ADR, a doc) *(Amended by ADR-0066: not a `.md` under `rulesets/`, a ruleset spec or the authoring guide read for its bytes or examples is game data)* and fails on what it finds, such as `every_new_back_link_line_stands_under_the_title` or `the_play_code_builds_session_errors_only_through_play_error`. A registry row of `docs/guardrails.md` that names one names its check functions (the pure functions that hold the rule) and a Fixture of each (guardrail #159, ADR-0065). It states its threat model, honest mistakes and not code written to defeat it, and is an allowlist of a shape where a type cannot carry the property.

**Fixture**:
Of a Source-Text Check, another test the same registry row names that calls one of the check's named check functions (the pure functions that hold its rule) on a literal text and reads no file; it asserts the exact violations of a text the check must reject (or accept) (ADR-0065). `tests/guardrail_registry.rs` checks that a Fixture is named, not that it covers every rule, nor that a named check function holds the rule rather than a shared helper.

**Owned Test File**:
A test file that registry rows own outright, listed in `OWNED_TEST_FILES` of `tests/guardrail_registry.rs`: every `#[test]` of it is named, in backticks, in a row that cites the file (guardrail #157, ADR-0066). A test file a row cites for a few of its tests, such as `crates/tcg-wasm/tests/local_game.rs`, is not owned.

**Marked Context Line**:
A line of `CONTEXT.md` that carries a Marker: a standard Marker that names an ADR by its number (the `ADR-NNNN` of an entry that describes the form names none, so that entry is free), or any other form that names `Amended by ADR-` or `Superseded by ADR-` followed by a digit. It keeps its text: it must still be in the file, and may only gain a standard Marker; a reworded or new line may not be given one. Lines without a Marker are free (guardrail #148, ADR-0067; `context_failures`, `tests/adr_back_links.rs`).

**Out-of-Scope Clause**:
Of an ADR, a paragraph (a run of non-blank lines) whose first line begins `Out of scope` or `out of scope` once its leading whitespace, `*` and `_` are stripped, or a bullet (a line that begins `- ` or `* ` after its indentation, with its continuation lines up to the next bullet or blank line) that holds `out of scope` or `Out of scope`. The guardrails it names as `#N` are what a newer ADR that implements guardrail #N (its text holds `Guardrail #N`, capital G, outside parentheses `( )` and brackets `[ ]`) must amend: the older ADR carries `Amended by` the implementer (guardrail #162, ADR-0068; `guardrail_back_link_obligations` and `missing_guardrail_back_links`, `tests/adr_back_links.rs`). A paragraph that only quotes a clause, such as a *Conflicts* paragraph, is not one.
