//! Game Records and exact Replay (ADR-0019).

use tcg_engine::declarative::{DeclarativeRuleset, GameRecord, Rejection, ReplayError};
use tcg_engine::random::Seed;
use tcg_engine::ruleset_definition::RulesetId;
use tcg_loader::{content_hash, load_card_catalog, load_ruleset_definition};
use tcg_selfplay::{self_play, Checks};

use crate::common::{
    decks, p, pass, ruleset_from, small, small_version_2, MAX_STEPS, SMALL_CATALOG, SMALL_RULESET,
};

#[test]
fn a_game_record_holds_the_identities_the_seed_and_the_accepted_actions() {
    let ruleset = small();
    let decks = decks(&ruleset);
    let mut record = GameRecord::new(&ruleset, &decks, Seed(77));
    record.push_accepted(pass(0));
    record.push_accepted(pass(1));

    assert_eq!(record.ruleset_id(), &RulesetId::new("small"));
    assert_eq!(
        record.ruleset_version(),
        ruleset.definition().meta().version()
    );
    assert_eq!(record.ruleset_version().get(), 1);
    assert_eq!(record.catalog(), ruleset.catalog().meta());
    assert_eq!(record.catalog().ruleset().as_str(), "small");
    assert_eq!(record.catalog().ruleset_version().get(), 1);
    assert_eq!(record.decks(), decks.as_slice());
    assert_eq!(record.seed(), Seed(77));
    assert_eq!(record.actions(), [pass(0), pass(1)]);
}

#[test]
fn replay_reproduces_the_event_traces_and_the_final_game_state() {
    let ruleset = small();
    let decks = decks(&ruleset);
    for seed in [3, 4, 5] {
        let game = self_play(&ruleset, &decks, Seed(seed), MAX_STEPS, Checks::On)
            .expect("the Game is played");

        // A second, separately loaded Ruleset: replay must not depend on the first value.
        let replay = small().replay(&game.record).expect("the record replays");

        assert!(replay.creation == game.creation, "seed {seed}: creation");
        assert_eq!(replay.traces.len(), game.record.actions().len());
        assert!(replay.traces == game.traces, "seed {seed}: Event Traces");
        assert!(replay.state == game.state, "seed {seed}: final GameState");
    }
}

#[test]
fn replay_rejects_a_record_of_another_ruleset() {
    let ruleset = small();
    let record = self_play(&ruleset, &decks(&ruleset), Seed(1), 10, Checks::On)
        .expect_err("a cap of 10 stops the Game")
        .record;

    // Version 2 of the ruleset, with a catalog of version 2: both identities differ, and the
    // ruleset identity is the one reported, because it is checked first.
    match small_version_2().replay(&record) {
        Err(ReplayError::RulesetMismatch {
            record_id,
            record_version,
            ruleset_id,
            ruleset_version,
        }) => {
            assert_eq!(record_id.as_str(), "small");
            assert_eq!(record_version.get(), 1);
            assert_eq!(ruleset_id.as_str(), "small");
            assert_eq!(ruleset_version.get(), 2);
        }
        other => panic!("expected RulesetMismatch, got {other:?}"),
    }
}

#[test]
fn replay_rejects_a_record_of_another_catalog() {
    let ruleset = small();
    let record = self_play(&ruleset, &decks(&ruleset), Seed(1), 10, Checks::On)
        .expect_err("a cap of 10 stops the Game")
        .record;

    // The definition of version 1 with the catalog of version 2: `DeclarativeRuleset::new` accepts
    // the pair, so the ruleset identity matches the record and only the catalog identity differs.
    let mismatched = DeclarativeRuleset::new(
        ruleset.definition().clone(),
        small_version_2().catalog().clone(),
    );
    match mismatched.replay(&record) {
        Err(ReplayError::CatalogMismatch { record, ruleset }) => {
            assert_eq!(record.ruleset_version().get(), 1);
            assert_eq!(ruleset.ruleset_version().get(), 2);
        }
        other => panic!("expected CatalogMismatch, got {other:?}"),
    }
}

#[test]
fn replay_reports_the_index_of_a_rejected_action() {
    let ruleset = small();
    let decks = decks(&ruleset);

    // The first Action of the record is by the wrong Player.
    let mut record = GameRecord::new(&ruleset, &decks, Seed(2));
    record.push_accepted(pass(1));
    assert_eq!(
        ruleset.replay(&record).err(),
        Some(ReplayError::ActionRejected {
            index: 0,
            rejection: Rejection::NotDecidingPlayer {
                player: p(1),
                deciding: p(0),
            },
        })
    );

    // A whole Game followed by one more Action: the index is the one after the last accepted.
    let game = self_play(&ruleset, &decks, Seed(2), MAX_STEPS, Checks::On).expect("the Game ends");
    let accepted = game.record.actions().len();
    let mut longer = game.record.clone();
    longer.push_accepted(pass(0));
    assert_eq!(
        ruleset.replay(&longer).err(),
        Some(ReplayError::ActionRejected {
            index: accepted,
            rejection: Rejection::GameOver,
        })
    );
}

/// The text of a file with a comment line appended: the same id and version, other bytes.
fn with_comment(text: &str) -> String {
    format!("{text}\n# a comment edit\n")
}

/// A record of the real Small Ruleset with at least one Action.
fn small_record() -> GameRecord {
    let ruleset = small();
    let record = self_play(&ruleset, &decks(&ruleset), Seed(1), 10, Checks::On)
        .expect_err("a cap of 10 stops the Game")
        .record;
    assert!(!record.actions().is_empty(), "the record has an Action");
    record
}

