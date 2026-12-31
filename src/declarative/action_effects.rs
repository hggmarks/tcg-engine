//! Paying the costs and running the effects of an Action Definition (ADR-0015, ADR-0016).
//!
//! Everything here runs on the Execution's clone of the GameState, so an Action that fails half
//! way changes nothing (ADR-0002). Refs were resolved to a field or an instance state when the
//! definition was validated; here they only read that value.
//!
//! The same code runs the `do` of a Card Effect. A list may stop at a Choice, and a `use_effect`
//! runs the list of a Named Card Effect in place (ADR-0090).

use super::action::Rejection;
use super::arguments::{self, BoundCards};
use super::creation::DeclarativeRuleset;
use super::decision::{
    Answer, BoundName, Branch, BranchKind, Continuation, DecisionKind, EffectPath,
};
use super::event::Event;
use super::execution::Execution;
use super::expression;
use super::lasting::{self, ActiveChange, LastingEffect};
use super::state::{ApplyError, CardInstanceId, GameState};
use super::turn_cycle;
use crate::card_catalog::CardEffect;
use crate::player::PlayerId;
use crate::ruleset_definition::{
    Amount, Cost, Decider, DurationId, Effect, EffectPlayer, EndLasting, Face, FieldValue,
    LastingChange, NamedEffectId, ParamName, PlayerStateId, PlayerTarget, StateName, ZoneId,
};

/// Pays one cost on behalf of `player`, the acting Player.
pub(super) fn pay(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    bound: &BoundCards,
    player: PlayerId,
    cost: &Cost,
) -> Result<(), Rejection> {
    match cost {
        // A cost reaches no Resolution Point: the triggers it wakes resolve where those of the
        // other costs do (ADR-0096).
        Cost::Moment(moment) => execution
            .apply(Event::MomentReached {
                player,
                moment: moment.clone(),
            })
            .map_err(Rejection::EventRejected),
        Cost::Tap { zone, count } => {
            let value = expression::tap_count(ruleset, &execution.state, bound, count)?;
            let Ok(required) = u64::try_from(value) else {
                return Err(Rejection::NegativeCount { value });
            };
            tap(execution, player, zone, required)
        }
        Cost::TapCard { card } => tap_card(execution, bound, card.param()),
        Cost::Move { card, to, face } => move_card(execution, bound, card.param(), to, *face),
        Cost::Turn { card, face } => turn_card(execution, bound, card.param(), *face),
        Cost::SetPlayerState {
            player,
            state,
            value,
        } => set_player_state(execution, bound, *player, state, value),
        Cost::AddPlayerState {
            player,
            state,
            amount,
        } => add_player_state(ruleset, execution, bound, *player, state, amount),
    }
}

/// Sets the Player state `state` of each Player `target` names to `value`, in seat order for
/// `each`.
fn set_player_state(
    execution: &mut Execution,
    bound: &BoundCards,
    target: PlayerTarget,
    state: &PlayerStateId,
    value: &FieldValue,
) -> Result<(), Rejection> {
    for player in expression::target_players(&execution.state, bound, target)? {
        execution
            .set_player_state(player, state, value)
            .map_err(Rejection::EventRejected)?;
    }
    Ok(())
}

/// Adds `amount` to the int Player state `state` of each Player `target` names, with checked
/// arithmetic: an overflow refuses the whole Action. The amount is evaluated once, before anyone
/// changes, so every target gets the same amount (ADR-0041).
fn add_player_state(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    bound: &BoundCards,
    target: PlayerTarget,
    state: &PlayerStateId,
    amount: &Amount,
) -> Result<(), Rejection> {
    let amount = expression::amount(ruleset, &execution.state, bound, amount)?;
    for player in expression::target_players(&execution.state, bound, target)? {
        execution.add_player_state(player, state, amount)?;
    }
    Ok(())
}

/// Taps the card bound to `param`, which must be untapped.
fn tap_card(
    execution: &mut Execution,
    bound: &BoundCards,
    param: &ParamName,
) -> Result<(), Rejection> {
    let card = bound.card(param)?;
    let tapped = StateName::new("tapped");
    match execution
        .state
        .card(card)
        .and_then(|instance| instance.state_value(&tapped))
    {
        Some(FieldValue::Bool(false)) => {}
        Some(FieldValue::Bool(true)) => return Err(Rejection::CardAlreadyTapped { card }),
        _ => return Err(Rejection::CardDataMismatch { card }),
    }
    execution
        .apply(Event::CardStateChanged {
            card,
            state: tapped,
            value: FieldValue::Bool(true),
        })
        .map_err(Rejection::EventRejected)
}

