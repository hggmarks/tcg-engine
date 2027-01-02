//! The validated, typed Ruleset Definition. Values of these types are built only by
//! [`RulesetDefinition::validate`], so their invariants hold.

use std::num::NonZeroU32;

use super::draft::RulesetDraft;
use super::error::DefinitionError;
use crate::content_hash::ContentHash;
use crate::id::id_type;

id_type!(
    /// The identity of a Ruleset (`meta.id`).
    RulesetId
);
id_type!(
    /// The identity of a zone, unique among the zones.
    ZoneId
);
id_type!(
    /// The identity of a card type, unique among the card types.
    CardTypeId
);
id_type!(
    /// The identity of an Enum, unique among the ruleset's `enums` (ADR-0101).
    EnumId
);
id_type!(
    /// One value of an Enum, unique within it (ADR-0101).
    EnumValue
);
id_type!(
    /// The name of a field, unique within its card type.
    FieldName
);
id_type!(
    /// The name of an instance-state entry, unique within its card type.
    StateName
);
id_type!(
    /// The identity of a Player-State Schema, unique among them.
    PlayerStateId
);
id_type!(
    /// The identity of a deck input, unique among the inputs.
    DeckInputId
);
id_type!(
    /// The identity of an action, unique among the actions.
    ActionId
);
id_type!(
    /// The identity of a phase, unique among the phases of the turn.
    PhaseId
);
id_type!(
    /// The identity of a Response Window, unique among the windows.
    WindowId
);
id_type!(
    /// The name of an action parameter, unique within its action.
    ParamName
);
id_type!(
    /// The identity of a Duration, unique among the ruleset's `durations` (ADR-0086).
    DurationId
);
id_type!(
    /// The identity of a Prohibition, unique among the ruleset's `prohibitions` (ADR-0086).
    ProhibitionId
);
id_type!(
    /// The name of a Named Card Effect, unique among the ruleset's `named_effects` (ADR-0090).
    NamedEffectId
);
id_type!(
    /// The identity of a Moment, unique among the ruleset's `moments` (ADR-0096).
    MomentId
);
id_type!(
    /// The identity of a win condition, unique among the win conditions. It is the reason of a
    /// Loss by that win condition.
    WinConditionId
);

/// A validated Ruleset Definition (the typed model ADR-0004 first called `Ruleset`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesetDefinition {
    pub(super) meta: Meta,
    pub(super) parameters: Parameters,
    pub(super) zones: Vec<Zone>,
    pub(super) enums: Vec<EnumDefinition>,
    pub(super) card_types: Vec<CardType>,
    pub(super) player_state: Vec<PlayerStateSchema>,
    pub(super) deck_inputs: Vec<DeckInput>,
    pub(super) setup: Vec<SetupStep>,
    pub(super) actions: Vec<ActionDefinition>,
    pub(super) windows: Vec<Window>,
    pub(super) turn: Option<TurnStructure>,
    pub(super) win_conditions: Vec<WinCondition>,
    pub(super) effects_active_zones: Vec<ZoneId>,
    pub(super) triggers_lost_when_moved: bool,
    pub(super) durations: Vec<DurationId>,
    pub(super) named_effects: Vec<NamedEffectId>,
    pub(super) prohibitions: Vec<ProhibitionId>,
    pub(super) moments: Vec<MomentId>,
}

impl RulesetDefinition {
    /// Validates a draft and converts it into the typed model, reporting the first error.
    pub fn validate(draft: RulesetDraft) -> Result<RulesetDefinition, DefinitionError> {
        super::validate::validate(draft)
    }

    pub fn meta(&self) -> &Meta {
        &self.meta
    }

    pub fn parameters(&self) -> &Parameters {
        &self.parameters
    }

    /// The zones in declared order.
    pub fn zones(&self) -> &[Zone] {
        &self.zones
    }

    pub fn zone(&self, id: &ZoneId) -> Option<&Zone> {
        self.zones.iter().find(|zone| zone.id() == id)
    }

    /// The Enums in declared order; empty when the ruleset declares none (ADR-0101).
    pub fn enums(&self) -> &[EnumDefinition] {
        &self.enums
    }

    /// The card types in declared order.
    pub fn card_types(&self) -> &[CardType] {
        &self.card_types
    }

    pub fn card_type(&self, id: &CardTypeId) -> Option<&CardType> {
        self.card_types
            .iter()
            .find(|card_type| card_type.id() == id)
    }

    /// The Player-State Schemas in declared order; empty when the ruleset declares none (ADR-0041).
    pub fn player_state(&self) -> &[PlayerStateSchema] {
        &self.player_state
    }

    /// The deck inputs in declared order.
    pub fn deck_inputs(&self) -> &[DeckInput] {
        &self.deck_inputs
    }

    /// The Setup Steps in declared order; empty when the ruleset declares none.
    pub fn setup(&self) -> &[SetupStep] {
        &self.setup
    }

    /// The actions in declared order; empty when the ruleset declares none.
    pub fn actions(&self) -> &[ActionDefinition] {
        &self.actions
    }

    pub fn action(&self, id: &ActionId) -> Option<&ActionDefinition> {
        self.actions.iter().find(|action| action.id() == id)
    }

