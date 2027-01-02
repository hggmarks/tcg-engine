//! Acceptance tests for ticket [81] (#200, ADR-0099, ADR-0100) in the Leader Ruleset
//! (`rulesets/leader-ruleset/`): [DON!! xX], a condition on the DON!! cards given to a card; DON!! -X,
//! the return of X DON!! cards to the DON!! deck as an activation cost; and effects that place DON!!
//! cards rested or give rested ones.
//!
//! The tests load the real ruleset with the real catalog plus test-only cards appended to its text
//! (`TEST_CARDS`), both seats playing a 50-card main deck (the ruleset text edited to allow 50
//! copies) under `oracle_brisel`, whose only effect is +1000 power during her owner's Turn. A scene
//! is arranged by applying Events to the GameState, as an arrangement is not a transition and wakes
//! no trigger. Turn 1, seat 0 acts, in the Main Phase, with one active DON!! card.
//!
//! The Event Traces are asserted whole, as literals read off the rules of the ticket. A trace that
//! ends at a Card Choice has its last Event, `DecisionPending`, asserted by its decider and kind.

#[path = "common/leader_scene.rs"]
mod leader_scene;
#[path = "common/liveness.rs"]
mod liveness;

use leader_scene::{counted, declared, moved, p, set, zone, Game};

use tcg_engine::card_catalog::{CardDefinition, CardEffect, TriggerMatcher};
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, ActiveChange, Answer, BoundCard, CardInstanceId, DecisionKind, DeclarativeRuleset,
    Event, LastingEffect, ObservedAnswer, ObservedEvent, Rejection, StackItem, StackSource,
    TakenArgument, Viewer,
};
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, CardValue, DurationId, Effect, Expression, FieldName, FieldValue, ParamName,
    PlayerStateId, StateName,
};
use tcg_engine::turn::TurnNumber;
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const DECK_A: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-a.yaml");
const DECK_B: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-b.yaml");

/// The cards only these tests need, appended to the real catalog.
///
/// - `lapsing_scout`: two [DON!! x1] [When Attacking] effects. The first returns one of the DON!!
///   cards given to the scout to the DON!! deck, and the second draws a card.
/// - `upturned_tower`: `archive_tower` with the two parts of its cost written the other way round.
/// - `levy_regent`: a Leader with DON!! -2 [Once Per Turn] draw a card, as no shipped Leader has a
///   DON!! -X.
const TEST_CARDS: &str = "
  - id: lapsing_scout
    type: character
    fields: { name: \"Lapsing Scout\", cost: 2, power: 3000, counter: 2000, blocker: false, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }
    effects:
      - on: { pushed: { action: attack, param: attacker } }
        if: { gte: [ { ref: self.given_don_count }, 1 ] }
        do:
          - draw: { player: controller, from: given_don, to: don_deck, count: 1, set: { state: tapped, value: false } }
          - add_state: { card: { ref: self }, state: given_don_count, amount: -1 }
          - add_state: { card: { ref: self }, state: given_don_power, amount: -1000 }
      - on: { pushed: { action: attack, param: attacker } }
        if: { gte: [ { ref: self.given_don_count }, 1 ] }
        do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ]
  - id: upturned_tower
    type: stage
    fields: { name: \"Upturned Tower\", cost: 1, trigger: false, colours: [red, blue], types: [wayfarer] }
    effects:
      - activated:
          cost: [ { tap: { zone: cost_area, count: 1 } }, { tap: { card: { ref: self } } } ]
          do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ]
  - id: levy_regent
    type: leader
    fields: { name: \"Levy Regent\", power: 5000, life: 5, double_attack: false, banish: false, rush: false, don_minus: 2, colours: [red, blue], types: [wayfarer], attributes: [unknown] }
    effects:
      - named:
          name: don_minus
          do:
            - set_state: { card: { ref: self }, state: ability_used, value: true }
            - draw: { player: controller, from: deck, to: hand, count: 1 }
";

/// How many of each card a main deck holds: 50 cards in all.
const DECK_COUNTS: [(&str, u32); 11] = [
    ("tidal_ram", 4),
    ("gust_sparrow", 4),
    ("anvil_smith", 4),
    ("storm_caller", 4),
    ("vault_warden", 4),
    ("quartermaster", 4),
    ("tinker_mole", 4),
    ("archive_tower", 2),
    ("upturned_tower", 2),
    ("lapsing_scout", 2),
    ("pebble_imp", 16),
];

/// The six cards of the ticket.
const NEW_CARDS: [&str; 6] = [
    "tidal_ram",
    "gust_sparrow",
    "anvil_smith",
    "storm_caller",
    "vault_warden",
    "quartermaster",
];

// ---- helpers

/// The Leader Ruleset with the catalog and the test cards, and a legal Deck List per seat.
fn fixture() -> (DeclarativeRuleset, Vec<DeckList>) {
    fixture_led_by("oracle_brisel")
}

/// The fixture with `first_leader` as the Leader of seat 0, and `oracle_brisel` as that of seat 1.
fn fixture_led_by(first_leader: &str) -> (DeclarativeRuleset, Vec<DeckList>) {
    assert_eq!(
        RULESET.matches("size: 50, max_copies: 4").count(),
        1,
        "the main deck input is written once"
    );
    let text = RULESET.replacen("size: 50, max_copies: 4", "size: 50, max_copies: 50", 1);
    let definition = load_ruleset_definition(&text).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, &format!("{CATALOG}{TEST_CARDS}"))
        .expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let main_deck: String = DECK_COUNTS
        .iter()
        .map(|(id, count)| format!("      - {{ card: {id}, count: {count} }}\n"))
        .collect();
    let decks: Vec<DeckList> = [first_leader, "oracle_brisel"]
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

/// The scene over a new Game of `decks`.
fn new_game<'a>(ruleset: &'a DeclarativeRuleset, decks: &[DeckList]) -> Game<'a> {
    let creation = ruleset
        .create_game(decks, Seed(1))
        .expect("the decks create a game");
    Game::arranged(ruleset, creation)
}

