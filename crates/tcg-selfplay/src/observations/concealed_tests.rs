//! Unit tests of the Concealed Card's part in the Hidden Cards, the Relabelling and the leak check
//! (ticket #111, ADR-0048). A Concealed Card is a Hidden Card of the opponent of its owner; the
//! Relabelling shuffles a hidden definition only among the hidden cards of its card type, with the
//! instance state that goes with it; and the leak check also compares the Viewer's observed Legal
//! Actions. They run on the real Duel Ruleset, whose `hand` is the owner's and whose `monster_zone`
//! and `graveyard` are public.

use tcg_engine::card_catalog::CardId;
use tcg_engine::declarative::{CardInstanceId, Event};
use tcg_engine::player::PlayerId;
use tcg_engine::random::{RandomState, Seed};
use tcg_engine::ruleset_definition::{CardTypeId, Face, ZoneId};

use super::tests::{
    created, events_and_action, first_difference, hidden_by_both, id, moved, played, set,
    steps_under_test,
};
use super::{check_hidden_cards_ignored, hidden_cards, relabel, replay_observed_step, GameEvents};
use crate::invariants::Invariant;
use crate::test_support::{duel, independent_fold, viewer};

fn moved_face_down(card: u32, player: u32, from: &str, to: &str) -> Event {
    Event::CardMovedFaceDown {
        card: id(card),
        player: PlayerId(player),
        from: ZoneId::new(from),
        to: ZoneId::new(to),
    }
}

fn turned(card: u32, face: Face) -> Event {
    Event::CardTurned {
        card: id(card),
        face,
    }
}

#[test]
fn a_card_moved_face_down_from_an_unseen_zone_is_revealed_to_its_owner_only() {
    let (ruleset, _) = duel();
    // The card was never seen in the deck: only the zone it lands in, the owner's to see, tells.
    let events = GameEvents {
        creation: vec![created(0, 0, "deck")],
        traces: vec![vec![moved_face_down(0, 0, "deck", "hand")]],
    };

    assert_eq!(hidden_by_both(&ruleset, viewer(0), &events), set(&[]));
    assert_eq!(hidden_by_both(&ruleset, viewer(1), &events), set(&[0]));
}

#[test]
fn a_concealed_card_is_a_hidden_card_of_the_opponent_only() {
    let (ruleset, _) = duel();
    let creation = vec![
        created(0, 0, "hand"),
        created(1, 0, "hand"),
        created(2, 1, "hand"),
        created(3, 0, "deck"),
        created(4, 0, "hand"),
        created(5, 0, "monster_zone"), // public: both Viewers see it, face-up
    ];
    let hidden_after = |traces: Vec<Vec<Event>>, seat: u32| {
        let events = GameEvents {
            creation: creation.clone(),
            traces,
        };
        hidden_by_both(&ruleset, viewer(seat), &events)
    };

    // Before any trace: each Player sees its own hand and the public zone.
    assert_eq!(hidden_after(vec![], 0), set(&[2, 3]));
    assert_eq!(hidden_after(vec![], 1), set(&[0, 1, 3, 4]));

    // Each Player sets a card face-down in the Monster Zone, and the card of the public zone goes
    // face-down too. The opponent sees a set card there but only as a Concealed Card, so it stays a
    // Hidden Card; its owner saw it in its hand. The card that was face-up in the public zone was
    // known to both before it was turned down: it is not hidden to either.
    let set_down = vec![
        moved_face_down(0, 0, "hand", "monster_zone"),
        moved_face_down(2, 1, "hand", "monster_zone"),
        moved_face_down(5, 0, "monster_zone", "monster_zone"),
    ];
    assert_eq!(hidden_after(vec![set_down.clone()], 0), set(&[2, 3]));
    assert_eq!(hidden_after(vec![set_down.clone()], 1), set(&[0, 1, 3, 4]));

    // A turn up reveals the card to the opponent, and a turn down does not hide it again: what the
    // Viewer learned is learned.
    let mut with_turn = vec![set_down.clone(), vec![turned(0, Face::Up)]];
    assert_eq!(hidden_after(with_turn.clone(), 1), set(&[1, 3, 4]));
    assert_eq!(hidden_after(with_turn.clone(), 0), set(&[2, 3]));
    with_turn.push(vec![turned(0, Face::Down)]);
    assert_eq!(hidden_after(with_turn, 1), set(&[1, 3, 4]));

    // A `CardMoved` lands its card face-up: the card of seat 1 that leaves the Monster Zone for the
    // public Graveyard is revealed to seat 0.
    let to_graveyard = vec![
        set_down.clone(),
        vec![moved(2, 1, "monster_zone", "graveyard")],
    ];
    assert_eq!(hidden_after(to_graveyard, 0), set(&[3]));

    // A concealed card that goes back to a hand its opponent cannot see is never revealed.
    let back_to_hand = vec![
        vec![moved_face_down(4, 0, "hand", "monster_zone")],
        vec![moved(4, 0, "monster_zone", "hand")],
    ];
    assert_eq!(hidden_after(back_to_hand, 1), set(&[0, 1, 3, 4]));

    // The owner's knowledge is not the opponent's: a card set face-down from the hand is hidden to
    // the opponent and not to its owner.
    let owner_only = vec![vec![moved_face_down(1, 0, "hand", "monster_zone")]];
    assert!(hidden_after(owner_only.clone(), 1).contains(&id(1)));
    assert!(!hidden_after(owner_only, 0).contains(&id(1)));
}

