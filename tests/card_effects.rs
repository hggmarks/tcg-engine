//! Acceptance tests for ticket #49: the Card Effect envelope on a Card Definition, validated against
//! an already loaded Ruleset Definition (ADR-0022).
//!
//! Drafts are built in Rust, the way a code frontend would build them. Every error test asserts the
//! whole `CatalogError`: kind and path. A well-formed Card Effect of either shape is accepted and
//! kept by its Card Definition: triggered since ticket #50 (ADR-0023), continuous since ticket #51
//! (ADR-0024).

mod common;

use common::{
    card, catalog_meta, creature_id, path, small_catalog, small_catalog_draft, small_definition,
    small_draft,
};

use tcg_engine::card_catalog::{
    CardCatalog, CardCatalogDraft, CardDraft, CardEffect, CardEffectDraft, CardFieldDraft, CardId,
    CatalogError, CatalogErrorKind, ModifyDraft, ScopeDraft, ScopeOwner, TriggerMatcherDraft,
};
use tcg_engine::deck_list::{DeckEntryDraft, DeckInputCardsDraft, DeckList, DeckListDraft};
use tcg_engine::declarative::{Action, Argument, DeclarativeRuleset};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::LegalActions;
use tcg_engine::ruleset_definition::{
    ActionDraft, DeckInputDraft, DefinitionError, DefinitionErrorKind, Effect, EffectDraft,
    EffectPlayer, EffectsDraft, EnumDraft, EnumValue, Expression, ExpressionDraft, FieldDraft,
    FieldName, FieldType, FieldTypeDraft, FieldValue, ParamAlternativeDraft, ParamCardsDraft,
    ParamDraft, PhaseDraft, RefDraft, ReferenceTarget, RulesetDefinition, TurnDraft, ZoneId,
};

fn int(value: i64) -> FieldValue {
    FieldValue::Int(value)
}

fn text(value: &str) -> FieldValue {
    FieldValue::Text(value.to_string())
}

/// The Small Ruleset structure with creatures allowed to carry Card Effects.
fn effects_definition() -> RulesetDefinition {
    let mut draft = small_draft();
    draft.card_types[1].effects = true;
    RulesetDefinition::validate(draft).expect("the effects ruleset draft is valid")
}

fn goblin_with(effects: Vec<CardEffectDraft>) -> CardDraft {
    let mut goblin = card(
        "goblin",
        "creature",
        vec![
            ("name", text("Goblin")),
            ("cost", int(1)),
            ("power", int(2)),
        ],
    );
    goblin.effects = effects;
    goblin
}

fn catalog_of(cards: Vec<CardDraft>) -> CardCatalogDraft {
    CardCatalogDraft {
        meta: catalog_meta("small", 1),
        cards,
    }
}

fn error_of(definition: &RulesetDefinition, effects: Vec<CardEffectDraft>) -> CatalogError {
    match CardCatalog::validate(definition, catalog_of(vec![goblin_with(effects)])) {
        Err(error) => error,
        Ok(catalog) => panic!("expected a validation error, got {catalog:?}"),
    }
}

/// The error for the effects of one goblin, validated against the effects ruleset.
fn effects_error_of(effects: Vec<CardEffectDraft>) -> CatalogError {
    error_of(&effects_definition(), effects)
}

/// Validates one goblin with these effects against the effects ruleset: they must be accepted.
fn assert_accepted(effects: Vec<CardEffectDraft>) {
    if let Err(error) = CardCatalog::validate(
        &effects_definition(),
        catalog_of(vec![goblin_with(effects)]),
    ) {
        panic!("expected the Card Effects to be accepted, got {error:?}");
    }
}

/// `cards[goblin].effects[0]`.
fn effect_path() -> DefinitionPath {
    path().key("cards").id("goblin").key("effects").index(0)
}

fn self_ref(name: &str) -> RefDraft {
    RefDraft(name.to_string())
}

fn move_self_to_trash() -> EffectDraft {
    EffectDraft::Move {
        card: self_ref("self"),
        to: "trash".to_string(),
        face: None,
    }
}

/// A well-formed triggered Card Effect: `on: { enter: field }` and `do: [move self to trash]`.
fn triggered() -> CardEffectDraft {
    CardEffectDraft {
        on: Some(TriggerMatcherDraft::Enter("field".to_string())),
        condition: None,
        body: Some(vec![move_self_to_trash()]),
        while_condition: None,
        modify: None,
        scope: None,
        activated: None,
        named: None,
    }
}

/// A well-formed continuous Card Effect: `while: true`, `modify: { field: power, amount: 1 }`.
fn continuous() -> CardEffectDraft {
    CardEffectDraft {
        on: None,
        condition: None,
        body: None,
        while_condition: Some(ExpressionDraft::Literal(FieldValue::Bool(true))),
        modify: Some(ModifyDraft {
            field: "power".to_string(),
            amount: 1,
        }),
        scope: None,
        activated: None,
        named: None,
    }
}

/// `{ and: [ { eq: [ self.power, "three" ] } ] }`: ill-typed at `and[0].eq[1]`.
fn ill_typed_deep_condition() -> ExpressionDraft {
    ExpressionDraft::And(vec![ExpressionDraft::Eq(
        Box::new(ExpressionDraft::Ref(self_ref("self.power"))),
        Box::new(ExpressionDraft::Literal(text("three"))),
    )])
}

fn invalid_card_effect(at: DefinitionPath, error: DefinitionErrorKind) -> CatalogError {
    CatalogError {
        path: at,
        kind: CatalogErrorKind::InvalidCardEffect {
            error: Box::new(error),
        },
    }
}

// ---- where Card Effects are allowed

#[test]
fn effects_on_card_type_without_effects_is_rejected() {
    // The Small Ruleset's creature has `effects: false`: even a well-formed Card Effect is refused,
    // at the list, before the element is read.
    assert_eq!(
        error_of(&small_definition(), vec![triggered()]),
        CatalogError {
            path: path().key("cards").id("goblin").key("effects"),
            kind: CatalogErrorKind::EffectsNotAllowed,
        }
    );
    assert_eq!(
        error_of(&small_definition(), vec![CardEffectDraft::default()]).kind,
        CatalogErrorKind::EffectsNotAllowed
    );

    // An empty list is the same as none, on a type that allows effects or not.
    for definition in [small_definition(), effects_definition()] {
        assert!(CardCatalog::validate(&definition, catalog_of(vec![goblin_with(vec![])])).is_ok());
    }
}

// ---- the shape

