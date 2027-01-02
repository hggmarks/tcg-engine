//! Acceptance tests for ticket [66] (#169, ADR-0075), the loading half: several Active Zones, the
//! `moved` and `pushed` trigger matchers and the `own_turn` expression.
//!
//! The `effects` block has two forms, `active_zone: <zone>` (ADR-0024, kept, so the frozen rulesets
//! load unchanged) and `active_zones: [<zone>, ...]` (new, in the order the scan takes them); exactly
//! one of the two is given. Every error is asserted whole, kind and path.
//!
//! The tests edit the text of the real Leader Ruleset (`effects: { active_zones: [leader_area,
//! character_area, stage_area] }`) and its real catalog, and name the frozen rulesets that must load as before.

use tcg_engine::card_catalog::{CardId, CatalogError, CatalogErrorKind};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::ruleset_definition::{
    DefinitionError, DefinitionErrorKind, ReferenceTarget, RulesetDefinition, ZoneId,
};
use tcg_loader::{load_card_catalog, load_ruleset_definition, CatalogLoadError, LoadError};

const LEADER_RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const LEADER_CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const EFFECTS_RULESET: &str =
    include_str!("../../../rulesets/effects-ruleset/effects-ruleset.yaml");
const RESPONSE_RULESET: &str =
    include_str!("../../../rulesets/response-ruleset/response-ruleset.yaml");
const DUEL_RULESET: &str = include_str!("../../../rulesets/duel-ruleset/duel-ruleset.yaml");
const SMALL_RULESET: &str = include_str!("../../../rulesets/small-ruleset/small-ruleset.yaml");

/// The `effects` block of the Leader Ruleset, as the file writes it.
const LEADER_EFFECTS: &str =
    "effects:\n  active_zones: [leader_area, character_area, stage_area]\n  lost_when_moved: true\n";

/// The window of an attack, as the file writes it.
const BATTLE_WINDOW: &str =
    "  - { id: battle, opened_by: [attack], actions: [block, counter, counter_with_event_card], fizzles_after: [attack, block] }\n";

fn path() -> DefinitionPath {
    DefinitionPath::root()
}

fn zones(ids: &[&str]) -> Vec<ZoneId> {
    ids.iter().map(|id| ZoneId::new(*id)).collect()
}

fn edit(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "`{from}` occurs exactly once in the text"
    );
    text.replacen(from, to, 1)
}

/// The Leader Ruleset with its `effects` block replaced by `block`.
fn leader_with_effects(block: &str) -> String {
    edit(LEADER_RULESET, LEADER_EFFECTS, block)
}

