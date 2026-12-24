//! Acceptance tests for ticket #111 (ADR-0047): the `move ... face: down` and `turn` steps and the
//! `.face` ref, on the fixture ruleset `fixtures/face-ruleset.yaml` (two Players, a public `field`
//! and `shelf`, a hand only its owner sees, a card type `unit` and a card type `relic` whose Card
//! Effect puts it face-down on the shelf). The steps are run through Action costs, Action effects and
//! a Card Effect, and each load error is a typed error at its Definition Path, with one edit of the
//! fixture per error.
//!
//! Each Player opens with the whole deck in the hand: two `alpha`, two `beta` and one each of the relics `omen`, `lull` and `probe`.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::card_catalog::{CatalogError, CatalogErrorKind};
use tcg_engine::declarative::{
    Action, Argument, CardInstanceId, DeclarativeRuleset, Event, GameState, Rejection,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, Face, FieldValue, ParamName, StateName, ZoneId,
};
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, CatalogLoadError, LoadError,
};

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

fn game() -> (DeclarativeRuleset, GameState) {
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
    let state = ruleset
        .create_game(&decks, Seed(1))
        .expect("the decks create a game")
        .opening
        .state;
    (ruleset, state)
}

/// The first card of the hand of `seat` made from `definition`, in ascending id.
fn in_hand(state: &GameState, seat: u32, definition: &str) -> CardInstanceId {
    let mut hand = state
        .zone(p(seat), &zone("hand"))
        .expect("the hand exists")
        .to_vec();
    hand.sort();
    hand.into_iter()
        .find(|&card| {
            state
                .card(card)
                .is_some_and(|card| card.definition().as_str() == definition)
        })
        .unwrap_or_else(|| panic!("seat {seat} holds a `{definition}`"))
}

fn take(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    action: &Action,
) -> (GameState, Vec<Event>) {
    let transition = ruleset
        .transition(state, action)
        .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"));
    (transition.state, transition.trace.events().to_vec())
}

fn cards_in(state: &GameState, seat: u32, zone_id: &str) -> Vec<CardInstanceId> {
    state
        .zone(p(seat), &zone(zone_id))
        .expect("the zone exists")
        .to_vec()
}

fn face(state: &GameState, card: CardInstanceId) -> Face {
    state.card(card).expect("the card exists").face()
}

fn moved(card: CardInstanceId, from: &str, to: &str) -> Event {
    Event::CardMoved {
        card,
        player: p(0),
        from: zone(from),
        to: zone(to),
    }
}

fn moved_face_down(card: CardInstanceId, from: &str, to: &str) -> Event {
    Event::CardMovedFaceDown {
        card,
        player: p(0),
        from: zone(from),
        to: zone(to),
    }
}

fn turned(card: CardInstanceId, face: Face) -> Event {
    Event::CardTurned { card, face }
}

fn charge(card: CardInstanceId, value: i64) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("charge"),
        value: FieldValue::Int(value),
    }
}

fn edit(yaml: &str, from: &str, to: &str) -> String {
    assert_eq!(
        yaml.matches(from).count(),
        1,
        "`{from}` occurs once in the fixture"
    );
    yaml.replace(from, to)
}

