//! Acceptance tests for ticket [76] (#195, ADR-0088): `on_fizzle`, the effects of an action that run
//! in place of its `effects` when its Stack Item Fizzles (ADR-0037), with the item's controller as the
//! acting Player.
//!
//! The rulesets are the Response Ruleset's text edited in memory (the file is frozen): its `attack`
//! takes an `on_fizzle`, and the window takes `snipe`, a response that moves a Creature of the
//! opponent to the trash, so the attack can lose its attacker. A scene is arranged by applying Events
//! to the GameState, as an arrangement is not a transition.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Argument, BoundCard, CardInstanceId, DeclarativeRuleset, Event, GameState, StackItem,
    StackSource,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::Ruleset;
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, FieldValue, ParamName, ReferenceTarget,
    StateName, ZoneId,
};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition, LoadError};

const RESPONSE_RULESET: &str =
    include_str!("../../../rulesets/response-ruleset/response-ruleset.yaml");
const RESPONSE_CATALOG: &str =
    include_str!("../../../rulesets/response-ruleset/response-catalog.yaml");
const RESPONSE_DECK_A: &str = include_str!("../../../rulesets/response-ruleset/decks/deck-a.yaml");
const RESPONSE_DECK_B: &str = include_str!("../../../rulesets/response-ruleset/decks/deck-b.yaml");
const EFFECTS_RULESET: &str =
    include_str!("../../../rulesets/effects-ruleset/effects-ruleset.yaml");

/// A draw for the opponent of the acting Player and one for the Active Player.
const ON_FIZZLE: [&str; 2] = [
    "{ draw: { player: opponent, from: deck, to: hand, count: 1 } }",
    "{ draw: { player: active, from: mana_deck, to: mana_zone, count: 1 } }",
];

/// The last cost of `attack`, after which a line of the action stands.
const ATTACK_COST: &str = "      - tap: { card: { ref: attacker } }\n";

const SNIPE: &str = "  - id: snipe
    params:
      - { name: victim, zone: field, card_type: creature, owner: opponent }
    effects:
      - move: { card: { ref: victim }, to: trash }
  - id: pass_turn
";

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

fn edit(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "`{from}` occurs once in the text"
    );
    text.replacen(from, to, 1)
}

/// The Response Ruleset whose window takes `snipe` too.
fn with_snipe() -> String {
    let yaml = edit(
        RESPONSE_RULESET,
        "    actions: [fast_play]\n",
        "    actions: [fast_play, snipe]\n",
    );
    edit(&yaml, "  - id: pass_turn\n", SNIPE)
}

/// `yaml` with `effects` as the `on_fizzle` of `attack`.
fn with_on_fizzle(yaml: &str, effects: &[&str]) -> String {
    edit(
        yaml,
        ATTACK_COST,
        &format!("{ATTACK_COST}    on_fizzle: [ {} ]\n", effects.join(", ")),
    )
}

