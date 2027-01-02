//! Acceptance tests for ticket [80] (#199, ADR-0096, ADR-0097, ADR-0098) in the Leader Ruleset
//! (`rulesets/leader-ruleset/`): [On Block], [On Your Opponent's Attack], [End of Your Turn], [End of
//! Your Opponent's Turn], the effects at the start of a Turn and of the Main Phase, at the end of a
//! battle and at the use of an Event card, [Opponent's Turn], a battle that ends where a card left,
//! and a queued trigger that is lost with its card.
//!
//! The tests load the real ruleset with the real catalog plus test-only cards appended to its text
//! (`TEST_CARDS`), both seats playing a 50-card main deck (the ruleset text edited to allow 50
//! copies) under `oracle_brisel`, whose only effect is +1000 power during her owner's Turn. A scene
//! is arranged by applying Events to the GameState, as an arrangement is not a transition and wakes
//! no trigger: the hands are put back in the deck, both Players' first Turns are over, and each test
//! brings the cards it needs into the zones it needs. Turn 1, seat 0 acts, in the Main Phase, with
//! one active DON!! card.
//!
//! The Event Traces are asserted whole, as literals read off the rules of the ticket. A trace that
//! ends at a Card Choice has its last Event, `DecisionPending`, asserted by its decider and kind.

#[path = "common/leader_scene.rs"]
mod leader_scene;
#[path = "common/liveness.rs"]
mod liveness;

use leader_scene::{counted, declared, moved, p, set, zone, Game};

use tcg_engine::card_catalog::{CardEffect, RelativePlayer, TriggerMatcher};
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, ActiveChange, Answer, BoundCard, CardInstanceId, DecisionKind, DeclarativeRuleset,
    Event, LastingEffect, Rejection, StackItem, StackSource,
};
use tcg_engine::random::Seed;
use tcg_engine::ruleset::Ruleset;
use tcg_engine::ruleset_definition::{
    ActionId, DurationId, Expression, FieldName, FieldValue, MomentId, ParamName, PhaseId,
    PlayerStateId, Visibility,
};
use tcg_engine::turn::TurnNumber;
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const DECK_A: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-a.yaml");
const DECK_B: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-b.yaml");

