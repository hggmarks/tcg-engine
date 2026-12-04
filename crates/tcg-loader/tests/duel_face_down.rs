//! Acceptance tests for ticket #111 (ADR-0049): the Duel Ruleset v4 (`meta.version: 5`), whose
//! monsters are set face-down. Loaded from the real files, with the real catalog and sample decks.
//!
//! `set_monster` and the tribute sets put the monster face-down in defence position; `flip_summon`
//! turns one's own face-down monster, that has been on the field since an earlier Turn, face-up in
//! attack position and does not use the Normal Summon; `change_position` takes only face-up
//! monsters; an `attack` on a face-down target turns it face-up first and then compares ATK with its
//! DEF as before; a face-down monster counts as a monster, so it blocks a `direct_attack`.
//!
//! Every scenario starts from the Opening Position of Seed 0, where seat 0 is the Active Player in
//! Main of Turn 1 and holds deck A, and seat 1 holds deck B. A scene sets itself up by moving cards
//! with Events (`Scene::put`, `Scene::put_face_down`), so no test depends on what the opening hands
//! hold; the actions under test are the real ones.

use std::ops::RangeInclusive;

use tcg_engine::declarative::{
    Action, Argument, CardInstanceId, DeclarativeRuleset, Event, GameState, Rejection,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{EventTrace, LegalActions, Ruleset, Transition};
use tcg_engine::ruleset_definition::{
    ActionId, CardTypeId, Face, FieldName, FieldValue, ParamName, PlayerStateId, StateName, ZoneId,
};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/duel-ruleset/duel-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/duel-ruleset/duel-catalog.yaml");
const DECK_A: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-a.yaml");
const DECK_B: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-b.yaml");

/// The level bands of the monsters: normal summoned, one tribute, two tributes.
const LOW: RangeInclusive<i64> = 1..=4;
const MID: RangeInclusive<i64> = 5..=6;
const HIGH: RangeInclusive<i64> = 7..=8;

// ---- helpers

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

fn is_legal(ruleset: &DeclarativeRuleset, state: &GameState, action: &Action) -> bool {
    ruleset.legal_actions(state).contains(action)
}

/// Asserts that the Action is not a Legal Action, that it is refused with exactly `expected`, and
/// that the GameState is what it was before the call. A Rejection has no Event Trace.
fn assert_refused(
    ruleset: &DeclarativeRuleset,
    state: &GameState,
    action: &Action,
    expected: Rejection,
) {
    assert!(!is_legal(ruleset, state, action), "{action:?} is listed");
    let before = state.clone();
    assert_eq!(ruleset.transition(state, action), Err(expected));
    assert_eq!(state, &before, "a rejected Action changes nothing");
}

fn where_not_met(param: &str, card: CardInstanceId) -> Rejection {
    Rejection::WhereConditionNotMet {
        param: ParamName::new(param),
        card,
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

fn moved_face_down(card: CardInstanceId, seat: u32, from: &str, to: &str) -> Event {
    Event::CardMovedFaceDown {
        card,
        player: p(seat),
        from: zone(from),
        to: zone(to),
    }
}

fn turned(card: CardInstanceId, face: Face) -> Event {
    Event::CardTurned { card, face }
}

fn card_state(card: CardInstanceId, state: &str, value: FieldValue) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new(state),
        value,
    }
}

fn attacked(card: CardInstanceId) -> Event {
    card_state(card, "attacked", FieldValue::Bool(true))
}

fn normal_summoned(seat: u32, value: bool) -> Event {
    Event::PlayerStateChanged {
        player: p(seat),
        state: PlayerStateId::new("normal_summoned"),
        value: FieldValue::Bool(value),
    }
}

fn life_changed(seat: u32, value: i64) -> Event {
    Event::PlayerStateChanged {
        player: p(seat),
        state: PlayerStateId::new("life_points"),
        value: FieldValue::Int(value),
    }
}

fn cards_in(state: &GameState, seat: u32, zone_id: &str) -> Vec<CardInstanceId> {
    state
        .zone(p(seat), &zone(zone_id))
        .unwrap_or_else(|| panic!("the zone `{zone_id}` exists"))
        .to_vec()
}

fn instance_state(state: &GameState, card: CardInstanceId, name: &str) -> FieldValue {
    state
        .card(card)
        .expect("the card exists")
        .state_value(&StateName::new(name))
        .unwrap_or_else(|| panic!("the card has no `{name}`"))
        .clone()
}

fn position(state: &GameState, card: CardInstanceId) -> FieldValue {
    instance_state(state, card, "position")
}

fn position_fixed(state: &GameState, card: CardInstanceId) -> bool {
    instance_state(state, card, "position_fixed") == FieldValue::Bool(true)
}

fn face(state: &GameState, card: CardInstanceId) -> Face {
    state.card(card).expect("the card exists").face()
}

fn life_points(state: &GameState, seat: u32) -> i64 {
    match state.player_state_value(p(seat), &PlayerStateId::new("life_points")) {
        Some(FieldValue::Int(value)) => *value,
        other => panic!("life_points is {other:?}"),
    }
}

fn text(value: &str) -> FieldValue {
    FieldValue::Text(value.to_string())
}

fn end_turn(player: u32) -> Action {
    declared(player, "end_turn", &[])
}

fn to_battle(player: u32) -> Action {
    declared(player, "to_battle", &[])
}

fn set_monster(card: CardInstanceId) -> Action {
    declared(0, "set_monster", &[card])
}

fn flip_summon(card: CardInstanceId) -> Action {
    declared(0, "flip_summon", &[card])
}

fn change_position(card: CardInstanceId) -> Action {
    declared(0, "change_position", &[card])
}

fn fight(attacker: CardInstanceId, target: CardInstanceId) -> Action {
    declared(0, "attack", &[attacker, target])
}

fn direct_attack(attacker: CardInstanceId) -> Action {
    declared(0, "direct_attack", &[attacker])
}

/// The real Duel Ruleset with its two sample decks, at the Opening Position of Seed 0, and the
/// cards a scenario has taken so far.
struct Scene {
    ruleset: DeclarativeRuleset,
    state: GameState,
    taken: Vec<CardInstanceId>,
}

impl Scene {
    fn new() -> Self {
        let definition = load_ruleset_definition(RULESET).expect("the Duel Ruleset loads");
        let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
        let ruleset = DeclarativeRuleset::new(definition, catalog);
        let decks: Vec<_> = [DECK_A, DECK_B]
            .iter()
            .map(|yaml| {
                load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                    .expect("the sample deck is legal")
            })
            .collect();
        let state = ruleset
            .create_game(&decks, Seed(0))
            .expect("the decks create a game")
            .opening
            .state;
        Self {
            ruleset,
            state,
            taken: Vec::new(),
        }
    }

    /// The Card Definition id and the card type of `card`.
    fn kind(&self, card: CardInstanceId) -> (String, CardTypeId) {
        let definition = self
            .state
            .card(card)
            .expect("the card exists")
            .definition()
            .clone();
        let card_type = self
            .ruleset
            .catalog()
            .card(&definition)
            .expect("the definition is in the catalog")
            .card_type()
            .clone();
        (definition.as_str().to_string(), card_type)
    }

    /// The level of a monster.
    fn level(&self, card: CardInstanceId) -> i64 {
        let instance = self.state.card(card).expect("the card exists");
        let definition = self
            .ruleset
            .catalog()
            .card(instance.definition())
            .expect("the definition is in the catalog");
        match definition.field(&FieldName::new("level")) {
            Some(FieldValue::Int(level)) => *level,
            other => panic!("level is {other:?}"),
        }
    }

    fn owned_by(&self, seat: u32) -> Vec<CardInstanceId> {
        self.state
            .cards()
            .iter()
            .map(|card| card.id())
            .filter(|&id| self.state.card(id).map(|card| card.owner()) == Some(p(seat)))
            .filter(|id| !self.taken.contains(id))
            .collect()
    }

    /// Moves `card` to the `to` zone of its owner, face-up, by an Event that sets the scenario up.
    fn put(&mut self, card: CardInstanceId, to: &str) {
        let from = self
            .state
            .zone_of(card)
            .expect("the card is in a zone")
            .clone();
        let player = self.state.card(card).expect("the card exists").owner();
        self.state
            .apply(&Event::CardMoved {
                card,
                player,
                from,
                to: zone(to),
            })
            .expect("the scenario Event is accepted");
    }

    /// Puts `card` in the Monster Zone of its owner face-down and in defence position, as a set
    /// monster is, but not having arrived this Turn (`position_fixed` stays false).
    fn put_face_down(&mut self, card: CardInstanceId) {
        let from = self
            .state
            .zone_of(card)
            .expect("the card is in a zone")
            .clone();
        let player = self.state.card(card).expect("the card exists").owner();
        for event in [
            Event::CardMovedFaceDown {
                card,
                player,
                from,
                to: zone("monster_zone"),
            },
            card_state(card, "position", text("defence")),
        ] {
            self.state
                .apply(&event)
                .expect("the scenario Event is accepted");
        }
    }

    /// The first monster of `seat` in the level band `levels` that the scenario has not taken, put
    /// in the `to` zone.
    fn monster(&mut self, seat: u32, levels: RangeInclusive<i64>, to: &str) -> CardInstanceId {
        let card = self
            .owned_by(seat)
            .into_iter()
            .find(|&id| {
                self.kind(id).1 == CardTypeId::new("monster") && levels.contains(&self.level(id))
            })
            .unwrap_or_else(|| panic!("seat {seat} holds a monster of level {levels:?}"));
        self.taken.push(card);
        self.put(card, to);
        card
    }

    /// The first monster of `seat` made from `definition` that the scenario has not taken, put in
    /// the `to` zone.
    fn named(&mut self, seat: u32, definition: &str, to: &str) -> CardInstanceId {
        let card = self
            .owned_by(seat)
            .into_iter()
            .find(|&id| self.kind(id).0 == definition)
            .unwrap_or_else(|| panic!("seat {seat} holds a `{definition}`"));
        self.taken.push(card);
        self.put(card, to);
        card
    }

    fn legal(&self, action: &Action) -> bool {
        is_legal(&self.ruleset, &self.state, action)
    }

    fn take(&self, action: &Action) -> Transition<GameState, Event> {
        self.ruleset
            .transition(&self.state, action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"))
    }

    /// Takes the Action and goes on from the GameState it leads to.
    fn play(&mut self, action: &Action) {
        self.state = self.take(action).state;
    }

    /// An attack only pushes (ADR-0051): the Player with Priority, the defender, Passes, which
    /// resolves it. Takes `action`, asserts that it is only a push, takes the defender's Pass and
    /// returns what the attack did: the final state and the trace of the Pass without its first
    /// Event, the `ItemResolved` of the attack.
    fn resolve(&self, action: &Action) -> Transition<GameState, Event> {
        let pushed = self.take(action);
        assert!(
            matches!(pushed.trace.events(), [Event::ItemPushed { .. }]),
            "an attack only pushes: {:?}",
            pushed.trace.events()
        );
        let defender = pushed
            .state
            .priority()
            .expect("an attack opens the Response Window");
        let pass = Action::Pass { player: defender };
        let resolution = self
            .ruleset
            .transition(&pushed.state, &pass)
            .unwrap_or_else(|rejection| panic!("{pass:?} is rejected: {rejection:?}"));
        let Some((Event::ItemResolved { .. }, rest)) = resolution.trace.events().split_first()
        else {
            panic!(
                "a Pass starts with ItemResolved: {:?}",
                resolution.trace.events()
            );
        };
        Transition {
            state: resolution.state,
            trace: EventTrace::new(rest.to_vec()),
        }
    }

    fn refused(&self, action: &Action, expected: Rejection) {
        assert_refused(&self.ruleset, &self.state, action, expected);
    }

    /// Seat 0's Turn 3, in Battle: the two Players end their Turns, then seat 0 goes to Battle.
    fn go_to_seat_0_battle(&mut self) {
        self.play(&end_turn(0));
        self.play(&end_turn(1));
        self.play(&to_battle(0));
        assert_eq!(self.state.turn_number().map(|turn| turn.get()), Some(3));
        assert_eq!(self.state.active_player(), p(0));
    }
}

// ---- Set

#[test]
fn set_monster_puts_the_monster_face_down_in_defence_position() {
    let mut scene = Scene::new();
    let monster = scene.monster(0, LOW, "hand");
    let action = set_monster(monster);
    assert!(scene.legal(&action));

    let set = scene.take(&action);
    // The monster goes to the Monster Zone face-down in one Event, so its identity never shows
    // between a move and a turn; then the once-per-Turn flag, the position and the lock.
    assert_eq!(
        set.trace.events().to_vec(),
        vec![
            moved_face_down(monster, 0, "hand", "monster_zone"),
            normal_summoned(0, true),
            card_state(monster, "position", text("defence")),
            card_state(monster, "position_fixed", FieldValue::Bool(true)),
        ]
    );
    assert_eq!(cards_in(&set.state, 0, "monster_zone"), vec![monster]);
    assert!(!cards_in(&set.state, 0, "hand").contains(&monster));
    assert_eq!(face(&set.state, monster), Face::Down);
    assert_eq!(position(&set.state, monster), text("defence"));
    assert!(position_fixed(&set.state, monster));
}

#[test]
fn a_tribute_set_puts_the_monster_face_down() {
    // One tribute.
    let mut scene = Scene::new();
    let tribute = scene.monster(0, LOW, "monster_zone");
    let mid = scene.monster(0, MID, "hand");
    let action = declared(0, "tribute_set_one", &[mid, tribute]);
    assert!(scene.legal(&action));
    let set = scene.take(&action);
    assert_eq!(
        set.trace.events().to_vec(),
        vec![
            moved(tribute, 0, "monster_zone", "graveyard"),
            moved_face_down(mid, 0, "hand", "monster_zone"),
            normal_summoned(0, true),
            card_state(mid, "position", text("defence")),
            card_state(mid, "position_fixed", FieldValue::Bool(true)),
        ]
    );
    assert_eq!(cards_in(&set.state, 0, "monster_zone"), vec![mid]);
    assert_eq!(face(&set.state, mid), Face::Down);
    assert_eq!(position(&set.state, mid), text("defence"));

    // Two tributes.
    let mut scene = Scene::new();
    let tributes = [
        scene.monster(0, LOW, "monster_zone"),
        scene.monster(0, LOW, "monster_zone"),
    ];
    let high = scene.monster(0, HIGH, "hand");
    let action = declared(0, "tribute_set_two", &[high, tributes[0], tributes[1]]);
    assert!(scene.legal(&action));
    let set = scene.take(&action);
    assert_eq!(
        set.trace.events().to_vec(),
        vec![
            moved(tributes[0], 0, "monster_zone", "graveyard"),
            moved(tributes[1], 0, "monster_zone", "graveyard"),
            moved_face_down(high, 0, "hand", "monster_zone"),
            normal_summoned(0, true),
            card_state(high, "position", text("defence")),
            card_state(high, "position_fixed", FieldValue::Bool(true)),
        ]
    );
    assert_eq!(face(&set.state, high), Face::Down);

    // The tribute summons stay face-up.
    let mut scene = Scene::new();
    let tribute = scene.monster(0, LOW, "monster_zone");
    let mid = scene.monster(0, MID, "hand");
    let summoned = scene.take(&declared(0, "tribute_summon_one", &[mid, tribute]));
    assert_eq!(face(&summoned.state, mid), Face::Up);
}

// ---- Flip Summon

#[test]
fn flip_summon_turns_a_face_down_monster_face_up_in_attack_position() {
    let mut scene = Scene::new();
    let monster = scene.monster(0, LOW, "hand");
    scene.put_face_down(monster);
    assert!(!position_fixed(&scene.state, monster));
    let action = flip_summon(monster);
    assert!(scene.legal(&action));

    let flipped = scene.take(&action);
    // The turn, the attack position and the lock: and nothing of the once-per-Turn flag.
    assert_eq!(
        flipped.trace.events().to_vec(),
        vec![
            turned(monster, Face::Up),
            card_state(monster, "position", text("attack")),
            card_state(monster, "position_fixed", FieldValue::Bool(true)),
        ]
    );
    assert_eq!(face(&flipped.state, monster), Face::Up);
    assert_eq!(position(&flipped.state, monster), text("attack"));
    assert!(position_fixed(&flipped.state, monster));
    assert_eq!(cards_in(&flipped.state, 0, "monster_zone"), vec![monster]);

    // A face-up monster is not flip summoned, in either position.
    let mut scene = Scene::new();
    let up = scene.monster(0, LOW, "monster_zone");
    scene.refused(&flip_summon(up), where_not_met("monster", up));
    // And the opponent's monster is not the Player's own.
    let mut scene = Scene::new();
    let theirs = scene.monster(1, LOW, "hand");
    scene.put_face_down(theirs);
    assert!(!scene.legal(&flip_summon(theirs)));
}

#[test]
fn flip_summon_is_not_legal_on_the_turn_the_monster_was_set() {
    let mut scene = Scene::new();
    let monster = scene.monster(0, LOW, "hand");
    scene.play(&set_monster(monster));
    assert_eq!(face(&scene.state, monster), Face::Down);

    // It arrived this Turn (`position_fixed` is true): refused, and nothing changes.
    scene.refused(&flip_summon(monster), where_not_met("monster", monster));

    // On the owner's next Turn the End phase has lifted the lock: it is legal.
    scene.play(&end_turn(0));
    scene.play(&end_turn(1));
    assert_eq!(scene.state.turn_number().map(|turn| turn.get()), Some(3));
    assert!(scene.legal(&flip_summon(monster)));
    let flipped = scene.take(&flip_summon(monster));
    assert_eq!(face(&flipped.state, monster), Face::Up);
    assert_eq!(position(&flipped.state, monster), text("attack"));
}

#[test]
fn flip_summon_does_not_use_the_normal_summon() {
    // A flip summon after the Normal Summon of the Turn is legal, and leaves the flag as it was.
    let mut scene = Scene::new();
    let face_down = scene.monster(0, LOW, "hand");
    scene.put_face_down(face_down);
    let other = scene.monster(0, LOW, "hand");
    scene.play(&declared(0, "normal_summon", &[other]));
    assert_eq!(
        scene
            .state
            .player_state_value(p(0), &PlayerStateId::new("normal_summoned")),
        Some(&FieldValue::Bool(true))
    );
    assert!(scene.legal(&flip_summon(face_down)));
    let flipped = scene.take(&flip_summon(face_down));
    assert!(flipped
        .trace
        .events()
        .iter()
        .all(|event| !matches!(event, Event::PlayerStateChanged { .. })));
    assert_eq!(
        flipped
            .state
            .player_state_value(p(0), &PlayerStateId::new("normal_summoned")),
        Some(&FieldValue::Bool(true))
    );

    // A flip summon first leaves the Normal Summon of the Turn to be made.
    let mut scene = Scene::new();
    let face_down = scene.monster(0, LOW, "hand");
    scene.put_face_down(face_down);
    let other = scene.monster(0, LOW, "hand");
    scene.play(&flip_summon(face_down));
    assert_eq!(
        scene
            .state
            .player_state_value(p(0), &PlayerStateId::new("normal_summoned")),
        Some(&FieldValue::Bool(false))
    );
    let summon = declared(0, "normal_summon", &[other]);
    assert!(scene.legal(&summon));
    assert_eq!(
        scene.take(&summon).trace.events().to_vec(),
        vec![
            moved(other, 0, "hand", "monster_zone"),
            normal_summoned(0, true),
            card_state(other, "position_fixed", FieldValue::Bool(true)),
        ]
    );
}

// ---- Change Position

#[test]
fn change_position_takes_only_face_up_monsters() {
    let mut scene = Scene::new();
    let face_down = scene.monster(0, LOW, "hand");
    scene.put_face_down(face_down);
    let face_up = scene.monster(0, LOW, "monster_zone");

    // The face-down monster (defence position, not locked) is refused and not listed.
    scene.refused(
        &change_position(face_down),
        where_not_met("monster", face_down),
    );

    // The face-up one changes position as before.
    assert!(scene.legal(&change_position(face_up)));
    let changed = scene.take(&change_position(face_up));
    assert_eq!(
        changed.trace.events().to_vec(),
        vec![
            card_state(face_up, "position_fixed", FieldValue::Bool(true)),
            card_state(face_up, "position", text("defence")),
        ]
    );
    assert_eq!(face(&changed.state, face_up), Face::Up);
    assert_eq!(face(&changed.state, face_down), Face::Down);
}

// ---- Attack and Direct Attack

#[test]
fn attacking_a_face_down_defender_turns_it_face_up_before_the_def_comparison() {
    // Destroyed: the attacker's ATK (Thorn Knight, 1800) is above the DEF (Reed Stalker, 500).
    let mut scene = Scene::new();
    let attacker = scene.named(0, "thorn_knight", "monster_zone");
    let defender = scene.named(1, "reed_stalker", "hand");
    scene.put_face_down(defender);
    scene.go_to_seat_0_battle();
    assert!(scene.legal(&fight(attacker, defender)));
    let hit = scene.resolve(&fight(attacker, defender));
    assert_eq!(
        hit.trace.events().to_vec(),
        vec![
            attacked(attacker),
            turned(defender, Face::Up),
            moved(defender, 1, "monster_zone", "graveyard"),
        ]
    );
    assert_eq!(cards_in(&hit.state, 1, "graveyard"), vec![defender]);
    assert_eq!(
        cards_in(&hit.state, 1, "monster_zone"),
        Vec::<CardInstanceId>::new()
    );
    assert_eq!(life_points(&hit.state, 0), 4000);
    assert_eq!(life_points(&hit.state, 1), 4000);

    // Damage: the attacker's ATK (Lantern Moth, 400) is below the DEF (Stone Sentry, 1900). The
    // defender stays on the field, now face-up and still in defence position.
    let mut scene = Scene::new();
    let attacker = scene.named(0, "lantern_moth", "monster_zone");
    let defender = scene.named(1, "stone_sentry", "hand");
    scene.put_face_down(defender);
    scene.go_to_seat_0_battle();
    let hit = scene.resolve(&fight(attacker, defender));
    assert_eq!(
        hit.trace.events().to_vec(),
        vec![
            attacked(attacker),
            turned(defender, Face::Up),
            life_changed(0, 4000 - (1900 - 400)),
        ]
    );
    assert_eq!(cards_in(&hit.state, 1, "monster_zone"), vec![defender]);
    assert_eq!(face(&hit.state, defender), Face::Up);
    assert_eq!(position(&hit.state, defender), text("defence"));
    assert_eq!(life_points(&hit.state, 0), 2500);

    // Equal ATK and DEF (Ember Fox, 1200; Thorn Knight, 1200): the flip is all that happens.
    let mut scene = Scene::new();
    let attacker = scene.named(0, "ember_fox", "monster_zone");
    let defender = scene.named(1, "thorn_knight", "hand");
    scene.put_face_down(defender);
    scene.go_to_seat_0_battle();
    let hit = scene.resolve(&fight(attacker, defender));
    assert_eq!(
        hit.trace.events().to_vec(),
        vec![attacked(attacker), turned(defender, Face::Up)]
    );
    assert_eq!(face(&hit.state, defender), Face::Up);

    // A face-up defender is not turned: no `CardTurned` in the trace.
    let mut scene = Scene::new();
    let attacker = scene.named(0, "thorn_knight", "monster_zone");
    let defender = scene.named(1, "reed_stalker", "monster_zone");
    scene.state = scene
        .state
        .apply_trace(&[card_state(defender, "position", text("defence"))])
        .expect("the scenario Event is accepted");
    scene.go_to_seat_0_battle();
    let hit = scene.resolve(&fight(attacker, defender));
    assert!(hit
        .trace
        .events()
        .iter()
        .all(|event| !matches!(event, Event::CardTurned { .. })));
}

#[test]
fn a_face_down_monster_blocks_a_direct_attack() {
    let mut scene = Scene::new();
    let attacker = scene.named(0, "thorn_knight", "monster_zone");
    let defender = scene.named(1, "reed_stalker", "hand");
    scene.put_face_down(defender);
    scene.go_to_seat_0_battle();

    // The face-down monster counts as a monster: the opponent's Monster Zone is not empty, so a
    // direct attack is refused, and the attack on it is legal.
    scene.refused(
        &direct_attack(attacker),
        where_not_met("attacker", attacker),
    );
    assert!(scene.legal(&fight(attacker, defender)));

    // Without it the direct attack is legal.
    let mut scene = Scene::new();
    let attacker = scene.named(0, "thorn_knight", "monster_zone");
    scene.go_to_seat_0_battle();
    assert!(scene.legal(&direct_attack(attacker)));
}
