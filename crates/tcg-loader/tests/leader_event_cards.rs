//! Acceptance tests for ticket [76] (#195, ADR-0088, ADR-0089) in the Leader Ruleset
//! (`rulesets/leader-ruleset/`): Event cards. A [Main] Event card is used in the Main Phase
//! (`use_event_card`) and a [Counter] Event card by the defender in the window of an attack
//! (`counter_with_event_card`). Using one rests DON!! cards equal to its cost, moves it from the Hand
//! to the trash and then resolves its effect, a Triggered Card Effect on that move. A battle whose
//! attacker or target left ends with no comparison: the attack Fizzles and its `on_fizzle` ends what
//! lasted during the battle and clears the Battle.
//!
//! The Event cards: `ember_volley` ([Main], cost 3, K.O. an opponent's Character of power 4000 or
//! less), `scouts_ledger` ([Main], cost 1, draw 2), `shield_hymn` ([Counter], cost 1, your Leader or a
//! Character of yours +4000 during this battle), `undertow` ([Counter], cost 2, an opponent's
//! Character of cost 4 or less returns to its owner's Hand) and `vanishing_act` ([Counter], cost 1,
//! a Character of yours returns to your Hand). Deck A plays `ember_volley`, `shield_hymn` and
//! `undertow`; deck B plays `scouts_ledger`, `shield_hymn` and `vanishing_act`.
//!
//! The tests load the real ruleset with the real catalog and the v12 sample decks, kept as fixtures
//! (ADR-0098), but the test of the catalog and the decks, which loads the shipped decks. A scene is arranged by
//! applying Events to the GameState, as an arrangement is not a transition and wakes no trigger.
//! Turn 1, seat 0 acts, with one active DON!! card. Seat 0 plays deck A and seat 1 deck B, unless a
//! test says the decks are swapped: then seat 0 plays deck B.
//!
//! The Event Traces are asserted whole, as literals read off the rules of the ticket. A trace that
//! ends at a Card Choice has its last Event, `DecisionPending`, asserted by its decider and kind.

#[path = "common/leader_scene.rs"]
mod leader_scene;
#[path = "common/leader_uses.rs"]
mod leader_uses;
#[path = "common/liveness.rs"]
mod liveness;

use leader_scene::{counted, declared, moved, p, set, zone, Game};
use leader_uses::{activate, play};

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, ActiveChange, Answer, Argument, BoundCard, CardInstanceId, DecisionKind,
    DeclarativeRuleset, Event, LastingEffect, ObservedEvent, Rejection, StackItem, StackSource,
    Viewer,
};
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, CardTypeId, DurationId, Effect, FieldName, FieldValue, MomentId, ParamName,
    PlayerStateId, ProhibitionId, ZoneId,
};
use tcg_engine::turn::TurnNumber;
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const DECK_A: &str = include_str!("fixtures/leader-deck-a-v12.yaml");
const DECK_B: &str = include_str!("fixtures/leader-deck-b-v12.yaml");
const SHIPPED_DECK_A: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-a.yaml");
const SHIPPED_DECK_B: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-b.yaml");

// ---- helpers

/// The real Leader Ruleset with the real catalog and the sample decks `decks`, one per seat.
fn loaded(decks: [&str; 2]) -> (DeclarativeRuleset, Vec<DeckList>) {
    let definition = load_ruleset_definition(RULESET).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<DeckList> = decks
        .iter()
        .map(|yaml| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                .expect("the sample deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    (ruleset, decks)
}

fn real() -> (DeclarativeRuleset, Vec<DeckList>) {
    loaded([DECK_A, DECK_B])
}

fn swapped() -> (DeclarativeRuleset, Vec<DeckList>) {
    loaded([DECK_B, DECK_A])
}

fn new_game<'a>(ruleset: &'a DeclarativeRuleset, decks: &[DeckList]) -> Game<'a> {
    let creation = ruleset
        .create_game(decks, Seed(1))
        .expect("the decks create a game");
    Game::arranged(ruleset, creation)
}

/// `seat` uses the [Main] Event card `card`.
fn use_card(seat: u32, card: CardInstanceId) -> Action {
    declared(seat, "use_event_card", &[card])
}

/// `seat` uses the [Counter] Event card `card`.
fn counter_event(seat: u32, card: CardInstanceId) -> Action {
    declared(seat, "counter_with_event_card", &[card])
}

/// `seat` counters with the Character `card`, which helps the Leader or Character `helped`.
fn counter(seat: u32, card: CardInstanceId, helped: CardInstanceId) -> Action {
    declared(seat, "counter", &[card, helped])
}

