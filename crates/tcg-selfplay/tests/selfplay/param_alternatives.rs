//! Guardrail #230: every Param Alternative of every `one_of` of an action param of the current
//! ruleset, the Leader Ruleset, is used by an accepted Action.
//!
//! The engine decides what "used" is, and no Where Condition is read here. An alternative is
//! *disabled* by writing its `where` as the constant `false`, and an accepted Action **uses** it
//! when the ruleset with that alternative disabled refuses the same Action in the same prior
//! GameState: no other alternative of the param fits, so it is the one that bound.
//!
//! The Actions are those of self-play Games of the sample decks. An alternative that no shipped
//! card can reach is listed in `LISTED` with a scene, Games that do use it.
//!
//! What it does not prove: that each condition of a `where` matters. A `one_of` of a `choose_card`
//! and a param of the simple form are not read.

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{Action, Argument, DeclarativeRuleset, GameState};
use tcg_engine::random::Seed;
use tcg_engine::ruleset::Ruleset;
use tcg_engine::ruleset_definition::{
    ActionId, ExpressionDraft, FieldName, FieldValue, ParamCardsDraft, RulesetDefinition,
};
use tcg_loader::{load_card_catalog, load_deck_list, parse_ruleset_draft};
use tcg_selfplay::{self_play, Checks, SelfPlayGame};

use crate::common::{
    declared, edit, ruleset_from, steps, LEADER_CATALOG, LEADER_DECK_A, LEADER_DECK_B,
    LEADER_RULESET, MAX_STEPS,
};

/// The most Seeds a search plays: the pinned range. A search stops as soon as it has what it needs.
const SEEDS: u64 = 1000;

/// An alternative that no shipped card can reach, with Games that use it.
struct ListedAlternative {
    path: &'static str,
    scene: fn() -> Scene,
}

const LISTED: [ListedAlternative; 1] = [
    // No shipped Leader has a DON!! -X. The rules of this alternative are tested by
    // `don_minus_of_a_leader_returns_a_card_of_its_own_and_one_of_another_host_once_per_turn`
    // (`crates/tcg-loader/tests/leader_don_effects.rs`).
    ListedAlternative {
        path: "actions[use_don_minus].params[card].one_of[0]",
        scene: don_minus_leader,
    },
];

/// The texts of the Games of a search. Seat 1 always plays the sample Deck B.
struct Scene {
    ruleset: String,
    catalog: String,
    first_deck: String,
}

impl Scene {
    /// The Games of the sample decks.
    fn shipped() -> Scene {
        Scene {
            ruleset: LEADER_RULESET.to_owned(),
            catalog: LEADER_CATALOG.to_owned(),
            first_deck: LEADER_DECK_A.to_owned(),
        }
    }

    fn ruleset_and_decks(&self) -> (DeclarativeRuleset, Vec<DeckList>) {
        let ruleset = ruleset_from(&self.ruleset, &self.catalog);
        let decks = [self.first_deck.as_str(), LEADER_DECK_B]
            .map(|yaml| {
                load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                    .expect("the deck is legal")
            })
            .to_vec();
        (ruleset, decks)
    }

    fn game(ruleset: &DeclarativeRuleset, decks: &[DeckList], seed: u64) -> SelfPlayGame {
        self_play(ruleset, decks, Seed(seed), MAX_STEPS, Checks::Off)
            .unwrap_or_else(|failure| panic!("{failure}"))
    }
}

/// A Leader with a DON!! -2 [Once Per Turn], draw a card: a test-only card.
const DON_MINUS_LEADER: &str = "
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

/// The sample decks, with `levy_regent` as the Leader of seat 0.
fn don_minus_leader() -> Scene {
    Scene {
        catalog: format!("{LEADER_CATALOG}{DON_MINUS_LEADER}"),
        first_deck: edit(
            LEADER_DECK_A,
            "{ card: marshal_veyra, count: 1 }",
            "{ card: levy_regent, count: 1 }",
        ),
        ..Scene::shipped()
    }
}

/// The path of the alternative `index` of a param, in the form of the definition errors.
fn alternative_path(action: &str, param: &str, index: usize) -> String {
    format!("actions[{action}].params[{param}].one_of[{index}]")
}

/// A ruleset in which one alternative can be filled by no card.
struct DisabledAlternative {
    path: String,
    action: ActionId,
    ruleset: DeclarativeRuleset,
}

