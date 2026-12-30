//! Acceptance tests for ticket #197 [78]: conceding. It is an Action of every ruleset, taken by
//! either Player at any moment, and it is never listed.
//!
//! The tests run the shipped Small, Effects, Response, Duel and Leader Rulesets with their sample
//! decks. A situation is reached by the Uniform Random Policy, which never concedes.

#[path = "common/liveness.rs"]
mod liveness;
#[path = "common/opening.rs"]
mod opening;

use opening::keep_opening_hands;

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Answer, DecisionKind, DeclarativeRuleset, Event, GameRecord, GameState, Loss,
    LossReason, ObservationError, ObservedAction, ObservedEvent, Observer, Rejection, TakenAction,
    Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::policy::UniformRandomPolicy;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset};
use tcg_engine::ruleset_definition::{FieldValue, PlayerStateId, ZoneId};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};
use tcg_selfplay::verify_record;
use tcg_wire::{read_game_record, write_game_record};

macro_rules! shipped {
    ($name:literal) => {
        [
            include_str!(concat!(
                "../../../rulesets/",
                $name,
                "-ruleset/",
                $name,
                "-ruleset.yaml"
            )),
            include_str!(concat!(
                "../../../rulesets/",
                $name,
                "-ruleset/",
                $name,
                "-catalog.yaml"
            )),
            include_str!(concat!(
                "../../../rulesets/",
                $name,
                "-ruleset/decks/deck-a.yaml"
            )),
            include_str!(concat!(
                "../../../rulesets/",
                $name,
                "-ruleset/decks/deck-b.yaml"
            )),
        ]
    };
}

/// The situations are searched over these Seeds.
const SEEDS: std::ops::Range<u64> = 0..50;

/// The most Actions of one search.
const MAX_STEPS: usize = 300;

// ---- helpers

struct Table {
    name: &'static str,
    ruleset: DeclarativeRuleset,
    decks: Vec<DeckList>,
}

fn table(name: &'static str, [ruleset, catalog, deck_a, deck_b]: [&str; 4]) -> Table {
    let definition = load_ruleset_definition(ruleset).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, catalog).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<DeckList> = [deck_a, deck_b]
        .iter()
        .map(|yaml| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                .expect("the sample deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    Table {
        name,
        ruleset,
        decks,
    }
}

fn small() -> Table {
    table("Small", shipped!("small"))
}

fn effects() -> Table {
    table("Effects", shipped!("effects"))
}

fn response() -> Table {
    table("Response", shipped!("response"))
}

fn duel() -> Table {
    table("Duel", shipped!("duel"))
}

fn leader() -> Table {
    table("Leader", shipped!("leader"))
}

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn other(player: PlayerId) -> PlayerId {
    p(1 - player.0)
}

fn concede(player: PlayerId) -> Action {
    Action::Concede { player }
}

fn conceded(player: PlayerId) -> Loss {
    Loss {
        player,
        reason: LossReason::Conceded,
    }
}

/// The first GameState of the Games of `table` over [`SEEDS`] that `is_it`.
fn reach(table: &Table, what: &str, is_it: &dyn Fn(&GameState) -> bool) -> GameState {
    for seed in SEEDS {
        let creation = table
            .ruleset
            .create_game(&table.decks, Seed(seed))
            .expect("the decks create a game");
        let mut state = creation.opening.state;
        let mut policy = UniformRandomPolicy::for_seed(Seed(seed));
        for _ in 0..MAX_STEPS {
            if is_it(&state) {
                return state;
            }
            let legal = table.ruleset.legal_actions(&state);
            let Some(action) = policy.choose(&legal) else {
                break;
            };
            state = table
                .ruleset
                .transition(&state, action)
                .expect("a listed Action is accepted")
                .state;
        }
    }
    panic!("{}: no Game over {SEEDS:?} reaches {what}", table.name);
}

