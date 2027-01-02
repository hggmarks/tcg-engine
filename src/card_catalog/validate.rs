//! Semantic validation of a [`CardCatalogDraft`], in the order documented on the module.

use std::collections::BTreeMap;

use super::draft::{
    ActivatedDraft, CardCatalogDraft, CardDraft, CardEffectDraft, CardFieldDraft, NamedDraft,
    ScopeDraft, TriggerMatcherDraft,
};
use super::error::{CatalogError, CatalogErrorKind};
use super::model::{
    AbilityParam, ActivatedCardEffect, CardCatalog, CardDefinition, CardEffect, CardId,
    CatalogMeta, ContinuousCardEffect, FieldModifier, ModifierScope, NamedCardEffect,
    RelativePlayer, ScopeOwner, TriggerMatcher, TriggeredCardEffect,
};
use crate::definition_path::DefinitionPath;
use crate::id::is_valid_id;
use crate::ruleset_definition::{
    ActionId, CardType, CardTypeId, DefinitionError, DefinitionErrorKind, Effect, EffectDraft,
    EnumSetSchema, EnumValue, ExpressionDraft, FieldName, FieldType, FieldValue, ParamName,
    ReferenceTarget, RulesetDefinition, SelfScope, ZoneId,
};

fn fail<T>(path: DefinitionPath, kind: CatalogErrorKind) -> Result<T, CatalogError> {
    Err(CatalogError { path, kind })
}

pub(super) fn validate(
    ruleset: &RulesetDefinition,
    draft: CardCatalogDraft,
) -> Result<CardCatalog, CatalogError> {
    let meta_path = DefinitionPath::root().key("meta");
    if draft.meta.ruleset != ruleset.meta().id().as_str() {
        return fail(
            meta_path.key("ruleset"),
            CatalogErrorKind::RulesetIdMismatch {
                expected: ruleset.meta().id().clone(),
                found: draft.meta.ruleset,
            },
        );
    }
    if draft.meta.ruleset_version != ruleset.meta().version().get() {
        return fail(
            meta_path.key("ruleset_version"),
            CatalogErrorKind::RulesetVersionMismatch {
                expected: ruleset.meta().version(),
                found: draft.meta.ruleset_version,
            },
        );
    }

    let cards_path = DefinitionPath::root().key("cards");
    let mut positions: BTreeMap<&str, usize> = BTreeMap::new();
    let mut cards = Vec::with_capacity(draft.cards.len());
    for (index, card) in draft.cards.iter().enumerate() {
        if !is_valid_id(&card.id) {
            return fail(
                cards_path.clone().index(index).key("id"),
                CatalogErrorKind::InvalidId {
                    id: card.id.clone(),
                },
            );
        }
        if let Some(&first) = positions.get(card.id.as_str()) {
            return fail(
                cards_path.clone().index(index),
                CatalogErrorKind::DuplicateId {
                    id: card.id.clone(),
                    first: cards_path.clone().index(first),
                },
            );
        }
        positions.insert(&card.id, index);
        cards.push(validate_card(ruleset, card)?);
    }

    check_from_item_below(ruleset, &cards)?;

    Ok(CardCatalog {
        meta: CatalogMeta {
            ruleset: ruleset.meta().id().clone(),
            ruleset_version: ruleset.meta().version(),
            content_hash: draft.meta.content_hash,
        },
        cards,
    })
}