/// The Event of the use of an Event card by `seat`'s Player (ADR-0096).
fn event_card_used(seat: u32) -> Event {
    Event::MomentReached {
        player: p(seat),
        moment: MomentId::new("event_card_used"),
    }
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

fn pass(seat: u32) -> Action {
    Action::Pass { player: p(seat) }
}

fn answer(seat: u32, card: CardInstanceId) -> Action {
    Action::Answer {
        player: p(seat),
        answer: Answer::Card(card),
    }
}

fn answered(seat: u32, card: CardInstanceId) -> Event {
    Event::DecisionAnswered {
        player: p(seat),
        answer: Answer::Card(card),
    }
}

/// A Lasting Effect that adds `amount` power during this battle, begun in Turn 1.
fn battle_power(card: CardInstanceId, controller: u32, amount: i64) -> LastingEffect {
    LastingEffect {
        card,
        controller: p(controller),
        duration: DurationId::new("battle"),
        change: ActiveChange::Modify {
            field: FieldName::new("power"),
            amount,
        },
        turn: TurnNumber::new(1).expect("a Turn Number is at least 1"),
    }
}

fn began(effect: &LastingEffect) -> Event {
    Event::LastingEffectBegan {
        effect: effect.clone(),
    }
}

fn ended(effect: &LastingEffect) -> Event {
    Event::LastingEffectEnded {
        effect: effect.clone(),
    }
}

/// The Event of the Player state `state` of the attacking Player `seat` taking `value`.
fn battle(seat: u32, state: &str, value: bool) -> Event {
    Event::PlayerStateChanged {
        player: p(seat),
        state: PlayerStateId::new(state),
        value: FieldValue::Bool(value),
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

fn item(seat: u32, action: &str, bound: Vec<BoundCard>) -> StackItem {
    StackItem {
        controller: p(seat),
        source: StackSource::Action(ActionId::new(action)),
        bound,
    }
}

/// The Stack Item of `seat`'s attack by the Character `attacker` on `target` in `target_zone`.
fn attack_item(
    seat: u32,
    attacker: CardInstanceId,
    target: CardInstanceId,
    target_zone: &str,
) -> StackItem {
    item(
        seat,
        "attack",
        vec![
            bound("attacker", attacker, "character_area"),
            bound("target", target, target_zone),
        ],
    )
}

/// `item` once the card bound to `param` has left.
fn having_left(mut item: StackItem, param: &str) -> StackItem {
    let card = item
        .bound
        .iter_mut()
        .find(|card| card.param.as_str() == param)
        .unwrap_or_else(|| panic!("the item binds `{param}`"));
    card.left = true;
    item
}

/// The Stack Item of `seat`'s [Counter] Event card `card`, which its cost moved to the trash.
fn event_item(seat: u32, card: CardInstanceId) -> StackItem {
    item(
        seat,
        "counter_with_event_card",
        vec![bound("card", card, "trash")],
    )
}

fn resolved(item: StackItem) -> Event {
    Event::ItemResolved { item }
}

fn pushed(item: StackItem) -> Event {
    Event::ItemPushed { item }
}

fn fizzled(item: StackItem) -> Event {
    Event::ItemFizzled { item }
}

/// Asserts that `events` are `before` and then the pause at a Card Choice of `seat`.
fn assert_asks(events: &[Event], seat: u32, before: &[Event]) {
    let (last, rest) = events.split_last().expect("the transition has Events");
    assert_eq!(rest, before);
    assert!(
        matches!(
            last,
            Event::DecisionPending { decider, kind: DecisionKind::Card, .. } if *decider == p(seat)
        ),
        "the Card Choice of seat {seat} is pending: {last:?}"
    );
}

/// The Answers of `seat` for `candidates`, in ascending Card Instance Id, as they are listed.
fn answers(seat: u32, candidates: &[CardInstanceId]) -> Vec<Action> {
    let mut candidates = candidates.to_vec();
    candidates.sort();
    candidates
        .into_iter()
        .map(|card| answer(seat, card))
        .collect()
}

fn too_few_don(required: u64, available: u64) -> Rejection {
    Rejection::NotEnoughUntappedCards {
        zone: zone("cost_area"),
        required,
        available,
    }
}

fn where_not_met(param: &str, card: CardInstanceId) -> Rejection {
    Rejection::WhereConditionNotMet {
        param: ParamName::new(param),
        card,
    }
}

fn no_alternative(param: &str, card: CardInstanceId) -> Rejection {
    Rejection::NoAlternativeMatched {
        param: ParamName::new(param),
        card,
    }
}

fn not_owner(card: CardInstanceId, owner: u32) -> Rejection {
    Rejection::NotCardOwner {
        param: ParamName::new("card"),
        card,
        owner: p(owner),
    }
}

fn wrong_type(card: CardInstanceId, expected: &str) -> Rejection {
    Rejection::WrongCardType {
        param: ParamName::new("card"),
        card,
        expected: CardTypeId::new(expected),
        found: CardTypeId::new("event_card"),
    }
}

impl Game<'_> {
    fn leader(&self, seat: u32) -> CardInstanceId {
        self.top(seat, "leader_area")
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

    fn rest(&mut self, card: CardInstanceId) {
        self.arrange(vec![set(card, "tapped", true)]);
    }

    /// The derived `power` of `card` as seat `seat` reads it.
    fn power_of(&self, seat: u32, card: CardInstanceId) -> i64 {
        let observer = self
            .ruleset
            .observer(Viewer::Player(p(seat)), &self.empty, &self.events)
            .expect("the Observer follows the Events");
        let observed = observer
            .observed_card(card)
            .unwrap_or_else(|| panic!("seat {seat} sees {card:?}"));
        self.ruleset
            .derived_read(&observer, &self.state, observed, &FieldName::new("power"))
            .expect("the power is read")
    }

    /// The Legal Actions that are the declared action `id`.
    fn listed(&self, id: &str) -> Vec<Action> {
        self.legal()
            .into_iter()
            .filter(
                |action| matches!(action, Action::Declared { action, .. } if action.as_str() == id),
            )
            .collect()
    }

    /// Asserts that `action` is refused with `rejection` and leaves the GameState as it was. A
    /// refused Action has no transition, so no Events.
    fn assert_refused(&self, action: &Action, rejection: Rejection) {
        let before = self.state.clone();
        assert_eq!(
            self.ruleset.transition(&self.state, action),
            Err(rejection),
            "{action:?}"
        );
        assert_eq!(self.state, before, "{action:?} changes nothing");
    }

    fn assert_battle_over(&self, attacker: u32) {
        assert!(self.state.stack().is_empty(), "the Stack is empty");
        for name in ["attacking", "block_step_over"] {
            assert_eq!(
                self.state
                    .player_state_value(p(attacker), &PlayerStateId::new(name)),
                Some(&FieldValue::Bool(false)),
                "`{name}` of seat {attacker}"
            );
        }
        assert!(
            self.state.lasting_effects().is_empty(),
            "nothing of the battle lasts"
        );
    }
}

// ---- [Main]

#[test]
fn a_main_event_card_is_paid_for_and_trashed_before_its_effect_resolves() {
    let (ruleset, decks) = swapped();
    let mut game = new_game(&ruleset, &decks);
    let ledger = game.bring("scouts_ledger", 0, "hand");
    let don = game.zone(0, "cost_area");
    let deck = game.zone(0, "deck");
    let (first, second) = (deck[deck.len() - 1], deck[deck.len() - 2]);
    assert_eq!(game.listed("use_event_card"), [use_card(0, ledger)]);
    assert_eq!(game.listed("counter_with_event_card"), []);

    // The cost, then the move to the trash, and only then the two draws of its effect.
    assert_eq!(
        game.act(use_card(0, ledger)),
        [
            set(don[0], "tapped", true),
            moved(ledger, 0, "hand", "trash"),
            event_card_used(0),
            moved(first, 0, "deck", "hand"),
            moved(second, 0, "deck", "hand"),
        ]
    );
    assert_eq!(game.zone(0, "trash"), [ledger]);
    assert_eq!(game.zone(0, "hand"), [first, second]);
    assert!(game.state.stack().is_empty());
    assert!(game.state.pending_decision().is_none());
    assert_eq!(game.listed("use_event_card"), []);
}

#[test]
fn the_opponent_sees_the_definition_of_a_used_event_card() {
    let (ruleset, decks) = swapped();
    let mut game = new_game(&ruleset, &decks);
    let ledger = game.bring("scouts_ledger", 0, "hand");
    let mut observer = ruleset
        .observer(Viewer::Player(p(1)), &game.empty, &game.events)
        .expect("the Observer is built");

    let action = use_card(0, ledger);
    let transition = ruleset
        .transition(&game.state, &action)
        .expect("the Action is accepted");
    let step = ruleset
        .follow_transition(&mut observer, &game.state, &action, &transition)
        .expect("the transition is followed");

    let seen = step.events.iter().any(|event| {
        matches!(event, ObservedEvent::CardMovedIntoSight { player, from, to, definition, .. }
            if *player == p(0) && from == &zone("hand") && to == &zone("trash")
                && definition.as_str() == "scouts_ledger")
    });
    assert!(
        seen,
        "the card is revealed as it is used: {:?}",
        step.events
    );
}

#[test]
fn ember_volley_kos_the_chosen_character() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let volley = game.bring("ember_volley", 0, "hand");
    game.add_don(0, 2);
    let don = game.zone(0, "cost_area");
    // 4000 power, with a given DON!! card, and 5000 power.
    let newt = game.bring("lantern_newt", 1, "character_area");
    let elk = game.bring("glacier_elk", 1, "character_area");
    let given = game.give(1, newt, 1);
    game.rest(newt);
    // A Character of 1000 power of the acting Player's own.
    let own = game.bring("pebble_imp", 0, "character_area");
    assert_eq!(game.listed("use_event_card"), [use_card(0, volley)]);

    let events = game.act(use_card(0, volley));
    assert_asks(
        &events,
        0,
        &[
            set(don[0], "tapped", true),
            set(don[1], "tapped", true),
            set(don[2], "tapped", true),
            moved(volley, 0, "hand", "trash"),
            event_card_used(0),
        ],
    );
    assert_eq!(game.zone(0, "trash"), [volley]);
    assert_eq!(
        game.legal(),
        answers(0, &[newt]),
        "not the 5000 of {elk:?} and not their own {own:?}"
    );

    assert_eq!(
        game.act(answer(0, newt)),
        [
            answered(0, newt),
            moved(given[0], 1, "given_don", "cost_area"),
            counted(newt, "given_don_count", 0),
            counted(newt, "given_don_power", 0),
            set(newt, "tapped", false),
            set(newt, "knocked_out", true),
            moved(newt, 1, "character_area", "trash"),
        ]
    );
    assert_eq!(game.zone(1, "character_area"), [elk]);
    game.assert_new_card(newt, true, "K.O.'d by `ember_volley`");
}

#[test]
fn ember_volley_does_not_ko_a_character_that_cannot_be_koed() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let volley = game.bring("ember_volley", 0, "hand");
    game.add_don(0, 2);
    let don = game.zone(0, "cost_area");
    let newt = game.bring("lantern_newt", 1, "character_area");
    let given = game.give(1, newt, 1);
    game.rest(newt);
    let kept = LastingEffect {
        card: newt,
        controller: p(1),
        duration: DurationId::new("turn"),
        change: ActiveChange::Prohibit {
            prohibition: ProhibitionId::new("be_koed"),
        },
        turn: TurnNumber::new(1).expect("a Turn Number is at least 1"),
    };
    game.arrange(vec![began(&kept)]);

    let events = game.act(use_card(0, volley));
    assert_asks(
        &events,
        0,
        &[
            set(don[0], "tapped", true),
            set(don[1], "tapped", true),
            set(don[2], "tapped", true),
            moved(volley, 0, "hand", "trash"),
            event_card_used(0),
        ],
    );
    assert_eq!(game.legal(), answers(0, &[newt]));
    assert_eq!(game.act(answer(0, newt)), [answered(0, newt)]);

    assert_eq!(game.zone(0, "trash"), [volley]);
    assert_eq!(game.zone(1, "character_area"), [newt]);
    assert_eq!(game.zone(1, "given_don"), given);
    assert_eq!(game.value(newt, "tapped"), FieldValue::Bool(true));
    assert_eq!(game.value(newt, "knocked_out"), FieldValue::Bool(false));
    assert_eq!(game.value(newt, "given_don_count"), FieldValue::Int(1));
    assert_eq!(game.value(newt, "given_don_power"), FieldValue::Int(1000));
}

#[test]
fn an_event_card_with_no_candidate_is_paid_for_and_does_nothing() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let volley = game.bring("ember_volley", 0, "hand");
    game.add_don(0, 2);
    let don = game.zone(0, "cost_area");
    let elk = game.bring("glacier_elk", 1, "character_area");

    assert_eq!(game.listed("use_event_card"), [use_card(0, volley)]);
    assert_eq!(
        game.act(use_card(0, volley)),
        [
            set(don[0], "tapped", true),
            set(don[1], "tapped", true),
            set(don[2], "tapped", true),
            moved(volley, 0, "hand", "trash"),
            event_card_used(0),
        ]
    );
    assert!(game.state.pending_decision().is_none());
    assert_eq!(game.zone(1, "character_area"), [elk]);
    assert!(game.legal().contains(&declared(0, "pass_turn", &[])));
}

