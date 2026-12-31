//! The Turn cycle: beginning a Turn, running automatic phases, moving between action phases and
//! ending a Turn (ADR-0012, ADR-0042).
//!
//! A Turn begins with `TurnBegan`; then each phase from the first begins with `PhaseBegan` and, if
//! it is automatic, runs its steps in order. The first phase with actions is where the Game waits
//! for the Active Player. `advance_phase` enters each phase after the current one up to the next
//! phase with actions, where the Game waits again. `end_turn` runs every automatic phase after the
//! current one, passes over the action phases among them (a phase begins only when the Game enters
//! it, and the Game waits in an action phase it enters), then begins the next Player's Turn.
//!
//! A `moment` step is a Resolution Point (ADR-0096): the cycle stops there and returns the
//! [`Continuation`] that [`go_on`] takes up once the triggers woken so far have resolved. So all of
//! it is one transition unless one of those asks a Player: then the transition ends at the question,
//! and the Answer goes on with the cycle.

use super::action::Rejection;
use super::decision::{Continuation, TurnGoal};
use super::event::Event;
use super::execution::{Execution, StepError};
use super::lasting;
use super::state::{ApplyError, CardInstanceId};
use crate::player::PlayerId;
use crate::ruleset_definition::{
    AutomaticStep, Condition, DrawnState, EffectPlayer, FieldValue, Phase, PhaseId, PhaseKind,
    Position, ProhibitionId, RulesetDefinition, StateName, ZoneId,
};
use crate::turn::TurnNumber;

/// Begins Turn `turn` for `player`, and runs its phases until the one that waits for actions, or
/// until a Resolution Point. A ruleset without a turn has no phases to run.
pub(super) fn begin_turn(
    definition: &RulesetDefinition,
    execution: &mut Execution,
    player: PlayerId,
    turn: TurnNumber,
) -> Result<Option<Continuation>, StepError> {
    execution.apply(Event::TurnBegan { player, turn })?;
    enter_phases(execution, phases(definition), TurnGoal::ActionPhase)
}

/// Begins the first Turn, for `player`, inside setup: nothing resolves there, so the cycle goes
/// on through every Resolution Point, and the Moments it reaches wake nothing (ADR-0023,
/// ADR-0096).
pub(super) fn begin_first_turn(
    definition: &RulesetDefinition,
    execution: &mut Execution,
    player: PlayerId,
) -> Result<(), StepError> {
    let mut stopped = begin_turn(definition, execution, player, TurnNumber::FIRST)?;
    while let Some(Continuation::Turn {
        phase,
        next_step,
        goal,
    }) = stopped
    {
        stopped = rest_of_turn(definition, execution, &phase, next_step, goal)?;
    }
    Ok(())
}

/// Goes on from a Resolution Point of the Turn cycle: the steps of `phase` from `next_step`, then
/// the later phases up to `goal`, where `NextTurn` begins the next Player's Turn. It stops again
/// at the next Resolution Point.
pub(super) fn go_on(
    definition: &RulesetDefinition,
    execution: &mut Execution,
    phase: &PhaseId,
    next_step: u32,
    goal: TurnGoal,
) -> Result<Option<Continuation>, Rejection> {
    match rest_of_turn(definition, execution, phase, next_step, goal)? {
        None if goal == TurnGoal::NextTurn => begin_next_turn(definition, execution),
        stopped => Ok(stopped),
    }
}

/// The phases of the Turn; none for a ruleset without a turn.
fn phases(definition: &RulesetDefinition) -> &[Phase] {
    definition
        .turn()
        .map_or(&[], |structure| structure.phases())
}

