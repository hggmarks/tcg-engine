//! The Wire Format of the engine's values: a Game Record and an Action as canonical JSON
//! (ADR-0055), and what a client receives and sends, an Observed Step and an Observed Action
//! (ADR-0056), and what a session reports when a call fails, a Session Error (ADR-0060).
//!
//! A document is a JSON object whose first field is `format_version`; only Format Version 1
//! exists. The text is canonical: fields in a fixed declared order, no maps, one fixed pretty
//! layout and a final newline, so the same value always writes the same bytes. Every 64-bit value
//! (the Seed) is a decimal JSON string, exact in JavaScript; a `u32` is a JSON number; a Content
//! Hash is 64 lowercase hexadecimal digits. An absent value is `null`, an enum without fields a
//! snake_case string and a signed 64-bit value a decimal string with an optional `-` (ADR-0056).
//! The shape of each document is in `rulesets/formats.md`.
//!
//! Writing is by hand and cannot fail. Reading goes through an ordered tree (`serde_json` parses
//! the text, nothing else of it is used), is liberal in whitespace and in the order of fields and
//! strict otherwise, and returns a [`WireError`] naming where it failed, never a panic. In an
//! object the first error found wins, in this order: a duplicate field, an unknown field, a
//! missing field, then the values in declared order; in a tagged object the `kind` is read first.
//! `format_version` is checked before anything else. Two stages follow: every shape error of the
//! whole document (types, ranges, decimals, hexadecimal digits, kinds), then every engine check,
//! in declared field order: the identifier grammar and the Deck Lists of a Game Record; the
//! identifier grammar, the Player Order and the Terminal Outcome of an Observed Step.
//!
//! What is read is not checked against a ruleset beyond its Deck Lists, which are validated with
//! the ruleset the record is read with. Whether the record is of that ruleset (ids, versions,
//! Content Hashes) and whether its Actions are legal is Replay's (ADR-0019, ADR-0054). A record of
//! another ruleset can therefore fail as an invalid Deck List before Replay could say it is of
//! another ruleset.
//!
//! "No panics on any input" is a lint (ADR-0053), as in the engine and the loader.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::dbg_macro
)]

mod error;
mod fields;
mod node;
mod observed_read;
mod observed_write;
mod read;
mod session_error;
mod write;

use tcg_engine::declarative::{
    Action, DeclarativeRuleset, GameRecord, ObservedAction, ObservedStep,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;

pub use error::{WireError, WireErrorKind, WireType};
pub use session_error::{SessionError, SessionErrorKind};

/// The only Format Version there is.
pub const FORMAT_VERSION: u32 = 1;

/// Writes a Game Record as a canonical JSON document.
pub fn write_game_record(record: &GameRecord) -> String {
    write::write_game_record(record)
}

/// Reads a Game Record. Its Deck Lists are validated with `ruleset`'s definition and catalog; its
/// identity is not compared with `ruleset`'s (Replay does that).
pub fn read_game_record(text: &str, ruleset: &DeclarativeRuleset) -> Result<GameRecord, WireError> {
    read::read_game_record(text, ruleset)
}

/// Writes an Action as a canonical JSON document.
pub fn write_action(action: &Action) -> String {
    write::write_action(action)
}

/// Reads an Action document.
pub fn read_action(text: &str) -> Result<Action, WireError> {
    read::read_action(text)
}

/// Writes an Observed Step, what a Viewer observes at one step of a Game, as a canonical JSON
/// document (ADR-0056).
pub fn write_observed_step(step: &ObservedStep) -> String {
    observed_write::write_observed_step(step)
}

/// Reads an Observed Step document. Only its shape and its identifiers are checked, never its
/// consistency with a ruleset or an Observer.
pub fn read_observed_step(text: &str) -> Result<ObservedStep, WireError> {
    observed_read::read_observed_step(text)
}

/// Writes an Observed Action, what a Viewer sends, as a canonical JSON document (ADR-0056).
pub fn write_observed_action(action: &ObservedAction) -> String {
    observed_write::write_observed_action(action)
}

/// Reads an Observed Action document. It becomes an engine Action only through
/// `DeclarativeRuleset::translate_action`, which checks the handles against the Observer.
pub fn read_observed_action(text: &str) -> Result<ObservedAction, WireError> {
    observed_read::read_observed_action(text)
}

/// Writes a Session Error as a canonical JSON document (ADR-0060).
pub fn write_session_error(error: &SessionError) -> String {
    session_error::write_session_error(error)
}

/// Reads a Session Error document, with every rule of ADR-0055: the `kind` is read first.
pub fn read_session_error(text: &str) -> Result<SessionError, WireError> {
    session_error::read_session_error(text)
}

/// Reads a Seed as bare text, the decimal of a Game Record's `seed` without its JSON quotes:
/// digits only, no sign, no exponent, no leading zero, at most `u64::MAX`. The error is at the
/// root (ADR-0060).
pub fn read_seed(text: &str) -> Result<Seed, WireError> {
    session_error::read_seed(text)
}

/// Reads a Player id as bare text, with the decimal rule of [`read_seed`] within the range of a
/// `u32`: the Human Seat of a Local Game crosses a binding as text (ADR-0061). The error is at the
/// root.
pub fn read_player_id(text: &str) -> Result<PlayerId, WireError> {
    session_error::read_player_id(text)
}
