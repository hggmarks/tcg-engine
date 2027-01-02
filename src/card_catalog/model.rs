//! The validated, typed Card Catalog. Values of these types are built only by
//! [`CardCatalog::validate`], so their invariants hold.

use super::draft::CardCatalogDraft;
use super::error::CatalogError;
use crate::content_hash::ContentHash;
use crate::id::id_type;
use crate::ruleset_definition::{
    ActionId, CardTypeId, Cost, Effect, EnumValue, Expression, FieldName, FieldValue, MomentId,
    NamedEffectId, ParamName, RulesetDefinition, RulesetId, RulesetVersion, ZoneId,
};

id_type!(
    /// The identity of a Card Definition, unique within its catalog.
    CardId
);

/// A validated Card Catalog: the Card Definitions of one ruleset version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardCatalog {
    pub(super) meta: CatalogMeta,
    pub(super) cards: Vec<CardDefinition>,
}

impl CardCatalog {
    /// Validates a draft against the ruleset it targets, reporting the first error.
    pub fn validate(
        ruleset: &RulesetDefinition,
        draft: CardCatalogDraft,
    ) -> Result<CardCatalog, CatalogError> {
        super::validate::validate(ruleset, draft)
    }

    pub fn meta(&self) -> &CatalogMeta {
        &self.meta
    }

    /// The Card Definitions in file order.
    pub fn cards(&self) -> &[CardDefinition] {
        &self.cards
    }

    pub fn card(&self, id: &CardId) -> Option<&CardDefinition> {
        self.cards.iter().find(|card| card.id() == id)
    }
}

/// The ruleset a catalog was validated against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogMeta {
    pub(super) ruleset: RulesetId,
    pub(super) ruleset_version: RulesetVersion,
    pub(super) content_hash: ContentHash,
}

impl CatalogMeta {
    /// The identity of a catalog, from its parts, for a frontend that reads one (ADR-0055). Nothing
    /// is checked: Replay compares it with the catalog's own.
    pub fn new(
        ruleset: RulesetId,
        ruleset_version: RulesetVersion,
        content_hash: ContentHash,
    ) -> CatalogMeta {
        CatalogMeta {
            ruleset,
            ruleset_version,
            content_hash,
        }
    }

    pub fn ruleset(&self) -> &RulesetId {
        &self.ruleset
    }

    pub fn ruleset_version(&self) -> RulesetVersion {
        self.ruleset_version
    }

    /// The Content Hash of the catalog file this catalog was loaded from (ADR-0054).
    pub fn content_hash(&self) -> ContentHash {
        self.content_hash
    }
}

/// The immutable definition of a card: its id, its Card Type, one value per field of that type and
/// one Enum Set per Enum Set field (ADR-0101).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardDefinition {
    pub(super) id: CardId,
    pub(super) card_type: CardTypeId,
    pub(super) fields: Vec<(FieldName, FieldValue)>,
    pub(super) enum_sets: Vec<(FieldName, Vec<EnumValue>)>,
    pub(super) effects: Vec<CardEffect>,
}

impl CardDefinition {
    pub fn id(&self) -> &CardId {
        &self.id
    }

    pub fn card_type(&self) -> &CardTypeId {
        &self.card_type
    }

    /// The field values in the order of the Card Type's schema, whatever the order of the file.
    /// An Enum Set is not among them.
    pub fn fields(&self) -> &[(FieldName, FieldValue)] {
        &self.fields
    }

    pub fn field(&self, name: &FieldName) -> Option<&FieldValue> {
        self.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value)
    }

    /// The Enum Sets in the order of the Card Type's schema.
    pub fn enum_sets(&self) -> &[(FieldName, Vec<EnumValue>)] {
        &self.enum_sets
    }

    /// The values of an Enum Set field, in the order the Enum declares them (ADR-0101): not empty
    /// and with no value twice.
    pub fn enum_set(&self, name: &FieldName) -> Option<&[EnumValue]> {
        self.enum_sets
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, values)| values.as_slice())
    }

    /// The Card Effects the card carries, in file order: triggered ones are resolved from Events
    /// (ADR-0023), continuous ones read as Field Modifiers (ADR-0022, ADR-0024) and named ones run
    /// by a `use_effect` (ADR-0090).
    pub fn effects(&self) -> &[CardEffect] {
        &self.effects
    }
}

/// An ability carried by a Card Definition, in one of four shapes (ADR-0022, ADR-0038, ADR-0090).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardEffect {
    Triggered(TriggeredCardEffect),
    Continuous(ContinuousCardEffect),
    Activated(ActivatedCardEffect),
    Named(NamedCardEffect),
}

/// `named: { name, do }` (ADR-0090): effects that run only when a `use_effect` of an action names
/// them. Nothing wakes it and no Player activates it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedCardEffect {
    pub(super) name: NamedEffectId,
    pub(super) body: Vec<Effect>,
}

impl NamedCardEffect {
    /// One of the ruleset's `named_effects`; a card has at most one effect of a name.
    pub fn name(&self) -> &NamedEffectId {
        &self.name
    }

    /// The Action Effects to run; never empty.
    pub fn body(&self) -> &[Effect] {
        &self.body
    }
}

/// `activated: { if?, params?, cost, do }`: an ability the card's controller uses as a response
/// (ADR-0038, ADR-0051). Its `if`, its cost and its effects read the carrying card as `self`; its
/// effects also read the params. Its Ability Index is its position among all the effects of the
/// card, whatever their shapes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivatedCardEffect {
    pub(super) condition: Option<Expression>,
    pub(super) params: Vec<AbilityParam>,
    pub(super) costs: Vec<Cost>,
    pub(super) body: Vec<Effect>,
}

