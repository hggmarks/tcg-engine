//! Acceptance tests for ticket [67] (#170, ADR-0076): the Main Phase activated abilities of the
//! Leader Ruleset (`rulesets/leader-ruleset/`), in the terms of ADR-0081. In the Main Phase the
//! Active Player uses an [Activate: Main] ability of their Leader or of a Character of theirs in the
//! Character area, outside any window and with the Stack empty: a Phase Activate. It pays its cost
//! and resolves at once, nothing goes on the Stack. Once per Turn is the ruleset's own: the instance
//! state `ability_used`, the ability's `if` on it, the first step of its `do` that sets it, and the
//! End Phase that clears it.
//!
//! The tests load the real ruleset with the real catalog plus test-only cards appended to its text
//! (`TEST_CARDS`), both seats playing a 50-card main deck of the real new Characters and test ones
//! (the ruleset text edited to allow 50 copies). A scene is arranged by applying Events to the
//! GameState, as an arrangement is not a transition and wakes no trigger: the hands are put back in
//! the deck and each test brings the cards it needs into the zones it needs. Turn 1, seat 0 acts, in
//! the Main Phase, with one active DON!! card.
//!
//! The Event Traces are asserted whole, as literals read off the rules of the ticket. A rejected
//! Action is asserted with its exact Rejection, and that the whole GameState is the pre-call clone.

#[path = "common/liveness.rs"]
mod liveness;
#[path = "common/opening.rs"]
mod opening;

use opening::keep_opening_hands;
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Answer, Argument, CardInstanceId, DeclarativeRuleset, Event, GameState, Loss,
    LossReason, Rejection,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, FieldValue, ParamName, PhaseId, PlayerStateId,
    StateName, WinConditionId, WindowId, ZoneId,
};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition, LoadError};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");

/// The line of the Main phase of the real ruleset that allows abilities, with the comment and the
/// Moment that follow it.
const MAIN_WITH_ABILITIES: &str =
    "      abilities: true\n      # The effects of the start of the Main Phase";
const MAIN_WITHOUT_ABILITIES: &str = "      # The effects of the start of the Main Phase";

