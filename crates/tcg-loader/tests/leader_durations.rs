//! Acceptance tests for ticket [75] (#194, ADR-0086, ADR-0087) in the Leader Ruleset
//! (`rulesets/leader-ruleset/`): effects that last a battle, a Turn or until a later Turn.
//!
//! Eight Characters give such effects: `gale_piper` ([When Attacking] itself +1000 power during
//! this battle), `frost_weaver` ([On Play] an opponent's Character -2000 power during this turn),
//! `null_sage` ([On Play] an opponent's Character's power becomes 0 during this turn), `hush_moth`
//! ([When Attacking] an opponent's Character cannot block during this turn), `chain_warden` ([On
//! Play] an opponent's Character cannot attack until the end of the opponent's next Turn),
//! `frost_binder` ([On Play] an opponent's Character cannot be made active until the end of the
//! opponent's next Turn), `stone_ward` ([On Play] one of its controller's Characters cannot be
//! K.O.'d until the start of its controller's next Turn) and `cairn_wisp` ([On K.O.] an opponent's
//! Character -1000 power during this turn). A `counter` names the Leader or Character it helps.
//!
//! The tests load the real ruleset with the real catalog and the v12 sample decks, kept as fixtures
//! (ADR-0098). A scene is arranged by
//! applying Events to the GameState, as an arrangement is not a transition and wakes no trigger.
//! Turn 1, seat 0 acts, with one active DON!! card. Seat 0 plays deck A and seat 1 deck B, unless a
//! test says the decks are swapped: then seat 0 plays deck B.

#[path = "common/leader_scene.rs"]
mod leader_scene;
#[path = "common/leader_uses.rs"]
mod leader_uses;
#[path = "common/liveness.rs"]
mod liveness;

use leader_scene::{declared, moved, p, set, zone, Game};
use leader_uses::{activate, play};

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, ActiveChange, Answer, Argument, BoundCard, CardInstanceId, DeclarativeRuleset, Event,
    LastingEffect, ObservedEvent, ObservedLastingEffect, Rejection, StackItem, StackSource, Viewer,
};
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, DurationId, FieldName, FieldValue, MomentId, ParamName, PhaseId, PlayerStateId,
    ProhibitionId,
};
use tcg_engine::turn::TurnNumber;
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const DECK_A: &str = include_str!("fixtures/leader-deck-a-v12.yaml");
const DECK_B: &str = include_str!("fixtures/leader-deck-b-v12.yaml");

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

/// `seat` counters with `card`, which helps the Leader or Character `helped`.
fn counter(seat: u32, card: CardInstanceId, helped: CardInstanceId) -> Action {
    declared(seat, "counter", &[card, helped])
}

fn pass(seat: u32) -> Action {
    Action::Pass { player: p(seat) }
}

fn pass_turn(seat: u32) -> Action {
    declared(seat, "pass_turn", &[])
}

/// The Answer by which seat 1 takes a damaged Life card: its Leader (ADR-0091).
fn took(leader: CardInstanceId) -> Event {
    Event::DecisionAnswered {
        player: p(1),
        answer: Answer::Card(leader),
    }
}

fn answer(seat: u32, card: CardInstanceId) -> Action {
    Action::Answer {
        player: p(seat),
        answer: Answer::Card(card),
    }
}

fn turn(number: u32) -> TurnNumber {
    TurnNumber::new(number).expect("a Turn Number is at least 1")
}

fn power(amount: i64) -> ActiveChange {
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

fn lasting(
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

/// The effects a trace ends, in order.
fn ends(events: &[Event]) -> Vec<LastingEffect> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::LastingEffectEnded { effect } => Some(effect.clone()),
            _ => None,
        })
        .collect()
}

fn begins(events: &[Event]) -> Vec<LastingEffect> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::LastingEffectBegan { effect } => Some(effect.clone()),
            _ => None,
        })
        .collect()
}

fn index_of(events: &[Event], wanted: &Event) -> usize {
    events
        .iter()
        .position(|event| event == wanted)
        .unwrap_or_else(|| panic!("{wanted:?} is in {events:?}"))
}

fn phase(id: &str) -> Event {
    Event::PhaseBegan {
        phase: PhaseId::new(id),
    }
}