/// An ability param `{ name, from_item_below }`: bound at activation to the card that the Stack
/// Item directly below (the top item before the push) binds to `from_item_below` (ADR-0051).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbilityParam {
    pub(super) name: ParamName,
    pub(super) from_item_below: ParamName,
}

impl AbilityParam {
    /// The name the ability's `do` reads the bound card by.
    pub fn name(&self) -> &ParamName {
        &self.name
    }

    /// The param of the item below whose card this param takes.
    pub fn from_item_below(&self) -> &ParamName {
        &self.from_item_below
    }
}

impl ActivatedCardEffect {
    /// `if`, read with only `self` in scope before the costs; `None` always holds (ADR-0051).
    pub fn condition(&self) -> Option<&Expression> {
        self.condition.as_ref()
    }

    /// The ability params in declared order; the item binds them after `self` (ADR-0051).
    pub fn params(&self) -> &[AbilityParam] {
        &self.params
    }

    /// The cost steps, paid in order when the ability is used; possibly none.
    pub fn costs(&self) -> &[Cost] {
        &self.costs
    }

    /// The Action Effects to run when the ability resolves; never empty, and holding no Choice.
    pub fn body(&self) -> &[Effect] {
        &self.body
    }
}

/// `on`, an optional `if` and `do`: when an Event matches, and the condition holds, the effects
/// run. The condition and the effects read the carrying card as `self`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggeredCardEffect {
    pub(super) matcher: TriggerMatcher,
    pub(super) condition: Option<Expression>,
    pub(super) body: Vec<Effect>,
}

impl TriggeredCardEffect {
    pub fn matcher(&self) -> &TriggerMatcher {
        &self.matcher
    }

    pub fn condition(&self) -> Option<&Expression> {
        self.condition.as_ref()
    }

    /// The Action Effects to run; never empty.
    pub fn body(&self) -> &[Effect] {
        &self.body
    }
}

/// What a Triggered Card Effect matches among Events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerMatcher {
    /// The card enters the zone.
    Enter(ZoneId),
    /// The controller's Turn began.
    TurnStart,
    /// The card itself was turned face-up (`CardTurned` to `up`): a flip summon, a flip by an
    /// attack. Not a card that moved into a zone face-up, nor one turned face-down.
    TurnedFaceUp,
    /// `moved: { from, to }`: the card itself moved from `from` to `to` (`CardMoved`), wherever it is
    /// when the Event is scanned (ADR-0075).
    Moved { from: ZoneId, to: ZoneId },
    /// `pushed: { action, param }`: `ItemPushed` with source `StackSource::Action(action)` binding
    /// the card itself to `param`, while the card is in an Active Zone (ADR-0075).
    Pushed { action: ActionId, param: ParamName },
    /// `pushed: { action, by }`: `ItemPushed` with source `StackSource::Action(action)` whose
    /// controller is `by`, while the card is in an Active Zone (ADR-0097).
    PushedBy {
        action: ActionId,
        by: RelativePlayer,
    },
    /// `moment: { id, player? }`: `MomentReached` of `moment`, for `player` when it is given,
    /// while the card is in an Active Zone (ADR-0096).
    Moment {
        moment: MomentId,
        player: Option<RelativePlayer>,
    },
    /// `rebound: { param }`: `OpeningItemRebound` of `param` to the card itself, while the card is
    /// in an Active Zone (ADR-0097).
    Rebound { param: ParamName },
}

/// A Player relative to the owner of the card that carries a matcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelativePlayer {
    /// The owner of the card.
    Controller,
    /// Any other Player.
    Opponent,
}

/// `while` and `modify`: while the condition holds, the Field Modifier applies to the carrying
/// card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuousCardEffect {
    pub(super) condition: Expression,
    pub(super) scope: Option<ModifierScope>,
    pub(super) modify: FieldModifier,
}

impl ContinuousCardEffect {
    pub fn condition(&self) -> &Expression {
        &self.condition
    }

    /// The cards the Field Modifier reaches; `None` for a modifier of the carrying card alone.
    pub fn scope(&self) -> Option<&ModifierScope> {
        self.scope.as_ref()
    }

    pub fn modify(&self) -> &FieldModifier {
        &self.modify
    }
}

/// `scope: { zone, card_type, owner?, include_self? }`: the cards a Field Modifier reaches besides
/// (or instead of) its carrier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModifierScope {
    pub(super) zone: ZoneId,
    pub(super) card_type: CardTypeId,
    pub(super) owner: ScopeOwner,
    pub(super) include_self: bool,
    pub(super) condition: Option<Expression>,
}

impl ModifierScope {
    /// The zone of its owner that a target is in.
    pub fn zone(&self) -> &ZoneId {
        &self.zone
    }

    /// The Card Type of a target's Card Definition.
    pub fn card_type(&self) -> &CardTypeId {
        &self.card_type
    }

    pub fn owner(&self) -> ScopeOwner {
        self.owner
    }

    /// Whether the carrying card is itself a target, when it matches.
    pub fn include_self(&self) -> bool {
        self.include_self
    }

    /// The `where` (ADR-0101): a bool expression that must hold of a card, read as `target` with
    /// its base values, for the modifier to reach it.
    pub fn condition(&self) -> Option<&Expression> {
        self.condition.as_ref()
    }
}

/// Whose cards a Modifier Scope reaches, relative to the carrying card's owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeOwner {
    /// The carrying card's owner (`owner` absent).
    Controller,
    /// Any Player other than the carrying card's owner (`owner: opponent`).
    Opponent,
}

/// An additive integer on an int field of the Card Definition of each card a Continuous Card
/// Effect reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldModifier {
    pub(super) field: FieldName,
    pub(super) amount: i64,
}

impl FieldModifier {
    pub fn field(&self) -> &FieldName {
        &self.field
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }
}