// ---- [Counter]

#[test]
fn a_counter_event_card_raises_the_power_for_that_battle_only() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let crane = game.bring("harbor_crane", 0, "character_area");
    let keeper = game.bring("pyre_keeper", 0, "character_area");
    let moth = game.bring("dusk_moth", 1, "character_area");
    let hymn = game.bring("shield_hymn", 1, "hand");
    game.add_don(1, 1);
    let don = game.zone(1, "cost_area");
    let leader = game.leader(1);
    let life = game.zone(1, "life_area");
    game.act(attack(0, crane, leader));
    assert_eq!(
        game.listed("counter_with_event_card"),
        [counter_event(1, hymn)]
    );
    assert_eq!(game.listed("use_event_card"), []);

    // The effect resolves as the card is used: the defender chooses before the attacker can act.
    let events = game.act(counter_event(1, hymn));
    assert_asks(
        &events,
        1,
        &[
            set(don[0], "tapped", true),
            moved(hymn, 1, "hand", "trash"),
            event_card_used(1),
            battle(0, "block_step_over", true),
            pushed(event_item(1, hymn)),
        ],
    );
    assert_eq!(game.legal(), answers(1, &[leader, moth]));

    let effect = battle_power(leader, 1, 4000);
    assert_eq!(
        game.act(answer(1, leader)),
        [answered(1, leader), began(&effect)]
    );
    assert_eq!(game.power_of(1, leader), 9000);
    assert_eq!(game.legal(), [pass(0)], "the attacker can only Pass");
    assert_eq!(game.act(pass(0)), [resolved(event_item(1, hymn))]);

    // 5000 against 9000: the attack fails, and the bonus ends with the battle.
    assert_eq!(
        game.act(pass(1)),
        [
            resolved(attack_item(0, crane, leader, "leader_area")),
            battle_end_reached(0),
            ended(&effect),
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]
    );
    assert_eq!(game.zone(1, "life_area"), life);
    assert_eq!(game.power_of(1, leader), 5000);
    game.assert_battle_over(0);

    // A second attack of the same Turn compares without it: 5000 against 5000 wins.
    game.act(attack(0, keeper, leader));
    assert_eq!(
        game.act_and_take(pass(1)),
        [
            resolved(attack_item(0, keeper, leader, "leader_area")),
            moved(life[life.len() - 1], 1, "life_area", "damage_area"),
            answered(1, leader),
            moved(life[life.len() - 1], 1, "damage_area", "hand"),
            battle_end_reached(0),
            battle(0, "attacking", false),
        ]
    );
}