/// The cards only these tests need, appended to the real catalog.
///
/// - `fickle_guard`: a blocker whose [On Block] returns a Character of its controller's, itself
///   included, to their Hand.
/// - `warder`: [On Your Opponent's Attack], a Character of an opponent returns to their Hand.
/// - `snatcher`: [When Attacking], a Character of an opponent returns to their Hand.
const TEST_CARDS: &str = "
  - id: fickle_guard
    type: character
    fields: { name: \"Fickle Guard\", cost: 3, power: 3000, counter: 1000, blocker: true, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }
    effects:
      - on: { rebound: { param: target } }
        do:
          - choose_card: { name: chosen, decider: controller, zone: character_area, card_type: character }
          - draw: { player: controller, from: given_don, to: cost_area, count: { ref: chosen.given_don_count } }
          - set_state: { card: { ref: chosen }, state: given_don_count, value: 0 }
          - set_state: { card: { ref: chosen }, state: given_don_power, value: 0 }
          - set_state: { card: { ref: chosen }, state: tapped, value: false }
          - set_state: { card: { ref: chosen }, state: recently_played, value: false }
          - set_state: { card: { ref: chosen }, state: ability_used, value: false }
          - set_state: { card: { ref: chosen }, state: knocked_out, value: false }
          - move: { card: { ref: chosen }, to: hand }
  - id: warder
    type: character
    fields: { name: \"Warder\", cost: 3, power: 3000, counter: 1000, blocker: false, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }
    effects:
      - on: { pushed: { action: attack, by: opponent } }
        do:
          - choose_card: { name: chosen, decider: controller, zone: character_area, card_type: character, owner: opponent }
          - draw: { player: opponent, from: given_don, to: cost_area, count: { ref: chosen.given_don_count } }
          - set_state: { card: { ref: chosen }, state: given_don_count, value: 0 }
          - set_state: { card: { ref: chosen }, state: given_don_power, value: 0 }
          - set_state: { card: { ref: chosen }, state: tapped, value: false }
          - set_state: { card: { ref: chosen }, state: recently_played, value: false }
          - set_state: { card: { ref: chosen }, state: ability_used, value: false }
          - set_state: { card: { ref: chosen }, state: knocked_out, value: false }
          - move: { card: { ref: chosen }, to: hand }
  - id: snatcher
    type: character
    fields: { name: \"Snatcher\", cost: 3, power: 3000, counter: 1000, blocker: false, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }
    effects:
      - on: { pushed: { action: attack, param: attacker } }
        do:
          - choose_card: { name: chosen, decider: controller, zone: character_area, card_type: character, owner: opponent }
          - draw: { player: opponent, from: given_don, to: cost_area, count: { ref: chosen.given_don_count } }
          - set_state: { card: { ref: chosen }, state: given_don_count, value: 0 }
          - set_state: { card: { ref: chosen }, state: given_don_power, value: 0 }
          - set_state: { card: { ref: chosen }, state: tapped, value: false }
          - set_state: { card: { ref: chosen }, state: recently_played, value: false }
          - set_state: { card: { ref: chosen }, state: ability_used, value: false }
          - set_state: { card: { ref: chosen }, state: knocked_out, value: false }
          - move: { card: { ref: chosen }, to: hand }
";

/// How many of each card a main deck holds: 50 cards in all.
const DECK_COUNTS: [(&str, u32); 25] = [
    ("dawn_cantor", 2),
    ("forge_adept", 2),
    ("hearth_keeper", 2),
    ("dusk_reaper", 2),
    ("bramble_guard", 2),
    ("squall_kite", 2),
    ("vigil_owl", 2),
    ("bulwark_tortoise", 2),
    ("spark_tender", 2),
    ("ink_scholar", 2),
    ("ember_ox", 2),
    ("raider_wolf", 2),
    ("grave_beetle", 2),
    ("briar_stag", 2),
    ("lantern_newt", 2),
    ("mist_lynx", 2),
    ("reed_heron", 2),
    ("quartz_golem", 2),
    ("scouts_ledger", 2),
    ("shield_hymn", 2),
    ("undertow", 2),
    ("fickle_guard", 1),
    ("warder", 1),
    ("snatcher", 1),
    ("pebble_imp", 5),
];

// ---- helpers

/// The Leader Ruleset of `text` with the catalog and the test cards, and a legal Deck List per seat.
fn loaded(text: &str) -> (DeclarativeRuleset, Vec<DeckList>) {
    loaded_with(text, CATALOG)
}

/// As `loaded`, with `catalog` in place of the real catalog.
fn loaded_with(text: &str, catalog: &str) -> (DeclarativeRuleset, Vec<DeckList>) {
    assert_eq!(
        text.matches("size: 50, max_copies: 4").count(),
        1,
        "the main deck input is written once"
    );
    let text = text.replacen("size: 50, max_copies: 4", "size: 50, max_copies: 50", 1);
    let definition = load_ruleset_definition(&text).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, &format!("{catalog}{TEST_CARDS}"))
        .expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let main_deck: String = DECK_COUNTS
        .iter()
        .map(|(id, count)| format!("      - {{ card: {id}, count: {count} }}\n"))
        .collect();
    let decks: Vec<DeckList> = (0..2)
        .map(|_| {
            let yaml = format!(
                "inputs:
  - input: leader
    cards:
      - {{ card: oracle_brisel, count: 1 }}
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

fn fixture() -> (DeclarativeRuleset, Vec<DeckList>) {
    loaded(RULESET)
}

/// The scene over a new Game of `decks`.
fn new_game<'a>(ruleset: &'a DeclarativeRuleset, decks: &[DeckList]) -> Game<'a> {
    let creation = ruleset
        .create_game(decks, Seed(1))
        .expect("the decks create a game");
    Game::arranged(ruleset, creation)
}

fn attack(seat: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    declared(seat, "attack", &[attacker, target])
}

fn block(seat: u32, blocker: CardInstanceId) -> Action {
    declared(seat, "block", &[blocker])
}

fn counter_event(seat: u32, card: CardInstanceId) -> Action {
    declared(seat, "counter_with_event_card", &[card])
}

fn pass_turn(seat: u32) -> Action {
    declared(seat, "pass_turn", &[])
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

/// The Answers of `seat` for `candidates`, in ascending Card Instance Id, as they are listed.
fn answers(seat: u32, candidates: &[CardInstanceId]) -> Vec<Action> {
    let mut candidates = candidates.to_vec();
    candidates.sort();
    candidates
        .into_iter()
        .map(|card| answer(seat, card))
        .collect()
}

fn answered(seat: u32, card: CardInstanceId) -> Event {
    Event::DecisionAnswered {
        player: p(seat),
        answer: Answer::Card(card),
    }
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

fn reached(seat: u32, moment: &str) -> Event {
    Event::MomentReached {
        player: p(seat),
        moment: MomentId::new(moment),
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

/// A Lasting Effect of `amount` power on `card`, begun by `controller` in `turn`.
fn lasting(
    card: CardInstanceId,
    controller: u32,
    duration: &str,
    amount: i64,
    turn: u32,
) -> LastingEffect {
    LastingEffect {
        card,
        controller: p(controller),
        duration: DurationId::new(duration),
        change: ActiveChange::Modify {
            field: FieldName::new("power"),
            amount,
        },
        turn: TurnNumber::new(turn).expect("a Turn Number is at least 1"),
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

/// The Event of the Battle state `state` of the attacking Player `seat` taking `value`.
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

fn block_item(seat: u32, blocker: CardInstanceId) -> StackItem {
    item(
        seat,
        "block",
        vec![bound("blocker", blocker, "character_area")],
    )
}

/// The Stack Item of `seat`'s [Counter] Event card `card`, which its cost moved to the trash.
fn event_item(seat: u32, card: CardInstanceId) -> StackItem {
    item(
        seat,
        "counter_with_event_card",
        vec![bound("card", card, "trash")],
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

fn pushed(item: StackItem) -> Event {
    Event::ItemPushed { item }
}

fn resolved(item: StackItem) -> Event {
    Event::ItemResolved { item }
}

fn fizzled(item: StackItem) -> Event {
    Event::ItemFizzled { item }
}

fn rebound(card: CardInstanceId) -> Event {
    Event::OpeningItemRebound {
        param: ParamName::new("target"),
        card,
        zone: zone("character_area"),
    }
}

/// The Events of the declaration of an attack that wakes nothing.
fn declaration(seat: u32, attacker: CardInstanceId, item: StackItem) -> [Event; 3] {
    [
        set(attacker, "tapped", true),
        battle(seat, "attacking", true),
        pushed(item),
    ]
}

/// The Events of the K.O. of a rested Character with no given DON!! card.
fn ko_of_rested(card: CardInstanceId, seat: u32) -> [Event; 3] {
    [
        set(card, "tapped", false),
        set(card, "knocked_out", true),
        moved(card, seat, "character_area", "trash"),
    ]
}

impl Game<'_> {
    fn leader(&self, seat: u32) -> CardInstanceId {
        self.top(seat, "leader_area")
    }

    fn character(&mut self, definition: &str, seat: u32) -> CardInstanceId {
        self.bring(definition, seat, "character_area")
    }

    fn rest(&mut self, card: CardInstanceId) {
        self.arrange(vec![set(card, "tapped", true)]);
    }

    /// The card `from_top` cards below the top of the zone `id` of `seat`.
    fn below_top(&self, seat: u32, id: &str, from_top: usize) -> CardInstanceId {
        let cards = self.zone(seat, id);
        cards[cards.len() - 1 - from_top]
    }

    /// Asserts that no card and no Battle state is left of the battle of `attacker`'s Player, and
    /// that they go on in their Main Phase.
    fn assert_battle_ended_there(&self, attacker: u32) {
        assert!(self.state.stack().is_empty(), "the Stack is empty");
        for name in ["attacking", "block_step_over"] {
            assert_eq!(
                self.state
                    .player_state_value(p(attacker), &PlayerStateId::new(name)),
                Some(&FieldValue::Bool(false)),
                "`{name}` of seat {attacker}"
            );
        }
        assert_eq!(
            self.empty.apply_trace(&self.events),
            Ok(self.state.clone()),
            "the Events give the GameState"
        );
        assert_eq!(self.state.deciding_player(), p(attacker));
        assert_eq!(self.state.phase(), Some(&PhaseId::new("main")));
        let legal = self.legal();
        assert!(legal.contains(&pass_turn(attacker)), "{legal:?}");
        assert!(
            !legal.iter().any(|action| matches!(
                action,
                Action::Declared { action, .. }
                    if ["block", "counter", "counter_with_event_card"].contains(&action.as_str())
            )),
            "no block and no counter is legal: {legal:?}"
        );
    }
}

/// The Events of a `pass_turn` of seat 0, with nothing that reacts and nothing to clean up: from
/// the End Phase to the Main Phase of seat 1, in Turn 2.
struct NextTurn {
    drawn: CardInstanceId,
    don: [CardInstanceId; 2],
}

impl NextTurn {
    fn of(game: &Game<'_>) -> Self {
        Self {
            drawn: game.below_top(1, "deck", 0),
            don: [
                game.below_top(1, "don_deck", 0),
                game.below_top(1, "don_deck", 1),
            ],
        }
    }

    /// From the Draw Phase on.
    fn draw_onwards(&self) -> Vec<Event> {
        vec![
            began_phase("draw"),
            moved(self.drawn, 1, "deck", "hand"),
            began_phase("don"),
            moved(self.don[0], 1, "don_deck", "cost_area"),
            moved(self.don[1], 1, "don_deck", "cost_area"),
            began_phase("main"),
            reached(1, "main_start"),
        ]
    }
}

// ---- the start of a Turn and of the Main Phase

#[test]
fn a_start_of_turn_effect_resolves_after_your_next_turn_effects_end_and_before_the_don_cards_return(
) {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let cantor = game.character("dawn_cantor", 1);
    let leader = game.leader(1);
    let given = game.give(1, leader, 1);
    game.rest(leader);
    let until_their_turn = lasting(leader, 1, "own_next_turn", 1000, 1);
    game.arrange(vec![began(&until_their_turn)]);
    let next = NextTurn::of(&game);

    let mut expected = vec![
        began_phase("end"),
        reached(0, "own_turn_end"),
        reached(0, "opponents_turn_end"),
        began_turn(1, 2),
        began_phase("refresh"),
        ended(&until_their_turn),
        reached(1, "turn_start"),
        began(&lasting(cantor, 1, "turn", 1000, 2)),
        moved(given[0], 1, "given_don", "cost_area"),
        counted(leader, "given_don_count", 0),
        counted(leader, "given_don_power", 0),
        set(given[0], "tapped", false),
        set(leader, "tapped", false),
    ];
    expected.extend(next.draw_onwards());
    assert_eq!(game.act(pass_turn(0)), expected);
}

#[test]
fn a_start_of_main_effect_resolves_after_the_don_phase() {
    let (ruleset, decks) = fixture();
    // 2 cards in Hand before the Draw Phase are 3 after it, and 1 is 2.
    for (held, draws) in [(2, false), (1, true)] {
        let mut game = new_game(&ruleset, &decks);
        game.character("forge_adept", 1);
        for _ in 0..held {
            game.bring("pebble_imp", 1, "hand");
        }
        let next = NextTurn::of(&game);
        let second = game.below_top(1, "deck", 1);

        let mut expected = vec![
            began_phase("end"),
            reached(0, "own_turn_end"),
            reached(0, "opponents_turn_end"),
            began_turn(1, 2),
            began_phase("refresh"),
            reached(1, "turn_start"),
        ];
        expected.extend(next.draw_onwards());
        if draws {
            expected.push(moved(second, 1, "deck", "hand"));
        }
        assert_eq!(game.act(pass_turn(0)), expected, "{held} cards held");
    }
}

// ---- the end of a Turn

/// Seat 0 has a rested Hearth Keeper and an active Pebble Imp; seat 1 has a Dusk Reaper and a
/// rested Hearth Keeper; each Player has given a card +1000 power for the Turn.
struct EndScene {
    keeper: CardInstanceId,
    imp: CardInstanceId,
    their_keeper: CardInstanceId,
    effects: [LastingEffect; 2],
}

impl EndScene {
    fn new(game: &mut Game<'_>) -> Self {
        let keeper = game.character("hearth_keeper", 0);
        game.rest(keeper);
        let imp = game.character("pebble_imp", 0);
        let reaper = game.character("dusk_reaper", 1);
        let their_keeper = game.character("hearth_keeper", 1);
        game.rest(their_keeper);
        let effects = [
            lasting(imp, 0, "turn", 1000, 1),
            lasting(reaper, 1, "turn", 1000, 1),
        ];
        game.arrange(vec![began(&effects[0]), began(&effects[1])]);
        Self {
            keeper,
            imp,
            their_keeper,
            effects,
        }
    }
}

#[test]
fn end_of_turn_effects_of_the_turn_player_resolve_before_those_of_the_opponent() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let scene = EndScene::new(&mut game);
    let next = NextTurn::of(&game);

    let events = game.act(pass_turn(0));
    assert_asks(
        &events,
        1,
        &[
            began_phase("end"),
            reached(0, "own_turn_end"),
            set(scene.keeper, "tapped", false),
            reached(0, "opponents_turn_end"),
        ],
    );
    assert_eq!(game.legal(), answers(1, &[scene.keeper, scene.imp]));

    let mut expected = vec![
        answered(1, scene.keeper),
        set(scene.keeper, "tapped", true),
        ended(&scene.effects[0]),
        ended(&scene.effects[1]),
        began_turn(1, 2),
        began_phase("refresh"),
        reached(1, "turn_start"),
        set(scene.their_keeper, "tapped", false),
    ];
    expected.extend(next.draw_onwards());
    assert_eq!(game.act(answer(1, scene.keeper)), expected);

    // Under `become_active` the Hearth Keeper stays rested.
    let mut game = new_game(&ruleset, &decks);
    let keeper = game.character("hearth_keeper", 0);
    game.rest(keeper);
    let held = LastingEffect {
        change: ActiveChange::Prohibit {
            prohibition: tcg_engine::ruleset_definition::ProhibitionId::new("become_active"),
        },
        ..lasting(keeper, 0, "turn", 0, 1)
    };
    game.arrange(vec![began(&held)]);
    let next = NextTurn::of(&game);
    let mut expected = vec![
        began_phase("end"),
        reached(0, "own_turn_end"),
        reached(0, "opponents_turn_end"),
        ended(&held),
        began_turn(1, 2),
        began_phase("refresh"),
        reached(1, "turn_start"),
    ];
    expected.extend(next.draw_onwards());
    assert_eq!(game.act(pass_turn(0)), expected);
}

#[test]
fn a_choice_in_the_end_phase_pauses_the_turn_and_the_answer_ends_it() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let scene = EndScene::new(&mut game);

    let mut events = game.act(pass_turn(0));
    assert_eq!(game.state.phase(), Some(&PhaseId::new("end")));
    assert_eq!(game.state.active_player(), p(0));
    assert_eq!(game.state.turn_number(), TurnNumber::new(1));
    assert_eq!(game.state.lasting_effects(), scene.effects);
    assert_eq!(game.legal(), answers(1, &[scene.keeper, scene.imp]));

    events.extend(game.act(answer(1, scene.imp)));
    assert_eq!(game.state.phase(), Some(&PhaseId::new("main")));
    assert_eq!(game.state.active_player(), p(1));
    assert_eq!(game.state.turn_number(), TurnNumber::new(2));
    assert!(game.state.lasting_effects().is_empty());
    assert_eq!(game.value(scene.imp, "tapped"), FieldValue::Bool(true));
    let times = |event: Event| events.iter().filter(|found| **found == event).count();
    assert_eq!(times(reached(0, "own_turn_end")), 1);
    assert_eq!(times(reached(0, "opponents_turn_end")), 1);
    assert_eq!(times(set(scene.keeper, "tapped", false)), 1);
    assert_eq!(times(began_turn(1, 2)), 1);
}

// ---- the end of a battle

#[test]
fn an_end_of_battle_effect_resolves_before_the_battle_effects_end() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let ox = game.character("ember_ox", 0);
    let tender = game.character("spark_tender", 0);
    let beetle = game.character("grave_beetle", 1);
    game.rest(beetle);
    let in_battle = lasting(ox, 0, "battle", 1000, 1);
    game.arrange(vec![began(&in_battle)]);
    let (theirs, mine) = (game.top(1, "don_deck"), game.top(0, "don_deck"));
    let attacking = attack_item(0, ox, beetle, "character_area");
    assert_eq!(
        game.act(attack(0, ox, beetle)),
        declaration(0, ox, attacking.clone())
    );
    // The damage, then the [On K.O.] it woke, then the effect of the end of the battle, and only
    // then the end of what lasted for the battle.
    let mut expected = vec![resolved(attacking)];
    expected.extend(ko_of_rested(beetle, 1));
    expected.extend([
        reached(0, "battle_end"),
        moved(theirs, 1, "don_deck", "cost_area"),
        set(tender, "ability_used", true),
        moved(mine, 0, "don_deck", "cost_area"),
        ended(&in_battle),
        battle(0, "attacking", false),
    ]);
    assert_eq!(game.act(pass(1)), expected);

    // An attack that Fizzles has its end of battle too.
    let mut game = new_game(&ruleset, &decks);
    let ox = game.character("ember_ox", 0);
    let tender = game.character("spark_tender", 0);
    let undertow = game.bring("undertow", 1, "hand");
    game.add_don(1, 2);
    let don = game.zone(1, "cost_area");
    let (mine, leader) = (game.top(0, "don_deck"), game.leader(1));
    let in_battle = lasting(game.leader(0), 0, "battle", 1000, 1);
    game.arrange(vec![began(&in_battle)]);
    game.act(attack(0, ox, leader));
    let events = game.act(counter_event(1, undertow));
    assert_asks(
        &events,
        1,
        &[
            set(don[0], "tapped", true),
            set(don[1], "tapped", true),
            moved(undertow, 1, "hand", "trash"),
            reached(1, "event_card_used"),
            battle(0, "block_step_over", true),
            pushed(event_item(1, undertow)),
        ],
    );
    game.act(answer(1, ox));
    game.act(pass(0));
    assert_eq!(
        game.act(pass(1)),
        [
            fizzled(having_left(
                attack_item(0, ox, leader, "leader_area"),
                "attacker"
            )),
            reached(0, "battle_end"),
            set(tender, "ability_used", true),
            moved(mine, 0, "don_deck", "cost_area"),
            ended(&in_battle),
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]
    );
}

// ---- [On Block] and [On Your Opponent's Attack]

#[test]
fn an_on_block_effect_resolves_after_the_block_took_effect() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let ox = game.character("ember_ox", 0);
    let imp = game.character("pebble_imp", 0);
    let guard = game.character("bramble_guard", 1);
    game.character("quartz_golem", 1);
    let leader = game.leader(1);
    assert_eq!(
        game.act(attack(0, ox, leader)),
        declaration(0, ox, attack_item(0, ox, leader, "leader_area"))
    );
    assert_eq!(
        game.act(block(1, guard)),
        [
            set(guard, "tapped", true),
            battle(0, "block_step_over", true),
            pushed(block_item(1, guard)),
        ]
    );
    let events = game.act(pass(0));
    assert_asks(
        &events,
        1,
        &[resolved(block_item(1, guard)), rebound(guard)],
    );
    assert_eq!(game.legal(), answers(1, &[imp]), "cost 3 or less");
    assert_eq!(
        game.act(answer(1, imp)),
        [answered(1, imp), moved(imp, 0, "character_area", "hand")]
    );
    assert_eq!(
        game.state.stack(),
        [attack_item(0, ox, guard, "character_area")]
    );

    // A Character that did not block has no [On Block].
    let mut game = new_game(&ruleset, &decks);
    let ox = game.character("ember_ox", 0);
    game.character("pebble_imp", 0);
    game.character("bramble_guard", 1);
    let golem = game.character("quartz_golem", 1);
    let leader = game.leader(1);
    game.act(attack(0, ox, leader));
    game.act(block(1, golem));
    assert_eq!(
        game.act(pass(0)),
        [resolved(block_item(1, golem)), rebound(golem)]
    );
    assert!(game.state.pending_decision().is_none());
}

#[test]
fn a_rebind_of_another_param_does_not_wake_a_rebound_matcher() {
    // A block rebinds the target; here the Bramble Guard reacts to a rebind of the attacker.
    let matcher = "on: { rebound: { param: target } }";
    assert_eq!(CATALOG.matches(matcher).count(), 1);
    let catalog = CATALOG.replacen(matcher, "on: { rebound: { param: attacker } }", 1);
    let (ruleset, decks) = loaded_with(RULESET, &catalog);
    let mut game = new_game(&ruleset, &decks);
    let ox = game.character("ember_ox", 0);
    game.character("pebble_imp", 0);
    let guard = game.character("bramble_guard", 1);
    let leader = game.leader(1);
    game.act(attack(0, ox, leader));
    game.act(block(1, guard));
    assert_eq!(
        game.act(pass(0)),
        [resolved(block_item(1, guard)), rebound(guard)]
    );
    assert!(game.state.pending_decision().is_none());
}

#[test]
fn an_on_your_opponents_attack_effect_resolves_after_when_attacking() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let wolf = game.character("raider_wolf", 0);
    let own_owl = game.character("vigil_owl", 0);
    let owl = game.character("vigil_owl", 1);
    let leader = game.leader(1);
    let drawn = game.top(0, "deck");

    let events = game.act(attack(0, wolf, leader));
    let mut expected = declaration(0, wolf, attack_item(0, wolf, leader, "leader_area")).to_vec();
    expected.extend([
        moved(drawn, 0, "deck", "hand"),
        set(owl, "ability_used", true),
    ]);
    assert_asks(&events, 1, &expected);
    assert_eq!(game.legal(), answers(1, &[wolf, own_owl]));
    assert_eq!(
        game.act(answer(1, wolf)),
        [
            answered(1, wolf),
            began(&lasting(wolf, 1, "turn", -1000, 1))
        ]
    );
    assert_eq!(
        game.value(own_owl, "ability_used"),
        FieldValue::Bool(false),
        "its own Player's attack does not wake it"
    );
}

// ---- the use of an Event card

#[test]
fn an_effect_that_reacts_to_an_event_card_resolves_after_the_cards_own_effect() {
    let (ruleset, decks) = fixture();
    // [Main].
    let mut game = new_game(&ruleset, &decks);
    let scholar = game.character("ink_scholar", 0);
    let ledger = game.bring("scouts_ledger", 0, "hand");
    let don = game.zone(0, "cost_area");
    let (first, second) = (game.below_top(0, "deck", 0), game.below_top(0, "deck", 1));
    assert_eq!(
        game.act(declared(0, "use_event_card", &[ledger])),
        [
            set(don[0], "tapped", true),
            moved(ledger, 0, "hand", "trash"),
            reached(0, "event_card_used"),
            moved(first, 0, "deck", "hand"),
            moved(second, 0, "deck", "hand"),
            began(&lasting(scholar, 0, "turn", 1000, 1)),
        ]
    );

    // [Counter].
    let mut game = new_game(&ruleset, &decks);
    let ox = game.character("ember_ox", 0);
    let scholar = game.character("ink_scholar", 1);
    let hymn = game.bring("shield_hymn", 1, "hand");
    game.add_don(1, 1);
    let don = game.zone(1, "cost_area");
    let leader = game.leader(1);
    game.act(attack(0, ox, leader));
    let events = game.act(counter_event(1, hymn));
    assert_asks(
        &events,
        1,
        &[
            set(don[0], "tapped", true),
            moved(hymn, 1, "hand", "trash"),
            reached(1, "event_card_used"),
            battle(0, "block_step_over", true),
            pushed(event_item(1, hymn)),
        ],
    );
    assert_eq!(game.legal(), answers(1, &[leader, scholar]));
    assert_eq!(
        game.act(answer(1, leader)),
        [
            answered(1, leader),
            began(&lasting(leader, 1, "battle", 4000, 1)),
            began(&lasting(scholar, 1, "turn", 1000, 1)),
        ]
    );
}

#[test]
fn a_trigger_that_runs_a_main_effect_is_not_the_use_of_an_event_card() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let ox = game.character("ember_ox", 0);
    game.character("ink_scholar", 1);
    let ledger = game.bring("scouts_ledger", 1, "hand");
    game.arrange(vec![moved(ledger, 1, "hand", "life_area")]);
    let leader = game.leader(1);
    let (first, second) = (game.below_top(1, "deck", 0), game.below_top(1, "deck", 1));
    game.act(attack(0, ox, leader));
    let events = game.act(pass(1));
    assert_asks(
        &events,
        1,
        &[
            resolved(attack_item(0, ox, leader, "leader_area")),
            moved(ledger, 1, "life_area", "damage_area"),
        ],
    );
    assert_eq!(
        game.act(answer(1, ledger)),
        [
            answered(1, ledger),
            moved(ledger, 1, "damage_area", "trigger_area"),
            moved(first, 1, "deck", "hand"),
            moved(second, 1, "deck", "hand"),
            moved(ledger, 1, "trigger_area", "trash"),
            reached(0, "battle_end"),
            battle(0, "attacking", false),
        ]
    );
    assert!(game.state.lasting_effects().is_empty());
}

// ---- a battle ends where a card left

#[test]
fn the_battle_ends_in_the_attack_step_when_the_target_leaves() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let kite = game.character("squall_kite", 0);
    let imp = game.character("pebble_imp", 1);
    game.rest(imp);
    let golem = game.character("quartz_golem", 1);
    game.bring("pebble_imp", 1, "hand");
    let life = game.zone(1, "life_area");
    let attacking = attack_item(0, kite, imp, "character_area");

    let events = game.act(attack(0, kite, imp));
    assert_asks(&events, 0, &declaration(0, kite, attacking.clone()));
    assert_eq!(game.legal(), answers(0, &[imp]), "cost 2 or less");
    assert_eq!(
        game.act(answer(0, imp)),
        [
            answered(0, imp),
            set(imp, "tapped", false),
            moved(imp, 1, "character_area", "hand"),
            fizzled(having_left(attacking, "target")),
            reached(0, "battle_end"),
            battle(0, "attacking", false),
        ]
    );
    game.assert_battle_ended_there(0);
    assert_eq!(game.zone(1, "life_area"), life);
    // The defender has nothing to decide, and no window is open for a `block` of anyone.
    let before = game.state.clone();
    for (action, rejection) in [
        (
            block(1, golem),
            Rejection::NotDecidingPlayer {
                player: p(1),
                deciding: p(0),
            },
        ),
        (
            block(0, golem),
            Rejection::ActionNotInCurrentPhase {
                action: ActionId::new("block"),
            },
        ),
    ] {
        assert_eq!(
            game.ruleset.transition(&game.state, &action),
            Err(rejection)
        );
        assert_eq!(game.state, before, "{action:?} changes nothing");
    }
}

#[test]
fn the_battle_ends_in_the_attack_step_when_the_attacker_leaves() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let ox = game.character("ember_ox", 0);
    game.character("warder", 1);
    game.character("quartz_golem", 1);
    game.bring("pebble_imp", 1, "hand");
    let life = game.zone(1, "life_area");
    let leader = game.leader(1);
    let attacking = attack_item(0, ox, leader, "leader_area");

    let events = game.act(attack(0, ox, leader));
    assert_asks(&events, 1, &declaration(0, ox, attacking.clone()));
    assert_eq!(game.legal(), answers(1, &[ox]));
    assert_eq!(
        game.act(answer(1, ox)),
        [
            answered(1, ox),
            set(ox, "tapped", false),
            moved(ox, 0, "character_area", "hand"),
            fizzled(having_left(attacking, "attacker")),
            reached(0, "battle_end"),
            battle(0, "attacking", false),
        ]
    );
    game.assert_battle_ended_there(0);
    assert_eq!(game.zone(1, "life_area"), life);
}

#[test]
fn the_battle_ends_in_the_block_step_when_the_attacker_leaves() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let stag = game.character("briar_stag", 0);
    let imp = game.character("pebble_imp", 1);
    game.rest(imp);
    let guard = game.character("bramble_guard", 1);
    game.act(attack(0, stag, imp));
    game.act(block(1, guard));
    let events = game.act(pass(0));
    assert_asks(
        &events,
        1,
        &[resolved(block_item(1, guard)), rebound(guard)],
    );
    assert_eq!(game.legal(), answers(1, &[stag]));
    assert_eq!(
        game.act(answer(1, stag)),
        [
            answered(1, stag),
            set(stag, "tapped", false),
            moved(stag, 0, "character_area", "hand"),
            fizzled(having_left(
                attack_item(0, stag, guard, "character_area"),
                "attacker"
            )),
            reached(0, "battle_end"),
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]
    );
    game.assert_battle_ended_there(0);
    assert_eq!(game.value(imp, "tapped"), FieldValue::Bool(true));
    assert!(game.zone(1, "character_area").contains(&imp));
}

/// Seat 0's Ember Ox attacks a rested Pebble Imp of seat 1, whose Fickle Guard blocks: its [On
/// Block] waits for its Card Choice.
fn fickle_block(game: &mut Game<'_>) -> [CardInstanceId; 3] {
    let ox = game.character("ember_ox", 0);
    let imp = game.character("pebble_imp", 1);
    game.rest(imp);
    let guard = game.character("fickle_guard", 1);
    game.act(attack(0, ox, imp));
    game.act(block(1, guard));
    let events = game.act(pass(0));
    assert_asks(
        &events,
        1,
        &[resolved(block_item(1, guard)), rebound(guard)],
    );
    assert_eq!(game.legal(), answers(1, &[imp, guard]));
    [ox, imp, guard]
}

#[test]
fn the_battle_ends_in_the_block_step_when_the_blocker_leaves() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let [ox, imp, guard] = fickle_block(&mut game);
    assert_eq!(
        game.act(answer(1, guard)),
        [
            answered(1, guard),
            set(guard, "tapped", false),
            moved(guard, 1, "character_area", "hand"),
            fizzled(having_left(
                attack_item(0, ox, guard, "character_area"),
                "target"
            )),
            reached(0, "battle_end"),
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]
    );
    game.assert_battle_ended_there(0);
    assert_eq!(game.value(imp, "tapped"), FieldValue::Bool(true));
    assert_eq!(game.zone(1, "character_area"), [imp]);
}

#[test]
fn a_first_target_that_leaves_in_the_block_step_does_not_end_the_battle() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let [ox, imp, guard] = fickle_block(&mut game);
    assert_eq!(
        game.act(answer(1, imp)),
        [
            answered(1, imp),
            set(imp, "tapped", false),
            moved(imp, 1, "character_area", "hand"),
        ]
    );
    let attacking = attack_item(0, ox, guard, "character_area");
    assert_eq!(game.state.stack(), std::slice::from_ref(&attacking));
    let mut expected = vec![resolved(attacking)];
    expected.extend(ko_of_rested(guard, 1));
    expected.extend([
        reached(0, "battle_end"),
        battle(0, "block_step_over", false),
        battle(0, "attacking", false),
    ]);
    assert_eq!(game.act(pass(1)), expected);
}

