//! Actions of the declarative Ruleset and how it runs them.
//!
//! An Action names the Player who takes it, an action the ruleset declares and one argument for
//! each of its params. The Ruleset checks it in a fixed order that starts with whether the Game is
//! over (see [`Rejection`]), then pays the action's costs and runs its effects against a clone of
//! the GameState, so a rejected Action changes nothing (ADR-0002). An effect may be an `if` that
//! picks the effects to run from an expression (ADR-0016).

use std::fmt;

use super::action_effects::{self, Flow};
use super::arguments::{self, BoundCards};
use super::creation::DeclarativeRuleset;
use super::decision::{Answer, Continuation, DecisionKind, EffectSource, QueuedTrigger};
use super::event::Event;
use super::execution::Execution;
use super::expression;
use super::game_end;
use super::stack::{BoundCard, StackItem, StackSource};
use super::state::{ApplyError, CardInstanceId, GameState, Loss, LossReason};
use super::triggers;
use crate::card_catalog::{ActivatedCardEffect, CardEffect};
use crate::player::PlayerId;
use crate::ruleset::{EventTrace, Ruleset, Transition};
use crate::ruleset_definition::{
    ActionId, CardTypeId, Effect, Face, FieldName, ParamName, PhaseKind, PlayerStateId, StateName,
    Window, WindowId, ZoneId,
};

/// An Action of the declarative Ruleset: a Declared Action, an Answer to the decision the Game is
/// paused at (ADR-0033, ADR-0092), a Pass, which resolves the top item of the Stack (ADR-0037), an
/// Activate, which uses an activated ability (ADR-0038), or a Concede, which either Player may take
/// at any time and which is never listed (ADR-0093). While a decision is pending only Answers
/// are Legal. While none is and a Response Window is open, a Pass, the window's Declared Actions
/// and the Activates of cards in any Active Zone are, if the window allows abilities; with no
/// window open the phase's Declared Actions are, then, if the action phase allows abilities
/// (`abilities: true`), the Activates of the Active Player's cards in any Active Zone, a Phase
/// Activate (ADR-0076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// `player` takes the declared action `action`, with one argument for each of its params, in
    /// param order.
    Declared {
        player: PlayerId,
        action: ActionId,
        /// One per param of the action, in param order.
        arguments: Vec<Argument>,
    },
    /// `player` answers the pending decision.
    Answer { player: PlayerId, answer: Answer },
    /// `player`, who has Priority, passes: the top item of the Stack resolves, or Fizzles.
    Pass { player: PlayerId },
    /// `player` uses the activated ability of `card` at Ability Index `ability` (ADR-0038). In an
    /// open Response Window, `player` has Priority: the cost is paid at once and the effects are
    /// pushed as a Stack Item. With no window open and the Stack empty, in an action phase that
    /// allows abilities, `player` is the Active Player and the Activate is a Phase Activate: the
    /// cost is paid and the effects resolve at once, nothing is pushed (ADR-0076).
    Activate {
        player: PlayerId,
        card: CardInstanceId,
        ability: u32,
    },
    /// `player` gives up: the Game ends with their Loss. Any Player may, deciding or not, during a
    /// Battle and while a decision is pending. It is accepted and never a Legal Action (ADR-0093).
    Concede { player: PlayerId },
}

impl Action {
    /// The Player who takes the Action.
    pub fn player(&self) -> PlayerId {
        match self {
            Self::Declared { player, .. }
            | Self::Answer { player, .. }
            | Self::Pass { player }
            | Self::Activate { player, .. }
            | Self::Concede { player } => *player,
        }
    }
}

/// The value an Action supplies for one param.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Argument {
    /// A card instance.
    Card(CardInstanceId),
}