#[test]
fn counter_event_cards_and_character_counters_mix_in_any_order() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    // 7000 and 3 given DON!! cards: 10000, against a Character of 1000.
    let maw = game.bring("storm_maw", 0, "character_area");
    game.give(0, maw, 3);
    let target = game.bring("pebble_imp", 1, "character_area");
    game.rest(target);
    let imp = game.bring("pebble_imp", 1, "hand");
    let first = game.bring("shield_hymn", 1, "hand");
    let second = game.bring("shield_hymn", 1, "hand");
    game.add_don(1, 2);
    game.act(attack(0, maw, target));

    #[derive(Debug, Clone, Copy)]
    enum Step {
        Event(CardInstanceId),
        Character(CardInstanceId),
    }
    // Takes the counters of `steps` in order, each with the attacker's Pass, then the defender's
    // Pass, whose Events it returns with the effects the counters began.
    let play = |steps: &[Step]| {
        let mut game = game.clone();
        let mut effects = Vec::new();
        for step in steps {
            match *step {
                Step::Event(card) => {
                    game.act(counter_event(1, card));
                    let effect = battle_power(target, 1, 4000);
                    assert_eq!(
                        game.act(answer(1, target)),
                        [answered(1, target), began(&effect)]
                    );
                    effects.push(effect);
                    assert_eq!(game.act(pass(0)), [resolved(event_item(1, card))]);
                }
                Step::Character(card) => {
                    game.act(counter(1, card, target));
                    let effect = battle_power(target, 1, 2000);
                    let events = game.act(pass(0));
                    assert_eq!(events.last(), Some(&began(&effect)));
                    effects.push(effect);
                }
            }
        }
        let events = game.act(pass(1));
        (game, events, effects)
    };

    // 1000 + 4000 + 2000 + 4000 = 11000 against 10000: saved, in each order.
    for steps in [
        [
            Step::Event(first),
            Step::Character(imp),
            Step::Event(second),
        ],
        [
            Step::Character(imp),
            Step::Event(first),
            Step::Event(second),
        ],
    ] {
        let (game, events, effects) = play(&steps);
        let mut expected = vec![resolved(attack_item(0, maw, target, "character_area"))];
        expected.push(battle_end_reached(0));
        expected.extend(effects.iter().map(ended));
        expected.extend([
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]);
        assert_eq!(events, expected, "{steps:?}");
        assert_eq!(game.zone(1, "character_area"), [target], "{steps:?}");
    }

    // Without any one of the three the sum is 10000 or less, and the Character is K.O.'d.
    for steps in [
        [Step::Event(first), Step::Character(imp)],
        [Step::Event(first), Step::Event(second)],
    ] {
        let (game, _, _) = play(&steps);
        assert_eq!(game.zone(1, "character_area"), [], "{steps:?}");
        game.assert_battle_over(0);
    }
}

