//! Acceptance tests for ticket #126 (ADR-0056): a committed Observed Step of the `duel-flip-ambush`
//! Golden Game for each Player and each step, `tests/golden/duel-flip-ambush.observed-steps/
//! player-<p>/<nn>.json`: `00` is the Opening Position and `01` to `25` the transition of each
//! Action of the script, 26 per Player. Reading one gives the Observed Step the engine builds now
//! (`DeclarativeRuleset::observed_step`, over an Observer that followed the Game), and writing it
//! back gives the same bytes. The files change only by the ignored test
//! `regenerate_golden_observed_steps`, never by a normal run.
//!
//! The Game shows what an Observed Step is for: seat 0 sets a monster face-down (a Concealed Card to
//! seat 1), seat 1's attack on it is answered by the trap `ambush_snare` (an ability on the Stack)
//! and seat 0's Gale Hawk flips seat 1's Lantern Seer.
//!
//! The same file holds the other criteria that need a real Observer: a read Observed Action
//! translates to the same engine Action as the original, and no Card Instance Id appears in the
//! JSON of an Observed Step.
//!
//! Ticket [63] (ADR-0069) adds the Observed Steps of the Leader Golden Game `leader-life-out`, one
//! per Player and step as well (`tests/golden/leader-life-out.observed-steps/player-<p>/<nn>.json`,
//! the Opening Position then each Action of its script), with their own read and write test,
//! key-Event test and ignored regenerator, `regenerate_leader_golden_observed_steps`.

#[path = "common/scripts/duel.rs"]
mod duel_script;
#[path = "common/scripts/leader.rs"]
mod leader_script;
#[path = "../../tcg-wire/tests/common/observed_vocabulary.rs"]
mod vocabulary;

use std::collections::BTreeSet;

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Answer, CardInstanceId, DeclarativeRuleset, GameState, ObservationError,
    ObservedAction, ObservedAnswer, ObservedArgument, ObservedCard, ObservedEvent,
    ObservedStackSource, ObservedStep, Observer, TakenArgument, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Observations, Ruleset};
use tcg_engine::ruleset_definition::ZoneId;
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};
use tcg_wire::{
    read_observed_action, read_observed_step, write_observed_action, write_observed_step,
};

const DUEL_RULESET: &str = include_str!("../../../rulesets/duel-ruleset/duel-ruleset.yaml");
const DUEL_CATALOG: &str = include_str!("../../../rulesets/duel-ruleset/duel-catalog.yaml");
const DUEL_DECK_A: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-a.yaml");
const DUEL_DECK_B: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-b.yaml");

const LEADER_RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const LEADER_CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const LEADER_DECK_A: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-a.yaml");
const LEADER_DECK_B: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-b.yaml");

const GOLDEN_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");
const REGENERATE_COMMAND: &str =
    "cargo test -p tcg-loader --test golden_observed_steps -- --ignored regenerate_golden_observed_steps";

/// The Opening Position and one step per Action of the script.
const STEPS_PER_PLAYER: usize = 26;

// ---- the Game, observed

/// What one Viewer holds after one step of the Game: its Observer, which has followed the Game up
/// to there, and the Observed Step the engine builds.
struct Followed {
    observer: Observer,
    step: ObservedStep,
}

/// A Golden Game played and observed by both Players, step by step.
struct ObservedGame {
    ruleset: DeclarativeRuleset,
    /// By seat, then by step: the Opening Position first, then the state after each Action.
    viewers: Vec<Vec<Followed>>,
}

fn duel_ruleset() -> DeclarativeRuleset {
    let definition = load_ruleset_definition(DUEL_RULESET).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, DUEL_CATALOG).expect("the catalog loads");
    DeclarativeRuleset::new(definition, catalog)
}

fn duel_decks(ruleset: &DeclarativeRuleset) -> Vec<DeckList> {
    [DUEL_DECK_A, DUEL_DECK_B]
        .iter()
        .map(|yaml| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                .expect("the sample deck is legal")
        })
        .collect()
}

