//! Plain data that a frontend fills before validation. No field has an invariant.

use super::model::{FieldValue, Visibility};
use crate::content_hash::ContentHash;

/// An unvalidated Ruleset Definition. Field names mirror the keys of the ruleset format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesetDraft {
    pub meta: MetaDraft,
    pub parameters: ParametersDraft,
    pub zones: Vec<ZoneDraft>,
    /// The Enums, in order. Empty means none (ADR-0101).
    pub enums: Vec<EnumDraft>,
    pub card_types: Vec<CardTypeDraft>,
    /// The Player-State Schemas, in order. Empty means none (ADR-0041).
    pub player_state: Vec<PlayerStateDraft>,
    pub inputs: Vec<DeckInputDraft>,
    /// The Setup Steps, in order. Empty means no steps.
    pub setup: Vec<SetupStepDraft>,
    /// The actions, in order. Empty means none.
    pub actions: Vec<ActionDraft>,
    /// The Response Windows, in order. Empty means none.
    pub windows: Vec<WindowDraft>,
    /// The turn structure. `None` means the Game has no Turns.
    pub turn: Option<TurnDraft>,
    /// The win conditions, in order. Empty means none: the Game never ends, except by a
    /// concession.
    pub win_conditions: Vec<WinConditionDraft>,
    /// The `effects` block. `None` declares no Active Zone: no Card Effect is ever active.
    pub effects: Option<EffectsDraft>,
    /// The Duration ids, in order. Empty means none (ADR-0086).
    pub durations: Vec<String>,
    /// The Prohibition ids, in order. Empty means none (ADR-0086).
    pub prohibitions: Vec<String>,
    /// The names of Named Card Effects, in order. Empty means none (ADR-0090).
    pub named_effects: Vec<String>,
    /// The Moment ids, in order. Empty means none (ADR-0096).
    pub moments: Vec<String>,
}

/// The `effects` block of the ruleset file (ADR-0023, ADR-0024, ADR-0075). Exactly one of the two
/// forms is given; validation rejects both and neither.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectsDraft {
    /// `active_zone: <zone>`, the one-zone form (ADR-0024), kept so the frozen rulesets load unchanged.
    pub active_zone: Option<String>,
    /// `active_zones: [<zone>, ...]`, the several-zone form (ADR-0075).
    pub active_zones: Option<Vec<String>>,
    /// `lost_when_moved: true`: a queued trigger is lost when its card moves (ADR-0097). Default
    /// false.
    pub lost_when_moved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaDraft {
    pub id: String,
    pub version: u32,
    /// The Content Hash of the ruleset file (ADR-0054). Required: whoever builds a draft supplies
    /// it, and the loader fills it from the text it is given.
    pub content_hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParametersDraft {
    pub players: u32,
    pub starting_player: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneDraft {
    pub id: String,
    pub visibility: Visibility,
    pub ordered: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardTypeDraft {
    pub id: String,
    pub fields: Vec<FieldDraft>,
    pub instance_state: Vec<InstanceStateDraft>,
    pub effects: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDraft {
    pub name: String,
    pub field_type: FieldTypeDraft,
    /// The `of` key: the Enum of an `enum_set` field, which no other type has (ADR-0101).
    pub of: Option<String>,
}

/// An unvalidated Enum: `{ id, values }`, a closed list of names (ADR-0101).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumDraft {
    pub id: String,
    pub values: Vec<String>,
}

/// The closed set of field types of ADR-0004. `Enum` is recognized but not yet supported, and
/// `EnumSet` is a field of a Card Definition only, an Enum Set (ADR-0101): validation rejects the
/// others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldTypeDraft {
    Int,
    Bool,
    Text,
    Enum,
    EnumSet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceStateDraft {
    pub name: String,
    pub state_type: FieldTypeDraft,
    pub init: InitializerDraft,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitializerDraft {
    Literal(FieldValue),
    FromField(String),
}

/// An unvalidated Player-State Schema: `{ id, type, init }` (ADR-0041).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerStateDraft {
    pub id: String,
    pub state_type: FieldTypeDraft,
    pub init: FieldValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckInputDraft {
    pub id: String,
    pub card_types: Vec<String>,
    pub size: u32,
    pub max_copies: Option<u32>,
    pub zone: String,
    /// The `shares` key: the Shared Value of the input (ADR-0101).
    pub shares: Option<SharesDraft>,
}

/// An unvalidated `shares: { field, with }`: each card of the input holds a value of the Enum Set
/// `field` that the one card of the input `with` holds (ADR-0101).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharesDraft {
    pub field: String,
    pub with: String,
}

/// An unvalidated Setup Step. The strings are the keys of the ruleset format: `player` is a Player
/// Selector such as `each`, and the zones are zone ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupStepDraft {
    Shuffle {
        player: String,
        zone: String,
    },
    /// `redraw: { player, from, to }`: each selected Player is asked whether to redraw.
    Redraw {
        player: String,
        from: String,
        to: String,
    },
    Draw {
        player: String,
        from: String,
        to: String,
        count: SetupCountDraft,
    },
    /// `set_state: { player, state, value }` with no `zone` (ADR-0041).
    SetPlayerState {
        player: String,
        state: String,
        value: FieldValue,
    },
    /// `add_state: { player, state, amount }` (ADR-0041).
    AddPlayerState {
        player: String,
        state: String,
        amount: ExpressionDraft,
    },
}

/// The unvalidated `set: { state, value }` of a `draw` effect (ADR-0099).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawnStateDraft {
    pub state: String,
    pub value: FieldValue,
}

/// An unvalidated Setup Count, the `count` of a setup `draw` (ADR-0070).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupCountDraft {
    /// An unquoted integer.
    Fixed(u32),
    /// `{ ref: <card type>.<field> }`.
    Field(RefDraft),
}

