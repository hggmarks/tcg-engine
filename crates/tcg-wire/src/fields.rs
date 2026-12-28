//! Reading a tree of [`Node`]s, stage 1: types, ranges, decimals, hexadecimal digits and kinds.
//!
//! The reader is liberal in whitespace and in the order of fields, and strict otherwise. In an
//! object the first error found wins, in this order: a duplicate field (document order), an
//! unknown field (document order), a missing field (declared order), then the values (declared
//! order). In a tagged object the `kind` is read first.

use std::collections::BTreeSet;

use tcg_engine::content_hash::ContentHash;
use tcg_engine::definition_path::DefinitionPath;

use crate::error::{WireError, WireErrorKind, WireType};
use crate::node::{Node, Number};

/// Stands in for a field that is missing, after the missing field was reported: never read.
static ABSENT: Node = Node::Null;

fn fail<T>(path: &DefinitionPath, kind: WireErrorKind) -> Result<T, WireError> {
    Err(WireError::new(path.clone(), kind))
}

fn wrong_type<T>(path: &DefinitionPath, expected: WireType) -> Result<T, WireError> {
    fail(path, WireErrorKind::WrongType { expected })
}

pub(crate) fn object<'a>(
    node: &'a Node,
    path: &DefinitionPath,
) -> Result<&'a [(String, Node)], WireError> {
    match node {
        Node::Object(members) => Ok(members),
        _ => wrong_type(path, WireType::Object),
    }
}

pub(crate) fn array<'a>(node: &'a Node, path: &DefinitionPath) -> Result<&'a [Node], WireError> {
    match node {
        Node::Array(items) => Ok(items),
        _ => wrong_type(path, WireType::Array),
    }
}

pub(crate) fn string<'a>(node: &'a Node, path: &DefinitionPath) -> Result<&'a str, WireError> {
    match node {
        Node::String(text) => Ok(text),
        _ => wrong_type(path, WireType::String),
    }
}

/// A `u32`: a JSON integer from 0 to `u32::MAX`.
pub(crate) fn unsigned_32(node: &Node, path: &DefinitionPath) -> Result<u32, WireError> {
    match node {
        Node::Number(Number::Unsigned(value)) => match u32::try_from(*value) {
            Ok(value) => Ok(value),
            Err(_) => fail(path, WireErrorKind::OutOfRange),
        },
        Node::Number(_) => fail(path, WireErrorKind::OutOfRange),
        _ => wrong_type(path, WireType::Number),
    }
}

/// A boolean.
pub(crate) fn boolean(node: &Node, path: &DefinitionPath) -> Result<bool, WireError> {
    match node {
        Node::Bool(value) => Ok(*value),
        _ => wrong_type(path, WireType::Boolean),
    }
}

/// The value of a field that may be absent: `None` for a JSON `null`, else the node itself. What
/// is not `null` is read as the type it should have, so a wrong type is that type's error.
pub(crate) fn present(node: &Node) -> Option<&Node> {
    match node {
        Node::Null => None,
        other => Some(other),
    }
}

/// An `i64`, written as a string of decimal digits matching `0|-?[1-9][0-9]*`: no `+`, no `-0`,
/// no exponent and no leading zero. `i64::MIN` is parsed as it is, never as a negated positive.
pub(crate) fn decimal_i64(node: &Node, path: &DefinitionPath) -> Result<i64, WireError> {
    let text = string(node, path)?;
    let digits = text.strip_prefix('-').unwrap_or(text);
    let only_digits = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    let grammar = only_digits && (!digits.starts_with('0') || text == "0");
    if !grammar {
        return fail(
            path,
            WireErrorKind::InvalidDecimal {
                text: text.to_owned(),
            },
        );
    }
    match text.parse::<i64>() {
        Ok(value) => Ok(value),
        Err(_) => fail(path, WireErrorKind::OutOfRange),
    }
}

/// A `u64`, written as a string of decimal digits without a sign, an exponent or a leading zero.
pub(crate) fn decimal_64(node: &Node, path: &DefinitionPath) -> Result<u64, WireError> {
    let text = string(node, path)?;
    let digits_only = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let leading_zero = text.len() > 1 && text.starts_with('0');
    if !digits_only || leading_zero {
        return fail(
            path,
            WireErrorKind::InvalidDecimal {
                text: text.to_owned(),
            },
        );
    }
    match text.parse::<u64>() {
        Ok(value) => Ok(value),
        Err(_) => fail(path, WireErrorKind::OutOfRange),
    }
}

