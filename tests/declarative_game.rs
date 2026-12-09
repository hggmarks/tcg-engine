//! Acceptance tests for ticket #21: the declarative Ruleset's GameState, `apply`, and Game creation,
//! built from code the way a code frontend would build them.
//!
//! The behavior on the real sample files (shuffle, draw, instance state, determinism) is tested in
//! the loader crate, in `crates/tcg-loader/tests/create_game.rs`.

mod common;

use common::{
    card, catalog_meta, creature_id, path, small_catalog, small_catalog_draft, small_definition,
    small_draft,
};
use tcg_engine::card_catalog::{CardCatalog, CardCatalogDraft, CardId};
use tcg_engine::content_hash::ContentHash;
use tcg_engine::deck_list::{DeckEntryDraft, DeckInputCardsDraft, DeckList, DeckListDraft};
use tcg_engine::declarative::{
    ApplyError, BoundCard, CardInstanceId, DeclarativeRuleset, Event, GameCreation,
    GameCreationError, GameState, StackItem, StackSource,
};
use tcg_engine::player::{PlayerId, PlayerOrder};
use tcg_engine::random::{RandomState, Seed};
use tcg_engine::ruleset::Ruleset;
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, Face, FieldType, FieldTypeDraft, FieldValue,
    InitializerDraft, InstanceStateDraft, MetaDraft, ParamName, PhaseId, RulesetDefinition,
    RulesetDraft, SetupCountDraft, SetupStepDraft, StateName, ZoneId,
};
use tcg_engine::runtime::Runtime;
use tcg_engine::turn::TurnNumber;

// ---- builders

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

fn instance(id: u32) -> CardInstanceId {
    CardInstanceId(id)
}

fn entry(card: &str, count: u32) -> DeckEntryDraft {
    DeckEntryDraft {
        card: card.to_string(),
        count,
    }
}

fn provided(input: &str, cards: Vec<DeckEntryDraft>) -> DeckInputCardsDraft {
    DeckInputCardsDraft {
        input: input.to_string(),
        cards,
    }
}

/// 50 creatures: `creature_01` to `creature_12` four times each, then `last` twice.
fn main_deck(last: &str) -> DeckInputCardsDraft {
    let mut cards: Vec<DeckEntryDraft> = (1..=12).map(|n| entry(&creature_id(n), 4)).collect();
    cards.push(entry(last, 2));
    provided("main_deck", cards)
}

fn deck_draft(leader: &str, last_creature: &str) -> DeckListDraft {
    DeckListDraft {
        inputs: vec![
            provided("leader", vec![entry(leader, 1)]),
            main_deck(last_creature),
            provided("mana_deck", vec![entry("mana", 10)]),
        ],
    }
}

/// A legal deck for the code-built Small Ruleset.
fn deck(leader: &str) -> DeckList {
    DeckList::validate(
        &small_definition(),
        &small_catalog(),
        deck_draft(leader, &creature_id(13)),
    )
    .expect("a legal deck")
}

/// One deck per seat: seat 0 plays `hero`, seat 1 plays `second_hero`.
fn decks() -> Vec<DeckList> {
    vec![deck("hero"), deck("second_hero")]
}

fn ruleset() -> DeclarativeRuleset {
    DeclarativeRuleset::new(small_definition(), small_catalog())
}

fn create() -> GameCreation {
    ruleset()
        .create_game(&decks(), Seed(1))
        .expect("the sample decks create a game")
}

fn creation_error(ruleset: &DeclarativeRuleset, decks: &[DeckList]) -> GameCreationError {
    match ruleset.create_game(decks, Seed(1)) {
        Err(error) => error,
        Ok(_) => panic!("expected Game creation to fail"),
    }
}

/// A ruleset whose draft is the code-built Small Ruleset changed by `edit`, with the code-built
/// catalog (which only needs the same id and version).
fn ruleset_from(edit: impl FnOnce(&mut RulesetDraft)) -> DeclarativeRuleset {
    let mut draft = small_draft();
    edit(&mut draft);
    let definition = RulesetDefinition::validate(draft).expect("a valid edited draft");
    DeclarativeRuleset::new(definition, small_catalog())
}

fn some_card(card: u32, owner: u32, zone_id: &str) -> Event {
    Event::CardCreated {
        card: instance(card),
        owner: p(owner),
        definition: CardId::new(creature_id(1)),
        zone: zone(zone_id),
        state: vec![(StateName::new("tapped"), FieldValue::Bool(false))],
    }
}

fn moved(card: u32, player: u32, from: &str, to: &str) -> Event {
    Event::CardMoved {
        card: instance(card),
        player: p(player),
        from: zone(from),
        to: zone(to),
    }
}

fn shuffled(player: u32, zone_id: &str, order: &[u32]) -> Event {
    Event::ZoneShuffled {
        player: p(player),
        zone: zone(zone_id),
        order: order.iter().copied().map(instance).collect(),
        random_state: RandomState::from_seed(Seed(3)),
    }
}

/// The empty state with `events` applied, each of which must be accepted.
fn state_after(events: &[Event]) -> GameState {
    let mut state = create().empty;
    for event in events {
        state.apply(event).expect("the event is accepted");
    }
    state
}

fn cards_in(state: &GameState, player: u32, zone_id: &str) -> Vec<CardInstanceId> {
    state
        .zone(p(player), &zone(zone_id))
        .expect("the zone exists")
        .to_vec()
}

