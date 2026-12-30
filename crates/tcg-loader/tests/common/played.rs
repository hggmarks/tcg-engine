//! A Golden Game before and after it is played, and the text of its Event Trace snapshot
//! (ADR-0017). `golden.rs` (the Small, Effects, Response and Duel Golden Games) builds on it, and
//! `golden_records.rs` (the Golden Records, ADR-0055) includes it alone, so it compiles only what
//! it uses.

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{Action, Answer, Argument, DeclarativeRuleset, Event, GameState};
use tcg_engine::random::Seed;
use tcg_engine::ruleset::Ruleset;
use tcg_loader::load_deck_list;

/// The two sample decks, loaded under `ruleset`: deck A for seat 0, deck B for seat 1.
pub fn decks(ruleset: &DeclarativeRuleset, yamls: [&str; 2]) -> Vec<DeckList> {
    yamls
        .iter()
        .map(|yaml| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                .expect("the sample deck is legal")
        })
        .collect()
}

/// A Golden Game before it is played: its name (the stem of its snapshots), its Seed and its literal
/// script. The decks it is played with are the caller's.
pub struct GoldenGame {
    pub name: &'static str,
    pub seed: u64,
    pub script: Vec<Action>,
}

/// A Golden Game as it was played: the Event Trace of Game creation, each accepted Action with its
/// Event Trace, and the final GameState.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Played {
    pub name: &'static str,
    pub seed: u64,
    pub creation: Vec<Event>,
    pub steps: Vec<(Action, Vec<Event>)>,
    pub final_state: GameState,
}

/// Plays the literal script. Every Action must be accepted.
pub fn play_game(ruleset: &DeclarativeRuleset, decks: &[DeckList], game: &GoldenGame) -> Played {
    let name = game.name;
    let created = ruleset
        .create_game(decks, Seed(game.seed))
        .expect("the sample decks create a game");
    let creation = created.opening.trace.events().to_vec();
    let mut state = created.opening.state;
    let mut steps = Vec::new();
    for (index, action) in game.script.iter().enumerate() {
        let transition = ruleset
            .transition(&state, action)
            .unwrap_or_else(|rejection| {
                panic!(
                    "action {} of {name} ({action:?}) is rejected: {rejection:?}",
                    index + 1
                )
            });
        steps.push((action.clone(), transition.trace.events().to_vec()));
        state = transition.state;
    }
    Played {
        name,
        seed: game.seed,
        creation,
        steps,
        final_state: state,
    }
}

/// The text of a Golden Snapshot (ADR-0017), in the format of the Small Ruleset's snapshots.
pub fn render(played: &Played) -> String {
    let header = format!(
        "# {} | seed {} | seat 0 deck-a, seat 1 deck-b\n== creation\n",
        played.name, played.seed
    );
    render_with_header(played, &header)
}

/// The same text with another first part: `header` is everything before the creation trace, its
/// `== creation` line included.
pub fn render_with_header(played: &Played, header: &str) -> String {
    let mut text = header.to_string();
    for event in &played.creation {
        text.push_str(&former_loss(former_pause(format!("{event:?}\n"))));
    }
    for (index, (action, events)) in played.steps.iter().enumerate() {
        match action {
            Action::Declared {
                player,
                action: id,
                arguments,
            } => {
                let cards: Vec<String> = arguments
                    .iter()
                    .map(|argument| match argument {
                        Argument::Card(card) => card.0.to_string(),
                    })
                    .collect();
                text.push_str(&format!(
                    "== action {}: player {} {} [{}]\n",
                    index + 1,
                    player.0,
                    id.as_str(),
                    cards.join(", ")
                ));
            }
            // An Answer is written `answer option <index>` or `answer card <id>`: a Golden Game
            // that pauses holds them (ADR-0035).
            Action::Answer { player, answer } => {
                let answer = match answer {
                    Answer::Option(option) => format!("option {option}"),
                    Answer::Card(card) => format!("card {}", card.0),
                    Answer::Redraw(redraw) => format!("redraw {redraw}"),
                };
                text.push_str(&format!(
                    "== action {}: player {} answer {answer}\n",
                    index + 1,
                    player.0
                ));
            }
            // A Pass and an Activate: the Golden Game of the Response Ruleset holds them
            // (ADR-0039); no Small or Effects one does, those rulesets having no Response Window.
            Action::Pass { player } => {
                text.push_str(&format!(
                    "== action {}: player {} pass\n",
                    index + 1,
                    player.0
                ));
            }
            Action::Concede { player } => {
                text.push_str(&format!(
                    "== action {}: player {} concede\n",
                    index + 1,
                    player.0
                ));
            }
            Action::Activate {
                player,
                card,
                ability,
            } => {
                text.push_str(&format!(
                    "== action {}: player {} activate card {} ability {ability}\n",
                    index + 1,
                    player.0,
                    card.0
                ));
            }
        }
        for event in events {
            text.push_str(&former_loss(former_pause(format!("{event:?}\n"))));
        }
    }
    let outcome = played
        .final_state
        .outcome()
        .expect("a Golden Game ends the Game");
    text.push_str(&former_loss(format!("== outcome\n{outcome:?}\n")));
    text
}

/// `line`, a `Debug` line, with a pause of a Triggered Card Effect written as the struct it was
/// before ADR-0090, `trigger: QueuedTrigger { .. }` and no `outer`, so that the Golden Snapshots,
/// pins and digests of the frozen rulesets stay byte for byte (the `Debug`-line convention of
/// ADR-0017 and ADR-0033). A pause of an action or of a Named Card Effect keeps its source. A pause
/// that nothing waits behind is written without `then`, as it was before ADR-0096.
pub fn former_pause(line: String) -> String {
    const NOW: &str = "source: Trigger(QueuedTrigger {";
    let line = line.replace(", then: [] }", " }");
    let Some((before, from)) = line.split_once(NOW) else {
        return line;
    };
    let (trigger, after) = from.split_once("})").expect("the trigger closes");
    // A state holds one Pending Decision, and no pause is carried inside another.
    let after = after.replacen(", outer: [] }", " }", 1);
    format!("{before}trigger: QueuedTrigger {{{trigger}}}{after}")
}

include!("former_loss.rs");