/// A Content Hash: exactly 64 lowercase hexadecimal digits.
pub(crate) fn content_hash(node: &Node, path: &DefinitionPath) -> Result<ContentHash, WireError> {
    let text = string(node, path)?;
    let invalid = || {
        WireError::new(
            path.clone(),
            WireErrorKind::InvalidContentHash {
                text: text.to_owned(),
            },
        )
    };
    if text.len() != 64
        || !text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(invalid());
    }
    let mut bytes = Vec::with_capacity(32);
    for pair in text.as_bytes().chunks(2) {
        let digits = std::str::from_utf8(pair).map_err(|_| invalid())?;
        bytes.push(u8::from_str_radix(digits, 16).map_err(|_| invalid())?);
    }
    let bytes = <[u8; 32]>::try_from(bytes).map_err(|_| invalid())?;
    Ok(ContentHash::from_bytes(bytes))
}

/// The values of the declared fields of an object, in declared order, once the object has no
/// duplicate, unknown or missing field.
pub(crate) fn take<'a, const N: usize>(
    members: &'a [(String, Node)],
    path: &DefinitionPath,
    declared: [&'static str; N],
) -> Result<[&'a Node; N], WireError> {
    check_names(members, path, &declared, None)?;
    values(members, path, declared)
}

/// Like [`take`], for an object that may also have the field `optional`: `None` when it is absent.
pub(crate) fn take_with_optional<'a, const N: usize>(
    members: &'a [(String, Node)],
    path: &DefinitionPath,
    declared: [&'static str; N],
    optional: &'static str,
) -> Result<([&'a Node; N], Option<&'a Node>), WireError> {
    check_names(members, path, &declared, Some(optional))?;
    Ok((values(members, path, declared)?, find(members, optional)))
}

/// No field of the object is given twice and none is unknown, in document order.
fn check_names(
    members: &[(String, Node)],
    path: &DefinitionPath,
    declared: &[&'static str],
    optional: Option<&'static str>,
) -> Result<(), WireError> {
    let mut seen = BTreeSet::new();
    for (name, _) in members {
        if !seen.insert(name.as_str()) {
            return fail(
                path,
                WireErrorKind::DuplicateField {
                    field: name.clone(),
                },
            );
        }
    }
    for (name, _) in members {
        if !declared.contains(&name.as_str()) && optional != Some(name.as_str()) {
            return fail(
                path,
                WireErrorKind::UnknownField {
                    field: name.clone(),
                },
            );
        }
    }
    Ok(())
}

/// The values of the declared fields, none of which is missing.
fn values<'a, const N: usize>(
    members: &'a [(String, Node)],
    path: &DefinitionPath,
    declared: [&'static str; N],
) -> Result<[&'a Node; N], WireError> {
    let found = declared.map(|name| find(members, name));
    for (name, value) in declared.iter().zip(&found) {
        if value.is_none() {
            return fail(
                path,
                WireErrorKind::MissingField {
                    field: (*name).to_owned(),
                },
            );
        }
    }
    Ok(found.map(|value| value.unwrap_or(&ABSENT)))
}

fn find<'a>(members: &'a [(String, Node)], name: &str) -> Option<&'a Node> {
    members
        .iter()
        .find(|(member, _)| member == name)
        .map(|(_, value)| value)
}

/// The `kind` of a tagged object: read first, so a missing or ill-typed `kind` is reported before
/// anything else of the object.
pub(crate) fn kind<'a>(
    members: &'a [(String, Node)],
    path: &DefinitionPath,
) -> Result<&'a str, WireError> {
    match find(members, "kind") {
        Some(value) => string(value, &path.clone().key("kind")),
        None => fail(
            path,
            WireErrorKind::MissingField {
                field: "kind".to_owned(),
            },
        ),
    }
}

/// The error of a `kind` that is none of the kinds of its object.
pub(crate) fn unknown_kind(kind: &str, path: &DefinitionPath) -> WireError {
    WireError::new(
        path.clone().key("kind"),
        WireErrorKind::UnknownKind {
            kind: kind.to_owned(),
        },
    )
}