fn ids(values: &[u32]) -> Vec<CardInstanceId> {
    values.iter().copied().map(instance).collect()
}

/// Asserts that applying `event` fails with `expected` and leaves the state as it was.
fn assert_rejected_atomically(mut state: GameState, event: &Event, expected: ApplyError) {
    let before = state.clone();
    assert_eq!(state.apply(event), Err(expected));
    assert_eq!(
        state, before,
        "a rejected Event must leave the state intact"
    );
}

// ---- the GameState: Players, Active Player, zones

#[test]
fn players_are_ordered_by_seat() {
    let creation = create();
    let seats = [p(0), p(1)];
    assert_eq!(creation.empty.player_order().players(), seats);
    assert_eq!(creation.opening.state.player_order().players(), seats);

    // `by_seat` is the order the engine builds for any Player Count.
    let count = small_definition().parameters().player_count();
    assert_eq!(PlayerOrder::by_seat(count).players(), seats);
}

#[test]
fn active_player_is_the_starting_player() {
    // The sample has `starting_player: 0`.
    assert_eq!(create().opening.state.active_player(), p(0));
    assert_eq!(create().empty.active_player(), p(0));

    // A ruleset that starts at seat 1.
    let ruleset = ruleset_from(|draft| draft.parameters.starting_player = 1);
    let creation = ruleset
        .create_game(&decks(), Seed(1))
        .expect("the decks create a game");
    assert_eq!(creation.empty.active_player(), p(1));
    assert_eq!(creation.opening.state.active_player(), p(1));
}

#[test]
fn each_player_has_every_zone_of_the_ruleset_definition() {
    let definition = small_definition();
    let declared: Vec<&ZoneId> = definition.zones().iter().map(|zone| zone.id()).collect();
    let creation = create();
    for seat in [p(0), p(1)] {
        let held: Vec<&ZoneId> = creation
            .empty
            .zones(seat)
            .expect("the seat has zones")
            .iter()
            .map(|zone_cards| zone_cards.zone())
            .collect();
        assert_eq!(held, declared, "zones of {seat:?}, in declared order");
        assert!(creation.empty.zone(seat, &zone("trash")).is_some());
        assert!(creation.empty.zone(seat, &zone("nowhere")).is_none());
    }
    assert!(creation.empty.zones(p(2)).is_none());
    assert!(creation.empty.zone(p(2), &zone("deck")).is_none());
}

// ---- apply

#[test]
fn apply_places_cards_on_top_and_moves_a_card_from_anywhere_in_its_zone() {
    // The top of a Zone is the end of its list.
    let state = state_after(&[
        some_card(0, 0, "deck"),
        some_card(1, 0, "deck"),
        some_card(2, 0, "deck"),
        some_card(3, 1, "deck"),
    ]);
    assert_eq!(cards_in(&state, 0, "deck"), ids(&[0, 1, 2]));
    assert_eq!(cards_in(&state, 1, "deck"), ids(&[3]));
    assert_eq!(state.cards().len(), 4);
    assert_eq!(state.card(instance(2)).map(|card| card.owner()), Some(p(0)));

    // The middle card moves; the others keep their order; it lands on top of the destination.
    let state = state_after(&[
        some_card(0, 0, "deck"),
        some_card(1, 0, "deck"),
        some_card(2, 0, "deck"),
        moved(1, 0, "deck", "hand"),
        moved(2, 0, "deck", "hand"),
    ]);
    assert_eq!(cards_in(&state, 0, "deck"), ids(&[0]));
    assert_eq!(cards_in(&state, 0, "hand"), ids(&[1, 2]));
}

#[test]
fn apply_zone_shuffled_replaces_the_order_and_the_random_state() {
    let mut state = state_after(&[
        some_card(0, 0, "deck"),
        some_card(1, 0, "deck"),
        some_card(2, 0, "deck"),
    ]);
    let event = shuffled(0, "deck", &[2, 0, 1]);
    state.apply(&event).expect("a permutation is accepted");
    assert_eq!(cards_in(&state, 0, "deck"), ids(&[2, 0, 1]));
    assert_eq!(state.random_state(), &RandomState::from_seed(Seed(3)));

    // A zone of one card is a valid Event too.
    let mut state = state_after(&[some_card(0, 0, "deck")]);
    state
        .apply(&shuffled(0, "deck", &[0]))
        .expect("a one-card zone shuffles");
    assert_eq!(cards_in(&state, 0, "deck"), ids(&[0]));
    assert_eq!(state.random_state(), &RandomState::from_seed(Seed(3)));

    // So is an empty zone.
    let mut state = create().empty;
    assert_ne!(state.random_state(), &RandomState::from_seed(Seed(3)));
    state
        .apply(&shuffled(1, "deck", &[]))
        .expect("an empty zone shuffles");
    assert_eq!(cards_in(&state, 1, "deck"), ids(&[]));
    assert_eq!(state.random_state(), &RandomState::from_seed(Seed(3)));
}

