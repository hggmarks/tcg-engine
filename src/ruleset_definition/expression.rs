//! Refs and expressions of a Ruleset Definition (ADR-0015, ADR-0016).
//!
//! A ref names a param, and a param may take several card types, so a ref is checked against every
//! card type its param may take: its **possible card types**. Checking is depth-first, left to
//! right: all the operands of an expression are checked (each with its own errors) before the type
//! rule of their operator.

use super::draft::{ExpressionDraft, RefDraft};
use super::error::{DefinitionError, DefinitionErrorKind, RefType, ReferenceTarget};
use super::model::{
    Amount, CardRef, CardType, CardTypeId, CardValue, DeckInput, DrawCount, DurationId,
    EnumDefinition, EnumSetRef, EnumSetSchema, EnumValue, Expression, FieldName, FieldType,
    FieldValue, MomentId, NamedEffectId, ParamAlternative, ParamName, PlayerRef, PlayerRefSelector,
    PlayerStateSchema, PlayerTarget, ProhibitionId, TapCount, ValueRef, Zone, ZoneCount, ZoneId,
};
use crate::definition_path::DefinitionPath;
use crate::id::is_valid_id;

pub(super) fn fail<T>(
    path: DefinitionPath,
    kind: DefinitionErrorKind,
) -> Result<T, DefinitionError> {
    Err(DefinitionError { path, kind })
}

/// A name a ref may start with, and the card types the card behind it may have.
#[derive(Debug, Clone)]
pub(super) struct ScopedParam {
    pub(super) name: ParamName,
    /// The possible card types, in declaration order, without repeats. Never empty when the scope
    /// is built; `Refs::narrowed` may leave it empty, and the caller rejects that as
    /// `ImpossibleCardType` before the scope is used.
    pub(super) types: Vec<CardTypeId>,
}

impl ScopedParam {
    /// A param that takes the card types of its alternatives, in order, each once.
    pub(super) fn of_alternatives(name: ParamName, alternatives: &[ParamAlternative]) -> Self {
        let mut types: Vec<CardTypeId> = Vec::with_capacity(alternatives.len());
        for alternative in alternatives {
            if !types.contains(&alternative.card_type) {
                types.push(alternative.card_type.clone());
            }
        }
        Self { name, types }
    }
}

/// Where an expression or a Player-state write stands, which says which Player selectors it may
/// use (ADR-0041).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    /// An action: its params' `where`, its costs and its effects. `active` is the Active Player,
    /// `opponent` the acting Player's opponent.
    Action,
    /// A Card Effect: `controller` is the owner of `self`, `opponent` the controller's opponent.
    CardEffect,
    /// A win condition.
    WinCondition,
}

/// What the refs of an action (or of a win condition) are checked against.
#[derive(Debug, Clone)]
pub(super) struct Refs<'a> {
    pub(super) zones: &'a [Zone],
    /// The declared Enums (ADR-0101).
    pub(super) enums: &'a [EnumDefinition],
    pub(super) card_types: &'a [CardType],
    /// The declared Durations and Prohibitions (ADR-0086).
    pub(super) durations: &'a [DurationId],
    pub(super) prohibitions: &'a [ProhibitionId],
    /// The declared names of Named Card Effects (ADR-0090).
    pub(super) named_effects: &'a [NamedEffectId],
    /// The declared Moments (ADR-0096).
    pub(super) moments: &'a [MomentId],
    /// Whether the effects are those of a branch of an `if` or of an option, where no `moment`
    /// stands (ADR-0096).
    pub(super) nested: bool,
    pub(super) player_state: &'a [PlayerStateSchema],
    /// The number of Players of the ruleset: `opponent` is defined for exactly 2.
    pub(super) players: u32,
    pub(super) scope: Scope,
    pub(super) params: Vec<ScopedParam>,
    /// What a ref to a name nothing declares is a dangling reference to: a param, or for a win
    /// condition a card type.
    pub(super) missing: ReferenceTarget,
    /// Whether `self`, the carrying card, is in scope: only in a Card Effect, where the
    /// `controller` of a `draw` is its owner.
    pub(super) has_self: bool,
    /// Whether a Choice may stand in the effects: only where the Resolution can pause for a
    /// decision, the `do` of a triggered or a named Card Effect and the `effects` of an action
    /// (ADR-0033, ADR-0090). A cost, an `on_fizzle` and an activated `do` take none (ADR-0038).
    pub(super) choices: bool,
    /// Whether the effects are the `on_fizzle` of an action, where no `rebind` may stand
    /// (ADR-0088).
    pub(super) in_on_fizzle: bool,
}

