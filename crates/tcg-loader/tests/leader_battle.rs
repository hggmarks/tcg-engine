//! Acceptance tests for ticket [65] (ADR-0074), in the terms and numbers of ticket [70] (ADR-0081):
//! [Blocker] and the counter step in the Leader Ruleset (`rulesets/leader-ruleset/`). Each `attack`
//! opens the Response Window `battle` for the defender (ADR-0037): the defender may `block` at most
//! once (rest an active Character with `blocker`, which becomes the attack's target through the Rebind
//! effect) and `counter` any number of times (move a card with a `counter` value above 0 from the Hand
//! to the Trash, naming the Leader or Character of its own that it helps). Only the defender acts; the
//! attacker's only Legal Action while a response of the defender waits is `Pass`, which resolves it. The
//! Battle, a bool `attacking` and a bool `block_step_over`, is Player state of the attacking (Active)
//! Player, cleared by the last effects of the attack item itself, or by its `on_fizzle` effects when
//! it Fizzles (ADR-0088).
//!
//! Since ticket [75] (ADR-0087) a resolved `counter` begins a Lasting Effect of Duration `battle` on the
//! card it names, +`counter` power, which the attack item ends before it clears the Battle.
//!
//! Since ticket [72] (ADR-0083) the block comes before the counters: the cost of a `block` and of a
//! `counter` both end the Block Step (`block_step_over`), and a Character that is K.O.'d takes the
//! instance state `knocked_out` before it moves to the trash.
//!
//! The tests load the real ruleset with the real catalog plus test-only Characters appended to its
//! text (`battle_ruleset`): `striker` (power 5000), `plain` (2000), `mid` (4000), `wall` (3000,
//! [Blocker]), `bulwark` (6000, [Blocker]), `spark` (power 1000, counter 2000) and `ward` (power 1000,
//! counter 1000). Both seats play a main deck made of all of them (the ruleset text edited to allow 50
//! copies) and a scene is arranged by applying Events to the GameState, as an arrangement is not a
//! transition: the hands are put back in the deck, both Players' first Turns are over, and each test
//! brings the cards it needs into the zones it needs. Turn 1, seat 0 acts, with one active DON!! card.
//!
//! The Event Traces are asserted whole, as literals read off the rules of the ticket.

#[path = "common/liveness.rs"]
mod liveness;
#[path = "common/opening.rs"]
mod opening;

use opening::keep_opening_hands;
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, ActiveChange, Answer, Argument, BoundCard, CardInstanceId, DeclarativeRuleset, Event,
    GameState, LastingEffect, ObservedBoundCard, ObservedEvent, ObservedStackItem,
    ObservedStackSource, Rejection, StackItem, StackSource, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, DurationId, FieldName, FieldValue, MomentId, ParamName, PlayerStateId, StateName,
    ZoneId,
};
use tcg_engine::turn::TurnNumber;
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");

/// The test-only characters, appended to the real catalog: `(id, power, counter, blocker)`, cost 1.
const TEST_CHARACTERS: [(&str, i64, i64, bool); 7] = [
    ("striker", 5000, 0, false),
    ("plain", 2000, 0, false),
    ("mid", 4000, 0, false),
    ("wall", 3000, 0, true),
    ("bulwark", 6000, 0, true),
    ("spark", 1000, 2000, false),
    ("ward", 1000, 1000, false),
];

/// How many of each test character a main deck holds: 50 cards in all.
const DECK_COUNTS: [(&str, u32); 7] = [
    ("striker", 10),
    ("plain", 7),
    ("mid", 7),
    ("wall", 7),
    ("bulwark", 7),
    ("spark", 6),
    ("ward", 6),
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

/// The Event of the `battle_end` Moment of an attack of `seat`'s Player (ADR-0096).
fn battle_end_reached(seat: u32) -> Event {
    Event::MomentReached {
        player: p(seat),
        moment: MomentId::new("battle_end"),
    }
}

fn attack(attacker: CardInstanceId, target: CardInstanceId) -> Action {
    declared(0, "attack", &[attacker, target])
}

fn block(seat: u32, blocker: CardInstanceId) -> Action {
    declared(seat, "block", &[blocker])
}

/// `seat` counters with `card`, which helps the Leader or Character `helped`.
fn counter(seat: u32, card: CardInstanceId, helped: CardInstanceId) -> Action {
    declared(seat, "counter", &[card, helped])
}

/// The Lasting Effect of a resolved counter of seat 1 that gives `helped` `amount` power.
fn counted_for(helped: CardInstanceId, amount: i64) -> LastingEffect {
    LastingEffect {
        card: helped,
        controller: p(1),
        duration: DurationId::new("battle"),
        change: ActiveChange::Modify {
            field: FieldName::new("power"),
            amount,
        },
        turn: TurnNumber::new(1).expect("a Turn Number is at least 1"),
    }
}

fn began(effect: LastingEffect) -> Event {
    Event::LastingEffectBegan { effect }
}

fn ended(effect: LastingEffect) -> Event {
    Event::LastingEffectEnded { effect }
}

fn give_don(seat: u32, don: CardInstanceId, host: CardInstanceId) -> Action {
    declared(seat, "give_don", &[don, host])
}

fn pass(seat: u32) -> Action {
    Action::Pass { player: p(seat) }
}

fn tapped(card: CardInstanceId) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("tapped"),
        value: FieldValue::Bool(true),
    }
}

