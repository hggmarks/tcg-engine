//! Writing a value as canonical JSON (ADR-0055), by hand: the engine value becomes a small tree
//! whose objects keep the declared field order, and the tree becomes text in one fixed layout.
//! Writing cannot fail, and the same value always gives the same bytes.
//!
//! The layout is `serde_json`'s pretty layout: two spaces of indent per level, `"key": value`, one
//! field or item per line, `[]` for an empty array, and a final newline. Strings are escaped as
//! RFC 8259 requires, though a valid identifier never needs it.

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{Action, Answer, Argument, GameRecord};

use crate::FORMAT_VERSION;

pub(crate) enum Out {
    /// The fields, in the order they are written.
    Object(Vec<(&'static str, Out)>),
    Array(Vec<Out>),
    Text(String),
    Number(u32),
    Bool(bool),
    Null,
}

pub(crate) fn text(value: impl Into<String>) -> Out {
    Out::Text(value.into())
}

pub(crate) fn write_action(action: &Action) -> String {
    render(&Out::Object(vec![
        ("format_version", Out::Number(FORMAT_VERSION)),
        ("action", action_out(action)),
    ]))
}

pub(crate) fn write_game_record(record: &GameRecord) -> String {
    let catalog = record.catalog();
    render(&Out::Object(vec![
        ("format_version", Out::Number(FORMAT_VERSION)),
        (
            "ruleset",
            Out::Object(vec![
                ("id", text(record.ruleset_id().as_str())),
                ("version", Out::Number(record.ruleset_version().get())),
                (
                    "content_hash",
                    text(record.ruleset_content_hash().to_string()),
                ),
            ]),
        ),
        (
            "catalog",
            Out::Object(vec![
                ("ruleset", text(catalog.ruleset().as_str())),
                (
                    "ruleset_version",
                    Out::Number(catalog.ruleset_version().get()),
                ),
                ("content_hash", text(catalog.content_hash().to_string())),
            ]),
        ),
        (
            "decks",
            Out::Array(record.decks().iter().map(deck_out).collect()),
        ),
        // A 64-bit value is a decimal string: exact in JavaScript.
        ("seed", text(record.seed().0.to_string())),
        (
            "actions",
            Out::Array(record.actions().iter().map(action_out).collect()),
        ),
    ]))
}

fn deck_out(deck: &DeckList) -> Out {
    let inputs = deck.inputs().iter().map(|input| {
        let cards = input.entries().iter().map(|entry| {
            Out::Object(vec![
                ("card", text(entry.card().as_str())),
                ("count", Out::Number(entry.count().get())),
            ])
        });
        Out::Object(vec![
            ("input", text(input.input().as_str())),
            ("cards", Out::Array(cards.collect())),
        ])
    });
    Out::Object(vec![("inputs", Out::Array(inputs.collect()))])
}

fn action_out(action: &Action) -> Out {
    match action {
        Action::Declared {
            player,
            action,
            arguments,
        } => Out::Object(vec![
            ("kind", text("declared")),
            ("player", Out::Number(player.0)),
            ("action", text(action.as_str())),
            (
                "arguments",
                Out::Array(
                    arguments
                        .iter()
                        .map(|argument| match argument {
                            Argument::Card(card) => Out::Object(vec![
                                ("kind", text("card")),
                                ("card", Out::Number(card.0)),
                            ]),
                        })
                        .collect(),
                ),
            ),
        ]),
        Action::Answer { player, answer } => Out::Object(vec![
            ("kind", text("answer")),
            ("player", Out::Number(player.0)),
            (
                "answer",
                match answer {
                    Answer::Option(index) => Out::Object(vec![
                        ("kind", text("option")),
                        ("index", Out::Number(*index)),
                    ]),
                    Answer::Card(card) => {
                        Out::Object(vec![("kind", text("card")), ("card", Out::Number(card.0))])
                    }
                    Answer::Redraw(redraw) => Out::Object(vec![
                        ("kind", text("redraw")),
                        ("redraw", Out::Bool(*redraw)),
                    ]),
                },
            ),
        ]),
        Action::Pass { player } => Out::Object(vec![
            ("kind", text("pass")),
            ("player", Out::Number(player.0)),
        ]),
        Action::Activate {
            player,
            card,
            ability,
        } => Out::Object(vec![
            ("kind", text("activate")),
            ("player", Out::Number(player.0)),
            ("card", Out::Number(card.0)),
            ("ability", Out::Number(*ability)),
        ]),
        Action::Concede { player } => Out::Object(vec![
            ("kind", text("concede")),
            ("player", Out::Number(player.0)),
        ]),
    }
}

pub(crate) fn render(out: &Out) -> String {
    let mut text = String::new();
    render_into(out, 0, &mut text);
    text.push('\n');
    text
}

fn indent(depth: usize, text: &mut String) {
    for _ in 0..depth {
        text.push_str("  ");
    }
}

fn render_into(out: &Out, depth: usize, text: &mut String) {
    let inner = depth.saturating_add(1);
    match out {
        Out::Number(number) => text.push_str(&number.to_string()),
        Out::Bool(value) => text.push_str(if *value { "true" } else { "false" }),
        Out::Null => text.push_str("null"),
        Out::Text(value) => escape_into(value, text),
        Out::Array(items) if items.is_empty() => text.push_str("[]"),
        Out::Object(fields) if fields.is_empty() => text.push_str("{}"),
        Out::Array(items) => {
            text.push_str("[\n");
            for (position, item) in items.iter().enumerate() {
                indent(inner, text);
                render_into(item, inner, text);
                separator(position, items.len(), text);
            }
            indent(depth, text);
            text.push(']');
        }
        Out::Object(fields) => {
            text.push_str("{\n");
            for (position, (name, value)) in fields.iter().enumerate() {
                indent(inner, text);
                escape_into(name, text);
                text.push_str(": ");
                render_into(value, inner, text);
                separator(position, fields.len(), text);
            }
            indent(depth, text);
            text.push('}');
        }
    }
}

/// The comma after every element but the last, then the line break.
fn separator(position: usize, length: usize, text: &mut String) {
    if position.saturating_add(1) < length {
        text.push(',');
    }
    text.push('\n');
}

/// `value` as a JSON string: `"` and `\` escaped, the control characters as `\b`, `\f`, `\n`,
/// `\r`, `\t` or `\u00xx` in lowercase hexadecimal, everything else as it is.
fn escape_into(value: &str, text: &mut String) {
    text.push('"');
    for character in value.chars() {
        match character {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\u{8}' => text.push_str("\\b"),
            '\u{c}' => text.push_str("\\f"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("\\t"),
            control if u32::from(control) < 0x20 => {
                text.push_str(&format!("\\u{:04x}", u32::from(control)));
            }
            other => text.push(other),
        }
    }
    text.push('"');
}
