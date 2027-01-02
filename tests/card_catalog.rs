//! Acceptance tests for ticket #20: the typed `CardCatalog` and its validation against an already
//! loaded `RulesetDefinition` (stage 2 of ADR-0004's two-stage loading).
//!
//! Drafts are built in Rust, the way a code frontend would build them. Every error test asserts the
//! whole `CatalogError`: kind and path.

mod common;

use common::{card, catalog_meta, creature_id, path, small_catalog, small_definition, small_draft};
use tcg_engine::card_catalog::{
    ActivatedDraft, CardCatalog, CardCatalogDraft, CardDraft, CardEffectDraft, CardFieldDraft,
    CardId, CatalogError, CatalogErrorKind,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::ruleset_definition::{
    ActionDraft, CardTypeId, EffectDraft, EnumDraft, EnumValue, FieldDraft, FieldName, FieldType,
    FieldTypeDraft, FieldValue, ParamAlternativeDraft, ParamCardsDraft, ParamDraft, ParamName,
    PhaseDraft, RefDraft, ReferenceTarget, RulesetDefinition, RulesetId, TurnDraft,
};

fn int(value: i64) -> FieldValue {
    FieldValue::Int(value)
}

fn text(value: &str) -> FieldValue {
    FieldValue::Text(value.to_string())
}

fn goblin_fields() -> Vec<(&'static str, FieldValue)> {
    vec![
        ("name", text("Goblin")),
        ("cost", int(1)),
        ("power", int(2)),
    ]
}

fn goblin() -> CardDraft {
    card("goblin", "creature", goblin_fields())
}

fn draft_with(cards: Vec<CardDraft>) -> CardCatalogDraft {
    CardCatalogDraft {
        meta: catalog_meta("small", 1),
        cards,
    }
}

fn error_of(ruleset: &RulesetDefinition, draft: CardCatalogDraft) -> CatalogError {
    match CardCatalog::validate(ruleset, draft) {
        Err(error) => error,
        Ok(catalog) => panic!("expected a validation error, got {catalog:?}"),
    }
}

/// The error for a draft holding only the given cards, validated against the small ruleset.
fn small_error_of(cards: Vec<CardDraft>) -> CatalogError {
    error_of(&small_definition(), draft_with(cards))
}

fn card_path(id: &str) -> tcg_engine::definition_path::DefinitionPath {
    path().key("cards").id(id)
}

// ---- the model

#[test]
fn card_catalog_accepts_the_small_catalog() {
    let catalog = small_catalog();

    assert_eq!(catalog.meta().ruleset(), &RulesetId::new("small"));
    assert_eq!(catalog.meta().ruleset_version().get(), 1);

    // 2 Leaders, 13 creatures and the mana card, in file order.
    let ids: Vec<&str> = catalog.cards().iter().map(|c| c.id().as_str()).collect();
    let mut expected = vec!["hero".to_string(), "second_hero".to_string()];
    expected.extend((1..=13).map(creature_id));
    expected.push("mana".to_string());
    assert_eq!(ids, expected);

    let hero = catalog.card(&CardId::new("hero")).expect("hero is listed");
    assert_eq!(hero.id(), &CardId::new("hero"));
    assert_eq!(hero.card_type(), &CardTypeId::new("leader"));

    // A card type without fields needs no fields.
    let mana = catalog.card(&CardId::new("mana")).expect("mana is listed");
    assert_eq!(mana.card_type(), &CardTypeId::new("mana"));
    assert!(mana.fields().is_empty());

    assert!(catalog.card(&CardId::new("ghost")).is_none());
}

#[test]
fn the_card_catalog_finds_the_card_definition_of_every_id_and_nothing_for_an_unknown_one() {
    // The lookup by Card Id gives the Card Definition at the id's own position, for every Card Id
    // of the catalog (a lookup by BTreeMap index was tried and removed, ADR-0021).
    let catalog = small_catalog();
    for definition in catalog.cards() {
        assert!(
            catalog
                .card(definition.id())
                .is_some_and(|found| std::ptr::eq(found, definition)),
            "{} is found at its own position",
            definition.id().as_str()
        );
    }
    for unknown in ["ghost", "", "hero_", "her", "creature_00", "Hero"] {
        assert!(
            catalog.card(&CardId::new(unknown)).is_none(),
            "`{unknown}` is not a Card Id of the catalog"
        );
    }
    // A clone, and a catalog built twice from the same draft, are equal.
    assert_eq!(catalog.clone(), catalog);
    assert_eq!(small_catalog(), catalog);
}

#[test]
fn card_catalog_keeps_field_values_in_schema_order() {
    // The creature schema is name, cost, power; the card gives power, name, cost.
    let draft = draft_with(vec![card(
        "goblin",
        "creature",
        vec![
            ("power", int(2)),
            ("name", text("Goblin")),
            ("cost", int(1)),
        ],
    )]);
    let catalog = CardCatalog::validate(&small_definition(), draft).expect("valid catalog");

    let goblin = catalog
        .card(&CardId::new("goblin"))
        .expect("goblin is listed");
    assert_eq!(goblin.id(), &CardId::new("goblin"));
    assert_eq!(goblin.card_type(), &CardTypeId::new("creature"));
    assert_eq!(
        goblin.fields(),
        [
            (FieldName::new("name"), text("Goblin")),
            (FieldName::new("cost"), int(1)),
            (FieldName::new("power"), int(2)),
        ]
    );
    assert_eq!(goblin.field(&FieldName::new("cost")), Some(&int(1)));
    assert_eq!(goblin.field(&FieldName::new("life")), None);
}

#[test]
fn card_catalog_keeps_cards_in_file_order() {
    let draft = draft_with(vec![
        card("zebra", "creature", goblin_fields()),
        card("ant", "creature", goblin_fields()),
        card("mana", "mana", vec![]),
    ]);
    let catalog = CardCatalog::validate(&small_definition(), draft).expect("valid catalog");
    let ids: Vec<&str> = catalog.cards().iter().map(|c| c.id().as_str()).collect();
    assert_eq!(ids, vec!["zebra", "ant", "mana"]);
}

// ---- meta

#[test]
fn card_catalog_rejects_other_ruleset() {
    let definition = small_definition();

    let mut draft = draft_with(vec![goblin()]);
    draft.meta = catalog_meta("other", 1);
    assert_eq!(
        error_of(&definition, draft),
        CatalogError {
            path: path().key("meta").key("ruleset"),
            kind: CatalogErrorKind::RulesetIdMismatch {
                expected: RulesetId::new("small"),
                found: "other".to_string(),
            },
        }
    );

    let mut draft = draft_with(vec![goblin()]);
    draft.meta = catalog_meta("small", 2);
    assert_eq!(
        error_of(&definition, draft),
        CatalogError {
            path: path().key("meta").key("ruleset_version"),
            kind: CatalogErrorKind::RulesetVersionMismatch {
                expected: definition.meta().version(),
                found: 2,
            },
        }
    );

    // The id is checked before the version, and the meta before the cards.
    let mut draft = draft_with(vec![card("Bad", "ghost", vec![])]);
    draft.meta = catalog_meta("other", 2);
    assert_eq!(
        error_of(&definition, draft).kind,
        CatalogErrorKind::RulesetIdMismatch {
            expected: RulesetId::new("small"),
            found: "other".to_string(),
        }
    );
}

// ---- card ids and types

#[test]
fn card_catalog_rejects_invalid_card_id() {
    for bad in ["", "3", "Goblin", "a]b", "a-b"] {
        assert_eq!(
            small_error_of(vec![card(bad, "creature", goblin_fields())]),
            CatalogError {
                path: path().key("cards").index(0).key("id"),
                kind: CatalogErrorKind::InvalidId {
                    id: bad.to_string()
                },
            },
            "id {bad:?}"
        );
    }

    // The id is checked before anything else about the card, and the position is that in the list.
    assert_eq!(
        small_error_of(vec![goblin(), card("Bad", "ghost", vec![])]),
        CatalogError {
            path: path().key("cards").index(1).key("id"),
            kind: CatalogErrorKind::InvalidId {
                id: "Bad".to_string()
            },
        }
    );
}

#[test]
fn card_catalog_rejects_duplicate_card_id() {
    // The repeat is rejected before its type is looked at.
    assert_eq!(
        small_error_of(vec![
            goblin(),
            card("mana", "mana", vec![]),
            card("goblin", "ghost", vec![]),
        ]),
        CatalogError {
            path: path().key("cards").index(2),
            kind: CatalogErrorKind::DuplicateId {
                id: "goblin".to_string(),
                first: path().key("cards").index(0),
            },
        }
    );
}

#[test]
fn card_catalog_rejects_unknown_card_type() {
    assert_eq!(
        small_error_of(vec![card("fireball", "spell", vec![("cost", int(3))])]),
        CatalogError {
            path: card_path("fireball").key("type"),
            kind: CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::CardType,
                id: "spell".to_string(),
            },
        }
    );
}

