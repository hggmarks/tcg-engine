//! Acceptance tests for ticket [75] (#194, ADR-0086): Lasting Effects in the engine, over a small
//! inline ruleset, apart from the Leader Ruleset (whose tests are in `leader_durations.rs`).
//!
//! The ruleset declares four Durations and four Prohibitions, a `unit` (an int field `power`), and
//! actions that begin and end Lasting Effects. The automatic steps of its `begin` and `end` phases
//! say where each Duration ends. Each Player opens with the whole deck of three `alpha` (power 5) and
//! three `beta` (power 7) in the hand. Seat 0 acts first.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, ActiveChange, ApplyError, Argument, CardInstanceId, DeclarativeRuleset, Event,
    GameState, LastingEffect, ObservedCard, ObservedEvent, ObservedGameState,
    ObservedLastingEffect, ObservedTransition, Observer, Rejection, Viewer,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, DurationId, FieldName, FieldType,
    ProhibitionId, ReferenceTarget, ZoneId,
};
use tcg_engine::turn::TurnNumber;
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, CatalogLoadError, LoadError,
    YamlError, YamlErrorKind,
};

const RULESET: &str = r#"
meta: { id: lasting, version: 1 }

parameters:
  players: 2
  starting_player: 0

zones:
  - { id: deck,  visibility: hidden, ordered: true }
  - { id: hand,  visibility: owner,  ordered: false }
  - { id: field, visibility: public, ordered: false }
  - { id: trash, visibility: public, ordered: true }

card_types:
  - id: unit
    fields:
      - { name: name,  type: text }
      - { name: power, type: int }
    instance_state:
      - { name: tapped, type: bool, init: false }
    effects: false

effects:
  active_zone: field

durations: [battle, turn, opponents_next_turn, own_next_turn]
prohibitions: [attack, block, become_active, be_koed]

inputs:
  - { id: main_deck, card_types: [unit], size: 6, max_copies: 3, zone: deck }

setup:
  - draw: { player: each, from: deck, to: hand, count: 6 }

turn:
  phases:
    - id: begin
      automatic:
        - end_lasting: { duration: own_next_turn, controller: active }
        - untap: { player: active, zones: [field], unless_prohibited: become_active }
    - id: main
      actions: [deploy, hide, boost, boost_hand, double, nothing, sap, cancel, strike, discard, take_back, rest, end_turn]
    - id: end
      automatic:
        - end_lasting: { duration: opponents_next_turn, controller: opponent, from_earlier_turns: true }
        - end_lasting: { duration: turn, controller: active }
        - end_lasting: { duration: turn, controller: opponent }

actions:
  - id: deploy
    params:
      - { name: card, zone: hand, card_type: unit }
    effects:
      - move: { card: { ref: card }, to: field }
  - id: hide
    params:
      - { name: card, zone: hand, card_type: unit }
    effects:
      - move: { card: { ref: card }, to: field, face: down }
  - id: boost
    params:
      - { name: card, zone: field, card_type: unit }
    effects:
      - lasting: { card: { ref: card }, duration: turn, modify: { field: power, amount: 1000 } }
  - id: boost_hand
    params:
      - { name: card, zone: hand, card_type: unit }
    effects:
      - lasting: { card: { ref: card }, duration: turn, modify: { field: power, amount: 3 } }
  - id: double
    params:
      - { name: card, zone: field, card_type: unit }
    effects:
      - lasting: { card: { ref: card }, duration: turn, modify: { field: power, amount: { ref: card.power } } }
  - id: nothing
    params:
      - { name: card, zone: field, card_type: unit }
    effects:
      - lasting: { card: { ref: card }, duration: turn, modify: { field: power, amount: { sub: [ { ref: card.power }, { ref: card.power } ] } } }
  - id: sap
    params:
      - { name: card, zone: field, card_type: unit, owner: opponent }
    effects:
      - lasting: { card: { ref: card }, duration: opponents_next_turn, prohibit: attack }
  - id: cancel
    effects:
      - end_lasting: { duration: turn, controller: opponent }
  - id: strike
    params:
      - name: card
        zone: field
        card_type: unit
        where: { eq: [ { prohibited: [ { ref: card }, attack ] }, false ] }
    effects:
      - set_state: { card: { ref: card }, state: tapped, value: true }
  - id: discard
    params:
      - { name: card, zone: field, card_type: unit }
    effects:
      - move: { card: { ref: card }, to: trash }
  - id: take_back
    params:
      - { name: card, zone: field, card_type: unit }
    effects:
      - move: { card: { ref: card }, to: hand }
  - id: rest
    params:
      - { name: card, zone: field, card_type: unit }
    effects:
      - set_state: { card: { ref: card }, state: tapped, value: true }
  - id: end_turn
    effects: [ { end_turn: {} } ]
