//! Acceptance tests for ticket #142 [59] (ADR-0060): the Local Game, a session in which one person
//! plays the Human Seat against the Uniform Random Policy, and the Session Errors it reports.
//!
//! The Game is the Duel Ruleset. The tests talk to the session as a client does: through documents
//! only (an Observed Step out, an Observed Action in, the Game Record at the end). The one test
//! driver, [`play_as_policy`], plays the Human Seat with the Uniform Random Policy's own rule, as
//! `self_play` does, so a Local Game it drives must be the self-played Game.

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, DeclarativeRuleset, ObservedAction, ObservedAnswer, ObservedArgument, ObservedCard,
    TakenArgument, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::policy::UniformRandomPolicy;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset};
use tcg_engine::ruleset_definition::ActionId;
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};
use tcg_selfplay::{self_play_observed, verify_record};
use tcg_wasm::session::LocalGame;
use tcg_wire::{
    read_game_record, read_observed_step, write_game_record, write_observed_action,
    write_observed_step, SessionError, SessionErrorKind,
};

const RULESET: &str = include_str!("../../../rulesets/duel-ruleset/duel-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/duel-ruleset/duel-catalog.yaml");
const DECK_A: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-a.yaml");
const DECK_B: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-b.yaml");

/// The Step Cap of the self-played Games: far above the longest Game of these Seeds.
const MAX_STEPS: usize = 1_000;

// ---- helpers

fn duel() -> (DeclarativeRuleset, Vec<DeckList>) {
    let definition = load_ruleset_definition(RULESET).expect("the Duel Ruleset");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the Duel catalog");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks = [DECK_A, DECK_B]
        .iter()
        .map(|yaml| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), yaml).expect("a sample deck")
        })
        .collect();
    (ruleset, decks)
}

fn new_game(seed: u64, human: u32) -> LocalGame {
    LocalGame::new(
        RULESET,
        CATALOG,
        &[DECK_A, DECK_B],
        &seed.to_string(),
        &human.to_string(),
    )
    .expect("a Local Game")
}

/// Every Observed Step document the session has for the Human Seat now, in order.
fn drain(local: &mut LocalGame) -> Vec<String> {
    let mut steps = Vec::new();
    while let Some(step) = local.next_step().expect("next_step") {
        steps.push(step);
    }
    steps
}

/// The Observed Legal Actions of the Human Seat in the last of `steps`.
fn legal_actions_of(steps: &[String]) -> Vec<ObservedAction> {
    let last = steps.last().expect("a step");
    read_observed_step(last)
        .expect("an Observed Step document")
        .legal_actions
}

/// Drains the session and returns the Human Seat's Observed Legal Actions (empty once the Game is
/// over). The session must have a step to hand over.
fn decision_of(local: &mut LocalGame) -> Vec<ObservedAction> {
    let steps = drain(local);
    legal_actions_of(&steps)
}

/// The Human Seat takes the first Observed Legal Action `count` times.
fn take_first_actions(local: &mut LocalGame, count: usize) {
    for _ in 0..count {
        let legal = decision_of(local);
        let first = legal.first().expect("the Game is still on");
        local.act(&write_observed_action(first)).expect("act");
    }
}

fn kind_of<T: std::fmt::Debug>(result: Result<T, SessionError>) -> SessionErrorKind {
    result.expect_err("a Session Error").kind
}

/// `act(document)` fails with `kind`, the session is what it was, and the next `next_step()` is
/// the one a copy of the session untouched by the call gives.
fn assert_act_fails_unchanged(local: &mut LocalGame, document: &str, kind: SessionErrorKind) {
    let before = local.clone();
    let error = local.act(document).expect_err("a Session Error");
    assert_eq!(error.kind, kind, "{}", error.message);
    assert!(*local == before, "the session is unchanged");
    let mut untouched = before;
    assert_eq!(local.next_step(), untouched.next_step());
}

/// An Observed Action of `player` that no ruleset action matches: `transition` rejects it.
fn unknown_action(player: PlayerId) -> String {
    write_observed_action(&ObservedAction::Declared {
        player,
        action: ActionId::parse("no_such_action").expect("an action id"),
        arguments: Vec::new(),
    })
}

struct Played {
    local: LocalGame,
    steps: Vec<String>,
}

/// A Local Game for `seed` whose Human Seat is driven by the Uniform Random Policy: a replica of
/// self-play (its own GameState, its own policy, its own Observer of the Human Seat) draws at each
/// decision with the rule self-play uses; when the Human Seat decides, the session is drained and
/// is given the Observed Legal Action that translates to the pick (not "the same index": the
/// Observed Listing Order puts Concealed Cards last, ADR-0048). At each decision of the Human Seat,
/// before its Action, `at_decision` is given the session and the Observed Steps drained since the
/// last decision.
fn play_as_policy(
    ruleset: &DeclarativeRuleset,
    decks: &[DeckList],
    seed: u64,
    human: PlayerId,
    at_decision: &mut dyn FnMut(&mut LocalGame, &[String]),
) -> Played {
    let mut local = new_game(seed, human.0);
    let creation = ruleset
        .create_game(decks, Seed(seed))
        .expect("a created Game");
    let mut state = creation.opening.state.clone();
    let mut observer = ruleset
        .observer(Viewer::Player(human), &creation.empty, &[])
        .expect("an Observer");
    ruleset
        .follow_events(
            &mut observer,
            &creation.empty,
            creation.opening.trace.events(),
        )
        .expect("the creation trace");
    let mut policy = UniformRandomPolicy::for_seed(Seed(seed));
    let mut steps = Vec::new();
    let mut taken = 0_usize;
    while state.outcome().is_none() {
        assert!(taken < MAX_STEPS, "seed {seed}: the Game does not end");
        let legal = ruleset.legal_actions(&state);
        assert!(
            legal
                .iter()
                .all(|action| action.player() == state.deciding_player()),
            "seed {seed}: every Legal Action is the Deciding Player's"
        );
        let pick: Action = policy.choose(&legal).cloned().expect("a Legal Action");
        if state.deciding_player() == human {
            let drained = drain(&mut local);
            at_decision(&mut local, &drained);
            steps.extend(drained);
            let observed = ruleset
                .observed_legal_actions(&observer, &state)
                .expect("the Observed Legal Actions")
                .into_iter()
                .find(|candidate| {
                    ruleset.translate_action(&observer, candidate).ok().as_ref() == Some(&pick)
                })
                .expect("the pick is among the Observed Legal Actions");
            local
                .act(&write_observed_action(&observed))
                .expect("the policy's pick is accepted");
        }
        let transition = ruleset.transition(&state, &pick).expect("a legal Action");
        ruleset
            .follow_transition(&mut observer, &state, &pick, &transition)
            .expect("the replica follows");
        state = transition.state;
        taken += 1;
    }
    steps.extend(drain(&mut local));
    Played { local, steps }
}

// ---- the same Game, the same observation, a record that verifies

