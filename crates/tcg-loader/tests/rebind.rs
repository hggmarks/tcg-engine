//! Acceptance tests for ticket [65] (ADR-0074): the Rebind effect, `rebind: { param, card }`, which
//! replaces the Bound Card of `param` in the Opening Item (the bottom Stack Item, whose Action opened
//! the Response Window) by `card`.
//!
//! Load checks: three typed errors at the effect (`RebindOutsideWindowAction`, `RebindParamNotInOpener`
//! at `.rebind.param`, `RebindCardTypeMismatch` at `.rebind.card`), each on the real Leader Ruleset
//! edited as text, one edit per error; a Card Effect is the same error wrapped in a catalog error.
//! Applying: `GameState::apply` of `OpeningItemRebound` on a Stack the real Response Ruleset builds,
//! with its errors (`StackEmpty`, `RebindParamNotBound`, `CardNotInZone`) and the state unchanged on
//! each. The rule that uses it, `block`, is in `leader_battle.rs`; the Observed Event's wire form is in
//! `crates/tcg-wire/tests/observed_round_trip.rs`.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::card_catalog::{CatalogError, CatalogErrorKind};
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, ApplyError, Argument, BoundCard, CardInstanceId, DeclarativeRuleset, Event, GameState,
    StackItem, StackSource,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::Ruleset;
use tcg_engine::ruleset_definition::{
    ActionId, DefinitionError, DefinitionErrorKind, FieldValue, ParamName, ReferenceTarget,
    StateName, ZoneId,
};
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, CatalogLoadError, LoadError,
};

const LEADER_RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const EFFECTS_RULESET: &str =
    include_str!("../../../rulesets/effects-ruleset/effects-ruleset.yaml");
const EFFECTS_CATALOG: &str =
    include_str!("../../../rulesets/effects-ruleset/effects-catalog.yaml");
const RESPONSE_RULESET: &str =
    include_str!("../../../rulesets/response-ruleset/response-ruleset.yaml");
const RESPONSE_CATALOG: &str =
    include_str!("../../../rulesets/response-ruleset/response-catalog.yaml");
const RESPONSE_DECK_A: &str = include_str!("../../../rulesets/response-ruleset/decks/deck-a.yaml");
const RESPONSE_DECK_B: &str = include_str!("../../../rulesets/response-ruleset/decks/deck-b.yaml");
const LEADER_CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const LEADER_DECK_A: &str = include_str!("fixtures/leader-deck-a-v12.yaml");
const LEADER_DECK_B: &str = include_str!("fixtures/leader-deck-b-v12.yaml");

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

fn path() -> DefinitionPath {
    DefinitionPath::root()
}

fn edit(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "`{from}` occurs once in the text"
    );
    text.replacen(from, to, 1)
}