/// The cards only these tests need, appended to the real catalog.
///
/// - `martyr_imp`: a Character whose ability costs moving itself to the trash and draws a card, and
///   whose trigger takes a DON!! card when it moves from the Character area to the trash.
/// - `echo_imp`: a Character whose ability has an ability param (it binds from the item below, which
///   a Phase Activate never has), an `if` on its own `tapped`, and a cost no Player can pay.
const TEST_CARDS: &str = "
  - { id: martyr_imp, type: character, fields: { name: \"Martyr Imp\", cost: 1, power: 1000, counter: 0, blocker: false, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }, effects: [ { activated: { cost: [ { move: { card: { ref: self }, to: trash } } ], do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ] } }, { on: { moved: { from: character_area, to: trash } }, do: [ { draw: { player: controller, from: don_deck, to: cost_area, count: 1 } } ] } ] }
  - { id: echo_imp, type: character, fields: { name: \"Echo Imp\", cost: 1, power: 1000, counter: 0, blocker: false, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }, effects: [ { activated: { if: { eq: [ { ref: self.tapped }, false ] }, params: [ { name: shadow, from_item_below: attacker } ], cost: [ { tap: { zone: cost_area, count: 50 } } ], do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ] } } ] }
";

/// How many of each Character a main deck holds: 50 cards in all.
const DECK_COUNTS: [(&str, u32); 8] = [
    ("tinker_mole", 4),
    ("rune_scribe", 4),
    ("echo_imp", 4),
    ("martyr_imp", 2),
    ("ash_viper", 4),
    ("mist_lynx", 4),
    ("pebble_imp", 13),
    ("dusk_moth", 15),
];

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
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

fn give_don(seat: u32, don: CardInstanceId, host: CardInstanceId) -> Action {
    declared(seat, "give_don", &[don, host])
}

fn attack(seat: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    declared(seat, "attack", &[attacker, target])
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

fn state_became(card: CardInstanceId, state: &str, value: FieldValue) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new(state),
        value,
    }
}

fn tapped(card: CardInstanceId) -> Event {
    state_became(card, "tapped", FieldValue::Bool(true))
}

fn moved(card: CardInstanceId, seat: u32, from: &str, to: &str) -> Event {
    Event::CardMoved {
        card,
        player: p(seat),
        from: zone(from),
        to: zone(to),
    }
}

/// The text of the Leader Ruleset with 50 copies allowed in a main deck, and with `abilities: true`
/// in its Main phase when asked.
fn ruleset_text(main_abilities: bool) -> String {
    let text = edit(
        RULESET,
        "size: 50, max_copies: 4",
        "size: 50, max_copies: 50",
    );
    if main_abilities {
        text
    } else {
        edit(&text, MAIN_WITH_ABILITIES, MAIN_WITHOUT_ABILITIES)
    }
}

/// The real Leader Ruleset with the test cards in its catalog, and a legal Deck List per seat: the
/// given Leader, the 50-card test main deck and the 10 DON!! cards.
fn fixture(leaders: [&str; 2], main_abilities: bool) -> (DeclarativeRuleset, Vec<DeckList>) {
    let definition =
        load_ruleset_definition(&ruleset_text(main_abilities)).expect("the Leader Ruleset loads");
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

/// Keeper Odran for seat 0 (a once-per-Turn ability) and Oracle Brisel, who has none, for seat 1.
const ODRAN_AND_BRISEL: [&str; 2] = ["keeper_odran", "oracle_brisel"];

/// A Game in progress: its GameState and every Event since the Empty GameState. It is `Clone`, so a
/// test can branch from one position.
#[derive(Clone)]
struct Game<'a> {
    ruleset: &'a DeclarativeRuleset,
    state: GameState,
}

impl<'a> Game<'a> {
    /// Turn 1, seat 0 in Main, both hands back in their decks; `first_turns_over` says whether both
    /// Players' first Turns are already over (an arrangement: no Player attacks before it is).
    fn new(ruleset: &'a DeclarativeRuleset, decks: &[DeckList], first_turns_over: bool) -> Self {
        let creation = ruleset
            .create_game(decks, Seed(1))
            .expect("the decks create a game");
        let mut game = Game {
            ruleset,
            state: keep_opening_hands(ruleset, &creation.opening).0,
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
        assert_eq!(game.phase(), Some("main"));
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
            let card = self.top(seat, "don_deck");
            self.arrange(vec![moved(card, seat, "don_deck", "cost_area")]);
        }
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
        self.state = transition.state;
        events
    }

    /// Asserts the exact Rejection of `action`, and that the GameState is what it was.
    fn assert_rejected(&self, action: &Action, expected: Rejection) {
        let before = self.state.clone();
        assert_eq!(
            self.ruleset.transition(&self.state, action),
            Err(expected),
            "{action:?}"
        );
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

    fn phase(&self) -> Option<&str> {
        self.state.phase().map(|phase| phase.as_str())
    }

    /// The value of the instance state `name` of `card`.
    fn value_of(&self, card: CardInstanceId, name: &str) -> FieldValue {
        self.state
            .card(card)
            .and_then(|instance| instance.state_value(&StateName::new(name)))
            .cloned()
            .unwrap_or_else(|| panic!("{card:?} has the state `{name}`"))
    }
}

fn not_in_zone(card: CardInstanceId, in_zone: &str) -> Rejection {
    Rejection::CardNotInZone {
        param: ParamName::new("self"),
        card,
        zone: zone(in_zone),
    }
}

// ---- use in the Main Phase: from the Leader area and from the Character area

#[test]
fn a_phase_activate_of_the_leader_pays_its_cost_and_resolves_at_once() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    game.add_don(0, 1);
    let don = game.zone(0, "cost_area");
    assert_eq!(don.len(), 2);
    let odran = game.leader(0);
    let drawn = game.top(0, "deck");

    // The cost rests 2 DON!! cards, the `do` marks the ability used and draws one card for its
    // controller. No `ItemPushed` and no `ItemResolved`: nothing went on the Stack.
    assert_eq!(
        game.act(activate(0, odran, 0)),
        vec![
            tapped(don[0]),
            tapped(don[1]),
            state_became(odran, "ability_used", FieldValue::Bool(true)),
            moved(drawn, 0, "deck", "hand"),
        ]
    );
    assert!(game.state.stack().is_empty());
    assert_eq!(game.state.priority(), None);
    assert_eq!(game.state.active_player(), p(0));
    assert_eq!(game.phase(), Some("main"));
    assert!(game.zone(0, "hand").contains(&drawn));
}

#[test]
fn a_phase_activate_of_a_character_resolves_at_once() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    let mole = game.bring("tinker_mole", 0, "character_area");
    let from_don_deck = game.top(0, "don_deck");

    // The mole rests itself (its cost) and its controller moves the top card of the DON!! deck to the
    // cost area. It has no once-per-Turn state: resting limits it.
    assert_eq!(
        game.act(activate(0, mole, 0)),
        vec![
            tapped(mole),
            moved(from_don_deck, 0, "don_deck", "cost_area")
        ]
    );
    assert!(game.state.stack().is_empty());
    assert_eq!(game.phase(), Some("main"));
    assert!(game.zone(0, "cost_area").contains(&from_don_deck));
}

// ---- rejections: outside the Main Phase, the other Player, another zone, an unpaid cost, a second use

#[test]
fn a_phase_activate_outside_main_is_rejected() {
    // Main allows abilities, the other phases of the same ruleset do not: the same Activate that
    // Main accepts is refused once the Game is in `end`, with the GameState unchanged.
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    game.add_don(0, 1);
    let odran = game.leader(0);
    assert!(ruleset
        .transition(&game.state, &activate(0, odran, 0))
        .is_ok());
    game.arrange(vec![Event::PhaseBegan {
        phase: PhaseId::new("end"),
    }]);
    assert_eq!(game.phase(), Some("end"));
    game.assert_rejected(&activate(0, odran, 0), Rejection::ActivateWithoutWindow);
}

#[test]
fn a_phase_activate_in_the_battle_window_is_rejected() {
    let (ruleset, decks) = fixture(["marshal_veyra", "keeper_odran"], true);
    let mut game = Game::new(&ruleset, &decks, true);
    let (veyra, odran) = (game.leader(0), game.leader(1));
    game.act(attack(0, veyra, odran));
    // The window `battle` is open and seat 1 holds Priority: the window has no `abilities`.
    assert_eq!(game.state.priority(), Some(p(1)));
    game.assert_rejected(
        &activate(1, odran, 0),
        Rejection::AbilitiesNotInWindow {
            window: WindowId::new("battle"),
        },
    );
}

#[test]
fn a_phase_activate_in_an_action_phase_without_abilities_is_rejected() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, false);
    let mut game = Game::new(&ruleset, &decks, false);
    let odran = game.leader(0);
    game.add_don(0, 1);
    game.assert_rejected(&activate(0, odran, 0), Rejection::ActivateWithoutWindow);
    // No Activate is listed either: only the Declared Actions of Main.
    assert!(game
        .legal()
        .iter()
        .all(|action| matches!(action, Action::Declared { .. })));
}