impl Refs<'_> {
    /// The same scope inside a branch of an `if` or inside an option.
    pub(super) fn branch(&self) -> Self {
        Self {
            nested: true,
            ..self.clone()
        }
    }

    /// The possible card types of `param`; empty if it is not in scope.
    pub(super) fn types_of(&self, param: &ParamName) -> &[CardTypeId] {
        self.params
            .iter()
            .find(|candidate| &candidate.name == param)
            .map_or(&[], |scoped| scoped.types.as_slice())
    }

    /// The same scope where `param` may take only the card types that are also in `types`: its own
    /// possible card types that `types` lists, in the param's order (ADR-0032). The result may be
    /// empty, which the caller reports; a param that is not in scope is left out of scope.
    pub(super) fn narrowed(&self, param: &ParamName, types: &[CardTypeId]) -> Self {
        let mut narrowed = self.clone();
        if let Some(scoped) = narrowed
            .params
            .iter_mut()
            .find(|candidate| &candidate.name == param)
        {
            scoped.types.retain(|own| types.contains(own));
        }
        narrowed
    }

    fn card_type(&self, id: &CardTypeId) -> Option<&CardType> {
        self.card_types.iter().find(|card_type| &card_type.id == id)
    }
}

/// A ref taken apart: the param it names and, for `<param>.<name>`, the name.
struct ParsedRef<'a> {
    param: &'a str,
    name: Option<&'a str>,
}

/// `<id>` or `<id>.<id>`.
fn parse_ref<'a>(
    reference: &'a RefDraft,
    at: &DefinitionPath,
) -> Result<ParsedRef<'a>, DefinitionError> {
    let invalid = || DefinitionError {
        path: at.clone(),
        kind: DefinitionErrorKind::InvalidReference {
            reference: reference.0.clone(),
        },
    };
    let (param, name) = match reference.0.split_once('.') {
        Some((param, name)) => (param, Some(name)),
        None => (reference.0.as_str(), None),
    };
    if !is_valid_id(param) || name.is_some_and(|name| !is_valid_id(name)) {
        return Err(invalid());
    }
    Ok(ParsedRef { param, name })
}

/// The param a ref names, or the dangling reference.
fn find_param<'r>(
    refs: &'r Refs<'_>,
    param: &str,
    at: &DefinitionPath,
) -> Result<&'r ScopedParam, DefinitionError> {
    refs.params
        .iter()
        .find(|declared| declared.name.as_str() == param)
        .ok_or_else(|| DefinitionError {
            path: at.clone(),
            kind: DefinitionErrorKind::DanglingReference {
                target: refs.missing,
                id: param.to_string(),
            },
        })
}

