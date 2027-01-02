//! Acceptance tests for ticket [66] (#169, ADR-0075), in the terms and numbers of ticket [70]
//! (ADR-0081): Character abilities in the Leader Ruleset (`rulesets/leader-ruleset/`). The Leader
//! area, the Character area and the Stage area (ADR-0084) are its three Active Zones. The abilities: [On Play] (`enter`), [When
//! Attacking] (`pushed` on the attack's `attacker`), [On K.O.] (`moved` from the Character area to the
//! Trash, resolving wherever the card is), continuous [Your Turn] (`own_turn`) and [Rush] (a Character
//! field `rush` that lets a Character attack on its Turn of play, never on its owner's own first Turn).
//!
//! The tests load the real ruleset with the real catalog plus test-only cards appended to its text
//! (`TEST_CARDS`), both seats playing a 50-card main deck made of the real new Characters and the
//! test ones (the ruleset text edited to allow 50 copies). A scene is arranged by applying Events to
//! the GameState, as an arrangement is not a transition and wakes no trigger: the hands are put
//! back in the deck and each test brings the cards it needs into the zones it needs. Turn 1, seat 0
//! acts, with one active DON!! card.
//!
//! The Event Traces are asserted whole, as literals read off the rules of the ticket.

#[path = "common/liveness.rs"]
mod liveness;
#[path = "common/opening.rs"]
mod opening;

use opening::keep_opening_hands;
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, ActiveChange, Answer, Argument, BoundCard, CardInstanceId, DecisionKind,
    DeclarativeRuleset, Event, GameState, LastingEffect, Rejection, StackItem, StackSource, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, DurationId, FieldName, FieldValue, MomentId, ParamName, PlayerStateId, StateName,
    ZoneId,
};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");

