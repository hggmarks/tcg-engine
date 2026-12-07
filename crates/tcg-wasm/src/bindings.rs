//! The WASM Binding (ADR-0061): the Local Game as a class a page or a Node script can call.
//!
//! The module converts types and nothing else. A constructor and a method take text (a Wire Format
//! document, a Seed or a Player id as decimal text, YAML text) or a list of texts, and return text,
//! nothing, or an absent value; an error is thrown as the text of the Session Error document, the
//! only thing the caller ever catches. There is no rule, no branch on game data and no conversion
//! beyond text here: every body calls the session and writes its error with `write_session_error`.
//! Nothing but text crosses, so the functions are callable from native tests too.
//!
//! The class has no `Clone` and no `PartialEq` on the JavaScript side: a copy of a session is an
//! undo and a lookahead against the policy (ADR-0060).

use tcg_wire::{write_session_error, FORMAT_VERSION};
use wasm_bindgen::prelude::wasm_bindgen;

use crate::session;

/// A Local Game, exported to JavaScript as `LocalGame`.
#[wasm_bindgen(js_name = LocalGame)]
pub struct LocalGameBinding {
    game: session::LocalGame,
}

#[wasm_bindgen(js_class = LocalGame)]
impl LocalGameBinding {
    /// `LocalGame::new` of the session: the ruleset, catalog and Deck List texts (`deck_yamls[i]`
    /// for seat `i`), the Seed and the Human Seat as decimal text.
    #[wasm_bindgen(constructor)]
    pub fn new(
        ruleset_yaml: &str,
        catalog_yaml: &str,
        deck_yamls: Vec<String>,
        seed: &str,
        human_seat: &str,
    ) -> Result<LocalGameBinding, String> {
        let decks: Vec<&str> = deck_yamls.iter().map(String::as_str).collect();
        session::LocalGame::new(ruleset_yaml, catalog_yaml, &decks, seed, human_seat)
            .map(|game| LocalGameBinding { game })
            .map_err(|error| write_session_error(&error))
    }

    /// `next_step` of the session: an Observed Step document, or nothing.
    #[wasm_bindgen(js_name = nextStep)]
    pub fn next_step(&mut self) -> Result<Option<String>, String> {
        self.game
            .next_step()
            .map_err(|error| write_session_error(&error))
    }

    /// `act` of the session, given an Observed Action document.
    pub fn act(&mut self, observed_action_json: &str) -> Result<(), String> {
        self.game
            .act(observed_action_json)
            .map_err(|error| write_session_error(&error))
    }

    /// `record` of the session: the Game Record document, once the Game has a Terminal Outcome.
    pub fn record(&self) -> Result<String, String> {
        self.game
            .record()
            .map_err(|error| write_session_error(&error))
    }
}

/// The Format Version of the Wire Format, as decimal text like the Seed.
#[wasm_bindgen(js_name = formatVersion)]
pub fn format_version() -> String {
    FORMAT_VERSION.to_string()
}
