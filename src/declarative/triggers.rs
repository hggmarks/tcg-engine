//! Resolving triggered Card Effects against the Events of a transition (ADR-0023, ADR-0033).
//!
//! The Events of the transition are scanned in order, from its first, cost Events included. An
//! Event that matches the trigger of a card enqueues it, first in first out; the front of the queue
//! fires by evaluating its `if` and running its `do`, and the Events it emits are scanned in turn.
//! Resolution ends when every Event was scanned and the queue is empty. Eligibility is decided when
//! an Event is scanned: a trigger once enqueued fires even if its card has moved since, unless the
//! ruleset says it is lost when its card moves (ADR-0097), and only its `if` is read when it fires.
//!
//! A Resolution Point (ADR-0096) is where a `moment` step or effect stops its list: what is left of
//! it waits in the `then` of the Resolution while the queue empties, cascades included, and goes on
//! after, the last one that stopped first.
//!
//! A `do` may reach a Choice, which pauses the Resolution. It spans the Answers that follow: the
//! queue, the Events not yet scanned and the Trigger Cap count are carried by the
//! [`PausedResolution`], and [`resume`] goes on from them. The Events of a paused `do` are scanned
//! only after the `do` completes, together with those after the pause, so a pause changes no order.
//!
//! The `effects` of an action may reach a Choice too, before any Event of the transition was
//! scanned: [`pause_action`] carries them all, so no trigger fires until the effects are over
//! (ADR-0090).

use std::collections::VecDeque;

use super::action::Rejection;
use super::action_effects::{self, Flow, From, Stop};
use super::arguments::{self, BoundCards};
use super::creation::DeclarativeRuleset;
use super::decision::{
    Answer, BoundName, Continuation, DecisionKind, EffectPath, EffectSource, PausedFrame,
    PausedResolution, QueuedTrigger,
};
use super::event::Event;
use super::execution::Execution;
use super::expression;
use super::stack::{StackItem, StackSource};
use super::state::{CardInstance, CardInstanceId, GameState};
use super::turn_cycle;
use crate::card_catalog::{CardEffect, RelativePlayer, TriggerMatcher, TriggeredCardEffect};
use crate::player::PlayerId;
use crate::ruleset_definition::{ActionId, Effect, Face, ParamName, SetupStep};

/// The Trigger Cap: the hard limit of trigger resolutions in one Resolution, which spans the pauses
/// it makes (ADR-0023, ADR-0033).
pub(super) const TRIGGER_CAP: u32 = 100;

/// A Resolution that stopped at a Choice: who is asked, for what, and what goes on afterwards.
#[derive(Debug)]
pub(super) struct Pause {
    pub(super) decider: PlayerId,
    pub(super) kind: DecisionKind,
    pub(super) paused: PausedResolution,
}

impl Pause {
    /// The Event that makes the decision pending, the last of its transition.
    pub(super) fn into_event(self) -> Event {
        Event::DecisionPending {
            decider: self.decider,
            kind: self.kind,
            paused: self.paused,
        }
    }
}

/// Where a Resolution is: the queue, the Events still to scan (the ones a pause carried, then the
/// transition's own from `scanned`), the Trigger Cap count and what goes on once the queue is
/// empty, the last first.
struct Progress {
    queue: VecDeque<QueuedTrigger>,
    carried: Vec<Event>,
    scanned: usize,
    resolutions: u32,
    then: Vec<Continuation>,
}

/// Resolves triggered Card Effects against the transition's Events until none is pending and
/// nothing waits, or a list pauses at a Choice: scans Events in order from the first (cost Events included), enqueues woken
/// triggers FIFO, fires each by evaluating its `if` and running its `do`, whose Events are scanned
/// in turn.
///
/// Every dequeue counts toward [`TRIGGER_CAP`], a false `if` included; the one after the cap is a
/// `TriggerCapExceeded` rejection of the whole transition. `then` is what goes on once the queue
/// is empty (ADR-0096).
pub(super) fn resolve(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    then: Vec<Continuation>,
) -> Result<Option<Pause>, Rejection> {
    run(
        ruleset,
        execution,
        Progress {
            queue: VecDeque::new(),
            carried: Vec::new(),
            scanned: 0,
            resolutions: 0,
            then,
        },
    )
}

