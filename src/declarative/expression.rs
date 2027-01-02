//! Evaluating the expressions of a Ruleset Definition against a GameState (ADR-0016).
//!
//! Validation guarantees every operand has the type its operator needs and every ref was resolved
//! to a field or an instance state, so evaluation only reads. A value of another type than the
//! one needed is an internal inconsistency, never expected.
//!
//! [`read`] is the one place a ref is resolved, and it is a derived read (ADR-0024): the value of
//! an int field is its base value plus the Field Modifiers that are active at that moment and the
//! Lasting Effects on the card (ADR-0086), computed here and stored nowhere. The `while` of a Field Modifier is evaluated in [`ReadMode::Base`], which
//! never looks for modifiers, so deriving a value never needs a derived value.

use super::action::Rejection;
use super::arguments::BoundCards;
use super::creation::DeclarativeRuleset;
use super::modifiers;
use super::state::{ApplyError, CardInstanceId, GameState};
use crate::player::PlayerId;
use crate::ruleset_definition::{
    Amount, CardValue, DrawCount, EnumSetRef, EnumValue, Expression, FieldValue, ParamName,
    PlayerRef, PlayerRefSelector, PlayerTarget, TapCount,
};
use crate::turn::TurnNumber;

/// Which value a ref reads.
#[derive(Debug, Clone, Copy)]
enum ReadMode {
    /// The base value plus the active Field Modifiers and the Lasting Effects (ADR-0086).
    Derived,
    /// The base value alone: the `while` of a Field Modifier reads this way.
    Base,
}

/// Whether a bool expression holds, reading derived values. `bound` gives the card behind each
/// param it reads.
pub(super) fn holds(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    bound: &BoundCards,
    expression: &Expression,
) -> Result<bool, Rejection> {
    holds_in(ruleset, state, bound, expression, ReadMode::Derived)
}

/// Whether a bool expression holds, reading base values only (ADR-0024).
pub(super) fn holds_base(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    bound: &BoundCards,
    expression: &Expression,
) -> Result<bool, Rejection> {
    holds_in(ruleset, state, bound, expression, ReadMode::Base)
}

fn holds_in(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    bound: &BoundCards,
    expression: &Expression,
    mode: ReadMode,
) -> Result<bool, Rejection> {
    match evaluate(ruleset, state, bound, expression, mode)? {
        FieldValue::Bool(holds) => Ok(holds),
        FieldValue::Int(_) | FieldValue::Text(_) => Err(Rejection::ExpressionTypeMismatch),
    }
}