#[test]
fn apply_trace_folds_events_over_a_clone_and_leaves_the_original_untouched() {
    let empty = create().empty;
    let before = empty.clone();
    let events = [some_card(0, 0, "deck"), moved(0, 0, "deck", "hand")];
    let next = empty.apply_trace(&events).expect("the trace applies");
    assert_eq!(empty, before);
    assert_eq!(cards_in(&next, 0, "hand"), ids(&[0]));

    // The first rejected Event ends the fold with its error.
    let events = [some_card(0, 0, "deck"), some_card(5, 0, "deck")];
    assert_eq!(
        empty.apply_trace(&events),
        Err(ApplyError::CardIdOutOfSequence { found: instance(5) })
    );
    assert_eq!(empty, before);
}

#[test]
fn apply_rejects_unknown_player() {
    let state = state_after(&[some_card(0, 0, "deck")]);
    let unknown = ApplyError::UnknownPlayer { player: p(9) };
    assert_rejected_atomically(state.clone(), &some_card(1, 9, "deck"), unknown.clone());
    assert_rejected_atomically(state.clone(), &moved(0, 9, "deck", "hand"), unknown.clone());
    assert_rejected_atomically(state, &shuffled(9, "deck", &[0]), unknown);
}

#[test]
fn apply_rejects_unknown_zone() {
    let state = state_after(&[some_card(0, 0, "deck")]);
    let unknown = |zone_id: &str| ApplyError::UnknownZone {
        player: p(0),
        zone: zone(zone_id),
    };
    assert_rejected_atomically(
        state.clone(),
        &some_card(1, 0, "nowhere"),
        unknown("nowhere"),
    );
    // The destination is unknown, though the card is where the Event says: nothing moves.
    assert_rejected_atomically(
        state.clone(),
        &moved(0, 0, "deck", "nowhere"),
        unknown("nowhere"),
    );
    assert_rejected_atomically(
        state.clone(),
        &moved(0, 0, "nowhere", "hand"),
        unknown("nowhere"),
    );
    assert_rejected_atomically(state, &shuffled(0, "nowhere", &[0]), unknown("nowhere"));
}

#[test]
fn apply_rejects_card_id_out_of_sequence() {
    // Ids are dense from 0, in creation order.
    let empty = create().empty;
    assert_rejected_atomically(
        empty,
        &some_card(5, 0, "deck"),
        ApplyError::CardIdOutOfSequence { found: instance(5) },
    );
    let one = state_after(&[some_card(0, 0, "deck")]);
    assert_rejected_atomically(
        one.clone(),
        &some_card(0, 0, "deck"),
        ApplyError::CardIdOutOfSequence { found: instance(0) },
    );
    assert_rejected_atomically(
        one,
        &some_card(2, 0, "deck"),
        ApplyError::CardIdOutOfSequence { found: instance(2) },
    );
}

#[test]
fn apply_rejects_card_not_in_zone() {
    let state = state_after(&[some_card(0, 0, "deck"), some_card(1, 1, "deck")]);
    let not_in = |card: u32, player: u32, zone_id: &str| ApplyError::CardNotInZone {
        card: instance(card),
        player: p(player),
        zone: zone(zone_id),
    };
    // The card is in another zone of the Player.
    assert_rejected_atomically(
        state.clone(),
        &moved(0, 0, "hand", "field"),
        not_in(0, 0, "hand"),
    );
    // The card does not exist.
    assert_rejected_atomically(
        state.clone(),
        &moved(7, 0, "deck", "hand"),
        not_in(7, 0, "deck"),
    );
    // The card belongs to another Player's zone.
    assert_rejected_atomically(state, &moved(1, 0, "deck", "hand"), not_in(1, 0, "deck"));
}

#[test]
fn apply_rejects_not_a_permutation() {
    let state = state_after(&[
        some_card(0, 0, "deck"),
        some_card(1, 0, "deck"),
        some_card(2, 0, "deck"),
        some_card(3, 1, "deck"),
    ]);
    let not_a_permutation = ApplyError::NotAPermutation {
        player: p(0),
        zone: zone("deck"),
    };
    for order in [
        &[0, 1][..],       // a card is missing
        &[0, 1, 1][..],    // a card is repeated
        &[0, 1, 5][..],    // a card is not in the zone
        &[0, 1, 2, 2][..], // a card too many
        &[0, 1, 3][..],    // a card of another Player's zone
        &[][..],           // nothing
    ] {
        assert_rejected_atomically(
            state.clone(),
            &shuffled(0, "deck", order),
            not_a_permutation.clone(),
        );
    }
}

// ---- apply: the Events of the Turn cycle (ticket #22)

fn turn_began(player: u32, turn: u32) -> Event {
    Event::TurnBegan {
        player: p(player),
        turn: TurnNumber::new(turn).expect("a Turn Number is at least 1"),
    }
}

fn phase_began(id: &str) -> Event {
    Event::PhaseBegan {
        phase: PhaseId::new(id),
    }
}

fn card_state_changed(card: u32, state: &str, value: FieldValue) -> Event {
    Event::CardStateChanged {
        card: instance(card),
        state: StateName::new(state),
        value,
    }
}

fn draw_from_empty(player: u32, zone_id: &str) -> Event {
    Event::DrawFromEmptyZone {
        player: p(player),
        zone: zone(zone_id),
    }
}

#[test]
fn the_empty_game_state_has_no_turn_in_progress() {
    let empty = create().empty;
    assert_eq!(empty.turn_number(), None);
    assert_eq!(empty.phase(), None);
}