/// The pause of the `effects` of `action`, which `player` takes, at a Choice: every Event of the
/// transition so far is carried, none scanned, the queue empty and the Trigger Cap count 0
/// (ADR-0090).
pub(super) fn pause_action(
    execution: &Execution,
    action: ActionId,
    player: PlayerId,
    pause: action_effects::Pause,
    then: Vec<Continuation>,
) -> Pause {
    paused_at(
        EffectSource::Action { action, player },
        pause,
        Vec::new(),
        Vec::new(),
        execution.events.clone(),
        0,
        then,
    )
}

/// What waits for a list of `source` that stopped at a Resolution Point.
pub(super) fn waiting(source: EffectSource, stop: Stop) -> Continuation {
    match stop {
        Stop::Effect { at, bound } => Continuation::Effects(PausedFrame {
            source,
            at: EffectPath {
                branches: Vec::new(),
                choice: at,
            },
            bound,
        }),
        Stop::Turn(continuation) => continuation,
    }
}

/// The top item Fizzles: `ItemFizzled`, then the `on_fizzle` list of its action, with no card
/// bound, one of them maybe the card that left (ADR-0088). Returns what is left of that list if it
/// stopped at a Resolution Point.
pub(super) fn fizzle(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    item: &StackItem,
) -> Result<Option<Continuation>, Rejection> {
    execution
        .apply(Event::ItemFizzled { item: item.clone() })
        .map_err(Rejection::EventRejected)?;
    let StackSource::Action(id) = &item.source else {
        return Ok(None);
    };
    let Some(declared) = ruleset.definition().action(id) else {
        return Err(Rejection::UnknownAction { action: id.clone() });
    };
    let bound = BoundCards::of_item(&[], item.controller);
    match action_effects::run_from(ruleset, execution, &bound, declared.on_fizzle(), 0)? {
        Flow::Done => Ok(None),
        Flow::Stopped(stop) => {
            let source = EffectSource::Fizzled {
                action: id.clone(),
                player: item.controller,
            };
            Ok(Some(waiting(source, stop)))
        }
        Flow::Paused(_) | Flow::Skipped => Err(Rejection::ChoiceOutsideTriggeredEffect),
    }
}

/// The check of the Opening Item (ADR-0097): left alone on the Stack, it Fizzles if a card it
/// bound has left, and `then` takes up what its `on_fizzle` list leaves.
fn check_opening_item(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    then: &mut Vec<Continuation>,
) -> Result<(), Rejection> {
    let [item] = execution.state.stack() else {
        return Ok(());
    };
    if !item.fizzles() {
        return Ok(());
    }
    let item = item.clone();
    then.extend(fizzle(ruleset, execution, &item)?);
    Ok(())
}

/// The Paused Resolution of a list of `source` that stopped with `pause`, `outer` the lists that
/// wait for it. A pause inside a `use_effect` is the Named Card Effect's, and `source` waits for it
/// (ADR-0090).
fn paused_at(
    source: EffectSource,
    pause: action_effects::Pause,
    mut outer: Vec<PausedFrame>,
    queue: Vec<QueuedTrigger>,
    unscanned: Vec<Event>,
    resolutions: u32,
    then: Vec<Continuation>,
) -> Pause {
    let (source, at, bound) = match pause.used {
        None => (source, pause.at, pause.bound),
        Some(used) => {
            outer.push(PausedFrame {
                source,
                at: pause.at,
                bound: pause.bound,
            });
            let named = EffectSource::Named {
                card: used.card,
                effect: used.effect,
            };
            (named, used.at, used.bound)
        }
    };
    Pause {
        decider: pause.decider,
        kind: pause.kind,
        paused: PausedResolution {
            source,
            at,
            queue,
            unscanned,
            resolutions,
            bound,
            outer,
            then,
        },
    }
}

/// A list of effects a Paused Resolution names, read from the Ruleset Definition or the catalog:
/// its effects, the scope it started with and the names it bound since.
struct List<'a, 'b> {
    body: &'a [Effect],
    scope: BoundCards,
    names: &'b [BoundName],
}

