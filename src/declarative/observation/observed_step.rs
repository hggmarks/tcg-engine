//! The Observed Step: what one Viewer observes at one step of a Game (ADR-0031, ADR-0048), built by
//! the engine and written and read by the Wire Format (ADR-0056).

use super::acting::ObservedAction;
use super::error::ObservationError;
use super::observed_event::{ObservedEvent, TakenAction};
use super::observed_state::ObservedGameState;
use super::observer::Observer;
use super::viewer::{ObservedCard, Viewer};
use crate::declarative::creation::DeclarativeRuleset;
use crate::declarative::state::GameState;
use crate::ruleset_definition::{FieldName, FieldValue};

/// What one Viewer observes at one step: the Opening Position (the creation trace) or one accepted
/// transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedStep {
    pub viewer: Viewer,
    /// The Observed Events of the creation trace, or of the transition.
    pub events: Vec<ObservedEvent>,
    /// The Taken Action; `None` at the Opening Position.
    pub taken: Option<TakenAction>,
    pub state: ObservedGameState,
    /// For every Visible Card in handle order, every `FieldValue::Int` field of its Card Definition
    /// in catalog order, through `derived_read`.
    pub derived_reads: Vec<(ObservedCard, FieldName, i64)>,
    /// The Viewer's Observed Legal Actions in the GameState at the end of the step, in Listing
    /// Order (`observed_legal_actions`). A `where` that reads a card the Viewer cannot identify
    /// changes this list under the Relabelling (ADR-0048).
    pub legal_actions: Vec<ObservedAction>,
}

impl DeclarativeRuleset {
    /// The Observed Step of one step, from what the Observer followed.
    ///
    /// `observer` has followed the step, `state` is the GameState after it, `observed` is the
    /// Observed GameState after it. Derived Reads are taken of every Visible Card in handle order:
    /// every int field of its Card Definition, in catalog order; a Concealed Card has none. The
    /// Viewer's Observed Legal Actions in `state` are listed in Listing Order.
    pub fn observed_step(
        &self,
        observer: &Observer,
        state: &GameState,
        events: Vec<ObservedEvent>,
        taken: Option<TakenAction>,
        observed: ObservedGameState,
    ) -> Result<ObservedStep, ObservationError> {
        let mut derived_reads = Vec::new();
        for card in observed.cards() {
            let definition = self
                .catalog()
                .card(card.definition())
                .ok_or(ObservationError::ObserverOutOfStep)?;
            for (field, value) in definition.fields() {
                if matches!(value, FieldValue::Int(_)) {
                    let read = self.derived_read(observer, state, card.card(), field)?;
                    derived_reads.push((card.card(), field.clone(), read));
                }
            }
        }
        let legal_actions = self.observed_legal_actions(observer, state)?;
        Ok(ObservedStep {
            viewer: observer.viewer(),
            events,
            taken,
            state: observed,
            derived_reads,
            legal_actions,
        })
    }
}