#[test]
fn an_attacker_that_leaves_in_the_counter_step_still_waits_for_the_pass() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let ox = game.character("ember_ox", 0);
    let undertow = game.bring("undertow", 1, "hand");
    let imp = game.bring("pebble_imp", 1, "hand");
    game.add_don(1, 2);
    let leader = game.leader(1);
    let attacking = having_left(attack_item(0, ox, leader, "leader_area"), "attacker");
    game.act(attack(0, ox, leader));
    game.act(counter_event(1, undertow));
    assert_eq!(
        game.act(answer(1, ox)),
        [
            answered(1, ox),
            set(ox, "tapped", false),
            moved(ox, 0, "character_area", "hand"),
        ]
    );
    assert_eq!(game.act(pass(0)), [resolved(event_item(1, undertow))]);
    assert_eq!(game.state.stack(), std::slice::from_ref(&attacking));
    assert!(game
        .legal()
        .contains(&declared(1, "counter", &[imp, leader])));
    assert_eq!(
        game.act(pass(1)),
        [
            fizzled(attacking),
            reached(0, "battle_end"),
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]
    );
}

// ---- [Opponent's Turn] and conditions

#[test]
fn an_opponents_turn_effect_counts_when_its_card_is_attacked() {
    let (ruleset, decks) = fixture();
    // Attacked, the Tortoise has 3000 and 2000.
    let mut game = new_game(&ruleset, &decks);
    let tortoise = game.character("bulwark_tortoise", 1);
    game.rest(tortoise);
    let newt = game.character("lantern_newt", 0);
    let lynx = game.character("mist_lynx", 0);
    game.act(attack(0, newt, tortoise));
    assert_eq!(
        game.act(pass(1)),
        [
            resolved(attack_item(0, newt, tortoise, "character_area")),
            reached(0, "battle_end"),
            battle(0, "attacking", false),
        ],
        "4000 is too little"
    );
    game.act(attack(0, lynx, tortoise));
    let mut expected = vec![resolved(attack_item(0, lynx, tortoise, "character_area"))];
    expected.extend(ko_of_rested(tortoise, 1));
    expected.extend([reached(0, "battle_end"), battle(0, "attacking", false)]);
    assert_eq!(game.act(pass(1)), expected, "5000 is enough");

    // On its owner's Turn it attacks with 3000.
    let mut game = new_game(&ruleset, &decks);
    let first = game.character("bulwark_tortoise", 1);
    let second = game.character("bulwark_tortoise", 1);
    let newt = game.character("lantern_newt", 0);
    let heron = game.character("reed_heron", 0);
    game.rest(newt);
    game.rest(heron);
    game.act(pass_turn(0));
    game.act(attack(1, first, newt));
    assert_eq!(
        game.act(pass(0)),
        [
            resolved(attack_item(1, first, newt, "character_area")),
            reached(1, "battle_end"),
            battle(1, "attacking", false),
        ],
        "3000 does not reach 4000"
    );
    game.act(attack(1, second, heron));
    let mut expected = vec![resolved(attack_item(1, second, heron, "character_area"))];
    expected.extend(ko_of_rested(heron, 0));
    expected.extend([reached(1, "battle_end"), battle(1, "attacking", false)]);
    assert_eq!(game.act(pass(0)), expected, "3000 reaches 3000");
}