/// An unvalidated Response Window: the ids of the actions that open it and of the actions it lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowDraft {
    pub id: String,
    pub opened_by: Vec<String>,
    pub actions: Vec<String>,
    /// Whether the activated abilities of cards in an Active Zone may be used while the window is
    /// open (ADR-0038). `abilities`, default false.
    pub abilities: bool,
    /// `fizzles_after: [<action>, ...]` (ADR-0097). Empty means none.
    pub fizzles_after: Vec<String>,
}

/// An unvalidated action, in the order validation checks it: params, then cost, then effects, then
/// `on_fizzle`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionDraft {
    pub id: String,
    pub params: Vec<ParamDraft>,
    pub cost: Vec<CostDraft>,
    pub effects: Vec<EffectDraft>,
    /// The effects that run in place of `effects` when the Stack Item of the action Fizzles; an
    /// absent list and an empty one are the same (ADR-0088).
    pub on_fizzle: Vec<EffectDraft>,
}

/// An unvalidated param: its name and the cards it may take, as one or more alternatives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamDraft {
    pub name: String,
    pub cards: ParamCardsDraft,
}

/// The three ways a param is written. `Single` is the simple form `{ name, zone, card_type, owner?,
/// where? }`, one alternative; `OneOf` is `{ name, one_of: [alternative, ...] }`. Validation
/// rejects an empty `OneOf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamCardsDraft {
    Single(ParamAlternativeDraft),
    OneOf(Vec<ParamAlternativeDraft>),
    /// `from_item_below: <param>`: the card that the Stack Item directly below binds to `<param>`.
    /// Only an activated ability's param has this form (ADR-0051).
    FromItemBelow(String),
}

/// An unvalidated alternative of a param: the zone and card type of the card it takes, who owns
/// it and a condition on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamAlternativeDraft {
    pub zone: String,
    pub card_type: String,
    /// `owner`: `opponent` is the only value. An absent key is `None`, the acting Player.
    pub owner: Option<String>,
    /// The `where` key.
    pub condition: Option<ExpressionDraft>,
}

