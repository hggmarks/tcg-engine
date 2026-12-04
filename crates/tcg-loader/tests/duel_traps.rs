//! Acceptance tests for ticket #113 (ADR-0051): traps, the Duel Ruleset v6 (`meta.version: 7`).
//!
//! The engine side: an Activate on a face-down card turns it face-up as the first Event of the
//! transition (Reveal on Activate), and an ability param `from_item_below` binds the card that the
//! Stack Item directly below binds to a named param. The Duel side: `attack` and `direct_attack`
//! open a Response Window with `abilities: true` and no window actions, the card type `trap`, the
//! Main Action `set_trap`, and two traps, `ambush_snare` (the attacker goes to the Graveyard) and
//! `rallying_cry` (its controller gains 1000 Life Points). A trap's first cost step moves it to the
//! Graveyard, so it ends there whether its item resolves or Fizzles.
//!
//! The scenarios load the real files, with the real catalog and sample decks, at the Opening
//! Position of Seed 0, where seat 0 is the Active Player in Main of Turn 1 and holds deck A, and
//! seat 1 holds deck B. A scene sets itself up by moving cards with Events (`Scene::put`,
//! `Scene::trap`), which it also keeps, so that an Observer can follow them; the actions under test
//! are the real ones. The usual battle: seat 0's `ember_fox` (ATK 1200) in its Monster Zone attacks
//! seat 1's `iron_beetle` (ATK 1300), in Turn 3, in Battle. Seat 1's traps are set face-down in its
//! Spell/Trap Zone, as they are after an earlier Turn (`set_this_turn` is false).
//!
//! The Event Traces are asserted whole, as literals read off the rules, never computed by the code
//! under test.

use tcg_engine::card_catalog::CardId;
use tcg_engine::declarative::{
    Action, Argument, BoundCard, CardInstanceId, DeclarativeRuleset, Event, GameState,
    ObservedBoundCard, ObservedEvent, ObservedStackItem, ObservedStackSource, Observer, Rejection,
    StackItem, StackSource, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset, Transition};
use tcg_engine::ruleset_definition::{
    ActionId, CardTypeId, Face, FieldValue, ParamName, PlayerStateId, StateName, ZoneId,
};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/duel-ruleset/duel-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/duel-ruleset/duel-catalog.yaml");
const DECK_A: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-a.yaml");
const DECK_B: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-b.yaml");

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

fn param(name: &str) -> ParamName {
    ParamName::new(name)
}

fn text(value: &str) -> FieldValue {
    FieldValue::Text(value.to_string())
}