#[test]
fn a_phase_activate_by_the_other_player_is_rejected() {
    let (ruleset, decks) = fixture(["keeper_odran", "keeper_odran"], true);
    let mut game = Game::new(&ruleset, &decks, false);
    game.add_don(1, 2);
    let rejection = Rejection::NotDecidingPlayer {
        player: p(1),
        deciding: p(0),
    };
    // Seat 1's own Leader with its cost payable, and seat 0's Leader: in seat 0's Turn, seat 1
    // does not decide.
    game.assert_rejected(&activate(1, game.leader(1), 0), rejection.clone());
    game.assert_rejected(&activate(1, game.leader(0), 0), rejection);
}

#[test]
fn a_phase_activate_from_the_hand_is_rejected() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    let mole = game.bring("tinker_mole", 0, "hand");
    // The first Active Zone declared is named.
    game.assert_rejected(&activate(0, mole, 0), not_in_zone(mole, "leader_area"));
}

#[test]
fn a_phase_activate_with_an_unpaid_cost_is_rejected() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    let odran = game.leader(0);
    // Turn 1 has 1 DON!! card, and the cost rests 2.
    game.assert_rejected(
        &activate(0, odran, 0),
        Rejection::NotEnoughUntappedCards {
            zone: zone("cost_area"),
            required: 2,
            available: 1,
        },
    );
    // A Character that rests itself, already rested.
    let mole = game.bring("tinker_mole", 0, "character_area");
    game.tap(mole);
    game.assert_rejected(
        &activate(0, mole, 0),
        Rejection::CardAlreadyTapped { card: mole },
    );
}

