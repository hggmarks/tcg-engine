//! Semantic validation of a [`RulesetDraft`], in the order documented on the module.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use super::draft::{
    ActionDraft, AutomaticStepDraft, CardTypeDraft, ConditionDraft, CostDraft, DeckInputDraft,
    DrawnStateDraft, EffectDraft, EffectsDraft, EnumDraft, ExpressionDraft, FieldTypeDraft,
    InitializerDraft, InstanceStateDraft, LastingChangeDraft, ParamAlternativeDraft,
    ParamCardsDraft, ParamDraft, PhaseDraft, PlayerStateDraft, RulesetDraft, SetupCountDraft,
    SetupStepDraft, TurnDraft, WinConditionDraft, WinConditionWhenDraft, WindowDraft,
};
use super::error::{DefinitionError, DefinitionErrorKind, ReferenceTarget};
use super::expression::{
    check_amount, check_condition, check_draw_count, check_duration, check_literal_amount,
    check_named_effect, check_prohibition, check_setup_count, check_tap_count, check_two_players,
    fail, find_player_state, params_read, reads_player_state, validate_card_ref, validate_target,
    Refs, Scope, ScopedParam, PLAYER,
};
use super::model::{
    ActionDefinition, ActionId, AutomaticStep, CardRef, CardType, CardTypeId, Condition, Cost,
    Decider, DeckInput, DeckInputId, DrawnState, DurationId, Effect, EffectPlayer, EndLasting,
    EnumDefinition, EnumId, EnumSetSchema, EnumValue, Expression, Face, FieldName, FieldSchema,
    FieldType, FieldValue, Initializer, InstanceStateSchema, LastingChange, Loser, Meta, MomentId,
    NamedEffectId, Param, ParamAlternative, ParamName, ParamOwner, Parameters, Phase, PhaseId,
    PhaseKind, PlayerCount, PlayerPosition, PlayerSelector, PlayerStateId, PlayerStateSchema,
    Position, ProhibitionId, RulesetDefinition, RulesetId, RulesetVersion, SetupCount, SetupStep,
    SharedValue, StateName, TurnStructure, Visibility, WinCondition, WinConditionId,
    WinConditionWhen, Window, WindowId, Zone, ZoneId,
};
use crate::definition_path::DefinitionPath;
use crate::id::is_valid_id;

/// Rejects an id that breaks the identifier grammar. `key` is the key that holds the id in the
/// element at `index` of `list`.
fn check_id(
    list: &DefinitionPath,
    index: usize,
    key: &'static str,
    id: &str,
) -> Result<(), DefinitionError> {
    if is_valid_id(id) {
        Ok(())
    } else {
        fail(
            list.clone().index(index).key(key),
            DefinitionErrorKind::InvalidId { id: id.to_string() },
        )
    }
}

/// Rejects a field or an instance state named `face`, which `<card>.face` reads (ADR-0047). `at`
/// is the path an `InvalidId` of the name would have.
fn check_not_reserved_name(name: &str, at: DefinitionPath) -> Result<(), DefinitionError> {
    if name == "face" {
        fail(
            at,
            DefinitionErrorKind::ReservedName {
                name: name.to_string(),
            },
        )
    } else {
        Ok(())
    }
}

/// Rejects a card type id or a param name that the format keeps (ADR-0041). `at` is the path an
/// `InvalidId` of it would have.
fn check_not_reserved(id: &str, at: DefinitionPath) -> Result<(), DefinitionError> {
    if id == PLAYER {
        fail(at, DefinitionErrorKind::ReservedId { id: id.to_string() })
    } else {
        Ok(())
    }
}

/// What the actions and the Card Effects of a ruleset are validated against besides their own
/// params: the zones, the card types, the Player-State Schemas and the number of Players.
#[derive(Clone, Copy)]
struct Universe<'a> {
    zones: &'a [Zone],
    enums: &'a [EnumDefinition],
    card_types: &'a [CardType],
    player_state: &'a [PlayerStateSchema],
    durations: &'a [DurationId],
    prohibitions: &'a [ProhibitionId],
    named_effects: &'a [NamedEffectId],
    moments: &'a [MomentId],
    players: u32,
    scope: Scope,
}

impl<'a> Universe<'a> {
    fn refs(
        &self,
        params: Vec<ScopedParam>,
        missing: ReferenceTarget,
        has_self: bool,
        choices: bool,
    ) -> Refs<'a> {
        Refs {
            zones: self.zones,
            enums: self.enums,
            card_types: self.card_types,
            player_state: self.player_state,
            durations: self.durations,
            prohibitions: self.prohibitions,
            named_effects: self.named_effects,
            moments: self.moments,
            nested: false,
            players: self.players,
            scope: self.scope,
            params,
            missing,
            has_self,
            choices,
            in_on_fizzle: false,
        }
    }
}

/// A list of ids at `list`, such as `durations` (ADR-0086): each a valid id and none repeated, in
/// declared order.
fn validate_id_list(ids: &[String], list: DefinitionPath) -> Result<Vec<&str>, DefinitionError> {
    let mut seen = Seen::new(list.clone());
    for (index, id) in ids.iter().enumerate() {
        if !is_valid_id(id) {
            return fail(
                list.index(index),
                DefinitionErrorKind::InvalidId { id: id.clone() },
            );
        }
        seen.insert(id, index)?;
    }
    Ok(ids.iter().map(String::as_str).collect())
}

/// Ids seen so far in one list, to reject a repeated id with the position of its first use.
struct Seen<'a> {
    list: DefinitionPath,
    positions: BTreeMap<&'a str, usize>,
}

impl<'a> Seen<'a> {
    fn new(list: DefinitionPath) -> Self {
        Self {
            list,
            positions: BTreeMap::new(),
        }
    }

    fn insert(&mut self, id: &'a str, index: usize) -> Result<(), DefinitionError> {
        match self.positions.get(id) {
            Some(&first) => fail(
                self.list.clone().index(index),
                DefinitionErrorKind::DuplicateId {
                    id: id.to_string(),
                    first: self.list.clone().index(first),
                },
            ),
            None => {
                self.positions.insert(id, index);
                Ok(())
            }
        }
    }
}

fn supported(
    field_type: FieldTypeDraft,
    path: DefinitionPath,
) -> Result<FieldType, DefinitionError> {
    match field_type {
        FieldTypeDraft::Int => Ok(FieldType::Int),
        FieldTypeDraft::Bool => Ok(FieldType::Bool),
        FieldTypeDraft::Text => Ok(FieldType::Text),
        FieldTypeDraft::Enum | FieldTypeDraft::EnumSet => fail(
            path.key("type"),
            DefinitionErrorKind::UnsupportedFieldType { field_type },
        ),
    }
}

/// The Enums, in declared order. Per enum: its id against the grammar, then against the earlier
/// ones, then at least one value, then each value against the grammar and the earlier ones
/// (ADR-0101).
fn validate_enums(enums: &[EnumDraft]) -> Result<Vec<EnumDefinition>, DefinitionError> {
    let list = DefinitionPath::root().key("enums");
    let mut seen = Seen::new(list.clone());
    let mut valid = Vec::with_capacity(enums.len());
    for (index, declared) in enums.iter().enumerate() {
        check_id(&list, index, "id", &declared.id)?;
        seen.insert(&declared.id, index)?;
        let values = list.clone().id(&declared.id).key("values");
        if declared.values.is_empty() {
            return fail(values, DefinitionErrorKind::EnumWithoutValues);
        }
        valid.push(EnumDefinition {
            id: EnumId::new(&declared.id),
            values: validate_id_list(&declared.values, values)?
                .into_iter()
                .map(EnumValue::new)
                .collect(),
        });
    }
    Ok(valid)
}

pub(super) fn validate(draft: RulesetDraft) -> Result<RulesetDefinition, DefinitionError> {
    let RulesetDraft {
        meta,
        parameters,
        zones,
        enums,
        card_types,
        player_state,
        inputs,
        setup,
        actions,
        windows,
        turn,
        win_conditions,
        effects,
        durations,
        prohibitions,
        named_effects,
        moments,
    } = draft;

    if !is_valid_id(&meta.id) {
        return fail(
            DefinitionPath::root().key("meta").key("id"),
            DefinitionErrorKind::InvalidId { id: meta.id },
        );
    }

    let parameters_path = DefinitionPath::root().key("parameters");
    let Some(players) = NonZeroU32::new(parameters.players) else {
        return fail(
            parameters_path.key("players"),
            DefinitionErrorKind::InvalidPlayerCount { players: 0 },
        );
    };
    if parameters.starting_player >= parameters.players {
        return fail(
            parameters_path.key("starting_player"),
            DefinitionErrorKind::InvalidStartingPlayer {
                starting_player: parameters.starting_player,
                players: parameters.players,
            },
        );
    }

    let zones_path = DefinitionPath::root().key("zones");
    let mut seen = Seen::new(zones_path.clone());
    let mut valid_zones = Vec::with_capacity(zones.len());
    for (index, zone) in zones.iter().enumerate() {
        check_id(&zones_path, index, "id", &zone.id)?;
        seen.insert(&zone.id, index)?;
        valid_zones.push(Zone {
            id: ZoneId::new(&zone.id),
            visibility: zone.visibility,
            ordered: zone.ordered,
        });
    }

    let valid_enums = validate_enums(&enums)?;

    let card_types_path = DefinitionPath::root().key("card_types");
    let mut seen = Seen::new(card_types_path.clone());
    let mut valid_card_types = Vec::with_capacity(card_types.len());
    for (index, card_type) in card_types.iter().enumerate() {
        check_id(&card_types_path, index, "id", &card_type.id)?;
        check_not_reserved(
            &card_type.id,
            card_types_path.clone().index(index).key("id"),
        )?;
        seen.insert(&card_type.id, index)?;
        valid_card_types.push(validate_card_type(card_type, &valid_enums)?);
    }

    let valid_player_state = validate_player_state(&player_state)?;
    let valid_durations = validate_id_list(&durations, DefinitionPath::root().key("durations"))?
        .into_iter()
        .map(DurationId::new)
        .collect::<Vec<_>>();
    let valid_prohibitions =
        validate_id_list(&prohibitions, DefinitionPath::root().key("prohibitions"))?
            .into_iter()
            .map(ProhibitionId::new)
            .collect::<Vec<_>>();
    let valid_named_effects =
        validate_id_list(&named_effects, DefinitionPath::root().key("named_effects"))?
            .into_iter()
            .map(NamedEffectId::new)
            .collect::<Vec<_>>();
    let valid_moments = validate_id_list(&moments, DefinitionPath::root().key("moments"))?
        .into_iter()
        .map(MomentId::new)
        .collect::<Vec<_>>();

    let inputs_path = DefinitionPath::root().key("inputs");
    let mut seen = Seen::new(inputs_path.clone());
    let mut valid_inputs = Vec::with_capacity(inputs.len());
    for (index, input) in inputs.iter().enumerate() {
        check_id(&inputs_path, index, "id", &input.id)?;
        seen.insert(&input.id, index)?;
        valid_inputs.push(validate_input(input, &valid_zones, &valid_card_types)?);
    }
    validate_shares(&inputs, &mut valid_inputs, &valid_card_types)?;

    let setup_path = DefinitionPath::root().key("setup");
    let mut valid_setup = Vec::with_capacity(setup.len());
    for (index, step) in setup.iter().enumerate() {
        valid_setup.push(validate_step(
            step,
            &valid_zones,
            &valid_card_types,
            &valid_inputs,
            &valid_player_state,
            setup_path.clone().index(index),
        )?);
    }

    let actions_path = DefinitionPath::root().key("actions");
    let mut seen = Seen::new(actions_path.clone());
    let mut valid_actions = Vec::with_capacity(actions.len());
    for (index, action) in actions.iter().enumerate() {
        check_id(&actions_path, index, "id", &action.id)?;
        seen.insert(&action.id, index)?;
        let universe = Universe {
            zones: &valid_zones,
            enums: &valid_enums,
            card_types: &valid_card_types,
            durations: &valid_durations,
            prohibitions: &valid_prohibitions,
            named_effects: &valid_named_effects,
            moments: &valid_moments,
            player_state: &valid_player_state,
            players: players.get(),
            scope: Scope::Action,
        };
        valid_actions.push(validate_action(action, &universe)?);
    }

    let valid_windows = validate_windows(
        &windows,
        &actions,
        &valid_actions,
        &valid_zones,
        players.get(),
    )?;

    let valid_turn = match &turn {
        Some(turn) => {
            let context = Context {
                zones: &valid_zones,
                card_types: &valid_card_types,
                player_state: &valid_player_state,
                actions: &valid_actions,
                durations: &valid_durations,
                prohibitions: &valid_prohibitions,
                moments: &valid_moments,
                nested: false,
                players: players.get(),
            };
            Some(validate_turn(turn, &context)?)
        }
        None => None,
    };

    // Every action is listed by a phase or by a window's `actions`; without a `turn` no phase lists
    // anything (ADR-0027, ADR-0037). Being in a window's `opened_by` lists nothing.
    for action in &valid_actions {
        let listed = valid_turn.as_ref().is_some_and(|turn| {
            turn.phases.iter().any(|phase| match &phase.kind {
                PhaseKind::Actions(ids) => ids.contains(&action.id),
                PhaseKind::Automatic(_) => false,
            })
        }) || valid_windows
            .iter()
            .any(|window| window.actions.contains(&action.id));
        if !listed {
            return fail(
                actions_path.clone().id(action.id.as_str()),
                DefinitionErrorKind::UnlistedAction,
            );
        }
    }

    if let Some(turn) = &valid_turn {
        check_rebinds_outside_phases(&valid_actions, turn)?;
    }

    let win_conditions_path = DefinitionPath::root().key("win_conditions");
    let mut seen = Seen::new(win_conditions_path.clone());
    let mut valid_win_conditions = Vec::with_capacity(win_conditions.len());
    for (index, condition) in win_conditions.iter().enumerate() {
        check_id(&win_conditions_path, index, "id", &condition.id)?;
        seen.insert(&condition.id, index)?;
        valid_win_conditions.push(validate_win_condition(
            condition,
            &Universe {
                zones: &valid_zones,
                enums: &valid_enums,
                card_types: &valid_card_types,
                durations: &valid_durations,
                prohibitions: &valid_prohibitions,
                named_effects: &valid_named_effects,
                moments: &valid_moments,
                player_state: &valid_player_state,
                players: players.get(),
                scope: Scope::WinCondition,
            },
        )?);
    }

    let effects_active_zones = match &effects {
        Some(effects) => validate_active_zones(effects, &valid_zones)?,
        None => Vec::new(),
    };
    let triggers_lost_when_moved = effects
        .as_ref()
        .is_some_and(|effects| effects.lost_when_moved);

    // A window or an action phase that allows abilities in a ruleset where no Card Effect is ever
    // active could never do anything (ADR-0038, ADR-0076). The windows are checked first, then the
    // phases, each the first of its kind in declared order.
    let ability_places = valid_windows
        .iter()
        .find(|window| window.abilities)
        .map(|window| {
            DefinitionPath::root()
                .key("windows")
                .id(window.id.as_str())
                .key("abilities")
        })
        .into_iter()
        .chain(
            valid_turn
                .iter()
                .flat_map(|turn| turn.phases.iter())
                .find(|phase| phase.abilities)
                .map(|phase| {
                    DefinitionPath::root()
                        .key("turn")
                        .key("phases")
                        .id(phase.id.as_str())
                        .key("abilities")
                }),
        );
    for at in ability_places {
        if effects_active_zones.is_empty() {
            return fail(at, DefinitionErrorKind::AbilitiesWithoutActiveZone);
        }
        // The card of an ability is bound in an Active Zone and the Stack is public (ADR-0038):
        // every Active Zone is public, and the first that is not, in the declared order, is named
        // (ADR-0075).
        for active in &effects_active_zones {
            let public = valid_zones
                .iter()
                .any(|zone| &zone.id == active && zone.visibility == Visibility::Public);
            if !public {
                return fail(
                    at,
                    DefinitionErrorKind::AbilitiesActiveZoneNotPublic {
                        zone: active.as_str().to_string(),
                    },
                );
            }
        }
    }

    Ok(RulesetDefinition {
        meta: Meta {
            id: RulesetId::new(meta.id),
            version: RulesetVersion(meta.version),
            content_hash: meta.content_hash,
        },
        parameters: Parameters {
            player_count: PlayerCount(players),
            starting_player: PlayerPosition(parameters.starting_player),
        },
        zones: valid_zones,
        enums: valid_enums,
        card_types: valid_card_types,
        player_state: valid_player_state,
        deck_inputs: valid_inputs,
        setup: valid_setup,
        actions: valid_actions,
        windows: valid_windows,
        turn: valid_turn,
        win_conditions: valid_win_conditions,
        effects_active_zones,
        triggers_lost_when_moved,
        durations: valid_durations,
        prohibitions: valid_prohibitions,
        named_effects: valid_named_effects,
        moments: valid_moments,
    })
}

