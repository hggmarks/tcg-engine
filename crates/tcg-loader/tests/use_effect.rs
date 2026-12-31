//! Acceptance tests for ticket [77] (#196, ADR-0090): a Named Card Effect (`named: { name, do }`)
//! and `use_effect`, which runs the named effect of a card in place, on a small inline ruleset.
//! The named effect runs as a Card Effect of that card (`self` is the card and its owner is the
//! controller), sees no name of the action and adds none to it. It is not a trigger.
//!
//! The Event Traces and the Paused Resolutions are asserted whole, as literals read off the rules of
//! the ticket. A scene is arranged by applying Events to the GameState, as an arrangement is not a
//! transition and wakes no trigger.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::card_catalog::{CatalogError, CatalogErrorKind};
use tcg_engine::declarative::{
    Action, Answer, Argument, BoundName, Branch, BranchKind, CardInstanceId, DecisionKind,
    DeclarativeRuleset, EffectPath, EffectSource, Event, GameState, PausedFrame, PausedResolution,
    QueuedTrigger,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::Ruleset;
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, NamedEffectId, ParamName, ReferenceTarget,
    ZoneId,
};
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, CatalogLoadError, LoadError,
};

const RULESET: &str = r#"
meta: { id: echo, version: 1 }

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
      - { name: rank, type: int }
    instance_state:
      - { name: tapped, type: bool, init: false }
    effects: true

effects:
  active_zone: field

durations: [turn]

named_effects: [boon, bane]

inputs:
  - { id: main_deck, card_types: [pawn], size: 12, max_copies: 4, zone: deck }

setup:
  - draw: { player: each, from: deck, to: hand, count: 3 }

turn:
  phases:
    - id: start
      automatic: []
    - id: main
      actions: [invoke, invoke_if, invoke_then_ask, summon, strike, pass_turn]
    - id: end
      automatic: []

actions:
  - id: invoke
    params:
      - name: card
        one_of:
          - { zone: field, card_type: pawn }
          - { zone: field, card_type: pawn, owner: opponent }
    effects:
      - draw: { player: active, from: deck, to: hand, count: 1 }
      - use_effect: { card: { ref: card }, effect: boon }
      - draw: { player: active, from: deck, to: hand, count: 1 }
  - id: invoke_if
    params:
      - { name: card, zone: field, card_type: pawn }
    effects:
      - if: true
        then:
          - use_effect: { card: { ref: card }, effect: boon }
          - draw: { player: active, from: deck, to: hand, count: 1 }
      - draw: { player: active, from: deck, to: hand, count: 1 }
  - id: invoke_then_ask
    params:
      - { name: card, zone: field, card_type: pawn }
    effects:
      - use_effect: { card: { ref: card }, effect: boon }
      - choose_one: { decider: controller, options: [ [], [] ] }
      - move: { card: { ref: card }, to: hand }
  - id: summon
    params:
      - { name: card, zone: hand, card_type: pawn }
    effects:
      - use_effect: { card: { ref: card }, effect: boon }
      - draw: { player: active, from: deck, to: hand, count: 1 }
  - id: strike
    params:
      - { name: card, zone: field, card_type: pawn }
    cost:
      - tap: { card: { ref: card } }
    effects: []
  - id: respond
    effects: []
  - id: pass_turn
    effects: [ { end_turn: {} } ]

windows:
  - id: reply
    opened_by: [strike]
    actions: [respond]
"#;

/// Each card but `plain` has a `boon`: `giver` draws; `mover` puts itself on the field and, entering
/// it, asks; `asker` asks, draws and asks again; `picker` chooses a pawn of the opponent; `namer`
/// chooses a pawn of rank 1 under the name `card`, which the actions use for their param.
const CATALOG: &str = r#"
meta: { ruleset: echo, ruleset_version: 1 }

cards:
  - { id: plain, type: pawn, fields: { name: "Plain", rank: 1 } }
  - id: giver
    type: pawn
    fields: { name: "Giver", rank: 0 }
    effects:
      - named: { name: boon, do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ] }
  - id: mover
    type: pawn
    fields: { name: "Mover", rank: 0 }
    effects:
      - named: { name: boon, do: [ { move: { card: { ref: self }, to: field } } ] }
      - on: { enter: field }
        do:
          - choose_one: { decider: controller, options: [ [], [] ] }
  - id: asker
    type: pawn
    fields: { name: "Asker", rank: 0 }
    effects:
      - named:
          name: boon
          do:
            - choose_one: { decider: controller, options: [ [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ], [] ] }
            - draw: { player: controller, from: deck, to: hand, count: 1 }
            - choose_one: { decider: controller, options: [ [], [] ] }
  - id: picker
    type: pawn
    fields: { name: "Picker", rank: 0 }
    effects:
      - named:
          name: boon
          do:
            - choose_card: { name: found, decider: controller, zone: field, card_type: pawn, owner: opponent }
            - draw: { player: controller, from: deck, to: hand, count: 1 }
  - id: namer
    type: pawn
    fields: { name: "Namer", rank: 0 }
    effects:
      - named:
          name: boon
          do:
            - choose_card: { name: card, decider: controller, zone: field, card_type: pawn, where: { eq: [ { ref: card.rank }, 1 ] } }
            - move: { card: { ref: card }, to: discard }