/// Plays `script` from `seed` with the Duel sample decks, every Action accepted, and observes it
/// for both Players: an Observer from the Empty GameState, the creation trace followed for the
/// Opening Position, then each transition followed.
fn observe_game(seed: u64, script: &[Action]) -> ObservedGame {
    let ruleset = duel_ruleset();
    let decks = duel_decks(&ruleset);
    observe_game_with(ruleset, &decks, seed, script)
}

/// The same for any ruleset and its decks.
fn observe_game_with(
    ruleset: DeclarativeRuleset,
    decks: &[DeckList],
    seed: u64,
    script: &[Action],
) -> ObservedGame {
    let created = ruleset
        .create_game(decks, Seed(seed))
        .expect("the sample decks create a game");
    let mut state: GameState = created.opening.state.clone();
    let mut viewers: Vec<Vec<Followed>> = Vec::new();
    for seat in 0..2 {
        let viewer = Viewer::Player(PlayerId(seat));
        let mut observer = ruleset
            .observer(viewer, &created.empty, &[])
            .expect("the Observer");
        let events = ruleset
            .follow_events(
                &mut observer,
                &created.empty,
                created.opening.trace.events(),
            )
            .expect("the creation trace is followed");
        let observed = ruleset
            .observe(&observer, &state)
            .expect("the Opening Position is observed");
        let step = ruleset
            .observed_step(&observer, &state, events, None, observed)
            .expect("the Opening Position's Observed Step");
        viewers.push(vec![Followed { observer, step }]);
    }
    for (index, action) in script.iter().enumerate() {
        let transition = ruleset
            .transition(&state, action)
            .unwrap_or_else(|rejection| panic!("action {index} is rejected: {rejection:?}"));
        for held in &mut viewers {
            let mut observer = held.last().expect("the Opening Position").observer.clone();
            let followed = ruleset
                .follow_transition(&mut observer, &state, action, &transition)
                .expect("the transition is followed");
            let step = ruleset
                .observed_step(
                    &observer,
                    &transition.state,
                    followed.events,
                    Some(followed.action),
                    followed.state,
                )
                .expect("the transition's Observed Step");
            held.push(Followed { observer, step });
        }
        state = transition.state;
    }
    ObservedGame { ruleset, viewers }
}

fn flip_ambush() -> ObservedGame {
    observe_game(
        duel_script::FLIP_AMBUSH_SEED,
        &duel_script::flip_ambush_script(),
    )
}

// ---- the files

fn directory_of(seat: usize) -> String {
    format!(
        "{GOLDEN_DIR}/{}.observed-steps/player-{seat}",
        duel_script::FLIP_AMBUSH_NAME
    )
}

fn file_name(step: usize) -> String {
    format!("{step:02}.json")
}

// ---- the golden Observed Steps