#[test]
fn a_local_game_played_by_the_uniform_random_policy_is_the_self_play_game() {
    let (ruleset, decks) = duel();
    for seed in 0..100_u64 {
        let mut viewed: Vec<Vec<String>> = vec![Vec::new(), Vec::new()];
        let game = self_play_observed(&ruleset, &decks, Seed(seed), MAX_STEPS, &mut |step| {
            let Viewer::Player(PlayerId(seat)) = step.viewer else {
                panic!("a Player Viewer")
            };
            viewed[seat as usize].push(write_observed_step(step));
        })
        .unwrap_or_else(|failure| panic!("{failure}"));
        let record = write_game_record(&game.record);

        for human in 0..2_u32 {
            let played = play_as_policy(&ruleset, &decks, seed, PlayerId(human), &mut |_, _| {});
            let local_record = played.local.record().expect("the Game has ended");
            assert_eq!(
                local_record, record,
                "seed {seed}, Human Seat {human}: the Game Record"
            );
            let expected = &viewed[human as usize];
            assert_eq!(
                played.steps.len(),
                expected.len(),
                "seed {seed}, Human Seat {human}: the number of Observed Steps"
            );
            for (index, (got, wanted)) in played.steps.iter().zip(expected).enumerate() {
                assert_eq!(
                    got, wanted,
                    "seed {seed}, Human Seat {human}: Observed Step {index}"
                );
            }
        }

        if seed < 10 {
            let read = read_game_record(&record, &ruleset).expect("the record reads");
            verify_record(&ruleset, &read)
                .unwrap_or_else(|failure| panic!("seed {seed}: {failure}"));
        }
    }
}

// ---- the record boundary

#[test]
fn record_before_the_terminal_outcome_is_record_unavailable() {
    let mut local = new_game(0, 0);
    let at_creation = local.clone();
    assert_eq!(kind_of(local.record()), SessionErrorKind::RecordUnavailable);
    assert!(local == at_creation);

    take_first_actions(&mut local, 3);
    let mid_game = local.clone();
    assert_eq!(kind_of(local.record()), SessionErrorKind::RecordUnavailable);
    assert!(local == mid_game);
}

// ---- act

#[test]
fn act_with_a_step_pending_is_not_your_decision() {
    let mut local = new_game(0, 0);
    // The Opening Position has not been taken with `next_step()` yet.
    let pass = write_observed_action(&ObservedAction::Pass {
        player: PlayerId(0),
    });
    assert_act_fails_unchanged(&mut local, &pass, SessionErrorKind::NotYourDecision);

    // A step the previous `act` left pending is pending too.
    let mut local = new_game(0, 0);
    let legal = decision_of(&mut local);
    local
        .act(&write_observed_action(legal.first().expect("a decision")))
        .expect("act");
    assert_act_fails_unchanged(&mut local, &pass, SessionErrorKind::NotYourDecision);
}

#[test]
fn act_while_the_policy_seat_decides_is_not_your_decision() {
    // The Human Seat is the seat that is not deciding at the Opening Position.
    let opening = new_game(0, 0)
        .next_step()
        .expect("next_step")
        .expect("the Opening Position");
    let deciding = read_observed_step(&opening)
        .expect("an Observed Step document")
        .state
        .deciding_player();
    let human = if deciding == PlayerId(0) { 1 } else { 0 };
    let mut local = new_game(0, human);
    let opening = local
        .next_step()
        .expect("next_step")
        .expect("the Opening Position");
    let state = read_observed_step(&opening)
        .expect("an Observed Step document")
        .state;
    assert_ne!(state.deciding_player(), PlayerId(human));
    let pass = write_observed_action(&ObservedAction::Pass {
        player: PlayerId(human),
    });
    assert_act_fails_unchanged(&mut local, &pass, SessionErrorKind::NotYourDecision);
}