fn turn_began(seat: u32, number: u32) -> Event {
    Event::TurnBegan {
        player: p(seat),
        turn: turn(number),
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

/// The resolution of `seat`'s attack by a Character on the card `target` in `target_zone`.
fn attack_resolved(
    seat: u32,
    attacker: CardInstanceId,
    target: CardInstanceId,
    target_zone: &str,
) -> Event {
    Event::ItemResolved {
        item: StackItem {
            controller: p(seat),
            source: StackSource::Action(ActionId::new("attack")),
            bound: vec![
                bound("attacker", attacker, "character_area"),
                bound("target", target, target_zone),
            ],
        },
    }
}

/// The resolution of seat 1's counter with `card`, helping `helped` in `helped_zone`.
fn counter_resolved(card: CardInstanceId, helped: CardInstanceId, helped_zone: &str) -> Event {
    Event::ItemResolved {
        item: StackItem {
            controller: p(1),
            source: StackSource::Action(ActionId::new("counter")),
            bound: vec![
                bound("card", card, "trash"),
                bound("helped", helped, helped_zone),
            ],
        },
    }
}

fn cannot_be(card: CardInstanceId, prohibition: &str, game: &Game<'_>) -> bool {
    game.state
        .is_prohibited(card, &ProhibitionId::new(prohibition))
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

    /// `seat` plays a `definition` of its deck, with `cost` more active DON!! cards.
    fn played(&mut self, seat: u32, definition: &str, cost: usize) -> CardInstanceId {
        let card = self.bring(definition, seat, "hand");
        self.add_don(seat, cost);
        self.act(declared(seat, "play_character", &[card]));
        card
    }

    fn rest(&mut self, card: CardInstanceId) {
        self.arrange(vec![set(card, "tapped", true)]);
    }

    fn listed(&self, id: &str) -> Vec<Action> {
        self.legal()
            .into_iter()
            .filter(
                |action| matches!(action, Action::Declared { action, .. } if action.as_str() == id),
            )
            .collect()
    }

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

// ---- the four Durations

#[test]
fn an_effect_during_this_battle_ends_as_the_battle_ends() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let piper = game.bring("gale_piper", 0, "character_area");
    let leader = game.leader(1);
    let life = game.top(1, "life_area");
    assert_eq!(game.power_of(1, piper), 4000);

    let effect = lasting(piper, 0, "battle", power(1000), 1);
    let events = game.act(attack(0, piper, leader));
    assert_eq!(events.last(), Some(&began(&effect)));
    assert_eq!(game.state.lasting_effects(), std::slice::from_ref(&effect));
    assert_eq!(game.power_of(1, piper), 5000);

    // 5000 against the Leader's 5000: the hit lands because of the effect, which ends after the
    // damage, before the Battle is cleared.
    assert_eq!(
        game.act_and_take(pass(1)),
        [
            attack_resolved(0, piper, leader, "leader_area"),
            moved(life, 1, "life_area", "damage_area"),
            took(leader),
            moved(life, 1, "damage_area", "hand"),
            battle_end_reached(0),
            ended(&effect),
            battle(0, "attacking", false),
        ]
    );
    assert!(game.state.lasting_effects().is_empty());
    assert_eq!(game.power_of(1, piper), 4000);
}

#[test]
fn an_effect_during_this_turn_ends_in_the_end_phase() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let wyrm = game.bring("cinder_wyrm", 1, "character_area");
    game.played(0, "frost_weaver", 3);

    let effect = lasting(wyrm, 0, "turn", power(-2000), 1);
    let events = game.act(answer(0, wyrm));
    assert_eq!(events.last(), Some(&began(&effect)));
    assert_eq!(game.state.lasting_effects(), std::slice::from_ref(&effect));
    assert_eq!(game.power_of(0, wyrm), 4000);

    let events = game.act(pass_turn(0));
    let at = index_of(&events, &ended(&effect));
    assert!(index_of(&events, &phase("end")) < at);
    assert!(at < index_of(&events, &turn_began(1, 2)));
    assert!(game.state.lasting_effects().is_empty());
    assert_eq!(game.power_of(0, wyrm), 6000);
}

#[test]
fn an_effect_until_the_end_of_the_opponents_next_turn_lasts_through_that_turn() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let wyrm = game.bring("cinder_wyrm", 1, "character_area");
    let newt = game.bring("lantern_newt", 1, "character_area");
    game.played(0, "chain_warden", 3);
    let effect = lasting(wyrm, 0, "opponents_next_turn", prohibit("attack"), 1);
    assert_eq!(
        begins(&game.act(answer(0, wyrm))),
        std::slice::from_ref(&effect)
    );

    assert_eq!(ends(&game.act(pass_turn(0))), []);
    // The opponent's next Turn: the effect still holds.
    assert_eq!(game.state.lasting_effects(), std::slice::from_ref(&effect));
    assert!(cannot_be(wyrm, "attack", &game));
    let leader = game.leader(0);
    assert!(game.legal().contains(&attack(1, newt, leader)));
    assert!(!game.legal().contains(&attack(1, wyrm, leader)));

    let events = game.act(pass_turn(1));
    let at = index_of(&events, &ended(&effect));
    assert!(index_of(&events, &phase("end")) < at);
    assert!(at < index_of(&events, &turn_began(0, 3)));
    assert!(game.state.lasting_effects().is_empty());
    assert!(!cannot_be(wyrm, "attack", &game));
}

