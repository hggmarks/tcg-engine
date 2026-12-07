//! The Session Errors of the Local Game, as a closed set (ADR-0063, guardrail #152).
//!
//! After the Game is created, a Session Error is built only here, by `PlayError::into_session_error`,
//! from a closed enum whose every message is a fixed `&'static str` of its variant. So the message
//! cannot depend on the GameState or on any engine value, whatever the error: a Card Instance Id
//! leads to a Card Definition through the Deck Lists the client passed (ADR-0028, ADR-0060), and an
//! engine `Rejection` or `ObservationError` names one.
//!
//! **The one variant that carries data is `Wire`.** It holds a `ClientDocumentError`, whose field is
//! private and whose only constructor is `read_client_action` below: the `WireError` of the
//! client's own Observed Action document, and its message is that error's text (a path, a kind and
//! a text from the document). `read_observed_action` reads that document alone, never a ruleset or
//! a GameState, so nothing hidden is in it, and no other code can put a value into a `Wire`. No
//! other variant has a field of an engine type.

use tcg_engine::declarative::ObservedAction;
use tcg_wire::{read_observed_action, SessionError, SessionErrorKind, WireError};

/// Why a method of the Local Game fails.
pub(super) enum PlayError {
    GameOver,
    NotYourDecision,
    /// The client's own Observed Action document does not read.
    Wire(ClientDocumentError),
    OtherSeat,
    UnseenCard,
    Rejected,
    RecordUnavailable,
    /// The engine failed where it must not (`engine_fault`).
    Fault(Fault),
}

/// The error of reading the client's own Observed Action document. Its field is private and
/// `read_client_action` is the only place that builds one, so a `Wire` holds nothing but what that
/// reader says about that document.
pub(super) struct ClientDocumentError(WireError);

/// Reads the client's Observed Action document; a document that does not read is `PlayError::Wire`.
pub(super) fn read_client_action(observed_action_json: &str) -> Result<ObservedAction, PlayError> {
    read_observed_action(observed_action_json)
        .map_err(|error| PlayError::Wire(ClientDocumentError(error)))
}

/// Each site where the engine fails where it must not. The text is fixed for the site: it holds no
/// engine value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Fault {
    NoObserverBuilt,
    ObserverCouldNotFollowCreation,
    OpeningPositionNotObserved,
    OpeningStepNotBuilt,
    NoLegalAction,
    ListedActionRejected,
    NoHumanObserver,
    ActionNotTranslated,
    ObserverCouldNotFollowTransition,
    HumanStepNotBuilt,
    NoStepForHuman,
}

impl Fault {
    /// The fixed message of the fault site.
    pub(super) const fn text(self) -> &'static str {
        match self {
            Fault::NoObserverBuilt => "an Observer could not be built",
            Fault::ObserverCouldNotFollowCreation => {
                "an Observer could not follow the creation trace"
            }
            Fault::OpeningPositionNotObserved => "the Opening Position could not be observed",
            Fault::OpeningStepNotBuilt => "the Opening Position's Observed Step could not be built",
            Fault::NoLegalAction => "the policy found no Legal Action",
            Fault::ListedActionRejected => "the transition rejected an Action the listing offered",
            Fault::NoHumanObserver => "the Human Seat has no Observer",
            Fault::ActionNotTranslated => "an Observed Action could not be translated",
            Fault::ObserverCouldNotFollowTransition => {
                "an Observer could not follow the transition"
            }
            Fault::HumanStepNotBuilt => "the Human Seat's Observed Step could not be built",
            Fault::NoStepForHuman => "no Observed Step was built for the Human Seat",
        }
    }
}

impl PlayError {
    /// The only place a Session Error is built after creation: the kind, no path (but the wire
    /// path of a `Wire` error) and the fixed text of the variant.
    pub(super) fn into_session_error(self) -> SessionError {
        let fixed = |kind, message: &str| (kind, None, message.to_owned());
        let (kind, path, message) = match self {
            PlayError::GameOver => fixed(SessionErrorKind::GameOver, "the Game is over"),
            PlayError::NotYourDecision => fixed(
                SessionErrorKind::NotYourDecision,
                "it is not the Human Seat's decision",
            ),
            PlayError::Wire(error) => (
                SessionErrorKind::Wire,
                (!error.0.path.segments().is_empty()).then(|| error.0.path.to_string()),
                error.0.to_string(),
            ),
            PlayError::OtherSeat => fixed(
                SessionErrorKind::OtherSeat,
                "the Observed Action is of another seat than the Human Seat",
            ),
            PlayError::UnseenCard => fixed(
                SessionErrorKind::UnseenCard,
                "the Observed Action names a card the Human Seat cannot see",
            ),
            PlayError::Rejected => fixed(
                SessionErrorKind::Rejected,
                "the transition rejected this Action",
            ),
            PlayError::RecordUnavailable => fixed(
                SessionErrorKind::RecordUnavailable,
                "the Game has no Terminal Outcome yet",
            ),
            PlayError::Fault(fault) => fixed(SessionErrorKind::EngineFault, fault.text()),
        };
        SessionError {
            kind,
            path,
            message,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Fault;

    /// The variant after `fault` in declared order. The match is exhaustive, so a new variant
    /// breaks the build here until it is linked.
    fn successor(fault: Fault) -> Option<Fault> {
        match fault {
            Fault::NoObserverBuilt => Some(Fault::ObserverCouldNotFollowCreation),
            Fault::ObserverCouldNotFollowCreation => Some(Fault::OpeningPositionNotObserved),
            Fault::OpeningPositionNotObserved => Some(Fault::OpeningStepNotBuilt),
            Fault::OpeningStepNotBuilt => Some(Fault::NoLegalAction),
            Fault::NoLegalAction => Some(Fault::ListedActionRejected),
            Fault::ListedActionRejected => Some(Fault::NoHumanObserver),
            Fault::NoHumanObserver => Some(Fault::ActionNotTranslated),
            Fault::ActionNotTranslated => Some(Fault::ObserverCouldNotFollowTransition),
            Fault::ObserverCouldNotFollowTransition => Some(Fault::HumanStepNotBuilt),
            Fault::HumanStepNotBuilt => Some(Fault::NoStepForHuman),
            Fault::NoStepForHuman => None,
        }
    }

    /// Every variant, by walking `successor` from the first.
    fn all() -> Vec<Fault> {
        let mut all = vec![Fault::NoObserverBuilt];
        while let Some(next) = all.last().copied().and_then(successor) {
            all.push(next);
        }
        all
    }

    #[test]
    fn every_fault_has_its_own_fixed_text() {
        let all = all();
        assert_eq!(all.len(), 11, "the walk reaches every variant");
        for (at, fault) in all.iter().enumerate() {
            let text = fault.text();
            assert!(!text.is_empty(), "the text of fault {at} is empty");
            for (other_at, other) in all.iter().enumerate().skip(at + 1) {
                assert!(
                    text != other.text(),
                    "faults {at} and {other_at} share the text {text:?}"
                );
            }
        }
    }
}
