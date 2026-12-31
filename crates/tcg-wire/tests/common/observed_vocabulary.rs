//! The vocabulary of an Observed Step or Observed Action document (ADR-0056): every object key the
//! Wire Format may write for an observation, mirroring `rulesets/formats.md`. A Card Instance Id
//! has no key here, so a document that names one fails the check. Shared by `#[path]` with the
//! golden test of `tcg-loader` and the self-play subset test of `tcg-selfplay`.

/// Every object key of an observation document, sorted. `kind` is the tag of every enum.
pub const OBSERVED_KEYS: &[&str] = &[
    "ability",
    "action",
    "active_player",
    "amount",
    "answer",
    "arguments",
    "bound",
    "card",
    "card_type",
    "cards",
    "change",
    "concealed",
    "controller",
    "count",
    "decider",
    "decision",
    "definition",
    "derived_reads",
    "duration",
    "effect",
    "events",
    "face",
    "field",
    "format_version",
    "from",
    "index",
    "item",
    "kind",
    "lasting_effects",
    "legal_actions",
    "losses",
    "moment",
    "order",
    "outcome",
    "owner",
    "param",
    "pending",
    "phase",
    "player",
    "player_state",
    "players",
    "prohibition",
    "reason",
    "redraw",
    "source",
    "stack",
    "state",
    "states",
    "taken",
    "to",
    "turn",
    "turn_number",
    "value",
    "viewer",
    "zone",
    "zones",
];

/// The object keys of `text`, a document in the canonical layout: one field per line, the key
/// first, so a line that starts (after its indent) with a quote starts with a key. No string of a
/// document holds a line break, so a value never continues on the next line.
pub fn object_keys(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for line in text.lines() {
        let line = line.trim_start();
        let Some(rest) = line.strip_prefix('"') else {
            continue;
        };
        let end = rest.find('"').expect("a key is closed on its line");
        if rest[end + 1..].starts_with(": ") {
            keys.push(rest[..end].to_string());
        }
    }
    keys
}

/// Asserts that every object key of `text` is in the vocabulary, and that none names an instance.
pub fn assert_in_vocabulary(text: &str, what: &str) {
    for key in object_keys(text) {
        assert!(
            OBSERVED_KEYS.contains(&key.as_str()),
            "{what}: the key `{key}` is not in the vocabulary of an observation document"
        );
        assert!(
            !key.contains("instance"),
            "{what}: the key `{key}` names a Card Instance Id"
        );
    }
}