#[test]
fn every_condition_of_an_effect_must_hold() {
    let (ruleset, decks) = fixture();
    // The Vigil Owl: once per Turn, and only with 4 cards or fewer in Hand.
    for (used, held, fires) in [(true, 4, false), (false, 5, false), (false, 4, true)] {
        let mut game = new_game(&ruleset, &decks);
        let ox = game.character("ember_ox", 0);
        let owl = game.character("vigil_owl", 1);
        game.arrange(vec![set(owl, "ability_used", used)]);
        for _ in 0..held {
            game.bring("pebble_imp", 1, "hand");
        }
        let leader = game.leader(1);
        let events = game.act(attack(0, ox, leader));
        let mut expected = declaration(0, ox, attack_item(0, ox, leader, "leader_area")).to_vec();
        if fires {
            expected.push(set(owl, "ability_used", true));
            assert_asks(&events, 1, &expected);
        } else {
            assert_eq!(events, expected, "used: {used}, held: {held}");
        }
    }
}

#[test]
fn a_once_per_turn_effect_used_in_the_opponents_turn_is_available_in_the_next_turn() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let tender = game.character("spark_tender", 1);
    let theirs = game.character("pebble_imp", 1);
    let first = game.character("pebble_imp", 0);
    let second = game.character("pebble_imp", 0);
    let (my_leader, their_leader) = (game.leader(0), game.leader(1));
    // A battle of `seat`'s `attacker` on the other Leader, which it does not reach; `fired` is the
    // DON!! card the Spark Tender takes, if its effect fires.
    let fight = |game: &mut Game<'_>,
                 seat: u32,
                 attacker: CardInstanceId,
                 leader: CardInstanceId,
                 fired: Option<CardInstanceId>| {
        game.act(attack(seat, attacker, leader));
        let mut expected = vec![
            resolved(attack_item(seat, attacker, leader, "leader_area")),
            reached(seat, "battle_end"),
        ];
        if let Some(don) = fired {
            expected.extend([
                set(tender, "ability_used", true),
                moved(don, 1, "don_deck", "cost_area"),
            ]);
        }
        expected.push(battle(seat, "attacking", false));
        assert_eq!(game.act(pass(1 - seat)), expected);
    };

    // Seat 0's Turn: used, and not again.
    let don = game.top(1, "don_deck");
    fight(&mut game, 0, first, their_leader, Some(don));
    fight(&mut game, 0, second, their_leader, None);
    let next = NextTurn::of(&game);
    let mut expected = vec![
        began_phase("end"),
        reached(0, "own_turn_end"),
        reached(0, "opponents_turn_end"),
        set(tender, "ability_used", false),
        began_turn(1, 2),
        began_phase("refresh"),
        reached(1, "turn_start"),
    ];
    expected.extend(next.draw_onwards());
    assert_eq!(game.act(pass_turn(0)), expected);

    // Seat 1's Turn.
    let don = game.top(1, "don_deck");
    fight(&mut game, 1, theirs, my_leader, Some(don));
    let events = game.act(pass_turn(1));
    assert!(events.contains(&set(tender, "ability_used", false)));

    // Seat 0's Turn again.
    let don = game.top(1, "don_deck");
    fight(&mut game, 0, first, their_leader, Some(don));
}