/// Moves the card bound to `param` from the zone it is in onto the Top of `to`, a zone of its
/// owner: a `CardMoved`, which lands it face-up, or a `CardMovedFaceDown` for `Face::Down`
/// (ADR-0047).
fn move_card(
    execution: &mut Execution,
    bound: &BoundCards,
    param: &ParamName,
    to: &ZoneId,
    face: Face,
) -> Result<(), Rejection> {
    let card = bound.card(param)?;
    let (Some(from), Some(instance)) = (execution.state.zone_of(card), execution.state.card(card))
    else {
        return Err(Rejection::CardDataMismatch { card });
    };
    let (player, from, to) = (instance.owner(), from.clone(), to.clone());
    let event = match face {
        Face::Up => Event::CardMoved {
            card,
            player,
            from,
            to,
        },
        Face::Down => Event::CardMovedFaceDown {
            card,
            player,
            from,
            to,
        },
    };
    execution.apply(event).map_err(Rejection::EventRejected)
}

/// Turns the card bound to `param` to `face`, in place: a `CardTurned` only when the Face changes
/// (ADR-0047).
fn turn_card(
    execution: &mut Execution,
    bound: &BoundCards,
    param: &ParamName,
    face: Face,
) -> Result<(), Rejection> {
    let card = bound.card(param)?;
    let Some(instance) = execution.state.card(card) else {
        return Err(Rejection::CardDataMismatch { card });
    };
    if instance.face() == face {
        return Ok(());
    }
    execution
        .apply(Event::CardTurned { card, face })
        .map_err(Rejection::EventRejected)
}

/// Taps the first `count` untapped cards of the acting Player's `zone`, in list order. A card is
/// untapped when its card type declares `tapped` and the value is false.
fn tap(
    execution: &mut Execution,
    player: PlayerId,
    zone: &ZoneId,
    required: u64,
) -> Result<(), Rejection> {
    let tapped = StateName::new("tapped");
    let untapped: Vec<CardInstanceId> = execution
        .cards_of(player, zone)
        .map_err(Rejection::EventRejected)?
        .into_iter()
        .filter(|&candidate| {
            execution
                .state
                .card(candidate)
                .and_then(|instance| instance.state_value(&tapped))
                == Some(&FieldValue::Bool(false))
        })
        .collect();
    let available = u64::try_from(untapped.len()).unwrap_or(u64::MAX);
    if required > available {
        return Err(Rejection::NotEnoughUntappedCards {
            zone: zone.clone(),
            required,
            available,
        });
    }
    let required = usize::try_from(required).unwrap_or(usize::MAX);
    for card in untapped.into_iter().take(required) {
        execution
            .apply(Event::CardStateChanged {
                card,
                state: tapped.clone(),
                value: FieldValue::Bool(true),
            })
            .map_err(Rejection::EventRejected)?;
    }
    Ok(())
}

/// Where a list stopped at a Resolution Point (ADR-0096).
#[derive(Debug)]
pub(super) enum Stop {
    /// After its `moment` effect at index `at`, a top-level one, with these names in scope.
    Effect { at: u32, bound: Vec<BoundName> },
    /// In the Turn cycle, which `end_turn` or `advance_phase` took up.
    Turn(Continuation),
}

/// How running effects ended: to the end, at a Choice that asks a Player (ADR-0033), at a
/// Resolution Point (ADR-0096), or early because a Card Choice had no Candidate (ADR-0034).
#[derive(Debug)]
pub(super) enum Flow {
    Done,
    Stopped(Stop),
    Paused(Pause),
    /// A Card Choice had no Candidate: the rest of the whole `do` is skipped, every enclosing list
    /// included. Nothing runs after it; the Events emitted so far stand.
    Skipped,
}