"#;

const CATALOG: &str = r#"
meta: { ruleset: lasting, ruleset_version: 1 }

cards:
  - { id: alpha, type: unit, fields: { name: "Alpha", power: 5 } }
  - { id: beta,  type: unit, fields: { name: "Beta",  power: 7 } }
"#;

const DECK: &str = r#"
inputs:
  - input: main_deck
    cards:
      - { card: alpha, count: 3 }
      - { card: beta, count: 3 }
"#;

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

fn turn(number: u32) -> TurnNumber {
    TurnNumber::new(number).expect("a Turn Number is at least 1")
}

fn declared(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: p(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

fn modify(amount: i64) -> ActiveChange {
    ActiveChange::Modify {
        field: FieldName::new("power"),
        amount,
    }
}

fn prohibit(prohibition: &str) -> ActiveChange {
    ActiveChange::Prohibit {
        prohibition: ProhibitionId::new(prohibition),
    }
}

fn effect(
    card: CardInstanceId,
    controller: u32,
    duration: &str,
    change: ActiveChange,
    began_in: u32,
) -> LastingEffect {
    LastingEffect {
        card,
        controller: p(controller),
        duration: DurationId::new(duration),
        change,
        turn: turn(began_in),
    }
}

fn began(effect: LastingEffect) -> Event {
    Event::LastingEffectBegan { effect }
}

fn ended(effect: LastingEffect) -> Event {
    Event::LastingEffectEnded { effect }
}

fn moved(card: CardInstanceId, seat: u32, from: &str, to: &str) -> Event {
    Event::CardMoved {
        card,
        player: p(seat),
        from: zone(from),
        to: zone(to),
    }
}

/// The Events of a trace that end a Lasting Effect, in order.
fn ends(events: &[Event]) -> Vec<&Event> {
    events
        .iter()
        .filter(|event| matches!(event, Event::LastingEffectEnded { .. }))
        .collect()
}

/// The ruleset of the text `ruleset`, with the catalog and the deck of this file.
fn loaded(ruleset: &str) -> (DeclarativeRuleset, Vec<DeckList>) {
    let definition = load_ruleset_definition(ruleset).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<_> = (0..2)
        .map(|_| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), DECK)
                .expect("the deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    (ruleset, decks)
}

fn edit(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "`{from}` occurs once in the ruleset"
    );
    text.replacen(from, to, 1)
}

/// A Game in progress: its GameState and every Event since the Empty GameState.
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
        Game {
            ruleset,
            empty: creation.empty,
            state: creation.opening.state,
            events: creation.opening.trace.events().to_vec(),
        }
    }

    fn arrange(&mut self, event: Event) {
        self.state
            .apply(&event)
            .expect("the arranged Event is accepted");
        self.events.push(event);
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

    /// The `nth` card (in ascending id) of `seat`'s hand made from `definition`.
    fn in_hand(&self, seat: u32, definition: &str, nth: usize) -> CardInstanceId {
        let mut hand = self
            .state
            .zone(p(seat), &zone("hand"))
            .expect("the hand exists")
            .to_vec();
        hand.sort();
        hand.into_iter()
            .filter(|&card| {
                self.state
                    .card(card)
                    .is_some_and(|card| card.definition().as_str() == definition)
            })
            .nth(nth)
            .unwrap_or_else(|| panic!("seat {seat} holds {nth} more `{definition}`"))
    }

    /// Puts a card of `seat`'s hand made from `definition` on the field, as an arrangement.
    fn field(&mut self, seat: u32, definition: &str, nth: usize) -> CardInstanceId {
        let card = self.in_hand(seat, definition, nth);
        self.arrange(moved(card, seat, "hand", "field"));
        card
    }

    /// The derived `power` of `card` as seat `seat` reads it.
    fn power(
        &self,
        seat: u32,
        card: CardInstanceId,
    ) -> Result<i64, tcg_engine::declarative::ObservationError> {
        let observer = self
            .ruleset
            .observer(Viewer::Player(p(seat)), &self.empty, &self.events)
            .expect("the Observer follows the Events");
        let observed = observer
            .observed_card(card)
            .unwrap_or_else(|| panic!("seat {seat} sees {card:?}"));
        self.ruleset
            .derived_read(&observer, &self.state, observed, &FieldName::new("power"))
    }

    /// The effects a Viewer's Observed GameState holds, and the handle it has for `card`.
    fn observed(&self, seat: u32) -> (Observer, ObservedGameState) {
        let observer = self
            .ruleset
            .observer(Viewer::Player(p(seat)), &self.empty, &self.events)
            .expect("the Observer follows the Events");
        let observed = self
            .ruleset
            .observe(&observer, &self.state)
            .expect("the state is observed");
        (observer, observed)
    }

    /// Takes `action` and returns what `seat` observes of it, checking that its Observed Events give
    /// its next Observed GameState.
    fn act_followed(&mut self, seat: u32, action: Action) -> ObservedTransition {
        let (mut observer, before) = self.observed(seat);
        let transition = self
            .ruleset
            .transition(&self.state, &action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"));
        let followed = self
            .ruleset
            .follow_transition(&mut observer, &self.state, &action, &transition)
            .expect("the transition is followed");
        assert_eq!(
            before.apply_events(&followed.events).as_ref(),
            Ok(&followed.state),
            "the Observed Events give the next Observed GameState"
        );
        self.events
            .extend(transition.trace.events().iter().cloned());
        self.state = transition.state;
        assert_eq!(
            followed.state,
            self.observed(seat).1,
            "following and observing agree"
        );
        followed
    }
}

fn observed_effect(
    card: ObservedCard,
    controller: u32,
    duration: &str,
    change: ActiveChange,
    began_in: u32,
) -> ObservedLastingEffect {
    ObservedLastingEffect {
        card,
        controller: p(controller),
        duration: DurationId::new(duration),
        change,
        turn: turn(began_in),
    }
}

fn observed_began(events: &[ObservedEvent]) -> Vec<ObservedLastingEffect> {
    events
        .iter()
        .filter_map(|event| match event {
            ObservedEvent::LastingEffectBegan { effect } => Some(effect.clone()),
            _ => None,
        })
        .collect()
}

fn observed_ended(events: &[ObservedEvent]) -> Vec<ObservedLastingEffect> {
    events
        .iter()
        .filter_map(|event| match event {
            ObservedEvent::LastingEffectEnded { effect } => Some(effect.clone()),
            _ => None,
        })
        .collect()
}

// ---- beginning

#[test]
fn an_action_begins_a_lasting_effect_of_the_acting_player_in_this_turn() {
    let (ruleset, decks) = loaded(RULESET);
    let mut game = Game::new(&ruleset, &decks);
    let alpha = game.field(0, "alpha", 0);
    let beta = game.field(1, "beta", 0);

    let boost = effect(alpha, 0, "turn", modify(1000), 1);
    assert_eq!(
        game.act(declared(0, "boost", &[alpha])),
        [began(boost.clone())]
    );
    assert_eq!(game.state.lasting_effects(), std::slice::from_ref(&boost));
    assert_eq!(game.power(0, alpha), Ok(1005));

    let sap = effect(beta, 0, "opponents_next_turn", prohibit("attack"), 1);
    assert_eq!(game.act(declared(0, "sap", &[beta])), [began(sap.clone())]);
    assert_eq!(game.state.lasting_effects(), [boost, sap]);
    assert!(game
        .state
        .is_prohibited(beta, &ProhibitionId::new("attack")));
    assert!(!game.state.is_prohibited(beta, &ProhibitionId::new("block")));
    assert!(!game
        .state
        .is_prohibited(alpha, &ProhibitionId::new("attack")));
}

#[test]
fn the_amount_of_a_lasting_effect_is_read_once_as_it_begins() {
    let (ruleset, decks) = loaded(RULESET);
    let mut game = Game::new(&ruleset, &decks);
    let alpha = game.field(0, "alpha", 0);

    // Power 5, then 10: each amount is the Derived Read of that moment and stays.
    game.act(declared(0, "double", &[alpha]));
    game.act(declared(0, "double", &[alpha]));
    assert_eq!(
        game.state.lasting_effects(),
        [
            effect(alpha, 0, "turn", modify(5), 1),
            effect(alpha, 0, "turn", modify(10), 1),
        ]
    );
    assert_eq!(game.power(0, alpha), Ok(20));

    // An amount of 0 begins nothing.
    assert_eq!(game.act(declared(0, "nothing", &[alpha])), []);
    assert_eq!(game.state.lasting_effects().len(), 2);
}

#[test]
fn lasting_amounts_add_to_a_derived_read_without_an_active_zone() {
    let yaml = edit(RULESET, "effects:\n  active_zone: field\n\n", "");
    let (ruleset, decks) = loaded(&yaml);
    let mut game = Game::new(&ruleset, &decks);
    let alpha = game.field(0, "alpha", 0);
    game.act(declared(0, "boost", &[alpha]));
    assert_eq!(game.power(0, alpha), Ok(1005));
}

// ---- ending

#[test]
fn an_effect_begun_in_the_opponents_turn_lasts_until_the_end_of_their_next_one() {
    let (ruleset, decks) = loaded(RULESET);
    let mut game = Game::new(&ruleset, &decks);
    let alpha = game.field(0, "alpha", 0);
    // Seat 1's effect, begun in seat 0's Turn 1: "until the end of your opponent's next Turn" is
    // Turn 3, seat 0's next Turn.
    let held = effect(alpha, 1, "opponents_next_turn", prohibit("block"), 1);
    game.arrange(began(held.clone()));

    assert_eq!(
        ends(&game.act(declared(0, "end_turn", &[]))),
        Vec::<&Event>::new()
    );
    assert_eq!(game.state.lasting_effects(), std::slice::from_ref(&held));
    assert_eq!(
        ends(&game.act(declared(1, "end_turn", &[]))),
        Vec::<&Event>::new()
    );
    assert_eq!(game.state.lasting_effects(), std::slice::from_ref(&held));

    let events = game.act(declared(0, "end_turn", &[]));
    assert_eq!(ends(&events), [&ended(held)]);
    assert!(game.state.lasting_effects().is_empty());
}

#[test]
fn an_end_without_from_earlier_turns_ends_an_effect_begun_in_this_turn() {
    let yaml = edit(RULESET, ", from_earlier_turns: true", "");
    let (ruleset, decks) = loaded(&yaml);
    let mut game = Game::new(&ruleset, &decks);
    let alpha = game.field(0, "alpha", 0);
    let held = effect(alpha, 1, "opponents_next_turn", prohibit("block"), 1);
    game.arrange(began(held.clone()));

    let events = game.act(declared(0, "end_turn", &[]));
    assert_eq!(ends(&events), [&ended(held)]);
    assert!(game.state.lasting_effects().is_empty());
}

#[test]
fn end_lasting_of_an_action_ends_the_matching_effects_in_the_order_they_began() {
    let (ruleset, decks) = loaded(RULESET);
    let mut game = Game::new(&ruleset, &decks);
    let alpha = game.field(0, "alpha", 0);
    let beta = game.field(1, "beta", 0);
    let first = effect(beta, 1, "turn", modify(1), 1);
    let own = effect(alpha, 0, "turn", modify(2), 1);
    let other_duration = effect(alpha, 1, "battle", modify(3), 1);
    let second = effect(alpha, 1, "turn", modify(4), 1);
    for each in [&first, &own, &other_duration, &second] {
        game.arrange(began(each.clone()));
    }

    // `opponent` in an action is the opponent of the acting Player.
    assert_eq!(
        game.act(declared(0, "cancel", &[])),
        [ended(first), ended(second)]
    );
    assert_eq!(game.state.lasting_effects(), [own, other_duration]);
}

#[test]
fn a_prohibited_expression_reads_the_prohibitions_of_a_card() {
    let (ruleset, decks) = loaded(RULESET);
    let mut game = Game::new(&ruleset, &decks);
    let alpha = game.field(0, "alpha", 0);
    let beta = game.field(0, "beta", 0);
    let strikes = |game: &Game<'_>| {
        game.ruleset
            .legal_actions(&game.state)
            .into_iter()
            .filter(|action| {
                matches!(action, Action::Declared { action, .. } if action.as_str() == "strike")
            })
            .collect::<Vec<_>>()
    };

    // Another prohibition does not count.
    game.arrange(began(effect(alpha, 0, "turn", prohibit("block"), 1)));
    assert_eq!(strikes(&game).len(), 2);

    game.arrange(began(effect(alpha, 0, "turn", prohibit("attack"), 1)));
    assert_eq!(strikes(&game), [declared(0, "strike", &[beta])]);
    let before = game.state.clone();
    assert_eq!(
        game.ruleset
            .transition(&game.state, &declared(0, "strike", &[alpha])),
        Err(Rejection::WhereConditionNotMet {
            param: tcg_engine::ruleset_definition::ParamName::new("card"),
            card: alpha,
        })
    );
    assert_eq!(game.state, before);
}