/// A record of the real Small Ruleset whose Action 0 is by the wrong Player: replaying it under
/// the same ruleset fails at index 0, so any error before that is a check of the identities.
fn record_with_a_rejected_first_action() -> GameRecord {
    let ruleset = small();
    let mut record = GameRecord::new(&ruleset, &decks(&ruleset), Seed(2));
    record.push_accepted(pass(1));
    record
}

#[test]
fn a_game_record_holds_both_content_hashes() {
    let ruleset = small();
    let record = GameRecord::new(&ruleset, &decks(&ruleset), Seed(5));

    assert_eq!(
        record.ruleset_content_hash(),
        ruleset.definition().meta().content_hash()
    );
    assert_eq!(record.ruleset_content_hash(), content_hash(SMALL_RULESET));
    assert_eq!(
        record.catalog().content_hash(),
        ruleset.catalog().meta().content_hash()
    );
    assert_eq!(record.catalog().content_hash(), content_hash(SMALL_CATALOG));

    // The record of a played Game holds the same two hashes.
    let game = self_play(&ruleset, &decks(&ruleset), Seed(5), MAX_STEPS, Checks::On)
        .expect("the Game ends");
    assert_eq!(
        game.record.ruleset_content_hash(),
        content_hash(SMALL_RULESET)
    );
    assert_eq!(
        game.record.catalog().content_hash(),
        content_hash(SMALL_CATALOG)
    );
}

#[test]
fn replay_rejects_a_record_whose_ruleset_text_was_edited() {
    let record = small_record();

    // The same id and version, the text edited, the same catalog text.
    let edited_text = with_comment(SMALL_RULESET);
    let edited = ruleset_from(&edited_text, SMALL_CATALOG);
    let expected = ReplayError::RulesetContentHashMismatch {
        record: content_hash(SMALL_RULESET),
        ruleset: content_hash(&edited_text),
    };

    assert_eq!(edited.replay(&record).err(), Some(expected.clone()));
    assert_eq!(
        edited.check_record_identities(&record),
        Err(expected.clone())
    );

    // Before any Action: a record whose Action 0 is rejected is still rejected for its ruleset
    // text, not for the Action.
    let unreplayable = record_with_a_rejected_first_action();
    assert_eq!(edited.replay(&unreplayable).err(), Some(expected));
    assert_eq!(
        small().replay(&unreplayable).err(),
        Some(ReplayError::ActionRejected {
            index: 0,
            rejection: Rejection::NotDecidingPlayer {
                player: p(1),
                deciding: p(0),
            },
        }),
        "the unedited ruleset reaches the Action"
    );
}

#[test]
fn replay_rejects_a_record_whose_catalog_text_was_edited() {
    let record = small_record();

    // The same ruleset text, the catalog text edited: the same ruleset id and version, other bytes.
    let edited_text = with_comment(SMALL_CATALOG);
    let definition = load_ruleset_definition(SMALL_RULESET).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, &edited_text).expect("the catalog loads");
    let edited = DeclarativeRuleset::new(definition, catalog);
    let expected = ReplayError::CatalogContentHashMismatch {
        record: content_hash(SMALL_CATALOG),
        ruleset: content_hash(&edited_text),
    };

    assert_eq!(edited.replay(&record).err(), Some(expected.clone()));
    assert_eq!(
        edited.check_record_identities(&record),
        Err(expected.clone())
    );

    // Before any Action: the rejected Action 0 is not reached.
    assert_eq!(
        edited.replay(&record_with_a_rejected_first_action()).err(),
        Some(expected)
    );
}

#[test]
fn the_ruleset_hash_is_checked_before_the_catalog_identity() {
    let record = small_record();

    // Both texts edited: the ruleset Content Hash is the one reported.
    let edited = ruleset_from(&with_comment(SMALL_RULESET), &with_comment(SMALL_CATALOG));
    assert_eq!(
        edited.replay(&record).err(),
        Some(ReplayError::RulesetContentHashMismatch {
            record: content_hash(SMALL_RULESET),
            ruleset: content_hash(&with_comment(SMALL_RULESET)),
        })
    );

    // The ruleset text edited and a catalog of another version (and another text): both the
    // ruleset Content Hash and the catalog identity fail, and the ruleset Content Hash, the
    // earlier check, is the one reported.
    let edited_ruleset_text = with_comment(SMALL_RULESET);
    let edited_definition =
        load_ruleset_definition(&edited_ruleset_text).expect("the edited ruleset loads");
    let hash_and_identity =
        DeclarativeRuleset::new(edited_definition, small_version_2().catalog().clone());
    assert_eq!(
        hash_and_identity.replay(&record).err(),
        Some(ReplayError::RulesetContentHashMismatch {
            record: content_hash(SMALL_RULESET),
            ruleset: content_hash(&edited_ruleset_text),
        })
    );

    // A catalog of another version and another text: the catalog identity is reported, not the
    // catalog Content Hash.
    let mismatched = DeclarativeRuleset::new(
        load_ruleset_definition(SMALL_RULESET).expect("the ruleset loads"),
        small_version_2().catalog().clone(),
    );
    assert_eq!(
        mismatched.replay(&record).err(),
        Some(ReplayError::CatalogMismatch {
            record: record.catalog().clone(),
            ruleset: small_version_2().catalog().meta().clone(),
        })
    );

    // Another id-and-version ruleset, with another text too: the id and version come first, so
    // the ruleset Content Hash is not the one reported.
    assert_eq!(
        small_version_2().replay(&record).err(),
        Some(ReplayError::RulesetMismatch {
            record_id: RulesetId::new("small"),
            record_version: record.ruleset_version(),
            ruleset_id: RulesetId::new("small"),
            ruleset_version: small_version_2().definition().meta().version(),
        })
    );
}