#[test]
fn mixed_card_effect_shapes_are_rejected() {
    // `on` with `while`, and each key of one shape with a key of the other.
    let mut on_and_while = triggered();
    on_and_while.while_condition = continuous().while_condition;
    let mut modify_on_trigger = triggered();
    modify_on_trigger.modify = continuous().modify;
    let mut do_under_while = continuous();
    do_under_while.body = triggered().body;
    let mut if_under_while = continuous();
    if_under_while.condition = Some(ExpressionDraft::Literal(FieldValue::Bool(true)));
    for (name, mixed) in [
        ("on + while", on_and_while),
        ("on + modify", modify_on_trigger),
        ("while + do", do_under_while),
        ("while + if", if_under_while),
    ] {
        assert_eq!(
            effects_error_of(vec![mixed]),
            CatalogError {
                path: effect_path(),
                kind: CatalogErrorKind::MixedCardEffectShapes,
            },
            "{name}"
        );
    }
}

#[test]
fn card_effect_without_a_shape_is_rejected() {
    // Neither `on` nor `while`: an empty element, or keys that belong to a shape that was not
    // opened.
    let only_do = CardEffectDraft {
        body: triggered().body,
        ..CardEffectDraft::default()
    };
    let only_modify = CardEffectDraft {
        modify: continuous().modify,
        ..CardEffectDraft::default()
    };
    for (name, shapeless) in [
        ("empty", CardEffectDraft::default()),
        ("do only", only_do),
        ("modify only", only_modify),
    ] {
        assert_eq!(
            effects_error_of(vec![shapeless]),
            CatalogError {
                path: effect_path(),
                kind: CatalogErrorKind::MissingCardEffectShape,
            },
            "{name}"
        );
    }
}

#[test]
fn card_effect_with_empty_do_is_rejected() {
    let mut empty = triggered();
    empty.body = Some(vec![]);
    assert_eq!(
        effects_error_of(vec![empty]),
        CatalogError {
            path: effect_path().key("do"),
            kind: CatalogErrorKind::EmptyDo,
        }
    );

    // An absent `do` is a different error at the same place.
    let mut missing = triggered();
    missing.body = None;
    assert_eq!(
        effects_error_of(vec![missing]),
        CatalogError {
            path: effect_path().key("do"),
            kind: CatalogErrorKind::MissingDo,
        }
    );
}

#[test]
fn continuous_card_effect_without_modify_is_rejected() {
    let mut missing = continuous();
    missing.modify = None;
    assert_eq!(
        effects_error_of(vec![missing]),
        CatalogError {
            path: effect_path().key("modify"),
            kind: CatalogErrorKind::MissingModify,
        }
    );
}

// ---- the trigger matcher

#[test]
fn unknown_trigger_matcher_is_rejected() {
    let mut unknown = triggered();
    unknown.on = Some(TriggerMatcherDraft::Other("leave".to_string()));
    assert_eq!(
        effects_error_of(vec![unknown]),
        CatalogError {
            path: effect_path().key("on"),
            kind: CatalogErrorKind::UnknownTriggerMatcher {
                matcher: "leave".to_string(),
            },
        }
    );
}

#[test]
fn enter_matcher_needs_a_declared_zone() {
    let mut dangling = triggered();
    dangling.on = Some(TriggerMatcherDraft::Enter("graveyard".to_string()));
    assert_eq!(
        effects_error_of(vec![dangling]),
        CatalogError {
            path: effect_path().key("on").key("enter"),
            kind: CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "graveyard".to_string(),
            },
        }
    );
}

// ---- conditions reuse Expression checking, with the deep path kept

#[test]
fn ill_typed_trigger_condition_is_rejected() {
    let mut ill_typed = triggered();
    ill_typed.condition = Some(ill_typed_deep_condition());
    assert_eq!(
        effects_error_of(vec![ill_typed]),
        invalid_card_effect(
            effect_path()
                .key("if")
                .key("and")
                .index(0)
                .key("eq")
                .index(1),
            DefinitionErrorKind::ExpressionTypeMismatch {
                expected: FieldType::Int,
                found: FieldType::Text,
            },
        )
    );

    // A condition that is not a bool fails at the `if` itself.
    let mut not_bool = triggered();
    not_bool.condition = Some(ExpressionDraft::Literal(int(1)));
    assert_eq!(
        effects_error_of(vec![not_bool]),
        invalid_card_effect(
            effect_path().key("if"),
            DefinitionErrorKind::ExpressionTypeMismatch {
                expected: FieldType::Bool,
                found: FieldType::Int,
            },
        )
    );
}

#[test]
fn ill_typed_continuous_condition_is_rejected() {
    let mut ill_typed = continuous();
    ill_typed.while_condition = Some(ill_typed_deep_condition());
    assert_eq!(
        effects_error_of(vec![ill_typed]),
        invalid_card_effect(
            effect_path()
                .key("while")
                .key("and")
                .index(0)
                .key("eq")
                .index(1),
            DefinitionErrorKind::ExpressionTypeMismatch {
                expected: FieldType::Int,
                found: FieldType::Text,
            },
        )
    );
}

#[test]
fn empty_and_condition_is_a_valid_bool() {
    // `and: []` holds, so it passes expression checking and a Card Effect of either shape is
    // accepted.
    let mut trigger = triggered();
    trigger.condition = Some(ExpressionDraft::And(vec![]));
    assert_accepted(vec![trigger]);
    let mut continuous = continuous();
    continuous.while_condition = Some(ExpressionDraft::And(vec![]));
    assert!(CardCatalog::validate(
        &effects_definition(),
        catalog_of(vec![goblin_with(vec![continuous])])
    )
    .is_ok());
}

// ---- the self ref

#[test]
fn self_ref_resolves_against_the_carrying_card_type() {
    // `self.power` in `if` and `{ ref: self }` in `do` resolve: the Card Effect is accepted.
    let mut using_self = triggered();
    using_self.condition = Some(ExpressionDraft::Gte(
        Box::new(ExpressionDraft::Ref(self_ref("self.power"))),
        Box::new(ExpressionDraft::Literal(int(1))),
    ));
    assert_accepted(vec![using_self]);

    // Self is typed as the card's own type: a field that creatures lack (a Leader's `life`) does
    // not resolve.
    let mut unknown_name = triggered();
    unknown_name.condition = Some(ExpressionDraft::Gte(
        Box::new(ExpressionDraft::Ref(self_ref("self.life"))),
        Box::new(ExpressionDraft::Literal(int(1))),
    ));
    assert_eq!(
        effects_error_of(vec![unknown_name]),
        invalid_card_effect(
            effect_path().key("if").key("gte").index(0),
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::FieldOrInstanceState,
                id: "life".to_string(),
            },
        )
    );

    // The only name in scope is `self`: any other starts a dangling reference to a param.
    let mut other = triggered();
    other.body = Some(vec![EffectDraft::Move {
        card: self_ref("other"),
        to: "trash".to_string(),
        face: None,
    }]);
    assert_eq!(
        effects_error_of(vec![other]),
        invalid_card_effect(
            effect_path().key("do").index(0).key("move").key("card"),
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Param,
                id: "other".to_string(),
            },
        )
    );

    // An effect of `do` is checked in the same scope: `set_state` of an instance state the card
    // type declares resolves, one it lacks does not.
    let mut set_declared = triggered();
    set_declared.body = Some(vec![EffectDraft::SetState {
        card: self_ref("self"),
        state: "tapped".to_string(),
        value: FieldValue::Bool(true),
    }]);
    assert_accepted(vec![set_declared]);
    let mut set_lacking = triggered();
    set_lacking.body = Some(vec![EffectDraft::SetState {
        card: self_ref("self"),
        state: "frozen".to_string(),
        value: FieldValue::Bool(true),
    }]);
    assert_eq!(
        effects_error_of(vec![set_lacking]),
        invalid_card_effect(
            effect_path()
                .key("do")
                .index(0)
                .key("set_state")
                .key("state"),
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::InstanceState,
                id: "frozen".to_string(),
            },
        )
    );
}

