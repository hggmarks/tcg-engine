//! Acceptance tests for ticket #19: the typed `RulesetDefinition` and its semantic validation.
//!
//! Drafts are built in Rust, the way a code frontend would build them. Every error test asserts the
//! whole `DefinitionError`: kind and path.

use std::num::NonZeroU32;

use tcg_engine::content_hash::ContentHash;
use tcg_engine::definition_path::{DefinitionPath, PathSegment};
use tcg_engine::ruleset_definition::{
    ActionDraft, ActionId, AutomaticStep, AutomaticStepDraft, CardTypeDraft, CardTypeId, Condition,
    ConditionDraft, DeckInputDraft, DeckInputId, DefinitionError, DefinitionErrorKind, Effect,
    EffectDraft, EnumDraft, EnumId, EnumValue, ExpressionDraft, FieldDraft, FieldName, FieldType,
    FieldTypeDraft, FieldValue, Initializer, InitializerDraft, InstanceStateDraft, MetaDraft,
    ParamAlternativeDraft, ParamCardsDraft, ParamDraft, ParametersDraft, PhaseDraft, PhaseKind,
    PlayerSelector, PlayerStateDraft, Position, RefDraft, ReferenceTarget, RulesetDefinition,
    RulesetDraft, SetupCount, SetupCountDraft, SetupStep, SetupStepDraft, SharesDraft, StateName,
    TurnDraft, Visibility, ZoneDraft, ZoneId,
};

// ---- draft builders

fn zone(id: &str, visibility: Visibility, ordered: bool) -> ZoneDraft {
    ZoneDraft {
        id: id.to_string(),
        visibility,
        ordered,
    }
}

fn field(name: &str, field_type: FieldTypeDraft) -> FieldDraft {
    FieldDraft {
        name: name.to_string(),
        field_type,
        of: None,
    }
}

fn state(name: &str, state_type: FieldTypeDraft, init: InitializerDraft) -> InstanceStateDraft {
    InstanceStateDraft {
        name: name.to_string(),
        state_type,
        init,
    }
}

fn tapped() -> InstanceStateDraft {
    state(
        "tapped",
        FieldTypeDraft::Bool,
        InitializerDraft::Literal(FieldValue::Bool(false)),
    )
}

fn card_type(
    id: &str,
    fields: Vec<FieldDraft>,
    instance_state: Vec<InstanceStateDraft>,
) -> CardTypeDraft {
    CardTypeDraft {
        id: id.to_string(),
        fields,
        instance_state,
        effects: false,
    }
}

fn input(
    id: &str,
    card_types: &[&str],
    size: u32,
    max_copies: Option<u32>,
    zone: &str,
) -> DeckInputDraft {
    DeckInputDraft {
        id: id.to_string(),
        card_types: card_types.iter().map(|c| c.to_string()).collect(),
        size,
        max_copies,
        zone: zone.to_string(),
        shares: None,
    }
}

/// The structural subset of the Small Ruleset, written by hand. The loader tests hold a copy of this
/// function and compare it with what the fixture file parses to.
fn small_ruleset_draft() -> RulesetDraft {
    RulesetDraft {
        durations: Vec::new(),
        prohibitions: Vec::new(),
        named_effects: Vec::new(),
        meta: MetaDraft {
            id: "small".to_string(),
            version: 1,
            content_hash: ContentHash::from_bytes([0; 32]),
        },
        parameters: ParametersDraft {
            players: 2,
            starting_player: 0,
        },
        zones: vec![
            zone("deck", Visibility::Hidden, true),
            zone("hand", Visibility::Owner, false),
            zone("field", Visibility::Public, false),
            zone("trash", Visibility::Public, true),
            zone("mana_deck", Visibility::Hidden, true),
            zone("mana_zone", Visibility::Public, false),
            zone("leader_zone", Visibility::Public, false),
        ],
        card_types: vec![
            card_type(
                "leader",
                vec![
                    field("name", FieldTypeDraft::Text),
                    field("power", FieldTypeDraft::Int),
                    field("life", FieldTypeDraft::Int),
                ],
                vec![
                    state(
                        "current_life",
                        FieldTypeDraft::Int,
                        InitializerDraft::FromField("life".to_string()),
                    ),
                    tapped(),
                ],
            ),
            card_type(
                "creature",
                vec![
                    field("name", FieldTypeDraft::Text),
                    field("cost", FieldTypeDraft::Int),
                    field("power", FieldTypeDraft::Int),
                ],
                vec![
                    tapped(),
                    state(
                        "recently_played",
                        FieldTypeDraft::Bool,
                        InitializerDraft::Literal(FieldValue::Bool(false)),
                    ),
                ],
            ),
            card_type("mana", vec![], vec![tapped()]),
        ],
        player_state: vec![],
        inputs: vec![
            input("leader", &["leader"], 1, None, "leader_zone"),
            input("main_deck", &["creature"], 50, Some(4), "deck"),
            input("mana_deck", &["mana"], 10, None, "mana_deck"),
        ],
        setup: vec![],
        actions: vec![],
        windows: Vec::new(),
        turn: None,
        win_conditions: vec![],
        effects: None,
        moments: Vec::new(),
        enums: Vec::new(),
    }
}

/// A draft with no zones and no inputs, holding only the given card types.
fn draft_with_card_types(card_types: Vec<CardTypeDraft>) -> RulesetDraft {
    RulesetDraft {
        durations: Vec::new(),
        prohibitions: Vec::new(),
        named_effects: Vec::new(),
        meta: MetaDraft {
            id: "test".to_string(),
            version: 1,
            content_hash: ContentHash::from_bytes([0; 32]),
        },
        parameters: ParametersDraft {
            players: 2,
            starting_player: 0,
        },
        zones: vec![],
        card_types,
        player_state: vec![],
        inputs: vec![],
        setup: vec![],
        actions: vec![],
        windows: Vec::new(),
        turn: None,
        win_conditions: vec![],
        effects: None,
        moments: Vec::new(),
        enums: Vec::new(),
    }
}

fn error_of(draft: RulesetDraft) -> DefinitionError {
    match RulesetDefinition::validate(draft) {
        Err(error) => error,
        Ok(definition) => panic!("expected a validation error, got {definition:?}"),
    }
}

fn path() -> DefinitionPath {
    DefinitionPath::root()
}

fn state_path(card_type: &str, state: &str) -> DefinitionPath {
    path()
        .key("card_types")
        .id(card_type)
        .key("instance_state")
        .id(state)
}

// ---- the model

/// A card type as (id, fields, instance state, allows effects).
type DescribedCardType<'a> = (
    &'a str,
    Vec<(&'a str, FieldType)>,
    Vec<(&'a str, FieldType, Initializer)>,
    bool,
);

/// A deck input as (id, card types, size, max copies, zone).
type DescribedInput<'a> = (&'a str, Vec<&'a str>, u32, Option<u32>, &'a str);

#[test]
fn small_ruleset_draft_validates_into_typed_definition() {
    let definition = RulesetDefinition::validate(small_ruleset_draft()).expect("valid draft");

    assert_eq!(definition.meta().id().as_str(), "small");
    assert_eq!(definition.meta().version().get(), 1);
    assert_eq!(definition.parameters().player_count().get(), 2);
    assert_eq!(definition.parameters().starting_player().get(), 0);

    let zones: Vec<(&str, Visibility, bool)> = definition
        .zones()
        .iter()
        .map(|z| (z.id().as_str(), z.visibility(), z.ordered()))
        .collect();
    assert_eq!(
        zones,
        vec![
            ("deck", Visibility::Hidden, true),
            ("hand", Visibility::Owner, false),
            ("field", Visibility::Public, false),
            ("trash", Visibility::Public, true),
            ("mana_deck", Visibility::Hidden, true),
            ("mana_zone", Visibility::Public, false),
            ("leader_zone", Visibility::Public, false),
        ]
    );

    let card_types: Vec<DescribedCardType> = definition
        .card_types()
        .iter()
        .map(|ct| {
            (
                ct.id().as_str(),
                ct.fields()
                    .iter()
                    .map(|f| (f.name().as_str(), f.field_type()))
                    .collect(),
                ct.instance_state()
                    .iter()
                    .map(|s| (s.name().as_str(), s.state_type(), s.init().clone()))
                    .collect(),
                ct.allows_effects(),
            )
        })
        .collect();
    let false_literal = || Initializer::Literal(FieldValue::Bool(false));
    assert_eq!(
        card_types,
        vec![
            (
                "leader",
                vec![
                    ("name", FieldType::Text),
                    ("power", FieldType::Int),
                    ("life", FieldType::Int),
                ],
                vec![
                    (
                        "current_life",
                        FieldType::Int,
                        Initializer::FromField(FieldName::new("life"))
                    ),
                    ("tapped", FieldType::Bool, false_literal()),
                ],
                false,
            ),
            (
                "creature",
                vec![
                    ("name", FieldType::Text),
                    ("cost", FieldType::Int),
                    ("power", FieldType::Int),
                ],
                vec![
                    ("tapped", FieldType::Bool, false_literal()),
                    ("recently_played", FieldType::Bool, false_literal()),
                ],
                false,
            ),
            (
                "mana",
                vec![],
                vec![("tapped", FieldType::Bool, false_literal())],
                false,
            ),
        ]
    );

    let inputs: Vec<DescribedInput> = definition
        .deck_inputs()
        .iter()
        .map(|i| {
            (
                i.id().as_str(),
                i.card_types().iter().map(CardTypeId::as_str).collect(),
                i.size(),
                i.max_copies(),
                i.zone().as_str(),
            )
        })
        .collect();
    assert_eq!(
        inputs,
        vec![
            ("leader", vec!["leader"], 1, None, "leader_zone"),
            ("main_deck", vec!["creature"], 50, Some(4), "deck"),
            ("mana_deck", vec!["mana"], 10, None, "mana_deck"),
        ]
    );

    // References are typed and resolve through the lookups.
    let main_deck = &definition.deck_inputs()[1];
    assert_eq!(main_deck.card_types()[0], CardTypeId::new("creature"));
    assert_eq!(main_deck.zone(), &ZoneId::new("deck"));
    assert!(definition.card_type(&main_deck.card_types()[0]).is_some());
    assert!(definition.zone(main_deck.zone()).is_some());

    let deck = definition.zone(&ZoneId::new("deck")).expect("deck zone");
    assert_eq!(deck.visibility(), Visibility::Hidden);
    assert!(deck.ordered());
    let creature = definition
        .card_type(&CardTypeId::new("creature"))
        .expect("creature card type");
    assert_eq!(creature.id(), &CardTypeId::new("creature"));
    assert!(definition.zone(&ZoneId::new("graveyard")).is_none());
    assert!(definition.card_type(&CardTypeId::new("spell")).is_none());
}

#[test]
fn int_bool_and_text_field_types_are_supported() {
    let draft = draft_with_card_types(vec![card_type(
        "c",
        vec![
            field("a", FieldTypeDraft::Int),
            field("b", FieldTypeDraft::Bool),
            field("c", FieldTypeDraft::Text),
        ],
        vec![
            state(
                "label",
                FieldTypeDraft::Text,
                InitializerDraft::Literal(FieldValue::Text("none".to_string())),
            ),
            state(
                "count",
                FieldTypeDraft::Int,
                InitializerDraft::Literal(FieldValue::Int(-3)),
            ),
        ],
    )]);
    let definition = RulesetDefinition::validate(draft).expect("valid draft");
    let c = &definition.card_types()[0];

    let fields: Vec<(&str, FieldType)> = c
        .fields()
        .iter()
        .map(|f| (f.name().as_str(), f.field_type()))
        .collect();
    assert_eq!(
        fields,
        vec![
            ("a", FieldType::Int),
            ("b", FieldType::Bool),
            ("c", FieldType::Text)
        ]
    );
    let states: Vec<(&str, FieldType, Initializer)> = c
        .instance_state()
        .iter()
        .map(|s| (s.name().as_str(), s.state_type(), s.init().clone()))
        .collect();
    assert_eq!(
        states,
        vec![
            (
                "label",
                FieldType::Text,
                Initializer::Literal(FieldValue::Text("none".to_string()))
            ),
            (
                "count",
                FieldType::Int,
                Initializer::Literal(FieldValue::Int(-3))
            ),
        ]
    );
}

