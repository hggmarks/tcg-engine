//! Acceptance tests for ticket [77] (#196, ADR-0090): a Choice in the `effects` of an action, on a
//! small inline ruleset. `choose_one` and `choose_card` are accepted there; the action pauses, the
//! rest of its effects and then the Trigger Resolution run after the Answer. The decider
//! `controller` is the acting Player and `opponent` the other one.
//!
//! The Event Traces and the Paused Resolutions are asserted whole, as literals read off the rules of
//! the ticket. A scene is arranged by applying Events to the GameState, as an arrangement is not a
//! transition and wakes no trigger.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::card_catalog::{CatalogError, CatalogErrorKind};
use tcg_engine::declarative::{
    Action, Answer, Argument, BoundCard, BoundName, Branch, BranchKind, CardInstanceId,
    DecisionKind, DeclarativeRuleset, EffectPath, EffectSource, Event, GameState, PausedResolution,
    PendingDecision, QueuedTrigger, Rejection, StackItem, StackSource,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, FieldValue, ParamName, StateName, ZoneId,
};
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, CatalogLoadError, LoadError,
};

const RULESET: &str = r#"
meta: { id: choosy, version: 1 }

parameters:
  players: 2
  starting_player: 0

zones:
  - { id: deck,    visibility: hidden, ordered: true }
  - { id: hand,    visibility: owner,  ordered: false }
  - { id: field,   visibility: public, ordered: false }
  - { id: discard, visibility: public, ordered: true }

card_types:
  - id: pawn
    fields:
      - { name: name, type: text }
    instance_state:
      - { name: tapped, type: bool, init: false }
    effects: true

effects:
  active_zone: field

inputs:
  - { id: main_deck, card_types: [pawn], size: 8, max_copies: 4, zone: deck }

setup:
  - draw: { player: each, from: deck, to: hand, count: 3 }

turn:
  phases:
    - id: start
      automatic: []
    - id: main
      actions: [act, chain, nest, look, strike, pass_turn]
    - id: end
      automatic: []

actions:
  - id: act
    params:
      - { name: card, zone: hand, card_type: pawn }
    cost:
      - move: { card: { ref: card }, to: field }
    effects:
      - draw: { player: active, from: deck, to: hand, count: 1 }
      - choose_one:
          decider: controller
          options:
            - [ { draw: { player: active, from: deck, to: hand, count: 1 } } ]
            - []
      - move: { card: { ref: card }, to: discard }
  - id: chain
    params:
      - { name: card, zone: hand, card_type: pawn }
      - { name: other, zone: hand, card_type: pawn }
    cost:
      - move: { card: { ref: card }, to: field }
    effects:
      - choose_one: { decider: controller, options: [ [], [] ] }
      - move: { card: { ref: other }, to: field }
  - id: nest
    effects:
      - if: true
        then:
          - choose_one:
              decider: controller
              options:
                - [ { draw: { player: active, from: deck, to: hand, count: 1 } } ]
                - []
          - draw: { player: active, from: deck, to: hand, count: 1 }
      - draw: { player: active, from: deck, to: hand, count: 1 }
  - id: look
    params:
      - { name: card, zone: hand, card_type: pawn }
    effects:
      - if: true
        then:
          - choose_card: { name: seen, decider: controller, zone: field, card_type: pawn, owner: opponent }
          - draw: { player: active, from: deck, to: hand, count: 1 }
      - draw: { player: active, from: deck, to: hand, count: 1 }
  - id: strike
    params:
      - { name: attacker, zone: field, card_type: pawn }
    cost:
      - tap: { card: { ref: attacker } }
    effects:
      - draw: { player: active, from: deck, to: hand, count: 1 }
      - choose_card: { name: given_up, decider: opponent, zone: hand, card_type: pawn, owner: opponent }
      - move: { card: { ref: given_up }, to: discard }
      - move: { card: { ref: attacker }, to: discard }
  - id: respond
    effects: []
  - id: pass_turn
    effects: [ { end_turn: {} } ]

windows:
  - id: reply
    opened_by: [strike]
    actions: [respond]
"#;

/// `herald` draws a card when it enters the field, `asker` asks a Choice with two empty options.
const CATALOG: &str = r#"
meta: { ruleset: choosy, ruleset_version: 1 }

cards:
  - { id: plain, type: pawn, fields: { name: "Plain" } }
  - id: herald
    type: pawn
    fields: { name: "Herald" }
    effects:
      - on: { enter: field }
        do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ]
  - id: asker
    type: pawn
    fields: { name: "Asker" }
    effects:
      - on: { enter: field }
        do: [ { choose_one: { decider: controller, options: [ [], [] ] } } ]
