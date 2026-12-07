//! Acceptance test for ticket #143 [60] (ADR-0061): the Node smoke test. It runs only on wasm32,
//! under `wasm-bindgen-test-runner` and Node (`cargo test -p tcg-wasm --target
//! wasm32-unknown-unknown --test node_smoke`), and plays a Duel through the real JavaScript
//! boundary.
//!
//! Rust creates the WASM Binding from the shipped Duel files and hands it to a JavaScript function
//! that plays the Human Seat with the first Observed Legal Action at every decision, as a page
//! would. Back in Rust, what JavaScript returns is checked against the same Game driven through
//! `session::LocalGame` with the same rule.
#![cfg(target_arch = "wasm32")]

use tcg_engine::declarative::DeclarativeRuleset;
use tcg_loader::{load_card_catalog, load_ruleset_definition};
use tcg_wasm::bindings::LocalGameBinding;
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

/// The most Actions of the Human Seat the loop takes before it fails instead of hanging.
const STEP_CAP: u32 = 5_000;

#[wasm_bindgen(inline_js = r#"
export function play(game, cap) {
  const isTextOrNull = (value) => value === null || typeof value === 'string';
  const text = (value, what) => {
    if (typeof value !== 'string') {
      throw new Error(what + ' is not a string: ' + typeof value);
    }
    return value;
  };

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
      if (!isTextOrNull(step)) {
        throw new Error('nextStep() returned a ' + typeof step);
      }
      if (step === null) {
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
  return [early, text(record, 'the final record')];
}
"#)]
extern "C" {
    #[wasm_bindgen(catch)]
    fn play(game: JsValue, cap: u32) -> Result<js_sys::Array, JsValue>;
}

fn duel() -> DeclarativeRuleset {
    let definition = load_ruleset_definition(RULESET).expect("the Duel Ruleset");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the Duel catalog");
    DeclarativeRuleset::new(definition, catalog)
}

/// The record of the same Game played through the session in Rust, with the same rule: the first
/// Observed Legal Action at every decision of the Human Seat.
fn record_of_the_session_played_in_rust() -> String {
    let mut session =
        LocalGame::new(RULESET, CATALOG, &[DECK_A, DECK_B], "0", "0").expect("a Local Game");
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
    let returned = play(JsValue::from(game), STEP_CAP).expect("JavaScript played the Game");
    assert_eq!(returned.length(), 2);
    let early = returned.get(0).as_string().expect("a string");
    let record = returned.get(1).as_string().expect("a string");

    // The early `record()` threw the Session Error `record_unavailable`, as text.
    let error = read_session_error(&early).expect("the thrown text is a Session Error document");
    assert_eq!(error.kind, SessionErrorKind::RecordUnavailable);
    assert_eq!(error.path, None);
    assert_eq!(error.message, "the Game has no Terminal Outcome yet");

    // The final record reads with the Wire Format's version and ends in a Terminal Outcome.
    let parsed = js_sys::JSON::parse(&record).expect("the record is JSON");
    let version = js_sys::Reflect::get(&parsed, &JsValue::from_str("format_version"))
        .expect("a format_version field");
    assert_eq!(version.as_f64(), Some(f64::from(FORMAT_VERSION)));
    let ruleset = duel();
    let read = read_game_record(&record, &ruleset).expect("a Game Record document");
    let replay = ruleset.replay(&read).expect("the record replays");
    assert!(replay.state.outcome().is_some(), "a Terminal Outcome");

    // And it is, byte for byte, the record of the Game played in Rust: the binding adds nothing.
    assert_eq!(record, record_of_the_session_played_in_rust());
}