/// The error the engine reports for `yaml`.
fn definition_error(yaml: &str) -> DefinitionError {
    match load_ruleset_definition(yaml) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

/// `block`'s one effect, as the Leader Ruleset writes it.
const BLOCK_REBIND: &str = "{ rebind: { param: target, card: { ref: blocker } } }";

/// The first effect of `attack` in the Leader Ruleset: an `if` on the target's card type.
const ATTACK_FIRST_EFFECT: &str =
    "    effects:\n      - if:\n          is_card_type: [{ ref: target }, character]\n";

/// The effects of `play_character`, which `replace_character` does not begin with.
const PLAY_EFFECTS: &str = "    effects:\n      - move: { card: { ref: card }, to: character_area }\n      - set_state: { card: { ref: card }, state: recently_played, value: true }\n";

/// An Action that opens the window `battle` too, in the Leader Ruleset text edited: it takes
/// `striker`, rests it, and binds `target_param` (one text line, or none).
fn with_second_opener(target_param: &str) -> String {
    let yaml = edit(
        LEADER_RULESET,
        "opened_by: [attack]",
        "opened_by: [attack, lunge]",
    );
    let yaml = edit(
        &yaml,
        "actions: [play_character, replace_character, play_stage, replace_stage, use_event_card, give_don, use_don_minus, attack, pass_turn]",
        "actions: [play_character, replace_character, play_stage, replace_stage, use_event_card, give_don, use_don_minus, attack, lunge, pass_turn]",
    );
    edit(
        &yaml,
        "  - id: pass_turn\n",
        &format!(
            "  - id: lunge\n    params:\n      - {{ name: striker, zone: character_area, card_type: character }}\n{target_param}    cost:\n      - tap: {{ card: {{ ref: striker }} }}\n    effects: []\n  - id: pass_turn\n"
        ),
    )
}

// ---- load checks

#[test]
fn a_rebind_outside_a_window_action_is_rejected_at_the_effect() {
    // In an action no window lists: `play_character`, whose effects are `move` and `set_state`.
    let yaml = edit(
        LEADER_RULESET,
        PLAY_EFFECTS,
        &format!("{PLAY_EFFECTS}      - rebind: {{ param: target, card: {{ ref: card }} }}\n"),
    );
    let error = definition_error(&yaml);
    assert_eq!(error.kind, DefinitionErrorKind::RebindOutsideWindowAction);
    assert_eq!(
        error.path,
        path()
            .key("actions")
            .id("play_character")
            .key("effects")
            .index(2)
            .key("rebind")
    );

    // In an `opened_by` action: `attack` is not in the window's `actions`, and its item is the
    // Opening Item itself, so it has nothing to rebind.
    let yaml = edit(
        LEADER_RULESET,
        ATTACK_FIRST_EFFECT,
        "    effects:\n      - rebind: { param: target, card: { ref: attacker } }\n      - if:\n          is_card_type: [{ ref: target }, character]\n",
    );
    let error = definition_error(&yaml);
    assert_eq!(error.kind, DefinitionErrorKind::RebindOutsideWindowAction);
    assert_eq!(
        error.path,
        path()
            .key("actions")
            .id("attack")
            .key("effects")
            .index(0)
            .key("rebind")
    );
}

/// Where a ruleset names `lunge`, an action that rebinds `target`: each of the three lists that
/// says who takes it, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Placement {
    in_the_main_phase: bool,
    opens_the_window: bool,
    listed_by_the_window: bool,
}

/// The Leader Ruleset with the action `lunge`, named by the lists `placement` says.
fn placed(placement: Placement) -> String {
    let mut yaml = edit(
        LEADER_RULESET,
        "  - id: pass_turn\n",
        "  - id: lunge\n    params:\n      - { name: striker, zone: character_area, card_type: character }\n      - { name: target, zone: character_area, card_type: character, owner: opponent }\n    cost:\n      - tap: { card: { ref: striker } }\n    effects: [ { rebind: { param: target, card: { ref: striker } } } ]\n  - id: pass_turn\n",
    );
    if placement.in_the_main_phase {
        yaml = edit(
            &yaml,
            "actions: [play_character, replace_character, play_stage, replace_stage, use_event_card, give_don, use_don_minus, attack, pass_turn]",
            "actions: [play_character, replace_character, play_stage, replace_stage, use_event_card, give_don, use_don_minus, attack, lunge, pass_turn]",
        );
    }
    if placement.opens_the_window {
        yaml = edit(&yaml, "opened_by: [attack]", "opened_by: [attack, lunge]");
    }
    if placement.listed_by_the_window {
        yaml = edit(
            &yaml,
            "actions: [block, counter, counter_with_event_card]",
            "actions: [block, counter, counter_with_event_card, lunge]",
        );
    }
    yaml
}

/// `lunge` opens the window `battle`, is listed in its `actions` too, is in no phase, and rebinds
/// `target`: only the `opens` clause of the check refuses it.
fn lunge_ruleset() -> String {
    placed(Placement {
        in_the_main_phase: false,
        opens_the_window: true,
        listed_by_the_window: true,
    })
}

