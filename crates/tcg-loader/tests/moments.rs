//! Acceptance tests for ticket [80] (#199, ADR-0096, ADR-0097): Moments and Resolution Points, the
//! `pushed by` and `rebound` matchers, a queued trigger lost with `lost_when_moved` and the check of
//! the Opening Item that `fizzles_after` asks for, on a small inline ruleset.
//!
//! The Event Traces and the Paused Resolutions are asserted whole, as literals read off the rules of
//! the ticket. A scene is arranged by applying Events to the GameState, as an arrangement is not a
//! transition and wakes no trigger.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::card_catalog::{CatalogError, CatalogErrorKind};
use tcg_engine::declarative::{
    Action, Answer, Argument, BoundCard, CardInstanceId, Continuation, DecisionKind,
    DeclarativeRuleset, EffectPath, EffectSource, Event, GameState, ObservedEvent, PausedFrame,
    PausedResolution, QueuedTrigger, Rejection, StackItem, StackSource, TurnGoal, Viewer,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, FieldValue, MomentId, ParamName, PhaseId,
    ReferenceTarget, StateName, ZoneId,
};
use tcg_engine::turn::TurnNumber;
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, CatalogLoadError, LoadError,
};
use tcg_wire::{read_observed_step, write_observed_step};

const RULESET: &str = r#"
meta: { id: bells, version: 1 }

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
      - { name: rung, type: int, init: 0 }
    effects: true

effects:
  active_zone: field

moments: [dawn, noon, bell, dusk, fled]

named_effects: [boon]

inputs:
  - { id: main_deck, card_types: [pawn], size: 80, zone: deck }

setup:
  - draw: { player: each, from: deck, to: hand, count: 3 }

turn:
  phases:
    - id: start
      automatic:
        - moment: dawn
        - draw: { player: active, from: deck, to: hand, count: 1 }
    - id: main
      moment: noon
      abilities: true
      actions: [ring, twice, shed, ring_then_shed, paid, strike, ring_and_pass, pass_turn]
    - id: end
      automatic:
        - moment: dusk
        - draw: { player: active, from: deck, to: hand, count: 1 }

actions:
  - id: ring
    effects:
      - moment: bell # ring
      - draw: { player: active, from: deck, to: hand, count: 1 }
  - id: twice
    effects: [ { moment: bell }, { moment: bell } ]
  - id: shed
    params:
      - { name: card, zone: field, card_type: pawn }
    effects:
      - move: { card: { ref: card }, to: discard }
      - moment: bell # shed
      - draw: { player: active, from: deck, to: hand, count: 1 }
  - id: ring_then_shed
    params:
      - { name: card, zone: field, card_type: pawn }
    effects:
      - moment: bell # ring_then_shed
      - move: { card: { ref: card }, to: discard }
  - id: paid
    cost: [ { moment: bell } ]
    effects:
      - draw: { player: active, from: deck, to: hand, count: 1 }
  - id: strike
    params:
      - { name: card, zone: field, card_type: pawn }
    cost:
      - tap: { card: { ref: card } }
    effects:
      - moment: bell # strike
    on_fizzle:
      - moment: fled
      - draw: { player: active, from: deck, to: hand, count: 1 }
  - id: respond
    params:
      - { name: card, zone: field, card_type: pawn, owner: opponent }
    effects:
      - move: { card: { ref: card }, to: discard }
  - id: ring_and_pass
    effects:
      - moment: bell # ring_and_pass
      - end_turn: {}
  - id: pass_turn
    effects: [ { end_turn: {} } ]

windows:
  - id: reply
    opened_by: [strike]
    actions: [respond]
    fizzles_after: [strike]
"#;

/// Each card but `plain` reacts to something: `crier` adds 1 to its `rung` at each `bell`; the
/// `asker_` cards ask at their Moment, `asker_pushed` when `strike` is pushed with it; `domino` and
/// `moth` leave the field at a `bell` and have a second `bell` effect, `domino` another one when it
/// reaches the discard pile; `leaver` reacts only to reaching it; `near` rings for its owner's own
/// `bell`, `far` for the opponent's.
const CATALOG: &str = r#"
meta: { ruleset: bells, ruleset_version: 1 }

cards:
  - { id: plain, type: pawn, fields: { name: "Plain", rank: 1 } }
  - id: crier
    type: pawn
    fields: { name: "Crier", rank: 0 }
    effects:
      - on: { moment: { id: bell } }
        do: [ { add_state: { card: { ref: self }, state: rung, amount: 1 } } ] # crier
  - id: asker_dawn
    type: pawn
    fields: { name: "Asker of dawn", rank: 0 }
    effects:
      - on: { moment: { id: dawn } }
        do:
          - choose_one: { decider: controller, options: [ [ { draw: { player: controller, from: deck, to: discard, count: 1 } } ], [] ] }
  - id: asker_noon
    type: pawn
    fields: { name: "Asker of noon", rank: 0 }
    effects:
      - on: { moment: { id: noon } }
        do:
          - choose_one: { decider: controller, options: [ [ { draw: { player: controller, from: deck, to: discard, count: 1 } } ], [] ] }
  - id: asker_bell
    type: pawn
    fields: { name: "Asker of bell", rank: 0 }
    effects:
      - on: { moment: { id: bell } }
        do:
          - choose_one: { decider: controller, options: [ [ { draw: { player: controller, from: deck, to: discard, count: 1 } } ], [] ] }
  - id: asker_dusk
    type: pawn
    fields: { name: "Asker of dusk", rank: 0 }
    effects:
      - on: { moment: { id: dusk } }
        do:
          - choose_one: { decider: controller, options: [ [ { draw: { player: controller, from: deck, to: discard, count: 1 } } ], [] ] }
  - id: asker_fled
    type: pawn
    fields: { name: "Asker of flight", rank: 0 }
    effects:
      - on: { moment: { id: fled } }
        do:
          - choose_one: { decider: controller, options: [ [ { draw: { player: controller, from: deck, to: discard, count: 1 } } ], [] ] }
  - id: asker_pushed
    type: pawn
    fields: { name: "Asker of the strike", rank: 0 }
    effects:
      - on: { pushed: { action: strike, param: card } }
        do:
          - choose_one: { decider: controller, options: [ [ { move: { card: { ref: self }, to: discard } } ], [] ] }
  - id: domino
    type: pawn
    fields: { name: "Domino", rank: 0 }
    effects:
      - on: { moment: { id: bell } }
        do: [ { move: { card: { ref: self }, to: discard } } ]
      - on: { moment: { id: bell } }
        do: [ { add_state: { card: { ref: self }, state: rung, amount: 1 } } ] # domino
      - on: { moved: { from: field, to: discard } }
        do: [ { draw: { player: controller, from: deck, to: discard, count: 1 } } ] # domino leaves
  - id: moth
    type: pawn
    fields: { name: "Moth", rank: 0 }
    effects:
      - on: { moment: { id: bell } }
        do: [ { move: { card: { ref: self }, to: discard, face: down } } ]
      - on: { moment: { id: bell } }
        do: [ { add_state: { card: { ref: self }, state: rung, amount: 1 } } ] # moth
  - id: leaver
    type: pawn
    fields: { name: "Leaver", rank: 0 }
    effects:
      - on: { moved: { from: field, to: discard } }
        do: [ { draw: { player: controller, from: deck, to: discard, count: 1 } } ] # leaver
  - id: near
    type: pawn
    fields: { name: "Near", rank: 0 }
    effects:
      - on: { moment: { id: bell, player: controller } }
        do: [ { add_state: { card: { ref: self }, state: rung, amount: 1 } } ] # near
  - id: far
    type: pawn
    fields: { name: "Far", rank: 0 }
    effects:
      - on: { moment: { id: bell, player: opponent } }
        do: [ { add_state: { card: { ref: self }, state: rung, amount: 1 } } ] # far
