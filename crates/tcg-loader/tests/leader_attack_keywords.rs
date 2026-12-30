//! Acceptance tests for ticket [74] (#193, ADR-0085) in the Leader Ruleset
//! (`rulesets/leader-ruleset/`): four keywords of an attacker. [Double Attack] (`twin_boar`,
//! `storm_maw`) makes a hit on a Leader deal 2 damage, each moving one Life card; defeat is judged
//! once, before the damage, so only a hit that finds no Life card wins. [Banish] (`cinder_shrike`,
//! `storm_maw`) sends the Life card to the trash and not to the Hand. [Unblockable] (`mist_adder`)
//! ends the Block Step in the attack's own transition. [Rush: Character] (`dune_jackal`) lets a
//! Character attack Characters, and not the Leader, on the Turn it was played.
//!
//! The tests load the real ruleset with the real catalog and the v12 sample decks, kept as fixtures
//! (ADR-0098). A scene is arranged by
//! applying Events to the GameState, as an arrangement is not a transition and wakes no trigger: the
//! hands are put back in the deck, both Players' first Turns are over, and each test brings the cards
//! it needs into the zones it needs. Turn 1, seat 0 acts, in the Main Phase, with one active DON!!
//! card. Seat 0 plays deck A (`marshal_veyra`, power 5000, 4 Life cards) and seat 1 deck B
//! (`keeper_odran`, power 5000, 5 Life cards), but for the own-first-Turn test, where both seats play
//! deck A, which holds all five Characters with these keywords.
//!
//! The Event Traces are asserted whole, as literals read off the rules of the ticket.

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
    Action, ActiveChange, Answer, BoundCard, CardInstanceId, DeclarativeRuleset, Event,
    LastingEffect, Loss, LossReason, ObservedEvent, Rejection, StackItem, StackSource, Viewer,
};
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, DurationId, FieldName, FieldValue, MomentId, ParamName, PlayerStateId, WinConditionId,
};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const DECK_A: &str = include_str!("fixtures/leader-deck-a-v12.yaml");
const DECK_B: &str = include_str!("fixtures/leader-deck-b-v12.yaml");

// ---- helpers

/// The real Leader Ruleset with the catalog text `catalog` and the sample decks `decks`, one per
/// seat.
fn loaded(catalog: &str, decks: [&str; 2]) -> (DeclarativeRuleset, Vec<DeckList>) {
    let definition = load_ruleset_definition(RULESET).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, catalog).expect("the catalog loads");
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

/// The real Leader Ruleset with the real catalog and the sample decks `decks`.
fn real_with(decks: [&str; 2]) -> (DeclarativeRuleset, Vec<DeckList>) {
    loaded(CATALOG, decks)
}

/// The real Leader Ruleset with deck A for seat 0 and deck B for seat 1.
fn real() -> (DeclarativeRuleset, Vec<DeckList>) {
    real_with([DECK_A, DECK_B])
}

/// As `real`, over a catalog whose text `shipped`, found once, is `edited`.
fn real_with_catalog_edit(shipped: &str, edited: &str) -> (DeclarativeRuleset, Vec<DeckList>) {
    assert_eq!(
        CATALOG.matches(shipped).count(),
        1,
        "the catalog holds `{shipped}` once"
    );
    loaded(&CATALOG.replace(shipped, edited), [DECK_A, DECK_B])
}

/// The scene over a new Game of `decks`.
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

fn block(blocker: CardInstanceId) -> Action {
    declared(1, "block", &[blocker])
}

/// Seat 1 counters with `card`, which helps its Leader or Character `helped`.
fn counter(card: CardInstanceId, helped: CardInstanceId) -> Action {
    declared(1, "counter", &[card, helped])
}

fn pass(seat: u32) -> Action {
    Action::Pass { player: p(seat) }
}

fn pass_turn(seat: u32) -> Action {
    declared(seat, "pass_turn", &[])
}

/// The Event of the Player state `state` of the attacking Player, seat 0, taking `value`.
fn battle(state: &str, value: FieldValue) -> Event {
    Event::PlayerStateChanged {
        player: p(0),
        state: PlayerStateId::new(state),
        value,
    }
}