// ---- end_turn

#[test]
fn end_turn_in_card_effect_is_rejected() {
    let mut direct = triggered();
    direct.body = Some(vec![move_self_to_trash(), EffectDraft::EndTurn]);
    assert_eq!(
        effects_error_of(vec![direct]),
        CatalogError {
            path: effect_path().key("do").index(1),
            kind: CatalogErrorKind::EndTurnInCardEffect,
        }
    );

    // Nested in the `then` or the `else` of an `if` effect, at the end_turn's own path.
    let nested = |then: Vec<EffectDraft>, otherwise: Vec<EffectDraft>| {
        let mut effect = triggered();
        effect.body = Some(vec![EffectDraft::If {
            condition: ExpressionDraft::Literal(FieldValue::Bool(true)),
            then,
            otherwise,
        }]);
        effect
    };
    assert_eq!(
        effects_error_of(vec![nested(
            vec![move_self_to_trash(), EffectDraft::EndTurn],
            vec![]
        )]),
        CatalogError {
            path: effect_path().key("do").index(0).key("then").index(1),
            kind: CatalogErrorKind::EndTurnInCardEffect,
        }
    );
    assert_eq!(
        effects_error_of(vec![nested(vec![], vec![EffectDraft::EndTurn])]),
        CatalogError {
            path: effect_path().key("do").index(0).key("else").index(0),
            kind: CatalogErrorKind::EndTurnInCardEffect,
        }
    );
}

#[test]
fn narrowing_self_to_a_card_type_the_card_can_never_have_is_a_load_error() {
    // A goblin is a creature: `self` can never be a leader, so the test is an error at its own path
    // and not a retype of `self`.
    let mut effect = triggered();
    effect.body = Some(vec![EffectDraft::If {
        condition: ExpressionDraft::IsCardType {
            card: self_ref("self"),
            card_type: "leader".to_string(),
        },
        then: vec![move_self_to_trash()],
        otherwise: vec![],
    }]);
    assert_eq!(
        effects_error_of(vec![effect]),
        invalid_card_effect(
            effect_path()
                .key("do")
                .index(0)
                .key("if")
                .key("is_card_type"),
            DefinitionErrorKind::ImpossibleCardType {
                param: "self".to_string(),
                card_type: "leader".to_string(),
            },
        )
    );
}

// ---- modify

#[test]
fn modify_of_undeclared_field_is_rejected() {
    let modifying = |field: &str| {
        let mut effect = continuous();
        effect.modify = Some(ModifyDraft {
            field: field.to_string(),
            amount: 1,
        });
        effect
    };
    // A name the card type does not declare, and an instance state (a Card Effect modifies
    // definition fields, not instance state): the same error.
    for field in ["rarity", "tapped"] {
        assert_eq!(
            effects_error_of(vec![modifying(field)]),
            CatalogError {
                path: effect_path().key("modify").key("field"),
                kind: CatalogErrorKind::UnknownModifyField {
                    field: field.to_string(),
                },
            },
            "{field}"
        );
    }
}

#[test]
fn modify_of_non_int_field_is_rejected() {
    let mut effect = continuous();
    effect.modify = Some(ModifyDraft {
        field: "name".to_string(),
        amount: 1,
    });
    assert_eq!(
        effects_error_of(vec![effect]),
        CatalogError {
            path: effect_path().key("modify").key("field"),
            kind: CatalogErrorKind::ModifyFieldNotInt {
                field: "name".to_string(),
                found: FieldType::Text,
            },
        }
    );
}

// ---- unsupported until implemented (continuous only; triggered was lifted by ADR-0023)

#[test]
fn loaded_triggered_card_effect_is_accepted() {
    // ADR-0023 lifted the rejection of triggered Card Effects (ADR-0022).
    assert_accepted(vec![triggered()]);
    let mut with_condition = triggered();
    with_condition.condition = Some(ExpressionDraft::And(vec![]));
    assert_accepted(vec![with_condition]);
    // `on: { turn_start }` is a triggered Card Effect too.
    let mut turn_start = triggered();
    turn_start.on = Some(TriggerMatcherDraft::TurnStart);
    assert_accepted(vec![turn_start]);
}

#[test]
fn continuous_card_effects_load_into_the_card_definition() {
    // A continuous Card Effect is accepted on the carrying card and is visible in `effects()`, in
    // file order, with its `while` and its `modify`.
    let mut second = continuous();
    second.modify = Some(ModifyDraft {
        field: "power".to_string(),
        amount: -3,
    });
    let catalog = CardCatalog::validate(
        &effects_definition(),
        catalog_of(vec![goblin_with(vec![continuous(), second])]),
    )
    .expect("continuous Card Effects are supported");
    let goblin = catalog
        .card(&CardId::new("goblin"))
        .expect("the card exists");
    let [CardEffect::Continuous(first), CardEffect::Continuous(second)] = goblin.effects() else {
        panic!(
            "expected two continuous Card Effects, got {:?}",
            goblin.effects()
        );
    };
    assert_eq!(
        first.condition(),
        &Expression::Literal(FieldValue::Bool(true))
    );
    assert_eq!(first.modify().field(), &FieldName::new("power"));
    assert_eq!(first.modify().amount(), 1);
    assert_eq!(second.modify().amount(), -3);
}