/// The real ruleset with the real catalog.
fn real() -> DeclarativeRuleset {
    let definition = load_ruleset_definition(RULESET).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    DeclarativeRuleset::new(definition, catalog)
}

fn use_don_minus(seat: u32, card: CardInstanceId) -> Action {
    declared(seat, "use_don_minus", &[card])
}

fn give_don(seat: u32, don: CardInstanceId, host: CardInstanceId) -> Action {
    declared(seat, "give_don", &[don, host])
}

fn attack(seat: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    declared(seat, "attack", &[attacker, target])
}

fn pass_turn(seat: u32) -> Action {
    declared(seat, "pass_turn", &[])
}

/// `seat` uses the activated ability of `card`.
fn activate(seat: u32, card: CardInstanceId) -> Action {
    Action::Activate {
        player: p(seat),
        card,
        ability: 0,
    }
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

/// The Answers of seat 0 for `candidates`, in ascending Card Instance Id, as they are listed.
fn answers(candidates: &[CardInstanceId]) -> Vec<Action> {
    let mut candidates = candidates.to_vec();
    candidates.sort();
    candidates.into_iter().map(|card| answer(0, card)).collect()
}

/// Asserts that `events` are `before` and then the pause at a Card Choice of seat 0.
fn assert_asks(events: &[Event], before: &[Event]) {
    let (last, rest) = events.split_last().expect("the transition has Events");
    assert_eq!(rest, before);
    assert!(
        matches!(
            last,
            Event::DecisionPending { decider, kind: DecisionKind::Card, .. } if *decider == p(0)
        ),
        "the Card Choice of seat 0 is pending: {last:?}"
    );
}

/// A host of seat 0 counts `count` given DON!! cards.
fn counts(host: CardInstanceId, count: i64) -> [Event; 2] {
    [
        counted(host, "given_don_count", count),
        counted(host, "given_don_power", 1000 * count),
    ]
}

/// A given DON!! card of seat 0 returns to the DON!! deck, active.
fn returned(don: CardInstanceId) -> [Event; 2] {
    [
        moved(don, 0, "given_don", "don_deck"),
        set(don, "tapped", false),
    ]
}

/// The Events of the declaration of an attack of seat 0's Character on seat 1's Leader.
fn declaration(attacker: CardInstanceId, leader: CardInstanceId) -> Vec<Event> {
    let bound = |param: &str, card, area: &str| BoundCard {
        param: ParamName::new(param),
        card,
        zone: zone(area),
        left: false,
    };
    vec![
        set(attacker, "tapped", true),
        Event::PlayerStateChanged {
            player: p(0),
            state: PlayerStateId::new("attacking"),
            value: FieldValue::Bool(true),
        },
        Event::ItemPushed {
            item: StackItem {
                controller: p(0),
                source: StackSource::Action(ActionId::new("attack")),
                bound: vec![
                    bound("attacker", attacker, "character_area"),
                    bound("target", leader, "leader_area"),
                ],
            },
        },
    ]
}

fn no_alternative(card: CardInstanceId) -> Rejection {
    Rejection::NoAlternativeMatched {
        param: ParamName::new("card"),
        card,
    }
}

impl Game<'_> {
    fn leader(&self, seat: u32) -> CardInstanceId {
        self.top(seat, "leader_area")
    }

    fn character(&mut self, definition: &str, seat: u32) -> CardInstanceId {
        self.bring(definition, seat, "character_area")
    }

    /// The card `from_top` cards below the top of the zone `id` of `seat`.
    fn below_top(&self, seat: u32, id: &str, from_top: usize) -> CardInstanceId {
        let cards = self.zone(seat, id);
        cards[cards.len() - 1 - from_top]
    }

    fn rest(&mut self, card: CardInstanceId) {
        self.arrange(vec![set(card, "tapped", true)]);
    }

    /// Puts every DON!! card of seat 0's cost area back into the DON!! deck.
    fn empty_cost_area(&mut self) {
        for don in self.zone(0, "cost_area") {
            self.arrange(vec![moved(don, 0, "cost_area", "don_deck")]);
        }
    }

    fn int(&self, card: CardInstanceId, state: &str) -> i64 {
        match self.value(card, state) {
            FieldValue::Int(value) => value,
            other => panic!("`{state}` is not an int: {other:?}"),
        }
    }

    fn rested(&self, card: CardInstanceId) -> bool {
        self.value(card, "tapped") == FieldValue::Bool(true)
    }

    /// How many DON!! cards of seat 0's cost area are active.
    fn active_don(&self) -> usize {
        self.zone(0, "cost_area")
            .into_iter()
            .filter(|don| !self.rested(*don))
            .count()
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
}

/// Whether an effect of `effects`, one nested in an `if` or in an option included, sets
/// `ability_used` to true.
fn spends_the_use(effects: &[Effect]) -> bool {
    effects.iter().any(|effect| match effect {
        Effect::SetState { state, value, .. } => {
            state.as_str() == "ability_used" && value == &FieldValue::Bool(true)
        }
        Effect::If {
            then, otherwise, ..
        } => spends_the_use(then) || spends_the_use(otherwise),
        Effect::ChooseOne { options, .. } => options.iter().any(|option| spends_the_use(option)),
        _ => false,
    })
}

// ---- [DON!! xX]

#[test]
fn a_don_condition_turns_a_continuous_effect_on_at_x_and_off_below() {
    let (ruleset, decks) = fixture();
    // `tidal_ram`: [DON!! x2] +2000 power. Its derived power holds no `given_don_power`.
    let mut game = new_game(&ruleset, &decks);
    let ram = game.character("tidal_ram", 0);
    let caller = game.character("storm_caller", 0);
    assert_eq!(game.power_of(0, ram), 3000, "no DON!! card");
    let first = game.zone(0, "cost_area")[0];
    game.act(give_don(0, first, ram));
    assert_eq!(game.power_of(0, ram), 3000, "X - 1");
    game.add_don(0, 1);
    let second = game.zone(0, "cost_area")[0];
    game.act(give_don(0, second, ram));
    assert_eq!(game.power_of(0, ram), 5000, "X");
    assert_eq!(game.power_of(1, ram), 5000, "the opponent reads it too");
    // A DON!! -1 takes one back: off again.
    game.act(use_don_minus(0, caller));
    game.act(answer(0, ram));
    assert_eq!(game.int(ram, "given_don_count"), 1);
    assert_eq!(game.power_of(0, ram), 3000, "back to X - 1");

    // The cards stay given until their owner's Refresh Phase, so it holds in the opponent's Turn.
    let mut game = new_game(&ruleset, &decks);
    let ram = game.character("tidal_ram", 0);
    game.give(0, ram, 2);
    game.act(pass_turn(0));
    assert_eq!(game.int(ram, "given_don_count"), 2);
    assert_eq!(game.power_of(1, ram), 5000, "in the opponent's Turn");
}

#[test]
fn a_don_condition_of_a_triggered_effect_is_read_when_it_would_activate() {
    let (ruleset, decks) = fixture();
    // `gust_sparrow`: [DON!! x1] [When Attacking] draw a card.
    for (given, draws) in [(0, false), (1, true)] {
        let mut game = new_game(&ruleset, &decks);
        let sparrow = game.character("gust_sparrow", 0);
        if given > 0 {
            game.give(0, sparrow, given);
        }
        let leader = game.leader(1);
        let top = game.top(0, "deck");
        let mut expected = declaration(sparrow, leader);
        if draws {
            expected.push(moved(top, 0, "deck", "hand"));
        }
        assert_eq!(
            game.act(attack(0, sparrow, leader)),
            expected,
            "{given} given DON!! cards"
        );
    }

    // `lapsing_scout`: two effects on one Event. The first returns one of its given DON!! cards, so
    // the second reads the count of the moment it would activate.
    for (given, draws) in [(1, false), (2, true)] {
        let mut game = new_game(&ruleset, &decks);
        let scout = game.character("lapsing_scout", 0);
        let dons = game.give(0, scout, given);
        let leader = game.leader(1);
        let top = game.top(0, "deck");
        let mut expected = declaration(scout, leader);
        expected.extend(returned(*dons.last().expect("a given DON!! card")));
        expected.extend(counts(scout, given - 1));
        if draws {
            expected.push(moved(top, 0, "deck", "hand"));
        }
        assert_eq!(
            game.act(attack(0, scout, leader)),
            expected,
            "{given} given DON!! cards"
        );
    }
}

#[test]
fn a_don_condition_refuses_an_activated_effect_below_x() {
    let (ruleset, decks) = fixture();
    // `anvil_smith`: [DON!! x1] [Activate: Main] [Once Per Turn] place a DON!! card rested.
    let mut game = new_game(&ruleset, &decks);
    let smith = game.character("anvil_smith", 0);
    game.assert_refused(
        &activate(0, smith),
        Rejection::AbilityConditionNotMet {
            card: smith,
            ability: 0,
        },
    );
    assert!(!game.legal().contains(&activate(0, smith)));

    let don = game.zone(0, "cost_area")[0];
    game.act(give_don(0, don, smith));
    assert!(game.legal().contains(&activate(0, smith)));
    let top = game.top(0, "don_deck");
    assert_eq!(
        game.act(activate(0, smith)),
        [
            set(smith, "ability_used", true),
            moved(top, 0, "don_deck", "cost_area"),
            set(top, "tapped", true),
        ]
    );
}

// ---- DON!! -X

#[test]
fn don_minus_offers_every_don_card_of_the_cost_area_and_every_host() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let caller = game.character("storm_caller", 0);
    let mole = game.character("tinker_mole", 0);
    let imp = game.character("pebble_imp", 0);
    let leader = game.leader(0);
    game.add_don(0, 2);
    let dons = game.zone(0, "cost_area");
    game.rest(dons[1]);
    game.give(0, leader, 1);
    game.give(0, imp, 2);
    // The opponent has DON!! cards in both places.
    let theirs = game.character("pebble_imp", 1);
    game.add_don(1, 1);
    let their_don = game.zone(1, "cost_area")[0];
    game.give(1, theirs, 1);

    assert_eq!(game.listed("use_don_minus"), [use_don_minus(0, caller)]);
    assert_asks(&game.act(use_don_minus(0, caller)), &[]);
    // Active and rested cards of the cost area, and the Leader and the Characters that have a given
    // DON!! card: none with 0, nothing of the opponent.
    assert_eq!(
        game.legal(),
        answers(&[dons[0], dons[1], dons[2], leader, imp])
    );
    for wrong in [caller, mole, their_don, theirs] {
        game.assert_refused(
            &answer(0, wrong),
            Rejection::CardNotCandidate { card: wrong },
        );
    }
}