fn state_became(card: CardInstanceId, state: &str, value: bool) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new(state),
        value: FieldValue::Bool(value),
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

/// The Event of the Player state `state` of the attacking Player (seat 0) taking `value`.
fn battle_became(state: &str, value: FieldValue) -> Event {
    Event::PlayerStateChanged {
        player: p(0),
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

/// The Stack Item of `attack(attacker, target)`, the target in `target_zone`.
fn attack_item(attacker: CardInstanceId, target: CardInstanceId, target_zone: &str) -> StackItem {
    StackItem {
        controller: p(0),
        source: StackSource::Action(ActionId::new("attack")),
        bound: vec![
            bound("attacker", attacker, "character_area"),
            bound("target", target, target_zone),
        ],
    }
}

/// The Stack Item of a `block` by seat 1 with `blocker`.
fn block_item(blocker: CardInstanceId) -> StackItem {
    StackItem {
        controller: p(1),
        source: StackSource::Action(ActionId::new("block")),
        bound: vec![bound("blocker", blocker, "character_area")],
    }
}

/// The Stack Item of a `counter` by seat 1 with `card`, helping the card `helped` in `helped_zone`: the
/// cost moved the card to the Trash.
fn counter_item(card: CardInstanceId, helped: CardInstanceId, helped_zone: &str) -> StackItem {
    StackItem {
        controller: p(1),
        source: StackSource::Action(ActionId::new("counter")),
        bound: vec![
            bound("card", card, "trash"),
            bound("helped", helped, helped_zone),
        ],
    }
}

fn rebound(blocker: CardInstanceId) -> Event {
    Event::OpeningItemRebound {
        param: ParamName::new("target"),
        card: blocker,
        zone: zone("character_area"),
    }
}

fn resolved(item: StackItem) -> Event {
    Event::ItemResolved { item }
}

fn pushed(item: StackItem) -> Event {
    Event::ItemPushed { item }
}

/// The real Leader Ruleset with the test-only characters in its catalog, and a legal Deck List per
/// seat: the real Leader of the seat, the 50-card test main deck and the 10 DON!! cards.
fn battle_ruleset() -> (DeclarativeRuleset, Vec<DeckList>) {
    let mut catalog = CATALOG.to_string();
    for (id, power, counter, blocker) in TEST_CHARACTERS {
        catalog.push_str(&format!(
            "  - {{ id: {id}, type: character, fields: {{ name: \"{id}\", cost: 1, power: {power}, counter: {counter}, blocker: {blocker}, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }} }}\n"
        ));
    }
    let text = edit(
        RULESET,
        "size: 50, max_copies: 4",
        "size: 50, max_copies: 50",
    );
    let definition = load_ruleset_definition(&text).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, &catalog).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let main_deck: String = DECK_COUNTS
        .iter()
        .map(|(id, count)| format!("      - {{ card: {id}, count: {count} }}\n"))
        .collect();
    let decks: Vec<DeckList> = ["marshal_veyra", "oracle_brisel"]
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
    /// Turn 1, seat 0 in Main, both hands back in their decks and both Players' first Turns over.
    fn new(ruleset: &'a DeclarativeRuleset, decks: &[DeckList]) -> Self {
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
            game.arrange(vec![Event::PlayerStateChanged {
                player: p(seat),
                state: PlayerStateId::new("first_turn_over"),
                value: FieldValue::Bool(true),
            }]);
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

    /// Moves a card of `seat` that is of Card Definition `definition` and in the deck into `to`.
    fn bring(&mut self, definition: &str, seat: u32, to: &str) -> CardInstanceId {
        let found = self
            .state
            .cards()
            .iter()
            .find(|card| {
                card.owner() == p(seat)
                    && card.definition().as_str() == definition
                    && self.state.zone_of(card.id()) == Some(&zone("deck"))
            })
            .map(|card| card.id())
            .expect("the deck holds the card");
        self.arrange(vec![moved(found, seat, "deck", to)]);
        found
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

    fn leader(&self, seat: u32) -> CardInstanceId {
        self.zone(seat, "leader_area")[0]
    }

    fn legal(&self) -> Vec<Action> {
        self.ruleset.legal_actions(&self.state)
    }

    fn is_tapped(&self, card: CardInstanceId) -> bool {
        self.state
            .card(card)
            .and_then(|instance| instance.state_value(&StateName::new("tapped")))
            == Some(&FieldValue::Bool(true))
    }

    /// The Battle of seat 0, the attacking Player: `(attacking, block_step_over)`.
    fn battle(&self) -> (FieldValue, FieldValue) {
        let read = |name: &str| {
            self.state
                .player_state_value(p(0), &PlayerStateId::new(name))
                .unwrap_or_else(|| panic!("seat 0 has the Player state `{name}`"))
                .clone()
        };
        (read("attacking"), read("block_step_over"))
    }

    /// The Battle at rest: nobody attacking, the Block Step not over, no effect of the battle left.
    fn assert_battle_over(&self, what: &str) {
        assert_eq!(
            self.battle(),
            (FieldValue::Bool(false), FieldValue::Bool(false)),
            "{what}: the two Battle states are at their init values"
        );
        assert!(
            self.state.lasting_effects().is_empty(),
            "{what}: no effect of the battle is left"
        );
        assert!(self.state.stack().is_empty(), "{what}: the window closed");
    }

    /// One whole battle: the attack, an optional block, each counter in order, and the defender's
    /// last Pass. The attacker passes to resolve every response. Returns the Events of the last Pass.
    fn run_battle(
        &mut self,
        attacker: CardInstanceId,
        target: CardInstanceId,
        blocker: Option<CardInstanceId>,
        counters: &[CardInstanceId],
    ) -> Vec<Event> {
        self.act(attack(attacker, target));
        if let Some(blocker) = blocker {
            self.act(block(1, blocker));
            self.act(pass(0));
        }
        let defending = blocker.unwrap_or(target);
        for &card in counters {
            self.act(counter(1, card, defending));
            self.act(pass(0));
        }
        self.act(pass(1))
    }
}

/// The power the Lasting Effects in the state give `card` in all.
fn bonus(game: &Game<'_>, card: CardInstanceId) -> i64 {
    game.state
        .lasting_effects()
        .iter()
        .filter(|effect| effect.card == card)
        .map(|effect| match &effect.change {
            ActiveChange::Modify { amount, .. } => *amount,
            ActiveChange::Prohibit { .. } => 0,
        })
        .sum()
}

// ---- the attack opens the window

#[test]
fn an_attack_taps_the_attacker_and_opens_the_battle_window_for_the_defender() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let wall = game.bring("wall", 1, "character_area");
    let bulwark = game.bring("bulwark", 1, "character_area");
    let _non_blocker = game.bring("mid", 1, "character_area");
    let spark = game.bring("spark", 1, "hand");
    let ward = game.bring("ward", 1, "hand");
    let _no_counter = game.bring("plain", 1, "hand");

    // The cost Events (the tap, then the Battle begins), then the push of the item.
    let events = game.act(attack(striker, target));
    assert_eq!(
        events,
        vec![
            tapped(striker),
            battle_became("attacking", FieldValue::Bool(true)),
            pushed(attack_item(striker, target, "character_area")),
        ]
    );
    assert!(game.is_tapped(striker));
    assert_eq!(
        game.state.stack(),
        [attack_item(striker, target, "character_area")]
    );
    assert_eq!(game.state.priority(), Some(p(1)), "the defender decides");
    assert_eq!(game.state.deciding_player(), p(1));

    // The defender's Legal Actions: Pass, then the blocks (active Characters with the keyword), then
    // the counters (Hand cards with a counter value above 0, each helping the Leader or a Character of
    // the defender), each in ascending Card Instance Id.
    let mut blocks = [wall, bulwark];
    blocks.sort();
    let mut counters = [spark, ward];
    counters.sort();
    let mut expected = vec![pass(1)];
    expected.extend(blocks.iter().map(|&card| block(1, card)));
    let mut helped = vec![game.leader(1)];
    helped.extend(game.zone(1, "character_area"));
    helped.sort();
    for card in counters {
        expected.extend(helped.iter().map(|&helped| counter(1, card, helped)));
    }
    assert_eq!(game.legal(), expected);

    // The attacker has no Legal Action, and each Action it names is rejected as not its turn to decide.
    let not_deciding = Rejection::NotDecidingPlayer {
        player: p(0),
        deciding: p(1),
    };
    for action in [
        pass(0),
        declared(0, "pass_turn", &[]),
        attack(striker, target),
        block(0, striker),
        counter(0, striker, striker),
    ] {
        game.assert_rejected(&action, not_deciding.clone());
    }
}

// ---- a block

#[test]
fn a_block_makes_the_blocker_the_target_and_taps_it() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let wall = game.bring("wall", 1, "character_area");
    let bulwark = game.bring("bulwark", 1, "character_area");
    let leader = game.leader(1);
    let top_life = *game.zone(1, "life_area").last().expect("a Life card");
    let life_before = game.zone(1, "life_area");

    // The attack is on the Leader; every branch below starts here.
    game.act(attack(striker, leader));
    let control = game.clone();

    // Control: nobody blocks, the Leader is hit (5000 against 5000), its top Life card goes to its Hand.
    let mut unblocked = control.clone();
    assert_eq!(
        unblocked.act_and_take(pass(1)),
        vec![
            resolved(attack_item(striker, leader, "leader_area")),
            moved(top_life, 1, "life_area", "damage_area"),
            took(leader),
            moved(top_life, 1, "damage_area", "hand"),
            battle_end_reached(0),
            battle_became("attacking", FieldValue::Bool(false)),
        ]
    );

    // The block: the cost taps the blocker and records the block; the item waits; Priority flips to
    // the attacker, whose only Legal Action is Pass.
    let events = game.act(block(1, wall));
    assert_eq!(
        events,
        vec![
            tapped(wall),
            battle_became("block_step_over", FieldValue::Bool(true)),
            pushed(block_item(wall)),
        ]
    );
    assert!(game.is_tapped(wall), "the blocker is tapped when it blocks");
    assert_eq!(
        game.state.stack(),
        [
            attack_item(striker, leader, "leader_area"),
            block_item(wall)
        ]
    );
    assert_eq!(game.state.priority(), Some(p(0)));
    assert_eq!(game.legal(), vec![pass(0)]);

    // The attacker's Pass resolves the block: the blocker is the attack's target now (the same
    // param, in the zone the blocker is in).
    let blocked_item = attack_item(striker, wall, "character_area");
    assert_eq!(
        game.act(pass(0)),
        vec![resolved(block_item(wall)), rebound(wall)]
    );
    assert_eq!(game.state.stack(), std::slice::from_ref(&blocked_item));
    assert_eq!(game.state.priority(), Some(p(1)));

    // The defender's Pass compares against the blocker: a weak blocker (3000) is beaten by the striker
    // (5000) and goes to the Trash, and the Leader's Life area is unchanged.
    let events = game.act(pass(1));
    assert_eq!(
        events,
        vec![
            resolved(blocked_item.clone()),
            state_became(wall, "tapped", false),
            state_became(wall, "knocked_out", true),
            moved(wall, 1, "character_area", "trash"),
            battle_end_reached(0),
            battle_became("block_step_over", FieldValue::Bool(false)),
            battle_became("attacking", FieldValue::Bool(false)),
        ]
    );
    assert_eq!(game.zone(1, "life_area"), life_before);
    assert_eq!(game.zone(1, "trash"), vec![wall]);
    game.assert_battle_over("a beaten blocker");

    // A strong blocker (6000) is not beaten: no Event but the clearing, and the Leader is untouched.
    let mut strong = control.clone();
    strong.act(block(1, bulwark));
    strong.act(pass(0));
    let events = strong.act(pass(1));
    assert_eq!(
        events,
        vec![
            resolved(attack_item(striker, bulwark, "character_area")),
            battle_end_reached(0),
            battle_became("block_step_over", FieldValue::Bool(false)),
            battle_became("attacking", FieldValue::Bool(false)),
        ]
    );
    assert_eq!(strong.zone(1, "life_area"), life_before);
    assert_eq!(strong.zone(1, "character_area"), vec![wall, bulwark]);
    strong.assert_battle_over("an unbeaten blocker");
}

#[test]
fn an_observer_follows_a_block_to_the_new_target() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let wall = game.bring("wall", 1, "character_area");
    let leader = game.leader(1);
    game.act(attack(striker, leader));
    game.act(block(1, wall));

    for seat in 0..2 {
        let mut observer = ruleset
            .observer(Viewer::Player(p(seat)), &game.empty, &game.events)
            .expect("the Observer is built");
        let before = game.state.clone();
        let action = pass(0);
        let transition = ruleset
            .transition(&game.state, &action)
            .expect("the attacker's Pass is accepted");
        let step = ruleset
            .follow_transition(&mut observer, &before, &action, &transition)
            .expect("the Pass is followed");
        let handle = |card| {
            observer
                .observed_card(card)
                .expect("a public card has a handle")
        };
        let (striker_handle, wall_handle, leader_handle) =
            (handle(striker), handle(wall), handle(leader));

        // The Observed Event names the param, the blocker's handle and the zone, in trace order after
        // the resolution of the block item.
        assert!(
            matches!(&step.events[0], ObservedEvent::ItemResolved { item }
                if item.source == ObservedStackSource::Action(ActionId::new("block"))),
            "Viewer {seat}: {:?}",
            step.events
        );
        assert_eq!(
            step.events[1],
            ObservedEvent::OpeningItemRebound {
                param: ParamName::new("target"),
                card: wall_handle,
                zone: zone("character_area"),
            },
            "Viewer {seat}"
        );
        // The Observed Stack, which is public, follows: the attack item's target is the blocker now.
        let observed_bound = |param: &str, card, zone_id: &str| ObservedBoundCard {
            param: ParamName::new(param),
            zone: zone(zone_id),
            card: Some(card),
        };
        assert_eq!(
            step.state.stack(),
            [ObservedStackItem {
                controller: p(0),
                source: ObservedStackSource::Action(ActionId::new("attack")),
                bound: vec![
                    observed_bound("attacker", striker_handle, "character_area"),
                    observed_bound("target", wall_handle, "character_area"),
                ],
            }],
            "Viewer {seat}"
        );
        assert_ne!(wall_handle, leader_handle);
    }
}