/// A ref that must be a card: `{ ref: <param> }`.
pub(super) fn validate_card_ref(
    reference: &RefDraft,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<CardRef, DefinitionError> {
    let parsed = parse_ref(reference, &at)?;
    let param = find_param(refs, parsed.param, &at)?;
    match parsed.name {
        None => Ok(CardRef {
            param: param.name.clone(),
        }),
        Some(name) => {
            let (_, found) = resolve_name(refs, param, name, &at)?;
            fail(
                at,
                DefinitionErrorKind::ReferenceTypeMismatch {
                    expected: RefType::Card,
                    found: RefType::Value(found),
                },
            )
        }
    }
}

/// What `name` is on every possible card type of `param`: a field or an instance state, and its
/// type. The card types are checked in order: a type that declares the name as both is ambiguous,
/// a type that lacks it is dangling, and a kind or type that differs from the first card type's is
/// inconsistent. An Enum Set is not a value (ADR-0101): `resolve_set` reads it.
fn resolve_name(
    refs: &Refs<'_>,
    param: &ScopedParam,
    name: &str,
    at: &DefinitionPath,
) -> Result<(CardValue, FieldType), DefinitionError> {
    // `face` is the Face of any card, whatever its card type: no card type declares a field or an
    // instance state of that name (ADR-0047).
    if name == "face" && !param.types.is_empty() {
        return Ok((CardValue::Face, FieldType::Text));
    }
    let mut first: Option<(&CardTypeId, CardValue, FieldType)> = None;
    for id in &param.types {
        let card_type = refs.card_type(id);
        let field = card_type.and_then(|card_type| {
            card_type
                .fields
                .iter()
                .find(|field| field.name.as_str() == name)
        });
        let state = card_type.and_then(|card_type| {
            card_type
                .instance_state
                .iter()
                .find(|state| state.name.as_str() == name)
        });
        let set = card_type.is_some_and(|card_type| {
            card_type
                .enum_sets
                .iter()
                .any(|set| set.name.as_str() == name)
        });
        if set {
            let kind = match (state, &first) {
                (Some(_), _) => DefinitionErrorKind::AmbiguousReference {
                    name: name.to_string(),
                },
                (None, None) => DefinitionErrorKind::EnumSetNotAValue {
                    field: name.to_string(),
                },
                (None, Some((first_id, _, _))) => DefinitionErrorKind::InconsistentReference {
                    name: name.to_string(),
                    card_type: first_id.as_str().to_string(),
                    other: id.as_str().to_string(),
                },
            };
            return fail(at.clone(), kind);
        }
        let (value, found) = match (field, state) {
            (Some(_), Some(_)) => {
                return fail(
                    at.clone(),
                    DefinitionErrorKind::AmbiguousReference {
                        name: name.to_string(),
                    },
                )
            }
            (Some(field), None) => (CardValue::Field(field.name.clone()), field.field_type),
            (None, Some(state)) => (CardValue::State(state.name.clone()), state.state_type),
            (None, None) => {
                return fail(
                    at.clone(),
                    DefinitionErrorKind::DanglingReference {
                        target: ReferenceTarget::FieldOrInstanceState,
                        id: name.to_string(),
                    },
                )
            }
        };
        match &first {
            None => first = Some((id, value, found)),
            Some((first_id, first_value, first_found)) => {
                if *first_value != value || *first_found != found {
                    return fail(
                        at.clone(),
                        DefinitionErrorKind::InconsistentReference {
                            name: name.to_string(),
                            card_type: first_id.as_str().to_string(),
                            other: id.as_str().to_string(),
                        },
                    );
                }
            }
        }
    }
    match first {
        Some((_, value, found)) => Ok((value, found)),
        None => fail(
            at.clone(),
            DefinitionErrorKind::DanglingReference {
                target: refs.missing,
                id: param.name.as_str().to_string(),
            },
        ),
    }
}

/// The set ref of a `has_any` or a `value_count`, at `at`, and its Enum (ADR-0101): an Enum Set of
/// one Enum on every possible card type of the param. The card types are checked in order, as
/// `resolve_name` checks them: a type that declares the name as an Enum Set and an instance state
/// is ambiguous, a type that lacks it is dangling, a first type where it is a value is
/// `NotAnEnumSet`, and a later type of another kind or Enum is inconsistent.
fn resolve_set<'r>(
    reference: &RefDraft,
    refs: &'r Refs<'_>,
    at: DefinitionPath,
) -> Result<(EnumSetRef, &'r EnumDefinition), DefinitionError> {
    let parsed = parse_ref(reference, &at)?;
    let not_a_set = |name: &str| DefinitionErrorKind::NotAnEnumSet {
        name: name.to_string(),
    };
    // A Player state is a value (ADR-0041).
    if let (PLAYER, Some(name)) = (parsed.param, parsed.name) {
        return fail(at, not_a_set(name));
    }
    let param = find_param(refs, parsed.param, &at)?;
    let Some(name) = parsed.name else {
        return fail(
            at,
            DefinitionErrorKind::CardRefNotAValue {
                reference: reference.0.clone(),
            },
        );
    };
    if name == "face" && !param.types.is_empty() {
        return fail(at, not_a_set(name));
    }
    let mut first: Option<(&CardTypeId, &EnumSetSchema)> = None;
    for id in &param.types {
        let card_type = refs.card_type(id);
        let set = card_type.and_then(|card_type| {
            card_type
                .enum_sets
                .iter()
                .find(|set| set.name.as_str() == name)
        });
        let field = card_type.is_some_and(|card_type| {
            card_type
                .fields
                .iter()
                .any(|field| field.name.as_str() == name)
        });
        let state = card_type.is_some_and(|card_type| {
            card_type
                .instance_state
                .iter()
                .any(|state| state.name.as_str() == name)
        });
        let inconsistent = |first_id: &CardTypeId| DefinitionErrorKind::InconsistentReference {
            name: name.to_string(),
            card_type: first_id.as_str().to_string(),
            other: id.as_str().to_string(),
        };
        match (set, field || state, first) {
            (Some(_), true, _) => {
                return fail(
                    at,
                    DefinitionErrorKind::AmbiguousReference {
                        name: name.to_string(),
                    },
                )
            }
            (Some(set), false, None) => first = Some((id, set)),
            (Some(set), false, Some((first_id, found))) => {
                if found.of != set.of {
                    return fail(at, inconsistent(first_id));
                }
            }
            (None, true, None) => return fail(at, not_a_set(name)),
            (None, true, Some((first_id, _))) => return fail(at, inconsistent(first_id)),
            (None, false, _) => {
                return fail(
                    at,
                    DefinitionErrorKind::DanglingReference {
                        target: ReferenceTarget::FieldOrInstanceState,
                        id: name.to_string(),
                    },
                )
            }
        }
    }
    // A param in scope has a card type, and a validated card type names a declared Enum.
    let declared = first.and_then(|(_, set)| {
        let declared = refs.enums.iter().find(|one| one.id == set.of)?;
        Some((set.name.clone(), declared))
    });
    let Some((field, declared)) = declared else {
        return fail(
            at,
            DefinitionErrorKind::DanglingReference {
                target: refs.missing,
                id: param.name.as_str().to_string(),
            },
        );
    };
    let set = EnumSetRef {
        param: param.name.clone(),
        field,
    };
    Ok((set, declared))
}