/// The error the engine reports for `yaml`.
fn definition_error(yaml: &str) -> DefinitionError {
    match load_ruleset_definition(yaml) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

fn path() -> DefinitionPath {
    DefinitionPath::root()
}

// ---- running the steps

#[test]
fn a_move_face_down_step_emits_card_moved_face_down() {
    let (ruleset, opening) = game();
    let alpha = in_hand(&opening, 0, "alpha");

    // In an action effect: one Event, the card on top of the field, face-down.
    let (state, events) = take(&ruleset, &opening, &act(0, "set_down", &[alpha]));
    assert_eq!(events, vec![moved_face_down(alpha, "hand", "field")]);
    assert_eq!(cards_in(&state, 0, "field"), vec![alpha]);
    assert!(!cards_in(&state, 0, "hand").contains(&alpha));
    assert_eq!(face(&state, alpha), Face::Down);

    // No `face` key is today's move, and `face: up` is the same step: one `CardMoved`, face-up.
    for id in ["place", "place_explicit_up"] {
        let (state, events) = take(&ruleset, &opening, &act(0, id, &[alpha]));
        assert_eq!(events, vec![moved(alpha, "hand", "field")], "{id}");
        assert_eq!(face(&state, alpha), Face::Up, "{id}");
    }

    // In a cost: it is paid first, and the effect then changes the instance state of the card.
    let (state, events) = take(&ruleset, &opening, &act(0, "pay_down", &[alpha]));
    assert_eq!(
        events,
        vec![moved_face_down(alpha, "hand", "field"), charge(alpha, 1)]
    );
    assert_eq!(face(&state, alpha), Face::Down);
    assert_eq!(cards_in(&state, 0, "field"), vec![alpha]);

    // In a Card Effect: the relic enters the field, and its own effect puts it face-down on the
    // shelf, in the same transition.
    let omen = in_hand(&opening, 0, "omen");
    let (state, events) = take(&ruleset, &opening, &act(0, "play_relic", &[omen]));
    assert_eq!(
        events,
        vec![
            moved(omen, "hand", "field"),
            moved_face_down(omen, "field", "shelf")
        ]
    );
    assert_eq!(cards_in(&state, 0, "field"), Vec::<CardInstanceId>::new());
    assert_eq!(cards_in(&state, 0, "shelf"), vec![omen]);
    assert_eq!(face(&state, omen), Face::Down);
}

#[test]
fn a_turn_step_emits_card_turned_only_for_a_face_that_changes() {
    let (ruleset, opening) = game();
    let alpha = in_hand(&opening, 0, "alpha");
    let (face_down, _) = take(&ruleset, &opening, &act(0, "set_down", &[alpha]));

    // Turning a face-down card up: one Event, the card stays where it is.
    let (up, events) = take(&ruleset, &face_down, &act(0, "flip_up", &[alpha]));
    assert_eq!(events, vec![turned(alpha, Face::Up)]);
    assert_eq!(face(&up, alpha), Face::Up);
    assert_eq!(cards_in(&up, 0, "field"), vec![alpha]);

    // Turning a face-up card up changes nothing: no Event, the state is the same.
    let (still_up, events) = take(&ruleset, &up, &act(0, "flip_up", &[alpha]));
    assert_eq!(events, Vec::<Event>::new());
    assert_eq!(still_up, up);

    // Down, and down again.
    let (down, events) = take(&ruleset, &up, &act(0, "flip_down", &[alpha]));
    assert_eq!(events, vec![turned(alpha, Face::Down)]);
    assert_eq!(face(&down, alpha), Face::Down);
    let (still_down, events) = take(&ruleset, &down, &act(0, "flip_down", &[alpha]));
    assert_eq!(events, Vec::<Event>::new());
    assert_eq!(still_down, down);
}

#[test]
fn the_face_ref_reads_up_or_down() {
    let (ruleset, opening) = game();
    let alpha = in_hand(&opening, 0, "alpha");
    let where_not_met = |param: &str, card: CardInstanceId| Rejection::WhereConditionNotMet {
        param: ParamName::new(param),
        card,
    };
    let listed =
        |state: &GameState, id: &str| ruleset.legal_actions(state).contains(&act(0, id, &[alpha]));

    // A face-up card: only `only_up` takes it.
    let (face_up, _) = take(&ruleset, &opening, &act(0, "place", &[alpha]));
    assert!(listed(&face_up, "only_up"));
    assert!(!listed(&face_up, "only_down"));
    assert_eq!(
        ruleset.transition(&face_up, &act(0, "only_down", &[alpha])),
        Err(where_not_met("card", alpha))
    );
    let (state, events) = take(&ruleset, &face_up, &act(0, "only_up", &[alpha]));
    assert_eq!(events, vec![charge(alpha, 8)]);
    assert_eq!(face(&state, alpha), Face::Up);

    // The same card face-down: only `only_down` takes it.
    let (face_down, _) = take(&ruleset, &opening, &act(0, "set_down", &[alpha]));
    assert!(listed(&face_down, "only_down"));
    assert!(!listed(&face_down, "only_up"));
    assert_eq!(
        ruleset.transition(&face_down, &act(0, "only_up", &[alpha])),
        Err(where_not_met("card", alpha))
    );
    let (_, events) = take(&ruleset, &face_down, &act(0, "only_down", &[alpha]));
    assert_eq!(events, vec![charge(alpha, 9)]);

    // Turning it up moves the card from one action to the other.
    let (flipped, _) = take(&ruleset, &face_down, &act(0, "flip_up", &[alpha]));
    assert!(listed(&flipped, "only_up"));
    assert!(!listed(&flipped, "only_down"));
}

#[test]
fn a_turn_cost_emits_card_turned_only_for_a_face_that_changes() {
    let (ruleset, opening) = game();
    let alpha = in_hand(&opening, 0, "alpha");
    let (face_down, _) = take(&ruleset, &opening, &act(0, "set_down", &[alpha]));

    // The cost turns the card up: one Event, and the empty effects add none.
    let (up, events) = take(&ruleset, &face_down, &act(0, "flip_up_cost", &[alpha]));
    assert_eq!(events, vec![turned(alpha, Face::Up)]);
    assert_eq!(face(&up, alpha), Face::Up);
    assert_eq!(cards_in(&up, 0, "field"), vec![alpha]);

    // A card that is face-up already: no Event, and the state is the same.
    let (still_up, events) = take(&ruleset, &up, &act(0, "flip_up_cost", &[alpha]));
    assert_eq!(events, Vec::<Event>::new());
    assert_eq!(still_up, up);
}

#[test]
fn a_turn_step_in_a_card_effect_runs() {
    let (ruleset, opening) = game();
    // The lull enters the field and its Card Effect turns it face-down there.
    let lull = in_hand(&opening, 0, "lull");
    let (state, events) = take(&ruleset, &opening, &act(0, "play_relic", &[lull]));
    assert_eq!(
        events,
        vec![moved(lull, "hand", "field"), turned(lull, Face::Down)]
    );
    assert_eq!(cards_in(&state, 0, "field"), vec![lull]);
    assert_eq!(face(&state, lull), Face::Down);
}

#[test]
fn a_face_down_arrival_does_not_fire_enter() {
    let (ruleset, opening) = game();
    // The omen's `enter: field` trigger puts it face-down on the shelf when a `CardMoved` brings it
    // to the field (`a_move_face_down_step_emits_card_moved_face_down`). Arriving face-down, by a
    // `CardMovedFaceDown`, wakes nothing: it stays in the field, and the trace is the one Event
    // (ADR-0047; [47] decides whether a face-down arrival may ever fire something).
    let omen = in_hand(&opening, 0, "omen");
    let (state, events) = take(&ruleset, &opening, &act(0, "set_relic_down", &[omen]));
    assert_eq!(events, vec![moved_face_down(omen, "hand", "field")]);
    assert_eq!(cards_in(&state, 0, "field"), vec![omen]);
    assert_eq!(cards_in(&state, 0, "shelf"), Vec::<CardInstanceId>::new());
    assert_eq!(face(&state, omen), Face::Down);
}

// ---- the load errors

#[test]
fn the_fixture_with_every_step_loads() {
    let definition = load_ruleset_definition(RULESET).expect("the fixture loads");
    // The `face: up` step and the step with no `face` are the same step.
    let effects = |id: &str| {
        definition
            .action(&ActionId::new(id))
            .unwrap_or_else(|| panic!("`{id}` is declared"))
            .effects()
            .to_vec()
    };
    assert_eq!(effects("place"), effects("place_explicit_up"));
    assert_ne!(effects("place"), effects("set_down"));
}

#[test]
fn a_face_that_is_not_up_or_down_is_an_invalid_face() {
    let invalid = |found: &str| DefinitionErrorKind::InvalidFace {
        found: found.to_string(),
    };

    // A `move` effect.
    let yaml = edit(
        RULESET,
        "face: down }   # SET_DOWN",
        "face: sideways }   # SET_DOWN",
    );
    let error = definition_error(&yaml);
    assert_eq!(error.kind, invalid("sideways"));
    assert_eq!(
        error.path,
        path()
            .key("actions")
            .id("set_down")
            .key("effects")
            .index(0)
            .key("move")
            .key("face")
    );

    // A `move` cost.
    let yaml = edit(
        RULESET,
        "face: down }   # PAY_DOWN",
        "face: sideways }   # PAY_DOWN",
    );
    let error = definition_error(&yaml);
    assert_eq!(error.kind, invalid("sideways"));
    assert_eq!(
        error.path,
        path()
            .key("actions")
            .id("pay_down")
            .key("cost")
            .index(0)
            .key("move")
            .key("face")
    );

    // A `turn` effect, and the values are case-sensitive.
    let yaml = edit(RULESET, "face: up }   # FLIP_UP", "face: Up }   # FLIP_UP");
    let error = definition_error(&yaml);
    assert_eq!(error.kind, invalid("Up"));
    assert_eq!(
        error.path,
        path()
            .key("actions")
            .id("flip_up")
            .key("effects")
            .index(0)
            .key("turn")
            .key("face")
    );

    // A `turn` cost.
    let yaml = edit(
        RULESET,
        "face: up }   # TURN_COST",
        "face: sideways }   # TURN_COST",
    );
    let error = definition_error(&yaml);
    assert_eq!(error.kind, invalid("sideways"));
    assert_eq!(
        error.path,
        path()
            .key("actions")
            .id("flip_up_cost")
            .key("cost")
            .index(0)
            .key("turn")
            .key("face")
    );

    // `face: up` of a `move` is not an error: `the_fixture_with_every_step_loads`.
}

#[test]
fn a_face_down_move_into_a_zone_that_is_not_public_is_rejected() {
    // The hand (a zone only its owner sees) and the deck (nobody sees) are not public.
    for (zone_id, edited) in [("hand", "to: hand"), ("deck", "to: deck")] {
        // An effect.
        let yaml = edit(
            RULESET,
            "to: field, face: down }   # SET_DOWN",
            &format!("{edited}, face: down }}   # SET_DOWN"),
        );
        let error = definition_error(&yaml);
        assert_eq!(
            error.kind,
            DefinitionErrorKind::FaceDownIntoNonPublicZone {
                zone: zone_id.to_string()
            }
        );
        assert_eq!(
            error.path,
            path()
                .key("actions")
                .id("set_down")
                .key("effects")
                .index(0)
                .key("move")
                .key("face")
        );

        // A cost.
        let yaml = edit(
            RULESET,
            "to: field, face: down }   # PAY_DOWN",
            &format!("{edited}, face: down }}   # PAY_DOWN"),
        );
        let error = definition_error(&yaml);
        assert_eq!(
            error.kind,
            DefinitionErrorKind::FaceDownIntoNonPublicZone {
                zone: zone_id.to_string()
            }
        );
        assert_eq!(
            error.path,
            path()
                .key("actions")
                .id("pay_down")
                .key("cost")
                .index(0)
                .key("move")
                .key("face")
        );
    }

    // The same move face-up into the hand is today's move, and loads.
    let yaml = edit(RULESET, "to: field }   # PLACE", "to: hand }   # PLACE");
    load_ruleset_definition(&yaml).expect("a face-up move into the hand loads");
}

#[test]
fn a_card_type_declaring_face_is_a_reserved_name() {
    // `face` is what `.face` reads, so no card type may declare a field or an instance state of
    // that name: the error is at the name, as for any reserved id.
    let yaml = edit(
        RULESET,
        "- { name: power, type: int }",
        "- { name: face, type: text }",
    );
    let error = definition_error(&yaml);
    assert_eq!(
        error.kind,
        DefinitionErrorKind::ReservedName {
            name: "face".to_string()
        }
    );
    assert_eq!(
        error.path,
        path()
            .key("card_types")
            .id("unit")
            .key("fields")
            .index(1)
            .key("name")
    );

    let yaml = edit(
        RULESET,
        "- { name: charge, type: int, init: 0 }",
        "- { name: face, type: text, init: \"up\" }",
    );
    let error = definition_error(&yaml);
    assert_eq!(
        error.kind,
        DefinitionErrorKind::ReservedName {
            name: "face".to_string()
        }
    );
    assert_eq!(
        error.path,
        path()
            .key("card_types")
            .id("unit")
            .key("instance_state")
            .index(0)
            .key("name")
    );
}

// ---- the load errors of a Card Effect, at their catalog Definition Path

/// The error the engine reports for the catalog `yaml` against the fixture ruleset.
fn catalog_error(yaml: &str) -> CatalogError {
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    match load_card_catalog(&definition, yaml) {
        Err(CatalogLoadError::Catalog(error)) => error,
        other => panic!("expected a catalog error, got {other:?}"),
    }
}

/// `cards[<card>].effects[0].do[0]` followed by `keys`: where the engine reports an error of the
/// first step of the relic's Card Effect.
fn effect_step(card: &str, keys: &[&str]) -> DefinitionPath {
    let mut at = path()
        .key("cards")
        .id(card)
        .key("effects")
        .index(0)
        .key("do")
        .index(0);
    for key in keys {
        at = at.key(*key);
    }
    at
}

fn invalid_card_effect(at: DefinitionPath, kind: DefinitionErrorKind) -> CatalogError {
    CatalogError {
        path: at,
        kind: CatalogErrorKind::InvalidCardEffect {
            error: Box::new(kind),
        },
    }
}

#[test]
fn a_bad_face_in_a_card_effect_is_a_typed_error_at_its_catalog_path() {
    // A `move` with a face that is not `up` or `down`.
    let yaml = edit(
        CATALOG,
        "to: shelf, face: down }",
        "to: shelf, face: sideways }",
    );
    assert_eq!(
        catalog_error(&yaml),
        invalid_card_effect(
            effect_step("omen", &["move", "face"]),
            DefinitionErrorKind::InvalidFace {
                found: "sideways".to_string()
            }
        )
    );

    // A `turn` with one.
    let yaml = edit(
        CATALOG,
        "- move: { card: { ref: self }, to: shelf, face: down }",
        "- turn: { card: { ref: self }, face: sideways }",
    );
    assert_eq!(
        catalog_error(&yaml),
        invalid_card_effect(
            effect_step("omen", &["turn", "face"]),
            DefinitionErrorKind::InvalidFace {
                found: "sideways".to_string()
            }
        )
    );

    // A `turn` with one in the Card Effect of another card, which does run (`a_turn_step_in_a_card_effect_runs`).
    let yaml = edit(
        CATALOG,
        "- turn: { card: { ref: self }, face: down }",
        "- turn: { card: { ref: self }, face: sideways }",
    );
    assert_eq!(
        catalog_error(&yaml),
        invalid_card_effect(
            effect_step("lull", &["turn", "face"]),
            DefinitionErrorKind::InvalidFace {
                found: "sideways".to_string()
            }
        )
    );

    // A face-down move into a zone that is not public: the hand.
    let yaml = edit(CATALOG, "to: shelf, face: down }", "to: hand, face: down }");
    assert_eq!(
        catalog_error(&yaml),
        invalid_card_effect(
            effect_step("omen", &["move", "face"]),
            DefinitionErrorKind::FaceDownIntoNonPublicZone {
                zone: "hand".to_string()
            }
        )
    );

    // The real catalog loads: a face-down move into the public shelf, and a turn with `up`.
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    let yaml = edit(
        CATALOG,
        "- move: { card: { ref: self }, to: shelf, face: down }",
        "- turn: { card: { ref: self }, face: up }",
    );
    load_card_catalog(&definition, &yaml).expect("a turn up in a Card Effect loads");
}
