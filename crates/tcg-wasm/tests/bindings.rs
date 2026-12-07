//! Acceptance tests for ticket #143 [60] (ADR-0061), the native half: the WASM Binding over the
//! Local Game converts types and nothing else. Every binding function is callable natively because
//! an error is a `String`, the Session Error document's text, so these tests need neither Node nor
//! the `wasm-bindgen` CLI. The Node smoke test (`node_smoke.rs`) plays a Game through the real
//! JavaScript boundary.

use tcg_wasm::bindings::{format_version, LocalGameBinding};
use tcg_wasm::session::LocalGame;
use tcg_wire::{read_session_error, write_session_error, SessionErrorKind, FORMAT_VERSION};

const RULESET: &str = include_str!("../../../rulesets/duel-ruleset/duel-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/duel-ruleset/duel-catalog.yaml");
const DECK_A: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-a.yaml");
const DECK_B: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-b.yaml");

fn decks() -> Vec<String> {
    vec![DECK_A.to_owned(), DECK_B.to_owned()]
}

fn binding(seed: &str, seat: &str) -> Result<LocalGameBinding, String> {
    LocalGameBinding::new(RULESET, CATALOG, decks(), seed, seat)
}

#[test]
fn the_binding_format_version_is_the_wire_format_version() {
    assert_eq!(format_version(), FORMAT_VERSION.to_string());
    assert_eq!(format_version(), "1");
}

#[test]
fn a_binding_error_is_the_session_error_document_text() {
    // A bad Seed: the thrown text is the document of the session's own error.
    let thrown = binding("01", "0").err().expect("a thrown text");
    let session = LocalGame::new(RULESET, CATALOG, &[DECK_A, DECK_B], "01", "0")
        .err()
        .expect("a Session Error");
    assert_eq!(thrown, write_session_error(&session));
    let read = read_session_error(&thrown).expect("the text is a Session Error document");
    assert_eq!(read.kind, SessionErrorKind::Wire);
    assert_eq!(read.path.as_deref(), Some("seed"));

    // A bad Human Seat text, through the binding: nothing is converted on the way.
    let thrown = binding("0", "x").err().expect("a thrown text");
    let read = read_session_error(&thrown).expect("a Session Error document");
    assert_eq!(read.kind, SessionErrorKind::Wire);
    assert_eq!(read.path.as_deref(), Some("human_seat"));

    // `act` while the Opening Position is still pending: `not_your_decision`, the same text.
    let mut game = binding("0", "0").expect("a binding");
    let mut session =
        LocalGame::new(RULESET, CATALOG, &[DECK_A, DECK_B], "0", "0").expect("a session");
    let thrown = game.act("{}").expect_err("a thrown text");
    let expected = session.act("{}").expect_err("a Session Error");
    assert_eq!(thrown, write_session_error(&expected));
    assert_eq!(
        read_session_error(&thrown).expect("a document").kind,
        SessionErrorKind::NotYourDecision
    );

    // `record` before a Terminal Outcome: `record_unavailable`, likewise.
    let thrown = game.record().expect_err("a thrown text");
    let expected = session.record().expect_err("a Session Error");
    assert_eq!(thrown, write_session_error(&expected));
    assert_eq!(
        read_session_error(&thrown).expect("a document").kind,
        SessionErrorKind::RecordUnavailable
    );

    // What does not fail is the session's own text: the first step is the Opening Position.
    assert_eq!(
        game.next_step(),
        session.next_step().map_err(|_| String::new())
    );
}

// ---- no JavaScript value beyond strings

/// The words that would name a JavaScript value, a conversion or a serializer.
const FORBIDDEN: [&str; 7] = [
    "JsValue", "JsCast", "JsError", "js_sys", "web_sys", "serde", "Closure",
];

/// The types a `pub fn` of the module may take or return.
const ALLOWED_PARAMETERS: [&str; 3] = ["&str", "String", "Vec<String>"];
const ALLOWED_RESULTS: [&str; 6] = [
    "String",
    "Option<String>",
    "()",
    "LocalGameBinding",
    "Result<(), String>",
    "Result<LocalGameBinding, String>",
];

/// `text` split at the commas that are not inside angle brackets or parentheses.
fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0_i32;
    let mut current = String::new();
    for character in text.chars() {
        match character {
            '<' | '(' => depth += 1,
            '>' | ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(character);
    }
    parts.push(current);
    parts
        .into_iter()
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect()
}