/// The last effect of every attack that leaves the Battle as it found it: `attacking` falls.
fn battle_cleared() -> Event {
    battle("attacking", FieldValue::Bool(false))
}

fn bound(param: &str, card: CardInstanceId, zone_id: &str) -> BoundCard {
    BoundCard {
        param: ParamName::new(param),
        card,
        zone: zone(zone_id),
        left: false,
    }
}

/// The Stack Item of seat 0's attack by the Character `attacker` on `target` in `target_zone`.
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

/// The Stack Item of seat 1's counter with `card`, which the cost moved to the trash, helping its
/// Leader `helped`.
fn counter_item(card: CardInstanceId, helped: CardInstanceId) -> StackItem {
    StackItem {
        controller: p(1),
        source: StackSource::Action(ActionId::new("counter")),
        bound: vec![
            bound("card", card, "trash"),
            bound("helped", helped, "leader_area"),
        ],
    }
}

/// The resolution of an attack by a Character of seat 0 on the Leader of seat 1.
fn hit_resolves(attacker: CardInstanceId, leader: CardInstanceId) -> Event {
    Event::ItemResolved {
        item: attack_item(attacker, leader, "leader_area"),
    }
}

fn empty_life_draw() -> Event {
    Event::DrawFromEmptyZone {
        player: p(1),
        zone: zone("life_area"),
    }
}

fn life_out() -> Loss {
    Loss {
        player: p(1),
        reason: LossReason::WinCondition(WinConditionId::new("life_out")),
    }
}

fn no_alternative(param: &str, card: CardInstanceId) -> Rejection {
    Rejection::NoAlternativeMatched {
        param: ParamName::new(param),
        card,
    }
}

/// The Answer by which seat 1 takes a damaged Life card: its Leader (ADR-0091).
fn took(leader: CardInstanceId) -> Event {
    Event::DecisionAnswered {
        player: p(1),
        answer: Answer::Card(leader),
    }
}

/// Whether `event` is damage, or the loss a hit on an empty Life area is.
fn touches_life(event: &Event) -> bool {
    match event {
        Event::CardMoved { from, .. } => from == &zone("life_area"),
        Event::DrawFromEmptyZone { .. } | Event::GameEnded { .. } => true,
        _ => false,
    }
}

impl Game<'_> {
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

    /// The Legal Actions that are the declared action `id`.
    fn listed(&self, id: &str) -> Vec<Action> {
        self.legal()
            .into_iter()
            .filter(
                |action| matches!(action, Action::Declared { action, .. } if action.as_str() == id),
            )
            .collect()
    }

    fn leader(&self, seat: u32) -> CardInstanceId {
        self.top(seat, "leader_area")
    }

    /// Puts Life cards of `seat` back in the deck, from the top, until `count` are left.
    fn leave_life(&mut self, seat: u32, count: usize) {
        while self.zone(seat, "life_area").len() > count {
            let card = self.top(seat, "life_area");
            self.arrange(vec![moved(card, seat, "life_area", "deck")]);
        }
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

    /// Seat 0 attacks and seat 1 passes: the Events of the Pass, which resolves the attack.
    fn hit(&mut self, attacker: CardInstanceId, target: CardInstanceId) -> Vec<Event> {
        self.act(attack(0, attacker, target));
        self.act_and_take(pass(1))
    }
}

// ---- [Double Attack]