#[test]
fn the_relabelling_shuffles_hidden_definitions_within_their_card_type() {
    let (ruleset, decks) = duel();
    // The Duel's two card types have different instance state: a monster has three, a spell none.
    let schema_of = |definition: &CardId| -> (CardTypeId, Vec<String>) {
        let card_type = ruleset
            .catalog()
            .card(definition)
            .expect("the definition is in the catalog")
            .card_type()
            .clone();
        let names = ruleset
            .definition()
            .card_type(&card_type)
            .expect("the card type exists")
            .instance_state()
            .iter()
            .map(|schema| schema.name().as_str().to_string())
            .collect();
        (card_type, names)
    };
    let definitions_of = |list: &[Event]| -> Vec<(CardInstanceId, CardId)> {
        list.iter()
            .filter_map(|event| match event {
                Event::CardCreated {
                    card, definition, ..
                } => Some((*card, definition.clone())),
                _ => None,
            })
            .collect()
    };
    let game = played(&ruleset, &decks);
    let mut shuffled_within_a_type = false;
    for seat in 0..2 {
        let viewer = viewer(seat);
        for step in steps_under_test(&game) {
            let (events, action) = events_and_action(&game, step);
            let hidden = hidden_cards(&ruleset, viewer, &events);
            assert!(!hidden.is_empty());
            let before = definitions_of(&events.creation);
            // The definitions of the hidden cards, sorted by card type and then by id.
            let hidden_definitions = |definitions: &[(CardInstanceId, CardId)]| {
                let mut kinds: Vec<(String, String)> = definitions
                    .iter()
                    .filter(|(card, _)| hidden.contains(card))
                    .map(|(_, definition)| {
                        (
                            schema_of(definition).0.as_str().to_string(),
                            definition.as_str().to_string(),
                        )
                    })
                    .collect();
                kinds.sort();
                kinds
            };
            for stream in 0..16 {
                let mut rng = RandomState::from_seed(Seed(stream));
                let relabelled = relabel(&ruleset, viewer, &hidden, &events, action, &mut rng);

                // Every card created keeps an instance state that fits the card type of the
                // definition it now has: a definition moves only among cards of its own card
                // type, and its state with it.
                for event in &relabelled.events.creation {
                    if let Event::CardCreated {
                        definition, state, ..
                    } = event
                    {
                        let (_, names) = schema_of(definition);
                        let given: Vec<String> = state
                            .iter()
                            .map(|(name, _)| name.as_str().to_string())
                            .collect();
                        assert_eq!(
                            given,
                            names,
                            "seat {seat}, step {step:?}, stream {stream}: the state of a `{}`",
                            definition.as_str()
                        );
                    }
                }

                // The hidden cards hold the same definitions as before, per card type: only their
                // places among the cards of one type changed.
                let after = definitions_of(&relabelled.events.creation);
                assert_eq!(
                    hidden_definitions(&before),
                    hidden_definitions(&after),
                    "seat {seat}, step {step:?}, stream {stream}"
                );

                // The Relabelled Game applies and is observed.
                replay_observed_step(
                    &ruleset,
                    viewer,
                    &game.creation.empty,
                    relabelled.events,
                    relabelled.action.as_ref(),
                )
                .expect("a Relabelling of the Hidden Cards applies");

                shuffled_within_a_type |= before != after;
            }
        }
    }
    assert!(
        shuffled_within_a_type,
        "no Relabelling moved a definition among the cards of its card type"
    );
}

