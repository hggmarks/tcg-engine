//! Checks that the tests of a ruleset share, so that each is written once and a rule that the
//! ruleset gains is read from its definition.

use tcg_engine::ruleset_definition::{CardTypeId, FieldValue, Initializer, RulesetDefinition};

/// Whose states a state check reads.
#[derive(Debug, Clone, Copy)]
pub enum Stateful<'a> {
    /// The instance states a card of this Card Type has.
    Card(&'a CardTypeId),
    /// The Player states (ADR-0041).
    Player,
}

/// Checks that every state of `of` that the Ruleset Definition declares has its initial value, and
/// returns one failure for each that does not. `actual` reads the value a state has now; `None` is
/// a failure. `exceptions` name the states that are expected to differ, each with the value it
/// must have instead; an exception for a state the definition does not declare is a failure, as is
/// a state that starts at a field, which this check does not read. The states and their initial
/// values come from the definition alone, so a state the ruleset adds later is checked too.
pub fn state_failures(
    definition: &RulesetDefinition,
    of: Stateful<'_>,
    actual: impl Fn(&str) -> Option<FieldValue>,
    exceptions: &[(&str, FieldValue)],
) -> Vec<String> {
    let declared: Vec<(&str, Option<&FieldValue>)> = match of {
        Stateful::Card(card_type) => {
            let Some(card_type) = definition.card_type(card_type) else {
                return vec![format!(
                    "the ruleset has no Card Type `{}`",
                    card_type.as_str()
                )];
            };
            card_type
                .instance_state()
                .iter()
                .map(|state| match state.init() {
                    Initializer::Literal(value) => (state.name().as_str(), Some(value)),
                    Initializer::FromField(_) => (state.name().as_str(), None),
                })
                .collect()
        }
        Stateful::Player => definition
            .player_state()
            .iter()
            .map(|state| (state.id().as_str(), Some(state.init())))
            .collect(),
    };
    let mut failures: Vec<String> = exceptions
        .iter()
        .filter(|(name, _)| declared.iter().all(|(state, _)| state != name))
        .map(|(name, _)| format!("the exception `{name}` names no state the ruleset declares"))
        .collect();
    for (name, initial) in declared {
        let excepted = exceptions
            .iter()
            .find(|(exception, _)| *exception == name)
            .map(|(_, value)| value);
        let Some(expected) = excepted.or(initial) else {
            failures.push(format!(
                "`{name}` starts at a field, which this check does not read"
            ));
            continue;
        };
        match actual(name) {
            Some(value) if &value == expected => {}
            value => failures.push(format!("`{name}` is {value:?}, expected {expected:?}")),
        }
    }
    failures
}

/// Checks a claim that two things never happen together, over `both` transitions where they did:
/// `x` is how often the first happened and `y` the second. It fails when either never happened,
/// which would make the claim empty, and when they happened together.
pub fn never_together(x: usize, y: usize, both: usize) -> Vec<String> {
    let mut failures = Vec::new();
    if x == 0 {
        failures.push("the first never happened, so the check shows nothing".to_string());
    }
    if y == 0 {
        failures.push("the second never happened, so the check shows nothing".to_string());
    }
    if both > 0 {
        failures.push(format!("both happened together {both} times"));
    }
    failures
}