/// Every ability param's `from_item_below` names a declared param: the param of an action of the
/// ruleset or of an activated ability of this catalog, whatever the card (ADR-0053). Without it a
/// typo loads and its ability is never listed. The first failure in card, effect and param order is
/// the error, at the `from_item_below` of that param.
fn check_from_item_below(
    ruleset: &RulesetDefinition,
    cards: &[CardDefinition],
) -> Result<(), CatalogError> {
    let abilities = || {
        cards.iter().flat_map(|card| {
            card.effects
                .iter()
                .enumerate()
                .filter_map(move |(index, effect)| match effect {
                    CardEffect::Activated(ability) => Some((card, index, ability)),
                    CardEffect::Triggered(_) | CardEffect::Continuous(_) | CardEffect::Named(_) => {
                        None
                    }
                })
        })
    };
    let declared = |name: &ParamName| {
        ruleset
            .actions()
            .iter()
            .flat_map(|action| action.params())
            .any(|param| param.name() == name)
            || abilities()
                .any(|(_, _, ability)| ability.params.iter().any(|param| &param.name == name))
    };
    for (card, index, ability) in abilities() {
        for param in &ability.params {
            if !declared(&param.from_item_below) {
                return fail(
                    DefinitionPath::root()
                        .key("cards")
                        .id(card.id.as_str())
                        .key("effects")
                        .index(index)
                        .key("activated")
                        .key("params")
                        .id(param.name.as_str())
                        .key("from_item_below"),
                    CatalogErrorKind::FromItemBelowNamesNoDeclaredParam {
                        name: param.from_item_below.clone(),
                    },
                );
            }
        }
    }
    Ok(())
}

fn validate_card(
    ruleset: &RulesetDefinition,
    card: &CardDraft,
) -> Result<CardDefinition, CatalogError> {
    let at = DefinitionPath::root().key("cards").id(&card.id);

    let Some(card_type) = ruleset
        .card_types()
        .iter()
        .find(|card_type| card_type.id().as_str() == card.card_type)
    else {
        return fail(
            at.key("type"),
            CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::CardType,
                id: card.card_type.clone(),
            },
        );
    };

    let (fields, enum_sets) = validate_fields(ruleset, card_type, card, &at)?;

    let effects = validate_effects(ruleset, card_type, card, &at)?;

    Ok(CardDefinition {
        id: CardId::new(&card.id),
        card_type: CardTypeId::new(&card.card_type),
        fields,
        enum_sets,
        effects,
    })
}

/// The values of a card in the order of the schema, and its Enum Sets in the order of the schema.
type CheckedFields = (
    Vec<(FieldName, FieldValue)>,
    Vec<(FieldName, Vec<EnumValue>)>,
);

/// Checks the fields given by the card, in the order documented on the module.
fn validate_fields(
    ruleset: &RulesetDefinition,
    card_type: &CardType,
    card: &CardDraft,
    at: &DefinitionPath,
) -> Result<CheckedFields, CatalogError> {
    let fields_path = at.clone().key("fields");
    let mut positions: BTreeMap<&str, usize> = BTreeMap::new();
    let mut values = BTreeMap::new();
    let mut sets = BTreeMap::new();
    for (index, (name, given)) in card.fields.iter().enumerate() {
        if let Some(&first) = positions.get(name.as_str()) {
            return fail(
                fields_path.clone().index(index),
                CatalogErrorKind::DuplicateField {
                    field: name.clone(),
                    first: fields_path.clone().index(first),
                },
            );
        }
        positions.insert(name, index);

        let scalar = card_type
            .fields()
            .iter()
            .find(|schema| schema.name().as_str() == name);
        let set = card_type
            .enum_sets()
            .iter()
            .find(|schema| schema.name().as_str() == name);
        let field = || name.clone();
        match (scalar, set, given) {
            (Some(schema), _, CardFieldDraft::Value(value)) => {
                if schema.field_type() != value.field_type() {
                    return fail(
                        fields_path.id(name),
                        CatalogErrorKind::FieldTypeMismatch {
                            declared: schema.field_type(),
                            found: value.field_type(),
                        },
                    );
                }
                values.insert(schema.name(), value);
            }
            (Some(_), _, CardFieldDraft::Set(_)) => {
                return fail(
                    fields_path.id(name),
                    CatalogErrorKind::ValueExpected { field: field() },
                )
            }
            (None, Some(schema), CardFieldDraft::Set(given)) => {
                let checked = validate_enum_set(ruleset, schema, given, fields_path.clone())?;
                sets.insert(schema.name(), checked);
            }
            (None, Some(_), CardFieldDraft::Value(_)) => {
                return fail(
                    fields_path.id(name),
                    CatalogErrorKind::EnumSetExpected { field: field() },
                )
            }
            (None, None, _) => {
                return fail(
                    fields_path.id(name),
                    CatalogErrorKind::UnknownField { field: field() },
                )
            }
        }
    }

    let mut ordered_values = Vec::with_capacity(card_type.fields().len());
    let mut ordered_sets = Vec::with_capacity(card_type.enum_sets().len());
    for name in card_type.declared_names() {
        if let Some(value) = values.remove(name) {
            ordered_values.push((name.clone(), value.clone()));
        } else if let Some(set) = sets.remove(name) {
            ordered_sets.push((name.clone(), set));
        } else {
            return fail(
                fields_path,
                CatalogErrorKind::MissingField {
                    field: name.clone(),
                },
            );
        }
    }
    Ok((ordered_values, ordered_sets))
}