/// Asserts that `player` concedes in `state`: one Event, their Loss, the other Player wins, and
/// nothing is left pending or on the Stack.
fn assert_concedes(table: &Table, state: &GameState, player: PlayerId, what: &str) {
    let what = format!("{}: {what}, Player {}", table.name, player.0);
    let before = state.clone();
    let transition = table
        .ruleset
        .transition(state, &concede(player))
        .unwrap_or_else(|rejection| panic!("{what}: {rejection:?}"));
    let ended = Event::GameEnded {
        losses: vec![conceded(player)],
    };
    assert_eq!(transition.trace.events(), [ended], "{what}");
    let outcome = transition.state.outcome().expect("the Game has ended");
    assert_eq!(outcome.winners(), [other(player)], "{what}");
    assert_eq!(outcome.losses(), [conceded(player)], "{what}");
    assert!(transition.state.pending_decision().is_none(), "{what}");
    assert!(transition.state.stack().is_empty(), "{what}");
    assert_eq!(*state, before, "{what}");
    assert_eq!(
        before.apply_trace(transition.trace.events()),
        Ok(transition.state),
        "{what}"
    );
}

/// Both Players concede in `state`, the Deciding Player and the other one.
fn assert_both_concede(table: &Table, state: &GameState, what: &str) {
    for seat in 0..2 {
        assert_concedes(table, state, p(seat), what);
    }
}

fn pending_of(state: &GameState) -> Option<DecisionKind> {
    state.pending_decision().map(|pending| pending.kind())
}

/// A window of an opponent: the Active Player is not the Deciding Player.
fn in_a_window(state: &GameState) -> bool {
    !state.stack().is_empty()
        && state.pending_decision().is_none()
        && state.deciding_player() != state.active_player()
}

// ---- conceding

#[test]
fn a_player_may_concede_at_any_moment() {
    // Small: in the first Turn, by the Player who is not deciding and by the one who is, and in
    // the other Player's Turn.
    let small = small();
    let first_turn = reach(&small, "the first Turn", &|state| state.outcome().is_none());
    assert_eq!(first_turn.deciding_player(), p(0));
    assert_both_concede(&small, &first_turn, "the first Turn");
    let second_turn = reach(&small, "seat 1's Turn", &|state| {
        state.active_player() == p(1) && state.outcome().is_none()
    });
    assert_both_concede(&small, &second_turn, "seat 1's Turn");

    // Effects: during a pending Choice.
    let effects = effects();
    let choice = reach(&effects, "a Choice", &|state| {
        state.pending_decision().is_some()
    });
    assert_both_concede(&effects, &choice, "a pending Choice");

    // Response and Duel: in a window, where the Active Player is not deciding in their own Turn.
    for table in [response(), duel()] {
        let window = reach(&table, "a window", &in_a_window);
        assert_both_concede(&table, &window, "a window");
    }

    // Leader: during setup, in a Battle and at the question about a Life card.
    let leader = leader();
    let creation = leader
        .ruleset
        .create_game(&leader.decks, Seed(1))
        .expect("the decks create a game");
    let setup = creation.opening.state.clone();
    assert_eq!(pending_of(&setup), Some(DecisionKind::Redraw));
    assert_both_concede(&leader, &setup, "the first question of setup");
    let answered = leader
        .ruleset
        .transition(
            &setup,
            &Action::Answer {
                player: p(0),
                answer: Answer::Redraw(false),
            },
        )
        .expect("Player 0 keeps")
        .state;
    assert_both_concede(&leader, &answered, "the second question of setup");
    let battle = reach(&leader, "a Battle", &|state| {
        in_a_window(state)
            && state.player_state_value(state.active_player(), &PlayerStateId::new("attacking"))
                == Some(&FieldValue::Bool(true))
    });
    assert_both_concede(&leader, &battle, "a Battle");
    let question = reach(&leader, "a question about a Life card", &|state| {
        state.turn_number().is_some() && pending_of(state) == Some(DecisionKind::Card)
    });
    assert_both_concede(&leader, &question, "a question about a Life card");

    // No win condition is evaluated: seat 1's empty deck loses it nothing when seat 0 concedes.
    let (mut decked_out, _) = keep_opening_hands(&leader.ruleset, &creation.opening);
    let deck = ZoneId::new("deck");
    for card in decked_out.zone(p(1), &deck).expect("the deck").to_vec() {
        decked_out
            .apply(&Event::CardMoved {
                card,
                player: p(1),
                from: deck.clone(),
                to: ZoneId::new("trash"),
            })
            .expect("the arranged Event is accepted");
    }
    assert_concedes(&leader, &decked_out, p(0), "an empty deck of seat 1");
}