/// A Choice reached: who is asked, what for, where in the list it is, and the names in scope there.
#[derive(Debug)]
pub(super) struct Pause {
    pub(super) decider: PlayerId,
    pub(super) kind: DecisionKind,
    /// The Choice, or, when `used` is there, the `use_effect` that ran the list holding it.
    pub(super) at: EffectPath,
    /// The names in scope there, in binding order, `self` left out.
    pub(super) bound: Vec<BoundName>,
    /// The Choice inside the Named Card Effect that the `use_effect` at `at` runs.
    pub(super) used: Option<Box<UsedPause>>,
}

/// Where the Named Card Effect of a `use_effect` is paused (ADR-0090).
#[derive(Debug)]
pub(super) struct UsedPause {
    pub(super) card: CardInstanceId,
    pub(super) effect: NamedEffectId,
    pub(super) at: EffectPath,
    pub(super) bound: Vec<BoundName>,
}

impl Pause {
    /// The same pause seen from one list out: the effect at `branch` was entered on the way to it.
    fn entered(mut self, branch: Branch) -> Pause {
        self.at.branches.insert(0, branch);
        self
    }
}

/// An index of an effect list as a path number. No list is long enough to saturate it.
fn number(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

/// Runs one effect of an activated ability. A Choice is never expected there (validation refuses
/// it), so a pause is an internal inconsistency.
pub(super) fn run(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    bound: &BoundCards,
    effect: &Effect,
) -> Result<(), Rejection> {
    match run_at(ruleset, execution, bound, effect, 0)? {
        Flow::Done => Ok(()),
        Flow::Paused(_) | Flow::Skipped | Flow::Stopped(_) => {
            Err(Rejection::ChoiceOutsideTriggeredEffect)
        }
    }
}

/// Runs `effects` in order, from the one at `start`, stopping at the first Choice, at a
/// Resolution Point or when a Card Choice has no Candidate. The index of an effect in a path is its index in `effects`.
pub(super) fn run_from(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    bound: &BoundCards,
    effects: &[Effect],
    start: usize,
) -> Result<Flow, Rejection> {
    for (index, effect) in effects.iter().enumerate().skip(start) {
        match run_at(ruleset, execution, bound, effect, index)? {
            Flow::Done => {}
            stopped @ (Flow::Paused(_) | Flow::Skipped | Flow::Stopped(_)) => return Ok(stopped),
        }
    }
    Ok(Flow::Done)
}

/// Goes on with a list after its `moment` effect at index `at`, once the queue of the
/// Resolution Point is empty (ADR-0096). `bound` holds `self` or the params of the action;
/// `names` are those the Card Choices before the `moment` bound.
pub(super) fn run_after(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    bound: &BoundCards,
    body: &[Effect],
    at: u32,
    names: &[BoundName],
) -> Result<Flow, Rejection> {
    let after = usize::try_from(at)
        .map_err(|_| mismatch(bound))?
        .saturating_add(1);
    let scope = level_scope(bound, body, after, names)?;
    run_from(ruleset, execution, &scope, body, after)
}

/// The list an effect enters through `into`: `then` or `else` of an `if`, an option of a Choice.
fn branch_of<'a>(effect: &'a Effect, into: &BranchKind) -> Option<&'a [Effect]> {
    match (effect, into) {
        (Effect::If { then, .. }, BranchKind::Then) => Some(then),
        (Effect::If { otherwise, .. }, BranchKind::Else) => Some(otherwise),
        (Effect::ChooseOne { options, .. }, BranchKind::Option(option)) => options
            .get(usize::try_from(*option).ok()?)
            .map(Vec::as_slice),
        _ => None,
    }
}

/// The Choice at `at` in `body`, a list of effects; `None` when `at` does not lead to a Choice.
pub(super) fn choice_at<'a>(body: &'a [Effect], at: &EffectPath) -> Option<&'a Effect> {
    let mut list = body;
    for branch in &at.branches {
        let effect = list.get(usize::try_from(branch.effect).ok()?)?;
        list = branch_of(effect, &branch.into)?;
    }
    match list.get(usize::try_from(at.choice).ok()?)? {
        choice @ (Effect::ChooseOne { .. } | Effect::ChooseCard { .. }) => Some(choice),
        _ => None,
    }
}