"#;

const DECK: &str = r#"
inputs:
  - input: main_deck
    cards:
      - { card: plain, count: 4 }
      - { card: herald, count: 2 }
      - { card: asker, count: 2 }
"#;

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

fn path() -> DefinitionPath {
    DefinitionPath::root()
}

fn edit(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "`{from}` occurs once in the text"
    );
    text.replacen(from, to, 1)
}

fn definition_error(yaml: &str) -> DefinitionError {
    match load_ruleset_definition(yaml) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

fn declared(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: p(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

fn option(seat: u32, index: u32) -> Action {
    Action::Answer {
        player: p(seat),
        answer: Answer::Option(index),
    }
}

fn card_answer(seat: u32, card: CardInstanceId) -> Action {
    Action::Answer {
        player: p(seat),
        answer: Answer::Card(card),
    }
}

fn answered(seat: u32, answer: Answer) -> Event {
    Event::DecisionAnswered {
        player: p(seat),
        answer,
    }
}

fn moved(card: CardInstanceId, seat: u32, from: &str, to: &str) -> Event {
    Event::CardMoved {
        card,
        player: p(seat),
        from: zone(from),
        to: zone(to),
    }
}

fn action_source(action: &str, player: u32) -> EffectSource {
    EffectSource::Action {
        action: ActionId::new(action),
        player: p(player),
    }
}

fn bound(name: &str, card: CardInstanceId) -> BoundName {
    BoundName {
        name: ParamName::new(name),
        card,
    }
}

fn at(branches: Vec<Branch>, choice: u32) -> EffectPath {
    EffectPath { branches, choice }
}

/// The `DecisionPending` of a pause of an action: nothing queued and no trigger counted yet.
fn pending_action(
    decider: u32,
    kind: DecisionKind,
    source: EffectSource,
    path: EffectPath,
    unscanned: Vec<Event>,
    bound: Vec<BoundName>,
) -> Event {
    Event::DecisionPending {
        decider: p(decider),
        kind,
        paused: PausedResolution {
            source,
            at: path,
            queue: Vec::new(),
            unscanned,
            resolutions: 0,
            bound,
            outer: Vec::new(),
            then: vec![],
        },
    }
}

/// A Game of the inline ruleset whose hands are empty: Turn 1, seat 0 acts, in `main`.
struct Scene {
    ruleset: DeclarativeRuleset,
    state: GameState,
}

impl Scene {
    fn new(ruleset_yaml: &str) -> Self {
        let definition = load_ruleset_definition(ruleset_yaml).expect("the ruleset loads");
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
        let mut scene = Scene {
            ruleset,
            state: creation.opening.state,
        };
        for seat in 0..2 {
            for card in scene.zone(seat, "hand") {
                scene.arrange(moved(card, seat, "hand", "deck"));
            }
        }
        scene
    }

    fn arrange(&mut self, event: Event) {
        self.state
            .apply(&event)
            .expect("the arranged Event is accepted");
    }

    /// Moves a `definition` of `seat`'s deck into `to`.
    fn bring(&mut self, definition: &str, seat: u32, to: &str) -> CardInstanceId {
        let card = self
            .state
            .cards()
            .iter()
            .find(|card| {
                card.owner() == p(seat)
                    && card.definition().as_str() == definition
                    && self.state.zone_of(card.id()) == Some(&zone("deck"))
            })
            .map(|card| card.id())
            .unwrap_or_else(|| panic!("seat {seat}'s deck holds a `{definition}`"));
        self.arrange(moved(card, seat, "deck", to));
        card
    }

    fn zone(&self, seat: u32, id: &str) -> Vec<CardInstanceId> {
        self.state
            .zone(p(seat), &zone(id))
            .expect("the zone exists")
            .to_vec()
    }

    /// The card `from_top` cards below the top of `seat`'s deck.
    fn deck_card(&self, seat: u32, from_top: usize) -> CardInstanceId {
        let deck = self.zone(seat, "deck");
        deck[deck.len() - 1 - from_top]
    }

    fn act(&mut self, action: Action) -> Vec<Event> {
        let transition = self
            .ruleset
            .transition(&self.state, &action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"));
        self.state = transition.state;
        transition.trace.events().to_vec()
    }

    fn legal(&self) -> Vec<Action> {
        self.ruleset.legal_actions(&self.state)
    }

    fn pending(&self) -> Option<&PendingDecision> {
        self.state.pending_decision()
    }
}

// ---- the pause and the Answer

#[test]
fn an_option_choice_in_an_action_pauses_and_the_rest_of_the_action_runs_after_the_answer() {
    let mut scene = Scene::new(RULESET);
    let card = scene.bring("plain", 0, "hand");
    let (first, second) = (scene.deck_card(0, 0), scene.deck_card(0, 1));

    let cost = moved(card, 0, "hand", "field");
    let draw = moved(first, 0, "deck", "hand");
    assert_eq!(
        scene.act(declared(0, "act", &[card])),
        [
            cost.clone(),
            draw.clone(),
            pending_action(
                0,
                DecisionKind::Option,
                action_source("act", 0),
                at(vec![], 1),
                vec![cost, draw],
                vec![bound("card", card)],
            ),
        ]
    );
    // The rest of the effects did not run, and the only Legal Actions are the two Answers.
    assert_eq!(scene.zone(0, "field"), [card]);
    assert_eq!(scene.legal(), [option(0, 0), option(0, 1)]);

    let mut declined = Scene {
        ruleset: scene.ruleset.clone(),
        state: scene.state.clone(),
    };
    assert_eq!(
        scene.act(option(0, 0)),
        [
            answered(0, Answer::Option(0)),
            moved(second, 0, "deck", "hand"),
            moved(card, 0, "field", "discard"),
        ]
    );
    assert!(scene.pending().is_none());
    assert_eq!(scene.zone(0, "discard"), [card]);
    assert_eq!(
        declined.act(option(0, 1)),
        [
            answered(0, Answer::Option(1)),
            moved(card, 0, "field", "discard"),
        ]
    );
}

#[test]
fn a_card_choice_in_a_resolving_stack_item_asks_the_opponent_of_its_controller() {
    let mut scene = Scene::new(RULESET);
    let attacker = scene.bring("plain", 0, "field");
    let theirs = [
        scene.bring("plain", 1, "hand"),
        scene.bring("plain", 1, "hand"),
    ];
    let top = scene.deck_card(0, 0);
    let item = StackItem {
        controller: p(0),
        source: StackSource::Action(ActionId::new("strike")),
        bound: vec![BoundCard {
            param: ParamName::new("attacker"),
            card: attacker,
            zone: zone("field"),
            left: false,
        }],
    };
    assert_eq!(
        scene.act(declared(0, "strike", &[attacker])),
        [
            Event::CardStateChanged {
                card: attacker,
                state: StateName::new("tapped"),
                value: FieldValue::Bool(true),
            },
            Event::ItemPushed { item: item.clone() },
        ]
    );

    // Seat 1 passes: the item resolves and asks seat 1, the opponent of its controller.
    let resolved = Event::ItemResolved { item };
    let draw = moved(top, 0, "deck", "hand");
    assert_eq!(
        scene.act(Action::Pass { player: p(1) }),
        [
            resolved.clone(),
            draw.clone(),
            pending_action(
                1,
                DecisionKind::Card,
                action_source("strike", 0),
                at(vec![], 1),
                vec![resolved, draw],
                vec![bound("attacker", attacker)],
            ),
        ]
    );
    assert!(scene.state.stack().is_empty());
    let mut candidates = theirs.to_vec();
    candidates.sort();
    assert_eq!(
        scene.legal(),
        candidates
            .iter()
            .map(|&card| card_answer(1, card))
            .collect::<Vec<_>>()
    );

    assert_eq!(
        scene.act(card_answer(1, theirs[1])),
        [
            answered(1, Answer::Card(theirs[1])),
            moved(theirs[1], 1, "hand", "discard"),
            moved(attacker, 0, "field", "discard"),
        ]
    );
    assert!(scene.pending().is_none());
}

#[test]
fn a_choice_in_a_nested_list_of_an_action_resumes_the_rest_of_every_list() {
    let mut scene = Scene::new(RULESET);
    let cards = [
        scene.deck_card(0, 0),
        scene.deck_card(0, 1),
        scene.deck_card(0, 2),
    ];
    let nested = vec![Branch {
        effect: 0,
        into: BranchKind::Then,
    }];
    assert_eq!(
        scene.act(declared(0, "nest", &[])),
        [pending_action(
            0,
            DecisionKind::Option,
            action_source("nest", 0),
            at(nested, 0),
            vec![],
            vec![],
        )]
    );
    assert_eq!(
        scene.act(option(0, 0)),
        [
            answered(0, Answer::Option(0)),
            moved(cards[0], 0, "deck", "hand"),
            moved(cards[1], 0, "deck", "hand"),
            moved(cards[2], 0, "deck", "hand"),
        ]
    );
}

#[test]
fn a_card_choice_with_no_candidate_in_an_action_skips_the_rest_of_its_effects() {
    let mut scene = Scene::new(RULESET);
    let card = scene.bring("plain", 0, "hand");
    // No opponent card is in the field: the choice and every effect after it, at every level, are
    // skipped.
    assert_eq!(scene.act(declared(0, "look", &[card])), []);
    assert!(scene.pending().is_none());
}

// ---- the Trigger Resolution

#[test]
fn a_trigger_woken_before_the_pause_of_an_action_fires_after_its_last_effect() {
    let mut scene = Scene::new(RULESET);
    let herald = scene.bring("herald", 0, "hand");
    let asker = scene.bring("asker", 0, "hand");
    let top = scene.deck_card(0, 0);

    // `herald` enters the field as the cost, before the pause: its draw waits.
    let cost = moved(herald, 0, "hand", "field");
    assert_eq!(
        scene.act(declared(0, "chain", &[herald, asker])),
        [
            cost.clone(),
            pending_action(
                0,
                DecisionKind::Option,
                action_source("chain", 0),
                at(vec![], 0),
                vec![cost],
                vec![bound("card", herald), bound("other", asker)],
            ),
        ]
    );

    // The rest of the action, then the triggers in the order they were woken: `herald`'s draw and
    // then `asker`, which pauses. The Trigger Cap counts `herald`'s Resolution before `asker`'s.
    assert_eq!(
        scene.act(option(0, 0)),
        [
            answered(0, Answer::Option(0)),
            moved(asker, 0, "hand", "field"),
            moved(top, 0, "deck", "hand"),
            Event::DecisionPending {
                decider: p(0),
                kind: DecisionKind::Option,
                paused: PausedResolution {
                    source: EffectSource::Trigger(QueuedTrigger {
                        card: asker,
                        effect: 0,
                    }),
                    at: at(vec![], 0),
                    queue: vec![],
                    unscanned: vec![],
                    resolutions: 2,
                    bound: vec![],
                    outer: vec![],
                    then: vec![],
                },
            },
        ]
    );
    assert_eq!(scene.act(option(0, 0)), [answered(0, Answer::Option(0))]);
}

// ---- what is still refused

#[test]
fn a_choice_in_on_fizzle_or_in_an_activated_ability_is_still_refused() {
    // The ruleset itself, with its Choices in `effects`, loads.
    load_ruleset_definition(RULESET).expect("a Choice in an action's `effects` loads");

    let choice = "{ choose_one: { decider: controller, options: [ [], [] ] } }";
    let yaml = edit(
        RULESET,
        "      - tap: { card: { ref: attacker } }\n",
        &format!("      - tap: {{ card: {{ ref: attacker }} }}\n    on_fizzle: [ {choice} ]\n"),
    );
    assert_eq!(
        definition_error(&yaml),
        DefinitionError {
            path: path()
                .key("actions")
                .id("strike")
                .key("on_fizzle")
                .index(0)
                .key("choose_one"),
            kind: DefinitionErrorKind::ChoiceOutsideTriggeredEffect,
        }
    );

    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    let catalog = edit(
        CATALOG,
        "fields: { name: \"Plain\" } }",
        &format!("fields: {{ name: \"Plain\" }}, effects: [ {{ activated: {{ do: [ {choice} ] }} }} ] }}"),
    );
    let error = match load_card_catalog(&definition, &catalog) {
        Err(CatalogLoadError::Catalog(error)) => error,
        other => panic!("expected a catalog error, got {other:?}"),
    };
    assert_eq!(
        error,
        CatalogError {
            path: path()
                .key("cards")
                .id("plain")
                .key("effects")
                .index(0)
                .key("activated")
                .key("do")
                .index(0)
                .key("choose_one"),
            kind: CatalogErrorKind::InvalidCardEffect {
                error: Box::new(DefinitionErrorKind::ChoiceOutsideTriggeredEffect),
            },
        }
    );
}

/// `end_turn` and `advance_phase` are only the last top-level effect of an action (ADR-0027,
/// ADR-0042): an option of an Option Choice is no top level (ADR-0090), inside an `if` either.
#[test]
fn an_end_turn_or_an_advance_phase_in_an_option_of_an_action_is_refused() {
    let effects = path().key("actions").id("pass_turn").key("effects");
    for (leaving, kind) in [
        ("end_turn", DefinitionErrorKind::EndTurnInIfEffect),
        ("advance_phase", DefinitionErrorKind::AdvancePhaseInIfEffect),
    ] {
        let choice = format!(
            "{{ choose_one: {{ decider: controller, options: [ [], [ {{ {leaving}: {{}} }} ] ] }} }}"
        );
        for (written, at) in [
            (choice.clone(), effects.clone().index(0)),
            (
                format!("{{ if: true, then: [ {choice} ] }}"),
                effects.clone().index(0).key("then").index(0),
            ),
        ] {
            let yaml = edit(
                RULESET,
                "effects: [ { end_turn: {} } ]",
                &format!("effects: [ {written} ]"),
            );
            assert_eq!(
                definition_error(&yaml),
                DefinitionError {
                    path: at.key("choose_one").key("options").index(1).index(0),
                    kind: kind.clone(),
                },
                "{written}"
            );
        }
    }
}

#[test]
fn a_choice_in_an_action_may_not_reuse_a_param_name() {
    let yaml = edit(RULESET, "name: given_up,", "name: attacker,");
    assert_eq!(
        definition_error(&yaml),
        DefinitionError {
            path: path()
                .key("actions")
                .id("strike")
                .key("effects")
                .index(1)
                .key("choose_card")
                .key("name"),
            kind: DefinitionErrorKind::DuplicateChoiceName {
                name: "attacker".to_string(),
            },
        }
    );
}

#[test]
fn a_card_choice_in_an_action_from_a_zone_its_decider_cannot_see_is_refused() {
    let yaml = edit(
        RULESET,
        "name: given_up, decider: opponent, zone: hand,",
        "name: given_up, decider: opponent, zone: deck,",
    );
    assert_eq!(
        definition_error(&yaml),
        DefinitionError {
            path: path()
                .key("actions")
                .id("strike")
                .key("effects")
                .index(1)
                .key("choose_card")
                .key("zone"),
            kind: DefinitionErrorKind::DeciderCannotSeeZone {
                zone: "deck".to_string(),
            },
        }
    );
}

#[test]
fn a_choice_in_an_action_with_the_opponent_deciding_needs_two_players() {
    // A ruleset of 3 Players whose one Choice of an action is decided by the opponent.
    let yaml = r#"
meta: { id: crowd, version: 1 }
parameters: { players: 3, starting_player: 0 }
zones:
  - { id: deck, visibility: hidden, ordered: true }
card_types:
  - { id: pawn, fields: [ { name: name, type: text } ], instance_state: [], effects: false }
inputs:
  - { id: main_deck, card_types: [pawn], size: 1, max_copies: 1, zone: deck }
turn:
  phases:
    - { id: main, actions: [ask, pass_turn] }
actions:
  - id: ask
    effects: [ { choose_one: { decider: opponent, options: [ [], [] ] } } ]
  - id: pass_turn
    effects: [ { end_turn: {} } ]
"#;
    assert_eq!(
        definition_error(yaml),
        DefinitionError {
            path: path()
                .key("actions")
                .id("ask")
                .key("effects")
                .index(0)
                .key("choose_one")
                .key("decider"),
            kind: DefinitionErrorKind::OpponentDeciderNeedsTwoPlayers { players: 3 },
        }
    );
}

#[test]
fn a_pause_that_names_no_choice_of_its_action_is_an_inconsistency() {
    let mut scene = Scene::new(RULESET);
    let card = scene.bring("plain", 0, "hand");
    // `act` has no action of this id, and its effect 0 is a draw, not a Choice.
    for source in [action_source("no_such_action", 0), action_source("act", 0)] {
        let mut state = scene.state.clone();
        state
            .apply(&Event::DecisionPending {
                decider: p(0),
                kind: DecisionKind::Option,
                paused: PausedResolution {
                    source,
                    at: at(vec![], 0),
                    queue: vec![],
                    unscanned: vec![],
                    resolutions: 0,
                    bound: vec![bound("card", card)],
                    outer: vec![],
                    then: vec![],
                },
            })
            .expect("the arranged Event is accepted");
        assert_eq!(
            scene.ruleset.transition(&state, &option(0, 0)),
            Err(Rejection::PausedEffectMismatch)
        );
        assert_eq!(scene.ruleset.legal_actions(&state), []);
    }
}