/// The list of a `has_any`, at `at`: not empty, and then each value one of `declared`'s and then
/// not repeated (ADR-0101).
fn check_values(
    values: &[String],
    declared: &EnumDefinition,
    at: DefinitionPath,
) -> Result<Vec<EnumValue>, DefinitionError> {
    if values.is_empty() {
        return fail(at, DefinitionErrorKind::EmptyValueList);
    }
    let mut checked: Vec<EnumValue> = Vec::with_capacity(values.len());
    for (index, value) in values.iter().enumerate() {
        let Some(found) = declared.values.iter().find(|one| one.as_str() == value) else {
            return fail(
                at.index(index),
                DefinitionErrorKind::DanglingReference {
                    target: ReferenceTarget::EnumValue,
                    id: value.clone(),
                },
            );
        };
        if let Some(first) = checked.iter().position(|one| one == found) {
            return fail(
                at.clone().index(index),
                DefinitionErrorKind::DuplicateId {
                    id: value.clone(),
                    first: at.index(first),
                },
            );
        }
        checked.push(found.clone());
    }
    Ok(checked)
}

/// A Setup Count `{ ref: <card type>.<field> }` (ADR-0070), at `at`: a declared card type, one of
/// its int fields, and a card type that a Player holds exactly one card of, which is when it is the
/// only card type of exactly one Deck Input of `size: 1`. The errors come in that order. The ref
/// names a card type, not a param, so what is not a field is not read as an instance state: an
/// instance state is an invalid reference.
pub(super) fn check_setup_count(
    reference: &RefDraft,
    card_types: &[CardType],
    inputs: &[DeckInput],
    at: DefinitionPath,
) -> Result<(CardTypeId, FieldName), DefinitionError> {
    let parsed = parse_ref(reference, &at)?;
    let invalid = || DefinitionError {
        path: at.clone(),
        kind: DefinitionErrorKind::InvalidReference {
            reference: reference.0.clone(),
        },
    };
    let Some(name) = parsed.name else {
        return Err(invalid());
    };
    let Some(card_type) = card_types
        .iter()
        .find(|card_type| card_type.id.as_str() == parsed.param)
    else {
        return fail(
            at,
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::CardType,
                id: parsed.param.to_string(),
            },
        );
    };
    let field = card_type
        .fields
        .iter()
        .find(|field| field.name.as_str() == name);
    let state = card_type
        .instance_state
        .iter()
        .any(|state| state.name.as_str() == name);
    let field = match (field, state) {
        (Some(_), true) => {
            return fail(
                at,
                DefinitionErrorKind::AmbiguousReference {
                    name: name.to_string(),
                },
            )
        }
        (None, true) => return Err(invalid()),
        (None, false) => {
            return fail(
                at,
                DefinitionErrorKind::DanglingReference {
                    target: ReferenceTarget::FieldOrInstanceState,
                    id: name.to_string(),
                },
            )
        }
        (Some(field), false) => field,
    };
    if field.field_type != FieldType::Int {
        return fail(
            at,
            DefinitionErrorKind::ExpressionTypeMismatch {
                expected: FieldType::Int,
                found: field.field_type,
            },
        );
    }
    let mut taking = inputs
        .iter()
        .filter(|input| input.card_types.contains(&card_type.id));
    let one_card = match (taking.next(), taking.next()) {
        (Some(input), None) => input.size == 1 && input.card_types == [card_type.id.clone()],
        _ => false,
    };
    if !one_card {
        return fail(
            at,
            DefinitionErrorKind::SetupCountNotOneCard {
                card_type: card_type.id.clone(),
            },
        );
    }
    Ok((card_type.id.clone(), field.name.clone()))
}