/// The scope at `list[upto]`: `outer` plus the names the Card Choices of `list[..upto]` bound, each
/// with the card `names` holds for it. A missing name is an inconsistency (ADR-0034).
fn level_scope(
    outer: &BoundCards,
    list: &[Effect],
    upto: usize,
    names: &[BoundName],
) -> Result<BoundCards, Rejection> {
    let mut scope = outer.clone();
    for effect in list.iter().take(upto) {
        if let Effect::ChooseCard { param, .. } = effect {
            let Some(bound) = names.iter().find(|bound| &bound.name == param.name()) else {
                return Err(mismatch(outer));
            };
            scope = scope.with(bound.name.clone(), bound.card);
        }
    }
    Ok(scope)
}

/// An inconsistency of a pause: named by the card of `self` when the list has one, as an action's
/// `effects` have none (ADR-0090).
pub(super) fn mismatch(bound: &BoundCards) -> Rejection {
    match bound.card(&ParamName::new("self")) {
        Ok(card) => Rejection::CardDataMismatch { card },
        Err(_) => Rejection::PausedEffectMismatch,
    }
}

/// What a paused list goes on from.
#[derive(Debug, Clone, Copy)]
pub(super) enum From {
    /// The Choice it is paused at was answered with this.
    Answered(Answer),
    /// The Named Card Effect of the `use_effect` it waits at ended.
    Returned,
}

/// Goes on with a paused list from the effect at `at`: after an Answer, an option runs and a card
/// is bound; after a `use_effect`, nothing more. Then the rest of each enclosing list goes on,
/// innermost first. No `if` on the path is read again: the path says which branch the pause was in.
/// It may pause again, at a path of its own, or end early at a Card Choice with no Candidate.
///
/// `bound` holds `self` or the params of the action; `names` are those the pause kept. The scope of
/// each list is rebuilt from the Card Choices before the path in it, so the names bound inside a
/// branch never reach the list that follows it (ADR-0034).
pub(super) fn resume(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    bound: &BoundCards,
    body: &[Effect],
    at: &EffectPath,
    from: From,
    names: &[BoundName],
) -> Result<Flow, Rejection> {
    let resumption = Resumption {
        ruleset,
        names,
        from,
        choice: at.choice,
    };
    resumption.resume_in(execution, bound, body, &at.branches)
}

/// What is the same at every level of a resumption.
struct Resumption<'a> {
    ruleset: &'a DeclarativeRuleset,
    names: &'a [BoundName],
    from: From,
    choice: u32,
}

impl Resumption<'_> {
    fn resume_in(
        &self,
        execution: &mut Execution,
        outer: &BoundCards,
        list: &[Effect],
        branches: &[Branch],
    ) -> Result<Flow, Rejection> {
        let position = |index: u32| usize::try_from(index).map_err(|_| mismatch(outer));
        match branches.split_first() {
            None => {
                let choice = position(self.choice)?;
                let scope = level_scope(outer, list, choice, self.names)?;
                let after = choice.saturating_add(1);
                match (list.get(choice), self.from) {
                    (
                        Some(effect @ Effect::ChooseOne { .. }),
                        From::Answered(Answer::Option(option)),
                    ) => {
                        let Some(chosen) = branch_of(effect, &BranchKind::Option(option)) else {
                            return Err(mismatch(outer));
                        };
                        match run_from(self.ruleset, execution, &scope, chosen, 0)? {
                            Flow::Done => {}
                            Flow::Paused(pause) => {
                                let entered = Branch {
                                    effect: number(choice),
                                    into: BranchKind::Option(option),
                                };
                                return Ok(Flow::Paused(pause.entered(entered)));
                            }
                            Flow::Skipped => return Ok(Flow::Skipped),
                            // A `moment` is only a top-level effect (ADR-0096).
                            Flow::Stopped(_) => return Err(mismatch(outer)),
                        }
                        run_from(self.ruleset, execution, &scope, list, after)
                    }
                    (
                        Some(Effect::ChooseCard { param, .. }),
                        From::Answered(Answer::Card(picked)),
                    ) => {
                        let scope = scope.with(param.name().clone(), picked);
                        run_from(self.ruleset, execution, &scope, list, after)
                    }
                    (Some(Effect::UseEffect { .. }), From::Returned) => {
                        run_from(self.ruleset, execution, &scope, list, after)
                    }
                    _ => Err(mismatch(outer)),
                }
            }
            Some((branch, rest)) => {
                let at = position(branch.effect)?;
                let level = level_scope(outer, list, at, self.names)?;
                let Some(inner) = list
                    .get(at)
                    .and_then(|effect| branch_of(effect, &branch.into))
                else {
                    return Err(mismatch(outer));
                };
                match self.resume_in(execution, &level, inner, rest)? {
                    Flow::Done => {}
                    Flow::Paused(pause) => {
                        return Ok(Flow::Paused(pause.entered(branch.clone())));
                    }
                    Flow::Skipped => return Ok(Flow::Skipped),
                    Flow::Stopped(_) => return Err(mismatch(outer)),
                }
                run_from(self.ruleset, execution, &level, list, at.saturating_add(1))
            }
        }
    }
}

