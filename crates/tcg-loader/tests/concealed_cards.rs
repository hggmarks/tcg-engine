//! Acceptance tests for ticket #111 (ADR-0048): the Concealed Card, as the Viewers of a face-down card
//! observe it. A face-down card in a `public` zone is a Visible Card with its face to its owner, and
//! a Concealed Card to the other Viewer: its handle, owner, card type, face and instance state, never
//! its Card Definition or fields. The handle survives a flip, and the Observed Event that reveals the
//! card carries its definition.
//!
//! The fixture ruleset is `fixtures/face-ruleset.yaml`: a public `field` and `shelf`, a hand only its
//! owner sees and the actions that put a unit face-down, turn it and move it. Each Player opens with
//! the whole deck in the hand (two `alpha`, two `beta` and one each of the relics `omen`, `lull` and
//! `probe`). Seat 0 acts first.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::card_catalog::CardId;
use tcg_engine::declarative::{
    Action, Argument, CardInstanceId, DeclarativeRuleset, GameState, ObservationError,
    ObservedAction, ObservedAnswer, ObservedArgument, ObservedCard, ObservedEvent,
    ObservedGameState, ObservedTransition, Observer, TakenAction, TakenArgument, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, CardTypeId, Face, FieldName, FieldValue, StateName, ZoneId,
};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("fixtures/face-ruleset.yaml");
const CATALOG: &str = include_str!("fixtures/face-catalog.yaml");
const DECK: &str = include_str!("fixtures/face-deck.yaml");

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