fn definition_error(text: &str) -> DefinitionError {
    match load_ruleset_definition(text) {
        Err(LoadError::Definition(error)) => error,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

fn leader_definition() -> RulesetDefinition {
    load_ruleset_definition(LEADER_RULESET).expect("the Leader Ruleset loads")
}

// ---- the effects block

#[test]
fn an_effects_block_declares_several_active_zones() {
    let definition = leader_definition();
    assert_eq!(definition.meta().version().get(), 15);
    assert_eq!(
        definition.effects_active_zones(),
        zones(&["leader_area", "character_area", "stage_area"]).as_slice()
    );
    assert!(definition.is_effects_active_zone(&ZoneId::new("leader_area")));
    assert!(definition.is_effects_active_zone(&ZoneId::new("character_area")));
    assert!(definition.is_effects_active_zone(&ZoneId::new("stage_area")));
    for other in [
        "hand",
        "trash",
        "deck",
        "given_don",
        "cost_area",
        "life_area",
    ] {
        assert!(
            !definition.is_effects_active_zone(&ZoneId::new(other)),
            "{other} is not an Active Zone"
        );
    }

    // The order is the file's: reversing it reverses the list.
    let reversed = leader_with_effects(
        "effects:\n  active_zones: [stage_area, character_area, leader_area]\n",
    );
    assert_eq!(
        load_ruleset_definition(&reversed)
            .expect("loads")
            .effects_active_zones(),
        zones(&["stage_area", "character_area", "leader_area"]).as_slice()
    );
}

#[test]
fn the_one_zone_form_still_loads_as_one_active_zone() {
    // The frozen rulesets keep their one-zone form, byte for byte, and read as a list of one.
    for (name, text, expected) in [
        ("Effects", EFFECTS_RULESET, "field"),
        ("Response", RESPONSE_RULESET, "field"),
        ("Duel", DUEL_RULESET, "spell_trap_zone"),
    ] {
        let definition = load_ruleset_definition(text).expect("the frozen ruleset loads");
        assert_eq!(
            definition.effects_active_zones(),
            zones(&[expected]).as_slice(),
            "{name} Ruleset"
        );
        assert!(
            text.contains(&format!("  active_zone: {expected}\n")),
            "{name} Ruleset is written in the one-zone form"
        );
    }
    // The Small Ruleset has no `effects` block: no Active Zone.
    let small = load_ruleset_definition(SMALL_RULESET).expect("the Small Ruleset loads");
    assert_eq!(small.effects_active_zones(), &[] as &[ZoneId]);

    // And the Leader Ruleset itself accepts the one-zone form.
    let one = leader_with_effects("effects:\n  active_zone: character_area\n");
    assert_eq!(
        load_ruleset_definition(&one)
            .expect("loads")
            .effects_active_zones(),
        zones(&["character_area"]).as_slice()
    );
}

#[test]
fn both_active_zone_forms_in_one_effects_block_are_refused() {
    let both = leader_with_effects(
        "effects:\n  active_zone: character_area\n  active_zones: [leader_area]\n",
    );
    assert_eq!(
        definition_error(&both),
        DefinitionError {
            path: path().key("effects"),
            kind: DefinitionErrorKind::ActiveZoneFormsBoth,
        }
    );
}

#[test]
fn an_effects_block_with_neither_active_zone_form_is_refused() {
    let neither = leader_with_effects("effects: {}\n");
    assert_eq!(
        definition_error(&neither),
        DefinitionError {
            path: path().key("effects"),
            kind: DefinitionErrorKind::ActiveZoneMissing,
        }
    );
}

#[test]
fn an_empty_list_of_active_zones_is_refused() {
    let empty = leader_with_effects("effects:\n  active_zones: []\n");
    assert_eq!(
        definition_error(&empty),
        DefinitionError {
            path: path().key("effects").key("active_zones"),
            kind: DefinitionErrorKind::ActiveZonesEmpty,
        }
    );
}

#[test]
fn a_repeated_active_zone_is_refused_at_its_second_place() {
    let repeated = leader_with_effects(
        "effects:\n  active_zones: [character_area, leader_area, character_area]\n",
    );
    assert_eq!(
        definition_error(&repeated),
        DefinitionError {
            path: path().key("effects").key("active_zones").index(2),
            kind: DefinitionErrorKind::ActiveZoneRepeated {
                zone: "character_area".to_string(),
            },
        }
    );
}

#[test]
fn an_undeclared_active_zone_is_a_dangling_reference_in_either_form() {
    let several = leader_with_effects("effects:\n  active_zones: [leader_area, battlefield]\n");
    assert_eq!(
        definition_error(&several),
        DefinitionError {
            path: path().key("effects").key("active_zones").index(1),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "battlefield".to_string(),
            },
        }
    );
    let one = leader_with_effects("effects:\n  active_zone: battlefield\n");
    assert_eq!(
        definition_error(&one),
        DefinitionError {
            path: path().key("effects").key("active_zone"),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "battlefield".to_string(),
            },
        }
    );
}

#[test]
fn a_null_active_zones_and_a_non_list_are_syntax_errors() {
    for block in [
        "effects:\n  active_zones:\n",
        "effects:\n  active_zones: character_area\n",
        "effects:\n  active_zones: [leader_area]\n  active_zone:\n",
        "effects:\n  active_zones: [leader_area]\n  other: 1\n",
    ] {
        let text = leader_with_effects(block);
        assert!(
            matches!(load_ruleset_definition(&text), Err(LoadError::Yaml(_))),
            "`{block}` is a syntax error"
        );
    }
}