#[test]
fn enum_and_enum_set_field_types_are_unsupported() {
    // A field of type `enum` is unsupported; a field of type `enum_set` is an Enum Set (ticket
    // [82]), which needs its `of`.
    let field_at = path().key("card_types").id("c").key("fields").id("f");
    let on_field = draft_with_card_types(vec![card_type(
        "c",
        vec![field("f", FieldTypeDraft::Enum)],
        vec![],
    )]);
    assert_eq!(
        error_of(on_field),
        DefinitionError {
            path: field_at.clone().key("type"),
            kind: DefinitionErrorKind::UnsupportedFieldType {
                field_type: FieldTypeDraft::Enum
            },
        }
    );
    let without_of = draft_with_card_types(vec![card_type(
        "c",
        vec![field("f", FieldTypeDraft::EnumSet)],
        vec![],
    )]);
    assert_eq!(
        error_of(without_of),
        DefinitionError {
            path: field_at,
            kind: DefinitionErrorKind::EnumSetWithoutEnum,
        }
    );

    // Neither is a type of an instance state or of a Player state.
    for unsupported in [FieldTypeDraft::Enum, FieldTypeDraft::EnumSet] {
        // The type is checked before the initializer, so a well-formed literal does not matter.
        let on_state = draft_with_card_types(vec![card_type(
            "c",
            vec![],
            vec![state(
                "s",
                unsupported,
                InitializerDraft::Literal(FieldValue::Text("x".to_string())),
            )],
        )]);
        assert_eq!(
            error_of(on_state),
            DefinitionError {
                path: state_path("c", "s").key("type"),
                kind: DefinitionErrorKind::UnsupportedFieldType {
                    field_type: unsupported
                },
            }
        );
        let mut on_player = draft_with_card_types(vec![]);
        on_player.player_state = vec![PlayerStateDraft {
            id: "s".to_string(),
            state_type: unsupported,
            init: FieldValue::Text("x".to_string()),
        }];
        assert_eq!(
            error_of(on_player),
            DefinitionError {
                path: path().key("player_state").id("s").key("type"),
                kind: DefinitionErrorKind::UnsupportedFieldType {
                    field_type: unsupported
                },
            }
        );
    }
}

// ---- parameters

#[test]
fn zero_players_is_an_invalid_player_count() {
    let mut draft = small_ruleset_draft();
    draft.parameters.players = 0;
    assert_eq!(
        error_of(draft.clone()),
        DefinitionError {
            path: path().key("parameters").key("players"),
            kind: DefinitionErrorKind::InvalidPlayerCount { players: 0 },
        }
    );

    // The number of Players is checked before the starting player.
    draft.parameters.starting_player = 5;
    assert_eq!(
        error_of(draft).kind,
        DefinitionErrorKind::InvalidPlayerCount { players: 0 }
    );
}

#[test]
fn starting_player_must_be_a_position_in_the_player_order() {
    let mut draft = small_ruleset_draft();
    draft.parameters.starting_player = 2;
    assert_eq!(
        error_of(draft.clone()),
        DefinitionError {
            path: path().key("parameters").key("starting_player"),
            kind: DefinitionErrorKind::InvalidStartingPlayer {
                starting_player: 2,
                players: 2
            },
        }
    );

    draft.parameters.starting_player = 1;
    let definition = RulesetDefinition::validate(draft).expect("position 1 of 2 is valid");
    assert_eq!(definition.parameters().starting_player().get(), 1);
}

// ---- ids

#[test]
fn duplicate_ids_are_rejected_within_each_list() {
    let duplicate = |id: &str, at: DefinitionPath, first: DefinitionPath| DefinitionError {
        path: at,
        kind: DefinitionErrorKind::DuplicateId {
            id: id.to_string(),
            first,
        },
    };

    // zone
    let mut draft = small_ruleset_draft();
    draft.zones.push(zone("deck", Visibility::Public, false));
    assert_eq!(
        error_of(draft),
        duplicate(
            "deck",
            path().key("zones").index(7),
            path().key("zones").index(0)
        )
    );

    // card type
    let mut draft = small_ruleset_draft();
    draft.card_types.push(card_type("mana", vec![], vec![]));
    assert_eq!(
        error_of(draft),
        duplicate(
            "mana",
            path().key("card_types").index(3),
            path().key("card_types").index(2)
        )
    );

    // field of one card type
    let draft = draft_with_card_types(vec![card_type(
        "c",
        vec![
            field("x", FieldTypeDraft::Int),
            field("y", FieldTypeDraft::Int),
            field("x", FieldTypeDraft::Text),
        ],
        vec![],
    )]);
    assert_eq!(
        error_of(draft),
        duplicate(
            "x",
            path().key("card_types").id("c").key("fields").index(2),
            path().key("card_types").id("c").key("fields").index(0)
        )
    );

    // instance state of one card type
    let draft = draft_with_card_types(vec![card_type(
        "c",
        vec![],
        vec![
            tapped(),
            state(
                "s",
                FieldTypeDraft::Int,
                InitializerDraft::Literal(FieldValue::Int(0)),
            ),
            tapped(),
        ],
    )]);
    assert_eq!(
        error_of(draft),
        duplicate(
            "tapped",
            path()
                .key("card_types")
                .id("c")
                .key("instance_state")
                .index(2),
            path()
                .key("card_types")
                .id("c")
                .key("instance_state")
                .index(0)
        )
    );

    // input
    let mut draft = small_ruleset_draft();
    draft
        .inputs
        .push(input("main_deck", &["creature"], 1, None, "deck"));
    assert_eq!(
        error_of(draft),
        duplicate(
            "main_deck",
            path().key("inputs").index(3),
            path().key("inputs").index(1)
        )
    );
}

#[test]
fn ids_may_repeat_across_lists() {
    let draft = RulesetDraft {
        enums: Vec::new(),
        durations: Vec::new(),
        prohibitions: Vec::new(),
        named_effects: Vec::new(),
        meta: MetaDraft {
            id: "namespaces".to_string(),
            version: 1,
            content_hash: ContentHash::from_bytes([0; 32]),
        },
        parameters: ParametersDraft {
            players: 2,
            starting_player: 0,
        },
        zones: vec![zone("mana_deck", Visibility::Hidden, true)],
        card_types: vec![
            card_type(
                "leader",
                vec![field("power", FieldTypeDraft::Int)],
                vec![tapped()],
            ),
            card_type(
                "mana",
                vec![field("power", FieldTypeDraft::Int)],
                vec![tapped()],
            ),
        ],
        player_state: vec![],
        inputs: vec![
            input("mana_deck", &["mana"], 10, None, "mana_deck"),
            input("leader", &["leader"], 1, None, "mana_deck"),
        ],
        setup: vec![],
        actions: vec![],
        windows: Vec::new(),
        turn: None,
        win_conditions: vec![],
        effects: None,
        moments: Vec::new(),
    };
    let definition = RulesetDefinition::validate(draft).expect("ids are scoped to their list");
    let zone_ids: Vec<&str> = definition.zones().iter().map(|z| z.id().as_str()).collect();
    assert_eq!(zone_ids, vec!["mana_deck"]);
    let card_type_ids: Vec<&str> = definition
        .card_types()
        .iter()
        .map(|c| c.id().as_str())
        .collect();
    assert_eq!(card_type_ids, vec!["leader", "mana"]);
    let input_ids: Vec<&str> = definition
        .deck_inputs()
        .iter()
        .map(|i| i.id().as_str())
        .collect();
    assert_eq!(input_ids, vec!["mana_deck", "leader"]);
}

#[test]
fn dangling_references_are_rejected() {
    let mut draft = small_ruleset_draft();
    draft.inputs[1].card_types = vec!["ghost".to_string()];
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: path()
                .key("inputs")
                .id("main_deck")
                .key("card_types")
                .index(0),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::CardType,
                id: "ghost".to_string()
            },
        }
    );

    // The position of the bad entry is reported.
    let mut draft = small_ruleset_draft();
    draft.inputs[1].card_types = vec!["creature".to_string(), "ghost".to_string()];
    assert_eq!(
        error_of(draft).path,
        path()
            .key("inputs")
            .id("main_deck")
            .key("card_types")
            .index(1)
    );

    let mut draft = small_ruleset_draft();
    draft.inputs[1].zone = "nowhere".to_string();
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: path().key("inputs").id("main_deck").key("zone"),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "nowhere".to_string()
            },
        }
    );

    // Within an input, the card types are checked before the zone.
    let mut draft = small_ruleset_draft();
    draft.inputs[1].card_types = vec!["ghost".to_string()];
    draft.inputs[1].zone = "nowhere".to_string();
    assert_eq!(
        error_of(draft).kind,
        DefinitionErrorKind::DanglingReference {
            target: ReferenceTarget::CardType,
            id: "ghost".to_string()
        }
    );
}

// ---- initializers

#[test]
fn from_field_must_name_a_field_of_the_same_type() {
    let with_state = |declared: FieldTypeDraft, from_field: &str| {
        draft_with_card_types(vec![card_type(
            "c",
            vec![
                field("life", FieldTypeDraft::Int),
                field("name", FieldTypeDraft::Text),
            ],
            vec![state(
                "s",
                declared,
                InitializerDraft::FromField(from_field.to_string()),
            )],
        )])
    };

    assert_eq!(
        error_of(with_state(FieldTypeDraft::Int, "hp")),
        DefinitionError {
            path: state_path("c", "s").key("init").key("from_field"),
            kind: DefinitionErrorKind::FromFieldMissing {
                field: "hp".to_string()
            },
        }
    );
    assert_eq!(
        error_of(with_state(FieldTypeDraft::Int, "name")),
        DefinitionError {
            path: state_path("c", "s").key("init").key("from_field"),
            kind: DefinitionErrorKind::FromFieldTypeMismatch {
                field: "name".to_string(),
                declared: FieldType::Int,
                found: FieldType::Text
            },
        }
    );
    let definition = RulesetDefinition::validate(with_state(FieldTypeDraft::Int, "life"))
        .expect("life is an int field");
    assert_eq!(
        definition.card_types()[0].instance_state()[0].init(),
        &Initializer::FromField(FieldName::new("life"))
    );
}

#[test]
fn literal_initializer_must_match_the_declared_type() {
    let draft = draft_with_card_types(vec![card_type(
        "c",
        vec![],
        vec![state(
            "s",
            FieldTypeDraft::Bool,
            InitializerDraft::Literal(FieldValue::Int(5)),
        )],
    )]);
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: state_path("c", "s").key("init"),
            kind: DefinitionErrorKind::InitializerTypeMismatch {
                declared: FieldType::Bool,
                found: FieldType::Int
            },
        }
    );
}

// ---- paths and the crate boundary

#[test]
fn definition_path_displays_ids_in_brackets() {
    let field_path = path()
        .key("card_types")
        .id("creature")
        .key("fields")
        .id("cost");
    assert_eq!(field_path.to_string(), "card_types[creature].fields[cost]");
    assert_eq!(path().key("zones").index(3).to_string(), "zones[3]");
    assert_eq!(path().to_string(), "");
    assert_eq!(
        path().key("zones").index(3).segments(),
        &[PathSegment::Key("zones".to_string()), PathSegment::Index(3)]
    );
}