"#;

const DECK: &str = r#"
inputs:
  - input: main_deck
    cards:
      - { card: plain, count: 7 }
      - { card: crier, count: 51 }
      - { card: asker_dawn, count: 2 }
      - { card: asker_noon, count: 2 }
      - { card: asker_bell, count: 2 }
      - { card: asker_dusk, count: 2 }
      - { card: asker_fled, count: 2 }
      - { card: asker_pushed, count: 2 }
      - { card: domino, count: 2 }
      - { card: moth, count: 2 }
      - { card: leaver, count: 2 }
      - { card: near, count: 2 }
      - { card: far, count: 2 }
"#;

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

fn edit(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "`{from}` occurs once in the text"
    );
    text.replacen(from, to, 1)
}

fn losing_when_moved() -> String {
    edit(
        RULESET,
        "  active_zone: field\n",
        "  active_zone: field\n  lost_when_moved: true\n",
    )
}

fn declared(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: p(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

fn pass(seat: u32) -> Action {
    Action::Pass { player: p(seat) }
}

fn option(seat: u32, index: u32) -> Action {
    Action::Answer {
        player: p(seat),
        answer: Answer::Option(index),
    }
}

fn answered(seat: u32, index: u32) -> Event {
    Event::DecisionAnswered {
        player: p(seat),
        answer: Answer::Option(index),
    }
}

fn reached(seat: u32, moment: &str) -> Event {
    Event::MomentReached {
        player: p(seat),
        moment: MomentId::new(moment),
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

fn moved_face_down(card: CardInstanceId, seat: u32, from: &str, to: &str) -> Event {
    Event::CardMovedFaceDown {
        card,
        player: p(seat),
        from: zone(from),
        to: zone(to),
    }
}

fn drew(card: CardInstanceId, seat: u32) -> Event {
    moved(card, seat, "deck", "hand")
}

fn discarded_from_deck(card: CardInstanceId, seat: u32) -> Event {
    moved(card, seat, "deck", "discard")
}

fn rang(card: CardInstanceId, times: i64) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("rung"),
        value: FieldValue::Int(times),
    }
}

fn tapped(card: CardInstanceId) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("tapped"),
        value: FieldValue::Bool(true),
    }
}

fn began_phase(id: &str) -> Event {
    Event::PhaseBegan {
        phase: PhaseId::new(id),
    }
}

fn began_turn(seat: u32, turn: u32) -> Event {
    Event::TurnBegan {
        player: p(seat),
        turn: TurnNumber::new(turn).expect("a Turn Number is at least 1"),
    }
}

/// The Stack Item of `action` by `seat`, `card` bound to its param `card` from the field.
fn item(seat: u32, action: &str, card: CardInstanceId, left: bool) -> StackItem {
    StackItem {
        controller: p(seat),
        source: StackSource::Action(ActionId::new(action)),
        bound: vec![BoundCard {
            param: ParamName::new("card"),
            card,
            zone: zone("field"),
            left,
        }],
    }
}

fn first_choice() -> EffectPath {
    EffectPath {
        branches: vec![],
        choice: 0,
    }
}

/// The list of the action `id` of seat 0 that waits after its `moment` at index `at`, with the
/// param `card` if the action has one.
fn rest_of(id: &str, at: u32) -> Continuation {
    Continuation::Effects(PausedFrame {
        source: EffectSource::Action {
            action: ActionId::new(id),
            player: p(0),
        },
        at: EffectPath {
            branches: vec![],
            choice: at,
        },
        bound: vec![],
    })
}

/// The `DecisionPending` of the Option Choice of the trigger `effect` of `card`, with nothing
/// queued and `then` to go on with.
fn asked(decider: u32, card: CardInstanceId, resolutions: u32, then: Vec<Continuation>) -> Event {
    Event::DecisionPending {
        decider: p(decider),
        kind: DecisionKind::Option,
        paused: PausedResolution {
            source: EffectSource::Trigger(QueuedTrigger { card, effect: 0 }),
            at: first_choice(),
            queue: vec![],
            unscanned: vec![],
            resolutions,
            bound: vec![],
            outer: vec![],
            then,
        },
    }
}

struct Scene {
    ruleset: DeclarativeRuleset,
    empty: GameState,
    state: GameState,
    /// Every Event since the Empty GameState, which an Observer follows.
    events: Vec<Event>,
    /// The Events of the creation trace.
    opening: Vec<Event>,
}