#[test]
fn a_double_attack_hit_moves_two_life_cards_one_after_the_other() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let boar = game.bring("twin_boar", 0, "character_area");
    let leader = game.leader(1);
    let life = game.zone(1, "life_area");
    assert_eq!(life.len(), 5);
    let exactly_two = {
        let mut two = game.clone();
        two.leave_life(1, 2);
        two
    };

    assert_eq!(
        game.hit(boar, leader),
        vec![
            hit_resolves(boar, leader),
            moved(life[4], 1, "life_area", "damage_area"),
            took(game.leader(1)),
            moved(life[4], 1, "damage_area", "hand"),
            moved(life[3], 1, "life_area", "damage_area"),
            took(game.leader(1)),
            moved(life[3], 1, "damage_area", "hand"),
            battle_end_reached(0),
            battle_cleared(),
        ]
    );
    assert_eq!(game.zone(1, "life_area"), life[..3].to_vec());
    assert_eq!(game.zone(1, "hand").len(), 2);
    assert!(game.state.outcome().is_none());

    // With exactly 2 Life cards both move, the Life area is at 0 and the Game goes on.
    let mut game = exactly_two;
    let life = game.zone(1, "life_area");
    assert_eq!(life.len(), 2);
    assert_eq!(
        game.hit(boar, leader),
        vec![
            hit_resolves(boar, leader),
            moved(life[1], 1, "life_area", "damage_area"),
            took(game.leader(1)),
            moved(life[1], 1, "damage_area", "hand"),
            moved(life[0], 1, "life_area", "damage_area"),
            took(game.leader(1)),
            moved(life[0], 1, "damage_area", "hand"),
            battle_end_reached(0),
            battle_cleared(),
        ]
    );
    assert!(game.zone(1, "life_area").is_empty());
    assert!(game.state.outcome().is_none());
    assert!(game.legal().contains(&pass_turn(0)));
}

#[test]
fn a_double_attack_hit_on_exactly_1_life_card_moves_it_and_the_game_goes_on() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let boar = game.bring("twin_boar", 0, "character_area");
    let second = game.bring("twin_boar", 0, "character_area");
    let mole = game.bring("tinker_mole", 0, "character_area");
    let leader = game.leader(1);
    game.leave_life(1, 1);
    let only = game.top(1, "life_area");

    assert_eq!(
        game.hit(boar, leader),
        vec![
            hit_resolves(boar, leader),
            moved(only, 1, "life_area", "damage_area"),
            took(game.leader(1)),
            moved(only, 1, "damage_area", "hand"),
            battle_end_reached(0),
            battle_cleared(),
        ],
        "one card: no empty draw and no loss"
    );
    assert!(game.zone(1, "life_area").is_empty());
    assert!(game.state.outcome().is_none());

    // The attacker's Main Phase goes on: they may use an ability, attack again and end the Turn.
    assert_eq!(game.state.active_player(), p(0));
    assert!(game.legal().contains(&pass_turn(0)));
    assert!(game.legal().contains(&activate(mole)));
    game.act(activate(mole));

    // The next winning hit finds no Life card and wins.
    assert_eq!(
        game.hit(second, leader),
        vec![
            hit_resolves(second, leader),
            empty_life_draw(),
            battle_end_reached(0),
            battle_cleared(),
            Event::GameEnded {
                losses: vec![life_out()],
            },
        ]
    );
}

#[test]
fn a_double_attack_hit_on_an_empty_life_area_loses_once() {
    let (ruleset, decks) = real();
    let mut start = new_game(&ruleset, &decks);
    let boar = start.bring("twin_boar", 0, "character_area");
    let maw = start.bring("storm_maw", 0, "character_area");
    let leader = start.leader(1);
    start.leave_life(1, 0);

    for attacker in [boar, maw] {
        let mut game = start.clone();
        assert_eq!(
            game.hit(attacker, leader),
            vec![
                hit_resolves(attacker, leader),
                empty_life_draw(),
                battle_end_reached(0),
                battle_cleared(),
                Event::GameEnded {
                    losses: vec![life_out()],
                },
            ],
            "one empty draw and one loss"
        );
        let outcome = game.state.outcome().expect("the Game ended");
        assert_eq!(outcome.losses(), [life_out()]);
        assert_eq!(outcome.winners(), [p(0)]);
    }
}

