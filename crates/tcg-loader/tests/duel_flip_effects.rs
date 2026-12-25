//! Acceptance tests for ticket #112 (ADR-0050): flip effects, the Duel Ruleset v5
//! (`meta.version: 6`). A Triggered Card Effect on `turned_face_up` fires when its own card is
//! turned face-up (a flip summon, a flip by an attack), wherever the card is when the Event is
//! scanned: never for a card that moves into a zone face-up, nor for a turn to face-down. Two
//! monsters carry one: `lantern_seer` (its controller draws 1 card) and `burrow_mole` (its
//! controller chooses a monster of the opponent's Monster Zone, face-down ones included, and sends
//! it to the Graveyard).
//!
//! The Duel scenarios load the real files, with the real catalog and sample decks, at the Opening
//! Position of Seed 0, where seat 0 is the Active Player in Main of Turn 1 and holds deck A, and
//! seat 1 holds deck B. A scene sets itself up by moving cards with Events (`Scene::put`,
//! `Scene::put_face_down`), which it also keeps, so that an Observer can follow them; the actions
//! under test are the real ones. The `turned_face_up` matcher is also run on the fixture ruleset
//! `fixtures/flip-ruleset.yaml`, whose actions turn a card both ways.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::declarative::{
    Action, Answer, Argument, CardInstanceId, DecisionKind, DeclarativeRuleset, Event, GameState,
    ObservedAction, ObservedAnswer, ObservedCard, ObservedPendingDecision, Observer, TakenArgument,
    Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{EventTrace, LegalActions, Observations, Ruleset, Transition};
use tcg_engine::ruleset_definition::{
    ActionId, CardTypeId, Face, FieldValue, PhaseId, PlayerStateId, StateName, ZoneId,
};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/duel-ruleset/duel-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/duel-ruleset/duel-catalog.yaml");
const DECK_A: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-a.yaml");
const DECK_B: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-b.yaml");

const FLIP_RULESET: &str = include_str!("fixtures/flip-ruleset.yaml");
const FLIP_CATALOG: &str = include_str!("fixtures/flip-catalog.yaml");
const FLIP_DECK: &str = include_str!("fixtures/flip-deck.yaml");

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