#[test]
fn an_effect_given_in_the_opponents_turn_outlasts_that_turns_end_phase() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let beetle = game.bring("grave_beetle", 0, "character_area");
    // No card of the Leader Ruleset gives one in the opponent's Turn, so it is arranged: the
    // effect is of seat 1, whose opponent's Turn 1 this is.
    let effect = lasting(beetle, 1, "opponents_next_turn", prohibit("attack"), 1);
    game.arrange(vec![began(&effect)]);

    // Not this Turn's End Phase, and not the one of its controller's own Turn.
    assert_eq!(ends(&game.act(pass_turn(0))), []);
    assert_eq!(ends(&game.act(pass_turn(1))), []);
    assert_eq!(game.state.lasting_effects(), std::slice::from_ref(&effect));
    // The End Phase of the next Turn of its controller's opponent.
    assert_eq!(ends(&game.act(pass_turn(0))), [effect]);
}

#[test]
fn an_effect_until_the_start_of_your_next_turn_ends_before_the_refresh() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let beetle = game.bring("grave_beetle", 0, "character_area");
    let ward = game.played(0, "stone_ward", 3);
    let effect = lasting(beetle, 0, "own_next_turn", prohibit("be_koed"), 1);
    assert_eq!(
        begins(&game.act(answer(0, beetle))),
        std::slice::from_ref(&effect)
    );
    game.rest(ward);

    // It stays through this Turn and the opponent's.
    assert_eq!(ends(&game.act(pass_turn(0))), []);
    assert_eq!(game.state.lasting_effects(), std::slice::from_ref(&effect));
    assert!(cannot_be(beetle, "be_koed", &game));

    let events = game.act(pass_turn(1));
    let starts = index_of(&events, &turn_began(0, 3));
    assert_eq!(events[starts + 1], phase("refresh"));
    assert_eq!(
        events[starts + 2],
        ended(&effect),
        "the first thing of the Turn"
    );
    assert!(starts + 2 < index_of(&events, &set(ward, "tapped", false)));
    assert!(game.state.lasting_effects().is_empty());
    assert!(!cannot_be(beetle, "be_koed", &game));
}

// ---- effects that end together

#[test]
fn effects_that_end_together_end_the_turn_players_first() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let hound = game.bring("spark_hound", 0, "character_area");
    let elk = game.bring("glacier_elk", 0, "character_area");
    let wisp = game.bring("cairn_wisp", 1, "character_area");
    let titan = game.bring("hollow_titan", 1, "character_area");
    game.act(pass_turn(0));
    game.played(1, "frost_binder", 3);
    game.act(answer(1, hound));
    game.act(pass_turn(1));

    // Turn 3: seat 0 K.O.s the wisp, whose [On K.O.] gives a Turn effect of seat 1 first, then plays
    // a frost weaver, whose effect of seat 0 begins after it.
    game.rest(wisp);
    game.act(attack(0, elk, wisp));
    game.act(pass(1));
    game.act(answer(1, hound));
    game.played(0, "frost_weaver", 3);
    game.act(answer(0, titan));

    let binder = lasting(
        hound,
        1,
        "opponents_next_turn",
        prohibit("become_active"),
        2,
    );
    let wisps = lasting(hound, 1, "turn", power(-1000), 3);
    let weavers = lasting(titan, 0, "turn", power(-2000), 3);
    assert_eq!(
        game.state.lasting_effects(),
        [binder.clone(), wisps.clone(), weavers.clone()]
    );
    assert_eq!(ends(&game.act(pass_turn(0))), [binder, weavers, wisps]);
    assert!(game.state.lasting_effects().is_empty());
}