    /// The Response Windows in declared order; empty when the ruleset declares none.
    pub fn windows(&self) -> &[Window] {
        &self.windows
    }

    /// The window that `action` opens when it is taken outside a window: the one that lists it in
    /// `opened_by`. Validation guarantees an action opens at most one.
    pub fn window_opened_by(&self, action: &ActionId) -> Option<&Window> {
        self.windows
            .iter()
            .find(|window| window.opened_by.contains(action))
    }

    /// The structure of a Turn; `None` when the ruleset declares none, and the Game then has no
    /// Turns.
    pub fn turn(&self) -> Option<&TurnStructure> {
        self.turn.as_ref()
    }

    /// The win conditions in declared order; empty when the ruleset declares none, and the Game
    /// then ends only by a concession.
    pub fn win_conditions(&self) -> &[WinCondition] {
        &self.win_conditions
    }

    /// The Active Zones, where Card Effects act (`effects.active_zone` or `effects.active_zones`,
    /// ADR-0075), in the order the block declares them, which is the scan order: a Field Modifier
    /// applies from a carrier in any of them and only from them (ADR-0024), a `turn_start` or
    /// `pushed` trigger is eligible only while its card is in one (ADR-0023, ADR-0075), an activated
    /// ability is usable from any of them (ADR-0038); an `enter` trigger fires on arrival in the zone
    /// it names, whichever zone that is, and `turned_face_up` and `moved` wherever their card is
    /// (ADR-0050, ADR-0075). Empty when the ruleset declares none, and no Card Effect is then ever
    /// active: no modifier applies and no trigger is eligible, `enter`, `turned_face_up` and `moved`
    /// included.
    pub fn effects_active_zones(&self) -> &[ZoneId] {
        &self.effects_active_zones
    }

    /// Whether a queued trigger is lost when its card moves before it fires
    /// (`effects.lost_when_moved`, ADR-0097): the trigger woken by the move itself stays.
    pub fn triggers_lost_when_moved(&self) -> bool {
        self.triggers_lost_when_moved
    }

    /// Whether `zone` is one of the Active Zones (ADR-0075).
    pub fn is_effects_active_zone(&self, zone: &ZoneId) -> bool {
        self.effects_active_zones.contains(zone)
    }

    /// The Durations in declared order; empty when the ruleset declares none (ADR-0086). The engine
    /// gives a Duration no meaning of its own: an `end_lasting` says where one ends.
    pub fn durations(&self) -> &[DurationId] {
        &self.durations
    }

    /// The declared names of Named Card Effects, in declared order (ADR-0090).
    pub fn named_effects(&self) -> &[NamedEffectId] {
        &self.named_effects
    }

    /// The Prohibitions in declared order; empty when the ruleset declares none (ADR-0086). The
    /// engine gives a Prohibition no meaning of its own: the ruleset reads it where it applies.
    pub fn prohibitions(&self) -> &[ProhibitionId] {
        &self.prohibitions
    }

    /// The Moments in declared order; empty when the ruleset declares none (ADR-0096). The engine
    /// gives a Moment no meaning of its own: a step, an effect, a cost or an action phase says
    /// where one is reached.
    pub fn moments(&self) -> &[MomentId] {
        &self.moments
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    pub(super) id: RulesetId,
    pub(super) version: RulesetVersion,
    pub(super) content_hash: ContentHash,
}

impl Meta {
    pub fn id(&self) -> &RulesetId {
        &self.id
    }

    pub fn version(&self) -> RulesetVersion {
        self.version
    }