#[test]
fn apply_turn_began_sets_the_active_player_and_turn_number_and_clears_the_phase() {
    let mut state = create().empty;
    // Turn Numbers are not sequence-checked by `apply`: the next Turn Number is the Ruleset's
    // business, so a trace can start anywhere.
    state
        .apply(&turn_began(1, 7))
        .expect("a Turn begins for a Player of the Game");
    assert_eq!(state.active_player(), p(1));
    assert_eq!(state.turn_number(), TurnNumber::new(7));
    assert_eq!(state.phase(), None);

    state
        .apply(&phase_began("main"))
        .expect("a phase begins during a Turn");
    assert_eq!(state.phase(), Some(&PhaseId::new("main")));
    state
        .apply(&phase_began("end"))
        .expect("another phase begins");
    assert_eq!(state.phase(), Some(&PhaseId::new("end")));

    // A new Turn clears the phase.
    state
        .apply(&turn_began(0, 8))
        .expect("the next Turn begins");
    assert_eq!(state.active_player(), p(0));
    assert_eq!(state.turn_number(), TurnNumber::new(8));
    assert_eq!(state.phase(), None);
}

#[test]
fn apply_rejects_turn_began_for_an_unknown_player() {
    assert_rejected_atomically(
        create().empty,
        &turn_began(9, 1),
        ApplyError::UnknownPlayer { player: p(9) },
    );
}

#[test]
fn apply_rejects_phase_began_without_a_turn_in_progress() {
    assert_rejected_atomically(
        create().empty,
        &phase_began("start"),
        ApplyError::NoTurnInProgress,
    );
}

#[test]
fn apply_card_state_changed_sets_the_value_of_one_state() {
    let mut state = state_after(&[some_card(0, 0, "deck"), some_card(1, 0, "deck")]);
    let tapped = StateName::new("tapped");
    state
        .apply(&card_state_changed(0, "tapped", FieldValue::Bool(true)))
        .expect("the card has the state");
    assert_eq!(
        state
            .card(instance(0))
            .and_then(|card| card.state_value(&tapped)),
        Some(&FieldValue::Bool(true))
    );
    assert_eq!(
        state
            .card(instance(1))
            .and_then(|card| card.state_value(&tapped)),
        Some(&FieldValue::Bool(false)),
        "only the named card changes"
    );
}

#[test]
fn a_card_state_changed_in_a_clone_leaves_the_original_game_state_unchanged() {
    // The clone shares the instance state of every card (ADR-0021), and an Event copies what it
    // changes first: the original GameState stays equal to its copy from before the Event, and
    // the cards that did not change are not affected either (ADR-0002).
    let original = state_after(&[some_card(0, 0, "deck"), some_card(1, 0, "deck")]);
    let before = original.clone();
    let tapped = StateName::new("tapped");
    let mut changed = original.clone();
    changed
        .apply(&card_state_changed(0, "tapped", FieldValue::Bool(true)))
        .expect("the card has the state");
    assert_eq!(original, before, "the original is unchanged");
    assert_eq!(
        original
            .card(instance(0))
            .and_then(|card| card.state_value(&tapped)),
        Some(&FieldValue::Bool(false))
    );
    assert_eq!(
        changed
            .card(instance(0))
            .and_then(|card| card.state_value(&tapped)),
        Some(&FieldValue::Bool(true))
    );
    assert_ne!(changed, original);

    // A change in the original does not reach the clone either.
    let mut original = original;
    original
        .apply(&card_state_changed(1, "tapped", FieldValue::Bool(true)))
        .expect("the card has the state");
    assert_eq!(
        before
            .card(instance(1))
            .and_then(|card| card.state_value(&tapped)),
        Some(&FieldValue::Bool(false))
    );
}

#[test]
fn apply_rejects_card_state_changed_for_an_unknown_card() {
    assert_rejected_atomically(
        state_after(&[some_card(0, 0, "deck")]),
        &card_state_changed(7, "tapped", FieldValue::Bool(true)),
        ApplyError::UnknownCard { card: instance(7) },
    );
}

#[test]
fn apply_rejects_card_state_changed_for_a_state_the_card_does_not_have() {
    assert_rejected_atomically(
        state_after(&[some_card(0, 0, "deck")]),
        &card_state_changed(0, "recently_played", FieldValue::Bool(true)),
        ApplyError::UnknownState {
            card: instance(0),
            state: StateName::new("recently_played"),
        },
    );
}

#[test]
fn apply_rejects_card_state_changed_with_a_value_of_another_type() {
    assert_rejected_atomically(
        state_after(&[some_card(0, 0, "deck")]),
        &card_state_changed(0, "tapped", FieldValue::Int(1)),
        ApplyError::StateTypeMismatch {
            card: instance(0),
            state: StateName::new("tapped"),
            expected: FieldType::Bool,
            found: FieldType::Int,
        },
    );
}

#[test]
fn apply_draw_from_empty_zone_is_a_fact_that_changes_nothing() {
    let mut state = state_after(&[some_card(0, 0, "deck")]);
    let before = state.clone();
    state
        .apply(&draw_from_empty(0, "hand"))
        .expect("the hand is empty");
    assert_eq!(state, before);
}

#[test]
fn apply_rejects_draw_from_empty_zone_for_a_zone_that_is_not_empty() {
    assert_rejected_atomically(
        state_after(&[some_card(0, 0, "deck")]),
        &draw_from_empty(0, "deck"),
        ApplyError::ZoneNotEmpty {
            player: p(0),
            zone: zone("deck"),
        },
    );
}