#[test]
fn act_with_an_unreadable_observed_action_is_wire() {
    let mut local = new_game(0, 0);
    decision_of(&mut local);

    assert_act_fails_unchanged(&mut local, "not json", SessionErrorKind::Wire);
    assert_act_fails_unchanged(
        &mut local,
        r#"{"format_version": 1}"#,
        SessionErrorKind::Wire,
    );

    // The path is the wire path of the error: the root is `null`, a field is its path.
    let error = local.act("not json").expect_err("a Session Error");
    assert_eq!(error.path, None);
    let error = local
        .act(r#"{"format_version": 1, "action": true}"#)
        .expect_err("a Session Error");
    assert_eq!(error.kind, SessionErrorKind::Wire);
    assert_eq!(error.path.as_deref(), Some("action"));
}

#[test]
fn act_naming_an_unknown_card_is_unseen_card() {
    let mut local = new_game(0, 0);
    decision_of(&mut local);
    let unknown = write_observed_action(&ObservedAction::Activate {
        player: PlayerId(0),
        card: ObservedCard(u32::MAX),
        ability: 0,
    });
    assert_act_fails_unchanged(&mut local, &unknown, SessionErrorKind::UnseenCard);

    let hidden_argument = write_observed_action(&ObservedAction::Declared {
        player: PlayerId(0),
        action: ActionId::parse("normal_summon").expect("an action id"),
        arguments: vec![ObservedArgument::Card(ObservedCard(u32::MAX))],
    });
    assert_act_fails_unchanged(&mut local, &hidden_argument, SessionErrorKind::UnseenCard);
}

#[test]
fn act_naming_a_hidden_card_in_an_answer_is_unseen_card() {
    let mut local = new_game(0, 0);
    decision_of(&mut local);
    let hidden = write_observed_action(&ObservedAction::Answer {
        player: PlayerId(0),
        answer: ObservedAnswer::Card(TakenArgument::HiddenCard),
    });
    assert_act_fails_unchanged(&mut local, &hidden, SessionErrorKind::UnseenCard);
}

// A retired handle (a card that left the Human Seat's sight) has no test here: no card of the Duel
// Ruleset leaves a Viewer's sight (a card goes from a hidden zone into sight, never back), so no
// Observed Event `CardMovedOutOfSight` occurs in Seeds `0..100` for Human Seat 0 (measured). The
// handle that was never issued, above, takes the same `UnknownObservedCard` path of
// `translate_action`, which is the one `unseen_card` maps.

#[test]
fn a_rejected_act_names_no_hidden_card() {
    // The message of a `rejected` Session Error is a fixed text: the same whichever Concealed Card
    // of the opponent the Action names (an engine Rejection would name its Card Instance Id, which
    // the Deck Lists turn into a Card Definition).
    let (ruleset, decks) = duel();
    let mut errors: Vec<(ObservedCard, SessionError)> = Vec::new();
    for seed in 0..3_u64 {
        play_as_policy(&ruleset, &decks, seed, PlayerId(0), &mut |local, steps| {
            let Some(last) = steps.last() else { return };
            let state = read_observed_step(last).expect("a step").state;
            for concealed in state.concealed_cards() {
                let document = write_observed_action(&ObservedAction::Declared {
                    player: PlayerId(0),
                    action: ActionId::parse("normal_summon").expect("an action id"),
                    arguments: vec![ObservedArgument::Card(concealed.card())],
                });
                let error = local.act(&document).expect_err("a Session Error");
                errors.push((concealed.card(), error));
            }
        });
    }
    let handles: std::collections::BTreeSet<ObservedCard> =
        errors.iter().map(|(card, _)| *card).collect();
    assert!(
        handles.len() >= 2,
        "two different Concealed Cards are named"
    );
    let fixed = SessionError {
        kind: SessionErrorKind::Rejected,
        path: None,
        message: "the transition rejected this Action".to_owned(),
    };
    for (card, error) in &errors {
        assert_eq!(error, &fixed, "naming {card:?}");
    }
}

#[test]
fn a_local_game_does_not_implement_debug() {
    // A derived `Debug` would print the GameState, the Seed and every seat's Observer; a `Display`
    // would be as free to print them.
    use std::fmt::{Debug, Display};
    use std::marker::PhantomData;
    trait NotImplemented {
        const IMPLEMENTED: bool = false;
    }
    impl<T> NotImplemented for T {}
    struct Probe<T>(PhantomData<T>);
    impl<T: Debug> Probe<T> {
        const IMPLEMENTED: bool = true;
    }
    struct DisplayProbe<T>(PhantomData<T>);
    impl<T: Display> DisplayProbe<T> {
        const IMPLEMENTED: bool = true;
    }
    const { assert!(!<Probe<LocalGame>>::IMPLEMENTED) };
    const { assert!(<Probe<String>>::IMPLEMENTED, "the probe sees a Debug type") };
    const { assert!(!<DisplayProbe<LocalGame>>::IMPLEMENTED) };
    const {
        assert!(
            <DisplayProbe<String>>::IMPLEMENTED,
            "the probe sees a Display type"
        )
    };
}

// ---- Guardrail #152 (ADR-0063): the play code builds no Session Error by itself.
//
// After creation a Session Error is built only by `PlayError::into_session_error`, from fixed
// texts. The check is against an honest mistake, formatting an engine value into a message, and
// not against code written to defeat it. It is an allowlist of the shape of the code, not a list of
// forbidden calls: `play.rs` cannot build a Session Error because it cannot name the type or the
// function that builds one, `mod.rs` holds nothing but the struct and one-line forwards to
// `play.rs`, and the only value a `PlayError::Wire` can hold is built by `read_client_action`.
// The checks are pure functions over the text of a file, so each rule has a fixture that must fail.

/// `source` without its comment lines. The files are read whole: there is no cut point.
fn without_comment_lines(source: &str) -> String {
    source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `text` without any whitespace.
fn compact(text: &str) -> String {
    text.split_whitespace().collect()
}

fn is_identifier_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// How often `code` holds `word` as a whole word (`into_session_error` is not `session_error`).
fn count_word(code: &str, word: &str) -> usize {
    code.match_indices(word)
        .filter(|(at, _)| {
            let before = code[..*at].chars().next_back();
            let after = code[at + word.len()..].chars().next();
            !before.is_some_and(is_identifier_char) && !after.is_some_and(is_identifier_char)
        })
        .count()
}

/// The text between the braces of `fn name`, if `code` defines it.
fn fn_body<'a>(code: &'a str, name: &str) -> Option<&'a str> {
    let start = code.find(&format!("fn {name}("))?;
    let open = start + code[start..].find('{')?;
    let mut depth = 0_usize;
    for (at, c) in code[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(&code[open + 1..open + at]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Whether `code` defines the function `name`.
fn defines_fn(code: &str, name: &str) -> bool {
    code.contains(&format!("fn {name}("))
}

/// The checks of `session/play.rs`: it never names `SessionError`, `into_session_error`, `Wire`,
/// an alias (`as`) or a `cfg`; the document of the client is read by one `read_client_action`.
fn play_violations(text: &str) -> Vec<String> {
    let code = without_comment_lines(text);
    let mut violations = Vec::new();
    for word in ["SessionError", "into_session_error", "Wire", "as", "cfg"] {
        if count_word(&code, word) != 0 {
            violations.push(format!("play.rs names `{word}`"));
        }
    }
    let site = "read_client_action(observed_action_json)?";
    if compact(&code).matches(&compact(site)).count() != 1 {
        violations.push(format!("play.rs has no single `{site}`"));
    }
    violations
}

/// The checks of `session/play_error.rs`: one `SessionError` literal, two `to_string()` (both of
/// the client's `WireError`), no `format!`, `write!`, `writeln!`, `format_args!` or `ToString`
/// (the ways to format a value into a message), and `ClientDocumentError` named three times: its
/// definition, the `Wire` variant and the one construction, inside `read_client_action`.
fn play_error_violations(text: &str) -> Vec<String> {
    let code = without_comment_lines(text);
    let mut violations = Vec::new();
    let literals = code
        .lines()
        .filter(|line| line.contains("SessionError {") && !line.contains("fn "))
        .count();
    if literals != 1 {
        violations.push(format!("{literals} SessionError literals"));
    }
    if code.matches("fn into_session_error").count() != 1 {
        violations.push("not one `into_session_error`".to_owned());
    }
    let to_strings: Vec<&str> = code
        .lines()
        .filter(|line| line.contains("to_string()"))
        .collect();
    if to_strings.len() != 2
        || to_strings.iter().any(|line| {
            !line.contains("error.0.to_string()") && !line.contains("error.0.path.to_string()")
        })
    {
        violations.push("a `to_string()` that is not of the `WireError`".to_owned());
    }
    for formatter in ["format!", "write!", "writeln!", "format_args!"] {
        if code.contains(formatter) {
            violations.push(format!("play_error.rs uses `{formatter}`"));
        }
    }
    if count_word(&code, "ToString") != 0 {
        violations.push("play_error.rs names `ToString`".to_owned());
    }
    if count_word(&code, "session_error") != 0 {
        violations.push("play_error.rs names `session_error`".to_owned());
    }
    violations.extend(client_document_violations(&[&code]));
    violations
}

/// A `ClientDocumentError` is named in the whole of `session/` (comments left out) only in its
/// definition, in the `Wire` variant, and once in `read_client_action`: no other code can put a
/// value into a `Wire`.
fn client_document_violations(codes: &[&str]) -> Vec<String> {
    let all = codes.join("\n");
    let mut violations = Vec::new();
    if count_word(&all, "ClientDocumentError") != 3 {
        violations.push("`ClientDocumentError` is not named exactly three times".to_owned());
    }
    if compact(&all).matches("structClientDocumentError(").count() != 1 {
        violations.push("`ClientDocumentError` has not one definition".to_owned());
    }
    if compact(&all).matches("Wire(ClientDocumentError)").count() != 1 {
        violations.push("`ClientDocumentError` is not the field of the `Wire` variant".to_owned());
    }
    match fn_body(&all, "read_client_action") {
        Some(body) if count_word(body, "ClientDocumentError") == 1 => {}
        _ => violations.push("`read_client_action` does not build it exactly once".to_owned()),
    }
    violations
}

/// The top-level items of `code`: each ends at a `;` or at the `}` that closes its braces (a `use`
/// with braces ends at its `;`). Whitespace of an item is normalised to single spaces.
fn items_of(code: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut depth = 0_usize;
    for c in code.chars() {
        current.push(c);
        match c {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 && !current.trim_start().starts_with("use ") {
                    items.push(std::mem::take(&mut current));
                }
            }
            ';' if depth == 0 => items.push(std::mem::take(&mut current)),
            _ => {}
        }
    }
    items.push(current);
    items
        .iter()
        .map(|item| item.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|item| !item.is_empty())
        .collect()
}

/// The method `method` forwards to, if it is
/// `pub fn name(..) .. { self.ident(args).map_err(PlayError::into_session_error) }`.
fn forward_target(method: &str) -> Option<String> {
    let open = method.find('{')?;
    let (signature, body) = method.split_at(open);
    let body = body.strip_prefix('{')?.trim_end().strip_suffix('}')?;
    let body = compact(body);
    let call = body
        .strip_prefix("self.")?
        .strip_suffix(".map_err(PlayError::into_session_error)")?;
    let (name, args) = call.split_once('(')?;
    let args = args.strip_suffix(')')?;
    let well_formed = signature.starts_with("pub fn ")
        && !name.is_empty()
        && name.chars().all(is_identifier_char)
        && args
            .chars()
            .all(|c| is_identifier_char(c) || c == ',' || c == '&');
    well_formed.then(|| name.to_owned())
}

/// The `mod` items of `mod.rs`, in any order, and nothing else of that kind.
const SESSION_MODS: [&str; 3] = ["creation", "play", "play_error"];

/// The `use` items of `mod.rs`, exactly.
const SESSION_USES: [&str; 5] = [
    "use tcg_engine::declarative::{DeclarativeRuleset, GameRecord, GameState, Observer};",
    "use tcg_engine::player::PlayerId;",
    "use tcg_engine::policy::UniformRandomPolicy;",
    "use tcg_wire::SessionError;",
    "use play_error::PlayError;",
];

/// The checks of `session/mod.rs`: exactly the `mod` and `use` items above (no `as`), the struct
/// with its derives, and one `impl LocalGame` of forwards, each to a method `play.rs` defines and
/// `creation.rs` does not; nothing else, no `cfg`.
fn mod_violations(text: &str, play: &str, creation: &str) -> Vec<String> {
    let code = without_comment_lines(text);
    let play = without_comment_lines(play);
    let creation = without_comment_lines(creation);
    let mut violations = Vec::new();
    if count_word(&code, "as") != 0 {
        violations.push("mod.rs names `as`".to_owned());
    }
    let (mut structs, mut impls) = (0, 0);
    let (mut mods, mut uses) = (Vec::new(), Vec::new());
    for item in items_of(&code) {
        let shown: String = item.chars().take(48).collect();
        if let Some(name) = item
            .strip_prefix("mod ")
            .and_then(|rest| rest.strip_suffix(';'))
        {
            mods.push(name.to_owned());
        } else if item.starts_with("use ") {
            uses.push(item);
        } else if item.starts_with("#[derive(Clone, PartialEq, Eq)] pub struct LocalGame {") {
            structs += 1;
            if item.contains("fn ") {
                violations.push("the struct of mod.rs holds a `fn`".to_owned());
            }
        } else if let Some(inner) = item
            .strip_prefix("impl LocalGame {")
            .and_then(|rest| rest.strip_suffix('}'))
        {
            impls += 1;
            let methods = items_of(inner);
            if methods.is_empty() {
                violations.push("the impl of mod.rs has no method".to_owned());
            }
            for method in methods {
                match forward_target(&method) {
                    Some(target) => {
                        if !defines_fn(&play, &target) || defines_fn(&creation, &target) {
                            violations.push(format!("`{target}` is not defined in play.rs alone"));
                        }
                    }
                    None => {
                        let method: String = method.chars().take(48).collect();
                        violations.push(format!("a method of mod.rs is not a forward: `{method}`"));
                    }
                }
            }
        } else {
            violations.push(format!("an item of mod.rs is not allowed: `{shown}`"));
        }
    }
    mods.sort();
    if mods != SESSION_MODS {
        violations.push(format!("the `mod` items of mod.rs are {mods:?}"));
    }
    uses.sort();
    let mut expected: Vec<String> = SESSION_USES.iter().map(|u| (*u).to_owned()).collect();
    expected.sort();
    if uses != expected {
        violations.push(format!("the `use` items of mod.rs are {uses:?}"));
    }
    if structs != 1 || impls != 1 {
        violations.push(format!("mod.rs has {structs} structs and {impls} impls"));
    }
    violations
}

const GOOD_MOD: &str = "
mod creation;
mod play;
mod play_error;

use tcg_engine::declarative::{DeclarativeRuleset, GameRecord, GameState, Observer};
use tcg_engine::player::PlayerId;
use tcg_engine::policy::UniformRandomPolicy;
use tcg_wire::SessionError;

use play_error::PlayError;

/// A Game.
#[derive(Clone, PartialEq, Eq)]
pub struct LocalGame {
    pending: Option<String>,
}

impl LocalGame {
    /// The next step.
    pub fn next_step(&mut self) -> Result<Option<String>, SessionError> {
        self.next_step_play().map_err(PlayError::into_session_error)
    }

    pub fn act(&mut self, observed_action_json: &str) -> Result<(), SessionError> {
        self.act_play(observed_action_json)
            .map_err(PlayError::into_session_error)
    }
}
";

const GOOD_PLAY: &str = "
use super::play_error::{read_client_action, PlayError};

impl LocalGame {
    pub(super) fn next_step_play(&mut self) -> Result<Option<String>, PlayError> {
        Ok(None)
    }

    pub(super) fn act_play(&mut self, observed_action_json: &str) -> Result<(), PlayError> {
        let observed = read_client_action(observed_action_json)?;
        Err(PlayError::Rejected)
    }
}
";

const GOOD_CREATION: &str = "
impl LocalGame {
    pub fn new() -> Result<LocalGame, SessionError> {
        Err(session_error(kind, path, message))
    }
}
";

const GOOD_PLAY_ERROR: &str = "
pub(super) enum PlayError {
    Wire(ClientDocumentError),
}
pub(super) struct ClientDocumentError(WireError);
pub(super) fn read_client_action(json: &str) -> Result<ObservedAction, PlayError> {
    read_observed_action(json).map_err(|error| PlayError::Wire(ClientDocumentError(error)))
}
impl PlayError {
    pub(super) fn into_session_error(self) -> SessionError {
        let message = error.0.to_string();
        let path = error.0.path.to_string();
        SessionError {
            kind,
            path,
            message,
        }
    }
}
#[cfg(test)]
mod tests {}
";

/// `GOOD_MOD` with `replacement` for its `next_step` forward.
fn mod_with_body(body: &str) -> String {
    GOOD_MOD.replace(
        "self.next_step_play().map_err(PlayError::into_session_error)",
        body,
    )
}

fn mod_problems(mod_text: &str) -> Vec<String> {
    mod_violations(mod_text, GOOD_PLAY, GOOD_CREATION)
}

// The fixtures of the check below (ADR-0065): each is a pure call of one of its functions on a
// literal text, never a file, and asserts the exact violations. The texts the check must accept
// come first, so that each failing fixture fails for its own reason.

/// The exact violations a fixture expects.
fn violations(expected: &[&str]) -> Vec<String> {
    expected.iter().map(|line| (*line).to_owned()).collect()
}

#[test]
fn the_good_texts_of_the_session_files_have_no_violation() {
    assert_eq!(mod_problems(GOOD_MOD), violations(&[]));
    assert_eq!(play_violations(GOOD_PLAY), violations(&[]));
    assert_eq!(play_error_violations(GOOD_PLAY_ERROR), violations(&[]));
    assert_eq!(
        client_document_violations(&[GOOD_PLAY_ERROR]),
        violations(&[])
    );
    // A comment is not code: a comment naming what the code may not name is free.
    let commented = format!("// SessionError, Wire, as, cfg, into_session_error\n{GOOD_PLAY}");
    assert_eq!(play_violations(&commented), violations(&[]));
}

#[test]
fn play_rs_that_names_a_session_error_or_its_builder_is_named() {
    // A literal `SessionError {` in `play.rs`.
    let literal = format!(
        "{GOOD_PLAY}\nfn f() -> SessionError {{ SessionError {{ kind, path, message }} }}\n"
    );
    assert_eq!(
        play_violations(&literal),
        violations(&["play.rs names `SessionError`"])
    );
    // The function that builds one, called without naming the type.
    let builder = GOOD_PLAY.replace(
        "Err(PlayError::Rejected)",
        "Err(PlayError::Rejected.into_session_error().message = String::new())",
    );
    assert_eq!(
        play_violations(&builder),
        violations(&["play.rs names `into_session_error`"])
    );
}

#[test]
fn play_rs_that_forges_a_wire_or_renames_play_error_is_named() {
    // A `Wire` forged in `play.rs`, with the old call: the `Wire` is named and the one
    // `read_client_action` site is gone.
    let forged = GOOD_PLAY.replace(
        "read_client_action(observed_action_json)?",
        "read_observed_action(observed_action_json).map_err(PlayError::Wire)?",
    );
    assert_eq!(
        play_violations(&forged),
        violations(&[
            "play.rs names `Wire`",
            "play.rs has no single `read_client_action(observed_action_json)?`"
        ])
    );
    // An alias of `PlayError`, which hides what a name stands for.
    let alias = GOOD_PLAY.replace(
        "use super::play_error::{read_client_action, PlayError};",
        "use super::play_error::{read_client_action, PlayError as P};",
    );
    assert_eq!(play_violations(&alias), violations(&["play.rs names `as`"]));
}

#[test]
fn play_rs_with_a_cfg_anywhere_is_named() {
    // The old cut point: a `#[cfg(test)]` before the code, and one after it.
    let early = format!("#[cfg(test)]\nmod tests {{}}\n{GOOD_PLAY}");
    assert_eq!(
        play_violations(&early),
        violations(&["play.rs names `cfg`"])
    );
    let late = format!("{GOOD_PLAY}\n#[cfg(test)]\nmod tests {{}}\n");
    assert_eq!(play_violations(&late), violations(&["play.rs names `cfg`"]));
}

#[test]
fn play_rs_without_exactly_one_read_client_action_site_is_named() {
    let site = "play.rs has no single `read_client_action(observed_action_json)?`";
    let none = GOOD_PLAY.replace("read_client_action(observed_action_json)?", "todo");
    assert_eq!(play_violations(&none), violations(&[site]));
    let two = format!(
        "{GOOD_PLAY}\nfn again() {{ let again = read_client_action(observed_action_json)?; }}\n"
    );
    assert_eq!(play_violations(&two), violations(&[site]));
}

#[test]
fn play_error_rs_with_a_second_session_error_literal_or_none_is_named() {
    let two = format!("{GOOD_PLAY_ERROR}\nlet extra = SessionError {{ kind, path, message }};\n");
    assert_eq!(
        play_error_violations(&two),
        violations(&["2 SessionError literals"])
    );
    let none = GOOD_PLAY_ERROR.replace("SessionError {", "Other {");
    assert_eq!(
        play_error_violations(&none),
        violations(&["0 SessionError literals"])
    );
    // A second builder, or none.
    let second = format!("{GOOD_PLAY_ERROR}\nfn into_session_error() {{}}\n");
    assert_eq!(
        play_error_violations(&second),
        violations(&["not one `into_session_error`"])
    );
}

#[test]
fn play_error_rs_that_formats_a_message_or_names_the_text_builder_is_named() {
    // A `to_string()` that is not of the client's `WireError`.
    let foreign = GOOD_PLAY_ERROR.replace(
        "let path = error.0.path.to_string();",
        "let path = state.to_string();",
    );
    assert_eq!(
        play_error_violations(&foreign),
        violations(&["a `to_string()` that is not of the `WireError`"])
    );
    // A third `to_string()`, even of the `WireError`.
    let third = format!("{GOOD_PLAY_ERROR}\nfn f() {{ let again = error.0.to_string(); }}\n");
    assert_eq!(
        play_error_violations(&third),
        violations(&["a `to_string()` that is not of the `WireError`"])
    );
    // `format!` builds a message from any value.
    let format = format!("{GOOD_PLAY_ERROR}\nfn f() {{ let m = format!(\"{{:?}}\", state); }}\n");
    assert_eq!(
        play_error_violations(&format),
        violations(&["play_error.rs uses `format!`"])
    );
    // `ToString::to_string(&x)` is no `to_string()` call.
    let path_call =
        format!("{GOOD_PLAY_ERROR}\nfn f() {{ let m = ToString::to_string(&state); }}\n");
    assert_eq!(
        play_error_violations(&path_call),
        violations(&["play_error.rs names `ToString`"])
    );
    // `session_error`, creation's builder that takes a message text.
    let creation_builder =
        format!("{GOOD_PLAY_ERROR}\nfn f() {{ session_error(kind, path, m); }}\n");
    assert_eq!(
        play_error_violations(&creation_builder),
        violations(&["play_error.rs names `session_error`"])
    );
}

#[test]
fn play_error_rs_that_writes_into_a_message_is_named() {
    // Found by the fixture check of guardrail #159 (ADR-0065): the check forbade `format!` and
    // `to_string()` but not the other macros that write a value into a message.
    for formatter in ["write!", "writeln!", "format_args!"] {
        let text =
            format!("{GOOD_PLAY_ERROR}\nfn f() {{ {formatter}(message, \"{{:?}}\", state); }}\n");
        assert_eq!(
            play_error_violations(&text),
            violations(&[&format!("play_error.rs uses `{formatter}`")]),
            "{formatter}"
        );
    }
    // The macros named in a comment are not code.
    let commented = format!("// write!, writeln!, format_args!, ToString\n{GOOD_PLAY_ERROR}");
    assert_eq!(play_error_violations(&commented), violations(&[]));
}

#[test]
fn a_client_document_error_built_or_named_outside_its_one_place_is_named() {
    let not_three = "`ClientDocumentError` is not named exactly three times";
    // A second construction of the `ClientDocumentError`, in `play_error.rs` or anywhere.
    let second = format!(
        "{GOOD_PLAY_ERROR}\nfn forge(e: WireError) -> ClientDocumentError {{ ClientDocumentError(e) }}\n"
    );
    assert_eq!(play_error_violations(&second), violations(&[not_three]));
    let elsewhere = format!("{GOOD_PLAY_ERROR}\nfn f() {{ let x = ClientDocumentError; }}\n");
    assert_eq!(play_error_violations(&elsewhere), violations(&[not_three]));
    let outside = [
        GOOD_PLAY_ERROR,
        "fn forge(e: WireError) { ClientDocumentError(e); }",
    ]
    .join("\n");
    assert_eq!(
        client_document_violations(&[&outside]),
        violations(&[not_three])
    );
    // The struct, the `Wire` field and the construction each must be where they are.
    let no_definition = GOOD_PLAY_ERROR.replace("struct ClientDocumentError(", "struct Other(");
    assert_eq!(
        client_document_violations(&[&no_definition]),
        violations(&[not_three, "`ClientDocumentError` has not one definition"])
    );
    let no_field = GOOD_PLAY_ERROR.replace("Wire(ClientDocumentError)", "Wire(WireError)");
    assert_eq!(
        client_document_violations(&[&no_field]),
        violations(&[
            not_three,
            "`ClientDocumentError` is not the field of the `Wire` variant"
        ])
    );
    // Built outside `read_client_action`, three names but not the right ones.
    let moved = GOOD_PLAY_ERROR.replace(
        "pub(super) fn read_client_action(json: &str) -> Result<ObservedAction, PlayError> {\n    read_observed_action(json).map_err(|error| PlayError::Wire(ClientDocumentError(error)))\n}",
        "pub(super) fn read_client_action(json: &str) -> Result<ObservedAction, PlayError> {\n    read_observed_action(json).map_err(PlayError::Wire)\n}\nfn forge(error: WireError) -> PlayError {\n    PlayError::Wire(ClientDocumentError(error))\n}",
    );
    assert_eq!(
        client_document_violations(&[&moved]),
        violations(&["`read_client_action` does not build it exactly once"])
    );
}

#[test]
fn mod_rs_with_a_forward_that_formats_a_message_is_named() {
    let not_a_forward =
        "a method of mod.rs is not a forward: `pub fn next_step(&mut self) -> Result<Option<Str`";
    // A message written with `write!`.
    let write = mod_with_body(
        "{ let mut e = self.next_step_play().map_err(PlayError::into_session_error).unwrap_err(); write!(e.message, \"{}\", 1); }",
    );
    assert_eq!(mod_problems(&write), violations(&[not_a_forward]));
    // `ToString::to_string` of an engine value.
    let to_string = mod_with_body("{ let m = ToString::to_string(&self.state); }");
    assert_eq!(mod_problems(&to_string), violations(&[not_a_forward]));
    // A field assignment on the public fields of `SessionError`.
    let field = mod_with_body(
        "let mut e = self.next_step_play().map_err(PlayError::into_session_error); e.message = String::new(); e",
    );
    assert_eq!(mod_problems(&field), violations(&[not_a_forward]));
}

#[test]
fn mod_rs_with_an_item_beyond_its_struct_and_forwards_is_named() {
    // An extra `fn` in `mod.rs`, at the top and in the impl.
    let top_fn = format!(
        "{GOOD_MOD}\nfn helper() -> SessionError {{ SessionError {{ kind, path, message }} }}\n"
    );
    assert_eq!(
        mod_problems(&top_fn),
        violations(&[
            "an item of mod.rs is not allowed: `fn helper() -> SessionError { SessionError { kin`"
        ])
    );
    let impl_fn = GOOD_MOD.replace(
        "    /// The next step.",
        "    fn helper(&self) -> u32 { 1 }\n    /// The next step.",
    );
    assert_eq!(
        mod_problems(&impl_fn),
        violations(&["a method of mod.rs is not a forward: `fn helper(&self) -> u32 { 1 }`"])
    );
    // Other items of `mod.rs`.
    for (item, shown) in [
        ("const X: u32 = 1;", "const X: u32 = 1;"),
        ("static Y: u32 = 1;", "static Y: u32 = 1;"),
        ("trait T {}", "trait T {}"),
        (
            "macro_rules! m { () => {}; }",
            "macro_rules! m { () => {}; }",
        ),
    ] {
        let other = format!("{GOOD_MOD}\n{item}\n");
        assert_eq!(
            mod_problems(&other),
            violations(&[&format!("an item of mod.rs is not allowed: `{shown}`")]),
            "{item}"
        );
    }
    // A `#[cfg(test)]` before the code (the old cut point).
    let cfg_mod = format!("#[cfg(test)]\nmod tests {{ fn f() {{}} }}\n{GOOD_MOD}");
    assert_eq!(
        mod_problems(&cfg_mod),
        violations(&["an item of mod.rs is not allowed: `#[cfg(test)] mod tests { fn f() {} }`"])
    );
}

#[test]
fn mod_rs_with_a_mod_or_use_item_beyond_its_pinned_lists_is_named() {
    let mods = |list: &str| format!("the `mod` items of mod.rs are {list}");
    // An extra `mod`, a missing `mod`.
    let extra_mod = GOOD_MOD.replace("mod play_error;", "mod play_error;\nmod helper;");
    assert_eq!(
        mod_problems(&extra_mod),
        violations(&[&mods(
            "[\"creation\", \"helper\", \"play\", \"play_error\"]"
        )])
    );
    let missing_mod = GOOD_MOD.replace("mod play;\n", "");
    assert_eq!(
        mod_problems(&missing_mod),
        violations(&[&mods("[\"creation\", \"play_error\"]")])
    );
    // The message of the `use` list: the pinned items with `changed` instead of one of them (or
    // with `extra` besides), sorted, as the check prints them.
    let uses = |replaced: Option<(&str, &str)>, extra: Option<&str>| {
        let mut items: Vec<String> = SESSION_USES
            .iter()
            .map(|item| match replaced {
                Some((from, to)) if *item == from => to.to_owned(),
                _ => (*item).to_owned(),
            })
            .chain(extra.map(str::to_owned))
            .collect();
        items.sort();
        format!("the `use` items of mod.rs are {items:?}")
    };
    // A changed `use`, and a `use` with `as`.
    let extra_use = GOOD_MOD.replace(
        "use tcg_wire::SessionError;",
        "use tcg_wire::{SessionError, WireError};",
    );
    assert_eq!(
        mod_problems(&extra_use),
        violations(&[&uses(
            Some((
                "use tcg_wire::SessionError;",
                "use tcg_wire::{SessionError, WireError};"
            )),
            None
        )])
    );
    let use_as = GOOD_MOD.replace(
        "use tcg_wire::SessionError;",
        "use tcg_wire::SessionError;\nuse std::string::ToString as T;",
    );
    assert_eq!(
        mod_problems(&use_as),
        violations(&[
            "mod.rs names `as`",
            &uses(None, Some("use std::string::ToString as T;"))
        ])
    );
    // `mod leak; use leak::Leak as PlayError;`: a module defining its own `PlayError`.
    let leak = format!("mod leak;\nuse leak::Leak as PlayError;\n{GOOD_MOD}");
    assert_eq!(
        mod_problems(&leak),
        violations(&[
            "mod.rs names `as`",
            &mods("[\"creation\", \"leak\", \"play\", \"play_error\"]"),
            &uses(None, Some("use leak::Leak as PlayError;"))
        ])
    );
}

#[test]
fn mod_rs_forwarding_to_a_method_of_another_file_is_named() {
    // A forward to a method that `creation.rs` defines, or that `play.rs` does not define.
    let not_in_play = "`next_step_play` is not defined in play.rs alone";
    let creation_with = format!("{GOOD_CREATION}\nfn next_step_play() {{}}\n");
    assert_eq!(
        mod_violations(GOOD_MOD, GOOD_PLAY, &creation_with),
        violations(&[not_in_play])
    );
    assert_eq!(
        mod_violations(GOOD_MOD, GOOD_CREATION, GOOD_CREATION),
        violations(&[not_in_play, "`act_play` is not defined in play.rs alone"])
    );
}

#[test]
fn the_play_code_builds_session_errors_only_through_play_error() {
    // The real files pass, read whole.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/session");
    let read = |name: &str| {
        std::fs::read_to_string(format!("{dir}/{name}"))
            .unwrap_or_else(|error| panic!("src/session/{name} is readable: {error}"))
    };
    let (mod_rs, play, play_error, creation) = (
        read("mod.rs"),
        read("play.rs"),
        read("play_error.rs"),
        read("creation.rs"),
    );
    let none = Vec::<String>::new();
    assert_eq!(mod_violations(&mod_rs, &play, &creation), none);
    assert_eq!(play_violations(&play), none);
    assert_eq!(play_error_violations(&play_error), none);
    // `ClientDocumentError` is named nowhere else in `session/`.
    for text in [&mod_rs, &play, &creation] {
        assert_eq!(
            count_word(&without_comment_lines(text), "ClientDocumentError"),
            0
        );
    }
    // `session_error(`, the builder that takes a message text, is creation's alone.
    assert_eq!(creation.matches("fn session_error(").count(), 1);
    for text in [&mod_rs, &play] {
        assert_eq!(count_word(&without_comment_lines(text), "session_error"), 0);
    }
}

#[test]
fn act_for_another_seat_is_other_seat() {
    let mut local = new_game(0, 0);
    decision_of(&mut local);
    let other = write_observed_action(&ObservedAction::Pass {
        player: PlayerId(1),
    });
    assert_act_fails_unchanged(&mut local, &other, SessionErrorKind::OtherSeat);
}

#[test]
fn act_the_transition_rejects_is_rejected() {
    let mut local = new_game(0, 0);
    decision_of(&mut local);
    assert_act_fails_unchanged(
        &mut local,
        &unknown_action(PlayerId(0)),
        SessionErrorKind::Rejected,
    );
}

#[test]
fn a_rejected_act_draws_nothing_from_the_policy() {
    // A rejected `act` before every real one leaves the Game, and so the Game Record and the
    // Observed Steps, exactly what they are without it.
    let (ruleset, decks) = duel();
    for seed in 0..3_u64 {
        let plain = play_as_policy(&ruleset, &decks, seed, PlayerId(0), &mut |_, _| {});
        let noisy = play_as_policy(&ruleset, &decks, seed, PlayerId(0), &mut |local, _| {
            assert_eq!(
                kind_of(local.act(&unknown_action(PlayerId(0)))),
                SessionErrorKind::Rejected
            );
        });
        assert_eq!(noisy.steps, plain.steps, "seed {seed}: the Observed Steps");
        assert!(noisy.local == plain.local, "seed {seed}: the sessions");
    }
}

#[test]
fn act_after_the_terminal_outcome_is_game_over() {
    let (ruleset, decks) = duel();
    let mut played = play_as_policy(&ruleset, &decks, 0, PlayerId(0), &mut |_, _| {});
    let pass = write_observed_action(&ObservedAction::Pass {
        player: PlayerId(0),
    });
    assert_act_fails_unchanged(&mut played.local, &pass, SessionErrorKind::GameOver);
    // A Game that is over has no further step, and still has its record.
    assert_eq!(played.local.next_step(), Ok(None));
    assert!(played.local.record().is_ok());
}

// ---- creation

fn creation_error(
    ruleset: &str,
    catalog: &str,
    decks: &[&str],
    seed: &str,
    human: u32,
) -> SessionError {
    creation_error_for_seat_text(ruleset, catalog, decks, seed, &human.to_string())
}

fn creation_error_for_seat_text(
    ruleset: &str,
    catalog: &str,
    decks: &[&str],
    seed: &str,
    human_seat: &str,
) -> SessionError {
    LocalGame::new(ruleset, catalog, decks, seed, human_seat)
        .err()
        .expect("a Session Error")
}

#[test]
fn a_bad_seed_is_wire() {
    for seed in [
        "",
        "01",
        "-1",
        "+1",
        "1e3",
        "0x10",
        "abc",
        "18446744073709551616",
    ] {
        let error = creation_error(RULESET, CATALOG, &[DECK_A, DECK_B], seed, 0);
        assert_eq!(error.kind, SessionErrorKind::Wire, "seed {seed:?}");
        assert_eq!(error.path.as_deref(), Some("seed"), "seed {seed:?}");
    }
    // The greatest Seed and the least are Seeds.
    for seed in ["0", "18446744073709551615"] {
        assert!(LocalGame::new(RULESET, CATALOG, &[DECK_A, DECK_B], seed, "0").is_ok());
    }
}

#[test]
fn a_bad_ruleset_or_catalog_is_load() {
    // A text that is not YAML of the format: the path is the document alone.
    let error = creation_error("not: [valid", CATALOG, &[DECK_A, DECK_B], "0", 0);
    assert_eq!(error.kind, SessionErrorKind::Load);
    assert_eq!(error.path.as_deref(), Some("ruleset"));

    // A definition the engine rejects: the path continues with the definition's.
    let bad_ruleset = RULESET.replacen("id: duel,", "id: Duel,", 1);
    assert_ne!(bad_ruleset, RULESET);
    let error = creation_error(&bad_ruleset, CATALOG, &[DECK_A, DECK_B], "0", 0);
    assert_eq!(error.kind, SessionErrorKind::Load);
    assert_eq!(error.path.as_deref(), Some("ruleset.meta.id"));

    let error = creation_error(RULESET, "not: [valid", &[DECK_A, DECK_B], "0", 0);
    assert_eq!(error.kind, SessionErrorKind::Load);
    assert_eq!(error.path.as_deref(), Some("catalog"));

    let bad_catalog = CATALOG.replacen("id: lantern_moth,", "id: Lantern Moth,", 1);
    assert_ne!(bad_catalog, CATALOG);
    let error = creation_error(RULESET, &bad_catalog, &[DECK_A, DECK_B], "0", 0);
    assert_eq!(error.kind, SessionErrorKind::Load);
    assert_eq!(error.path.as_deref(), Some("catalog.cards[0].id"));
}

#[test]
fn a_bad_deck_is_deck() {
    let error = creation_error(RULESET, CATALOG, &[DECK_A, "not: [valid"], "0", 0);
    assert_eq!(error.kind, SessionErrorKind::Deck);
    assert_eq!(error.path.as_deref(), Some("decks[1]"));

    let bad_deck = DECK_A.replacen("card: ambush_snare,", "card: no_such_card,", 1);
    assert_ne!(bad_deck, DECK_A);
    let error = creation_error(RULESET, CATALOG, &[&bad_deck, DECK_B], "0", 0);
    assert_eq!(error.kind, SessionErrorKind::Deck);
    assert!(
        error
            .path
            .as_deref()
            .is_some_and(|path| path.starts_with("decks[0].")),
        "{:?}",
        error.path
    );
}

#[test]
fn a_wrong_number_of_decks_is_creation() {
    let error = creation_error(RULESET, CATALOG, &[DECK_A], "0", 0);
    assert_eq!(error.kind, SessionErrorKind::Creation);
    assert_eq!(error.path, None);
}

#[test]
fn a_malformed_human_seat_is_a_wire_error_at_human_seat() {
    for seat in [
        "",
        "01",
        "-1",
        "+1",
        "1e3",
        "0x1",
        "abc",
        " 1",
        "4294967296",
    ] {
        let error = creation_error_for_seat_text(RULESET, CATALOG, &[DECK_A, DECK_B], "0", seat);
        assert_eq!(error.kind, SessionErrorKind::Wire, "seat {seat:?}");
        assert_eq!(error.path.as_deref(), Some("human_seat"), "seat {seat:?}");
    }
    // A seat that reads but is no seat of the Game is `unknown_seat`, not `wire`: the greatest
    // `u32` reads.
    let error =
        creation_error_for_seat_text(RULESET, CATALOG, &[DECK_A, DECK_B], "0", "4294967295");
    assert_eq!(error.kind, SessionErrorKind::UnknownSeat);
    // The Seed is checked before the Human Seat text.
    let error = creation_error_for_seat_text(RULESET, CATALOG, &[DECK_A, DECK_B], "01", "01");
    assert_eq!(error.kind, SessionErrorKind::Wire);
    assert_eq!(error.path.as_deref(), Some("seed"));
    // The Human Seat text is checked before the ruleset: a broken ruleset with a bad seat is `wire`.
    let error = creation_error_for_seat_text("not: [valid", CATALOG, &[DECK_A, DECK_B], "0", "01");
    assert_eq!(error.kind, SessionErrorKind::Wire);
    assert_eq!(error.path.as_deref(), Some("human_seat"));
}

#[test]
fn a_seat_outside_the_player_order_is_unknown_seat() {
    let error = creation_error(RULESET, CATALOG, &[DECK_A, DECK_B], "0", 2);
    assert_eq!(error.kind, SessionErrorKind::UnknownSeat);
    assert_eq!(error.path.as_deref(), Some("human_seat"));
}

#[test]
fn creation_checks_the_seed_then_the_ruleset_then_the_catalog_then_the_decks_then_the_game_then_the_seat(
) {
    let broken = "not: [valid";
    let kind = |ruleset: &str, catalog: &str, decks: &[&str], seed: &str, human: u32| {
        creation_error(ruleset, catalog, decks, seed, human).kind
    };
    assert_eq!(
        kind(broken, broken, &[broken, broken], "01", 9),
        SessionErrorKind::Wire
    );
    assert_eq!(
        kind(broken, broken, &[broken, broken], "0", 9),
        SessionErrorKind::Load
    );
    // The catalog is loaded against a ruleset that is valid: a ruleset error comes first.
    assert_eq!(
        kind(broken, CATALOG, &[broken], "0", 9),
        SessionErrorKind::Load
    );
    assert_eq!(
        kind(RULESET, broken, &[broken, broken], "0", 9),
        SessionErrorKind::Load
    );
    assert_eq!(
        kind(RULESET, CATALOG, &[broken, broken], "0", 9),
        SessionErrorKind::Deck
    );
    assert_eq!(
        kind(RULESET, CATALOG, &[DECK_A], "0", 9),
        SessionErrorKind::Creation
    );
    assert_eq!(
        kind(RULESET, CATALOG, &[DECK_A, DECK_B], "0", 9),
        SessionErrorKind::UnknownSeat
    );
}

// ---- determinism

#[test]
fn two_local_games_from_the_same_inputs_give_the_same_steps() {
    for seed in 0..5_u64 {
        let mut first = new_game(seed, 0);
        let mut acts = Vec::new();
        let mut first_steps = drain(&mut first);
        loop {
            let legal = legal_actions_of(&first_steps);
            // A varied but fixed rule: not always the first Observed Legal Action.
            let Some(action) = legal.get(acts.len() % legal.len().max(1)) else {
                break;
            };
            let document = write_observed_action(action);
            first.act(&document).expect("act");
            acts.push(document);
            first_steps.extend(drain(&mut first));
            if acts.len() > MAX_STEPS {
                panic!("seed {seed}: the Game does not end");
            }
        }
        let mut second = new_game(seed, 0);
        let mut second_steps = drain(&mut second);
        for document in &acts {
            second.act(document).expect("the same act is accepted");
            second_steps.extend(drain(&mut second));
        }
        assert_eq!(first_steps, second_steps, "seed {seed}: the Observed Steps");
        assert_eq!(first.record(), second.record(), "seed {seed}: the record");
        assert!(first == second, "seed {seed}: the sessions");
    }
}