// ---- fields

#[test]
fn card_catalog_rejects_missing_field() {
    // Only `name` is given: the first missing field in schema order is `cost`.
    assert_eq!(
        small_error_of(vec![card(
            "goblin",
            "creature",
            vec![("name", text("Goblin"))]
        )]),
        CatalogError {
            path: card_path("goblin").key("fields"),
            kind: CatalogErrorKind::MissingField {
                field: FieldName::new("cost"),
            },
        }
    );

    // A card type with fields cannot leave them all out.
    assert_eq!(
        small_error_of(vec![card("hero", "leader", vec![])]),
        CatalogError {
            path: card_path("hero").key("fields"),
            kind: CatalogErrorKind::MissingField {
                field: FieldName::new("name"),
            },
        }
    );
}

#[test]
fn card_catalog_rejects_unknown_field() {
    assert_eq!(
        small_error_of(vec![card(
            "goblin",
            "creature",
            vec![
                ("name", text("Goblin")),
                ("cost", int(1)),
                ("power", int(2)),
                ("rarity", text("common")),
            ]
        )]),
        CatalogError {
            path: card_path("goblin").key("fields").id("rarity"),
            kind: CatalogErrorKind::UnknownField {
                field: "rarity".to_string(),
            },
        }
    );

    // The fields given are checked in file order before the missing ones: here `cost` and `power`
    // are missing, yet the unknown field is reported.
    assert_eq!(
        small_error_of(vec![card(
            "goblin",
            "creature",
            vec![("name", text("Goblin")), ("rarity", text("common"))]
        )])
        .kind,
        CatalogErrorKind::UnknownField {
            field: "rarity".to_string(),
        }
    );

    // A field of another card type is unknown here.
    assert_eq!(
        small_error_of(vec![card(
            "goblin",
            "creature",
            vec![
                ("name", text("Goblin")),
                ("cost", int(1)),
                ("power", int(2)),
                ("life", int(5)),
            ]
        )])
        .path,
        card_path("goblin").key("fields").id("life")
    );
}