fn list_of<'a, 'b>(
    ruleset: &'a DeclarativeRuleset,
    state: &GameState,
    source: &EffectSource,
    bound: &'b [BoundName],
) -> Result<List<'a, 'b>, Rejection> {
    let own = |card| BoundCards::of(ParamName::new("self"), card);
    match source {
        EffectSource::Trigger(trigger) => Ok(List {
            body: triggered_of(ruleset, state, *trigger)?.body(),
            scope: own(trigger.card),
            names: bound,
        }),
        EffectSource::Named { card, effect } => {
            let card = *card;
            let body = action_effects::named_body(ruleset, state, card, effect)?
                .ok_or(Rejection::CardDataMismatch { card })?;
            Ok(List {
                body,
                scope: own(card),
                names: bound,
            })
        }
        EffectSource::Action { action, player } => {
            let declared = ruleset
                .definition()
                .action(action)
                .ok_or(Rejection::PausedEffectMismatch)?;
            let count = declared.params().len();
            let (params, names) = bound
                .split_at_checked(count)
                .ok_or(Rejection::PausedEffectMismatch)?;
            Ok(List {
                body: declared.effects(),
                scope: BoundCards::of_action(params, *player),
                names,
            })
        }
        EffectSource::Fizzled { action, player } => {
            let declared = ruleset
                .definition()
                .action(action)
                .ok_or(Rejection::PausedEffectMismatch)?;
            Ok(List {
                body: declared.on_fizzle(),
                scope: BoundCards::of_action(&[], *player),
                names: bound,
            })
        }
        // Setup is not a list of effects: it goes on in `creation`.
        EffectSource::Setup { .. } => Err(Rejection::PausedEffectMismatch),
    }
}

/// Goes on with the list of `source` from the effect at `at`.
fn resume_list(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    source: &EffectSource,
    bound: &[BoundName],
    at: &super::decision::EffectPath,
    from: From,
) -> Result<Flow, Rejection> {
    let list = list_of(ruleset, &execution.state, source, bound)?;
    action_effects::resume(
        ruleset,
        execution,
        &list.scope,
        list.body,
        at,
        from,
        list.names,
    )
}

/// Goes on with a paused Resolution after the decision was answered with `answer`. The first Event
/// of `execution` is the `DecisionAnswered` that was applied: the scan skips it. The rest of the
/// paused list runs first (a list that ends early at a Card Choice with no Candidate is a list that
/// completed), then the rest of each list that waits for it, innermost first; then the carried
/// Events are scanned, then those of this trace, with the queue and the Trigger Cap count of the
/// pause. It may pause again.
pub(super) fn resume(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    paused: &PausedResolution,
    answer: Answer,
) -> Result<Option<Pause>, Rejection> {
    let mut outer = paused.outer.clone();
    let mut then = paused.then.clone();
    let mut source = paused.source.clone();
    let from = From::Answered(answer);
    let mut flow = resume_list(ruleset, execution, &source, &paused.bound, &paused.at, from)?;
    loop {
        match flow {
            Flow::Paused(pause) => {
                // Paused again before anything was scanned: everything not scanned is carried
                // on, in order: what the first pause carried, then what this trace emitted after
                // the Answer.
                let mut unscanned = paused.unscanned.clone();
                unscanned.extend(execution.events.iter().skip(1).cloned());
                return Ok(Some(paused_at(
                    source,
                    pause,
                    outer,
                    paused.queue.clone(),
                    unscanned,
                    paused.resolutions,
                    then,
                )));
            }
            // Only the list of an action reaches a Resolution Point, and none waits for it.
            Flow::Stopped(stop) => then.push(waiting(source.clone(), stop)),
            Flow::Done | Flow::Skipped => {}
        }
        let Some(frame) = outer.pop() else { break };
        source = frame.source;
        flow = resume_list(
            ruleset,
            execution,
            &source,
            &frame.bound,
            &frame.at,
            From::Returned,
        )?;
    }
    run(
        ruleset,
        execution,
        Progress {
            queue: paused.queue.iter().copied().collect(),
            carried: paused.unscanned.clone(),
            scanned: 1,
            resolutions: paused.resolutions,
            then,
        },
    )
}

