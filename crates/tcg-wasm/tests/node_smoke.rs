//! Acceptance test for ticket #143 [60] (ADR-0061): the Node smoke test. It runs only on wasm32,
//! under `wasm-bindgen-test-runner` and Node (`cargo test -p tcg-wasm --target
//! wasm32-unknown-unknown --test node_smoke`), and plays a Duel through the real JavaScript
//! boundary. Since ticket #190 [71] (ADR-0082) it plays a Game of the Leader Ruleset too, the one
//! the check page plays.
//!
//! Rust creates the WASM Binding from the shipped files of the ruleset and hands it to a
//! JavaScript function that plays the Human Seat with the first Observed Legal Action at every
//! decision, as a page would. Back in Rust, what JavaScript returns is checked against the same
//! Game driven through `session::LocalGame` with the same rule.
#![cfg(target_arch = "wasm32")]

use tcg_engine::declarative::DeclarativeRuleset;
use tcg_loader::{load_card_catalog, load_ruleset_definition};
use tcg_wasm::bindings::{format_version, LocalGameBinding};
use tcg_wasm::session::LocalGame;
use tcg_wire::{
    read_game_record, read_observed_step, read_session_error, write_observed_action,
    SessionErrorKind, FORMAT_VERSION,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

const RULESET: &str = include_str!("../../../rulesets/duel-ruleset/duel-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/duel-ruleset/duel-catalog.yaml");
const DECK_A: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-a.yaml");
const DECK_B: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-b.yaml");

const LEADER_RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const LEADER_CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const LEADER_DECK_A: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-a.yaml");
const LEADER_DECK_B: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-b.yaml");

/// The most Actions of the Human Seat the loop takes before it fails instead of hanging.
const STEP_CAP: u32 = 5_000;

#[wasm_bindgen(inline_js = r#"
export function play(template, cap, ruleset, catalog, deckA, deckB) {
  // wasm-bindgen writes an absent `Option<String>` as `undefined`, not `null`.
  const isTextOrAbsent = (value) => value === undefined || typeof value === 'string';
  const text = (value, what) => {
    if (typeof value !== 'string') {
      throw new Error(what + ' is not a string: ' + typeof value);
    }
    return value;
  };

  // The constructor of the class runs from JavaScript: a `string[]` of Deck Lists becomes the
  // `Vec<String>` of the binding. The game played is this instance, not the one Rust built.
  const LocalGame = template.constructor;
  const game = new LocalGame(ruleset, catalog, [deckA, deckB], '0', '0');

  // A constructor that fails throws a string too: a Seed with a leading zero does not read.
  let badSeed = null;
  try {
    new LocalGame(ruleset, catalog, [deckA, deckB], '01', '0');
  } catch (thrown) {
    badSeed = text(thrown, 'the value thrown by a constructor that failed');
  }
  if (badSeed === null) {
    throw new Error('a constructor with a bad Seed did not throw');
  }

  // `record()` before a Terminal Outcome throws, and what it throws is a string.
  let early = null;
  try {
    game.record();
  } catch (thrown) {
    early = text(thrown, 'the value thrown by an early record()');
  }
  if (early === null) {
    throw new Error('an early record() did not throw');
  }

  let last = null;
  let taken = 0;
  for (;;) {
    for (;;) {
      const step = game.nextStep();
      if (!isTextOrAbsent(step)) {
        throw new Error('nextStep() returned a ' + typeof step);
      }
      if (step === undefined) {
        break;
      }
      last = step;
    }
    const document = JSON.parse(text(last, 'the last Observed Step'));
    if (document.state.outcome !== null) {
      break;
    }
    if (taken >= cap) {
      throw new Error('the Game did not end within ' + cap + ' Actions of the Human Seat');
    }
    if (document.legal_actions.length === 0) {
      throw new Error('the Human Seat has no Observed Legal Action and the Game is on');
    }
    const result = game.act(
      JSON.stringify({ format_version: document.format_version, action: document.legal_actions[0] })
    );
    if (result !== undefined) {
      throw new Error('act() returned a value: ' + typeof result);
    }
    taken += 1;
  }

  const record = game.record();
  return [early, text(record, 'the final record'), badSeed];
}
"#)]
extern "C" {
    #[wasm_bindgen(catch)]
    fn play(
        template: JsValue,
        cap: u32,
        ruleset: &str,
        catalog: &str,
        deck_a: &str,
        deck_b: &str,
    ) -> Result<js_sys::Array, JsValue>;
}

fn duel() -> DeclarativeRuleset {
    ruleset_of(RULESET, CATALOG)
}

fn ruleset_of(ruleset: &str, catalog: &str) -> DeclarativeRuleset {
    let definition = load_ruleset_definition(ruleset).expect("a shipped ruleset");
    let catalog = load_card_catalog(&definition, catalog).expect("its catalog");
    DeclarativeRuleset::new(definition, catalog)
}

/// The record of the same Game played through the session in Rust, with the same rule: the first
/// Observed Legal Action at every decision of the Human Seat.
fn record_of_the_session_played_in_rust() -> String {
    record_of_a_session_of(RULESET, CATALOG, [DECK_A, DECK_B])
}

fn record_of_a_session_of(ruleset: &str, catalog: &str, decks: [&str; 2]) -> String {
    let mut session = LocalGame::new(ruleset, catalog, &decks, "0", "0").expect("a Local Game");
    let mut taken = 0_u32;
    loop {
        let mut last = None;
        while let Some(step) = session.next_step().expect("next_step") {
            last = Some(step);
        }
        let step = read_observed_step(&last.expect("a step")).expect("an Observed Step");
        if step.state.outcome().is_some() {
            break;
        }
        assert!(taken < STEP_CAP, "the Game does not end");
        let action = step
            .legal_actions
            .first()
            .expect("an Observed Legal Action");
        session
            .act(&write_observed_action(action))
            .expect("the first Observed Legal Action is accepted");
        taken += 1;
    }
    session.record().expect("the record")
}

#[wasm_bindgen_test]
fn a_local_game_played_from_javascript_reaches_its_terminal_outcome() {
    let game = LocalGameBinding::new(
        RULESET,
        CATALOG,
        vec![DECK_A.to_owned(), DECK_B.to_owned()],
        "0",
        "0",
    )
    .expect("a Local Game binding");
    // Rust builds one binding only to hand JavaScript its class: JavaScript constructs the Game it
    // plays, with a `string[]` of Deck Lists.
    let returned = play(
        JsValue::from(game),
        STEP_CAP,
        RULESET,
        CATALOG,
        DECK_A,
        DECK_B,
    )
    .expect("JavaScript played the Game");
    assert_eq!(returned.length(), 3);
    let early = returned.get(0).as_string().expect("a string");
    let record = returned.get(1).as_string().expect("a string");
    let bad_seed = returned.get(2).as_string().expect("a string");

    // The constructor that failed threw the Session Error `wire` at `seed`, as text.
    let error = read_session_error(&bad_seed).expect("a Session Error document");
    assert_eq!(error.kind, SessionErrorKind::Wire);
    assert_eq!(error.path.as_deref(), Some("seed"));

    // The early `record()` threw the Session Error `record_unavailable`, as text.
    let error = read_session_error(&early).expect("the thrown text is a Session Error document");
    assert_eq!(error.kind, SessionErrorKind::RecordUnavailable);
    assert_eq!(error.path, None);
    assert_eq!(error.message, "the Game has no Terminal Outcome yet");

    // The final record reads with the Wire Format's version and ends in a Terminal Outcome.
    // `read_game_record` rejects any other Format Version.
    assert_eq!(format_version(), FORMAT_VERSION.to_string());
    let ruleset = duel();
    let read = read_game_record(&record, &ruleset).expect("a Game Record document");
    let replay = ruleset.replay(&read).expect("the record replays");
    assert!(replay.state.outcome().is_some(), "a Terminal Outcome");

    // And it is, byte for byte, the record of the Game played in Rust: the binding adds nothing.
    assert_eq!(record, record_of_the_session_played_in_rust());
}

#[wasm_bindgen_test]
fn a_local_game_of_the_leader_ruleset_played_from_javascript_reaches_its_terminal_outcome() {
    let game = LocalGameBinding::new(
        LEADER_RULESET,
        LEADER_CATALOG,
        vec![LEADER_DECK_A.to_owned(), LEADER_DECK_B.to_owned()],
        "0",
        "0",
    )
    .expect("a Local Game binding");
    let returned = play(
        JsValue::from(game),
        STEP_CAP,
        LEADER_RULESET,
        LEADER_CATALOG,
        LEADER_DECK_A,
        LEADER_DECK_B,
    )
    .expect("JavaScript played the Game");
    assert_eq!(returned.length(), 3);
    let early = returned.get(0).as_string().expect("a string");
    let record = returned.get(1).as_string().expect("a string");
    let bad_seed = returned.get(2).as_string().expect("a string");

    let error = read_session_error(&bad_seed).expect("a Session Error document");
    assert_eq!(error.kind, SessionErrorKind::Wire);
    assert_eq!(error.path.as_deref(), Some("seed"));

    let error = read_session_error(&early).expect("the thrown text is a Session Error document");
    assert_eq!(error.kind, SessionErrorKind::RecordUnavailable);
    assert_eq!(error.path, None);
    assert_eq!(error.message, "the Game has no Terminal Outcome yet");

    assert_eq!(format_version(), FORMAT_VERSION.to_string());
    let ruleset = ruleset_of(LEADER_RULESET, LEADER_CATALOG);
    let read = read_game_record(&record, &ruleset).expect("a Game Record document");
    let replay = ruleset.replay(&read).expect("the record replays");
    assert!(replay.state.outcome().is_some(), "a Terminal Outcome");

    assert_eq!(
        record,
        record_of_a_session_of(
            LEADER_RULESET,
            LEADER_CATALOG,
            [LEADER_DECK_A, LEADER_DECK_B]
        )
    );
}