#[test]
fn card_catalog_rejects_field_type_mismatch() {
    let mismatch = |declared: FieldType, found: FieldType| CatalogErrorKind::FieldTypeMismatch {
        declared,
        found,
    };

    // A text where an int is declared.
    assert_eq!(
        small_error_of(vec![card(
            "goblin",
            "creature",
            vec![
                ("name", text("Goblin")),
                ("cost", int(1)),
                ("power", text("5")),
            ]
        )]),
        CatalogError {
            path: card_path("goblin").key("fields").id("power"),
            kind: mismatch(FieldType::Int, FieldType::Text),
        }
    );

    // An int where a text is declared.
    assert_eq!(
        small_error_of(vec![card(
            "goblin",
            "creature",
            vec![("name", int(3)), ("cost", int(1)), ("power", int(2))]
        )]),
        CatalogError {
            path: card_path("goblin").key("fields").id("name"),
            kind: mismatch(FieldType::Text, FieldType::Int),
        }
    );

    // A bool where an int is declared.
    assert_eq!(
        small_error_of(vec![card(
            "goblin",
            "creature",
            vec![
                ("name", text("Goblin")),
                ("cost", FieldValue::Bool(true)),
                ("power", int(2)),
            ]
        )])
        .kind,
        mismatch(FieldType::Int, FieldType::Bool)
    );
}