#[test]
fn an_ability_window_needs_every_active_zone_to_be_public_and_names_the_first_that_is_not() {
    // A window that allows abilities: every Active Zone holds the card of an ability, which the
    // public Stack shows (ADR-0038).
    let window = edit(
        LEADER_RULESET,
        BATTLE_WINDOW,
        "  - { id: battle, opened_by: [attack], actions: [block, counter, counter_with_event_card], abilities: true }\n",
    );
    let at = path().key("windows").id("battle").key("abilities");

    // Both public: loads.
    assert!(load_ruleset_definition(&window).is_ok());

    // `hand` (owner) and `life_area` (hidden) are not public: the first one declared is named, wherever
    // it stands in the list.
    for (block, named) in [
        (
            "effects:\n  active_zones: [character_area, hand, life_area]\n",
            "hand",
        ),
        (
            "effects:\n  active_zones: [leader_area, character_area, life_area, hand]\n",
            "life_area",
        ),
        ("effects:\n  active_zone: hand\n", "hand"),
    ] {
        let text = edit(&window, LEADER_EFFECTS, block);
        assert_eq!(
            definition_error(&text),
            DefinitionError {
                path: at.clone(),
                kind: DefinitionErrorKind::AbilitiesActiveZoneNotPublic {
                    zone: named.to_string(),
                },
            },
            "{block}"
        );
    }

    // No `effects` block at all keeps its own error.
    let without = edit(&window, LEADER_EFFECTS, "");
    assert_eq!(
        definition_error(&without),
        DefinitionError {
            path: at,
            kind: DefinitionErrorKind::AbilitiesWithoutActiveZone,
        }
    );
}

// ---- own_turn

#[test]
fn own_turn_outside_a_card_effect_is_a_load_error() {
    let text = edit(
        LEADER_RULESET,
        "    effects: [ { end_turn: {} } ]",
        "    effects: [ { if: { own_turn: {} }, then: [ { end_turn: {} } ] } ]",
    );
    assert_eq!(
        definition_error(&text),
        DefinitionError {
            path: path()
                .key("actions")
                .id("pass_turn")
                .key("effects")
                .index(0)
                .key("if"),
            kind: DefinitionErrorKind::OwnTurnOutsideCardEffect,
        }
    );

    // A win condition judges a Player, not a card: `own_turn` is no more allowed there.
    let win = edit(
        LEADER_RULESET,
        "    when: { draw_from_empty: life_area }",
        "    when: { own_turn: {} }",
    );
    assert_eq!(
        definition_error(&win),
        DefinitionError {
            path: path().key("win_conditions").id("life_out").key("when"),
            kind: DefinitionErrorKind::OwnTurnOutsideCardEffect,
        }
    );
}

#[test]
fn own_turn_takes_an_empty_map_only() {
    let text = edit(
        LEADER_RULESET,
        "    effects: [ { end_turn: {} } ]",
        "    effects: [ { if: { own_turn: 1 }, then: [ { end_turn: {} } ] } ]",
    );
    assert!(matches!(
        load_ruleset_definition(&text),
        Err(LoadError::Yaml(_))
    ));
}

// ---- the moved and pushed matchers

/// The real Leader catalog with one more Character, `sage`, whose Card Effects are `effects` (the
/// text of a flow list).
fn catalog_with_sage(effects: &str) -> String {
    format!(
        "{LEADER_CATALOG}  - {{ id: sage, type: character, fields: {{ name: \"Sage\", cost: 1, power: 1000, counter: 0, blocker: false, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }}, effects: {effects} }}\n"
    )
}

fn catalog_error(effects: &str) -> CatalogError {
    match load_card_catalog(&leader_definition(), &catalog_with_sage(effects)) {
        Err(CatalogLoadError::Catalog(error)) => error,
        other => panic!("expected a catalog error, got {other:?}"),
    }
}

/// `cards[sage].effects[0].on`.
fn on() -> DefinitionPath {
    path()
        .key("cards")
        .id("sage")
        .key("effects")
        .index(0)
        .key("on")
}

const DRAW: &str = "do: [ { draw: { player: controller, from: deck, to: hand, count: 1 } } ]";