#[test]
fn conceding_is_accepted_but_never_listed() {
    for table in [small(), effects(), response(), duel(), leader()] {
        let creation = table
            .ruleset
            .create_game(&table.decks, Seed(1))
            .expect("the decks create a game");
        let mut observers: Vec<Observer> = (0..2)
            .map(|seat| {
                let mut observer = table
                    .ruleset
                    .observer(Viewer::Player(p(seat)), &creation.empty, &[])
                    .expect("an Observer");
                table
                    .ruleset
                    .follow_events(
                        &mut observer,
                        &creation.empty,
                        creation.opening.trace.events(),
                    )
                    .expect("the creation is followed");
                observer
            })
            .collect();
        let mut state = creation.opening.state;
        let mut policy = UniformRandomPolicy::for_seed(Seed(1));
        for step in 0..150 {
            if state.outcome().is_some() {
                break;
            }
            let what = format!("{} step {step}", table.name);
            let listed = table.ruleset.legal_actions(&state);
            assert!(
                !listed
                    .iter()
                    .any(|action| matches!(action, Action::Concede { .. })),
                "{what}"
            );
            assert!(
                !table
                    .ruleset
                    .listing_with_rejections(&state)
                    .iter()
                    .any(|(action, _)| matches!(action, Action::Concede { .. })),
                "{what}"
            );
            for (seat, observer) in (0..2).zip(&observers) {
                assert!(
                    table.ruleset.transition(&state, &concede(p(seat))).is_ok(),
                    "{what}"
                );
                let observed = table
                    .ruleset
                    .observed_legal_actions(observer, &state)
                    .expect("the Observed Legal Actions");
                assert!(
                    !observed
                        .iter()
                        .any(|action| matches!(action, ObservedAction::Concede { .. })),
                    "{what}"
                );
                // It is taken through an Observed Action, by the Viewer alone.
                assert_eq!(
                    table
                        .ruleset
                        .translate_action(observer, &ObservedAction::Concede { player: p(seat) }),
                    Ok(concede(p(seat))),
                    "{what}"
                );
                assert_eq!(
                    table.ruleset.translate_action(
                        observer,
                        &ObservedAction::Concede {
                            player: other(p(seat))
                        }
                    ),
                    Err(ObservationError::ActionOfAnotherPlayer {
                        player: other(p(seat))
                    }),
                    "{what}"
                );
            }
            let action = policy.choose(&listed).expect("a Legal Action").clone();
            let transition = table
                .ruleset
                .transition(&state, &action)
                .expect("a listed Action is accepted");
            for observer in &mut observers {
                table
                    .ruleset
                    .follow_transition(observer, &state, &action, &transition)
                    .expect("the transition is followed");
            }
            state = transition.state;
        }

        assert_every_viewer_observes_a_concession(&table);
    }
}

/// The listed Actions taken before a concession is observed: no Game of a shipped ruleset ends
/// within them.
const FEW_STEPS: usize = 5;

/// Every Viewer observes a concession of either Player: who took it, who lost and why.
fn assert_every_viewer_observes_a_concession(table: &Table) {
    let creation = table
        .ruleset
        .create_game(&table.decks, Seed(1))
        .expect("the decks create a game");
    let mut observers: Vec<Observer> = (0..2)
        .map(|seat| {
            let mut observer = table
                .ruleset
                .observer(Viewer::Player(p(seat)), &creation.empty, &[])
                .expect("an Observer");
            table
                .ruleset
                .follow_events(
                    &mut observer,
                    &creation.empty,
                    creation.opening.trace.events(),
                )
                .expect("the creation is followed");
            observer
        })
        .collect();
    let mut state = creation.opening.state;
    let mut policy = UniformRandomPolicy::for_seed(Seed(1));
    for _ in 0..FEW_STEPS {
        let listed = table.ruleset.legal_actions(&state);
        let action = policy.choose(&listed).expect("a Legal Action").clone();
        let transition = table
            .ruleset
            .transition(&state, &action)
            .expect("a listed Action is accepted");
        for observer in &mut observers {
            table
                .ruleset
                .follow_transition(observer, &state, &action, &transition)
                .expect("the transition is followed");
        }
        state = transition.state;
    }
    assert!(state.outcome().is_none(), "{}: the Game is on", table.name);

    for conceder in [p(0), p(1)] {
        let action = concede(conceder);
        let transition = table
            .ruleset
            .transition(&state, &action)
            .expect("the concession is accepted");
        for (seat, observer) in (0..2).zip(&observers) {
            let what = format!("{}: Viewer {seat}, {conceder:?}", table.name);
            let mut observer = observer.clone();
            let observed = table
                .ruleset
                .follow_transition(&mut observer, &state, &action, &transition)
                .expect("the concession is followed");
            assert_eq!(
                observed.action,
                TakenAction::Concede { player: conceder },
                "{what}"
            );
            assert_eq!(
                observed.events,
                [ObservedEvent::GameEnded {
                    losses: vec![conceded(conceder)]
                }],
                "{what}"
            );
        }
    }
}