#[test]
fn card_catalog_rejects_duplicate_field() {
    // The second `name` is rejected as a repeat, before its type is compared with the schema, and
    // is never merged with the first.
    assert_eq!(
        small_error_of(vec![card(
            "goblin",
            "creature",
            vec![
                ("name", text("Goblin")),
                ("cost", int(1)),
                ("name", int(7)),
                ("power", int(2)),
            ]
        )]),
        CatalogError {
            path: card_path("goblin").key("fields").index(2),
            kind: CatalogErrorKind::DuplicateField {
                field: "name".to_string(),
                first: card_path("goblin").key("fields").index(0),
            },
        }
    );
}

// ---- effects

#[test]
fn card_catalog_rejects_effects_on_type_without_effects() {
    let mut card = goblin();
    card.effects = vec![CardEffectDraft::default()];
    assert_eq!(
        small_error_of(vec![card]),
        CatalogError {
            path: card_path("goblin").key("effects"),
            kind: CatalogErrorKind::EffectsNotAllowed,
        }
    );

    // An empty effect list is the same as none.
    let mut card = goblin();
    card.effects = vec![];
    assert!(CardCatalog::validate(&small_definition(), draft_with(vec![card])).is_ok());
}

#[test]
fn card_catalog_checks_the_fields_of_a_card_before_its_effects() {
    // A ruleset whose creatures may have effects (the Card Effect envelope itself is tested in
    // `card_effects.rs`).
    let mut ruleset = small_draft();
    ruleset.card_types[1].effects = true;
    let definition = RulesetDefinition::validate(ruleset).expect("valid ruleset");

    // No effects, on a type that allows them, is valid, and the definition carries none.
    let catalog = CardCatalog::validate(&definition, draft_with(vec![goblin()])).expect("valid");
    assert!(catalog.cards().iter().all(|card| card.effects().is_empty()));

    // The fields of a card are checked before its effects.
    let mut leader = card("hero", "leader", vec![]);
    leader.effects = vec![CardEffectDraft::default()];
    assert_eq!(
        error_of(&definition, draft_with(vec![leader])).kind,
        CatalogErrorKind::MissingField {
            field: FieldName::new("name"),
        }
    );
}

// ---- first error wins

#[test]
fn card_catalog_reports_the_first_error_in_file_order() {
    let mut bad_effects = goblin();
    bad_effects.id = "later".to_string();
    bad_effects.effects = vec![CardEffectDraft::default()];
    assert_eq!(
        small_error_of(vec![
            card("first", "creature", vec![("name", text("First"))]),
            card("second", "spell", vec![]),
            bad_effects,
        ])
        .path,
        card_path("first").key("fields")
    );
}

// ---- the `from_item_below` of an ability param names a declared param (ADR-0053)

/// The Small Ruleset structure with creatures allowed to carry Card Effects, and one action,
/// `attack`, whose only param is named `attacker`.
fn effects_definition() -> RulesetDefinition {
    let mut draft = small_draft();
    draft.card_types[1].effects = true;
    draft.actions.push(ActionDraft {
        id: "attack".to_string(),
        params: vec![ParamDraft {
            name: "attacker".to_string(),
            cards: ParamCardsDraft::Single(ParamAlternativeDraft {
                zone: "field".to_string(),
                card_type: "creature".to_string(),
                owner: None,
                condition: None,
            }),
        }],
        cost: vec![],
        effects: vec![EffectDraft::EndTurn],
        on_fizzle: Vec::new(),
    });
    draft.turn = Some(TurnDraft {
        phases: vec![PhaseDraft {
            id: "main".to_string(),
            automatic: None,
            actions: Some(vec!["attack".to_string()]),
            abilities: false,
            moment: None,
        }],
    });
    RulesetDefinition::validate(draft).expect("the effects ruleset draft is valid")
}