/// An expression that must be bool: a `where`, an `if` or a `when`.
pub(super) fn check_condition(
    draft: &ExpressionDraft,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<Expression, DefinitionError> {
    let (expression, found) = check_expression(draft, refs, at.clone())?;
    if found != FieldType::Bool {
        return fail(
            at,
            DefinitionErrorKind::ExpressionTypeMismatch {
                expected: FieldType::Bool,
                found,
            },
        );
    }
    Ok(expression)
}

/// An expression and its type. `at` is its path; the operands of an operator are at the operator's
/// key and their position.
fn check_expression(
    draft: &ExpressionDraft,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<(Expression, FieldType), DefinitionError> {
    match draft {
        ExpressionDraft::Literal(value) => {
            Ok((Expression::Literal(value.clone()), value.field_type()))
        }
        ExpressionDraft::Ref(reference) => {
            let parsed = parse_ref(reference, &at)?;
            // `player` is reserved: a ref that starts with it reads Player state (ADR-0041).
            if parsed.param == PLAYER {
                return check_player_ref(&parsed, None, reference, refs, at);
            }
            let param = find_param(refs, parsed.param, &at)?;
            let Some(name) = parsed.name else {
                return fail(
                    at,
                    DefinitionErrorKind::CardRefNotAValue {
                        reference: reference.0.clone(),
                    },
                );
            };
            let (value, found) = resolve_name(refs, param, name, &at)?;
            Ok((
                Expression::Value(ValueRef {
                    param: param.name.clone(),
                    value,
                }),
                found,
            ))
        }
        ExpressionDraft::PlayerRef {
            reference,
            selector,
        } => {
            let parsed = parse_ref(reference, &at)?;
            // The `player:` key belongs to a Player ref only.
            if parsed.param != PLAYER {
                return fail(
                    at,
                    DefinitionErrorKind::InvalidReference {
                        reference: reference.0.clone(),
                    },
                );
            }
            check_player_ref(&parsed, Some(selector), reference, refs, at)
        }
        ExpressionDraft::Count { zone, player } => {
            if refs.scope == Scope::WinCondition {
                return fail(
                    at,
                    DefinitionErrorKind::OperatorNotInWinCondition {
                        operator: "count".to_string(),
                    },
                );
            }
            let at = at.key("count");
            if !refs
                .zones
                .iter()
                .any(|declared| declared.id.as_str() == zone)
            {
                return fail(
                    at.key("zone"),
                    DefinitionErrorKind::DanglingReference {
                        target: ReferenceTarget::Zone,
                        id: zone.clone(),
                    },
                );
            }
            let Some(player) = player else {
                return fail(at, DefinitionErrorKind::MissingPlayerSelector);
            };
            let player = check_selector(player, refs, at.key("player"))?;
            Ok((
                Expression::ZoneCount(ZoneCount {
                    zone: ZoneId::new(zone),
                    player,
                }),
                FieldType::Int,
            ))
        }
        ExpressionDraft::FirstTurn => {
            if refs.scope == Scope::WinCondition {
                return fail(
                    at,
                    DefinitionErrorKind::OperatorNotInWinCondition {
                        operator: "first_turn".to_string(),
                    },
                );
            }
            Ok((Expression::FirstTurn, FieldType::Bool))
        }
        // The owner of `self` is the Player whose Turn it is: only a Card Effect has a `self`
        // (ADR-0075).
        ExpressionDraft::OwnTurn => {
            if refs.scope != Scope::CardEffect {
                return fail(at, DefinitionErrorKind::OwnTurnOutsideCardEffect);
            }
            Ok((Expression::OwnTurn, FieldType::Bool))
        }
        ExpressionDraft::Eq(left, right) => {
            let at = at.key("eq");
            let (left, expected) = check_expression(left, refs, at.clone().index(0))?;
            let (right, found) = check_expression(right, refs, at.clone().index(1))?;
            if expected != found {
                return fail(
                    at.index(1),
                    DefinitionErrorKind::ExpressionTypeMismatch { expected, found },
                );
            }
            Ok((
                Expression::Eq(Box::new(left), Box::new(right)),
                FieldType::Bool,
            ))
        }
        ExpressionDraft::Gt(left, right) => {
            let (left, right) = check_ints("gt", left, right, refs, at)?;
            Ok((
                Expression::Gt(Box::new(left), Box::new(right)),
                FieldType::Bool,
            ))
        }
        ExpressionDraft::Lt(left, right) => {
            let (left, right) = check_ints("lt", left, right, refs, at)?;
            Ok((
                Expression::Lt(Box::new(left), Box::new(right)),
                FieldType::Bool,
            ))
        }
        ExpressionDraft::Add(left, right) => {
            let (left, right) = check_ints("add", left, right, refs, at)?;
            Ok((
                Expression::Add(Box::new(left), Box::new(right)),
                FieldType::Int,
            ))
        }
        ExpressionDraft::Sub(left, right) => {
            let (left, right) = check_ints("sub", left, right, refs, at)?;
            Ok((
                Expression::Sub(Box::new(left), Box::new(right)),
                FieldType::Int,
            ))
        }
        ExpressionDraft::Gte(left, right) => {
            let (left, right) = check_ints("gte", left, right, refs, at)?;
            Ok((
                Expression::Gte(Box::new(left), Box::new(right)),
                FieldType::Bool,
            ))
        }
        ExpressionDraft::Lte(left, right) => {
            let (left, right) = check_ints("lte", left, right, refs, at)?;
            Ok((
                Expression::Lte(Box::new(left), Box::new(right)),
                FieldType::Bool,
            ))
        }
        ExpressionDraft::And(operands) => {
            let at = at.key("and");
            let mut checked = Vec::with_capacity(operands.len());
            let mut types = Vec::with_capacity(operands.len());
            for (index, operand) in operands.iter().enumerate() {
                let (operand, found) = check_expression(operand, refs, at.clone().index(index))?;
                checked.push(operand);
                types.push(found);
            }
            if let Some((index, &found)) = types
                .iter()
                .enumerate()
                .find(|(_, found)| **found != FieldType::Bool)
            {
                return fail(
                    at.index(index),
                    DefinitionErrorKind::ExpressionTypeMismatch {
                        expected: FieldType::Bool,
                        found,
                    },
                );
            }
            Ok((Expression::And(checked), FieldType::Bool))
        }
        ExpressionDraft::IsCardType { card, card_type } => {
            let at = at.key("is_card_type");
            let card = validate_card_ref(card, refs, at.clone().index(0))?;
            if refs.card_type(&CardTypeId::new(card_type)).is_none() {
                return fail(
                    at.index(1),
                    DefinitionErrorKind::DanglingReference {
                        target: ReferenceTarget::CardType,
                        id: card_type.clone(),
                    },
                );
            }
            Ok((
                Expression::IsCardType {
                    card,
                    card_type: CardTypeId::new(card_type),
                },
                FieldType::Bool,
            ))
        }
        ExpressionDraft::Prohibited { card, prohibition } => {
            let at = at.key("prohibited");
            let card = validate_card_ref(card, refs, at.clone().index(0))?;
            let prohibition = check_prohibition(prohibition, refs.prohibitions, at.index(1))?;
            Ok((
                Expression::Prohibited { card, prohibition },
                FieldType::Bool,
            ))
        }
        ExpressionDraft::HasAny { set, values } => {
            let at = at.key("has_any");
            let (set, declared) = resolve_set(set, refs, at.clone().index(0))?;
            let values = check_values(values, declared, at.index(1))?;
            Ok((Expression::HasAny { set, values }, FieldType::Bool))
        }
        ExpressionDraft::ValueCount { set } => {
            let (set, _) = resolve_set(set, refs, at.key("value_count"))?;
            Ok((Expression::ValueCount(set), FieldType::Int))
        }
        ExpressionDraft::ContainsText { text, part } => {
            let at = at.key("contains_text");
            let (text, found) = check_expression(text, refs, at.clone().index(0))?;
            // Each operand's own errors come before the operator's type rule (ADR-0016).
            if part.is_empty() {
                return fail(at.index(1), DefinitionErrorKind::EmptyText);
            }
            if found != FieldType::Text {
                return fail(
                    at.index(0),
                    DefinitionErrorKind::ExpressionTypeMismatch {
                        expected: FieldType::Text,
                        found,
                    },
                );
            }
            Ok((
                Expression::ContainsText {
                    text: Box::new(text),
                    part: part.clone(),
                },
                FieldType::Bool,
            ))
        }
    }
}

/// The declared name `id` of a Named Card Effect (ADR-0090), or the dangling reference at `at`.
pub(super) fn check_named_effect(
    id: &str,
    named_effects: &[NamedEffectId],
    at: DefinitionPath,
) -> Result<NamedEffectId, DefinitionError> {
    match named_effects.iter().find(|one| one.as_str() == id) {
        Some(named) => Ok(named.clone()),
        None => fail(
            at,
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::NamedEffect,
                id: id.to_string(),
            },
        ),
    }
}

/// The declared Duration `id` (ADR-0086), or the dangling reference at `at`.
pub(super) fn check_duration(
    id: &str,
    durations: &[DurationId],
    at: DefinitionPath,
) -> Result<DurationId, DefinitionError> {
    match durations.iter().find(|duration| duration.as_str() == id) {
        Some(duration) => Ok(duration.clone()),
        None => fail(
            at,
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Duration,
                id: id.to_string(),
            },
        ),
    }
}