#[test]
fn a_counter_event_card_follows_a_block_and_ends_the_block_step() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let crane = game.bring("harbor_crane", 0, "character_area");
    let golem = game.bring("quartz_golem", 1, "character_area");
    let hymn = game.bring("shield_hymn", 1, "hand");
    game.add_don(1, 1);
    let don = game.zone(1, "cost_area");
    let leader = game.leader(1);
    game.act(attack(0, crane, leader));
    let declared_attack = game.clone();

    game.act(block(1, golem));
    game.act(pass(0));
    assert_eq!(
        game.listed("counter_with_event_card"),
        [counter_event(1, hymn)]
    );
    let events = game.act(counter_event(1, hymn));
    assert_asks(
        &events,
        1,
        &[
            set(don[0], "tapped", true),
            moved(hymn, 1, "hand", "trash"),
            event_card_used(1),
            pushed(event_item(1, hymn)),
        ],
    );
    let effect = battle_power(golem, 1, 4000);
    assert_eq!(
        game.act(answer(1, golem)),
        [answered(1, golem), began(&effect)]
    );
    game.act(pass(0));
    // 5000 against the blocker's 7000.
    assert_eq!(
        game.act(pass(1)),
        [
            resolved(attack_item(0, crane, golem, "character_area")),
            battle_end_reached(0),
            ended(&effect),
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]
    );
    assert_eq!(game.zone(1, "character_area"), [golem]);

    // The Event card first: no Block answers the attack any more.
    let mut game = declared_attack;
    game.act(counter_event(1, hymn));
    game.act(answer(1, leader));
    game.act(pass(0));
    assert_eq!(game.listed("block"), []);
    game.assert_refused(&block(1, golem), where_not_met("blocker", golem));
}

// ---- refused uses

#[test]
fn a_main_event_card_in_a_battle_is_rejected() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let crane = game.bring("harbor_crane", 0, "character_area");
    let ledger = game.bring("scouts_ledger", 1, "hand");
    let imp = game.bring("pebble_imp", 1, "hand");
    let volley = game.bring("ember_volley", 0, "hand");
    game.add_don(0, 2);
    game.add_don(1, 3);
    let leader = game.leader(1);
    game.act(attack(0, crane, leader));

    game.assert_refused(
        &use_card(1, ledger),
        Rejection::ActionNotInWindow {
            action: ActionId::new("use_event_card"),
        },
    );
    game.assert_refused(&counter_event(1, ledger), where_not_met("card", ledger));
    assert_eq!(game.listed("use_event_card"), []);
    assert_eq!(game.listed("counter_with_event_card"), []);

    // The Active Player, who alone uses [Main] cards, and who can pay for this one: before the
    // defender responds it is not theirs to act.
    game.assert_refused(
        &use_card(0, volley),
        Rejection::NotDecidingPlayer {
            player: p(0),
            deciding: p(1),
        },
    );
    // With Priority after a counter they may only pass.
    game.act(counter(1, imp, leader));
    game.assert_refused(
        &use_card(0, volley),
        Rejection::ActionNotInWindow {
            action: ActionId::new("use_event_card"),
        },
    );
    assert_eq!(game.legal(), [pass(0)]);
}

#[test]
fn a_counter_event_card_in_the_main_phase_is_rejected() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let hymn = game.bring("shield_hymn", 0, "hand");
    let wave = game.bring("undertow", 0, "hand");
    game.add_don(0, 3);
    let theirs = game.bring("quartz_golem", 1, "character_area");
    assert_eq!(game.state.zone_of(theirs), Some(&zone("character_area")));

    for card in [hymn, wave] {
        game.assert_refused(
            &counter_event(0, card),
            Rejection::ActionNotInCurrentPhase {
                action: ActionId::new("counter_with_event_card"),
            },
        );
        game.assert_refused(&use_card(0, card), where_not_met("card", card));
    }
    assert_eq!(game.listed("counter_with_event_card"), []);
    assert_eq!(game.listed("use_event_card"), []);
}

#[test]
fn an_unpaid_event_card_is_rejected() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let volley = game.bring("ember_volley", 0, "hand");
    game.assert_refused(&use_card(0, volley), too_few_don(3, 1));
    assert_eq!(game.listed("use_event_card"), []);
    game.add_don(0, 2);
    assert_eq!(game.listed("use_event_card"), [use_card(0, volley)]);

    // [Counter], with no DON!! card and then with 1.
    let crane = game.bring("harbor_crane", 0, "character_area");
    let hymn = game.bring("shield_hymn", 1, "hand");
    let leader = game.leader(1);
    game.act(attack(0, crane, leader));
    game.assert_refused(&counter_event(1, hymn), too_few_don(1, 0));
    assert_eq!(game.listed("counter_with_event_card"), []);
    game.add_don(1, 1);
    assert_eq!(
        game.listed("counter_with_event_card"),
        [counter_event(1, hymn)]
    );

    // A cost of 2 with 1 DON!! card: `undertow`, of deck A, on the defending side.
    let (ruleset, decks) = swapped();
    let mut game = new_game(&ruleset, &decks);
    let crane = game.bring("harbor_crane", 0, "character_area");
    let wave = game.bring("undertow", 1, "hand");
    game.add_don(1, 1);
    let leader = game.leader(1);
    game.act(attack(0, crane, leader));
    game.assert_refused(&counter_event(1, wave), too_few_don(2, 1));
    assert_eq!(game.listed("counter_with_event_card"), []);
    game.add_don(1, 1);
    assert_eq!(
        game.listed("counter_with_event_card"),
        [counter_event(1, wave)]
    );
}