#[test]
fn engine_crate_has_no_yaml_or_serde_dependency() {
    // The `[profile.test.package.serde_json]` table names a crate that the engine does not use (it
    // sets the optimisation level of the dependency of `tcg-wire`, ADR-0058): a profile table is
    // not a dependency, so the text outside the profile tables is what is checked. The real check
    // of the engine's dependencies is `the_engine_has_no_dependency` of `tests/architecture.rs`.
    let manifest = include_str!("../Cargo.toml");
    let mut in_profile = false;
    let mut outside_profiles = String::new();
    for line in manifest.lines() {
        if line.trim_start().starts_with('[') {
            in_profile = line.trim_start().starts_with("[profile.");
        }
        if !in_profile {
            outside_profiles.push_str(line);
            outside_profiles.push('\n');
        }
    }
    assert!(!outside_profiles.contains("serde"));
    assert!(!outside_profiles.contains("yaml"));
}

// ---- identifier grammar (ticket #20)

#[test]
fn ruleset_definition_rejects_invalid_id() {
    let invalid = |id: &str, at: DefinitionPath| DefinitionError {
        path: at,
        kind: DefinitionErrorKind::InvalidId { id: id.to_string() },
    };

    for bad in ["", "3", "Deck", "a]b", "a-b", "_x", "true", "false", "null"] {
        // ruleset id
        let mut draft = small_ruleset_draft();
        draft.meta.id = bad.to_string();
        assert_eq!(
            error_of(draft),
            invalid(bad, path().key("meta").key("id")),
            "ruleset id {bad:?}"
        );

        // zone
        let mut draft = small_ruleset_draft();
        draft.zones.push(zone(bad, Visibility::Public, false));
        assert_eq!(
            error_of(draft),
            invalid(bad, path().key("zones").index(7).key("id")),
            "zone {bad:?}"
        );

        // card type
        let mut draft = small_ruleset_draft();
        draft.card_types.push(card_type(bad, vec![], vec![]));
        assert_eq!(
            error_of(draft),
            invalid(bad, path().key("card_types").index(3).key("id")),
            "card type {bad:?}"
        );

        // field
        let mut draft = small_ruleset_draft();
        draft.card_types[1]
            .fields
            .push(field(bad, FieldTypeDraft::Int));
        assert_eq!(
            error_of(draft),
            invalid(
                bad,
                path()
                    .key("card_types")
                    .id("creature")
                    .key("fields")
                    .index(3)
                    .key("name")
            ),
            "field {bad:?}"
        );

        // instance state
        let mut draft = small_ruleset_draft();
        draft.card_types[1].instance_state.push(state(
            bad,
            FieldTypeDraft::Int,
            InitializerDraft::Literal(FieldValue::Int(0)),
        ));
        assert_eq!(
            error_of(draft),
            invalid(
                bad,
                path()
                    .key("card_types")
                    .id("creature")
                    .key("instance_state")
                    .index(2)
                    .key("name")
            ),
            "instance state {bad:?}"
        );

        // deck input
        let mut draft = small_ruleset_draft();
        draft
            .inputs
            .push(input(bad, &["creature"], 1, None, "deck"));
        assert_eq!(
            error_of(draft),
            invalid(bad, path().key("inputs").index(3).key("id")),
            "deck input {bad:?}"
        );
    }

    // The ruleset id comes first, before the parameters.
    let mut draft = small_ruleset_draft();
    draft.meta.id = "Small".to_string();
    draft.parameters.players = 0;
    assert_eq!(
        error_of(draft).kind,
        DefinitionErrorKind::InvalidId {
            id: "Small".to_string()
        }
    );

    // Declarations are checked in file order: a bad zone id wins over a bad card type id.
    let mut draft = small_ruleset_draft();
    draft.zones.push(zone("Z", Visibility::Public, false));
    draft.card_types.push(card_type("C", vec![], vec![]));
    assert_eq!(error_of(draft).path, path().key("zones").index(7).key("id"));
}

#[test]
fn identifier_grammar_accepts_lowercase_letters_digits_and_underscores() {
    let mut draft = small_ruleset_draft();
    for id in ["a", "a1", "a_b", "x9_", "mana_deck_2"] {
        draft.zones.push(zone(id, Visibility::Public, false));
    }
    let definition = RulesetDefinition::validate(draft).expect("every id matches the grammar");
    assert_eq!(definition.zones().len(), 12);
}

// ---- deck input constraints (ticket #20)

fn input_path(id: &str) -> DefinitionPath {
    path().key("inputs").id(id)
}

#[test]
fn deck_input_rejects_size_zero() {
    let mut draft = small_ruleset_draft();
    draft.inputs[1].size = 0;
    assert_eq!(
        error_of(draft.clone()),
        DefinitionError {
            path: input_path("main_deck").key("size"),
            kind: DefinitionErrorKind::InvalidDeckSize,
        }
    );

    // The size is checked before the copy limit and the zone.
    draft.inputs[1].zone = "nowhere".to_string();
    assert_eq!(error_of(draft).kind, DefinitionErrorKind::InvalidDeckSize);

    let mut draft = small_ruleset_draft();
    draft.inputs[1].size = 1;
    draft.inputs[1].max_copies = Some(1);
    assert!(
        RulesetDefinition::validate(draft).is_ok(),
        "size 1 is valid"
    );
}

#[test]
fn deck_input_rejects_max_copies_zero() {
    let mut draft = small_ruleset_draft();
    draft.inputs[1].max_copies = Some(0);
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: input_path("main_deck").key("max_copies"),
            kind: DefinitionErrorKind::InvalidMaxCopies {
                max_copies: 0,
                size: 50
            },
        }
    );
}

#[test]
fn deck_input_rejects_max_copies_above_size() {
    let mut draft = small_ruleset_draft();
    draft.inputs[1].size = 3;
    draft.inputs[1].max_copies = Some(4);
    assert_eq!(
        error_of(draft.clone()),
        DefinitionError {
            path: input_path("main_deck").key("max_copies"),
            kind: DefinitionErrorKind::InvalidMaxCopies {
                max_copies: 4,
                size: 3
            },
        }
    );

    // max_copies equal to the size is accepted.
    draft.inputs[1].max_copies = Some(3);
    let definition = RulesetDefinition::validate(draft).expect("max_copies == size is valid");
    assert_eq!(definition.deck_inputs()[1].max_copies(), Some(3));
}

#[test]
fn deck_input_rejects_empty_card_types() {
    let mut draft = small_ruleset_draft();
    draft.inputs[1].card_types = vec![];
    assert_eq!(
        error_of(draft.clone()),
        DefinitionError {
            path: input_path("main_deck").key("card_types"),
            kind: DefinitionErrorKind::NoCardTypes,
        }
    );

    // Card types are checked first, before the size and the zone.
    draft.inputs[1].size = 0;
    draft.inputs[1].zone = "nowhere".to_string();
    assert_eq!(error_of(draft).kind, DefinitionErrorKind::NoCardTypes);
}

#[test]
fn deck_input_rejects_repeated_card_type() {
    let mut draft = small_ruleset_draft();
    draft.inputs[1].card_types = vec!["creature".to_string(), "creature".to_string()];
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: input_path("main_deck").key("card_types").index(1),
            kind: DefinitionErrorKind::DuplicateId {
                id: "creature".to_string(),
                first: input_path("main_deck").key("card_types").index(0),
            },
        }
    );
}

// ---- setup (ticket #21)

fn shuffle(player: &str, zone: &str) -> SetupStepDraft {
    SetupStepDraft::Shuffle {
        player: player.to_string(),
        zone: zone.to_string(),
    }
}

fn draw(player: &str, from: &str, to: &str, count: u32) -> SetupStepDraft {
    SetupStepDraft::Draw {
        player: player.to_string(),
        from: from.to_string(),
        to: to.to_string(),
        count: SetupCountDraft::Fixed(count),
    }
}

/// The Small Ruleset structure with the given setup steps.
fn small_ruleset_with_setup(setup: Vec<SetupStepDraft>) -> RulesetDraft {
    let mut draft = small_ruleset_draft();
    draft.setup = setup;
    draft
}

fn setup_path(step: usize, primitive: &str, key: &str) -> DefinitionPath {
    path().key("setup").index(step).key(primitive).key(key)
}

#[test]
fn valid_setup_is_kept_in_order() {
    let definition = RulesetDefinition::validate(small_ruleset_with_setup(vec![
        shuffle("each", "deck"),
        draw("each", "deck", "hand", 5),
    ]))
    .expect("a valid setup");
    assert_eq!(
        definition.setup(),
        [
            SetupStep::Shuffle {
                player: PlayerSelector::Each,
                zone: ZoneId::new("deck"),
            },
            SetupStep::Draw {
                player: PlayerSelector::Each,
                from: ZoneId::new("deck"),
                to: ZoneId::new("hand"),
                count: SetupCount::Fixed(NonZeroU32::new(5).expect("5 is not zero")),
            },
        ]
    );

    // No steps is a valid setup.
    let definition = RulesetDefinition::validate(small_ruleset_with_setup(vec![]))
        .expect("an empty setup is valid");
    assert_eq!(definition.setup(), []);
}

#[test]
fn setup_accepts_the_active_player_selector() {
    let definition = RulesetDefinition::validate(small_ruleset_with_setup(vec![
        shuffle("active", "deck"),
        draw("active", "deck", "hand", 5),
    ]))
    .expect("`active` is a Player Selector");
    assert_eq!(
        definition.setup(),
        [
            SetupStep::Shuffle {
                player: PlayerSelector::Active,
                zone: ZoneId::new("deck"),
            },
            SetupStep::Draw {
                player: PlayerSelector::Active,
                from: ZoneId::new("deck"),
                to: ZoneId::new("hand"),
                count: SetupCount::Fixed(NonZeroU32::new(5).expect("5 is not zero")),
            },
        ]
    );
}

#[test]
fn setup_shuffle_and_draw_need_an_ordered_zone() {
    // ADR-0013: `hand` is declared `ordered: false`.
    let not_ordered = DefinitionErrorKind::ZoneNotOrdered {
        zone: "hand".to_string(),
    };
    assert_eq!(
        error_of(small_ruleset_with_setup(vec![shuffle("each", "hand")])),
        DefinitionError {
            path: setup_path(0, "shuffle", "zone"),
            kind: not_ordered.clone(),
        }
    );
    assert_eq!(
        error_of(small_ruleset_with_setup(vec![
            shuffle("each", "deck"),
            draw("each", "hand", "deck", 1),
        ])),
        DefinitionError {
            path: setup_path(1, "draw", "from"),
            kind: not_ordered,
        }
    );

    // The destination of a draw may be unordered, like the hand.
    RulesetDefinition::validate(small_ruleset_with_setup(vec![draw(
        "each", "deck", "hand", 1,
    )]))
    .expect("only the source of a draw needs to be ordered");

    // A dangling reference is reported before the zone is looked at for its order.
    assert_eq!(
        error_of(small_ruleset_with_setup(vec![shuffle("each", "nowhere")])).kind,
        DefinitionErrorKind::DanglingReference {
            target: ReferenceTarget::Zone,
            id: "nowhere".to_string()
        }
    );
}

#[test]
fn setup_rejects_unknown_player_selector() {
    // Only `each` and `active` exist (`active` arrived with the Turn cycle, ADR-0012).
    let error = error_of(small_ruleset_with_setup(vec![
        shuffle("each", "deck"),
        shuffle("opponent", "deck"),
    ]));
    assert_eq!(
        error,
        DefinitionError {
            path: setup_path(1, "shuffle", "player"),
            kind: DefinitionErrorKind::UnknownPlayerSelector {
                selector: "opponent".to_string()
            },
        }
    );

    let error = error_of(small_ruleset_with_setup(vec![draw(
        "who", "deck", "hand", 1,
    )]));
    assert_eq!(
        error,
        DefinitionError {
            path: setup_path(0, "draw", "player"),
            kind: DefinitionErrorKind::UnknownPlayerSelector {
                selector: "who".to_string()
            },
        }
    );
}