fn run(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    progress: Progress,
) -> Result<Option<Pause>, Rejection> {
    let Progress {
        mut queue,
        carried,
        mut scanned,
        mut resolutions,
        mut then,
    } = progress;
    let mut carried_at = 0;
    loop {
        while let Some(event) = carried.get(carried_at) {
            scan(ruleset, execution, event, &mut queue)?;
            carried_at = carried_at.saturating_add(1);
        }
        while let Some(event) = execution.events.get(scanned) {
            scan(ruleset, execution, event, &mut queue)?;
            scanned = scanned.saturating_add(1);
        }
        let Some(trigger) = queue.pop_front() else {
            let Some(next) = then.pop() else {
                return Ok(None);
            };
            let before = execution.events.len();
            match next {
                Continuation::Effects(frame) => match go_on_after(ruleset, execution, &frame)? {
                    Flow::Paused(pause) => {
                        return Ok(Some(paused_at(
                            frame.source,
                            pause,
                            Vec::new(),
                            Vec::new(),
                            execution.events.iter().skip(before).cloned().collect(),
                            resolutions,
                            then,
                        )));
                    }
                    Flow::Stopped(stop) => then.push(waiting(frame.source, stop)),
                    Flow::Done | Flow::Skipped => {}
                },
                Continuation::Turn {
                    phase,
                    next_step,
                    goal,
                } => then.extend(turn_cycle::go_on(
                    ruleset.definition(),
                    execution,
                    &phase,
                    next_step,
                    goal,
                )?),
                Continuation::OpeningItem => check_opening_item(ruleset, execution, &mut then)?,
            }
            continue;
        };
        resolutions = resolutions.saturating_add(1);
        if resolutions > TRIGGER_CAP {
            return Err(Rejection::TriggerCapExceeded { cap: TRIGGER_CAP });
        }
        let before = execution.events.len();
        // A `do` that ended early at a Card Choice with no Candidate is a `do` that completed.
        if let Flow::Paused(pause) = fire(ruleset, execution, trigger)? {
            return Ok(Some(paused_at(
                EffectSource::Trigger(trigger),
                pause,
                Vec::new(),
                queue.into_iter().collect(),
                execution.events.iter().skip(before).cloned().collect(),
                resolutions,
                then,
            )));
        }
    }
}

/// Goes on with the list of a frame that waits after its `moment`.
fn go_on_after(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    frame: &PausedFrame,
) -> Result<Flow, Rejection> {
    let list = list_of(ruleset, &execution.state, &frame.source, &frame.bound)?;
    action_effects::run_after(
        ruleset,
        execution,
        &list.scope,
        list.body,
        frame.at.choice,
        list.names,
    )
}

/// Scans one Event: the triggers it wakes join the queue. Where the ruleset says a trigger is
/// lost when its card moves, a move first drops the queued triggers of the card, so only those the
/// move itself wakes stay; a dropped trigger never counts toward the Trigger Cap (ADR-0097).
fn scan(
    ruleset: &DeclarativeRuleset,
    execution: &Execution,
    event: &Event,
    queue: &mut VecDeque<QueuedTrigger>,
) -> Result<(), Rejection> {
    if ruleset.definition().triggers_lost_when_moved() {
        if let Event::CardMoved { card, .. } | Event::CardMovedFaceDown { card, .. } = event {
            queue.retain(|queued| queued.card != *card);
        }
    }
    queue.extend(woken_by(ruleset, execution, event)?);
    Ok(())
}

/// The triggers `event` wakes, in the canonical order: cards of the active Player first, then of
/// the other Players in seat order, within a Player in `state.cards()` order, within a card in the
/// order of its `effects`.
fn woken_by(
    ruleset: &DeclarativeRuleset,
    execution: &Execution,
    event: &Event,
) -> Result<Vec<QueuedTrigger>, Rejection> {
    let mut woken: Vec<(usize, QueuedTrigger)> = Vec::new();
    let state = &execution.state;
    for instance in state.cards() {
        if !could_wake(ruleset, execution, event, instance) {
            continue;
        }
        let card = instance.id();
        let definition = ruleset
            .catalog()
            .card(instance.definition())
            .ok_or(Rejection::CardDataMismatch { card })?;
        for (index, effect) in definition.effects().iter().enumerate() {
            let CardEffect::Triggered(triggered) = effect else {
                continue;
            };
            if matches(ruleset, execution, event, instance, triggered.matcher()) {
                let owner = instance.owner();
                let rank = if owner == state.active_player() {
                    0
                } else {
                    state
                        .player_order()
                        .players()
                        .iter()
                        .position(|&player| player == owner)
                        .map_or(usize::MAX, |seat| seat.saturating_add(1))
                };
                woken.push((
                    rank,
                    QueuedTrigger {
                        card,
                        effect: u32::try_from(index).unwrap_or(u32::MAX),
                    },
                ));
            }
        }
    }
    // Stable: the order of the scan is kept within a rank.
    woken.sort_by_key(|&(rank, _)| rank);
    Ok(woken.into_iter().map(|(_, trigger)| trigger).collect())
}