#[test]
fn a_once_per_turn_ability_used_twice_in_a_turn_is_rejected() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    game.add_don(0, 3);
    let odran = game.leader(0);
    let scribe = game.bring("rune_scribe", 0, "character_area");

    game.act(activate(0, odran, 0));
    game.assert_rejected(
        &activate(0, odran, 0),
        Rejection::AbilityConditionNotMet {
            card: odran,
            ability: 0,
        },
    );
    // A Character's ability reads the same state.
    game.act(activate(0, scribe, 0));
    game.assert_rejected(
        &activate(0, scribe, 0),
        Rejection::AbilityConditionNotMet {
            card: scribe,
            ability: 0,
        },
    );
}

#[test]
fn once_per_turn_is_counted_for_each_card() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    game.add_don(0, 1);
    let first = game.bring("rune_scribe", 0, "character_area");
    let second = game.bring("rune_scribe", 0, "character_area");
    assert_ne!(first, second);

    // The use of the first copy is no use of the second, which pays and resolves in the same Turn.
    game.act(activate(0, first, 0));
    assert_eq!(
        game.value_of(second, "ability_used"),
        FieldValue::Bool(false)
    );
    game.act(activate(0, second, 0));
    for card in [first, second] {
        game.assert_rejected(
            &activate(0, card, 0),
            Rejection::AbilityConditionNotMet { card, ability: 0 },
        );
    }
}

#[test]
fn a_once_per_turn_ability_is_usable_again_on_its_controllers_next_turn() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    game.add_don(0, 2);
    let odran = game.leader(0);
    let scribe = game.bring("rune_scribe", 0, "character_area");
    game.act(activate(0, odran, 0));
    game.act(activate(0, scribe, 0));
    assert_eq!(game.value_of(odran, "ability_used"), FieldValue::Bool(true));
    assert_eq!(
        game.value_of(scribe, "ability_used"),
        FieldValue::Bool(true)
    );

    // The End Phase of seat 0's Turn clears both: the Leader's and the Character's.
    game.act(pass_turn(0));
    assert_eq!(game.state.active_player(), p(1));
    assert_eq!(
        game.value_of(odran, "ability_used"),
        FieldValue::Bool(false)
    );
    assert_eq!(
        game.value_of(scribe, "ability_used"),
        FieldValue::Bool(false)
    );
    game.act(pass_turn(1));

    // Turn 3, seat 0 again: both abilities are accepted.
    assert_eq!(game.state.active_player(), p(0));
    let drawn = game.top(0, "deck");
    let events = game.act(activate(0, odran, 0));
    assert!(events.contains(&state_became(odran, "ability_used", FieldValue::Bool(true))));
    assert!(events.contains(&moved(drawn, 0, "deck", "hand")));
    game.act(activate(0, scribe, 0));
}

// ---- a card's behavior