impl Scene {
    fn new() -> Self {
        Self::with(RULESET, CATALOG, DECK)
    }

    /// A Game whose hands are empty: Turn 1, seat 0 acts, in `main`.
    fn with(ruleset: &str, catalog: &str, deck: &str) -> Self {
        let definition = load_ruleset_definition(ruleset).expect("the ruleset loads");
        let catalog = load_card_catalog(&definition, catalog).expect("the catalog loads");
        let ruleset = DeclarativeRuleset::new(definition, catalog);
        let decks: Vec<_> = (0..2)
            .map(|_| {
                load_deck_list(ruleset.definition(), ruleset.catalog(), deck)
                    .expect("the deck is legal")
            })
            .collect();
        liveness::assert_live(&ruleset, &decks);
        let creation = ruleset
            .create_game(&decks, Seed(1))
            .expect("the decks create a game");
        let opening = creation.opening.trace.events().to_vec();
        let mut scene = Scene {
            ruleset,
            empty: creation.empty,
            state: creation.opening.state,
            events: opening.clone(),
            opening,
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
        self.events.push(event);
    }

    /// Moves a `definition` of `seat`'s deck into the field.
    fn bring(&mut self, definition: &str, seat: u32) -> CardInstanceId {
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
        self.arrange(moved(card, seat, "deck", "field"));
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
        let events = transition.trace.events().to_vec();
        self.events.extend(events.iter().cloned());
        self.state = transition.state;
        events
    }

    /// Asserts that `action` is refused for the Trigger Cap and changes nothing.
    fn assert_past_the_cap(&self, action: &Action) {
        let before = self.state.clone();
        assert_eq!(
            self.ruleset.transition(&self.state, action),
            Err(Rejection::TriggerCapExceeded { cap: 100 })
        );
        assert_eq!(self.state, before, "a refused Action changes nothing");
    }
}

// ---- where a Moment is emitted

#[test]
fn a_moment_is_emitted_at_each_place_a_ruleset_names_it() {
    let mut scene = Scene::new();
    // Turn 1 runs inside creation: the step of the first phase, then the action phase.
    let tail = &scene.opening[scene.opening.len() - 6..];
    assert!(
        matches!(
            tail,
            [
                Event::TurnBegan { .. },
                Event::PhaseBegan { .. },
                first,
                Event::CardMoved { .. },
                Event::PhaseBegan { .. },
                last,
            ] if *first == reached(0, "dawn") && *last == reached(0, "noon")
        ),
        "the Moments of Turn 1: {tail:?}"
    );

    // An effect of an action.
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(declared(0, "ring", &[])),
        [reached(0, "bell"), drew(top, 0)]
    );
    // A cost.
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(declared(0, "paid", &[])),
        [reached(0, "bell"), drew(top, 0)]
    );
    // The effects of an item that resolves.
    let plain = scene.bring("plain", 0);
    assert_eq!(
        scene.act(declared(0, "strike", &[plain])),
        [
            tapped(plain),
            Event::ItemPushed {
                item: item(0, "strike", plain, false)
            },
        ]
    );
    assert_eq!(
        scene.act(pass(1)),
        [
            Event::ItemResolved {
                item: item(0, "strike", plain, false)
            },
            reached(0, "bell"),
        ]
    );
    // The `on_fizzle` of an item that Fizzles.
    let other = scene.bring("plain", 0);
    scene.act(declared(0, "strike", &[other]));
    scene.act(declared(1, "respond", &[other]));
    scene.act(pass(0));
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(pass(1)),
        [
            Event::ItemFizzled {
                item: item(0, "strike", other, true)
            },
            reached(0, "fled"),
            drew(top, 0),
        ]
    );
    // The steps of an automatic phase and the two action phases, each Player's.
    let (mine, theirs) = (scene.deck_card(0, 0), scene.deck_card(1, 0));
    assert_eq!(
        scene.act(declared(0, "pass_turn", &[])),
        [
            began_phase("end"),
            reached(0, "dusk"),
            drew(mine, 0),
            began_turn(1, 2),
            began_phase("start"),
            reached(1, "dawn"),
            drew(theirs, 1),
            began_phase("main"),
            reached(1, "noon"),
        ]
    );
}

#[test]
fn the_triggers_woken_so_far_resolve_before_the_next_effect() {
    let mut scene = Scene::new();
    let crier = scene.bring("crier", 0);
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(declared(0, "ring", &[])),
        [reached(0, "bell"), rang(crier, 1), drew(top, 0)]
    );
}

#[test]
fn a_moment_in_a_cost_only_emits() {
    let mut scene = Scene::new();
    let crier = scene.bring("crier", 0);
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(declared(0, "paid", &[])),
        [reached(0, "bell"), drew(top, 0), rang(crier, 1)]
    );
}

#[test]
fn a_resolution_point_drains_the_queue_cascades_included() {
    let mut scene = Scene::new();
    let domino = scene.bring("domino", 0);
    let (first, second) = (scene.deck_card(0, 0), scene.deck_card(0, 1));
    // The move of the first effect wakes the third one, which resolves at the same point, before the
    // draw of the action. Nothing drops the second effect here: the ruleset does not say
    // `lost_when_moved`.
    assert_eq!(
        scene.act(declared(0, "ring", &[])),
        [
            reached(0, "bell"),
            moved(domino, 0, "field", "discard"),
            rang(domino, 1),
            discarded_from_deck(first, 0),
            drew(second, 0),
        ]
    );
}

#[test]
fn a_trigger_woken_before_a_resolution_point_fires_once() {
    let mut scene = Scene::new();
    let leaver = scene.bring("leaver", 0);
    let crier = scene.bring("crier", 0);
    let (first, second) = (scene.deck_card(0, 0), scene.deck_card(0, 1));
    // Woken before the point: it resolves there, in the order it was woken, and not again.
    assert_eq!(
        scene.act(declared(0, "shed", &[leaver])),
        [
            moved(leaver, 0, "field", "discard"),
            reached(0, "bell"),
            discarded_from_deck(first, 0),
            rang(crier, 1),
            drew(second, 0),
        ]
    );
    // Woken after the point: it resolves at the end of the transition.
    let other = scene.bring("leaver", 0);
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(declared(0, "ring_then_shed", &[other])),
        [
            reached(0, "bell"),
            rang(crier, 2),
            moved(other, 0, "field", "discard"),
            discarded_from_deck(top, 0),
        ]
    );
}