/// The `do` of the Named Card Effect `effect` of `card`; `None` when the card has none.
pub(super) fn named_body<'a>(
    ruleset: &'a DeclarativeRuleset,
    state: &GameState,
    card: CardInstanceId,
    effect: &NamedEffectId,
) -> Result<Option<&'a [Effect]>, Rejection> {
    let definition = state
        .card(card)
        .and_then(|instance| ruleset.catalog().card(instance.definition()))
        .ok_or(Rejection::CardDataMismatch { card })?;
    Ok(definition.effects().iter().find_map(|held| match held {
        CardEffect::Named(named) if named.name() == effect => Some(named.body()),
        _ => None,
    }))
}

/// Use Effect (ADR-0090): the `do` of the Named Card Effect `effect` of `card` runs here, with
/// `self` bound to the card and no acting Player, so no name of the list around it is in its scope
/// and it adds none. A card without it does nothing. A Card Choice with no Candidate ends that `do`
/// alone.
fn use_effect(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    card: CardInstanceId,
    effect: &NamedEffectId,
    index: usize,
    bound: &BoundCards,
) -> Result<Flow, Rejection> {
    let Some(body) = named_body(ruleset, &execution.state, card, effect)? else {
        return Ok(Flow::Done);
    };
    let own = BoundCards::of(ParamName::new("self"), card);
    match run_from(ruleset, execution, &own, body, 0)? {
        Flow::Done | Flow::Skipped => Ok(Flow::Done),
        // A Card Effect reaches no Moment (ADR-0096).
        Flow::Stopped(_) => Err(mismatch(&own)),
        Flow::Paused(inner) => Ok(Flow::Paused(Pause {
            decider: inner.decider,
            kind: inner.kind,
            at: EffectPath {
                branches: Vec::new(),
                choice: number(index),
            },
            bound: bound.names(),
            used: Some(Box::new(UsedPause {
                card,
                effect: effect.clone(),
                at: inner.at,
                bound: inner.bound,
            })),
        })),
    }
}