/// The Active Zones of the `effects` block (ADR-0024, ADR-0075): exactly one of the two forms, each
/// zone declared and none repeated, in the order the block gives them.
fn validate_active_zones(
    effects: &EffectsDraft,
    zones: &[Zone],
) -> Result<Vec<ZoneId>, DefinitionError> {
    let block = DefinitionPath::root().key("effects");
    match (&effects.active_zone, &effects.active_zones) {
        (Some(_), Some(_)) => fail(block, DefinitionErrorKind::ActiveZoneFormsBoth),
        (None, None) => fail(block, DefinitionErrorKind::ActiveZoneMissing),
        (Some(zone), None) => {
            validate_zone_reference(zone, zones, block.key("active_zone")).map(|zone| vec![zone])
        }
        (None, Some(list)) => {
            let at = block.key("active_zones");
            if list.is_empty() {
                return fail(at, DefinitionErrorKind::ActiveZonesEmpty);
            }
            let mut valid: Vec<ZoneId> = Vec::with_capacity(list.len());
            for (index, id) in list.iter().enumerate() {
                let zone = validate_zone_reference(id, zones, at.clone().index(index))?;
                if valid.contains(&zone) {
                    return fail(
                        at.index(index),
                        DefinitionErrorKind::ActiveZoneRepeated { zone: id.clone() },
                    );
                }
                valid.push(zone);
            }
            Ok(valid)
        }
    }
}

/// What the steps of a turn are validated against.
#[derive(Clone, Copy)]
struct Context<'a> {
    zones: &'a [Zone],
    card_types: &'a [CardType],
    player_state: &'a [PlayerStateSchema],
    actions: &'a [ActionDefinition],
    durations: &'a [DurationId],
    prohibitions: &'a [ProhibitionId],
    moments: &'a [MomentId],
    /// Whether the steps are those of a branch of an `if`, where no `moment` stands (ADR-0096).
    nested: bool,
    players: u32,
}

/// A `moment` at the `moment` key `at`: it must be declared.
fn check_moment(
    moment: &str,
    moments: &[MomentId],
    at: DefinitionPath,
) -> Result<MomentId, DefinitionError> {
    match moments.iter().find(|declared| declared.as_str() == moment) {
        Some(declared) => Ok(declared.clone()),
        None => fail(
            at,
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Moment,
                id: moment.to_string(),
            },
        ),
    }
}

/// The `moment` effect or cost at `at`, the `moment` key: never in a Card Effect, never inside an
/// `if` or an option (ADR-0096).
fn check_moment_of_list(
    moment: &str,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<MomentId, DefinitionError> {
    if matches!(refs.scope, Scope::CardEffect) {
        return fail(at, DefinitionErrorKind::MomentInCardEffect);
    }
    if refs.nested {
        return fail(at, DefinitionErrorKind::MomentNotTopLevel);
    }
    check_moment(moment, refs.moments, at)
}

fn validate_win_condition(
    condition: &WinConditionDraft,
    universe: &Universe<'_>,
) -> Result<WinCondition, DefinitionError> {
    let (zones, card_types) = (universe.zones, universe.card_types);
    let at = DefinitionPath::root()
        .key("win_conditions")
        .id(&condition.id);
    let when_at = at.clone().key("when");
    let when = match &condition.when {
        WinConditionWhenDraft::Expression(draft) => {
            // Every card type is a name a ref may start with, and takes only itself.
            let refs = universe.refs(
                card_types
                    .iter()
                    .map(|card_type| ScopedParam {
                        name: ParamName::new(card_type.id.as_str()),
                        types: vec![card_type.id.clone()],
                    })
                    .collect(),
                ReferenceTarget::CardType,
                false,
                false,
            );
            let condition = check_condition(draft, &refs, when_at.clone())?;
            let reads_players = reads_player_state(&condition);
            match (params_read(&condition).as_slice(), reads_players) {
                // Only Player state: judged for each Player on their own state (ADR-0041).
                ([], true) => WinConditionWhen::PlayerState(condition),
                // Both a Subject and Player state.
                ([_, ..], true) => {
                    return fail(when_at, DefinitionErrorKind::MixedWinConditionSubject)
                }
                ([subject], false) => WinConditionWhen::Expression {
                    subject: CardTypeId::new(subject.as_str()),
                    condition,
                },
                (other, false) => {
                    return fail(
                        when_at,
                        DefinitionErrorKind::InvalidSubjectCount { found: other.len() },
                    )
                }
            }
        }
        WinConditionWhenDraft::DrawFromEmpty { zone } => WinConditionWhen::DrawFromEmpty(
            validate_zone_reference(zone, zones, when_at.key("draw_from_empty"))?,
        ),
        WinConditionWhenDraft::ZoneEmpty { zone } => WinConditionWhen::ZoneEmpty(
            validate_zone_reference(zone, zones, when_at.key("zone_empty"))?,
        ),
    };
    let loser = match condition.loser.as_str() {
        "owner" => Loser::Owner,
        other => {
            return fail(
                at.key("loser"),
                DefinitionErrorKind::UnknownLoser {
                    loser: other.to_string(),
                },
            )
        }
    };
    Ok(WinCondition {
        id: WinConditionId::new(&condition.id),
        when,
        loser,
    })
}

/// An action: its params, then its cost, then its effects, then its `on_fizzle`, each in
/// declaration order. The `on_fizzle` runs when a card a param bound has left, so no param is in
/// its scope (ADR-0088).
fn validate_action(
    action: &ActionDraft,
    universe: &Universe<'_>,
) -> Result<ActionDefinition, DefinitionError> {
    let at = DefinitionPath::root().key("actions").id(&action.id);

    let params_path = at.clone().key("params");
    let mut seen = Seen::new(params_path.clone());
    let mut params = Vec::with_capacity(action.params.len());
    // The params declared so far, which a `where` may read.
    let mut scope: Vec<ScopedParam> = Vec::with_capacity(action.params.len());
    for (index, param) in action.params.iter().enumerate() {
        check_id(&params_path, index, "name", &param.name)?;
        check_not_reserved(&param.name, params_path.clone().index(index).key("name"))?;
        seen.insert(&param.name, index)?;
        let param = validate_param(param, universe, &scope, params_path.clone().id(&param.name))?;
        scope.push(ScopedParam::of_alternatives(
            param.name.clone(),
            &param.alternatives,
        ));
        params.push(param);
    }

    let mut refs = universe.refs(scope, ReferenceTarget::Param, false, false);

    let cost_path = at.clone().key("cost");
    let mut costs = Vec::with_capacity(action.cost.len());
    for (index, cost) in action.cost.iter().enumerate() {
        costs.push(validate_cost(cost, &refs, cost_path.clone().index(index))?);
    }

    // The `effects` of an action may pause for a Choice, unlike its cost (ADR-0090).
    refs.choices = true;
    let effects_path = at.clone().key("effects");
    let effects = validate_effects(&action.effects, &refs, effects_path.clone())?;
    check_opponent_deciders(&effects, &effects_path, universe.players)?;
    // After all the effects were checked, as for a Card Effect (ADR-0022).
    check_phase_leaving_placement(&effects, &effects_path)?;

    let mut refs = universe.refs(Vec::new(), ReferenceTarget::Param, false, false);
    refs.in_on_fizzle = true;
    let on_fizzle_path = at.key("on_fizzle");
    let on_fizzle = validate_effects(&action.on_fizzle, &refs, on_fizzle_path.clone())?;
    check_phase_leaving_placement(&on_fizzle, &on_fizzle_path)?;

    Ok(ActionDefinition {
        id: ActionId::new(&action.id),
        params,
        costs,
        effects,
        on_fizzle,
    })
}

/// `end_turn` and `advance_phase` are only the last top-level effect of an action (ADR-0027,
/// ADR-0042), so an action has at most one effect that leaves its phase: the first one, in document
/// order (depth first, `then` before `else`), that is inside an `if` or followed by another effect
/// is the error, at its own path. `list` is the path of `effects`.
fn check_phase_leaving_placement(
    effects: &[Effect],
    list: &DefinitionPath,
) -> Result<(), DefinitionError> {
    for (index, effect) in effects.iter().enumerate() {
        let at = list.clone().index(index);
        match effect {
            Effect::EndTurn if index.saturating_add(1) != effects.len() => {
                return fail(at, DefinitionErrorKind::EndTurnNotLast)
            }
            Effect::AdvancePhase if index.saturating_add(1) != effects.len() => {
                return fail(at, DefinitionErrorKind::AdvancePhaseNotLast)
            }
            Effect::If {
                then, otherwise, ..
            } => {
                forbid_phase_leaving_in_if(then, &at.clone().key("then"))?;
                forbid_phase_leaving_in_if(otherwise, &at.key("else"))?;
            }
            Effect::ChooseOne { options, .. } => forbid_phase_leaving_in_options(options, &at)?,
            _ => {}
        }
    }
    Ok(())
}

/// The same for the options of an Option Choice of an action (ADR-0090). `at` is the effect.
fn forbid_phase_leaving_in_options(
    options: &[Vec<Effect>],
    at: &DefinitionPath,
) -> Result<(), DefinitionError> {
    let lists = at.clone().key("choose_one").key("options");
    for (position, option) in options.iter().enumerate() {
        forbid_phase_leaving_in_if(option, &lists.clone().index(position))?;
    }
    Ok(())
}

/// Rejects an `end_turn` or an `advance_phase` anywhere in the effects of a branch of an `if` or of
/// an option, at any depth.
fn forbid_phase_leaving_in_if(
    effects: &[Effect],
    list: &DefinitionPath,
) -> Result<(), DefinitionError> {
    for (index, effect) in effects.iter().enumerate() {
        let at = list.clone().index(index);
        match effect {
            Effect::EndTurn => return fail(at, DefinitionErrorKind::EndTurnInIfEffect),
            Effect::AdvancePhase => return fail(at, DefinitionErrorKind::AdvancePhaseInIfEffect),
            Effect::If {
                then, otherwise, ..
            } => {
                forbid_phase_leaving_in_if(then, &at.clone().key("then"))?;
                forbid_phase_leaving_in_if(otherwise, &at.key("else"))?;
            }
            Effect::ChooseOne { options, .. } => forbid_phase_leaving_in_options(options, &at)?,
            _ => {}
        }
    }
    Ok(())
}

/// Whether the action ends the Turn: its effects end with a top-level `end_turn`. Only meaningful
/// once `check_phase_leaving_placement` passed, when that is the only place an `end_turn` can be.
fn ends_the_turn(action: &ActionDefinition) -> bool {
    action.effects.last() == Some(&Effect::EndTurn)
}

/// Whether the action advances the phase: its effects end with a top-level `advance_phase`. Only
/// meaningful once `check_phase_leaving_placement` passed.
fn advances_the_phase(action: &ActionDefinition) -> bool {
    action.effects.last() == Some(&Effect::AdvancePhase)
}

/// The scope of a Card Effect (ADR-0022): the one name `self`, the carrying card, typed as the
/// card's own card type. The seam through which the Card Catalog checks the conditions and the
/// effects of a Card Effect with the machinery of ADR-0015 and ADR-0016.
pub(crate) struct SelfScope<'a> {
    refs: Refs<'a>,
    /// The number of Players of the ruleset: `decider: opponent` is defined for exactly 2.
    players: u32,
}