#[test]
fn an_event_card_of_the_other_player_is_rejected() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let own = game.bring("shield_hymn", 0, "hand");
    let theirs = game.bring("scouts_ledger", 1, "hand");
    let their_hymn = game.bring("shield_hymn", 1, "hand");
    let imp = game.bring("pebble_imp", 1, "hand");
    game.add_don(0, 3);
    game.add_don(1, 3);

    game.assert_refused(&use_card(0, theirs), not_owner(theirs, 1));
    assert!(!game.legal().contains(&use_card(0, theirs)));

    let crane = game.bring("harbor_crane", 0, "character_area");
    let leader = game.leader(1);
    game.act(attack(0, crane, leader));
    game.assert_refused(&counter_event(1, own), not_owner(own, 0));
    assert_eq!(
        game.listed("counter_with_event_card"),
        [counter_event(1, their_hymn)]
    );

    // The attacker, before the defender responds and while they hold Priority.
    game.assert_refused(
        &counter_event(0, own),
        Rejection::NotDecidingPlayer {
            player: p(0),
            deciding: p(1),
        },
    );
    game.act(counter(1, imp, leader));
    game.assert_refused(&counter_event(0, own), where_not_met("card", own));
    assert_eq!(game.legal(), [pass(0)]);
}

#[test]
fn an_event_card_cannot_be_played_attack_block_be_given_a_don_card_or_counter_as_a_character() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let card = game.bring("ember_volley", 0, "hand");
    game.add_don(0, 9);
    let don = game.top(0, "cost_area");
    let hall = game.bring("banner_hall", 0, "stage_area");
    let crane = game.bring("harbor_crane", 0, "character_area");
    let theirs = game.bring("scouts_ledger", 1, "hand");
    let imp = game.bring("pebble_imp", 1, "hand");
    let leader = game.leader(1);
    let their_golem = game.bring("quartz_golem", 1, "character_area");
    game.rest(their_golem);

    game.assert_refused(&play(card), wrong_type(card, "character"));
    // Its Card Effect is triggered: there is nothing to activate.
    game.assert_refused(
        &activate(card),
        Rejection::NotAnActivatedAbility { card, ability: 0 },
    );
    game.assert_refused(
        &declared(0, "play_stage", &[card]),
        wrong_type(card, "stage"),
    );
    game.assert_refused(
        &declared(0, "replace_stage", &[card, hall]),
        wrong_type(card, "stage"),
    );
    let mut full = game.clone();
    for definition in ["tinker_mole", "dusk_moth", "quartz_golem", "spark_hound"] {
        full.bring(definition, 0, "character_area");
    }
    assert_eq!(full.zone(0, "character_area").len(), 5);
    full.assert_refused(
        &declared(0, "replace_character", &[card, crane]),
        wrong_type(card, "character"),
    );
    game.assert_refused(&attack(0, card, leader), no_alternative("attacker", card));
    game.assert_refused(&attack(0, crane, theirs), no_alternative("target", theirs));
    game.assert_refused(
        &declared(0, "give_don", &[don, card]),
        no_alternative("host", card),
    );
    // Nothing but `use_event_card` names the Event card of seat 0.
    let naming: Vec<Action> = game
        .legal()
        .into_iter()
        .filter(|action| {
            matches!(action, Action::Declared { arguments, .. }
                if arguments.contains(&Argument::Card(card)))
        })
        .collect();
    assert_eq!(naming, [use_card(0, card)]);

    game.act(attack(0, crane, leader));
    game.assert_refused(&counter(1, theirs, leader), wrong_type(theirs, "character"));
    game.assert_refused(&counter(1, imp, theirs), no_alternative("helped", theirs));
    game.assert_refused(
        &block(1, theirs),
        Rejection::CardNotInZone {
            param: ParamName::new("blocker"),
            card: theirs,
            zone: ZoneId::new("character_area"),
        },
    );
}

// ---- the attacker or the target leaves (7-1-3-1-3)

#[test]
fn the_battle_ends_with_no_comparison_when_the_attacker_leaves() {
    let (ruleset, decks) = swapped();
    let mut game = new_game(&ruleset, &decks);
    // 5000 and 2 given DON!! cards: 7000, against a Leader of 5000 and a counter of 2000.
    let crane = game.bring("harbor_crane", 0, "character_area");
    let given = game.give(0, crane, 2);
    // Another Character of the attacker's, of cost 5, and one of the defender's own, of cost 1.
    let wyrm = game.bring("cinder_wyrm", 0, "character_area");
    let fox = game.bring("thistle_fox", 1, "character_area");
    let imp = game.bring("pebble_imp", 1, "hand");
    let wave = game.bring("undertow", 1, "hand");
    game.add_don(1, 2);
    let don = game.zone(1, "cost_area");
    let leader = game.leader(1);
    let own_leader = game.leader(0);
    let life = game.zone(1, "life_area");
    game.act(attack(0, crane, leader));
    game.use_up(crane);
    // A battle effect of the attacker's too, arranged, as no card here leaves one on the board.
    let attackers = battle_power(own_leader, 0, 1000);
    game.arrange(vec![began(&attackers)]);
    game.act(counter(1, imp, leader));
    game.act(pass(0));
    let counters = battle_power(leader, 1, 2000);

    // 7000 against 7000: left alone, the attack would win.
    let mut alone = game.clone();
    alone.act(pass(1));
    assert_eq!(alone.zone(1, "life_area").len(), life.len() - 1);

    let events = game.act(counter_event(1, wave));
    assert_asks(
        &events,
        1,
        &[
            set(don[0], "tapped", true),
            set(don[1], "tapped", true),
            moved(wave, 1, "hand", "trash"),
            event_card_used(1),
            pushed(event_item(1, wave)),
        ],
    );
    assert_eq!(
        game.legal(),
        answers(1, &[crane]),
        "not the cost 5 of {wyrm:?} and not their own {fox:?}"
    );
    assert_eq!(
        game.act(answer(1, crane)),
        [
            answered(1, crane),
            moved(given[1], 0, "given_don", "cost_area"),
            moved(given[0], 0, "given_don", "cost_area"),
            counted(crane, "given_don_count", 0),
            counted(crane, "given_don_power", 0),
            set(crane, "tapped", false),
            set(crane, "recently_played", false),
            set(crane, "ability_used", false),
            moved(crane, 0, "character_area", "hand"),
        ]
    );
    assert_eq!(game.act(pass(0)), [resolved(event_item(1, wave))]);

    let attacked = having_left(attack_item(0, crane, leader, "leader_area"), "attacker");
    assert_eq!(
        game.act(pass(1)),
        [
            fizzled(attacked),
            battle_end_reached(0),
            ended(&attackers),
            ended(&counters),
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]
    );
    game.assert_battle_over(0);
    assert_eq!(game.zone(1, "life_area"), life, "no Life card moved");
    assert_eq!(game.zone(0, "hand"), [crane]);
    game.assert_new_card(crane, false, "returned by `undertow`");
    for card in given {
        assert!(game.zone(0, "cost_area").contains(&card));
        assert_eq!(game.value(card, "tapped"), FieldValue::Bool(true));
    }
}