#[test]
fn a_second_block_is_rejected() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let wall = game.bring("wall", 1, "character_area");
    let bulwark = game.bring("bulwark", 1, "character_area");
    game.act(attack(striker, target));
    game.act(block(1, wall));
    game.act(pass(0));

    // The first block resolved and the defender holds Priority again: a second blocker, active and
    // with the keyword, is refused because the attack is blocked already.
    assert_eq!(game.state.priority(), Some(p(1)));
    game.assert_rejected(
        &block(1, bulwark),
        Rejection::WhereConditionNotMet {
            param: ParamName::new("blocker"),
            card: bulwark,
        },
    );
    assert!(
        !game
            .legal()
            .iter()
            .any(|action| matches!(action, Action::Declared { action, .. } if action == &ActionId::new("block"))),
        "no block is listed"
    );
    // The first blocker itself, tapped, is refused for the same reason first: the block is used.
    game.assert_rejected(
        &block(1, wall),
        Rejection::WhereConditionNotMet {
            param: ParamName::new("blocker"),
            card: wall,
        },
    );
}

#[test]
fn a_tapped_blocker_is_rejected() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let bulwark = game.bring("bulwark", 1, "character_area");
    game.tap(bulwark);
    game.act(attack(striker, target));

    // The keyword and the Battle allow it; the cost refuses the tap of a tapped card.
    game.assert_rejected(
        &block(1, bulwark),
        Rejection::CardAlreadyTapped { card: bulwark },
    );
    assert_eq!(game.legal(), vec![pass(1)]);
}