/// The reason the declarative Ruleset refuses an Action, in the order the checks run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejection {
    /// The Game has ended: every Action is rejected, whoever takes it and whatever it is.
    GameOver,
    /// The Player is not in the Game.
    UnknownPlayer { player: PlayerId },
    /// The Player is in the Game but is not the Deciding Player: the Active Player, or the one a
    /// pending decision asks. A Concede is accepted from any Player, so this check is not run on
    /// it, and nothing below is either: it is accepted here (ADR-0093).
    NotDecidingPlayer {
        player: PlayerId,
        deciding: PlayerId,
    },
    /// A Declared Action while a decision is pending: only its Answers and a Concede are accepted.
    DeclaredWhileDecisionPending,
    /// An Answer, but no decision is pending.
    NoDecisionPending,
    /// The Answer picks option `index`, and the pending Choice has `options`.
    OptionOutOfRange { index: u32, options: u32 },
    /// The Answer is of another kind than the pending decision: `kind` is the one pending.
    WrongAnswerKind { kind: DecisionKind },
    /// The Answer picks a card that is not a Candidate of the pending Card Choice, unknown ids
    /// included (ADR-0034).
    CardNotCandidate { card: CardInstanceId },
    /// The ruleset declares no action with this id.
    UnknownAction { action: ActionId },
    /// A Pass while a decision is pending: only an Answer or a Concede is accepted.
    PassWhileDecisionPending,
    /// A Pass, but no Response Window is open: the Stack is empty (ADR-0037).
    PassWithoutWindow,
    /// A Declared Action while a Response Window is open, but the window does not list it.
    ActionNotInWindow { action: ActionId },
    /// An Activate while a decision is pending: only an Answer or a Concede is accepted (ADR-0038).
    ActivateWhileDecisionPending,
    /// An Activate, but no Response Window is open and the current phase is not an action phase
    /// that allows abilities (ADR-0038, ADR-0076): there is no place for the ability to be used.
    ActivateWithoutWindow,
    /// An Activate in the open Response Window `window`, whose declaration does not have
    /// `abilities: true` (ADR-0038).
    AbilitiesNotInWindow { window: WindowId },
    /// An Activate whose Ability Index is out of range for the card's definition, or names an
    /// effect that is not activated (ADR-0038).
    NotAnActivatedAbility { card: CardInstanceId, ability: u32 },
    /// An Activate whose ability `if` does not hold for its card (ADR-0051).
    AbilityConditionNotMet { card: CardInstanceId, ability: u32 },
    /// An Activate of an ability that has a param `param`, but the top Stack Item binds no card to
    /// `below`, or the card it binds has left (ADR-0051).
    NoCardBelow { param: ParamName, below: ParamName },
    /// A `tap: { card }` cost on a card that is tapped already.
    CardAlreadyTapped { card: CardInstanceId },
    /// The action is declared, but the current phase does not list it: there is no current phase,
    /// the ruleset does not know it, or it is not a phase with actions. *(Amended by ADR-0037: or
    /// the action is listed only by a Response Window and no window is open.)*
    ActionNotInCurrentPhase { action: ActionId },
    /// The Action has a different number of arguments than the action has params.
    ArgumentCountMismatch { expected: u64, found: u64 },
    /// The argument for `param` names a card instance that does not exist.
    UnknownCard {
        param: ParamName,
        card: CardInstanceId,
    },
    /// The argument for `param` is a card that an earlier param, `first`, already holds: the card
    /// params of an Action are distinct (ADR-0044). It applies to a Declared Action only, and
    /// comes right after `UnknownCard` for the later param.
    CardBoundTwice {
        param: ParamName,
        card: CardInstanceId,
        first: ParamName,
    },
    /// The card for `param` belongs to another Player than the one acting.
    NotCardOwner {
        param: ParamName,
        card: CardInstanceId,
        owner: PlayerId,
    },
    /// The card for `param` belongs to the acting Player, but the param takes only an Opponent's
    /// card (`owner: opponent`).
    NotOpponentCard {
        param: ParamName,
        card: CardInstanceId,
    },
    /// The card for `param` is not in the param's `zone` of its owner.
    CardNotInZone {
        param: ParamName,
        card: CardInstanceId,
        zone: ZoneId,
    },
    /// The card for `param` is not of the param's card type.
    WrongCardType {
        param: ParamName,
        card: CardInstanceId,
        expected: CardTypeId,
        found: CardTypeId,
    },
    /// The card for `param` is of the right owner, zone and card type, but the `where` condition of
    /// the param does not hold for it.
    WhereConditionNotMet {
        param: ParamName,
        card: CardInstanceId,
    },
    /// The param has several alternatives and the card fits none of them.
    NoAlternativeMatched {
        param: ParamName,
        card: CardInstanceId,
    },
    /// A cost or a `draw` effect resolved to a negative count.
    NegativeCount { value: i64 },
    /// A tap cost needs `required` untapped cards in the acting Player's `zone` and there are only
    /// `available`.
    NotEnoughUntappedCards {
        zone: ZoneId,
        required: u64,
        available: u64,
    },
    /// Adding to the instance state `state` of `card` would go beyond what an int can hold, in
    /// either direction.
    StateOverflow {
        card: CardInstanceId,
        state: StateName,
    },
    /// An `add` or a `sub` of an Expression that does not fit an int (ADR-0041, ADR-0043).
    ArithmeticOverflow,
    /// Adding to the int Player state `state` of `player` would go beyond what an int can hold, in
    /// either direction (ADR-0041).
    PlayerStateOverflow {
        player: PlayerId,
        state: PlayerStateId,
    },
    /// A derived read of the int field `field` of `card` would go beyond what an int can hold: its
    /// base value plus the Field Modifiers that are active and the Lasting Effects on the card, or
    /// the sum of those (ADR-0024, ADR-0086).
    DerivedValueOverflow {
        card: CardInstanceId,
        field: FieldName,
    },
    /// Ending the Turn would take the Turn Number above its maximum.
    TurnNumberOverflow,
    /// An `advance_phase` with no action phase after the current one. Load checking refuses a
    /// ruleset where an action phase lists such an action, so this is an internal inconsistency
    /// that is never expected (ADR-0042).
    NoLaterActionPhase,
    /// A `count` of the cards in the `zone` of `player` does not fit an int (ADR-0042).
    CountOverflow { player: PlayerId, zone: ZoneId },
    /// Resolving triggered Card Effects took more than `cap` trigger resolutions in one Resolution,
    /// which spans the Answers of its pauses (ADR-0023, ADR-0033): the whole transition is refused
    /// and the GameState is untouched.
    TriggerCapExceeded { cap: u32 },
    /// An Event the Ruleset generated was rejected: the GameState does not fit this ruleset, an
    /// internal inconsistency that is never expected.
    EventRejected(ApplyError),
    /// The catalog or the GameState does not fit the ruleset: a card's definition is missing, or a
    /// ref reads a value the card does not have or of another type. An internal inconsistency that
    /// is never expected.
    CardDataMismatch { card: CardInstanceId },
    /// Effects that cannot pause stopped at a Choice. Validation refuses a Choice there, so this
    /// is an internal inconsistency that is never expected (ADR-0090).
    ChoiceOutsideTriggeredEffect,
    /// An inconsistency of a Paused Resolution that has no card to name: its action, or the path in
    /// the `effects` of the action, is not what the ruleset holds (ADR-0090); or a pause of setup
    /// is not at a `redraw` step, or its source names a Player who is not the Deciding Player
    /// (ADR-0092).
    PausedEffectMismatch,
    /// The rest of setup, run after an Answer, fails at the Setup Step `step`. Game creation tries
    /// setup with every hand kept before it asks, so this needs a ruleset in which a redraw changes
    /// what the rest of setup reads (ADR-0092).
    SetupNotCompleted { step: u32 },
    /// An expression has a value of another type than its operator or slot needs. Validation
    /// guarantees the types, so this is an internal inconsistency that is never expected.
    ExpressionTypeMismatch,
    /// A ref names a param that no argument was bound to. Validation guarantees every ref names a
    /// param of its action, so this is an internal inconsistency that is never expected.
    UnboundParam { param: ParamName },
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GameOver => write!(f, "the Game is over"),
            Self::UnknownPlayer { player } => write!(f, "Player {} is not in the Game", player.0),
            Self::NotDecidingPlayer { player, deciding } => write!(
                f,
                "Player {} cannot act: Player {} is the Deciding Player",
                player.0, deciding.0
            ),
            Self::DeclaredWhileDecisionPending => {
                write!(f, "a decision is pending: only an Answer is accepted")
            }
            Self::NoDecisionPending => write!(f, "no decision is pending to answer"),
            Self::PassWhileDecisionPending => {
                write!(f, "a decision is pending: only an Answer is accepted")
            }
            Self::PassWithoutWindow => write!(f, "no Response Window is open to pass in"),
            Self::ActivateWhileDecisionPending => {
                write!(f, "a decision is pending: only an Answer is accepted")
            }
            Self::ActivateWithoutWindow => {
                write!(f, "no Response Window is open to activate an ability in")
            }
            Self::AbilitiesNotInWindow { window } => write!(
                f,
                "the open Response Window `{}` does not allow abilities",
                window.as_str()
            ),
            Self::NotAnActivatedAbility { card, ability } => write!(
                f,
                "the effect {ability} of the card instance {} is not an activated ability",
                card.0
            ),
            Self::AbilityConditionNotMet { card, ability } => write!(
                f,
                "the condition of the ability {ability} of the card instance {} does not hold",
                card.0
            ),
            Self::NoCardBelow { param, below } => write!(
                f,
                "the param `{}` binds the card the item below binds to `{}`, and there is none",
                param.as_str(),
                below.as_str()
            ),
            Self::ActionNotInWindow { action } => write!(
                f,
                "the open Response Window does not list the action `{}`",
                action.as_str()
            ),
            Self::CardAlreadyTapped { card } => {
                write!(f, "the card instance {} is tapped already", card.0)
            }
            Self::OptionOutOfRange { index, options } => {
                write!(
                    f,
                    "option {index} is out of range: the Choice has {options}"
                )
            }
            Self::WrongAnswerKind { kind } => {
                let asked = match kind {
                    DecisionKind::Option => "an option",
                    DecisionKind::Card => "a card",
                    DecisionKind::Redraw => "whether to redraw",
                };
                write!(
                    f,
                    "the pending decision asks for {asked}, not this kind of Answer"
                )
            }
            Self::CardNotCandidate { card } => {
                write!(f, "the card instance {} is not a candidate", card.0)
            }
            Self::UnknownAction { action } => {
                write!(f, "the ruleset has no action `{}`", action.as_str())
            }
            Self::ActionNotInCurrentPhase { action } => write!(
                f,
                "the action `{}` is not allowed in the current phase",
                action.as_str()
            ),
            Self::ArgumentCountMismatch { expected, found } => {
                write!(f, "the action takes {expected} arguments, found {found}")
            }
            Self::UnknownCard { param, card } => write!(
                f,
                "the card instance {} for `{}` does not exist",
                card.0,
                param.as_str()
            ),
            Self::CardBoundTwice { param, card, first } => write!(
                f,
                "the card instance {} for `{}` is already the argument for `{}`",
                card.0,
                param.as_str(),
                first.as_str()
            ),
            Self::NotCardOwner { param, card, owner } => write!(
                f,
                "the card instance {} for `{}` belongs to Player {}",
                card.0,
                param.as_str(),
                owner.0
            ),
            Self::NotOpponentCard { param, card } => write!(
                f,
                "the card instance {} for `{}` belongs to the acting Player, not to an opponent",
                card.0,
                param.as_str()
            ),
            Self::CardNotInZone { param, card, zone } => write!(
                f,
                "the card instance {} for `{}` is not in the zone `{}` of its owner",
                card.0,
                param.as_str(),
                zone.as_str()
            ),
            Self::WrongCardType {
                param,
                card,
                expected,
                found,
            } => write!(
                f,
                "the card instance {} for `{}` is a `{}`, not a `{}`",
                card.0,
                param.as_str(),
                found.as_str(),
                expected.as_str()
            ),
            Self::WhereConditionNotMet { param, card } => write!(
                f,
                "the card instance {} for `{}` does not meet the `where` condition",
                card.0,
                param.as_str()
            ),
            Self::NoAlternativeMatched { param, card } => write!(
                f,
                "the card instance {} for `{}` fits none of its alternatives",
                card.0,
                param.as_str()
            ),
            Self::NegativeCount { value } => {
                write!(
                    f,
                    "a cost or a draw effect resolved to the negative count {value}"
                )
            }
            Self::NotEnoughUntappedCards {
                zone,
                required,
                available,
            } => write!(
                f,
                "the cost needs {required} untapped cards in `{}`, found {available}",
                zone.as_str()
            ),
            Self::StateOverflow { card, state } => write!(
                f,
                "adding to the state `{}` of the card instance {} overflows",
                state.as_str(),
                card.0
            ),
            Self::ArithmeticOverflow => write!(f, "an `add` or `sub` does not fit an int"),
            Self::PlayerStateOverflow { player, state } => write!(
                f,
                "adding to the state `{}` of Player {} overflows",
                state.as_str(),
                player.0
            ),
            Self::DerivedValueOverflow { card, field } => write!(
                f,
                "reading the field `{}` of the card instance {} overflows",
                field.as_str(),
                card.0
            ),
            Self::TurnNumberOverflow => write!(f, "the Turn Number cannot go any higher"),
            Self::NoLaterActionPhase => {
                write!(
                    f,
                    "there is no action phase after the current one to advance to"
                )
            }
            Self::CountOverflow { player, zone } => write!(
                f,
                "the number of cards in the zone `{}` of player {} does not fit an integer",
                zone.as_str(),
                player.0
            ),
            Self::TriggerCapExceeded { cap } => write!(
                f,
                "triggered Card Effects took more than {cap} resolutions in one Resolution"
            ),
            Self::EventRejected(error) => write!(f, "an Event was rejected: {error}"),
            Self::CardDataMismatch { card } => write!(
                f,
                "the card instance {} does not fit the ruleset data",
                card.0
            ),
            Self::ChoiceOutsideTriggeredEffect => {
                write!(f, "an effect that cannot pause stopped at a Choice")
            }
            Self::PausedEffectMismatch => {
                write!(f, "the paused effects do not fit the ruleset")
            }
            Self::SetupNotCompleted { step } => write!(
                f,
                "setup step {step}: setup cannot be completed after this Answer"
            ),
            Self::ExpressionTypeMismatch => write!(
                f,
                "an expression has a value of another type than its operator needs"
            ),
            Self::UnboundParam { param } => {
                write!(f, "the param `{}` has no argument", param.as_str())
            }
        }
    }
}