fn evaluate(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    bound: &BoundCards,
    expression: &Expression,
    mode: ReadMode,
) -> Result<FieldValue, Rejection> {
    match expression {
        Expression::Literal(value) => Ok(value.clone()),
        Expression::Value(reference) => {
            let card = bound.card(reference.param())?;
            read_in(ruleset, state, card, reference.value(), mode)
        }
        Expression::PlayerValue(reference) => read_player_state(state, bound, reference),
        Expression::ZoneCount(count) => {
            let selected = match count.player() {
                PlayerRefSelector::Active => Selected::Active,
                PlayerRefSelector::Controller => Selected::Controller,
                PlayerRefSelector::Opponent => Selected::Opponent,
                PlayerRefSelector::Judged => Selected::Judged,
            };
            let player = selected_player(state, bound, selected)?;
            let cards = state
                .zone(player, count.zone())
                .ok_or(Rejection::EventRejected(ApplyError::UnknownZone {
                    player,
                    zone: count.zone().clone(),
                }))?;
            i64::try_from(cards.len())
                .map(FieldValue::Int)
                .map_err(|_| Rejection::CountOverflow {
                    player,
                    zone: count.zone().clone(),
                })
        }
        Expression::FirstTurn => Ok(FieldValue::Bool(
            state.turn_number() == Some(TurnNumber::FIRST),
        )),
        // No Turn in progress means no Active Player: false (ADR-0075).
        Expression::OwnTurn => {
            let owner = selected_player(state, bound, Selected::Controller)?;
            Ok(FieldValue::Bool(
                state.turn_number().is_some() && state.active_player() == owner,
            ))
        }
        Expression::Prohibited { card, prohibition } => Ok(FieldValue::Bool(
            state.is_prohibited(bound.card(card.param())?, prohibition),
        )),
        Expression::Eq(left, right) => {
            let left = evaluate(ruleset, state, bound, left, mode)?;
            let right = evaluate(ruleset, state, bound, right, mode)?;
            if left.field_type() != right.field_type() {
                return Err(Rejection::ExpressionTypeMismatch);
            }
            Ok(FieldValue::Bool(left == right))
        }
        Expression::Gt(left, right) => {
            let (left, right) = ints(ruleset, state, bound, left, right, mode)?;
            Ok(FieldValue::Bool(left > right))
        }
        Expression::Gte(left, right) => {
            let (left, right) = ints(ruleset, state, bound, left, right, mode)?;
            Ok(FieldValue::Bool(left >= right))
        }
        Expression::Lt(left, right) => {
            let (left, right) = ints(ruleset, state, bound, left, right, mode)?;
            Ok(FieldValue::Bool(left < right))
        }
        Expression::Lte(left, right) => {
            let (left, right) = ints(ruleset, state, bound, left, right, mode)?;
            Ok(FieldValue::Bool(left <= right))
        }
        Expression::Add(left, right) => {
            let (left, right) = ints(ruleset, state, bound, left, right, mode)?;
            left.checked_add(right)
                .map(FieldValue::Int)
                .ok_or(Rejection::ArithmeticOverflow)
        }
        Expression::Sub(left, right) => {
            let (left, right) = ints(ruleset, state, bound, left, right, mode)?;
            left.checked_sub(right)
                .map(FieldValue::Int)
                .ok_or(Rejection::ArithmeticOverflow)
        }
        Expression::And(operands) => {
            for operand in operands {
                if !holds_in(ruleset, state, bound, operand, mode)? {
                    return Ok(FieldValue::Bool(false));
                }
            }
            Ok(FieldValue::Bool(true))
        }
        Expression::IsCardType { card, card_type } => {
            let card = bound.card(card.param())?;
            let definition = state
                .card(card)
                .and_then(|instance| ruleset.catalog().card(instance.definition()))
                .ok_or(Rejection::CardDataMismatch { card })?;
            Ok(FieldValue::Bool(definition.card_type() == card_type))
        }
        // An Enum Set is catalog data that no modifier changes, so both modes read it alike
        // (ADR-0101).
        Expression::HasAny { set, values } => {
            let held = enum_set(ruleset, state, bound, set)?;
            Ok(FieldValue::Bool(
                values.iter().any(|value| held.contains(value)),
            ))
        }
        Expression::ValueCount(set) => {
            let held = enum_set(ruleset, state, bound, set)?;
            // A set holds no more values than its Enum declares, a list in memory.
            i64::try_from(held.len())
                .map(FieldValue::Int)
                .map_err(|_| Rejection::ArithmeticOverflow)
        }
        Expression::ContainsText { text, part } => {
            match evaluate(ruleset, state, bound, text, mode)? {
                FieldValue::Text(text) => Ok(FieldValue::Bool(text.contains(part.as_str()))),
                FieldValue::Int(_) | FieldValue::Bool(_) => Err(Rejection::ExpressionTypeMismatch),
            }
        }
    }
}

/// The values the card behind the param of `set` holds in that Enum Set (ADR-0101).
fn enum_set<'a>(
    ruleset: &'a DeclarativeRuleset,
    state: &GameState,
    bound: &BoundCards,
    set: &EnumSetRef,
) -> Result<&'a [EnumValue], Rejection> {
    let card = bound.card(set.param())?;
    state
        .card(card)
        .and_then(|instance| ruleset.catalog().card(instance.definition()))
        .and_then(|definition| definition.enum_set(set.field()))
        .ok_or(Rejection::CardDataMismatch { card })
}

/// The Player a selector names, for an expression that reads against `bound` (ADR-0041): `active`
/// is the Active Player; `controller` is the owner of `self`; `opponent` is the opponent of the
/// acting Player in an action and of the owner of `self` in a Card Effect.
fn selected_player(
    state: &GameState,
    bound: &BoundCards,
    selector: Selected,
) -> Result<PlayerId, Rejection> {
    let controller = || -> Result<PlayerId, Rejection> {
        let card = bound.card(&ParamName::new("self"))?;
        state
            .card(card)
            .map(|instance| instance.owner())
            .ok_or(Rejection::CardDataMismatch { card })
    };
    match selector {
        // Only a Player-state win condition judges a Player; a Judged ref anywhere else has none:
        // an internal inconsistency.
        Selected::Judged => bound.judged().ok_or(Rejection::ExpressionTypeMismatch),
        Selected::Active => Ok(state.active_player()),
        Selected::Controller => controller(),
        Selected::Opponent => {
            let of = match bound.acting() {
                Some(acting) => acting,
                None => controller()?,
            };
            state
                .opponent_of(of)
                .ok_or(Rejection::EventRejected(ApplyError::UnknownPlayer {
                    player: of,
                }))
        }
    }
}

/// A selector of a Player that is one Player.
#[derive(Debug, Clone, Copy)]
enum Selected {
    Judged,
    Active,
    Controller,
    Opponent,
}