#[test]
fn a_character_without_the_blocker_keyword_cannot_block() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let mid = game.bring("mid", 1, "character_area");
    game.act(attack(striker, target));

    game.assert_rejected(
        &block(1, mid),
        Rejection::WhereConditionNotMet {
            param: ParamName::new("blocker"),
            card: mid,
        },
    );
}

#[test]
fn the_attacking_player_cannot_block() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let own_wall = game.bring("wall", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let spark = game.bring("spark", 1, "hand");
    game.act(attack(striker, target));

    // Without Priority: the defender holds it.
    game.assert_rejected(
        &block(0, own_wall),
        Rejection::NotDecidingPlayer {
            player: p(0),
            deciding: p(1),
        },
    );
    // With Priority, after a counter of the defender: the Battle is not the attacker's to defend.
    game.act(counter(1, spark, target));
    assert_eq!(game.state.priority(), Some(p(0)));
    game.assert_rejected(
        &block(0, own_wall),
        Rejection::WhereConditionNotMet {
            param: ParamName::new("blocker"),
            card: own_wall,
        },
    );
    assert_eq!(game.legal(), vec![pass(0)]);
}

// ---- counters

#[test]
fn counters_add_up_over_one_battle_and_save_the_defending_card() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let spark_a = game.bring("spark", 1, "hand");
    let spark_b = game.bring("spark", 1, "hand");
    game.act(attack(striker, target));

    // The first counter: the cost moves the card from the Hand to the Trash, the item waits, and the
    // attacker's Pass gives the card it names its counter value (2000) for this battle.
    let events = game.act(counter(1, spark_a, target));
    assert_eq!(
        events,
        vec![
            moved(spark_a, 1, "hand", "trash"),
            battle_became("block_step_over", FieldValue::Bool(true)),
            pushed(counter_item(spark_a, target, "character_area")),
        ]
    );
    assert_eq!(game.state.priority(), Some(p(0)));
    assert_eq!(game.legal(), vec![pass(0)]);
    assert_eq!(
        game.act(pass(0)),
        vec![
            resolved(counter_item(spark_a, target, "character_area")),
            began(counted_for(target, 2000)),
        ]
    );
    assert_eq!(bonus(&game, target), 2000);
    assert_eq!(game.state.priority(), Some(p(1)));

    // 5000 against 2000 + 2000: the striker still wins, the character goes to the Trash. The Battle is cleared.
    let mut one_counter = game.clone();
    assert_eq!(
        one_counter.act(pass(1)),
        vec![
            resolved(attack_item(striker, target, "character_area")),
            state_became(target, "tapped", false),
            state_became(target, "knocked_out", true),
            moved(target, 1, "character_area", "trash"),
            battle_end_reached(0),
            battle_became("block_step_over", FieldValue::Bool(false)),
            battle_became("attacking", FieldValue::Bool(false)),
        ]
    );
    one_counter.assert_battle_over("one counter");

    // The second counter: the Block Step is over already, so its cost only moves the card. The two
    // effects give 4000 in all before the defender's last Pass. 5000 against 2000 + 4000: the striker loses,
    // the character stays, nothing but the clearing happens.
    assert_eq!(
        game.act(counter(1, spark_b, target)),
        vec![
            moved(spark_b, 1, "hand", "trash"),
            pushed(counter_item(spark_b, target, "character_area")),
        ]
    );
    game.act(pass(0));
    assert_eq!(bonus(&game, target), 4000, "counters add up");
    assert_eq!(
        game.act(pass(1)),
        vec![
            resolved(attack_item(striker, target, "character_area")),
            battle_end_reached(0),
            ended(counted_for(target, 2000)),
            ended(counted_for(target, 2000)),
            battle_became("block_step_over", FieldValue::Bool(false)),
            battle_became("attacking", FieldValue::Bool(false)),
        ]
    );
    assert_eq!(
        game.zone(1, "character_area"),
        vec![target],
        "the character is saved"
    );
    assert_eq!(game.zone(1, "trash"), vec![spark_a, spark_b]);
    game.assert_battle_over("two counters");
}