impl std::error::Error for Rejection {}

/// Whether the current phase is an action phase with `abilities: true` (ADR-0076): the Active
/// Player may take a Phase Activate while the Stack is empty. False with no `turn`, no current
/// phase, a phase the definition does not know or an automatic one.
pub(super) fn current_phase_allows_abilities(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
) -> bool {
    let Some(current) = state.phase() else {
        return false;
    };
    ruleset
        .definition()
        .turn()
        .and_then(|turn| turn.phases().iter().find(|phase| phase.id() == current))
        .is_some_and(|phase| phase.abilities() && matches!(phase.kind(), PhaseKind::Actions(_)))
}

/// The actions the current phase lists, or `None` when the Game has no `turn`, no current phase,
/// a phase the definition does not know or one that is automatic.
pub(super) fn current_action_phase<'a>(
    ruleset: &'a DeclarativeRuleset,
    state: &GameState,
) -> Option<&'a [ActionId]> {
    let current = state.phase()?;
    let phase = ruleset
        .definition()
        .turn()?
        .phases()
        .iter()
        .find(|phase| phase.id() == current)?;
    match phase.kind() {
        PhaseKind::Actions(actions) => Some(actions),
        PhaseKind::Automatic(_) => None,
    }
}

impl Ruleset for DeclarativeRuleset {
    type State = GameState;
    type Action = Action;
    type Event = Event;
    type Rejection = Rejection;

