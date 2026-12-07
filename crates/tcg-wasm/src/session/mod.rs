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
mod play;
mod play_error;

use tcg_engine::declarative::{DeclarativeRuleset, GameRecord, GameState, Observer};
use tcg_engine::player::PlayerId;
use tcg_engine::policy::UniformRandomPolicy;
use tcg_wire::SessionError;

use play_error::PlayError;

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

impl LocalGame {
    /// The Human Seat's next Observed Step document: the one the last transition left pending (the
    /// Opening Position first); else, when the Game is on and another seat decides, the step of
    /// the one policy Action this call plays. `None` when the Game is over or the Human Seat
    /// decides. It never plays more than one Action.
    pub fn next_step(&mut self) -> Result<Option<String>, SessionError> {
        self.next_step_play().map_err(PlayError::into_session_error)
    }

    /// The Human Seat takes the Action of an Observed Action document. It is accepted only with
    /// the Game on, no step pending and the Human Seat deciding. The checks come in this order:
    /// `game_over`; `not_your_decision`; `wire` (the document does not read); `other_seat`;
    /// `unseen_card`; `rejected` (the transition refuses it). Afterwards `next_step` hands over
    /// the step of this transition.
    pub fn act(&mut self, observed_action_json: &str) -> Result<(), SessionError> {
        self.act_play(observed_action_json)
            .map_err(PlayError::into_session_error)
    }

    /// The Game Record document, once the Game has a Terminal Outcome. Before that it is
    /// `record_unavailable`: the record holds the Seed, which reveals every deck order.
    pub fn record(&self) -> Result<String, SessionError> {
        self.record_play().map_err(PlayError::into_session_error)
    }
}