#[test]
fn a_rune_scribe_untaps_itself_and_may_attack_again() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, true);
    let scribe = game.bring("rune_scribe", 0, "character_area");
    let target = game.leader(1);
    let don = game.top(0, "cost_area");

    // The first attack rests the scribe, and the defender's Pass resolves it.
    game.act(attack(0, scribe, target));
    game.act(pass(1));
    assert_eq!(game.value_of(scribe, "tapped"), FieldValue::Bool(true));
    assert!(!game.legal().contains(&attack(0, scribe, target)));

    // The ability rests 1 DON!! card, marks itself used and sets the scribe active.
    assert_eq!(
        game.act(activate(0, scribe, 0)),
        vec![
            tapped(don),
            state_became(scribe, "ability_used", FieldValue::Bool(true)),
            state_became(scribe, "tapped", FieldValue::Bool(false)),
        ]
    );
    // The scribe attacks a second time.
    assert!(game.legal().contains(&attack(0, scribe, target)));
    game.act(attack(0, scribe, target));
    assert_eq!(game.value_of(scribe, "tapped"), FieldValue::Bool(true));
}

// ---- the Legal Actions

#[test]
fn the_legal_actions_of_main_list_the_phase_activates_after_the_declared_actions() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    game.add_don(0, 1);
    let mut don = game.zone(0, "cost_area");
    don.sort();
    let odran = game.leader(0);
    let mole = game.bring("tinker_mole", 0, "character_area");
    assert!(odran < mole);
    // The card Odran draws is a known one: a `dusk_moth`, cost 1, put on top of the Deck.
    let moth = game.bring("dusk_moth", 0, "hand");
    game.arrange(vec![moved(moth, 0, "hand", "deck")]);
    assert_eq!(game.top(0, "deck"), moth);

    // The hand is empty and no attack is listed on a first Turn: the Declared Actions are the DON!!
    // cards given (DON!! cards and hosts in ascending Card Instance Id) and the Pass Turn; then the
    // Activates, ascending Card Instance Id.
    let gives: Vec<Action> = don
        .iter()
        .flat_map(|&card| [give_don(0, card, odran), give_don(0, card, mole)])
        .collect();
    let declared_actions: Vec<Action> = gives.iter().cloned().chain([pass_turn(0)]).collect();
    let with_activates = |activates: Vec<Action>| -> Vec<Action> {
        declared_actions.iter().cloned().chain(activates).collect()
    };
    assert_eq!(
        game.legal(),
        with_activates(vec![activate(0, odran, 0), activate(0, mole, 0)])
    );

    // A used once-per-Turn ability is not listed: Odran rested both DON!! cards, so no card to give
    // is either.
    game.act(activate(0, odran, 0));
    assert_eq!(
        game.legal(),
        vec![pass_turn(0), activate(0, mole, 0)],
        "Odran's ability is used, and no DON!! card is active"
    );

    // A rested Character's ability is not listed; the DON!! card it moved is active, so the
    // `dusk_moth` in the hand can be played and the DON!! card can be given.
    game.act(activate(0, mole, 0));
    let moved_don = game.top(0, "cost_area");
    assert_eq!(
        game.legal(),
        vec![
            play(0, moth),
            give_don(0, moved_don, odran),
            give_don(0, moved_don, mole),
            pass_turn(0)
        ]
    );
}

// ---- load errors