#[test]
fn battle_effects_of_both_players_end_the_attackers_first() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let piper = game.bring("gale_piper", 0, "character_area");
    let imp = game.bring("pebble_imp", 1, "hand");
    let leader = game.leader(1);
    game.act(attack(0, piper, leader));
    game.act(counter(1, imp, leader));

    let pipers = lasting(piper, 0, "battle", power(1000), 1);
    let counters = lasting(leader, 1, "battle", power(2000), 1);
    assert_eq!(begins(&game.act(pass(0))), std::slice::from_ref(&counters));
    assert_eq!(
        game.state.lasting_effects(),
        [pipers.clone(), counters.clone()]
    );
    assert_eq!(ends(&game.act(pass(1))), [pipers, counters]);
}

// ---- power

#[test]
fn a_character_with_negative_power_stays_in_play() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let imp = game.bring("pebble_imp", 1, "character_area");
    game.played(0, "frost_weaver", 3);
    game.act(answer(0, imp));

    assert_eq!(game.power_of(0, imp), -1000);
    assert_eq!(game.state.zone_of(imp), Some(&zone("character_area")));
    game.act(pass_turn(0));
    assert_eq!(game.state.zone_of(imp), Some(&zone("character_area")));
    assert_eq!(game.power_of(0, imp), 1000);
}

#[test]
fn setting_power_to_0_subtracts_the_power_of_that_moment() {
    let (ruleset, decks) = swapped();
    let mut game = new_game(&ruleset, &decks);
    let maw = game.bring("storm_maw", 1, "character_area");
    let earlier = lasting(maw, 0, "turn", power(-2000), 1);
    game.arrange(vec![began(&earlier)]);
    game.played(0, "null_sage", 4);

    let to_zero = lasting(maw, 0, "turn", power(-5000), 1);
    assert_eq!(
        begins(&game.act(answer(0, maw))),
        std::slice::from_ref(&to_zero)
    );
    assert_eq!(game.state.lasting_effects(), [earlier, to_zero]);
    assert_eq!(game.power_of(0, maw), 0);

    // A later change still adds.
    game.arrange(vec![began(&lasting(maw, 1, "turn", power(1000), 1))]);
    assert_eq!(game.power_of(0, maw), 1000);
}

#[test]
fn setting_power_to_0_does_nothing_below_0() {
    let (ruleset, decks) = swapped();
    let mut game = new_game(&ruleset, &decks);
    let imp = game.bring("pebble_imp", 1, "character_area");
    let to_zero = lasting(imp, 0, "turn", power(-1000), 1);
    game.arrange(vec![began(&to_zero)]);
    game.played(0, "null_sage", 4);
    assert_eq!(begins(&game.act(answer(0, imp))), [], "at 0");
    assert_eq!(game.power_of(0, imp), 0);

    let below = lasting(imp, 0, "turn", power(-500), 1);
    game.arrange(vec![began(&below)]);
    game.played(0, "null_sage", 4);
    assert_eq!(begins(&game.act(answer(0, imp))), [], "below 0");
    assert_eq!(game.state.lasting_effects(), [to_zero, below]);
    assert_eq!(game.power_of(0, imp), -500);
}

// ---- a card that leaves its area