#[test]
fn a_given_don_card_that_returns_lowers_its_hosts_count() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let caller = game.character("storm_caller", 0);
    let imp = game.character("pebble_imp", 0);
    let leader = game.leader(0);
    let of_the_leader = game.give(0, leader, 1);
    let of_the_imp = game.give(0, imp, 2);
    let cost_area = game.zone(0, "cost_area");

    assert_asks(&game.act(use_don_minus(0, caller)), &[]);
    // The cards are alike: the Player names a host, and the last card given leaves `given_don`. With
    // no Character of the opponent the effect of `storm_caller` chooses nothing.
    let mut expected = vec![answered(0, imp)];
    expected.extend(returned(of_the_imp[1]));
    expected.extend(counts(imp, 1));
    expected.push(set(caller, "ability_used", true));
    assert_eq!(game.act(answer(0, imp)), expected);

    assert_eq!(game.zone(0, "given_don"), [of_the_leader[0], of_the_imp[0]]);
    assert_eq!(game.top(0, "don_deck"), of_the_imp[1]);
    assert!(!game.rested(of_the_imp[1]), "it returns active");
    assert_eq!(game.int(imp, "given_don_count"), 1);
    assert_eq!(game.int(imp, "given_don_power"), 1000);
    assert_eq!(
        game.int(leader, "given_don_count"),
        1,
        "only the host named"
    );
    assert_eq!(game.int(leader, "given_don_power"), 1000);
    assert_eq!(game.zone(0, "cost_area"), cost_area);
    assert!(game.state.pending_decision().is_none());
}