    /// The Content Hash of the ruleset file this definition was loaded from (ADR-0054).
    pub fn content_hash(&self) -> ContentHash {
        self.content_hash
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RulesetVersion(pub(super) u32);

impl RulesetVersion {
    /// The version with this number, for a frontend that reads one (ADR-0055).
    pub fn new(version: u32) -> RulesetVersion {
        RulesetVersion(version)
    }

    pub fn get(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameters {
    pub(super) player_count: PlayerCount,
    pub(super) starting_player: PlayerPosition,
}

impl Parameters {
    pub fn player_count(&self) -> PlayerCount {
        self.player_count
    }

    pub fn starting_player(&self) -> PlayerPosition {
        self.starting_player
    }
}

/// The number of Players in a Game; at least 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlayerCount(pub(super) NonZeroU32);

impl PlayerCount {
    pub fn get(self) -> u32 {
        self.0.get()
    }
}

/// A 0-based position in the Player Order; always below the [`PlayerCount`] it was validated with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlayerPosition(pub(super) u32);

impl PlayerPosition {
    pub fn get(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    pub(super) id: ZoneId,
    pub(super) visibility: Visibility,
    pub(super) ordered: bool,
}

impl Zone {
    pub fn id(&self) -> &ZoneId {
        &self.id
    }

    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    /// Whether the zone keeps its cards in order. A shuffle, a draw and a move take cards only from
    /// an ordered zone (ADR-0013).
    pub fn ordered(&self) -> bool {
        self.ordered
    }
}

/// Who may see the cards of a zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Hidden,
    Owner,
    Public,
}

/// Which way a card faces (ticket [46], ADR-0047): a primitive of the Card Instance, changed only by
/// the Events `CardMovedFaceDown` and `CardTurned` (a `CardMoved` lands its card face-up). Every card
/// is created `Up`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Face {
    Up,
    Down,
}

impl Face {
    /// The text `.face` reads and the format writes: `"up"` or `"down"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Face::Up => "up",
            Face::Down => "down",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardType {
    pub(super) id: CardTypeId,
    pub(super) fields: Vec<FieldSchema>,
    pub(super) enum_sets: Vec<EnumSetSchema>,
    /// The names of `fields` and of `enum_sets` together, in declared order.
    pub(super) declared: Vec<FieldName>,
    pub(super) instance_state: Vec<InstanceStateSchema>,
    pub(super) allows_effects: bool,
}

impl CardType {
    pub fn id(&self) -> &CardTypeId {
        &self.id
    }

    /// The scalar fields in declared order.
    pub fn fields(&self) -> &[FieldSchema] {
        &self.fields
    }

    /// The Enum Set fields in declared order (ADR-0101).
    pub fn enum_sets(&self) -> &[EnumSetSchema] {
        &self.enum_sets
    }

    /// The names of the scalar and the Enum Set fields in declared order, the order a Card
    /// Definition is asked for them.
    pub(crate) fn declared_names(&self) -> &[FieldName] {
        &self.declared
    }

    /// The instance-state entries in declared order.
    pub fn instance_state(&self) -> &[InstanceStateSchema] {
        &self.instance_state
    }

    pub fn allows_effects(&self) -> bool {
        self.allows_effects
    }
}

/// A declared Enum: a closed list of values, never empty and never repeating (ADR-0101).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumDefinition {
    pub(super) id: EnumId,
    pub(super) values: Vec<EnumValue>,
}

impl EnumDefinition {
    pub fn id(&self) -> &EnumId {
        &self.id
    }

    /// The values in declared order.
    pub fn values(&self) -> &[EnumValue] {
        &self.values
    }
}

/// An Enum Set field of a card type: a Card Definition gives it one or more values of one Enum. It
/// is no scalar field: no expression takes it as a value and nothing modifies it (ADR-0101).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumSetSchema {
    pub(super) name: FieldName,
    pub(super) of: EnumId,
}

impl EnumSetSchema {
    pub fn name(&self) -> &FieldName {
        &self.name
    }

    /// The Enum whose values the field holds.
    pub fn of(&self) -> &EnumId {
        &self.of
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSchema {
    pub(super) name: FieldName,
    pub(super) field_type: FieldType,
}

impl FieldSchema {
    pub fn name(&self) -> &FieldName {
        &self.name
    }

    pub fn field_type(&self) -> FieldType {
        self.field_type
    }
}

/// The supported scalar types. `enum` belongs to ADR-0004's closed set but is not supported yet,
/// and `enum set` is not a scalar: it is an [`EnumSetSchema`] (ADR-0101).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldType {
    Int,
    Bool,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceStateSchema {
    pub(super) name: StateName,
    pub(super) state_type: FieldType,
    pub(super) init: Initializer,
}

impl InstanceStateSchema {
    pub fn name(&self) -> &StateName {
        &self.name
    }

    pub fn state_type(&self) -> FieldType {
        self.state_type
    }

    pub fn init(&self) -> &Initializer {
        &self.init
    }
}

/// How an instance-state entry gets its value when a card instance is created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Initializer {
    Literal(FieldValue),
    /// The value of the named field of the same card type.
    FromField(FieldName),
}

/// A value of one of the supported field types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    Int(i64),
    Bool(bool),
    Text(String),
}

impl FieldValue {
    pub fn field_type(&self) -> FieldType {
        match self {
            Self::Int(_) => FieldType::Int,
            Self::Bool(_) => FieldType::Bool,
            Self::Text(_) => FieldType::Text,
        }
    }
}

/// A Player-State Schema (ADR-0041): one value every Player holds, its type and the value every
/// Player starts the Game with. The ruleset names it; the engine names no Player state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerStateSchema {
    pub(super) id: PlayerStateId,
    pub(super) state_type: FieldType,
    pub(super) init: FieldValue,
}

impl PlayerStateSchema {
    pub fn id(&self) -> &PlayerStateId {
        &self.id
    }

    pub fn state_type(&self) -> FieldType {
        self.state_type
    }

    /// The value every Player starts with; it has the type of the schema.
    pub fn init(&self) -> &FieldValue {
        &self.init
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckInput {
    pub(super) id: DeckInputId,
    pub(super) card_types: Vec<CardTypeId>,
    pub(super) size: u32,
    pub(super) max_copies: Option<u32>,
    pub(super) zone: ZoneId,
    pub(super) shares: Option<SharedValue>,
}

/// `shares: { field, with }` of a Deck Input: each of its cards holds a value of the Enum Set
/// `field` that the one card of the input `with` holds (ADR-0101).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedValue {
    pub(super) field: FieldName,
    pub(super) with: DeckInputId,
}

impl SharedValue {
    /// The Enum Set that every card type of both inputs has, of one Enum.
    pub fn field(&self) -> &FieldName {
        &self.field
    }

    /// The input of one card whose values are shared.
    pub fn with(&self) -> &DeckInputId {
        &self.with
    }
}

impl DeckInput {
    pub fn id(&self) -> &DeckInputId {
        &self.id
    }