/// The values of one Enum Set, in the order its Enum declares them: at least one, each a value of
/// the Enum and none twice (ADR-0101). `fields_path` is the card's `fields`.
fn validate_enum_set(
    ruleset: &RulesetDefinition,
    schema: &EnumSetSchema,
    given: &[String],
    fields_path: DefinitionPath,
) -> Result<Vec<EnumValue>, CatalogError> {
    let at = fields_path.id(schema.name().as_str());
    if given.is_empty() {
        return fail(at, CatalogErrorKind::EmptyEnumSet);
    }
    // A validated Enum Set field names a declared Enum.
    let declared = ruleset
        .enums()
        .iter()
        .find(|one| one.id() == schema.of())
        .map_or(&[][..], |one| one.values());
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for (index, value) in given.iter().enumerate() {
        if !declared.iter().any(|one| one.as_str() == value) {
            return fail(
                at.index(index),
                CatalogErrorKind::DanglingReference {
                    target: ReferenceTarget::EnumValue,
                    id: value.clone(),
                },
            );
        }
        if let Some(&first) = seen.get(value.as_str()) {
            return fail(
                at.clone().index(index),
                CatalogErrorKind::DuplicateId {
                    id: value.clone(),
                    first: at.index(first),
                },
            );
        }
        seen.insert(value, index);
    }
    Ok(declared
        .iter()
        .filter(|one| seen.contains_key(one.as_str()))
        .cloned()
        .collect())
}

/// The Card Effects of a card (ADR-0022): the list against the card type's `effects` flag, then each
/// element in order. Every element is checked, built and kept: triggered Card Effects are executed
/// since ticket [17] (ADR-0023) and continuous ones read since ticket [18] (ADR-0024), so no
/// well-formed element is rejected as unsupported any more.
fn validate_effects(
    ruleset: &RulesetDefinition,
    card_type: &CardType,
    card: &CardDraft,
    at: &DefinitionPath,
) -> Result<Vec<CardEffect>, CatalogError> {
    if card.effects.is_empty() {
        return Ok(Vec::new());
    }
    let list = at.clone().key("effects");
    if !card_type.allows_effects() {
        return fail(list, CatalogErrorKind::EffectsNotAllowed);
    }
    let scope = SelfScope::new(ruleset, card_type.id());
    let mut effects = Vec::with_capacity(card.effects.len());
    for (index, draft) in card.effects.iter().enumerate() {
        let at = list.clone().index(index);
        let effect = validate_card_effect(ruleset, card_type, &scope, draft, &effects, &at)?;
        effects.push(effect);
    }
    Ok(effects)
}