#[test]
fn setup_rejects_dangling_zone() {
    let dangling = |id: &str| DefinitionErrorKind::DanglingReference {
        target: ReferenceTarget::Zone,
        id: id.to_string(),
    };

    // shuffle.zone
    let error = error_of(small_ruleset_with_setup(vec![shuffle("each", "nowhere")]));
    assert_eq!(
        error,
        DefinitionError {
            path: setup_path(0, "shuffle", "zone"),
            kind: dangling("nowhere"),
        }
    );

    // draw.from
    let error = error_of(small_ruleset_with_setup(vec![
        shuffle("each", "deck"),
        draw("each", "nowhere", "hand", 5),
    ]));
    assert_eq!(
        error,
        DefinitionError {
            path: setup_path(1, "draw", "from"),
            kind: dangling("nowhere"),
        }
    );

    // draw.to
    let error = error_of(small_ruleset_with_setup(vec![draw(
        "each",
        "deck",
        "elsewhere",
        5,
    )]));
    assert_eq!(
        error,
        DefinitionError {
            path: setup_path(0, "draw", "to"),
            kind: dangling("elsewhere"),
        }
    );

    // A zone id that breaks the identifier grammar is a dangling reference too (ADR-0009).
    let error = error_of(small_ruleset_with_setup(vec![shuffle("each", "Deck")]));
    assert_eq!(
        error,
        DefinitionError {
            path: setup_path(0, "shuffle", "zone"),
            kind: dangling("Deck"),
        }
    );
}

#[test]
fn setup_rejects_zero_draw_count() {
    let error = error_of(small_ruleset_with_setup(vec![draw(
        "each", "deck", "hand", 0,
    )]));
    assert_eq!(
        error,
        DefinitionError {
            path: setup_path(0, "draw", "count"),
            kind: DefinitionErrorKind::InvalidCount,
        }
    );
}

#[test]
fn setup_is_checked_after_inputs() {
    // A bad input zone and a bad setup step: the input is reported, whatever the step.
    let mut draft = small_ruleset_with_setup(vec![shuffle("nobody", "nowhere")]);
    draft.inputs[0].zone = "missing".to_string();
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: path().key("inputs").id("leader").key("zone"),
            kind: DefinitionErrorKind::DanglingReference {
                target: ReferenceTarget::Zone,
                id: "missing".to_string()
            },
        }
    );
}

#[test]
fn setup_steps_are_checked_in_order_and_each_step_in_key_order() {
    let dangling = |id: &str| DefinitionErrorKind::DanglingReference {
        target: ReferenceTarget::Zone,
        id: id.to_string(),
    };
    let unknown_selector = |selector: &str| DefinitionErrorKind::UnknownPlayerSelector {
        selector: selector.to_string(),
    };
    let expect = |steps: Vec<SetupStepDraft>, path: DefinitionPath, kind: DefinitionErrorKind| {
        assert_eq!(
            error_of(small_ruleset_with_setup(steps)),
            DefinitionError { path, kind }
        );
    };

    // The first bad step wins, even when a later one is also bad.
    expect(
        vec![shuffle("each", "nowhere"), draw("who", "deck", "hand", 0)],
        setup_path(0, "shuffle", "zone"),
        dangling("nowhere"),
    );

    // Within a draw: player, then from, then to, then count.
    expect(
        vec![draw("who", "a", "b", 0)],
        setup_path(0, "draw", "player"),
        unknown_selector("who"),
    );
    expect(
        vec![draw("each", "a", "b", 0)],
        setup_path(0, "draw", "from"),
        dangling("a"),
    );
    expect(
        vec![draw("each", "deck", "b", 0)],
        setup_path(0, "draw", "to"),
        dangling("b"),
    );
    expect(
        vec![draw("each", "deck", "hand", 0)],
        setup_path(0, "draw", "count"),
        DefinitionErrorKind::InvalidCount,
    );

    // Within a shuffle: player, then zone.
    expect(
        vec![shuffle("who", "nowhere")],
        setup_path(0, "shuffle", "player"),
        unknown_selector("who"),
    );
}

// ---- actions and the turn (ticket #22)

fn pass_turn_action() -> ActionDraft {
    ActionDraft {
        id: "pass_turn".to_string(),
        params: vec![],
        cost: vec![],
        effects: vec![EffectDraft::EndTurn],
        on_fizzle: Vec::new(),
    }
}

fn automatic_phase(id: &str, steps: Vec<AutomaticStepDraft>) -> PhaseDraft {
    PhaseDraft {
        id: id.to_string(),
        automatic: Some(steps),
        actions: None,
        abilities: false,
        moment: None,
    }
}

fn action_phase(id: &str, actions: &[&str]) -> PhaseDraft {
    PhaseDraft {
        id: id.to_string(),
        automatic: None,
        actions: Some(actions.iter().map(|action| action.to_string()).collect()),
        abilities: false,
        moment: None,
    }
}

fn step_untap(player: &str, zones: &[&str]) -> AutomaticStepDraft {
    AutomaticStepDraft::Untap {
        unless_prohibited: None,
        player: player.to_string(),
        zones: zones.iter().map(|zone| zone.to_string()).collect(),
    }
}

fn step_set_state(player: &str, zone: &str, state: &str, value: FieldValue) -> AutomaticStepDraft {
    AutomaticStepDraft::SetState {
        player: player.to_string(),
        zone: zone.to_string(),
        state: state.to_string(),
        value,
    }
}

fn step_draw(player: &str, from: &str, to: &str, count: u32) -> AutomaticStepDraft {
    AutomaticStepDraft::Draw {
        player: player.to_string(),
        from: from.to_string(),
        to: to.to_string(),
        count,
    }
}

fn step_move(player: &str, from: &str, to: &str, count: u32, position: &str) -> AutomaticStepDraft {
    AutomaticStepDraft::Move {
        player: player.to_string(),
        from: from.to_string(),
        to: to.to_string(),
        count,
        position: position.to_string(),
    }
}

fn step_if(
    then: Vec<AutomaticStepDraft>,
    otherwise: Vec<AutomaticStepDraft>,
) -> AutomaticStepDraft {
    AutomaticStepDraft::If {
        condition: ConditionDraft::FirstTurn,
        then,
        otherwise,
    }
}

/// The Small Ruleset structure with the action `pass_turn` and the given phases.
fn small_ruleset_with_phases(phases: Vec<PhaseDraft>) -> RulesetDraft {
    let mut draft = small_ruleset_draft();
    draft.actions = vec![pass_turn_action()];
    draft.turn = Some(TurnDraft { phases });
    draft
}

/// The Small Ruleset with a Start phase of the given steps, then Main waiting for `pass_turn`.
fn small_ruleset_with_start(steps: Vec<AutomaticStepDraft>) -> RulesetDraft {
    small_ruleset_with_phases(vec![
        automatic_phase("start", steps),
        action_phase("main", &["pass_turn"]),
    ])
}

fn phase_path(id: &str) -> DefinitionPath {
    path().key("turn").key("phases").id(id)
}

/// The path of step `index` of the automatic phase `phase`.
fn step_path(phase: &str, index: usize) -> DefinitionPath {
    phase_path(phase).key("automatic").index(index)
}

fn zone_not_ordered(zone: &str) -> DefinitionErrorKind {
    DefinitionErrorKind::ZoneNotOrdered {
        zone: zone.to_string(),
    }
}

fn dangling(target: ReferenceTarget, id: &str) -> DefinitionErrorKind {
    DefinitionErrorKind::DanglingReference {
        target,
        id: id.to_string(),
    }
}

/// The Start phase of the Small Ruleset.
fn small_start_steps() -> Vec<AutomaticStepDraft> {
    vec![
        step_untap("active", &["mana_zone", "field"]),
        step_set_state(
            "active",
            "field",
            "recently_played",
            FieldValue::Bool(false),
        ),
        step_if(vec![], vec![step_draw("active", "deck", "hand", 1)]),
        step_move("active", "mana_deck", "mana_zone", 2, "top"),
    ]
}

#[test]
fn valid_actions_and_turn_are_kept_in_order() {
    let definition = RulesetDefinition::validate(small_ruleset_with_phases(vec![
        automatic_phase("start", small_start_steps()),
        action_phase("main", &["pass_turn"]),
        automatic_phase("end", vec![]),
    ]))
    .expect("a valid turn");

    let actions = definition.actions();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].id(), &ActionId::new("pass_turn"));
    assert_eq!(actions[0].effects(), [Effect::EndTurn]);
    assert_eq!(
        definition.action(&ActionId::new("pass_turn")),
        Some(&actions[0])
    );
    assert_eq!(definition.action(&ActionId::new("nothing")), None);

    let start = PhaseKind::Automatic(vec![
        AutomaticStep::Untap {
            player: PlayerSelector::Active,
            zones: vec![ZoneId::new("mana_zone"), ZoneId::new("field")],
            unless_prohibited: None,
        },
        AutomaticStep::SetState {
            player: PlayerSelector::Active,
            zone: ZoneId::new("field"),
            state: StateName::new("recently_played"),
            value: FieldValue::Bool(false),
        },
        AutomaticStep::If {
            condition: Condition::FirstTurn,
            then: vec![],
            otherwise: vec![AutomaticStep::Draw {
                player: PlayerSelector::Active,
                from: ZoneId::new("deck"),
                to: ZoneId::new("hand"),
                count: NonZeroU32::new(1).expect("1 is not zero"),
            }],
        },
        AutomaticStep::Move {
            player: PlayerSelector::Active,
            from: ZoneId::new("mana_deck"),
            to: ZoneId::new("mana_zone"),
            count: NonZeroU32::new(2).expect("2 is not zero"),
            position: Position::Top,
        },
    ]);
    let main = PhaseKind::Actions(vec![ActionId::new("pass_turn")]);
    let end = PhaseKind::Automatic(vec![]);
    let turn = definition.turn().expect("the ruleset has a turn");
    let phases: Vec<(&str, &PhaseKind)> = turn
        .phases()
        .iter()
        .map(|phase| (phase.id().as_str(), phase.kind()))
        .collect();
    assert_eq!(
        phases,
        vec![("start", &start), ("main", &main), ("end", &end)]
    );
}

#[test]
fn a_ruleset_without_actions_or_turn_has_none() {
    let definition =
        RulesetDefinition::validate(small_ruleset_draft()).expect("a ruleset without a turn");
    assert_eq!(definition.actions(), []);
    assert_eq!(definition.turn(), None);
}

#[test]
fn turn_steps_accept_the_each_and_active_selectors() {
    let definition = RulesetDefinition::validate(small_ruleset_with_start(vec![
        step_untap("each", &["field"]),
        step_untap("active", &["field"]),
    ]))
    .expect("both selectors are valid in a step");
    let turn = definition.turn().expect("a turn");
    let selectors: Vec<PlayerSelector> = turn
        .phases()
        .iter()
        .filter_map(|phase| match phase.kind() {
            PhaseKind::Automatic(steps) => Some(steps),
            PhaseKind::Actions(_) => None,
        })
        .flatten()
        .filter_map(|step| match step {
            AutomaticStep::Untap { player, .. } => Some(*player),
            _ => None,
        })
        .collect();
    assert_eq!(selectors, [PlayerSelector::Each, PlayerSelector::Active]);
}

#[test]
fn actions_reject_invalid_and_duplicate_ids() {
    let mut draft = small_ruleset_with_start(vec![]);
    draft.actions.push(ActionDraft {
        id: "Bad".to_string(),
        params: vec![],
        cost: vec![],
        effects: vec![],
        on_fizzle: Vec::new(),
    });
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: path().key("actions").index(1).key("id"),
            kind: DefinitionErrorKind::InvalidId {
                id: "Bad".to_string()
            },
        }
    );

    let mut draft = small_ruleset_with_start(vec![]);
    draft.actions.push(ActionDraft {
        id: "idle".to_string(),
        params: vec![],
        cost: vec![],
        effects: vec![],
        on_fizzle: Vec::new(),
    });
    draft.actions.push(pass_turn_action());
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: path().key("actions").index(2),
            kind: DefinitionErrorKind::DuplicateId {
                id: "pass_turn".to_string(),
                first: path().key("actions").index(0),
            },
        }
    );
}