    /// The card types a deck for this input may hold, in declared order.
    pub fn card_types(&self) -> &[CardTypeId] {
        &self.card_types
    }

    pub fn size(&self) -> u32 {
        self.size
    }

    pub fn max_copies(&self) -> Option<u32> {
        self.max_copies
    }

    /// The zone the cards of this input are placed in.
    pub fn zone(&self) -> &ZoneId {
        &self.zone
    }

    /// The Shared Value the cards of this input must hold, if any (ADR-0101).
    pub fn shares(&self) -> Option<&SharedValue> {
        self.shares.as_ref()
    }
}

/// Which Players a step applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerSelector {
    /// Every Player, in seat order. A step runs fully for one Player before the next Player.
    Each,
    /// The Active Player: during a Turn, the Player whose Turn it is; during setup, the starting
    /// Player.
    Active,
}

/// One step of Game setup, run after the cards of the Deck Lists are placed. Its zones and Player
/// states exist in the Ruleset Definition it was validated with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupStep {
    /// Shuffles `zone` of each selected Player with the GameState's Random State.
    Shuffle {
        player: PlayerSelector,
        zone: ZoneId,
    },
    /// Asks each selected Player whether to put back `to` on `from`, shuffle and draw as many.
    Redraw {
        player: PlayerSelector,
        from: ZoneId,
        to: ZoneId,
    },
    /// Moves `count` cards, one at a time from the top of `from` onto the top of `to`.
    Draw {
        player: PlayerSelector,
        from: ZoneId,
        to: ZoneId,
        count: SetupCount,
    },
    /// Sets the Player state `state` of each selected Player to `value`, if it changes (ADR-0041).
    SetPlayerState {
        player: PlayerSelector,
        state: PlayerStateId,
        value: FieldValue,
    },
    /// Adds `amount` to the int Player state `state` of each selected Player, with checked
    /// arithmetic (ADR-0041).
    AddPlayerState {
        player: PlayerSelector,
        state: PlayerStateId,
        amount: i64,
    },
}

/// How many cards a setup `draw` moves (ADR-0070).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupCount {
    /// An unquoted integer of at least 1.
    Fixed(NonZeroU32),
    /// `{ ref: <card type>.<field> }`: that int field of the drawing Player's one card of
    /// `card_type`, read as a `ref` reads it (with the active Field Modifiers).
    Field {
        card_type: CardTypeId,
        field: FieldName,
    },
}

/// A declared action: the cards it takes as parameters, the costs paid and the effects that run
/// when a Player takes it. Its id is unique among the actions. Every ref in it names one of its
/// params and a field or instance state of that param's card type, of the type its slot needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionDefinition {
    pub(super) id: ActionId,
    pub(super) params: Vec<Param>,
    pub(super) costs: Vec<Cost>,
    pub(super) effects: Vec<Effect>,
    pub(super) on_fizzle: Vec<Effect>,
}

impl ActionDefinition {
    pub fn id(&self) -> &ActionId {
        &self.id
    }

    /// The params in declared order; an Action supplies one argument for each, in this order.
    pub fn params(&self) -> &[Param] {
        &self.params
    }

    /// The costs, in the order they are paid.
    pub fn costs(&self) -> &[Cost] {
        &self.costs
    }

    /// The effects, in the order they run.
    pub fn effects(&self) -> &[Effect] {
        &self.effects
    }

    /// The effects that run in place of `effects` when the Stack Item of this action Fizzles.
    pub fn on_fizzle(&self) -> &[Effect] {
        &self.on_fizzle
    }
}

/// A Response Window (ADR-0037): the Actions that open it, and the Actions the Player with
/// Priority may take while it is open. Every id names a declared action. An action taken in an open
/// window, and an opening action taken outside one, is pushed onto the Stack instead of resolving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub(super) id: WindowId,
    pub(super) opened_by: Vec<ActionId>,
    pub(super) actions: Vec<ActionId>,
    pub(super) abilities: bool,
    pub(super) fizzles_after: Vec<ActionId>,
}

impl Window {
    pub fn id(&self) -> &WindowId {
        &self.id
    }

    /// The actions that open this window, in declared order. No action opens two windows.
    pub fn opened_by(&self) -> &[ActionId] {
        &self.opened_by
    }

    /// The actions that may be taken while this window is open, in declared order: the order the
    /// Legal Actions of the Player with Priority list them.
    pub fn actions(&self) -> &[ActionId] {
        &self.actions
    }

    /// Whether the activated abilities of cards in an Active Zone may be used while this window is
    /// open (ADR-0038). The declaration of the window, never a property of an ability.
    pub fn abilities(&self) -> bool {
        self.abilities
    }

    /// The actions of this window after which the Opening Item is checked, in declared order:
    /// once an opener among them is pushed, or a response among them resolves or Fizzles, an
    /// Opening Item left alone on the Stack that Fizzles does so at once (ADR-0097).
    pub fn fizzles_after(&self) -> &[ActionId] {
        &self.fizzles_after
    }
}

/// A card the Action supplies. It must fit one of the param's alternatives (at least one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub(super) name: ParamName,
    pub(super) alternatives: Vec<ParamAlternative>,
}