/// A Card Effect is triggered (`on`, `if`, `do`), continuous (`while`, `modify`), activated
/// (`activated`) or named (`named`). An element with keys of two shapes is mixed; one with none of
/// `on`, `while`, `activated` and `named` has no shape. `earlier` are the effects of the card
/// before this one.
fn validate_card_effect(
    ruleset: &RulesetDefinition,
    card_type: &CardType,
    scope: &SelfScope<'_>,
    draft: &CardEffectDraft,
    earlier: &[CardEffect],
    at: &DefinitionPath,
) -> Result<CardEffect, CatalogError> {
    let triggered_keys = draft.on.is_some() || draft.condition.is_some() || draft.body.is_some();
    let continuous_keys =
        draft.while_condition.is_some() || draft.modify.is_some() || draft.scope.is_some();
    let activated_keys = draft.activated.is_some();
    let shapes = [
        triggered_keys,
        continuous_keys,
        activated_keys,
        draft.named.is_some(),
    ];
    if shapes.iter().filter(|present| **present).count() > 1 {
        return fail(at.clone(), CatalogErrorKind::MixedCardEffectShapes);
    }
    if let Some(activated) = &draft.activated {
        validate_activated(ruleset, card_type, activated, at).map(CardEffect::Activated)
    } else if let Some(matcher) = &draft.on {
        validate_triggered(ruleset, scope, draft, matcher, at).map(CardEffect::Triggered)
    } else if let Some(condition) = &draft.while_condition {
        validate_continuous(ruleset, card_type, scope, condition, draft, at)
            .map(CardEffect::Continuous)
    } else if let Some(named) = &draft.named {
        validate_named(ruleset, scope, named, earlier, at).map(CardEffect::Named)
    } else {
        fail(at.clone(), CatalogErrorKind::MissingCardEffectShape)
    }
}

/// `activated`: its `params`, then its `if`, its `cost` and its `do` (ADR-0038, ADR-0051). The `if`
/// and the `cost` see only `self`; the `do` sees `self` and the params. No Choice is allowed. The
/// `do` is checked as a triggered one is, and likewise cannot end the Turn.
fn validate_activated(
    ruleset: &RulesetDefinition,
    card_type: &CardType,
    draft: &ActivatedDraft,
    at: &DefinitionPath,
) -> Result<ActivatedCardEffect, CatalogError> {
    let scope = SelfScope::for_ability(ruleset, card_type.id());
    let activated = at.clone().key("activated");
    let params = SelfScope::check_ability_params(&draft.params, &activated.clone().key("params"))
        .map_err(invalid)?;
    let condition = draft
        .condition
        .as_ref()
        .map(|condition| scope.check_condition(condition, activated.clone().key("if")))
        .transpose()
        .map_err(invalid)?;
    let costs = scope
        .check_costs(&draft.cost, activated.clone().key("cost"))
        .map_err(invalid)?;
    let do_path = activated.key("do");
    let body = match &draft.body {
        None => return fail(do_path, CatalogErrorKind::MissingDo),
        Some(body) if body.is_empty() => return fail(do_path, CatalogErrorKind::EmptyDo),
        Some(body) => body,
    };
    let names: Vec<ParamName> = params.iter().map(|(name, _)| name.clone()).collect();
    let checked = scope
        .with_ability_params(&names)
        .check_effects(body, do_path.clone())
        .map_err(invalid)?;
    if let Some((leaving, kind)) = find_phase_leaving(body, &do_path) {
        return fail(leaving, kind);
    }
    Ok(ActivatedCardEffect {
        condition,
        params: params
            .into_iter()
            .map(|(name, from_item_below)| AbilityParam {
                name,
                from_item_below,
            })
            .collect(),
        costs,
        body: checked,
    })
}

/// `named`: its `name`, a declared one that the card does not have yet, then its `do`, checked as a
/// triggered one is (ADR-0090).
fn validate_named(
    ruleset: &RulesetDefinition,
    scope: &SelfScope<'_>,
    draft: &NamedDraft,
    earlier: &[CardEffect],
    at: &DefinitionPath,
) -> Result<NamedCardEffect, CatalogError> {
    let named = at.clone().key("named");
    let name_path = named.clone().key("name");
    let Some(name) = ruleset
        .named_effects()
        .iter()
        .find(|name| name.as_str() == draft.name)
    else {
        return fail(
            name_path,
            CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::NamedEffect,
                id: draft.name.clone(),
            },
        );
    };
    let taken = earlier
        .iter()
        .any(|effect| matches!(effect, CardEffect::Named(other) if other.name() == name));
    if taken {
        return fail(
            name_path,
            CatalogErrorKind::DuplicateNamedEffect { name: name.clone() },
        );
    }
    let body = validate_do(scope, draft.body.as_deref(), named.key("do"))?;
    Ok(NamedCardEffect {
        name: name.clone(),
        body,
    })
}