#[test]
fn an_attacker_with_a_given_don_card_and_the_counters_are_both_in_the_comparison() {
    // The striker (5000) is given one DON!! card (6000) against `plain` (2000): two sparks make
    // 2000 + 4000 = 6000, which the striker still beats (a tie wins); a third card, `ward` (1000),
    // makes 7000 and saves the Character.
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let don = game.zone(0, "cost_area")[0];
    game.act(give_don(0, don, striker));
    let sparks = [
        game.bring("spark", 1, "hand"),
        game.bring("spark", 1, "hand"),
    ];
    let ward = game.bring("ward", 1, "hand");

    let mut tie = game.clone();
    let events = tie.run_battle(striker, target, None, &sparks);
    assert!(
        events.contains(&moved(target, 1, "character_area", "trash")),
        "6000 against 6000 is won: {events:?}"
    );
    let mut saved = game.clone();
    let events = saved.run_battle(striker, target, None, &[sparks[0], sparks[1], ward]);
    assert!(
        !events.contains(&moved(target, 1, "character_area", "trash")),
        "6000 against 7000 is lost: {events:?}"
    );
    assert_eq!(saved.zone(1, "character_area"), vec![target]);
}

#[test]
fn the_counter_effects_are_gone_after_the_battle_whatever_the_result() {
    // Each battle below is followed by a second attack of another striker on `mid` (power 4000), which
    // the striker (5000) beats by its base power and would lose to if a counter's 2000 remained on it
    // (4000 + 2000 is 6000).
    let (ruleset, decks) = battle_ruleset();
    let mut start = Game::new(&ruleset, &decks);
    let strikers = [
        start.bring("striker", 0, "character_area"),
        start.bring("striker", 0, "character_area"),
    ];
    let plain = start.bring("plain", 1, "character_area");
    start.tap(plain);
    let mid = start.bring("mid", 1, "character_area");
    start.tap(mid);
    let wall = start.bring("wall", 1, "character_area");
    let sparks = [
        start.bring("spark", 1, "hand"),
        start.bring("spark", 1, "hand"),
        start.bring("spark", 1, "hand"),
    ];

    // A battle the attacker lost: two counters save `plain`.
    let mut lost = start.clone();
    let events = lost.run_battle(strikers[0], plain, None, &sparks[..2]);
    assert!(!events.contains(&moved(plain, 1, "character_area", "trash")));
    lost.assert_battle_over("a lost battle");

    // A battle the attacker won: one counter is not enough against `plain`.
    let mut won = start.clone();
    let events = won.run_battle(strikers[0], plain, None, &sparks[..1]);
    assert!(events.contains(&moved(plain, 1, "character_area", "trash")));
    won.assert_battle_over("a won battle");

    // A blocked battle: the block is cleared too, and a block is possible again in the next one.
    let mut blocked = start.clone();
    let events = blocked.run_battle(strikers[0], plain, Some(wall), &sparks[..1]);
    assert!(events.contains(&moved(wall, 1, "character_area", "trash")));
    blocked.assert_battle_over("a blocked battle");

    for (name, mut game) in [("lost", lost), ("won", won), ("blocked", blocked)] {
        let events = game.run_battle(strikers[1], mid, None, &[]);
        assert!(
            events.contains(&moved(mid, 1, "character_area", "trash")),
            "{name}: the second attack compares against the base power: {events:?}"
        );
        game.assert_battle_over(name);
    }
    // After the blocked battle `wall` is gone, so the block of the next battle is shown with another
    // blocker: the `block_step_over` flag was cleared.
    let mut again = start.clone();
    let bulwark = again.bring("bulwark", 1, "character_area");
    again.run_battle(strikers[0], plain, Some(wall), &[]);
    again.act(attack(strikers[1], mid));
    assert!(
        again.legal().contains(&block(1, bulwark)),
        "a second battle can be blocked again"
    );
}

