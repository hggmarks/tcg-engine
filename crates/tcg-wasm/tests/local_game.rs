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

/// `source` up to its `#[cfg(test)]` module, without comment lines: the code that ships.
fn shipped_code(source: &str) -> String {
    let before_tests = source.split("#[cfg(test)]").next().unwrap_or(source);
    before_tests
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// How often `code` names the function `name` (a word of its own: `into_session_error(` is not
/// `session_error(`).
fn names_function(code: &str, name: &str) -> usize {
    code.match_indices(name)
        .filter(|(at, _)| {
            !code[..*at]
                .chars()
                .next_back()
                .is_some_and(|before| before.is_alphanumeric() || before == '_')
        })
        .count()
}

#[test]
fn the_play_code_builds_session_errors_only_through_play_error() {
    // Guardrail #152 (ADR-0063): after creation a Session Error is built only by
    // `PlayError::into_session_error`, from fixed texts, so no engine value can reach a message.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/session");
    let read = |name: &str| {
        let source = std::fs::read_to_string(format!("{dir}/{name}"))
            .unwrap_or_else(|error| panic!("src/session/{name} is readable: {error}"));
        shipped_code(&source)
    };
    let play = read("mod.rs");
    for forbidden in ["SessionError {", "format!", "to_string()", "{:?}"] {
        assert!(
            !play.contains(forbidden),
            "src/session/mod.rs builds a message with `{forbidden}`"
        );
    }

    assert_eq!(
        names_function(&play, "session_error("),
        0,
        "src/session/mod.rs calls the builder that takes a message text"
    );

    let errors = read("play_error.rs");
    assert_eq!(
        errors
            .lines()
            .filter(|line| line.contains("SessionError {") && !line.contains("fn "))
            .count(),
        1,
        "play_error.rs builds a Session Error once, in `into_session_error`"
    );
    assert_eq!(errors.matches("fn into_session_error").count(), 1);
    // Every `to_string()` of the file is of the client's own `WireError`, in the `Wire` arm.
    assert_eq!(errors.matches("to_string()").count(), 2);
    for line in errors.lines().filter(|line| line.contains("to_string()")) {
        assert!(
            line.contains("error.to_string()") || line.contains("error.path.to_string()"),
            "a `to_string()` that is not of the `WireError`: {line}"
        );
    }
    for forbidden in ["format!", "{:?}"] {
        assert!(
            !errors.contains(forbidden),
            "play_error.rs uses `{forbidden}`"
        );
    }
    assert_eq!(names_function(&errors, "session_error("), 0);

    // `session_error(`, the builder that takes a message text, is creation's alone.
    let creation = read("creation.rs");
    assert_eq!(names_function(&creation, "fn session_error("), 1);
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