"#;

const DECK: &str = r#"
inputs:
  - input: main_deck
    cards:
      - { card: plain, count: 4 }
      - { card: giver, count: 2 }
      - { card: mover, count: 2 }
      - { card: asker, count: 2 }
      - { card: picker, count: 1 }
      - { card: namer, count: 1 }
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

/// The catalog error of `catalog` against the inline ruleset.
fn catalog_error(catalog: &str) -> CatalogError {
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    match load_card_catalog(&definition, catalog) {
        Err(CatalogLoadError::Catalog(error)) => error,
        other => panic!("expected a catalog error, got {other:?}"),
    }
}

/// The catalog with `effects` as the Card Effects of `plain`.
fn plain_with(effects: &str) -> String {
    edit(
        CATALOG,
        "fields: { name: \"Plain\", rank: 1 } }",
        &format!("fields: {{ name: \"Plain\", rank: 1 }}, effects: [ {effects} ] }}"),
    )
}

/// `cards[plain].effects[index]`.
fn plain_effect(index: usize) -> DefinitionPath {
    path().key("cards").id("plain").key("effects").index(index)
}

fn invalid(at: DefinitionPath, error: DefinitionErrorKind) -> CatalogError {
    CatalogError {
        path: at,
        kind: CatalogErrorKind::InvalidCardEffect {
            error: Box::new(error),
        },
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

fn drew(card: CardInstanceId, seat: u32) -> Event {
    moved(card, seat, "deck", "hand")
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

fn boon(card: CardInstanceId) -> EffectSource {
    EffectSource::Named {
        card,
        effect: NamedEffectId::new("boon"),
    }
}

/// The frame of the action `id` of seat 0, waiting at its `use_effect`, with `card` as its param.
fn action_frame(id: &str, path: EffectPath, card: CardInstanceId) -> PausedFrame {
    PausedFrame {
        source: EffectSource::Action {
            action: ActionId::new(id),
            player: p(0),
        },
        at: path,
        bound: vec![bound("card", card)],
    }
}

/// The `DecisionPending` of a pause inside a used effect: nothing queued and no trigger counted.
fn pending_inside(
    decider: u32,
    card: CardInstanceId,
    choice: u32,
    unscanned: Vec<Event>,
    outer: PausedFrame,
) -> Event {
    Event::DecisionPending {
        decider: p(decider),
        kind: DecisionKind::Option,
        paused: PausedResolution {
            source: boon(card),
            at: at(vec![], choice),
            queue: vec![],
            unscanned,
            resolutions: 0,
            bound: vec![],
            outer: vec![outer],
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
    fn new() -> Self {
        Self::with_catalog(CATALOG)
    }

    fn with_catalog(catalog: &str) -> Self {
        let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
        let catalog = load_card_catalog(&definition, catalog).expect("the catalog loads");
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
}

// ---- running a named effect

#[test]
fn use_effect_runs_the_named_effect_in_place() {
    let mut scene = Scene::new();
    // The `giver` is the opponent's, so its `controller` is seat 1 while seat 0 acts.
    let giver = scene.bring("giver", 1, "field");
    let (first, second) = (scene.deck_card(0, 0), scene.deck_card(0, 1));
    let theirs = scene.deck_card(1, 0);
    assert_eq!(
        scene.act(declared(0, "invoke", &[giver])),
        [drew(first, 0), drew(theirs, 1), drew(second, 0)]
    );
}

#[test]
fn use_effect_on_a_card_without_the_effect_does_nothing() {
    let mut scene = Scene::new();
    let plain = scene.bring("plain", 0, "field");
    let (first, second) = (scene.deck_card(0, 0), scene.deck_card(0, 1));
    assert_eq!(
        scene.act(declared(0, "invoke", &[plain])),
        [drew(first, 0), drew(second, 0)]
    );
}

#[test]
fn use_effect_runs_the_effect_of_the_name_it_says_among_those_of_the_card() {
    // `giver` has a `bane`, which puts it in the discard pile, before its `boon`.
    let catalog = edit(
        CATALOG,
        "    fields: { name: \"Giver\", rank: 0 }\n    effects:\n",
        "    fields: { name: \"Giver\", rank: 0 }\n    effects:\n      - named: { name: bane, do: [ { move: { card: { ref: self }, to: discard } } ] }\n",
    );
    let mut scene = Scene::with_catalog(&catalog);
    let giver = scene.bring("giver", 0, "field");
    let (first, second, third) = (
        scene.deck_card(0, 0),
        scene.deck_card(0, 1),
        scene.deck_card(0, 2),
    );
    assert_eq!(
        scene.act(declared(0, "invoke", &[giver])),
        [drew(first, 0), drew(second, 0), drew(third, 0)]
    );
}

#[test]
fn a_used_effect_is_no_trigger_and_what_it_wakes_fires_after_the_action() {
    let mut scene = Scene::new();
    let mover = scene.bring("mover", 0, "hand");
    let top = scene.deck_card(0, 0);
    // The action's draw comes before the Choice of the enter trigger that the named effect woke, and
    // that trigger's Resolution is the first one counted.
    assert_eq!(
        scene.act(declared(0, "summon", &[mover])),
        [
            moved(mover, 0, "hand", "field"),
            drew(top, 0),
            Event::DecisionPending {
                decider: p(0),
                kind: DecisionKind::Option,
                paused: PausedResolution {
                    source: EffectSource::Trigger(QueuedTrigger {
                        card: mover,
                        effect: 1,
                    }),
                    at: at(vec![], 0),
                    queue: vec![],
                    unscanned: vec![],
                    resolutions: 1,
                    bound: vec![],
                    outer: vec![],
                    then: vec![],
                },
            },
        ]
    );
}

#[test]
fn a_choice_inside_a_used_effect_pauses_both_lists() {
    let mut scene = Scene::new();
    let asker = scene.bring("asker", 1, "field");
    let (first, second) = (scene.deck_card(0, 0), scene.deck_card(0, 1));
    let theirs = [scene.deck_card(1, 0), scene.deck_card(1, 1)];
    let frame = || action_frame("invoke", at(vec![], 1), asker);

    assert_eq!(
        scene.act(declared(0, "invoke", &[asker])),
        [
            drew(first, 0),
            pending_inside(1, asker, 0, vec![drew(first, 0)], frame()),
        ]
    );
    // The second Choice of the same `do`: what was not scanned yet is kept.
    assert_eq!(
        scene.act(option(1, 0)),
        [
            answered(1, Answer::Option(0)),
            drew(theirs[0], 1),
            drew(theirs[1], 1),
            pending_inside(
                1,
                asker,
                2,
                vec![drew(first, 0), drew(theirs[0], 1), drew(theirs[1], 1)],
                frame()
            ),
        ]
    );
    // The `do` ends and the action goes on after its `use_effect`.
    assert_eq!(
        scene.act(option(1, 1)),
        [answered(1, Answer::Option(1)), drew(second, 0)]
    );
    assert!(scene.state.pending_decision().is_none());
}

#[test]
fn a_used_effect_inside_an_if_of_an_action_keeps_the_path_to_its_use() {
    let mut scene = Scene::new();
    let asker = scene.bring("asker", 0, "field");
    let cards = [
        scene.deck_card(0, 0),
        scene.deck_card(0, 1),
        scene.deck_card(0, 2),
    ];
    let inside_then = at(
        vec![Branch {
            effect: 0,
            into: BranchKind::Then,
        }],
        0,
    );
    let frame = || action_frame("invoke_if", inside_then.clone(), asker);
    assert_eq!(
        scene.act(declared(0, "invoke_if", &[asker])),
        [pending_inside(0, asker, 0, vec![], frame())]
    );
    assert_eq!(
        scene.act(option(0, 1)),
        [
            answered(0, Answer::Option(1)),
            drew(cards[0], 0),
            pending_inside(0, asker, 2, vec![drew(cards[0], 0)], frame()),
        ]
    );
    assert_eq!(
        scene.act(option(0, 0)),
        [
            answered(0, Answer::Option(0)),
            drew(cards[1], 0),
            drew(cards[2], 0),
        ]
    );
}

#[test]
fn a_choice_of_the_action_after_a_use_effect_has_no_outer_frame() {
    let mut scene = Scene::new();
    let giver = scene.bring("giver", 0, "field");
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(declared(0, "invoke_then_ask", &[giver])),
        [
            drew(top, 0),
            Event::DecisionPending {
                decider: p(0),
                kind: DecisionKind::Option,
                paused: PausedResolution {
                    source: EffectSource::Action {
                        action: ActionId::new("invoke_then_ask"),
                        player: p(0),
                    },
                    at: at(vec![], 1),
                    queue: vec![],
                    unscanned: vec![drew(top, 0)],
                    resolutions: 0,
                    bound: vec![bound("card", giver)],
                    outer: vec![],
                    then: vec![],
                },
            },
        ]
    );
}

#[test]
fn a_used_effect_with_no_candidate_ends_and_the_action_goes_on() {
    let mut scene = Scene::new();
    let picker = scene.bring("picker", 0, "field");
    let (first, second) = (scene.deck_card(0, 0), scene.deck_card(0, 1));
    // The opponent's field is empty: the rest of the named `do` is skipped, and only that.
    assert_eq!(
        scene.act(declared(0, "invoke_if", &[picker])),
        [drew(first, 0), drew(second, 0)]
    );
}

#[test]
fn a_name_in_a_used_effect_may_equal_a_param_of_the_action() {
    let mut scene = Scene::new();
    let namer = scene.bring("namer", 0, "field");
    let plain = scene.bring("plain", 0, "field");
    scene.act(declared(0, "invoke_then_ask", &[namer]));
    // The named effect moved the card it chose, `plain`; the action then moves its own `card`.
    assert_eq!(
        scene.act(Action::Answer {
            player: p(0),
            answer: Answer::Card(plain),
        })[..2],
        [
            answered(0, Answer::Card(plain)),
            moved(plain, 0, "field", "discard"),
        ]
    );
    assert_eq!(
        scene.act(option(0, 0)),
        [
            answered(0, Answer::Option(0)),
            moved(namer, 0, "field", "hand"),
        ]
    );
}

// ---- the load checks

#[test]
fn use_effect_outside_the_effects_of_an_action_is_refused() {
    let use_effect = "{ use_effect: { card: { ref: self }, effect: boon } }";
    let refused = DefinitionErrorKind::UseEffectOutsideAction;

    for (effects, at) in [
        (
            format!("{{ on: {{ enter: field }}, do: [ {use_effect} ] }}"),
            plain_effect(0).key("do"),
        ),
        (
            format!("{{ activated: {{ do: [ {use_effect} ] }} }}"),
            plain_effect(0).key("activated").key("do"),
        ),
        (
            format!("{{ named: {{ name: boon, do: [ {use_effect} ] }} }}"),
            plain_effect(0).key("named").key("do"),
        ),
    ] {
        assert_eq!(
            catalog_error(&plain_with(&effects)),
            invalid(at.index(0).key("use_effect"), refused.clone()),
            "{effects}"
        );
    }

    let yaml = edit(
        RULESET,
        "      - tap: { card: { ref: card } }\n",
        "      - tap: { card: { ref: card } }\n    on_fizzle: [ { use_effect: { card: { ref: card }, effect: boon } } ]\n",
    );
    assert_eq!(
        definition_error(&yaml),
        DefinitionError {
            path: path()
                .key("actions")
                .id("strike")
                .key("on_fizzle")
                .index(0)
                .key("use_effect"),
            kind: refused,
        }
    );
}

#[test]
fn named_effects_are_declared_ids() {
    let declaration = "named_effects: [boon, bane]";
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    assert_eq!(
        definition.named_effects(),
        [NamedEffectId::new("boon"), NamedEffectId::new("bane")]
    );
    assert_eq!(
        definition_error(&edit(RULESET, declaration, "named_effects: [Boon, bane]")),
        DefinitionError {
            path: path().key("named_effects").index(0),
            kind: DefinitionErrorKind::InvalidId {
                id: "Boon".to_string()
            },
        }
    );
    assert_eq!(
        definition_error(&edit(
            RULESET,
            declaration,
            "named_effects: [boon, bane, boon]"
        )),
        DefinitionError {
            path: path().key("named_effects").index(2),
            kind: DefinitionErrorKind::DuplicateId {
                id: "boon".to_string(),
                first: path().key("named_effects").index(0),
            },
        }
    );
    // An absent list declares none.
    assert_eq!(
        definition_error(&edit(RULESET, declaration, "")),
        DefinitionError {
            path: path()
                .key("actions")
                .id("invoke")
                .key("effects")
                .index(1)
                .key("use_effect")
                .key("effect"),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::NamedEffect,
                id: "boon".to_string(),
            },
        }
    );
}

#[test]
fn an_undeclared_named_effect_is_a_dangling_reference() {
    let dangling = || DefinitionErrorKind::DanglingReference {
        target: ReferenceTarget::NamedEffect,
        id: "curse".to_string(),
    };
    let yaml = edit(
        RULESET,
        "      - use_effect: { card: { ref: card }, effect: boon }\n      - choose_one",
        "      - use_effect: { card: { ref: card }, effect: curse }\n      - choose_one",
    );
    assert_eq!(
        definition_error(&yaml),
        DefinitionError {
            path: path()
                .key("actions")
                .id("invoke_then_ask")
                .key("effects")
                .index(0)
                .key("use_effect")
                .key("effect"),
            kind: dangling(),
        }
    );
    assert_eq!(
        catalog_error(&plain_with(
            "{ named: { name: curse, do: [ { move: { card: { ref: self }, to: hand } } ] } }"
        )),
        CatalogError {
            path: plain_effect(0).key("named").key("name"),
            kind: CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::NamedEffect,
                id: "curse".to_string(),
            },
        }
    );
    // The card of a `use_effect` is a param of the action.
    let yaml = edit(
        RULESET,
        "      - use_effect: { card: { ref: card }, effect: boon }\n      - choose_one",
        "      - use_effect: { card: { ref: other }, effect: boon }\n      - choose_one",
    );
    assert_eq!(
        definition_error(&yaml),
        DefinitionError {
            path: path()
                .key("actions")
                .id("invoke_then_ask")
                .key("effects")
                .index(0)
                .key("use_effect")
                .key("card"),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Param,
                id: "other".to_string(),
            },
        }
    );
}

#[test]
fn a_card_with_two_named_effects_of_one_name_is_refused() {
    let named = |name: &str| {
        format!("{{ named: {{ name: {name}, do: [ {{ move: {{ card: {{ ref: self }}, to: hand }} }} ] }} }}")
    };
    assert_eq!(
        catalog_error(&plain_with(&format!(
            "{}, {}",
            named("boon"),
            named("boon")
        ))),
        CatalogError {
            path: plain_effect(1).key("named").key("name"),
            kind: CatalogErrorKind::DuplicateNamedEffect {
                name: NamedEffectId::new("boon")
            },
        }
    );
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    load_card_catalog(
        &definition,
        &plain_with(&format!("{}, {}", named("boon"), named("bane"))),
    )
    .expect("two names are two effects");
}

#[test]
fn a_named_card_effect_is_checked_as_a_triggered_one_is() {
    let named = |body: &str| format!("{{ named: {{ name: boon, do: [ {body} ] }} }}");
    let do_path = || plain_effect(0).key("named").key("do");
    let plain_error = |at: DefinitionPath, kind: CatalogErrorKind| CatalogError { path: at, kind };

    assert_eq!(
        catalog_error(&plain_with("{ named: { name: boon } }")),
        plain_error(do_path(), CatalogErrorKind::MissingDo)
    );
    assert_eq!(
        catalog_error(&plain_with(&named(""))),
        plain_error(do_path(), CatalogErrorKind::EmptyDo)
    );
    assert_eq!(
        catalog_error(&plain_with(
            "{ named: { name: boon, do: [] }, on: { enter: field }, do: [] }"
        )),
        plain_error(plain_effect(0), CatalogErrorKind::MixedCardEffectShapes)
    );
    assert_eq!(
        catalog_error(&plain_with(&named("{ end_turn: {} }"))),
        plain_error(do_path().index(0), CatalogErrorKind::EndTurnInCardEffect)
    );
    assert_eq!(
        catalog_error(&plain_with(&named("{ advance_phase: {} }"))),
        plain_error(
            do_path().index(0),
            CatalogErrorKind::AdvancePhaseInCardEffect
        )
    );
    assert_eq!(
        catalog_error(&plain_with(&named(
            "{ end_lasting: { duration: turn, controller: opponent } }"
        ))),
        invalid(
            do_path().index(0).key("end_lasting"),
            DefinitionErrorKind::EndLastingInCardEffect
        )
    );
    assert_eq!(
        catalog_error(&plain_with(&named(
            "{ rebind: { param: card, card: { ref: self } } }"
        ))),
        invalid(
            do_path().index(0).key("rebind"),
            DefinitionErrorKind::RebindOutsideWindowAction
        )
    );
    // It sees no name of an action.
    assert_eq!(
        catalog_error(&plain_with(&named(
            "{ move: { card: { ref: card }, to: hand } }"
        ))),
        invalid(
            do_path().index(0).key("move").key("card"),
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Param,
                id: "card".to_string(),
            }
        )
    );
}