#[test]
fn counters_after_a_block_apply_to_the_blocker() {
    // The striker (5000) attacks the Leader and `wall` (3000) blocks. Two counters, 2000 and 1000,
    // make 6000: the blocker is the defending card, it is saved, and no Life card moves.
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let wall = game.bring("wall", 1, "character_area");
    let spark = game.bring("spark", 1, "hand");
    let ward = game.bring("ward", 1, "hand");
    let leader = game.leader(1);
    let life_before = game.zone(1, "life_area");
    game.act(attack(striker, leader));

    assert_eq!(
        game.act(block(1, wall)),
        vec![
            tapped(wall),
            battle_became("block_step_over", FieldValue::Bool(true)),
            pushed(block_item(wall)),
        ]
    );
    assert_eq!(
        game.act(pass(0)),
        vec![resolved(block_item(wall)), rebound(wall)]
    );

    for (card, amount, total) in [(spark, 2000, 2000), (ward, 1000, 3000)] {
        assert_eq!(
            game.act(counter(1, card, wall)),
            vec![
                moved(card, 1, "hand", "trash"),
                pushed(counter_item(card, wall, "character_area"))
            ]
        );
        assert_eq!(
            game.act(pass(0)),
            vec![
                resolved(counter_item(card, wall, "character_area")),
                began(counted_for(wall, amount)),
            ]
        );
        assert_eq!(bonus(&game, wall), total);
    }

    assert_eq!(
        game.act(pass(1)),
        vec![
            resolved(attack_item(striker, wall, "character_area")),
            battle_end_reached(0),
            ended(counted_for(wall, 2000)),
            ended(counted_for(wall, 1000)),
            battle_became("block_step_over", FieldValue::Bool(false)),
            battle_became("attacking", FieldValue::Bool(false)),
        ]
    );
    assert_eq!(game.zone(1, "character_area"), vec![wall]);
    assert_eq!(game.zone(1, "life_area"), life_before);
    game.assert_battle_over("block, then counters");
}

