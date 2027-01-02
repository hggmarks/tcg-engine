//! Acceptance tests for ticket [63] (ADR-0069, ADR-0070, ADR-0071): the Leader Ruleset
//! (`rulesets/leader-ruleset/`), loaded from its real files with its real catalog and the v12 sample
//! decks, kept as fixtures (ADR-0098; the test of the files loads the shipped decks),
//! in the terms and numbers of ADR-0081. One test for each rule of v0 that is not the Small
//! Ruleset's: the Leader attacks, no Player attacks on their own first Turn, the starting Player
//! places 1 DON!! card on Turn 1 and 2 after, Life cards are dealt at setup and seen by nobody, a
//! winning hit moves the top Life card to the hand once its owner takes it (ADR-0091), and a winning
//! hit on an empty Life area loses.
//! The tests of ticket [70] at the end assert the scale of power and counter and the order of the
//! Refresh, Draw and DON!! Phases.
//!
//! The Leaders of the sample decks are `marshal_veyra` (power 5000, life 4, seat 0) and
//! `keeper_odran` (power 5000, life 5, seat 1). The tests that need a Leader of life 0 or 1 load the real ruleset with
//! the real catalog plus two test-only Leaders appended to its text, and a sample deck whose Leader
//! is replaced. A test that needs a card in an opening hand finds the Seed whose Opening Position
//! holds it, and asserts that it does.

#[path = "common/liveness.rs"]
mod liveness;
#[path = "common/opening.rs"]
mod opening;

use opening::keep_opening_hands;
use tcg_engine::card_catalog::CardEffect;
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Answer, Argument, BoundCard, CardInstanceId, DeclarativeRuleset, Event, GameCreation,
    GameState, Loss, LossReason, ObservedEvent, Rejection, StackItem, StackSource, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{EventTrace, LegalActions, Observations, Ruleset, Transition};
use tcg_engine::ruleset_definition::{
    ActionId, CardTypeId, DeckInputId, FieldName, FieldValue, MomentId, ParamName, PhaseId,
    PlayerStateId, StateName, WinConditionId, ZoneId,
};
use tcg_engine::turn::TurnNumber;
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const DECK_A: &str = include_str!("fixtures/leader-deck-a-v12.yaml");
const DECK_B: &str = include_str!("fixtures/leader-deck-b-v12.yaml");
const SHIPPED_DECK_A: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-a.yaml");
const SHIPPED_DECK_B: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-b.yaml");