#[test]
fn a_moment_matcher_wakes_the_cards_of_the_side_it_names() {
    let mut scene = Scene::new();
    let near = [scene.bring("near", 0), scene.bring("near", 1)];
    let far = [scene.bring("far", 0), scene.bring("far", 1)];
    let top = scene.deck_card(0, 0);
    // Seat 0's `bell`: their `near` and the opponent's `far`, the Active Player's card first.
    assert_eq!(
        scene.act(declared(0, "ring", &[])),
        [
            reached(0, "bell"),
            rang(near[0], 1),
            rang(far[1], 1),
            drew(top, 0),
        ]
    );
    scene.act(declared(0, "pass_turn", &[]));
    let top = scene.deck_card(1, 0);
    assert_eq!(
        scene.act(declared(1, "ring", &[])),
        [
            reached(1, "bell"),
            rang(near[1], 1),
            rang(far[0], 1),
            drew(top, 1),
        ]
    );
    // Without `player`, either Player's Moment wakes the card.
    let criers = [scene.bring("crier", 0), scene.bring("crier", 1)];
    let top = scene.deck_card(1, 0);
    let events = scene.act(declared(1, "ring", &[]));
    assert_eq!(events.first(), Some(&reached(1, "bell")));
    assert_eq!(events.last(), Some(&drew(top, 1)));
    for crier in criers {
        assert!(events.contains(&rang(crier, 1)), "{events:?}");
    }
}

// ---- pausing at a Resolution Point

#[test]
fn a_pause_at_a_resolution_point_of_an_action_list_resumes_the_rest_of_it() {
    let mut scene = Scene::new();
    let asker = scene.bring("asker_bell", 0);
    assert_eq!(
        scene.act(declared(0, "twice", &[])),
        [
            reached(0, "bell"),
            asked(0, asker, 1, vec![rest_of("twice", 0)]),
        ]
    );
    // The rest of the list reaches its second `moment`, and pauses there again.
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(option(0, 0)),
        [
            answered(0, 0),
            discarded_from_deck(top, 0),
            reached(0, "bell"),
            asked(0, asker, 2, vec![rest_of("twice", 1)]),
        ]
    );
    assert_eq!(scene.act(option(0, 1)), [answered(0, 1)]);
    assert!(scene.state.pending_decision().is_none());
}

#[test]
fn a_pause_at_a_resolution_point_of_on_fizzle_resumes_the_rest_of_it() {
    let mut scene = Scene::new();
    let asker = scene.bring("asker_fled", 0);
    let plain = scene.bring("plain", 0);
    scene.act(declared(0, "strike", &[plain]));
    scene.act(declared(1, "respond", &[plain]));
    scene.act(pass(0));
    let fizzled = Continuation::Effects(PausedFrame {
        source: EffectSource::Fizzled {
            action: ActionId::new("strike"),
            player: p(0),
        },
        at: first_choice(),
        bound: vec![],
    });
    assert_eq!(
        scene.act(pass(1)),
        [
            Event::ItemFizzled {
                item: item(0, "strike", plain, true)
            },
            reached(0, "fled"),
            asked(0, asker, 1, vec![fizzled]),
        ]
    );
    let top = scene.deck_card(0, 0);
    assert_eq!(scene.act(option(0, 1)), [answered(0, 1), drew(top, 0)]);
}

#[test]
fn a_pause_at_a_resolution_point_of_the_turn_cycle_ends_the_turn() {
    let mut scene = Scene::new();
    let asker = scene.bring("asker_dusk", 0);
    let rest = Continuation::Turn {
        phase: PhaseId::new("end"),
        next_step: 1,
        goal: TurnGoal::NextTurn,
    };
    assert_eq!(
        scene.act(declared(0, "pass_turn", &[])),
        [
            began_phase("end"),
            reached(0, "dusk"),
            asked(0, asker, 1, vec![rest]),
        ]
    );
    assert_eq!(scene.state.phase(), Some(&PhaseId::new("end")));
    assert_eq!(scene.state.active_player(), p(0));
    let (mine, theirs) = (scene.deck_card(0, 0), scene.deck_card(1, 0));
    assert_eq!(
        scene.act(option(0, 1)),
        [
            answered(0, 1),
            drew(mine, 0),
            began_turn(1, 2),
            began_phase("start"),
            reached(1, "dawn"),
            drew(theirs, 1),
            began_phase("main"),
            reached(1, "noon"),
        ]
    );
}

#[test]
fn a_pause_after_the_next_turn_began_goes_on_to_its_action_phase() {
    let mut scene = Scene::new();
    let asker = scene.bring("asker_dawn", 1);
    let mine = scene.deck_card(0, 0);
    let rest = Continuation::Turn {
        phase: PhaseId::new("start"),
        next_step: 1,
        goal: TurnGoal::ActionPhase,
    };
    assert_eq!(
        scene.act(declared(0, "pass_turn", &[])),
        [
            began_phase("end"),
            reached(0, "dusk"),
            drew(mine, 0),
            began_turn(1, 2),
            began_phase("start"),
            reached(1, "dawn"),
            asked(1, asker, 1, vec![rest]),
        ]
    );
    let (first, second) = (scene.deck_card(1, 0), scene.deck_card(1, 1));
    assert_eq!(
        scene.act(option(1, 0)),
        [
            answered(1, 0),
            discarded_from_deck(first, 1),
            drew(second, 1),
            began_phase("main"),
            reached(1, "noon"),
        ]
    );

    // The `moment` of an action phase is the last thing of the transition: nothing goes on after it.
    let mut scene = Scene::new();
    let asker = scene.bring("asker_noon", 1);
    let events = scene.act(declared(0, "pass_turn", &[]));
    assert_eq!(
        events[events.len() - 3..],
        [
            began_phase("main"),
            reached(1, "noon"),
            asked(1, asker, 1, vec![]),
        ]
    );
}