#[test]
fn card_effects_are_checked_in_order_and_the_first_error_wins() {
    // Element 0 is ill-formed and element 1 is well-formed: element 0 is reported, at its own
    // path.
    let mut empty_do = triggered();
    empty_do.body = Some(vec![]);
    assert_eq!(
        effects_error_of(vec![empty_do.clone(), triggered()]).path,
        effect_path().key("do")
    );
    // A well-formed element of either shape is accepted, so the ill-formed one after it is the one
    // reported, at its own index.
    let second = path()
        .key("cards")
        .id("goblin")
        .key("effects")
        .index(1)
        .key("do");
    assert_eq!(
        effects_error_of(vec![triggered(), empty_do.clone()]).path,
        second
    );
    assert_eq!(effects_error_of(vec![continuous(), empty_do]).path, second);
}

// ---- in a full catalog

#[test]
fn card_effect_of_a_card_in_a_full_catalog_is_addressed_by_its_card_id() {
    // The catalog without effects is valid against the effects ruleset too: nothing carries a Card
    // Effect.
    assert!(small_catalog()
        .cards()
        .iter()
        .all(|definition| definition.effects().is_empty()));
    assert!(CardCatalog::validate(&effects_definition(), small_catalog_draft()).is_ok());

    // An ill-formed effect on the third creature is addressed by that card's id, after the cards
    // before it and the well-formed effect before it were accepted.
    let mut draft = small_catalog_draft();
    let id = creature_id(3);
    let Some(third) = draft.cards.iter_mut().find(|card| card.id == id) else {
        panic!("the catalog has {id}");
    };
    let mut empty_do = triggered();
    empty_do.body = Some(vec![]);
    third.effects = vec![continuous(), empty_do];
    let Err(error) = CardCatalog::validate(&effects_definition(), draft) else {
        panic!("expected a validation error");
    };
    assert_eq!(
        error,
        CatalogError {
            path: path()
                .key("cards")
                .id(&id)
                .key("effects")
                .index(1)
                .key("do"),
            kind: CatalogErrorKind::EmptyDo,
        }
    );
}

// ---- ticket #50: triggered Card Effects are accepted, continuous ones still reject (ADR-0023)

fn draw_for_controller(count: i64) -> EffectDraft {
    EffectDraft::Draw {
        player: "controller".to_string(),
        from: "deck".to_string(),
        to: "hand".to_string(),
        count: ExpressionDraft::Literal(FieldValue::Int(count)),
        set: None,
    }
}

#[test]
fn card_effects_of_both_shapes_are_accepted_and_kept_in_file_order() {
    // Both unsupported rejections of ADR-0022 are lifted: triggered by ADR-0023, continuous by
    // ADR-0024. A card may mix the shapes, and keeps every element in file order.
    let catalog = CardCatalog::validate(
        &effects_definition(),
        catalog_of(vec![goblin_with(vec![
            triggered(),
            continuous(),
            triggered(),
        ])]),
    )
    .expect("Card Effects of either shape are supported");
    let goblin = catalog
        .card(&CardId::new("goblin"))
        .expect("the catalog has the goblin");
    let [CardEffect::Triggered(_), CardEffect::Continuous(_), CardEffect::Triggered(_)] =
        goblin.effects()
    else {
        panic!(
            "expected a triggered, a continuous and a triggered Card Effect, got {:?}",
            goblin.effects()
        );
    };
}

#[test]
fn draw_effect_for_the_controller_validates_in_a_card_effect() {
    let mut trigger = triggered();
    trigger.body = Some(vec![draw_for_controller(2)]);
    let catalog = CardCatalog::validate(
        &effects_definition(),
        catalog_of(vec![goblin_with(vec![trigger])]),
    )
    .expect("a draw for the controller is a Card Effect");
    let goblin = catalog
        .card(&CardId::new("goblin"))
        .expect("the catalog has the goblin");
    let CardEffect::Triggered(effect) = &goblin.effects()[0] else {
        panic!("expected a triggered Card Effect");
    };
    let [Effect::Draw {
        player,
        from,
        to,
        count,
        set: None,
    }] = effect.body()
    else {
        panic!("expected one draw effect");
    };
    assert_eq!(*player, EffectPlayer::Controller);
    assert_eq!((from, to), (&ZoneId::new("deck"), &ZoneId::new("hand")));
    assert_eq!(count.expression(), &Expression::Literal(FieldValue::Int(2)));
}

#[test]
fn draw_effect_in_a_card_effect_checks_its_zones_count_and_player() {
    let draw_path = || effect_path().key("do").index(0).key("draw");
    let with = |draw: EffectDraft| {
        let mut trigger = triggered();
        trigger.body = Some(vec![draw]);
        effects_error_of(vec![trigger])
    };
    let draw_of = |player: &str, from: &str, count: i64| EffectDraft::Draw {
        player: player.to_string(),
        from: from.to_string(),
        to: "hand".to_string(),
        count: ExpressionDraft::Literal(FieldValue::Int(count)),
        set: None,
    };

    assert_eq!(
        with(draw_of("controller", "nowhere", 1)),
        invalid_card_effect(
            draw_path().key("from"),
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "nowhere".to_string(),
            },
        )
    );
    assert_eq!(
        with(EffectDraft::Draw {
            player: "controller".to_string(),
            from: "deck".to_string(),
            to: "nowhere".to_string(),
            count: ExpressionDraft::Literal(FieldValue::Int(1)),
            set: None,
        }),
        invalid_card_effect(
            draw_path().key("to"),
            DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "nowhere".to_string(),
            },
        )
    );
    // The source of a draw is an ordered zone, like the source of a draw step.
    assert_eq!(
        with(draw_of("controller", "hand", 1)),
        invalid_card_effect(
            draw_path().key("from"),
            DefinitionErrorKind::ZoneNotOrdered {
                zone: "hand".to_string(),
            },
        )
    );
    assert_eq!(
        with(draw_of("controller", "deck", 0)),
        invalid_card_effect(draw_path().key("count"), DefinitionErrorKind::InvalidCount)
    );
    // An effect acts for `controller`, `active` or `opponent` (ADR-0071); `each` is none of them.
    assert_eq!(
        with(draw_of("each", "deck", 1)),
        invalid_card_effect(
            draw_path().key("player"),
            DefinitionErrorKind::UnknownEffectPlayer {
                player: "each".to_string(),
            },
        )
    );
}

#[test]
fn controller_outside_a_card_effect_is_rejected_in_an_action() {
    let mut draft = small_draft();
    draft.actions.push(ActionDraft {
        id: "study".to_string(),
        params: vec![],
        cost: vec![],
        effects: vec![draw_for_controller(1)],
        on_fizzle: Vec::new(),
    });
    assert_eq!(
        RulesetDefinition::validate(draft),
        Err(DefinitionError {
            path: path()
                .key("actions")
                .id("study")
                .key("effects")
                .index(0)
                .key("draw")
                .key("player"),
            kind: DefinitionErrorKind::ControllerOutsideCardEffect,
        })
    );
}