fn definition_error(text: &str) -> DefinitionError {
    match load_ruleset_definition(text) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

fn phase_abilities(phase: &str) -> DefinitionPath {
    DefinitionPath::root()
        .key("turn")
        .key("phases")
        .id(phase)
        .key("abilities")
}

#[test]
fn abilities_on_an_automatic_phase_is_a_load_error() {
    let text = edit(
        RULESET,
        "    - id: refresh\n      automatic:",
        "    - id: refresh\n      abilities: true\n      automatic:",
    );
    assert_eq!(
        definition_error(&text),
        DefinitionError {
            path: phase_abilities("refresh"),
            kind: DefinitionErrorKind::AbilitiesInAutomaticPhase,
        }
    );
}

#[test]
fn phase_abilities_without_an_active_zone_is_a_load_error() {
    let text = edit(
        RULESET,
        "effects:\n  active_zones: [leader_area, character_area, stage_area]\n  lost_when_moved: true\n",
        "",
    );
    assert_eq!(
        definition_error(&text),
        DefinitionError {
            path: phase_abilities("main"),
            kind: DefinitionErrorKind::AbilitiesWithoutActiveZone,
        }
    );
}

#[test]
fn phase_abilities_in_a_non_public_active_zone_is_a_load_error() {
    // `hand` is `owner`, not `public`: the first Active Zone that is not public is named.
    let text = edit(
        RULESET,
        "active_zones: [leader_area, character_area, stage_area]",
        "active_zones: [leader_area, hand, character_area, stage_area]",
    );
    assert_eq!(
        definition_error(&text),
        DefinitionError {
            path: phase_abilities("main"),
            kind: DefinitionErrorKind::AbilitiesActiveZoneNotPublic {
                zone: "hand".to_string()
            },
        }
    );
}

#[test]
fn a_window_is_checked_before_a_phase_for_its_abilities() {
    // Both declare abilities: the window's path comes first.
    let text = edit(
        RULESET,
        "  - { id: battle, opened_by: [attack], actions: [block, counter, counter_with_event_card], fizzles_after: [attack, block] }\n",
        "  - { id: battle, opened_by: [attack], actions: [block, counter, counter_with_event_card], fizzles_after: [attack, block], abilities: true }\n",
    );
    let text = edit(
        &text,
        "active_zones: [leader_area, character_area, stage_area]",
        "active_zones: [hand]",
    );
    assert_eq!(
        definition_error(&text),
        DefinitionError {
            path: DefinitionPath::root()
                .key("windows")
                .id("battle")
                .key("abilities"),
            kind: DefinitionErrorKind::AbilitiesActiveZoneNotPublic {
                zone: "hand".to_string()
            },
        }
    );
}

// ---- the order of the checks of an Activate (guardrail #131)

/// A scene with a pending Choice in the Main Phase: seat 0 plays an `ash_viper` with a victim of
/// power 3000 or less in seat 1's Character area, so seat 0 is the Deciding Player.
fn pending_choice(main_abilities: bool) -> Game<'static> {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, main_abilities);
    // The Game borrows the ruleset: leak it for the test, which owns both for its whole run.
    let ruleset: &'static DeclarativeRuleset = Box::leak(Box::new(ruleset));
    let mut game = Game::new(ruleset, &decks, false);
    game.add_don(0, 2);
    let viper = game.bring("ash_viper", 0, "hand");
    let victim = game.bring("pebble_imp", 1, "character_area");
    game.act(play(0, viper));
    assert_eq!(game.state.deciding_player(), p(0));
    assert!(game.state.pending_decision().is_some());
    assert_eq!(game.legal(), vec![answer(0, victim)]);
    game
}