#[test]
fn don_minus_two_returns_two_cards_the_player_names_one_by_one() {
    let (ruleset, decks) = fixture();
    // `vault_warden`: DON!! -2 [Once Per Turn] draw 2 cards. One card from the cost area, rested,
    // and one from a host.
    let mut game = new_game(&ruleset, &decks);
    let warden = game.character("vault_warden", 0);
    let imp = game.character("pebble_imp", 0);
    let don = game.zone(0, "cost_area")[0];
    game.rest(don);
    let given = game.give(0, imp, 2);
    let (first, second) = (game.top(0, "deck"), game.below_top(0, "deck", 1));

    assert_asks(&game.act(use_don_minus(0, warden)), &[]);
    assert_asks(
        &game.act(answer(0, don)),
        &[
            answered(0, don),
            set(don, "tapped", false),
            moved(don, 0, "cost_area", "don_deck"),
        ],
    );
    assert_eq!(game.legal(), answers(&[imp]));
    // Both cards are paid before the first Event of the effect.
    let mut expected = vec![answered(0, imp)];
    expected.extend(returned(given[1]));
    expected.extend(counts(imp, 1));
    expected.extend([
        set(warden, "ability_used", true),
        moved(first, 0, "deck", "hand"),
        moved(second, 0, "deck", "hand"),
    ]);
    assert_eq!(game.act(answer(0, imp)), expected);

    // Two from one host.
    let mut game = new_game(&ruleset, &decks);
    let warden = game.character("vault_warden", 0);
    let imp = game.character("pebble_imp", 0);
    let don = game.zone(0, "cost_area")[0];
    let given = game.give(0, imp, 2);
    let (first, second) = (game.top(0, "deck"), game.below_top(0, "deck", 1));
    assert_asks(&game.act(use_don_minus(0, warden)), &[]);
    let mut before = vec![answered(0, imp)];
    before.extend(returned(given[1]));
    before.extend(counts(imp, 1));
    assert_asks(&game.act(answer(0, imp)), &before);
    assert_eq!(game.legal(), answers(&[don, imp]));
    let mut expected = vec![answered(0, imp)];
    expected.extend(returned(given[0]));
    expected.extend(counts(imp, 0));
    expected.extend([
        set(warden, "ability_used", true),
        moved(first, 0, "deck", "hand"),
        moved(second, 0, "deck", "hand"),
    ]);
    assert_eq!(game.act(answer(0, imp)), expected);
    assert_eq!(game.zone(0, "given_don"), []);
    assert_eq!(game.zone(0, "cost_area"), [don]);
}