#[test]
fn an_action_that_ends_the_turn_after_its_moment_goes_on_through_the_turn_cycle() {
    let mut scene = Scene::new();
    let asker = scene.bring("asker_bell", 0);
    assert_eq!(
        scene.act(declared(0, "ring_and_pass", &[])),
        [
            reached(0, "bell"),
            asked(0, asker, 1, vec![rest_of("ring_and_pass", 0)]),
        ]
    );
    let (mine, theirs) = (scene.deck_card(0, 0), scene.deck_card(1, 0));
    assert_eq!(
        scene.act(option(0, 1)),
        [
            answered(0, 1),
            began_phase("end"),
            reached(0, "dusk"),
            drew(mine, 0),
            began_turn(1, 2),
            began_phase("start"),
            reached(1, "dawn"),
            drew(theirs, 1),
            began_phase("main"),
            reached(1, "noon"),
        ]
    );
}

#[test]
fn a_pause_with_an_opening_item_to_check_checks_it_after_the_answer() {
    let mut scene = Scene::new();
    let asker = scene.bring("asker_pushed", 0);
    let push = Event::ItemPushed {
        item: item(0, "strike", asker, false),
    };
    let events = scene.act(declared(0, "strike", &[asker]));
    assert_eq!(events[..2], [tapped(asker), push.clone()]);
    let Some(Event::DecisionPending {
        decider, paused, ..
    }) = events.get(2)
    else {
        panic!("the trigger of the push asks: {events:?}");
    };
    assert_eq!((*decider, events.len()), (p(0), 3));
    assert_eq!(paused.then, [Continuation::OpeningItem]);

    // The struck card stays: the item waits on the Stack.
    let mut stays = Scene::new();
    let other = stays.bring("asker_pushed", 0);
    stays.act(declared(0, "strike", &[other]));
    assert_eq!(stays.act(option(0, 1)), [answered(0, 1)]);
    assert_eq!(stays.state.stack(), [item(0, "strike", other, false)]);

    // It left: the item Fizzles in the transition of the Answer.
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(option(0, 0)),
        [
            answered(0, 0),
            moved(asker, 0, "field", "discard"),
            Event::ItemFizzled {
                item: item(0, "strike", asker, true)
            },
            reached(0, "fled"),
            drew(top, 0),
        ]
    );
    assert!(scene.state.stack().is_empty());
}

#[test]
fn an_opener_not_listed_in_fizzles_after_waits_for_the_pass() {
    let ruleset = edit(
        RULESET,
        "fizzles_after: [strike]",
        "fizzles_after: [respond]",
    );
    let mut scene = Scene::with(&ruleset, CATALOG, DECK);
    let asker = scene.bring("asker_pushed", 0);
    assert_eq!(
        scene.act(declared(0, "strike", &[asker])),
        [
            tapped(asker),
            Event::ItemPushed {
                item: item(0, "strike", asker, false)
            },
            asked(0, asker, 1, vec![]),
        ]
    );
    // The struck card leaves, and the item stays on the Stack until the Pass.
    assert_eq!(
        scene.act(option(0, 0)),
        [answered(0, 0), moved(asker, 0, "field", "discard")]
    );
    assert_eq!(scene.state.stack(), [item(0, "strike", asker, true)]);
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(pass(1)),
        [
            Event::ItemFizzled {
                item: item(0, "strike", asker, true)
            },
            reached(0, "fled"),
            drew(top, 0),
        ]
    );
    assert!(scene.state.stack().is_empty());
}

#[test]
fn an_on_fizzle_reached_by_the_check_of_the_opening_item_pauses_and_goes_on() {
    let mut scene = Scene::new();
    let asker = scene.bring("asker_pushed", 0);
    let fleeing = scene.bring("asker_fled", 0);
    assert_eq!(
        scene.act(declared(0, "strike", &[asker])),
        [
            tapped(asker),
            Event::ItemPushed {
                item: item(0, "strike", asker, false)
            },
            asked(0, asker, 1, vec![Continuation::OpeningItem]),
        ]
    );
    // The struck card leaves: the item Fizzles, and its `on_fizzle` pauses at its `moment`. The
    // check of the Opening Item is done, so only the list is left to go on with.
    let fizzled = Continuation::Effects(PausedFrame {
        source: EffectSource::Fizzled {
            action: ActionId::new("strike"),
            player: p(0),
        },
        at: first_choice(),
        bound: vec![],
    });
    assert_eq!(
        scene.act(option(0, 0)),
        [
            answered(0, 0),
            moved(asker, 0, "field", "discard"),
            Event::ItemFizzled {
                item: item(0, "strike", asker, true)
            },
            reached(0, "fled"),
            asked(0, fleeing, 2, vec![fizzled]),
        ]
    );
    let (first, second) = (scene.deck_card(0, 0), scene.deck_card(0, 1));
    assert_eq!(
        scene.act(option(0, 0)),
        [
            answered(0, 0),
            discarded_from_deck(first, 0),
            drew(second, 0),
        ]
    );
    assert!(scene.state.stack().is_empty());
    assert!(scene.state.pending_decision().is_none());
}

#[test]
fn the_opening_item_is_checked_after_a_response_listed_in_fizzles_after() {
    let response = |card| Event::ItemResolved {
        item: item(1, "respond", card, false),
    };

    // `respond` is not listed: the item whose card left waits for the next Pass.
    let mut scene = Scene::new();
    let plain = scene.bring("plain", 0);
    scene.act(declared(0, "strike", &[plain]));
    scene.act(declared(1, "respond", &[plain]));
    assert_eq!(
        scene.act(pass(0)),
        [response(plain), moved(plain, 0, "field", "discard")]
    );
    assert_eq!(scene.state.stack(), [item(0, "strike", plain, true)]);

    let listed = edit(
        RULESET,
        "fizzles_after: [strike]",
        "fizzles_after: [strike, respond]",
    );
    let mut scene = Scene::with(&listed, CATALOG, DECK);
    let plain = scene.bring("plain", 0);
    scene.act(declared(0, "strike", &[plain]));
    scene.act(declared(1, "respond", &[plain]));
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(pass(0)),
        [
            response(plain),
            moved(plain, 0, "field", "discard"),
            Event::ItemFizzled {
                item: item(0, "strike", plain, true)
            },
            reached(0, "fled"),
            drew(top, 0),
        ]
    );
    assert!(scene.state.stack().is_empty());
}