#[test]
fn a_phase_activate_reports_the_earlier_of_each_adjacent_pair_of_checks() {
    let unknown = CardInstanceId(9999);
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let base = Game::new(&ruleset, &decks, false);
    let odran = base.leader(0);

    // GameOver, then UnknownPlayer: the Game ended, and the Player is unknown too.
    let mut ended = base.clone();
    ended.arrange(vec![Event::GameEnded {
        losses: vec![Loss {
            player: p(1),
            reason: LossReason::WinCondition(WinConditionId::new("life_out")),
        }],
    }]);
    ended.assert_rejected(&activate(9, unknown, 7), Rejection::GameOver);

    // UnknownPlayer, then NotDecidingPlayer: an unknown Player is not the Deciding Player either.
    base.assert_rejected(
        &activate(9, unknown, 7),
        Rejection::UnknownPlayer { player: p(9) },
    );

    // NotDecidingPlayer, then ActivateWhileDecisionPending: seat 1 activates while seat 0 decides.
    let pending = pending_choice(true);
    pending.assert_rejected(
        &activate(1, unknown, 7),
        Rejection::NotDecidingPlayer {
            player: p(1),
            deciding: p(0),
        },
    );

    // ActivateWhileDecisionPending, then the check of the place: a Choice is pending in Main, where
    // abilities are allowed, and where they are not (ActivateWithoutWindow would fail too), and the
    // card is unknown as well.
    pending.assert_rejected(
        &activate(0, unknown, 7),
        Rejection::ActivateWhileDecisionPending,
    );
    let pending_without = pending_choice(false);
    pending_without.assert_rejected(
        &activate(0, unknown, 7),
        Rejection::ActivateWhileDecisionPending,
    );

    // ActivateWithoutWindow, then UnknownCard: Main without abilities, and an unknown card.
    let (without_ruleset, without_decks) = fixture(ODRAN_AND_BRISEL, false);
    let without = Game::new(&without_ruleset, &without_decks, false);
    without.assert_rejected(&activate(0, unknown, 7), Rejection::ActivateWithoutWindow);

    // AbilitiesNotInWindow, then UnknownCard: the window `battle` has no abilities, and the card is
    // unknown.
    let (battle_ruleset, battle_decks) = fixture(["marshal_veyra", "keeper_odran"], true);
    let mut battle = Game::new(&battle_ruleset, &battle_decks, true);
    battle.act(attack(0, battle.leader(0), battle.leader(1)));
    battle.assert_rejected(
        &activate(1, unknown, 7),
        Rejection::AbilitiesNotInWindow {
            window: WindowId::new("battle"),
        },
    );

    // UnknownCard, then NotAnActivatedAbility: a card that does not exist has no abilities.
    base.assert_rejected(
        &activate(0, unknown, 7),
        Rejection::UnknownCard {
            param: ParamName::new("self"),
            card: unknown,
        },
    );

    // NotAnActivatedAbility, then NotCardOwner: seat 1's `pebble_imp` has no effect at index 0 and
    // is not seat 0's.
    let mut scene = base.clone();
    let imp = scene.bring("pebble_imp", 1, "character_area");
    scene.assert_rejected(
        &activate(0, imp, 0),
        Rejection::NotAnActivatedAbility {
            card: imp,
            ability: 0,
        },
    );

    // NotCardOwner, then CardNotInZone: seat 1's `tinker_mole` is in seat 1's Hand.
    let mole = scene.bring("tinker_mole", 1, "hand");
    scene.assert_rejected(
        &activate(0, mole, 0),
        Rejection::NotCardOwner {
            param: ParamName::new("self"),
            card: mole,
            owner: p(1),
        },
    );

    // CardNotInZone, then AbilityConditionNotMet: the Leader is in the Hand with its ability used.
    let mut hand = base.clone();
    hand.arrange(vec![
        moved(odran, 0, "leader_area", "hand"),
        state_became(odran, "ability_used", FieldValue::Bool(true)),
    ]);
    hand.assert_rejected(&activate(0, odran, 0), not_in_zone(odran, "leader_area"));

    // AbilityConditionNotMet, then NoCardBelow: a rested `echo_imp` fails its `if`, and has a param
    // that no item below binds (the Stack is empty).
    let mut echo = base.clone();
    let imp = echo.bring("echo_imp", 0, "character_area");
    echo.tap(imp);
    echo.assert_rejected(
        &activate(0, imp, 0),
        Rejection::AbilityConditionNotMet {
            card: imp,
            ability: 0,
        },
    );

    // NoCardBelow, then the costs: an active `echo_imp` passes its `if`, its param finds nothing
    // below, and its cost, 50 DON!! cards, cannot be paid either.
    let mut echo = base.clone();
    let imp = echo.bring("echo_imp", 0, "character_area");
    echo.assert_rejected(
        &activate(0, imp, 0),
        Rejection::NoCardBelow {
            param: ParamName::new("shadow"),
            below: ParamName::new("attacker"),
        },
    );

    // AbilityConditionNotMet, then the costs: Odran's ability used, and 1 DON!! card where 2 are
    // needed.
    let mut used = base.clone();
    used.arrange(vec![state_became(
        odran,
        "ability_used",
        FieldValue::Bool(true),
    )]);
    used.assert_rejected(
        &activate(0, odran, 0),
        Rejection::AbilityConditionNotMet {
            card: odran,
            ability: 0,
        },
    );
}