/// A draft of the Small structure whose `effects` block is `active_zone` and `active_zones` as given.
fn draft_with_active_zones(
    active_zone: Option<&str>,
    active_zones: Option<&[&str]>,
) -> tcg_engine::ruleset_definition::RulesetDraft {
    let mut draft = small_draft();
    draft.effects = Some(EffectsDraft {
        active_zone: active_zone.map(str::to_string),
        active_zones: active_zones
            .map(|zones| zones.iter().map(|zone| (*zone).to_string()).collect()),
        lost_when_moved: false,
    });
    draft
}

fn zone_ids(ids: &[&str]) -> Vec<ZoneId> {
    ids.iter().map(|id| ZoneId::new(*id)).collect()
}

/// The first error of a draft, with its path.
fn definition_error_of(draft: tcg_engine::ruleset_definition::RulesetDraft) -> DefinitionError {
    match RulesetDefinition::validate(draft) {
        Err(error) => error,
        Ok(_) => panic!("the draft is valid, an error was expected"),
    }
}

#[test]
fn an_effects_block_declares_several_active_zones() {
    let definition = RulesetDefinition::validate(draft_with_active_zones(
        None,
        Some(&["leader_zone", "field"]),
    ))
    .expect("valid");
    // In the order the block declares them, which is the scan order of ADR-0075.
    assert_eq!(
        definition.effects_active_zones(),
        zone_ids(&["leader_zone", "field"]).as_slice()
    );
    assert!(definition.is_effects_active_zone(&ZoneId::new("leader_zone")));
    assert!(definition.is_effects_active_zone(&ZoneId::new("field")));
    assert!(!definition.is_effects_active_zone(&ZoneId::new("hand")));

    // A ruleset without an `effects` block has no Active Zone.
    let none = RulesetDefinition::validate(small_draft()).expect("valid");
    assert_eq!(none.effects_active_zones(), &[] as &[ZoneId]);
    assert!(!none.is_effects_active_zone(&ZoneId::new("field")));
}

#[test]
fn the_one_zone_form_still_loads_as_one_active_zone() {
    let definition =
        RulesetDefinition::validate(draft_with_active_zones(Some("field"), None)).expect("valid");
    assert_eq!(
        definition.effects_active_zones(),
        zone_ids(&["field"]).as_slice()
    );
    assert!(definition.is_effects_active_zone(&ZoneId::new("field")));
    assert!(!definition.is_effects_active_zone(&ZoneId::new("leader_zone")));
}

#[test]
fn both_active_zone_forms_in_one_effects_block_are_refused() {
    assert_eq!(
        definition_error_of(draft_with_active_zones(Some("field"), Some(&["field"]))),
        DefinitionError {
            path: path().key("effects"),
            kind: DefinitionErrorKind::ActiveZoneFormsBoth,
        }
    );
}

#[test]
fn an_effects_block_with_neither_active_zone_form_is_refused() {
    assert_eq!(
        definition_error_of(draft_with_active_zones(None, None)),
        DefinitionError {
            path: path().key("effects"),
            kind: DefinitionErrorKind::ActiveZoneMissing,
        }
    );
}

#[test]
fn an_empty_list_of_active_zones_is_refused() {
    assert_eq!(
        definition_error_of(draft_with_active_zones(None, Some(&[]))),
        DefinitionError {
            path: path().key("effects").key("active_zones"),
            kind: DefinitionErrorKind::ActiveZonesEmpty,
        }
    );
}

#[test]
fn a_repeated_active_zone_is_refused_at_its_second_place() {
    assert_eq!(
        definition_error_of(draft_with_active_zones(
            None,
            Some(&["field", "leader_zone", "field"])
        )),
        DefinitionError {
            path: path().key("effects").key("active_zones").index(2),
            kind: DefinitionErrorKind::ActiveZoneRepeated {
                zone: "field".to_string(),
            },
        }
    );
}

#[test]
fn an_active_zone_must_be_a_declared_zone_in_either_form() {
    assert_eq!(
        definition_error_of(draft_with_active_zones(Some("battlefield"), None)),
        DefinitionError {
            path: path().key("effects").key("active_zone"),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "battlefield".to_string(),
            },
        }
    );
    assert_eq!(
        definition_error_of(draft_with_active_zones(
            None,
            Some(&["leader_zone", "battlefield"])
        )),
        DefinitionError {
            path: path().key("effects").key("active_zones").index(1),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "battlefield".to_string(),
            },
        }
    );
}

#[test]
fn own_turn_outside_a_card_effect_is_rejected_in_an_action() {
    let mut draft = small_draft();
    draft.actions.push(ActionDraft {
        id: "study".to_string(),
        params: vec![],
        cost: vec![],
        effects: vec![EffectDraft::If {
            condition: ExpressionDraft::OwnTurn,
            then: vec![],
            otherwise: vec![],
        }],
        on_fizzle: Vec::new(),
    });
    assert_eq!(
        definition_error_of(draft),
        DefinitionError {
            path: path()
                .key("actions")
                .id("study")
                .key("effects")
                .index(0)
                .key("if"),
            kind: DefinitionErrorKind::OwnTurnOutsideCardEffect,
        }
    );
}

#[test]
fn own_turn_is_a_bool_in_the_while_and_the_if_of_a_card_effect() {
    let mut definition_draft = small_draft();
    definition_draft.card_types[1].effects = true;
    definition_draft.effects = Some(EffectsDraft {
        active_zone: None,
        active_zones: Some(vec!["field".to_string()]),
        lost_when_moved: false,
    });
    let definition = RulesetDefinition::validate(definition_draft).expect("valid");

    let mut during_your_turn = continuous();
    during_your_turn.while_condition = Some(ExpressionDraft::OwnTurn);
    let mut triggered_on_your_turn = triggered();
    triggered_on_your_turn.condition = Some(ExpressionDraft::OwnTurn);
    for effect in [during_your_turn, triggered_on_your_turn] {
        let catalog =
            CardCatalog::validate(&definition, catalog_of(vec![goblin_with(vec![effect])]))
                .expect("`own_turn` is a bool a Card Effect may test");
        assert_eq!(catalog.cards().len(), 1);
    }

    // A bool, not an int: it cannot be added.
    let mut not_an_int = continuous();
    not_an_int.while_condition = Some(ExpressionDraft::Gt(
        Box::new(ExpressionDraft::OwnTurn),
        Box::new(ExpressionDraft::Literal(int(0))),
    ));
    let error = error_of(&definition, vec![not_an_int]);
    assert!(
        matches!(
            error.kind,
            CatalogErrorKind::InvalidCardEffect { ref error }
                if matches!(**error, DefinitionErrorKind::ExpressionTypeMismatch { .. })
        ),
        "{error:?}"
    );
}