#[test]
fn a_double_attack_that_loses_the_comparison_or_hits_a_character_moves_no_life_card() {
    let (ruleset, decks) = real();
    let mut start = new_game(&ruleset, &decks);
    let boar = start.bring("twin_boar", 0, "character_area");
    let golem = start.bring("quartz_golem", 1, "character_area");
    let imp = start.bring("pebble_imp", 1, "hand");
    let leader = start.leader(1);
    let life = start.zone(1, "life_area");
    let before = start.events.len();

    // The comparison is lost: 6000 against the Leader's 5000 and a counter of 2000.
    let mut failed = start.clone();
    failed.act(attack(0, boar, leader));
    failed.act(counter(imp, leader));
    failed.act(pass(0));
    failed.act(pass(1));

    // The target is a rested Character, which is K.O.'d.
    let mut character = start.clone();
    character.arrange(vec![set(golem, "tapped", true)]);
    character.hit(boar, golem);

    // The attack on the Leader is blocked: the blocker is K.O.'d.
    let mut blocked = start.clone();
    blocked.act(attack(0, boar, leader));
    blocked.act(block(golem));
    blocked.act(pass(0));
    blocked.act(pass(1));

    for (game, what, hand) in [
        (failed, "a failed attack", vec![]),
        (character, "a Character target", vec![imp]),
        (blocked, "a blocked attack", vec![imp]),
    ] {
        assert!(game.state.stack().is_empty(), "{what}: the Battle is over");
        assert_eq!(game.zone(1, "life_area"), life, "{what}");
        assert_eq!(game.zone(1, "hand"), hand, "{what}");
        let damage: Vec<&Event> = game.events[before..]
            .iter()
            .filter(|event| touches_life(event))
            .collect();
        assert!(damage.is_empty(), "{what}: {damage:?}");
        assert!(game.state.outcome().is_none(), "{what}");
    }
}

// ---- [Banish]

#[test]
fn a_banish_hit_moves_the_life_card_to_the_trash_where_both_players_see_it() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let shrike = game.bring("cinder_shrike", 0, "character_area");
    // 4000 and 1 DON!! card against the Leader's 5000.
    game.give(0, shrike, 1);
    let leader = game.leader(1);
    let top = game.top(1, "life_area");
    let definition = game
        .state
        .card(top)
        .expect("the Life card")
        .definition()
        .clone();
    let hand = game.zone(1, "hand");
    game.act(attack(0, shrike, leader));

    let mut observers = [0, 1].map(|seat| {
        let observer = ruleset
            .observer(Viewer::Player(p(seat)), &game.empty, &game.events)
            .expect("the Observer is built");
        assert_eq!(
            observer.observed_card(top),
            None,
            "seat {seat} has not seen the Life card"
        );
        observer
    });

    let previous = game.state.clone();
    let action = pass(1);
    let transition = ruleset
        .transition(&previous, &action)
        .expect("the defender passes");
    assert_eq!(
        transition.trace.events(),
        [
            hit_resolves(shrike, leader),
            moved(top, 1, "life_area", "trash"),
            battle_end_reached(0),
            battle_cleared(),
        ]
    );

    for (seat, observer) in observers.iter_mut().enumerate() {
        let step = ruleset
            .follow_transition(observer, &previous, &action, &transition)
            .expect("the Pass is followed");
        let seen = observer
            .observed_card(top)
            .unwrap_or_else(|| panic!("seat {seat} sees the banished card"));
        assert!(
            step.events.iter().any(|event| matches!(
                event,
                ObservedEvent::CardMovedIntoSight {
                    card, player, from, to, definition: shown, ..
                } if *card == seen
                    && *player == p(1)
                    && from == &zone("life_area")
                    && to == &zone("trash")
                    && shown == &definition
            )),
            "seat {seat}: {:?}",
            step.events
        );
        let trash = step
            .state
            .zone(p(1), &zone("trash"))
            .expect("the trash is observed");
        assert_eq!(trash.cards(), Some(&[seen][..]), "seat {seat}");
        assert_eq!(
            step.state.card(seen).expect("a visible card").definition(),
            &definition,
            "seat {seat}"
        );
    }

    game.state = transition.state;
    assert_eq!(game.zone(1, "trash"), vec![top]);
    assert_eq!(game.zone(1, "hand"), hand);
    game.assert_new_card(top, false, "banished");
}