#[test]
fn phases_reject_invalid_and_duplicate_ids() {
    let error = error_of(small_ruleset_with_phases(vec![
        automatic_phase("start", vec![]),
        action_phase("Main", &["pass_turn"]),
    ]));
    assert_eq!(
        error,
        DefinitionError {
            path: path().key("turn").key("phases").index(1).key("id"),
            kind: DefinitionErrorKind::InvalidId {
                id: "Main".to_string()
            },
        }
    );

    let error = error_of(small_ruleset_with_phases(vec![
        automatic_phase("start", vec![]),
        action_phase("main", &["pass_turn"]),
        automatic_phase("start", vec![]),
    ]));
    assert_eq!(
        error,
        DefinitionError {
            path: path().key("turn").key("phases").index(2),
            kind: DefinitionErrorKind::DuplicateId {
                id: "start".to_string(),
                first: path().key("turn").key("phases").index(0),
            },
        }
    );
}

#[test]
fn a_phase_is_automatic_or_waits_for_actions_and_never_both() {
    let neither = PhaseDraft {
        id: "main".to_string(),
        automatic: None,
        actions: None,
        abilities: false,
        moment: None,
    };
    assert_eq!(
        error_of(small_ruleset_with_phases(vec![
            automatic_phase("start", vec![]),
            neither
        ])),
        DefinitionError {
            path: phase_path("main"),
            kind: DefinitionErrorKind::InvalidPhaseKind,
        }
    );

    let both = PhaseDraft {
        id: "main".to_string(),
        automatic: Some(vec![]),
        actions: Some(vec!["pass_turn".to_string()]),
        abilities: false,
        moment: None,
    };
    assert_eq!(
        error_of(small_ruleset_with_phases(vec![both])),
        DefinitionError {
            path: phase_path("main"),
            kind: DefinitionErrorKind::InvalidPhaseKind,
        }
    );
}

#[test]
fn a_turn_has_at_least_one_phase_with_actions() {
    let turn_path = path().key("turn").key("phases");
    for phases in [vec![], vec![automatic_phase("start", vec![])]] {
        assert_eq!(
            error_of(small_ruleset_with_phases(phases)),
            DefinitionError {
                path: turn_path.clone(),
                kind: DefinitionErrorKind::NoActionPhase,
            }
        );
    }

    // Several action phases are a Turn (ADR-0042).
    assert!(RulesetDefinition::validate(small_ruleset_with_phases(vec![
        action_phase("main", &["pass_turn"]),
        action_phase("second", &["pass_turn"]),
    ]))
    .is_ok());

    // The presence of an action phase is checked after the content of every phase.
    assert_eq!(
        error_of(small_ruleset_with_phases(vec![
            action_phase("main", &["pass_turn"]),
            action_phase("second", &["nowhere"]),
        ])),
        DefinitionError {
            path: phase_path("second").key("actions").index(0),
            kind: dangling(ReferenceTarget::Action, "nowhere"),
        }
    );
}

#[test]
fn a_phase_lists_declared_actions_once() {
    assert_eq!(
        error_of(small_ruleset_with_phases(vec![action_phase(
            "main",
            &["pass_turn", "attack"]
        )])),
        DefinitionError {
            path: phase_path("main").key("actions").index(1),
            kind: dangling(ReferenceTarget::Action, "attack"),
        }
    );
    assert_eq!(
        error_of(small_ruleset_with_phases(vec![action_phase(
            "main",
            &["pass_turn", "pass_turn"]
        )])),
        DefinitionError {
            path: phase_path("main").key("actions").index(1),
            kind: DefinitionErrorKind::DuplicateId {
                id: "pass_turn".to_string(),
                first: phase_path("main").key("actions").index(0),
            },
        }
    );
}

#[test]
fn turn_steps_reject_an_unknown_player_selector() {
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_untap(
            "opponent",
            &["field"]
        )])),
        DefinitionError {
            path: step_path("start", 0).key("untap").key("player"),
            kind: DefinitionErrorKind::UnknownPlayerSelector {
                selector: "opponent".to_string()
            },
        }
    );
}

#[test]
fn turn_steps_reject_dangling_zones() {
    let nowhere = dangling(ReferenceTarget::Zone, "nowhere");
    // untap.zones[i]
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_untap(
            "active",
            &["field", "nowhere"]
        )])),
        DefinitionError {
            path: step_path("start", 0).key("untap").key("zones").index(1),
            kind: nowhere.clone(),
        }
    );
    // set_state.zone
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_set_state(
            "active",
            "nowhere",
            "recently_played",
            FieldValue::Bool(false)
        )])),
        DefinitionError {
            path: step_path("start", 0).key("set_state").key("zone"),
            kind: nowhere.clone(),
        }
    );
    // draw.from, draw.to
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_draw(
            "active", "nowhere", "hand", 1
        )])),
        DefinitionError {
            path: step_path("start", 0).key("draw").key("from"),
            kind: nowhere.clone(),
        }
    );
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_draw(
            "active", "deck", "nowhere", 1
        )])),
        DefinitionError {
            path: step_path("start", 0).key("draw").key("to"),
            kind: nowhere.clone(),
        }
    );
    // move.from, move.to
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_move(
            "active",
            "nowhere",
            "mana_zone",
            1,
            "top"
        )])),
        DefinitionError {
            path: step_path("start", 0).key("move").key("from"),
            kind: nowhere.clone(),
        }
    );
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_move(
            "active",
            "mana_deck",
            "nowhere",
            1,
            "top"
        )])),
        DefinitionError {
            path: step_path("start", 0).key("move").key("to"),
            kind: nowhere,
        }
    );
}

#[test]
fn untap_rejects_a_zone_listed_twice() {
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_untap(
            "active",
            &["field", "mana_zone", "field"]
        )])),
        DefinitionError {
            path: step_path("start", 0).key("untap").key("zones").index(2),
            kind: DefinitionErrorKind::DuplicateId {
                id: "field".to_string(),
                first: step_path("start", 0).key("untap").key("zones").index(0),
            },
        }
    );
}

#[test]
fn turn_draw_and_move_need_an_ordered_source_zone() {
    // ADR-0013. `mana_zone` and `hand` are declared `ordered: false`.
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_draw(
            "active", "hand", "deck", 1
        )])),
        DefinitionError {
            path: step_path("start", 0).key("draw").key("from"),
            kind: zone_not_ordered("hand"),
        }
    );
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_move(
            "active",
            "mana_zone",
            "mana_deck",
            1,
            "top"
        )])),
        DefinitionError {
            path: step_path("start", 0).key("move").key("from"),
            kind: zone_not_ordered("mana_zone"),
        }
    );

    // A destination may be unordered.
    RulesetDefinition::validate(small_ruleset_with_start(vec![
        step_draw("active", "deck", "hand", 1),
        step_move("active", "mana_deck", "mana_zone", 1, "top"),
    ]))
    .expect("only the source needs to be ordered");

    // The same check reaches the steps nested in an `if`, with `then` and `else` as path keys.
    assert_eq!(
        error_of(small_ruleset_with_start(vec![
            step_untap("active", &["field"]),
            step_set_state("active", "field", "tapped", FieldValue::Bool(false)),
            step_if(vec![], vec![step_draw("active", "hand", "deck", 1)]),
        ])),
        DefinitionError {
            path: step_path("start", 2)
                .key("else")
                .index(0)
                .key("draw")
                .key("from"),
            kind: zone_not_ordered("hand"),
        }
    );
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_if(
            vec![
                step_untap("active", &["field"]),
                step_move("active", "mana_zone", "mana_deck", 1, "top"),
            ],
            vec![]
        )])),
        DefinitionError {
            path: step_path("start", 0)
                .key("then")
                .index(1)
                .key("move")
                .key("from"),
            kind: zone_not_ordered("mana_zone"),
        }
    );
}

#[test]
fn set_state_names_a_state_some_card_type_declares() {
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_set_state(
            "active",
            "field",
            "charge",
            FieldValue::Int(1)
        )])),
        DefinitionError {
            path: step_path("start", 0).key("set_state").key("state"),
            kind: dangling(ReferenceTarget::InstanceState, "charge"),
        }
    );
}

#[test]
fn set_state_value_has_the_declared_type() {
    // `recently_played` is a bool.
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_set_state(
            "active",
            "field",
            "recently_played",
            FieldValue::Int(1)
        )])),
        DefinitionError {
            path: step_path("start", 0).key("set_state").key("value"),
            kind: DefinitionErrorKind::StateValueTypeMismatch {
                state: "recently_played".to_string(),
                declared: FieldType::Bool,
                found: FieldType::Int,
            },
        }
    );

    // `current_life` is an int, and only the Leader declares it.
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_set_state(
            "active",
            "leader_zone",
            "current_life",
            FieldValue::Text("full".to_string())
        )])),
        DefinitionError {
            path: step_path("start", 0).key("set_state").key("value"),
            kind: DefinitionErrorKind::StateValueTypeMismatch {
                state: "current_life".to_string(),
                declared: FieldType::Int,
                found: FieldType::Text,
            },
        }
    );
}

#[test]
fn untap_needs_a_bool_state_named_tapped() {
    // No card type declares `tapped`.
    let mut draft = small_ruleset_with_start(vec![step_untap("active", &["field"])]);
    for card_type in &mut draft.card_types {
        card_type
            .instance_state
            .retain(|declared| declared.name != "tapped");
    }
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: step_path("start", 0).key("untap"),
            kind: dangling(ReferenceTarget::InstanceState, "tapped"),
        }
    );

    // A card type declares `tapped` as an int.
    let mut draft = small_ruleset_with_start(vec![step_untap("active", &["field"])]);
    draft.card_types[2].instance_state = vec![state(
        "tapped",
        FieldTypeDraft::Int,
        InitializerDraft::Literal(FieldValue::Int(0)),
    )];
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: step_path("start", 0).key("untap"),
            kind: DefinitionErrorKind::StateValueTypeMismatch {
                state: "tapped".to_string(),
                declared: FieldType::Int,
                found: FieldType::Bool,
            },
        }
    );
}

#[test]
fn turn_counts_are_at_least_one() {
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_draw(
            "active", "deck", "hand", 0
        )])),
        DefinitionError {
            path: step_path("start", 0).key("draw").key("count"),
            kind: DefinitionErrorKind::InvalidCount,
        }
    );
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_move(
            "active",
            "mana_deck",
            "mana_zone",
            0,
            "top"
        )])),
        DefinitionError {
            path: step_path("start", 0).key("move").key("count"),
            kind: DefinitionErrorKind::InvalidCount,
        }
    );
}

#[test]
fn move_position_is_top() {
    assert_eq!(
        error_of(small_ruleset_with_start(vec![step_move(
            "active",
            "mana_deck",
            "mana_zone",
            1,
            "bottom"
        )])),
        DefinitionError {
            path: step_path("start", 0).key("move").key("position"),
            kind: DefinitionErrorKind::UnknownPosition {
                position: "bottom".to_string()
            },
        }
    );
}