#[test]
fn the_golden_observed_steps_of_duel_flip_ambush_read_and_write_back_byte_identical() {
    let game = flip_ambush();
    assert_eq!(
        duel_script::flip_ambush_script().len() + 1,
        STEPS_PER_PLAYER
    );
    assert_eq!(game.viewers.len(), 2);

    for (seat, held) in game.viewers.iter().enumerate() {
        let directory = directory_of(seat);
        // The directory holds exactly the files 00 to 25.
        let mut names: Vec<String> = std::fs::read_dir(&directory)
            .unwrap_or_else(|error| {
                panic!(
                    "{directory} cannot be read ({error}); write it with:\n  {REGENERATE_COMMAND}"
                )
            })
            .map(|entry| {
                entry
                    .expect("an entry of the directory")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        let expected: Vec<String> = (0..STEPS_PER_PLAYER).map(file_name).collect();
        assert_eq!(names, expected, "player {seat}: the files of the directory");
        assert_eq!(held.len(), STEPS_PER_PLAYER);

        for (step, followed) in held.iter().enumerate() {
            let path = format!("{directory}/{}", file_name(step));
            let text = std::fs::read_to_string(&path).expect("the Golden Observed Step is read");
            let read = read_observed_step(&text)
                .unwrap_or_else(|error| panic!("{path} does not read: {error}"));
            // What is read equals what the engine builds now.
            assert_eq!(read, followed.step, "{path}: the engine's Observed Step");
            // Reading and writing is the identity on the bytes.
            assert_eq!(write_observed_step(&read), text, "{path}: written back");
            // The engine's own step writes the same text.
            assert_eq!(write_observed_step(&followed.step), text, "{path}: written");
        }
    }
}

#[test]
fn the_golden_observed_steps_show_a_concealed_card_a_flip_and_a_trap() {
    let game = flip_ambush();
    let steps = |seat: usize| game.viewers[seat].iter().map(|followed| &followed.step);

    // Seat 1 sees seat 0's face-down Burrow Mole as a Concealed Card, and seat 0 sees seat 1's
    // Lantern Seer as one once it is set.
    assert!(steps(1).any(|step| !step.state.concealed_cards().is_empty()));
    assert!(steps(0).any(|step| step
        .state
        .concealed_cards()
        .iter()
        .any(|card| card.owner() == PlayerId(1))));
    // A flip: seat 0 sees the Seer, a Concealed Card, turned face-up.
    let events = |seat: usize| -> Vec<&ObservedEvent> {
        steps(seat).flat_map(|step| step.events.iter()).collect()
    };
    assert!(events(0)
        .iter()
        .any(|event| matches!(event, ObservedEvent::ConcealedCardTurnedFaceUp { .. })));
    // A trap: seat 1 sees an item pushed by the ability of a card, on the Stack.
    assert!(events(1).iter().any(|event| matches!(
        event,
        ObservedEvent::ItemPushed { item }
            if matches!(item.source, ObservedStackSource::Ability { .. })
    )));
}

/// Rewrites the 52 Golden Observed Steps. Run it on purpose, and read the diff before committing
/// it. It touches no `.trace` and no `.record.json` file.
#[test]
#[ignore = "deliberate update: rewrites the golden observed steps"]
fn regenerate_golden_observed_steps() {
    let game = flip_ambush();
    for (seat, held) in game.viewers.iter().enumerate() {
        let directory = directory_of(seat);
        if std::path::Path::new(&directory).exists() {
            std::fs::remove_dir_all(&directory).expect("the old Golden Observed Steps are removed");
        }
        std::fs::create_dir_all(&directory).expect("the directory is created");
        for (step, followed) in held.iter().enumerate() {
            std::fs::write(
                format!("{directory}/{}", file_name(step)),
                write_observed_step(&followed.step),
            )
            .expect("the Golden Observed Step is written");
        }
    }
}

// ---- no Card Instance Id

#[test]
fn no_card_instance_id_appears_in_the_golden_observed_steps_json() {
    // Every object key of every committed file is in the vocabulary of `formats.md`, none of which
    // names an instance, and the file reads back as an equal value.
    for seat in 0..2 {
        let directory = directory_of(seat);
        for step in 0..STEPS_PER_PLAYER {
            let path = format!("{directory}/{}", file_name(step));
            let text = std::fs::read_to_string(&path).expect("the Golden Observed Step is read");
            vocabulary::assert_in_vocabulary(&text, &path);
            let read = read_observed_step(&text).expect("the file reads");
            vocabulary::assert_in_vocabulary(&write_observed_step(&read), &path);
        }
    }
}

// ---- the other Duel Golden Game, built now

#[test]
fn every_observed_step_of_duel_direct_kill_round_trips_without_a_committed_file() {
    // The Game that ends by a kill: both Players, every step, as written and read now.
    let script = duel_script::direct_kill_script();
    let game = observe_game(duel_script::DIRECT_KILL_SEED, &script);
    for (seat, held) in game.viewers.iter().enumerate() {
        assert_eq!(held.len(), script.len() + 1);
        for (step, followed) in held.iter().enumerate() {
            let text = write_observed_step(&followed.step);
            assert_eq!(
                read_observed_step(&text).as_ref(),
                Ok(&followed.step),
                "{} player {seat} step {step}",
                duel_script::DIRECT_KILL_NAME
            );
            vocabulary::assert_in_vocabulary(&text, duel_script::DIRECT_KILL_NAME);
        }
    }
}

// ---- translate_action

/// The Observed Card the Viewer of `seat` holds for `card` after `step` steps.
fn handle_of(game: &ObservedGame, seat: usize, step: usize, card: CardInstanceId) -> ObservedCard {
    game.viewers[seat][step]
        .observer
        .observed_card(card)
        .expect("the Viewer holds the card")
}

#[test]
fn a_read_observed_action_translates_to_the_same_action() {
    let game = flip_ambush();
    let script = duel_script::flip_ambush_script();

    // Every Action of the script, as the acting Player's Observed Legal Action at the step before
    // it: through the wire and back, it translates to that very Action.
    let mut shapes = BTreeSet::new();
    for (index, action) in script.iter().enumerate() {
        let seat = usize::try_from(action.player().0).expect("a seat");
        let before = &game.viewers[seat][index];
        let observed = before
            .step
            .legal_actions
            .iter()
            .find(|candidate| {
                game.ruleset
                    .translate_action(&before.observer, candidate)
                    .as_ref()
                    == Ok(action)
            })
            .unwrap_or_else(|| panic!("action {index} is among the Observed Legal Actions"));
        let read = read_observed_action(&write_observed_action(observed)).expect("it reads");
        assert_eq!(&read, observed, "action {index}");
        assert_eq!(
            game.ruleset.translate_action(&before.observer, &read),
            Ok(action.clone()),
            "action {index}: the read Observed Action translates to the script's Action"
        );
        shapes.insert(match observed {
            ObservedAction::Declared { arguments, .. } => match arguments.len() {
                0 => "declared, no argument",
                1 => "declared, one argument",
                _ => "declared, several arguments",
            },
            ObservedAction::Answer { .. } => "answer",
            ObservedAction::Pass { .. } => "pass",
            ObservedAction::Activate { .. } => "activate",
            ObservedAction::Concede { .. } => "concede",
        });
    }
    assert_eq!(
        shapes,
        BTreeSet::from([
            "activate",
            "declared, no argument",
            "declared, one argument",
            "declared, several arguments",
            "pass",
        ])
    );

    // Every Observed Legal Action of every Viewer at every step translates, through the wire, to
    // what the original translates to.
    for held in &game.viewers {
        for followed in held {
            for legal in &followed.step.legal_actions {
                let read = read_observed_action(&write_observed_action(legal)).expect("it reads");
                assert_eq!(
                    game.ruleset.translate_action(&followed.observer, &read),
                    game.ruleset.translate_action(&followed.observer, legal)
                );
            }
        }
    }
}

#[test]
fn a_read_answer_translates_and_a_bad_one_gives_the_same_error() {
    let game = flip_ambush();
    // After 11 Actions seat 0 holds the Burrow Mole it set face-down, a Visible Card of its own,
    // and the Ashen Minotaur in its hand, which Action 12 summons.
    let before = &game.viewers[0][11];
    let mole = handle_of(&game, 0, 11, duel_script::BURROW_MOLE_0);
    let minotaur = handle_of(&game, 0, 11, duel_script::ASHEN_MINOTAUR_0);

    let through_the_wire = |action: &ObservedAction| {
        let read = read_observed_action(&write_observed_action(action)).expect("it reads");
        assert_eq!(&read, action);
        read
    };
    let answer = |answer: ObservedAnswer| ObservedAction::Answer {
        player: PlayerId(0),
        answer,
    };

    // An option, and a card the Viewer holds: the exact engine Answers.
    for (observed, expected) in [
        (
            answer(ObservedAnswer::Option(2)),
            Action::Answer {
                player: PlayerId(0),
                answer: Answer::Option(2),
            },
        ),
        (
            answer(ObservedAnswer::Card(TakenArgument::Card(mole))),
            Action::Answer {
                player: PlayerId(0),
                answer: Answer::Card(duel_script::BURROW_MOLE_0),
            },
        ),
        (
            answer(ObservedAnswer::Card(TakenArgument::Card(minotaur))),
            Action::Answer {
                player: PlayerId(0),
                answer: Answer::Card(duel_script::ASHEN_MINOTAUR_0),
            },
        ),
        (
            ObservedAction::Declared {
                player: PlayerId(0),
                action: tcg_engine::ruleset_definition::ActionId::new("attack"),
                arguments: vec![
                    ObservedArgument::Card(minotaur),
                    ObservedArgument::Card(mole),
                ],
            },
            duel_script::attack(0, duel_script::ASHEN_MINOTAUR_0, duel_script::BURROW_MOLE_0),
        ),
    ] {
        let read = through_the_wire(&observed);
        assert_eq!(
            game.ruleset.translate_action(&before.observer, &read),
            Ok(expected.clone())
        );
        assert_eq!(
            game.ruleset.translate_action(&before.observer, &observed),
            Ok(expected)
        );
    }

    // The errors are the same before and after the wire: a hidden card, a card of another Player's
    // Action, a handle the Viewer does not hold.
    let hidden = answer(ObservedAnswer::Card(TakenArgument::HiddenCard));
    let another_player = ObservedAction::Pass {
        player: PlayerId(1),
    };
    let unknown_handle = ObservedAction::Activate {
        player: PlayerId(0),
        card: ObservedCard(u32::MAX),
        ability: 0,
    };
    for (observed, error) in [
        (hidden, ObservationError::AnswerNamesHiddenCard),
        (
            another_player,
            ObservationError::ActionOfAnotherPlayer {
                player: PlayerId(1),
            },
        ),
        (
            unknown_handle,
            ObservationError::UnknownObservedCard {
                card: ObservedCard(u32::MAX),
            },
        ),
    ] {
        let read = through_the_wire(&observed);
        assert_eq!(
            game.ruleset.translate_action(&before.observer, &observed),
            Err(error.clone())
        );
        assert_eq!(
            game.ruleset.translate_action(&before.observer, &read),
            Err(error)
        );
    }
}

// ---- the Leader Golden Game (ticket [63], ADR-0069)

fn leader_game() -> ObservedGame {
    let definition = load_ruleset_definition(LEADER_RULESET).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, LEADER_CATALOG).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<DeckList> = [LEADER_DECK_A, LEADER_DECK_B]
        .iter()
        .map(|yaml| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                .expect("the sample deck is legal")
        })
        .collect();
    observe_game_with(
        ruleset,
        &decks,
        leader_script::SEED,
        &leader_script::script(),
    )
}