    fn transition(
        &self,
        state: &GameState,
        action: &Action,
    ) -> Result<Transition<GameState, Event>, Rejection> {
        if state.outcome().is_some() {
            return Err(Rejection::GameOver);
        }
        let player = action.player();
        if !state.player_order().contains(player) {
            return Err(Rejection::UnknownPlayer { player });
        }
        // Conceding is open to every Player at any time; every other Action is the Deciding
        // Player's (ADR-0093).
        if !matches!(action, Action::Concede { .. }) && state.deciding_player() != player {
            return Err(Rejection::NotDecidingPlayer {
                player,
                deciding: state.deciding_player(),
            });
        }
        match action {
            Action::Declared {
                player,
                action: id,
                arguments,
            } => {
                if state.pending_decision().is_some() {
                    return Err(Rejection::DeclaredWhileDecisionPending);
                }
                self.declare(state, *player, id, arguments)
            }
            Action::Answer { player, answer } => self.answer(state, *player, *answer),
            Action::Pass { .. } => {
                if state.pending_decision().is_some() {
                    return Err(Rejection::PassWhileDecisionPending);
                }
                self.pass(state)
            }
            Action::Activate {
                player,
                card,
                ability,
            } => {
                if state.pending_decision().is_some() {
                    return Err(Rejection::ActivateWhileDecisionPending);
                }
                self.activate(state, *player, *card, *ability)
            }
            Action::Concede { player } => concede(state, *player),
        }
    }
}