#[test]
fn an_attack_goes_on_when_undertow_returns_a_character_outside_the_battle() {
    let (ruleset, decks) = swapped();
    let mut game = new_game(&ruleset, &decks);
    let crane = game.bring("harbor_crane", 0, "character_area");
    let keeper = game.bring("pyre_keeper", 0, "character_area");
    let wave = game.bring("undertow", 1, "hand");
    game.add_don(1, 2);
    let don = game.zone(1, "cost_area");
    let leader = game.leader(1);
    let life = game.zone(1, "life_area");
    game.act(attack(0, crane, leader));

    let events = game.act(counter_event(1, wave));
    assert_asks(
        &events,
        1,
        &[
            set(don[0], "tapped", true),
            set(don[1], "tapped", true),
            moved(wave, 1, "hand", "trash"),
            event_card_used(1),
            battle(0, "block_step_over", true),
            pushed(event_item(1, wave)),
        ],
    );
    assert_eq!(game.legal(), answers(1, &[crane, keeper]));
    assert_eq!(
        game.act(answer(1, keeper)),
        [
            answered(1, keeper),
            moved(keeper, 0, "character_area", "hand"),
        ]
    );
    assert_eq!(game.act(pass(0)), [resolved(event_item(1, wave))]);

    // The attack resolves and compares 5000 with 5000: a hit, and nothing of `on_fizzle`.
    assert_eq!(
        game.act_and_take(pass(1)),
        [
            resolved(attack_item(0, crane, leader, "leader_area")),
            moved(life[life.len() - 1], 1, "life_area", "damage_area"),
            answered(1, leader),
            moved(life[life.len() - 1], 1, "damage_area", "hand"),
            battle_end_reached(0),
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]
    );
    game.assert_battle_over(0);
}

#[test]
fn the_battle_ends_with_no_comparison_when_the_target_leaves() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let crane = game.bring("harbor_crane", 0, "character_area");
    let moth = game.bring("dusk_moth", 1, "character_area");
    game.rest(moth);
    let act = game.bring("vanishing_act", 1, "hand");
    let imp = game.bring("pebble_imp", 1, "hand");
    game.add_don(1, 1);
    let don = game.zone(1, "cost_area");
    let leader = game.leader(1);
    game.act(attack(0, crane, moth));

    let events = game.act(counter_event(1, act));
    assert_asks(
        &events,
        1,
        &[
            set(don[0], "tapped", true),
            moved(act, 1, "hand", "trash"),
            event_card_used(1),
            battle(0, "block_step_over", true),
            pushed(event_item(1, act)),
        ],
    );
    assert_eq!(game.legal(), answers(1, &[moth]));
    assert_eq!(
        game.act(answer(1, moth)),
        [
            answered(1, moth),
            set(moth, "tapped", false),
            moved(moth, 1, "character_area", "hand"),
        ]
    );
    game.act(pass(0));

    // The Counter Step ends with the defender's Pass: they may still counter, to no effect.
    game.act(counter(1, imp, leader));
    game.act(pass(0));
    let late = battle_power(leader, 1, 2000);

    assert_eq!(
        game.act(pass(1)),
        [
            fizzled(having_left(
                attack_item(0, crane, moth, "character_area"),
                "target"
            )),
            battle_end_reached(0),
            ended(&late),
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]
    );
    game.assert_battle_over(0);
    assert_eq!(game.zone(1, "hand"), [moth]);
    assert_eq!(game.zone(1, "trash"), [act, imp]);
}

#[test]
fn a_blocker_that_leaves_ends_the_battle_and_the_first_target_that_leaves_does_not() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let crane = game.bring("harbor_crane", 0, "character_area");
    let golem = game.bring("quartz_golem", 1, "character_area");
    let moth = game.bring("dusk_moth", 1, "character_area");
    game.rest(moth);
    let act = game.bring("vanishing_act", 1, "hand");
    game.add_don(1, 1);
    let leader = game.leader(1);
    let life = game.zone(1, "life_area");
    // The attack on `target`, blocked by the golem, then `vanishing_act` on `gone`.
    let vanished = |target: CardInstanceId, gone: CardInstanceId| {
        let mut game = game.clone();
        game.act(attack(0, crane, target));
        game.act(block(1, golem));
        game.act(pass(0));
        game.act(counter_event(1, act));
        game.act(answer(1, gone));
        game.act(pass(0));
        let events = game.act(pass(1));
        game.assert_battle_over(0);
        (game, events)
    };

    let (after, events) = vanished(leader, golem);
    assert_eq!(
        events,
        [
            fizzled(having_left(
                attack_item(0, crane, golem, "character_area"),
                "target"
            )),
            battle_end_reached(0),
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]
    );
    assert_eq!(after.zone(1, "life_area"), life);

    // The Character first attacked leaves: the blocker is the target, and the comparison runs.
    let (after, events) = vanished(moth, moth);
    assert_eq!(
        events,
        [
            resolved(attack_item(0, crane, golem, "character_area")),
            set(golem, "tapped", false),
            set(golem, "knocked_out", true),
            moved(golem, 1, "character_area", "trash"),
            battle_end_reached(0),
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]
    );
    assert_eq!(after.zone(1, "hand"), [moth]);
}