/// The `do` of a triggered or a named Card Effect: there, not empty, checked in `scope`, and
/// leaving no phase.
fn validate_do(
    scope: &SelfScope<'_>,
    body: Option<&[EffectDraft]>,
    do_path: DefinitionPath,
) -> Result<Vec<Effect>, CatalogError> {
    let body = match body {
        None => return fail(do_path, CatalogErrorKind::MissingDo),
        Some([]) => return fail(do_path, CatalogErrorKind::EmptyDo),
        Some(body) => body,
    };
    let checked = scope
        .check_effects(body, do_path.clone())
        .map_err(invalid)?;
    if let Some((leaving, kind)) = find_phase_leaving(body, &do_path) {
        return fail(leaving, kind);
    }
    Ok(checked)
}

/// A `pushed` matcher at `at`: an Action that is pushed, then exactly one of `param`, a param of
/// the Action, and `by`, a relative Player.
fn validate_pushed(
    ruleset: &RulesetDefinition,
    action: &str,
    param: Option<&str>,
    by: Option<&str>,
    at: &DefinitionPath,
) -> Result<TriggerMatcher, CatalogError> {
    let action_id = ActionId::new(action);
    let Some(declared) = ruleset.action(&action_id) else {
        return fail(
            at.clone().key("action"),
            CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::Action,
                id: action.to_string(),
            },
        );
    };
    // An Action is pushed when a window lists it in `opened_by` or in `actions` (ADR-0037); any
    // other never reaches the Stack.
    let pushed = ruleset.windows().iter().any(|window| {
        window.opened_by().contains(&action_id) || window.actions().contains(&action_id)
    });
    if !pushed {
        return fail(
            at.clone().key("action"),
            CatalogErrorKind::TriggerActionNeverPushed {
                action: action.to_string(),
            },
        );
    }
    match (param, by) {
        (Some(param), None) => {
            let param_name = ParamName::new(param);
            if !declared
                .params()
                .iter()
                .any(|declared| declared.name() == &param_name)
            {
                return fail(
                    at.clone().key("param"),
                    CatalogErrorKind::UnknownTriggerParam {
                        action: action.to_string(),
                        param: param.to_string(),
                    },
                );
            }
            Ok(TriggerMatcher::Pushed {
                action: action_id,
                param: param_name,
            })
        }
        (None, Some(by)) => Ok(TriggerMatcher::PushedBy {
            action: action_id,
            by: relative_player(by, at.clone().key("by"))?,
        }),
        _ => fail(at.clone(), CatalogErrorKind::PushedNeedsParamOrBy),
    }
}

/// `controller` or `opponent` at `at`.
fn relative_player(player: &str, at: DefinitionPath) -> Result<RelativePlayer, CatalogError> {
    match player {
        "controller" => Ok(RelativePlayer::Controller),
        "opponent" => Ok(RelativePlayer::Opponent),
        other => fail(
            at,
            CatalogErrorKind::InvalidCardEffect {
                error: Box::new(DefinitionErrorKind::UnknownPlayerSelector {
                    selector: other.to_string(),
                }),
            },
        ),
    }
}