#[test]
fn a_character_returned_to_the_hand_and_played_again_has_no_effect() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let hound = game.bring("spark_hound", 0, "character_area");
    game.use_up(hound);
    game.played(0, "stone_ward", 3);
    game.act(answer(0, hound));
    assert!(cannot_be(hound, "be_koed", &game));

    game.played(0, "harbor_crane", 4);
    let events = game.act(answer(0, hound));
    assert!(events.contains(&moved(hound, 0, "character_area", "hand")));
    assert_eq!(
        ends(&events),
        [],
        "the move ends it, with no Event of its own"
    );
    assert!(game.state.lasting_effects().is_empty());

    game.add_don(0, 1);
    game.assert_new_card(hound, false, "back in the hand");
    game.act(play(hound));
    assert_eq!(game.state.zone_of(hound), Some(&zone("character_area")));
    assert!(game.state.lasting_effects().is_empty());
    assert!(!cannot_be(hound, "be_koed", &game));
}

// ---- the counter

#[test]
fn a_counter_for_the_defending_card_saves_it() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let warden = game.bring("tide_warden", 0, "character_area");
    let elk = game.bring("glacier_elk", 0, "character_area");
    let moth = game.bring("dusk_moth", 1, "character_area");
    game.rest(moth);
    let imp = game.bring("pebble_imp", 1, "hand");
    let second = game.bring("pebble_imp", 1, "hand");

    game.act(attack(0, warden, moth));
    let mut uncountered = game.clone();
    uncountered.act(pass(1));
    assert_eq!(uncountered.state.zone_of(moth), Some(&zone("trash")));

    game.act(counter(1, imp, moth));
    let effect = lasting(moth, 1, "battle", power(2000), 1);
    assert_eq!(
        game.act(pass(0)),
        [
            counter_resolved(imp, moth, "character_area"),
            began(&effect)
        ]
    );
    assert_eq!(game.power_of(1, moth), 5000);

    // 4000 against 3000 + 2000.
    assert_eq!(
        game.act(pass(1)),
        [
            attack_resolved(0, warden, moth, "character_area"),
            battle_end_reached(0),
            ended(&effect),
            battle(0, "block_step_over", false),
            battle(0, "attacking", false),
        ]
    );
    assert_eq!(game.state.zone_of(moth), Some(&zone("character_area")));
    assert_eq!(game.power_of(1, moth), 3000);

    // The same for the Leader: 5000 against 5000 + 2000.
    let leader = game.leader(1);
    let life = game.zone(1, "life_area");
    game.act(attack(0, elk, leader));
    game.act(counter(1, second, leader));
    game.act(pass(0));
    assert_eq!(game.power_of(1, leader), 7000);
    game.act(pass(1));
    assert_eq!(game.zone(1, "life_area"), life);
}

#[test]
fn a_counter_for_another_card_leaves_the_result_of_the_battle() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let warden = game.bring("tide_warden", 0, "character_area");
    let moth = game.bring("dusk_moth", 1, "character_area");
    game.rest(moth);
    let other = game.bring("lantern_newt", 1, "character_area");
    let first = game.bring("pebble_imp", 1, "hand");
    let second = game.bring("pebble_imp", 1, "hand");
    let leader = game.leader(1);

    game.act(attack(0, warden, moth));
    game.act(counter(1, first, leader));
    game.act(pass(0));
    game.act(counter(1, second, other));
    game.act(pass(0));
    assert_eq!(game.power_of(1, leader), 7000);
    let events = game.act(pass(1));
    assert_eq!(game.state.zone_of(moth), Some(&zone("trash")));
    assert_eq!(
        ends(&events),
        [
            lasting(leader, 1, "battle", power(2000), 1),
            lasting(other, 1, "battle", power(2000), 1),
        ]
    );
    assert!(game.state.lasting_effects().is_empty());
    assert_eq!(game.power_of(1, leader), 5000);
}

#[test]
fn a_counter_for_a_card_that_is_not_the_defenders_is_rejected() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let warden = game.bring("tide_warden", 0, "character_area");
    let moth = game.bring("dusk_moth", 1, "character_area");
    game.rest(moth);
    let imp = game.bring("pebble_imp", 1, "hand");
    let in_hand = game.bring("lantern_newt", 1, "hand");
    let hall = game.bring("banner_hall", 1, "stage_area");
    let own_leader = game.leader(1);
    let their_leader = game.leader(0);
    game.act(attack(0, warden, moth));

    for wrong in [warden, their_leader, in_hand, hall] {
        game.assert_refused(
            &counter(1, imp, wrong),
            Rejection::NoAlternativeMatched {
                param: ParamName::new("helped"),
                card: wrong,
            },
        );
    }
    let mut listed = vec![
        counter(1, imp, own_leader),
        counter(1, imp, moth),
        counter(1, in_hand, own_leader),
        counter(1, in_hand, moth),
    ];
    let mut found: Vec<Action> = game.listed("counter");
    let key = |action: &Action| format!("{action:?}");
    listed.sort_by_key(key);
    found.sort_by_key(key);
    assert_eq!(found, listed);
}