/// The end of the Game by the concession of `player`: one `GameEnded` with their Loss. No win
/// condition is evaluated; applying it clears a Pending Decision and the Stack (ADR-0093).
fn concede(state: &GameState, player: PlayerId) -> Result<Transition<GameState, Event>, Rejection> {
    let mut execution = Execution::new(state.clone());
    execution
        .apply(Event::GameEnded {
            losses: vec![Loss {
                player,
                reason: LossReason::Conceded,
            }],
        })
        .map_err(Rejection::EventRejected)?;
    Ok(Transition {
        state: execution.state,
        trace: EventTrace::new(execution.events),
    })
}

impl DeclarativeRuleset {
    /// A Declared Action: pays the costs, runs the effects, then resolves the triggers.
    fn declare(
        &self,
        state: &GameState,
        player: PlayerId,
        id: &ActionId,
        arguments: &[Argument],
    ) -> Result<Transition<GameState, Event>, Rejection> {
        let definition = self.definition();
        let Some(declared) = definition.action(id) else {
            return Err(Rejection::UnknownAction { action: id.clone() });
        };
        // While a window is open its `actions` are what can be taken; otherwise the phase's.
        let window = self.open_window(state);
        match window {
            Some(window) if !window.actions().contains(id) => {
                return Err(Rejection::ActionNotInWindow { action: id.clone() });
            }
            None => {
                let listed =
                    current_action_phase(self, state).is_some_and(|actions| actions.contains(id));
                if !listed {
                    return Err(Rejection::ActionNotInCurrentPhase { action: id.clone() });
                }
            }
            Some(_) => {}
        }

        let bound = arguments::bind(self, state, declared, player, arguments)?;

        let mut execution = Execution::new(state.clone());
        for cost in declared.costs() {
            action_effects::pay(self, &mut execution, &bound, player, cost)?;
        }
        // An action taken in a window, or one that opens a window, is pushed: its cost is paid, and
        // its effects wait on the Stack as an item (ADR-0037).
        let pushed = window.is_some() || self.definition().window_opened_by(id).is_some();
        if pushed {
            // The zones are read once the cost was paid: a cost may have moved the card.
            let mut cards = Vec::with_capacity(declared.params().len());
            for param in declared.params() {
                let card = bound.card(param.name())?;
                let Some(zone) = execution.state.zone_of(card) else {
                    return Err(Rejection::CardDataMismatch { card });
                };
                cards.push(BoundCard {
                    param: param.name().clone(),
                    card,
                    zone: zone.clone(),
                    left: false,
                });
            }
            let item = StackItem {
                controller: player,
                source: StackSource::Action(id.clone()),
                bound: cards,
            };
            execution
                .apply(Event::ItemPushed { item })
                .map_err(Rejection::EventRejected)?;
        } else {
            let effects = declared.effects();
            let paused =
                self.run_action(&mut execution, id, player, &bound, effects, Vec::new())?;
            return self.finish(execution, paused);
        }
        // An opener the window checks after (ADR-0097): a response is checked when it resolves.
        let then = match self.definition().window_opened_by(id) {
            Some(opened) if window.is_none() && opened.fizzles_after().contains(id) => {
                vec![Continuation::OpeningItem]
            }
            _ => Vec::new(),
        };
        let paused = triggers::resolve(self, &mut execution, then)?;
        self.finish(execution, paused)
    }