/// The steps of the phase in progress from `next_step`, then the later phases up to `goal`,
/// without beginning the next Turn.
fn rest_of_turn(
    definition: &RulesetDefinition,
    execution: &mut Execution,
    phase: &PhaseId,
    next_step: u32,
    goal: TurnGoal,
) -> Result<Option<Continuation>, StepError> {
    let phases = phases(definition);
    let position = phases
        .iter()
        .position(|candidate| candidate.id() == phase)
        .ok_or(ApplyError::NoTurnInProgress)?;
    let Some((current, later)) = phases.get(position..).and_then(<[Phase]>::split_first) else {
        return Ok(None);
    };
    if let PhaseKind::Automatic(steps) = current.kind() {
        if let Some(stopped) = run_from_step(execution, current, steps, next_step, goal)? {
            return Ok(Some(stopped));
        }
    }
    enter_phases(execution, later, goal)
}

/// Enters `phases` in order: `PhaseBegan`, then the steps of an automatic phase. With the goal
/// `ActionPhase` it stops at the first action phase, which begins, reaching its Moment if it has
/// one; with `NextTurn` the action phases are passed over without beginning (ADR-0042).
fn enter_phases(
    execution: &mut Execution,
    phases: &[Phase],
    goal: TurnGoal,
) -> Result<Option<Continuation>, StepError> {
    for phase in phases {
        match phase.kind() {
            PhaseKind::Automatic(steps) => {
                execution.apply(Event::PhaseBegan {
                    phase: phase.id().clone(),
                })?;
                if let Some(stopped) = run_from_step(execution, phase, steps, 0, goal)? {
                    return Ok(Some(stopped));
                }
            }
            PhaseKind::Actions(_) if goal == TurnGoal::ActionPhase => {
                execution.apply(Event::PhaseBegan {
                    phase: phase.id().clone(),
                })?;
                if let Some(moment) = phase.moment() {
                    execution.apply(Event::MomentReached {
                        player: execution.state.active_player(),
                        moment: moment.clone(),
                    })?;
                }
                return Ok(None);
            }
            PhaseKind::Actions(_) => {}
        }
    }
    Ok(None)
}

/// Runs the steps of `phase` from `next_step`, up to a `moment` step, after which the cycle waits.
fn run_from_step(
    execution: &mut Execution,
    phase: &Phase,
    steps: &[AutomaticStep],
    next_step: u32,
    goal: TurnGoal,
) -> Result<Option<Continuation>, StepError> {
    let start = usize::try_from(next_step).unwrap_or(usize::MAX);
    for (index, step) in steps.iter().enumerate().skip(start) {
        run_step(execution, step)?;
        if matches!(step, AutomaticStep::Moment(_)) {
            return Ok(Some(Continuation::Turn {
                phase: phase.id().clone(),
                next_step: u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX),
                goal,
            }));
        }
    }
    Ok(None)
}

/// The next Player in seat order and the next Turn Number: a typed refusal when there is none.
fn next_turn_of(execution: &Execution) -> Result<(PlayerId, TurnNumber), Rejection> {
    let event_rejected = Rejection::EventRejected;
    let active = execution.state.active_player();
    let Some(next_player) = execution.state.player_order().next_after(active) else {
        return Err(event_rejected(ApplyError::UnknownPlayer { player: active }));
    };
    let Some(turn) = execution.state.turn_number() else {
        return Err(event_rejected(ApplyError::NoTurnInProgress));
    };
    let Some(next_turn) = turn.checked_next() else {
        return Err(Rejection::TurnNumberOverflow);
    };
    Ok((next_player, next_turn))
}

fn begin_next_turn(
    definition: &RulesetDefinition,
    execution: &mut Execution,
) -> Result<Option<Continuation>, Rejection> {
    let (player, turn) = next_turn_of(execution)?;
    Ok(begin_turn(definition, execution, player, turn)?)
}

/// The phases after the current one: where the Game is waiting, which is an action phase of the
/// Turn. Rejected, like a Game that has no Turn in progress, when it is none.
fn phases_after_current<'a>(
    definition: &'a RulesetDefinition,
    execution: &Execution,
) -> Result<&'a [Phase], Rejection> {
    let current = execution.state.phase();
    let phases: &[Phase] = definition
        .turn()
        .map_or(&[], |structure| structure.phases());
    let position = phases
        .iter()
        .position(|phase| Some(phase.id()) == current)
        .ok_or(Rejection::EventRejected(ApplyError::NoTurnInProgress))?;
    Ok(phases.get(position.saturating_add(1)..).unwrap_or(&[]))
}