#[test]
fn a_banish_double_attack_moves_both_life_cards_to_the_trash() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let maw = game.bring("storm_maw", 0, "character_area");
    let leader = game.leader(1);
    let life = game.zone(1, "life_area");
    let one_left = {
        let mut one = game.clone();
        one.leave_life(1, 1);
        one
    };

    assert_eq!(
        game.hit(maw, leader),
        vec![
            hit_resolves(maw, leader),
            moved(life[4], 1, "life_area", "trash"),
            moved(life[3], 1, "life_area", "trash"),
            battle_end_reached(0),
            battle_cleared(),
        ]
    );
    assert_eq!(game.zone(1, "trash"), vec![life[4], life[3]]);
    assert_eq!(game.zone(1, "life_area"), life[..3].to_vec());
    assert!(game.zone(1, "hand").is_empty());

    // Against exactly 1 Life card it goes to the trash and the Game goes on.
    let mut game = one_left;
    let only = game.top(1, "life_area");
    assert_eq!(
        game.hit(maw, leader),
        vec![
            hit_resolves(maw, leader),
            moved(only, 1, "life_area", "trash"),
            battle_end_reached(0),
            battle_cleared(),
        ]
    );
    assert_eq!(game.zone(1, "trash"), vec![only]);
    assert!(game.zone(1, "hand").is_empty());
    assert!(game.state.outcome().is_none());
}

// ---- [Unblockable]

#[test]
fn an_unblockable_attack_cannot_be_blocked_and_can_be_countered() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let adder = game.bring("mist_adder", 0, "character_area");
    // 3000 and 2 DON!! cards: a hit on the Leader's 5000 unless it is countered.
    game.give(0, adder, 2);
    let golem = game.bring("quartz_golem", 1, "character_area");
    let imp = game.bring("pebble_imp", 1, "hand");
    let leader = game.leader(1);
    let life = game.zone(1, "life_area");

    // The Block Step ends in the attack's own transition, before the defender has Priority.
    assert_eq!(
        game.act(attack(0, adder, leader)),
        vec![
            set(adder, "tapped", true),
            battle("attacking", FieldValue::Bool(true)),
            Event::ItemPushed {
                item: attack_item(adder, leader, "leader_area"),
            },
            battle("block_step_over", FieldValue::Bool(true)),
        ]
    );
    assert_eq!(game.state.priority(), Some(p(1)));
    assert_eq!(game.value(golem, "tapped"), FieldValue::Bool(false));
    assert_eq!(game.listed("block"), []);
    assert_eq!(
        game.legal(),
        vec![pass(1), counter(imp, leader), counter(imp, golem)]
    );
    game.assert_refused(
        &block(golem),
        Rejection::WhereConditionNotMet {
            param: ParamName::new("blocker"),
            card: golem,
        },
    );

    let mut unanswered = game.clone();
    let top = unanswered.top(1, "life_area");
    assert!(unanswered
        .act_and_take(pass(1))
        .contains(&moved(top, 1, "damage_area", "hand")));

    assert_eq!(
        game.act(counter(imp, leader)),
        vec![
            moved(imp, 1, "hand", "trash"),
            Event::ItemPushed {
                item: counter_item(imp, leader),
            },
        ]
    );
    game.act(pass(0));
    assert_eq!(
        game.act(pass(1)),
        vec![
            hit_resolves(adder, leader),
            battle_end_reached(0),
            Event::LastingEffectEnded {
                effect: LastingEffect {
                    card: leader,
                    controller: p(1),
                    duration: DurationId::new("battle"),
                    change: ActiveChange::Modify {
                        field: FieldName::new("power"),
                        amount: 2000,
                    },
                    turn: game.state.turn_number().expect("a Turn is in progress"),
                },
            },
            battle("block_step_over", FieldValue::Bool(false)),
            battle_cleared(),
        ]
    );
    assert_eq!(game.zone(1, "life_area"), life, "the counter saved the hit");
}

#[test]
fn a_block_is_possible_again_after_an_unblockable_attack() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let adder = game.bring("mist_adder", 0, "character_area");
    let boar = game.bring("twin_boar", 0, "character_area");
    let golem = game.bring("quartz_golem", 1, "character_area");
    let leader = game.leader(1);

    assert_eq!(
        game.hit(adder, leader),
        vec![
            hit_resolves(adder, leader),
            battle_end_reached(0),
            battle("block_step_over", FieldValue::Bool(false)),
            battle_cleared(),
        ]
    );
    assert_eq!(
        game.state
            .player_state_value(p(0), &PlayerStateId::new("block_step_over")),
        Some(&FieldValue::Bool(false))
    );

    game.act(attack(0, boar, leader));
    assert_eq!(game.listed("block"), [block(golem)]);
    let events = game.act(block(golem));
    assert_eq!(
        events[..2],
        [
            set(golem, "tapped", true),
            battle("block_step_over", FieldValue::Bool(true)),
        ]
    );
}