#[test]
fn conceding_after_the_end_or_by_an_unknown_player_is_rejected() {
    let small = small();
    let ongoing = reach(&small, "the first Turn", &|state| state.outcome().is_none());
    let leader = leader();
    let setup = leader
        .ruleset
        .create_game(&leader.decks, Seed(1))
        .expect("the decks create a game")
        .opening
        .state;
    for (table, state) in [(&small, &ongoing), (&leader, &setup)] {
        for seat in [2, 7] {
            let before = state.clone();
            assert_eq!(
                table.ruleset.transition(state, &concede(p(seat))).err(),
                Some(Rejection::UnknownPlayer { player: p(seat) }),
                "{}",
                table.name
            );
            assert_eq!(*state, before);
        }
    }

    // Over after a concession, and over by a win condition.
    let conceded = small
        .ruleset
        .transition(&ongoing, &concede(p(1)))
        .expect("the concession is accepted")
        .state;
    let played_out = reach(&small, "an ended Game", &|state| state.outcome().is_some());
    for state in [conceded, played_out] {
        for seat in [0, 1, 7] {
            let before = state.clone();
            assert_eq!(
                small.ruleset.transition(&state, &concede(p(seat))).err(),
                Some(Rejection::GameOver),
                "Player {seat}"
            );
            assert_eq!(state, before);
        }
    }
}

// ---- the Game Record

/// The `actions` of the record below, which end its document.
const ACTIONS: &str = r#"  "actions": [
    {
      "kind": "answer",
      "player": 0,
      "answer": {
        "kind": "redraw",
        "redraw": true
      }
    },
    {
      "kind": "answer",
      "player": 1,
      "answer": {
        "kind": "redraw",
        "redraw": false
      }
    },
    {
      "kind": "concede",
      "player": 1
    }
  ]
}
"#;

#[test]
fn a_record_with_a_redraw_and_a_concession_round_trips_and_replays() {
    let leader = leader();
    let ruleset = &leader.ruleset;
    let creation = ruleset
        .create_game(&leader.decks, Seed(1))
        .expect("the decks create a game");
    let mut record = GameRecord::new(ruleset, &leader.decks, Seed(1));
    let mut state = creation.opening.state.clone();
    let mut traces = Vec::new();
    // Seat 1 concedes in seat 0's first Turn.
    for action in [
        Action::Answer {
            player: p(0),
            answer: Answer::Redraw(true),
        },
        Action::Answer {
            player: p(1),
            answer: Answer::Redraw(false),
        },
        concede(p(1)),
    ] {
        let transition = ruleset
            .transition(&state, &action)
            .unwrap_or_else(|rejection| panic!("{action:?}: {rejection:?}"));
        state = transition.state;
        traces.push(transition.trace);
        record.push_accepted(action);
    }
    assert_eq!(
        traces[2].events(),
        [Event::GameEnded {
            losses: vec![conceded(p(1))]
        }]
    );

    let text = write_game_record(&record);
    assert!(text.ends_with(ACTIONS), "{text}");
    let read = read_game_record(&text, ruleset).expect("the record reads");
    assert_eq!(read, record);
    assert_eq!(write_game_record(&read), text);

    let replay = ruleset.replay(&read).expect("the record replays");
    assert_eq!(replay.creation, creation);
    assert_eq!(replay.traces, traces);
    assert_eq!(replay.state, state);
    // Every Invariant, those of the observations included.
    let verified = verify_record(ruleset, &read).unwrap_or_else(|failure| panic!("{failure}"));
    assert_eq!(verified.state, state);
}