    /// Runs the `effects` of the action `id`, which `player` takes, then the Trigger Resolution,
    /// after which `then` goes on. At a Choice of the effects it returns the pause: the rest of
    /// them, and then the Trigger Resolution, run after the Answer (ADR-0090). At a `moment` the
    /// rest of them waits for the triggers woken so far (ADR-0096). A Card Choice with no
    /// Candidate skips the rest of the effects.
    fn run_action(
        &self,
        execution: &mut Execution,
        id: &ActionId,
        player: PlayerId,
        bound: &BoundCards,
        effects: &[Effect],
        mut then: Vec<Continuation>,
    ) -> Result<Option<triggers::Pause>, Rejection> {
        match action_effects::run_from(self, execution, bound, effects, 0)? {
            Flow::Paused(pause) => {
                return Ok(Some(triggers::pause_action(
                    execution,
                    id.clone(),
                    player,
                    pause,
                    then,
                )));
            }
            Flow::Stopped(stop) => {
                let source = EffectSource::Action {
                    action: id.clone(),
                    player,
                };
                then.push(triggers::waiting(source, stop));
            }
            Flow::Done | Flow::Skipped => {}
        }
        triggers::resolve(self, execution, then)
    }

    /// The Response Window that is open: the one whose `opened_by` holds the source of the bottom
    /// item of the Stack. `None` when the Stack is empty. Derived, never stored (ADR-0037).
    pub(super) fn open_window(&self, state: &GameState) -> Option<&Window> {
        // An ability is never at the bottom: a Phase Activate pushes nothing and one in a window is
        // above the item that opened it. Never a panic.
        let StackSource::Action(opener) = &state.stack().first()?.source else {
            return None;
        };
        self.definition().window_opened_by(opener)
    }