#[test]
fn a_don_minus_effect_resolves_after_its_cost() {
    let (ruleset, decks) = fixture();
    // `storm_caller`: DON!! -1 [Once Per Turn] a Character of an opponent has -2000 power during
    // this Turn.
    let mut game = new_game(&ruleset, &decks);
    let caller = game.character("storm_caller", 0);
    let mole = game.character("tinker_mole", 0);
    let scout = game.character("lapsing_scout", 1);
    let imp = game.character("pebble_imp", 1);
    let don = game.zone(0, "cost_area")[0];
    let powers = |game: &Game| [scout, imp, mole].map(|card| game.power_of(0, card));
    assert_eq!(powers(&game), [3000, 1000, 1000]);

    assert_asks(&game.act(use_don_minus(0, caller)), &[]);
    // The cost, then the effect up to its own Card Choice.
    assert_asks(
        &game.act(answer(0, don)),
        &[
            answered(0, don),
            moved(don, 0, "cost_area", "don_deck"),
            set(caller, "ability_used", true),
        ],
    );
    assert_eq!(game.legal(), answers(&[scout, imp]));
    assert_eq!(
        game.act(answer(0, scout)),
        [
            answered(0, scout),
            Event::LastingEffectBegan {
                effect: LastingEffect {
                    card: scout,
                    controller: p(0),
                    duration: DurationId::new("turn"),
                    change: ActiveChange::Modify {
                        field: FieldName::new("power"),
                        amount: -2000,
                    },
                    turn: TurnNumber::new(1).expect("a Turn Number is at least 1"),
                },
            },
        ]
    );
    assert_eq!(powers(&game), [1000, 1000, 1000]);

    game.act(pass_turn(0));
    assert_eq!(powers(&game), [3000, 1000, 1000]);
}

#[test]
fn a_returned_don_card_is_placed_active_again() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let warden = game.character("vault_warden", 0);
    let mole = game.character("tinker_mole", 0);
    let leader = game.leader(0);
    let given = game.give(0, leader, 2);
    assert!(given.iter().all(|don| game.rested(*don)));

    game.act(use_don_minus(0, warden));
    game.act(answer(0, leader));
    game.act(answer(0, leader));
    assert_eq!(game.top(0, "don_deck"), given[0]);

    // By an effect: `tinker_mole` places the top card of the DON!! deck.
    assert_eq!(
        game.act(activate(0, mole)),
        [
            set(mole, "tapped", true),
            moved(given[0], 0, "don_deck", "cost_area"),
        ]
    );
    assert!(!game.rested(given[0]));

    // By the DON!! Phase of its owner's next Turn.
    game.act(pass_turn(0));
    game.act(pass_turn(1));
    assert!(game.zone(0, "cost_area").contains(&given[1]));
    assert!(!game.rested(given[1]));
}

#[test]
fn don_minus_with_too_few_don_cards_is_refused() {
    let (ruleset, decks) = fixture();
    // X = 1, with none in either place.
    let mut game = new_game(&ruleset, &decks);
    let caller = game.character("storm_caller", 0);
    game.empty_cost_area();
    game.assert_refused(&use_don_minus(0, caller), no_alternative(caller));
    assert_eq!(game.listed("use_don_minus"), []);

    // X = 2, with 1 card in the cost area: refused, and accepted with exactly 2, rested ones too.
    let mut game = new_game(&ruleset, &decks);
    let warden = game.character("vault_warden", 0);
    game.assert_refused(&use_don_minus(0, warden), no_alternative(warden));
    assert_eq!(game.listed("use_don_minus"), []);
    game.add_don(0, 1);
    for don in game.zone(0, "cost_area") {
        game.rest(don);
    }
    assert_eq!(game.listed("use_don_minus"), [use_don_minus(0, warden)]);
    assert_asks(&game.act(use_don_minus(0, warden)), &[]);

    // X = 2, with 1 given card: refused, and accepted with 1 more in the cost area.
    let mut game = new_game(&ruleset, &decks);
    let warden = game.character("vault_warden", 0);
    let leader = game.leader(0);
    game.empty_cost_area();
    game.give(0, leader, 1);
    game.assert_refused(&use_don_minus(0, warden), no_alternative(warden));
    assert_eq!(game.listed("use_don_minus"), []);
    game.add_don(0, 1);
    assert_eq!(game.listed("use_don_minus"), [use_don_minus(0, warden)]);
    assert_asks(&game.act(use_don_minus(0, warden)), &[]);
}

#[test]
fn don_minus_is_refused_for_every_other_wrong_use() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let caller = game.character("storm_caller", 0);
    let imp = game.character("pebble_imp", 0);
    let held = game.bring("storm_caller", 0, "hand");
    let theirs = game.character("storm_caller", 1);
    let leader = game.leader(0);
    game.add_don(1, 2);
    let their_don = game.zone(1, "cost_area")[0];

    // A card with no DON!! -X, a card in the Hand, a card of the opponent.
    for wrong in [imp, leader, held, theirs] {
        game.assert_refused(&use_don_minus(0, wrong), no_alternative(wrong));
    }
    game.assert_refused(
        &use_don_minus(1, theirs),
        Rejection::NotDecidingPlayer {
            player: p(1),
            deciding: p(0),
        },
    );

    // An Answer that is not a Candidate.
    let don = game.zone(0, "cost_area")[0];
    game.act(use_don_minus(0, caller));
    for wrong in [their_don, imp] {
        game.assert_refused(
            &answer(0, wrong),
            Rejection::CardNotCandidate { card: wrong },
        );
    }
    game.act(answer(0, don));
    // Its effect: a Character of the opponent has -2000 power.
    game.act(answer(0, theirs));
    assert!(game.state.pending_decision().is_none());

    // [Once Per Turn]: not twice in one Turn, and again in its Player's next Turn.
    game.add_don(0, 1);
    game.assert_refused(&use_don_minus(0, caller), no_alternative(caller));
    assert_eq!(game.listed("use_don_minus"), []);
    game.act(pass_turn(0));
    game.act(pass_turn(1));
    assert_eq!(game.listed("use_don_minus"), [use_don_minus(0, caller)]);

    // Outside the Main Phase: in the window of an attack.
    let target = game.leader(1);
    game.act(attack(0, imp, target));
    game.assert_refused(
        &use_don_minus(1, theirs),
        Rejection::ActionNotInWindow {
            action: ActionId::new("use_don_minus"),
        },
    );
    game.assert_refused(
        &use_don_minus(0, caller),
        Rejection::NotDecidingPlayer {
            player: p(0),
            deciding: p(1),
        },
    );
}