#[test]
fn a_response_listed_in_fizzles_after_that_fizzles_has_the_opening_item_checked_too() {
    let listed = edit(
        RULESET,
        "fizzles_after: [strike]",
        "fizzles_after: [strike, respond]",
    );
    let mut scene = Scene::with(&listed, CATALOG, DECK);
    let struck = scene.bring("plain", 0);
    let other = scene.bring("plain", 1);
    scene.act(declared(0, "strike", &[struck]));
    scene.act(declared(1, "respond", &[struck]));
    scene.act(declared(0, "respond", &[other]));
    scene.act(declared(1, "respond", &[struck]));
    let response = |seat, card, left| item(seat, "respond", card, left);
    // The top `respond` takes the struck card, and the one below it its own: two items are left.
    assert_eq!(
        scene.act(pass(0)),
        [
            Event::ItemResolved {
                item: response(1, struck, false)
            },
            moved(struck, 0, "field", "discard"),
        ]
    );
    assert_eq!(
        scene.act(pass(1)),
        [
            Event::ItemResolved {
                item: response(0, other, false)
            },
            moved(other, 1, "field", "discard"),
        ]
    );
    // The response whose card left Fizzles, and the `strike` under it is then checked.
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(pass(0)),
        [
            Event::ItemFizzled {
                item: response(1, struck, true)
            },
            Event::ItemFizzled {
                item: item(0, "strike", struck, true)
            },
            reached(0, "fled"),
            drew(top, 0),
        ]
    );
    assert!(scene.state.stack().is_empty());
}

// ---- the Trigger Cap

#[test]
fn the_trigger_cap_counts_across_resolution_points() {
    let mut scene = Scene::new();
    for _ in 0..50 {
        scene.bring("crier", 0);
    }
    assert_eq!(
        scene.act(declared(0, "twice", &[])).len(),
        102,
        "two Moments and the 100 resolutions the cap allows"
    );

    let mut scene = Scene::new();
    for _ in 0..51 {
        scene.bring("crier", 0);
    }
    scene.assert_past_the_cap(&declared(0, "twice", &[]));
    assert_eq!(scene.act(declared(0, "ring", &[])).len(), 53);

    // The pauses of the transition do not start the count again. The Active Player's asker resolves
    // first at each `bell`, so it asks at resolution 1 and at resolution 52.
    let mut scene = Scene::new();
    for _ in 0..50 {
        scene.bring("crier", 1);
    }
    scene.bring("asker_bell", 0);
    let resolutions = |scene: &Scene| {
        scene
            .state
            .pending_decision()
            .map(|pending| pending.paused().resolutions)
    };
    scene.act(declared(0, "twice", &[]));
    assert_eq!(resolutions(&scene), Some(1));
    // The Answer of the first Resolution Point is accepted.
    scene.act(option(0, 1));
    assert_eq!(resolutions(&scene), Some(52));
    // The Answer of the second one leads to the 101st resolution.
    scene.assert_past_the_cap(&option(0, 1));
}

// ---- a queued trigger whose card moved

#[test]
fn a_queued_trigger_of_a_card_that_moved_is_lost_only_with_lost_when_moved() {
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    assert!(!definition.triggers_lost_when_moved());
    let lost = losing_when_moved();
    let definition = load_ruleset_definition(&lost).expect("the ruleset loads");
    assert!(definition.triggers_lost_when_moved());

    let mut scene = Scene::with(&lost, CATALOG, DECK);
    let domino = scene.bring("domino", 0);
    let (first, second) = (scene.deck_card(0, 0), scene.deck_card(0, 1));
    // The second `bell` effect, queued when the card moved, is lost. The one the move itself wakes
    // stays.
    assert_eq!(
        scene.act(declared(0, "ring", &[])),
        [
            reached(0, "bell"),
            moved(domino, 0, "field", "discard"),
            discarded_from_deck(first, 0),
            drew(second, 0),
        ]
    );
}

#[test]
fn a_face_down_move_drops_the_queued_triggers_too() {
    let mut scene = Scene::with(&losing_when_moved(), CATALOG, DECK);
    let moth = scene.bring("moth", 0);
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(declared(0, "ring", &[])),
        [
            reached(0, "bell"),
            moved_face_down(moth, 0, "field", "discard"),
            drew(top, 0),
        ]
    );

    let mut scene = Scene::new();
    let moth = scene.bring("moth", 0);
    let top = scene.deck_card(0, 0);
    assert_eq!(
        scene.act(declared(0, "ring", &[])),
        [
            reached(0, "bell"),
            moved_face_down(moth, 0, "field", "discard"),
            rang(moth, 1),
            drew(top, 0),
        ]
    );
}

#[test]
fn a_dropped_trigger_does_not_count_toward_the_trigger_cap() {
    // 49 criers at each of two Moments and the first effect of each of 2 moths: 100 resolutions,
    // 102 with the second effect of each moth.
    let scene_of = |ruleset: &str| {
        let mut scene = Scene::with(ruleset, CATALOG, DECK);
        for _ in 0..49 {
            scene.bring("crier", 0);
        }
        scene.bring("moth", 0);
        scene.bring("moth", 0);
        scene
    };
    scene_of(&losing_when_moved()).act(declared(0, "twice", &[]));
    scene_of(RULESET).assert_past_the_cap(&declared(0, "twice", &[]));
}