/// `on`, then `if`, then `do`.
fn validate_triggered(
    ruleset: &RulesetDefinition,
    scope: &SelfScope<'_>,
    draft: &CardEffectDraft,
    matcher: &TriggerMatcherDraft,
    at: &DefinitionPath,
) -> Result<TriggeredCardEffect, CatalogError> {
    let on = at.clone().key("on");
    let matcher = match matcher {
        TriggerMatcherDraft::Enter(zone) => {
            let zone_id = ZoneId::new(zone);
            if ruleset.zone(&zone_id).is_none() {
                return fail(
                    on.key("enter"),
                    CatalogErrorKind::DanglingReference {
                        target: ReferenceTarget::Zone,
                        id: zone.clone(),
                    },
                );
            }
            TriggerMatcher::Enter(zone_id)
        }
        TriggerMatcherDraft::Moved { from, to } => {
            let at = on.key("moved");
            let declared = |key: &str, id: &String| {
                let zone_id = ZoneId::new(id);
                if ruleset.zone(&zone_id).is_none() {
                    return fail(
                        at.clone().key(key),
                        CatalogErrorKind::DanglingReference {
                            target: ReferenceTarget::Zone,
                            id: id.clone(),
                        },
                    );
                }
                Ok(zone_id)
            };
            TriggerMatcher::Moved {
                from: declared("from", from)?,
                to: declared("to", to)?,
            }
        }
        TriggerMatcherDraft::Pushed { action, param, by } => validate_pushed(
            ruleset,
            action,
            param.as_deref(),
            by.as_deref(),
            &on.key("pushed"),
        )?,
        TriggerMatcherDraft::Moment { id, player } => {
            let at = on.key("moment");
            let Some(moment) = ruleset
                .moments()
                .iter()
                .find(|moment| moment.as_str() == id)
            else {
                return fail(
                    at.key("id"),
                    CatalogErrorKind::DanglingReference {
                        target: ReferenceTarget::Moment,
                        id: id.clone(),
                    },
                );
            };
            TriggerMatcher::Moment {
                moment: moment.clone(),
                player: player
                    .as_deref()
                    .map(|player| relative_player(player, at.key("player")))
                    .transpose()?,
            }
        }
        TriggerMatcherDraft::Rebound { param } => {
            let param_name = ParamName::new(param);
            let opens_with_param = ruleset
                .windows()
                .iter()
                .flat_map(|window| window.opened_by())
                .filter_map(|id| ruleset.action(id))
                .any(|action| {
                    action
                        .params()
                        .iter()
                        .any(|declared| declared.name() == &param_name)
                });
            if !opens_with_param {
                return fail(
                    on.key("rebound").key("param"),
                    CatalogErrorKind::ReboundParamNotInOpener {
                        param: param.clone(),
                    },
                );
            }
            TriggerMatcher::Rebound { param: param_name }
        }
        TriggerMatcherDraft::TurnStart => TriggerMatcher::TurnStart,
        TriggerMatcherDraft::TurnedFaceUp => TriggerMatcher::TurnedFaceUp,
        TriggerMatcherDraft::Other(key) => {
            return fail(
                on,
                CatalogErrorKind::UnknownTriggerMatcher {
                    matcher: key.clone(),
                },
            )
        }
    };

    let condition = draft
        .condition
        .as_ref()
        .map(|condition| scope.check_condition(condition, at.clone().key("if")))
        .transpose()
        .map_err(invalid)?;

    let body = validate_do(scope, draft.body.as_deref(), at.clone().key("do"))?;

    Ok(TriggeredCardEffect {
        matcher,
        condition,
        body,
    })
}

/// `while`, then `scope`, then `modify`: a declared int field of the card type the modifier reaches,
/// which is the scope's card type when there is a `scope` and the carrying card's otherwise.
fn validate_continuous(
    ruleset: &RulesetDefinition,
    card_type: &CardType,
    scope: &SelfScope<'_>,
    condition: &ExpressionDraft,
    draft: &CardEffectDraft,
    at: &DefinitionPath,
) -> Result<ContinuousCardEffect, CatalogError> {
    let condition = scope
        .check_condition(condition, at.clone().key("while"))
        .map_err(invalid)?;
    // The field is read on the cards the modifier reaches, so it is checked against their card type:
    // the scope's when there is a scope, the carrying card's otherwise.
    let (modifier_scope, target_type) = match &draft.scope {
        None => (None, card_type),
        Some(scope_draft) => {
            let (modifier_scope, scope_type) =
                validate_scope(ruleset, scope_draft, &at.clone().key("scope"))?;
            (Some(modifier_scope), scope_type)
        }
    };
    let Some(modify) = &draft.modify else {
        return fail(at.clone().key("modify"), CatalogErrorKind::MissingModify);
    };
    let field_path = at.clone().key("modify").key("field");
    let Some(schema) = target_type
        .fields()
        .iter()
        .find(|schema| schema.name().as_str() == modify.field)
    else {
        return fail(
            field_path,
            CatalogErrorKind::UnknownModifyField {
                field: modify.field.clone(),
            },
        );
    };
    if schema.field_type() != FieldType::Int {
        return fail(
            field_path,
            CatalogErrorKind::ModifyFieldNotInt {
                field: modify.field.clone(),
                found: schema.field_type(),
            },
        );
    }
    Ok(ContinuousCardEffect {
        condition,
        scope: modifier_scope,
        modify: FieldModifier {
            field: schema.name().clone(),
            amount: modify.amount,
        },
    })
}

