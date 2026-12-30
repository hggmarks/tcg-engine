//! An arranged scene of the Leader Ruleset, shared by the test files that include it with
//! `#[path = "common/leader_scene.rs"] mod leader_scene;`. A scene is arranged by applying Events to
//! the GameState, as an arrangement is not a transition and wakes no trigger. Each file creates the
//! Game itself, so that its Liveness Check stays in the file that creates it.

#[path = "opening.rs"]
mod opening;

use opening::keep_opening_hands;
use tcg_engine::declarative::{
    Action, Argument, CardInstanceId, DeclarativeRuleset, Event, GameCreation, GameState,
};
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset::{LegalActions, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, CardTypeId, FieldValue, Initializer, PlayerStateId, StateName, ZoneId,
};

/// The instance states of a Card Type, as a card that was never played has them: the names and the
/// initial values of the Card Type `card_type`, so a state the ruleset adds later is checked too.
pub fn initial_states<'a>(
    ruleset: &'a DeclarativeRuleset,
    card_type: &CardTypeId,
) -> Vec<(&'a str, FieldValue)> {
    ruleset
        .definition()
        .card_type(card_type)
        .unwrap_or_else(|| panic!("the Leader Ruleset has the Card Type {card_type:?}"))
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

pub fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

pub fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

pub fn declared(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: p(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

/// Seat 0 plays `card` as a Character.
pub fn play(card: CardInstanceId) -> Action {
    declared(0, "play_character", &[card])
}

/// Seat 0 uses the activated ability of `card`.
pub fn activate(card: CardInstanceId) -> Action {
    Action::Activate {
        player: p(0),
        card,
        ability: 0,
    }
}

pub fn state_became(card: CardInstanceId, state: &str, value: FieldValue) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new(state),
        value,
    }
}

pub fn set(card: CardInstanceId, state: &str, value: bool) -> Event {
    state_became(card, state, FieldValue::Bool(value))
}

pub fn counted(card: CardInstanceId, state: &str, value: i64) -> Event {
    state_became(card, state, FieldValue::Int(value))
}

pub fn moved(card: CardInstanceId, seat: u32, from: &str, to: &str) -> Event {
    Event::CardMoved {
        card,
        player: p(seat),
        from: zone(from),
        to: zone(to),
    }
}

/// A Game in progress: its GameState and every Event since the Empty GameState, which an Observer
/// follows.
#[derive(Clone)]
pub struct Game<'a> {
    pub ruleset: &'a DeclarativeRuleset,
    pub empty: GameState,
    pub state: GameState,
    pub events: Vec<Event>,
    /// The cards [`Game::bring`] has moved.
    brought: Vec<CardInstanceId>,
}

impl<'a> Game<'a> {
    /// The scene over a Game just created: both Players keep their opening hands, then the hands are put back in the deck and both Players'
    /// first Turns are over. Turn 1, seat 0 acts, in the Main Phase, with one active DON!! card.
    pub fn arranged(ruleset: &'a DeclarativeRuleset, creation: GameCreation) -> Self {
        let (state, events) = keep_opening_hands(ruleset, &creation.opening);
        let mut game = Game {
            ruleset,
            empty: creation.empty,
            state,
            events,
            brought: Vec::new(),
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
    pub fn arrange(&mut self, events: Vec<Event>) {
        for event in &events {
            self.state
                .apply(event)
                .expect("the arranged Event is accepted");
        }
        self.events.extend(events);
    }

    /// Moves a card of `seat` that is of Card Definition `definition` into `to`: one of the deck
    /// or, when the Seed dealt every copy to the Life area, one of those, with the top of the deck
    /// put in its place so that no count changes. A card is brought once.
    pub fn bring(&mut self, definition: &str, seat: u32, to: &str) -> CardInstanceId {
        let held = |from: &str| {
            self.zone(seat, from).into_iter().find(|card| {
                !self.brought.contains(card)
                    && self
                        .state
                        .card(*card)
                        .is_some_and(|card| card.definition().as_str() == definition)
            })
        };
        let (found, from) = ["deck", "life_area"]
            .into_iter()
            .find_map(|from| held(from).map(|card| (card, from)))
            .unwrap_or_else(|| panic!("seat {seat}'s deck holds a `{definition}`"));
        self.arrange(vec![moved(found, seat, from, to)]);
        if from != "deck" {
            let top = self.top(seat, "deck");
            self.arrange(vec![moved(top, seat, "deck", from)]);
        }
        self.brought.push(found);
        found
    }

    /// Moves `count` more DON!! cards of `seat` from the DON!! deck to the cost area.
    pub fn add_don(&mut self, seat: u32, count: usize) {
        for _ in 0..count {
            let card = self.top(seat, "don_deck");
            self.arrange(vec![moved(card, seat, "don_deck", "cost_area")]);
        }
    }

    /// Gives `host` of `seat` `count` DON!! cards, as the `give_don` Actions leave the scene: rested
    /// cards among the given DON!! cards, and the host counting them. Returns them bottom first.
    pub fn give(&mut self, seat: u32, host: CardInstanceId, count: i64) -> Vec<CardInstanceId> {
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
    pub fn use_up(&mut self, card: CardInstanceId) {
        self.arrange(vec![
            set(card, "tapped", true),
            set(card, "recently_played", true),
            set(card, "ability_used", true),
        ]);
    }

    /// Takes `action`, which must be accepted, and returns its Events.
    pub fn act(&mut self, action: Action) -> Vec<Event> {
        let transition = self
            .ruleset
            .transition(&self.state, &action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"));
        let events = transition.trace.events().to_vec();
        self.events.extend(events.iter().cloned());
        self.state = transition.state;
        events
    }

    pub fn legal(&self) -> Vec<Action> {
        self.ruleset.legal_actions(&self.state)
    }

    pub fn zone(&self, seat: u32, id: &str) -> Vec<CardInstanceId> {
        self.state
            .zone(p(seat), &zone(id))
            .unwrap_or_else(|| panic!("the zone `{id}` exists"))
            .to_vec()
    }

    pub fn top(&self, seat: u32, id: &str) -> CardInstanceId {
        *self
            .zone(seat, id)
            .last()
            .unwrap_or_else(|| panic!("seat {seat}'s `{id}` holds a card"))
    }

    pub fn value(&self, card: CardInstanceId, state: &str) -> FieldValue {
        self.state
            .card(card)
            .and_then(|instance| instance.state_value(&StateName::new(state)))
            .unwrap_or_else(|| panic!("{card:?} has the state `{state}`"))
            .clone()
    }

    /// Asserts that every instance state of `card` is its initial one, `knocked_out` apart, which is
    /// `ko` on a card that has it.
    pub fn assert_new_card(&self, card: CardInstanceId, ko: bool, what: &str) {
        let card_type = self
            .state
            .card(card)
            .and_then(|instance| self.ruleset.catalog().card(instance.definition()))
            .expect("the card is in the catalog")
            .card_type();
        for (name, initial) in initial_states(self.ruleset, card_type) {
            let expected = if name == "knocked_out" {
                FieldValue::Bool(ko)
            } else {
                initial
            };
            assert_eq!(self.value(card, name), expected, "{what}: `{name}`");
        }
    }
}