fn declared(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: p(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

fn answer(player: u32, card: CardInstanceId) -> Action {
    Action::Answer {
        player: p(player),
        answer: Answer::Card(card),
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

fn turned(card: CardInstanceId, face: Face) -> Event {
    Event::CardTurned { card, face }
}

fn card_state(card: CardInstanceId, state: &str, value: FieldValue) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new(state),
        value,
    }
}

fn attacked(card: CardInstanceId) -> Event {
    card_state(card, "attacked", FieldValue::Bool(true))
}

fn normal_summoned(seat: u32, value: bool) -> Event {
    Event::PlayerStateChanged {
        player: p(seat),
        state: PlayerStateId::new("normal_summoned"),
        value: FieldValue::Bool(value),
    }
}

fn life_changed(seat: u32, value: i64) -> Event {
    Event::PlayerStateChanged {
        player: p(seat),
        state: PlayerStateId::new("life_points"),
        value: FieldValue::Int(value),
    }
}

/// The three Events of a flip summon: the turn, the attack position and the lock.
fn flip_summon_events(monster: CardInstanceId) -> Vec<Event> {
    vec![
        turned(monster, Face::Up),
        card_state(monster, "position", text("attack")),
        card_state(monster, "position_fixed", FieldValue::Bool(true)),
    ]
}

fn text(value: &str) -> FieldValue {
    FieldValue::Text(value.to_string())
}

fn cards_in(state: &GameState, seat: u32, zone_id: &str) -> Vec<CardInstanceId> {
    state
        .zone(p(seat), &zone(zone_id))
        .unwrap_or_else(|| panic!("the zone `{zone_id}` exists"))
        .to_vec()
}

/// The top card of the deck of `seat`: the last of the ordered zone, which a draw takes.
fn top_of_deck(state: &GameState, seat: u32) -> CardInstanceId {
    *cards_in(state, seat, "deck")
        .last()
        .expect("the deck is not empty")
}

fn face(state: &GameState, card: CardInstanceId) -> Face {
    state.card(card).expect("the card exists").face()
}

fn position(state: &GameState, card: CardInstanceId) -> FieldValue {
    state
        .card(card)
        .expect("the card exists")
        .state_value(&StateName::new("position"))
        .expect("the card has a position")
        .clone()
}

fn life_points(state: &GameState, seat: u32) -> i64 {
    match state.player_state_value(p(seat), &PlayerStateId::new("life_points")) {
        Some(FieldValue::Int(value)) => *value,
        other => panic!("life_points is {other:?}"),
    }
}

fn end_turn(player: u32) -> Action {
    declared(player, "end_turn", &[])
}

fn flip_summon(card: CardInstanceId) -> Action {
    declared(0, "flip_summon", &[card])
}

fn fight(attacker: CardInstanceId, target: CardInstanceId) -> Action {
    declared(0, "attack", &[attacker, target])
}

/// Whether `event` is a `DecisionPending` for a Card Choice asked of `decider`.
fn is_card_choice_for(event: &Event, decider: PlayerId) -> bool {
    matches!(event, Event::DecisionPending { decider: asked, kind: DecisionKind::Card, .. } if *asked == decider)
}

/// The real Duel Ruleset with its two sample decks, at the Opening Position of Seed 0, the cards a
/// scenario has taken so far, and every Event the scene applied since the Game's Empty GameState.
struct Scene {
    ruleset: DeclarativeRuleset,
    empty: GameState,
    log: Vec<Event>,
    state: GameState,
    taken: Vec<CardInstanceId>,
}

impl Scene {
    fn new() -> Self {
        let definition = load_ruleset_definition(RULESET).expect("the Duel Ruleset loads");
        let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
        let ruleset = DeclarativeRuleset::new(definition, catalog);
        let decks: Vec<_> = [DECK_A, DECK_B]
            .iter()
            .map(|yaml| {
                load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                    .expect("the sample deck is legal")
            })
            .collect();
        let creation = ruleset
            .create_game(&decks, Seed(0))
            .expect("the decks create a game");
        Self {
            ruleset,
            empty: creation.empty,
            log: creation.opening.trace.events().to_vec(),
            state: creation.opening.state,
            taken: Vec::new(),
        }
    }

    /// The Card Definition id of `card`.
    fn definition(&self, card: CardInstanceId) -> String {
        self.state
            .card(card)
            .expect("the card exists")
            .definition()
            .as_str()
            .to_string()
    }

    fn owned_by(&self, seat: u32) -> Vec<CardInstanceId> {
        self.state
            .cards()
            .iter()
            .map(|card| card.id())
            .filter(|&id| self.state.card(id).map(|card| card.owner()) == Some(p(seat)))
            .filter(|id| !self.taken.contains(id))
            .collect()
    }

    /// Applies an Event that sets the scenario up, and keeps it.
    fn apply(&mut self, event: Event) {
        self.state
            .apply(&event)
            .expect("the scenario Event is accepted");
        self.log.push(event);
    }

    /// Moves `card` to the `to` zone of its owner, face-up, by an Event that sets the scenario up.
    fn put(&mut self, card: CardInstanceId, to: &str) {
        let from = self
            .state
            .zone_of(card)
            .expect("the card is in a zone")
            .clone();
        let player = self.state.card(card).expect("the card exists").owner();
        self.apply(Event::CardMoved {
            card,
            player,
            from,
            to: zone(to),
        });
    }

    /// Puts `card` in the Monster Zone of its owner face-down and in defence position, as a set
    /// monster is, but not having arrived this Turn (`position_fixed` stays false).
    fn put_face_down(&mut self, card: CardInstanceId) {
        let from = self
            .state
            .zone_of(card)
            .expect("the card is in a zone")
            .clone();
        let player = self.state.card(card).expect("the card exists").owner();
        self.apply(Event::CardMovedFaceDown {
            card,
            player,
            from,
            to: zone("monster_zone"),
        });
        self.apply(card_state(card, "position", text("defence")));
    }

    /// The first card of `seat` made from `definition` that the scenario has not taken, put in the
    /// `to` zone.
    fn named(&mut self, seat: u32, definition: &str, to: &str) -> CardInstanceId {
        let card = self
            .owned_by(seat)
            .into_iter()
            .find(|&id| self.definition(id) == definition)
            .unwrap_or_else(|| panic!("seat {seat} holds a `{definition}`"));
        self.taken.push(card);
        self.put(card, to);
        card
    }

    /// A monster of `definition` of `seat`, set up face-down in its Monster Zone.
    fn face_down(&mut self, seat: u32, definition: &str) -> CardInstanceId {
        let card = self.named(seat, definition, "hand");
        self.put_face_down(card);
        card
    }

    fn legal(&self, action: &Action) -> bool {
        self.ruleset.legal_actions(&self.state).contains(action)
    }

    fn take(&self, action: &Action) -> Transition<GameState, Event> {
        self.ruleset
            .transition(&self.state, action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"))
    }

    /// Takes the Action and goes on from the GameState it leads to.
    fn play(&mut self, action: &Action) {
        self.state = self.take(action).state;
    }

    /// An attack only pushes (ADR-0051): the Player with Priority, the defender, Passes, which
    /// resolves it. Takes `action`, asserts that it is only a push, takes the defender's Pass and
    /// returns what the attack did: the final state and the trace of the Pass without its first
    /// Event, the `ItemResolved` of the attack.
    fn resolve(&self, action: &Action) -> Transition<GameState, Event> {
        let pushed = self.take(action);
        assert!(
            matches!(pushed.trace.events(), [Event::ItemPushed { .. }]),
            "an attack only pushes: {:?}",
            pushed.trace.events()
        );
        let defender = pushed
            .state
            .priority()
            .expect("an attack opens the Response Window");
        let pass = Action::Pass { player: defender };
        let resolution = self
            .ruleset
            .transition(&pushed.state, &pass)
            .unwrap_or_else(|rejection| panic!("{pass:?} is rejected: {rejection:?}"));
        let Some((Event::ItemResolved { .. }, rest)) = resolution.trace.events().split_first()
        else {
            panic!(
                "a Pass starts with ItemResolved: {:?}",
                resolution.trace.events()
            );
        };
        Transition {
            state: resolution.state,
            trace: EventTrace::new(rest.to_vec()),
        }
    }

    /// Seat 0's Turn 3, in Battle: the two Players end their Turns, then seat 0 goes to Battle.
    fn go_to_seat_0_battle(&mut self) {
        self.play(&end_turn(0));
        self.play(&end_turn(1));
        self.play(&declared(0, "to_battle", &[]));
        assert_eq!(self.state.turn_number().map(|turn| turn.get()), Some(3));
        assert_eq!(self.state.active_player(), p(0));
    }

    /// The Observer of seat `seat`, which has followed every Event of the scene so far.
    fn observer(&self, seat: u32) -> Observer {
        self.ruleset
            .observer(Viewer::Player(p(seat)), &self.empty, &self.log)
            .expect("the Observer follows the scene")
    }
}

// ---- when `turned_face_up` fires

#[test]
fn turned_face_up_fires_on_a_flip_summon() {
    let mut scene = Scene::new();
    let seer = scene.face_down(0, "lantern_seer");
    let top = top_of_deck(&scene.state, 0);
    let hand_before = cards_in(&scene.state, 0, "hand").len();
    let deck_before = cards_in(&scene.state, 0, "deck").len();
    let action = flip_summon(seer);
    assert!(scene.legal(&action));

    let flipped = scene.take(&action);

    // The flip summon's own Events, then the flip effect's: its controller draws the top card.
    let mut expected = flip_summon_events(seer);
    expected.push(moved(top, 0, "deck", "hand"));
    assert_eq!(flipped.trace.events().to_vec(), expected);
    assert_eq!(cards_in(&flipped.state, 0, "hand").len(), hand_before + 1);
    assert_eq!(cards_in(&flipped.state, 0, "deck").len(), deck_before - 1);
    assert!(cards_in(&flipped.state, 0, "hand").contains(&top));
    assert_eq!(face(&flipped.state, seer), Face::Up);
    assert_eq!(cards_in(&flipped.state, 0, "monster_zone"), vec![seer]);
}

#[test]
fn turned_face_up_fires_on_a_flip_by_an_attack() {
    // Seat 0's Lantern Moth (ATK 400) attacks seat 1's face-down Lantern Seer (DEF 800): the Seer
    // is turned up and survives, and its flip effect makes seat 1 draw during seat 0's Turn.
    let mut scene = Scene::new();
    let attacker = scene.named(0, "lantern_moth", "monster_zone");
    let seer = scene.face_down(1, "lantern_seer");
    scene.go_to_seat_0_battle();
    let top = top_of_deck(&scene.state, 1);
    let hand_before = cards_in(&scene.state, 1, "hand").len();
    let deck_before = cards_in(&scene.state, 1, "deck").len();
    let action = fight(attacker, seer);
    assert!(scene.legal(&action));

    let hit = scene.resolve(&action);

    assert_eq!(
        hit.trace.events().to_vec(),
        vec![
            attacked(attacker),
            turned(seer, Face::Up),
            life_changed(0, 4000 - (800 - 400)),
            moved(top, 1, "deck", "hand"),
        ]
    );
    assert_eq!(hit.state.active_player(), p(0));
    assert_eq!(cards_in(&hit.state, 1, "hand").len(), hand_before + 1);
    assert_eq!(cards_in(&hit.state, 1, "deck").len(), deck_before - 1);
    assert_eq!(cards_in(&hit.state, 1, "monster_zone"), vec![seer]);
    assert_eq!(face(&hit.state, seer), Face::Up);
    assert_eq!(position(&hit.state, seer), text("defence"));
}

#[test]
fn turned_face_up_does_not_fire_on_a_face_up_move() {
    // A normal summon moves the card into the Monster Zone face-up (`CardMoved`): no flip effect.
    let mut scene = Scene::new();
    let seer = scene.named(0, "lantern_seer", "hand");
    let hand_before = cards_in(&scene.state, 0, "hand").len();
    let summoned = scene.take(&declared(0, "normal_summon", &[seer]));
    assert_eq!(
        summoned.trace.events().to_vec(),
        vec![
            moved(seer, 0, "hand", "monster_zone"),
            normal_summoned(0, true),
            card_state(seer, "position_fixed", FieldValue::Bool(true)),
        ]
    );
    assert_eq!(cards_in(&summoned.state, 0, "hand").len(), hand_before - 1);

    // A face-down Burrow Mole sent to the Graveyard by Breaking Bolt lands there face-up by a
    // `CardMoved` only: nothing is asked, though seat 0's monster would be a Candidate.
    let mut scene = Scene::new();
    scene.named(0, "ash_sprite", "monster_zone");
    let mole = scene.face_down(1, "burrow_mole");
    let bolt = scene.named(0, "breaking_bolt", "hand");
    let played = scene.take(&declared(0, "play_spell", &[bolt]));
    assert!(played
        .trace
        .events()
        .last()
        .is_some_and(|event| is_card_choice_for(event, p(0))));
    // Breaking Bolt's own Choice is the only thing pending, answered with the Mole.
    assert_eq!(
        scene.ruleset.legal_actions(&played.state),
        vec![answer(0, mole)]
    );
    let chosen = scene
        .ruleset
        .transition(&played.state, &answer(0, mole))
        .expect("the Answer is accepted");
    assert_eq!(
        chosen.trace.events().to_vec(),
        vec![
            Event::DecisionAnswered {
                player: p(0),
                answer: Answer::Card(mole),
            },
            moved(mole, 1, "monster_zone", "graveyard"),
        ]
    );
    assert!(chosen.state.pending_decision().is_none());
    assert_eq!(cards_in(&chosen.state, 1, "graveyard"), vec![mole]);
    assert_eq!(face(&chosen.state, mole), Face::Up);
}

#[test]
fn turned_face_up_does_not_fire_on_a_face_down_turn() {
    let definition = load_ruleset_definition(FLIP_RULESET).expect("the fixture ruleset loads");
    let catalog = load_card_catalog(&definition, FLIP_CATALOG).expect("the fixture catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<_> = (0..2)
        .map(|_| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), FLIP_DECK)
                .expect("the fixture deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    let mut state = ruleset
        .create_game(&decks, Seed(0))
        .expect("the decks create a game")
        .opening
        .state;
    // Seat 0 holds its two `seer` in the hand and its two `filler` in the deck: the top is the
    // last of the deck.
    let mut hand = cards_in(&state, 0, "hand");
    hand.sort();
    let [first, second] = hand[..] else {
        panic!("seat 0 holds two cards");
    };
    for card in [first, second] {
        assert_eq!(
            state.card(card).map(|card| card.definition().as_str()),
            Some("seer")
        );
    }
    let mut deck = cards_in(&state, 0, "deck");
    let (top, below) = (deck.pop().expect("a card"), deck.pop().expect("a card"));
    let mut play = |action: Action| -> Vec<Event> {
        let transition = ruleset
            .transition(&state, &action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"));
        state = transition.state;
        transition.trace.events().to_vec()
    };

    // Moved onto the field face-down (`CardMovedFaceDown`): no trigger.
    assert_eq!(
        play(declared(0, "place_down", &[first])),
        vec![moved_face_down(first, 0, "hand", "field")]
    );
    // Moved onto the field face-up (`CardMoved`): no trigger.
    assert_eq!(
        play(declared(0, "place_up", &[second])),
        vec![moved(second, 0, "hand", "field")]
    );
    // Turned face-down (`CardTurned` to `down`): no trigger.
    assert_eq!(
        play(declared(0, "turn_down", &[second])),
        vec![turned(second, Face::Down)]
    );
    // Control: the same card turned face-up draws the top card.
    assert_eq!(
        play(declared(0, "turn_up", &[second])),
        vec![turned(second, Face::Up), moved(top, 0, "deck", "hand")]
    );
    // And the other one, turned up from face-down on the field, draws the next.
    assert_eq!(
        play(declared(0, "turn_up", &[first])),
        vec![turned(first, Face::Up), moved(below, 0, "deck", "hand")]
    );
}

#[test]
fn turned_face_up_does_not_fire_without_an_active_zone() {
    // The fixture ruleset with its `effects` block removed declares no Active Zone, so no Card
    // Effect is ever active and no trigger is eligible, `turned_face_up` included (ADR-0023).
    let without_zone = FLIP_RULESET.replace("effects:\n  active_zone: field\n\n", "");
    assert_ne!(without_zone, FLIP_RULESET, "the block is removed");
    let definition = load_ruleset_definition(&without_zone).expect("the ruleset loads");
    assert!(definition.effects_active_zones().is_empty());
    let catalog = load_card_catalog(&definition, FLIP_CATALOG).expect("the fixture catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<_> = (0..2)
        .map(|_| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), FLIP_DECK)
                .expect("the fixture deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    let state = ruleset
        .create_game(&decks, Seed(0))
        .expect("the decks create a game")
        .opening
        .state;
    let seer = *cards_in(&state, 0, "hand")
        .iter()
        .min()
        .expect("seat 0 holds a seer");
    let set = ruleset
        .transition(&state, &declared(0, "place_down", &[seer]))
        .expect("the seer is set");
    let turned_up = ruleset
        .transition(&set.state, &declared(0, "turn_up", &[seer]))
        .expect("the seer is turned up");

    // Only the `CardTurned`: the flip effect draws nothing.
    assert_eq!(
        turned_up.trace.events().to_vec(),
        vec![turned(seer, Face::Up)]
    );
    assert_eq!(
        cards_in(&turned_up.state, 0, "deck"),
        cards_in(&set.state, 0, "deck")
    );
}

// ---- the flip and the destruction of the same attack

#[test]
fn a_flipped_monster_destroyed_by_the_attack_that_flipped_it_still_resolves_its_flip_effect() {
    // Seat 0's Thorn Knight (ATK 1800) destroys seat 1's face-down Lantern Seer (DEF 800). The Seer
    // is in the Graveyard when its flip effect runs, and seat 1 draws all the same.
    let mut scene = Scene::new();
    let attacker = scene.named(0, "thorn_knight", "monster_zone");
    let seer = scene.face_down(1, "lantern_seer");
    scene.go_to_seat_0_battle();
    let top = top_of_deck(&scene.state, 1);
    let hand_before = cards_in(&scene.state, 1, "hand").len();

    let hit = scene.resolve(&fight(attacker, seer));

    assert_eq!(
        hit.trace.events().to_vec(),
        vec![
            attacked(attacker),
            turned(seer, Face::Up),
            moved(seer, 1, "monster_zone", "graveyard"),
            moved(top, 1, "deck", "hand"),
        ]
    );
    assert_eq!(cards_in(&hit.state, 1, "graveyard"), vec![seer]);
    assert!(cards_in(&hit.state, 1, "monster_zone").is_empty());
    assert_eq!(cards_in(&hit.state, 1, "hand").len(), hand_before + 1);
    assert_eq!(life_points(&hit.state, 0), 4000);
    assert_eq!(life_points(&hit.state, 1), 4000);
}

// ---- Burrow Mole's Choice

#[test]
fn burrow_moles_choice_lists_the_opponents_face_down_monsters_by_handle() {
    // Seat 1 holds a face-down Reed Stalker (the lower Card Instance Id) and a face-up Ember Fox.
    let mut scene = Scene::new();
    let mole = scene.face_down(0, "burrow_mole");
    let hidden = scene.face_down(1, "reed_stalker");
    let visible = scene.named(1, "ember_fox", "monster_zone");
    assert!(hidden < visible);
    let mut observer = scene.observer(0);

    let action = flip_summon(mole);
    assert!(scene.legal(&action));
    let transition = scene.take(&action);
    let events = transition.trace.events();
    assert_eq!(events[..3].to_vec(), flip_summon_events(mole));
    assert_eq!(events.len(), 4);
    assert!(is_card_choice_for(&events[3], p(0)));
    scene
        .ruleset
        .follow_transition(&mut observer, &scene.state, &action, &transition)
        .expect("seat 0's Observer follows the flip summon");
    let state = transition.state;

    // The Pending Decision asks the mole's controller; the candidates are both monsters of the
    // opponent, by ascending Card Instance Id.
    let pending = state.pending_decision().expect("a Choice is pending");
    assert_eq!(pending.decider(), p(0));
    assert_eq!(pending.kind(), DecisionKind::Card);
    assert_eq!(
        scene.ruleset.legal_actions(&state),
        vec![answer(0, hidden), answer(0, visible)]
    );

    // The Observed Listing Order puts the Visible Card first and the Concealed Card after it, so
    // that the position of the face-down one among the Answers says nothing of its identity.
    let handle_hidden = observer
        .observed_card(hidden)
        .expect("seat 0 holds a handle");
    let handle_visible = observer
        .observed_card(visible)
        .expect("seat 0 holds a handle");
    let observed_answer = |handle: ObservedCard| ObservedAction::Answer {
        player: p(0),
        answer: ObservedAnswer::Card(TakenArgument::Card(handle)),
    };
    assert_eq!(
        scene.ruleset.observed_legal_actions(&observer, &state),
        Ok(vec![
            observed_answer(handle_visible),
            observed_answer(handle_hidden),
        ])
    );

    // Seat 0 observes the face-down monster as a Concealed Card: its owner, card type, face and
    // instance state, and no definition; the face-up one is a Visible Card.
    let observed = scene
        .ruleset
        .observe(&observer, &state)
        .expect("seat 0 observes the GameState");
    assert_eq!(
        observed.pending_decision(),
        Some(&ObservedPendingDecision {
            decider: p(0),
            kind: DecisionKind::Card,
        })
    );
    assert!(observed.card(handle_hidden).is_none());
    let concealed = observed
        .concealed_card(handle_hidden)
        .expect("the face-down monster is a Concealed Card");
    assert_eq!(concealed.owner(), p(1));
    assert_eq!(concealed.card_type(), &CardTypeId::new("monster"));
    assert_eq!(concealed.face(), Face::Down);
    assert_eq!(
        concealed.state(),
        state.card(hidden).expect("the card exists").state()
    );
    let seen = observed
        .card(handle_visible)
        .expect("the face-up monster is a Visible Card");
    assert_eq!(seen.definition().as_str(), "ember_fox");

    // Answering with the handle of the Concealed Card sends that monster to the Graveyard.
    let translated = scene
        .ruleset
        .translate_action(&observer, &observed_answer(handle_hidden))
        .expect("the handle is held");
    assert_eq!(translated, answer(0, hidden));
    let chosen = scene
        .ruleset
        .transition(&state, &translated)
        .expect("the Answer is accepted");
    assert_eq!(
        chosen.trace.events().to_vec(),
        vec![
            Event::DecisionAnswered {
                player: p(0),
                answer: Answer::Card(hidden),
            },
            moved(hidden, 1, "monster_zone", "graveyard"),
        ]
    );
    assert!(chosen.state.pending_decision().is_none());
    assert_eq!(cards_in(&chosen.state, 1, "graveyard"), vec![hidden]);
    assert_eq!(cards_in(&chosen.state, 1, "monster_zone"), vec![visible]);
}

#[test]
fn burrow_mole_does_nothing_when_the_opponent_has_no_monster() {
    let mut scene = Scene::new();
    let mole = scene.face_down(0, "burrow_mole");
    // Its controller's own monster is not a Candidate.
    scene.named(0, "ash_sprite", "monster_zone");
    assert!(cards_in(&scene.state, 1, "monster_zone").is_empty());

    let flipped = scene.take(&flip_summon(mole));

    // Nothing is asked: the Events are exactly the flip summon's.
    assert_eq!(flipped.trace.events().to_vec(), flip_summon_events(mole));
    assert!(flipped.state.pending_decision().is_none());
    assert_eq!(flipped.state.deciding_player(), p(0));
}

#[test]
fn a_flip_effect_paused_in_the_opponents_turn_is_answered_by_its_controller() {
    // Seat 0's Thorn Knight (ATK 1800) destroys seat 1's face-down Burrow Mole (DEF 400): the
    // Mole's flip effect asks seat 1, its controller, though it is seat 0's Turn.
    let mut scene = Scene::new();
    let attacker = scene.named(0, "thorn_knight", "monster_zone");
    let other = scene.named(0, "ember_fox", "monster_zone");
    let mole = scene.face_down(1, "burrow_mole");
    scene.go_to_seat_0_battle();

    let hit = scene.resolve(&fight(attacker, mole));
    let events = hit.trace.events();
    assert_eq!(
        events[..3].to_vec(),
        vec![
            attacked(attacker),
            turned(mole, Face::Up),
            moved(mole, 1, "monster_zone", "graveyard"),
        ]
    );
    assert_eq!(events.len(), 4);
    assert!(is_card_choice_for(&events[3], p(1)));
    let state = hit.state;

    // Seat 1 is asked; seat 0 has no Legal Action; seat 1's are the Answers, by ascending id.
    let pending = state.pending_decision().expect("a Choice is pending");
    assert_eq!(pending.decider(), p(1));
    assert_eq!(pending.kind(), DecisionKind::Card);
    assert_eq!(state.active_player(), p(0));
    assert_eq!(state.deciding_player(), p(1));
    let listed = scene.ruleset.legal_actions(&state);
    assert!(listed.iter().all(|action| action.player() == p(1)));
    assert!(other < attacker);
    assert_eq!(listed, vec![answer(1, other), answer(1, attacker)]);

    // Seat 1 answers with the attacker: it goes to seat 0's Graveyard.
    let chosen = scene
        .ruleset
        .transition(&state, &answer(1, attacker))
        .expect("the Answer is accepted");
    assert_eq!(
        chosen.trace.events().to_vec(),
        vec![
            Event::DecisionAnswered {
                player: p(1),
                answer: Answer::Card(attacker),
            },
            moved(attacker, 0, "monster_zone", "graveyard"),
        ]
    );
    let after = chosen.state;
    assert!(after.pending_decision().is_none());
    assert_eq!(cards_in(&after, 0, "graveyard"), vec![attacker]);
    assert_eq!(cards_in(&after, 1, "graveyard"), vec![mole]);

    // Seat 0 then acts again in its Battle: its other monster attacks directly.
    assert_eq!(after.active_player(), p(0));
    assert_eq!(after.phase(), Some(&PhaseId::new("battle")));
    assert_eq!(after.deciding_player(), p(0));
    assert!(scene
        .ruleset
        .legal_actions(&after)
        .contains(&declared(0, "direct_attack", &[other])));
}
