//! Plain data that a frontend fills before validation. No field has an invariant.

use crate::content_hash::ContentHash;
use crate::ruleset_definition::{CostDraft, EffectDraft, ExpressionDraft, FieldValue, ParamDraft};

/// An unvalidated Card Catalog. Field names mirror the keys of the catalog format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardCatalogDraft {
    pub meta: CatalogMetaDraft,
    pub cards: Vec<CardDraft>,
}

/// The ruleset a catalog targets, by id and version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogMetaDraft {
    pub ruleset: String,
    pub ruleset_version: u32,
    /// The Content Hash of the catalog file (ADR-0054). Required: whoever builds a draft supplies
    /// it, and the loader fills it from the text it is given.
    pub content_hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardDraft {
    pub id: String,
    pub card_type: String,
    /// The field values in the order the frontend gave them; a name may repeat.
    pub fields: Vec<(String, CardFieldDraft)>,
    pub effects: Vec<CardEffectDraft>,
}

/// What a card gives for one field: one value, or the values of an Enum Set (ADR-0101).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardFieldDraft {
    Value(FieldValue),
    Set(Vec<String>),
}

impl From<FieldValue> for CardFieldDraft {
    fn from(value: FieldValue) -> CardFieldDraft {
        CardFieldDraft::Value(value)
    }
}

/// An unvalidated Card Effect: one element of a card's `effects` list. The keys of both shapes are
/// optional here; validation decides which shape the element is and rejects a mix (ADR-0022,
/// ADR-0090).
///
/// A triggered Card Effect uses `on`, `condition` (`if`) and `body` (`do`); a continuous one uses
/// `while_condition` (`while`) and `modify`; an activated one uses `activated` (ADR-0038); a named
/// one uses `named` (ADR-0090).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CardEffectDraft {
    pub on: Option<TriggerMatcherDraft>,
    pub condition: Option<ExpressionDraft>,
    pub body: Option<Vec<EffectDraft>>,
    pub while_condition: Option<ExpressionDraft>,
    pub modify: Option<ModifyDraft>,
    pub scope: Option<ScopeDraft>,
    pub activated: Option<ActivatedDraft>,
    pub named: Option<NamedDraft>,
}

/// An unvalidated `named: { name, do }` (ADR-0090). `body` is `None` when the `do` key is missing,
/// as for an activated effect.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NamedDraft {
    pub name: String,
    pub body: Option<Vec<EffectDraft>>,
}

/// An unvalidated `activated: { if?, params?, cost, do }`. `cost` and `params` default to none;
/// `body` is `None` when the `do` key is missing, so that every frontend gets the same engine
/// error. Each param is a `ParamDraft` that validation requires to be `from_item_below` (ADR-0051).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ActivatedDraft {
    pub condition: Option<ExpressionDraft>,
    pub params: Vec<ParamDraft>,
    pub cost: Vec<CostDraft>,
    pub body: Option<Vec<EffectDraft>>,
}

/// An unvalidated `on`: a single-key map. `Other` keeps the key of a matcher the engine does not
/// know, so that every frontend gets the same engine error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerMatcherDraft {
    /// `enter: <zone>`.
    Enter(String),
    /// `turn_start`: the controller's Turn began.
    TurnStart,
    /// `turned_face_up`: the card itself was turned face-up.
    TurnedFaceUp,
    /// `moved: { from, to }`: the card itself moved from `from` to `to` (ADR-0075).
    Moved {
        from: String,
        to: String,
    },
    /// `pushed: { action, param }`: an Action was pushed binding the card itself to `param`
    /// (ADR-0075); or `pushed: { action, by }`: an Action was pushed by `controller` or
    /// `opponent` (ADR-0097). Validation wants exactly one of `param` and `by`.
    Pushed {
        action: String,
        param: Option<String>,
        by: Option<String>,
    },
    /// `moment: { id, player? }`: a Moment was reached (ADR-0096).
    Moment {
        id: String,
        player: Option<String>,
    },
    /// `rebound: { param }`: the Opening Item's `param` was replaced by the card itself
    /// (ADR-0097).
    Rebound {
        param: String,
    },
    Other(String),
}

/// An unvalidated `modify: { field, amount }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModifyDraft {
    pub field: String,
    pub amount: i64,
}

/// An unvalidated `scope: { zone, card_type, owner?, include_self?, where? }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeDraft {
    pub zone: String,
    pub card_type: String,
    pub owner: Option<String>,
    pub include_self: Option<bool>,
    /// The `where` key (ADR-0101).
    pub condition: Option<ExpressionDraft>,
}