#[test]
fn don_minus_of_a_leader_returns_a_card_of_its_own_and_one_of_another_host_once_per_turn() {
    // `levy_regent`: DON!! -2 [Once Per Turn] draw a card. No shipped Leader has a DON!! -X.
    let (ruleset, decks) = fixture_led_by("levy_regent");
    let mut game = new_game(&ruleset, &decks);
    let regent = game.leader(0);
    let imp = game.character("pebble_imp", 0);
    game.empty_cost_area();
    // Too few: 1 DON!! card.
    let of_the_regent = game.give(0, regent, 1);
    game.assert_refused(&use_don_minus(0, regent), no_alternative(regent));
    assert_eq!(game.listed("use_don_minus"), []);

    // X = 2 over two hosts, one of them the card of the ability.
    let of_the_imp = game.give(0, imp, 1);
    assert_eq!(game.listed("use_don_minus"), [use_don_minus(0, regent)]);
    let top = game.top(0, "deck");
    assert_asks(&game.act(use_don_minus(0, regent)), &[]);
    assert_eq!(game.legal(), answers(&[regent, imp]));
    // The cards are alike: the last card given leaves `given_don`, whichever host is named.
    let mut before = vec![answered(0, regent)];
    before.extend(returned(of_the_imp[0]));
    before.extend(counts(regent, 0));
    assert_asks(&game.act(answer(0, regent)), &before);
    assert_eq!(game.legal(), answers(&[imp]));
    let mut expected = vec![answered(0, imp)];
    expected.extend(returned(of_the_regent[0]));
    expected.extend(counts(imp, 0));
    expected.extend([
        set(regent, "ability_used", true),
        moved(top, 0, "deck", "hand"),
    ]);
    assert_eq!(game.act(answer(0, imp)), expected);

    // Not twice in one Turn, with 2 DON!! cards in the cost area, and again in its next Turn.
    game.add_don(0, 2);
    game.assert_refused(&use_don_minus(0, regent), no_alternative(regent));
    assert_eq!(game.listed("use_don_minus"), []);
    game.act(pass_turn(0));
    game.act(pass_turn(1));
    assert_eq!(game.listed("use_don_minus"), [use_don_minus(0, regent)]);
}

// ---- effects that place or give DON!! cards

#[test]
fn an_effect_places_a_don_card_rested() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let smith = game.character("anvil_smith", 0);
    game.give(0, smith, 1);
    let active = game.active_don();
    let top = game.top(0, "don_deck");
    assert_eq!(
        game.act(activate(0, smith)),
        [
            set(smith, "ability_used", true),
            moved(top, 0, "don_deck", "cost_area"),
            set(top, "tapped", true),
        ]
    );
    assert_eq!(game.active_don(), active);
    game.assert_refused(
        &activate(0, smith),
        Rejection::AbilityConditionNotMet {
            card: smith,
            ability: 0,
        },
    );

    // An empty DON!! deck places nothing and rests nothing.
    let mut game = new_game(&ruleset, &decks);
    let smith = game.character("anvil_smith", 0);
    game.give(0, smith, 1);
    game.add_don(0, 8);
    assert_eq!(game.zone(0, "don_deck"), []);
    let (cost_area, active) = (game.zone(0, "cost_area"), game.active_don());
    assert_eq!(
        game.act(activate(0, smith)),
        [
            set(smith, "ability_used", true),
            Event::DrawFromEmptyZone {
                player: p(0),
                zone: zone("don_deck"),
            },
        ]
    );
    assert_eq!(game.zone(0, "cost_area"), cost_area);
    assert_eq!(game.active_don(), active);
}

