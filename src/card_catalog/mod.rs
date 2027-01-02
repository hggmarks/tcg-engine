//! The typed Card Catalog: the Card Definitions of a game, validated against a Ruleset Definition.
//!
//! A frontend fills a plain-data [`CardCatalogDraft`] and calls [`CardCatalog::validate`]. This is
//! stage 2 of ADR-0004's two-stage loading: the catalog is checked against an already loaded
//! [`RulesetDefinition`](crate::ruleset_definition::RulesetDefinition).
//!
//! Validation reports the first error only, in a fixed order: the meta (ruleset id, then ruleset
//! version), then each card in file order. Within a card: its id grammar, its id against earlier
//! cards, its card type, then its fields in file order, then the missing fields in schema order
//! (values and Enum Sets together, as the Card Type declares them), then its effects. A field is
//! checked for a repeat, then an unknown name, then its shape (a value where an Enum Set is
//! declared, or a list where a value is), then the type of a value; or, for an Enum Set, that it is
//! not empty and then each value in turn, against the Enum and then against the values before it
//! (ADR-0101). The effects are checked (ADR-0022): the list against
//! the card type's `effects` flag, then each element in order, which is checked fully and kept:
//! triggered Card Effects are executed (ADR-0023) and continuous ones read (ADR-0024).

mod draft;
mod error;
mod model;
mod validate;

pub use draft::{
    ActivatedDraft, CardCatalogDraft, CardDraft, CardEffectDraft, CardFieldDraft, CatalogMetaDraft,
    ModifyDraft, NamedDraft, ScopeDraft, TriggerMatcherDraft,
};
pub use error::{CatalogError, CatalogErrorKind};
pub use model::{
    AbilityParam, ActivatedCardEffect, CardCatalog, CardDefinition, CardEffect, CardId,
    CatalogMeta, ContinuousCardEffect, FieldModifier, ModifierScope, NamedCardEffect,
    RelativePlayer, ScopeOwner, TriggerMatcher, TriggeredCardEffect,
};