#[test]
fn a_once_per_turn_effect_with_nothing_to_choose_has_used_its_turn() {
    let (ruleset, decks) = fixture();
    let mut game = new_game(&ruleset, &decks);
    let owl = game.character("vigil_owl", 1);
    let targets = [
        game.character("pebble_imp", 1),
        game.character("pebble_imp", 1),
    ];
    for card in targets {
        game.rest(card);
    }
    // Seat 0 has no Character, so its Leader attacks and the Vigil Owl has nothing to choose.
    let leader = game.leader(0);
    let attacking = |target| {
        item(
            0,
            "attack",
            vec![
                bound("attacker", leader, "leader_area"),
                bound("target", target, "character_area"),
            ],
        )
    };

    let mut expected = declaration(0, leader, attacking(targets[0])).to_vec();
    expected.push(set(owl, "ability_used", true));
    assert_eq!(game.act(attack(0, leader, targets[0])), expected);
    assert!(game.state.pending_decision().is_none());
    game.act(pass(1));

    // A second attack of the Turn does not wake it.
    game.arrange(vec![set(leader, "tapped", false)]);
    game.character("pebble_imp", 0);
    assert_eq!(
        game.act(attack(0, leader, targets[1])),
        declaration(0, leader, attacking(targets[1]))
    );
    assert_eq!(game.value(owl, "ability_used"), FieldValue::Bool(true));
}