fn act(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: p(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

fn charge(value: i64) -> (StateName, FieldValue) {
    (StateName::new("charge"), FieldValue::Int(value))
}

/// One Viewer following the Game: its Observer, the GameState and what it observes.
struct Watch {
    ruleset: DeclarativeRuleset,
    observer: Observer,
    state: GameState,
    observed: ObservedGameState,
}

/// What a Viewer observed of one transition, and the Observed GameState before it.
struct Seen {
    before: ObservedGameState,
    transition: ObservedTransition,
}

impl Seen {
    fn events(&self) -> &[ObservedEvent] {
        &self.transition.events
    }

    fn after(&self) -> &ObservedGameState {
        &self.transition.state
    }

    /// Applying the Observed Events to the Observed GameState before gives the one after.
    fn assert_events_give_the_next_state(&self) {
        assert_eq!(
            self.before.apply_events(&self.transition.events).as_ref(),
            Ok(self.after())
        );
    }
}

/// The Game, with seat 0's and seat 1's Viewers following it from the Opening Position.
fn game() -> (Watch, Watch) {
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<_> = (0..2)
        .map(|_| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), DECK)
                .expect("the deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    let creation = ruleset
        .create_game(&decks, Seed(1))
        .expect("the decks create a game");
    let watch = |seat: u32| {
        let viewer = Viewer::Player(p(seat));
        let mut observer = ruleset
            .observer(viewer, &creation.empty, &[])
            .expect("the Observer is built");
        ruleset
            .follow_events(
                &mut observer,
                &creation.empty,
                creation.opening.trace.events(),
            )
            .expect("the creation trace is followed");
        let observed = ruleset
            .observe(&observer, &creation.opening.state)
            .expect("the Opening Position is observed");
        Watch {
            ruleset: ruleset.clone(),
            observer,
            state: creation.opening.state.clone(),
            observed,
        }
    };
    (watch(0), watch(1))
}

impl Watch {
    /// The Viewer follows `action`, taken in the GameState it follows; the GameState advances.
    fn follow(&mut self, action: &Action) -> Seen {
        let transition = self
            .ruleset
            .transition(&self.state, action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"));
        let observed = self
            .ruleset
            .follow_transition(&mut self.observer, &self.state, action, &transition)
            .expect("the transition is followed");
        let before = std::mem::replace(&mut self.observed, observed.state.clone());
        self.state = transition.state;
        Seen {
            before,
            transition: observed,
        }
    }

    /// The first card of the hand of `seat` made from `definition`, in ascending id.
    fn in_hand(&self, seat: u32, definition: &str) -> CardInstanceId {
        let mut hand = self
            .state
            .zone(p(seat), &zone("hand"))
            .expect("the hand exists")
            .to_vec();
        hand.sort();
        hand.into_iter()
            .find(|&card| {
                self.state
                    .card(card)
                    .is_some_and(|card| card.definition().as_str() == definition)
            })
            .unwrap_or_else(|| panic!("seat {seat} holds a `{definition}`"))
    }

    fn handle(&self, card: CardInstanceId) -> ObservedCard {
        self.observer
            .observed_card(card)
            .expect("the Viewer holds a handle for the card")
    }
}

/// Both Viewers follow `action`.
fn both(seats: &mut (Watch, Watch), action: &Action) -> (Seen, Seen) {
    (seats.0.follow(action), seats.1.follow(action))
}

/// The handle the next card to come into a Viewer's sight gets: handles are dense from 0 and none
/// has been retired yet in these scenarios.
fn next_handle(observed: &ObservedGameState) -> ObservedCard {
    let held = observed.cards().len() + observed.concealed_cards().len();
    ObservedCard(u32::try_from(held).expect("few cards"))
}

// ---- the Concealed Card

#[test]
fn the_opponent_observes_a_face_down_card_as_a_concealed_card() {
    let mut seats = game();
    let alpha = seats.0.in_hand(0, "alpha");
    let fresh = next_handle(&seats.1.observed);

    // `pay_down` moves the card face-down and then changes its instance state (`charge` 1).
    let (_, opponent) = both(&mut seats, &act(0, "pay_down", &[alpha]));

    // The Viewer holds a new handle: the Event carries the card type and the instance state at that
    // point of the transition, and never the definition.
    assert_eq!(
        opponent.events(),
        [
            ObservedEvent::ConcealedCardMovedIntoSight {
                card: fresh,
                player: p(0),
                from: zone("hand"),
                to: zone("field"),
                card_type: CardTypeId::new("unit"),
                state: vec![charge(0)],
            },
            ObservedEvent::CardStateChanged {
                card: fresh,
                state: StateName::new("charge"),
                value: FieldValue::Int(1),
            },
        ]
    );
    // The Taken Action names the card by the handle, nothing more.
    assert_eq!(
        opponent.transition.action,
        TakenAction::Declared {
            player: p(0),
            action: ActionId::new("pay_down"),
            arguments: vec![TakenArgument::Card(fresh)],
        }
    );
    opponent.assert_events_give_the_next_state();

    // The whole Concealed Card: handle, owner, card type, face and instance state, which kept
    // following the card.
    let observed = opponent.after();
    let [concealed] = observed.concealed_cards() else {
        panic!("one Concealed Card, got {:?}", observed.concealed_cards());
    };
    assert_eq!(concealed.card(), fresh);
    assert_eq!(concealed.owner(), p(0));
    assert_eq!(concealed.card_type(), &CardTypeId::new("unit"));
    assert_eq!(concealed.face(), Face::Down);
    assert_eq!(concealed.state(), [charge(1)]);
    assert_eq!(observed.concealed_card(fresh), Some(concealed));

    // A held handle is in exactly one of `cards()` and `concealed_cards()`.
    assert!(observed.card(fresh).is_none());
    assert!(observed
        .cards()
        .iter()
        .all(|visible| visible.card() != fresh));
    // It is in the zone the Viewer sees, by its handle, on top.
    assert_eq!(
        observed
            .zone(p(0), &zone("field"))
            .and_then(|field| field.cards()),
        Some([fresh].as_slice())
    );
    assert_eq!(
        observed.zone(p(0), &zone("hand")).map(|hand| hand.count()),
        Some(6)
    );

    // Nothing the Viewer observes of the card names its definition or its fields.
    for text in [
        format!("{:?}", opponent.events()),
        format!("{:?}", opponent.transition.action),
        format!("{:?}", observed.concealed_cards()),
    ] {
        for hidden in ["alpha", "Alpha", "power", "CardId"] {
            assert!(!text.contains(hidden), "`{hidden}` is in {text}");
        }
    }

    // The Viewer's own cards are still Visible Cards: its seven hand cards, no Concealed Card among
    // them.
    assert_eq!(observed.cards().len(), 7);
    assert!(observed.cards().iter().all(|card| card.owner() == p(1)));
}

#[test]
fn the_owner_observes_a_face_down_card_as_a_visible_card_with_its_face() {
    let mut seats = game();
    let alpha = seats.0.in_hand(0, "alpha");
    let handle = seats.0.handle(alpha);

    let (owner, _) = both(&mut seats, &act(0, "pay_down", &[alpha]));

    // The owner saw the card in its hand and sees it in the field: it keeps its handle.
    assert_eq!(
        owner.events(),
        [
            ObservedEvent::CardMovedFaceDown {
                card: handle,
                player: p(0),
                from: zone("hand"),
                to: zone("field"),
            },
            ObservedEvent::CardStateChanged {
                card: handle,
                state: StateName::new("charge"),
                value: FieldValue::Int(1),
            },
        ]
    );
    owner.assert_events_give_the_next_state();

    let observed = owner.after();
    assert_eq!(observed.concealed_cards(), []);
    let visible = observed.card(handle).expect("the owner sees its card");
    assert_eq!(visible.card(), handle);
    assert_eq!(visible.owner(), p(0));
    assert_eq!(visible.definition(), &CardId::new("alpha"));
    assert_eq!(visible.state(), [charge(1)]);
    assert_eq!(visible.face(), Face::Down);
    assert_eq!(observed.concealed_card(handle), None);

    // A card put on the field face-up is a Visible Card with its face up.
    let mut seats = game();
    let beta = seats.0.in_hand(0, "beta");
    let (owner, opponent) = both(&mut seats, &act(0, "place", &[beta]));
    let handle = seats.0.handle(beta);
    assert_eq!(
        owner.after().card(handle).map(|card| card.face()),
        Some(Face::Up)
    );
    assert_eq!(opponent.after().concealed_cards(), []);
}

#[test]
fn the_handle_survives_a_flip_and_the_reveal_carries_the_definition() {
    let mut seats = game();
    let alpha = seats.0.in_hand(0, "alpha");
    let fresh = next_handle(&seats.1.observed);
    both(&mut seats, &act(0, "set_down", &[alpha]));
    let owners_handle = seats.0.handle(alpha);

    // The flip: the owner sees the card turn, and the opponent sees the reveal under the handle it
    // held all along, with the definition.
    let (owner, opponent) = both(&mut seats, &act(0, "flip_up", &[alpha]));
    assert_eq!(
        owner.events(),
        [ObservedEvent::CardTurned {
            card: owners_handle,
            face: Face::Up,
        }]
    );
    assert_eq!(
        opponent.events(),
        [ObservedEvent::ConcealedCardTurnedFaceUp {
            card: fresh,
            definition: CardId::new("alpha"),
        }]
    );
    owner.assert_events_give_the_next_state();
    opponent.assert_events_give_the_next_state();

    // The same handle is now a Visible Card, face-up, with its definition, in the same zone.
    let observed = opponent.after();
    assert_eq!(observed.concealed_cards(), []);
    let visible = observed.card(fresh).expect("the handle survived the flip");
    assert_eq!(visible.definition(), &CardId::new("alpha"));
    assert_eq!(visible.face(), Face::Up);
    assert_eq!(visible.owner(), p(0));
    assert_eq!(
        observed
            .zone(p(0), &zone("field"))
            .and_then(|field| field.cards()),
        Some([fresh].as_slice())
    );
    // The card the opponent saw before the flip and the one after are the same handle.
    assert_eq!(
        opponent
            .before
            .concealed_card(fresh)
            .map(|concealed| concealed.card()),
        Some(fresh)
    );
}

#[test]
fn a_visible_card_turned_face_down_becomes_a_concealed_card_to_the_opponent() {
    let mut seats = game();
    let alpha = seats.0.in_hand(0, "alpha");
    let (_, placed) = both(&mut seats, &act(0, "place", &[alpha]));
    let owners_handle = seats.0.handle(alpha);
    let handle = seats.1.handle(alpha);
    // The opponent knows the card: a Visible Card with its definition.
    assert_eq!(
        placed
            .after()
            .card(handle)
            .map(|card| card.definition().clone()),
        Some(CardId::new("alpha"))
    );

    let (owner, opponent) = both(&mut seats, &act(0, "flip_down", &[alpha]));
    // The owner sees its card turn; the opponent's Visible Card becomes a Concealed Card under the
    // same handle, and the Observed Event names the card type it keeps and no definition.
    assert_eq!(
        owner.events(),
        [ObservedEvent::CardTurned {
            card: owners_handle,
            face: Face::Down,
        }]
    );
    assert_eq!(
        opponent.events(),
        [ObservedEvent::CardTurnedConcealed {
            card: handle,
            card_type: CardTypeId::new("unit"),
        }]
    );
    owner.assert_events_give_the_next_state();
    opponent.assert_events_give_the_next_state();

    let visible = owner
        .after()
        .card(owners_handle)
        .expect("the owner sees it");
    assert_eq!(visible.face(), Face::Down);
    assert_eq!(visible.definition(), &CardId::new("alpha"));
    assert_eq!(owner.after().concealed_cards(), []);

    let observed = opponent.after();
    assert!(observed.card(handle).is_none());
    let concealed = observed
        .concealed_card(handle)
        .expect("it is concealed now");
    assert_eq!(concealed.card(), handle);
    assert_eq!(concealed.owner(), p(0));
    assert_eq!(concealed.card_type(), &CardTypeId::new("unit"));
    assert_eq!(concealed.face(), Face::Down);
    assert_eq!(concealed.state(), [charge(0)]);
    assert_eq!(
        observed
            .zone(p(0), &zone("field"))
            .and_then(|field| field.cards()),
        Some([handle].as_slice())
    );
    // A Derived Read of it fails again, though the Viewer read it a moment ago.
    let viewer = &seats.1;
    assert_eq!(
        viewer.ruleset.derived_read(
            &viewer.observer,
            &viewer.state,
            handle,
            &FieldName::new("power")
        ),
        Err(ObservationError::ConcealedCard { card: handle })
    );
}

#[test]
fn a_face_down_move_between_public_zones_conceals_a_visible_card_and_keeps_a_concealed_one() {
    let mut seats = game();
    let alpha = seats.0.in_hand(0, "alpha");
    both(&mut seats, &act(0, "place", &[alpha]));
    let owners_handle = seats.0.handle(alpha);
    let handle = seats.1.handle(alpha);

    // A face-up card moved face-down to the shelf: the opponent knew it, and now does not.
    let (owner, opponent) = both(&mut seats, &act(0, "shelve_down", &[alpha]));
    assert_eq!(
        owner.events(),
        [ObservedEvent::CardMovedFaceDown {
            card: owners_handle,
            player: p(0),
            from: zone("field"),
            to: zone("shelf"),
        }]
    );
    assert_eq!(
        opponent.events(),
        [ObservedEvent::CardMovedFaceDownConcealed {
            card: handle,
            player: p(0),
            from: zone("field"),
            to: zone("shelf"),
            card_type: CardTypeId::new("unit"),
        }]
    );
    owner.assert_events_give_the_next_state();
    opponent.assert_events_give_the_next_state();
    assert_eq!(
        owner.after().card(owners_handle).map(|card| card.face()),
        Some(Face::Down)
    );
    let observed = opponent.after();
    assert!(observed.card(handle).is_none());
    assert_eq!(
        observed
            .concealed_card(handle)
            .map(|card| card.card_type().clone()),
        Some(CardTypeId::new("unit"))
    );
    assert_eq!(
        observed
            .zone(p(0), &zone("shelf"))
            .and_then(|shelf| shelf.cards()),
        Some([handle].as_slice())
    );
    assert_eq!(
        observed
            .zone(p(0), &zone("field"))
            .map(|field| field.count()),
        Some(0)
    );

    // A card that is concealed already moves face-down again: both Viewers keep their handle, and
    // the opponent learns nothing.
    let (owner, opponent) = both(&mut seats, &act(0, "swap_shelf", &[alpha]));
    assert_eq!(
        owner.events(),
        [ObservedEvent::CardMovedFaceDown {
            card: owners_handle,
            player: p(0),
            from: zone("shelf"),
            to: zone("field"),
        }]
    );
    assert_eq!(
        opponent.events(),
        [ObservedEvent::CardMovedFaceDown {
            card: handle,
            player: p(0),
            from: zone("shelf"),
            to: zone("field"),
        }]
    );
    owner.assert_events_give_the_next_state();
    opponent.assert_events_give_the_next_state();
    assert!(opponent.after().concealed_card(handle).is_some());
    assert_eq!(
        opponent
            .after()
            .zone(p(0), &zone("field"))
            .and_then(|field| field.cards()),
        Some([handle].as_slice())
    );
}

#[test]
fn a_concealed_card_moved_into_a_seen_zone_is_revealed() {
    let mut seats = game();
    let alpha = seats.0.in_hand(0, "alpha");
    let fresh = next_handle(&seats.1.observed);
    both(&mut seats, &act(0, "set_down", &[alpha]));
    let owners_handle = seats.0.handle(alpha);

    // `CardMoved` lands its card face-up, and the shelf is a zone both Viewers see: the opponent's
    // Concealed Card is revealed, under the same handle.
    let (owner, opponent) = both(&mut seats, &act(0, "to_shelf", &[alpha]));
    assert_eq!(
        owner.events(),
        [ObservedEvent::CardMoved {
            card: owners_handle,
            player: p(0),
            from: zone("field"),
            to: zone("shelf"),
        }]
    );
    assert_eq!(
        opponent.events(),
        [ObservedEvent::ConcealedCardMovedFaceUp {
            card: fresh,
            player: p(0),
            from: zone("field"),
            to: zone("shelf"),
            definition: CardId::new("alpha"),
        }]
    );
    owner.assert_events_give_the_next_state();
    opponent.assert_events_give_the_next_state();

    let observed = opponent.after();
    assert_eq!(observed.concealed_cards(), []);
    let visible = observed.card(fresh).expect("the handle is kept");
    assert_eq!(visible.definition(), &CardId::new("alpha"));
    assert_eq!(visible.face(), Face::Up);
    assert_eq!(
        observed
            .zone(p(0), &zone("shelf"))
            .and_then(|shelf| shelf.cards()),
        Some([fresh].as_slice())
    );
    assert_eq!(
        observed
            .zone(p(0), &zone("field"))
            .map(|field| field.count()),
        Some(0)
    );
    assert_eq!(
        owner.after().card(owners_handle).map(|card| card.face()),
        Some(Face::Up)
    );
}

#[test]
fn a_concealed_card_moved_out_of_sight_is_not_revealed() {
    let mut seats = game();
    let alpha = seats.0.in_hand(0, "alpha");
    let fresh = next_handle(&seats.1.observed);
    both(&mut seats, &act(0, "set_down", &[alpha]));

    // The card goes back to the hand, which the opponent cannot see: its handle is retired and the
    // Observed Event names no definition.
    let (_, opponent) = both(&mut seats, &act(0, "take_back", &[alpha]));
    assert_eq!(
        opponent.events(),
        [ObservedEvent::CardMovedOutOfSight {
            card: fresh,
            player: p(0),
            from: zone("field"),
            to: zone("hand"),
        }]
    );
    opponent.assert_events_give_the_next_state();

    let observed = opponent.after();
    assert_eq!(observed.concealed_cards(), []);
    assert_eq!(observed.concealed_card(fresh), None);
    assert_eq!(observed.card(fresh), None);
    assert_eq!(seats.1.observer.card_instance(fresh), None);
    assert_eq!(
        observed.zone(p(0), &zone("hand")).map(|hand| hand.count()),
        Some(7)
    );
    let text = format!("{:?}", opponent.events());
    assert!(!text.contains("alpha"), "{text}");
}

#[test]
fn a_derived_read_of_a_concealed_card_fails() {
    let mut seats = game();
    let alpha = seats.0.in_hand(0, "alpha");
    let fresh = next_handle(&seats.1.observed);
    let owners_handle = seats.0.handle(alpha);
    both(&mut seats, &act(0, "set_down", &[alpha]));
    let power = FieldName::new("power");

    // The opponent holds a handle for the card and sees the zone, but does not know the definition:
    // the read fails, and the check comes before the check that the field is an int.
    let opponent = &seats.1;
    assert_eq!(
        opponent
            .ruleset
            .derived_read(&opponent.observer, &opponent.state, fresh, &power),
        Err(ObservationError::ConcealedCard { card: fresh })
    );
    assert_eq!(
        opponent.ruleset.derived_read(
            &opponent.observer,
            &opponent.state,
            fresh,
            &FieldName::new("name")
        ),
        Err(ObservationError::ConcealedCard { card: fresh })
    );
    // A handle it holds none for is still `UnknownObservedCard`.
    let unknown = ObservedCard(99);
    assert_eq!(
        opponent
            .ruleset
            .derived_read(&opponent.observer, &opponent.state, unknown, &power),
        Err(ObservationError::UnknownObservedCard { card: unknown })
    );

    // The owner reads its own face-down card.
    let owner = &seats.0;
    assert_eq!(
        owner
            .ruleset
            .derived_read(&owner.observer, &owner.state, owners_handle, &power),
        Ok(5)
    );

    // Once the card is turned up the opponent reads it too.
    both(&mut seats, &act(0, "flip_up", &[alpha]));
    let opponent = &seats.1;
    assert_eq!(
        opponent
            .ruleset
            .derived_read(&opponent.observer, &opponent.state, fresh, &power),
        Ok(5)
    );
}

#[test]
fn observed_legal_actions_name_a_concealed_card_by_its_handle() {
    let mut seats = game();
    let alpha = seats.0.in_hand(0, "alpha");
    let fresh = next_handle(&seats.1.observed);
    both(&mut seats, &act(0, "set_down", &[alpha]));
    both(&mut seats, &act(0, "end_turn", &[]));
    let beta = seats.1.in_hand(1, "beta");
    both(&mut seats, &act(1, "place", &[beta]));
    let mine = seats.1.handle(beta);

    // Seat 1 strikes seat 0's face-down card: the card is in a zone it sees, so the Legal Action
    // names it by its handle, the one of its Concealed Card.
    let opponent = &seats.1;
    let listed = opponent
        .ruleset
        .observed_legal_actions(&opponent.observer, &opponent.state)
        .expect("the Legal Actions are listed");
    let strike = ObservedAction::Declared {
        player: p(1),
        action: ActionId::new("strike"),
        arguments: vec![ObservedArgument::Card(mine), ObservedArgument::Card(fresh)],
    };
    assert!(listed.contains(&strike), "{listed:?}");
    assert!(opponent.observed.concealed_card(fresh).is_some());
    assert!(opponent.observed.card(fresh).is_none());

    // The handle translates back to the card, and the Action is legal.
    assert_eq!(
        opponent
            .ruleset
            .translate_action(&opponent.observer, &strike),
        Ok(act(1, "strike", &[beta, alpha]))
    );
    assert!(opponent
        .ruleset
        .transition(&opponent.state, &act(1, "strike", &[beta, alpha]))
        .is_ok());

    // Not one Observed Legal Action carries a definition: the listing is handles only.
    assert!(!format!("{listed:?}").contains("alpha"));
}

#[test]
fn observed_legal_actions_list_concealed_candidates_after_visible_ones_by_handle() {
    let mut seats = game();
    // Seat 0's four units, by ascending id: `low` and `middle` go face-down, `high` face-up. The
    // card set down first is the one with the higher id.
    let mut units: Vec<CardInstanceId> = ["alpha", "beta"]
        .iter()
        .flat_map(|definition| {
            seats
                .0
                .state
                .zone(p(0), &zone("hand"))
                .expect("the hand exists")
                .iter()
                .copied()
                .filter(|&card| {
                    seats
                        .0
                        .state
                        .card(card)
                        .is_some_and(|card| card.definition().as_str() == *definition)
                })
                .collect::<Vec<_>>()
        })
        .collect();
    units.sort();
    let [low, middle, _, high] = units[..] else {
        panic!("seat 0 holds four units");
    };
    both(&mut seats, &act(0, "set_down", &[middle]));
    both(&mut seats, &act(0, "set_down", &[low]));
    both(&mut seats, &act(0, "place", &[high]));
    both(&mut seats, &act(0, "end_turn", &[]));
    let mine = seats.1.in_hand(1, "alpha");
    both(&mut seats, &act(1, "place", &[mine]));

    let opponent = &seats.1;
    // The engine lists the targets by ascending id.
    let engine: Vec<Action> = opponent
        .ruleset
        .legal_actions(&opponent.state)
        .into_iter()
        .filter(|action| {
            matches!(action, Action::Declared { action, .. } if action.as_str() == "strike")
        })
        .collect();
    assert_eq!(
        engine,
        [
            act(1, "strike", &[mine, low]),
            act(1, "strike", &[mine, middle]),
            act(1, "strike", &[mine, high]),
        ]
    );

    // The Observed Listing Order: the Visible candidate first, then the Concealed Cards by handle,
    // which is the order the Viewer saw them in: `middle` before `low`, the reverse of their ids.
    let (h_low, h_middle, h_high) = (
        opponent.handle(low),
        opponent.handle(middle),
        opponent.handle(high),
    );
    assert!(h_middle < h_low, "the handles are in the order of sight");
    assert!(opponent.observed.concealed_card(h_low).is_some());
    assert!(opponent.observed.concealed_card(h_middle).is_some());
    assert!(opponent.observed.card(h_high).is_some());
    let own = opponent.handle(mine);
    let strike = |theirs: ObservedCard| ObservedAction::Declared {
        player: p(1),
        action: ActionId::new("strike"),
        arguments: vec![ObservedArgument::Card(own), ObservedArgument::Card(theirs)],
    };
    let listed: Vec<ObservedAction> = opponent
        .ruleset
        .observed_legal_actions(&opponent.observer, &opponent.state)
        .expect("the Legal Actions are listed")
        .into_iter()
        .filter(|action| {
            matches!(action, ObservedAction::Declared { action, .. } if action.as_str() == "strike")
        })
        .collect();
    assert_eq!(listed, [strike(h_high), strike(h_middle), strike(h_low)]);
}

#[test]
fn observed_legal_actions_keep_the_engine_order_when_no_argument_is_concealed() {
    let mut seats = game();
    // Face-up cards only, on both sides of the field: the order is the engine's.
    let alpha = seats.0.in_hand(0, "alpha");
    let beta = seats.0.in_hand(0, "beta");
    both(&mut seats, &act(0, "place", &[beta]));
    both(&mut seats, &act(0, "place", &[alpha]));
    both(&mut seats, &act(0, "end_turn", &[]));
    let mine = seats.1.in_hand(1, "beta");
    both(&mut seats, &act(1, "place", &[mine]));

    for (seat, watch) in [(0, &seats.0), (1, &seats.1)] {
        let engine: Vec<Action> = watch
            .ruleset
            .legal_actions(&watch.state)
            .into_iter()
            .filter(|action| action.player() == p(seat))
            .collect();
        let listed = watch
            .ruleset
            .observed_legal_actions(&watch.observer, &watch.state)
            .expect("the Legal Actions are listed");
        let translated: Vec<Action> = listed
            .iter()
            .map(|action| {
                watch
                    .ruleset
                    .translate_action(&watch.observer, action)
                    .expect("the Observed Action translates")
            })
            .collect();
        assert_eq!(translated, engine, "seat {seat}");
    }
}

#[test]
fn observed_answers_list_concealed_candidates_after_visible_ones_by_handle() {
    let mut seats = game();
    // Seat 0's units by ascending id: `low` and `middle` go face-down (the higher id first), `high`
    // face-up.
    let mut units: Vec<CardInstanceId> = seats
        .0
        .state
        .zone(p(0), &zone("hand"))
        .expect("the hand exists")
        .iter()
        .copied()
        .filter(|&card| {
            seats
                .0
                .state
                .card(card)
                .is_some_and(|card| matches!(card.definition().as_str(), "alpha" | "beta"))
        })
        .collect();
    units.sort();
    let [low, middle, _, high] = units[..] else {
        panic!("seat 0 holds four units");
    };
    both(&mut seats, &act(0, "set_down", &[middle]));
    both(&mut seats, &act(0, "set_down", &[low]));
    both(&mut seats, &act(0, "place", &[high]));
    both(&mut seats, &act(0, "end_turn", &[]));

    // Seat 1 plays the probe, whose Card Effect asks it for one of the opponent's units: a Card
    // Choice whose candidates are the two Concealed Cards and the Visible one.
    let probe = seats.1.in_hand(1, "probe");
    both(&mut seats, &act(1, "play_relic", &[probe]));
    let opponent = &seats.1;
    assert_eq!(opponent.state.deciding_player(), p(1));

    // The engine lists the candidates by ascending id.
    let answer = |card: CardInstanceId| Action::Answer {
        player: p(1),
        answer: tcg_engine::declarative::Answer::Card(card),
    };
    assert_eq!(
        opponent.ruleset.legal_actions(&opponent.state),
        [answer(low), answer(middle), answer(high)]
    );

    // The Observed Listing Order of the Answers: the Visible candidate, then the Concealed Cards by
    // handle, which is the order the Viewer saw them in (`middle` before `low`).
    let (h_low, h_middle, h_high) = (
        opponent.handle(low),
        opponent.handle(middle),
        opponent.handle(high),
    );
    assert!(h_middle < h_low, "the handles are in the order of sight");
    assert!(opponent.observed.concealed_card(h_low).is_some());
    assert!(opponent.observed.concealed_card(h_middle).is_some());
    assert!(opponent.observed.card(h_high).is_some());
    let observed_answer = |handle: ObservedCard| ObservedAction::Answer {
        player: p(1),
        answer: ObservedAnswer::Card(TakenArgument::Card(handle)),
    };
    assert_eq!(
        opponent
            .ruleset
            .observed_legal_actions(&opponent.observer, &opponent.state),
        Ok(vec![
            observed_answer(h_high),
            observed_answer(h_middle),
            observed_answer(h_low),
        ])
    );
}