/// `shove` is listed by the Main phase and by the window `battle`, and rebinds `target`.
fn shove_ruleset() -> String {
    let yaml = edit(
        LEADER_RULESET,
        "{ id: battle, opened_by: [attack], actions: [block, counter, counter_with_event_card], fizzles_after: [attack, block] }",
        "{ id: battle, opened_by: [attack], actions: [block, counter, counter_with_event_card, shove] }",
    );
    let yaml = edit(
        &yaml,
        "actions: [play_character, replace_character, play_stage, replace_stage, use_event_card, give_don, use_don_minus, attack, pass_turn]",
        "actions: [play_character, replace_character, play_stage, replace_stage, use_event_card, give_don, use_don_minus, attack, shove, pass_turn]",
    );
    edit(
        &yaml,
        "  - id: pass_turn\n",
        "  - id: shove\n    params:\n      - { name: striker, zone: character_area, card_type: character }\n    effects: [ { rebind: { param: target, card: { ref: striker } } } ]\n  - id: pass_turn\n",
    )
}

/// An action that is both in a window's `opened_by` and in its `actions` pushes the Opening Item
/// itself, so its own `rebind` would find no Stack when it resolves: refused at load.
#[test]
fn a_rebind_in_an_action_that_also_opens_a_window_is_rejected_at_the_effect() {
    let error = definition_error(&lunge_ruleset());
    assert_eq!(error.kind, DefinitionErrorKind::RebindOutsideWindowAction);
    assert_eq!(
        error.path,
        path()
            .key("actions")
            .id("lunge")
            .key("effects")
            .index(0)
            .key("rebind")
    );
}

/// An action a phase lists is taken outside any window, where no Opening Item exists.
#[test]
fn a_rebind_in_an_action_a_phase_also_lists_is_rejected_at_the_effect() {
    let error = definition_error(&shove_ruleset());
    assert_eq!(error.kind, DefinitionErrorKind::RebindOutsideWindowAction);
    assert_eq!(
        error.path,
        path()
            .key("actions")
            .id("shove")
            .key("effects")
            .index(0)
            .key("rebind")
    );
}

/// Every placement of an action that rebinds, and not one fixture per error kind: a `rebind` loads
/// only in an action that a window lists, that opens no window and that no phase lists.
#[test]
fn a_rebind_loads_only_in_an_action_that_a_window_lists_and_nothing_else_takes() {
    let refused_at = path()
        .key("actions")
        .id("lunge")
        .key("effects")
        .index(0)
        .key("rebind");
    let both = [false, true];
    let mut loaded = Vec::new();
    for in_the_main_phase in both {
        for opens_the_window in both {
            for listed_by_the_window in both {
                let placement = Placement {
                    in_the_main_phase,
                    opens_the_window,
                    listed_by_the_window,
                };
                let yaml = placed(placement);
                match load_ruleset_definition(&yaml) {
                    Ok(definition) => loaded.push((placement, definition)),
                    Err(LoadError::Definition(error)) => assert_eq!(
                        error,
                        DefinitionError {
                            path: refused_at.clone(),
                            kind: DefinitionErrorKind::RebindOutsideWindowAction,
                        },
                        "{placement:?}"
                    ),
                    Err(other) => panic!("{placement:?}: {other:?}"),
                }
            }
        }
    }

    let placements: Vec<Placement> = loaded.iter().map(|(placement, _)| *placement).collect();
    assert_eq!(
        placements,
        [Placement {
            in_the_main_phase: false,
            opens_the_window: false,
            listed_by_the_window: true,
        }]
    );

    // And the Game of the one that loads is not stuck.
    for (_, definition) in loaded {
        let catalog =
            load_card_catalog(&definition, LEADER_CATALOG).expect("the Leader catalog loads");
        let ruleset = DeclarativeRuleset::new(definition, catalog);
        let decks: Vec<DeckList> = [LEADER_DECK_A, LEADER_DECK_B]
            .iter()
            .map(|yaml| {
                load_deck_list(ruleset.definition(), ruleset.catalog(), yaml).expect("a legal deck")
            })
            .collect();
        liveness::assert_live(&ruleset, &decks);
    }
}

