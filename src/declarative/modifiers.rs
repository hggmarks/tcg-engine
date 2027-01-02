//! Field Modifiers as derived reads (ADR-0024, ADR-0025).
//!
//! A Continuous Card Effect adds an amount to an int field of the card that carries it, or of every
//! card its Modifier Scope matches, while its carrier is in an Active Zone and a condition holds
//! (any of the ruleset's Active Zones, ADR-0075).
//! Nothing here writes: the sum is computed from the GameState each time a field is read, so it can
//! never disagree with the state it was derived from. The amounts of the Lasting Effects on a card
//! (ADR-0086) are part of the same sum: the effects are stored, their sum is not.
//!
//! [`modifier_sum`] takes the whole GameState and the card being read, not just that card's own
//! definition: it scans the carriers in the Active Zones. Nothing that calls it knows about scopes.

use super::action::Rejection;
use super::arguments::BoundCards;
use super::creation::DeclarativeRuleset;
use super::expression;
use super::lasting::ActiveChange;
use super::state::{CardInstanceId, GameState};
use crate::card_catalog::{CardDefinition, CardEffect, ScopeOwner};
use crate::ruleset_definition::{FieldName, ParamName};

/// The sum the Lasting Effects on `card` and the active Field Modifiers add to the int field
/// `field` of its definition, computed at read time (ADR-0024, ADR-0025, ADR-0086). A modifier is active while its carrying card is in
/// any of the effects active zones (ADR-0075) and its `while` holds; `while` reads base values only. It reaches `card`
/// when it has no scope and `card` is its carrier, or when `card` matches its Modifier Scope.
pub(super) fn modifier_sum(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    card: CardInstanceId,
    field: &FieldName,
) -> Result<i64, Rejection> {
    let overflow = || Rejection::DerivedValueOverflow {
        card,
        field: field.clone(),
    };
    let lasting = lasting_sum(state, card, field).ok_or_else(overflow)?;
    let active_zones = ruleset.definition().effects_active_zones();
    if active_zones.is_empty() {
        return Ok(lasting);
    }
    // The card being read is resolved once: its owner, its definition and its zone serve its own
    // modifiers and every carrier's scope.
    let Some(target) = state.card(card) else {
        return Err(Rejection::CardDataMismatch { card });
    };
    let target_owner = target.owner();
    let target_definition = ruleset
        .catalog()
        .card(target.definition())
        .ok_or(Rejection::CardDataMismatch { card })?;
    let target_zone = state.zone_of(card);
    let mut sum = lasting;
    if target_zone.is_some_and(|zone| ruleset.definition().is_effects_active_zone(zone)) {
        sum = sum
            .checked_add(own_modifier_sum(
                ruleset,
                state,
                card,
                target_definition,
                field,
            )?)
            .ok_or_else(overflow)?;
    }
    // The carriers of set-scoped modifiers are in an Active Zone, whichever zone `card` is in: the
    // scan takes the Players in Player Order, then the Active Zones in declared order, then the
    // stored order of each zone (ADR-0075).
    for &player in state.player_order().players() {
        for active_zone in active_zones {
            let Some(carriers) = state.zone(player, active_zone) else {
                continue;
            };
            for &carrier in carriers {
                let Some(carrier_definition) = state
                    .card(carrier)
                    .and_then(|instance| ruleset.catalog().card(instance.definition()))
                else {
                    return Err(Rejection::CardDataMismatch { card: carrier });
                };
                for effect in carrier_definition.effects() {
                    let CardEffect::Continuous(continuous) = effect else {
                        continue;
                    };
                    let Some(scope) = continuous.scope() else {
                        continue;
                    };
                    if continuous.modify().field() != field
                        || target_zone != Some(scope.zone())
                        || target_definition.card_type() != scope.card_type()
                        || (carrier == card && !scope.include_self())
                    {
                        continue;
                    }
                    let reaches = match scope.owner() {
                        ScopeOwner::Controller => target_owner == player,
                        ScopeOwner::Opponent => target_owner != player,
                    };
                    if !reaches {
                        continue;
                    }
                    let bound = BoundCards::of(ParamName::new("self"), carrier);
                    // The `where` reads `target`, the card reached; `self` is bound under it for
                    // the Players the ref names (ADR-0101).
                    if let Some(condition) = scope.condition() {
                        let bound = bound.clone().with(ParamName::new("target"), card);
                        if !expression::holds_base(ruleset, state, &bound, condition)? {
                            continue;
                        }
                    }
                    if !expression::holds_base(ruleset, state, &bound, continuous.condition())? {
                        continue;
                    }
                    sum = sum
                        .checked_add(continuous.modify().amount())
                        .ok_or_else(overflow)?;
                }
            }
        }
    }
    Ok(sum)
}

/// The part of the sum that comes from the Lasting Effects on `card`, in the order they began;
/// `None` on an overflow.
fn lasting_sum(state: &GameState, card: CardInstanceId, field: &FieldName) -> Option<i64> {
    state
        .lasting_effects()
        .iter()
        .filter(|effect| effect.card == card)
        .try_fold(0_i64, |sum, effect| match &effect.change {
            ActiveChange::Modify {
                field: modified,
                amount,
            } if modified == field => sum.checked_add(*amount),
            ActiveChange::Modify { .. } | ActiveChange::Prohibit { .. } => Some(sum),
        })
}

/// The part of the sum that comes from the Card Effects of `card` itself that have no scope; `card`
/// is in an active zone and `definition` is its Card Definition.
fn own_modifier_sum(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    card: CardInstanceId,
    definition: &CardDefinition,
    field: &FieldName,
) -> Result<i64, Rejection> {
    let bound = BoundCards::of(ParamName::new("self"), card);
    let mut sum: i64 = 0;
    for effect in definition.effects() {
        let CardEffect::Continuous(continuous) = effect else {
            continue;
        };
        if continuous.scope().is_some() || continuous.modify().field() != field {
            continue;
        }
        if !expression::holds_base(ruleset, state, &bound, continuous.condition())? {
            continue;
        }
        sum = sum
            .checked_add(continuous.modify().amount())
            .ok_or_else(|| Rejection::DerivedValueOverflow {
                card,
                field: field.clone(),
            })?;
    }
    Ok(sum)
}