/// One ruleset per alternative of every `one_of` of an action param, with that alternative
/// disabled, in declared order. An alternative is disabled, not removed, so that the refs that
/// read the param still resolve. The Content Hash stays that of `ruleset_yaml`.
fn each_alternative_disabled(ruleset_yaml: &str, catalog_yaml: &str) -> Vec<DisabledAlternative> {
    let draft = parse_ruleset_draft(ruleset_yaml).expect("the ruleset parses");
    let mut disabled = Vec::new();
    for (action_index, action) in draft.actions.iter().enumerate() {
        for (param_index, param) in action.params.iter().enumerate() {
            let ParamCardsDraft::OneOf(alternatives) = &param.cards else {
                continue;
            };
            for index in 0..alternatives.len() {
                let path = alternative_path(&action.id, &param.name, index);
                let mut edited = draft.clone();
                let ParamCardsDraft::OneOf(edited_alternatives) =
                    &mut edited.actions[action_index].params[param_index].cards
                else {
                    unreachable!("the clone has the same form");
                };
                edited_alternatives[index].condition =
                    Some(ExpressionDraft::Literal(FieldValue::Bool(false)));
                let definition = RulesetDefinition::validate(edited)
                    .unwrap_or_else(|error| panic!("{path} disabled does not load: {error:?}"));
                let catalog = load_card_catalog(&definition, catalog_yaml)
                    .unwrap_or_else(|error| panic!("{path} disabled: the catalog: {error:?}"));
                disabled.push(DisabledAlternative {
                    path,
                    action: ActionId::new(action.id.as_str()),
                    ruleset: DeclarativeRuleset::new(definition, catalog),
                });
            }
        }
    }
    disabled
}

/// Removes from `unused` the alternatives that `action`, accepted in `prior`, uses: those of its
/// action whose ruleset refuses it.
fn drop_used(unused: &mut Vec<DisabledAlternative>, prior: &GameState, action: &Action) {
    let Some((_, id, _)) = declared(action) else {
        return;
    };
    unused.retain(|alternative| {
        alternative.action != *id || alternative.ruleset.transition(prior, action).is_ok()
    });
}

/// Plays the Games of `scene`, one Seed after the other, and drops from `unused` what each accepted
/// Action uses, until only paths of `kept` are left or the `SEEDS` Seeds run out.
fn drop_used_by_games(scene: &Scene, unused: &mut Vec<DisabledAlternative>, kept: &[&str]) {
    let (ruleset, decks) = scene.ruleset_and_decks();
    for seed in 0..SEEDS {
        if unused
            .iter()
            .all(|alternative| kept.contains(&alternative.path.as_str()))
        {
            return;
        }
        let game = Scene::game(&ruleset, &decks, seed);
        for (step, action) in steps(&ruleset, &game).iter().zip(game.record.actions()) {
            drop_used(unused, &step.prior, action);
        }
    }
}

fn paths(alternatives: &[DisabledAlternative]) -> Vec<String> {
    alternatives
        .iter()
        .map(|alternative| alternative.path.clone())
        .collect()
}

/// The paths of the alternatives of the params that have more than one, read from the compiled
/// definition. It does not tell a `one_of` of one alternative from the simple form of a param.
fn paths_of_the_definition(definition: &RulesetDefinition) -> Vec<String> {
    let mut paths = Vec::new();
    for action in definition.actions() {
        for param in action.params() {
            let count = param.alternatives().len();
            if count > 1 {
                paths.extend((0..count).map(|index| {
                    alternative_path(action.id().as_str(), param.name().as_str(), index)
                }));
            }
        }
    }
    paths
}

/// One line per alternative that is wrong: unused by the Games and not listed, or listed although
/// the Games use it or there is no such alternative.
fn alternative_failures(all: &[String], unused: &[String], listed: &[&str]) -> Vec<String> {
    let unlisted = unused
        .iter()
        .filter(|path| !listed.contains(&path.as_str()))
        .map(|path| format!("{path}: no accepted Action uses it and it is not listed"));
    let stale = listed.iter().filter_map(|&path| {
        if !all.iter().any(|one| one == path) {
            Some(format!("{path}: listed, but there is no such alternative"))
        } else if !unused.iter().any(|one| one == path) {
            Some(format!(
                "{path}: listed, but the Games of the sample decks use it"
            ))
        } else {
            None
        }
    });
    unlisted.chain(stale).collect()
}