impl<'a> SelfScope<'a> {
    pub(crate) fn new(definition: &'a RulesetDefinition, card_type: &CardTypeId) -> Self {
        Self::scoped(definition, card_type, true)
    }

    /// The scope of an activated ability (ADR-0038): `self` as in a triggered Card Effect, but no
    /// Choice may stand in its `cost` or its `do`.
    pub(crate) fn for_ability(definition: &'a RulesetDefinition, card_type: &CardTypeId) -> Self {
        Self::scoped(definition, card_type, false)
    }

    /// The scope of the `where` of a Modifier Scope (ADR-0101): the one name `target`, a card of
    /// the scope's card type that the modifier may reach. There is no `self`; a Player is named as
    /// in any Card Effect.
    pub(crate) fn for_modifier_scope(
        definition: &'a RulesetDefinition,
        card_type: &CardTypeId,
    ) -> Self {
        let mut scope = Self::scoped(definition, card_type, false);
        scope.refs.has_self = false;
        scope.refs.params = vec![ScopedParam {
            name: ParamName::new("target"),
            types: vec![card_type.clone()],
        }];
        scope
    }

    fn scoped(definition: &'a RulesetDefinition, card_type: &CardTypeId, choices: bool) -> Self {
        Self {
            players: definition.parameters().player_count().get(),
            refs: Refs {
                zones: definition.zones(),
                enums: definition.enums(),
                card_types: definition.card_types(),
                durations: definition.durations(),
                prohibitions: definition.prohibitions(),
                named_effects: definition.named_effects(),
                moments: definition.moments(),
                nested: false,
                player_state: definition.player_state(),
                players: definition.parameters().player_count().get(),
                scope: Scope::CardEffect,
                params: vec![ScopedParam {
                    name: ParamName::new("self"),
                    types: vec![card_type.clone()],
                }],
                missing: ReferenceTarget::Param,
                has_self: true,
                choices,
                in_on_fizzle: false,
            },
        }
    }

    /// The same scope with the ability params of an activated ability in it, for its `do`
    /// (ADR-0051). What the item below binds is not known at load time, so a param may be any card
    /// type: a read of one of its fields is checked against every card type of the ruleset.
    pub(crate) fn with_ability_params(&self, names: &[ParamName]) -> Self {
        let mut scope = Self {
            players: self.players,
            refs: self.refs.clone(),
        };
        for name in names {
            scope.refs.params.push(ScopedParam {
                name: name.clone(),
                types: self
                    .refs
                    .card_types
                    .iter()
                    .map(|card_type| card_type.id.clone())
                    .collect(),
            });
        }
        scope
    }

    /// The params of an activated ability, each as `(name, the param it binds from below)` (ADR-0051).
    /// `at` is the `params` list. Per param, in order: the name is a valid id, not a reserved word
    /// (`player`, `self`) and not repeated; the form is `from_item_below`; the name it takes is a
    /// valid id.
    pub(crate) fn check_ability_params(
        params: &[ParamDraft],
        at: &DefinitionPath,
    ) -> Result<Vec<(ParamName, ParamName)>, DefinitionError> {
        let mut seen = Seen::new(at.clone());
        let mut checked = Vec::with_capacity(params.len());
        for (index, param) in params.iter().enumerate() {
            check_id(at, index, "name", &param.name)?;
            check_not_reserved(&param.name, at.clone().index(index).key("name"))?;
            if param.name == "self" {
                return fail(
                    at.clone().index(index).key("name"),
                    DefinitionErrorKind::ReservedId {
                        id: param.name.clone(),
                    },
                );
            }
            seen.insert(&param.name, index)?;
            let here = at.clone().id(&param.name);
            let ParamCardsDraft::FromItemBelow(below) = &param.cards else {
                return fail(here, DefinitionErrorKind::AbilityParamNotFromItemBelow);
            };
            if !is_valid_id(below) {
                return fail(
                    here.key("from_item_below"),
                    DefinitionErrorKind::InvalidId { id: below.clone() },
                );
            }
            checked.push((ParamName::new(&param.name), ParamName::new(below)));
        }
        Ok(checked)
    }

    /// The `cost` of an activated ability: the action cost steps, each at its position under `at`,
    /// with only `self` in scope. The Stack is public, so the zone `self` is in once the costs are
    /// paid must be: the `to` of the last `move: self` cost must be `public` (`PushedCardNotPublic`
    /// at `cost[k].move.to`, ADR-0038). Without a `move`, an Active Zone, each of which the window
    /// declaration checks.
    pub(crate) fn check_costs(
        &self,
        costs: &[CostDraft],
        at: DefinitionPath,
    ) -> Result<Vec<Cost>, DefinitionError> {
        let checked = costs
            .iter()
            .enumerate()
            .map(|(index, cost)| validate_cost(cost, &self.refs, at.clone().index(index)))
            .collect::<Result<Vec<_>, _>>()?;
        let last_move = checked
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, cost)| match cost {
                Cost::Move { card, to, .. } if card.param.as_str() == "self" => Some((index, to)),
                _ => None,
            });
        if let Some((index, to)) = last_move {
            let public = self
                .refs
                .zones
                .iter()
                .any(|zone| &zone.id == to && zone.visibility == Visibility::Public);
            if !public {
                return fail(
                    at.index(index).key("move").key("to"),
                    DefinitionErrorKind::PushedCardNotPublic {
                        param: "self".to_string(),
                        zone: to.as_str().to_string(),
                    },
                );
            }
        }
        Ok(checked)
    }

    /// An `if` or a `while`: an expression that must be bool. `at` is its path.
    pub(crate) fn check_condition(
        &self,
        draft: &ExpressionDraft,
        at: DefinitionPath,
    ) -> Result<Expression, DefinitionError> {
        check_condition(draft, &self.refs, at)
    }

    /// A `do`: Action Effects, each at its position under `at`.
    pub(crate) fn check_effects(
        &self,
        effects: &[EffectDraft],
        at: DefinitionPath,
    ) -> Result<Vec<Effect>, DefinitionError> {
        let checked = validate_effects(effects, &self.refs, at.clone())?;
        check_opponent_deciders(&checked, &at, self.players)?;
        Ok(checked)
    }
}

/// `decider: opponent` is defined for exactly 2 Players. `list` is the path of `effects`.
fn check_opponent_deciders(
    effects: &[Effect],
    list: &DefinitionPath,
    players: u32,
) -> Result<(), DefinitionError> {
    if players == 2 {
        return Ok(());
    }
    match first_opponent_decider(effects, list) {
        Some(decider) => fail(
            decider,
            DefinitionErrorKind::OpponentDeciderNeedsTwoPlayers {
                players: u64::from(players),
            },
        ),
        None => Ok(()),
    }
}

/// The path of the `decider` of the first Choice with `decider: opponent` in `effects`, in document
/// order (a Choice before its options, `then` before `else`). `list` is the path of `effects`.
fn first_opponent_decider(effects: &[Effect], list: &DefinitionPath) -> Option<DefinitionPath> {
    for (index, effect) in effects.iter().enumerate() {
        let at = list.clone().index(index);
        match effect {
            Effect::If {
                then, otherwise, ..
            } => {
                if let Some(found) = first_opponent_decider(then, &at.clone().key("then")) {
                    return Some(found);
                }
                if let Some(found) = first_opponent_decider(otherwise, &at.key("else")) {
                    return Some(found);
                }
            }
            Effect::ChooseOne { decider, options } => {
                let choice = at.key("choose_one");
                if *decider == Decider::Opponent {
                    return Some(choice.key("decider"));
                }
                let lists = choice.key("options");
                for (position, option) in options.iter().enumerate() {
                    if let Some(found) =
                        first_opponent_decider(option, &lists.clone().index(position))
                    {
                        return Some(found);
                    }
                }
            }
            Effect::ChooseCard { decider, .. } => {
                if *decider == Decider::Opponent {
                    return Some(at.key("choose_card").key("decider"));
                }
            }
            Effect::EndTurn
            | Effect::Moment(_)
            | Effect::AdvancePhase
            | Effect::Move { .. }
            | Effect::Turn { .. }
            | Effect::Rebind { .. }
            | Effect::SetState { .. }
            | Effect::AddState { .. }
            | Effect::SetPlayerState { .. }
            | Effect::AddPlayerState { .. }
            | Effect::Draw { .. }
            | Effect::Lasting { .. }
            | Effect::EndLasting(_)
            | Effect::UseEffect { .. } => {}
        }
    }
    None
}

/// What a param is validated against: the universe and the params before it.
struct ParamScope<'a> {
    universe: &'a Universe<'a>,
    earlier: &'a [ScopedParam],
}