impl Param {
    pub fn name(&self) -> &ParamName {
        &self.name
    }

    /// The alternatives in declared order; never empty. The first one the card fits is the one that
    /// binds.
    pub fn alternatives(&self) -> &[ParamAlternative] {
        &self.alternatives
    }
}

/// One way to fill a param: a card instance of `card_type` in the `zone` of its owner, who is the
/// acting Player or an Opponent, and that makes the Where Condition hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamAlternative {
    pub(super) zone: ZoneId,
    pub(super) card_type: CardTypeId,
    pub(super) owner: ParamOwner,
    pub(super) condition: Option<Expression>,
}

impl ParamAlternative {
    pub fn zone(&self) -> &ZoneId {
        &self.zone
    }

    pub fn card_type(&self) -> &CardTypeId {
        &self.card_type
    }

    pub fn owner(&self) -> ParamOwner {
        self.owner
    }

    /// The `where` condition, read on the card and the params declared before it.
    pub fn condition(&self) -> Option<&Expression> {
        self.condition.as_ref()
    }
}

/// Whose card a param alternative takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamOwner {
    /// The acting Player (`owner` absent).
    Actor,
    /// Any Player other than the acting Player (`owner: opponent`).
    Opponent,
}

/// A validated expression. Its operands have the types their operator needs: `Eq` compares two
/// values of one type, `Gt`, `Gte`, `Lt` and `Lte` two ints, `And` any number of bools, and all of
/// them are bool; `Add` and `Sub` take two ints and are int (ADR-0043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expression {
    Literal(FieldValue),
    /// The value a [`ValueRef`] reads.
    Value(ValueRef),
    Eq(Box<Expression>, Box<Expression>),
    /// `gt: [a, b]`: holds when `a` is strictly greater than `b` (ADR-0043).
    Gt(Box<Expression>, Box<Expression>),
    Gte(Box<Expression>, Box<Expression>),
    /// `lt: [a, b]`: holds when `a` is strictly less than `b` (ADR-0043).
    Lt(Box<Expression>, Box<Expression>),
    Lte(Box<Expression>, Box<Expression>),
    /// `add: [a, b]`: `a + b`, checked; an overflow is `ArithmeticOverflow` (ADR-0043). Int.
    Add(Box<Expression>, Box<Expression>),
    /// `sub: [a, b]`: `a - b`, checked; an overflow is `ArithmeticOverflow` (ADR-0043). Int.
    Sub(Box<Expression>, Box<Expression>),
    /// Holds when every operand holds; with no operand it holds.
    And(Vec<Expression>),
    /// Holds when the card is a card instance of `card_type`.
    IsCardType {
        card: CardRef,
        card_type: CardTypeId,
    },
    /// The value of a Player state of one Player (ADR-0041).
    PlayerValue(PlayerRef),
    /// The number of cards in one Player's zone, derived from the GameState (ADR-0042). Int.
    ZoneCount(ZoneCount),
    /// Holds on the Game's first Turn only: the Turn Number is 1 (ADR-0042). Bool.
    FirstTurn,
    /// Holds while a Turn is in progress and the Active Player is the owner of `self` (ADR-0075).
    /// Bool; a Card Effect's only.
    OwnTurn,
    /// Holds when a Lasting Effect forbids `prohibition` to the card (ADR-0086). Bool.
    Prohibited {
        card: CardRef,
        prohibition: ProhibitionId,
    },
    /// Holds when the Enum Set holds at least one of `values`, which are values of its Enum, never
    /// none and never repeated (ADR-0101). Bool.
    HasAny {
        set: EnumSetRef,
        values: Vec<EnumValue>,
    },
    /// The number of values the Enum Set holds (ADR-0101). Int.
    ValueCount(EnumSetRef),
    /// Holds when `text` holds `part`, which is not empty, with its case (ADR-0101). Bool.
    ContainsText {
        text: Box<Expression>,
        part: String,
    },
}

/// `{ ref: <param>.<name> }` where `name` is an Enum Set of every card type the param may take, all
/// of one Enum (ADR-0101).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumSetRef {
    pub(super) param: ParamName,
    pub(super) field: FieldName,
}

impl EnumSetRef {
    pub fn param(&self) -> &ParamName {
        &self.param
    }

    pub fn field(&self) -> &FieldName {
        &self.field
    }
}

/// `{ count: { zone, player } }`: the number of cards in the zone of one Player, derived from the
/// GameState and never stored (ADR-0042). The zone exists and the selector is one its scope allows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneCount {
    pub(super) zone: ZoneId,
    pub(super) player: PlayerRefSelector,
}

impl ZoneCount {
    pub fn zone(&self) -> &ZoneId {
        &self.zone
    }

    /// Whose zone it counts; never `Judged`.
    pub fn player(&self) -> PlayerRefSelector {
        self.player
    }
}

/// The Player a Player Ref reads (ADR-0041).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerRefSelector {
    /// No `player:` key: the Player a win condition judges. Only a `WinConditionWhen::PlayerState`
    /// has it.
    Judged,
    /// The Active Player.
    Active,
    /// The owner of `self`, the carrying card. Only a Card Effect has it.
    Controller,
    /// The opponent of the acting Player in an action, of the controller in a Card Effect.
    Opponent,
}