/// An unvalidated expression: a literal scalar, a ref, or one operator over expressions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpressionDraft {
    Literal(FieldValue),
    /// `{ ref: <param>.<name> }`; a ref to a card without a name is not a value.
    Ref(RefDraft),
    Eq(Box<ExpressionDraft>, Box<ExpressionDraft>),
    Gt(Box<ExpressionDraft>, Box<ExpressionDraft>),
    Gte(Box<ExpressionDraft>, Box<ExpressionDraft>),
    Lt(Box<ExpressionDraft>, Box<ExpressionDraft>),
    Lte(Box<ExpressionDraft>, Box<ExpressionDraft>),
    /// `add: [a, b]` (ADR-0043).
    Add(Box<ExpressionDraft>, Box<ExpressionDraft>),
    /// `sub: [a, b]` (ADR-0043).
    Sub(Box<ExpressionDraft>, Box<ExpressionDraft>),
    And(Vec<ExpressionDraft>),
    /// `is_card_type: [<card ref>, <card type id>]`.
    IsCardType {
        card: RefDraft,
        card_type: String,
    },
    /// `{ ref: player.<id>, player: <selector> }`: a ref with a `player:` key, which only a Player
    /// ref may have (ADR-0041). A Player ref without the key is a plain [`ExpressionDraft::Ref`].
    PlayerRef {
        reference: RefDraft,
        selector: String,
    },
    /// `count: { zone, player }` (ADR-0042); a missing `player` is `None`, which validation
    /// rejects.
    Count {
        zone: String,
        player: Option<String>,
    },
    /// `first_turn: {}` (ADR-0042).
    FirstTurn,
    /// `own_turn: {}` (ADR-0075).
    OwnTurn,
    /// `prohibited: [<card ref>, <prohibition id>]` (ADR-0086).
    Prohibited {
        card: RefDraft,
        prohibition: String,
    },
    /// `has_any: [<set ref>, [<value>, ...]]` (ADR-0101).
    HasAny {
        set: RefDraft,
        values: Vec<String>,
    },
    /// `value_count: <set ref>` (ADR-0101).
    ValueCount {
        set: RefDraft,
    },
    /// `contains_text: [<text expression>, <text>]` (ADR-0101).
    ContainsText {
        text: Box<ExpressionDraft>,
        part: String,
    },
}