// ---- the Events

#[test]
fn an_ended_effect_removes_the_first_equal_entry_and_an_absent_one_is_a_typed_error() {
    let (ruleset, decks) = loaded(RULESET);
    let mut game = Game::new(&ruleset, &decks);
    let alpha = game.field(0, "alpha", 0);
    let one = effect(alpha, 0, "turn", modify(1), 1);
    let two = effect(alpha, 0, "turn", modify(2), 1);
    for each in [&one, &two, &one] {
        game.arrange(began(each.clone()));
    }

    game.arrange(ended(one.clone()));
    assert_eq!(game.state.lasting_effects(), [two.clone(), one.clone()]);
    game.arrange(ended(one.clone()));
    assert_eq!(game.state.lasting_effects(), std::slice::from_ref(&two));

    let before = game.state.clone();
    let absent = ApplyError::LastingEffectNotFound { card: alpha };
    assert_eq!(
        absent.to_string(),
        format!("card instance {} has no such Lasting Effect", alpha.0)
    );
    assert_eq!(game.state.apply(&ended(one)), Err(absent));
    assert_eq!(game.state, before);

    let mut unknown_card = two.clone();
    unknown_card.card = CardInstanceId(999);
    assert_eq!(
        game.state.apply(&began(unknown_card)),
        Err(ApplyError::UnknownCard {
            card: CardInstanceId(999)
        })
    );
    let mut unknown_player = two;
    unknown_player.controller = p(7);
    assert_eq!(
        game.state.apply(&began(unknown_player)),
        Err(ApplyError::UnknownPlayer { player: p(7) })
    );
    assert_eq!(game.state, before);
}

