//! The play logic of the Local Game: `next_step`, `act` and `record` as `Result<_, PlayError>`
//! (ADR-0063, guardrail #152).
//!
//! This file never names `SessionError` or `into_session_error`: it cannot build one, and the
//! public methods of `mod.rs` map a `PlayError` to its fixed-text Session Error. The client's own
//! Observed Action document is read by `read_client_action`, the one way to a `PlayError::Wire`. The
//! test `the_play_code_builds_session_errors_only_through_play_error` checks the first.

use tcg_engine::declarative::{Action, Event, GameState, ObservationError, Observer, Viewer};
use tcg_engine::ruleset::{LegalActions, Ruleset, Transition};
use tcg_wire::{write_game_record, write_observed_step};

use super::play_error::{read_client_action, Fault, PlayError};
use super::LocalGame;

/// What one accepted transition does to the session, built before anything is changed.
struct Followed {
    observers: Vec<Observer>,
    /// The Human Seat's Observed Step document of the transition.
    step: String,
}

impl LocalGame {
    /// The Human Seat's next Observed Step document: the one the last transition left pending (the
    /// Opening Position first); else, when the Game is on and another seat decides, the step of
    /// the one policy Action this call plays. `None` when the Game is over or the Human Seat
    /// decides. It never plays more than one Action.
    pub(super) fn next_step_play(&mut self) -> Result<Option<String>, PlayError> {
        if let Some(step) = self.pending.take() {
            return Ok(Some(step));
        }
        if self.state.outcome().is_some() || self.state.deciding_player() == self.human {
            return Ok(None);
        }
        let legal = self.ruleset.legal_actions(&self.state);
        let mut policy = self.policy.clone();
        let action = policy
            .choose(&legal)
            .cloned()
            .ok_or(PlayError::Fault(Fault::NoLegalAction))?;
        let transition = self
            .ruleset
            .transition(&self.state, &action)
            .map_err(|_| PlayError::Fault(Fault::ListedActionRejected))?;
        let followed = self.follow(&action, &transition)?;
        self.policy = policy;
        let step = followed.step.clone();
        self.commit(action, transition, followed);
        Ok(Some(step))
    }

    /// The Human Seat takes the Action of an Observed Action document. It is accepted only with
    /// the Game on, no step pending and the Human Seat deciding. The checks come in this order:
    /// `game_over`; `not_your_decision`; `wire` (the document does not read); `other_seat`;
    /// `unseen_card`; `rejected` (the transition refuses it). Afterwards `next_step` hands over
    /// the step of this transition.
    pub(super) fn act_play(&mut self, observed_action_json: &str) -> Result<(), PlayError> {
        if self.state.outcome().is_some() {
            return Err(PlayError::GameOver);
        }
        if self.pending.is_some() || self.state.deciding_player() != self.human {
            return Err(PlayError::NotYourDecision);
        }
        let observed = read_client_action(observed_action_json)?;
        let human = Viewer::Player(self.human);
        let observer = self
            .observers
            .iter()
            .find(|observer| observer.viewer() == human)
            .ok_or(PlayError::Fault(Fault::NoHumanObserver))?;
        let action =
            self.ruleset
                .translate_action(observer, &observed)
                .map_err(|error| match error {
                    ObservationError::ActionOfAnotherPlayer { .. } => PlayError::OtherSeat,
                    ObservationError::UnknownObservedCard { .. }
                    | ObservationError::AnswerNamesHiddenCard => PlayError::UnseenCard,
                    _ => PlayError::Fault(Fault::ActionNotTranslated),
                })?;
        let transition = self
            .ruleset
            .transition(&self.state, &action)
            .map_err(|_| PlayError::Rejected)?;
        // The decision draws once, as every decision of self-play does; the Human Seat's pick is
        // its own, so the draw is discarded.
        let mut policy = self.policy.clone();
        let _ = policy.choose(&self.ruleset.legal_actions(&self.state));
        let followed = self.follow(&action, &transition)?;
        self.policy = policy;
        let step = followed.step.clone();
        self.commit(action, transition, followed);
        self.pending = Some(step);
        Ok(())
    }

    /// The Game Record document, once the Game has a Terminal Outcome. Before that it is
    /// `record_unavailable`: the record holds the Seed, which reveals every deck order.
    pub(super) fn record_play(&self) -> Result<String, PlayError> {
        if self.state.outcome().is_none() {
            return Err(PlayError::RecordUnavailable);
        }
        Ok(write_game_record(&self.record))
    }

    /// Every Observer follows the transition, and the Human Seat's Observed Step is built. The
    /// session is not changed.
    fn follow(
        &self,
        action: &Action,
        transition: &Transition<GameState, Event>,
    ) -> Result<Followed, PlayError> {
        let human = Viewer::Player(self.human);
        let mut observers = self.observers.clone();
        let mut step = None;
        for observer in &mut observers {
            let followed = self
                .ruleset
                .follow_transition(observer, &self.state, action, transition)
                .map_err(|_| PlayError::Fault(Fault::ObserverCouldNotFollowTransition))?;
            if observer.viewer() == human {
                let observed = self
                    .ruleset
                    .observed_step(
                        observer,
                        &transition.state,
                        followed.events,
                        Some(followed.action),
                        followed.state,
                    )
                    .map_err(|_| PlayError::Fault(Fault::HumanStepNotBuilt))?;
                step = Some(write_observed_step(&observed));
            }
        }
        let step = step.ok_or(PlayError::Fault(Fault::NoStepForHuman))?;
        Ok(Followed { observers, step })
    }

    /// The infallible half of a transition: the record, the GameState and the Observers.
    fn commit(
        &mut self,
        action: Action,
        transition: Transition<GameState, Event>,
        followed: Followed,
    ) {
        self.record.push_accepted(action);
        self.state = transition.state;
        self.observers = followed.observers;
    }
}
