//! The ordered tree a document is parsed into, before anything is checked.
//!
//! `serde_json` parses the text; this tree is all that is kept of it. Objects keep their order and
//! their duplicate keys, and a number keeps no float, so that nothing is decided by `serde_json`
//! beyond what is JSON syntax. The only error that comes from `serde_json` is the one of the text
//! not being JSON (ADR-0055); every other error is found by hand on this tree, never by the text
//! of a `serde_json` message.

use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use tcg_engine::definition_path::DefinitionPath;

use crate::error::{WireError, WireErrorKind};

/// A JSON value.
#[derive(Debug)]
pub(crate) enum Node {
    /// The members in document order, duplicates included.
    Object(Vec<(String, Node)>),
    Array(Vec<Node>),
    String(String),
    Number(Number),
    /// A boolean or a null: no field of the Wire Format has either.
    Other,
}

/// A JSON number, as far as the Wire Format reads one.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Number {
    Unsigned(u64),
    Negative,
    /// Written with a fraction or an exponent, or beyond the 64-bit integers.
    NotAnInteger,
}

struct NodeVisitor;

impl<'de> Visitor<'de> for NodeVisitor {
    type Value = Node;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bool<E>(self, _value: bool) -> Result<Node, E> {
        Ok(Node::Other)
    }

    fn visit_i64<E>(self, value: i64) -> Result<Node, E> {
        Ok(Node::Number(
            u64::try_from(value).map_or(Number::Negative, Number::Unsigned),
        ))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Node, E> {
        Ok(Node::Number(Number::Unsigned(value)))
    }

    fn visit_f64<E>(self, _value: f64) -> Result<Node, E> {
        Ok(Node::Number(Number::NotAnInteger))
    }

    fn visit_str<E>(self, value: &str) -> Result<Node, E> {
        Ok(Node::String(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Node, E> {
        Ok(Node::String(value))
    }

    fn visit_unit<E>(self) -> Result<Node, E> {
        Ok(Node::Other)
    }

    fn visit_none<E>(self) -> Result<Node, E> {
        Ok(Node::Other)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Node, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element::<Node>()? {
            items.push(item);
        }
        Ok(Node::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Node, A::Error> {
        let mut members = Vec::new();
        while let Some((key, value)) = map.next_entry::<String, Node>()? {
            members.push((key, value));
        }
        Ok(Node::Object(members))
    }
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Node, D::Error> {
        deserializer.deserialize_any(NodeVisitor)
    }
}

/// Parses `text` into a tree. The one error is `MalformedJson`, with the position `serde_json`
/// reports.
pub(crate) fn parse(text: &str) -> Result<Node, WireError> {
    serde_json::from_str::<Node>(text).map_err(|error| {
        WireError::new(
            DefinitionPath::root(),
            WireErrorKind::MalformedJson {
                line: u64::try_from(error.line()).unwrap_or(u64::MAX),
                column: u64::try_from(error.column()).unwrap_or(u64::MAX),
            },
        )
    })
}