#[test]
fn apply_rejects_draw_from_empty_zone_for_an_unknown_player_or_zone() {
    let state = create().empty;
    assert_rejected_atomically(
        state.clone(),
        &draw_from_empty(9, "deck"),
        ApplyError::UnknownPlayer { player: p(9) },
    );
    assert_rejected_atomically(
        state,
        &draw_from_empty(0, "nowhere"),
        ApplyError::UnknownZone {
            player: p(0),
            zone: zone("nowhere"),
        },
    );
}

// ---- Game creation: errors, in the documented order

/// A catalog validated against a definition whose id is `id` and version `version`, with the cards
/// of the code-built catalog. Returns it with that definition.
fn catalog_for(id: &str, version: u32) -> (CardCatalog, RulesetDefinition) {
    let mut draft = small_draft();
    draft.meta = MetaDraft {
        id: id.to_string(),
        version,
        content_hash: ContentHash::from_bytes([0; 32]),
    };
    let definition = RulesetDefinition::validate(draft).expect("a valid draft");
    let catalog = CardCatalog::validate(
        &definition,
        CardCatalogDraft {
            meta: catalog_meta(id, version),
            cards: small_catalog_draft().cards,
        },
    )
    .expect("a valid catalog");
    (catalog, definition)
}

#[test]
fn game_creation_rejects_catalog_for_another_ruleset() {
    // The error names the ruleset and version the catalog was written for.
    let (catalog, other) = catalog_for("other", 1);
    let ruleset = DeclarativeRuleset::new(small_definition(), catalog);
    assert_eq!(
        creation_error(&ruleset, &decks()),
        GameCreationError::CatalogForAnotherRuleset {
            ruleset: other.meta().id().clone(),
            ruleset_version: other.meta().version(),
        }
    );

    let (catalog, newer) = catalog_for("small", 2);
    let ruleset = DeclarativeRuleset::new(small_definition(), catalog);
    assert_eq!(
        creation_error(&ruleset, &decks()),
        GameCreationError::CatalogForAnotherRuleset {
            ruleset: newer.meta().id().clone(),
            ruleset_version: newer.meta().version(),
        }
    );

    // It is checked first: the wrong number of decks does not hide it.
    let (catalog, other) = catalog_for("other", 1);
    let ruleset = DeclarativeRuleset::new(small_definition(), catalog);
    assert_eq!(
        creation_error(&ruleset, &[]),
        GameCreationError::CatalogForAnotherRuleset {
            ruleset: other.meta().id().clone(),
            ruleset_version: other.meta().version(),
        }
    );
}

#[test]
fn game_creation_rejects_wrong_deck_count() {
    let ruleset = ruleset();
    for given in [vec![], vec![deck("hero")], {
        let mut three = decks();
        three.push(deck("hero"));
        three
    }] {
        assert_eq!(
            creation_error(&ruleset, &given),
            GameCreationError::WrongDeckCount {
                players: 2,
                decks: given.len(),
            }
        );
    }
}

#[test]
fn game_creation_rejects_deck_list_mismatch() {
    let ruleset = ruleset();

    // A deck validated against a ruleset that declares fewer inputs.
    let mut draft = small_draft();
    draft.inputs.truncate(2);
    draft.setup.clear();
    let fewer = RulesetDefinition::validate(draft).expect("a valid draft");
    let catalog = CardCatalog::validate(&fewer, small_catalog_draft()).expect("a valid catalog");
    let short_deck = DeckList::validate(
        &fewer,
        &catalog,
        DeckListDraft {
            inputs: vec![
                provided("leader", vec![entry("second_hero", 1)]),
                main_deck(&creature_id(13)),
            ],
        },
    )
    .expect("a legal deck for the smaller ruleset");
    assert_eq!(
        creation_error(&ruleset, &[deck("hero"), short_deck]),
        GameCreationError::DeckListMismatch { player: p(1) }
    );

    // A deck validated against a ruleset that declares the same inputs in another order.
    let mut draft = small_draft();
    draft.inputs.reverse();
    draft.setup.clear();
    let reversed = RulesetDefinition::validate(draft).expect("a valid draft");
    let catalog = CardCatalog::validate(&reversed, small_catalog_draft()).expect("a catalog");
    let reordered = DeckList::validate(&reversed, &catalog, deck_draft("hero", &creature_id(13)))
        .expect("a legal deck for the reordered ruleset");
    assert_eq!(
        creation_error(&ruleset, &[reordered, deck("second_hero")]),
        GameCreationError::DeckListMismatch { player: p(0) }
    );

    // A deck that lists a card the ruleset's catalog does not have.
    let mut extended = small_catalog_draft();
    extended.cards.push(card(
        "creature_99",
        "creature",
        vec![
            ("name", FieldValue::Text("Creature 99".to_string())),
            ("cost", FieldValue::Int(1)),
            ("power", FieldValue::Int(1)),
        ],
    ));
    let extended = CardCatalog::validate(&small_definition(), extended).expect("a catalog");
    let unknown_card = DeckList::validate(
        &small_definition(),
        &extended,
        deck_draft("hero", "creature_99"),
    )
    .expect("a legal deck for the extended catalog");
    assert_eq!(
        creation_error(&ruleset, &[unknown_card, deck("second_hero")]),
        GameCreationError::DeckListMismatch { player: p(0) }
    );
}