/// Moves to the next action phase of the Turn: enters each phase after the current one, running
/// the automatic ones, and stops at the first phase with actions (ADR-0042) or at a Resolution
/// Point. A load-checked Ruleset never takes this from the last action phase; if it happens, the
/// Action is rejected before any Event.
pub(super) fn advance_phase(
    definition: &RulesetDefinition,
    execution: &mut Execution,
) -> Result<Option<Continuation>, Rejection> {
    let rest = phases_after_current(definition, execution)?;
    if !rest
        .iter()
        .any(|phase| matches!(phase.kind(), PhaseKind::Actions(_)))
    {
        return Err(Rejection::NoLaterActionPhase);
    }
    Ok(enter_phases(execution, rest, TurnGoal::ActionPhase)?)
}

/// Ends the Turn in progress: runs every phase after the current one, then begins the Turn of the
/// next Player in seat order, one Turn Number later. It stops at the first Resolution Point. What
/// could refuse the next Turn is checked before the first Event, so no Answer to a later pause
/// can fail on it.
pub(super) fn end_turn(
    definition: &RulesetDefinition,
    execution: &mut Execution,
) -> Result<Option<Continuation>, Rejection> {
    next_turn_of(execution)?;
    // Every phase after the current one: the automatic ones run, and the action phases are passed
    // over without beginning (ADR-0042).
    let rest = phases_after_current(definition, execution)?;
    match enter_phases(execution, rest, TurnGoal::NextTurn)? {
        Some(stopped) => Ok(Some(stopped)),
        None => begin_next_turn(definition, execution),
    }
}

fn run_steps(execution: &mut Execution, steps: &[AutomaticStep]) -> Result<(), StepError> {
    for step in steps {
        run_step(execution, step)?;
    }
    Ok(())
}

fn run_step(execution: &mut Execution, step: &AutomaticStep) -> Result<(), StepError> {
    match step {
        AutomaticStep::SetPlayerState {
            player,
            state,
            value,
        } => {
            for player in execution.select(*player) {
                execution.set_player_state(player, state, value)?;
            }
        }
        AutomaticStep::AddPlayerState {
            player,
            state,
            amount,
        } => {
            for player in execution.select(*player) {
                execution.add_player_state(player, state, *amount)?;
            }
        }
        AutomaticStep::Untap {
            player,
            zones,
            unless_prohibited,
        } => {
            let tapped = StateName::new("tapped");
            for player in execution.select(*player) {
                for zone in zones {
                    set_state_in_zone(
                        execution,
                        player,
                        zone,
                        &tapped,
                        &FieldValue::Bool(false),
                        unless_prohibited.as_ref(),
                    )?;
                }
            }
        }
        AutomaticStep::EndLasting(end) => {
            let active = execution.state.active_player();
            let controller = match end.controller() {
                // A loaded step never holds `controller`, which only a Card Effect has.
                EffectPlayer::Active | EffectPlayer::Controller => active,
                EffectPlayer::Opponent => execution
                    .state
                    .opponent_of(active)
                    .ok_or(ApplyError::UnknownPlayer { player: active })?,
            };
            lasting::end(
                execution,
                controller,
                end.duration(),
                end.from_earlier_turns(),
            )?;
        }
        AutomaticStep::SetState {
            player,
            zone,
            state,
            value,
        } => {
            for player in execution.select(*player) {
                set_state_in_zone(execution, player, zone, state, value, None)?;
            }
        }
        AutomaticStep::Draw {
            player,
            from,
            to,
            count,
        } => {
            for player in execution.select(*player) {
                draw(execution, player, from, to, count.get(), None)?;
            }
        }
        AutomaticStep::Move {
            player,
            from,
            to,
            count,
            position,
        } => {
            for player in execution.select(*player) {
                for _ in 0..count.get() {
                    let moved = match position {
                        Position::Top => move_top_card(execution, player, from, to)?,
                    };
                    if moved.is_none() {
                        break;
                    }
                }
            }
        }
        AutomaticStep::Moment(moment) => {
            execution.apply(Event::MomentReached {
                player: execution.state.active_player(),
                moment: moment.clone(),
            })?;
        }
        AutomaticStep::If {
            condition,
            then,
            otherwise,
        } => {
            let branch = if holds(execution, *condition) {
                then
            } else {
                otherwise
            };
            run_steps(execution, branch)?;
        }
    }
    Ok(())
}