/// The text of a ref, such as `card` or `card.cost`; the engine parses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefDraft(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CostDraft {
    /// `moment: <id>` (ADR-0096).
    Moment { moment: String },
    /// `tap: { zone: <zone>, count: <int Expression> }`; the count is an Expression as the `count`
    /// of a `draw` is (ADR-0076, after ADR-0072).
    Tap {
        zone: String,
        count: ExpressionDraft,
    },
    /// `tap: { card: { ref: <param> } }`.
    TapCard { card: RefDraft },
    /// `move: { card: { ref: <param> }, to: <zone>, face?: up | down }`.
    Move {
        card: RefDraft,
        to: String,
        face: Option<String>,
    },
    /// `turn: { card: { ref: <param> }, face: up | down }` (ADR-0047).
    Turn { card: RefDraft, face: String },
    /// `set_state: { player, state, value }` (ADR-0041).
    SetPlayerState {
        player: String,
        state: String,
        value: FieldValue,
    },
    /// `add_state: { player, state, amount }` (ADR-0041).
    AddPlayerState {
        player: String,
        state: String,
        amount: ExpressionDraft,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectDraft {
    EndTurn,
    /// `moment: <id>` (ADR-0096).
    Moment {
        moment: String,
    },
    /// `advance_phase: {}` (ADR-0042).
    AdvancePhase,
    /// `move: { card, to, face? }`; an absent `face` is today's move (ADR-0047).
    Move {
        card: RefDraft,
        to: String,
        face: Option<String>,
    },
    /// `turn: { card, face }` (ADR-0047).
    Turn {
        card: RefDraft,
        face: String,
    },
    /// `rebind: { param, card }`: `card` replaces the Bound Card of `param` in the Opening Item
    /// (ADR-0074).
    Rebind {
        param: String,
        card: RefDraft,
    },
    SetState {
        card: RefDraft,
        state: String,
        value: FieldValue,
    },
    /// Adds the integer `amount` to the int instance state `state` of `card`.
    AddState {
        card: RefDraft,
        state: String,
        amount: ExpressionDraft,
    },
    /// `set_state: { player, state, value }`: the Player state `state` of the Players `player`
    /// selects (ADR-0041).
    SetPlayerState {
        player: String,
        state: String,
        value: FieldValue,
    },
    /// `add_state: { player, state, amount }` (ADR-0041).
    AddPlayerState {
        player: String,
        state: String,
        amount: ExpressionDraft,
    },
    /// A `set_state` or `add_state` (`primitive` is its key) that names both a `card` and a
    /// `player`, or neither: always an `InvalidStateTarget` (ADR-0041).
    MalformedStateTarget {
        primitive: &'static str,
    },
    /// `draw: { player, from, to, count }`; `player` is `controller`, `active` or `opponent`
    /// (ADR-0071) and `count` is an int Expression (ADR-0072).
    Draw {
        player: String,
        from: String,
        to: String,
        count: ExpressionDraft,
        /// `set: { state, value }` (ADR-0099).
        set: Option<DrawnStateDraft>,
    },
    /// Runs `then` if the condition holds when the effect runs, `otherwise` (the `else` key) if
    /// not.
    If {
        condition: ExpressionDraft,
        then: Vec<EffectDraft>,
        otherwise: Vec<EffectDraft>,
    },
    /// `choose_one: { decider, options }`: `decider` is `controller` or `opponent`, and each option
    /// is a list of effects.
    ChooseOne {
        decider: String,
        options: Vec<Vec<EffectDraft>>,
    },
    /// `choose_card: { name, decider, zone, card_type, owner?, where? }` or `{ name, decider,
    /// one_of: [...] }`: `decider` is `controller` or `opponent`, and `param` is read like the
    /// param of an action.
    ChooseCard {
        decider: String,
        param: ParamDraft,
    },
    /// `lasting: { card, duration, modify | prohibit }` (ADR-0086).
    Lasting {
        card: RefDraft,
        duration: String,
        change: LastingChangeDraft,
    },
    /// `end_lasting: { duration, controller, from_earlier_turns? }` (ADR-0086).
    EndLasting {
        duration: String,
        controller: String,
        from_earlier_turns: bool,
    },
    /// `use_effect: { card, effect }` (ADR-0090).
    UseEffect {
        card: RefDraft,
        effect: String,
    },
}

/// The change of a `lasting` effect: exactly one of `modify` and `prohibit` (ADR-0086).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LastingChangeDraft {
    /// `modify: { field, amount }`.
    Modify {
        field: String,
        amount: ExpressionDraft,
    },
    /// `prohibit: <prohibition id>`.
    Prohibit(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnDraft {
    pub phases: Vec<PhaseDraft>,
}

/// An unvalidated phase. Exactly one of `automatic` and `actions` must be present; validation
/// rejects any other combination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseDraft {
    pub id: String,
    pub automatic: Option<Vec<AutomaticStepDraft>>,
    /// The ids of the actions the Active Player may take in this phase.
    pub actions: Option<Vec<String>>,
    /// Whether the Active Player may use the activated abilities of their cards in an Active Zone
    /// in this action phase while the Stack is empty (ADR-0076). `abilities`, default false.
    pub abilities: bool,
    /// `moment: <id>` of an action phase: the Moment reached when it begins (ADR-0096).
    pub moment: Option<String>,
}

/// An unvalidated step of an automatic phase. `player` is a Player Selector (`each` or `active`),
/// `position` is `top`, and the other strings are ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomaticStepDraft {
    /// `moment: <id>` (ADR-0096).
    Moment { moment: String },
    Untap {
        player: String,
        zones: Vec<String>,
        /// `unless_prohibited: <prohibition id>` (ADR-0086).
        unless_prohibited: Option<String>,
    },
    /// `end_lasting: { duration, controller, from_earlier_turns? }` (ADR-0086).
    EndLasting {
        duration: String,
        controller: String,
        from_earlier_turns: bool,
    },
    SetState {
        player: String,
        zone: String,
        state: String,
        value: FieldValue,
    },
    Draw {
        player: String,
        from: String,
        to: String,
        count: u32,
    },
    Move {
        player: String,
        from: String,
        to: String,
        count: u32,
        position: String,
    },
    /// `set_state: { player, state, value }` with no `zone`: a Player state (ADR-0041).
    SetPlayerState {
        player: String,
        state: String,
        value: FieldValue,
    },
    /// `add_state: { player, state, amount }` (ADR-0041).
    AddPlayerState {
        player: String,
        state: String,
        amount: ExpressionDraft,
    },
    If {
        condition: ConditionDraft,
        then: Vec<AutomaticStepDraft>,
        otherwise: Vec<AutomaticStepDraft>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConditionDraft {
    FirstTurn,
}

/// An unvalidated win condition. `loser` is `owner`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WinConditionDraft {
    pub id: String,
    pub when: WinConditionWhenDraft,
    pub loser: String,
}

/// An unvalidated `when`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WinConditionWhenDraft {
    /// `draw_from_empty: <zone>`.
    DrawFromEmpty { zone: String },
    /// `zone_empty: <zone>`.
    ZoneEmpty { zone: String },
    /// A condition written as an expression (`lte`, `and`, ...). Its refs start with a card type id.
    Expression(ExpressionDraft),
}