// ---- cannot be K.O.'d

/// A scene where seat 0's grave beetle cannot be K.O.'d, by a stone ward of seat 0.
fn warded<'a>(
    ruleset: &'a DeclarativeRuleset,
    decks: &[DeckList],
) -> (Game<'a>, CardInstanceId, CardInstanceId) {
    let mut game = new_game(ruleset, decks);
    let beetle = game.bring("grave_beetle", 0, "character_area");
    let ward = game.played(0, "stone_ward", 3);
    game.act(answer(0, beetle));
    (game, beetle, ward)
}

#[test]
fn a_character_that_cannot_be_ko_d_survives_a_lost_battle() {
    let (ruleset, decks) = real();
    let (mut game, beetle, _) = warded(&ruleset, &decks);
    game.act(pass_turn(0));
    let titan = game.bring("hollow_titan", 1, "character_area");
    game.rest(beetle);
    game.act(attack(1, titan, beetle));
    let don = game.zone(0, "cost_area");

    // The Battle is cleared and nothing else happens: no K.O. and no [On K.O.].
    assert_eq!(
        game.act(pass(0)),
        [
            attack_resolved(1, titan, beetle, "character_area"),
            battle_end_reached(1),
            battle(1, "attacking", false),
        ]
    );
    assert_eq!(game.state.zone_of(beetle), Some(&zone("character_area")));
    assert_eq!(game.value(beetle, "knocked_out"), FieldValue::Bool(false));
    assert_eq!(game.zone(0, "cost_area"), don);
}

#[test]
fn a_character_that_cannot_be_ko_d_survives_a_ko_effect() {
    let (ruleset, decks) = real();
    let (mut game, beetle, _) = warded(&ruleset, &decks);
    game.give(0, beetle, 1);
    game.act(pass_turn(0));
    game.played(1, "ash_viper", 3);
    let don = game.zone(0, "cost_area");

    // The Card Choice still offers the beetle; the effect does nothing to it.
    assert_eq!(
        game.act(answer(1, beetle)),
        [Event::DecisionAnswered {
            player: p(1),
            answer: Answer::Card(beetle),
        }]
    );
    assert_eq!(game.state.zone_of(beetle), Some(&zone("character_area")));
    assert_eq!(game.value(beetle, "knocked_out"), FieldValue::Bool(false));
    assert_eq!(game.value(beetle, "given_don_count"), FieldValue::Int(1));
    assert_eq!(game.zone(0, "cost_area"), don);
}

#[test]
fn a_character_that_cannot_be_ko_d_is_still_trashed_by_another_effect() {
    let (ruleset, decks) = real();
    let (mut game, beetle, ward) = warded(&ruleset, &decks);
    let mut replacing = game.clone();

    game.played(0, "pyre_keeper", 4);
    let don = game.zone(0, "cost_area");
    game.act(answer(0, beetle));
    assert_eq!(game.state.zone_of(beetle), Some(&zone("trash")));
    assert_eq!(game.value(beetle, "knocked_out"), FieldValue::Bool(false));
    assert_eq!(game.zone(0, "cost_area"), don, "no [On K.O.]");
    assert!(game.state.lasting_effects().is_empty());

    // Trashed to make room for another Character.
    for definition in ["spark_hound", "dusk_moth", "quartz_golem"] {
        replacing.bring(definition, 0, "character_area");
    }
    assert_eq!(replacing.zone(0, "character_area").len(), 5);
    let imp = replacing.bring("pebble_imp", 0, "hand");
    replacing.add_don(0, 1);
    let don = replacing.zone(0, "cost_area");
    replacing.act(declared(0, "replace_character", &[imp, beetle]));
    assert_eq!(replacing.state.zone_of(beetle), Some(&zone("trash")));
    assert_eq!(
        replacing.value(beetle, "knocked_out"),
        FieldValue::Bool(false)
    );
    assert_eq!(replacing.zone(0, "cost_area").len(), don.len());
    assert!(replacing.state.lasting_effects().is_empty());
    assert_eq!(replacing.state.zone_of(ward), Some(&zone("character_area")));
}