#[test]
fn a_rebind_in_a_card_effect_is_rejected_at_the_effect() {
    // `lamp_keeper` of the Effects Ruleset's catalog draws when it enters the field; its `do` rebinds.
    let definition = load_ruleset_definition(EFFECTS_RULESET).expect("the Effects Ruleset loads");
    let catalog = edit(
        EFFECTS_CATALOG,
        "        do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ]\n  # Draws at the start",
        "        do: [ { rebind: { param: target, card: { ref: self } } } ]\n  # Draws at the start",
    );
    match load_card_catalog(&definition, &catalog) {
        Err(CatalogLoadError::Catalog(error)) => assert_eq!(
            error,
            CatalogError {
                path: path()
                    .key("cards")
                    .id("lamp_keeper")
                    .key("effects")
                    .index(0)
                    .key("do")
                    .index(0)
                    .key("rebind"),
                kind: CatalogErrorKind::InvalidCardEffect {
                    error: Box::new(DefinitionErrorKind::RebindOutsideWindowAction),
                },
            }
        ),
        other => panic!("expected a catalog error, got {other:?}"),
    }
}

#[test]
fn a_rebind_in_a_window_action_loads_even_inside_an_if() {
    let yaml = edit(
        LEADER_RULESET,
        BLOCK_REBIND,
        &format!("{{ if: true, then: [ {BLOCK_REBIND} ] }}"),
    );
    load_ruleset_definition(&yaml).expect("a rebind nested in an `if` of a window action loads");
}

#[test]
fn a_rebind_of_a_param_some_opener_does_not_bind_is_rejected_at_the_param() {
    // `lunge` opens the window `battle` too and binds no `target`.
    let yaml = with_second_opener("");
    let error = definition_error(&yaml);
    assert_eq!(
        error.kind,
        DefinitionErrorKind::RebindParamNotInOpener {
            param: "target".to_string(),
            action: "lunge".to_string(),
        }
    );
    assert_eq!(
        error.path,
        path()
            .key("actions")
            .id("block")
            .key("effects")
            .index(0)
            .key("rebind")
            .key("param")
    );
}

#[test]
fn a_rebind_to_a_card_type_the_openers_param_may_not_take_is_rejected_at_the_card() {
    // `lunge` binds a `target` that is a Leader only; `block`'s `blocker` is a Character, which the
    // `target` of `attack` may take and the one of `lunge` may not.
    let yaml = with_second_opener(
        "      - { name: target, zone: leader_area, card_type: leader, owner: opponent }\n",
    );
    let error = definition_error(&yaml);
    assert_eq!(
        error.kind,
        DefinitionErrorKind::RebindCardTypeMismatch {
            card_type: "character".to_string(),
            param: "target".to_string(),
            action: "lunge".to_string(),
        }
    );
    assert_eq!(
        error.path,
        path()
            .key("actions")
            .id("block")
            .key("effects")
            .index(0)
            .key("rebind")
            .key("card")
    );

    // The same second opener with a `target` the blocker's type fits loads.
    let fits = with_second_opener(
        "      - { name: target, zone: character_area, card_type: character, owner: opponent }\n",
    );
    load_ruleset_definition(&fits).expect("a second opener whose target takes a Character loads");
}

// ---- applying

/// The real Response Ruleset, its sample decks, and a scene: seat 0's attacker (a `river_otter`) on
/// its field, untapped, and seat 1's two `moss_sprite`s on its field, both tapped. Seat 0 acts.
struct Scene {
    ruleset: DeclarativeRuleset,
    state: GameState,
    attacker: CardInstanceId,
    target: CardInstanceId,
    other: CardInstanceId,
}

fn moved(card: CardInstanceId, seat: u32, from: &str, to: &str) -> Event {
    Event::CardMoved {
        card,
        player: p(seat),
        from: zone(from),
        to: zone(to),
    }
}