/// Whether `block` is among the Legal Actions.
fn lists_a_block(game: &Game<'_>) -> bool {
    game.legal().iter().any(
        |action| matches!(action, Action::Declared { action, .. } if action == &ActionId::new("block")),
    )
}

#[test]
fn a_block_after_a_counter_is_rejected() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let wall = game.bring("wall", 1, "character_area");
    let spark = game.bring("spark", 1, "hand");
    game.act(attack(striker, target));
    assert!(
        game.legal().contains(&block(1, wall)),
        "the blocker may block before any counter"
    );

    // The cost of the counter ends the Block Step, before the counter resolves.
    game.act(counter(1, spark, target));
    assert_eq!(game.battle().1, FieldValue::Bool(true));
    game.assert_rejected(
        &block(1, wall),
        Rejection::NotDecidingPlayer {
            player: p(1),
            deciding: p(0),
        },
    );
    assert!(!lists_a_block(&game));

    // After the counter resolved the defender decides again, and the active [Blocker] is refused.
    game.act(pass(0));
    assert_eq!(game.state.priority(), Some(p(1)));
    assert!(!game.is_tapped(wall));
    game.assert_rejected(
        &block(1, wall),
        Rejection::WhereConditionNotMet {
            param: ParamName::new("blocker"),
            card: wall,
        },
    );
    assert!(!lists_a_block(&game), "no block is listed");
}

#[test]
fn a_block_after_the_defender_declined_is_rejected() {
    // The defender declines the block by the Pass that resolves the attack.
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let wall = game.bring("wall", 1, "character_area");
    game.act(attack(striker, target));
    game.act(pass(1));
    game.assert_battle_over("an unblocked battle");

    // The attacker is back in their Main Phase: the defender does not decide, and `block` is no
    // Action of the phase.
    game.assert_rejected(
        &block(1, wall),
        Rejection::NotDecidingPlayer {
            player: p(1),
            deciding: p(0),
        },
    );
    game.assert_rejected(
        &block(0, wall),
        Rejection::ActionNotInCurrentPhase {
            action: ActionId::new("block"),
        },
    );
    assert!(!lists_a_block(&game));
}

#[test]
fn a_block_is_possible_again_in_the_next_battle() {
    let (ruleset, decks) = battle_ruleset();
    let mut start = Game::new(&ruleset, &decks);
    let strikers = [
        start.bring("striker", 0, "character_area"),
        start.bring("striker", 0, "character_area"),
    ];
    let leader = start.leader(1);
    let wall = start.bring("wall", 1, "character_area");
    let bulwark = start.bring("bulwark", 1, "character_area");
    let spark = start.bring("spark", 1, "hand");

    // After a Battle with only counters, and after one with a block.
    for (what, blocker, counters) in [
        ("counters only", None, vec![spark]),
        ("a block", Some(wall), vec![]),
    ] {
        let mut game = start.clone();
        game.run_battle(strikers[0], leader, blocker, &counters);
        game.assert_battle_over(what);
        game.act(attack(strikers[1], leader));
        assert!(game.legal().contains(&block(1, bulwark)), "{what}");
        assert_eq!(
            game.act(block(1, bulwark)),
            vec![
                tapped(bulwark),
                battle_became("block_step_over", FieldValue::Bool(true)),
                pushed(block_item(bulwark)),
            ],
            "{what}"
        );
    }
}

#[test]
fn a_card_with_counter_0_cannot_counter() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let no_counter = game.bring("plain", 1, "hand");
    game.act(attack(striker, target));

    game.assert_rejected(
        &counter(1, no_counter, target),
        Rejection::WhereConditionNotMet {
            param: ParamName::new("card"),
            card: no_counter,
        },
    );
    assert_eq!(game.legal(), vec![pass(1)]);
}

#[test]
fn a_card_outside_the_hand_cannot_counter() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let on_field = game.bring("spark", 1, "character_area");
    let in_deck = game
        .zone(1, "deck")
        .into_iter()
        .find(|&card| {
            game.state
                .card(card)
                .map(|instance| instance.definition().as_str())
                == Some("spark")
        })
        .expect("a spark is in the deck");
    game.act(attack(striker, target));

    for card in [on_field, in_deck] {
        game.assert_rejected(
            &counter(1, card, target),
            Rejection::CardNotInZone {
                param: ParamName::new("card"),
                card,
                zone: zone("hand"),
            },
        );
    }
    // Once countered, a card in the Trash cannot counter again.
    let spark = game.bring("spark", 1, "hand");
    game.act(counter(1, spark, target));
    game.act(pass(0));
    game.assert_rejected(
        &counter(1, spark, target),
        Rejection::CardNotInZone {
            param: ParamName::new("card"),
            card: spark,
            zone: zone("hand"),
        },
    );
}