/// A param: each alternative in order, and in each its zone, its card type, its owner and its
/// `where`. `at` is the param; the alternatives of a `one_of` are at `one_of[i]` and the one
/// alternative of the simple form is the param itself.
fn validate_param(
    param: &ParamDraft,
    universe: &Universe<'_>,
    earlier: &[ScopedParam],
    at: DefinitionPath,
) -> Result<Param, DefinitionError> {
    let name = ParamName::new(&param.name);
    let scope = ParamScope { universe, earlier };
    let mut alternatives = Vec::new();
    match &param.cards {
        // An action's param, or a Card Choice's, is chosen: only an ability's binds from below.
        ParamCardsDraft::FromItemBelow(_) => {
            return fail(
                at.key("from_item_below"),
                DefinitionErrorKind::FromItemBelowOutsideActivatedAbility,
            );
        }
        ParamCardsDraft::Single(alternative) => {
            alternatives.push(validate_alternative(alternative, &name, &scope, at)?);
        }
        ParamCardsDraft::OneOf(listed) => {
            let list = at.key("one_of");
            if listed.is_empty() {
                return fail(list, DefinitionErrorKind::NoAlternatives);
            }
            for (index, alternative) in listed.iter().enumerate() {
                alternatives.push(validate_alternative(
                    alternative,
                    &name,
                    &scope,
                    list.clone().index(index),
                )?);
            }
        }
    }
    Ok(Param { name, alternatives })
}

fn validate_alternative(
    alternative: &ParamAlternativeDraft,
    name: &ParamName,
    scope: &ParamScope<'_>,
    at: DefinitionPath,
) -> Result<ParamAlternative, DefinitionError> {
    let zone = validate_zone_reference(
        &alternative.zone,
        scope.universe.zones,
        at.clone().key("zone"),
    )?;
    if !scope
        .universe
        .card_types
        .iter()
        .any(|card_type| card_type.id.as_str() == alternative.card_type)
    {
        return fail(
            at.key("card_type"),
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::CardType,
                id: alternative.card_type.clone(),
            },
        );
    }
    let card_type = CardTypeId::new(&alternative.card_type);
    let owner = match alternative.owner.as_deref() {
        None => ParamOwner::Actor,
        Some("opponent") => ParamOwner::Opponent,
        Some(other) => {
            return fail(
                at.key("owner"),
                DefinitionErrorKind::UnknownOwner {
                    owner: other.to_string(),
                },
            )
        }
    };
    let condition = match &alternative.condition {
        None => None,
        Some(draft) => {
            // The `where` reads the params before this one and, typed as this alternative's card
            // type alone, the param itself.
            let mut params = scope.earlier.to_vec();
            params.push(ScopedParam {
                name: name.clone(),
                types: vec![card_type.clone()],
            });
            let refs = scope
                .universe
                .refs(params, ReferenceTarget::Param, false, false);
            Some(check_condition(draft, &refs, at.key("where"))?)
        }
    };
    Ok(ParamAlternative {
        zone,
        card_type,
        owner,
        condition,
    })
}

fn validate_cost(
    cost: &CostDraft,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<Cost, DefinitionError> {
    match cost {
        CostDraft::Moment { moment } => {
            check_moment_of_list(moment, refs, at.key("moment")).map(Cost::Moment)
        }
        CostDraft::Tap { zone, count } => {
            let at = at.key("tap");
            let zone = validate_zone_reference(zone, refs.zones, at.clone().key("zone"))?;
            let count = check_tap_count(count, refs, at.clone().key("count"))?;
            check_state_value(refs.card_types, "tapped", FieldType::Bool, (at.clone(), at))?;
            Ok(Cost::Tap { zone, count })
        }
        CostDraft::TapCard { card } => {
            let at = at.key("tap").key("card");
            let card = validate_card_ref(card, refs, at.clone())?;
            // Every card type the param may take must declare a bool `tapped`, so the cost can
            // always read it and set it.
            for id in refs.types_of(&card.param) {
                let declares = refs
                    .card_types
                    .iter()
                    .find(|card_type| &card_type.id == id)
                    .is_some_and(|card_type| {
                        card_type.instance_state.iter().any(|schema| {
                            schema.name.as_str() == "tapped" && schema.state_type == FieldType::Bool
                        })
                    });
                if !declares {
                    return fail(
                        at,
                        DefinitionErrorKind::TapCardWithoutTappedState {
                            card_type: id.as_str().to_string(),
                        },
                    );
                }
            }
            Ok(Cost::TapCard { card })
        }
        CostDraft::Move { card, to, face } => {
            let at = at.key("move");
            let card = validate_card_ref(card, refs, at.clone().key("card"))?;
            let to = validate_zone_reference(to, refs.zones, at.clone().key("to"))?;
            let face = check_move_face(face.as_deref(), &to, refs.zones, at.key("face"))?;
            Ok(Cost::Move { card, to, face })
        }
        CostDraft::Turn { card, face } => {
            let at = at.key("turn");
            let card = validate_card_ref(card, refs, at.clone().key("card"))?;
            let face = check_face(face, at.key("face"))?;
            Ok(Cost::Turn { card, face })
        }
        CostDraft::SetPlayerState {
            player,
            state,
            value,
        } => {
            let at = at.key("set_state");
            let player = validate_target(player, refs, at.clone().key("player"))?;
            let state = check_player_set(refs.player_state, state, value, &at)?;
            Ok(Cost::SetPlayerState {
                player,
                state,
                value: value.clone(),
            })
        }
        CostDraft::AddPlayerState {
            player,
            state,
            amount,
        } => {
            let at = at.key("add_state");
            let player = validate_target(player, refs, at.clone().key("player"))?;
            let state = check_player_add(refs.player_state, state, &at)?;
            let amount = check_amount(amount, refs, at.key("amount"))?;
            Ok(Cost::AddPlayerState {
                player,
                state,
                amount,
            })
        }
    }
}

/// The Response Windows (ADR-0037), after the actions they name: with exactly 2 players; per window
/// in order its id (grammar, duplicate), its `opened_by` (each action declared, and opening no other
/// window), then its `actions` (each declared, none repeated); then the checks of the pushed
/// actions, in declaration order: their card params, then their effects.
fn validate_windows(
    windows: &[WindowDraft],
    action_drafts: &[ActionDraft],
    actions: &[ActionDefinition],
    zones: &[Zone],
    players: u32,
) -> Result<Vec<Window>, DefinitionError> {
    let list = DefinitionPath::root().key("windows");
    if !windows.is_empty() && players != 2 {
        return fail(
            list,
            DefinitionErrorKind::WindowsNeedTwoPlayers {
                players: u64::from(players),
            },
        );
    }
    let declared = |id: &str| actions.iter().any(|action| action.id.as_str() == id);
    let dangling = |at: DefinitionPath, id: &str| {
        fail(
            at,
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Action,
                id: id.to_string(),
            },
        )
    };
    let mut seen = Seen::new(list.clone());
    let mut openers: BTreeMap<&str, DefinitionPath> = BTreeMap::new();
    let mut valid = Vec::with_capacity(windows.len());
    for (index, window) in windows.iter().enumerate() {
        check_id(&list, index, "id", &window.id)?;
        seen.insert(&window.id, index)?;
        let at = list.clone().id(&window.id);
        let opened_at = at.clone().key("opened_by");
        for (position, id) in window.opened_by.iter().enumerate() {
            let here = opened_at.clone().index(position);
            if !declared(id) {
                return dangling(here, id);
            }
            if let Some(first) = openers.get(id.as_str()) {
                return fail(
                    here,
                    DefinitionErrorKind::DuplicateWindowOpener {
                        action: id.clone(),
                        first: first.clone(),
                    },
                );
            }
            openers.insert(id, here);
        }
        let actions_at = at.key("actions");
        let mut listed = Seen::new(actions_at.clone());
        for (position, id) in window.actions.iter().enumerate() {
            if !declared(id) {
                return dangling(actions_at.clone().index(position), id);
            }
            listed.insert(id, position)?;
        }
        let after_at = list.clone().id(&window.id).key("fizzles_after");
        let mut after = Seen::new(after_at.clone());
        for (position, id) in window.fizzles_after.iter().enumerate() {
            let here = after_at.clone().index(position);
            if !declared(id) {
                return dangling(here, id);
            }
            if !window.opened_by.contains(id) && !window.actions.contains(id) {
                return fail(
                    here,
                    DefinitionErrorKind::FizzlesAfterOutsideWindow { action: id.clone() },
                );
            }
            after.insert(id, position)?;
        }
        valid.push(Window {
            id: WindowId::new(&window.id),
            opened_by: window.opened_by.iter().map(ActionId::new).collect(),
            actions: window.actions.iter().map(ActionId::new).collect(),
            abilities: window.abilities,
            fizzles_after: window.fizzles_after.iter().map(ActionId::new).collect(),
        });
    }

    let pushed = |id: &ActionId| {
        valid
            .iter()
            .any(|window| window.opened_by.contains(id) || window.actions.contains(id))
    };
    for (action, draft) in actions.iter().zip(action_drafts) {
        let at = DefinitionPath::root().key("actions").id(action.id.as_str());
        if !pushed(&action.id) {
            if !action.on_fizzle.is_empty() {
                return fail(
                    at.key("on_fizzle"),
                    DefinitionErrorKind::OnFizzleInActionNeverPushed,
                );
            }
            continue;
        }
        check_pushed_params(action, draft, zones)?;
        for (key, effects) in [
            ("effects", &action.effects),
            ("on_fizzle", &action.on_fizzle),
        ] {
            let leaving = effects
                .iter()
                .position(|effect| matches!(effect, Effect::EndTurn | Effect::AdvancePhase));
            if let Some(position) = leaving {
                let kind = match effects.get(position) {
                    Some(Effect::AdvancePhase) => DefinitionErrorKind::AdvancePhaseInPushedAction,
                    _ => DefinitionErrorKind::EndTurnInPushedAction,
                };
                return fail(at.key(key).index(position), kind);
            }
        }
    }
    check_rebinds(actions, &valid)?;
    Ok(valid)
}

/// An action a phase lists runs outside any window, where no Stack has an Opening Item: a `rebind`
/// in it is `RebindOutsideWindowAction`, at the first `rebind` of the action (ADR-0074).
fn check_rebinds_outside_phases(
    actions: &[ActionDefinition],
    turn: &TurnStructure,
) -> Result<(), DefinitionError> {
    for action in actions {
        let listed = turn.phases.iter().any(|phase| match &phase.kind {
            PhaseKind::Actions(ids) => ids.contains(&action.id),
            PhaseKind::Automatic(_) => false,
        });
        if !listed {
            continue;
        }
        let list = DefinitionPath::root()
            .key("actions")
            .id(action.id.as_str())
            .key("effects");
        let mut found = Vec::new();
        collect_rebinds(&action.effects, &list, &mut found);
        if let Some((at, _, _)) = found.into_iter().next() {
            return fail(
                at.key("rebind"),
                DefinitionErrorKind::RebindOutsideWindowAction,
            );
        }
    }
    Ok(())
}

/// The `rebind` effects of the list at `list`, with the path of each effect, looking into the
/// branches of an `if` and the options of a Choice.
fn collect_rebinds<'a>(
    effects: &'a [Effect],
    list: &DefinitionPath,
    found: &mut Vec<(DefinitionPath, &'a ParamName, &'a CardRef)>,
) {
    for (index, effect) in effects.iter().enumerate() {
        let at = list.clone().index(index);
        match effect {
            Effect::Rebind { param, card } => found.push((at, param, card)),
            Effect::If {
                then, otherwise, ..
            } => {
                collect_rebinds(then, &at.clone().key("then"), found);
                collect_rebinds(otherwise, &at.key("else"), found);
            }
            Effect::ChooseOne { options, .. } => {
                let lists = at.key("choose_one").key("options");
                for (position, option) in options.iter().enumerate() {
                    collect_rebinds(option, &lists.clone().index(position), found);
                }
            }
            _ => {}
        }
    }
}