#[test]
fn an_effect_gives_a_rested_don_card_to_a_host() {
    let (ruleset, decks) = fixture();
    // `quartermaster`: [On Play] give 1 rested DON!! card. Playing it rests 3.
    let mut game = new_game(&ruleset, &decks);
    let imp = game.character("pebble_imp", 0);
    let quartermaster = game.bring("quartermaster", 0, "hand");
    let leader = game.leader(0);
    game.add_don(0, 3);
    let dons = game.zone(0, "cost_area");
    assert_asks(
        &game.act(declared(0, "play_character", &[quartermaster])),
        &[
            set(dons[0], "tapped", true),
            set(dons[1], "tapped", true),
            set(dons[2], "tapped", true),
            moved(quartermaster, 0, "hand", "character_area"),
            set(quartermaster, "recently_played", true),
        ],
    );
    // Only the rested cards.
    assert_eq!(game.legal(), answers(&dons[..3]));
    game.assert_refused(
        &answer(0, dons[3]),
        Rejection::CardNotCandidate { card: dons[3] },
    );
    assert_asks(&game.act(answer(0, dons[1])), &[answered(0, dons[1])]);
    assert_eq!(game.legal(), answers(&[leader, imp, quartermaster]));
    let mut expected = vec![
        answered(0, imp),
        moved(dons[1], 0, "cost_area", "given_don"),
    ];
    expected.extend(counts(imp, 1));
    assert_eq!(game.act(answer(0, imp)), expected);
    assert!(game.rested(dons[1]), "a given DON!! card is marked rested");
    assert!(!game.rested(dons[3]));
    assert_eq!(game.zone(0, "cost_area"), [dons[0], dons[2], dons[3]]);
}

// ---- the order of the parts of a cost (8-3-1-1)

#[test]
fn the_parts_of_an_activation_cost_are_paid_in_the_order_written() {
    let (ruleset, decks) = fixture();
    // `archive_tower` rests itself, then 1 DON!! card; `upturned_tower` the other way round.
    for (definition, itself_first) in [("archive_tower", true), ("upturned_tower", false)] {
        let mut game = new_game(&ruleset, &decks);
        let tower = game.bring(definition, 0, "stage_area");
        let don = game.zone(0, "cost_area")[0];
        let top = game.top(0, "deck");
        let mut expected = vec![set(tower, "tapped", true), set(don, "tapped", true)];
        if !itself_first {
            expected.reverse();
        }
        expected.push(moved(top, 0, "deck", "hand"));
        assert_eq!(game.act(activate(0, tower)), expected, "{definition}");
    }
}

// ---- the catalog

fn catalog_card<'a>(ruleset: &'a DeclarativeRuleset, id: &str) -> &'a CardDefinition {
    ruleset
        .catalog()
        .cards()
        .iter()
        .find(|card| card.id().as_str() == id)
        .unwrap_or_else(|| panic!("the catalog has `{id}`"))
}

/// Whether `condition` holds only with at least `x` DON!! cards given to the carrying card: it is
/// `gte: [ self.given_don_count, x ]`, or an `and` with that among its operands.
fn requires_given_don(condition: &Expression, x: i64) -> bool {
    match condition {
        Expression::Gte(left, right) => {
            **right == Expression::Literal(FieldValue::Int(x))
                && matches!(
                    &**left,
                    Expression::Value(read) if read.param().as_str() == "self"
                        && *read.value() == CardValue::State(StateName::new("given_don_count"))
                )
        }
        Expression::And(operands) => operands.iter().any(|each| requires_given_don(each, x)),
        _ => false,
    }
}

/// The names of the Named Card Effects of `card`.
fn named_effects(card: &CardDefinition) -> Vec<&str> {
    card.effects()
        .iter()
        .filter_map(|effect| match effect {
            CardEffect::Named(named) => Some(named.name().as_str()),
            _ => None,
        })
        .collect()
}

fn don_minus(card: &CardDefinition) -> Option<i64> {
    match card.field(&FieldName::new("don_minus")) {
        Some(FieldValue::Int(x)) => Some(*x),
        _ => None,
    }
}

#[test]
fn the_catalog_has_a_card_for_each_don_effect() {
    let ruleset = real();
    let card = |id| catalog_card(&ruleset, id);

    // [DON!! xX], continuous, triggered and activated.
    assert!(
        matches!(
            card("tidal_ram").effects(),
            [CardEffect::Continuous(effect)]
                if requires_given_don(effect.condition(), 2)
                    && effect.modify().field().as_str() == "power"
                    && effect.modify().amount() == 2000
        ),
        "{:?}",
        card("tidal_ram").effects()
    );
    assert!(
        matches!(
            card("gust_sparrow").effects(),
            [CardEffect::Triggered(effect)]
                if effect.matcher() == &TriggerMatcher::Pushed {
                    action: ActionId::new("attack"),
                    param: ParamName::new("attacker"),
                } && effect.condition().is_some_and(|condition| requires_given_don(condition, 1))
        ),
        "{:?}",
        card("gust_sparrow").effects()
    );
    assert!(
        matches!(
            card("anvil_smith").effects(),
            [CardEffect::Activated(effect)]
                if effect.condition().is_some_and(|condition| requires_given_don(condition, 1))
        ),
        "{:?}",
        card("anvil_smith").effects()
    );
    // DON!! -1 and DON!! -2.
    assert_eq!(don_minus(card("storm_caller")), Some(1));
    assert_eq!(don_minus(card("vault_warden")), Some(2));
    // A rested DON!! card given by an effect.
    assert!(
        matches!(
            card("quartermaster").effects(),
            [CardEffect::Triggered(effect)]
                if effect.matcher() == &TriggerMatcher::Enter(zone("character_area"))
        ),
        "{:?}",
        card("quartermaster").effects()
    );

    // Two copies of each, over both sample decks.
    let decks = [DECK_A, DECK_B].map(|yaml| {
        load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
            .expect("the sample deck is legal")
    });
    let copies = |deck: &DeckList, id: &str| {
        deck.inputs()
            .iter()
            .flat_map(|input| input.entries())
            .filter(|entry| entry.card().as_str() == id)
            .map(|entry| entry.count().get())
            .sum::<u32>()
    };
    for id in NEW_CARDS {
        assert_eq!(
            copies(&decks[0], id) + copies(&decks[1], id),
            2,
            "the copies of {id}"
        );
    }
    for deck in &decks {
        assert!(
            NEW_CARDS.iter().any(|id| copies(deck, id) > 0),
            "each deck holds a new card"
        );
    }
}

