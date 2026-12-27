//! Acceptance tests for ticket [72] (#191, ADR-0083) in the Leader Ruleset
//! (`rulesets/leader-ruleset/`): a K.O. is not any trashing, and a Character that leaves the
//! Character area is a new card where it arrives. A K.O. (a lost battle, `ash_viper`) sets the
//! instance state `knocked_out` just before the move to the trash, which [On K.O.] reads; every
//! effect that takes a Character out of the Character area first returns its given DON!! cards rested
//! and resets its states. `harbor_crane` returns one of its controller's Characters of cost 3 or less
//! to their Hand, and `pyre_keeper` trashes one of cost 2 or less, without a K.O., and draws 2.
//!
//! The other rules of the ticket are tested in `zone_empty.rs` and `leader_ruleset.rs` (a deck at 0)
//! and in `leader_battle.rs` (the block before the counters).
//!
//! The tests load the real ruleset with the real catalog, both seats playing a 50-card main deck of
//! seven real Characters (the ruleset text edited to allow 50 copies). A scene is arranged by applying
//! Events to the GameState, as an arrangement is not a transition and wakes no trigger: the hands are
//! put back in the deck, both Players' first Turns are over, and each test brings the cards it needs
//! into the zones it needs. Turn 1, seat 0 acts, in the Main Phase, with one active DON!! card.
//!
//! The Event Traces are asserted whole, as literals read off the rules of the ticket.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Answer, Argument, CardInstanceId, DeclarativeRuleset, Event, GameState, ObservedAnswer,
    ObservedCard, ObservedEvent, Rejection, TakenArgument, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, CardTypeId, FieldValue, Initializer, PlayerStateId, StateName, ZoneId,
};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");

/// How many of each Character a main deck holds: 50 cards in all.
const DECK_COUNTS: [(&str, u32); 7] = [
    ("harbor_crane", 6),
    ("pyre_keeper", 6),
    ("rune_scribe", 6),
    ("grave_beetle", 8),
    ("ash_viper", 6),
    ("ember_ox", 6),
    ("pebble_imp", 12),
];

// ---- helpers

/// The instance states of a Character, as a card that was never in the Character area has them: the
/// names and the initial values of its Card Type, so a state the ruleset adds later is checked too.
fn initial_states(ruleset: &DeclarativeRuleset) -> Vec<(&str, FieldValue)> {
    ruleset
        .definition()
        .card_type(&CardTypeId::new("character"))
        .expect("the Leader Ruleset has Characters")
        .instance_state()
        .iter()
        .map(|state| match state.init() {
            Initializer::Literal(value) => (state.name().as_str(), value.clone()),
            Initializer::FromField(field) => panic!(
                "`{}` starts at the field `{}`, which this check does not read",
                state.name().as_str(),
                field.as_str()
            ),
        })
        .collect()
}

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

fn play(card: CardInstanceId) -> Action {
    declared(0, "play_character", &[card])
}

fn activate(card: CardInstanceId) -> Action {
    Action::Activate {
        player: p(0),
        card,
        ability: 0,
    }
}

fn answer(card: CardInstanceId) -> Action {
    Action::Answer {
        player: p(0),
        answer: Answer::Card(card),
    }
}

fn answered(card: CardInstanceId) -> Event {
    Event::DecisionAnswered {
        player: p(0),
        answer: Answer::Card(card),
    }
}

fn state_became(card: CardInstanceId, state: &str, value: FieldValue) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new(state),
        value,
    }
}

fn set(card: CardInstanceId, state: &str, value: bool) -> Event {
    state_became(card, state, FieldValue::Bool(value))
}

fn counted(card: CardInstanceId, state: &str, value: i64) -> Event {
    state_became(card, state, FieldValue::Int(value))
}

fn moved(card: CardInstanceId, seat: u32, from: &str, to: &str) -> Event {
    Event::CardMoved {
        card,
        player: p(seat),
        from: zone(from),
        to: zone(to),
    }
}

/// The real Leader Ruleset and catalog, and a legal Deck List per seat.
fn fixture() -> (DeclarativeRuleset, Vec<DeckList>) {
    assert_eq!(
        RULESET.matches("size: 50, max_copies: 4").count(),
        1,
        "the main deck input is written once"
    );
    let text = RULESET.replacen("size: 50, max_copies: 4", "size: 50, max_copies: 50", 1);
    let definition = load_ruleset_definition(&text).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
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
/// follows.
#[derive(Clone)]
struct Game<'a> {
    ruleset: &'a DeclarativeRuleset,
    empty: GameState,
    state: GameState,
    events: Vec<Event>,
}