// ---- the other prohibitions

#[test]
fn a_character_that_cannot_attack_is_no_attacker() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let wyrm = game.bring("cinder_wyrm", 1, "character_area");
    let newt = game.bring("lantern_newt", 1, "character_area");
    game.played(0, "chain_warden", 3);
    game.act(answer(0, wyrm));
    game.act(pass_turn(0));
    let leader = game.leader(0);

    assert!(game.legal().contains(&attack(1, newt, leader)));
    assert!(!game.listed("attack").iter().any(|action| matches!(
        action,
        Action::Declared { arguments, .. } if arguments[0] == Argument::Card(wyrm)
    )));
    game.assert_refused(
        &attack(1, wyrm, leader),
        Rejection::NoAlternativeMatched {
            param: ParamName::new("attacker"),
            card: wyrm,
        },
    );

    // It attacks again on its controller's next Turn.
    game.act(pass_turn(1));
    game.act(pass_turn(0));
    assert!(game.legal().contains(&attack(1, wyrm, leader)));
}

#[test]
fn a_rush_card_and_the_leader_that_cannot_attack_are_no_attackers() {
    let (ruleset, decks) = real();
    // Seed 2: with it the `dune_jackal` of seat 1 is not among its Life cards.
    let creation = ruleset
        .create_game(&decks, Seed(2))
        .expect("the decks create a game");
    let mut game = Game::arranged(&ruleset, creation);
    let target = game.bring("quartz_golem", 0, "character_area");
    game.act(pass_turn(0));
    // A [Rush] and a [Rush: Character] Character played this Turn, and the Leader: each attacks by
    // another alternative of the attack's `attacker`.
    let hound = game.bring("spark_hound", 1, "character_area");
    let jackal = game.bring("dune_jackal", 1, "character_area");
    game.arrange(vec![
        set(hound, "recently_played", true),
        set(jackal, "recently_played", true),
    ]);
    game.rest(target);
    let leader = game.leader(1);

    for attacker in [hound, jackal, leader] {
        let action = attack(1, attacker, target);
        assert!(game.legal().contains(&action), "{attacker:?} may attack");
        let mut held = game.clone();
        held.arrange(vec![began(&lasting(
            attacker,
            0,
            "opponents_next_turn",
            prohibit("attack"),
            1,
        ))]);
        assert!(
            !held.listed("attack").iter().any(|action| matches!(
                action,
                Action::Declared { arguments, .. } if arguments[0] == Argument::Card(attacker)
            )),
            "{attacker:?} is no attacker"
        );
        held.assert_refused(
            &action,
            Rejection::NoAlternativeMatched {
                param: ParamName::new("attacker"),
                card: attacker,
            },
        );
    }
}

#[test]
fn a_character_that_cannot_block_is_no_blocker() {
    let (ruleset, decks) = swapped();
    let mut game = new_game(&ruleset, &decks);
    let golem = game.bring("quartz_golem", 1, "character_area");
    let warden = game.bring("tide_warden", 1, "character_area");
    let hush = game.bring("hush_moth", 0, "character_area");
    let imp = game.bring("pebble_imp", 0, "character_area");
    let leader = game.leader(1);

    game.act(attack(0, hush, leader));
    let effect = lasting(golem, 0, "turn", prohibit("block"), 1);
    assert_eq!(
        begins(&game.act(answer(0, golem))),
        std::slice::from_ref(&effect)
    );
    assert_eq!(game.listed("block"), [block(1, warden)]);
    game.assert_refused(
        &block(1, golem),
        Rejection::WhereConditionNotMet {
            param: ParamName::new("blocker"),
            card: golem,
        },
    );

    // For the rest of the Turn, in another Battle too.
    game.act(pass(1));
    game.act(attack(0, imp, leader));
    assert!(!game.legal().contains(&block(1, golem)));
    game.act(pass(1));
    assert_eq!(ends(&game.act(pass_turn(0))), [effect]);
}