#[test]
fn the_same_seed_and_actions_give_the_same_states_and_traces() {
    let play = || {
        let mut scene = Scene::with(&losing_when_moved(), CATALOG, DECK);
        scene.bring("asker_bell", 0);
        scene.bring("domino", 0);
        scene.bring("crier", 1);
        scene.bring("asker_dusk", 0);
        scene.act(declared(0, "ring_and_pass", &[]));
        let mut answers = 0;
        while let Some(decider) = scene
            .state
            .pending_decision()
            .map(|pending| pending.decider())
        {
            scene.act(option(decider.0, 1));
            answers += 1;
        }
        assert_eq!(answers, 2, "the bell and the dusk ask");
        (scene.state, scene.events)
    };
    assert_eq!(play(), play());
}

// ---- load errors

fn definition_error(yaml: &str) -> DefinitionError {
    match load_ruleset_definition(yaml) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

fn catalog_error(catalog: &str) -> CatalogError {
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    match load_card_catalog(&definition, catalog) {
        Err(CatalogLoadError::Catalog(error)) => error,
        other => panic!("expected a catalog error, got {other:?}"),
    }
}

fn path() -> DefinitionPath {
    DefinitionPath::root()
}

fn step(phase: &str, index: usize) -> DefinitionPath {
    path()
        .key("turn")
        .key("phases")
        .id(phase)
        .key("automatic")
        .index(index)
}

fn action_list(action: &str, list: &str, index: usize) -> DefinitionPath {
    path().key("actions").id(action).key(list).index(index)
}

/// `cards[card].effects[0]`.
fn effect_of(card: &str) -> DefinitionPath {
    path().key("cards").id(card).key("effects").index(0)
}

fn invalid(at: DefinitionPath, error: DefinitionErrorKind) -> CatalogError {
    CatalogError {
        path: at,
        kind: CatalogErrorKind::InvalidCardEffect {
            error: Box::new(error),
        },
    }
}

#[test]
fn a_ruleset_declares_its_moments_once_each() {
    let declaration = "moments: [dawn, noon, bell, dusk, fled]";
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    assert_eq!(
        definition.moments(),
        ["dawn", "noon", "bell", "dusk", "fled"].map(MomentId::new)
    );
    assert_eq!(
        definition_error(&edit(
            RULESET,
            declaration,
            "moments: [Dawn, noon, bell, dusk, fled]"
        )),
        DefinitionError {
            path: path().key("moments").index(0),
            kind: DefinitionErrorKind::InvalidId {
                id: "Dawn".to_string()
            },
        }
    );
    assert_eq!(
        definition_error(&edit(
            RULESET,
            declaration,
            "moments: [dawn, noon, bell, dusk, fled, noon]"
        )),
        DefinitionError {
            path: path().key("moments").index(5),
            kind: DefinitionErrorKind::DuplicateId {
                id: "noon".to_string(),
                first: path().key("moments").index(1),
            },
        }
    );
}

#[test]
fn an_undeclared_moment_is_a_dangling_reference_wherever_it_is_named() {
    let dangling = || DefinitionErrorKind::DanglingReference {
        target: ReferenceTarget::Moment,
        id: "curse".to_string(),
    };
    for (from, to, at) in [
        ("- moment: dawn", "- moment: curse", step("start", 0)),
        (
            "moment: noon\n",
            "moment: curse\n",
            path().key("turn").key("phases").id("main"),
        ),
        (
            "- moment: bell # ring\n",
            "- moment: curse # ring\n",
            action_list("ring", "effects", 0),
        ),
        (
            "cost: [ { moment: bell } ]",
            "cost: [ { moment: curse } ]",
            action_list("paid", "cost", 0),
        ),
        (
            "- moment: fled",
            "- moment: curse",
            action_list("strike", "on_fizzle", 0),
        ),
    ] {
        assert_eq!(
            definition_error(&edit(RULESET, from, to)),
            DefinitionError {
                path: at.key("moment"),
                kind: dangling(),
            },
            "{to}"
        );
    }
    assert_eq!(
        catalog_error(&edit(
            CATALOG,
            "  - id: crier\n    type: pawn\n    fields: { name: \"Crier\", rank: 0 }\n    effects:\n      - on: { moment: { id: bell } }",
            "  - id: crier\n    type: pawn\n    fields: { name: \"Crier\", rank: 0 }\n    effects:\n      - on: { moment: { id: curse } }",
        )),
        CatalogError {
            path: effect_of("crier").key("on").key("moment").key("id"),
            kind: CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::Moment,
                id: "curse".to_string(),
            },
        }
    );
}

#[test]
fn a_moment_stands_only_at_the_top_level_of_a_list() {
    let ring = "- moment: bell # ring\n";
    let ring_effect = || action_list("ring", "effects", 0);
    for (from, to, at) in [
        (
            ring,
            "- if: true\n        then: [ { moment: bell } ]\n",
            ring_effect().key("then").index(0),
        ),
        (
            ring,
            "- if: true\n        then: []\n        else: [ { moment: bell } ]\n",
            ring_effect().key("else").index(0),
        ),
        (
            ring,
            "- choose_one: { decider: controller, options: [ [ { moment: bell } ], [] ] }\n",
            ring_effect()
                .key("choose_one")
                .key("options")
                .index(0)
                .index(0),
        ),
        (
            "- moment: fled",
            "- if: true\n        then: [ { moment: fled } ]",
            action_list("strike", "on_fizzle", 0).key("then").index(0),
        ),
        (
            "- moment: dawn",
            "- if: { first_turn: {} }\n          then: [ { moment: dawn } ]",
            step("start", 0).key("then").index(0),
        ),
    ] {
        assert_eq!(
            definition_error(&edit(RULESET, from, to)),
            DefinitionError {
                path: at.key("moment"),
                kind: DefinitionErrorKind::MomentNotTopLevel,
            },
            "{to}"
        );
    }
}