/// The `rebind` effects of the actions (ADR-0074), in declaration order. A `rebind` replaces a
/// Bound Card of the Opening Item, which the action that opened the window pushed: so the action
/// that has it must be one a window lists in its `actions` and no window has in `opened_by`, and no
/// phase lists (`RebindOutsideWindowAction` otherwise; the phase is checked after the turn, by
/// `check_rebinds_outside_phases`), the
/// rebinding card must be a param of the action and never a name one of its Card Choices binds
/// (`DanglingReference` at `rebind.card`, ADR-0090), every
/// opener of such a window must bind the param (`RebindParamNotInOpener`), and each card type the
/// rebinding card may be of must be one the opener's param takes (`RebindCardTypeMismatch`). A
/// Card Effect's `rebind` is refused where the effect is checked.
fn check_rebinds(actions: &[ActionDefinition], windows: &[Window]) -> Result<(), DefinitionError> {
    for action in actions {
        let list = DefinitionPath::root()
            .key("actions")
            .id(action.id.as_str())
            .key("effects");
        let mut found = Vec::new();
        collect_rebinds(&action.effects, &list, &mut found);
        for (at, param, card) in found {
            let at = at.key("rebind");
            let listing: Vec<&Window> = windows
                .iter()
                .filter(|window| window.actions.contains(&action.id))
                .collect();
            // An action that opens a window pushes the Opening Item itself, so its own `rebind`
            // would find no Stack to change when it resolves (ADR-0074).
            let opens = windows
                .iter()
                .any(|window| window.opened_by.contains(&action.id));
            if listing.is_empty() || opens {
                return fail(at, DefinitionErrorKind::RebindOutsideWindowAction);
            }
            let Some(rebinding) = action
                .params
                .iter()
                .find(|candidate| candidate.name == card.param)
            else {
                return fail(
                    at.key("card"),
                    DefinitionErrorKind::DanglingReference {
                        target: ReferenceTarget::Param,
                        id: card.param.as_str().to_string(),
                    },
                );
            };
            let card_types: Vec<&CardTypeId> = rebinding
                .alternatives
                .iter()
                .map(|alternative| &alternative.card_type)
                .collect();
            for window in listing {
                for opener_id in &window.opened_by {
                    let Some(opener) = actions.iter().find(|candidate| &candidate.id == opener_id)
                    else {
                        continue;
                    };
                    let Some(bound) = opener
                        .params
                        .iter()
                        .find(|candidate| &candidate.name == param)
                    else {
                        return fail(
                            at.key("param"),
                            DefinitionErrorKind::RebindParamNotInOpener {
                                param: param.as_str().to_string(),
                                action: opener.id.as_str().to_string(),
                            },
                        );
                    };
                    for card_type in &card_types {
                        let taken = bound
                            .alternatives
                            .iter()
                            .any(|alternative| &alternative.card_type == *card_type);
                        if !taken {
                            return fail(
                                at.key("card"),
                                DefinitionErrorKind::RebindCardTypeMismatch {
                                    card_type: card_type.as_str().to_string(),
                                    param: param.as_str().to_string(),
                                    action: opener.id.as_str().to_string(),
                                },
                            );
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// The card params of a pushed action must be public once the costs are paid, because the Stack
/// shows the card in the zone it is in then (ADR-0037): the zone of a param is the `to` of its last
/// `move` cost if it has one (a single zone, reported at the param), else the zone of each
/// alternative (reported at the alternative). That zone must be `public`.
fn check_pushed_params(
    action: &ActionDefinition,
    draft: &ActionDraft,
    zones: &[Zone],
) -> Result<(), DefinitionError> {
    let is_public = |zone: &ZoneId| {
        zones
            .iter()
            .any(|declared| &declared.id == zone && declared.visibility == Visibility::Public)
    };
    for (param, param_draft) in action.params.iter().zip(&draft.params) {
        let at = DefinitionPath::root()
            .key("actions")
            .id(action.id.as_str())
            .key("params")
            .id(param.name.as_str());
        let not_public = |at: DefinitionPath, zone: &ZoneId| {
            fail(
                at,
                DefinitionErrorKind::PushedCardNotPublic {
                    param: param.name.as_str().to_string(),
                    zone: zone.as_str().to_string(),
                },
            )
        };
        let last_move = action.costs.iter().rev().find_map(|cost| match cost {
            Cost::Move { card, to, .. } if card.param == param.name => Some(to),
            _ => None,
        });
        if let Some(to) = last_move {
            if !is_public(to) {
                return not_public(at, to);
            }
            continue;
        }
        for (index, alternative) in param.alternatives.iter().enumerate() {
            if is_public(&alternative.zone) {
                continue;
            }
            let at = match &param_draft.cards {
                ParamCardsDraft::Single(_) | ParamCardsDraft::FromItemBelow(_) => at.clone(),
                ParamCardsDraft::OneOf(_) => at.clone().key("one_of").index(index),
            };
            return not_public(at, &alternative.zone);
        }
    }
    Ok(())
}

/// The effects of the list at `list`, in order. A Card Choice binds its name for the effects after
/// it in the list, and so for everything nested in them: the scope of each effect is the scope of
/// the list plus the names the Choices before it bound (ADR-0034). The names do not leave the
/// list.
fn validate_effects<'a>(
    effects: &[EffectDraft],
    refs: &Refs<'a>,
    list: DefinitionPath,
) -> Result<Vec<Effect>, DefinitionError> {
    let mut checked = Vec::with_capacity(effects.len());
    let mut widened: Option<Refs<'a>> = None;
    for (index, effect) in effects.iter().enumerate() {
        let scope = widened.as_ref().unwrap_or(refs);
        let effect = validate_effect(effect, scope, list.clone().index(index))?;
        if let Effect::ChooseCard { param, .. } = &effect {
            let mut next = scope.clone();
            next.params.push(ScopedParam::of_alternatives(
                param.name.clone(),
                &param.alternatives,
            ));
            widened = Some(next);
        }
        checked.push(effect);
    }
    Ok(checked)
}

/// Whether `decider` sees every card of `zone`, among those of the Players an alternative with
/// this `owner` takes from: the zone is `public`, or `owner` and it is the decider's own.
fn decider_sees(visibility: Visibility, owner: ParamOwner, decider: Decider) -> bool {
    match visibility {
        Visibility::Public => true,
        Visibility::Owner => matches!(
            (owner, decider),
            (ParamOwner::Actor, Decider::Controller) | (ParamOwner::Opponent, Decider::Opponent)
        ),
        Visibility::Hidden => false,
    }
}

/// A `face` value: `up` or `down` (ADR-0047). `at` is the `face` key.
fn check_face(face: &str, at: DefinitionPath) -> Result<Face, DefinitionError> {
    match face {
        "up" => Ok(Face::Up),
        "down" => Ok(Face::Down),
        other => fail(
            at,
            DefinitionErrorKind::InvalidFace {
                found: other.to_string(),
            },
        ),
    }
}

/// The `face` of a `move`: absent is `up`, today's move. A face-down move needs a `public` `to`,
/// since a face-down card exists only where every Viewer sees the zone (ADR-0047). `at` is the
/// `face` key.
fn check_move_face(
    face: Option<&str>,
    to: &ZoneId,
    zones: &[Zone],
    at: DefinitionPath,
) -> Result<Face, DefinitionError> {
    let Some(face) = face else {
        return Ok(Face::Up);
    };
    let face = check_face(face, at.clone())?;
    let public = zones
        .iter()
        .any(|zone| &zone.id == to && zone.visibility == Visibility::Public);
    if face == Face::Down && !public {
        return fail(
            at,
            DefinitionErrorKind::FaceDownIntoNonPublicZone {
                zone: to.as_str().to_string(),
            },
        );
    }
    Ok(face)
}

fn validate_effect(
    effect: &EffectDraft,
    refs: &Refs<'_>,
    at: DefinitionPath,
) -> Result<Effect, DefinitionError> {
    match effect {
        EffectDraft::EndTurn => Ok(Effect::EndTurn),
        EffectDraft::Moment { moment } => {
            check_moment_of_list(moment, refs, at.key("moment")).map(Effect::Moment)
        }
        EffectDraft::AdvancePhase => Ok(Effect::AdvancePhase),
        EffectDraft::Move { card, to, face } => {
            let at = at.key("move");
            let card = validate_card_ref(card, refs, at.clone().key("card"))?;
            let to = validate_zone_reference(to, refs.zones, at.clone().key("to"))?;
            let face = check_move_face(face.as_deref(), &to, refs.zones, at.key("face"))?;
            Ok(Effect::Move { card, to, face })
        }
        EffectDraft::Turn { card, face } => {
            let at = at.key("turn");
            let card = validate_card_ref(card, refs, at.clone().key("card"))?;
            let face = check_face(face, at.key("face"))?;
            Ok(Effect::Turn { card, face })
        }
        EffectDraft::Rebind { param, card } => {
            let at = at.key("rebind");
            // A Card Effect has no Opening Item, and when an `on_fizzle` runs its item is gone; an
            // action's `effects` are checked against its windows once they are known
            // (`check_rebinds`).
            if refs.scope == Scope::CardEffect || refs.in_on_fizzle {
                return fail(at, DefinitionErrorKind::RebindOutsideWindowAction);
            }
            let card = validate_card_ref(card, refs, at.key("card"))?;
            Ok(Effect::Rebind {
                param: ParamName::new(param),
                card,
            })
        }
        EffectDraft::SetState { card, state, value } => {
            let at = at.key("set_state");
            let card = validate_card_ref(card, refs, at.clone().key("card"))?;
            let declared = declared_states(refs, &card.param, state, at.clone().key("state"))?;
            if let Some(&declared) = declared.iter().find(|&&one| one != value.field_type()) {
                return fail(
                    at.key("value"),
                    DefinitionErrorKind::StateValueTypeMismatch {
                        state: state.clone(),
                        declared,
                        found: value.field_type(),
                    },
                );
            }
            Ok(Effect::SetState {
                card,
                state: StateName::new(state),
                value: value.clone(),
            })
        }
        EffectDraft::AddState {
            card,
            state,
            amount,
        } => {
            let at = at.key("add_state");
            let card = validate_card_ref(card, refs, at.clone().key("card"))?;
            let declared = declared_states(refs, &card.param, state, at.clone().key("state"))?;
            if let Some(&declared) = declared.iter().find(|&&one| one != FieldType::Int) {
                return fail(
                    at.key("amount"),
                    DefinitionErrorKind::StateValueTypeMismatch {
                        state: state.clone(),
                        declared,
                        found: FieldType::Int,
                    },
                );
            }
            let amount = check_amount(amount, refs, at.key("amount"))?;
            Ok(Effect::AddState {
                card,
                state: StateName::new(state),
                amount,
            })
        }
        EffectDraft::SetPlayerState {
            player,
            state,
            value,
        } => {
            let at = at.key("set_state");
            let player = validate_target(player, refs, at.clone().key("player"))?;
            let state = check_player_set(refs.player_state, state, value, &at)?;
            Ok(Effect::SetPlayerState {
                player,
                state,
                value: value.clone(),
            })
        }
        EffectDraft::AddPlayerState {
            player,
            state,
            amount,
        } => {
            let at = at.key("add_state");
            let player = validate_target(player, refs, at.clone().key("player"))?;
            let state = check_player_add(refs.player_state, state, &at)?;
            let amount = check_amount(amount, refs, at.key("amount"))?;
            Ok(Effect::AddPlayerState {
                player,
                state,
                amount,
            })
        }
        EffectDraft::MalformedStateTarget { primitive } => {
            fail(at.key(*primitive), DefinitionErrorKind::InvalidStateTarget)
        }
        EffectDraft::Draw {
            player,
            from,
            to,
            count,
            set,
        } => {
            let at = at.key("draw");
            let player = match player.as_str() {
                "controller" if refs.has_self => EffectPlayer::Controller,
                "active" => EffectPlayer::Active,
                "opponent" => {
                    check_two_players(refs.players, at.clone().key("player"))?;
                    EffectPlayer::Opponent
                }
                "controller" => {
                    return fail(
                        at.key("player"),
                        DefinitionErrorKind::ControllerOutsideCardEffect,
                    )
                }
                other => {
                    return fail(
                        at.key("player"),
                        DefinitionErrorKind::UnknownEffectPlayer {
                            player: other.to_string(),
                        },
                    )
                }
            };
            let from = validate_ordered_zone(from, refs.zones, at.clone().key("from"))?;
            let to = validate_zone_reference(to, refs.zones, at.clone().key("to"))?;
            let count = check_draw_count(count, refs, at.clone().key("count"))?;
            let set = set
                .as_ref()
                .map(|set| check_drawn_state(set, refs.card_types, &at.key("set")))
                .transpose()?;
            Ok(Effect::Draw {
                player,
                from,
                to,
                count,
                set,
            })
        }
        EffectDraft::If {
            condition,
            then,
            otherwise,
        } => {
            let condition = check_condition(condition, refs, at.clone().key("if"))?;
            // A condition that is exactly `is_card_type` narrows what the param may be in each
            // branch: the param's types that are the tested one in `then` (none is an error), the
            // other types in `else` (all of them, if nothing would be left). ADR-0032.
            let (then_refs, else_refs) = match &condition {
                Expression::IsCardType { card, card_type } => {
                    let types = refs.types_of(&card.param);
                    let then_refs = refs.narrowed(&card.param, std::slice::from_ref(card_type));
                    if then_refs.types_of(&card.param).is_empty() {
                        return fail(
                            at.key("if").key("is_card_type"),
                            DefinitionErrorKind::ImpossibleCardType {
                                param: card.param.as_str().to_string(),
                                card_type: card_type.as_str().to_string(),
                            },
                        );
                    }
                    let mut others: Vec<CardTypeId> = types
                        .iter()
                        .filter(|candidate| *candidate != card_type)
                        .cloned()
                        .collect();
                    if others.is_empty() {
                        others = types.to_vec();
                    }
                    (then_refs, refs.narrowed(&card.param, &others))
                }
                _ => (refs.clone(), refs.clone()),
            };
            let (then_refs, else_refs) = (then_refs.branch(), else_refs.branch());
            let then = validate_effects(then, &then_refs, at.clone().key("then"))?;
            let otherwise = validate_effects(otherwise, &else_refs, at.key("else"))?;
            Ok(Effect::If {
                condition,
                then,
                otherwise,
            })
        }
        EffectDraft::ChooseOne { decider, options } => {
            let at = at.key("choose_one");
            // Only the `do` of a triggered or a named Card Effect and the `effects` of an action
            // can pause for a decision (ADR-0033, ADR-0090); an activated `do` has `self` but no
            // Choice (ADR-0038).
            if !refs.choices {
                return fail(at, DefinitionErrorKind::ChoiceOutsideTriggeredEffect);
            }
            let decider = match decider.as_str() {
                "controller" => Decider::Controller,
                "opponent" => Decider::Opponent,
                other => {
                    return fail(
                        at.key("decider"),
                        DefinitionErrorKind::UnknownDecider {
                            decider: other.to_string(),
                        },
                    )
                }
            };
            let list = at.key("options");
            if options.len() < 2 {
                return fail(
                    list,
                    DefinitionErrorKind::TooFewOptions {
                        found: u64::try_from(options.len()).unwrap_or(u64::MAX),
                    },
                );
            }
            let branch = refs.branch();
            let options = options
                .iter()
                .enumerate()
                .map(|(index, option)| validate_effects(option, &branch, list.clone().index(index)))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Effect::ChooseOne { decider, options })
        }
        EffectDraft::ChooseCard { decider, param } => {
            let at = at.key("choose_card");
            // Only the `do` of a triggered or a named Card Effect and the `effects` of an action
            // can pause for a decision (ADR-0033, ADR-0090); an activated `do` has `self` but no
            // Choice (ADR-0038).
            if !refs.choices {
                return fail(at, DefinitionErrorKind::ChoiceOutsideTriggeredEffect);
            }
            let name_at = at.clone().key("name");
            if !is_valid_id(&param.name) {
                return fail(
                    name_at,
                    DefinitionErrorKind::InvalidId {
                        id: param.name.clone(),
                    },
                );
            }
            check_not_reserved(&param.name, name_at.clone())?;
            if refs
                .params
                .iter()
                .any(|scoped| scoped.name.as_str() == param.name)
            {
                return fail(
                    name_at,
                    DefinitionErrorKind::DuplicateChoiceName {
                        name: param.name.clone(),
                    },
                );
            }
            let decider = match decider.as_str() {
                "controller" => Decider::Controller,
                "opponent" => Decider::Opponent,
                other => {
                    return fail(
                        at.key("decider"),
                        DefinitionErrorKind::UnknownDecider {
                            decider: other.to_string(),
                        },
                    )
                }
            };
            // The candidates are those of an Action Param, so it is validated as one: its `where`
            // reads `self`, the names before it and its own candidate.
            let universe = Universe {
                zones: refs.zones,
                enums: refs.enums,
                card_types: refs.card_types,
                durations: refs.durations,
                prohibitions: refs.prohibitions,
                named_effects: refs.named_effects,
                moments: refs.moments,
                player_state: refs.player_state,
                players: refs.players,
                scope: refs.scope,
            };
            let validated = validate_param(param, &universe, &refs.params, at.clone())?;
            // The decider must see every candidate, alternative by alternative in order: choosing
            // from a zone it cannot see would be a peek (ADR-0034).
            for (index, alternative) in validated.alternatives.iter().enumerate() {
                let visibility = refs
                    .zones
                    .iter()
                    .find(|zone| zone.id == alternative.zone)
                    .map(|zone| zone.visibility);
                if visibility.is_some_and(|seen| !decider_sees(seen, alternative.owner, decider)) {
                    let alternative_at = match &param.cards {
                        ParamCardsDraft::Single(_) | ParamCardsDraft::FromItemBelow(_) => {
                            at.clone()
                        }
                        ParamCardsDraft::OneOf(_) => at.clone().key("one_of").index(index),
                    };
                    return fail(
                        alternative_at.key("zone"),
                        DefinitionErrorKind::DeciderCannotSeeZone {
                            zone: alternative.zone.as_str().to_string(),
                        },
                    );
                }
            }
            Ok(Effect::ChooseCard {
                decider,
                param: validated,
            })
        }
        EffectDraft::Lasting {
            card,
            duration,
            change,
        } => {
            let at = at.key("lasting");
            let card = validate_card_ref(card, refs, at.clone().key("card"))?;
            let duration = check_duration(duration, refs.durations, at.clone().key("duration"))?;
            let change = match change {
                LastingChangeDraft::Modify { field, amount } => {
                    let at = at.key("modify");
                    check_lasting_field(refs, &card.param, field, at.clone().key("field"))?;
                    let amount = check_amount(amount, refs, at.key("amount"))?;
                    LastingChange::Modify {
                        field: FieldName::new(field),
                        amount,
                    }
                }
                LastingChangeDraft::Prohibit(prohibition) => LastingChange::Prohibit(
                    check_prohibition(prohibition, refs.prohibitions, at.key("prohibit"))?,
                ),
            };
            Ok(Effect::Lasting {
                card,
                duration,
                change,
            })
        }
        EffectDraft::EndLasting {
            duration,
            controller,
            from_earlier_turns,
        } => {
            let at = at.key("end_lasting");
            if refs.scope == Scope::CardEffect {
                return fail(at, DefinitionErrorKind::EndLastingInCardEffect);
            }
            let duration = check_duration(duration, refs.durations, at.clone().key("duration"))?;
            let at = at.key("controller");
            let controller = match controller.as_str() {
                "active" => EffectPlayer::Active,
                "opponent" => {
                    check_two_players(refs.players, at)?;
                    EffectPlayer::Opponent
                }
                "controller" => return fail(at, DefinitionErrorKind::ControllerOutsideCardEffect),
                other => {
                    return fail(
                        at,
                        DefinitionErrorKind::UnknownEffectPlayer {
                            player: other.to_string(),
                        },
                    )
                }
            };
            Ok(Effect::EndLasting(EndLasting {
                duration,
                controller,
                from_earlier_turns: *from_earlier_turns,
            }))
        }
        EffectDraft::UseEffect { card, effect } => {
            let at = at.key("use_effect");
            // Only an action uses a Named Card Effect, so no effect uses another (ADR-0090).
            if refs.scope != Scope::Action || refs.in_on_fizzle {
                return fail(at, DefinitionErrorKind::UseEffectOutsideAction);
            }
            let card = validate_card_ref(card, refs, at.clone().key("card"))?;
            let effect = check_named_effect(effect, refs.named_effects, at.key("effect"))?;
            Ok(Effect::UseEffect { card, effect })
        }
    }
}

/// The int field a `lasting` effect modifies: every possible card type of `param` must declare
/// `field` as a field (an instance state is not one) of type int. `at` is its path.
fn check_lasting_field(
    refs: &Refs<'_>,
    param: &ParamName,
    field: &str,
    at: DefinitionPath,
) -> Result<(), DefinitionError> {
    for id in refs.types_of(param) {
        let schema = refs
            .card_types
            .iter()
            .find(|card_type| &card_type.id == id)
            .and_then(|card_type| {
                card_type
                    .fields
                    .iter()
                    .find(|schema| schema.name.as_str() == field)
            });
        let Some(schema) = schema else {
            return fail(
                at,
                DefinitionErrorKind::DanglingReference {
                    target: ReferenceTarget::FieldOrInstanceState,
                    id: field.to_string(),
                },
            );
        };
        if schema.field_type != FieldType::Int {
            return fail(
                at,
                DefinitionErrorKind::LastingFieldNotInt {
                    field: field.to_string(),
                    found: schema.field_type,
                },
            );
        }
    }
    Ok(())
}

/// The types that the card types the param `param` may take give the instance state `state`, one
/// for each, in order. Every possible card type must declare it: `at` is the path of a state that
/// one lacks.
fn declared_states(
    refs: &Refs<'_>,
    param: &ParamName,
    state: &str,
    at: DefinitionPath,
) -> Result<Vec<FieldType>, DefinitionError> {
    let mut declared = Vec::new();
    for id in refs.types_of(param) {
        let schema = refs
            .card_types
            .iter()
            .find(|card_type| &card_type.id == id)
            .and_then(|card_type| {
                card_type
                    .instance_state
                    .iter()
                    .find(|schema| schema.name.as_str() == state)
            });
        let Some(schema) = schema else {
            return fail(
                at,
                DefinitionErrorKind::DanglingReference {
                    target: ReferenceTarget::InstanceState,
                    id: state.to_string(),
                },
            );
        };
        declared.push(schema.state_type);
    }
    Ok(declared)
}

fn validate_turn(
    turn: &TurnDraft,
    context: &Context<'_>,
) -> Result<TurnStructure, DefinitionError> {
    let phases_path = DefinitionPath::root().key("turn").key("phases");
    let mut seen = Seen::new(phases_path.clone());
    let mut phases = Vec::with_capacity(turn.phases.len());
    let mut action_phases = Vec::new();
    for (index, phase) in turn.phases.iter().enumerate() {
        check_id(&phases_path, index, "id", &phase.id)?;
        seen.insert(&phase.id, index)?;
        let at = phases_path.clone().id(&phase.id);
        let kind = validate_phase_kind(phase, context, at.clone())?;
        // Only an action phase has a Player who may activate (ADR-0076).
        if phase.abilities && matches!(kind, PhaseKind::Automatic(_)) {
            return fail(
                at.key("abilities"),
                DefinitionErrorKind::AbilitiesInAutomaticPhase,
            );
        }
        let moment = match &phase.moment {
            Some(moment) => {
                let at = at.key("moment");
                if matches!(kind, PhaseKind::Automatic(_)) {
                    return fail(at, DefinitionErrorKind::MomentInAutomaticPhase);
                }
                Some(check_moment(moment, context.moments, at)?)
            }
            None => None,
        };
        if let PhaseKind::Actions(listed) = &kind {
            action_phases.push((phase.id.as_str(), listed.clone()));
        }
        phases.push(Phase {
            id: PhaseId::new(&phase.id),
            kind,
            abilities: phase.abilities,
            moment,
        });
    }
    // At least one, or the Game would never wait for a Player (ADR-0042).
    let Some((last_phase, last_listed)) = action_phases.last() else {
        return fail(phases_path, DefinitionErrorKind::NoActionPhase);
    };
    // No later action phase to go to from the last one (ADR-0042); the phases in order, the
    // actions in list order.
    for action in last_listed {
        let advances = context
            .actions
            .iter()
            .any(|declared| &declared.id == action && advances_the_phase(declared));
        if advances {
            return fail(
                phases_path.id(*last_phase),
                DefinitionErrorKind::AdvancePhaseFromLastActionPhase {
                    action: action.as_str().to_string(),
                },
            );
        }
    }
    Ok(TurnStructure { phases })
}

fn validate_phase_kind(
    phase: &PhaseDraft,
    context: &Context<'_>,
    at: DefinitionPath,
) -> Result<PhaseKind, DefinitionError> {
    match (&phase.automatic, &phase.actions) {
        (Some(steps), None) => Ok(PhaseKind::Automatic(validate_steps(
            steps,
            context,
            at.key("automatic"),
        )?)),
        (None, Some(actions)) => {
            let list = at.clone().key("actions");
            let mut seen = Seen::new(list.clone());
            let mut valid = Vec::with_capacity(actions.len());
            for (index, id) in actions.iter().enumerate() {
                if !context
                    .actions
                    .iter()
                    .any(|action| action.id.as_str() == id)
                {
                    return fail(
                        list.index(index),
                        DefinitionErrorKind::DanglingReference {
                            target: ReferenceTarget::Action,
                            id: id.clone(),
                        },
                    );
                }
                seen.insert(id, index)?;
                valid.push(ActionId::new(id));
            }
            // The Game waits here until some action ends the Turn (ADR-0027).
            let can_leave = context
                .actions
                .iter()
                .any(|action| valid.contains(&action.id) && ends_the_turn(action));
            if !can_leave {
                return fail(at, DefinitionErrorKind::NoTurnEndingAction);
            }
            Ok(PhaseKind::Actions(valid))
        }
        _ => fail(at, DefinitionErrorKind::InvalidPhaseKind),
    }
}

/// The steps of the list at `list`, in order.
fn validate_steps(
    steps: &[AutomaticStepDraft],
    context: &Context<'_>,
    list: DefinitionPath,
) -> Result<Vec<AutomaticStep>, DefinitionError> {
    steps
        .iter()
        .enumerate()
        .map(|(index, step)| validate_automatic_step(step, context, list.clone().index(index)))
        .collect()
}

fn validate_automatic_step(
    step: &AutomaticStepDraft,
    context: &Context<'_>,
    at: DefinitionPath,
) -> Result<AutomaticStep, DefinitionError> {
    match step {
        AutomaticStepDraft::Moment { moment } => {
            let at = at.key("moment");
            if context.nested {
                return fail(at, DefinitionErrorKind::MomentNotTopLevel);
            }
            check_moment(moment, context.moments, at).map(AutomaticStep::Moment)
        }
        AutomaticStepDraft::Untap {
            player,
            zones,
            unless_prohibited,
        } => {
            let at = at.key("untap");
            let player = validate_selector(player, at.clone().key("player"))?;
            let zones_path = at.clone().key("zones");
            let mut seen = Seen::new(zones_path.clone());
            let mut valid = Vec::with_capacity(zones.len());
            for (index, id) in zones.iter().enumerate() {
                valid.push(validate_zone_reference(
                    id,
                    context.zones,
                    zones_path.clone().index(index),
                )?);
                seen.insert(id, index)?;
            }
            check_state_value(
                context.card_types,
                "tapped",
                FieldType::Bool,
                (at.clone(), at.clone()),
            )?;
            let unless_prohibited = unless_prohibited
                .as_deref()
                .map(|id| check_prohibition(id, context.prohibitions, at.key("unless_prohibited")))
                .transpose()?;
            Ok(AutomaticStep::Untap {
                player,
                zones: valid,
                unless_prohibited,
            })
        }
        AutomaticStepDraft::EndLasting {
            duration,
            controller,
            from_earlier_turns,
        } => {
            let at = at.key("end_lasting");
            let duration = check_duration(duration, context.durations, at.clone().key("duration"))?;
            let at = at.key("controller");
            let controller = match controller.as_str() {
                "active" => EffectPlayer::Active,
                "opponent" => {
                    check_two_players(context.players, at)?;
                    EffectPlayer::Opponent
                }
                other => {
                    return fail(
                        at,
                        DefinitionErrorKind::UnknownPlayerSelector {
                            selector: other.to_string(),
                        },
                    )
                }
            };
            Ok(AutomaticStep::EndLasting(EndLasting {
                duration,
                controller,
                from_earlier_turns: *from_earlier_turns,
            }))
        }
        AutomaticStepDraft::SetState {
            player,
            zone,
            state,
            value,
        } => {
            let at = at.key("set_state");
            let player = validate_selector(player, at.clone().key("player"))?;
            let zone = validate_zone_reference(zone, context.zones, at.clone().key("zone"))?;
            check_state_value(
                context.card_types,
                state,
                value.field_type(),
                (at.clone().key("state"), at.key("value")),
            )?;
            Ok(AutomaticStep::SetState {
                player,
                zone,
                state: StateName::new(state),
                value: value.clone(),
            })
        }
        AutomaticStepDraft::SetPlayerState {
            player,
            state,
            value,
        } => {
            let at = at.key("set_state");
            let player = validate_selector(player, at.clone().key("player"))?;
            let state = check_player_set(context.player_state, state, value, &at)?;
            Ok(AutomaticStep::SetPlayerState {
                player,
                state,
                value: value.clone(),
            })
        }
        AutomaticStepDraft::AddPlayerState {
            player,
            state,
            amount,
        } => {
            let at = at.key("add_state");
            let player = validate_selector(player, at.clone().key("player"))?;
            let state = check_player_add(context.player_state, state, &at)?;
            let amount = check_literal_amount(amount, at.key("amount"))?;
            Ok(AutomaticStep::AddPlayerState {
                player,
                state,
                amount,
            })
        }
        AutomaticStepDraft::Draw {
            player,
            from,
            to,
            count,
        } => {
            let at = at.key("draw");
            let player = validate_selector(player, at.clone().key("player"))?;
            let from = validate_ordered_zone(from, context.zones, at.clone().key("from"))?;
            let to = validate_zone_reference(to, context.zones, at.clone().key("to"))?;
            let count = validate_count(*count, at.key("count"))?;
            Ok(AutomaticStep::Draw {
                player,
                from,
                to,
                count,
            })
        }
        AutomaticStepDraft::Move {
            player,
            from,
            to,
            count,
            position,
        } => {
            let at = at.key("move");
            let player = validate_selector(player, at.clone().key("player"))?;
            let from = validate_ordered_zone(from, context.zones, at.clone().key("from"))?;
            let to = validate_zone_reference(to, context.zones, at.clone().key("to"))?;
            let count = validate_count(*count, at.clone().key("count"))?;
            let position = match position.as_str() {
                "top" => Position::Top,
                other => {
                    return fail(
                        at.key("position"),
                        DefinitionErrorKind::UnknownPosition {
                            position: other.to_string(),
                        },
                    )
                }
            };
            Ok(AutomaticStep::Move {
                player,
                from,
                to,
                count,
                position,
            })
        }
        AutomaticStepDraft::If {
            condition,
            then,
            otherwise,
        } => {
            let condition = match condition {
                ConditionDraft::FirstTurn => Condition::FirstTurn,
            };
            let branch = Context {
                nested: true,
                ..*context
            };
            let then = validate_steps(then, &branch, at.clone().key("then"))?;
            let otherwise = validate_steps(otherwise, &branch, at.key("else"))?;
            Ok(AutomaticStep::If {
                condition,
                then,
                otherwise,
            })
        }
    }
}

/// The Player state `state` that a `set_state` at `at` writes `value` to: it must be declared
/// (dangling at `state`) and `value` must have its type (mismatch at `value`).
fn check_player_set(
    schemas: &[PlayerStateSchema],
    state: &str,
    value: &FieldValue,
    at: &DefinitionPath,
) -> Result<PlayerStateId, DefinitionError> {
    let schema = find_player_state(schemas, state, at.clone().key("state"))?;
    if schema.state_type != value.field_type() {
        return fail(
            at.clone().key("value"),
            DefinitionErrorKind::StateValueTypeMismatch {
                state: state.to_string(),
                declared: schema.state_type,
                found: value.field_type(),
            },
        );
    }
    Ok(schema.id.clone())
}

/// The Player state `state` that an `add_state` at `at` adds to: it must be declared (dangling at
/// `state`) and an int (mismatch at `amount`, as for an instance state).
fn check_player_add(
    schemas: &[PlayerStateSchema],
    state: &str,
    at: &DefinitionPath,
) -> Result<PlayerStateId, DefinitionError> {
    let schema = find_player_state(schemas, state, at.clone().key("state"))?;
    if schema.state_type != FieldType::Int {
        return fail(
            at.clone().key("amount"),
            DefinitionErrorKind::StateValueTypeMismatch {
                state: state.to_string(),
                declared: schema.state_type,
                found: FieldType::Int,
            },
        );
    }
    Ok(schema.id.clone())
}

/// The Player-State Schemas, each in order: its id (grammar, duplicate), then its type (only `int`
/// and `bool`) and its `init`, which must have that type (ADR-0041).
fn validate_player_state(
    drafts: &[PlayerStateDraft],
) -> Result<Vec<PlayerStateSchema>, DefinitionError> {
    let list = DefinitionPath::root().key("player_state");
    let mut seen = Seen::new(list.clone());
    let mut schemas = Vec::with_capacity(drafts.len());
    for (index, draft) in drafts.iter().enumerate() {
        check_id(&list, index, "id", &draft.id)?;
        seen.insert(&draft.id, index)?;
        let at = list.clone().id(&draft.id);
        let state_type = match draft.state_type {
            FieldTypeDraft::Int => FieldType::Int,
            FieldTypeDraft::Bool => FieldType::Bool,
            other @ (FieldTypeDraft::Text | FieldTypeDraft::Enum | FieldTypeDraft::EnumSet) => {
                return fail(
                    at.key("type"),
                    DefinitionErrorKind::UnsupportedFieldType { field_type: other },
                )
            }
        };
        if draft.init.field_type() != state_type {
            return fail(
                at.key("init"),
                DefinitionErrorKind::InitializerTypeMismatch {
                    declared: state_type,
                    found: draft.init.field_type(),
                },
            );
        }
        schemas.push(PlayerStateSchema {
            id: PlayerStateId::new(&draft.id),
            state_type,
            init: draft.init.clone(),
        });
    }
    Ok(schemas)
}

/// A count of at least 1.
fn validate_count(count: u32, at: DefinitionPath) -> Result<NonZeroU32, DefinitionError> {
    match NonZeroU32::new(count) {
        Some(count) => Ok(count),
        None => fail(at, DefinitionErrorKind::InvalidCount),
    }
}

/// The `set: { state, value }` of a `draw` effect (ADR-0099), checked as the automatic `set_state`
/// with a zone is.
fn check_drawn_state(
    draft: &DrawnStateDraft,
    card_types: &[CardType],
    at: &DefinitionPath,
) -> Result<DrawnState, DefinitionError> {
    check_state_value(
        card_types,
        &draft.state,
        draft.value.field_type(),
        (at.clone().key("state"), at.clone().key("value")),
    )?;
    Ok(DrawnState {
        state: StateName::new(draft.state.clone()),
        value: draft.value.clone(),
    })
}

/// Checks that some card type declares the instance state `state`, and that every card type that
/// does declares it with the type of `found`. `at` holds the path of a missing state and of a
/// mismatch.
fn check_state_value(
    card_types: &[CardType],
    state: &str,
    found: FieldType,
    at: (DefinitionPath, DefinitionPath),
) -> Result<(), DefinitionError> {
    let (missing_at, mismatch_at) = at;
    let mut declared = card_types
        .iter()
        .flat_map(|card_type| card_type.instance_state.iter())
        .filter(|schema| schema.name.as_str() == state)
        .peekable();
    if declared.peek().is_none() {
        return fail(
            missing_at,
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::InstanceState,
                id: state.to_string(),
            },
        );
    }
    for schema in declared {
        if schema.state_type != found {
            return fail(
                mismatch_at,
                DefinitionErrorKind::StateValueTypeMismatch {
                    state: state.to_string(),
                    declared: schema.state_type,
                    found,
                },
            );
        }
    }
    Ok(())
}

/// A zone reference that cards are taken from (a shuffle, a draw or a move source): the zone must
/// exist and be ordered (ADR-0013).
fn validate_ordered_zone(
    id: &str,
    zones: &[Zone],
    at: DefinitionPath,
) -> Result<ZoneId, DefinitionError> {
    let zone = validate_zone_reference(id, zones, at.clone())?;
    let ordered = zones
        .iter()
        .find(|declared| declared.id == zone)
        .is_some_and(|declared| declared.ordered);
    if ordered {
        Ok(zone)
    } else {
        fail(
            at,
            DefinitionErrorKind::ZoneNotOrdered {
                zone: id.to_string(),
            },
        )
    }
}

fn validate_selector(
    selector: &str,
    at: DefinitionPath,
) -> Result<PlayerSelector, DefinitionError> {
    match selector {
        "each" => Ok(PlayerSelector::Each),
        "active" => Ok(PlayerSelector::Active),
        other => fail(
            at,
            DefinitionErrorKind::UnknownPlayerSelector {
                selector: other.to_string(),
            },
        ),
    }
}

/// A zone reference of a step. A reference that breaks the identifier grammar fails here too,
/// because no declared zone has such an id.
fn validate_zone_reference(
    id: &str,
    zones: &[Zone],
    at: DefinitionPath,
) -> Result<ZoneId, DefinitionError> {
    if zones.iter().any(|zone| zone.id.as_str() == id) {
        Ok(ZoneId::new(id))
    } else {
        fail(
            at,
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: id.to_string(),
            },
        )
    }
}

fn validate_step(
    step: &SetupStepDraft,
    zones: &[Zone],
    card_types: &[CardType],
    inputs: &[DeckInput],
    player_state: &[PlayerStateSchema],
    at: DefinitionPath,
) -> Result<SetupStep, DefinitionError> {
    match step {
        SetupStepDraft::SetPlayerState {
            player,
            state,
            value,
        } => {
            let at = at.key("set_state");
            let player = validate_selector(player, at.clone().key("player"))?;
            let state = check_player_set(player_state, state, value, &at)?;
            Ok(SetupStep::SetPlayerState {
                player,
                state,
                value: value.clone(),
            })
        }
        SetupStepDraft::AddPlayerState {
            player,
            state,
            amount,
        } => {
            let at = at.key("add_state");
            let player = validate_selector(player, at.clone().key("player"))?;
            let state = check_player_add(player_state, state, &at)?;
            let amount = check_literal_amount(amount, at.key("amount"))?;
            Ok(SetupStep::AddPlayerState {
                player,
                state,
                amount,
            })
        }
        SetupStepDraft::Shuffle { player, zone } => {
            let at = at.key("shuffle");
            let player = validate_selector(player, at.clone().key("player"))?;
            let zone = validate_ordered_zone(zone, zones, at.key("zone"))?;
            Ok(SetupStep::Shuffle { player, zone })
        }
        SetupStepDraft::Redraw { player, from, to } => {
            let at = at.key("redraw");
            let player = validate_selector(player, at.clone().key("player"))?;
            let from = validate_ordered_zone(from, zones, at.clone().key("from"))?;
            let to = validate_zone_reference(to, zones, at.key("to"))?;
            Ok(SetupStep::Redraw { player, from, to })
        }
        SetupStepDraft::Draw {
            player,
            from,
            to,
            count,
        } => {
            let at = at.key("draw");
            let player = validate_selector(player, at.clone().key("player"))?;
            let from = validate_ordered_zone(from, zones, at.clone().key("from"))?;
            let to = validate_zone_reference(to, zones, at.clone().key("to"))?;
            let count = match count {
                SetupCountDraft::Fixed(count) => {
                    SetupCount::Fixed(validate_count(*count, at.key("count"))?)
                }
                SetupCountDraft::Field(reference) => {
                    let (card_type, field) =
                        check_setup_count(reference, card_types, inputs, at.key("count"))?;
                    SetupCount::Field { card_type, field }
                }
            };
            Ok(SetupStep::Draw {
                player,
                from,
                to,
                count,
            })
        }
    }
}

/// A field is checked after its name: its type is supported, then `of` is there for an `enum_set`
/// and for no other type, then `of` names a declared Enum (ADR-0101).
fn validate_card_type(
    card_type: &CardTypeDraft,
    enums: &[EnumDefinition],
) -> Result<CardType, DefinitionError> {
    let at = DefinitionPath::root().key("card_types").id(&card_type.id);

    let fields_path = at.clone().key("fields");
    let mut seen = Seen::new(fields_path.clone());
    let mut fields = Vec::with_capacity(card_type.fields.len());
    let mut enum_sets = Vec::new();
    let mut declared = Vec::with_capacity(card_type.fields.len());
    for (index, field) in card_type.fields.iter().enumerate() {
        check_id(&fields_path, index, "name", &field.name)?;
        seen.insert(&field.name, index)?;
        check_not_reserved_name(&field.name, fields_path.clone().index(index).key("name"))?;
        let field_at = at.clone().key("fields").id(&field.name);
        let name = FieldName::new(&field.name);
        declared.push(name.clone());
        if field.field_type != FieldTypeDraft::EnumSet {
            let field_type = supported(field.field_type, field_at.clone())?;
            if field.of.is_some() {
                return fail(field_at.key("of"), DefinitionErrorKind::OfOutsideEnumSet);
            }
            fields.push(FieldSchema { name, field_type });
            continue;
        }
        let Some(of) = &field.of else {
            return fail(field_at, DefinitionErrorKind::EnumSetWithoutEnum);
        };
        let Some(found) = enums.iter().find(|one| one.id.as_str() == of) else {
            return fail(
                field_at.key("of"),
                DefinitionErrorKind::DanglingReference {
                    target: ReferenceTarget::Enum,
                    id: of.clone(),
                },
            );
        };
        enum_sets.push(EnumSetSchema {
            name,
            of: found.id.clone(),
        });
    }

    let states_path = at.clone().key("instance_state");
    let mut seen = Seen::new(states_path.clone());
    let mut instance_state = Vec::with_capacity(card_type.instance_state.len());
    for (index, state) in card_type.instance_state.iter().enumerate() {
        check_id(&states_path, index, "name", &state.name)?;
        seen.insert(&state.name, index)?;
        check_not_reserved_name(&state.name, states_path.clone().index(index).key("name"))?;
        let state_at = at.clone().key("instance_state").id(&state.name);
        instance_state.push(validate_state(state, &fields, state_at)?);
    }

    Ok(CardType {
        id: CardTypeId::new(&card_type.id),
        fields,
        enum_sets,
        declared,
        instance_state,
        allows_effects: card_type.effects,
    })
}

fn validate_state(
    state: &InstanceStateDraft,
    fields: &[FieldSchema],
    at: DefinitionPath,
) -> Result<InstanceStateSchema, DefinitionError> {
    let declared = supported(state.state_type, at.clone())?;
    let init_at = at.key("init");
    let init = match &state.init {
        InitializerDraft::Literal(value) => {
            if value.field_type() != declared {
                return fail(
                    init_at,
                    DefinitionErrorKind::InitializerTypeMismatch {
                        declared,
                        found: value.field_type(),
                    },
                );
            }
            Initializer::Literal(value.clone())
        }
        InitializerDraft::FromField(name) => {
            let from_field_at = init_at.key("from_field");
            let Some(field) = fields.iter().find(|field| field.name.as_str() == name) else {
                return fail(
                    from_field_at,
                    DefinitionErrorKind::FromFieldMissing {
                        field: name.clone(),
                    },
                );
            };
            if field.field_type != declared {
                return fail(
                    from_field_at,
                    DefinitionErrorKind::FromFieldTypeMismatch {
                        field: name.clone(),
                        declared,
                        found: field.field_type,
                    },
                );
            }
            Initializer::FromField(FieldName::new(name))
        }
    };
    Ok(InstanceStateSchema {
        name: StateName::new(&state.name),
        state_type: declared,
        init,
    })
}

fn validate_input(
    input: &DeckInputDraft,
    zones: &[Zone],
    card_types: &[CardType],
) -> Result<DeckInput, DefinitionError> {
    let at = DefinitionPath::root().key("inputs").id(&input.id);

    let card_types_path = at.clone().key("card_types");
    if input.card_types.is_empty() {
        return fail(card_types_path, DefinitionErrorKind::NoCardTypes);
    }
    let mut seen = Seen::new(card_types_path.clone());
    let mut references = Vec::with_capacity(input.card_types.len());
    for (index, id) in input.card_types.iter().enumerate() {
        if !card_types
            .iter()
            .any(|card_type| card_type.id.as_str() == id)
        {
            return fail(
                card_types_path.index(index),
                DefinitionErrorKind::DanglingReference {
                    target: ReferenceTarget::CardType,
                    id: id.clone(),
                },
            );
        }
        seen.insert(id, index)?;
        references.push(CardTypeId::new(id));
    }

    if input.size == 0 {
        return fail(at.key("size"), DefinitionErrorKind::InvalidDeckSize);
    }
    if let Some(max_copies) = input.max_copies {
        if max_copies == 0 || max_copies > input.size {
            return fail(
                at.key("max_copies"),
                DefinitionErrorKind::InvalidMaxCopies {
                    max_copies,
                    size: input.size,
                },
            );
        }
    }

    if !zones.iter().any(|zone| zone.id.as_str() == input.zone) {
        return fail(
            at.key("zone"),
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: input.zone.clone(),
            },
        );
    }

    Ok(DeckInput {
        id: DeckInputId::new(&input.id),
        card_types: references,
        size: input.size,
        max_copies: input.max_copies,
        zone: ZoneId::new(&input.zone),
        shares: None,
    })
}

/// The `shares` of every input that has one, in declared order, once every input is valid, so that
/// an input may name a later one. Per `shares`: `with` is a declared input, not this one, and holds
/// exactly one card; then `field` is an Enum Set of one Enum on every card type of this input and
/// then of that one, each in declared order (ADR-0101). `inputs` are the validated `drafts`.
fn validate_shares(
    drafts: &[DeckInputDraft],
    inputs: &mut [DeckInput],
    card_types: &[CardType],
) -> Result<(), DefinitionError> {
    let mut shared = Vec::with_capacity(inputs.len());
    for (draft, input) in drafts.iter().zip(inputs.iter()) {
        let Some(shares) = &draft.shares else {
            shared.push(None);
            continue;
        };
        let at = DefinitionPath::root()
            .key("inputs")
            .id(&draft.id)
            .key("shares");
        let Some(with) = inputs.iter().find(|one| one.id.as_str() == shares.with) else {
            return fail(
                at.key("with"),
                DefinitionErrorKind::DanglingReference {
                    target: ReferenceTarget::DeckInput,
                    id: shares.with.clone(),
                },
            );
        };
        if with.id == input.id {
            return fail(at.key("with"), DefinitionErrorKind::SharesWithItself);
        }
        if with.size != 1 {
            return fail(
                at.key("with"),
                DefinitionErrorKind::SharesWithSeveralCards { size: with.size },
            );
        }
        check_shared_field(input, with, &shares.field, card_types, at.key("field"))?;
        shared.push(Some(SharedValue {
            field: FieldName::new(&shares.field),
            with: with.id.clone(),
        }));
    }
    for (input, shares) in inputs.iter_mut().zip(shared) {
        input.shares = shares;
    }
    Ok(())
}

/// `name` is an Enum Set of one Enum on every card type of `input` and then of `with`.
fn check_shared_field(
    input: &DeckInput,
    with: &DeckInput,
    name: &str,
    card_types: &[CardType],
    at: DefinitionPath,
) -> Result<(), DefinitionError> {
    let mut first: Option<(&CardTypeId, &EnumId)> = None;
    for id in input.card_types.iter().chain(&with.card_types) {
        let card_type = card_types.iter().find(|card_type| &card_type.id == id);
        let set = card_type.and_then(|card_type| {
            card_type
                .enum_sets
                .iter()
                .find(|set| set.name.as_str() == name)
        });
        let Some(set) = set else {
            let scalar = card_type.is_some_and(|card_type| {
                card_type
                    .fields
                    .iter()
                    .any(|field| field.name.as_str() == name)
                    || card_type
                        .instance_state
                        .iter()
                        .any(|state| state.name.as_str() == name)
            });
            return fail(
                at,
                if scalar {
                    DefinitionErrorKind::NotAnEnumSet {
                        name: name.to_string(),
                    }
                } else {
                    DefinitionErrorKind::DanglingReference {
                        target: ReferenceTarget::FieldOrInstanceState,
                        id: name.to_string(),
                    }
                },
            );
        };
        match first {
            None => first = Some((id, &set.of)),
            Some((first_id, of)) if *of != set.of => {
                return fail(
                    at,
                    DefinitionErrorKind::InconsistentReference {
                        name: name.to_string(),
                        card_type: first_id.as_str().to_string(),
                        other: id.as_str().to_string(),
                    },
                );
            }
            Some(_) => {}
        }
    }
    Ok(())
}