#[test]
fn a_card_has_don_minus_exactly_when_it_has_the_named_effect() {
    let ruleset = real();
    let mut printed = Vec::new();
    for card in ruleset.catalog().cards() {
        let id = card.id().as_str();
        let x = don_minus(card);
        assert_eq!(
            x.is_some(),
            matches!(card.card_type().as_str(), "leader" | "character"),
            "{id}: every Leader and Character, and no other card, has the field"
        );
        let x = x.unwrap_or(0);
        // The ruleset writes the return steps twice, so no card prints more than 2.
        assert!((0..=2).contains(&x), "{id}: DON!! -{x}");
        assert_eq!(
            named_effects(card).contains(&"don_minus"),
            x > 0,
            "{id}: the field and the Named Card Effect"
        );
        if x > 0 {
            printed.push(x);
        }
    }
    printed.sort_unstable();
    printed.dedup();
    assert_eq!(printed, [1, 2]);
}

#[test]
fn a_card_prints_at_most_one_once_per_turn_ability_and_its_don_minus_is_it() {
    // `ability_used` is one state for each card, and `use_don_minus` reads it: two abilities that
    // set it would spend each other's use.
    let ruleset = real();
    let mut once_per_turn = 0;
    for card in ruleset.catalog().cards() {
        let id = card.id().as_str();
        let setting: Vec<bool> = card
            .effects()
            .iter()
            .filter_map(|effect| {
                let (body, is_don_minus) = match effect {
                    CardEffect::Triggered(effect) => (effect.body(), false),
                    CardEffect::Activated(effect) => (effect.body(), false),
                    CardEffect::Named(effect) => {
                        (effect.body(), effect.name().as_str() == "don_minus")
                    }
                    CardEffect::Continuous(_) => return None,
                };
                spends_the_use(body).then_some(is_don_minus)
            })
            .collect();
        assert!(setting.len() <= 1, "{id}: two [Once Per Turn] abilities");
        if don_minus(card).unwrap_or(0) > 0 && !setting.is_empty() {
            assert_eq!(
                setting,
                [true],
                "{id}: a [Once Per Turn] ability beside a DON!! -X"
            );
        }
        once_per_turn += setting.len();
    }
    assert!(
        once_per_turn >= 1,
        "the catalog has [Once Per Turn] abilities"
    );
}

// ---- observation

#[test]
fn the_opponent_sees_a_don_card_return_and_no_more() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let caller = game.character("storm_caller", 0);
    let imp = game.character("pebble_imp", 0);
    let given = game.give(0, imp, 1);
    let mut observers = [0, 1].map(|seat| {
        game.ruleset
            .observer(Viewer::Player(p(seat)), &game.empty, &game.events)
            .expect("the Observer follows the Events")
    });

    // The declaration asks seat 0, and then the Answer returns the card.
    for action in [use_don_minus(0, caller), answer(0, imp)] {
        let transition = game
            .ruleset
            .transition(&game.state, &action)
            .expect("the Action is accepted");
        let returning = matches!(action, Action::Answer { .. });
        for (seat, observer) in observers.iter_mut().enumerate() {
            let handle = |card| {
                observer
                    .observed_card(card)
                    .unwrap_or_else(|| panic!("seat {seat} sees {card:?}"))
            };
            let (don, host, source) = (handle(given[0]), handle(imp), handle(caller));
            let expected = if returning {
                vec![
                    ObservedEvent::DecisionAnswered {
                        player: p(0),
                        answer: ObservedAnswer::Card(TakenArgument::Card(host)),
                    },
                    // The card leaves sight, and nothing is said of its state.
                    ObservedEvent::CardMovedOutOfSight {
                        card: don,
                        player: p(0),
                        from: zone("given_don"),
                        to: zone("don_deck"),
                    },
                    ObservedEvent::CardStateChanged {
                        card: host,
                        state: StateName::new("given_don_count"),
                        value: FieldValue::Int(0),
                    },
                    ObservedEvent::CardStateChanged {
                        card: host,
                        state: StateName::new("given_don_power"),
                        value: FieldValue::Int(0),
                    },
                    ObservedEvent::CardStateChanged {
                        card: source,
                        state: StateName::new("ability_used"),
                        value: FieldValue::Bool(true),
                    },
                ]
            } else {
                vec![ObservedEvent::DecisionPending {
                    decider: p(0),
                    kind: DecisionKind::Card,
                }]
            };
            let followed = game
                .ruleset
                .follow_transition(observer, &game.state, &action, &transition)
                .unwrap_or_else(|error| panic!("seat {seat}: {error:?}"));
            assert_eq!(followed.events, expected, "seat {seat}");
            if returning {
                assert_eq!(observer.observed_card(given[0]), None, "seat {seat}");
            }
        }
        game.act(action);
    }
}