#[test]
fn turn_steps_are_checked_in_key_order_and_in_order() {
    let expect = |steps: Vec<AutomaticStepDraft>, at: DefinitionPath, kind: DefinitionErrorKind| {
        assert_eq!(
            error_of(small_ruleset_with_start(steps)),
            DefinitionError { path: at, kind }
        );
    };
    let unknown_selector = DefinitionErrorKind::UnknownPlayerSelector {
        selector: "who".to_string(),
    };

    // A move: player, from (dangling, then order), to, count, position.
    let move_at = |key: &'static str| step_path("start", 0).key("move").key(key);
    expect(
        vec![step_move("who", "nowhere", "nowhere", 0, "bottom")],
        move_at("player"),
        unknown_selector.clone(),
    );
    expect(
        vec![step_move("active", "nowhere", "nowhere", 0, "bottom")],
        move_at("from"),
        dangling(ReferenceTarget::Zone, "nowhere"),
    );
    expect(
        vec![step_move("active", "hand", "nowhere", 0, "bottom")],
        move_at("from"),
        zone_not_ordered("hand"),
    );
    expect(
        vec![step_move("active", "mana_deck", "nowhere", 0, "bottom")],
        move_at("to"),
        dangling(ReferenceTarget::Zone, "nowhere"),
    );
    expect(
        vec![step_move("active", "mana_deck", "hand", 0, "bottom")],
        move_at("count"),
        DefinitionErrorKind::InvalidCount,
    );

    // A set_state: player, zone, state, value.
    let set_state_at = |key: &'static str| step_path("start", 0).key("set_state").key(key);
    expect(
        vec![step_set_state(
            "who",
            "nowhere",
            "charge",
            FieldValue::Int(1),
        )],
        set_state_at("player"),
        unknown_selector,
    );
    expect(
        vec![step_set_state(
            "active",
            "nowhere",
            "charge",
            FieldValue::Int(1),
        )],
        set_state_at("zone"),
        dangling(ReferenceTarget::Zone, "nowhere"),
    );
    expect(
        vec![step_set_state(
            "active",
            "field",
            "charge",
            FieldValue::Int(1),
        )],
        set_state_at("state"),
        dangling(ReferenceTarget::InstanceState, "charge"),
    );

    // Steps in order; inside an `if`, the then-steps before the else-steps.
    expect(
        vec![
            step_untap("active", &["field"]),
            step_draw("active", "deck", "nowhere", 1),
            step_draw("active", "deck", "elsewhere", 1),
        ],
        step_path("start", 1).key("draw").key("to"),
        dangling(ReferenceTarget::Zone, "nowhere"),
    );
    expect(
        vec![step_if(
            vec![step_draw("active", "deck", "nowhere", 1)],
            vec![step_draw("active", "hand", "deck", 1)],
        )],
        step_path("start", 0)
            .key("then")
            .index(0)
            .key("draw")
            .key("to"),
        dangling(ReferenceTarget::Zone, "nowhere"),
    );
}

#[test]
fn actions_are_checked_after_setup_and_before_the_turn() {
    // A bad setup step, a bad action and a bad turn: the setup is reported.
    let mut draft = small_ruleset_with_start(vec![step_draw("who", "deck", "hand", 1)]);
    draft.setup = vec![shuffle("nobody", "deck")];
    draft.actions[0].id = "Bad".to_string();
    assert_eq!(
        error_of(draft).path,
        setup_path(0, "shuffle", "player"),
        "setup first"
    );

    // Without the setup error, the action is reported before the turn.
    let mut draft = small_ruleset_with_start(vec![step_draw("who", "deck", "hand", 1)]);
    draft.actions[0].id = "Bad".to_string();
    assert_eq!(
        error_of(draft).path,
        path().key("actions").index(0).key("id"),
        "actions before the turn"
    );
}

// ---- how a Turn is left (ticket #62)

fn action_of(id: &str, effects: Vec<EffectDraft>) -> ActionDraft {
    ActionDraft {
        id: id.to_string(),
        params: vec![],
        cost: vec![],
        effects,
        on_fizzle: Vec::new(),
    }
}

/// An `if` that holds and does nothing but run the given effects: the one effect an action with no
/// params can have besides `end_turn`.
fn if_effect(then: Vec<EffectDraft>, otherwise: Vec<EffectDraft>) -> EffectDraft {
    EffectDraft::If {
        condition: ExpressionDraft::Literal(FieldValue::Bool(true)),
        then,
        otherwise,
    }
}

/// An action with the param `card` (a creature in the hand) and the given effects.
fn move_action(id: &str, effects: Vec<EffectDraft>) -> ActionDraft {
    ActionDraft {
        id: id.to_string(),
        params: vec![ParamDraft {
            name: "card".to_string(),
            cards: ParamCardsDraft::Single(ParamAlternativeDraft {
                zone: "hand".to_string(),
                card_type: "creature".to_string(),
                owner: None,
                condition: None,
            }),
        }],
        cost: vec![],
        effects,
        on_fizzle: Vec::new(),
    }
}

/// Moves the param `card` to the field.
fn move_card() -> EffectDraft {
    EffectDraft::Move {
        card: RefDraft("card".to_string()),
        to: "field".to_string(),
        face: None,
    }
}

/// The Small Ruleset structure with the given actions and the one action phase Main, which lists
/// `listed`.
fn small_ruleset_with_actions(actions: Vec<ActionDraft>, listed: &[&str]) -> RulesetDraft {
    let mut draft = small_ruleset_draft();
    draft.actions = actions;
    draft.turn = Some(TurnDraft {
        phases: vec![action_phase("main", listed)],
    });
    draft
}

/// The path of effect `index` of the action `action`.
fn effect_path(action: &str, index: usize) -> DefinitionPath {
    path().key("actions").id(action).key("effects").index(index)
}

#[test]
fn an_end_turn_followed_by_an_effect_is_rejected() {
    let draft = small_ruleset_with_actions(
        vec![move_action(
            "pass_turn",
            vec![EffectDraft::EndTurn, move_card()],
        )],
        &["pass_turn"],
    );
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: effect_path("pass_turn", 0),
            kind: DefinitionErrorKind::EndTurnNotLast,
        }
    );
}

#[test]
fn an_action_that_ends_the_turn_twice_is_rejected_at_the_first_end_turn() {
    let draft = small_ruleset_with_actions(
        vec![action_of(
            "pass_turn",
            vec![EffectDraft::EndTurn, EffectDraft::EndTurn],
        )],
        &["pass_turn"],
    );
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: effect_path("pass_turn", 0),
            kind: DefinitionErrorKind::EndTurnNotLast,
        }
    );
}

#[test]
fn an_end_turn_inside_an_if_effect_is_rejected() {
    let in_if = |path: DefinitionPath| DefinitionError {
        path,
        kind: DefinitionErrorKind::EndTurnInIfEffect,
    };
    let cases = [
        // In `then`, with a top-level `end_turn` after the `if`.
        (
            vec![
                if_effect(vec![EffectDraft::EndTurn], vec![]),
                EffectDraft::EndTurn,
            ],
            in_if(effect_path("pass_turn", 0).key("then").index(0)),
        ),
        // In `else`.
        (
            vec![
                if_effect(vec![], vec![EffectDraft::EndTurn]),
                EffectDraft::EndTurn,
            ],
            in_if(effect_path("pass_turn", 0).key("else").index(0)),
        ),
        // Nested: an `if` in the `else` of an `if`, at index 2 of its `then`.
        (
            vec![
                if_effect(
                    vec![],
                    vec![if_effect(
                        vec![
                            if_effect(vec![], vec![]),
                            if_effect(vec![], vec![]),
                            EffectDraft::EndTurn,
                        ],
                        vec![],
                    )],
                ),
                EffectDraft::EndTurn,
            ],
            in_if(
                effect_path("pass_turn", 0)
                    .key("else")
                    .index(0)
                    .key("then")
                    .index(2),
            ),
        ),
        // An `if` that is the last top-level effect: being last does not excuse nesting.
        (
            vec![if_effect(vec![EffectDraft::EndTurn], vec![])],
            in_if(effect_path("pass_turn", 0).key("then").index(0)),
        ),
        // Depth first, `then` before `else`.
        (
            vec![
                if_effect(vec![EffectDraft::EndTurn], vec![EffectDraft::EndTurn]),
                EffectDraft::EndTurn,
            ],
            in_if(effect_path("pass_turn", 0).key("then").index(0)),
        ),
    ];
    for (effects, expected) in cases {
        let draft =
            small_ruleset_with_actions(vec![action_of("pass_turn", effects)], &["pass_turn"]);
        assert_eq!(error_of(draft), expected);
    }
}

#[test]
fn an_action_phase_without_an_action_that_ends_the_turn_is_rejected() {
    let no_ender = DefinitionError {
        path: phase_path("main"),
        kind: DefinitionErrorKind::NoTurnEndingAction,
    };

    // Every listed action lacks a top-level `end_turn`.
    let draft = small_ruleset_with_actions(
        vec![
            action_of("idle", vec![]),
            move_action("play", vec![move_card()]),
        ],
        &["idle", "play"],
    );
    assert_eq!(error_of(draft), no_ender);

    // An action that ends the Turn exists, but Main does not list it.
    let mut draft = small_ruleset_with_actions(
        vec![action_of("idle", vec![]), pass_turn_action()],
        &["idle"],
    );
    assert_eq!(error_of(draft.clone()), no_ender);

    // An empty list lists no ender either.
    draft.turn = Some(TurnDraft {
        phases: vec![action_phase("main", &[])],
    });
    assert_eq!(error_of(draft), no_ender);
}

#[test]
fn an_action_no_phase_lists_is_rejected() {
    // `idle` is declared, Main lists only `pass_turn`.
    let draft = small_ruleset_with_actions(
        vec![pass_turn_action(), action_of("idle", vec![])],
        &["pass_turn"],
    );
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: path().key("actions").id("idle"),
            kind: DefinitionErrorKind::UnlistedAction,
        }
    );

    // Without a `turn` no phase lists anything.
    let mut draft = small_ruleset_draft();
    draft.actions = vec![pass_turn_action()];
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: path().key("actions").id("pass_turn"),
            kind: DefinitionErrorKind::UnlistedAction,
        }
    );

    // No actions and no turn is still valid.
    assert!(RulesetDefinition::validate(small_ruleset_draft()).is_ok());
}

#[test]
fn an_action_ending_with_end_turn_loads() {
    let draft = small_ruleset_with_actions(
        vec![
            move_action("play", vec![move_card(), EffectDraft::EndTurn]),
            action_of(
                "pass_turn",
                vec![if_effect(vec![], vec![]), EffectDraft::EndTurn],
            ),
        ],
        &["play", "pass_turn"],
    );
    let definition = RulesetDefinition::validate(draft).expect("end_turn is last and top-level");
    assert_eq!(definition.actions().len(), 2);
    for action in definition.actions() {
        assert_eq!(action.effects().last(), Some(&Effect::EndTurn));
    }
}

#[test]
fn turn_cycle_errors_are_reported_in_validation_order() {
    let ghost = EffectDraft::Move {
        card: RefDraft("ghost".to_string()),
        to: "field".to_string(),
        face: None,
    };
    // `broken` misplaces `end_turn` twice (in an `if`, then not last) and has a dangling ref in its
    // last effect; `idle` is the only action Main lists and ends no Turn; `broken` is unlisted.
    let mut draft = small_ruleset_with_actions(
        vec![
            action_of(
                "broken",
                vec![
                    if_effect(vec![EffectDraft::EndTurn], vec![]),
                    EffectDraft::EndTurn,
                    ghost,
                ],
            ),
            action_of("idle", vec![]),
        ],
        &["idle"],
    );

    // The effects of an action are all checked before the placement of its `end_turn`.
    assert_eq!(
        error_of(draft.clone()),
        DefinitionError {
            path: effect_path("broken", 2).key("move").key("card"),
            kind: dangling(ReferenceTarget::Param, "ghost"),
        }
    );

    // Then the first misplaced `end_turn` in document order: the one in the `if`.
    draft.actions[0].effects[2] = if_effect(vec![], vec![]);
    assert_eq!(
        error_of(draft.clone()),
        DefinitionError {
            path: effect_path("broken", 0).key("then").index(0),
            kind: DefinitionErrorKind::EndTurnInIfEffect,
        }
    );

    // Then the one that is not last.
    draft.actions[0].effects[0] = if_effect(vec![], vec![]);
    assert_eq!(
        error_of(draft.clone()),
        DefinitionError {
            path: effect_path("broken", 1),
            kind: DefinitionErrorKind::EndTurnNotLast,
        }
    );

    // Then the phase that cannot be left.
    draft.actions[0].effects.remove(1);
    assert_eq!(
        error_of(draft.clone()),
        DefinitionError {
            path: phase_path("main"),
            kind: DefinitionErrorKind::NoTurnEndingAction,
        }
    );

    // Then the action no phase lists.
    draft.actions[1].effects = vec![EffectDraft::EndTurn];
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: path().key("actions").id("broken"),
            kind: DefinitionErrorKind::UnlistedAction,
        }
    );

    // The check of an action phase comes before the check that there is one.
    let mut draft = small_ruleset_with_actions(
        vec![action_of("idle", vec![]), pass_turn_action()],
        &["idle"],
    );
    draft.turn = Some(TurnDraft {
        phases: vec![
            action_phase("main", &["idle"]),
            action_phase("second", &["pass_turn"]),
        ],
    });
    assert_eq!(
        error_of(draft),
        DefinitionError {
            path: phase_path("main"),
            kind: DefinitionErrorKind::NoTurnEndingAction,
        }
    );
}