// ---- [Rush: Character]

#[test]
fn a_rush_character_character_attacks_a_rested_character_and_not_the_leader_on_the_turn_it_was_played(
) {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let jackal = game.bring("dune_jackal", 0, "hand");
    let rested = game.bring("quartz_golem", 1, "character_area");
    game.use_up(rested);
    let active = game.bring("pebble_imp", 1, "character_area");
    let leader = game.leader(1);
    // With the 1 of Turn 1, the 3 DON!! cards it costs.
    game.add_don(0, 2);
    game.act(play(jackal));
    assert_eq!(
        game.value(jackal, "recently_played"),
        FieldValue::Bool(true)
    );

    let of_the_jackal: Vec<Action> = game
        .listed("attack")
        .into_iter()
        .filter(|action| {
            [leader, rested, active]
                .iter()
                .any(|&target| *action == attack(0, jackal, target))
        })
        .collect();
    assert_eq!(of_the_jackal, [attack(0, jackal, rested)]);
    game.assert_refused(&attack(0, jackal, leader), no_alternative("target", leader));
    game.assert_refused(&attack(0, jackal, active), no_alternative("target", active));

    // The attack on the rested Character is accepted and K.O.'s it: 4000 against 3000.
    let events = game.hit(jackal, rested);
    assert!(
        events.contains(&moved(rested, 1, "character_area", "trash")),
        "{events:?}"
    );
}

#[test]
fn a_rush_character_character_attacks_the_leader_on_its_next_turn() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let jackal = game.bring("dune_jackal", 0, "hand");
    let leader = game.leader(1);
    game.add_don(0, 2);
    game.act(play(jackal));
    game.act(pass_turn(0));
    game.act(pass_turn(1));
    assert_eq!(game.state.active_player(), p(0));
    // 4000 and 1 DON!! card against the Leader's 5000.
    game.give(0, jackal, 1);
    let top = game.top(1, "life_area");

    assert!(game.listed("attack").contains(&attack(0, jackal, leader)));
    assert_eq!(
        game.hit(jackal, leader),
        vec![
            hit_resolves(jackal, leader),
            moved(top, 1, "life_area", "damage_area"),
            took(game.leader(1)),
            moved(top, 1, "damage_area", "hand"),
            battle_end_reached(0),
            battle_cleared(),
        ]
    );
}

// ---- each Player's own first Turn

#[test]
fn no_attack_keyword_works_on_its_owners_first_turn() {
    // Both seats play deck A, which holds all five Characters with these keywords.
    let (ruleset, decks) = real_with([DECK_A, DECK_A]);
    // Turn 1 is seat 0's own first Turn, Turn 2 is seat 1's.
    for (turn, seat) in [(1, 0), (2, 1)] {
        // Seed 2: with it neither seat has a card of this scene among its Life cards.
        let creation = ruleset
            .create_game(&decks, Seed(2))
            .expect("the decks create a game");
        let mut game = Game::arranged(&ruleset, creation);
        for player in 0..2 {
            game.arrange(vec![Event::PlayerStateChanged {
                player: p(player),
                state: PlayerStateId::new("first_turn_over"),
                value: FieldValue::Bool(false),
            }]);
        }
        if turn == 2 {
            game.act(pass_turn(0));
        }
        assert_eq!(game.state.turn_number().map(|t| t.get()), Some(turn));
        assert_eq!(game.state.active_player(), p(seat));
        let other = 1 - seat;

        let jackal = game.bring("dune_jackal", seat, "hand");
        let mut attackers: Vec<CardInstanceId> =
            ["mist_adder", "cinder_shrike", "twin_boar", "storm_maw"]
                .iter()
                .map(|definition| game.bring(definition, seat, "character_area"))
                .collect();
        let rested = game.bring("pebble_imp", other, "character_area");
        game.arrange(vec![set(rested, "tapped", true)]);
        let leader = game.leader(other);
        game.add_don(seat, 3 - game.zone(seat, "cost_area").len());
        game.act(declared(seat, "play_character", &[jackal]));
        attackers.push(jackal);
        attackers.push(game.leader(seat));

        assert_eq!(
            game.listed("attack"),
            [],
            "turn {turn}: no attack is listed"
        );
        for &attacker in &attackers {
            for target in [leader, rested] {
                game.assert_refused(
                    &attack(seat, attacker, target),
                    no_alternative("attacker", attacker),
                );
            }
        }
    }
}