#[test]
fn a_character_that_cannot_be_made_active_stays_rested_in_the_refresh_phase() {
    let (ruleset, decks) = swapped();
    let mut game = new_game(&ruleset, &decks);
    let golem = game.bring("quartz_golem", 1, "character_area");
    let warden = game.bring("tide_warden", 1, "character_area");
    game.rest(golem);
    game.rest(warden);
    game.played(0, "frost_binder", 3);
    game.act(answer(0, golem));

    let events = game.act(pass_turn(0));
    assert!(events.contains(&set(warden, "tapped", false)));
    assert!(!events.contains(&set(golem, "tapped", false)));
    assert_eq!(game.value(golem, "tapped"), FieldValue::Bool(true));

    // The effect ends with that Turn: the next Refresh Phase of its controller makes it active.
    game.act(pass_turn(1));
    let events = game.act(pass_turn(0));
    assert!(events.contains(&set(golem, "tapped", false)));
}

#[test]
fn rune_scribe_under_that_prohibition_stays_rested() {
    let (ruleset, decks) = swapped();
    let mut game = new_game(&ruleset, &decks);
    let scribe = game.bring("rune_scribe", 1, "character_area");
    game.rest(scribe);
    // Without the prohibition its ability makes it active.
    let own = game.bring("rune_scribe", 0, "character_area");
    game.rest(own);
    assert!(game.act(activate(own)).contains(&set(own, "tapped", false)));
    game.played(0, "frost_binder", 3);
    game.act(answer(0, scribe));
    game.act(pass_turn(0));
    assert_eq!(game.value(scribe, "tapped"), FieldValue::Bool(true));

    // The ability is used and its cost paid; the scribe is not made active.
    let don = game.zone(1, "cost_area");
    let events = game.act(Action::Activate {
        player: p(1),
        card: scribe,
        ability: 0,
    });
    assert!(events.iter().any(|event| matches!(
        event,
        Event::CardStateChanged { card, value: FieldValue::Bool(true), .. } if don.contains(card)
    )));
    assert!(events.contains(&set(scribe, "ability_used", true)));
    assert!(!events.contains(&set(scribe, "tapped", false)));
    assert_eq!(game.value(scribe, "tapped"), FieldValue::Bool(true));
}

// ---- what the Players see

#[test]
fn both_players_observe_the_lasting_effects() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let titan = game.bring("hollow_titan", 1, "character_area");
    game.played(0, "frost_weaver", 3);

    let effect = lasting(titan, 0, "turn", power(-2000), 1);
    for action in [answer(0, titan), pass_turn(0)] {
        for seat in 0..2 {
            let mut observer = ruleset
                .observer(Viewer::Player(p(seat)), &game.empty, &game.events)
                .expect("the Observer follows the Events");
            let before = ruleset
                .observe(&observer, &game.state)
                .expect("the state is observed");
            let transition = ruleset
                .transition(&game.state, &action)
                .expect("the Action is accepted");
            let followed = ruleset
                .follow_transition(&mut observer, &game.state, &action, &transition)
                .expect("the transition is followed");
            assert_eq!(
                before.apply_events(&followed.events).as_ref(),
                Ok(&followed.state)
            );
            assert_eq!(
                ruleset.observe(&observer, &transition.state).as_ref(),
                Ok(&followed.state)
            );

            let observed = ObservedLastingEffect {
                card: observer.observed_card(titan).expect("the titan is seen"),
                controller: effect.controller,
                duration: effect.duration.clone(),
                change: effect.change.clone(),
                turn: effect.turn,
            };
            let event = if matches!(action, Action::Answer { .. }) {
                assert_eq!(
                    followed.state.lasting_effects(),
                    std::slice::from_ref(&observed)
                );
                ObservedEvent::LastingEffectBegan { effect: observed }
            } else {
                assert_eq!(followed.state.lasting_effects(), []);
                ObservedEvent::LastingEffectEnded { effect: observed }
            };
            assert!(followed.events.contains(&event), "seat {seat}: {event:?}");
        }
        game.act(action);
    }
    assert_eq!(game.state.lasting_effects(), []);
}