#[test]
fn observations_ignore_hidden_cards_compares_observed_legal_actions() {
    let (ruleset, decks) = duel();
    let game = played(&ruleset, &decks);
    let empty = &game.creation.empty;
    let mut compared = 0;
    for seat in 0..2 {
        let viewer = viewer(seat);
        let folded = independent_fold(&ruleset, &game, viewer);
        for step in steps_under_test(&game) {
            let (events, action) = events_and_action(&game, step);
            let at = step.map_or(0, |index| index + 1);
            let observed = replay_observed_step(&ruleset, viewer, empty, events.clone(), action)
                .expect("the Game replays from the Empty GameState");

            // The Observed Step holds the Viewer's Observed Legal Actions at the end of the step.
            let listed = ruleset
                .observed_legal_actions(&folded[at].observer, &folded[at].state)
                .expect("the Legal Actions are listed");
            assert_eq!(
                observed.step.legal_actions, listed,
                "seat {seat}, step {step:?}"
            );
            assert_eq!(
                check_hidden_cards_ignored(&observed.step, &observed.step),
                Vec::new()
            );

            // The Relabelling of the Hidden Cards leaves them as they are.
            let hidden = hidden_cards(&ruleset, viewer, &events);
            for stream in 0..4 {
                let mut rng = RandomState::from_seed(Seed(stream));
                let relabelled = relabel(&ruleset, viewer, &hidden, &events, action, &mut rng);
                let replayed = replay_observed_step(
                    &ruleset,
                    viewer,
                    empty,
                    relabelled.events,
                    relabelled.action.as_ref(),
                )
                .expect("a Relabelling of the Hidden Cards applies");
                assert_eq!(replayed.step.legal_actions, listed);
            }

            // One Legal Action that differs, or is missing, is a violation of the leak check that
            // names the Legal Action, and nothing else of the step differs.
            let (Some(first), Some(last)) = (listed.first().cloned(), listed.last().cloned())
            else {
                continue;
            };
            if first == last {
                continue;
            }
            let mut dropped = observed.step.clone();
            dropped.legal_actions.pop();
            let mut changed = observed.step.clone();
            changed.legal_actions[0] = last;
            for tampered in [dropped, changed] {
                assert_eq!(
                    first_difference(&observed.step, &tampered).as_deref(),
                    Some("Legal Action")
                );
                let violations = check_hidden_cards_ignored(&observed.step, &tampered);
                assert_eq!(violations.len(), 1, "{violations:?}");
                assert_eq!(
                    violations[0].invariant,
                    Invariant::ObservationsIgnoreHiddenCards
                );
                assert_eq!(violations[0].viewer, Some(viewer));
                assert!(
                    violations[0].detail.contains("Legal Action"),
                    "{}",
                    violations[0].detail
                );
            }
            compared += 1;
        }
    }
    assert!(
        compared >= 2,
        "the comparison was exercised {compared} times"
    );
}

#[test]
fn the_round_trip_check_follows_the_observed_listing_order_with_concealed_candidates() {
    use tcg_engine::ruleset::LegalActions;

    let (ruleset, decks) = duel();
    let mut reordered = 0;
    let mut checked_with_concealed = 0;
    for seed in 0..12 {
        let game = crate::self_play(&ruleset, &decks, Seed(seed), 1_000, crate::Checks::Off)
            .expect("the Game is played");
        for seat in 0..2 {
            let viewer = viewer(seat);
            let me = PlayerId(seat);
            for folded in independent_fold(&ruleset, &game, viewer) {
                let legal = ruleset.legal_actions(&folded.state);
                // The exact check holds at every step, with or without Concealed Cards.
                assert_eq!(
                    crate::check_observed_actions(
                        &ruleset,
                        &folded.observer,
                        &folded.state,
                        &legal
                    ),
                    Vec::new(),
                    "seed {seed}, seat {seat}"
                );
                if folded.next.concealed_cards().is_empty() {
                    continue;
                }
                checked_with_concealed += 1;
                // The Observed Legal Actions are the engine's Actions of the Viewer, in the Observed
                // Listing Order: the same Actions, and in another order where a Concealed Card
                // moved.
                let observed = ruleset
                    .observed_legal_actions(&folded.observer, &folded.state)
                    .expect("the Legal Actions are listed");
                let translated: Vec<_> = observed
                    .iter()
                    .map(|action| {
                        ruleset
                            .translate_action(&folded.observer, action)
                            .expect("the Observed Action translates")
                    })
                    .collect();
                let engine: Vec<_> = legal
                    .iter()
                    .filter(|action| action.player() == me)
                    .cloned()
                    .collect();
                let mut by_text = translated.clone();
                by_text.sort_by_key(|action| format!("{action:?}"));
                let mut engine_by_text = engine.clone();
                engine_by_text.sort_by_key(|action| format!("{action:?}"));
                assert_eq!(
                    by_text, engine_by_text,
                    "the same Actions, in another order"
                );
                if translated != engine {
                    reordered += 1;
                }
            }
        }
    }
    assert!(checked_with_concealed > 0, "no step held a Concealed Card");
    assert!(
        reordered > 0,
        "no step listed Concealed Cards out of id order"
    );
}