    /// An Activate: uses the activated ability of `card` at Ability Index `ability` for `player`
    /// (ADR-0038, ADR-0051, ADR-0076). The checks run in this order: a window is open and allows
    /// abilities, or no window is open, the Stack is empty and the current phase allows abilities
    /// (a Phase Activate); the card exists, the index is an activated effect, the Player owns the
    /// card, the card is in an Active Zone, the ability `if` holds, each ability param finds its
    /// card below (never, in a Phase Activate: the Stack is empty), then each cost in order. A
    /// face-down card turns face-up first; the costs are paid with `self` bound to the card. In a
    /// window the ability is then pushed as a Stack Item that binds `self` and the params, each in
    /// the zone it is in once the costs were paid; in a Phase Activate its `do` runs at once with
    /// `self` bound, nothing is pushed and nothing Fizzles. Then the triggers the Events woke
    /// resolve.
    fn activate(
        &self,
        state: &GameState,
        player: PlayerId,
        card: CardInstanceId,
        ability: u32,
    ) -> Result<Transition<GameState, Event>, Rejection> {
        // A window is open: it must allow abilities. None is: a Phase Activate, only with the Stack
        // empty (a Stack with no window cannot happen) in an action phase that allows abilities.
        let in_window = match self.open_window(state) {
            Some(window) if !window.abilities() => {
                return Err(Rejection::AbilitiesNotInWindow {
                    window: window.id().clone(),
                });
            }
            Some(_) => true,
            None if state.stack().is_empty() && current_phase_allows_abilities(self, state) => {
                false
            }
            None => return Err(Rejection::ActivateWithoutWindow),
        };
        let this = ParamName::new("self");
        let Some(instance) = state.card(card) else {
            return Err(Rejection::UnknownCard { param: this, card });
        };
        let activated = self.activated_effect(state, card, ability)?;
        if instance.owner() != player {
            return Err(Rejection::NotCardOwner {
                param: this,
                card,
                owner: instance.owner(),
            });
        }
        // The ability is usable from any Active Zone; from another zone the rejection names the
        // first one declared (ADR-0075).
        let active_zones = self.definition().effects_active_zones();
        let Some(first) = active_zones.first() else {
            return Err(Rejection::CardDataMismatch { card });
        };
        if !state
            .zone_of(card)
            .is_some_and(|zone| self.definition().is_effects_active_zone(zone))
        {
            return Err(Rejection::CardNotInZone {
                param: this,
                card,
                zone: first.clone(),
            });
        }

        let bound = BoundCards::of(this.clone(), card);
        if let Some(condition) = activated.condition() {
            if !expression::holds(self, state, &bound, condition)? {
                return Err(Rejection::AbilityConditionNotMet { card, ability });
            }
        }
        // Each ability param takes the card the item directly below binds to the param it names,
        // unless that card has left. Everything is checked before the first Event.
        let mut params = Vec::with_capacity(activated.params().len());
        for ability_param in activated.params() {
            let below = state
                .stack()
                .last()
                .and_then(|item| {
                    item.bound
                        .iter()
                        .find(|held| &held.param == ability_param.from_item_below() && !held.left)
                })
                .map(|held| held.card);
            let Some(below) = below else {
                return Err(Rejection::NoCardBelow {
                    param: ability_param.name().clone(),
                    below: ability_param.from_item_below().clone(),
                });
            };
            params.push((ability_param.name().clone(), below));
        }

        let mut execution = Execution::new(state.clone());
        // Reveal on Activate: a face-down card turns face-up before its costs, because the Stack
        // is public (ADR-0051).
        if instance.face() == Face::Down {
            execution
                .apply(Event::CardTurned {
                    card,
                    face: Face::Up,
                })
                .map_err(Rejection::EventRejected)?;
        }
        for cost in activated.costs() {
            action_effects::pay(self, &mut execution, &bound, player, cost)?;
        }
        // The zones are read once the costs were paid: a cost may have moved the card.
        let mut cards = Vec::with_capacity(params.len().saturating_add(1));
        for (name, bound_card) in std::iter::once((this, card)).chain(params) {
            let Some(zone) = execution.state.zone_of(bound_card) else {
                return Err(Rejection::CardDataMismatch { card: bound_card });
            };
            cards.push(BoundCard {
                param: name,
                card: bound_card,
                zone: zone.clone(),
                left: false,
            });
        }
        if in_window {
            let item = StackItem {
                controller: player,
                source: StackSource::Ability { card, ability },
                bound: cards,
            };
            execution
                .apply(Event::ItemPushed { item })
                .map_err(Rejection::EventRejected)?;
        } else {
            // A Phase Activate resolves at once, like a Declared Action that opens no window
            // (ADR-0076): the `do` runs with `self` bound, even when a cost moved `self`.
            let bound = BoundCards::of_item(&cards, player);
            for effect in activated.body() {
                action_effects::run(self, &mut execution, &bound, effect)?;
            }
        }
        let paused = triggers::resolve(self, &mut execution, Vec::new())?;
        self.finish(execution, paused)
    }

    /// The activated Card Effect at Ability Index `ability` of `card`: a typed Rejection when the
    /// catalog has no such card or the index is not an activated effect.
    fn activated_effect(
        &self,
        state: &GameState,
        card: CardInstanceId,
        ability: u32,
    ) -> Result<&ActivatedCardEffect, Rejection> {
        let instance = state
            .card(card)
            .ok_or(Rejection::CardDataMismatch { card })?;
        let definition = self
            .catalog()
            .card(instance.definition())
            .ok_or(Rejection::CardDataMismatch { card })?;
        let index = usize::try_from(ability).ok();
        match index.and_then(|index| definition.effects().get(index)) {
            Some(CardEffect::Activated(activated)) => Ok(activated),
            _ => Err(Rejection::NotAnActivatedAbility { card, ability }),
        }
    }