/// An activated Card Effect whose `do` moves `self` to the trash and whose params are the pairs
/// `(name, from_item_below)`.
fn ability(params: &[(&str, &str)]) -> CardEffectDraft {
    CardEffectDraft {
        activated: Some(ActivatedDraft {
            params: params
                .iter()
                .map(|(name, below)| ParamDraft {
                    name: name.to_string(),
                    cards: ParamCardsDraft::FromItemBelow(below.to_string()),
                })
                .collect(),
            body: Some(vec![EffectDraft::Move {
                card: RefDraft("self".to_string()),
                to: "trash".to_string(),
                face: None,
            }]),
            ..ActivatedDraft::default()
        }),
        ..CardEffectDraft::default()
    }
}

fn creature_with(id: &str, effects: Vec<CardEffectDraft>) -> CardDraft {
    let mut creature = card(id, "creature", goblin_fields());
    creature.effects = effects;
    creature
}

/// The result of validating a catalog of these creatures against the effects ruleset.
fn validated(cards: Vec<CardDraft>) -> Result<CardCatalog, CatalogError> {
    CardCatalog::validate(&effects_definition(), draft_with(cards))
}

fn below_path(
    card: &str,
    effect: usize,
    param: &str,
) -> tcg_engine::definition_path::DefinitionPath {
    path()
        .key("cards")
        .id(card)
        .key("effects")
        .index(effect)
        .key("activated")
        .key("params")
        .id(param)
        .key("from_item_below")
}

fn names_no_declared_param(
    at: tcg_engine::definition_path::DefinitionPath,
    name: &str,
) -> CatalogError {
    CatalogError {
        path: at,
        kind: CatalogErrorKind::FromItemBelowNamesNoDeclaredParam {
            name: ParamName::new(name),
        },
    }
}

#[test]
fn a_from_item_below_naming_a_declared_action_param_validates() {
    // `attack` declares `attacker`.
    let catalog = validated(vec![creature_with(
        "goblin",
        vec![ability(&[("victim", "attacker")])],
    )]);
    assert!(catalog.is_ok(), "{catalog:?}");
}

#[test]
fn a_from_item_below_naming_no_declared_param_fails_to_validate() {
    let error = validated(vec![creature_with(
        "goblin",
        vec![ability(&[("victim", "nowhere")])],
    )])
    .expect_err("`nowhere` is declared by no action and no ability");
    assert_eq!(
        error,
        names_no_declared_param(below_path("goblin", 0, "victim"), "nowhere")
    );
}

#[test]
fn a_from_item_below_naming_a_param_of_another_cards_ability_validates() {
    // `watcher` is declared by the ability of `sentinel` only; `guard` takes it from below. The
    // order of the cards does not matter: the declared params are those of the whole catalog.
    let sentinel = || creature_with("sentinel", vec![ability(&[("watcher", "attacker")])]);
    let guard = || creature_with("guard", vec![ability(&[("target", "watcher")])]);
    assert!(validated(vec![sentinel(), guard()]).is_ok());
    assert!(validated(vec![guard(), sentinel()]).is_ok());
    // Without the other card the name is declared by nothing.
    assert_eq!(
        validated(vec![guard()]).expect_err("no card declares `watcher`"),
        names_no_declared_param(below_path("guard", 0, "target"), "watcher")
    );
}

#[test]
fn the_first_undeclared_from_item_below_in_card_effect_param_order_is_the_error() {
    let first = creature_with(
        "first",
        vec![
            ability(&[("a", "attacker"), ("b", "second_typo")]),
            ability(&[("c", "third_typo")]),
        ],
    );
    let later = creature_with("later", vec![ability(&[("d", "fourth_typo")])]);
    assert_eq!(
        validated(vec![first, later]).expect_err("typos"),
        names_no_declared_param(below_path("first", 0, "b"), "second_typo")
    );
    let ok = creature_with("ok", vec![ability(&[("a", "attacker")])]);
    let second_effect = creature_with(
        "second_effect",
        vec![
            ability(&[("a", "attacker")]),
            ability(&[("c", "third_typo")]),
        ],
    );
    assert_eq!(
        validated(vec![ok, second_effect]).expect_err("typo"),
        names_no_declared_param(below_path("second_effect", 1, "c"), "third_typo")
    );
}