// ---- a lost effect

#[test]
fn an_automatic_effect_is_lost_when_its_card_leaves_before_it_resolves() {
    // The Snatcher's [When Attacking] is the Active Player's, so it resolves first and returns the
    // Vigil Owl, whose [On Your Opponent's Attack] waits.
    let scene = |ruleset: &DeclarativeRuleset, decks: &[DeckList]| {
        let mut game = new_game(ruleset, decks);
        let snatcher = game.character("snatcher", 0);
        let owl = game.character("vigil_owl", 1);
        let leader = game.leader(1);
        let attacking = attack_item(0, snatcher, leader, "leader_area");
        let events = game.act(attack(0, snatcher, leader));
        assert_asks(&events, 0, &declaration(0, snatcher, attacking));
        assert_eq!(game.legal(), answers(0, &[owl]));
        let events = game.act(answer(0, owl));
        (snatcher, owl, events, game.legal())
    };
    let (ruleset, decks) = fixture();
    let (_, owl, events, _) = scene(&ruleset, &decks);
    assert_eq!(
        events,
        [answered(0, owl), moved(owl, 1, "character_area", "hand")]
    );

    // Without `lost_when_moved` the queued effect still fires.
    assert_eq!(RULESET.matches("lost_when_moved: true").count(), 1);
    let (kept, decks_of_kept) =
        loaded(&RULESET.replacen("lost_when_moved: true", "lost_when_moved: false", 1));
    let (snatcher, owl, events, legal) = scene(&kept, &decks_of_kept);
    assert_asks(
        &events,
        1,
        &[
            answered(0, owl),
            moved(owl, 1, "character_area", "hand"),
            set(owl, "ability_used", true),
        ],
    );
    assert_eq!(legal, answers(1, &[snatcher]));

    // [On K.O.] is woken by the move itself and still fires.
    let mut game = new_game(&ruleset, &decks);
    let ox = game.character("ember_ox", 0);
    let beetle = game.character("grave_beetle", 1);
    game.rest(beetle);
    let don = game.top(1, "don_deck");
    game.act(attack(0, ox, beetle));
    assert!(game
        .act(pass(1))
        .contains(&moved(don, 1, "don_deck", "cost_area")));
}

