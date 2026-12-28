//! Lasting Effects (ADR-0086): what an effect does to one card until something ends it.
//!
//! A Lasting Effect is stored, not derived: several of them may be on one card, each with its own
//! controller and its own end. It adds an amount to a field, which is summed when the field is read,
//! or forbids a Prohibition, which the ruleset reads where it applies. The engine gives no meaning to
//! a Duration or a Prohibition: an `end_lasting` of the ruleset says where a Duration ends. A card
//! that changes zone loses every Lasting Effect on it, with no Event of its own.

use super::event::Event;
use super::execution::Execution;
use super::state::{ApplyError, CardInstanceId, GameState};
use crate::player::PlayerId;
use crate::ruleset_definition::{DurationId, FieldName, ProhibitionId};
use crate::turn::TurnNumber;

/// One Lasting Effect on a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastingEffect {
    pub card: CardInstanceId,
    /// The acting Player of the action, or the owner of the card whose Card Effect began it.
    pub controller: PlayerId,
    pub duration: DurationId,
    pub change: ActiveChange,
    /// The Turn it began in.
    pub turn: TurnNumber,
}

/// What a Lasting Effect does: the amount of a `modify` is the value its Expression had when the
/// effect began.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveChange {
    /// Adds `amount` to the derived value of the int field `field`.
    Modify { field: FieldName, amount: i64 },
    /// Forbids `prohibition` to the card.
    Prohibit { prohibition: ProhibitionId },
}

impl GameState {
    /// The Lasting Effects, in the order they began.
    pub fn lasting_effects(&self) -> &[LastingEffect] {
        &self.lasting_effects
    }

    /// Whether a Lasting Effect forbids `prohibition` to `card`.
    pub fn is_prohibited(&self, card: CardInstanceId, prohibition: &ProhibitionId) -> bool {
        self.lasting_effects.iter().any(|effect| {
            effect.card == card
                && matches!(&effect.change, ActiveChange::Prohibit { prohibition: held } if held == prohibition)
        })
    }
}

/// Ends each Lasting Effect of `duration` that `controller` controls, one `LastingEffectEnded` each,
/// in the order they began (ADR-0086). With `from_earlier_turns`, only those that began in a Turn
/// before the current one.
pub(super) fn end(
    execution: &mut Execution,
    controller: PlayerId,
    duration: &DurationId,
    from_earlier_turns: bool,
) -> Result<(), ApplyError> {
    let now = execution.state.turn_number();
    let ending: Vec<LastingEffect> = execution
        .state
        .lasting_effects()
        .iter()
        .filter(|effect| {
            effect.controller == controller
                && effect.duration == *duration
                && (!from_earlier_turns || now.is_some_and(|now| effect.turn < now))
        })
        .cloned()
        .collect();
    for effect in ending {
        execution.apply(Event::LastingEffectEnded { effect })?;
    }
    Ok(())
}