/// The value of the Player state a Player ref reads.
fn read_player_state(
    state: &GameState,
    bound: &BoundCards,
    reference: &PlayerRef,
) -> Result<FieldValue, Rejection> {
    let selected = match reference.selector() {
        PlayerRefSelector::Active => Selected::Active,
        PlayerRefSelector::Controller => Selected::Controller,
        PlayerRefSelector::Opponent => Selected::Opponent,
        PlayerRefSelector::Judged => Selected::Judged,
    };
    let player = selected_player(state, bound, selected)?;
    state
        .player_state_value(player, reference.state())
        .cloned()
        .ok_or_else(|| {
            Rejection::EventRejected(ApplyError::UnknownPlayerState {
                player,
                state: reference.state().clone(),
            })
        })
}

/// The int an `amount` evaluates to against the GameState as it stands (ADR-0043). It is an
/// Expression like any other: a card's field is read with its active Field Modifiers, an instance
/// state and a Player's state as they stand, and `add` and `sub` are checked.
pub(super) fn amount(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    bound: &BoundCards,
    amount: &Amount,
) -> Result<i64, Rejection> {
    match evaluate(
        ruleset,
        state,
        bound,
        amount.expression(),
        ReadMode::Derived,
    )? {
        FieldValue::Int(value) => Ok(value),
        FieldValue::Bool(_) | FieldValue::Text(_) => Err(Rejection::ExpressionTypeMismatch),
    }
}

/// The int a `draw` effect's `count` evaluates to against the GameState as it stands (ADR-0072): an
/// Expression read as an `amount` is.
pub(super) fn draw_count(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    bound: &BoundCards,
    count: &DrawCount,
) -> Result<i64, Rejection> {
    match evaluate(ruleset, state, bound, count.expression(), ReadMode::Derived)? {
        FieldValue::Int(value) => Ok(value),
        FieldValue::Bool(_) | FieldValue::Text(_) => Err(Rejection::ExpressionTypeMismatch),
    }
}

/// The int a `tap` cost's `count` evaluates to against the GameState as it stands (ADR-0076): an
/// Expression read as a draw's `count` is.
pub(super) fn tap_count(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    bound: &BoundCards,
    count: &TapCount,
) -> Result<i64, Rejection> {
    match evaluate(ruleset, state, bound, count.expression(), ReadMode::Derived)? {
        FieldValue::Int(value) => Ok(value),
        FieldValue::Bool(_) | FieldValue::Text(_) => Err(Rejection::ExpressionTypeMismatch),
    }
}

/// The Players a Player-state write targets, in seat order for `each` (ADR-0041).
pub(super) fn target_players(
    state: &GameState,
    bound: &BoundCards,
    target: PlayerTarget,
) -> Result<Vec<PlayerId>, Rejection> {
    match target {
        PlayerTarget::Each => Ok(state.player_order().players().to_vec()),
        PlayerTarget::Active => selected_player(state, bound, Selected::Active).map(|p| vec![p]),
        PlayerTarget::Controller => {
            selected_player(state, bound, Selected::Controller).map(|p| vec![p])
        }
        PlayerTarget::Opponent => {
            selected_player(state, bound, Selected::Opponent).map(|p| vec![p])
        }
    }
}

/// Two operands that must be ints.
fn ints(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    bound: &BoundCards,
    left: &Expression,
    right: &Expression,
    mode: ReadMode,
) -> Result<(i64, i64), Rejection> {
    let left = evaluate(ruleset, state, bound, left, mode)?;
    let right = evaluate(ruleset, state, bound, right, mode)?;
    match (left, right) {
        (FieldValue::Int(left), FieldValue::Int(right)) => Ok((left, right)),
        _ => Err(Rejection::ExpressionTypeMismatch),
    }
}

/// The value a ref reads on `card`: a field of its definition with the active Field Modifiers added
/// (ADR-0024), or its instance state.
pub(super) fn read(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    card: CardInstanceId,
    value: &CardValue,
) -> Result<FieldValue, Rejection> {
    read_in(ruleset, state, card, value, ReadMode::Derived)
}

fn read_in(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    card: CardInstanceId,
    value: &CardValue,
    mode: ReadMode,
) -> Result<FieldValue, Rejection> {
    let mismatch = || Rejection::CardDataMismatch { card };
    let instance = state.card(card).ok_or_else(mismatch)?;
    match value {
        CardValue::Field(name) => {
            let base = ruleset
                .catalog()
                .card(instance.definition())
                .and_then(|definition| definition.field(name))
                .cloned()
                .ok_or_else(mismatch)?;
            match (base, mode) {
                (FieldValue::Int(base), ReadMode::Derived) => {
                    let added = modifiers::modifier_sum(ruleset, state, card, name)?;
                    base.checked_add(added).map(FieldValue::Int).ok_or_else(|| {
                        Rejection::DerivedValueOverflow {
                            card,
                            field: name.clone(),
                        }
                    })
                }
                (base, _) => Ok(base),
            }
        }
        CardValue::State(name) => instance.state_value(name).cloned().ok_or_else(mismatch),
        CardValue::Face => Ok(FieldValue::Text(instance.face().as_str().to_string())),
    }
}