#[test]
fn the_moved_and_pushed_matchers_are_accepted_when_they_name_declared_things() {
    for matcher in [
        "{ moved: { from: character_area, to: trash } }",
        "{ moved: { from: hand, to: trash } }",
        "{ pushed: { action: attack, param: attacker } }",
        "{ pushed: { action: attack, param: target } }",
        // An action a window lists is pushed too.
        "{ pushed: { action: block, param: blocker } }",
        "{ pushed: { action: counter, param: card } }",
    ] {
        let effects = format!("[ {{ on: {matcher}, {DRAW} }} ]");
        let catalog = load_card_catalog(&leader_definition(), &catalog_with_sage(&effects))
            .unwrap_or_else(|error| panic!("`{matcher}` is refused: {error:?}"));
        assert!(catalog.card(&CardId::new("sage")).is_some());
    }
}

#[test]
fn a_moved_matcher_names_declared_zones() {
    let error = catalog_error(&format!(
        "[ {{ on: {{ moved: {{ from: battlefield, to: trash }} }}, {DRAW} }} ]"
    ));
    assert_eq!(
        error,
        CatalogError {
            path: on().key("moved").key("from"),
            kind: CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "battlefield".to_string(),
            },
        }
    );
    let error = catalog_error(&format!(
        "[ {{ on: {{ moved: {{ from: character_area, to: graveyard }} }}, {DRAW} }} ]"
    ));
    assert_eq!(
        error,
        CatalogError {
            path: on().key("moved").key("to"),
            kind: CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "graveyard".to_string(),
            },
        }
    );
}

#[test]
fn a_pushed_matcher_names_a_declared_action() {
    let error = catalog_error(&format!(
        "[ {{ on: {{ pushed: {{ action: smite, param: attacker }} }}, {DRAW} }} ]"
    ));
    assert_eq!(
        error,
        CatalogError {
            path: on().key("pushed").key("action"),
            kind: CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::Action,
                id: "smite".to_string(),
            },
        }
    );
}

#[test]
fn a_pushed_matcher_names_an_action_that_some_window_pushes() {
    // `play_character` is in the Main phase and no window lists it: it never reaches the Stack, so
    // the trigger would never fire.
    let error = catalog_error(&format!(
        "[ {{ on: {{ pushed: {{ action: play_character, param: card }} }}, {DRAW} }} ]"
    ));
    assert_eq!(
        error,
        CatalogError {
            path: on().key("pushed").key("action"),
            kind: CatalogErrorKind::TriggerActionNeverPushed {
                action: "play_character".to_string(),
            },
        }
    );
}

#[test]
fn a_pushed_matcher_names_a_param_of_its_action() {
    let error = catalog_error(&format!(
        "[ {{ on: {{ pushed: {{ action: attack, param: victim }} }}, {DRAW} }} ]"
    ));
    assert_eq!(
        error,
        CatalogError {
            path: on().key("pushed").key("param"),
            kind: CatalogErrorKind::UnknownTriggerParam {
                action: "attack".to_string(),
                param: "victim".to_string(),
            },
        }
    );
}

#[test]
fn a_matcher_with_a_missing_or_extra_key_is_a_syntax_error() {
    for matcher in [
        "{ pushed: { param: attacker } }",
        "{ pushed: { action: attack, param: attacker, zone: character_area } }",
        "{ moved: { from: character_area } }",
        "{ moved: { to: trash } }",
        "{ moved: { from: character_area, to: trash, extra: 1 } }",
        "{ moved: character_area }",
    ] {
        let effects = format!("[ {{ on: {matcher}, {DRAW} }} ]");
        assert!(
            matches!(
                load_card_catalog(&leader_definition(), &catalog_with_sage(&effects)),
                Err(CatalogLoadError::Yaml(_))
            ),
            "`{matcher}` is a syntax error"
        );
    }
}

#[test]
fn own_turn_is_a_bool_a_card_effect_may_test() {
    let effects = "[ { while: { own_turn: {} }, modify: { field: power, amount: 1000 } } ]";
    assert!(load_card_catalog(&leader_definition(), &catalog_with_sage(effects)).is_ok());
    let effects =
        format!("[ {{ on: {{ enter: character_area }}, if: {{ own_turn: {{}} }}, {DRAW} }} ]");
    assert!(load_card_catalog(&leader_definition(), &catalog_with_sage(&effects)).is_ok());
}