#[test]
fn every_alternative_of_an_action_param_is_used_by_an_accepted_action() {
    let shipped = Scene::shipped();
    let mut unused = each_alternative_disabled(&shipped.ruleset, &shipped.catalog);
    let all = paths(&unused);
    let (ruleset, _) = shipped.ruleset_and_decks();
    assert_eq!(all, paths_of_the_definition(ruleset.definition()));

    let listed: Vec<&str> = LISTED.iter().map(|entry| entry.path).collect();
    drop_used_by_games(&shipped, &mut unused, &listed);
    let mut failures = alternative_failures(&all, &paths(&unused), &listed);

    for entry in &LISTED {
        let scene = (entry.scene)();
        let mut its_own = each_alternative_disabled(&scene.ruleset, &scene.catalog);
        its_own.retain(|alternative| alternative.path == entry.path);
        drop_used_by_games(&scene, &mut its_own, &[]);
        failures.extend(
            paths(&its_own)
                .iter()
                .map(|path| format!("{path}: the Games of its scene do not use it")),
        );
    }
    assert_eq!(failures, Vec::<String>::new());
}

#[test]
fn an_alternative_that_no_action_uses_is_named() {
    // A third host of `give_don` that no card can fill: a Leader is never in the DON!! deck.
    const HOSTS_END: &str = "          - { zone: character_area, card_type: character }
    cost:
      - tap: { card: { ref: card } }";
    let with_a_third_host = HOSTS_END.replace(
        "\n    cost:",
        "\n          - { zone: don_deck, card_type: leader }\n    cost:",
    );
    let scene = Scene {
        ruleset: edit(LEADER_RULESET, HOSTS_END, &with_a_third_host),
        ..Scene::shipped()
    };
    let added = "actions[give_don].params[host].one_of[2]";
    let mut unused = each_alternative_disabled(&scene.ruleset, &scene.catalog);
    let all = paths(&unused);
    let listed: Vec<&str> = LISTED.iter().map(|entry| entry.path).collect();

    // The search stops once only the listed ones and the added one are left.
    let kept: Vec<&str> = listed.iter().copied().chain([added]).collect();
    drop_used_by_games(&scene, &mut unused, &kept);

    assert_eq!(
        alternative_failures(&all, &paths(&unused), &listed),
        [format!(
            "{added}: no accepted Action uses it and it is not listed"
        )]
    );
}

#[test]
fn a_listed_alternative_that_the_games_use_is_named() {
    let all = ["used".to_owned(), "unused".to_owned()];
    let unused = ["unused".to_owned()];

    assert_eq!(
        alternative_failures(&all, &unused, &["unused", "used", "absent"]),
        [
            "used: listed, but the Games of the sample decks use it",
            "absent: listed, but there is no such alternative",
        ]
    );
}

/// The paths that `drop_used` removes for the first accepted `attack` of a Leader whose attacker's
/// card satisfies `attacker`, in the Games of the sample decks.
fn used_by_an_attack_on_a_leader(
    attacker: impl Fn(&str, &dyn Fn(&str) -> bool) -> bool,
) -> Vec<String> {
    let scene = Scene::shipped();
    let (ruleset, decks) = scene.ruleset_and_decks();
    let card_of = |state: &GameState, argument: &Argument| {
        let Argument::Card(card) = argument;
        let definition = state.card(*card).expect("the card exists").definition();
        ruleset
            .catalog()
            .card(definition)
            .expect("the card is in the catalog")
    };
    for seed in 0..SEEDS {
        let game = Scene::game(&ruleset, &decks, seed);
        for (step, action) in steps(&ruleset, &game).iter().zip(game.record.actions()) {
            let Some((_, id, [by, on])) = declared(action) else {
                continue;
            };
            if id.as_str() != "attack" {
                continue;
            }
            let card = card_of(&step.prior, by);
            let flag =
                |name: &str| card.field(&FieldName::new(name)) == Some(&FieldValue::Bool(true));
            if card_of(&step.prior, on).card_type().as_str() != "leader"
                || !attacker(card.card_type().as_str(), &flag)
            {
                continue;
            }
            let mut unused = each_alternative_disabled(&scene.ruleset, &scene.catalog);
            let all = paths(&unused);
            drop_used(&mut unused, &step.prior, action);
            let left = paths(&unused);
            return all
                .into_iter()
                .filter(|path| !left.contains(path))
                .collect();
        }
    }
    panic!("no such attack in {SEEDS} Games");
}

#[test]
fn an_action_uses_only_the_alternative_that_admits_it() {
    assert_eq!(
        used_by_an_attack_on_a_leader(|card_type, _| card_type == "leader"),
        [
            "actions[attack].params[attacker].one_of[3]",
            "actions[attack].params[target].one_of[1]",
        ]
    );
    assert_eq!(
        used_by_an_attack_on_a_leader(|card_type, flag| {
            card_type == "character" && !flag("rush") && !flag("rush_character")
        }),
        [
            "actions[attack].params[attacker].one_of[0]",
            "actions[attack].params[target].one_of[1]",
        ]
    );
}
