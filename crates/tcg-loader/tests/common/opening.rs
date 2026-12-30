//! The Answers that keep every opening hand, shared by the test files that include it with
//! `#[path = "common/opening.rs"] mod opening;`, the self-play tests of `tcg-selfplay` among them.

use tcg_engine::declarative::{Action, Answer, DecisionKind, DeclarativeRuleset, Event, GameState};
use tcg_engine::ruleset::{Ruleset, Transition};

/// Answers `Redraw(false)` for each Player a creation asks whether to redraw, in turn: the
/// GameState that follows and every Event since the Empty GameState, the opening trace first. A
/// ruleset without a `redraw` step asks nobody, and the opening is returned as it is.
pub fn keep_opening_hands(
    ruleset: &DeclarativeRuleset,
    opening: &Transition<GameState, Event>,
) -> (GameState, Vec<Event>) {
    let mut state = opening.state.clone();
    let mut events = opening.trace.events().to_vec();
    while let Some(pending) = state
        .pending_decision()
        .filter(|pending| pending.kind() == DecisionKind::Redraw)
    {
        let action = Action::Answer {
            player: pending.decider(),
            answer: Answer::Redraw(false),
        };
        let transition = ruleset
            .transition(&state, &action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"));
        events.extend(transition.trace.events().iter().cloned());
        state = transition.state;
    }
    (state, events)
}