/// Whether a condition holds in the current state.
fn holds(execution: &Execution, condition: Condition) -> bool {
    match condition {
        Condition::FirstTurn => execution.state.turn_number() == Some(TurnNumber::FIRST),
    }
}

/// Draws for `player`: moves `count` cards one at a time from the Top of `from` onto the Top of
/// `to`, setting the Drawn State `set` on each as it arrives, before the next one moves (ADR-0099).
/// An empty `from` emits `DrawFromEmptyZone` and stops (ADR-0014).
pub(super) fn draw(
    execution: &mut Execution,
    player: PlayerId,
    from: &ZoneId,
    to: &ZoneId,
    count: u32,
    set: Option<&DrawnState>,
) -> Result<(), ApplyError> {
    for _ in 0..count {
        let Some(card) = move_top_card(execution, player, from, to)? else {
            execution.apply(Event::DrawFromEmptyZone {
                player,
                zone: from.clone(),
            })?;
            break;
        };
        if let Some(set) = set {
            if changes(execution, card, set.state(), set.value()) {
                execution.apply(Event::CardStateChanged {
                    card,
                    state: set.state().clone(),
                    value: set.value().clone(),
                })?;
            }
        }
    }
    Ok(())
}

/// Whether setting `state` to `value` on `card` changes it: the card has the state, with another
/// value.
fn changes(
    execution: &Execution,
    card: CardInstanceId,
    state: &StateName,
    value: &FieldValue,
) -> bool {
    execution
        .state
        .card(card)
        .and_then(|instance| instance.state_value(state))
        .is_some_and(|current| current != value)
}

/// Moves the Top card of `from` onto the Top of `to` and returns it. Returns `None`, changing
/// nothing, if `from` is empty.
fn move_top_card(
    execution: &mut Execution,
    player: PlayerId,
    from: &ZoneId,
    to: &ZoneId,
) -> Result<Option<CardInstanceId>, ApplyError> {
    let Some(card) = execution.cards_of(player, from)?.last().copied() else {
        return Ok(None);
    };
    execution.apply(Event::CardMoved {
        card,
        player,
        from: from.clone(),
        to: to.clone(),
    })?;
    Ok(Some(card))
}

/// Sets `state` to `value` on the cards of a zone, bottom first, that have the state and do not
/// have that value yet, except those a Lasting Effect forbids `unless_prohibited` (ADR-0086).
fn set_state_in_zone(
    execution: &mut Execution,
    player: PlayerId,
    zone: &ZoneId,
    state: &StateName,
    value: &FieldValue,
    unless_prohibited: Option<&ProhibitionId>,
) -> Result<(), ApplyError> {
    let changing: Vec<_> = execution
        .cards_of(player, zone)?
        .into_iter()
        .filter(|&card| {
            changes(execution, card, state, value)
                && !unless_prohibited
                    .is_some_and(|prohibition| execution.state.is_prohibited(card, prohibition))
        })
        .collect();
    for card in changing {
        execution.apply(Event::CardStateChanged {
            card,
            state: state.clone(),
            value: value.clone(),
        })?;
    }
    Ok(())
}
