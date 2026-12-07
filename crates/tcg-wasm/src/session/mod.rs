//! The Local Game (ADR-0060): the Human Seat plays against the Uniform Random Policy through a
//! pull API of documents.
//!
//! **One policy for the whole Game.** The policy draws exactly once per accepted decision of every
//! seat, as `self_play` does: on a policy seat's turn it picks the Action it plays, on an accepted
//! Action of the Human Seat it picks from the same listing and discards the pick. So when the Human
//! Seat takes the Action self-play's policy would pick, every other seat takes the Action self-play
//! picks, and the Game and its record are the self-played ones. A rejected `act` draws nothing.
//!
//! **At most one pending step.** The session keeps the Observed Step of the last transition until
//! `next_step` hands it over. `act` is accepted only when `next_step` would return nothing with
//! the Game on and the Human Seat deciding.
//!
//! **Every method is all-or-nothing.** What can fail is done on copies of the policy and the
//! Observers, then committed in one infallible step: on an error the session equals its value
//! before the call.

mod creation;
mod play_error;

use tcg_engine::declarative::{
    Action, DeclarativeRuleset, Event, GameRecord, GameState, ObservationError, Observer, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::policy::UniformRandomPolicy;
use tcg_engine::ruleset::{LegalActions, Ruleset, Transition};
use tcg_wire::{read_observed_action, write_game_record, write_observed_step, SessionError};

use play_error::{Fault, PlayError};

/// A Game in which one person, the Human Seat, plays against the Uniform Random Policy.
///
/// It has no `Debug`: the text of a derived one would print the GameState, the Seed and every
/// seat's Observer. `Clone` and `PartialEq` exist for tests and in-process callers; a binding does
/// not export them (a copy of a session is an undo and a lookahead against the policy, ADR-0060).
#[derive(Clone, PartialEq, Eq)]
pub struct LocalGame {
    ruleset: DeclarativeRuleset,
    state: GameState,
    /// One Observer per Player, in seat order.
    observers: Vec<Observer>,
    human: PlayerId,
    policy: UniformRandomPolicy,
    record: GameRecord,
    /// The Observed Step document `next_step` hands over next, if any.
    pending: Option<String>,
}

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
    pub fn next_step(&mut self) -> Result<Option<String>, SessionError> {
        self.next_step_inner()
            .map_err(PlayError::into_session_error)
    }

    fn next_step_inner(&mut self) -> Result<Option<String>, PlayError> {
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
    pub fn act(&mut self, observed_action_json: &str) -> Result<(), SessionError> {
        self.act_inner(observed_action_json)
            .map_err(PlayError::into_session_error)
    }

    fn act_inner(&mut self, observed_action_json: &str) -> Result<(), PlayError> {
        if self.state.outcome().is_some() {
            return Err(PlayError::GameOver);
        }
        if self.pending.is_some() || self.state.deciding_player() != self.human {
            return Err(PlayError::NotYourDecision);
        }
        let observed = read_observed_action(observed_action_json).map_err(PlayError::Wire)?;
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
    pub fn record(&self) -> Result<String, SessionError> {
        if self.state.outcome().is_none() {
            return Err(PlayError::RecordUnavailable.into_session_error());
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