/// Two Leaders that exist for these tests only: `bare_leader` has no life at all and
/// `single_leader` one life card; both have power 1000, so a Leader of the sample decks (power 5000)
/// wins every hit on them.
const TEST_LEADERS: &str = "  - { id: bare_leader,   type: leader, fields: { name: \"Bare Leader\",   power: 1000, life: 0, double_attack: false, banish: false, rush: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] } }
  - { id: single_leader, type: leader, fields: { name: \"Single Leader\", power: 1000, life: 1, double_attack: false, banish: false, rush: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] } }
";

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

/// The Event of the Moment `moment`, reached for `seat`'s Player (ADR-0096).
fn reached(seat: u32, moment: &str) -> Event {
    Event::MomentReached {
        player: p(seat),
        moment: MomentId::new(moment),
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

fn pass_turn(player: u32) -> Action {
    declared(player, "pass_turn", &[])
}

fn play(player: u32, card: CardInstanceId) -> Action {
    declared(player, "play_character", &[card])
}

fn give_don(player: u32, don: CardInstanceId, host: CardInstanceId) -> Action {
    declared(player, "give_don", &[don, host])
}

fn counter(player: u32, card: CardInstanceId, helped: CardInstanceId) -> Action {
    declared(player, "counter", &[card, helped])
}

fn attack(player: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    declared(player, "attack", &[attacker, target])
}

fn load_with(catalog: &str, decks: [&str; 2]) -> (DeclarativeRuleset, Vec<DeckList>) {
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

/// The real Leader Ruleset with its two sample decks.
fn real() -> (DeclarativeRuleset, Vec<DeckList>) {
    load_with(CATALOG, [DECK_A, DECK_B])
}

/// The real ruleset with the test-only Leaders appended to the catalog, and the sample decks with
/// the Leaders `leaders` (ids of `TEST_LEADERS` or of the real catalog).
fn with_leaders(leaders: [&str; 2]) -> (DeclarativeRuleset, Vec<DeckList>) {
    let catalog = format!("{CATALOG}{TEST_LEADERS}");
    let deck_a = edit(
        DECK_A,
        "{ card: marshal_veyra, count: 1 }",
        &format!("{{ card: {}, count: 1 }}", leaders[0]),
    );
    let deck_b = edit(
        DECK_B,
        "{ card: keeper_odran, count: 1 }",
        &format!("{{ card: {}, count: 1 }}", leaders[1]),
    );
    load_with(&catalog, [&deck_a, &deck_b])
}

/// A new Game in which both Players kept their opening hands: its opening is the position at the
/// first Turn, with every Event since the Empty GameState.
fn create(ruleset: &DeclarativeRuleset, decks: &[DeckList], seed: u64) -> GameCreation {
    let creation = ruleset
        .create_game(decks, Seed(seed))
        .expect("the decks create a game");
    let (state, events) = keep_opening_hands(ruleset, &creation.opening);
    GameCreation {
        empty: creation.empty,
        opening: Transition {
            state,
            trace: EventTrace::new(events),
        },
    }
}

/// The first Game, over Seeds 0.., whose Opening Position satisfies `wanted`.
fn find_game(
    ruleset: &DeclarativeRuleset,
    decks: &[DeckList],
    wanted: impl Fn(&GameState) -> bool,
) -> GameCreation {
    (0..2_000)
        .map(|seed| create(ruleset, decks, seed))
        .find(|creation| wanted(&creation.opening.state))
        .expect("some Seed gives the opening hands the test needs")
}

fn take(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    action: &Action,
) -> Transition<GameState, Event> {
    ruleset
        .transition(state, action)
        .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"))
}

/// An attack taken through its window (ADR-0074): the `attack` Action pushes its item, the
/// defender's `Pass` resolves it and the defender takes each Life card it moved (ADR-0091). `events` are those of the attack's own rules, as they were when the
/// attack resolved in the Action itself: the cost's tap, then what the resolution does, without the
/// window's bookkeeping (`ItemPushed`, `ItemResolved` and the Battle's Player state), which
/// `leader_battle.rs` asserts, and without the pause at the question. `state` is the state after
/// the last Action.
struct Attacked {
    events: Vec<Event>,
    state: GameState,
    /// Each Action taken, the GameState it was taken in and its Transition, in order.
    steps: Vec<(Action, GameState, Transition<GameState, Event>)>,
}

fn take_attack(ruleset: &DeclarativeRuleset, state: &GameState, action: &Action) -> Attacked {
    let Action::Declared { player, .. } = action else {
        panic!("an attack is a Declared Action: {action:?}");
    };
    let defender = Action::Pass {
        player: p(1 - player.0),
    };
    let mut events = Vec::new();
    let mut steps = Vec::new();
    let mut current = state.clone();
    let mut run = |step: Action, current: &mut GameState| {
        let transition = take(ruleset, current, &step);
        events.extend(transition.trace.events().iter().cloned());
        let next = transition.state.clone();
        steps.push((step, std::mem::replace(current, next), transition));
    };
    run(action.clone(), &mut current);
    run(defender, &mut current);
    // Each Life card the hit moved is taken: the Leader of its owner (ADR-0091).
    while let Some(decider) = current.pending_decision().map(|pending| pending.decider()) {
        if cards_in(&current, decider.0, "damage_area").is_empty() {
            break;
        }
        let take_it = Action::Answer {
            player: decider,
            answer: Answer::Card(leader_of(&current, decider.0)),
        };
        run(take_it, &mut current);
    }
    events.retain(|event| {
        !matches!(
            event,
            Event::PlayerStateChanged { state, .. } if state.as_str() != "first_turn_over"
        ) && !matches!(event, Event::ItemPushed { .. } | Event::ItemResolved { .. })
            && !matches!(event, Event::DecisionPending { .. })
    });
    Attacked {
        events,
        state: current,
        steps,
    }
}

/// Each Active Player passes the Turn, in turn, until Turn `turn` begins.
fn pass_to_turn(ruleset: &DeclarativeRuleset, state: &GameState, turn: u32) -> GameState {
    let mut state = state.clone();
    while state.turn_number().map(TurnNumber::get) < Some(turn) {
        let player = state.active_player();
        state = take(ruleset, &state, &pass_turn(player.0)).state;
    }
    state
}

fn cards_in(state: &GameState, seat: u32, zone_id: &str) -> Vec<CardInstanceId> {
    state
        .zone(p(seat), &zone(zone_id))
        .expect("the zone exists")
        .to_vec()
}

/// The Answer by which seat 1 takes a damaged Life card: its Leader (ADR-0091).
fn took(leader: CardInstanceId) -> Event {
    Event::DecisionAnswered {
        player: p(1),
        answer: Answer::Card(leader),
    }
}

fn leader_of(state: &GameState, seat: u32) -> CardInstanceId {
    let leaders = cards_in(state, seat, "leader_area");
    assert_eq!(leaders.len(), 1, "seat {seat} has one Leader");
    leaders[0]
}

/// An int field of the Card Definition of `card`.
fn stat(ruleset: &DeclarativeRuleset, state: &GameState, card: CardInstanceId, field: &str) -> i64 {
    let instance = state.card(card).expect("the card exists");
    let definition = ruleset
        .catalog()
        .card(instance.definition())
        .expect("the definition is in the catalog");
    match definition.field(&FieldName::new(field)) {
        Some(FieldValue::Int(value)) => *value,
        other => panic!("`{field}` is not an int: {other:?}"),
    }
}

/// Whether `card` is a Character, and not a Stage.
fn is_character(ruleset: &DeclarativeRuleset, state: &GameState, card: CardInstanceId) -> bool {
    let instance = state.card(card).expect("the card exists");
    ruleset
        .catalog()
        .card(instance.definition())
        .is_some_and(|definition| definition.card_type().as_str() == "character")
}

/// The Characters of the hand of `seat` that cost at most `cost`, in hand order.
fn cheap_characters(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    seat: u32,
    cost: i64,
) -> Vec<CardInstanceId> {
    cards_in(state, seat, "hand")
        .into_iter()
        .filter(|&card| is_character(ruleset, state, card))
        .filter(|&card| stat(ruleset, state, card, "cost") <= cost)
        .collect()
}

fn tapped(card: CardInstanceId) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("tapped"),
        value: FieldValue::Bool(true),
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

fn loss(seat: u32, reason: &str) -> Loss {
    Loss {
        player: p(seat),
        reason: LossReason::WinCondition(WinConditionId::new(reason)),
    }
}

/// The Rejection of an attacker that fits no alternative of the `attacker` param.
fn no_attacker(card: CardInstanceId) -> Rejection {
    Rejection::NoAlternativeMatched {
        param: ParamName::new("attacker"),
        card,
    }
}

/// Whether the Legal Actions of the state hold a Declared `attack`, and which cards it names.
fn attacks_listed(ruleset: &DeclarativeRuleset, state: &GameState) -> Vec<Action> {
    ruleset
        .legal_actions(state)
        .into_iter()
        .filter(|action| {
            matches!(action, Action::Declared { action, .. } if action == &ActionId::new("attack"))
        })
        .collect()
}

fn viewer(seat: u32) -> Viewer {
    Viewer::Player(p(seat))
}

// ---- the files

#[test]
fn the_leader_ruleset_and_its_sample_decks_load() {
    let (ruleset, decks) = load_with(CATALOG, [SHIPPED_DECK_A, SHIPPED_DECK_B]);
    assert_eq!(ruleset.definition().meta().id().as_str(), "leader");
    assert_eq!(ruleset.definition().meta().version().get(), 15);
    assert_eq!(decks.len(), 2);

    // The ids, whole and in declared order (ADR-0081): an id left from before the rename fails here.
    let definition = ruleset.definition();
    let zones: Vec<&str> = definition.zones().iter().map(|z| z.id().as_str()).collect();
    assert_eq!(
        zones,
        [
            "deck",
            "hand",
            "character_area",
            "trash",
            "don_deck",
            "cost_area",
            "leader_area",
            "life_area",
            "given_don",
            "stage_area",
            "damage_area",
            "trigger_area",
        ]
    );
    let card_types: Vec<(&str, Vec<&str>)> = definition
        .card_types()
        .iter()
        .map(|card_type| {
            let states = card_type.instance_state();
            (
                card_type.id().as_str(),
                states.iter().map(|state| state.name().as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        card_types,
        [
            (
                "leader",
                vec![
                    "tapped",
                    "recently_played",
                    "given_don_count",
                    "given_don_power",
                    "ability_used"
                ]
            ),
            (
                "character",
                vec![
                    "tapped",
                    "recently_played",
                    "given_don_count",
                    "given_don_power",
                    "ability_used",
                    "knocked_out",
                ]
            ),
            ("don", vec!["tapped"]),
            ("stage", vec!["tapped"]),
            ("event_card", vec![]),
        ]
    );
    let phases: Vec<&str> = definition
        .turn()
        .expect("the Leader Ruleset has Turns")
        .phases()
        .iter()
        .map(|phase| phase.id().as_str())
        .collect();
    assert_eq!(phases, ["refresh", "draw", "don", "main", "end"]);
    let actions: Vec<&str> = definition
        .actions()
        .iter()
        .map(|action| action.id().as_str())
        .collect();
    assert_eq!(
        actions,
        [
            "play_character",
            "replace_character",
            "play_stage",
            "replace_stage",
            "use_event_card",
            "give_don",
            "use_don_minus",
            "attack",
            "block",
            "counter",
            "counter_with_event_card",
            "pass_turn"
        ]
    );
    let inputs: Vec<&str> = definition
        .deck_inputs()
        .iter()
        .map(|input| input.id().as_str())
        .collect();
    assert_eq!(inputs, ["leader", "main_deck", "don_deck"]);
    let active_zones: Vec<&str> = definition
        .effects_active_zones()
        .iter()
        .map(ZoneId::as_str)
        .collect();
    assert_eq!(
        active_zones,
        ["leader_area", "character_area", "stage_area"]
    );

    // The catalog's Stage cards (ticket [73]): one with a continuous Card Effect and one with an
    // activated ability, and each sample deck holds 2 of each.
    let stages: Vec<(&str, Vec<&str>)> = ruleset
        .catalog()
        .cards()
        .iter()
        .filter(|card| card.card_type().as_str() == "stage")
        .map(|card| {
            let shapes = card.effects().iter().map(|effect| match effect {
                CardEffect::Triggered(_) => "triggered",
                CardEffect::Continuous(_) => "continuous",
                CardEffect::Activated(_) => "activated",
                CardEffect::Named(_) => "named",
            });
            (card.id().as_str(), shapes.collect())
        })
        .collect();
    assert_eq!(
        stages,
        [
            ("banner_hall", vec!["continuous"]),
            ("archive_tower", vec!["activated"]),
        ]
    );
    for deck in &decks {
        let main_deck = deck
            .input(&DeckInputId::new("main_deck"))
            .expect("a deck has a main deck");
        for stage in ["banner_hall", "archive_tower"] {
            let copies: u32 = main_deck
                .entries()
                .iter()
                .filter(|entry| entry.card().as_str() == stage)
                .map(|entry| entry.count().get())
                .sum();
            assert_eq!(copies, 2, "`{stage}`");
        }
    }

    let creation = create(&ruleset, &decks, 1);
    let state = &creation.opening.state;
    assert!(state.outcome().is_none());
    for seat in 0..2 {
        assert_eq!(cards_in(state, seat, "hand").len(), 5, "seat {seat}'s hand");
        assert_eq!(cards_in(state, seat, "leader_area").len(), 1);
        assert_eq!(
            cards_in(state, seat, "don_deck").len(),
            10 - usize::from(seat == 0)
        );
        // Both host states start at 0.
        for name in ["given_don_count", "given_don_power"] {
            assert_eq!(
                int_state(state, leader_of(state, seat), name),
                0,
                "seat {seat}: {name}"
            );
        }
    }

    // The Leaders have different life, and the Leader has no `current_life` and no win condition of
    // its own: the Life area's count is the value.
    assert_eq!(stat(&ruleset, state, leader_of(state, 0), "life"), 4);
    assert_eq!(stat(&ruleset, state, leader_of(state, 1), "life"), 5);
    let leader_type = ruleset
        .definition()
        .card_type(&CardTypeId::new("leader"))
        .expect("the Leader card type is declared");
    assert!(
        leader_type
            .instance_state()
            .iter()
            .all(|state| state.name().as_str() != "current_life"),
        "the Leader has no `current_life` instance state"
    );
    assert!(
        leader_type
            .fields()
            .iter()
            .all(|field| field.name().as_str() != "current_life"),
        "the Leader has no `current_life` field"
    );
    let ids: Vec<&str> = ruleset
        .definition()
        .win_conditions()
        .iter()
        .map(|condition| condition.id().as_str())
        .collect();
    assert_eq!(ids, ["life_out", "deck_out"]);
}

#[test]
fn only_the_card_types_the_rules_name_have_power_counter_cost_and_life() {
    let (ruleset, _) = real();
    let types_with = |name: &str| -> Vec<&str> {
        ruleset
            .definition()
            .card_types()
            .iter()
            .filter(|card_type| {
                card_type
                    .fields()
                    .iter()
                    .any(|field| field.name().as_str() == name)
            })
            .map(|card_type| card_type.id().as_str())
            .collect()
    };
    assert_eq!(types_with("power"), ["leader", "character"]);
    assert_eq!(types_with("counter"), ["character"]);
    assert_eq!(types_with("cost"), ["character", "stage", "event_card"]);
    assert_eq!(types_with("life"), ["leader"]);
}

// ---- the Leader attacks

#[test]
fn the_leader_attacks_a_leader_and_a_rested_character() {
    let (ruleset, decks) = real();
    // Seat 1 holds a Character it can play on Turn 2 (2 DON!! cards): its cost is at most 2.
    let creation = find_game(&ruleset, &decks, |state| {
        !cheap_characters(&ruleset, state, 1, 2).is_empty()
    });
    let opening = &creation.opening.state;
    let (leader_0, leader_1) = (leader_of(opening, 0), leader_of(opening, 1));
    let character = cheap_characters(&ruleset, opening, 1, 2)[0];
    let power = stat(&ruleset, opening, character, "power");
    assert!(power <= 5000, "the Character does not outpower the Leader");

    // Turn 3, seat 1 has played its Character on Turn 2: the Leader of seat 0 is active and listed
    // as an attacker of the opposing Leader; the Character is active, so it is no target.
    let turn_2 = pass_to_turn(&ruleset, opening, 2);
    let played = take(&ruleset, &turn_2, &play(1, character)).state;
    let turn_3 = pass_to_turn(&ruleset, &played, 3);
    let listed = attacks_listed(&ruleset, &turn_3);
    assert!(listed.contains(&attack(0, leader_0, leader_1)));
    assert!(!listed.contains(&attack(0, leader_0, character)));

    // The Leader attacks the Leader: it rests, and its power (5000) is at least the other's (5000),
    // so the top Life card of seat 1 goes to its hand.
    let top_life = *cards_in(&turn_3, 1, "life_area")
        .last()
        .expect("a Life card");
    let hit = take_attack(&ruleset, &turn_3, &attack(0, leader_0, leader_1));
    assert_eq!(
        hit.events.clone(),
        vec![
            tapped(leader_0),
            moved(top_life, 1, "life_area", "damage_area"),
            took(leader_1),
            moved(top_life, 1, "damage_area", "hand"),
            reached(0, "battle_end"),
        ]
    );

    // It is rested now: it is no attacker and the Action is the Rejection of an attacker that fits no
    // alternative, with the state as it was.
    let after = hit.state.clone();
    assert!(!attacks_listed(&ruleset, &after).contains(&attack(0, leader_0, leader_1)));
    assert_eq!(
        ruleset.transition(&after, &attack(0, leader_0, leader_1)),
        Err(no_attacker(leader_0))
    );
    assert_eq!(after, hit.state);

    // Turn 4, the Character of seat 1 attacks the Leader of seat 0 and rests; its power is below 5000
    // or equal, and Turn 5's Leader of seat 0 attacks the rested Character and sends it to the trash.
    let turn_4 = pass_to_turn(&ruleset, &after, 4);
    let character_attack = take_attack(&ruleset, &turn_4, &attack(1, character, leader_0));
    assert_eq!(character_attack.events[0], tapped(character));
    let turn_5 = pass_to_turn(&ruleset, &character_attack.state, 5);
    assert!(attacks_listed(&ruleset, &turn_5).contains(&attack(0, leader_0, character)));
    let kill = take_attack(&ruleset, &turn_5, &attack(0, leader_0, character));
    assert_eq!(
        kill.events.clone(),
        vec![
            tapped(leader_0),
            untapped(character),
            state_changed(character, "knocked_out", FieldValue::Bool(true)),
            moved(character, 1, "character_area", "trash"),
            reached(0, "battle_end"),
        ]
    );
}

// ---- the first Turn of each Player

#[test]
fn no_player_attacks_on_their_own_first_turn() {
    let (ruleset, decks) = real();
    // Seat 0 holds a Character of cost 1, to play on Turn 1 (1 DON!! card): it can attack from Turn 3.
    let creation = find_game(&ruleset, &decks, |state| {
        !cheap_characters(&ruleset, state, 0, 1).is_empty()
    });
    let opening = &creation.opening.state;
    let (leader_0, leader_1) = (leader_of(opening, 0), leader_of(opening, 1));
    let character = cheap_characters(&ruleset, opening, 0, 1)[0];

    // Turn 1, seat 0: the Leader is active, and no `attack` is a Legal Action; the Action is the
    // Rejection of an attacker that fits no alternative, state and Events untouched.
    assert!(attacks_listed(&ruleset, opening).is_empty());
    let before = opening.clone();
    assert_eq!(
        ruleset.transition(opening, &attack(0, leader_0, leader_1)),
        Err(no_attacker(leader_0))
    );
    assert_eq!(*opening, before);

    // Turn 2, seat 1 (`first_turn` is false on it, the Game's Turn 1 only): its own first Turn, so
    // still no attack; the Leader is active.
    let played = take(&ruleset, opening, &play(0, character)).state;
    let turn_2 = take(&ruleset, &played, &pass_turn(0)).state;
    assert_eq!(turn_2.turn_number().map(TurnNumber::get), Some(2));
    assert_eq!(turn_2.active_player(), p(1));
    assert!(attacks_listed(&ruleset, &turn_2).is_empty());
    let before = turn_2.clone();
    assert_eq!(
        ruleset.transition(&turn_2, &attack(1, leader_1, leader_0)),
        Err(no_attacker(leader_1))
    );
    assert_eq!(turn_2, before);

    // Turn 3, seat 0: its first Turn is over, so the Leader and the Character are attackers.
    let turn_3 = take(&ruleset, &turn_2, &pass_turn(1)).state;
    let listed = attacks_listed(&ruleset, &turn_3);
    assert!(listed.contains(&attack(0, leader_0, leader_1)));
    assert!(listed.contains(&attack(0, character, leader_1)));

    // Turn 4, seat 1: likewise, its Leader attacks.
    let turn_4 = take(&ruleset, &turn_3, &pass_turn(0)).state;
    assert!(attacks_listed(&ruleset, &turn_4).contains(&attack(1, leader_1, leader_0)));
}

// ---- DON!! cards

#[test]
fn the_starting_player_places_one_don_card_on_turn_1_and_two_after() {
    let (ruleset, decks) = real();
    let creation = create(&ruleset, &decks, 3);
    let mut state = creation.opening.state.clone();

    // Turn 1: one card moves, and only the starting Player's.
    let moves = creation
        .opening
        .trace
        .events()
        .iter()
        .filter(|event| {
            matches!(event, Event::CardMoved { from, to, .. }
                if from == &zone("don_deck") && to == &zone("cost_area"))
        })
        .count();
    assert_eq!(moves, 1);
    assert_eq!(cards_in(&state, 0, "cost_area").len(), 1);
    assert_eq!(cards_in(&state, 1, "cost_area").len(), 0);
    assert_eq!(cards_in(&state, 0, "don_deck").len(), 9);

    // Every other Turn moves 2, as long as the DON!! deck has them: seat 1 has 2, 4, 6, 8, 10, 10 and 10;
    // seat 0 has 3, 5, 7, 9, then 10 (the last one card) and 10.
    let mut seat_0 = vec![1];
    let mut seat_1 = Vec::new();
    for _ in 2..=14 {
        let player = state.active_player();
        state = take(&ruleset, &state, &pass_turn(player.0)).state;
        let don = cards_in(&state, state.active_player().0, "cost_area").len();
        if state.active_player() == p(0) {
            seat_0.push(don);
        } else {
            seat_1.push(don);
        }
    }
    assert_eq!(seat_0, vec![1, 3, 5, 7, 9, 10, 10]);
    assert_eq!(seat_1, vec![2, 4, 6, 8, 10, 10, 10]);
}

// ---- Life cards

#[test]
fn life_cards_are_dealt_from_the_deck_top_by_the_leaders_life() {
    let (ruleset, decks) = real();
    for seed in [0, 5, 42] {
        let creation = create(&ruleset, &decks, seed);
        let state = &creation.opening.state;
        // Seat 0's Leader has life 4, seat 1's life 5: the counts differ by Leader.
        for (seat, life) in [(0, 4usize), (1, 5usize)] {
            let order = creation
                .opening
                .trace
                .events()
                .iter()
                .find_map(|event| match event {
                    Event::ZoneShuffled {
                        player,
                        zone: shuffled,
                        order,
                        ..
                    } if *player == p(seat) && shuffled == &zone("deck") => Some(order.clone()),
                    _ => None,
                })
                .expect("the deck was shuffled");
            assert_eq!(order.len(), 50);
            // The top is the end of the list: the hand takes the top 5, the Life area the next
            // `life` cards, each draw appending, and what is left stays in the deck, in order.
            let after_hand: Vec<CardInstanceId> = order.iter().rev().skip(5).copied().collect();
            assert_eq!(
                cards_in(state, seat, "life_area"),
                after_hand[..life].to_vec(),
                "seed {seed}, seat {seat}: the Life area is the top {life} cards of the deck after the hand"
            );
            assert_eq!(cards_in(state, seat, "deck").len(), 45 - life);
            assert_eq!(
                cards_in(state, seat, "deck"),
                order[..45 - life].to_vec(),
                "seed {seed}, seat {seat}: the deck keeps its order"
            );
        }

        // Player 0 first: all of seat 0's Life moves come before seat 1's, after both hands.
        let to_life: Vec<u32> = creation
            .opening
            .trace
            .events()
            .iter()
            .filter_map(|event| match event {
                Event::CardMoved { player, to, .. } if to == &zone("life_area") => Some(player.0),
                _ => None,
            })
            .collect();
        assert_eq!(to_life, [0, 0, 0, 0, 1, 1, 1, 1, 1]);
        let last_hand_draw = creation
            .opening
            .trace
            .events()
            .iter()
            .rposition(|event| matches!(event, Event::CardMoved { to, .. } if to == &zone("hand")))
            .expect("the hands are drawn");
        let first_life_move = creation
            .opening
            .trace
            .events()
            .iter()
            .position(
                |event| matches!(event, Event::CardMoved { to, .. } if to == &zone("life_area")),
            )
            .expect("the Life areas are dealt");
        assert!(last_hand_draw < first_life_move, "after the opening draw");
    }
}

#[test]
fn life_cards_are_unseen_by_both_players() {
    let (ruleset, decks) = real();
    let creation = create(&ruleset, &decks, 7);
    for seat in 0..2 {
        let mut observer = ruleset
            .observer(viewer(seat), &creation.empty, &[])
            .expect("the Observer is built");
        let events = ruleset
            .follow_events(
                &mut observer,
                &creation.empty,
                creation.opening.trace.events(),
            )
            .expect("the creation trace is followed");
        let observed = ruleset
            .observe(&observer, &creation.opening.state)
            .expect("the Opening Position is observed");

        // Both Players' Life areas are unseen by both Viewers: the count and no card.
        for (owner, life) in [(0, 4), (1, 5)] {
            let zone = observed
                .zone(p(owner), &ZoneId::new("life_area"))
                .expect("the Life area is observed");
            assert_eq!(
                zone.unseen_count(),
                Some(life),
                "Viewer {seat}, owner {owner}"
            );
            assert!(zone.cards().is_none());
        }

        // No Observed Event of the setup names a card that moves to the Life area: each is an
        // unseen move, and so there are 4 + 5 of them.
        let to_life = ZoneId::new("life_area");
        let unseen = events
            .iter()
            .filter(|event| {
                matches!(event, ObservedEvent::UnseenCardMoved { to, .. } if to == &to_life)
            })
            .count();
        assert_eq!(unseen, 9, "Viewer {seat}");
        for event in &events {
            match event {
                ObservedEvent::CardMoved { to, .. }
                | ObservedEvent::CardMovedIntoSight { to, .. }
                | ObservedEvent::CardMovedOutOfSight { to, .. } => {
                    assert_ne!(to, &to_life, "Viewer {seat}: {event:?}");
                }
                _ => {}
            }
        }
    }
}

#[test]
fn a_life_card_that_is_hit_comes_into_sight_of_its_owner_only() {
    let (ruleset, decks) = real();
    let creation = create(&ruleset, &decks, 7);
    let turn_3 = pass_to_turn(&ruleset, &creation.opening.state, 3);
    let (leader_0, leader_1) = (leader_of(&turn_3, 0), leader_of(&turn_3, 1));
    let hit = take_attack(&ruleset, &turn_3, &attack(0, leader_0, leader_1));

    // Seat 1 owns the Life card: it sees it enter its hand. Seat 0 sees an unseen move.
    let followed = |seat: u32| {
        let mut observer = ruleset
            .observer(viewer(seat), &creation.empty, &[])
            .expect("the Observer is built");
        let mut state = creation.opening.state.clone();
        ruleset
            .follow_events(
                &mut observer,
                &creation.empty,
                creation.opening.trace.events(),
            )
            .expect("the creation trace is followed");
        for turn_action in [pass_turn(0), pass_turn(1)] {
            let step = take(&ruleset, &state, &turn_action);
            ruleset
                .follow_transition(&mut observer, &state, &turn_action, &step)
                .expect("the pass is followed");
            state = step.state;
        }
        // The attack, the defender's Pass that resolves it and its Answer to the question.
        assert_eq!(
            hit.steps[0].1, state,
            "the attack is taken in the same state"
        );
        let mut observed = Vec::new();
        for (action, previous, transition) in &hit.steps {
            observed.extend(
                ruleset
                    .follow_transition(&mut observer, previous, action, transition)
                    .expect("the hit is followed")
                    .events,
            );
        }
        observed
    };
    let owner = followed(1);
    assert!(
        owner.iter().any(|event| matches!(
            event,
            ObservedEvent::CardMovedIntoSight { from, to, player, .. }
                if from == &ZoneId::new("life_area") && to == &ZoneId::new("damage_area") && *player == p(1)
        )),
        "the owner sees the card it is asked about: {owner:?}"
    );
    let opponent = followed(0);
    assert!(
        opponent.iter().any(|event| matches!(
            event,
            ObservedEvent::UnseenCardMoved { from, to, player }
                if from == &ZoneId::new("damage_area") && to == &ZoneId::new("hand") && *player == p(1)
        )),
        "the opponent sees an unseen move: {opponent:?}"
    );
}

// ---- a hit

#[test]
fn a_winning_hit_on_a_leader_moves_the_top_life_card_to_the_hand() {
    let (ruleset, decks) = real();
    // Seat 0 holds a Character of cost 1 to play on Turn 1; its power is below the Leaders'.
    let creation = find_game(&ruleset, &decks, |state| {
        cheap_characters(&ruleset, state, 0, 1)
            .iter()
            .any(|&card| stat(&ruleset, state, card, "power") < 5000)
    });
    let opening = &creation.opening.state;
    let character = cheap_characters(&ruleset, opening, 0, 1)
        .into_iter()
        .find(|&card| stat(&ruleset, opening, card, "power") < 5000)
        .expect("a weak cheap character");
    let (leader_0, leader_1) = (leader_of(opening, 0), leader_of(opening, 1));
    let played = take(&ruleset, opening, &play(0, character)).state;
    let turn_3 = pass_to_turn(&ruleset, &played, 3);

    // A losing attack (the character's power is below the Leader's) moves no Life card.
    let life_before = cards_in(&turn_3, 1, "life_area");
    let hand_before = cards_in(&turn_3, 1, "hand");
    let lost = take_attack(&ruleset, &turn_3, &attack(0, character, leader_1));
    assert_eq!(
        lost.events.clone(),
        vec![tapped(character), reached(0, "battle_end"),]
    );
    assert_eq!(cards_in(&lost.state, 1, "life_area"), life_before);
    assert_eq!(cards_in(&lost.state, 1, "hand"), hand_before);

    // A tie wins: the Leaders have power 5000 each. The exact top card goes to the hand of its owner,
    // the order of the rest is kept, and the Life area of the attacker is untouched.
    let top = *life_before.last().expect("a Life card");
    let hit = take_attack(&ruleset, &lost.state, &attack(0, leader_0, leader_1));
    assert_eq!(
        hit.events.clone(),
        vec![
            tapped(leader_0),
            moved(top, 1, "life_area", "damage_area"),
            took(leader_1),
            moved(top, 1, "damage_area", "hand"),
            reached(0, "battle_end"),
        ]
    );
    assert_eq!(
        cards_in(&hit.state, 1, "life_area"),
        life_before[..life_before.len() - 1].to_vec()
    );
    assert_eq!(cards_in(&hit.state, 1, "hand").last(), Some(&top));
    assert_eq!(
        cards_in(&hit.state, 0, "life_area"),
        cards_in(&turn_3, 0, "life_area")
    );
    assert!(hit.state.outcome().is_none());
}

// ---- a hit on an empty Life area

#[test]
fn a_winning_hit_on_a_leader_with_an_empty_life_area_loses() {
    // Seat 1's Leader has life 0: its Life area is empty from the start, and that alone is no loss.
    let (ruleset, decks) = with_leaders(["marshal_veyra", "bare_leader"]);
    let creation = create(&ruleset, &decks, 1);
    let opening = &creation.opening.state;
    assert!(cards_in(opening, 1, "life_area").is_empty());
    assert_eq!(cards_in(opening, 0, "life_area").len(), 4);
    assert!(
        opening.outcome().is_none(),
        "a Life area at 0 is not a loss"
    );
    let turn_3 = pass_to_turn(&ruleset, opening, 3);
    assert!(turn_3.outcome().is_none());

    // The winning hit on it: a draw from the empty Life area, so seat 1 loses by `life_out`.
    let (leader_0, leader_1) = (leader_of(&turn_3, 0), leader_of(&turn_3, 1));
    let hit = take_attack(&ruleset, &turn_3, &attack(0, leader_0, leader_1));
    assert_eq!(
        hit.events.clone(),
        vec![
            tapped(leader_0),
            Event::DrawFromEmptyZone {
                player: p(1),
                zone: zone("life_area"),
            },
            reached(0, "battle_end"),
            Event::GameEnded {
                losses: vec![loss(1, "life_out")],
            },
        ]
    );
    let outcome = hit.state.outcome().expect("the Game ended");
    assert_eq!(outcome.losses(), [loss(1, "life_out")]);
    assert_eq!(outcome.winners(), [p(0)]);
    assert!(!outcome.is_drawn_game());

    // Once the Game is over, every Action is refused.
    assert_eq!(
        ruleset.transition(&hit.state, &pass_turn(0)),
        Err(Rejection::GameOver)
    );
}

#[test]
fn the_last_life_card_moves_to_the_hand_and_the_next_winning_hit_loses() {
    // Seat 1's Leader has life 1: one hit moves the card (the Life area is then at 0, no loss), and
    // the next winning hit loses.
    let (ruleset, decks) = with_leaders(["marshal_veyra", "single_leader"]);
    let creation = create(&ruleset, &decks, 1);
    let turn_3 = pass_to_turn(&ruleset, &creation.opening.state, 3);
    let (leader_0, leader_1) = (leader_of(&turn_3, 0), leader_of(&turn_3, 1));
    let only = cards_in(&turn_3, 1, "life_area");
    assert_eq!(only.len(), 1);

    let first = take_attack(&ruleset, &turn_3, &attack(0, leader_0, leader_1));
    assert_eq!(
        first.events.clone(),
        vec![
            tapped(leader_0),
            moved(only[0], 1, "life_area", "damage_area"),
            took(leader_1),
            moved(only[0], 1, "damage_area", "hand"),
            reached(0, "battle_end"),
        ]
    );
    assert!(cards_in(&first.state, 1, "life_area").is_empty());
    assert!(
        first.state.outcome().is_none(),
        "a Life area at 0 is not a loss"
    );

    let turn_5 = pass_to_turn(&ruleset, &first.state, 5);
    let second = take_attack(&ruleset, &turn_5, &attack(0, leader_0, leader_1));
    assert_eq!(
        second.state.outcome().expect("the Game ended").losses(),
        [loss(1, "life_out")]
    );
}

#[test]
fn the_first_turn_flag_is_a_public_player_state_set_when_a_players_first_turn_ends() {
    let (ruleset, decks) = real();
    let creation = create(&ruleset, &decks, 3);
    let flag = |state: &GameState, seat: u32| {
        state
            .player_state_value(p(seat), &PlayerStateId::new("first_turn_over"))
            .cloned()
    };
    let opening = &creation.opening.state;
    assert_eq!(flag(opening, 0), Some(FieldValue::Bool(false)));
    assert_eq!(flag(opening, 1), Some(FieldValue::Bool(false)));

    let turn_2 = take(&ruleset, opening, &pass_turn(0));
    assert!(turn_2.trace.events().contains(&Event::PlayerStateChanged {
        player: p(0),
        state: PlayerStateId::new("first_turn_over"),
        value: FieldValue::Bool(true),
    }));
    assert_eq!(flag(&turn_2.state, 0), Some(FieldValue::Bool(true)));
    assert_eq!(flag(&turn_2.state, 1), Some(FieldValue::Bool(false)));
    let turn_3 = take(&ruleset, &turn_2.state, &pass_turn(1));
    assert_eq!(flag(&turn_3.state, 1), Some(FieldValue::Bool(true)));
}

// ---- the two ways to lose, with a short main deck
//
// Since ticket [72] (ADR-0083) `deck_out` is `zone_empty: deck`: a Player with no card left in their
// deck loses in the transition that emptied it, whatever emptied it.

/// The Leader Ruleset with a main deck of `size` Characters in place of 50, and decks of that size
/// whose Leaders are `leaders`. Both Players hold `pebble_imp` cards only.
fn with_short_decks(size: u32, leaders: [&str; 2]) -> (DeclarativeRuleset, Vec<DeckList>) {
    let ruleset_text = edit(
        RULESET,
        "size: 50, max_copies: 4",
        &format!("size: {size}, max_copies: {size}"),
    );
    let deck = |leader: &str| {
        format!(
            "inputs:
  - input: leader
    cards:
      - {{ card: {leader}, count: 1 }}
  - input: main_deck
    cards:
      - {{ card: pebble_imp, count: {size} }}
  - input: don_deck
    cards:
      - {{ card: don, count: 10 }}
"
        )
    };
    let definition = load_ruleset_definition(&ruleset_text).expect("the short ruleset loads");
    let catalog = format!("{CATALOG}{TEST_LEADERS}");
    let catalog = load_card_catalog(&definition, &catalog).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<DeckList> = leaders
        .iter()
        .map(|leader| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), &deck(leader))
                .expect("the short deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    (ruleset, decks)
}

#[test]
fn a_player_whose_last_deck_card_is_drawn_loses_by_deck_out() {
    // A main deck of 6 leaves 1 card after the opening hand of 5 (the Leaders have life 0): a deck of
    // 1 is no loss. Seat 1 draws that card on Turn 2 and loses there, with no draw from an empty zone.
    let (ruleset, decks) = with_short_decks(6, ["bare_leader", "bare_leader"]);
    let creation = create(&ruleset, &decks, 1);
    let opening = &creation.opening.state;
    for seat in 0..2 {
        assert_eq!(cards_in(opening, seat, "deck").len(), 1);
        assert!(cards_in(opening, seat, "life_area").is_empty());
    }
    assert!(opening.outcome().is_none());

    let last = cards_in(opening, 1, "deck")[0];
    let don_deck = cards_in(opening, 1, "don_deck");
    let [.., next_but_one, next] = don_deck[..] else {
        panic!("two DON!! cards are left: {don_deck:?}");
    };
    let turn_2 = take(&ruleset, opening, &pass_turn(0));
    assert_eq!(
        turn_2.trace.events(),
        [
            phase_began("end"),
            reached(0, "own_turn_end"),
            reached(0, "opponents_turn_end"),
            state_changed_of_player(0, "first_turn_over", true),
            turn_began(1, 2),
            phase_began("refresh"),
            reached(1, "turn_start"),
            phase_began("draw"),
            moved(last, 1, "deck", "hand"),
            phase_began("don"),
            moved(next, 1, "don_deck", "cost_area"),
            moved(next_but_one, 1, "don_deck", "cost_area"),
            phase_began("main"),
            reached(1, "main_start"),
            Event::GameEnded {
                losses: vec![loss(1, "deck_out")],
            },
        ]
    );
    let outcome = turn_2.state.outcome().expect("the Game ended");
    assert_eq!(outcome.losses(), [loss(1, "deck_out")]);
    assert_eq!(outcome.winners(), [p(0)]);
    assert!(!outcome.is_drawn_game());
}

#[test]
fn a_player_whose_when_attacking_draw_empties_the_deck_loses_before_the_attack_resolves() {
    // Seat 0 has Marshal Veyra (life 4) and a main deck of 11: 2 cards are left after setup and 1
    // after the draw of Turn 3. Three Characters of cost 1 bring the hand down to 3, so her [When
    // Attacking] draws the last card: seat 0 loses in the attack's own transition, before the attack
    // resolves, and seat 1's Leader is not hit.
    let (ruleset, decks) = with_short_decks(11, ["marshal_veyra", "bare_leader"]);
    let creation = create(&ruleset, &decks, 1);
    let mut state = pass_to_turn(&ruleset, &creation.opening.state, 3);
    let (veyra, target) = (leader_of(&state, 0), leader_of(&state, 1));
    for _ in 0..3 {
        let imp = cards_in(&state, 0, "hand")[0];
        state = take(&ruleset, &state, &play(0, imp)).state;
    }
    assert_eq!(cards_in(&state, 0, "hand").len(), 3);
    let deck = cards_in(&state, 0, "deck");
    assert_eq!(deck.len(), 1);
    assert!(state.outcome().is_none());

    let attacked = take(&ruleset, &state, &attack(0, veyra, target));
    let item = StackItem {
        controller: p(0),
        source: StackSource::Action(ActionId::new("attack")),
        bound: [("attacker", veyra), ("target", target)]
            .into_iter()
            .map(|(param, card)| BoundCard {
                param: ParamName::new(param),
                card,
                zone: zone("leader_area"),
                left: false,
            })
            .collect(),
    };
    assert_eq!(
        attacked.trace.events(),
        [
            tapped(veyra),
            state_changed_of_player(0, "attacking", true),
            Event::ItemPushed { item },
            moved(deck[0], 0, "deck", "hand"),
            Event::GameEnded {
                losses: vec![loss(0, "deck_out")],
            },
        ]
    );
    // The Game is over: nothing waits on the Stack.
    assert!(attacked.state.stack().is_empty());
    let outcome = attacked.state.outcome().expect("the Game ended");
    assert_eq!(outcome.winners(), [p(1)]);
    assert_eq!(
        ruleset.transition(&attacked.state, &Action::Pass { player: p(1) }),
        Err(Rejection::GameOver)
    );
}

// ---- the original game's terms and numbers (ticket [70], ADR-0081)

fn int_state(state: &GameState, card: CardInstanceId, name: &str) -> i64 {
    let instance = state.card(card).expect("the card exists");
    match instance.state_value(&StateName::new(name)) {
        Some(FieldValue::Int(value)) => *value,
        other => panic!("`{name}` is not an int instance state: {other:?}"),
    }
}

/// Every card of the catalog, in declared order, with its ints: `(cost, power, counter)` of a
/// Character, `(power, life)` of a Leader, the cost of a Stage, nothing for the DON!! card. Power and counter are
/// multiplied by 1,000; cost and life are not. A given DON!! card adds 1,000 to the attack
/// comparison: an attacker with `k` of them beats a target of its own power that counters gave
/// `1000 * k` and not one that they gave `1000 * (k + 1)`.
#[test]
fn power_and_counter_take_the_games_scale() {
    #[derive(Debug, PartialEq, Eq)]
    enum Numbers {
        Leader(i64, i64),
        Character(i64, i64, i64),
        Stage(i64),
        EventCard(i64),
        Don,
    }
    use Numbers::{Character, Don, EventCard, Leader, Stage};

    let (ruleset, decks) = real();
    let catalog: Vec<(&str, Numbers)> = ruleset
        .catalog()
        .cards()
        .iter()
        .map(|card| {
            let int = |name: &str| match card.field(&FieldName::new(name)) {
                Some(FieldValue::Int(value)) => *value,
                other => panic!("{}: `{name}` is not an int: {other:?}", card.id().as_str()),
            };
            let numbers = match card.card_type().as_str() {
                "leader" => Leader(int("power"), int("life")),
                "character" => Character(int("cost"), int("power"), int("counter")),
                "stage" => Stage(int("cost")),
                "event_card" => EventCard(int("cost")),
                "don" => Don,
                other => panic!("unknown card type `{other}`"),
            };
            (card.id().as_str(), numbers)
        })
        .collect();
    assert_eq!(
        catalog,
        [
            ("marshal_veyra", Leader(5000, 4)),
            ("oracle_brisel", Leader(5000, 5)),
            ("keeper_odran", Leader(5000, 5)),
            ("pebble_imp", Character(1, 1000, 2000)),
            ("thistle_fox", Character(1, 2000, 2000)),
            ("dusk_moth", Character(1, 3000, 2000)),
            ("copper_beetle", Character(2, 2000, 2000)),
            ("reed_heron", Character(2, 3000, 2000)),
            ("lantern_newt", Character(2, 4000, 2000)),
            ("briar_stag", Character(3, 4000, 1000)),
            ("quartz_golem", Character(3, 3000, 1000)),
            ("mist_lynx", Character(3, 5000, 1000)),
            ("ridge_bear", Character(4, 5000, 1000)),
            ("tide_warden", Character(4, 4000, 1000)),
            ("ember_ox", Character(4, 6000, 1000)),
            ("cinder_wyrm", Character(5, 6000, 0)),
            ("glacier_elk", Character(5, 5000, 0)),
            ("thunder_roc", Character(6, 7000, 0)),
            ("hollow_titan", Character(6, 8000, 0)),
            ("spark_hound", Character(1, 2000, 2000)),
            ("herald_finch", Character(2, 2000, 2000)),
            ("ash_viper", Character(3, 3000, 1000)),
            ("grave_beetle", Character(2, 3000, 2000)),
            ("raider_wolf", Character(4, 5000, 1000)),
            ("banner_squire", Character(3, 2000, 1000)),
            ("tinker_mole", Character(2, 1000, 2000)),
            ("rune_scribe", Character(3, 3000, 1000)),
            ("harbor_crane", Character(4, 5000, 1000)),
            ("pyre_keeper", Character(4, 5000, 1000)),
            ("mist_adder", Character(2, 3000, 2000)),
            ("cinder_shrike", Character(3, 4000, 1000)),
            ("dune_jackal", Character(3, 4000, 1000)),
            ("twin_boar", Character(5, 6000, 0)),
            ("storm_maw", Character(6, 7000, 0)),
            ("banner_hall", Stage(2)),
            ("archive_tower", Stage(1)),
            ("gale_piper", Character(3, 4000, 1000)),
            ("frost_weaver", Character(3, 3000, 1000)),
            ("null_sage", Character(4, 4000, 1000)),
            ("hush_moth", Character(2, 3000, 2000)),
            ("chain_warden", Character(3, 3000, 1000)),
            ("frost_binder", Character(3, 3000, 1000)),
            ("stone_ward", Character(3, 3000, 1000)),
            ("cairn_wisp", Character(2, 2000, 2000)),
            ("tide_herald", Character(3, 4000, 1000)),
            ("reef_lancer", Character(4, 5000, 1000)),
            ("ember_volley", EventCard(3)),
            ("scouts_ledger", EventCard(1)),
            ("shield_hymn", EventCard(1)),
            ("undertow", EventCard(2)),
            ("vanishing_act", EventCard(1)),
            ("bramble_guard", Character(4, 4000, 1000)),
            ("squall_kite", Character(4, 4000, 1000)),
            ("vigil_owl", Character(3, 3000, 1000)),
            ("hearth_keeper", Character(3, 3000, 1000)),
            ("dusk_reaper", Character(4, 5000, 1000)),
            ("dawn_cantor", Character(2, 2000, 2000)),
            ("forge_adept", Character(3, 4000, 1000)),
            ("bulwark_tortoise", Character(3, 3000, 1000)),
            ("spark_tender", Character(2, 2000, 2000)),
            ("ink_scholar", Character(2, 3000, 2000)),
            ("tidal_ram", Character(3, 3000, 1000)),
            ("gust_sparrow", Character(2, 3000, 2000)),
            ("anvil_smith", Character(2, 2000, 2000)),
            ("storm_caller", Character(4, 5000, 1000)),
            ("vault_warden", Character(4, 4000, 1000)),
            ("quartermaster", Character(3, 3000, 1000)),
            ("ferry_captain", Character(2, 3000, 2000)),
            ("cinder_censor", Character(2, 3000, 2000)),
            ("kennel_warden", Character(2, 3000, 2000)),
            ("mirror_duelist", Character(2, 3000, 2000)),
            ("prism_binder", Character(2, 3000, 2000)),
            ("margin_clerk", Character(2, 3000, 2000)),
            ("guild_steward", Character(2, 3000, 2000)),
            ("don", Don),
        ]
    );

    // Seat 1 holds a card of counter 2000 and one of counter 1000.
    let holding = |state: &GameState, value: i64| {
        cards_in(state, 1, "hand")
            .into_iter()
            .filter(|&card| is_character(&ruleset, state, card))
            .find(|&card| stat(&ruleset, state, card, "counter") == value)
    };
    let creation = find_game(&ruleset, &decks, |state| {
        holding(state, 2000).is_some() && holding(state, 1000).is_some()
    });
    let turn_3 = pass_to_turn(&ruleset, &creation.opening.state, 3);
    let (leader_0, leader_1) = (leader_of(&turn_3, 0), leader_of(&turn_3, 1));
    let large = holding(&turn_3, 2000).expect("a counter of 2000");
    let small = holding(&turn_3, 1000).expect("a counter of 1000");

    // (given DON!! cards, the counters of the defender, whether the Leader of seat 0, power 5000,
    // hits the Leader of seat 1, power 5000).
    let cases: [(usize, &[CardInstanceId], bool); 7] = [
        (0, &[], true),
        (0, &[small], false),
        (1, &[small], true),
        (1, &[large], false),
        (2, &[large], true),
        (2, &[large, small], false),
        (3, &[large, small], true),
    ];
    for (given, counters, hits) in cases {
        let mut state = turn_3.clone();
        let don = cards_in(&state, 0, "cost_area");
        assert_eq!(don.len(), 3, "seat 0 has 3 DON!! cards on Turn 3");
        for &card in &don[..given] {
            state = take(&ruleset, &state, &give_don(0, card, leader_0)).state;
        }
        let count = i64::try_from(given).expect("a small count");
        assert_eq!(int_state(&state, leader_0, "given_don_count"), count);
        assert_eq!(int_state(&state, leader_0, "given_don_power"), 1000 * count);

        state = take(&ruleset, &state, &attack(0, leader_0, leader_1)).state;
        for &card in counters {
            state = take(&ruleset, &state, &counter(1, card, leader_1)).state;
            state = take(&ruleset, &state, &Action::Pass { player: p(0) }).state;
        }
        let life = cards_in(&state, 1, "life_area").len();
        state = take(&ruleset, &state, &Action::Pass { player: p(1) }).state;
        assert_eq!(
            cards_in(&state, 1, "life_area").len(),
            life - usize::from(hits),
            "{given} given DON!! cards against the counters {counters:?}"
        );
    }
}

fn state_changed_of_player(seat: u32, state: &str, value: bool) -> Event {
    Event::PlayerStateChanged {
        player: p(seat),
        state: PlayerStateId::new(state),
        value: FieldValue::Bool(value),
    }
}

fn phase_began(id: &str) -> Event {
    Event::PhaseBegan {
        phase: PhaseId::new(id),
    }
}

fn turn_began(seat: u32, turn: u32) -> Event {
    Event::TurnBegan {
        player: p(seat),
        turn: TurnNumber::new(turn).expect("a Turn Number"),
    }
}

fn state_changed(card: CardInstanceId, name: &str, value: FieldValue) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new(name),
        value,
    }
}

fn untapped(card: CardInstanceId) -> Event {
    state_changed(card, "tapped", FieldValue::Bool(false))
}

/// The Refresh, Draw and DON!! Phases run what the Start phase ran before ticket [70], in the same
/// order (ADR-0081): the whole Event list of a `pass_turn` that starts a later Turn, and of the
/// Game's first Turn, which draws no card and places one DON!! card.
#[test]
fn the_refresh_draw_and_don_phases_run_in_order_what_start_ran() {
    let (ruleset, decks) = real();
    // Seat 0 holds two Characters of cost 1, to play on Turn 1 and on Turn 3.
    let creation = find_game(&ruleset, &decks, |state| {
        cheap_characters(&ruleset, state, 0, 1).len() >= 2
    });
    let opening = &creation.opening.state;

    // Turn 1: the three phases begin, no card is drawn and one DON!! card is placed.
    let first_don = cards_in(opening, 0, "cost_area");
    assert_eq!(first_don.len(), 1);
    let events = creation.opening.trace.events();
    let start = events
        .iter()
        .position(|event| matches!(event, Event::TurnBegan { .. }))
        .expect("Turn 1 begins");
    assert_eq!(
        events[start..],
        [
            turn_began(0, 1),
            phase_began("refresh"),
            reached(0, "turn_start"),
            phase_began("draw"),
            phase_began("don"),
            moved(first_don[0], 0, "don_deck", "cost_area"),
            phase_began("main"),
            reached(0, "main_start"),
        ]
    );

    // Turn 3: seat 0 gives a DON!! card to its Leader and one to its first Character, plays a
    // second Character, and attacks with the first Character and with the Leader.
    let characters = cheap_characters(&ruleset, opening, 0, 1);
    let (first, second) = (characters[0], characters[1]);
    let (leader_0, leader_1) = (leader_of(opening, 0), leader_of(opening, 1));
    let mut state = take(&ruleset, opening, &play(0, first)).state;
    state = pass_to_turn(&ruleset, &state, 3);
    let don = cards_in(&state, 0, "cost_area");
    assert_eq!(don.len(), 3);
    for action in [
        give_don(0, don[0], leader_0),
        give_don(0, don[1], first),
        play(0, second),
    ] {
        state = take(&ruleset, &state, &action).state;
    }
    for attacker in [first, leader_0] {
        state = take_attack(&ruleset, &state, &attack(0, attacker, leader_1)).state;
    }
    state = pass_to_turn(&ruleset, &state, 4);

    // The `pass_turn` of seat 1 that starts Turn 5.
    assert_eq!(cards_in(&state, 0, "given_don"), [don[0], don[1]]);
    assert_eq!(cards_in(&state, 0, "cost_area"), [don[2]]);
    assert_eq!(cards_in(&state, 0, "character_area"), [first, second]);
    let drawn = *cards_in(&state, 0, "deck").last().expect("a card to draw");
    let don_deck = cards_in(&state, 0, "don_deck");
    let [.., next_but_one, next] = don_deck[..] else {
        panic!("two DON!! cards are left: {don_deck:?}");
    };
    let zero = || FieldValue::Int(0);
    let turn_5 = take(&ruleset, &state, &pass_turn(1));
    assert_eq!(
        turn_5.trace.events(),
        [
            phase_began("end"),
            reached(1, "own_turn_end"),
            reached(1, "opponents_turn_end"),
            turn_began(0, 5),
            phase_began("refresh"),
            reached(0, "turn_start"),
            // The given DON!! cards go back, the top one first.
            moved(don[1], 0, "given_don", "cost_area"),
            moved(don[0], 0, "given_don", "cost_area"),
            // Their hosts count none: the Character area, then the Leader area.
            state_changed(first, "given_don_count", zero()),
            state_changed(first, "given_don_power", zero()),
            state_changed(leader_0, "given_don_count", zero()),
            state_changed(leader_0, "given_don_power", zero()),
            // The cost area, the Character area and the Leader area become active.
            untapped(don[2]),
            untapped(don[1]),
            untapped(don[0]),
            untapped(first),
            untapped(leader_0),
            state_changed(second, "recently_played", FieldValue::Bool(false)),
            phase_began("draw"),
            moved(drawn, 0, "deck", "hand"),
            phase_began("don"),
            moved(next, 0, "don_deck", "cost_area"),
            moved(next_but_one, 0, "don_deck", "cost_area"),
            phase_began("main"),
            reached(0, "main_start"),
        ]
    );
}