/// Runs the effect at `index` of its list. An `if` runs the effects of the branch its condition
/// picks, on the state the effects before it produced; `end_turn` is the Turn cycle's. A Choice
/// stops the run and says who is asked.
fn run_at(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    bound: &BoundCards,
    effect: &Effect,
    index: usize,
) -> Result<Flow, Rejection> {
    match effect {
        Effect::EndTurn => turn_cycle::end_turn(ruleset.definition(), execution).map(turned),
        Effect::AdvancePhase => {
            turn_cycle::advance_phase(ruleset.definition(), execution).map(turned)
        }
        Effect::Moment(moment) => {
            let player = controller_of(&execution.state, bound)?;
            execution
                .apply(Event::MomentReached {
                    player,
                    moment: moment.clone(),
                })
                .map_err(Rejection::EventRejected)?;
            Ok(Flow::Stopped(Stop::Effect {
                at: number(index),
                bound: bound.names(),
            }))
        }
        Effect::Move { card, to, face } => {
            move_card(execution, bound, card.param(), to, *face)?;
            Ok(Flow::Done)
        }
        Effect::Turn { card, face } => {
            turn_card(execution, bound, card.param(), *face)?;
            Ok(Flow::Done)
        }
        Effect::Rebind { param, card } => {
            let card = bound.card(card.param())?;
            let Some(zone) = execution.state.zone_of(card).cloned() else {
                return Err(Rejection::CardDataMismatch { card });
            };
            execution
                .apply(Event::OpeningItemRebound {
                    param: param.clone(),
                    card,
                    zone,
                })
                .map_err(Rejection::EventRejected)?;
            Ok(Flow::Done)
        }
        Effect::SetState { card, state, value } => {
            let card = bound.card(card.param())?;
            change_state(execution, card, state, value.clone()).map(done)
        }
        Effect::AddState {
            card,
            state,
            amount,
        } => {
            let card = bound.card(card.param())?;
            let amount = expression::amount(ruleset, &execution.state, bound, amount)?;
            let Some(FieldValue::Int(current)) = execution
                .state
                .card(card)
                .and_then(|instance| instance.state_value(state))
            else {
                return Err(Rejection::CardDataMismatch { card });
            };
            let Some(sum) = current.checked_add(amount) else {
                return Err(Rejection::StateOverflow {
                    card,
                    state: state.clone(),
                });
            };
            change_state(execution, card, state, FieldValue::Int(sum)).map(done)
        }
        Effect::SetPlayerState {
            player,
            state,
            value,
        } => {
            set_player_state(execution, bound, *player, state, value)?;
            Ok(Flow::Done)
        }
        Effect::AddPlayerState {
            player,
            state,
            amount,
        } => {
            add_player_state(ruleset, execution, bound, *player, state, amount)?;
            Ok(Flow::Done)
        }
        Effect::Draw {
            player,
            from,
            to,
            count,
            set,
        } => {
            let player = effect_player(execution, bound, *player)?;
            // The count is read when the draw runs (ADR-0072): a negative value refuses the Action,
            // 0 draws nothing (no Event, no draw-from-empty fact).
            let value = expression::draw_count(ruleset, &execution.state, bound, count)?;
            let Ok(cards) = u64::try_from(value) else {
                return Err(Rejection::NegativeCount { value });
            };
            if cards == 0 {
                return Ok(Flow::Done);
            }
            let cards = u32::try_from(cards).unwrap_or(u32::MAX);
            turn_cycle::draw(execution, player, from, to, cards, set.as_ref())
                .map(done)
                .map_err(Rejection::EventRejected)
        }
        Effect::If {
            condition,
            then,
            otherwise,
        } => {
            let (branch, into) = if expression::holds(ruleset, &execution.state, bound, condition)?
            {
                (then, BranchKind::Then)
            } else {
                (otherwise, BranchKind::Else)
            };
            match run_from(ruleset, execution, bound, branch, 0)? {
                Flow::Done => Ok(Flow::Done),
                Flow::Paused(pause) => Ok(Flow::Paused(pause.entered(Branch {
                    effect: number(index),
                    into,
                }))),
                Flow::Skipped => Ok(Flow::Skipped),
                Flow::Stopped(_) => Err(mismatch(bound)),
            }
        }
        Effect::Lasting {
            card,
            duration,
            change,
        } => {
            let card = bound.card(card.param())?;
            begin_lasting(ruleset, execution, bound, card, duration, change)?;
            Ok(Flow::Done)
        }
        Effect::EndLasting(end) => {
            end_lasting(execution, bound, end)?;
            Ok(Flow::Done)
        }
        Effect::ChooseOne { decider, .. } => Ok(Flow::Paused(Pause {
            decider: decider_player(execution, bound, *decider)?,
            kind: DecisionKind::Option,
            at: EffectPath {
                branches: Vec::new(),
                choice: number(index),
            },
            bound: bound.names(),
            used: None,
        })),
        Effect::ChooseCard { decider, param } => {
            // The Candidates are those of an action param for the controller, on the GameState of
            // this moment, with the params or `self` and the earlier names readable (ADR-0034).
            let controller = controller_of(&execution.state, bound)?;
            let candidates =
                arguments::candidates(ruleset, &execution.state, controller, bound, param);
            if candidates.is_empty() {
                return Ok(Flow::Skipped);
            }
            Ok(Flow::Paused(Pause {
                decider: decider_player(execution, bound, *decider)?,
                kind: DecisionKind::Card,
                at: EffectPath {
                    branches: Vec::new(),
                    choice: number(index),
                },
                bound: bound.names(),
                used: None,
            }))
        }
        Effect::UseEffect { card, effect } => {
            let card = bound.card(card.param())?;
            use_effect(ruleset, execution, card, effect, index, bound)
        }
    }
}