/// The attack's `on_fizzle` effects are the steps that follow its comparison, written twice in the
/// ruleset: an edit to one list alone fails here.
#[test]
fn the_on_fizzle_effects_of_an_attack_are_the_closing_steps_of_its_effects() {
    let (ruleset, _) = real();
    let attack = ruleset
        .definition()
        .action(&ActionId::new("attack"))
        .expect("the ruleset declares `attack`");

    let effects = attack.effects();
    let comparison = effects
        .iter()
        .rposition(|effect| matches!(effect, Effect::If { .. }))
        .expect("the attack compares in an `if`");

    assert!(!attack.on_fizzle().is_empty());
    assert_eq!(attack.on_fizzle(), &effects[comparison + 1..]);
}

#[test]
fn the_next_attack_after_a_fizzled_one_can_be_blocked() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let crane = game.bring("harbor_crane", 0, "character_area");
    let keeper = game.bring("pyre_keeper", 0, "character_area");
    let golem = game.bring("quartz_golem", 1, "character_area");
    let moth = game.bring("dusk_moth", 1, "character_area");
    game.rest(moth);
    let act = game.bring("vanishing_act", 1, "hand");
    let imp = game.bring("pebble_imp", 1, "hand");
    game.add_don(1, 1);
    let leader = game.leader(1);
    let life = game.zone(1, "life_area");
    game.act(attack(0, crane, moth));
    game.act(counter(1, imp, leader));
    game.act(pass(0));
    game.act(counter_event(1, act));
    game.act(answer(1, moth));
    game.act(pass(0));
    game.act(pass(1));
    game.assert_battle_over(0);

    game.act(attack(0, keeper, leader));
    assert_eq!(game.listed("block"), [block(1, golem)]);

    // No bonus of the first battle is left: 5000 against 5000 hits.
    let mut unblocked = game.clone();
    unblocked.act(pass(1));
    assert_eq!(unblocked.zone(1, "life_area").len(), life.len() - 1);

    game.act(block(1, golem));
    game.act(pass(0));
    game.act(pass(1));
    assert_eq!(game.zone(1, "trash"), [imp, act, golem]);
    assert_eq!(game.zone(1, "life_area"), life);
}

// ---- only using an Event card wakes its effect

#[test]
fn a_banished_event_card_does_not_wake_its_effect() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    // [Banish], 4000 and 1 given DON!! card against the Leader's 5000.
    let shrike = game.bring("cinder_shrike", 0, "character_area");
    game.give(0, shrike, 1);
    let ledger = game.bring("scouts_ledger", 1, "life_area");
    let leader = game.leader(1);
    assert_eq!(game.top(1, "life_area"), ledger);
    game.act(attack(0, shrike, leader));

    assert_eq!(
        game.act(pass(1)),
        [
            resolved(attack_item(0, shrike, leader, "leader_area")),
            moved(ledger, 1, "life_area", "trash"),
            battle_end_reached(0),
            battle(0, "attacking", false),
        ]
    );
    assert!(game.state.pending_decision().is_none());
    assert_eq!(game.zone(1, "hand"), []);
}

// ---- the catalog and the decks

#[test]
fn the_catalog_has_two_event_cards_of_each_kind_and_both_decks_play_them() {
    let (ruleset, decks) = loaded([SHIPPED_DECK_A, SHIPPED_DECK_B]);
    assert_eq!(
        ruleset
            .definition()
            .card_type(&CardTypeId::new("event_card"))
            .map(|card_type| card_type.instance_state().len()),
        Some(0),
        "an Event card has no instance state"
    );
    let flag = |card: &tcg_engine::card_catalog::CardId, name: &str| {
        ruleset
            .catalog()
            .card(card)
            .expect("the card is in the catalog")
            .field(&FieldName::new(name))
            == Some(&FieldValue::Bool(true))
    };
    let events: Vec<_> = ruleset
        .catalog()
        .cards()
        .iter()
        .filter(|card| card.card_type().as_str() == "event_card")
        .map(|card| card.id().clone())
        .collect();
    for card in &events {
        assert_ne!(
            flag(card, "main_timing"),
            flag(card, "counter_timing"),
            "{card:?} has one timing"
        );
    }
    for timing in ["main_timing", "counter_timing"] {
        let count = events.iter().filter(|card| flag(card, timing)).count();
        assert!(count >= 2, "the catalog has {count} cards with `{timing}`");
    }

    for (name, deck) in ["A", "B"].iter().zip(&decks) {
        let main_deck = deck
            .input(&tcg_engine::ruleset_definition::DeckInputId::new(
                "main_deck",
            ))
            .expect("the deck has a main deck");
        let entries = main_deck.entries();
        assert_eq!(
            entries.iter().map(|entry| entry.count().get()).sum::<u32>(),
            50,
            "deck {name}"
        );
        assert!(
            entries.iter().all(|entry| entry.count().get() <= 4),
            "deck {name}: at most 4 of each"
        );
        for timing in ["main_timing", "counter_timing"] {
            assert!(
                entries
                    .iter()
                    .any(|entry| events.contains(entry.card()) && flag(entry.card(), timing)),
                "deck {name} plays a card with `{timing}`"
            );
        }
    }
}