// ---- a Phase Activate ends in the same transition: the win conditions, a cost that moves `self`,
// the triggers

#[test]
fn a_phase_activate_draw_of_the_last_deck_card_loses_by_deck_out() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    game.add_don(0, 1);
    let mut deck = game.zone(0, "deck");
    let last = deck.pop().expect("the deck has a top card");
    for card in deck {
        game.arrange(vec![moved(card, 0, "deck", "trash")]);
    }
    assert_eq!(game.zone(0, "deck").len(), 1);
    assert!(game.state.outcome().is_none());
    let odran = game.leader(0);
    // Keeper Odran draws the last card of the deck: the win conditions run after the Activate, in its
    // own transition, and its controller loses, without a draw from an empty zone (ADR-0083).
    let events = game.act(activate(0, odran, 0));
    assert!(events.contains(&moved(last, 0, "deck", "hand")));
    assert!(!events
        .iter()
        .any(|event| matches!(event, Event::DrawFromEmptyZone { .. })));
    assert_eq!(
        events.last(),
        Some(&Event::GameEnded {
            losses: vec![Loss {
                player: p(0),
                reason: LossReason::WinCondition(WinConditionId::new("deck_out")),
            }],
        })
    );
}

#[test]
fn a_cost_that_moves_self_still_runs_the_do_of_a_phase_activate() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    let imp = game.bring("martyr_imp", 0, "character_area");
    let drawn = game.top(0, "deck");
    let events = game.act(activate(0, imp, 0));
    // The cost moved the imp to the trash; its `do` still draws for its controller, `self` staying
    // bound whatever zone it is in, and there is no Fizzle. The imp is in the trash afterwards.
    assert_eq!(events[0], moved(imp, 0, "character_area", "trash"));
    assert_eq!(events[1], moved(drawn, 0, "deck", "hand"));
    assert!(events
        .iter()
        .all(|event| !matches!(event, Event::ItemFizzled { .. } | Event::ItemPushed { .. })));
    assert!(game.zone(0, "trash").contains(&imp));
    assert!(game.zone(0, "hand").contains(&drawn));
}

#[test]
fn a_tinker_mole_with_an_empty_don_deck_pays_its_cost_and_moves_nothing() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    let mole = game.bring("tinker_mole", 0, "character_area");
    for card in game.zone(0, "don_deck") {
        game.arrange(vec![moved(card, 0, "don_deck", "trash")]);
    }
    // The cost is paid and the draw finds nothing to move: it records the fact
    // `DrawFromEmptyZone`, and there is no loss, as the DON!! deck has no win condition.
    assert_eq!(
        game.act(activate(0, mole, 0)),
        vec![
            tapped(mole),
            Event::DrawFromEmptyZone {
                player: p(0),
                zone: zone("don_deck"),
            },
        ]
    );
    assert!(game.state.stack().is_empty());
    assert_eq!(game.phase(), Some("main"));
}

#[test]
fn a_phase_activate_wakes_triggers() {
    let (ruleset, decks) = fixture(ODRAN_AND_BRISEL, true);
    let mut game = Game::new(&ruleset, &decks, false);
    let imp = game.bring("martyr_imp", 0, "character_area");
    let (drawn, don) = (game.top(0, "deck"), game.top(0, "don_deck"));
    // The cost's move of the imp from the Character area to the trash wakes the imp's `moved` trigger, which
    // resolves after the `do`: the whole trace is the cost, the `do`, then the trigger's draw.
    assert_eq!(
        game.act(activate(0, imp, 0)),
        vec![
            moved(imp, 0, "character_area", "trash"),
            moved(drawn, 0, "deck", "hand"),
            moved(don, 0, "don_deck", "cost_area"),
        ]
    );
}