#[test]
fn a_card_that_changes_zone_loses_every_lasting_effect_on_it() {
    let (ruleset, decks) = loaded(RULESET);
    let mut game = Game::new(&ruleset, &decks);
    let alpha = game.field(0, "alpha", 0);
    let beta = game.field(0, "beta", 0);
    let kept = effect(beta, 0, "turn", modify(1), 1);
    game.arrange(began(effect(alpha, 0, "turn", modify(100), 1)));
    game.arrange(began(kept.clone()));
    game.arrange(began(effect(
        alpha,
        0,
        "own_next_turn",
        prohibit("be_koed"),
        1,
    )));

    // A move to the Trash ends them without an Event of their own, and other cards keep theirs.
    assert_eq!(
        game.act(declared(0, "discard", &[alpha])),
        [moved(alpha, 0, "field", "trash")]
    );
    assert_eq!(game.state.lasting_effects(), std::slice::from_ref(&kept));
    assert!(!game
        .state
        .is_prohibited(alpha, &ProhibitionId::new("be_koed")));

    // A move face-down ends them too.
    let hidden = game.in_hand(0, "alpha", 0);
    game.arrange(began(effect(hidden, 0, "turn", modify(100), 1)));
    let events = game.act(declared(0, "hide", &[hidden]));
    assert!(matches!(events[..], [Event::CardMovedFaceDown { .. }]));
    assert_eq!(game.state.lasting_effects(), [kept]);
    assert_eq!(game.power(0, hidden), Ok(5));

    // A card that leaves the field and comes back is a new card there.
    game.act(declared(0, "take_back", &[beta]));
    assert!(game.state.lasting_effects().is_empty());
    game.act(declared(0, "deploy", &[beta]));
    assert!(game.state.lasting_effects().is_empty());
    assert_eq!(game.power(0, beta), Ok(7));
}