    /// A Pass: the top item of the Stack resolves, or Fizzles when a card it bound has left. The
    /// item is popped first, so its effects never mark it; then its effects run, or the `on_fizzle`
    /// of its action when it Fizzled (ADR-0088), then the triggers they wake resolve, and then the
    /// Opening Item is checked if its window says so for this response (ADR-0097).
    fn pass(&self, state: &GameState) -> Result<Transition<GameState, Event>, Rejection> {
        let Some(item) = state.stack().last() else {
            return Err(Rejection::PassWithoutWindow);
        };
        // A response the window checks after: the Opening Item itself is not one (ADR-0097).
        let mut then = match (&item.source, self.open_window(state)) {
            (StackSource::Action(id), Some(window))
                if state.stack().len() > 1 && window.fizzles_after().contains(id) =>
            {
                vec![Continuation::OpeningItem]
            }
            _ => Vec::new(),
        };
        let mut execution = Execution::new(state.clone());
        if item.fizzles() {
            then.extend(triggers::fizzle(self, &mut execution, item)?);
        } else {
            execution
                .apply(Event::ItemResolved { item: item.clone() })
                .map_err(Rejection::EventRejected)?;
            let bound = BoundCards::of_item(&item.bound, item.controller);
            match &item.source {
                StackSource::Action(id) => {
                    let Some(declared) = self.definition().action(id) else {
                        return Err(Rejection::UnknownAction { action: id.clone() });
                    };
                    let effects = declared.effects();
                    let controller = item.controller;
                    let paused =
                        self.run_action(&mut execution, id, controller, &bound, effects, then)?;
                    return self.finish(execution, paused);
                }
                StackSource::Ability { card, ability } => {
                    for effect in self.activated_effect(state, *card, *ability)?.body() {
                        action_effects::run(self, &mut execution, &bound, effect)?;
                    }
                }
            }
        }
        let paused = triggers::resolve(self, &mut execution, then)?;
        self.finish(execution, paused)
    }

    /// An Answer: checks it against what the Choice asks (its kind, then its option or its card),
    /// applies `DecisionAnswered` and goes on with the paused Resolution, or with setup.
    fn answer(
        &self,
        state: &GameState,
        player: PlayerId,
        answer: Answer,
    ) -> Result<Transition<GameState, Event>, Rejection> {
        let Some(pending) = state.pending_decision() else {
            return Err(Rejection::NoDecisionPending);
        };
        let paused = pending.paused();
        let asked = triggers::asked(self, state, paused)?;
        // The kind the GameState holds must be the one of the Choice at the path.
        let consistent = matches!(
            (&asked, pending.kind()),
            (triggers::Asked::Options(_), DecisionKind::Option)
                | (triggers::Asked::Candidates(_), DecisionKind::Card)
                | (triggers::Asked::Redraw, DecisionKind::Redraw)
        );
        if !consistent {
            return Err(match &paused.source {
                EffectSource::Trigger(QueuedTrigger { card, .. })
                | EffectSource::Named { card, .. } => Rejection::CardDataMismatch { card: *card },
                EffectSource::Action { .. }
                | EffectSource::Setup { .. }
                | EffectSource::Fizzled { .. } => Rejection::PausedEffectMismatch,
            });
        }
        match (asked, answer) {
            (triggers::Asked::Options(options), Answer::Option(index)) => {
                if index >= options {
                    return Err(Rejection::OptionOutOfRange { index, options });
                }
            }
            (triggers::Asked::Candidates(candidates), Answer::Card(card)) => {
                if !candidates.contains(&card) {
                    return Err(Rejection::CardNotCandidate { card });
                }
            }
            (triggers::Asked::Redraw, Answer::Redraw(_)) => {}
            _ => {
                return Err(Rejection::WrongAnswerKind {
                    kind: pending.kind(),
                })
            }
        }
        let mut execution = Execution::new(state.clone());
        execution
            .apply(Event::DecisionAnswered { player, answer })
            .map_err(Rejection::EventRejected)?;
        // A pause of setup has no list to resume, and its win conditions are evaluated by the
        // transition that completes setup alone.
        if let (&EffectSource::Setup { player }, Answer::Redraw(redraw)) = (&paused.source, answer)
        {
            return self.answer_setup(execution, paused.at.choice, player, redraw);
        }
        let again = triggers::resume(self, &mut execution, paused, answer)?;
        self.finish(execution, again)
    }

    /// Ends a transition: a pause is applied as the last Event, then the win conditions run.
    fn finish(
        &self,
        mut execution: Execution,
        pause: Option<triggers::Pause>,
    ) -> Result<Transition<GameState, Event>, Rejection> {
        if let Some(pause) = pause {
            execution
                .apply(pause.into_event())
                .map_err(Rejection::EventRejected)?;
        }
        game_end::end_game_if_lost(self, &mut execution)?;
        Ok(Transition {
            state: execution.state,
            trace: EventTrace::new(execution.events),
        })
    }
}