#[test]
fn game_creation_rejects_card_that_does_not_fit_definition() {
    // The definition's leader card type has `health` instead of `life`, so `hero` (a catalog card
    // with `life`) has no value for the field that `current_life` copies.
    let mut draft = small_draft();
    draft.card_types[0].fields[2].name = "health".to_string();
    draft.card_types[0].instance_state.push(InstanceStateDraft {
        name: "current_life".to_string(),
        state_type: FieldTypeDraft::Int,
        init: InitializerDraft::FromField("health".to_string()),
    });
    let definition = RulesetDefinition::validate(draft).expect("a valid draft");
    let ruleset = DeclarativeRuleset::new(definition, small_catalog());
    assert_eq!(
        creation_error(&ruleset, &decks()),
        GameCreationError::CardDoesNotFitDefinition {
            card: CardId::new("hero")
        }
    );

    // The definition has no card type named like the card's.
    let mut draft = small_draft();
    draft.card_types[0].id = "champion".to_string();
    draft.inputs[0].card_types = vec!["champion".to_string()];
    let definition = RulesetDefinition::validate(draft).expect("a valid draft");
    let ruleset = DeclarativeRuleset::new(definition, small_catalog());
    assert_eq!(
        creation_error(&ruleset, &decks()),
        GameCreationError::CardDoesNotFitDefinition {
            card: CardId::new("hero")
        }
    );
}

#[test]
fn setup_draw_from_an_empty_zone_fails_game_creation() {
    let draw = |from: &str, to: &str, count: u32| SetupStepDraft::Draw {
        player: "each".to_string(),
        from: from.to_string(),
        to: to.to_string(),
        count: SetupCountDraft::Fixed(count),
    };

    // The trash starts empty and is ordered (a setup draw needs an ordered source, ADR-0013); the
    // step index counts every step, shuffles included.
    let ruleset = ruleset_from(|draft| {
        draft.setup = vec![
            SetupStepDraft::Shuffle {
                player: "each".to_string(),
                zone: "deck".to_string(),
            },
            draw("trash", "deck", 1),
        ];
    });
    assert_eq!(
        creation_error(&ruleset, &decks()),
        GameCreationError::SetupDrawFromEmptyZone {
            step: 1,
            player: p(0),
            zone: zone("trash"),
        }
    );

    // The Leader Zone, made ordered here, has one card: the second draw of the step finds it empty.
    let ruleset = ruleset_from(|draft| {
        draft.zones[6].ordered = true;
        draft.setup = vec![draw("leader_zone", "hand", 2)];
    });
    assert_eq!(
        creation_error(&ruleset, &decks()),
        GameCreationError::SetupDrawFromEmptyZone {
            step: 0,
            player: p(0),
            zone: zone("leader_zone"),
        }
    );
}

#[test]
fn card_instance_state_copies_literal_initializers() {
    // Non-default literals, declared in a schema order that is not alphabetical.
    let literal = |name: &str, state_type: FieldTypeDraft, value: FieldValue| InstanceStateDraft {
        name: name.to_string(),
        state_type,
        init: InitializerDraft::Literal(value),
    };
    let ruleset = ruleset_from(|draft| {
        draft.card_types[1].instance_state = vec![
            literal("charges", FieldTypeDraft::Int, FieldValue::Int(3)),
            literal("ready", FieldTypeDraft::Bool, FieldValue::Bool(true)),
            literal(
                "mood",
                FieldTypeDraft::Text,
                FieldValue::Text("calm".to_string()),
            ),
            literal("debt", FieldTypeDraft::Int, FieldValue::Int(-2)),
        ];
    });
    let creation = ruleset
        .create_game(&decks(), Seed(1))
        .expect("the decks create a game");
    let expected = vec![
        (StateName::new("charges"), FieldValue::Int(3)),
        (StateName::new("ready"), FieldValue::Bool(true)),
        (StateName::new("mood"), FieldValue::Text("calm".to_string())),
        (StateName::new("debt"), FieldValue::Int(-2)),
    ];
    // Every creature instance has exactly those values; the Leader and mana keep theirs.
    let creatures: Vec<_> = creation
        .opening
        .state
        .cards()
        .iter()
        .filter(|card| card.definition().as_str().starts_with("creature_"))
        .collect();
    assert_eq!(creatures.len(), 100);
    for card in creatures {
        assert_eq!(card.state(), expected.as_slice());
    }
    let mana = creation
        .opening
        .state
        .cards()
        .iter()
        .find(|card| card.definition().as_str() == "mana")
        .expect("a mana card exists");
    assert_eq!(
        mana.state(),
        [(StateName::new("tapped"), FieldValue::Bool(false))]
    );
}

#[test]
fn game_creation_without_setup_only_creates_cards() {
    let ruleset = ruleset_from(|draft| draft.setup.clear());
    let creation = ruleset
        .create_game(&decks(), Seed(1))
        .expect("the decks create a game");
    let events = creation.opening.trace.events();
    assert_eq!(events.len(), 122);
    assert!(events
        .iter()
        .all(|event| matches!(event, Event::CardCreated { .. })));
    // Nothing was shuffled, so the Random State is still the one of the Seed.
    assert_eq!(
        creation.opening.state.random_state(),
        &RandomState::from_seed(Seed(1))
    );
    assert_eq!(
        cards_in(&creation.opening.state, 0, "deck").len(),
        50,
        "the deck is whole and in creation order"
    );
}