/// A cheap test that keeps the scan of every card from reading catalogs for Events that no matcher
/// reads: only a card that moved (`enter`, `moved`), a card that was turned (`turned_face_up`), a
/// card that took the place of a Bound Card (`rebound`), the cards of the Player whose Turn began
/// (`turn_start`) and, for a pushed item (`pushed`) or a Moment (`moment`), the cards in an Active
/// Zone can be woken. A matcher that reads other Events must widen this.
fn could_wake(
    ruleset: &DeclarativeRuleset,
    execution: &Execution,
    event: &Event,
    instance: &CardInstance,
) -> bool {
    match event {
        Event::CardMoved { card, .. }
        | Event::CardTurned { card, .. }
        | Event::OpeningItemRebound { card, .. } => *card == instance.id(),
        Event::TurnBegan { player, .. } => *player == instance.owner(),
        Event::ItemPushed { .. } | Event::MomentReached { .. } => {
            in_active_zone(ruleset, execution, instance.id())
        }
        _ => false,
    }
}

fn in_active_zone(
    ruleset: &DeclarativeRuleset,
    execution: &Execution,
    card: CardInstanceId,
) -> bool {
    execution
        .state
        .zone_of(card)
        .is_some_and(|zone| ruleset.definition().is_effects_active_zone(zone))
}

/// Whether `event` wakes a trigger with this matcher on `instance`. Without an Active Zone no
/// trigger is eligible. `enter` matches `CardMoved` only, arriving in the matcher's own zone
/// whichever zone that is; `moved` matches the card's own `CardMoved` from the matcher's `from` to
/// its `to`, wherever the card is when the Event is scanned, so a card defeated by an attack wakes
/// from the Trash (ADR-0075); `turned_face_up` matches the card's own `CardTurned` to `up` only,
/// wherever the card is when the Event is scanned, so a monster turned up and destroyed by the same
/// attack still wakes (never a `CardMoved`, which lands face-up, nor a turn to `down`);
/// `turn_start` matches only while the card is in an Active Zone; `pushed` matches an `ItemPushed`
/// whose source is the matcher's Action and which binds the card to the matcher's param, or whose
/// controller is the matcher's relative Player, only while the card is in an Active Zone;
/// `rebound` matches the `OpeningItemRebound` of the matcher's param to the card, and `moment` the
/// `MomentReached` of the matcher's Moment, for its relative Player if it names one, both only
/// while the card is in an Active Zone (ADR-0096, ADR-0097).
fn matches(
    ruleset: &DeclarativeRuleset,
    execution: &Execution,
    event: &Event,
    instance: &CardInstance,
    matcher: &TriggerMatcher,
) -> bool {
    let definition = ruleset.definition();
    if definition.effects_active_zones().is_empty() {
        return false;
    }
    let in_active_zone = || in_active_zone(ruleset, execution, instance.id());
    let is = |relative: RelativePlayer, player: PlayerId| {
        (player == instance.owner()) == (relative == RelativePlayer::Controller)
    };
    match (matcher, event) {
        (TriggerMatcher::Enter(zone), Event::CardMoved { card, to, .. }) => {
            *card == instance.id() && to == zone
        }
        (TriggerMatcher::TurnedFaceUp, Event::CardTurned { card, face }) => {
            *card == instance.id() && *face == Face::Up
        }
        (TriggerMatcher::TurnStart, Event::TurnBegan { player, .. }) => {
            *player == instance.owner() && in_active_zone()
        }
        (
            TriggerMatcher::Moved { from, to },
            Event::CardMoved {
                card,
                from: moved_from,
                to: moved_to,
                ..
            },
        ) => *card == instance.id() && moved_from == from && moved_to == to,
        (TriggerMatcher::Pushed { action, param }, Event::ItemPushed { item }) => {
            matches!(&item.source, StackSource::Action(pushed) if pushed == action)
                && item
                    .bound
                    .iter()
                    .any(|bound| &bound.param == param && bound.card == instance.id())
                && in_active_zone()
        }
        (TriggerMatcher::PushedBy { action, by }, Event::ItemPushed { item }) => {
            matches!(&item.source, StackSource::Action(pushed) if pushed == action)
                && is(*by, item.controller)
                && in_active_zone()
        }
        (
            TriggerMatcher::Moment { moment, player },
            Event::MomentReached {
                player: reached_for,
                moment: reached,
            },
        ) => {
            moment == reached
                && player.is_none_or(|relative| is(relative, *reached_for))
                && in_active_zone()
        }
        (
            TriggerMatcher::Rebound { param },
            Event::OpeningItemRebound {
                param: rebound,
                card,
                ..
            },
        ) => param == rebound && *card == instance.id() && in_active_zone(),
        _ => false,
    }
}