fn declared(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: p(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

fn pass(player: u32) -> Action {
    Action::Pass { player: p(player) }
}

fn activate(player: u32, card: CardInstanceId) -> Action {
    Action::Activate {
        player: p(player),
        card,
        ability: 0,
    }
}

fn end_turn(player: u32) -> Action {
    declared(player, "end_turn", &[])
}

fn attack(attacker: CardInstanceId, target: CardInstanceId) -> Action {
    declared(0, "attack", &[attacker, target])
}

fn direct_attack(player: u32, attacker: CardInstanceId) -> Action {
    declared(player, "direct_attack", &[attacker])
}

fn set_trap(card: CardInstanceId) -> Action {
    declared(0, "set_trap", &[card])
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

fn set_this_turn(card: CardInstanceId, value: bool) -> Event {
    card_state(card, "set_this_turn", FieldValue::Bool(value))
}

fn life_changed(seat: u32, value: i64) -> Event {
    Event::PlayerStateChanged {
        player: p(seat),
        state: PlayerStateId::new("life_points"),
        value: FieldValue::Int(value),
    }
}

fn pushed(item: StackItem) -> Event {
    Event::ItemPushed { item }
}

fn resolved(item: StackItem) -> Event {
    Event::ItemResolved { item }
}

fn fizzled(item: StackItem) -> Event {
    Event::ItemFizzled { item }
}

fn bound(name: &str, card: CardInstanceId, zone_id: &str, left: bool) -> BoundCard {
    BoundCard {
        param: param(name),
        card,
        zone: zone(zone_id),
        left,
    }
}

/// The Stack Item of seat 0's `attack(attacker, target)`; the flags are set once that card left.
fn attack_item(
    attacker: CardInstanceId,
    target: CardInstanceId,
    attacker_left: bool,
    target_left: bool,
) -> StackItem {
    StackItem {
        controller: p(0),
        source: StackSource::Action(ActionId::new("attack")),
        bound: vec![
            bound("attacker", attacker, "monster_zone", attacker_left),
            bound("target", target, "monster_zone", target_left),
        ],
    }
}

/// The Stack Item of `direct_attack(attacker)` of `seat`.
fn direct_item(seat: u32, attacker: CardInstanceId, left: bool) -> StackItem {
    StackItem {
        controller: p(seat),
        source: StackSource::Action(ActionId::new("direct_attack")),
        bound: vec![bound("attacker", attacker, "monster_zone", left)],
    }
}

/// The Stack Item of the ability of `trap` (a `rallying_cry`, which binds nothing else) used by
/// `seat`: it binds the trap as `self`, in the Graveyard, where its cost moved it.
fn cry_item(seat: u32, trap: CardInstanceId) -> StackItem {
    StackItem {
        controller: p(seat),
        source: StackSource::Ability {
            card: trap,
            ability: 0,
        },
        bound: vec![bound("self", trap, "graveyard", false)],
    }
}

/// The Stack Item of the ability of `trap` (an `ambush_snare`) used by `seat`: `self` in the
/// Graveyard, then the `attacker` it binds from the item below, in the Monster Zone.
fn snare_item(
    seat: u32,
    trap: CardInstanceId,
    attacker: CardInstanceId,
    attacker_left: bool,
) -> StackItem {
    StackItem {
        controller: p(seat),
        source: StackSource::Ability {
            card: trap,
            ability: 0,
        },
        bound: vec![
            bound("self", trap, "graveyard", false),
            bound("attacker", attacker, "monster_zone", attacker_left),
        ],
    }
}

fn cards_in(state: &GameState, seat: u32, zone_id: &str) -> Vec<CardInstanceId> {
    state
        .zone(p(seat), &zone(zone_id))
        .unwrap_or_else(|| panic!("the zone `{zone_id}` exists"))
        .to_vec()
}

fn face(state: &GameState, card: CardInstanceId) -> Face {
    state.card(card).expect("the card exists").face()
}

fn instance_state(state: &GameState, card: CardInstanceId, name: &str) -> FieldValue {
    state
        .card(card)
        .expect("the card exists")
        .state_value(&StateName::new(name))
        .unwrap_or_else(|| panic!("the card has `{name}`"))
        .clone()
}

fn life_points(state: &GameState, seat: u32) -> i64 {
    match state.player_state_value(p(seat), &PlayerStateId::new("life_points")) {
        Some(FieldValue::Int(value)) => *value,
        other => panic!("life_points is {other:?}"),
    }
}

/// The real Duel Ruleset with its two sample decks, at the Opening Position of Seed 0, the cards a
/// scenario has taken so far, and every Event the scene applied or took since the Game's Empty
/// GameState.
struct Scene {
    ruleset: DeclarativeRuleset,
    empty: GameState,
    log: Vec<Event>,
    state: GameState,
    taken: Vec<CardInstanceId>,
}

/// The two Observers of a scene, seat 0's and seat 1's, which follow what the scene does.
struct Watch {
    observers: [Observer; 2],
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

    /// A trap of `definition` of `seat`, set face-down in its Spell/Trap Zone, as it is after an
    /// earlier Turn: `set_this_turn` is still false.
    fn trap(&mut self, seat: u32, definition: &str) -> CardInstanceId {
        let card = self.named(seat, definition, "hand");
        self.apply(moved_face_down(card, seat, "hand", "spell_trap_zone"));
        card
    }

    fn legal(&self, action: &Action) -> bool {
        self.ruleset.legal_actions(&self.state).contains(action)
    }

    fn rejection(&self, action: &Action) -> Rejection {
        match self.ruleset.transition(&self.state, action) {
            Err(rejection) => rejection,
            Ok(_) => panic!("{action:?} is accepted, a rejection was expected"),
        }
    }

    fn take(&self, action: &Action) -> Transition<GameState, Event> {
        self.ruleset
            .transition(&self.state, action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"))
    }

    /// Takes the Action, keeps its Events and goes on from the GameState it leads to; returns them.
    fn play(&mut self, action: &Action) -> Vec<Event> {
        let transition = self.take(action);
        let events = transition.trace.events().to_vec();
        self.log.extend(events.iter().cloned());
        self.state = transition.state;
        events
    }

    /// Takes the Action as `play` does, and makes both Observers follow it; returns what each of
    /// the two Viewers observed, seat 0 first.
    fn play_watched(&mut self, watch: &mut Watch, action: &Action) -> [Vec<ObservedEvent>; 2] {
        let transition = self.take(action);
        let mut seen = [Vec::new(), Vec::new()];
        for (seat, observer) in watch.observers.iter_mut().enumerate() {
            seen[seat] = self
                .ruleset
                .follow_transition(observer, &self.state, action, &transition)
                .expect("the Observer follows the transition")
                .events;
        }
        self.log.extend(transition.trace.events().iter().cloned());
        self.state = transition.state;
        seen
    }

    fn watch(&self) -> Watch {
        let observer = |seat: u32| {
            self.ruleset
                .observer(Viewer::Player(p(seat)), &self.empty, &self.log)
                .expect("the Observer follows the scene")
        };
        Watch {
            observers: [observer(0), observer(1)],
        }
    }

    /// Seat 0's Turn 3, in Main: the two Players end their Turns.
    fn go_to_seat_0_main(&mut self) {
        self.play(&end_turn(0));
        self.play(&end_turn(1));
        assert_eq!(self.state.turn_number().map(|turn| turn.get()), Some(3));
        assert_eq!(self.state.active_player(), p(0));
    }

    /// Seat 0's Turn 3, in Battle.
    fn go_to_seat_0_battle(&mut self) {
        self.go_to_seat_0_main();
        self.play(&declared(0, "to_battle", &[]));
    }
}

/// A battle: seat 0's attacker and, unless it is a direct attack, seat 1's target, both in their
/// Monster Zones, the traps each seat has set, and the Game in Seat 0's Battle of Turn 3.
struct Battle {
    scene: Scene,
    attacker: CardInstanceId,
    target: CardInstanceId,
    /// Seat 0's traps, then seat 1's, each in the order given.
    traps: [Vec<CardInstanceId>; 2],
}

impl Battle {
    /// A battle with a target; `traps` are the definitions each seat has set.
    fn new(traps: [&[&str]; 2]) -> Self {
        Self::arranged(traps, true)
    }

    /// A battle without a target: seat 1 has no monster, so the attack is a direct one.
    fn direct(traps: [&[&str]; 2]) -> Self {
        Self::arranged(traps, false)
    }

    fn arranged(traps: [&[&str]; 2], with_target: bool) -> Self {
        let mut scene = Scene::new();
        let attacker = scene.named(0, "ember_fox", "monster_zone");
        let target = if with_target {
            scene.named(1, "iron_beetle", "monster_zone")
        } else {
            CardInstanceId(0)
        };
        let mut set = [Vec::new(), Vec::new()];
        for (seat, definitions) in [0u32, 1].into_iter().zip(traps) {
            for definition in definitions {
                set[seat as usize].push(scene.trap(seat, definition));
            }
        }
        scene.go_to_seat_0_battle();
        Self {
            scene,
            attacker,
            target,
            traps: set,
        }
    }

    fn attack(&mut self) -> Vec<Event> {
        let action = attack(self.attacker, self.target);
        self.scene.play(&action)
    }
}

// ---- Reveal on Activate

#[test]
fn activating_a_face_down_card_turns_it_face_up_first() {
    // Seat 1 answers seat 0's attack with its face-down `rallying_cry`: the whole trace is the
    // turn, the cost that moves the trap to the Graveyard, and the push.
    let mut battle = Battle::new([&[], &["rallying_cry"]]);
    let cry = battle.traps[1][0];
    battle.attack();
    assert_eq!(face(&battle.scene.state, cry), Face::Down);
    let action = activate(1, cry);
    assert!(battle.scene.legal(&action));

    let events = battle.scene.play(&action);

    assert_eq!(
        events,
        vec![
            turned(cry, Face::Up),
            moved(cry, 1, "spell_trap_zone", "graveyard"),
            pushed(cry_item(1, cry)),
        ]
    );
    assert_eq!(face(&battle.scene.state, cry), Face::Up);

    // The same trap face-up in the zone (it moved there by a `CardMoved`, which lands face-up) has
    // no turn to make: the trace is the cost and the push.
    let mut battle = Battle::new([&[], &[]]);
    let cry = battle.scene.named(1, "rallying_cry", "spell_trap_zone");
    assert_eq!(face(&battle.scene.state, cry), Face::Up);
    battle.attack();
    let events = battle.scene.play(&activate(1, cry));
    assert_eq!(
        events,
        vec![
            moved(cry, 1, "spell_trap_zone", "graveyard"),
            pushed(cry_item(1, cry)),
        ]
    );
}

#[test]
fn the_opponent_sees_a_revealed_card_before_the_item_is_pushed() {
    let mut battle = Battle::new([&[], &["rallying_cry"]]);
    let cry = battle.traps[1][0];
    let mut watch = battle.scene.watch();
    let action = attack(battle.attacker, battle.target);
    battle.scene.play_watched(&mut watch, &action);
    let handle_of_opponent = watch.observers[0]
        .observed_card(cry)
        .expect("seat 0 holds a handle for the face-down card");
    let handle_of_owner = watch.observers[1]
        .observed_card(cry)
        .expect("seat 1 holds a handle for its own card");

    let [by_opponent, by_owner] = battle.scene.play_watched(&mut watch, &activate(1, cry));

    // The opponent learns the definition by the reveal, which comes before the push; its item
    // shows the card by the same handle, in the Graveyard.
    let item = |handle| ObservedStackItem {
        controller: p(1),
        source: ObservedStackSource::Ability {
            card: Some(handle),
            ability: 0,
        },
        bound: vec![ObservedBoundCard {
            param: param("self"),
            zone: zone("graveyard"),
            card: Some(handle),
        }],
    };
    assert_eq!(
        by_opponent,
        vec![
            ObservedEvent::ConcealedCardTurnedFaceUp {
                card: handle_of_opponent,
                definition: CardId::new("rallying_cry"),
            },
            ObservedEvent::CardMoved {
                card: handle_of_opponent,
                player: p(1),
                from: zone("spell_trap_zone"),
                to: zone("graveyard"),
            },
            ObservedEvent::ItemPushed {
                item: item(handle_of_opponent)
            },
        ]
    );
    // Its owner knew the card: the turn is a plain one.
    assert_eq!(
        by_owner,
        vec![
            ObservedEvent::CardTurned {
                card: handle_of_owner,
                face: Face::Up,
            },
            ObservedEvent::CardMoved {
                card: handle_of_owner,
                player: p(1),
                from: zone("spell_trap_zone"),
                to: zone("graveyard"),
            },
            ObservedEvent::ItemPushed {
                item: item(handle_of_owner)
            },
        ]
    );
}

// ---- from_item_below

#[test]
fn an_ability_param_binds_the_card_of_the_item_below() {
    let mut battle = Battle::new([&[], &["ambush_snare"]]);
    let snare = battle.traps[1][0];
    battle.attack();

    let events = battle.scene.play(&activate(1, snare));

    // `self` is in the Graveyard, where the cost moved it; the attacker is the card the attack
    // below binds to `attacker`, in the Monster Zone.
    let item = snare_item(1, snare, battle.attacker, false);
    assert_eq!(
        item.bound,
        vec![
            bound("self", snare, "graveyard", false),
            bound("attacker", battle.attacker, "monster_zone", false),
        ]
    );
    assert_eq!(
        events,
        vec![
            turned(snare, Face::Up),
            moved(snare, 1, "spell_trap_zone", "graveyard"),
            pushed(item.clone()),
        ]
    );
    assert_eq!(
        battle.scene.state.stack().to_vec(),
        vec![
            attack_item(battle.attacker, battle.target, false, false),
            item
        ]
    );
}

#[test]
fn an_ability_param_without_a_card_below_is_not_listed() {
    // The top item is a `rallying_cry`, which binds no `attacker`: seat 0's snare is not listed,
    // and a direct Activate is rejected with the param and the param it names, changing nothing.
    let mut battle = Battle::new([&["ambush_snare"], &["rallying_cry"]]);
    let (snare, cry) = (battle.traps[0][0], battle.traps[1][0]);
    battle.attack();
    battle.scene.play(&activate(1, cry));
    assert_eq!(battle.scene.state.priority(), Some(p(0)));
    assert_eq!(
        battle.scene.ruleset.legal_actions(&battle.scene.state),
        vec![pass(0)]
    );
    let before = battle.scene.state.clone();
    assert_eq!(
        battle.scene.rejection(&activate(0, snare)),
        Rejection::NoCardBelow {
            param: param("attacker"),
            below: param("attacker"),
        }
    );
    assert_eq!(battle.scene.state, before);
    assert_eq!(
        battle
            .scene
            .ruleset
            .transition(&before, &activate(0, snare)),
        Err(Rejection::NoCardBelow {
            param: param("attacker"),
            below: param("attacker"),
        })
    );

    // The card below has left: seat 1's first snare resolves and sends the attacker to the
    // Graveyard; the second is not bindable, for the item below binds a card that left.
    let mut battle = Battle::new([&[], &["ambush_snare", "ambush_snare"]]);
    let (first, second) = (battle.traps[1][0], battle.traps[1][1]);
    battle.attack();
    battle.scene.play(&activate(1, first));
    battle.scene.play(&pass(0));
    assert_eq!(
        cards_in(&battle.scene.state, 0, "graveyard"),
        vec![battle.attacker]
    );
    assert_eq!(battle.scene.state.priority(), Some(p(1)));
    assert_eq!(
        battle.scene.ruleset.legal_actions(&battle.scene.state),
        vec![pass(1)]
    );
    assert_eq!(
        battle.scene.rejection(&activate(1, second)),
        Rejection::NoCardBelow {
            param: param("attacker"),
            below: param("attacker"),
        }
    );
}

#[test]
fn the_observed_stack_item_shows_the_card_bound_from_below() {
    let mut battle = Battle::new([&[], &["ambush_snare"]]);
    let snare = battle.traps[1][0];
    let mut watch = battle.scene.watch();
    let action = attack(battle.attacker, battle.target);
    battle.scene.play_watched(&mut watch, &action);
    battle.scene.play_watched(&mut watch, &activate(1, snare));

    for seat in [0usize, 1] {
        let observer = &watch.observers[seat];
        let handle = |card| {
            observer
                .observed_card(card)
                .expect("the Viewer holds a handle")
        };
        let (attacker, target, snare_handle) = (
            handle(battle.attacker),
            handle(battle.target),
            handle(snare),
        );
        let observed = battle
            .scene
            .ruleset
            .observe(observer, &battle.scene.state)
            .expect("the Viewer observes the GameState");
        let bound = |name: &str, zone_id: &str, card| ObservedBoundCard {
            param: param(name),
            zone: zone(zone_id),
            card,
        };
        let expected = vec![
            ObservedStackItem {
                controller: p(0),
                source: ObservedStackSource::Action(ActionId::new("attack")),
                bound: vec![
                    bound("attacker", "monster_zone", Some(attacker)),
                    bound("target", "monster_zone", Some(target)),
                ],
            },
            ObservedStackItem {
                controller: p(1),
                source: ObservedStackSource::Ability {
                    card: Some(snare_handle),
                    ability: 0,
                },
                bound: vec![
                    bound("self", "graveyard", Some(snare_handle)),
                    bound("attacker", "monster_zone", Some(attacker)),
                ],
            },
        ];
        assert_eq!(observed.stack(), expected, "seat {seat}");
    }

    // The snare resolves: the attacker is in the Graveyard, so the items that bind it show no
    // card for `attacker`, and the snare item that resolved is gone.
    battle.scene.play_watched(&mut watch, &pass(0));
    for seat in [0usize, 1] {
        let observer = &watch.observers[seat];
        let target = observer.observed_card(battle.target).expect("a handle");
        let observed = battle
            .scene
            .ruleset
            .observe(observer, &battle.scene.state)
            .expect("the Viewer observes the GameState");
        assert_eq!(
            observed.stack(),
            vec![ObservedStackItem {
                controller: p(0),
                source: ObservedStackSource::Action(ActionId::new("attack")),
                bound: vec![
                    ObservedBoundCard {
                        param: param("attacker"),
                        zone: zone("monster_zone"),
                        card: None,
                    },
                    ObservedBoundCard {
                        param: param("target"),
                        zone: zone("monster_zone"),
                        card: Some(target),
                    },
                ],
            }],
            "seat {seat}"
        );
    }
}

// ---- the two Players answering each other

/// Seat 0 attacks, seat 1 answers with its `ambush_snare`, seat 0 answers that with its own: the
/// Stack is attack, snare A (seat 1's), snare B (seat 0's). Both snares bind the same attacker,
/// the second from the first. Seat 1 holds Priority.
struct Snares {
    battle: Battle,
    a: CardInstanceId,
    b: CardInstanceId,
}

fn snares() -> Snares {
    let mut battle = Battle::new([&["ambush_snare"], &["ambush_snare"]]);
    let (b, a) = (battle.traps[0][0], battle.traps[1][0]);
    battle.attack();
    assert!(battle.scene.legal(&activate(1, a)));
    battle.scene.play(&activate(1, a));
    assert_eq!(battle.scene.state.priority(), Some(p(0)));
    assert!(battle.scene.legal(&activate(0, b)));
    let events = battle.scene.play(&activate(0, b));
    assert_eq!(
        events,
        vec![
            turned(b, Face::Up),
            moved(b, 0, "spell_trap_zone", "graveyard"),
            pushed(snare_item(0, b, battle.attacker, false)),
        ]
    );
    Snares { battle, a, b }
}

#[test]
fn an_ability_fizzles_when_the_card_bound_from_below_has_left() {
    let mut war = snares();
    let attacker = war.battle.attacker;
    war.battle.scene.play(&pass(1));
    assert_eq!(war.battle.scene.state.priority(), Some(p(0)));

    // Snare A bound the attacker, which snare B sent to the Graveyard: `ItemFizzled` is alone, and
    // the item is shown as it was, its `attacker` marked as left.
    let events = war.battle.scene.play(&pass(0));

    assert_eq!(events, vec![fizzled(snare_item(1, war.a, attacker, true))]);
}

#[test]
fn a_trap_answered_by_a_trap_resolves_last_in_first_out() {
    let mut war = snares();
    let (a, b, attacker, target) = (war.a, war.b, war.battle.attacker, war.battle.target);
    let scene = &mut war.battle.scene;
    assert_eq!(
        scene.state.stack().to_vec(),
        vec![
            attack_item(attacker, target, false, false),
            snare_item(1, a, attacker, false),
            snare_item(0, b, attacker, false),
        ]
    );
    // Seat 0's own snare is on top, so Priority is seat 1's: it holds the only Legal Actions.
    assert_eq!(scene.state.priority(), Some(p(1)));
    assert_eq!(scene.ruleset.legal_actions(&scene.state), vec![pass(1)]);

    // First Pass: the top item, seat 0's snare B, resolves and sends the attacker away.
    assert_eq!(
        scene.play(&pass(1)),
        vec![
            resolved(snare_item(0, b, attacker, false)),
            moved(attacker, 0, "monster_zone", "graveyard"),
        ]
    );
    assert_eq!(scene.state.stack().len(), 2);
    assert_eq!(scene.state.priority(), Some(p(0)));

    // Second Pass: snare A Fizzles, for the card it bound has left.
    assert_eq!(
        scene.play(&pass(0)),
        vec![fizzled(snare_item(1, a, attacker, true))]
    );
    assert_eq!(scene.state.stack().len(), 1);
    assert_eq!(scene.state.priority(), Some(p(1)));

    // Third Pass: the attack Fizzles too; the window closes and seat 0 acts again.
    assert_eq!(
        scene.play(&pass(1)),
        vec![fizzled(attack_item(attacker, target, true, false))]
    );
    assert!(scene.state.stack().is_empty());
    assert_eq!(scene.state.priority(), None);
    assert_eq!(scene.state.deciding_player(), p(0));
    assert_eq!(life_points(&scene.state, 0), 4000);
    assert_eq!(life_points(&scene.state, 1), 4000);
}

// ---- the window

#[test]
fn an_attack_opens_the_response_window() {
    let mut battle = Battle::new([&[], &["ambush_snare", "rallying_cry"]]);
    let (snare, cry) = (battle.traps[1][0], battle.traps[1][1]);
    let action = attack(battle.attacker, battle.target);
    assert!(battle.scene.legal(&action));

    let events = battle.scene.play(&action);

    // The attack is pushed, with no cost Event; its own effects wait on the Stack.
    let item = attack_item(battle.attacker, battle.target, false, false);
    assert_eq!(events, vec![pushed(item.clone())]);
    let state = &battle.scene.state;
    assert_eq!(state.stack().to_vec(), vec![item]);
    assert_eq!(
        instance_state(state, battle.attacker, "attacked"),
        FieldValue::Bool(false)
    );
    // The defender holds Priority and its Legal Actions are exactly a Pass and the Activates of
    // the traps in its Spell/Trap Zone, in ascending Card Instance Id; the window lists no action.
    assert_eq!(state.priority(), Some(p(1)));
    assert_eq!(state.deciding_player(), p(1));
    let mut traps = [snare, cry];
    traps.sort();
    assert_eq!(
        battle.scene.ruleset.legal_actions(state),
        vec![pass(1), activate(1, traps[0]), activate(1, traps[1])]
    );
}

#[test]
fn a_direct_attack_opens_the_response_window() {
    let mut battle = Battle::direct([&[], &["ambush_snare", "rallying_cry"]]);
    let (snare, cry) = (battle.traps[1][0], battle.traps[1][1]);
    let action = direct_attack(0, battle.attacker);
    assert!(battle.scene.legal(&action));

    let events = battle.scene.play(&action);

    let item = direct_item(0, battle.attacker, false);
    assert_eq!(events, vec![pushed(item.clone())]);
    let state = &battle.scene.state;
    assert_eq!(state.stack().to_vec(), vec![item]);
    assert_eq!(state.priority(), Some(p(1)));
    let mut traps = [snare, cry];
    traps.sort();
    assert_eq!(
        battle.scene.ruleset.legal_actions(state),
        vec![pass(1), activate(1, traps[0]), activate(1, traps[1])]
    );

    // `ambush_snare` binds the attacker of a direct attack just as it does of an attack.
    battle.scene.play(&activate(1, snare));
    assert_eq!(
        battle.scene.state.stack().last().cloned(),
        Some(snare_item(1, snare, battle.attacker, false))
    );
}

#[test]
fn an_attack_resolved_from_the_stack_keeps_its_player_selectors() {
    // The defender's Pass resolves the attack, whose `player: active` and `player: opponent`
    // still name seat 0 and seat 1: a resolving item's acting Player is its controller.
    let resolve = |target: Option<(&str, Option<&str>)>| {
        let mut scene = Scene::new();
        let attacker = scene.named(0, "ember_fox", "monster_zone");
        let target = target.map(|(definition, position)| {
            let card = scene.named(1, definition, "monster_zone");
            if let Some(position) = position {
                scene.apply(card_state(card, "position", text(position)));
            }
            card
        });
        scene.go_to_seat_0_battle();
        let action = match target {
            Some(target) => attack(attacker, target),
            None => direct_attack(0, attacker),
        };
        assert!(scene.legal(&action));
        scene.play(&action);
        assert_eq!(scene.state.priority(), Some(p(1)));
        let events = scene.play(&pass(1));
        (scene, attacker, target, events)
    };

    // An attack-position target of lower ATK (400 against 1200): seat 1 loses 800, seat 0 nothing.
    let (scene, attacker, target, events) = resolve(Some(("lantern_moth", None)));
    let target = target.expect("a target");
    let item = attack_item(attacker, target, false, false);
    assert_eq!(
        events,
        vec![
            resolved(item),
            attacked(attacker),
            life_changed(1, 3200),
            moved(target, 1, "monster_zone", "graveyard"),
        ]
    );
    assert_eq!(
        (life_points(&scene.state, 0), life_points(&scene.state, 1)),
        (4000, 3200)
    );

    // An attack-position target of higher ATK (1300 against 1200): seat 0 loses 100, seat 1
    // nothing, and the attacker goes to the Graveyard.
    let (scene, attacker, target, events) = resolve(Some(("iron_beetle", None)));
    let target = target.expect("a target");
    assert_eq!(
        events,
        vec![
            resolved(attack_item(attacker, target, false, false)),
            attacked(attacker),
            life_changed(0, 3900),
            moved(attacker, 0, "monster_zone", "graveyard"),
        ]
    );
    assert_eq!(
        (life_points(&scene.state, 0), life_points(&scene.state, 1)),
        (3900, 4000)
    );

    // A defence-position target of DEF above the ATK (1900 against 1200): seat 0 loses 700.
    let (scene, attacker, target, events) = resolve(Some(("stone_sentry", Some("defence"))));
    let target = target.expect("a target");
    assert_eq!(
        events,
        vec![
            resolved(attack_item(attacker, target, false, false)),
            attacked(attacker),
            life_changed(0, 3300),
        ]
    );
    assert_eq!(
        (life_points(&scene.state, 0), life_points(&scene.state, 1)),
        (3300, 4000)
    );

    // A direct attack for 1200: seat 1 loses them.
    let (scene, attacker, _, events) = resolve(None);
    assert_eq!(
        events,
        vec![
            resolved(direct_item(0, attacker, false)),
            attacked(attacker),
            life_changed(1, 2800),
        ]
    );
    assert_eq!(
        (life_points(&scene.state, 0), life_points(&scene.state, 1)),
        (4000, 2800)
    );
}

// ---- the two traps

#[test]
fn ambush_snare_destroys_the_attacker_and_the_attack_fizzles() {
    let mut battle = Battle::new([&[], &["ambush_snare"]]);
    let snare = battle.traps[1][0];
    let (attacker, target) = (battle.attacker, battle.target);
    battle.attack();
    battle.scene.play(&activate(1, snare));
    let scene = &mut battle.scene;

    // Seat 0 passes: the snare resolves and sends the attacker to the Graveyard.
    assert_eq!(
        scene.play(&pass(0)),
        vec![
            resolved(snare_item(1, snare, attacker, false)),
            moved(attacker, 0, "monster_zone", "graveyard"),
        ]
    );
    assert_eq!(cards_in(&scene.state, 0, "graveyard"), vec![attacker]);

    // Seat 1 passes: the attack Fizzles, `ItemFizzled` alone, and no damage is dealt.
    assert_eq!(scene.state.priority(), Some(p(1)));
    assert_eq!(
        scene.play(&pass(1)),
        vec![fizzled(attack_item(attacker, target, true, false))]
    );
    assert!(scene.state.stack().is_empty());
    assert_eq!(cards_in(&scene.state, 1, "monster_zone"), vec![target]);
    assert_eq!(life_points(&scene.state, 0), 4000);
    assert_eq!(life_points(&scene.state, 1), 4000);
}

#[test]
fn rallying_cry_gives_its_controller_1000_life_points_and_the_attack_goes_on() {
    let mut battle = Battle::new([&[], &["rallying_cry"]]);
    let cry = battle.traps[1][0];
    let (attacker, target) = (battle.attacker, battle.target);
    battle.attack();
    battle.scene.play(&activate(1, cry));
    let scene = &mut battle.scene;

    // The defender's own trap resolves on seat 0's Pass: its controller, seat 1, gains 1000.
    assert_eq!(
        scene.play(&pass(0)),
        vec![resolved(cry_item(1, cry)), life_changed(1, 5000)]
    );
    // Then the attack resolves: 1200 against 1300, seat 0 loses 100 and its attacker is destroyed.
    assert_eq!(
        scene.play(&pass(1)),
        vec![
            resolved(attack_item(attacker, target, false, false)),
            attacked(attacker),
            life_changed(0, 3900),
            moved(attacker, 0, "monster_zone", "graveyard"),
        ]
    );
    assert_eq!(life_points(&scene.state, 1), 5000);
}

#[test]
fn a_trap_ends_in_the_graveyard_after_it_resolves() {
    let mut battle = Battle::new([&[], &["rallying_cry"]]);
    let cry = battle.traps[1][0];
    battle.attack();
    battle.scene.play(&activate(1, cry));
    // Through its cost it is in the Graveyard before the item resolves, face-up, never left in
    // the Spell/Trap Zone, and it stays there when the item resolves.
    assert_eq!(cards_in(&battle.scene.state, 1, "graveyard"), vec![cry]);
    assert!(cards_in(&battle.scene.state, 1, "spell_trap_zone").is_empty());
    battle.scene.play(&pass(0));
    assert_eq!(cards_in(&battle.scene.state, 1, "graveyard"), vec![cry]);
    assert_eq!(face(&battle.scene.state, cry), Face::Up);
    assert!(cards_in(&battle.scene.state, 1, "spell_trap_zone").is_empty());
}

#[test]
fn a_trap_ends_in_the_graveyard_after_it_fizzles() {
    let mut war = snares();
    let (a, b) = (war.a, war.b);
    war.battle.scene.play(&pass(1));
    war.battle.scene.play(&pass(0));
    let state = &war.battle.scene.state;

    // Snare A Fizzled, and is in seat 1's Graveyard, face-up, not in its Spell/Trap Zone; so is
    // snare B, which resolved.
    assert_eq!(cards_in(state, 1, "graveyard"), vec![a]);
    assert_eq!(
        cards_in(state, 0, "graveyard"),
        vec![b, war.battle.attacker]
    );
    assert_eq!(face(state, a), Face::Up);
    assert!(cards_in(state, 1, "spell_trap_zone").is_empty());
    assert!(cards_in(state, 0, "spell_trap_zone").is_empty());
}

// ---- the ability condition and `set_trap`

#[test]
fn an_ability_whose_condition_fails_is_rejected() {
    // A trap that was set this Turn: its `if` does not hold, so it is not listed and a direct
    // Activate is `AbilityConditionNotMet`, whatever its card has below.
    let mut battle = Battle::new([&[], &["ambush_snare"]]);
    let snare = battle.traps[1][0];
    battle.attack();
    battle.scene.apply(set_this_turn(snare, true));
    assert_eq!(
        battle.scene.ruleset.legal_actions(&battle.scene.state),
        vec![pass(1)]
    );
    assert_eq!(
        battle.scene.rejection(&activate(1, snare)),
        Rejection::AbilityConditionNotMet {
            card: snare,
            ability: 0,
        }
    );

    // The condition is checked before the cards below: seat 0's snare, set this Turn, answering
    // seat 1's `rallying_cry` (which binds no `attacker`) is rejected for its condition.
    let mut battle = Battle::new([&["ambush_snare"], &["rallying_cry"]]);
    let (snare, cry) = (battle.traps[0][0], battle.traps[1][0]);
    battle.attack();
    battle.scene.play(&activate(1, cry));
    battle.scene.apply(set_this_turn(snare, true));
    assert_eq!(
        battle.scene.rejection(&activate(0, snare)),
        Rejection::AbilityConditionNotMet {
            card: snare,
            ability: 0,
        }
    );
    // Without the state the same Activate is the missing card below.
    battle.scene.apply(set_this_turn(snare, false));
    assert_eq!(
        battle.scene.rejection(&activate(0, snare)),
        Rejection::NoCardBelow {
            param: param("attacker"),
            below: param("attacker"),
        }
    );

    // And after the zone: a snare that is still in the hand is `CardNotInZone`, though its
    // condition does not hold either.
    let mut battle = Battle::new([&[], &[]]);
    let snare = battle.scene.named(1, "ambush_snare", "hand");
    battle.attack();
    battle.scene.apply(set_this_turn(snare, true));
    assert_eq!(
        battle.scene.rejection(&activate(1, snare)),
        Rejection::CardNotInZone {
            param: param("self"),
            card: snare,
            zone: zone("spell_trap_zone"),
        }
    );
}

#[test]
fn a_trap_set_this_turn_cannot_be_activated() {
    // Seat 0 sets a trap in the Main phase of Turn 3, then attacks; seat 1 answers with its own
    // trap, and seat 0, who holds Priority, may not activate the one it set this Turn.
    let mut scene = Scene::new();
    let attacker = scene.named(0, "ember_fox", "monster_zone");
    let target = scene.named(1, "iron_beetle", "monster_zone");
    let answer = scene.trap(1, "rallying_cry");
    let fresh = scene.named(0, "rallying_cry", "hand");
    scene.go_to_seat_0_main();
    assert!(scene.legal(&set_trap(fresh)));
    assert_eq!(
        scene.play(&set_trap(fresh)),
        vec![
            moved_face_down(fresh, 0, "hand", "spell_trap_zone"),
            set_this_turn(fresh, true),
        ]
    );
    scene.play(&declared(0, "to_battle", &[]));
    scene.play(&attack(attacker, target));
    scene.play(&activate(1, answer));
    assert_eq!(scene.state.priority(), Some(p(0)));
    assert_eq!(scene.ruleset.legal_actions(&scene.state), vec![pass(0)]);
    assert_eq!(
        scene.rejection(&activate(0, fresh)),
        Rejection::AbilityConditionNotMet {
            card: fresh,
            ability: 0,
        }
    );

    // The next Turn it is listed: the End phase of seat 0's Turn reset the state, and seat 1's
    // direct attack in Turn 4 gives seat 0 Priority.
    let mut scene = Scene::new();
    let striker = scene.named(1, "ember_fox", "monster_zone");
    let fresh = scene.named(0, "rallying_cry", "hand");
    scene.play(&set_trap(fresh));
    assert_eq!(
        instance_state(&scene.state, fresh, "set_this_turn"),
        FieldValue::Bool(true)
    );
    scene.play(&end_turn(0));
    assert_eq!(
        instance_state(&scene.state, fresh, "set_this_turn"),
        FieldValue::Bool(false)
    );
    assert_eq!(scene.state.active_player(), p(1));
    scene.play(&declared(1, "to_battle", &[]));
    scene.play(&direct_attack(1, striker));
    assert_eq!(scene.state.priority(), Some(p(0)));
    assert_eq!(
        scene.ruleset.legal_actions(&scene.state),
        vec![pass(0), activate(0, fresh)]
    );
}

#[test]
fn a_spell_cannot_be_set() {
    let mut scene = Scene::new();
    let spell = scene.named(0, "lucky_find", "hand");
    let action = set_trap(spell);
    assert!(!scene.legal(&action));
    assert_eq!(
        scene.rejection(&action),
        Rejection::WrongCardType {
            param: param("card"),
            card: spell,
            expected: CardTypeId::new("trap"),
            found: CardTypeId::new("spell"),
        }
    );
}

#[test]
fn the_spell_trap_zone_holds_three_cards() {
    let mut scene = Scene::new();
    let traps = [
        scene.named(0, "rallying_cry", "hand"),
        scene.named(0, "rallying_cry", "hand"),
        scene.named(0, "ambush_snare", "hand"),
    ];
    let fourth = scene.named(0, "ambush_snare", "hand");
    let spell = scene.named(0, "lucky_find", "hand");

    // The Spell/Trap Zone holds at most 2 when a trap is set, so it holds 3 at most.
    for trap in traps {
        assert!(scene.legal(&set_trap(trap)));
        assert_eq!(
            scene.play(&set_trap(trap)),
            vec![
                moved_face_down(trap, 0, "hand", "spell_trap_zone"),
                set_this_turn(trap, true),
            ]
        );
    }
    assert_eq!(cards_in(&scene.state, 0, "spell_trap_zone"), traps.to_vec());

    // With three traps set, neither a fourth trap nor a spell can enter the zone.
    let full = |card| Rejection::WhereConditionNotMet {
        param: param("card"),
        card,
    };
    assert!(!scene.legal(&set_trap(fourth)));
    assert_eq!(scene.rejection(&set_trap(fourth)), full(fourth));
    let play_spell = declared(0, "play_spell", &[spell]);
    assert!(!scene.legal(&play_spell));
    assert_eq!(scene.rejection(&play_spell), full(spell));
}