#[test]
fn a_card_effect_has_no_moment() {
    let crier_do = "do: [ { add_state: { card: { ref: self }, state: rung, amount: 1 } } ] # crier";
    let with = |replacement: &str| edit(CATALOG, crier_do, replacement);
    let plain_with = |effects: &str| {
        edit(
            CATALOG,
            "fields: { name: \"Plain\", rank: 1 } }",
            &format!("fields: {{ name: \"Plain\", rank: 1 }}, effects: [ {effects} ] }}"),
        )
    };
    for (catalog, at) in [
        (
            with("do: [ { moment: bell } ]"),
            effect_of("crier").key("do").index(0),
        ),
        (
            with("do: [ { if: true, then: [ { moment: bell } ] } ]"),
            effect_of("crier").key("do").index(0).key("then").index(0),
        ),
        (
            plain_with("{ activated: { do: [ { moment: bell } ] } }"),
            effect_of("plain").key("activated").key("do").index(0),
        ),
        (
            plain_with("{ activated: { cost: [ { moment: bell } ], do: [] } }"),
            effect_of("plain").key("activated").key("cost").index(0),
        ),
        (
            plain_with("{ named: { name: boon, do: [ { moment: bell } ] } }"),
            effect_of("plain").key("named").key("do").index(0),
        ),
    ] {
        assert_eq!(
            catalog_error(&catalog),
            invalid(at.key("moment"), DefinitionErrorKind::MomentInCardEffect)
        );
    }
}

#[test]
fn an_automatic_phase_has_no_moment_key() {
    assert_eq!(
        definition_error(&edit(
            RULESET,
            "    - id: end\n      automatic:",
            "    - id: end\n      moment: dusk\n      automatic:",
        )),
        DefinitionError {
            path: path().key("turn").key("phases").id("end").key("moment"),
            kind: DefinitionErrorKind::MomentInAutomaticPhase,
        }
    );
}

#[test]
fn fizzles_after_names_actions_of_its_window() {
    let listed = "fizzles_after: [strike]";
    let at = |index| {
        path()
            .key("windows")
            .id("reply")
            .key("fizzles_after")
            .index(index)
    };
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    assert_eq!(
        definition.windows()[0].fizzles_after(),
        [ActionId::new("strike")]
    );
    assert_eq!(
        definition_error(&edit(RULESET, listed, "fizzles_after: [ring]")),
        DefinitionError {
            path: at(0),
            kind: DefinitionErrorKind::FizzlesAfterOutsideWindow {
                action: "ring".to_string()
            },
        }
    );
    assert_eq!(
        definition_error(&edit(RULESET, listed, "fizzles_after: [curse]")),
        DefinitionError {
            path: at(0),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Action,
                id: "curse".to_string(),
            },
        }
    );
    assert_eq!(
        definition_error(&edit(RULESET, listed, "fizzles_after: [strike, strike]")),
        DefinitionError {
            path: at(1),
            kind: DefinitionErrorKind::DuplicateId {
                id: "strike".to_string(),
                first: at(0),
            },
        }
    );
}

#[test]
fn a_pushed_matcher_takes_exactly_one_of_param_and_by() {
    let matcher = "on: { pushed: { action: strike, param: card } }";
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    load_card_catalog(
        &definition,
        &edit(
            CATALOG,
            matcher,
            "on: { pushed: { action: strike, by: opponent } }",
        ),
    )
    .expect("a `pushed` with `by` loads");
    for refused in [
        "on: { pushed: { action: strike } }",
        "on: { pushed: { action: strike, param: card, by: opponent } }",
    ] {
        assert_eq!(
            catalog_error(&edit(CATALOG, matcher, refused)),
            CatalogError {
                path: effect_of("asker_pushed").key("on").key("pushed"),
                kind: CatalogErrorKind::PushedNeedsParamOrBy,
            },
            "{refused}"
        );
    }
}

#[test]
fn a_rebound_matcher_names_a_param_of_an_opener() {
    let matcher = "on: { pushed: { action: strike, param: card } }";
    let definition = load_ruleset_definition(RULESET).expect("the ruleset loads");
    load_card_catalog(
        &definition,
        &edit(CATALOG, matcher, "on: { rebound: { param: card } }"),
    )
    .expect("a `rebound` on a param of an opener loads");
    assert_eq!(
        catalog_error(&edit(CATALOG, matcher, "on: { rebound: { param: other } }")),
        CatalogError {
            path: effect_of("asker_pushed")
                .key("on")
                .key("rebound")
                .key("param"),
            kind: CatalogErrorKind::ReboundParamNotInOpener {
                param: "other".to_string()
            },
        }
    );
}

#[test]
fn an_unknown_player_of_a_matcher_is_rejected() {
    let unknown = || DefinitionErrorKind::UnknownPlayerSelector {
        selector: "active".to_string(),
    };
    assert_eq!(
        catalog_error(&edit(
            CATALOG,
            "id: bell, player: controller",
            "id: bell, player: active"
        )),
        invalid(
            effect_of("near").key("on").key("moment").key("player"),
            unknown()
        )
    );
    assert_eq!(
        catalog_error(&edit(
            CATALOG,
            "on: { pushed: { action: strike, param: card } }",
            "on: { pushed: { action: strike, by: active } }",
        )),
        invalid(
            effect_of("asker_pushed").key("on").key("pushed").key("by"),
            unknown()
        )
    );
}

// ---- what is observed

#[test]
fn a_moment_reached_event_is_observed_by_both_players_and_round_trips_through_the_wire() {
    let scene = Scene::new();
    for seat in 0..2 {
        let viewer = Viewer::Player(p(seat));
        let mut observer = scene
            .ruleset
            .observer(viewer, &scene.empty, &scene.events)
            .expect("the Observer is built");
        let action = declared(0, "ring", &[]);
        let transition = scene
            .ruleset
            .transition(&scene.state, &action)
            .expect("the Action is accepted");
        let followed = scene
            .ruleset
            .follow_transition(&mut observer, &scene.state, &action, &transition)
            .expect("the transition is followed");
        assert_eq!(
            followed.events.first(),
            Some(&ObservedEvent::MomentReached {
                player: p(0),
                moment: MomentId::new("bell"),
            }),
            "seat {seat}"
        );
        let step = scene
            .ruleset
            .observed_step(
                &observer,
                &transition.state,
                followed.events,
                Some(followed.action),
                followed.state,
            )
            .expect("the Observed Step");
        let written = write_observed_step(&step);
        assert!(
            written.contains("\"kind\": \"moment_reached\""),
            "{written}"
        );
        assert_eq!(read_observed_step(&written), Ok(step), "seat {seat}");
    }
}