fn definition_error(yaml: &str) -> DefinitionError {
    match load_ruleset_definition(yaml) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

fn action_path(action: &str, key: &'static str) -> DefinitionPath {
    DefinitionPath::root().key("actions").id(action).key(key)
}

fn declared(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: p(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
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

fn top(state: &GameState, seat: u32, id: &str) -> CardInstanceId {
    *state
        .zone(p(seat), &zone(id))
        .expect("the zone exists")
        .last()
        .expect("the zone holds a card")
}

/// A Game in Turn 1 with a `river_otter` of seat 0 in the field, which has declared an attack on the
/// Leader of seat 1.
struct Scene {
    ruleset: DeclarativeRuleset,
    state: GameState,
    attacker: CardInstanceId,
    leader: CardInstanceId,
}

impl Scene {
    fn attacking(yaml: &str) -> Self {
        let definition = load_ruleset_definition(yaml).expect("the ruleset loads");
        let catalog = load_card_catalog(&definition, RESPONSE_CATALOG).expect("the catalog loads");
        let ruleset = DeclarativeRuleset::new(definition, catalog);
        let decks: Vec<DeckList> = [RESPONSE_DECK_A, RESPONSE_DECK_B]
            .iter()
            .map(|yaml| {
                load_deck_list(ruleset.definition(), ruleset.catalog(), yaml).expect("a legal deck")
            })
            .collect();
        liveness::assert_live(&ruleset, &decks);
        let mut state = ruleset
            .create_game(&decks, Seed(4))
            .expect("the decks create a game")
            .opening
            .state;
        let attacker = state
            .cards()
            .iter()
            .find(|card| card.owner() == p(0) && card.definition().as_str() == "river_otter")
            .map(|card| card.id())
            .expect("deck A holds a river_otter");
        let from = state
            .zone_of(attacker)
            .expect("the card is in a zone")
            .clone();
        state
            .apply(&moved(attacker, 0, from.as_str(), "field"))
            .expect("the arranged Event is accepted");
        let leader = top(&state, 1, "leader_zone");
        let mut scene = Scene {
            ruleset,
            state,
            attacker,
            leader,
        };
        scene.act(declared(0, "attack", &[attacker, leader]));
        scene
    }

    fn act(&mut self, action: Action) -> Vec<Event> {
        let transition = self
            .ruleset
            .transition(&self.state, &action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"));
        self.state = transition.state;
        transition.trace.events().to_vec()
    }

    fn pass(&mut self, seat: u32) -> Vec<Event> {
        self.act(Action::Pass { player: p(seat) })
    }

    /// Seat 1 snipes the attacker and the snipe resolves: the attack is on top, its attacker gone.
    fn lose_the_attacker(&mut self) {
        self.act(declared(1, "snipe", &[self.attacker]));
        self.pass(0);
    }

    fn attack_item(&self, left: bool) -> StackItem {
        StackItem {
            controller: p(0),
            source: StackSource::Action(ActionId::new("attack")),
            bound: vec![
                BoundCard {
                    param: ParamName::new("attacker"),
                    card: self.attacker,
                    zone: zone("field"),
                    left,
                },
                BoundCard {
                    param: ParamName::new("target"),
                    card: self.leader,
                    zone: zone("leader_zone"),
                    left: false,
                },
            ],
        }
    }
}

// ---- what runs

#[test]
fn a_fizzling_action_runs_its_on_fizzle_effects() {
    let mut scene = Scene::attacking(&with_on_fizzle(&with_snipe(), &ON_FIZZLE));
    scene.lose_the_attacker();
    let card = top(&scene.state, 1, "deck");
    let mana = top(&scene.state, 0, "mana_deck");
    let item = scene.attack_item(true);

    // Seat 1 passes, and the acting Player of the effects is still the item's controller, seat 0:
    // `opponent` is seat 1. None of the attack's `effects` runs.
    assert_eq!(
        scene.pass(1),
        [
            Event::ItemFizzled { item },
            moved(card, 1, "deck", "hand"),
            moved(mana, 0, "mana_deck", "mana_zone"),
        ]
    );
    assert!(scene.state.stack().is_empty());
}

#[test]
fn a_resolving_action_does_not_run_its_on_fizzle_effects() {
    let mut scene = Scene::attacking(&with_on_fizzle(&with_snipe(), &ON_FIZZLE));
    let life = StateName::new("current_life");
    let Some(FieldValue::Int(before)) = scene
        .state
        .card(scene.leader)
        .and_then(|card| card.state_value(&life))
        .cloned()
    else {
        panic!("the Leader has a current_life");
    };
    let item = scene.attack_item(false);
    let leader = scene.leader;

    assert_eq!(
        scene.pass(1),
        [
            Event::ItemResolved { item },
            Event::CardStateChanged {
                card: leader,
                state: life,
                value: FieldValue::Int(before - 1),
            },
        ]
    );
}

#[test]
fn a_fizzling_action_without_on_fizzle_effects_only_fizzles() {
    for yaml in [with_snipe(), with_on_fizzle(&with_snipe(), &[])] {
        let mut scene = Scene::attacking(&yaml);
        scene.lose_the_attacker();
        let item = scene.attack_item(true);
        assert_eq!(scene.pass(1), [Event::ItemFizzled { item }]);
    }
}

// ---- load checks

#[test]
fn on_fizzle_effects_are_refused_where_they_cannot_run() {
    let refused = |effects: &[&str], kind: DefinitionErrorKind, path: DefinitionPath| {
        assert_eq!(
            definition_error(&with_on_fizzle(&with_snipe(), effects)),
            DefinitionError { path, kind },
            "{effects:?}"
        );
    };
    let at = |index: usize| action_path("attack", "on_fizzle").index(index);
    let draw = ON_FIZZLE[0];

    // No param is in scope: a card of the item may be the one that left.
    refused(
        &[draw, "{ move: { card: { ref: attacker }, to: trash } }"],
        DefinitionErrorKind::DanglingReference {
            target: ReferenceTarget::Param,
            id: "attacker".to_string(),
        },
        at(1).key("move").key("card"),
    );
    refused(
        &["{ choose_card: { name: victim, decider: controller, zone: field, card_type: creature } }"],
        DefinitionErrorKind::ChoiceOutsideTriggeredEffect,
        at(0).key("choose_card"),
    );
    refused(
        &["{ rebind: { param: target, card: { ref: attacker } } }"],
        DefinitionErrorKind::RebindOutsideWindowAction,
        at(0).key("rebind"),
    );
    refused(
        &["{ if: true, then: [ { rebind: { param: target, card: { ref: attacker } } } ] }"],
        DefinitionErrorKind::RebindOutsideWindowAction,
        at(0).key("then").index(0).key("rebind"),
    );
    refused(
        &[draw, "{ end_turn: {} }"],
        DefinitionErrorKind::EndTurnInPushedAction,
        at(1),
    );
    refused(
        &["{ advance_phase: {} }"],
        DefinitionErrorKind::AdvancePhaseInPushedAction,
        at(0),
    );
    refused(
        &["{ end_turn: {} }", draw],
        DefinitionErrorKind::EndTurnNotLast,
        at(0),
    );
    refused(
        &["{ if: true, then: [ { end_turn: {} } ] }"],
        DefinitionErrorKind::EndTurnInIfEffect,
        at(0).key("then").index(0),
    );

    // A window action may have one, but not a `rebind` in it: its item is gone when it runs.
    let yaml = edit(
        &with_snipe(),
        "      - move: { card: { ref: victim }, to: trash }\n",
        "      - move: { card: { ref: victim }, to: trash }\n    on_fizzle: [ { rebind: { param: target, card: { ref: victim } } } ]\n",
    );
    assert_eq!(
        definition_error(&yaml),
        DefinitionError {
            path: action_path("snipe", "on_fizzle").index(0).key("rebind"),
            kind: DefinitionErrorKind::RebindOutsideWindowAction,
        }
    );

    // An action no window lists or opens is never pushed, so it never Fizzles.
    let never_pushed = |yaml: &str, action: &str| {
        assert_eq!(
            definition_error(yaml),
            DefinitionError {
                path: action_path(action, "on_fizzle"),
                kind: DefinitionErrorKind::OnFizzleInActionNeverPushed,
            },
            "{action}"
        );
    };
    let phase_action = |yaml: &str| {
        edit(
            yaml,
            "  - id: play_creature\n",
            &format!("  - id: play_creature\n    on_fizzle: [ {draw} ]\n"),
        )
    };
    never_pushed(&phase_action(RESPONSE_RULESET), "play_creature");
    // And in a ruleset with no window at all.
    never_pushed(&phase_action(EFFECTS_RULESET), "play_creature");
    load_ruleset_definition(&edit(
        EFFECTS_RULESET,
        "  - id: play_creature\n",
        "  - id: play_creature\n    on_fizzle: []\n",
    ))
    .expect("an empty `on_fizzle` is no `on_fizzle`");
}

/// Both lists wrong: the error of `effects` is the one reported, both where each action is checked
/// and where the pushed actions are checked against the windows.
#[test]
fn the_effects_of_an_action_are_checked_before_its_on_fizzle_effects() {
    // The check of an action: each list names a param that is not in scope.
    let effects_name_nobody = edit(
        &with_snipe(),
        "    effects:\n      - if:\n          is_card_type:",
        "    effects:\n      - move: { card: { ref: nobody }, to: trash }\n      - if:\n          is_card_type:",
    );
    let yaml = with_on_fizzle(
        &effects_name_nobody,
        &["{ move: { card: { ref: attacker }, to: trash } }"],
    );
    assert_eq!(
        definition_error(&yaml),
        DefinitionError {
            path: action_path("attack", "effects")
                .index(0)
                .key("move")
                .key("card"),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Param,
                id: "nobody".to_string(),
            },
        }
    );

    // The check of the pushed actions: each list leaves the phase.
    let effects_end_the_turn = edit(
        &with_snipe(),
        "state: current_life, amount: -1 } } ]\n",
        "state: current_life, amount: -1 } } ]\n      - end_turn: {}\n",
    );
    let yaml = with_on_fizzle(&effects_end_the_turn, &["{ advance_phase: {} }"]);
    assert_eq!(
        definition_error(&yaml),
        DefinitionError {
            path: action_path("attack", "effects").index(1),
            kind: DefinitionErrorKind::EndTurnInPushedAction,
        }
    );
}
