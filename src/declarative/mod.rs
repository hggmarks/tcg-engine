//! The declarative Ruleset: a [`Ruleset`](crate::ruleset::Ruleset) that interprets a
//! [`RulesetDefinition`](crate::ruleset_definition::RulesetDefinition) and a
//! [`CardCatalog`](crate::card_catalog::CardCatalog) (ADR-0004, ADR-0005).
//!
//! Its [`GameState`] changes only by applying [`Event`]s (ADR-0010), and Game creation returns the
//! Event Trace of its setup and of the first Turn's start (ADR-0011, ADR-0012), or, when setup
//! asks a Player, of setup up to the first question (ADR-0092). Names here are unprefixed, unlike
//! the Toy Ruleset's.

mod action;
mod action_effects;
mod arguments;
mod creation;
mod decision;
mod event;
mod execution;
mod expression;
mod game_end;
mod lasting;
mod legal_actions;
mod modifiers;
mod observation;
mod record;
mod stack;
mod state;
mod triggers;
mod turn_cycle;

pub use action::{Action, Argument, Rejection};
pub use creation::{DeclarativeRuleset, GameCreation, GameCreationError};
pub use decision::{
    Answer, BoundName, Branch, BranchKind, Continuation, DecisionKind, EffectPath, EffectSource,
    PausedFrame, PausedResolution, PendingDecision, QueuedTrigger, TurnGoal,
};
pub use event::Event;
pub use lasting::{ActiveChange, LastingEffect};
pub use observation::{
    ConcealedCard, ObservationError, ObservedAction, ObservedAnswer, ObservedApplyError,
    ObservedArgument, ObservedBoundCard, ObservedCard, ObservedEvent, ObservedGameState,
    ObservedGameStateParts, ObservedLastingEffect, ObservedPendingDecision, ObservedStackItem,
    ObservedStackSource, ObservedStep, ObservedTransition, ObservedZone, Observer, TakenAction,
    TakenArgument, Viewer, VisibleCard,
};
pub use record::{GameRecord, Replay, ReplayError};
pub use stack::{BoundCard, StackItem, StackSource};
pub use state::{
    ApplyError, CardInstance, CardInstanceId, GameState, Loss, LossReason, TerminalOutcome,
    ZoneCards,
};