#[test]
fn a_lasting_amount_that_overflows_a_derived_read_is_a_typed_error() {
    let (ruleset, decks) = loaded(RULESET);
    let mut game = Game::new(&ruleset, &decks);
    let alpha = game.field(0, "alpha", 0);
    game.arrange(began(effect(alpha, 0, "turn", modify(i64::MAX), 1)));

    let overflow = Rejection::DerivedValueOverflow {
        card: alpha,
        field: FieldName::new("power"),
    };
    let before = game.state.clone();
    assert_eq!(
        game.ruleset
            .transition(&game.state, &declared(0, "double", &[alpha])),
        Err(overflow)
    );
    assert_eq!(game.state, before);
    let (observer, _) = game.observed(0);
    let observed = observer.observed_card(alpha).expect("the card is seen");
    assert_eq!(
        game.ruleset
            .derived_read(&observer, &game.state, observed, &FieldName::new("power")),
        Err(
            tcg_engine::declarative::ObservationError::DerivedValueOverflow {
                card: observed,
                field: FieldName::new("power"),
            }
        )
    );
}

// ---- observation

#[test]
fn a_card_the_viewer_does_not_see_gives_no_observed_event_and_no_entry() {
    let (ruleset, decks) = loaded(RULESET);
    let mut game = Game::new(&ruleset, &decks);
    let alpha = game.in_hand(0, "alpha", 0);
    let mut opponent = Game {
        ruleset: &ruleset,
        empty: game.empty.clone(),
        state: game.state.clone(),
        events: game.events.clone(),
    };

    let owner = game.act_followed(0, declared(0, "boost_hand", &[alpha]));
    assert_eq!(observed_began(&owner.events).len(), 1);
    assert_eq!(owner.state.lasting_effects(), observed_began(&owner.events));

    let other = opponent.act_followed(1, declared(0, "boost_hand", &[alpha]));
    assert_eq!(observed_began(&other.events), []);
    assert_eq!(other.state.lasting_effects(), []);

    // To its end: the opponent gets no Observed Event of it, the owner exactly one.
    let end_turn = declared(0, "end_turn", &[]);
    let owner = game.act_followed(0, end_turn.clone());
    assert_eq!(observed_ended(&owner.events).len(), 1);
    assert_eq!(owner.state.lasting_effects(), []);

    let other = opponent.act_followed(1, end_turn);
    assert_eq!(observed_ended(&other.events), []);
    assert_eq!(other.state.lasting_effects(), []);
    assert_eq!(game.state.lasting_effects(), []);
}