#[test]
fn a_later_cards_field_error_is_returned_before_an_earlier_cards_undeclared_from_item_below() {
    // The check of the `from_item_below` names runs after every card has validated (ADR-0053), so
    // the first error of the catalog is the Card Definition error of the later card, not the
    // undeclared name of the earlier one. Once the field is given, the undeclared name is reported.
    let typo = || creature_with("goblin", vec![ability(&[("victim", "nowhere")])]);
    let missing_cost = card("broken", "creature", vec![("name", text("Broken"))]);
    assert_eq!(
        validated(vec![typo(), missing_cost]).expect_err("a field is missing"),
        CatalogError {
            path: card_path("broken").key("fields"),
            kind: CatalogErrorKind::MissingField {
                field: FieldName::new("cost"),
            },
        }
    );
    let complete = creature_with("broken", vec![]);
    assert_eq!(
        validated(vec![typo(), complete]).expect_err("the typo remains"),
        names_no_declared_param(below_path("goblin", 0, "victim"), "nowhere")
    );
}

#[test]
fn a_dangling_duration_or_prohibition_is_named_in_the_message() {
    for (target, message) in [
        (ReferenceTarget::Duration, "no duration has the id `x`"),
        (
            ReferenceTarget::Prohibition,
            "no prohibition has the id `x`",
        ),
    ] {
        let kind = CatalogErrorKind::DanglingReference {
            target,
            id: "x".to_string(),
        };
        assert_eq!(kind.to_string(), message);
    }
}

// ---- ticket [82]: Enum Set fields

/// The Small Ruleset with the Enums `colour` and `shape`, whose `creature` has, in this order,
/// `name`, the Enum Set `colours`, `cost`, the Enum Set `shapes` and `power`.
fn trait_definition() -> RulesetDefinition {
    let mut draft = small_draft();
    draft.enums = vec![
        EnumDraft {
            id: "colour".to_string(),
            values: ["red", "blue", "green"].map(str::to_string).to_vec(),
        },
        EnumDraft {
            id: "shape".to_string(),
            values: ["round", "flat"].map(str::to_string).to_vec(),
        },
    ];
    let scalar = |name: &str, field_type| FieldDraft {
        name: name.to_string(),
        field_type,
        of: None,
    };
    let set = |name: &str, of: &str| FieldDraft {
        name: name.to_string(),
        field_type: FieldTypeDraft::EnumSet,
        of: Some(of.to_string()),
    };
    draft.card_types[1].fields = vec![
        scalar("name", FieldTypeDraft::Text),
        set("colours", "colour"),
        scalar("cost", FieldTypeDraft::Int),
        set("shapes", "shape"),
        scalar("power", FieldTypeDraft::Int),
    ];
    RulesetDefinition::validate(draft).expect("the draft is valid")
}

fn set_of(values: &[&str]) -> CardFieldDraft {
    CardFieldDraft::Set(values.iter().map(|value| value.to_string()).collect())
}

fn drafted(fields: Vec<(&str, CardFieldDraft)>) -> CardDraft {
    CardDraft {
        id: "goblin".to_string(),
        card_type: "creature".to_string(),
        fields: fields
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
        effects: vec![],
    }
}

/// A legal creature, with the field `name` given as `value` instead.
fn creature_giving(name: &str, value: CardFieldDraft) -> CardDraft {
    let mut card = drafted(vec![
        ("name", text("Goblin").into()),
        ("colours", set_of(&["red"])),
        ("cost", int(1).into()),
        ("shapes", set_of(&["round"])),
        ("power", int(2).into()),
    ]);
    for (field, given) in &mut card.fields {
        if field == name {
            *given = value.clone();
        }
    }
    card
}

fn field_path(field: &str) -> DefinitionPath {
    card_path("goblin").key("fields").id(field)
}

fn duplicate_field(field: &str, index: usize, first: usize) -> CatalogError {
    CatalogError {
        path: card_path("goblin").key("fields").index(index),
        kind: CatalogErrorKind::DuplicateField {
            field: field.to_string(),
            first: card_path("goblin").key("fields").index(first),
        },
    }
}