/// The declared Prohibition `id` (ADR-0086), or the dangling reference at `at`.
pub(super) fn check_prohibition(
    id: &str,
    prohibitions: &[ProhibitionId],
    at: DefinitionPath,
) -> Result<ProhibitionId, DefinitionError> {
    match prohibitions.iter().find(|one| one.as_str() == id) {
        Some(prohibition) => Ok(prohibition.clone()),
        None => fail(
            at,
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Prohibition,
                id: id.to_string(),
            },
        ),
    }
}

/// An `amount` of an `add_state` of an action, a cost or a Card Effect (ADR-0043): any Expression
/// that is an int. `at` is its path; an operand of `add` or `sub` is at `add[i]` or `sub[i]`.
pub(super) fn check_amount(
    draft: &ExpressionDraft,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<Amount, DefinitionError> {
    let (expression, found) = check_expression(draft, refs, at.clone())?;
    if found != FieldType::Int {
        return fail(
            at,
            DefinitionErrorKind::ExpressionTypeMismatch {
                expected: FieldType::Int,
                found,
            },
        );
    }
    Ok(Amount(expression))
}

/// The `count` of a `draw` effect (ADR-0072): any Expression that is an int, as an `amount` is, except
/// that an int literal below 1 is `InvalidCount`, as a literal 0 always was. `at` is its path.
pub(super) fn check_draw_count(
    draft: &ExpressionDraft,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<DrawCount, DefinitionError> {
    if let ExpressionDraft::Literal(FieldValue::Int(value)) = draft {
        if *value < 1 {
            return fail(at, DefinitionErrorKind::InvalidCount);
        }
    }
    let amount = check_amount(draft, refs, at)?;
    Ok(DrawCount(amount.expression().clone()))
}

/// The `count` of a `tap: { zone, count }` cost (ADR-0076): any Expression that is an int, as a draw's
/// `count` is (ADR-0072), and an int literal below 1 is `InvalidCount`. `at` is its path.
pub(super) fn check_tap_count(
    draft: &ExpressionDraft,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<TapCount, DefinitionError> {
    if let ExpressionDraft::Literal(FieldValue::Int(value)) = draft {
        if *value < 1 {
            return fail(at, DefinitionErrorKind::InvalidCount);
        }
    }
    let amount = check_amount(draft, refs, at)?;
    Ok(TapCount(amount.expression().clone()))
}

/// The amount of an `add_state` in a setup or an automatic step: an int literal, nothing binds a
/// card or names a Player to read there (ADR-0041, ADR-0043).
pub(super) fn check_literal_amount(
    draft: &ExpressionDraft,
    at: DefinitionPath,
) -> Result<i64, DefinitionError> {
    match draft {
        ExpressionDraft::Literal(FieldValue::Int(value)) => Ok(*value),
        _ => fail(at, DefinitionErrorKind::InvalidAmount),
    }
}

/// The first name of a ref to Player state.
pub(super) const PLAYER: &str = "player";

/// The schema of the Player state `id`, or the dangling reference at `at`.
pub(super) fn find_player_state<'a>(
    schemas: &'a [PlayerStateSchema],
    id: &str,
    at: DefinitionPath,
) -> Result<&'a PlayerStateSchema, DefinitionError> {
    match schemas.iter().find(|schema| schema.id.as_str() == id) {
        Some(schema) => Ok(schema),
        None => fail(
            at,
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::PlayerState,
                id: id.to_string(),
            },
        ),
    }
}