#[test]
fn the_attacking_player_cannot_counter() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let wall = game.bring("wall", 1, "character_area");
    let own_spark = game.bring("spark", 0, "hand");
    game.act(attack(striker, target));

    // Without Priority.
    game.assert_rejected(
        &counter(0, own_spark, striker),
        Rejection::NotDecidingPlayer {
            player: p(0),
            deciding: p(1),
        },
    );
    // With Priority, after a block of the defender.
    game.act(block(1, wall));
    assert_eq!(game.state.priority(), Some(p(0)));
    game.assert_rejected(
        &counter(0, own_spark, striker),
        Rejection::WhereConditionNotMet {
            param: ParamName::new("card"),
            card: own_spark,
        },
    );
    assert_eq!(game.legal(), vec![pass(0)]);
}

// ---- observations

#[test]
fn the_attacker_sees_counter_cards_in_the_trash_and_never_the_defenders_hand() {
    let (ruleset, decks) = battle_ruleset();
    let mut game = Game::new(&ruleset, &decks);
    let striker = game.bring("striker", 0, "character_area");
    let target = game.bring("plain", 1, "character_area");
    game.tap(target);
    let spark = game.bring("spark", 1, "hand");
    let _ward = game.bring("ward", 1, "hand");
    let _kept = game.bring("bulwark", 1, "hand");

    let mut observer = ruleset
        .observer(Viewer::Player(p(0)), &game.empty, &game.events)
        .expect("the Observer is built");
    let hand_of_defender = |observed: &tcg_engine::declarative::ObservedGameState| {
        observed
            .zone(p(1), &zone("hand"))
            .expect("the Hand is observed")
            .clone()
    };
    let before = ruleset
        .observe(&observer, &game.state)
        .expect("the state is observed");
    let hand = hand_of_defender(&before);
    assert!(hand.cards().is_none(), "the attacker cannot see the Hand");
    assert_eq!(hand.unseen_count(), Some(3));

    // The whole battle, followed by the attacker: the counter card is the one card of the defender's
    // Hand that comes into its sight.
    let mut observed_events = Vec::new();
    let mut last_state = before;
    for action in [
        attack(striker, target),
        counter(1, spark, target),
        pass(0),
        pass(1),
    ] {
        let previous = game.state.clone();
        let transition = ruleset
            .transition(&previous, &action)
            .expect("the Action is accepted");
        let step = ruleset
            .follow_transition(&mut observer, &previous, &action, &transition)
            .expect("the transition is followed");
        game.state = transition.state;
        observed_events.extend(step.events);
        // At every step the attacker sees the defender's Hand as a count only.
        assert!(
            hand_of_defender(&step.state).cards().is_none(),
            "the attacker cannot see the Hand after {action:?}"
        );
        last_state = step.state;
    }
    let revealed: Vec<&ObservedEvent> = observed_events
        .iter()
        .filter(|event| matches!(event, ObservedEvent::CardMovedIntoSight { .. }))
        .collect();
    assert_eq!(revealed.len(), 1, "one card comes into sight: {revealed:?}");
    assert!(
        matches!(revealed[0], ObservedEvent::CardMovedIntoSight { player, from, to, definition, .. }
            if *player == p(1) && from == &zone("hand") && to == &zone("trash")
                && definition.as_str() == "spark"),
        "the counter card enters the Trash in sight: {:?}",
        revealed[0]
    );
    assert!(
        !observed_events
            .iter()
            .any(|event| matches!(event, ObservedEvent::CardMovedOutOfSight { .. })),
        "nothing the attacker saw left its sight"
    );

    // After: the Trash shows the card once, the Hand is still unseen and still holds the other two.
    let trash = last_state
        .zone(p(1), &zone("trash"))
        .expect("the Trash is observed");
    let shown = trash.cards().expect("the Trash is public");
    // The Trash holds the Character the striker K.O.'d (5000 against 2000 + 2000) and the counter card.
    let mut in_trash: Vec<&str> = shown
        .iter()
        .map(|&handle| {
            last_state
                .card(handle)
                .expect("a seen card")
                .definition()
                .as_str()
        })
        .collect();
    in_trash.sort_unstable();
    assert_eq!(in_trash, ["plain", "spark"]);
    let hand = hand_of_defender(&last_state);
    assert!(hand.cards().is_none(), "still no sight of the Hand");
    assert_eq!(hand.unseen_count(), Some(2));
    let definitions_of_defender: Vec<&str> = last_state
        .cards()
        .iter()
        .filter(|visible| visible.owner() == p(1))
        .map(|visible| visible.definition().as_str())
        .collect();
    assert_eq!(
        definitions_of_defender
            .iter()
            .filter(|d| **d == "spark")
            .count(),
        1,
        "the counter card's definition shows once, in the Trash"
    );
    assert!(
        !definitions_of_defender.contains(&"ward") && !definitions_of_defender.contains(&"bulwark"),
        "no card of the Hand shows: {definitions_of_defender:?}"
    );
}