#[test]
fn a_concealed_card_gives_both_the_observed_event_and_the_entry() {
    let (ruleset, decks) = loaded(RULESET);
    for viewer in 0..2 {
        let mut game = Game::new(&ruleset, &decks);
        let alpha = game.in_hand(0, "alpha", 0);
        game.act(declared(0, "hide", &[alpha]));
        let followed = game.act_followed(viewer, declared(0, "boost", &[alpha]));

        let (observer, _) = game.observed(viewer);
        let handle = observer.observed_card(alpha).expect("the card is seen");
        let expected = [observed_effect(handle, 0, "turn", modify(1000), 1)];
        assert_eq!(
            observed_began(&followed.events),
            expected,
            "viewer {viewer}"
        );
        assert_eq!(
            followed.state.lasting_effects(),
            expected,
            "viewer {viewer}"
        );

        // Returned to the hand (out of sight for seat 1), the card loses the entry.
        let followed = game.act_followed(viewer, declared(0, "take_back", &[alpha]));
        assert_eq!(followed.state.lasting_effects(), [], "viewer {viewer}");
    }
}

// ---- load checks

fn definition_error(yaml: &str) -> DefinitionError {
    match load_ruleset_definition(yaml) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

fn yaml_error(yaml: &str) -> YamlError {
    match load_ruleset_definition(yaml) {
        Err(LoadError::Yaml(error)) => error,
        other => panic!("expected a YAML error, got {other:?}"),
    }
}

/// `actions[<id>].effects[0].<key>`
fn action_effect(id: &str, key: &str) -> DefinitionPath {
    DefinitionPath::root()
        .key("actions")
        .id(id)
        .key("effects")
        .index(0)
        .key(key)
}

fn phase_step(phase: &str, index: usize, key: &str) -> DefinitionPath {
    DefinitionPath::root()
        .key("turn")
        .key("phases")
        .id(phase)
        .key("automatic")
        .index(index)
        .key(key)
}

fn dangling(target: ReferenceTarget, id: &str) -> DefinitionErrorKind {
    DefinitionErrorKind::DanglingReference {
        target,
        id: id.to_owned(),
    }
}

/// Asserts that the ruleset with `from` replaced by `to` fails to load with `kind` at `path`.
fn assert_load_error(from: &str, to: &str, path: DefinitionPath, kind: DefinitionErrorKind) {
    assert_eq!(
        definition_error(&edit(RULESET, from, to)),
        DefinitionError { path, kind },
        "`{from}` -> `{to}`"
    );
}

#[test]
fn a_duration_and_a_prohibition_are_declared_once_as_identifiers() {
    for (list, repeated) in [("durations", "turn"), ("prohibitions", "attack")] {
        let (from, to, first) = match list {
            "durations" => (
                "durations: [battle, turn, opponents_next_turn, own_next_turn]",
                "durations: [battle, turn, opponents_next_turn, own_next_turn, turn]",
                1,
            ),
            _ => (
                "prohibitions: [attack, block, become_active, be_koed]",
                "prohibitions: [attack, block, become_active, be_koed, attack]",
                0,
            ),
        };
        let path = DefinitionPath::root().key(list);
        assert_load_error(
            from,
            to,
            path.clone().index(4),
            DefinitionErrorKind::DuplicateId {
                id: repeated.to_owned(),
                first: path.index(first),
            },
        );
    }
    assert_load_error(
        "durations: [battle,",
        "durations: [Battle,",
        DefinitionPath::root().key("durations").index(0),
        DefinitionErrorKind::InvalidId {
            id: "Battle".to_owned(),
        },
    );
    assert_load_error(
        "prohibitions: [attack,",
        "prohibitions: [Attack,",
        DefinitionPath::root().key("prohibitions").index(0),
        DefinitionErrorKind::InvalidId {
            id: "Attack".to_owned(),
        },
    );
}

#[test]
fn every_duration_and_prohibition_an_effect_names_is_declared() {
    assert_load_error(
        "modify: { field: power, amount: 1000 } }",
        "modify: { field: power, amount: 1000 } }\n      - lasting: { card: { ref: card }, duration: forever, prohibit: attack }",
        DefinitionPath::root()
            .key("actions")
            .id("boost")
            .key("effects")
            .index(1)
            .key("lasting")
            .key("duration"),
        dangling(ReferenceTarget::Duration, "forever"),
    );
    assert_load_error(
        "opponents_next_turn, prohibit: attack }",
        "opponents_next_turn, prohibit: fly }",
        action_effect("sap", "lasting").key("prohibit"),
        dangling(ReferenceTarget::Prohibition, "fly"),
    );
    assert_load_error(
        "- end_lasting: { duration: turn, controller: opponent }\n  - id: strike",
        "- end_lasting: { duration: forever, controller: opponent }\n  - id: strike",
        action_effect("cancel", "end_lasting").key("duration"),
        dangling(ReferenceTarget::Duration, "forever"),
    );
    assert_load_error(
        "- end_lasting: { duration: own_next_turn, controller: active }",
        "- end_lasting: { duration: forever, controller: active }",
        phase_step("begin", 0, "end_lasting").key("duration"),
        dangling(ReferenceTarget::Duration, "forever"),
    );
    assert_load_error(
        "unless_prohibited: become_active",
        "unless_prohibited: fly",
        phase_step("begin", 1, "untap").key("unless_prohibited"),
        dangling(ReferenceTarget::Prohibition, "fly"),
    );
    assert_load_error(
        "{ prohibited: [ { ref: card }, attack ] }",
        "{ prohibited: [ { ref: card }, fly ] }",
        DefinitionPath::root()
            .key("actions")
            .id("strike")
            .key("params")
            .id("card")
            .key("where")
            .key("eq")
            .index(0)
            .key("prohibited")
            .index(1),
        dangling(ReferenceTarget::Prohibition, "fly"),
    );
    assert_load_error(
        "{ prohibited: [ { ref: card }, attack ] }",
        "{ prohibited: [ { ref: nobody }, attack ] }",
        DefinitionPath::root()
            .key("actions")
            .id("strike")
            .key("params")
            .id("card")
            .key("where")
            .key("eq")
            .index(0)
            .key("prohibited")
            .index(0),
        dangling(ReferenceTarget::Param, "nobody"),
    );
}

#[test]
fn a_lasting_modifier_changes_an_int_field_by_an_int_amount() {
    let field = action_effect("boost", "lasting").key("modify").key("field");
    let shipped = "modify: { field: power, amount: 1000 } }";
    assert_load_error(
        shipped,
        "modify: { field: might, amount: 1000 } }",
        field.clone(),
        dangling(ReferenceTarget::FieldOrInstanceState, "might"),
    );
    // An instance state is not a field.
    assert_load_error(
        shipped,
        "modify: { field: tapped, amount: 1000 } }",
        field.clone(),
        dangling(ReferenceTarget::FieldOrInstanceState, "tapped"),
    );
    assert_load_error(
        shipped,
        "modify: { field: name, amount: 1000 } }",
        field,
        DefinitionErrorKind::LastingFieldNotInt {
            field: "name".to_owned(),
            found: FieldType::Text,
        },
    );
    let amount = action_effect("boost", "lasting")
        .key("modify")
        .key("amount");
    assert_load_error(
        shipped,
        "modify: { field: power, amount: true } }",
        amount.clone(),
        DefinitionErrorKind::ExpressionTypeMismatch {
            expected: FieldType::Int,
            found: FieldType::Bool,
        },
    );
    assert_load_error(
        shipped,
        "modify: { field: power, amount: { ref: card.name } } }",
        amount,
        // The amount is an Expression, so this is the Expression's own mismatch (ADR-0043).
        DefinitionErrorKind::ExpressionTypeMismatch {
            expected: FieldType::Int,
            found: FieldType::Text,
        },
    );
}

#[test]
fn a_lasting_effect_has_exactly_one_of_modify_and_prohibit() {
    let index = 2;
    let path = DefinitionPath::root()
        .key("actions")
        .index(index)
        .key("effects")
        .index(0)
        .key("lasting");
    for to in [
        "modify: { field: power, amount: 1000 }, prohibit: attack }",
        "}",
    ] {
        let from = "duration: turn, modify: { field: power, amount: 1000 } }";
        let error = yaml_error(&edit(RULESET, from, &format!("duration: turn, {to}")));
        assert_eq!(error.path, path, "{to}");
        assert!(
            matches!(error.kind, YamlErrorKind::Malformed { .. }),
            "{to}: {:?}",
            error.kind
        );
    }
}

#[test]
fn an_end_lasting_of_the_opponent_needs_exactly_two_players() {
    // `sap` names an opponent's card, which three Players refuse first.
    let three = edit(
        &edit(RULESET, "players: 2", "players: 3"),
        "card_type: unit, owner: opponent }",
        "card_type: unit }",
    );
    let expected = DefinitionErrorKind::OpponentNeedsTwoPlayers { players: 3 };

    // In an action.
    let error = definition_error(&three);
    assert_eq!(
        error.path,
        action_effect("cancel", "end_lasting").key("controller")
    );
    assert_eq!(error.kind, expected);

    // In an automatic step, once the action names no opponent.
    let error = definition_error(&edit(
        &three,
        "- end_lasting: { duration: turn, controller: opponent }\n  - id: strike",
        "- end_lasting: { duration: turn, controller: active }\n  - id: strike",
    ));
    assert_eq!(
        error.path,
        phase_step("end", 0, "end_lasting").key("controller")
    );
    assert_eq!(error.kind, expected);
}

#[test]
fn a_prohibited_expression_without_its_operands_says_what_it_takes() {
    let error = yaml_error(&edit(
        RULESET,
        "{ prohibited: [ { ref: card }, attack ] }",
        "{ prohibited: [] }",
    ));
    let YamlErrorKind::Malformed { message } = &error.kind else {
        panic!("expected a malformed document, got {:?}", error.kind);
    };
    assert!(
        message.contains("a list of a card ref and a prohibition id"),
        "{message}"
    );
}

#[test]
fn an_end_lasting_names_a_player_the_context_has() {
    let in_action = "- end_lasting: { duration: turn, controller: opponent }\n  - id: strike";
    assert_load_error(
        in_action,
        "- end_lasting: { duration: turn, controller: controller }\n  - id: strike",
        action_effect("cancel", "end_lasting").key("controller"),
        DefinitionErrorKind::ControllerOutsideCardEffect,
    );
    assert_load_error(
        in_action,
        "- end_lasting: { duration: turn, controller: each }\n  - id: strike",
        action_effect("cancel", "end_lasting").key("controller"),
        DefinitionErrorKind::UnknownEffectPlayer {
            player: "each".to_owned(),
        },
    );
    let in_step = "- end_lasting: { duration: own_next_turn, controller: active }";
    for selector in ["controller", "each"] {
        assert_load_error(
            in_step,
            &format!("- end_lasting: {{ duration: own_next_turn, controller: {selector} }}"),
            phase_step("begin", 0, "end_lasting").key("controller"),
            DefinitionErrorKind::UnknownPlayerSelector {
                selector: selector.to_owned(),
            },
        );
    }
}

#[test]
fn a_card_effect_has_no_end_lasting() {
    let definition = load_ruleset_definition(&edit(RULESET, "effects: false", "effects: true"))
        .expect("the ruleset loads");
    let catalog = edit(
        CATALOG,
        "- { id: alpha, type: unit, fields: { name: \"Alpha\", power: 5 } }",
        "- id: alpha\n    type: unit\n    fields: { name: \"Alpha\", power: 5 }\n    effects:\n      - on: { enter: field }\n        do:\n          - end_lasting: { duration: turn, controller: controller }",
    );
    match load_card_catalog(&definition, &catalog) {
        Err(CatalogLoadError::Catalog(error)) => {
            assert_eq!(
                error.path,
                DefinitionPath::root()
                    .key("cards")
                    .id("alpha")
                    .key("effects")
                    .index(0)
                    .key("do")
                    .index(0)
                    .key("end_lasting")
            );
            assert_eq!(
                error.kind,
                tcg_engine::card_catalog::CatalogErrorKind::InvalidCardEffect {
                    error: Box::new(DefinitionErrorKind::EndLastingInCardEffect),
                }
            );
        }
        other => panic!("expected a catalog error, got {other:?}"),
    }
}