/// The one Player an effect acts for (ADR-0071).
fn effect_player(
    execution: &Execution,
    bound: &BoundCards,
    player: EffectPlayer,
) -> Result<PlayerId, Rejection> {
    let target = match player {
        EffectPlayer::Controller => PlayerTarget::Controller,
        EffectPlayer::Active => PlayerTarget::Active,
        EffectPlayer::Opponent => PlayerTarget::Opponent,
    };
    expression::target_players(&execution.state, bound, target)?
        .first()
        .copied()
        .ok_or(Rejection::ExpressionTypeMismatch)
}

/// Begins a Lasting Effect on `card` (ADR-0086). The amount of a `modify` is evaluated now and
/// stored; an amount of 0 begins nothing. The controller is that of the list (`controller_of`).
fn begin_lasting(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    bound: &BoundCards,
    card: CardInstanceId,
    duration: &DurationId,
    change: &LastingChange,
) -> Result<(), Rejection> {
    let change = match change {
        LastingChange::Modify { field, amount } => {
            let amount = expression::amount(ruleset, &execution.state, bound, amount)?;
            if amount == 0 {
                return Ok(());
            }
            ActiveChange::Modify {
                field: field.clone(),
                amount,
            }
        }
        LastingChange::Prohibit(prohibition) => ActiveChange::Prohibit {
            prohibition: prohibition.clone(),
        },
    };
    let controller = controller_of(&execution.state, bound)?;
    let turn = execution
        .state
        .turn_number()
        .ok_or(Rejection::EventRejected(ApplyError::NoTurnInProgress))?;
    let effect = LastingEffect {
        card,
        controller,
        duration: duration.clone(),
        change,
        turn,
    };
    execution
        .apply(Event::LastingEffectBegan { effect })
        .map_err(Rejection::EventRejected)
}

/// Runs an `end_lasting` effect of an action.
fn end_lasting(
    execution: &mut Execution,
    bound: &BoundCards,
    end: &EndLasting,
) -> Result<(), Rejection> {
    let controller = effect_player(execution, bound, end.controller())?;
    lasting::end(
        execution,
        controller,
        end.duration(),
        end.from_earlier_turns(),
    )
    .map_err(Rejection::EventRejected)
}

/// The Player a Choice asks: the controller of the list for `controller`, the other Player for
/// `opponent`.
fn decider_player(
    execution: &Execution,
    bound: &BoundCards,
    decider: Decider,
) -> Result<PlayerId, Rejection> {
    let controller = controller_of(&execution.state, bound)?;
    match decider {
        Decider::Controller => Ok(controller),
        Decider::Opponent => execution
            .state
            .player_order()
            .players()
            .iter()
            .copied()
            .find(|&other| other != controller)
            .ok_or_else(|| mismatch(bound)),
    }
}

/// An effect that ran to its end.
fn done(_: ()) -> Flow {
    Flow::Done
}

/// An effect that took up the Turn cycle: it stopped at a Resolution Point, or ran to its end.
fn turned(stopped: Option<Continuation>) -> Flow {
    match stopped {
        Some(continuation) => Flow::Stopped(Stop::Turn(continuation)),
        None => Flow::Done,
    }
}

/// The controller of a list of effects: the acting Player of an action, the owner of `self` in a
/// Card Effect.
pub(super) fn controller_of(state: &GameState, bound: &BoundCards) -> Result<PlayerId, Rejection> {
    if let Some(player) = bound.acting() {
        return Ok(player);
    }
    let card = bound.card(&ParamName::new("self"))?;
    let Some(instance) = state.card(card) else {
        return Err(Rejection::CardDataMismatch { card });
    };
    Ok(instance.owner())
}

/// Sets the instance state `state` of `card` to `value` if it changes: an unchanged value emits no
/// Event.
fn change_state(
    execution: &mut Execution,
    card: CardInstanceId,
    state: &StateName,
    value: FieldValue,
) -> Result<(), Rejection> {
    let current = execution
        .state
        .card(card)
        .and_then(|instance| instance.state_value(state));
    if current == Some(&value) {
        return Ok(());
    }
    execution
        .apply(Event::CardStateChanged {
            card,
            state: state.clone(),
            value,
        })
        .map_err(Rejection::EventRejected)
}
