//! The Session Error document, and the Seed and the Player id as bare text (ADR-0060, ADR-0061).
//!
//! A Session Error is what a session (the Local Game of `tcg-wasm`) reports when a call fails. It is
//! a tagged object with the same fields for every kind: `format_version`, `kind`, `path` (a string
//! or `null`) and `message` (for people: its text is not part of the contract, except that a session's messages after creation are fixed texts, ADR-0060). It is written and read with every
//! rule of ADR-0055; the `kind` is read first.

use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;

use crate::error::{WireError, WireErrorKind};
use crate::fields::{decimal_64, kind, object, present, string, take, unknown_kind};
use crate::node::Node;
use crate::read::open;
use crate::write::{render, text, Out};
use crate::FORMAT_VERSION;

/// Why a session call failed. The wire name of each kind is its `as_str`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SessionErrorKind {
    /// A document the session was given does not read (a Seed, an Observed Action).
    Wire,
    /// The ruleset or the catalog text does not load.
    Load,
    /// A Deck List does not load or is not legal.
    Deck,
    /// The Game cannot be created from what loaded.
    Creation,
    /// The Human Seat is not a seat of the Game.
    UnknownSeat,
    /// The Human Seat is not the one to act now: a step is waiting to be taken, or another seat
    /// decides.
    NotYourDecision,
    /// The Observed Action is of another seat than the Human Seat.
    OtherSeat,
    /// The Observed Action names a card the Human Seat cannot see.
    UnseenCard,
    /// The ruleset's transition rejects the Action.
    Rejected,
    /// The Game has a Terminal Outcome: nothing can be played.
    GameOver,
    /// The Game Record is asked for before the Game has a Terminal Outcome.
    RecordUnavailable,
    /// The engine failed where it must not: a listed Action rejected, an Observer out of step.
    EngineFault,
}

impl SessionErrorKind {
    /// Every kind, in declared order.
    pub const ALL: [SessionErrorKind; 12] = [
        SessionErrorKind::Wire,
        SessionErrorKind::Load,
        SessionErrorKind::Deck,
        SessionErrorKind::Creation,
        SessionErrorKind::UnknownSeat,
        SessionErrorKind::NotYourDecision,
        SessionErrorKind::OtherSeat,
        SessionErrorKind::UnseenCard,
        SessionErrorKind::Rejected,
        SessionErrorKind::GameOver,
        SessionErrorKind::RecordUnavailable,
        SessionErrorKind::EngineFault,
    ];

    /// The snake_case name the kind has on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wire => "wire",
            Self::Load => "load",
            Self::Deck => "deck",
            Self::Creation => "creation",
            Self::UnknownSeat => "unknown_seat",
            Self::NotYourDecision => "not_your_decision",
            Self::OtherSeat => "other_seat",
            Self::UnseenCard => "unseen_card",
            Self::Rejected => "rejected",
            Self::GameOver => "game_over",
            Self::RecordUnavailable => "record_unavailable",
            Self::EngineFault => "engine_fault",
        }
    }

    fn from_name(name: &str) -> Option<SessionErrorKind> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == name)
    }
}

/// A Session Error: its kind, where it is (a definition or a wire path, such as `decks[1]` or
/// `action.player`; `None` when it is nowhere in particular) and a message for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionError {
    pub kind: SessionErrorKind,
    pub path: Option<String>,
    pub message: String,
}

pub(crate) fn write_session_error(error: &SessionError) -> String {
    render(&Out::Object(vec![
        ("format_version", Out::Number(FORMAT_VERSION)),
        ("kind", text(error.kind.as_str())),
        (
            "path",
            match &error.path {
                Some(path) => text(path.as_str()),
                None => Out::Null,
            },
        ),
        ("message", text(error.message.as_str())),
    ]))
}

pub(crate) fn read_session_error(text: &str) -> Result<SessionError, WireError> {
    let tree = open(text)?;
    let root = DefinitionPath::root();
    let members = object(&tree, &root)?;
    let name = kind(members, &root)?;
    let session_kind =
        SessionErrorKind::from_name(name).ok_or_else(|| unknown_kind(name, &root))?;
    let [_, _, path, message] = take(
        members,
        &root,
        ["format_version", "kind", "path", "message"],
    )?;
    let path = match present(path) {
        None => None,
        Some(node) => Some(string(node, &root.clone().key("path"))?.to_owned()),
    };
    let message = string(message, &root.key("message"))?.to_owned();
    Ok(SessionError {
        kind: session_kind,
        path,
        message,
    })
}

/// A Seed as bare decimal text: the Wire Format's decimal rule, without the JSON quotes. The error
/// is at the root.
pub(crate) fn read_seed(text: &str) -> Result<Seed, WireError> {
    decimal_64(&Node::String(text.to_owned()), &DefinitionPath::root()).map(Seed)
}

/// A Player id as bare decimal text, the Wire Format's decimal rule within the range of a `u32`.
/// The error is at the root.
pub(crate) fn read_player_id(text: &str) -> Result<PlayerId, WireError> {
    let root = DefinitionPath::root();
    let value = decimal_64(&Node::String(text.to_owned()), &root)?;
    u32::try_from(value)
        .map(PlayerId)
        .map_err(|_| WireError::new(root, WireErrorKind::OutOfRange))
}