impl<'a> Game<'a> {
    fn new(ruleset: &'a DeclarativeRuleset, decks: &[DeckList]) -> Self {
        let creation = ruleset
            .create_game(decks, Seed(1))
            .expect("the decks create a game");
        let mut game = Game {
            ruleset,
            empty: creation.empty.clone(),
            state: creation.opening.state.clone(),
            events: creation.opening.trace.events().to_vec(),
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

    /// Moves `count` more DON!! cards of `seat` from the DON!! deck to the cost area.
    fn add_don(&mut self, seat: u32, count: usize) {
        for _ in 0..count {
            let card = self.top(seat, "don_deck");
            self.arrange(vec![moved(card, seat, "don_deck", "cost_area")]);
        }
    }

    /// Gives `host` of `seat` `count` DON!! cards, as the `give_don` Actions leave the scene: rested
    /// cards among the given DON!! cards, and the host counting them. Returns them bottom first.
    fn give(&mut self, seat: u32, host: CardInstanceId, count: i64) -> Vec<CardInstanceId> {
        let mut given = Vec::new();
        for _ in 0..count {
            let card = self.top(seat, "don_deck");
            self.arrange(vec![
                moved(card, seat, "don_deck", "given_don"),
                set(card, "tapped", true),
            ]);
            given.push(card);
        }
        self.arrange(vec![
            counted(host, "given_don_count", count),
            counted(host, "given_don_power", 1000 * count),
        ]);
        given
    }

    /// Sets every bool state a Character can carry in the Character area, `knocked_out` excepted.
    fn use_up(&mut self, card: CardInstanceId) {
        self.arrange(vec![
            set(card, "tapped", true),
            set(card, "recently_played", true),
            set(card, "ability_used", true),
        ]);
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

    fn legal(&self) -> Vec<Action> {
        self.ruleset.legal_actions(&self.state)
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

    /// The two cards a draw of 2 takes from the deck of `seat`, in the order it takes them.
    fn next_two(&self, seat: u32) -> [CardInstanceId; 2] {
        let deck = self.zone(seat, "deck");
        match deck[..] {
            [.., second, first] => [first, second],
            _ => panic!("seat {seat}'s deck holds 2 cards"),
        }
    }

    fn value(&self, card: CardInstanceId, state: &str) -> FieldValue {
        self.state
            .card(card)
            .and_then(|instance| instance.state_value(&StateName::new(state)))
            .unwrap_or_else(|| panic!("{card:?} has the state `{state}`"))
            .clone()
    }

    /// Asserts that every instance state of `card` is its initial one, `knocked_out` apart, which is
    /// `ko`.
    fn assert_new_card(&self, card: CardInstanceId, ko: bool, what: &str) {
        for (name, initial) in initial_states(self.ruleset) {
            let expected = if name == "knocked_out" {
                FieldValue::Bool(ko)
            } else {
                initial
            };
            assert_eq!(self.value(card, name), expected, "{what}: `{name}`");
        }
    }

    /// Plays the Character `definition` from the Hand of seat 0, paying `cost` DON!! cards, which are
    /// added first. Returns it; its [On Play] has paused at its Card Choice.
    fn play_and_choose(&mut self, definition: &str, cost: usize) -> CardInstanceId {
        let card = self.bring(definition, 0, "hand");
        self.add_don(0, cost);
        self.act(play(card));
        assert_eq!(self.state.deciding_player(), p(0), "{definition} asks");
        card
    }
}

// ---- [On K.O.]

#[test]
fn an_on_ko_ability_does_not_wake_for_a_character_trashed_otherwise() {
    let (ruleset, decks) = fixture();
    let mut game = Game::new(&ruleset, &decks);
    let beetle = game.bring("grave_beetle", 0, "character_area");
    game.arrange(vec![set(beetle, "tapped", true)]);
    let ox = game.bring("ember_ox", 0, "character_area");
    let don_deck = game.zone(0, "don_deck").len() - 4;
    game.play_and_choose("pyre_keeper", 4);
    // Its own Character of cost 2 or less: the beetle, not the ox, and not the keeper (cost 4).
    assert_eq!(game.legal(), vec![answer(beetle)]);
    let [first, second] = game.next_two(0);

    assert_eq!(
        game.act(answer(beetle)),
        vec![
            answered(beetle),
            set(beetle, "tapped", false),
            moved(beetle, 0, "character_area", "trash"),
            moved(first, 0, "deck", "hand"),
            moved(second, 0, "deck", "hand"),
        ],
        "no K.O.: no DON!! card moves"
    );
    assert_eq!(game.value(beetle, "knocked_out"), FieldValue::Bool(false));
    assert_eq!(game.zone(0, "don_deck").len(), don_deck);
    assert!(game.zone(0, "character_area").contains(&ox));
    assert!(game.state.stack().is_empty());
}

// ---- an [On Play] with no Candidate

#[test]
fn a_pyre_keeper_with_no_character_of_cost_2_or_less_asks_nothing_and_draws_nothing() {
    let (ruleset, decks) = fixture();
    let mut game = Game::new(&ruleset, &decks);
    let ox = game.bring("ember_ox", 0, "character_area");
    let beetle = game.bring("grave_beetle", 1, "character_area");
    let keeper = game.bring("pyre_keeper", 0, "hand");
    // With the 1 of Turn 1, the 4 DON!! cards it costs.
    game.add_don(0, 3);
    let paid = game.zone(0, "cost_area");

    // The ox (cost 4), the keeper itself (cost 4) and the opponent's beetle are no Candidates, so
    // the rest of the `do` is skipped (ADR-0034): no card is trashed and none is drawn.
    let mut expected: Vec<Event> = paid.iter().map(|&don| set(don, "tapped", true)).collect();
    expected.extend([
        moved(keeper, 0, "hand", "character_area"),
        set(keeper, "recently_played", true),
    ]);
    assert_eq!(game.act(play(keeper)), expected);
    assert_eq!(game.zone(0, "character_area"), vec![ox, keeper]);
    assert_eq!(game.zone(1, "character_area"), vec![beetle]);
    assert!(game.zone(0, "hand").is_empty());
    assert!(game.legal().contains(&declared(0, "pass_turn", &[])));
}

#[test]
fn a_harbor_crane_with_no_character_of_cost_3_or_less_asks_nothing() {
    let (ruleset, decks) = fixture();
    let mut game = Game::new(&ruleset, &decks);
    let ox = game.bring("ember_ox", 0, "character_area");
    let beetle = game.bring("grave_beetle", 1, "character_area");
    let crane = game.bring("harbor_crane", 0, "hand");
    game.add_don(0, 3);
    let paid = game.zone(0, "cost_area");

    // The ox and the crane itself cost 4, and the beetle is the opponent's.
    let mut expected: Vec<Event> = paid.iter().map(|&don| set(don, "tapped", true)).collect();
    expected.extend([
        moved(crane, 0, "hand", "character_area"),
        set(crane, "recently_played", true),
    ]);
    assert_eq!(game.act(play(crane)), expected);
    assert_eq!(game.zone(0, "character_area"), vec![ox, crane]);
    assert_eq!(game.zone(1, "character_area"), vec![beetle]);
    assert!(game.zone(0, "hand").is_empty());
    assert!(game.legal().contains(&declared(0, "pass_turn", &[])));
}

// ---- a new card

#[test]
fn a_character_returned_to_the_hand_has_its_initial_states() {
    let (ruleset, decks) = fixture();
    let mut game = Game::new(&ruleset, &decks);
    let scribe = game.bring("rune_scribe", 0, "character_area");
    let given = game.give(0, scribe, 2);
    game.use_up(scribe);
    game.play_and_choose("harbor_crane", 4);
    assert_eq!(game.legal(), vec![answer(scribe)]);

    assert_eq!(
        game.act(answer(scribe)),
        vec![
            answered(scribe),
            moved(given[1], 0, "given_don", "cost_area"),
            moved(given[0], 0, "given_don", "cost_area"),
            counted(scribe, "given_don_count", 0),
            counted(scribe, "given_don_power", 0),
            set(scribe, "tapped", false),
            set(scribe, "recently_played", false),
            set(scribe, "ability_used", false),
            moved(scribe, 0, "character_area", "hand"),
        ]
    );
    game.assert_new_card(scribe, false, "returned to the hand");
    assert!(game.zone(0, "hand").contains(&scribe));
    for card in given {
        assert!(game.zone(0, "cost_area").contains(&card));
        assert_eq!(game.value(card, "tapped"), FieldValue::Bool(true), "rested");
    }
}

#[test]
fn a_character_returned_and_played_again_may_use_its_once_per_turn_ability_again() {
    let (ruleset, decks) = fixture();
    let mut game = Game::new(&ruleset, &decks);
    let scribe = game.bring("rune_scribe", 0, "character_area");
    // With the 1 of Turn 1: 1 for the ability and 4 for the crane.
    game.add_don(0, 4);
    let events = game.act(activate(scribe));
    assert_eq!(events.last(), Some(&set(scribe, "ability_used", true)));
    let before = game.state.clone();
    assert_eq!(
        ruleset.transition(&game.state, &activate(scribe)),
        Err(Rejection::AbilityConditionNotMet {
            card: scribe,
            ability: 0
        })
    );
    assert_eq!(game.state, before);

    let crane = game.bring("harbor_crane", 0, "hand");
    game.act(play(crane));
    game.act(answer(scribe));
    // 3 to play the scribe again and 1 for the ability.
    game.add_don(0, 4);
    game.act(play(scribe));

    let events = game.act(activate(scribe));
    assert_eq!(
        events.len(),
        2,
        "one DON!! card rested, then the state: {events:?}"
    );
    assert_eq!(events[1], set(scribe, "ability_used", true));
}

#[test]
fn a_character_that_leaves_the_character_area_keeps_only_whether_it_was_ko_d() {
    let (ruleset, decks) = fixture();
    let start = Game::new(&ruleset, &decks);

    // A lost battle: a K.O.
    let mut game = start.clone();
    let ox = game.bring("ember_ox", 0, "character_area");
    let beetle = game.bring("grave_beetle", 1, "character_area");
    let given = game.give(1, beetle, 1);
    game.use_up(beetle);
    let drawn = game.top(1, "don_deck");
    game.act(declared(0, "attack", &[ox, beetle]));
    let events = game.act(Action::Pass { player: p(1) });
    assert_eq!(
        events[1..],
        [
            moved(given[0], 1, "given_don", "cost_area"),
            counted(beetle, "given_don_count", 0),
            counted(beetle, "given_don_power", 0),
            set(beetle, "tapped", false),
            set(beetle, "recently_played", false),
            set(beetle, "ability_used", false),
            set(beetle, "knocked_out", true),
            moved(beetle, 1, "character_area", "trash"),
            Event::PlayerStateChanged {
                player: p(0),
                state: PlayerStateId::new("attacking"),
                value: FieldValue::Bool(false),
            },
            moved(drawn, 1, "don_deck", "cost_area"),
        ]
    );
    game.assert_new_card(beetle, true, "K.O.'d in battle");

    // `ash_viper`: a K.O.
    let mut game = start.clone();
    let imp = game.bring("pebble_imp", 1, "character_area");
    let given = game.give(1, imp, 1);
    game.use_up(imp);
    game.play_and_choose("ash_viper", 3);
    assert_eq!(
        game.act(answer(imp)),
        vec![
            answered(imp),
            moved(given[0], 1, "given_don", "cost_area"),
            counted(imp, "given_don_count", 0),
            counted(imp, "given_don_power", 0),
            set(imp, "tapped", false),
            set(imp, "recently_played", false),
            set(imp, "ability_used", false),
            set(imp, "knocked_out", true),
            moved(imp, 1, "character_area", "trash"),
        ]
    );
    game.assert_new_card(imp, true, "K.O.'d by an effect");

    // `pyre_keeper`: trashed, not K.O.'d, so a `knocked_out` is cleared.
    let mut game = start.clone();
    let imp = game.bring("pebble_imp", 0, "character_area");
    let given = game.give(0, imp, 1);
    game.use_up(imp);
    game.arrange(vec![set(imp, "knocked_out", true)]);
    game.play_and_choose("pyre_keeper", 4);
    let [first, second] = game.next_two(0);
    assert_eq!(
        game.act(answer(imp)),
        vec![
            answered(imp),
            moved(given[0], 0, "given_don", "cost_area"),
            counted(imp, "given_don_count", 0),
            counted(imp, "given_don_power", 0),
            set(imp, "tapped", false),
            set(imp, "recently_played", false),
            set(imp, "ability_used", false),
            set(imp, "knocked_out", false),
            moved(imp, 0, "character_area", "trash"),
            moved(first, 0, "deck", "hand"),
            moved(second, 0, "deck", "hand"),
        ]
    );
    game.assert_new_card(imp, false, "trashed by an effect");

    // `harbor_crane`: returned to the Hand.
    let mut game = start.clone();
    let beetle = game.bring("grave_beetle", 0, "character_area");
    let given = game.give(0, beetle, 1);
    game.use_up(beetle);
    game.arrange(vec![set(beetle, "knocked_out", true)]);
    game.play_and_choose("harbor_crane", 4);
    assert_eq!(
        game.act(answer(beetle)),
        vec![
            answered(beetle),
            moved(given[0], 0, "given_don", "cost_area"),
            counted(beetle, "given_don_count", 0),
            counted(beetle, "given_don_power", 0),
            set(beetle, "tapped", false),
            set(beetle, "recently_played", false),
            set(beetle, "ability_used", false),
            set(beetle, "knocked_out", false),
            moved(beetle, 0, "character_area", "hand"),
        ]
    );
    game.assert_new_card(beetle, false, "returned to the hand");
}

// ---- hidden information

#[test]
fn an_opponent_loses_sight_of_a_character_returned_to_the_hand() {
    let (ruleset, decks) = fixture();
    let mut game = Game::new(&ruleset, &decks);
    let scribe = game.bring("rune_scribe", 0, "character_area");
    let given = game.give(0, scribe, 1);
    game.use_up(scribe);
    // The DON!! cards that play the scribe again, arranged before the crane pauses the Resolution.
    game.add_don(0, 3);
    game.play_and_choose("harbor_crane", 4);

    let mut observer = ruleset
        .observer(Viewer::Player(p(1)), &game.empty, &game.events)
        .expect("the Observer is built");
    let handle = |observer: &tcg_engine::declarative::Observer, card| -> ObservedCard {
        observer
            .observed_card(card)
            .expect("a public card has a handle")
    };
    let seen = handle(&observer, scribe);
    let don = handle(&observer, given[0]);

    let previous = game.state.clone();
    let action = answer(scribe);
    let transition = ruleset
        .transition(&previous, &action)
        .expect("the Answer is accepted");
    let step = ruleset
        .follow_transition(&mut observer, &previous, &action, &transition)
        .expect("the Answer is followed");
    game.state = transition.state;

    let state_of = |card, state: &str, value| ObservedEvent::CardStateChanged {
        card,
        state: StateName::new(state),
        value,
    };
    assert_eq!(
        step.events,
        vec![
            ObservedEvent::DecisionAnswered {
                player: p(0),
                answer: ObservedAnswer::Card(TakenArgument::Card(seen)),
            },
            ObservedEvent::CardMoved {
                card: don,
                player: p(0),
                from: zone("given_don"),
                to: zone("cost_area"),
            },
            state_of(seen, "given_don_count", FieldValue::Int(0)),
            state_of(seen, "given_don_power", FieldValue::Int(0)),
            state_of(seen, "tapped", FieldValue::Bool(false)),
            state_of(seen, "recently_played", FieldValue::Bool(false)),
            state_of(seen, "ability_used", FieldValue::Bool(false)),
            ObservedEvent::CardMovedOutOfSight {
                card: seen,
                player: p(0),
                from: zone("character_area"),
                to: zone("hand"),
            },
        ]
    );
    assert!(step.state.card(seen).is_none(), "the card is not observed");
    let hand = step
        .state
        .zone(p(0), &zone("hand"))
        .expect("the Hand is observed");
    assert!(hand.cards().is_none());
    assert_eq!(hand.unseen_count(), Some(1));

    // Played again, it is a card the opponent never saw: a new handle with initial states.
    let previous = game.state.clone();
    let action = play(scribe);
    let transition = ruleset
        .transition(&previous, &action)
        .expect("the scribe is played again");
    let step = ruleset
        .follow_transition(&mut observer, &previous, &action, &transition)
        .expect("the play is followed");
    let entered: Vec<&ObservedEvent> = step
        .events
        .iter()
        .filter(|event| matches!(event, ObservedEvent::CardMovedIntoSight { .. }))
        .collect();
    let [ObservedEvent::CardMovedIntoSight {
        card,
        definition,
        state,
        ..
    }] = entered[..]
    else {
        panic!("one card comes into sight: {entered:?}");
    };
    assert_eq!(definition.as_str(), "rune_scribe");
    assert_ne!(*card, seen, "a retired handle is never named again");
    let initial: Vec<(StateName, FieldValue)> = initial_states(&ruleset)
        .into_iter()
        .map(|(name, value)| (StateName::new(name), value))
        .collect();
    assert_eq!(state, &initial);
}