/// The Triggered Card Effect a queued trigger names, read from the catalog through the card it
/// sits on.
fn triggered_of<'a>(
    ruleset: &'a DeclarativeRuleset,
    state: &GameState,
    trigger: QueuedTrigger,
) -> Result<&'a TriggeredCardEffect, Rejection> {
    let card: CardInstanceId = trigger.card;
    let mismatch = || Rejection::CardDataMismatch { card };
    let instance = state.card(card).ok_or_else(mismatch)?;
    let definition = ruleset
        .catalog()
        .card(instance.definition())
        .ok_or_else(mismatch)?;
    let index = usize::try_from(trigger.effect).map_err(|_| mismatch())?;
    match definition.effects().get(index) {
        Some(CardEffect::Triggered(triggered)) => Ok(triggered),
        _ => Err(mismatch()),
    }
}

/// What the Choice a Paused Resolution is paused at asks, read from the catalog through its path,
/// or what the Setup Step it is paused at asks.
pub(super) enum Asked {
    /// An Option Choice with this many options.
    Options(u32),
    /// A Card Choice with these Candidates, in ascending Card Instance Id: recomputed now, on the
    /// GameState the Choice was reached in, with `self` and the names the pause kept (ADR-0034).
    Candidates(Vec<CardInstanceId>),
    /// Whether to redraw, asked by a `redraw` Setup Step.
    Redraw,
}

/// What the Choice `paused` is paused at asks. A path that does not lead to a Choice, or to a
/// Setup Step that asks, is a data mismatch.
pub(super) fn asked(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    paused: &PausedResolution,
) -> Result<Asked, Rejection> {
    if let EffectSource::Setup { player } = paused.source {
        let step = usize::try_from(paused.at.choice)
            .ok()
            .and_then(|index| ruleset.definition().setup().get(index));
        return match step {
            Some(SetupStep::Redraw { .. })
                if paused.at.branches.is_empty()
                    && state
                        .pending_decision()
                        .is_some_and(|pending| pending.decider() == player) =>
            {
                Ok(Asked::Redraw)
            }
            _ => Err(Rejection::PausedEffectMismatch),
        };
    }
    let List {
        body,
        mut scope,
        names,
    } = list_of(ruleset, state, &paused.source, &paused.bound)?;
    match action_effects::choice_at(body, &paused.at) {
        Some(Effect::ChooseOne { options, .. }) => Ok(Asked::Options(
            u32::try_from(options.len()).map_err(|_| action_effects::mismatch(&scope))?,
        )),
        Some(Effect::ChooseCard { param, .. }) => {
            let controller = action_effects::controller_of(state, &scope)?;
            for BoundName { name, card } in names {
                scope = scope.with(name.clone(), *card);
            }
            Ok(Asked::Candidates(arguments::candidates(
                ruleset, state, controller, &scope, param,
            )))
        }
        _ => Err(action_effects::mismatch(&scope)),
    }
}

/// Fires one trigger: its `if` reads the carrying card as `self` in the state as it is now, and a
/// false one emits nothing; otherwise each effect of its `do` runs, in order, until the end or a
/// Choice.
fn fire(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
    trigger: QueuedTrigger,
) -> Result<Flow, Rejection> {
    let triggered = triggered_of(ruleset, &execution.state, trigger)?;
    let bound = BoundCards::of(ParamName::new("self"), trigger.card);
    if let Some(condition) = triggered.condition() {
        if !expression::holds(ruleset, &execution.state, &bound, condition)? {
            return Ok(Flow::Done);
        }
    }
    action_effects::run_from(ruleset, execution, &bound, triggered.body(), 0)
}