#[test]
fn a_card_gives_each_enum_set_one_or_more_values_of_its_enum() {
    let card = creature_giving("colours", set_of(&["red", "green"]));
    let catalog = CardCatalog::validate(&trait_definition(), draft_with(vec![card]))
        .expect("the catalog is valid");
    let card = catalog.card(&CardId::new("goblin")).expect("goblin");
    let colours = [EnumValue::new("red"), EnumValue::new("green")];

    assert_eq!(
        card.enum_set(&FieldName::new("colours")),
        Some(&colours[..])
    );
    assert_eq!(
        card.enum_sets(),
        [
            (FieldName::new("colours"), colours.to_vec()),
            (FieldName::new("shapes"), vec![EnumValue::new("round")]),
        ]
    );
    // `fields` and `field` hold the scalars alone, and `enum_set` none of them.
    assert_eq!(
        card.fields(),
        [
            (FieldName::new("name"), text("Goblin")),
            (FieldName::new("cost"), int(1)),
            (FieldName::new("power"), int(2)),
        ]
    );
    assert_eq!(card.field(&FieldName::new("colours")), None);
    assert_eq!(card.enum_set(&FieldName::new("power")), None);
}

#[test]
fn an_enum_set_is_kept_in_the_declared_order_of_its_enum() {
    let catalog = |colours: &[&str]| {
        CardCatalog::validate(
            &trait_definition(),
            draft_with(vec![creature_giving("colours", set_of(colours))]),
        )
        .expect("the catalog is valid")
    };
    let declared = catalog(&["red", "blue", "green"]);
    assert_eq!(catalog(&["green", "blue", "red"]), declared);
    assert_eq!(
        declared
            .card(&CardId::new("goblin"))
            .expect("goblin")
            .enum_set(&FieldName::new("colours")),
        Some(&["red", "blue", "green"].map(EnumValue::new)[..])
    );
}

#[test]
fn a_card_field_of_an_enum_set_is_refused_with_its_path() {
    let cases: Vec<(&str, CardFieldDraft, DefinitionPath, CatalogErrorKind)> = vec![
        (
            "colours",
            text("red").into(),
            field_path("colours"),
            CatalogErrorKind::EnumSetExpected {
                field: "colours".to_string(),
            },
        ),
        (
            "cost",
            set_of(&["red"]),
            field_path("cost"),
            CatalogErrorKind::ValueExpected {
                field: "cost".to_string(),
            },
        ),
        (
            "name",
            set_of(&["red"]),
            field_path("name"),
            CatalogErrorKind::ValueExpected {
                field: "name".to_string(),
            },
        ),
        (
            "colours",
            set_of(&[]),
            field_path("colours"),
            CatalogErrorKind::EmptyEnumSet,
        ),
        (
            "colours",
            set_of(&["red", "pink"]),
            field_path("colours").index(1),
            CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::EnumValue,
                id: "pink".to_string(),
            },
        ),
        (
            "colours",
            set_of(&["Red"]),
            field_path("colours").index(0),
            CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::EnumValue,
                id: "Red".to_string(),
            },
        ),
        // A value of another Enum.
        (
            "colours",
            set_of(&["round"]),
            field_path("colours").index(0),
            CatalogErrorKind::DanglingReference {
                target: ReferenceTarget::EnumValue,
                id: "round".to_string(),
            },
        ),
        (
            "colours",
            set_of(&["red", "blue", "red"]),
            field_path("colours").index(2),
            CatalogErrorKind::DuplicateId {
                id: "red".to_string(),
                first: field_path("colours").index(0),
            },
        ),
    ];
    for (name, value, path, kind) in cases {
        assert_eq!(
            error_of(
                &trait_definition(),
                draft_with(vec![creature_giving(name, value)])
            ),
            CatalogError { path, kind },
            "{name}"
        );
    }
}

#[test]
fn the_first_missing_field_is_the_first_of_the_schema_scalar_or_enum_set() {
    let cases: Vec<(Vec<(&str, CardFieldDraft)>, &str)> = vec![
        (vec![("name", text("G").into())], "colours"),
        (
            vec![
                ("name", text("G").into()),
                ("power", int(1).into()),
                ("shapes", set_of(&["flat"])),
            ],
            "colours",
        ),
        (
            vec![
                ("name", text("G").into()),
                ("colours", set_of(&["red"])),
                ("power", int(1).into()),
            ],
            "cost",
        ),
        (
            vec![
                ("name", text("G").into()),
                ("colours", set_of(&["red"])),
                ("cost", int(1).into()),
                ("power", int(1).into()),
            ],
            "shapes",
        ),
    ];
    for (fields, missing) in cases {
        assert_eq!(
            error_of(&trait_definition(), draft_with(vec![drafted(fields)])),
            CatalogError {
                path: card_path("goblin").key("fields"),
                kind: CatalogErrorKind::MissingField {
                    field: FieldName::new(missing),
                },
            }
        );
    }
}