// ---- ticket #52: the Modifier Scope of a continuous Card Effect (ADR-0025)

/// A continuous Card Effect with a scope over the creatures of `field`:
/// `while: true`, `scope: { zone: field, card_type: creature }`, `modify: { field: power, amount: 1 }`.
fn scoped() -> CardEffectDraft {
    let mut effect = continuous();
    effect.scope = Some(ScopeDraft {
        zone: "field".to_string(),
        card_type: "creature".to_string(),
        owner: None,
        include_self: None,
        condition: None,
    });
    effect
}

fn scoped_with(change: impl FnOnce(&mut ScopeDraft)) -> CardEffectDraft {
    let mut effect = scoped();
    if let Some(scope) = effect.scope.as_mut() {
        change(scope);
    }
    effect
}

#[test]
fn a_scope_loads_into_the_card_definition() {
    // The absent `owner` is the controller and the absent `include_self` is false; `owner:
    // opponent` and `include_self: true` are kept. A continuous Card Effect without a scope has
    // none.
    let catalog = CardCatalog::validate(
        &effects_definition(),
        catalog_of(vec![goblin_with(vec![
            scoped(),
            scoped_with(|scope| {
                scope.owner = Some("opponent".to_string());
                scope.include_self = Some(true);
                scope.zone = "hand".to_string();
                scope.card_type = "leader".to_string();
            }),
            continuous(),
        ])]),
    )
    .expect("scoped continuous Card Effects are supported");
    let goblin = catalog
        .card(&CardId::new("goblin"))
        .expect("the card exists");
    let [CardEffect::Continuous(controller), CardEffect::Continuous(opponent), CardEffect::Continuous(own)] =
        goblin.effects()
    else {
        panic!(
            "expected three continuous Card Effects, got {:?}",
            goblin.effects()
        );
    };
    let controller = controller.scope().expect("the first has a scope");
    assert_eq!(controller.zone(), &ZoneId::new("field"));
    assert_eq!(controller.card_type().as_str(), "creature");
    assert_eq!(controller.owner(), ScopeOwner::Controller);
    assert!(!controller.include_self());
    let opponent = opponent.scope().expect("the second has a scope");
    assert_eq!(opponent.zone(), &ZoneId::new("hand"));
    assert_eq!(opponent.card_type().as_str(), "leader");
    assert_eq!(opponent.owner(), ScopeOwner::Opponent);
    assert!(opponent.include_self());
    assert_eq!(own.scope(), None);
}

#[test]
fn a_scope_zone_must_be_a_declared_zone() {
    assert_eq!(
        effects_error_of(vec![scoped_with(
            |scope| scope.zone = "graveyard".to_string()
        )]),
        CatalogError {
            path: effect_path().key("scope").key("zone"),
            kind: CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "graveyard".to_string(),
            },
        }
    );
}

#[test]
fn a_scope_card_type_must_be_declared() {
    assert_eq!(
        effects_error_of(vec![scoped_with(
            |scope| scope.card_type = "dragon".to_string()
        )]),
        CatalogError {
            path: effect_path().key("scope").key("card_type"),
            kind: CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::CardType,
                id: "dragon".to_string(),
            },
        }
    );
    // The scope's card type does not need `effects: true`: its targets carry nothing (`leader` is
    // declared with `effects: false`).
    assert_accepted(vec![scoped_with(|scope| {
        scope.card_type = "leader".to_string();
    })]);
}

#[test]
fn an_unknown_scope_owner_is_rejected() {
    // Only `opponent` exists; the controller is the absent key.
    assert_eq!(
        effects_error_of(vec![scoped_with(
            |scope| scope.owner = Some("controller".to_string())
        )]),
        invalid_card_effect(
            effect_path().key("scope").key("owner"),
            DefinitionErrorKind::UnknownOwner {
                owner: "controller".to_string(),
            },
        )
    );
}

#[test]
fn modify_of_a_field_the_scope_card_type_does_not_declare_is_rejected() {
    // `mana` declares no field, and the carrier (a creature) declares `power`: the field is checked
    // against the scope's card type.
    let mut effect = scoped_with(|scope| scope.card_type = "mana".to_string());
    effect.modify = Some(ModifyDraft {
        field: "power".to_string(),
        amount: 1,
    });
    assert_eq!(
        effects_error_of(vec![effect]),
        CatalogError {
            path: effect_path().key("modify").key("field"),
            kind: CatalogErrorKind::UnknownModifyField {
                field: "power".to_string(),
            },
        }
    );

    // The other way round: `life` is a field of the scope's card type (`leader`) and not of the
    // carrier's, and an aura must be able to grant it.
    let mut effect = scoped_with(|scope| scope.card_type = "leader".to_string());
    effect.modify = Some(ModifyDraft {
        field: "life".to_string(),
        amount: 1,
    });
    assert_accepted(vec![effect]);

    // With no scope the carrier's card type is checked, as before.
    let mut own = continuous();
    own.modify = Some(ModifyDraft {
        field: "life".to_string(),
        amount: 1,
    });
    assert_eq!(
        effects_error_of(vec![own]),
        CatalogError {
            path: effect_path().key("modify").key("field"),
            kind: CatalogErrorKind::UnknownModifyField {
                field: "life".to_string(),
            },
        }
    );
}

#[test]
fn modify_of_a_non_int_field_of_the_scope_card_type_is_rejected() {
    let mut effect = scoped_with(|scope| scope.card_type = "leader".to_string());
    effect.modify = Some(ModifyDraft {
        field: "name".to_string(),
        amount: 1,
    });
    assert_eq!(
        effects_error_of(vec![effect]),
        CatalogError {
            path: effect_path().key("modify").key("field"),
            kind: CatalogErrorKind::ModifyFieldNotInt {
                field: "name".to_string(),
                found: FieldType::Text,
            },
        }
    );
}

#[test]
fn a_scope_without_a_while_has_no_shape() {
    // `while` stays required: a scope and a modify with no `while` is not a continuous Card Effect.
    let mut effect = scoped();
    effect.while_condition = None;
    assert_eq!(
        effects_error_of(vec![effect]),
        CatalogError {
            path: effect_path(),
            kind: CatalogErrorKind::MissingCardEffectShape,
        }
    );
}

#[test]
fn a_scope_beside_on_is_a_mixed_shape() {
    let mut effect = triggered();
    effect.scope = scoped().scope;
    assert_eq!(
        effects_error_of(vec![effect]),
        CatalogError {
            path: effect_path(),
            kind: CatalogErrorKind::MixedCardEffectShapes,
        }
    );
}

