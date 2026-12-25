//! Acceptance tests for guardrail #178 (ADR-0077): the Liveness Check, `check_liveness`.

use tcg_engine::declarative::{DeclarativeRuleset, GameCreationError};
use tcg_engine::random::Seed;
use tcg_engine::ruleset::LegalActions;
use tcg_selfplay::{
    check_liveness, self_play, verify_record, Checks, FailureKind, SelfPlayFailure,
};

use crate::common::{decks, leader, leader_decks, small, small_with_ruleset};

/// Steps far below the length of a Game of either shipped ruleset.
const FEW_STEPS: usize = 12;

/// The Small Ruleset whose `pass_turn` costs more mana than a Player ever has: it loads (the phase
/// still has an action that ends the Turn), and a Player who has played all it can has nothing left
/// to do while the Game is on.
fn stuck() -> DeclarativeRuleset {
    small_with_ruleset(
        "  - id: pass_turn\n    effects:",
        "  - id: pass_turn\n    cost:\n      - tap: { zone: mana_zone, count: 100 }\n    effects:",
    )
}

#[test]
fn a_ruleset_whose_deciding_player_has_no_legal_action_is_not_live() {
    let ruleset = stuck();
    let decks = decks(&ruleset);
    let check = || -> Box<SelfPlayFailure> {
        check_liveness(&ruleset, &decks, Seed(0), 200).expect_err("the ruleset is not live")
    };
    let failure = check();

    assert_eq!(failure.kind, FailureKind::NoLegalAction);
    assert_eq!(failure.seed, Seed(0));
    assert_eq!(failure.record.seed(), Seed(0));
    assert_eq!(
        failure.action_index,
        failure.record.actions().len().checked_sub(1)
    );

    // The record reproduces it: it replays to the stuck GameState.
    let replay = verify_record(&ruleset, &failure.record).expect("the record replays");
    assert_eq!(replay.state.outcome(), None);
    assert_eq!(ruleset.legal_actions(&replay.state), []);

    // The same call gives the same failure.
    assert_eq!(check(), failure);

    // The GameState the bound ends on is checked too: `steps` Actions reach the stuck one, and a
    // bound of one fewer ends before it.
    let steps = failure.record.actions().len();
    assert_eq!(
        check_liveness(&ruleset, &decks, Seed(0), steps),
        Err(failure.clone())
    );
    let short = steps
        .checked_sub(1)
        .expect("the Game gets stuck after an Action");
    assert_eq!(check_liveness(&ruleset, &decks, Seed(0), short), Ok(()));
}

#[test]
fn a_shipped_ruleset_is_live() {
    let (small, leader) = (small(), leader());
    for (ruleset, decks) in [(&small, decks(&small)), (&leader, leader_decks(&leader))] {
        // The bound is far below the length of the Game: self-play would report the Step Cap.
        let capped = self_play(ruleset, &decks, Seed(0), FEW_STEPS, Checks::Off)
            .expect_err("the Game is longer than the bound");
        assert_eq!(
            capped.kind,
            FailureKind::StepCapReached {
                max_steps: FEW_STEPS
            }
        );

        assert_eq!(check_liveness(ruleset, &decks, Seed(0), FEW_STEPS), Ok(()));
        // The Opening Position alone.
        assert_eq!(check_liveness(ruleset, &decks, Seed(0), 0), Ok(()));
    }
}

#[test]
fn a_game_that_cannot_be_created_is_reported_by_the_liveness_check() {
    let ruleset = small();
    let mut decks = decks(&ruleset);
    decks.truncate(1);

    let failure = check_liveness(&ruleset, &decks, Seed(0), FEW_STEPS)
        .expect_err("one deck creates no Game of two Players");

    assert_eq!(
        failure.kind,
        FailureKind::Creation(GameCreationError::WrongDeckCount {
            players: 2,
            decks: 1
        })
    );
    assert_eq!(failure.action_index, None);
}