/// The Players a Player-state write in an action or a Card Effect changes (ADR-0041).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerTarget {
    /// Every Player, in seat order.
    Each,
    Active,
    Controller,
    Opponent,
}

/// `{ ref: player.<id>, player: <selector> }`: a Player state of one Player (ADR-0041).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerRef {
    pub(super) selector: PlayerRefSelector,
    pub(super) state: PlayerStateId,
}

impl PlayerRef {
    pub fn selector(&self) -> PlayerRefSelector {
        self.selector
    }

    pub fn state(&self) -> &PlayerStateId {
        &self.state
    }
}

/// `{ ref: <param> }`: the card a param is bound to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardRef {
    pub(super) param: ParamName,
}

impl CardRef {
    pub fn param(&self) -> &ParamName {
        &self.param
    }
}

/// `{ ref: <param>.<name> }`: a value of the card a param is bound to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueRef {
    pub(super) param: ParamName,
    pub(super) value: CardValue,
}

impl ValueRef {
    pub fn param(&self) -> &ParamName {
        &self.param
    }

    pub fn value(&self) -> &CardValue {
        &self.value
    }
}

/// Which value of a card a [`ValueRef`] reads, decided when the definition is validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardValue {
    /// A field of the card's definition.
    Field(FieldName),
    /// An instance state of the card.
    State(StateName),
    /// The card's Face as text, `"up"` or `"down"` (`<card>.face`, ADR-0047).
    Face,
}

/// A cost of an action, paid before its effects run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cost {
    /// Reaches the Moment for the acting Player (ADR-0096). In a cost it only emits the Event.
    Moment(MomentId),
    /// Taps the first `count` untapped cards (a card whose card type declares `tapped` and whose
    /// value is false), in list order, of the acting Player's `zone`.
    Tap { zone: ZoneId, count: TapCount },
    /// Taps `card`, which must be untapped; every card type its param may take declares a bool
    /// `tapped` instance state.
    TapCard { card: CardRef },
    /// Moves `card` from the zone it is in onto the Top of `to`, a zone of its owner, as the
    /// `move` effect does. With `face: Down` it is a `CardMovedFaceDown`, and `to` is public.
    Move {
        card: CardRef,
        to: ZoneId,
        face: Face,
    },
    /// Turns `card` in place to `face`, if it changes (ADR-0047).
    Turn { card: CardRef, face: Face },
    /// Sets the Player state `state` of each target to `value`, if it changes (ADR-0041).
    SetPlayerState {
        player: PlayerTarget,
        state: PlayerStateId,
        value: FieldValue,
    },
    /// Adds `amount` to the int Player state `state` of each target, with checked arithmetic
    /// (ADR-0041). The amount is evaluated once, when the cost is paid.
    AddPlayerState {
        player: PlayerTarget,
        state: PlayerStateId,
        amount: Amount,
    },
}

/// An effect of an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Reaches the Moment for the acting Player, and resolves every trigger woken so far before
    /// the next effect (ADR-0096).
    Moment(MomentId),
    /// Ends the Turn: the phases after the current one run, then the next Player's Turn begins.
    EndTurn,
    /// Moves to the next action phase of the Turn, running the automatic phases between (ADR-0042).
    AdvancePhase,
    /// Moves `card` from the zone it is in onto the Top of `to`, a zone of its owner. With
    /// `face: Down` it is a `CardMovedFaceDown`, and `to` is public (ADR-0047).
    Move {
        card: CardRef,
        to: ZoneId,
        face: Face,
    },
    /// Turns `card` in place to `face`, if it changes (ADR-0047).
    Turn { card: CardRef, face: Face },
    /// Replaces the Bound Card of `param` in the Opening Item, the bottom Stack Item, by `card`
    /// (ADR-0074). Only an action a Response Window lists in its `actions` has it.
    Rebind { param: ParamName, card: CardRef },
    /// Sets the instance state `state` of `card` to `value`, if it changes.
    SetState {
        card: CardRef,
        state: StateName,
        value: FieldValue,
    },
    /// Adds `amount` to the int instance state `state` of `card`, with checked arithmetic. The
    /// amount is evaluated when the effect runs (ADR-0041).
    AddState {
        card: CardRef,
        state: StateName,
        amount: Amount,
    },
    /// Draws for `player`: moves `count` cards one at a time from the Top of `from` onto the Top
    /// of `to` of that player; an empty `from` emits DrawFromEmptyZone and stops. `count` is read
    /// when the draw runs (ADR-0072).
    Draw {
        player: EffectPlayer,
        from: ZoneId,
        to: ZoneId,
        count: DrawCount,
        /// The state set on each card as it arrives (ADR-0099).
        set: Option<DrawnState>,
    },
    /// Runs `then` if the condition holds when the effect runs, `otherwise` if not.
    If {
        condition: Expression,
        then: Vec<Effect>,
        otherwise: Vec<Effect>,
    },
    /// An Option Choice (ADR-0033): `decider` picks one of `options`, at least two effect lists
    /// (any of them may be empty), and the chosen one runs. Only the `do` of a Triggered or a Named
    /// Card Effect and the `effects` of an action have it (ADR-0090).
    ChooseOne {
        decider: Decider,
        options: Vec<Vec<Effect>>,
    },
    /// A Card Choice (ADR-0034): `decider` picks one card among the Candidates of `param`, and the
    /// name `param.name()` reads it in the effects after this one in the same list and in
    /// everything nested in them. `param` is an Action Param validated like any other. It stands
    /// where `ChooseOne` does (ADR-0090).
    ChooseCard { decider: Decider, param: Param },
    /// Sets the Player state `state` of each target to `value`, if it changes (ADR-0041).
    SetPlayerState {
        player: PlayerTarget,
        state: PlayerStateId,
        value: FieldValue,
    },
    /// Adds `amount` to the int Player state `state` of each target, with checked arithmetic; an
    /// overflow refuses the Action (ADR-0041). The amount is evaluated once, when the effect runs,
    /// and every target gets that amount.
    AddPlayerState {
        player: PlayerTarget,
        state: PlayerStateId,
        amount: Amount,
    },
    /// Begins a Lasting Effect on `card` that lasts `duration` (ADR-0086). Its controller is the
    /// acting Player of an action or the owner of `self` in a Card Effect.
    Lasting {
        card: CardRef,
        duration: DurationId,
        change: LastingChange,
    },
    /// Ends the Lasting Effects that match (ADR-0086). Not in a Card Effect.
    EndLasting(EndLasting),
    /// Use Effect (ADR-0090): runs the Named Card Effect `effect` of `card` at this point, with
    /// `self` bound to the card. A card without it does nothing. Only in the `effects` of an action.
    UseEffect {
        card: CardRef,
        effect: NamedEffectId,
    },
}