// ---- the wire constructors (ticket #125, ADR-0055)

#[test]
fn an_identifier_parses_only_when_it_matches_the_identifier_grammar() {
    use tcg_engine::card_catalog::CardId;
    use tcg_engine::ruleset_definition::RulesetId;

    for bad in [
        "", "Play", "9a", "true", "false", "null", "a-b", "a b", "_a", "\u{e9}",
    ] {
        assert_eq!(ActionId::parse(bad), None, "{bad:?}");
        assert_eq!(RulesetId::parse(bad), None, "{bad:?}");
        assert_eq!(CardId::parse(bad), None, "{bad:?}");
    }
    for good in ["a", "a_1", "play_creature", "x9", "a__b", "truee"] {
        assert_eq!(ActionId::parse(good), Some(ActionId::new(good)), "{good:?}");
        assert_eq!(
            RulesetId::parse(good),
            Some(RulesetId::new(good)),
            "{good:?}"
        );
        assert_eq!(CardId::parse(good), Some(CardId::new(good)), "{good:?}");
    }
}

#[test]
fn a_ruleset_version_and_a_catalog_meta_are_built_from_their_parts() {
    use tcg_engine::card_catalog::CatalogMeta;
    use tcg_engine::ruleset_definition::{RulesetId, RulesetVersion};

    assert_eq!(RulesetVersion::new(7).get(), 7);
    assert_eq!(RulesetVersion::new(u32::MAX).get(), u32::MAX);
    let hash = ContentHash::from_bytes([9; 32]);
    let meta = CatalogMeta::new(RulesetId::new("small"), RulesetVersion::new(2), hash);
    assert_eq!(meta.ruleset(), &RulesetId::new("small"));
    assert_eq!(meta.ruleset_version().get(), 2);
    assert_eq!(meta.content_hash(), hash);
}

// ---- ticket [82]: Enums, Enum Set fields and the Shared Value of a Deck Input

fn enum_draft(id: &str, values: &[&str]) -> EnumDraft {
    EnumDraft {
        id: id.to_string(),
        values: values.iter().map(|value| value.to_string()).collect(),
    }
}

fn set_field(name: &str, of: &str) -> FieldDraft {
    FieldDraft {
        of: Some(of.to_string()),
        ..field(name, FieldTypeDraft::EnumSet)
    }
}

fn shares(field: &str, with: &str) -> Option<SharesDraft> {
    Some(SharesDraft {
        field: field.to_string(),
        with: with.to_string(),
    })
}

/// Enums `colour` and `shape`; card types `chief`, `unit` and `relic`; the input `main` of units
/// and relics, which shares `colours` with the later input `chief` of one chief.
fn traits_draft() -> RulesetDraft {
    let mut draft = draft_with_card_types(vec![
        card_type("chief", vec![set_field("colours", "colour")], vec![]),
        card_type(
            "unit",
            vec![
                set_field("colours", "colour"),
                field("power", FieldTypeDraft::Int),
                set_field("shapes", "shape"),
            ],
            vec![],
        ),
        card_type("relic", vec![set_field("colours", "colour")], vec![]),
    ]);
    draft.enums = vec![
        enum_draft("colour", &["red", "blue"]),
        enum_draft("shape", &["round", "flat"]),
    ];
    draft.zones = vec![
        zone("deck", Visibility::Hidden, true),
        zone("lead", Visibility::Public, false),
    ];
    let mut main = input("main", &["unit", "relic"], 4, None, "deck");
    main.shares = shares("colours", "chief");
    draft.inputs = vec![main, input("chief", &["chief"], 1, None, "lead")];
    draft
}

fn shares_path(input: &str, key: &'static str) -> DefinitionPath {
    path().key("inputs").id(input).key("shares").key(key)
}

fn dangling_error(target: ReferenceTarget, id: &str) -> DefinitionErrorKind {
    DefinitionErrorKind::DanglingReference {
        target,
        id: id.to_string(),
    }
}

fn duplicate(id: &str, first: DefinitionPath) -> DefinitionErrorKind {
    DefinitionErrorKind::DuplicateId {
        id: id.to_string(),
        first,
    }
}

fn invalid_id(id: &str) -> DefinitionErrorKind {
    DefinitionErrorKind::InvalidId { id: id.to_string() }
}

fn not_an_enum_set(name: &str) -> DefinitionErrorKind {
    DefinitionErrorKind::NotAnEnumSet {
        name: name.to_string(),
    }
}

fn inconsistent(name: &str, card_type: &str, other: &str) -> DefinitionErrorKind {
    DefinitionErrorKind::InconsistentReference {
        name: name.to_string(),
        card_type: card_type.to_string(),
        other: other.to_string(),
    }
}

#[track_caller]
fn assert_refused(draft: RulesetDraft, path: DefinitionPath, kind: DefinitionErrorKind) {
    assert_eq!(error_of(draft), DefinitionError { path, kind });
}

#[test]
fn an_enum_and_an_enum_set_field_are_kept_in_declared_order() {
    let definition = RulesetDefinition::validate(traits_draft()).expect("the draft is valid");

    let enums: Vec<(&EnumId, &[EnumValue])> = definition
        .enums()
        .iter()
        .map(|declared| (declared.id(), declared.values()))
        .collect();
    assert_eq!(
        enums,
        [
            (
                &EnumId::new("colour"),
                &[EnumValue::new("red"), EnumValue::new("blue")][..]
            ),
            (
                &EnumId::new("shape"),
                &[EnumValue::new("round"), EnumValue::new("flat")][..]
            ),
        ]
    );

    // The scalar fields hold no Enum Set.
    let unit = definition
        .card_type(&CardTypeId::new("unit"))
        .expect("unit is declared");
    let scalars: Vec<&str> = unit.fields().iter().map(|f| f.name().as_str()).collect();
    assert_eq!(scalars, ["power"]);
    let sets: Vec<(&str, &str)> = unit
        .enum_sets()
        .iter()
        .map(|set| (set.name().as_str(), set.of().as_str()))
        .collect();
    assert_eq!(sets, [("colours", "colour"), ("shapes", "shape")]);

    let [main, chief] = definition.deck_inputs() else {
        panic!("two inputs expected");
    };
    let shared = main.shares().expect("main shares a field");
    assert_eq!(shared.field(), &FieldName::new("colours"));
    assert_eq!(shared.with(), &DeckInputId::new("chief"));
    assert_eq!(chief.shares(), None);
}

#[test]
fn an_enum_is_refused_with_its_path() {
    let enums = || path().key("enums");
    let values = |id: &str| enums().id(id).key("values");
    let cases: Vec<(Vec<EnumDraft>, DefinitionPath, DefinitionErrorKind)> = vec![
        (
            vec![enum_draft("Colour", &["red"])],
            enums().index(0).key("id"),
            invalid_id("Colour"),
        ),
        (
            vec![
                enum_draft("colour", &["red"]),
                enum_draft("colour", &["blue"]),
            ],
            enums().index(1),
            duplicate("colour", enums().index(0)),
        ),
        (
            vec![enum_draft("colour", &[])],
            values("colour"),
            DefinitionErrorKind::EnumWithoutValues,
        ),
        (
            vec![enum_draft("colour", &["red", "Blue"])],
            values("colour").index(1),
            invalid_id("Blue"),
        ),
        (
            vec![enum_draft("colour", &["true"])],
            values("colour").index(0),
            invalid_id("true"),
        ),
        (
            vec![enum_draft("colour", &["red", "blue", "red"])],
            values("colour").index(2),
            duplicate("red", values("colour").index(0)),
        ),
    ];
    for (declared, at, kind) in cases {
        let mut draft = draft_with_card_types(vec![]);
        draft.enums = declared;
        assert_refused(draft, at, kind);
    }
}

#[test]
fn of_stands_on_an_enum_set_field_only_and_names_a_declared_enum() {
    let field_at = || path().key("card_types").id("c").key("fields").id("f");
    let with_of = |field_type: FieldTypeDraft, of: Option<&str>| FieldDraft {
        of: of.map(str::to_string),
        ..field("f", field_type)
    };
    let mut cases = vec![
        (
            with_of(FieldTypeDraft::EnumSet, None),
            field_at(),
            DefinitionErrorKind::EnumSetWithoutEnum,
        ),
        (
            with_of(FieldTypeDraft::EnumSet, Some("nope")),
            field_at().key("of"),
            dangling_error(ReferenceTarget::Enum, "nope"),
        ),
        (
            with_of(FieldTypeDraft::Enum, Some("colour")),
            field_at().key("type"),
            DefinitionErrorKind::UnsupportedFieldType {
                field_type: FieldTypeDraft::Enum,
            },
        ),
    ];
    for scalar in [
        FieldTypeDraft::Int,
        FieldTypeDraft::Bool,
        FieldTypeDraft::Text,
    ] {
        cases.push((
            with_of(scalar, Some("colour")),
            field_at().key("of"),
            DefinitionErrorKind::OfOutsideEnumSet,
        ));
    }
    for (declared, at, kind) in cases {
        let mut draft = draft_with_card_types(vec![card_type("c", vec![declared], vec![])]);
        draft.enums = vec![enum_draft("colour", &["red"])];
        assert_refused(draft, at, kind);
    }
}

#[test]
fn an_enum_set_field_takes_the_name_checks_of_a_field() {
    let fields = || path().key("card_types").id("c").key("fields");
    let cases = vec![
        (
            vec![set_field("Colours", "colour")],
            fields().index(0).key("name"),
            invalid_id("Colours"),
        ),
        (
            vec![set_field("face", "colour")],
            fields().index(0).key("name"),
            DefinitionErrorKind::ReservedName {
                name: "face".to_string(),
            },
        ),
        (
            vec![
                field("colours", FieldTypeDraft::Text),
                set_field("colours", "colour"),
            ],
            fields().index(1),
            duplicate("colours", fields().index(0)),
        ),
        (
            vec![
                set_field("colours", "colour"),
                set_field("colours", "colour"),
            ],
            fields().index(1),
            duplicate("colours", fields().index(0)),
        ),
    ];
    for (declared, at, kind) in cases {
        let mut draft = draft_with_card_types(vec![card_type("c", declared, vec![])]);
        draft.enums = vec![enum_draft("colour", &["red"])];
        assert_refused(draft, at, kind);
    }
}

/// Puts `declared` in the place of the Enum Set `colours` of the card type at `index` of
/// [`traits_draft`], or takes it away.
fn replace_colours(draft: &mut RulesetDraft, index: usize, declared: Option<FieldDraft>) {
    let fields = &mut draft.card_types[index].fields;
    fields.retain(|field| field.name != "colours");
    fields.extend(declared);
}