#[test]
fn a_scope_is_checked_after_while_and_before_modify() {
    // An ill-typed `while` is reported before an undeclared scope zone.
    let mut effect = scoped_with(|scope| scope.zone = "graveyard".to_string());
    effect.while_condition = Some(ill_typed_deep_condition());
    assert_eq!(
        effects_error_of(vec![effect]).path,
        effect_path()
            .key("while")
            .key("and")
            .index(0)
            .key("eq")
            .index(1)
    );
    // An undeclared scope zone is reported before a missing `modify`, and the zone before the card
    // type before the owner.
    let mut effect = scoped_with(|scope| {
        scope.zone = "graveyard".to_string();
        scope.card_type = "dragon".to_string();
        scope.owner = Some("nobody".to_string());
    });
    effect.modify = None;
    assert_eq!(
        effects_error_of(vec![effect.clone()]).path,
        effect_path().key("scope").key("zone")
    );
    if let Some(scope) = effect.scope.as_mut() {
        scope.zone = "field".to_string();
    }
    assert_eq!(
        effects_error_of(vec![effect.clone()]).path,
        effect_path().key("scope").key("card_type")
    );
    if let Some(scope) = effect.scope.as_mut() {
        scope.card_type = "creature".to_string();
    }
    assert_eq!(
        effects_error_of(vec![effect.clone()]).path,
        effect_path().key("scope").key("owner")
    );
    if let Some(scope) = effect.scope.as_mut() {
        scope.owner = None;
    }
    assert_eq!(
        effects_error_of(vec![effect]),
        CatalogError {
            path: effect_path().key("modify"),
            kind: CatalogErrorKind::MissingModify,
        }
    );
}

// ---- ticket [82]: the Enum Sets in Card Effects, and `scope.where`

/// The Small Ruleset with the Enum `colour`, whose creatures have the Enum Set `colours` and may
/// carry Card Effects, with `field` as the Active Zone, a deck of 3 creatures that starts on the
/// `field`, and the action `ask`, which chooses a creature that makes `asked` hold.
fn tribal_definition(asked: ExpressionDraft) -> RulesetDefinition {
    let mut draft = small_draft();
    draft.enums = vec![EnumDraft {
        id: "colour".to_string(),
        values: ["red", "blue"].map(str::to_string).to_vec(),
    }];
    draft.card_types[1].effects = true;
    draft.card_types[1].fields.push(FieldDraft {
        name: "colours".to_string(),
        field_type: FieldTypeDraft::EnumSet,
        of: Some("colour".to_string()),
    });
    draft.inputs = vec![DeckInputDraft {
        id: "deck".to_string(),
        card_types: vec!["creature".to_string()],
        size: 3,
        max_copies: None,
        zone: "field".to_string(),
        shares: None,
    }];
    draft.setup = vec![];
    draft.effects = Some(EffectsDraft {
        active_zone: Some("field".to_string()),
        active_zones: None,
        lost_when_moved: false,
    });
    draft.actions = vec![
        ActionDraft {
            id: "ask".to_string(),
            params: vec![ParamDraft {
                name: "chosen".to_string(),
                cards: ParamCardsDraft::Single(ParamAlternativeDraft {
                    zone: "field".to_string(),
                    card_type: "creature".to_string(),
                    owner: None,
                    condition: Some(asked),
                }),
            }],
            cost: vec![],
            effects: vec![],
            on_fizzle: Vec::new(),
        },
        ActionDraft {
            id: "pass_turn".to_string(),
            params: vec![],
            cost: vec![],
            effects: vec![EffectDraft::EndTurn],
            on_fizzle: Vec::new(),
        },
    ];
    draft.turn = Some(TurnDraft {
        phases: vec![PhaseDraft {
            id: "main".to_string(),
            automatic: None,
            actions: Some(vec!["ask".to_string(), "pass_turn".to_string()]),
            abilities: false,
            moment: None,
        }],
    });
    RulesetDefinition::validate(draft).expect("the tribal ruleset draft is valid")
}

fn always() -> ExpressionDraft {
    ExpressionDraft::Literal(FieldValue::Bool(true))
}

/// A creature of cost 1 with the given name, power and colours.
fn tribal_card(
    id: &str,
    strength: i64,
    colours: &[&str],
    effects: Vec<CardEffectDraft>,
) -> CardDraft {
    let mut creature = card(
        id,
        "creature",
        vec![
            ("name", text(id)),
            ("cost", int(1)),
            ("power", int(strength)),
        ],
    );
    creature.fields.push((
        "colours".to_string(),
        CardFieldDraft::Set(colours.iter().map(|value| value.to_string()).collect()),
    ));
    creature.effects = effects;
    creature
}

fn tribal_error_of(effect: CardEffectDraft) -> CatalogError {
    CardCatalog::validate(
        &tribal_definition(always()),
        catalog_of(vec![tribal_card("goblin", 2, &["red"], vec![effect])]),
    )
    .expect_err("the Card Effect is refused")
}

fn target_ref(name: &str) -> ExpressionDraft {
    ExpressionDraft::Ref(RefDraft(name.to_string()))
}

fn literal(value: i64) -> ExpressionDraft {
    ExpressionDraft::Literal(FieldValue::Int(value))
}

fn at_most(name: &str, value: i64) -> ExpressionDraft {
    ExpressionDraft::Lte(Box::new(target_ref(name)), Box::new(literal(value)))
}

fn has_colour(set: &str, value: &str) -> ExpressionDraft {
    ExpressionDraft::HasAny {
        set: RefDraft(set.to_string()),
        values: vec![value.to_string()],
    }
}

fn where_of(condition: ExpressionDraft) -> CardEffectDraft {
    scoped_with(|scope| scope.condition = Some(condition))
}

fn where_path() -> DefinitionPath {
    effect_path().key("scope").key("where")
}

fn dangling_reference(target: ReferenceTarget, id: &str) -> DefinitionErrorKind {
    DefinitionErrorKind::DanglingReference {
        target,
        id: id.to_string(),
    }
}

#[test]
fn a_scope_where_loads_into_the_modifier_scope() {
    let catalog = CardCatalog::validate(
        &tribal_definition(always()),
        catalog_of(vec![tribal_card(
            "goblin",
            2,
            &["red"],
            vec![
                where_of(has_colour("target.colours", "red")),
                where_of(ExpressionDraft::IsCardType {
                    card: RefDraft("target".to_string()),
                    card_type: "creature".to_string(),
                }),
                scoped(),
            ],
        )]),
    )
    .expect("the scopes are valid");
    let effects = catalog
        .card(&CardId::new("goblin"))
        .expect("the card exists")
        .effects();
    let conditions: Vec<Option<&Expression>> = effects
        .iter()
        .map(|effect| match effect {
            CardEffect::Continuous(effect) => effect.scope().expect("a scope").condition(),
            other => panic!("a continuous Card Effect expected, got {other:?}"),
        })
        .collect();
    assert!(
        matches!(conditions[0], Some(Expression::HasAny { set, values })
            if set.param().as_str() == "target"
                && set.field() == &FieldName::new("colours")
                && values == &[EnumValue::new("red")]),
        "{:?}",
        conditions[0]
    );
    assert!(matches!(conditions[1], Some(Expression::IsCardType { .. })));
    assert_eq!(conditions[2], None);
}