/// What a Lasting Effect does to its card while it lasts (ADR-0086).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LastingChange {
    /// Adds `amount` to the derived value of the int field `field`. The amount is evaluated once,
    /// when the effect begins; an amount of 0 begins nothing.
    Modify { field: FieldName, amount: Amount },
    /// Forbids `prohibition` to the card.
    Prohibit(ProhibitionId),
}

/// An `end_lasting` (ADR-0086): ends each Lasting Effect of `duration` whose controller is the
/// selected Player, in the order they began. With `from_earlier_turns`, only those that began in an
/// earlier Turn than the current one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndLasting {
    pub(super) duration: DurationId,
    pub(super) controller: EffectPlayer,
    pub(super) from_earlier_turns: bool,
}

impl EndLasting {
    pub fn duration(&self) -> &DurationId {
        &self.duration
    }

    /// `active` or `opponent`: a loaded `end_lasting` never holds `controller`.
    pub fn controller(&self) -> EffectPlayer {
        self.controller
    }

    pub fn from_earlier_turns(&self) -> bool {
        self.from_earlier_turns
    }
}

/// What an `add_state` of an action, a cost or a Card Effect adds: an int [`Expression`], evaluated
/// when the `add_state` runs (ADR-0043, which replaces ADR-0041's literal, ref or `sub`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Amount(pub(super) Expression);

impl Amount {
    /// The int Expression the amount evaluates.
    pub fn expression(&self) -> &Expression {
        &self.0
    }
}

/// The `count` of a `draw` effect (ADR-0072): an int Expression, read when the draw runs. A literal
/// is at least 1, checked at load; 0 draws nothing; a negative value refuses the Action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawCount(pub(super) Expression);

impl DrawCount {
    /// The int Expression the count evaluates.
    pub fn expression(&self) -> &Expression {
        &self.0
    }
}

/// The **Drawn State** of a `draw` effect (ADR-0099): the instance state set on each card the draw
/// moves, right after its move, if its card type declares the state and the value differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawnState {
    pub(super) state: StateName,
    pub(super) value: FieldValue,
}

impl DrawnState {
    pub fn state(&self) -> &StateName {
        &self.state
    }

    pub fn value(&self) -> &FieldValue {
        &self.value
    }
}

/// The `count` of a `tap: { zone, count }` cost (ADR-0076, after ADR-0072's [`DrawCount`]): an int
/// Expression, read when the cost is paid. A literal is at least 1, checked at load; 0 taps nothing;
/// a negative value refuses the Action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TapCount(pub(super) Expression);

impl TapCount {
    /// The int Expression the count evaluates.
    pub fn expression(&self) -> &Expression {
        &self.0
    }
}

/// The Player a Choice asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decider {
    /// The owner of `self`, the carrying card.
    Controller,
    /// The other Player: the controller's opponent.
    Opponent,
}

/// The player an effect acts for (ADR-0071).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectPlayer {
    /// The owner of `self`, the carrying card. Only in a Card Effect.
    Controller,
    /// The Active Player.
    Active,
    /// The opponent: of the acting Player in an action's effects, of the controller in a Card
    /// Effect. Defined for exactly 2 Players.
    Opponent,
}

/// The phases of every Turn, in order. At least one has actions: the Game waits in each of them, in
/// turn, for the Active Player (ADR-0042).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnStructure {
    pub(super) phases: Vec<Phase>,
}

impl TurnStructure {
    /// The phases in declared order.
    pub fn phases(&self) -> &[Phase] {
        &self.phases
    }
}