/// `opponent` is defined for exactly 2 Players.
pub(super) fn check_two_players(players: u32, at: DefinitionPath) -> Result<(), DefinitionError> {
    if players == 2 {
        Ok(())
    } else {
        fail(
            at,
            DefinitionErrorKind::OpponentNeedsTwoPlayers {
                players: u64::from(players),
            },
        )
    }
}

/// A Player ref `player.<id>` with the text of its `player:` key, if it has one (ADR-0041). The
/// state is checked first, then the selector, which the scope limits to the Players it can name.
fn check_player_ref(
    parsed: &ParsedRef<'_>,
    selector: Option<&String>,
    reference: &RefDraft,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<(Expression, FieldType), DefinitionError> {
    let Some(name) = parsed.name else {
        return fail(
            at,
            DefinitionErrorKind::InvalidReference {
                reference: reference.0.clone(),
            },
        );
    };
    let schema = find_player_state(refs.player_state, name, at.clone())?;
    // A win condition reads the Player it judges: no selector, and the ref is Judged.
    if refs.scope == Scope::WinCondition {
        if selector.is_some() {
            return fail(at, DefinitionErrorKind::PlayerSelectorInWinCondition);
        }
        return Ok((
            Expression::PlayerValue(PlayerRef {
                selector: PlayerRefSelector::Judged,
                state: schema.id.clone(),
            }),
            schema.state_type,
        ));
    }
    let Some(selector) = selector else {
        return fail(at, DefinitionErrorKind::MissingPlayerSelector);
    };
    let selected = check_selector(selector, refs, at.clone())?;
    Ok((
        Expression::PlayerValue(PlayerRef {
            selector: selected,
            state: schema.id.clone(),
        }),
        schema.state_type,
    ))
}

/// The Player a selector names in a Player ref or a `count`, which the scope limits to the Players it
/// can name (ADR-0041, ADR-0042).
fn check_selector(
    selector: &str,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<PlayerRefSelector, DefinitionError> {
    match selector {
        "active" => Ok(PlayerRefSelector::Active),
        "opponent" => {
            check_two_players(refs.players, at)?;
            Ok(PlayerRefSelector::Opponent)
        }
        "controller" if refs.scope == Scope::CardEffect => Ok(PlayerRefSelector::Controller),
        "controller" => fail(at, DefinitionErrorKind::ControllerOutsideCardEffect),
        other => fail(
            at,
            DefinitionErrorKind::UnknownPlayerSelector {
                selector: other.to_string(),
            },
        ),
    }
}

/// The Players a write of Player state targets, checked for its scope (ADR-0041): `each`, `active`
/// and `opponent` anywhere, `controller` in a Card Effect only. `at` is the `player` key.
pub(super) fn validate_target(
    selector: &str,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<PlayerTarget, DefinitionError> {
    match selector {
        "each" => Ok(PlayerTarget::Each),
        "active" => Ok(PlayerTarget::Active),
        "opponent" => {
            check_two_players(refs.players, at)?;
            Ok(PlayerTarget::Opponent)
        }
        "controller" if refs.scope == Scope::CardEffect => Ok(PlayerTarget::Controller),
        "controller" => fail(at, DefinitionErrorKind::ControllerOutsideCardEffect),
        other => fail(
            at,
            DefinitionErrorKind::UnknownPlayerSelector {
                selector: other.to_string(),
            },
        ),
    }
}

/// The two operands of `gt`, `gte`, `lt`, `lte`, `add` or `sub`: both int, the first that is not
/// reported.
fn check_ints(
    operator: &'static str,
    left: &ExpressionDraft,
    right: &ExpressionDraft,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<(Expression, Expression), DefinitionError> {
    let at = at.key(operator);
    let (left, left_type) = check_expression(left, refs, at.clone().index(0))?;
    let (right, right_type) = check_expression(right, refs, at.clone().index(1))?;
    for (index, found) in [left_type, right_type].into_iter().enumerate() {
        if found != FieldType::Int {
            return fail(
                at.index(index),
                DefinitionErrorKind::ExpressionTypeMismatch {
                    expected: FieldType::Int,
                    found,
                },
            );
        }
    }
    Ok((left, right))
}

/// Whether an expression reads Player state anywhere.
pub(super) fn reads_player_state(expression: &Expression) -> bool {
    match expression {
        Expression::PlayerValue(_) => true,
        Expression::Literal(_)
        | Expression::Value(_)
        | Expression::IsCardType { .. }
        | Expression::ZoneCount(_)
        | Expression::FirstTurn
        | Expression::OwnTurn
        | Expression::Prohibited { .. }
        | Expression::HasAny { .. }
        | Expression::ValueCount(_) => false,
        Expression::ContainsText { text, .. } => reads_player_state(text),
        Expression::Eq(left, right)
        | Expression::Gt(left, right)
        | Expression::Gte(left, right)
        | Expression::Lt(left, right)
        | Expression::Lte(left, right)
        | Expression::Add(left, right)
        | Expression::Sub(left, right) => reads_player_state(left) || reads_player_state(right),
        Expression::And(operands) => operands.iter().any(reads_player_state),
    }
}

/// The params an expression reads, each once, in the order a depth-first, left-to-right walk first
/// meets them.
pub(super) fn params_read(expression: &Expression) -> Vec<&ParamName> {
    fn walk<'a>(expression: &'a Expression, found: &mut Vec<&'a ParamName>) {
        fn note<'a>(found: &mut Vec<&'a ParamName>, param: &'a ParamName) {
            if !found.contains(&param) {
                found.push(param);
            }
        }
        match expression {
            Expression::Literal(_)
            | Expression::PlayerValue(_)
            | Expression::ZoneCount(_)
            | Expression::FirstTurn
            | Expression::OwnTurn => {}
            Expression::Value(value) => note(found, &value.param),
            Expression::IsCardType { card, .. } | Expression::Prohibited { card, .. } => {
                note(found, &card.param);
            }
            Expression::HasAny { set, .. } | Expression::ValueCount(set) => {
                note(found, &set.param);
            }
            Expression::ContainsText { text, .. } => walk(text, found),
            Expression::Eq(left, right)
            | Expression::Gt(left, right)
            | Expression::Gte(left, right)
            | Expression::Lt(left, right)
            | Expression::Lte(left, right)
            | Expression::Add(left, right)
            | Expression::Sub(left, right) => {
                walk(left, found);
                walk(right, found);
            }
            Expression::And(operands) => {
                for operand in operands {
                    walk(operand, found);
                }
            }
        }
    }
    let mut found = Vec::new();
    walk(expression, &mut found);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(ids: &[&str]) -> Vec<CardTypeId> {
        ids.iter().map(|id| CardTypeId::new(*id)).collect()
    }

    fn scope(params: &[(&str, &[&str])]) -> Refs<'static> {
        Refs {
            zones: &[],
            enums: &[],
            card_types: &[],
            durations: &[],
            prohibitions: &[],
            named_effects: &[],
            moments: &[],
            nested: false,
            player_state: &[],
            players: 2,
            scope: Scope::Action,
            params: params
                .iter()
                .map(|(name, ids)| ScopedParam {
                    name: ParamName::new(*name),
                    types: types(ids),
                })
                .collect(),
            missing: ReferenceTarget::Param,
            has_self: false,
            choices: false,
            in_on_fizzle: false,
        }
    }

    #[test]
    fn narrowing_intersects_the_possible_card_types() {
        let refs = scope(&[("p", &["a", "b"]), ("q", &["a"])]);
        let p = ParamName::new("p");

        // [a, b] narrowed by [b, c] is [b]: c is not something the param can be.
        let narrowed = refs.narrowed(&p, &types(&["b", "c"]));
        assert_eq!(narrowed.types_of(&p), types(&["b"]).as_slice());

        // The order is the param's, not the tested list's.
        let ordered = scope(&[("p", &["b", "a"])]);
        let narrowed = ordered.narrowed(&p, &types(&["a", "b"]));
        assert_eq!(narrowed.types_of(&p), types(&["b", "a"]).as_slice());

        // Nothing in common leaves nothing: the caller decides that is an error.
        let narrowed = refs.narrowed(&p, &types(&["c"]));
        assert!(narrowed.types_of(&p).is_empty());

        // Another param is unchanged, and so is the scope the narrowing started from.
        let narrowed = refs.narrowed(&p, &types(&["b"]));
        assert_eq!(
            narrowed.types_of(&ParamName::new("q")),
            types(&["a"]).as_slice()
        );
        assert_eq!(refs.types_of(&p), types(&["a", "b"]).as_slice());

        // A param that is not in scope stays out of scope.
        let absent = ParamName::new("absent");
        let narrowed = refs.narrowed(&absent, &types(&["a"]));
        assert!(narrowed.types_of(&absent).is_empty());
        assert_eq!(narrowed.types_of(&p), types(&["a", "b"]).as_slice());
    }
}