#[test]
fn a_ruleset_definition_with_a_bad_setup_never_reaches_game_creation() {
    // `DeclarativeRuleset::new` takes a validated definition, so its setup was already checked.
    let mut draft = small_draft();
    draft.setup = vec![SetupStepDraft::Draw {
        player: "each".to_string(),
        from: "deck".to_string(),
        to: "hand".to_string(),
        count: SetupCountDraft::Fixed(0),
    }];
    assert_eq!(
        RulesetDefinition::validate(draft),
        Err(DefinitionError {
            path: path().key("setup").index(0).key("draw").key("count"),
            kind: DefinitionErrorKind::InvalidCount,
        })
    );
}

// ---- a card's Face (ticket #111, ADR-0047)
//
// Every card is created face-up. `CardMoved` lands its card face-up; `CardMovedFaceDown` moves a card
// face-down atomically; `CardTurned` turns it in place. A Face changes only through these Events.

fn moved_face_down(card: u32, player: u32, from: &str, to: &str) -> Event {
    Event::CardMovedFaceDown {
        card: instance(card),
        player: p(player),
        from: zone(from),
        to: zone(to),
    }
}

fn turned(card: u32, face: Face) -> Event {
    Event::CardTurned {
        card: instance(card),
        face,
    }
}

fn face_of(state: &GameState, card: u32) -> Face {
    state.card(instance(card)).expect("the card exists").face()
}

#[test]
fn every_card_is_created_face_up() {
    let creation = create();
    assert!(!creation.opening.state.cards().is_empty());
    assert!(creation
        .opening
        .state
        .cards()
        .iter()
        .all(|card| card.face() == Face::Up));

    let state = state_after(&[some_card(0, 0, "deck"), some_card(1, 1, "hand")]);
    assert_eq!(face_of(&state, 0), Face::Up);
    assert_eq!(face_of(&state, 1), Face::Up);
}

#[test]
fn card_moved_face_down_moves_the_card_face_down_atomically() {
    let state = state_after(&[
        some_card(0, 0, "hand"),
        some_card(1, 0, "hand"),
        some_card(2, 0, "field"),
        moved_face_down(1, 0, "hand", "field"),
    ]);
    // The card left `hand` and is on top of `field`, and its Face is down, in one Event.
    assert_eq!(cards_in(&state, 0, "hand"), ids(&[0]));
    assert_eq!(cards_in(&state, 0, "field"), ids(&[2, 1]));
    assert_eq!(face_of(&state, 1), Face::Down);
    assert_eq!(face_of(&state, 0), Face::Up);
    assert_eq!(face_of(&state, 2), Face::Up);

    // The other Player's zones are untouched.
    assert_eq!(cards_in(&state, 1, "field"), Vec::<CardInstanceId>::new());

    // A face-down card moved face-down again stays down and goes on top.
    let again = state
        .apply_trace(&[moved_face_down(1, 0, "field", "trash")])
        .expect("the Event applies");
    assert_eq!(cards_in(&again, 0, "trash"), ids(&[1]));
    assert_eq!(face_of(&again, 1), Face::Down);

    // Rejections are those of `CardMoved`, and leave the state equal to its copy.
    let not_in = |card: u32, player: u32, zone_id: &str| ApplyError::CardNotInZone {
        card: instance(card),
        player: p(player),
        zone: zone(zone_id),
    };
    assert_rejected_atomically(
        state.clone(),
        &moved_face_down(0, 0, "field", "trash"),
        not_in(0, 0, "field"),
    );
    assert_rejected_atomically(
        state.clone(),
        &moved_face_down(9, 0, "hand", "field"),
        not_in(9, 0, "hand"),
    );
    assert_rejected_atomically(
        state.clone(),
        &moved_face_down(0, 0, "hand", "nowhere"),
        ApplyError::UnknownZone {
            player: p(0),
            zone: zone("nowhere"),
        },
    );
    assert_rejected_atomically(
        state.clone(),
        &moved_face_down(0, 7, "hand", "field"),
        ApplyError::UnknownPlayer { player: p(7) },
    );
    // The card keeps its Face in a rejected move, too: the card of the first rejection is face-up.
    assert_eq!(face_of(&state, 0), Face::Up);
}

#[test]
fn card_moved_lands_a_face_down_card_face_up() {
    let state = state_after(&[
        some_card(0, 0, "hand"),
        moved_face_down(0, 0, "hand", "field"),
    ]);
    assert_eq!(face_of(&state, 0), Face::Down);

    // `CardMoved` is unchanged and lands its card face-up, wherever it goes.
    let landed = state
        .apply_trace(&[moved(0, 0, "field", "trash")])
        .expect("the Event applies");
    assert_eq!(cards_in(&landed, 0, "trash"), ids(&[0]));
    assert_eq!(face_of(&landed, 0), Face::Up);

    // Even a move within the zone the card is in turns it face-up.
    let same_zone = state
        .apply_trace(&[moved(0, 0, "field", "field")])
        .expect("the Event applies");
    assert_eq!(cards_in(&same_zone, 0, "field"), ids(&[0]));
    assert_eq!(face_of(&same_zone, 0), Face::Up);

    // A rejected `CardMoved` leaves the Face as it was.
    assert_rejected_atomically(
        state.clone(),
        &moved(0, 0, "hand", "field"),
        ApplyError::CardNotInZone {
            card: instance(0),
            player: p(0),
            zone: zone("hand"),
        },
    );
    assert_eq!(face_of(&state, 0), Face::Down);
}