// ---- the others are as before

#[test]
fn a_rush_attacker_and_the_leader_still_attack_a_leader() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let hound = game.bring("spark_hound", 0, "hand");
    let own = game.leader(0);
    let leader = game.leader(1);
    game.act(play(hound));

    // [Rush], on its Turn of play: 2000 and 3 DON!! cards against 5000.
    game.give(0, hound, 3);
    assert!(game.listed("attack").contains(&attack(0, hound, leader)));
    let top = game.top(1, "life_area");
    assert_eq!(
        game.hit(hound, leader),
        vec![
            hit_resolves(hound, leader),
            moved(top, 1, "life_area", "damage_area"),
            took(game.leader(1)),
            moved(top, 1, "damage_area", "hand"),
            battle_end_reached(0),
            battle_cleared(),
        ]
    );

    // The Leader, which is never played: 5000 against 5000.
    assert!(game.listed("attack").contains(&attack(0, own, leader)));
    let top = game.top(1, "life_area");
    game.act(attack(0, own, leader));
    let events = game.act_and_take(pass(1));
    assert!(
        events.contains(&moved(top, 1, "damage_area", "hand")),
        "{events:?}"
    );
    assert_eq!(game.zone(1, "life_area").len(), 3, "one card for each hit");
    assert!(game.state.outcome().is_none());
}

// ---- keywords that no shipped card combines

#[test]
fn a_character_with_rush_and_rush_character_attacks_the_leader_on_the_turn_it_was_played() {
    let (ruleset, decks) = real_with_catalog_edit(
        "rush: false, rush_character: true",
        "rush: true, rush_character: true",
    );
    let mut game = new_game(&ruleset, &decks);
    let jackal = game.bring("dune_jackal", 0, "hand");
    let leader = game.leader(1);
    // With the 1 of Turn 1, the 3 DON!! cards it costs, and 1 to give: 5000 against 5000.
    game.add_don(0, 2);
    game.act(play(jackal));
    assert_eq!(
        game.value(jackal, "recently_played"),
        FieldValue::Bool(true)
    );
    game.give(0, jackal, 1);
    let top = game.top(1, "life_area");

    assert!(game.listed("attack").contains(&attack(0, jackal, leader)));
    assert_eq!(
        game.hit(jackal, leader),
        vec![
            hit_resolves(jackal, leader),
            moved(top, 1, "life_area", "damage_area"),
            took(game.leader(1)),
            moved(top, 1, "damage_area", "hand"),
            battle_end_reached(0),
            battle_cleared(),
        ]
    );
}

#[test]
fn a_leader_with_double_attack_and_banish_sends_two_life_cards_to_the_trash() {
    let (ruleset, decks) = real_with_catalog_edit(
        "life: 4, double_attack: false, banish: false",
        "life: 4, double_attack: true, banish: true",
    );
    let mut game = new_game(&ruleset, &decks);
    let own = game.leader(0);
    let leader = game.leader(1);
    let life = game.zone(1, "life_area");

    // 5000 against 5000.
    let item = StackItem {
        controller: p(0),
        source: StackSource::Action(ActionId::new("attack")),
        bound: vec![
            bound("attacker", own, "leader_area"),
            bound("target", leader, "leader_area"),
        ],
    };
    assert_eq!(
        game.hit(own, leader),
        vec![
            Event::ItemResolved { item },
            moved(life[4], 1, "life_area", "trash"),
            moved(life[3], 1, "life_area", "trash"),
            battle_end_reached(0),
            battle_cleared(),
        ]
    );
    assert_eq!(game.zone(1, "trash"), vec![life[4], life[3]]);
    assert_eq!(game.zone(1, "life_area"), life[..3].to_vec());
    assert!(game.zone(1, "hand").is_empty());
}
