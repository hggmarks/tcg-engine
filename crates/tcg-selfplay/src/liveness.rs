//! The Liveness Check (guardrail #178, ADR-0077): bounded random play that fails in a GameState
//! where the Game is on and nobody can act.

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{DeclarativeRuleset, GameRecord};
use tcg_engine::policy::UniformRandomPolicy;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Ruleset};

use crate::harness::{failure, FailureKind, SelfPlayFailure};

/// Plays up to `max_steps` Actions with the Uniform Random Policy and checks Liveness in every
/// GameState reached, the last one included: the Game is over, or the Deciding Player has at least
/// one Legal Action and each listed Action is accepted. Reaching `max_steps` is `Ok`, unlike the
/// Step Cap of [`crate::self_play`]. It plays the same Game as `self_play` of the same Seed, and it
/// checks no Invariant.
///
/// A ruleset without a `turn` section has no action phase, so no Action but an Answer to a
/// `redraw` of its setup is ever listed: a Game of one that is not over once setup completes is
/// never live, and the check is not called on one.
pub fn check_liveness(
    ruleset: &DeclarativeRuleset,
    decks: &[DeckList],
    seed: Seed,
    max_steps: usize,
) -> Result<(), Box<SelfPlayFailure>> {
    let mut record = GameRecord::new(ruleset, decks, seed);
    let mut state = match ruleset.create_game(decks, seed) {
        Ok(creation) => creation.opening.state,
        Err(error) => return Err(failure(record, FailureKind::Creation(error))),
    };
    let mut policy = UniformRandomPolicy::for_seed(seed);
    while state.outcome().is_none() {
        let legal = ruleset.legal_actions(&state);
        let decider = state.deciding_player();
        if !legal.iter().any(|action| action.player() == decider) {
            return Err(failure(record, FailureKind::NoLegalAction));
        }
        let chosen = policy.choose(&legal);
        let mut next = None;
        for action in &legal {
            match ruleset.transition(&state, action) {
                Ok(transition) => {
                    if Some(action) == chosen {
                        next = Some((action.clone(), transition.state));
                    }
                }
                Err(rejection) => {
                    let kind = FailureKind::LegalActionRejected {
                        action: action.clone(),
                        rejection,
                    };
                    return Err(failure(record, kind));
                }
            }
        }
        if record.actions().len() >= max_steps {
            break;
        }
        // The listing is not empty here, so the policy chose one of it.
        let Some((action, after)) = next else {
            return Err(failure(record, FailureKind::NoLegalAction));
        };
        record.push_accepted(action);
        state = after;
    }
    Ok(())
}