// ---- the catalog

/// The real ruleset and catalog.
fn real() -> DeclarativeRuleset {
    let definition = load_ruleset_definition(RULESET).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    DeclarativeRuleset::new(definition, catalog)
}

#[test]
fn every_move_that_wakes_an_effect_ends_in_an_open_area() {
    let ruleset = real();
    let mut seen = 0;
    for card in ruleset.catalog().cards() {
        for effect in card.effects() {
            let CardEffect::Triggered(triggered) = effect else {
                continue;
            };
            let to = match triggered.matcher() {
                TriggerMatcher::Enter(to) | TriggerMatcher::Moved { to, .. } => to,
                _ => continue,
            };
            let area = ruleset
                .definition()
                .zone(to)
                .unwrap_or_else(|| panic!("{:?}: the zone {to:?}", card.id()));
            assert_eq!(area.visibility(), Visibility::Public, "{:?}", card.id());
            seen += 1;
        }
    }
    assert!(seen > 0, "the catalog has effects that a move wakes");
}

#[test]
fn the_catalog_has_a_card_for_each_moment_and_condition() {
    let ruleset = real();
    assert_eq!(
        ruleset.definition().moments(),
        [
            "turn_start",
            "main_start",
            "own_turn_end",
            "opponents_turn_end",
            "battle_end",
            "event_card_used",
        ]
        .map(MomentId::new)
    );
    let card = |id: &str| {
        ruleset
            .catalog()
            .cards()
            .iter()
            .find(|card| card.id().as_str() == id)
            .unwrap_or_else(|| panic!("the catalog has `{id}`"))
    };
    let matchers = |id: &str| -> Vec<TriggerMatcher> {
        card(id)
            .effects()
            .iter()
            .filter_map(|effect| match effect {
                CardEffect::Triggered(triggered) => Some(triggered.matcher().clone()),
                _ => None,
            })
            .collect()
    };
    let moment = |id: &str, player| TriggerMatcher::Moment {
        moment: MomentId::new(id),
        player,
    };
    let own = Some(RelativePlayer::Controller);
    for (id, expected) in [
        ("dawn_cantor", moment("turn_start", own)),
        ("forge_adept", moment("main_start", own)),
        ("hearth_keeper", moment("own_turn_end", own)),
        (
            "dusk_reaper",
            moment("opponents_turn_end", Some(RelativePlayer::Opponent)),
        ),
        ("spark_tender", moment("battle_end", None)),
        ("ink_scholar", moment("event_card_used", own)),
        (
            "bramble_guard",
            TriggerMatcher::Rebound {
                param: ParamName::new("target"),
            },
        ),
        (
            "vigil_owl",
            TriggerMatcher::PushedBy {
                action: ActionId::new("attack"),
                by: RelativePlayer::Opponent,
            },
        ),
        (
            "squall_kite",
            TriggerMatcher::Pushed {
                action: ActionId::new("attack"),
                param: ParamName::new("attacker"),
            },
        ),
    ] {
        assert_eq!(matchers(id), [expected], "{id}");
    }
    // [Opponent's Turn].
    let not_own_turn = Expression::Eq(
        Box::new(Expression::OwnTurn),
        Box::new(Expression::Literal(FieldValue::Bool(false))),
    );
    assert!(
        matches!(
            card("bulwark_tortoise").effects(),
            [CardEffect::Continuous(effect)] if *effect.condition() == not_own_turn
        ),
        "{:?}",
        card("bulwark_tortoise").effects()
    );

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
    let mut per_deck = [0, 0];
    for (id, cost, power, blocker) in [
        ("bramble_guard", 4, 4000, true),
        ("squall_kite", 4, 4000, false),
        ("vigil_owl", 3, 3000, false),
        ("hearth_keeper", 3, 3000, true),
        ("dusk_reaper", 4, 5000, false),
        ("dawn_cantor", 2, 2000, false),
        ("forge_adept", 3, 4000, false),
        ("bulwark_tortoise", 3, 3000, false),
        ("spark_tender", 2, 2000, false),
        ("ink_scholar", 2, 3000, false),
    ] {
        let field = |name: &str| card(id).field(&FieldName::new(name)).cloned();
        let counter = match cost {
            1 | 2 => 2000,
            3 | 4 => 1000,
            _ => 0,
        };
        assert_eq!(field("cost"), Some(FieldValue::Int(cost)), "{id}");
        assert_eq!(field("power"), Some(FieldValue::Int(power)), "{id}");
        assert_eq!(field("counter"), Some(FieldValue::Int(counter)), "{id}");
        assert_eq!(field("blocker"), Some(FieldValue::Bool(blocker)), "{id}");
        let held = [copies(&decks[0], id), copies(&decks[1], id)];
        assert!(held == [2, 0] || held == [0, 2], "{id}: {held:?}");
        per_deck[usize::from(held[1] == 2)] += 1;
    }
    assert_eq!(per_deck, [5, 5]);
}

#[test]
fn no_leader_of_the_catalog_has_an_effect_at_the_start_of_a_turn_or_main_phase() {
    let ruleset = real();
    let at_a_start = [MomentId::new("turn_start"), MomentId::new("main_start")];
    let mut leaders = 0;
    for card in ruleset.catalog().cards() {
        if card.card_type().as_str() != "leader" {
            continue;
        }
        leaders += 1;
        for effect in card.effects() {
            let CardEffect::Triggered(triggered) = effect else {
                continue;
            };
            let starts = match triggered.matcher() {
                TriggerMatcher::TurnStart => true,
                TriggerMatcher::Moment { moment, .. } => at_a_start.contains(moment),
                _ => false,
            };
            assert!(!starts, "{:?} would not wake in Turn 1", card.id());
        }
    }
    assert!(leaders > 0);
}
