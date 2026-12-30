//! The machinery the Golden Game tests share on top of `played.rs` (a Golden Game before and after
//! it is played, and the text of its Event Trace snapshot, ADR-0017): the snapshot as each Player
//! observed it (ADR-0031), the byte-for-byte comparison with the committed file, and the replay of
//! its record (ADR-0019). `effects_ruleset.rs` (the Small and Effects Golden Games), `response_ruleset.rs`
//! (the Response Golden Game) and `duel_golden_game.rs` (the Duel Golden Game) use it.

use super::played::{former_loss, play_game, GoldenGame};
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{DeclarativeRuleset, Event, GameRecord, TakenAction, Viewer};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Observations, Ruleset};

/// Compares a Golden Game's text with its committed snapshot byte for byte and reports the first
/// differing line, with the command that rewrites the snapshot. A snapshot ends with exactly one
/// newline.
pub fn assert_matches_snapshot(what: &str, snapshot: &str, actual: &str, regenerate: &str) {
    if actual != snapshot {
        let mut expected_lines = snapshot.lines();
        let mut actual_lines = actual.lines();
        for line_number in 1.. {
            let (expected, found) = (expected_lines.next(), actual_lines.next());
            assert!(
                expected == found,
                "the Golden Game {what} differs from its snapshot at line {line_number}\n  \
                 expected: {}\n  actual:   {}\nIf the change is deliberate, rewrite the \
                 snapshot with:\n  {regenerate}",
                expected.unwrap_or("<end of the snapshot>"),
                found.unwrap_or("<end of the trace>"),
            );
            if expected.is_none() {
                break;
            }
        }
        panic!(
            "the snapshot of the Golden Game {what} differs in its line endings; rewrite it with:\n  {regenerate}"
        );
    }
    assert!(snapshot.ends_with('\n') && !snapshot.ends_with("\n\n"));
}

/// The line of a Taken Action in the observed snapshots (ADR-0033). A Taken Declared Action keeps the
/// `Debug` line of the struct it was before `TakenAction` became an enum, `TakenAction { player: ..,
/// action: .., arguments: [..] }`, so the committed snapshots stay byte for byte what they were; an
/// Answer, a Pass and an Activate are their own `Debug`.
fn taken_line(taken: &TakenAction) -> String {
    match taken {
        TakenAction::Declared {
            player,
            action,
            arguments,
        } => format!(
            "TakenAction {{ player: {player:?}, action: {action:?}, arguments: {arguments:?} }}"
        ),
        TakenAction::Answer { .. }
        | TakenAction::Pass { .. }
        | TakenAction::Activate { .. }
        | TakenAction::Concede { .. } => format!("{taken:?}"),
    }
}

/// The text of the snapshot of the Golden Game `game`, played with `decks` under `ruleset`, as seat
/// `seat` observed it: the Observer follows the creation trace and then each accepted Action of
/// the script. Each snapshot is in the format of ADR-0017 with Observed Events in place of Events:
/// a header, then `== creation` and one `Debug` line per Observed Event of the creation trace,
/// then for each accepted Action `== action N`, the `Debug` line of its Taken Action and one
/// `Debug` line per Observed Event of its transition, then `== outcome` and the Terminal Outcome
/// as the Viewer sees it.
pub fn render_observed(
    ruleset: &DeclarativeRuleset,
    decks: &[DeckList],
    game: &GoldenGame,
    seat: u32,
) -> String {
    let created = ruleset
        .create_game(decks, Seed(game.seed))
        .expect("the sample decks create a game");
    let mut observer = ruleset
        .observer(Viewer::Player(PlayerId(seat)), &created.empty, &[])
        .expect("the Observer is built");
    let creation = ruleset
        .follow_events(
            &mut observer,
            &created.empty,
            created.opening.trace.events(),
        )
        .expect("the creation trace is followed");
    let mut text = format!(
        "# {} observed by player {seat} | seed {} | seat 0 deck-a, seat 1 deck-b\n== creation\n",
        game.name, game.seed
    );
    for event in &creation {
        text.push_str(&former_loss(format!("{event:?}\n")));
    }
    let mut state = created.opening.state;
    let mut last = ruleset
        .observe(&observer, &state)
        .expect("the Opening Position is observed");
    for (index, action) in game.script.iter().enumerate() {
        let transition = ruleset
            .transition(&state, action)
            .expect("the script's Action is accepted");
        let observed = ruleset
            .follow_transition(&mut observer, &state, action, &transition)
            .expect("the transition is followed");
        text.push_str(&format!(
            "== action {}\n{}\n",
            index + 1,
            taken_line(&observed.action)
        ));
        for event in &observed.events {
            text.push_str(&former_loss(format!("{event:?}\n")));
        }
        state = transition.state;
        last = observed.state;
    }
    let outcome = last
        .outcome()
        .expect("a Golden Game ends the Game for every Viewer");
    text.push_str(&former_loss(format!("== outcome\n{outcome:?}\n")));
    text
}

/// The Game Record of a Golden Game, built from its script, replays to the Event Traces and the
/// final GameState of the Game as it was played (ADR-0019).
pub fn assert_replaying_the_record_reproduces(
    ruleset: &DeclarativeRuleset,
    decks: &[DeckList],
    game: &GoldenGame,
) {
    let played = play_game(ruleset, decks, game);
    let mut record = GameRecord::new(ruleset, decks, Seed(game.seed));
    for action in &game.script {
        record.push_accepted(action.clone());
    }
    let replay = ruleset.replay(&record).expect("the record replays");
    assert_eq!(replay.creation.opening.trace.events(), played.creation);
    let replayed: Vec<Vec<Event>> = replay
        .traces
        .iter()
        .map(|trace| trace.events().to_vec())
        .collect();
    let original: Vec<Vec<Event>> = played
        .steps
        .iter()
        .map(|(_, events)| events.clone())
        .collect();
    assert_eq!(replayed, original, "Event Traces of {}", game.name);
    assert_eq!(
        replay.state, played.final_state,
        "final GameState of {}",
        game.name
    );
}