fn leader_directory_of(seat: usize) -> String {
    format!(
        "{GOLDEN_DIR}/{}.observed-steps/player-{seat}",
        leader_script::NAME
    )
}

const REGENERATE_LEADER_COMMAND: &str =
    "cargo test -p tcg-loader --test golden_observed_steps -- --ignored regenerate_leader_golden_observed_steps";

#[test]
fn the_golden_observed_steps_of_leader_life_out_read_and_write_back_byte_identical() {
    let game = leader_game();
    let steps_per_player = leader_script::script().len() + 1;
    assert!(steps_per_player > 1, "the script has Actions");
    assert_eq!(game.viewers.len(), 2);

    for (seat, held) in game.viewers.iter().enumerate() {
        let directory = leader_directory_of(seat);
        // The directory holds exactly the files 00 to the last Action's.
        let mut names: Vec<String> = std::fs::read_dir(&directory)
            .unwrap_or_else(|error| {
                panic!(
                    "{directory} cannot be read ({error}); write it with:\n  {REGENERATE_LEADER_COMMAND}"
                )
            })
            .map(|entry| {
                entry
                    .expect("an entry of the directory")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        let expected: Vec<String> = (0..steps_per_player).map(file_name).collect();
        assert_eq!(names, expected, "player {seat}: the files of the directory");
        assert_eq!(held.len(), steps_per_player);

        for (step, followed) in held.iter().enumerate() {
            let path = format!("{directory}/{}", file_name(step));
            let text = std::fs::read_to_string(&path).expect("the Golden Observed Step is read");
            let read = read_observed_step(&text)
                .unwrap_or_else(|error| panic!("{path} does not read: {error}"));
            assert_eq!(read, followed.step, "{path}: the engine's Observed Step");
            assert_eq!(write_observed_step(&read), text, "{path}: written back");
            assert_eq!(write_observed_step(&followed.step), text, "{path}: written");
            vocabulary::assert_in_vocabulary(&text, &path);
        }
    }
}

#[test]
fn the_leader_golden_observed_steps_show_unseen_life_cards_and_a_life_card_coming_into_sight() {
    let game = leader_game();
    let events = |seat: usize| -> Vec<&ObservedEvent> {
        game.viewers[seat]
            .iter()
            .flat_map(|followed| followed.step.events.iter())
            .collect()
    };
    let life = ZoneId::new("life_area");
    let damage = ZoneId::new("damage_area");
    for seat in 0..2 {
        // Both Players see the Life cards dealt as unseen moves, and no Life area as a list of cards.
        assert!(events(seat).iter().any(|event| matches!(
            event,
            ObservedEvent::UnseenCardMoved { to, .. } if to == &life
        )));
        for followed in &game.viewers[seat] {
            for owner in 0..2 {
                let zone = followed
                    .step
                    .state
                    .zone(PlayerId(owner), &life)
                    .expect("the Life area is observed");
                assert!(zone.cards().is_none(), "player {seat} sees no Life card");
            }
        }
    }
    // The owner of a Life card that was hit sees it enter their damage area, where they are asked
    // about it (ADR-0091); their opponent sees an unseen move from the Life area.
    let into_sight = |seat: usize, owner: u32| {
        events(seat).into_iter().any(|event| {
            matches!(
                event,
                ObservedEvent::CardMovedIntoSight { from, to, player, .. }
                    if from == &life && to == &damage && *player == PlayerId(owner)
            )
        })
    };
    let unseen = |seat: usize, owner: u32| {
        events(seat).into_iter().any(|event| {
            matches!(
                event,
                ObservedEvent::UnseenCardMoved { from, to, player }
                    if from == &life && to == &damage && *player == PlayerId(owner)
            )
        })
    };
    assert!(
        (0..2u32).any(|owner| {
            let other = usize::try_from(1 - owner).expect("a seat");
            let own = usize::try_from(owner).expect("a seat");
            into_sight(own, owner) && unseen(other, owner)
        }),
        "a Life card comes into sight of its owner and stays unseen by the other Player"
    );
}

/// Rewrites the Golden Observed Steps of the Leader Golden Game. Run it on purpose, and read the diff
/// before committing it. It touches no `.trace` and no `.record.json` file.
#[test]
#[ignore = "deliberate update: rewrites the Leader golden observed steps"]
fn regenerate_leader_golden_observed_steps() {
    let game = leader_game();
    for (seat, held) in game.viewers.iter().enumerate() {
        let directory = leader_directory_of(seat);
        if std::path::Path::new(&directory).exists() {
            std::fs::remove_dir_all(&directory).expect("the old Golden Observed Steps are removed");
        }
        std::fs::create_dir_all(&directory).expect("the directory is created");
        for (step, followed) in held.iter().enumerate() {
            std::fs::write(
                format!("{directory}/{}", file_name(step)),
                write_observed_step(&followed.step),
            )
            .expect("the Golden Observed Step is written");
        }
    }
}