/// The cards only these tests need, appended to the real catalog.
///
/// - `bright_leader`: a Leader that adds 2000 to its own power while it is in an Active Zone.
/// - `proud_leader`: a Leader that adds 1000 to its own power during its owner's Turn.
/// - `sage_leader` and `sage`: a Leader and a Character with an activated ability that draws a card.
/// - `bright_imp`: a Character that adds 2000 to its own power.
/// - `aura_imp`: a Character that adds 1000 to the power of the Characters of its owner's Character
///   area.
/// - `sentinel`: a blocker that draws a card for its controller when an attack is pushed with it as
///   the `target`.
const TEST_CARDS: &str = "
  - { id: bright_leader, type: leader, fields: { name: \"Bright Leader\", power: 5000, life: 4, double_attack: false, banish: false, rush: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }, effects: [ { while: true, modify: { field: power, amount: 2000 } } ] }
  - { id: proud_leader, type: leader, fields: { name: \"Proud Leader\", power: 5000, life: 4, double_attack: false, banish: false, rush: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }, effects: [ { while: { own_turn: {} }, modify: { field: power, amount: 1000 } } ] }
  - { id: sage_leader, type: leader, fields: { name: \"Sage Leader\", power: 5000, life: 4, double_attack: false, banish: false, rush: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }, effects: [ { activated: { do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ] } } ] }
  - { id: bright_imp, type: character, fields: { name: \"Bright Imp\", cost: 1, power: 1000, counter: 0, blocker: false, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }, effects: [ { while: true, modify: { field: power, amount: 2000 } } ] }
  - { id: aura_imp, type: character, fields: { name: \"Aura Imp\", cost: 1, power: 1000, counter: 0, blocker: false, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }, effects: [ { while: true, scope: { zone: character_area, card_type: character }, modify: { field: power, amount: 1000 } } ] }
  - { id: sage, type: character, fields: { name: \"Sage\", cost: 1, power: 1000, counter: 0, blocker: false, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }, effects: [ { activated: { do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ] } } ] }
  - { id: sentinel, type: character, fields: { name: \"Sentinel\", cost: 1, power: 3000, counter: 0, blocker: true, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }, effects: [ { on: { pushed: { action: attack, param: target } }, do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ] } ]  }
";

/// How many of each character a main deck holds: 50 cards in all.
const DECK_COUNTS: [(&str, u32); 12] = [
    ("spark_hound", 4),
    ("herald_finch", 4),
    ("ash_viper", 4),
    ("grave_beetle", 4),
    ("raider_wolf", 4),
    ("banner_squire", 4),
    ("ember_ox", 4),
    ("bright_imp", 4),
    ("aura_imp", 4),
    ("sage", 4),
    ("sentinel", 4),
    ("pebble_imp", 6),
];

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

/// The Answer by which seat 1 takes a damaged Life card: its Leader (ADR-0091).
fn took(leader: CardInstanceId) -> Event {
    Event::DecisionAnswered {
        player: p(1),
        answer: Answer::Card(leader),
    }
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

/// `text` with the one occurrence of `from` replaced by `to`.
fn edit(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "`{from}` occurs exactly once in the text"
    );
    text.replacen(from, to, 1)
}

fn declared(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: p(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

fn play(seat: u32, card: CardInstanceId) -> Action {
    declared(seat, "play_character", &[card])
}

/// The Event of the `battle_end` Moment of an attack of `seat`'s Player (ADR-0096).
fn battle_end_reached(seat: u32) -> Event {
    Event::MomentReached {
        player: p(seat),
        moment: MomentId::new("battle_end"),
    }
}

fn attack(seat: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    declared(seat, "attack", &[attacker, target])
}

fn block(seat: u32, blocker: CardInstanceId) -> Action {
    declared(seat, "block", &[blocker])
}

/// `seat` counters with `card`, which helps its Leader or Character `helped`.
fn counter(seat: u32, card: CardInstanceId, helped: CardInstanceId) -> Action {
    declared(seat, "counter", &[card, helped])
}

fn pass_turn(seat: u32) -> Action {
    declared(seat, "pass_turn", &[])
}

fn pass(seat: u32) -> Action {
    Action::Pass { player: p(seat) }
}

fn activate(seat: u32, card: CardInstanceId, ability: u32) -> Action {
    Action::Activate {
        player: p(seat),
        card,
        ability,
    }
}

fn answer(seat: u32, card: CardInstanceId) -> Action {
    Action::Answer {
        player: p(seat),
        answer: Answer::Card(card),
    }
}

fn tapped(card: CardInstanceId) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("tapped"),
        value: FieldValue::Bool(true),
    }
}

fn state_became(card: CardInstanceId, state: &str, value: FieldValue) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new(state),
        value,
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

/// The Event of the Battle state `state` of the attacking Player `seat` taking `value`.
fn battle_became(seat: u32, state: &str, value: FieldValue) -> Event {
    Event::PlayerStateChanged {
        player: p(seat),
        state: PlayerStateId::new(state),
        value,
    }
}

fn bound(param: &str, card: CardInstanceId, zone_id: &str) -> BoundCard {
    BoundCard {
        param: ParamName::new(param),
        card,
        zone: zone(zone_id),
        left: false,
    }
}

/// The Stack Item of `attack(attacker, target)` by `seat`, the attacker in `attacker_zone` and the
/// target in `target_zone`.
fn attack_item(
    seat: u32,
    attacker: CardInstanceId,
    attacker_zone: &str,
    target: CardInstanceId,
    target_zone: &str,
) -> StackItem {
    StackItem {
        controller: p(seat),
        source: StackSource::Action(ActionId::new("attack")),
        bound: vec![
            bound("attacker", attacker, attacker_zone),
            bound("target", target, target_zone),
        ],
    }
}

fn block_item(seat: u32, blocker: CardInstanceId) -> StackItem {
    StackItem {
        controller: p(seat),
        source: StackSource::Action(ActionId::new("block")),
        bound: vec![bound("blocker", blocker, "character_area")],
    }
}

/// The Stack Item of `seat`'s counter with `card`, helping its Leader `helped`.
fn counter_item(seat: u32, card: CardInstanceId, helped: CardInstanceId) -> StackItem {
    StackItem {
        controller: p(seat),
        source: StackSource::Action(ActionId::new("counter")),
        bound: vec![
            bound("card", card, "trash"),
            bound("helped", helped, "leader_area"),
        ],
    }
}

/// The Stack Item of the activated ability at `ability` of `card`, used by `seat` from `from_zone`.
fn ability_item(seat: u32, card: CardInstanceId, ability: u32, from_zone: &str) -> StackItem {
    StackItem {
        controller: p(seat),
        source: StackSource::Ability { card, ability },
        bound: vec![bound("self", card, from_zone)],
    }
}

fn pushed(item: StackItem) -> Event {
    Event::ItemPushed { item }
}

fn resolved(item: StackItem) -> Event {
    Event::ItemResolved { item }
}

fn rebound(blocker: CardInstanceId) -> Event {
    Event::OpeningItemRebound {
        param: ParamName::new("target"),
        card: blocker,
        zone: zone("character_area"),
    }
}

/// The text of the Leader Ruleset with 50 copies allowed in a main deck, and with `abilities: true`
/// in its window when asked.
fn ruleset_text(abilities: bool) -> String {
    let text = edit(
        RULESET,
        "size: 50, max_copies: 4",
        "size: 50, max_copies: 50",
    );
    if abilities {
        edit(
            &text,
            "  - { id: battle, opened_by: [attack], actions: [block, counter, counter_with_event_card], fizzles_after: [attack, block] }\n",
            "  - { id: battle, opened_by: [attack], actions: [block, counter, counter_with_event_card], fizzles_after: [attack, block], abilities: true }\n",
        )
    } else {
        text
    }
}

/// The real Leader Ruleset with the test cards in its catalog, and a legal Deck List per seat: the
/// given Leader, the 50-card test main deck and the 10 DON!! cards.
fn fixture(leaders: [&str; 2], abilities: bool) -> (DeclarativeRuleset, Vec<DeckList>) {
    let definition =
        load_ruleset_definition(&ruleset_text(abilities)).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, &format!("{CATALOG}{TEST_CARDS}"))
        .expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let main_deck: String = DECK_COUNTS
        .iter()
        .map(|(id, count)| format!("      - {{ card: {id}, count: {count} }}\n"))
        .collect();
    let decks: Vec<DeckList> = leaders
        .iter()
        .map(|leader| {
            let yaml = format!(
                "inputs:
  - input: leader
    cards:
      - {{ card: {leader}, count: 1 }}
  - input: main_deck
    cards:
{main_deck}  - input: don_deck
    cards:
      - {{ card: don, count: 10 }}
"
            );
            load_deck_list(ruleset.definition(), ruleset.catalog(), &yaml)
                .expect("the test deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    (ruleset, decks)
}

/// The two real Leaders: `marshal_veyra` for seat 0 ([When Attacking]: draw), `oracle_brisel` for seat 1
/// ([Your Turn] +1000 power).
const REAL_LEADERS: [&str; 2] = ["marshal_veyra", "oracle_brisel"];

/// A Game in progress: its GameState and every Event since the Empty GameState, which an Observer
/// follows. It is `Clone`, so a test can branch from one position.
#[derive(Clone)]
struct Game<'a> {
    ruleset: &'a DeclarativeRuleset,
    empty: GameState,
    state: GameState,
    events: Vec<Event>,
}

impl<'a> Game<'a> {
    /// Turn 1, seat 0 in Main, both hands back in their decks; `first_turns_over` says whether both
    /// Players' first Turns are already over (an arrangement: no Player attacks before it is).
    fn new(ruleset: &'a DeclarativeRuleset, decks: &[DeckList], first_turns_over: bool) -> Self {
        let creation = ruleset
            .create_game(decks, Seed(1))
            .expect("the decks create a game");
        let (state, events) = keep_opening_hands(ruleset, &creation.opening);
        let mut game = Game {
            ruleset,
            empty: creation.empty.clone(),
            state,
            events,
        };
        for seat in 0..2 {
            for card in game.zone(seat, "hand") {
                game.arrange(vec![moved(card, seat, "hand", "deck")]);
            }
            if first_turns_over {
                game.arrange(vec![Event::PlayerStateChanged {
                    player: p(seat),
                    state: PlayerStateId::new("first_turn_over"),
                    value: FieldValue::Bool(true),
                }]);
            }
        }
        assert_eq!(game.state.active_player(), p(0));
        assert!(game.state.stack().is_empty());
        game
    }

    /// Applies Events as an arrangement of the scene: no transition, no trigger.
    fn arrange(&mut self, events: Vec<Event>) {
        for event in &events {
            self.state
                .apply(event)
                .expect("the arranged Event is accepted");
        }
        self.events.extend(events);
    }

    /// Moves a card of `seat` that is of Card Definition `definition` and in `from` into `to`.
    fn bring_from(&mut self, definition: &str, seat: u32, from: &str, to: &str) -> CardInstanceId {
        let found = self
            .state
            .cards()
            .iter()
            .find(|card| {
                card.owner() == p(seat)
                    && card.definition().as_str() == definition
                    && self.state.zone_of(card.id()) == Some(&zone(from))
            })
            .map(|card| card.id())
            .unwrap_or_else(|| panic!("seat {seat}'s `{from}` holds a `{definition}`"));
        self.arrange(vec![moved(found, seat, from, to)]);
        found
    }

    /// Moves a card of `seat` that is of Card Definition `definition` and in the deck into `to`.
    fn bring(&mut self, definition: &str, seat: u32, to: &str) -> CardInstanceId {
        self.bring_from(definition, seat, "deck", to)
    }

    /// Moves `count` more DON!! cards of `seat` from the DON!! deck to the cost area.
    fn add_don(&mut self, seat: u32, count: usize) {
        for _ in 0..count {
            let card = *self
                .zone(seat, "don_deck")
                .last()
                .expect("the DON!! deck has a card");
            self.arrange(vec![moved(card, seat, "don_deck", "cost_area")]);
        }
    }

    /// Gives `host` of `seat` one DON!! card, as the `give_don` Action leaves the scene: a card of the
    /// DON!! deck among the given DON!! cards, and the host counting 1 and adding 1000. Returns that
    /// card.
    fn give_once(&mut self, seat: u32, host: CardInstanceId) -> CardInstanceId {
        let card = *self
            .zone(seat, "don_deck")
            .last()
            .expect("the DON!! deck has a card");
        self.arrange(vec![
            moved(card, seat, "don_deck", "given_don"),
            state_became(host, "given_don_count", FieldValue::Int(1)),
            state_became(host, "given_don_power", FieldValue::Int(1000)),
        ]);
        card
    }

    fn tap(&mut self, card: CardInstanceId) {
        self.arrange(vec![tapped(card)]);
    }

    /// Takes `action`, which must be accepted, and returns its Events.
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

    /// [`Game::act`], then the Answers that take each Life card a hit moved (ADR-0091; `leader_trigger`
    /// tests the question): the Events of it all, the pauses left out.
    fn act_and_take(&mut self, action: Action) -> Vec<Event> {
        let mut events = self.act(action);
        while let Some(decider) = self
            .state
            .pending_decision()
            .map(|pending| pending.decider())
        {
            if self.zone(decider.0, "damage_area").is_empty() {
                break;
            }
            let leader = self.leader(decider.0);
            events.extend(self.act(Action::Answer {
                player: decider,
                answer: Answer::Card(leader),
            }));
        }
        events.retain(|event| !matches!(event, Event::DecisionPending { .. }));
        events
    }

    /// Asserts the exact Rejection of `action`, and that the GameState is what it was.
    fn assert_rejected(&self, action: &Action, expected: Rejection) {
        let before = self.state.clone();
        assert_eq!(self.ruleset.transition(&self.state, action), Err(expected));
        assert_eq!(self.state, before, "a rejected Action changes nothing");
    }

    fn zone(&self, seat: u32, id: &str) -> Vec<CardInstanceId> {
        self.state
            .zone(p(seat), &zone(id))
            .expect("the zone exists")
            .to_vec()
    }

    fn top(&self, seat: u32, id: &str) -> CardInstanceId {
        *self
            .zone(seat, id)
            .last()
            .unwrap_or_else(|| panic!("seat {seat}'s `{id}` holds a card"))
    }

    fn leader(&self, seat: u32) -> CardInstanceId {
        self.zone(seat, "leader_area")[0]
    }

    fn legal(&self) -> Vec<Action> {
        self.ruleset.legal_actions(&self.state)
    }

    /// The derived `power` of `card` as seat `seat` reads it (ADR-0024, ADR-0075).
    fn power_of(&self, seat: u32, card: CardInstanceId) -> i64 {
        derived_power(
            self.ruleset,
            &self.empty,
            &self.events,
            &self.state,
            seat,
            card,
        )
    }
}

fn derived_power(
    ruleset: &DeclarativeRuleset,
    empty: &GameState,
    events: &[Event],
    state: &GameState,
    seat: u32,
    card: CardInstanceId,
) -> i64 {
    let observer = ruleset
        .observer(Viewer::Player(p(seat)), empty, events)
        .expect("the Observer follows the Events");
    let observed = observer
        .observed_card(card)
        .unwrap_or_else(|| panic!("seat {seat} sees {card:?}"));
    ruleset
        .derived_read(&observer, state, observed, &FieldName::new("power"))
        .expect("the power is read")
}

// ---- on play

#[test]
fn an_on_play_ability_draws_when_the_character_enters_the_character_area() {
    let (ruleset, decks) = fixture(REAL_LEADERS, false);
    let mut game = Game::new(&ruleset, &decks, true);
    let finch = game.bring("herald_finch", 0, "hand");
    game.add_don(0, 1);
    let don = game.zone(0, "cost_area");
    assert_eq!(don.len(), 2);
    let drawn = game.top(0, "deck");

    // The cost rests the 2 DON!! cards, the play moves the finch and marks it, and the trigger the move
    // woke draws one card for its controller.
    assert_eq!(
        game.act(play(0, finch)),
        vec![
            tapped(don[0]),
            tapped(don[1]),
            moved(finch, 0, "hand", "character_area"),
            state_became(finch, "recently_played", FieldValue::Bool(true)),
            moved(drawn, 0, "deck", "hand"),
        ]
    );
    assert!(game.zone(0, "hand").contains(&drawn));
}

// ---- when attacking

#[test]
fn a_when_attacking_ability_resolves_before_the_defender_has_priority() {
    let (ruleset, decks) = fixture(REAL_LEADERS, false);
    let mut game = Game::new(&ruleset, &decks, true);
    let (veyra, brisel) = (game.leader(0), game.leader(1));
    let drawn = game.top(0, "deck");
    let life_top = game.top(1, "life_area");
    let control = game.clone();

    // Marshal Veyra attacks with at most 3 cards in her hand (here 0): the cost Events, the push of
    // the item, then the draw, all in the attack's own transition.
    let events = game.act(attack(0, veyra, brisel));
    assert_eq!(
        events,
        vec![
            tapped(veyra),
            battle_became(0, "attacking", FieldValue::Bool(true)),
            pushed(attack_item(0, veyra, "leader_area", brisel, "leader_area")),
            moved(drawn, 0, "deck", "hand"),
        ]
    );
    // The window is open and the defender holds Priority after the ability resolved: its only Legal
    // Action is Pass (it has no blocker and no card with a counter value).
    assert_eq!(game.state.priority(), Some(p(1)));
    assert_eq!(game.state.deciding_player(), p(1));
    assert_eq!(game.legal(), vec![pass(1)]);

    // The Pass that resolves the attack fires nothing more: 5000 against 5000 is a hit on the Leader.
    assert_eq!(
        game.act_and_take(pass(1)),
        vec![
            resolved(attack_item(0, veyra, "leader_area", brisel, "leader_area")),
            moved(life_top, 1, "life_area", "damage_area"),
            took(brisel),
            moved(life_top, 1, "damage_area", "hand"),
            battle_end_reached(0),
            battle_became(0, "attacking", FieldValue::Bool(false)),
        ]
    );

    // At the limit of the condition: 3 cards in the hand still draw, 4 do not.
    let mut three = control.clone();
    for _ in 0..3 {
        three.bring("pebble_imp", 0, "hand");
    }
    let drawn = three.top(0, "deck");
    assert!(three
        .act(attack(0, veyra, brisel))
        .contains(&moved(drawn, 0, "deck", "hand")));

    let mut four = control.clone();
    for _ in 0..4 {
        four.bring("pebble_imp", 0, "hand");
    }
    assert_eq!(
        four.act(attack(0, veyra, brisel)),
        vec![
            tapped(veyra),
            battle_became(0, "attacking", FieldValue::Bool(true)),
            pushed(attack_item(0, veyra, "leader_area", brisel, "leader_area")),
        ],
        "a false `if` emits nothing"
    );
}

#[test]
fn a_character_with_a_when_attacking_ability_draws_when_it_attacks() {
    let (ruleset, decks) = fixture(REAL_LEADERS, false);
    let mut game = Game::new(&ruleset, &decks, true);
    let wolf = game.bring("raider_wolf", 0, "character_area");
    let brisel = game.leader(1);
    let drawn = game.top(0, "deck");

    assert_eq!(
        game.act(attack(0, wolf, brisel)),
        vec![
            tapped(wolf),
            battle_became(0, "attacking", FieldValue::Bool(true)),
            pushed(attack_item(
                0,
                wolf,
                "character_area",
                brisel,
                "leader_area"
            )),
            moved(drawn, 0, "deck", "hand"),
        ]
    );
    assert_eq!(game.state.deciding_player(), p(1));
}

#[test]
fn a_pushed_trigger_binds_its_card_to_the_named_param_and_a_block_never_fires_it() {
    let (ruleset, decks) = fixture(REAL_LEADERS, false);
    let mut game = Game::new(&ruleset, &decks, true);
    let hound = game.bring("spark_hound", 0, "character_area");
    let sentinel = game.bring("sentinel", 1, "character_area");
    let brisel = game.leader(1);
    let hand_before = game.zone(1, "hand");

    // The sentinel is not bound to the `target` of this attack: nothing fires.
    assert_eq!(
        game.act(attack(0, hound, brisel)),
        vec![
            tapped(hound),
            battle_became(0, "attacking", FieldValue::Bool(true)),
            pushed(attack_item(
                0,
                hound,
                "character_area",
                brisel,
                "leader_area"
            )),
        ]
    );
    // It blocks: the push of the `block` item binds `blocker`, and the attacker's Pass rebinds the
    // sentinel to `target` without any push: the sentinel never draws.
    assert_eq!(
        game.act(block(1, sentinel)),
        vec![
            tapped(sentinel),
            battle_became(0, "block_step_over", FieldValue::Bool(true)),
            pushed(block_item(1, sentinel)),
        ]
    );
    assert_eq!(
        game.act(pass(0)),
        vec![resolved(block_item(1, sentinel)), rebound(sentinel)]
    );
    // 2000 against 3000: the blocker holds.
    assert_eq!(
        game.act(pass(1)),
        vec![
            resolved(attack_item(
                0,
                hound,
                "character_area",
                sentinel,
                "character_area"
            )),
            battle_end_reached(0),
            battle_became(0, "block_step_over", FieldValue::Bool(false)),
            battle_became(0, "attacking", FieldValue::Bool(false)),
        ]
    );
    assert_eq!(game.zone(1, "hand"), hand_before, "no card was drawn");

    // The control: the sentinel is the `target` of the pushed attack, so its trigger fires, for its
    // controller.
    let mut direct = Game::new(&ruleset, &decks, true);
    let hound = direct.bring("spark_hound", 0, "character_area");
    let sentinel = direct.bring("sentinel", 1, "character_area");
    direct.tap(sentinel);
    let drawn = direct.top(1, "deck");
    assert_eq!(
        direct.act(attack(0, hound, sentinel)),
        vec![
            tapped(hound),
            battle_became(0, "attacking", FieldValue::Bool(true)),
            pushed(attack_item(
                0,
                hound,
                "character_area",
                sentinel,
                "character_area"
            )),
            moved(drawn, 1, "deck", "hand"),
        ]
    );
}

// ---- when K.O.'d

#[test]
fn a_when_ko_d_ability_resolves_from_the_trash_after_a_battle_k_o() {
    let (ruleset, decks) = fixture(REAL_LEADERS, false);
    let mut game = Game::new(&ruleset, &decks, true);
    let ox = game.bring("ember_ox", 0, "character_area");
    let beetle = game.bring("grave_beetle", 1, "character_area");
    game.tap(beetle);
    // The beetle has one given DON!! card of seat 1.
    let given = game.give_once(1, beetle);
    let drawn = game.top(1, "don_deck");
    let don_before = game.zone(1, "cost_area");

    game.act(attack(0, ox, beetle));
    let item = attack_item(0, ox, "character_area", beetle, "character_area");
    // The order of the Pass: the item resolves, the effects of the attack K.O. the beetle and reach
    // the `battle_end` Moment, where the trigger the move woke resolves, from the Trash: the
    // beetle's controller moves a DON!! card from the DON!! deck to the cost area. Then the Battle
    // clears (ADR-0098).
    assert_eq!(
        game.act(pass(1)),
        vec![
            resolved(item),
            moved(given, 1, "given_don", "cost_area"),
            state_became(beetle, "given_don_count", FieldValue::Int(0)),
            state_became(beetle, "given_don_power", FieldValue::Int(0)),
            state_became(beetle, "tapped", FieldValue::Bool(false)),
            state_became(beetle, "knocked_out", FieldValue::Bool(true)),
            moved(beetle, 1, "character_area", "trash"),
            battle_end_reached(0),
            moved(drawn, 1, "don_deck", "cost_area"),
            battle_became(0, "attacking", FieldValue::Bool(false)),
        ]
    );
    assert_eq!(
        game.zone(1, "trash"),
        vec![beetle],
        "`self` is in the Trash"
    );
    let mut don_after = don_before;
    don_after.extend([given, drawn]);
    assert_eq!(game.zone(1, "cost_area"), don_after);
    assert!(game.zone(1, "given_don").is_empty());
    assert!(game.state.stack().is_empty());
    assert_eq!(game.state.deciding_player(), p(0));
}

#[test]
fn a_when_ko_d_ability_resolves_from_the_trash_after_an_effect_k_o() {
    let (ruleset, decks) = fixture(REAL_LEADERS, false);
    let mut game = Game::new(&ruleset, &decks, true);
    let viper = game.bring("ash_viper", 0, "hand");
    game.add_don(0, 2);
    let paid = game.zone(0, "cost_area");
    assert_eq!(paid.len(), 3);
    let beetle = game.bring("grave_beetle", 1, "character_area");
    let big = game.bring("ember_ox", 1, "character_area");
    let given = game.give_once(1, beetle);
    let drawn = game.top(1, "don_deck");

    // Playing the viper (cost 3) asks its controller to choose one Character of the opponent with 3000
    // power or less: the beetle, not the ox (6000).
    let events = game.act(play(0, viper));
    assert_eq!(
        events[..5],
        [
            tapped(paid[0]),
            tapped(paid[1]),
            tapped(paid[2]),
            moved(viper, 0, "hand", "character_area"),
            state_became(viper, "recently_played", FieldValue::Bool(true)),
        ]
    );
    assert!(
        matches!(
            events.last(),
            Some(Event::DecisionPending { decider, kind: DecisionKind::Card, .. }) if *decider == p(0)
        ),
        "the Resolution pauses at the Card Choice: {events:?}"
    );
    assert_eq!(events.len(), 6);
    assert_eq!(game.legal(), vec![answer(0, beetle)]);

    // The Answer K.O.'s the beetle exactly as an attack does (given DON!! cards returned, then the
    // move), and its trigger resolves in the Answer's own trace, from the Trash.
    assert_eq!(
        game.act(answer(0, beetle)),
        vec![
            Event::DecisionAnswered {
                player: p(0),
                answer: Answer::Card(beetle),
            },
            moved(given, 1, "given_don", "cost_area"),
            state_became(beetle, "given_don_count", FieldValue::Int(0)),
            state_became(beetle, "given_don_power", FieldValue::Int(0)),
            state_became(beetle, "knocked_out", FieldValue::Bool(true)),
            moved(beetle, 1, "character_area", "trash"),
            moved(drawn, 1, "don_deck", "cost_area"),
        ]
    );
    assert_eq!(game.zone(1, "trash"), vec![beetle]);
    assert_eq!(game.zone(1, "character_area"), vec![big]);
    // The invariant of given DON!! cards (ADR-0073): as many as the `given_don_count` of the hosts,
    // and each host's `given_don_power` is 1000 for each.
    assert!(game.zone(1, "given_don").is_empty());
    for seat in 0..2 {
        for host in game
            .zone(seat, "character_area")
            .into_iter()
            .chain(game.zone(seat, "leader_area"))
        {
            for name in ["given_don_count", "given_don_power"] {
                assert_eq!(
                    game.state
                        .card(host)
                        .and_then(|card| card.state_value(&StateName::new(name))),
                    Some(&FieldValue::Int(0)),
                    "{name}"
                );
            }
        }
    }
}

#[test]
fn a_counter_from_the_hand_does_not_fire_a_when_ko_d_ability() {
    let (ruleset, decks) = fixture(REAL_LEADERS, false);
    let mut game = Game::new(&ruleset, &decks, true);
    let hound = game.bring("spark_hound", 0, "character_area");
    let beetle = game.bring("grave_beetle", 1, "hand");
    let brisel = game.leader(1);
    let don_before = game.zone(1, "cost_area");
    let don_deck_before = game.zone(1, "don_deck");
    game.act(attack(0, hound, brisel));

    // Hand to Trash is a `CardMoved`, but not from the Character area: the beetle's
    // `moved: { from: character_area, to: trash }` does not match.
    assert_eq!(
        game.act(counter(1, beetle, brisel)),
        vec![
            moved(beetle, 1, "hand", "trash"),
            battle_became(0, "block_step_over", FieldValue::Bool(true)),
            pushed(counter_item(1, beetle, brisel))
        ]
    );
    assert_eq!(
        game.act(pass(0)),
        vec![
            resolved(counter_item(1, beetle, brisel)),
            Event::LastingEffectBegan {
                effect: LastingEffect {
                    card: brisel,
                    controller: p(1),
                    duration: DurationId::new("battle"),
                    change: ActiveChange::Modify {
                        field: FieldName::new("power"),
                        amount: 2000,
                    },
                    turn: game.state.turn_number().expect("a Turn is in progress"),
                },
            },
        ]
    );
    assert_eq!(game.zone(1, "cost_area"), don_before);
    assert_eq!(game.zone(1, "don_deck"), don_deck_before);
}

// ---- during your Turn

#[test]
fn a_during_your_turn_effect_is_active_on_its_owners_turn_only() {
    let (ruleset, decks) = fixture(REAL_LEADERS, false);
    let mut game = Game::new(&ruleset, &decks, true);
    let (veyra, brisel) = (game.leader(0), game.leader(1));
    let squire = game.bring("banner_squire", 0, "character_area");

    // Turn 1, seat 0's: the squire adds 1000 to its owner's Leader, Brisel's [Your Turn] is off.
    assert_eq!(game.power_of(0, veyra), 6000);
    assert_eq!(game.power_of(0, brisel), 5000);
    assert_eq!(
        game.power_of(1, veyra),
        6000,
        "the other Viewer reads the same"
    );

    // The squire in the Hand, or in the Trash, is in no Active Zone: no bonus.
    for outside in ["hand", "trash"] {
        let mut away = game.clone();
        away.arrange(vec![moved(squire, 0, "character_area", outside)]);
        assert_eq!(
            away.power_of(0, veyra),
            5000,
            "the squire is in the {outside}"
        );
    }

    // Turn 2, seat 1's: Brisel adds 1000 to her own power, and the squire (seat 0's) does not.
    game.act(pass_turn(0));
    assert_eq!(game.state.active_player(), p(1));
    assert_eq!(game.power_of(0, brisel), 6000);
    assert_eq!(game.power_of(0, veyra), 5000);

    // Turn 3, seat 0's again.
    game.act(pass_turn(1));
    assert_eq!(game.power_of(1, brisel), 5000);
    assert_eq!(game.power_of(1, veyra), 6000);
}

#[test]
fn a_during_your_turn_effect_counts_in_the_battle_comparison_of_its_owners_turn_only() {
    let (ruleset, decks) = fixture(REAL_LEADERS, false);

    // Turn 1: a `raider_wolf` (5000) hits Brisel (5000, her bonus is off on this Turn): a tie wins.
    let mut game = Game::new(&ruleset, &decks, true);
    let wolf = game.bring("raider_wolf", 0, "character_area");
    let brisel = game.leader(1);
    let life_top = game.top(1, "life_area");
    game.act(attack(0, wolf, brisel));
    assert_eq!(
        game.act_and_take(pass(1)),
        vec![
            resolved(attack_item(
                0,
                wolf,
                "character_area",
                brisel,
                "leader_area"
            )),
            moved(life_top, 1, "life_area", "damage_area"),
            took(brisel),
            moved(life_top, 1, "damage_area", "hand"),
            battle_end_reached(0),
            battle_became(0, "attacking", FieldValue::Bool(false)),
        ]
    );

    // Turn 2: Brisel (6000 on her own Turn) K.O.'s a rested `ember_ox` (6000) of seat 0: a tie wins,
    // which 5000 would not.
    let mut game = Game::new(&ruleset, &decks, true);
    let ox = game.bring("ember_ox", 0, "character_area");
    game.tap(ox);
    let brisel = game.leader(1);
    game.act(pass_turn(0));
    game.act(attack(1, brisel, ox));
    assert_eq!(
        game.act(pass(0)),
        vec![
            resolved(attack_item(1, brisel, "leader_area", ox, "character_area")),
            state_became(ox, "tapped", FieldValue::Bool(false)),
            state_became(ox, "knocked_out", FieldValue::Bool(true)),
            moved(ox, 0, "character_area", "trash"),
            battle_end_reached(1),
            battle_became(1, "attacking", FieldValue::Bool(false)),
        ]
    );

    // Turn 1 with a `banner_squire` in the Character area: Veyra (5000 + 1000) K.O.'s a rested
    // `ember_ox` (6000) of seat 1; without the squire she does not.
    let mut with_squire = Game::new(&ruleset, &decks, true);
    let squire = with_squire.bring("banner_squire", 0, "character_area");
    let veyra = with_squire.leader(0);
    let ox = with_squire.bring("ember_ox", 1, "character_area");
    with_squire.tap(ox);
    let mut without = with_squire.clone();
    without.arrange(vec![moved(squire, 0, "character_area", "trash")]);

    with_squire.act(attack(0, veyra, ox));
    assert_eq!(
        with_squire.act(pass(1)),
        vec![
            resolved(attack_item(0, veyra, "leader_area", ox, "character_area")),
            state_became(ox, "tapped", FieldValue::Bool(false)),
            state_became(ox, "knocked_out", FieldValue::Bool(true)),
            moved(ox, 1, "character_area", "trash"),
            battle_end_reached(0),
            battle_became(0, "attacking", FieldValue::Bool(false)),
        ]
    );
    without.act(attack(0, veyra, ox));
    assert_eq!(
        without.act(pass(1)),
        vec![
            resolved(attack_item(0, veyra, "leader_area", ox, "character_area")),
            battle_end_reached(0),
            battle_became(0, "attacking", FieldValue::Bool(false)),
        ],
        "5000 against 6000 changes nothing"
    );
}

#[test]
fn own_turn_is_false_while_there_is_no_active_player() {
    let (ruleset, decks) = fixture(["proud_leader", "oracle_brisel"], false);
    let creation = ruleset
        .create_game(&decks, Seed(1))
        .expect("the decks create a game");
    let (opened, events) = keep_opening_hands(&ruleset, &creation.opening);
    let events = events.as_slice();
    let first_turn = events
        .iter()
        .position(|event| matches!(event, Event::TurnBegan { .. }))
        .expect("the opening begins the first Turn");

    // Before `TurnBegan` no Turn is in progress: no Active Player, so `own_turn` is false and the
    // proud Leader reads its base power; the Turn that begins is seat 0's, which is hers.
    let mut state = creation.empty.clone();
    for event in &events[..first_turn] {
        state.apply(event).expect("the setup Event applies");
    }
    assert_eq!(state.turn_number(), None);
    let proud = state
        .cards()
        .iter()
        .find(|card| card.definition().as_str() == "proud_leader")
        .map(|card| card.id())
        .expect("the proud Leader exists");
    assert_eq!(
        derived_power(
            &ruleset,
            &creation.empty,
            &events[..first_turn],
            &state,
            0,
            proud
        ),
        5000
    );
    assert_eq!(
        derived_power(&ruleset, &creation.empty, events, &opened, 0, proud),
        6000
    );
}

// ---- rush

/// The Game at the start of Main of Turn `turn`, reached by passing from Turn 1 with no arrangement of
/// the first-Turn flags: seat 0 is active on the odd Turns. Turn 3 and Turn 4 are the first Turns
/// after each Player's own first Turn.
fn game_at_turn<'a>(ruleset: &'a DeclarativeRuleset, decks: &[DeckList], turn: u32) -> Game<'a> {
    let mut game = Game::new(ruleset, decks, false);
    for taken in 1..turn {
        game.act(pass_turn((taken - 1) % 2));
    }
    game
}

#[test]
fn a_rush_character_attacks_on_the_turn_it_was_played() {
    let (ruleset, decks) = fixture(REAL_LEADERS, false);
    for (turn, seat) in [(3, 0), (4, 1)] {
        let mut game = game_at_turn(&ruleset, &decks, turn);
        assert_eq!(game.state.active_player(), p(seat));
        let other = 1 - seat;
        let hound = game.bring("spark_hound", seat, "hand");
        let imp = game.bring("pebble_imp", seat, "hand");
        let target = game.leader(other);
        assert!(game.zone(seat, "cost_area").len() >= 2);

        game.act(play(seat, hound));
        game.act(play(seat, imp));

        // The rush character is a listed attacker the Turn it was played, and its attack is accepted.
        let listed = game.legal();
        assert!(listed.contains(&attack(seat, hound, target)), "{listed:?}");
        // A character without rush played the same Turn is not, and its attack is refused with the
        // GameState untouched.
        assert!(!listed.contains(&attack(seat, imp, target)));
        game.assert_rejected(
            &attack(seat, imp, target),
            Rejection::NoAlternativeMatched {
                param: ParamName::new("attacker"),
                card: imp,
            },
        );
        let events = game.act(attack(seat, hound, target));
        assert_eq!(
            events[..3],
            [
                tapped(hound),
                battle_became(seat, "attacking", FieldValue::Bool(true)),
                pushed(attack_item(
                    seat,
                    hound,
                    "character_area",
                    target,
                    "leader_area"
                )),
            ]
        );
    }
}

#[test]
fn a_rush_character_never_attacks_on_its_owners_first_turn() {
    let (ruleset, decks) = fixture(REAL_LEADERS, false);
    // Turn 1 is seat 0's own first Turn, Turn 2 is seat 1's.
    for (turn, seat) in [(1, 0), (2, 1)] {
        let mut game = game_at_turn(&ruleset, &decks, turn);
        assert_eq!(game.state.active_player(), p(seat));
        let other = 1 - seat;
        let target = game.leader(other);
        let leader = game.leader(seat);
        let hound = game.bring("spark_hound", seat, "hand");
        // A [Rush] Character already in the Character area, active and not recently played, is refused
        // as well.
        let veteran = game.bring("spark_hound", seat, "character_area");
        game.add_don(seat, 1);
        game.act(play(seat, hound));

        let no_attacker = |card| Rejection::NoAlternativeMatched {
            param: ParamName::new("attacker"),
            card,
        };
        let listed = game.legal();
        for attacker in [hound, veteran, leader] {
            assert!(
                !listed.contains(&attack(seat, attacker, target)),
                "turn {turn}: {attacker:?} is not a listed attacker"
            );
            game.assert_rejected(&attack(seat, attacker, target), no_attacker(attacker));
        }
        assert!(
            listed.iter().all(|action| !matches!(
                action,
                Action::Declared { action, .. } if action.as_str() == "attack"
            )),
            "turn {turn}: no attack is listed at all"
        );
    }
}

// ---- several Active Zones

#[test]
fn a_field_modifier_is_active_in_every_active_zone_and_no_other() {
    let (ruleset, decks) = fixture(["bright_leader", "oracle_brisel"], false);
    let mut game = Game::new(&ruleset, &decks, true);

    // A modifier on its own card (+2000 power): the Leader, which starts in the Leader area, read in
    // each zone it is moved to. The three Active Zones add 2000; the Hand, the Trash and the cost area,
    // which no ruleset effect names, do not.
    let leader = game.leader(0);
    let mut at = "leader_area";
    for (to, expected) in [
        ("leader_area", 7000),
        ("character_area", 7000),
        ("stage_area", 7000),
        ("hand", 5000),
        ("trash", 5000),
        ("cost_area", 5000),
        ("leader_area", 7000),
    ] {
        if to != at {
            game.arrange(vec![moved(leader, 0, at, to)]);
            at = to;
        }
        assert_eq!(
            game.power_of(0, leader),
            expected,
            "the Leader is in `{to}`"
        );
    }

    // The same for a Character (power 1000, +2000).
    let imp = game.bring("bright_imp", 0, "hand");
    let mut at = "hand";
    for (to, expected) in [
        ("hand", 1000),
        ("character_area", 3000),
        ("leader_area", 3000),
        ("stage_area", 3000),
        ("trash", 1000),
        ("character_area", 3000),
    ] {
        if to != at {
            game.arrange(vec![moved(imp, 0, at, to)]);
            at = to;
        }
        assert_eq!(game.power_of(0, imp), expected, "the imp is in `{to}`");
    }

    // A modifier over a set (+1000 power to the Characters of its owner's Character area): its carrier
    // reaches the target from any Active Zone, and from none other.
    let hound = game.bring("spark_hound", 0, "character_area");
    let aura = game.bring("aura_imp", 0, "hand");
    let mut at = "hand";
    for (to, expected) in [
        ("hand", 2000),
        ("character_area", 3000),
        ("leader_area", 3000),
        ("stage_area", 3000),
        ("trash", 2000),
        ("cost_area", 2000),
    ] {
        if to != at {
            game.arrange(vec![moved(aura, 0, at, to)]);
            at = to;
        }
        assert_eq!(
            game.power_of(0, hound),
            expected,
            "the aura carrier is in `{to}`"
        );
    }
}

#[test]
fn an_activated_ability_is_usable_from_every_active_zone() {
    let (ruleset, decks) = fixture(["marshal_veyra", "sage_leader"], true);
    let mut game = Game::new(&ruleset, &decks, true);
    let hound = game.bring("spark_hound", 0, "character_area");
    let sage_leader = game.leader(1);
    let sage_character = game.bring("sage", 1, "character_area");
    let sage_hand = game.bring("sage", 1, "hand");
    let sage_trash = game.bring("sage", 1, "trash");
    game.act(attack(0, hound, sage_leader));

    // The defender holds Priority: its abilities in the Leader area and in the Character area are Legal
    // Actions, those of the Hand and the Trash are not.
    let legal = game.legal();
    assert!(legal.contains(&activate(1, sage_leader, 0)), "{legal:?}");
    assert!(legal.contains(&activate(1, sage_character, 0)), "{legal:?}");
    assert!(!legal.contains(&activate(1, sage_hand, 0)));
    assert!(!legal.contains(&activate(1, sage_trash, 0)));

    // From a zone that is no Active Zone the rejection names the first declared one, and nothing
    // changes.
    for card in [sage_hand, sage_trash] {
        game.assert_rejected(
            &activate(1, card, 0),
            Rejection::CardNotInZone {
                param: ParamName::new("self"),
                card,
                zone: zone("leader_area"),
            },
        );
    }

    // From each Active Zone the ability is pushed, the attacker's Pass resolves it.
    for (card, from_zone) in [
        (sage_leader, "leader_area"),
        (sage_character, "character_area"),
    ] {
        let mut branch = game.clone();
        let drawn = branch.top(1, "deck");
        assert_eq!(
            branch.act(activate(1, card, 0)),
            vec![pushed(ability_item(1, card, 0, from_zone))],
            "from the {from_zone}"
        );
        assert_eq!(
            branch.act(pass(0)),
            vec![
                resolved(ability_item(1, card, 0, from_zone)),
                moved(drawn, 1, "deck", "hand"),
            ],
            "from the {from_zone}"
        );
    }
}