/// One phase of a Turn. Its id is unique among the phases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phase {
    pub(super) id: PhaseId,
    pub(super) kind: PhaseKind,
    pub(super) abilities: bool,
    pub(super) moment: Option<MomentId>,
}

impl Phase {
    pub fn id(&self) -> &PhaseId {
        &self.id
    }

    pub fn kind(&self) -> &PhaseKind {
        &self.kind
    }

    /// Whether this action phase allows Phase Activates (ADR-0076); false for every automatic
    /// phase.
    pub fn abilities(&self) -> bool {
        self.abilities
    }

    /// The Moment reached when this action phase begins, for the Active Player (ADR-0096); `None`
    /// for every automatic phase, whose steps say where a Moment is reached.
    pub fn moment(&self) -> Option<&MomentId> {
        self.moment.as_ref()
    }
}

/// What a phase does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhaseKind {
    /// Runs its steps in order when the phase begins.
    Automatic(Vec<AutomaticStep>),
    /// Waits for the Active Player, who may take only these actions.
    Actions(Vec<ActionId>),
}

/// Where a `move` takes its cards from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    /// The Top of the source zone.
    Top,
}

/// A condition of an `if` step, evaluated when the step runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    /// Holds on the Game's first Turn only: the Turn Number is 1.
    FirstTurn,
}

/// One step of an automatic phase. Its zones, states and values exist and fit in the Ruleset
/// Definition it was validated with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomaticStep {
    /// Reaches the Moment for the Active Player, and resolves every trigger woken so far before
    /// the next step (ADR-0096).
    Moment(MomentId),
    /// Sets `tapped` to false on every card of the listed zones of each selected Player whose card
    /// type declares it, except a card a Lasting Effect forbids `unless_prohibited` (ADR-0086).
    Untap {
        player: PlayerSelector,
        zones: Vec<ZoneId>,
        unless_prohibited: Option<ProhibitionId>,
    },
    /// Ends the Lasting Effects that match (ADR-0086). Its `opponent` is the opponent of the Active
    /// Player.
    EndLasting(EndLasting),
    /// Sets `state` to `value` on every card of `zone` of each selected Player whose card type
    /// declares it.
    SetState {
        player: PlayerSelector,
        zone: ZoneId,
        state: StateName,
        value: FieldValue,
    },
    /// Moves up to `count` cards, one at a time from the Top of `from` onto the Top of `to`. If
    /// `from` runs out first, a draw-from-empty fact is recorded.
    Draw {
        player: PlayerSelector,
        from: ZoneId,
        to: ZoneId,
        count: NonZeroU32,
    },
    /// Moves up to `count` cards, one at a time from `position` of `from` onto the Top of `to`;
    /// it moves the cards there are.
    Move {
        player: PlayerSelector,
        from: ZoneId,
        to: ZoneId,
        count: NonZeroU32,
        position: Position,
    },
    /// Runs `then` if the condition holds when the step runs, `otherwise` if not.
    If {
        condition: Condition,
        then: Vec<AutomaticStep>,
        otherwise: Vec<AutomaticStep>,
    },
    /// Sets the Player state `state` of each selected Player to `value`, if it changes (ADR-0041).
    SetPlayerState {
        player: PlayerSelector,
        state: PlayerStateId,
        value: FieldValue,
    },
    /// Adds `amount` to the int Player state `state` of each selected Player, with checked
    /// arithmetic (ADR-0041).
    AddPlayerState {
        player: PlayerSelector,
        state: PlayerStateId,
        amount: i64,
    },
}

/// A declared win condition: when it holds for a Player, that Player loses (ADR-0014). Its id is
/// unique among the win conditions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WinCondition {
    pub(super) id: WinConditionId,
    pub(super) when: WinConditionWhen,
    pub(super) loser: Loser,
}

impl WinCondition {
    pub fn id(&self) -> &WinConditionId {
        &self.id
    }

    pub fn when(&self) -> &WinConditionWhen {
        &self.when
    }

    pub fn loser(&self) -> Loser {
        self.loser
    }
}

/// When a win condition holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WinConditionWhen {
    /// A draw from this zone found it empty, in the transition being evaluated. The zone exists in
    /// the Ruleset Definition it was validated with.
    DrawFromEmpty(ZoneId),
    /// The Player has no card in this zone in the GameState the transition produced. The zone exists
    /// in the Ruleset Definition it was validated with.
    ZoneEmpty(ZoneId),
    /// `condition` holds for a Player when some card instance of the card type `subject` owned by
    /// that Player makes it true in the GameState the transition produced. Its refs keep the
    /// subject's card type id as their param.
    Expression {
        subject: CardTypeId,
        condition: Expression,
    },
    /// `condition` holds for a Player when it is true, reading that Player's Player state (its
    /// Player Refs are all `PlayerRefSelector::Judged`), in the GameState the transition produced
    /// (ADR-0041).
    PlayerState(Expression),
}

/// Which Player loses when a win condition holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loser {
    /// The Player the condition holds for: for `draw_from_empty`, the Player who drew; for
    /// `zone_empty`, the Player whose zone has no card; for an expression, the owner of the card
    /// instance that makes it true.
    Owner,
}
