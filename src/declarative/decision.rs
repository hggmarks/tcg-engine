//! Decisions: a Resolution pauses for a Choice until the Deciding Player answers (ADR-0033,
//! ADR-0034).
//!
//! A Choice in a Triggered or a Named Card Effect, or in the `effects` of an action (ADR-0090), asks
//! a Player to pick one of several effect lists, or one card. Reaching
//! it ends the transition: the GameState holds a [`PendingDecision`], which holds the
//! [`PausedResolution`], everything the engine needs to go on once the Answer comes. The types here
//! are plain data, and they are the contract later Choices build on, so they stay minimal.
//!
//! A `redraw` Setup Step asks too (ADR-0092): no Resolution is paused then, and the
//! [`PausedResolution`] holds only its source, [`EffectSource::Setup`], and the index of the step.

use super::event::Event;
use super::state::CardInstanceId;
use crate::player::PlayerId;
use crate::ruleset_definition::{ActionId, NamedEffectId, ParamName, PhaseId};

/// What a Player answers to a pending decision: the index of an option of an Option Choice, the
/// card picked in a Card Choice (ADR-0034), or whether to redraw during setup (ADR-0092).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The option at this index, counted from 0, in the order the card declares them.
    Option(u32),
    /// The card picked: it must be one of the Candidates of the Choice.
    Card(CardInstanceId),
    /// Whether to redraw, the question of a `redraw` Setup Step.
    Redraw(bool),
}

/// What kind of decision is pending. It stores no option count and no candidates: the first is
/// read through the source and path of the Paused Resolution, from the catalog for a Card Effect and
/// from the ruleset for an action (ADR-0090), and the second is recomputed when the Answer arrives
/// (ADR-0034).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionKind {
    /// Pick one of the options of an Option Choice.
    Option,
    /// Pick one card from the Candidates of a Card Choice.
    Card,
    /// Say whether to redraw, asked by a `redraw` Setup Step.
    Redraw,
}

/// A trigger waiting to fire, or the one that is paused: the carrying card and the index of the
/// Card Effect in the `effects` of its Card Definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct QueuedTrigger {
    pub card: CardInstanceId,
    /// Index in the `effects` of the card's Card Definition.
    pub effect: u32,
}

/// Which list of an effect a [`Branch`] enters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchKind {
    /// The `then` list of an `if`.
    Then,
    /// The `else` list of an `if`.
    Else,
    /// The option at this index of an Option Choice.
    Option(u32),
}

/// One step into a nested effect list: the effect at index `effect` of the current list, and which
/// of its lists is entered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub effect: u32,
    pub into: BranchKind,
}

/// The position of an effect in a list of effects ([`EffectSource`]): the branches entered from the
/// list, outermost first, then the index of the effect in the innermost list. The effect is the
/// Choice a list is paused at, or the `use_effect` a list waits at (ADR-0090).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectPath {
    pub branches: Vec<Branch>,
    pub choice: u32,
}

/// A name a Card Choice bound before a pause: the card the Deciding Player picked for it
/// (ADR-0034).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundName {
    pub name: ParamName,
    pub card: CardInstanceId,
}

/// Which list of effects is running (ADR-0090).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectSource {
    /// The `do` of a Triggered Card Effect; `self` is its card.
    Trigger(QueuedTrigger),
    /// The `effects` of an action, `player` acting.
    Action { action: ActionId, player: PlayerId },
    /// The `do` of a Named Card Effect, run by a `use_effect`; `self` is `card`.
    Named {
        card: CardInstanceId,
        effect: NamedEffectId,
    },
    /// No list of effects: the Game's setup, waiting for `player` at a Setup Step that asks them.
    /// `at.choice` of the Paused Resolution is the index of that step in the ruleset's setup, and
    /// every other member of it is empty or 0.
    Setup { player: PlayerId },
    /// The `on_fizzle` of an action, whose item `player` controlled: no param is in its scope
    /// (ADR-0088, ADR-0096).
    Fizzled { action: ActionId, player: PlayerId },
}

/// A list that waits for the one inside it: the list that ran a `use_effect` whose Named Card
/// Effect is paused. `at` leads to that `use_effect` (`at.choice` is its index), and `bound` are the
/// names in scope there, as [`PausedResolution::bound`] (ADR-0090).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PausedFrame {
    pub source: EffectSource,
    pub at: EffectPath,
    pub bound: Vec<BoundName>,
}

/// What goes on once the queue of a Resolution is empty: what waits at a Resolution Point for
/// every trigger woken so far (ADR-0096).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Continuation {
    /// The rest of an action's list, after its `moment`: `at.choice` is the index of that effect
    /// in the list of `source`, and `at.branches` is empty, a `moment` being only a top-level
    /// effect.
    Effects(PausedFrame),
    /// The rest of the Turn cycle: the steps of `phase` from `next_step` on, then on to `goal`.
    Turn {
        phase: PhaseId,
        next_step: u32,
        goal: TurnGoal,
    },
    /// The check of the Opening Item: left alone on the Stack, it Fizzles if a card it bound has
    /// left (ADR-0097).
    OpeningItem,
}

/// Where the Turn cycle stops once it goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnGoal {
    /// At the next action phase, entering every phase before it.
    ActionPhase,
    /// At the first action phase of the next Turn: the automatic phases left run, the action
    /// phases left are passed over.
    NextTurn,
}

/// A Resolution stopped at a Choice: where, what is still queued, what was not scanned yet, how
/// many triggers it has taken and the names bound so far. A pause of setup has only its source and
/// the step it is at (ADR-0092).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PausedResolution {
    /// The list that holds the Choice.
    pub source: EffectSource,
    /// The Choice it is paused at.
    pub at: EffectPath,
    /// The triggers still queued, first in first out, front first.
    pub queue: Vec<QueuedTrigger>,
    /// The Events the paused list emitted that no trigger has scanned yet, in order; for the pause
    /// of an action, every Event of the transition up to the pause (ADR-0090). They are scanned
    /// after the list completes, together with the Events after the pause, so a pause changes no
    /// order. Never a Decision Event.
    pub unscanned: Vec<Event>,
    /// The Trigger Cap count of this Resolution so far, the paused trigger included.
    pub resolutions: u32,
    /// The names in scope at the Choice, in binding order, each with the card it was bound to;
    /// `self` is not among them, it is the card of `source` (ADR-0034). For an action: its params in
    /// param order, then the names chosen (ADR-0090).
    pub bound: Vec<BoundName>,
    /// The lists that wait for `source`, outermost first; empty unless `source` runs inside a
    /// `use_effect` (ADR-0090).
    pub outer: Vec<PausedFrame>,
    /// What goes on once the queue is empty, the last first (ADR-0096); empty when the pause is
    /// not inside a Resolution Point or before one.
    pub then: Vec<Continuation>,
}

/// The decision a Player is asked for while the Game is paused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingDecision {
    decider: PlayerId,
    kind: DecisionKind,
    paused: PausedResolution,
}

impl PendingDecision {
    pub(super) fn new(decider: PlayerId, kind: DecisionKind, paused: PausedResolution) -> Self {
        Self {
            decider,
            kind,
            paused,
        }
    }

    /// The Player asked: the only one who may answer.
    pub fn decider(&self) -> PlayerId {
        self.decider
    }

    /// The kind of decision.
    pub fn kind(&self) -> DecisionKind {
        self.kind
    }

    /// The Resolution that goes on once the decision is answered.
    pub fn paused(&self) -> &PausedResolution {
        &self.paused
    }
}