// Guardrail #131 for the catalog fields: each adjacent pair of the documented checks fails together
// and the earlier one is reported.
#[test]
fn each_adjacent_pair_of_catalog_field_checks_reports_the_earlier() {
    let refused = |fields: Vec<(&str, CardFieldDraft)>| {
        error_of(&trait_definition(), draft_with(vec![drafted(fields)]))
    };
    let at = |path: DefinitionPath, kind: CatalogErrorKind| CatalogError { path, kind };
    let unknown = |field: &str| {
        at(
            field_path(field),
            CatalogErrorKind::UnknownField {
                field: field.to_string(),
            },
        )
    };
    let dangling = |id: &str| CatalogErrorKind::DanglingReference {
        target: ReferenceTarget::EnumValue,
        id: id.to_string(),
    };

    // A repeat before the kind of the repeated value.
    assert_eq!(
        refused(vec![
            ("colours", set_of(&["red"])),
            ("colours", text("red").into()),
        ]),
        duplicate_field("colours", 1, 0)
    );
    // The fields in file order: a repeat before a later unknown field.
    assert_eq!(
        refused(vec![
            ("name", text("G").into()),
            ("name", text("G").into()),
            ("tribes", set_of(&["red"])),
        ]),
        duplicate_field("name", 1, 0)
    );
    // An unknown field before a later kind mismatch, whatever the kind of its own value.
    assert_eq!(
        refused(vec![("tribes", set_of(&[])), ("cost", set_of(&["red"]))]),
        unknown("tribes")
    );
    // A kind mismatch before a later empty set, and the other way round.
    assert_eq!(
        refused(vec![("colours", int(1).into()), ("shapes", set_of(&[]))]),
        at(
            field_path("colours"),
            CatalogErrorKind::EnumSetExpected {
                field: "colours".to_string()
            }
        )
    );
    assert_eq!(
        refused(vec![("shapes", set_of(&[])), ("colours", int(1).into())]),
        at(field_path("shapes"), CatalogErrorKind::EmptyEnumSet)
    );
    // Value by value: undeclared, then repeated.
    assert_eq!(
        refused(vec![("colours", set_of(&["pink", "pink"]))]),
        at(field_path("colours").index(0), dangling("pink"))
    );
    assert_eq!(
        refused(vec![("colours", set_of(&["red", "red", "pink"]))]),
        at(
            field_path("colours").index(1),
            CatalogErrorKind::DuplicateId {
                id: "red".to_string(),
                first: field_path("colours").index(0),
            }
        )
    );
    // A list where a scalar belongs is the wrong kind before it is empty.
    assert_eq!(
        refused(vec![("cost", set_of(&[]))]),
        at(
            field_path("cost"),
            CatalogErrorKind::ValueExpected {
                field: "cost".to_string()
            }
        )
    );
    // A given value before a missing field: a set, and a scalar of another type.
    assert_eq!(
        refused(vec![("colours", set_of(&["pink"]))]),
        at(field_path("colours").index(0), dangling("pink"))
    );
    assert_eq!(
        refused(vec![("cost", text("one").into())]),
        at(
            field_path("cost"),
            CatalogErrorKind::FieldTypeMismatch {
                declared: FieldType::Int,
                found: FieldType::Text,
            }
        )
    );
}

#[test]
fn the_enum_set_errors_name_their_field() {
    for kind in [
        CatalogErrorKind::EnumSetExpected {
            field: "colours".to_string(),
        },
        CatalogErrorKind::ValueExpected {
            field: "colours".to_string(),
        },
    ] {
        assert!(kind.to_string().contains("colours"), "{kind}");
    }
}