#[test]
fn card_turned_turns_a_card_in_place() {
    let down = state_after(&[
        some_card(0, 0, "hand"),
        some_card(1, 0, "hand"),
        moved_face_down(0, 0, "hand", "field"),
        moved(1, 0, "hand", "field"),
    ]);
    assert_eq!(cards_in(&down, 0, "field"), ids(&[0, 1]));

    // Turning up changes the Face and nothing else: the zones keep their cards and their order.
    let up = down
        .apply_trace(&[turned(0, Face::Up)])
        .expect("the Event applies");
    assert_eq!(face_of(&up, 0), Face::Up);
    assert_eq!(cards_in(&up, 0, "field"), ids(&[0, 1]));
    assert_eq!(cards_in(&up, 0, "hand"), Vec::<CardInstanceId>::new());
    assert_eq!(up.cards().len(), down.cards().len());
    assert_eq!(face_of(&up, 1), Face::Up);

    // And down again.
    let again = up
        .apply_trace(&[turned(1, Face::Down)])
        .expect("the Event applies");
    assert_eq!(face_of(&again, 1), Face::Down);
    assert_eq!(cards_in(&again, 0, "field"), ids(&[0, 1]));

    // A turn to the Face the card already has is accepted and changes nothing (the Ruleset emits
    // `CardTurned` only for a Face that changes).
    assert_eq!(
        down.apply_trace(&[turned(0, Face::Down)]).as_ref(),
        Ok(&down)
    );

    // A card that does not exist is rejected, and the state equals its copy.
    assert_rejected_atomically(
        down.clone(),
        &turned(9, Face::Up),
        ApplyError::UnknownCard { card: instance(9) },
    );
}

#[test]
fn card_moved_face_down_makes_a_stack_item_that_bound_the_card_fizzle() {
    let item = |left: bool| StackItem {
        controller: p(0),
        source: StackSource::Action(ActionId::new("attack")),
        bound: vec![BoundCard {
            param: ParamName::new("target"),
            card: instance(0),
            zone: zone("field"),
            left,
        }],
    };
    let pushed = state_after(&[
        some_card(0, 0, "field"),
        some_card(1, 0, "field"),
        Event::ItemPushed { item: item(false) },
    ]);
    assert!(!pushed.stack()[0].fizzles());

    // A `CardTurned` is not a move: the card is still where the item bound it.
    let turned_down = pushed
        .apply_trace(&[turned(0, Face::Down)])
        .expect("the Event applies");
    assert!(!turned_down.stack()[0].fizzles());

    // A `CardMovedFaceDown` is a move, as `CardMoved` is: the card left its zone, and the item
    // Fizzles.
    let moved_down = pushed
        .apply_trace(&[moved_face_down(0, 0, "field", "trash")])
        .expect("the Event applies");
    assert_eq!(moved_down.stack(), [item(true)]);
    assert!(moved_down.stack()[0].fizzles());

    // A card the item did not bind moving face-down changes no item.
    let other = pushed
        .apply_trace(&[moved_face_down(1, 0, "field", "trash")])
        .expect("the Event applies");
    assert!(!other.stack()[0].fizzles());
}

// ---- the seam

/// Accepts any Runtime over a Ruleset with the declarative GameState and Event types.
fn declarative_parts<R: Ruleset<State = GameState, Event = Event>>(_runtime: &Runtime<R>) {}

#[test]
fn declarative_ruleset_plugs_into_the_runtime() {
    // The Runtime is built and the Ruleset it holds is reachable; the Turn cycle through the
    // Runtime is tested in `tests/turn_cycle.rs`.
    let runtime = Runtime::new(ruleset());
    declarative_parts(&runtime);
    assert_eq!(runtime.ruleset().definition(), &small_definition());
    assert_eq!(runtime.ruleset().catalog(), &small_catalog());
}

// ---- the wire constructors (ticket #125, ADR-0055)

#[test]
fn a_game_record_from_parts_equals_the_one_new_builds() {
    use tcg_engine::declarative::{Action, GameRecord};

    let ruleset = ruleset();
    let decks = decks();
    let mut built = GameRecord::new(&ruleset, &decks, Seed(u64::MAX));
    for player in [1, 0] {
        built.push_accepted(Action::Pass { player: p(player) });
    }
    let from_parts = GameRecord::from_parts(
        built.ruleset_id().clone(),
        built.ruleset_version(),
        built.ruleset_content_hash(),
        built.catalog().clone(),
        built.decks().to_vec(),
        built.seed(),
        built.actions().to_vec(),
    );
    assert_eq!(from_parts, built);
    // Nothing is validated: other parts are just another record.
    let other = GameRecord::from_parts(
        built.ruleset_id().clone(),
        built.ruleset_version(),
        ContentHash::from_bytes([1; 32]),
        built.catalog().clone(),
        Vec::new(),
        Seed(0),
        Vec::new(),
    );
    assert_ne!(other, built);
    assert!(other.decks().is_empty());
}