/// The signature of each `pub fn` of `source`: its name, its parameter types (a receiver is none)
/// and its return type (`()` when it has none).
fn public_signatures(source: &str) -> Vec<(String, Vec<String>, String)> {
    let mut signatures = Vec::new();
    for (at, _) in source.match_indices("pub fn ") {
        let rest = &source[at + "pub fn ".len()..];
        let Some(open) = rest.find('(') else { continue };
        let name = rest[..open].trim().to_owned();
        // The parameter list closes at the parenthesis that matches `open`.
        let mut depth = 0_i32;
        let mut close = None;
        for (index, character) in rest.char_indices().skip(open) {
            match character {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }
        let close = close.expect("a parameter list closes");
        let parameters = split_top_level(&rest[open + 1..close])
            .into_iter()
            .filter(|parameter| !parameter.ends_with("self"))
            .map(|parameter| {
                let (_, ty) = parameter.split_once(':').expect("a typed parameter");
                ty.trim().to_owned()
            })
            .collect();
        let after = &rest[close + 1..];
        let end = after.find('{').expect("a body");
        let result = after[..end]
            .trim()
            .strip_prefix("->")
            .map_or("()".to_owned(), |ty| ty.trim().to_owned());
        signatures.push((name, parameters, result));
    }
    signatures
}

/// What `code` exports to JavaScript besides a `pub fn`, whose signature `public_signatures` checks:
/// a `pub` struct field (a field of an exported class is a property), a `pub async fn` (it returns
/// a promise) and an accessor attribute (`getter`, `setter`).
fn public_surface_violations(code: &str) -> Vec<String> {
    let mut violations = Vec::new();
    for line in code.lines().map(str::trim) {
        if line.contains("pub async fn") {
            violations.push(format!("a `pub async fn`: {line}"));
        }
        if line.starts_with("#[wasm_bindgen(")
            && (line.contains("getter") || line.contains("setter"))
        {
            violations.push(format!("an accessor: {line}"));
        }
        if let Some(rest) = line.strip_prefix("pub ") {
            let identifier: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let after = rest.get(identifier.len()..).unwrap_or("").trim_start();
            if !identifier.is_empty() && after.starts_with(':') {
                violations.push(format!("a `pub` field: {line}"));
            }
        }
    }
    violations
}

#[test]
fn the_public_surface_scan_names_a_field_an_async_fn_and_an_accessor() {
    let clean = "pub struct A {\n    game: B,\n}\npub fn f(&self) -> String {}\n";
    assert_eq!(public_surface_violations(clean), Vec::<String>::new());
    let field = "pub struct A {\n    pub game: B,\n}\n";
    assert_eq!(public_surface_violations(field).len(), 1);
    let async_fn = "impl A {\n    pub async fn act(&mut self) {}\n}\n";
    assert_eq!(public_surface_violations(async_fn).len(), 1);
    let accessor = "#[wasm_bindgen(getter)]\npub fn game(&self) -> String {}\n#[wasm_bindgen(js_name = x, setter)]\n";
    assert_eq!(public_surface_violations(accessor).len(), 2);
}

#[test]
fn the_bindings_name_no_javascript_value_beyond_strings() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/bindings.rs");
    let source = std::fs::read_to_string(path).expect("src/bindings.rs is readable");
    // Comments may say what the module does not name; the code may not name it.
    let code: String = source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    for word in FORBIDDEN {
        assert!(!code.contains(word), "src/bindings.rs names `{word}`");
    }

    let violations = public_surface_violations(&code);
    assert!(
        violations.is_empty(),
        "src/bindings.rs exports more than its `pub fn`s: {violations:?}"
    );

    let signatures = public_signatures(&code);
    let names: Vec<&str> = signatures
        .iter()
        .map(|(name, _, _)| name.as_str())
        .collect();
    assert_eq!(
        names,
        ["new", "next_step", "act", "record", "format_version"],
        "the exports of the binding"
    );
    for (name, parameters, result) in &signatures {
        for parameter in parameters {
            assert!(
                ALLOWED_PARAMETERS.contains(&parameter.as_str()),
                "`{name}` takes `{parameter}`"
            );
        }
        let result_ok = ALLOWED_RESULTS.contains(&result.as_str())
            || result
                .strip_prefix("Result<")
                .and_then(|inner| inner.strip_suffix(", String>"))
                .is_some_and(|ok| ALLOWED_RESULTS.contains(&ok));
        assert!(result_ok, "`{name}` returns `{result}`");
    }
}

#[test]
fn a_local_game_binding_does_not_implement_debug_or_display() {
    // The class JavaScript holds wraps the session: a `Debug` or a `Display` of it would print the
    // GameState, the Seed and every seat's Observer, as one of the session would.
    use std::fmt::{Debug, Display};
    use std::marker::PhantomData;
    trait NotImplemented {
        const IMPLEMENTED: bool = false;
    }
    impl<T> NotImplemented for T {}
    struct DebugProbe<T>(PhantomData<T>);
    impl<T: Debug> DebugProbe<T> {
        const IMPLEMENTED: bool = true;
    }
    struct DisplayProbe<T>(PhantomData<T>);
    impl<T: Display> DisplayProbe<T> {
        const IMPLEMENTED: bool = true;
    }
    const { assert!(!<DebugProbe<LocalGameBinding>>::IMPLEMENTED) };
    const {
        assert!(
            <DebugProbe<String>>::IMPLEMENTED,
            "the probe sees a Debug type"
        )
    };
    const { assert!(!<DisplayProbe<LocalGameBinding>>::IMPLEMENTED) };
    const {
        assert!(
            <DisplayProbe<String>>::IMPLEMENTED,
            "the probe sees a Display type"
        )
    };
}