#[test]
fn shares_is_refused_with_its_path() {
    let field_at = || shares_path("main", "field");
    let with_at = || shares_path("main", "with");
    // `traits_draft`: 0 is `chief`, 1 is `unit`, 2 is `relic`; input 0 is `main`, 1 is `chief`.
    type Edit = fn(&mut RulesetDraft);
    let cases: Vec<(&str, Edit, DefinitionPath, DefinitionErrorKind)> = vec![
        (
            "an input that is not declared",
            |draft| draft.inputs[0].shares = shares("colours", "nobody"),
            with_at(),
            dangling_error(ReferenceTarget::DeckInput, "nobody"),
        ),
        (
            "the input itself",
            |draft| draft.inputs[0].shares = shares("colours", "main"),
            with_at(),
            DefinitionErrorKind::SharesWithItself,
        ),
        (
            "an input of two cards",
            |draft| draft.inputs[1].size = 2,
            with_at(),
            DefinitionErrorKind::SharesWithSeveralCards { size: 2 },
        ),
        (
            "a field no card type of the input has",
            |draft| draft.inputs[0].shares = shares("tribes", "chief"),
            field_at(),
            dangling_error(ReferenceTarget::FieldOrInstanceState, "tribes"),
        ),
        (
            "a field a second card type of the input lacks",
            |draft| draft.inputs[0].shares = shares("shapes", "chief"),
            field_at(),
            dangling_error(ReferenceTarget::FieldOrInstanceState, "shapes"),
        ),
        (
            "a scalar field of this input",
            |draft| draft.inputs[0].shares = shares("power", "chief"),
            field_at(),
            not_an_enum_set("power"),
        ),
        (
            "an instance state of this input",
            |draft| {
                let marked = InstanceStateDraft {
                    name: "marks".to_string(),
                    ..tapped()
                };
                draft.card_types[1].instance_state.push(marked);
                draft.inputs[0].shares = shares("marks", "chief");
            },
            field_at(),
            not_an_enum_set("marks"),
        ),
        (
            "`face`, which is no declared name",
            |draft| draft.inputs[0].shares = shares("face", "chief"),
            field_at(),
            dangling_error(ReferenceTarget::FieldOrInstanceState, "face"),
        ),
        (
            "another enum on a card type of this input",
            |draft| replace_colours(draft, 2, Some(set_field("colours", "shape"))),
            field_at(),
            inconsistent("colours", "unit", "relic"),
        ),
        (
            "a field the other input's card type lacks",
            |draft| replace_colours(draft, 0, None),
            field_at(),
            dangling_error(ReferenceTarget::FieldOrInstanceState, "colours"),
        ),
        (
            "a scalar field of the other input",
            |draft| replace_colours(draft, 0, Some(field("colours", FieldTypeDraft::Text))),
            field_at(),
            not_an_enum_set("colours"),
        ),
        (
            "another enum on the other input",
            |draft| replace_colours(draft, 0, Some(set_field("colours", "shape"))),
            field_at(),
            inconsistent("colours", "unit", "chief"),
        ),
    ];
    for (name, edit, at, kind) in cases {
        let mut draft = traits_draft();
        edit(&mut draft);
        assert_eq!(
            error_of(draft),
            DefinitionError { path: at, kind },
            "{name}"
        );
    }
}

#[test]
fn an_enum_set_is_not_a_value_an_initializer_or_a_setup_count() {
    // `from_field` of an instance state.
    let mut draft = draft_with_card_types(vec![card_type(
        "c",
        vec![set_field("colours", "colour")],
        vec![state(
            "s",
            FieldTypeDraft::Text,
            InitializerDraft::FromField("colours".to_string()),
        )],
    )]);
    draft.enums = vec![enum_draft("colour", &["red"])];
    assert_refused(
        draft,
        state_path("c", "s").key("init").key("from_field"),
        DefinitionErrorKind::FromFieldMissing {
            field: "colours".to_string(),
        },
    );

    // A Setup Count.
    let mut draft = traits_draft();
    draft.setup = vec![SetupStepDraft::Draw {
        player: "each".to_string(),
        from: "deck".to_string(),
        to: "lead".to_string(),
        count: SetupCountDraft::Field(RefDraft("chief.colours".to_string())),
    }];
    assert_refused(
        draft,
        path().key("setup").index(0).key("draw").key("count"),
        dangling_error(ReferenceTarget::FieldOrInstanceState, "colours"),
    );
}

// Guardrail #131 for the load checks of ticket [82]: each adjacent pair of the documented checks
// fails together and the earlier one is reported.
#[test]
fn each_adjacent_pair_of_enum_field_and_shares_checks_reports_the_earlier() {
    let enums = || path().key("enums");
    let values = |id: &str| enums().id(id).key("values");
    let field_of = |card_type: &str, name: &str| {
        path()
            .key("card_types")
            .id(card_type)
            .key("fields")
            .id(name)
    };
    type Edit = fn(&mut RulesetDraft);
    let cases: Vec<(&str, Edit, DefinitionPath, DefinitionErrorKind)> = vec![
        (
            "zones before enums",
            |draft| {
                draft.zones.push(zone("deck", Visibility::Hidden, true));
                draft.enums[0].values.clear();
            },
            path().key("zones").index(2),
            duplicate("deck", path().key("zones").index(0)),
        ),
        (
            "enum id before a duplicate of a later enum",
            |draft| {
                draft.enums[0].id = "Colour".to_string();
                draft.enums.push(enum_draft("shape", &["round"]));
            },
            enums().index(0).key("id"),
            invalid_id("Colour"),
        ),
        (
            "a duplicate enum before its empty values",
            |draft| draft.enums[1] = enum_draft("colour", &[]),
            enums().index(1),
            duplicate("colour", enums().index(0)),
        ),
        (
            "empty values before a later enum",
            |draft| {
                draft.enums[0].values.clear();
                draft.enums[1].id = "Shape".to_string();
            },
            values("colour"),
            DefinitionErrorKind::EnumWithoutValues,
        ),
        (
            "an enum id before its empty values",
            |draft| draft.enums[0] = enum_draft("Colour", &[]),
            enums().index(0).key("id"),
            invalid_id("Colour"),
        ),
        (
            "a value id before a later duplicate",
            |draft| draft.enums[0] = enum_draft("colour", &["Red", "blue", "blue"]),
            values("colour").index(0),
            invalid_id("Red"),
        ),
        (
            "a duplicate value before a later value id",
            |draft| draft.enums[0] = enum_draft("colour", &["red", "red", "Blue"]),
            values("colour").index(1),
            duplicate("red", values("colour").index(0)),
        ),
        (
            "enums before card types",
            |draft| {
                draft.enums[1].values.clear();
                draft.card_types[0].id = "Chief".to_string();
            },
            values("shape"),
            DefinitionErrorKind::EnumWithoutValues,
        ),
        (
            "a duplicate field before its type",
            |draft| {
                draft.card_types[0]
                    .fields
                    .push(field("colours", FieldTypeDraft::Enum));
            },
            path().key("card_types").id("chief").key("fields").index(1),
            duplicate(
                "colours",
                path().key("card_types").id("chief").key("fields").index(0),
            ),
        ),
        (
            "a field name's grammar before its type",
            |draft| draft.card_types[0].fields[0] = field("Colours", FieldTypeDraft::Enum),
            path()
                .key("card_types")
                .id("chief")
                .key("fields")
                .index(0)
                .key("name"),
            invalid_id("Colours"),
        ),
        (
            "a reserved field name before its type",
            |draft| draft.card_types[0].fields[0] = field("face", FieldTypeDraft::Enum),
            path()
                .key("card_types")
                .id("chief")
                .key("fields")
                .index(0)
                .key("name"),
            DefinitionErrorKind::ReservedName {
                name: "face".to_string(),
            },
        ),
        (
            "the type before `of`",
            |draft| draft.card_types[0].fields[0].field_type = FieldTypeDraft::Enum,
            field_of("chief", "colours").key("type"),
            DefinitionErrorKind::UnsupportedFieldType {
                field_type: FieldTypeDraft::Enum,
            },
        ),
        (
            "`of` out of place before a dangling enum",
            |draft| {
                draft.card_types[0].fields[0].field_type = FieldTypeDraft::Int;
                draft.card_types[0].fields[0].of = Some("nope".to_string());
            },
            field_of("chief", "colours").key("of"),
            DefinitionErrorKind::OfOutsideEnumSet,
        ),
        (
            "every input before any `shares`",
            |draft| {
                draft.inputs[0].shares = shares("colours", "nobody");
                draft.inputs[1].size = 0;
            },
            path().key("inputs").id("chief").key("size"),
            DefinitionErrorKind::InvalidDeckSize,
        ),
        (
            "`shares` before the setup",
            |draft| {
                draft.inputs[0].shares = shares("colours", "nobody");
                draft.setup = vec![SetupStepDraft::Shuffle {
                    player: "each".to_string(),
                    zone: "nowhere".to_string(),
                }];
            },
            shares_path("main", "with"),
            dangling_error(ReferenceTarget::DeckInput, "nobody"),
        ),
        (
            "itself before the size",
            |draft| {
                draft.inputs[0].shares = shares("colours", "main");
            },
            shares_path("main", "with"),
            DefinitionErrorKind::SharesWithItself,
        ),
        (
            "the size before the field",
            |draft| {
                draft.inputs[0].shares = shares("tribes", "chief");
                draft.inputs[1].size = 2;
            },
            shares_path("main", "with"),
            DefinitionErrorKind::SharesWithSeveralCards { size: 2 },
        ),
        (
            "`with` declared before the field",
            |draft| draft.inputs[0].shares = shares("tribes", "nobody"),
            shares_path("main", "with"),
            dangling_error(ReferenceTarget::DeckInput, "nobody"),
        ),
        (
            "itself before the field",
            |draft| draft.inputs[0].shares = shares("tribes", "main"),
            shares_path("main", "with"),
            DefinitionErrorKind::SharesWithItself,
        ),
        (
            "the `shares` of the inputs in declared order",
            |draft| {
                draft.inputs[0].shares = shares("tribes", "chief");
                draft.inputs[1].shares = shares("colours", "nobody");
            },
            shares_path("main", "field"),
            dangling_error(ReferenceTarget::FieldOrInstanceState, "tribes"),
        ),
        (
            "the card types of this input in order",
            |draft| {
                draft.card_types[1]
                    .fields
                    .push(field("hue", FieldTypeDraft::Int));
                draft.inputs[0].shares = shares("hue", "chief");
            },
            shares_path("main", "field"),
            not_an_enum_set("hue"),
        ),
        (
            "another enum of this input before the field the other lacks",
            |draft| {
                replace_colours(draft, 2, Some(set_field("colours", "shape")));
                replace_colours(draft, 0, None);
            },
            shares_path("main", "field"),
            inconsistent("colours", "unit", "relic"),
        ),
        (
            "the card types of the other input in order",
            |draft| {
                draft.card_types.push(card_type("boss", vec![], vec![]));
                replace_colours(draft, 0, Some(field("colours", FieldTypeDraft::Text)));
                draft.inputs[1].card_types = vec!["chief".to_string(), "boss".to_string()];
            },
            shares_path("main", "field"),
            not_an_enum_set("colours"),
        ),
        (
            "the card types of the other input in order, reversed",
            |draft| {
                draft.card_types.push(card_type("boss", vec![], vec![]));
                replace_colours(draft, 0, Some(field("colours", FieldTypeDraft::Text)));
                draft.inputs[1].card_types = vec!["boss".to_string(), "chief".to_string()];
            },
            shares_path("main", "field"),
            dangling_error(ReferenceTarget::FieldOrInstanceState, "colours"),
        ),
        (
            "this input before the other",
            |draft| {
                replace_colours(draft, 2, None);
                replace_colours(draft, 0, Some(field("colours", FieldTypeDraft::Text)));
            },
            shares_path("main", "field"),
            dangling_error(ReferenceTarget::FieldOrInstanceState, "colours"),
        ),
    ];
    for (name, edit, at, kind) in cases {
        let mut draft = traits_draft();
        edit(&mut draft);
        assert_eq!(
            error_of(draft),
            DefinitionError { path: at, kind },
            "{name}"
        );
    }
}
