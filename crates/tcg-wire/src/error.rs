//! The typed errors of reading a Wire Format document (ADR-0055).

use std::fmt;

use tcg_engine::deck_list::DeckError;
use tcg_engine::declarative::ApplyError;
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerOrderError;

/// Why a document cannot be read, and where. The first error found wins, in the order the module
/// documentation of the crate gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireError {
    /// Where the error is: the root for the document as a whole, otherwise the keys and indexes
    /// from the root, such as `actions[3].card`.
    pub path: DefinitionPath,
    pub kind: WireErrorKind,
}

/// The kinds of error. The comment on each variant is the path its error carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireErrorKind {
    /// The root: the text is not JSON. `line` and `column` count from 1, as `serde_json` reports
    /// them (0 for the column of an empty text).
    MalformedJson { line: u64, column: u64 },
    /// `format_version`: another Format Version than the one this crate reads.
    UnsupportedFormatVersion { found: u32 },
    /// The object that has the field.
    UnknownField { field: String },
    /// The object that lacks the field.
    MissingField { field: String },
    /// The object that has the field twice.
    DuplicateField { field: String },
    /// The value that is not of the type.
    WrongType { expected: WireType },
    /// A `u32` that is negative, not an integer or above `u32::MAX`, a Turn Number of 0, or a
    /// decimal beyond `u64` (a Seed) or beyond `i64` (an int field value or a Derived Read); the
    /// value. (A number beyond the range of `f64`, such as `1e400`, is not this: it
    /// is a syntax error of the document, `MalformedJson` at the root.)
    OutOfRange,
    /// A decimal string that does not match `0|[1-9][0-9]*` (`0|-?[1-9][0-9]*` for a signed one);
    /// the value.
    InvalidDecimal { text: String },
    /// The `kind` field of a tagged object, whose value is not one of its kinds; or a string that is
    /// not one of the values of an enum without fields (a Face, a decision kind), at the field.
    UnknownKind { kind: String },
    /// The string that does not match the identifier grammar.
    InvalidIdentifier { id: String },
    /// The string that is not 64 lowercase hexadecimal digits.
    InvalidContentHash { text: String },
    /// `decks[i]`: the Deck List of seat `i` is not legal for the ruleset it is read with.
    InvalidDeckList { error: DeckError },
    /// `state.players` of an Observed Step: the Players are not a Player Order (none, or one twice).
    InvalidPlayerOrder { error: PlayerOrderError },
    /// `state.outcome` of an Observed Step: the losses are not those of a Terminal Outcome of the
    /// Players of the state (none, an unknown Player, or not in seat order).
    InvalidTerminalOutcome { error: ApplyError },
}

/// The JSON type a value was expected to have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireType {
    Object,
    Array,
    String,
    Number,
    Boolean,
}

impl fmt::Display for WireType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Object => "an object",
            Self::Array => "an array",
            Self::String => "a string",
            Self::Number => "a number",
            Self::Boolean => "a boolean",
        })
    }
}

impl fmt::Display for WireErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedJson { line, column } => {
                write!(f, "malformed JSON at line {line}, column {column}")
            }
            Self::UnsupportedFormatVersion { found } => {
                write!(f, "unsupported format version {found}")
            }
            Self::UnknownField { field } => write!(f, "unknown field `{field}`"),
            Self::MissingField { field } => write!(f, "missing field `{field}`"),
            Self::DuplicateField { field } => write!(f, "duplicate field `{field}`"),
            Self::WrongType { expected } => write!(f, "expected {expected}"),
            Self::OutOfRange => f.write_str("number out of range"),
            Self::InvalidDecimal { text } => write!(
                f,
                "`{text}` is not a decimal without sign, exponent or leading zero"
            ),
            Self::UnknownKind { kind } => write!(f, "unknown kind `{kind}`"),
            Self::InvalidIdentifier { id } => write!(f, "`{id}` is not an identifier"),
            Self::InvalidContentHash { text } => {
                write!(f, "`{text}` is not 64 lowercase hexadecimal digits")
            }
            Self::InvalidDeckList { error } => write!(f, "invalid Deck List: {error}"),
            Self::InvalidPlayerOrder { error } => write!(f, "invalid Player Order: {error}"),
            Self::InvalidTerminalOutcome { error } => {
                write!(f, "invalid Terminal Outcome: {error}")
            }
        }
    }
}

/// `<path>: <kind>`, with the root path as `the document`.
impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.segments().is_empty() {
            f.write_str("the document")?;
        } else {
            write!(f, "{}", self.path)?;
        }
        write!(f, ": {}", self.kind)
    }
}

impl std::error::Error for WireError {}

impl WireError {
    pub(crate) fn new(path: DefinitionPath, kind: WireErrorKind) -> WireError {
        WireError { path, kind }
    }
}