/// `scope`: the zone and the card type must be declared, then the owner is `opponent` or absent,
/// then the `where` is a bool expression of `target` (ADR-0101).
fn validate_scope<'a>(
    ruleset: &'a RulesetDefinition,
    draft: &ScopeDraft,
    at: &DefinitionPath,
) -> Result<(ModifierScope, &'a CardType), CatalogError> {
    let zone = ZoneId::new(&draft.zone);
    if ruleset.zone(&zone).is_none() {
        return fail(
            at.clone().key("zone"),
            CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: draft.zone.clone(),
            },
        );
    }
    let card_type = CardTypeId::new(&draft.card_type);
    let Some(scope_type) = ruleset.card_type(&card_type) else {
        return fail(
            at.clone().key("card_type"),
            CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::CardType,
                id: draft.card_type.clone(),
            },
        );
    };
    let owner = match draft.owner.as_deref() {
        None => ScopeOwner::Controller,
        Some("opponent") => ScopeOwner::Opponent,
        Some(other) => {
            return Err(invalid(DefinitionError {
                path: at.clone().key("owner"),
                kind: DefinitionErrorKind::UnknownOwner {
                    owner: other.to_string(),
                },
            }))
        }
    };
    let condition = match &draft.condition {
        None => None,
        Some(condition) => Some(
            SelfScope::for_modifier_scope(ruleset, &card_type)
                .check_condition(condition, at.clone().key("where"))
                .map_err(invalid)?,
        ),
    };
    let modifier_scope = ModifierScope {
        zone,
        card_type,
        owner,
        include_self: draft.include_self.unwrap_or(false),
        condition,
    };
    Ok((modifier_scope, scope_type))
}

/// The path of the first `end_turn` or `advance_phase` in `effects`, in order, `then` before
/// `else`, with the error it is: a Card Effect leaves no phase and ends no Turn.
fn find_phase_leaving(
    effects: &[EffectDraft],
    list: &DefinitionPath,
) -> Option<(DefinitionPath, CatalogErrorKind)> {
    for (index, effect) in effects.iter().enumerate() {
        let at = list.clone().index(index);
        match effect {
            EffectDraft::EndTurn => return Some((at, CatalogErrorKind::EndTurnInCardEffect)),
            EffectDraft::AdvancePhase => {
                return Some((at, CatalogErrorKind::AdvancePhaseInCardEffect))
            }
            EffectDraft::If {
                then, otherwise, ..
            } => {
                if let Some(found) = find_phase_leaving(then, &at.clone().key("then")) {
                    return Some(found);
                }
                if let Some(found) = find_phase_leaving(otherwise, &at.key("else")) {
                    return Some(found);
                }
            }
            EffectDraft::ChooseOne { options, .. } => {
                let list = at.key("choose_one").key("options");
                for (position, option) in options.iter().enumerate() {
                    if let Some(found) = find_phase_leaving(option, &list.clone().index(position)) {
                        return Some(found);
                    }
                }
            }
            EffectDraft::ChooseCard { .. }
            | EffectDraft::Moment { .. }
            | EffectDraft::Move { .. }
            | EffectDraft::Turn { .. }
            | EffectDraft::Rebind { .. }
            | EffectDraft::SetState { .. }
            | EffectDraft::AddState { .. }
            | EffectDraft::SetPlayerState { .. }
            | EffectDraft::AddPlayerState { .. }
            | EffectDraft::MalformedStateTarget { .. }
            | EffectDraft::Draw { .. }
            | EffectDraft::Lasting { .. }
            | EffectDraft::EndLasting { .. }
            | EffectDraft::UseEffect { .. } => {}
        }
    }
    None
}

/// An error of the expression and effect checking, wrapped with the path it already has.
fn invalid(error: DefinitionError) -> CatalogError {
    CatalogError {
        path: error.path,
        kind: CatalogErrorKind::InvalidCardEffect {
            error: Box::new(error.kind),
        },
    }
}