fn scene() -> Scene {
    let definition = load_ruleset_definition(RESPONSE_RULESET).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, RESPONSE_CATALOG).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<DeckList> = [RESPONSE_DECK_A, RESPONSE_DECK_B]
        .iter()
        .map(|yaml| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), yaml).expect("a legal deck")
        })
        .collect();
    let mut state = ruleset
        .create_game(&decks, Seed(4))
        .expect("the decks create a game")
        .opening
        .state;
    let place = |state: &mut GameState, definition: &str, seat: u32| {
        let found = state
            .cards()
            .iter()
            .find(|card| {
                card.owner() == p(seat)
                    && card.definition().as_str() == definition
                    && state.zone_of(card.id()) != Some(&zone("field"))
            })
            .map(|card| card.id())
            .expect("the deck holds the card");
        let from = state.zone_of(found).expect("in a zone").clone();
        state
            .apply(&Event::CardMoved {
                card: found,
                player: p(seat),
                from,
                to: zone("field"),
            })
            .expect("the arrangement is accepted");
        found
    };
    let attacker = place(&mut state, "river_otter", 0);
    let target = place(&mut state, "moss_sprite", 1);
    let other = place(&mut state, "moss_sprite", 1);
    for card in [target, other] {
        state
            .apply(&Event::CardStateChanged {
                card,
                state: StateName::new("tapped"),
                value: FieldValue::Bool(true),
            })
            .expect("the arrangement is accepted");
    }
    Scene {
        ruleset,
        state,
        attacker,
        target,
        other,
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

fn rebound(param: &str, card: CardInstanceId, zone_id: &str) -> Event {
    Event::OpeningItemRebound {
        param: ParamName::new(param),
        card,
        zone: zone(zone_id),
    }
}

/// The state after seat 0's attack of `attacker` on `target`: one Stack Item, the Opening Item.
fn attack_pushed(scene: &Scene) -> GameState {
    let action = Action::Declared {
        player: p(0),
        action: ActionId::new("attack"),
        arguments: vec![Argument::Card(scene.attacker), Argument::Card(scene.target)],
    };
    scene
        .ruleset
        .transition(&scene.state, &action)
        .expect("the attack is accepted")
        .state
}

#[test]
fn applying_a_rebind_replaces_the_bound_card_of_the_param_in_place() {
    let scene = scene();
    let mut state = attack_pushed(&scene);
    assert_eq!(state.stack().len(), 1);

    state
        .apply(&rebound("target", scene.other, "field"))
        .expect("the rebind applies");

    // The same item, the same position of the bound card, the card replaced and not `left`.
    assert_eq!(
        state.stack(),
        [StackItem {
            controller: p(0),
            source: StackSource::Action(ActionId::new("attack")),
            bound: vec![
                bound("attacker", scene.attacker, "field"),
                bound("target", scene.other, "field"),
            ],
        }]
    );
    // Nothing else changed: the cards stay where they were and the Stack's Priority is the same.
    assert_eq!(state.zone(p(1), &zone("field")).map(<[_]>::len), Some(2));
    assert_eq!(state.priority(), Some(p(1)));
    // A second rebind replaces it again: the Opening Item is rebound as often as the ruleset says.
    state
        .apply(&rebound("target", scene.target, "field"))
        .expect("a second rebind applies");
    assert_eq!(
        state.stack()[0].bound[1],
        bound("target", scene.target, "field")
    );
}

#[test]
fn a_rebind_without_a_stack_item_a_bound_param_or_the_card_in_the_zone_is_an_error_that_changes_nothing(
) {
    let scene = scene();

    // No Stack Item: the window is not open.
    let mut idle = scene.state.clone();
    let before = idle.clone();
    assert_eq!(
        idle.apply(&rebound("target", scene.other, "field")),
        Err(ApplyError::StackEmpty)
    );
    assert_eq!(idle, before);

    // The Opening Item binds `attacker` and `target`; nothing else.
    let mut pushed = attack_pushed(&scene);
    let before = pushed.clone();
    assert_eq!(
        pushed.apply(&rebound("blocker", scene.other, "field")),
        Err(ApplyError::RebindParamNotBound {
            param: ParamName::new("blocker"),
        })
    );
    assert_eq!(pushed, before);

    // The card must be in the zone the Event names: `other` is on the field, not in the trash.
    assert_eq!(
        pushed.apply(&rebound("target", scene.other, "trash")),
        Err(ApplyError::CardNotInZone {
            card: scene.other,
            player: p(1),
            zone: zone("trash"),
        })
    );
    assert_eq!(pushed, before);

    // A card in no zone it names, moved away first, is refused the same way.
    let mut moved_away = pushed.clone();
    moved_away
        .apply(&moved(scene.other, 1, "field", "trash"))
        .expect("the move applies");
    let before = moved_away.clone();
    assert_eq!(
        moved_away.apply(&rebound("target", scene.other, "field")),
        Err(ApplyError::CardNotInZone {
            card: scene.other,
            player: p(1),
            zone: zone("field"),
        })
    );
    assert_eq!(moved_away, before);
}

/// A Card Choice that binds the name `chosen` (ADR-0090), and a `rebind` to that name.
const CHOOSE: &str = "{ choose_card: { name: chosen, decider: controller, zone: character_area, card_type: character } }";
const REBIND_CHOSEN: &str = "{ rebind: { param: target, card: { ref: chosen } } }";

/// `actions[block].effects`.
fn block_effects() -> DefinitionPath {
    path().key("actions").id("block").key("effects")
}

/// `card` of a `rebind` that names what is no param of its action.
fn no_such_param(rebind: DefinitionPath) -> DefinitionError {
    DefinitionError {
        path: rebind.key("rebind").key("card"),
        kind: DefinitionErrorKind::DanglingReference {
            target: ReferenceTarget::Param,
            id: "chosen".to_string(),
        },
    }
}

#[test]
fn a_rebind_to_a_name_a_card_choice_binds_is_a_dangling_reference() {
    // A `rebind`'s card is a param of the action, never a name a Card Choice binds (ADR-0090):
    // at the top level, inside an `if` and inside an option.
    for (effects, rebind) in [
        (
            format!("{CHOOSE}, {REBIND_CHOSEN}"),
            block_effects().index(1),
        ),
        (
            format!("{{ if: true, then: [ {CHOOSE}, {REBIND_CHOSEN} ] }}"),
            block_effects().index(0).key("then").index(1),
        ),
        (
            format!("{{ choose_one: {{ decider: controller, options: [ [], [ {CHOOSE}, {REBIND_CHOSEN} ] ] }} }}"),
            block_effects()
                .index(0)
                .key("choose_one")
                .key("options")
                .index(1)
                .index(1),
        ),
    ] {
        let yaml = edit(LEADER_RULESET, BLOCK_REBIND, &effects);
        assert_eq!(definition_error(&yaml), no_such_param(rebind), "{effects}");
    }
}

#[test]
fn a_rebind_outside_a_window_action_is_reported_before_its_chosen_name() {
    let yaml = edit(
        LEADER_RULESET,
        PLAY_EFFECTS,
        &format!("{PLAY_EFFECTS}      - {CHOOSE}\n      - {REBIND_CHOSEN}\n"),
    );
    assert_eq!(
        definition_error(&yaml),
        DefinitionError {
            path: path()
                .key("actions")
                .id("play_character")
                .key("effects")
                .index(3)
                .key("rebind"),
            kind: DefinitionErrorKind::RebindOutsideWindowAction,
        }
    );
}

#[test]
fn a_rebind_to_a_chosen_name_is_reported_before_the_opener_checks() {
    // `lunge` opens the window `battle` too and binds no `target`, and `block` rebinds to a name
    // its Card Choice binds.
    let yaml = edit(
        &with_second_opener(""),
        BLOCK_REBIND,
        &format!("{CHOOSE}, {REBIND_CHOSEN}"),
    );
    assert_eq!(
        definition_error(&yaml),
        no_such_param(block_effects().index(1))
    );
}

#[test]
fn a_rebind_in_an_option_of_an_action_no_window_lists_is_rejected_at_the_effect() {
    let yaml = edit(
        LEADER_RULESET,
        PLAY_EFFECTS,
        &format!("{PLAY_EFFECTS}      - choose_one: {{ decider: controller, options: [ [], [ {{ rebind: {{ param: target, card: {{ ref: card }} }} }} ] ] }}\n"),
    );
    assert_eq!(
        definition_error(&yaml),
        DefinitionError {
            path: path()
                .key("actions")
                .id("play_character")
                .key("effects")
                .index(2)
                .key("choose_one")
                .key("options")
                .index(1)
                .index(0)
                .key("rebind"),
            kind: DefinitionErrorKind::RebindOutsideWindowAction,
        }
    );
}