#[test]
fn a_scope_where_is_refused_with_its_path() {
    let cases: Vec<(ExpressionDraft, DefinitionPath, DefinitionErrorKind)> = vec![
        (
            target_ref("target.power"),
            where_path(),
            DefinitionErrorKind::ExpressionTypeMismatch {
                expected: FieldType::Bool,
                found: FieldType::Int,
            },
        ),
        // `target` is the one name in scope: not `self`, and no param of another name.
        (
            at_most("self.power", 2),
            where_path().key("lte").index(0),
            dangling_reference(ReferenceTarget::Param, "self"),
        ),
        (
            at_most("other.power", 2),
            where_path().key("lte").index(0),
            dangling_reference(ReferenceTarget::Param, "other"),
        ),
        (
            at_most("target.life", 2),
            where_path().key("lte").index(0),
            dangling_reference(ReferenceTarget::FieldOrInstanceState, "life"),
        ),
        (
            has_colour("target.colours", "pink"),
            where_path().key("has_any").index(1).index(0),
            dangling_reference(ReferenceTarget::EnumValue, "pink"),
        ),
    ];
    for (condition, at, kind) in cases {
        assert_eq!(
            tribal_error_of(where_of(condition)),
            invalid_card_effect(at, kind)
        );
    }

    // The refs resolve on the card type of the scope: `mana` has no `power`.
    let mut over_mana = scoped_with(|scope| {
        scope.card_type = "mana".to_string();
        scope.condition = Some(at_most("target.power", 2));
    });
    over_mana.modify = None;
    assert_eq!(
        tribal_error_of(over_mana),
        invalid_card_effect(
            where_path().key("lte").index(0),
            dangling_reference(ReferenceTarget::FieldOrInstanceState, "power"),
        )
    );
}

// Guardrail #131: `scope.where` is checked after `scope.card_type` and `scope.owner`, and before
// `modify`.
#[test]
fn a_scope_where_is_checked_after_the_owner_and_before_the_modify() {
    let bad = || Some(at_most("target.life", 2));
    let card_type = scoped_with(|scope| {
        scope.card_type = "dragon".to_string();
        scope.condition = bad();
    });
    assert_eq!(
        tribal_error_of(card_type),
        CatalogError {
            path: effect_path().key("scope").key("card_type"),
            kind: CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::CardType,
                id: "dragon".to_string(),
            },
        }
    );
    let owner = scoped_with(|scope| {
        scope.owner = Some("controller".to_string());
        scope.condition = bad();
    });
    assert_eq!(
        tribal_error_of(owner),
        invalid_card_effect(
            effect_path().key("scope").key("owner"),
            DefinitionErrorKind::UnknownOwner {
                owner: "controller".to_string(),
            },
        )
    );
    // Both faults of `modify`: none, and one that names no int field.
    let mut missing = where_of(at_most("target.life", 2));
    missing.modify = None;
    let mut unknown = where_of(at_most("target.life", 2));
    unknown.modify = Some(ModifyDraft {
        field: "colours".to_string(),
        amount: 1,
    });
    for modify in [missing, unknown] {
        assert_eq!(
            tribal_error_of(modify),
            invalid_card_effect(
                where_path().key("lte").index(0),
                dangling_reference(ReferenceTarget::FieldOrInstanceState, "life"),
            )
        );
    }
}

#[test]
fn an_enum_set_is_no_field_a_continuous_effect_modifies() {
    let mut effect = scoped();
    effect.modify = Some(ModifyDraft {
        field: "colours".to_string(),
        amount: 1,
    });
    assert_eq!(
        tribal_error_of(effect),
        CatalogError {
            path: effect_path().key("modify").key("field"),
            kind: CatalogErrorKind::UnknownModifyField {
                field: "colours".to_string(),
            },
        }
    );
}

#[test]
fn a_scope_where_reads_base_values() {
    // Each of the two lords gives +1 to every creature of its controller whose power is at most 2,
    // the lords included. Read on derived values, one lord's bonus would take the other out of its
    // reach, and asking for the derived power of one would ask for itself.
    let mut lord = where_of(at_most("target.power", 2));
    if let Some(scope) = lord.scope.as_mut() {
        scope.include_self = Some(true);
    }
    let powered = |power: i64| {
        ExpressionDraft::Eq(
            Box::new(target_ref("chosen.power")),
            Box::new(literal(power)),
        )
    };
    let chosen_at = |power: i64| {
        let definition = tribal_definition(powered(power));
        let catalog = CardCatalog::validate(
            &definition,
            catalog_of(vec![
                tribal_card("first_lord", 2, &["red"], vec![lord.clone()]),
                tribal_card("second_lord", 2, &["red"], vec![lord.clone()]),
                tribal_card("giant", 3, &["blue"], vec![]),
            ]),
        )
        .expect("the catalog is valid");
        let cards = ["first_lord", "second_lord", "giant"]
            .map(|id| DeckEntryDraft {
                card: id.to_string(),
                count: 1,
            })
            .to_vec();
        let deck = DeckList::validate(
            &definition,
            &catalog,
            DeckListDraft {
                inputs: vec![DeckInputCardsDraft {
                    input: "deck".to_string(),
                    cards,
                }],
            },
        )
        .expect("the deck is legal");
        let ruleset = DeclarativeRuleset::new(definition, catalog);
        let creation = ruleset
            .create_game(&[deck.clone(), deck], Seed(0))
            .expect("the decks create a game");
        let state = creation.opening.state;
        let mut chosen: Vec<String> = ruleset
            .legal_actions(&state)
            .into_iter()
            .filter_map(|action| match action {
                Action::Declared {
                    action, arguments, ..
                } if action.as_str() == "ask" => match arguments.as_slice() {
                    [Argument::Card(card)] => state
                        .card(*card)
                        .map(|card| card.definition().as_str().to_string()),
                    other => panic!("one card expected, got {other:?}"),
                },
                _ => None,
            })
            .collect();
        chosen.sort();
        chosen
    };
    assert_eq!(chosen_at(4), ["first_lord", "second_lord"]);
    assert_eq!(chosen_at(3), ["giant"]);
}
