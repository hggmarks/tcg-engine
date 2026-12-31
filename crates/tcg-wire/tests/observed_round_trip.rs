//! Acceptance tests for ticket #126 (ADR-0056), the writing half: an Observed Step and an Observed
//! Action are Wire Format documents, written in one canonical layout and read back as equal
//! values. Every Observed Event variant, an Observed GameState with Concealed Cards and an
//! Observed Action of each shape round-trip; the signed 64-bit rule, the absent value and the
//! fieldless enums have their pinned text. These tests need no ruleset. The errors are in
//! `observed_errors.rs`; the golden files, `translate_action` and the engine's own Observed Steps
//! are in `crates/tcg-loader/tests/golden_observed_steps.rs`. Ticket [75] (#194, ADR-0086) adds the
//! Lasting Effects: their two Observed Events and the member `lasting_effects` of an Observed
//! GameState, written last and only when there is one.

#[path = "common/observed_vocabulary.rs"]
mod vocabulary;

use tcg_engine::card_catalog::CardId;
use tcg_engine::declarative::{
    ActiveChange, ConcealedCard, DecisionKind, Loss, LossReason, ObservedAction, ObservedAnswer,
    ObservedArgument, ObservedBoundCard, ObservedCard, ObservedEvent, ObservedGameState,
    ObservedGameStateParts, ObservedLastingEffect, ObservedPendingDecision, ObservedStackItem,
    ObservedStackSource, ObservedStep, ObservedZone, TakenAction, TakenArgument, TerminalOutcome,
    Viewer, VisibleCard,
};
use tcg_engine::player::{PlayerId, PlayerOrder};
use tcg_engine::ruleset_definition::{
    ActionId, CardTypeId, DurationId, Face, FieldName, FieldValue, MomentId, ParamName, PhaseId,
    PlayerStateId, ProhibitionId, StateName, WinConditionId, ZoneId,
};
use tcg_engine::turn::TurnNumber;
use tcg_wire::{
    read_observed_action, read_observed_step, write_observed_action, write_observed_step,
};

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn h(handle: u32) -> ObservedCard {
    ObservedCard(handle)
}

fn z(id: &str) -> ZoneId {
    ZoneId::new(id)
}

fn int(value: i64) -> FieldValue {
    FieldValue::Int(value)
}

fn viewer(seat: u32) -> Viewer {
    Viewer::Player(p(seat))
}

fn order(seats: &[u32]) -> PlayerOrder {
    PlayerOrder::new(seats.iter().copied().map(PlayerId).collect()).expect("a Player Order")
}

fn counters(value: i64) -> Vec<(StateName, FieldValue)> {
    vec![(StateName::new("counters"), int(value))]
}

/// The Observed GameState of a Game that has only begun: nothing in it is present.
fn opening_state(who: u32) -> ObservedGameState {
    ObservedGameState::from_parts(ObservedGameStateParts {
        viewer: viewer(who),
        player_order: order(&[0, 1]),
        active_player: p(0),
        turn_number: None,
        phase: None,
        outcome: None,
        pending: None,
        stack: Vec::new(),
        player_state: vec![
            (p(0), vec![(PlayerStateId::new("life_points"), int(8000))]),
            (p(1), vec![(PlayerStateId::new("life_points"), int(8000))]),
        ],
        zones: vec![
            (
                p(0),
                vec![
                    ObservedZone::seen(z("hand"), vec![h(0), h(1)]),
                    ObservedZone::unseen(z("deck"), 38),
                ],
            ),
            (
                p(1),
                vec![
                    ObservedZone::unseen(z("hand"), 5),
                    ObservedZone::unseen(z("deck"), 35),
                ],
            ),
        ],
        cards: vec![
            VisibleCard::new(h(0), p(0), CardId::new("ember_wisp"), counters(0), Face::Up),
            VisibleCard::new(h(1), p(0), CardId::new("tide_mage"), counters(0), Face::Up),
        ],
        concealed: Vec::new(),
        lasting_effects: Vec::new(),
    })
}

/// One Lasting Effect of each kind: a modifier and a prohibition.
fn lasting_effects() -> Vec<ObservedLastingEffect> {
    vec![
        ObservedLastingEffect {
            card: h(1),
            controller: p(0),
            duration: DurationId::new("turn"),
            change: ActiveChange::Modify {
                field: FieldName::new("power"),
                amount: i64::MIN,
            },
            turn: TurnNumber::new(3).expect("a Turn Number"),
        },
        ObservedLastingEffect {
            card: h(3),
            controller: p(1),
            duration: DurationId::new("opponents_next_turn"),
            change: ActiveChange::Prohibit {
                prohibition: ProhibitionId::new("attack"),
            },
            turn: TurnNumber::new(u32::MAX).expect("a Turn Number"),
        },
    ]
}

fn stack_items() -> Vec<ObservedStackItem> {
    vec![
        ObservedStackItem {
            controller: p(1),
            source: ObservedStackSource::Action(ActionId::new("attack")),
            bound: vec![
                ObservedBoundCard {
                    param: ParamName::new("attacker"),
                    zone: z("field"),
                    card: Some(h(2)),
                },
                ObservedBoundCard {
                    param: ParamName::new("target"),
                    zone: z("field"),
                    card: Some(h(3)),
                },
            ],
        },
        // An ability whose card has left, and a bound card that has left: both are absent.
        ObservedStackItem {
            controller: p(0),
            source: ObservedStackSource::Ability {
                card: None,
                ability: 0,
            },
            bound: vec![ObservedBoundCard {
                param: ParamName::new("target"),
                zone: z("field"),
                card: None,
            }],
        },
        ObservedStackItem {
            controller: p(0),
            source: ObservedStackSource::Ability {
                card: Some(h(2)),
                ability: 3,
            },
            bound: Vec::new(),
        },
    ]
}

/// A Game in progress as the Player 0 sees it: seen and unseen zones, a Visible Card face-down, a
/// Concealed Card of Player 1, a pending decision and a Stack.
fn mid_game_state() -> ObservedGameState {
    ObservedGameState::from_parts(ObservedGameStateParts {
        viewer: viewer(0),
        player_order: order(&[0, 1]),
        active_player: p(1),
        turn_number: TurnNumber::new(3),
        phase: Some(PhaseId::new("battle")),
        outcome: None,
        pending: Some(ObservedPendingDecision {
            decider: p(0),
            kind: DecisionKind::Option,
        }),
        stack: stack_items(),
        player_state: vec![
            (
                p(0),
                vec![
                    (PlayerStateId::new("life_points"), int(i64::MIN)),
                    (PlayerStateId::new("shielded"), FieldValue::Bool(true)),
                    (
                        PlayerStateId::new("note"),
                        FieldValue::Text("a \"quoted\" note".to_string()),
                    ),
                ],
            ),
            (p(1), vec![(PlayerStateId::new("life_points"), int(-250))]),
        ],
        zones: vec![
            (
                p(0),
                vec![
                    ObservedZone::seen(z("hand"), vec![h(0)]),
                    ObservedZone::seen(z("field"), vec![h(1), h(2)]),
                    ObservedZone::seen(z("graveyard"), Vec::new()),
                    ObservedZone::unseen(z("deck"), 36),
                ],
            ),
            (
                p(1),
                vec![
                    ObservedZone::unseen(z("hand"), 5),
                    ObservedZone::seen(z("field"), vec![h(3)]),
                    ObservedZone::seen(z("graveyard"), Vec::new()),
                    ObservedZone::unseen(z("deck"), u32::MAX),
                ],
            ),
        ],
        cards: vec![
            VisibleCard::new(h(0), p(0), CardId::new("ember_wisp"), counters(2), Face::Up),
            VisibleCard::new(
                h(1),
                p(0),
                CardId::new("tide_mage"),
                counters(0),
                Face::Down,
            ),
            VisibleCard::new(
                h(2),
                p(0),
                CardId::new("ashen_minotaur"),
                Vec::new(),
                Face::Up,
            ),
        ],
        concealed: vec![ConcealedCard::new(
            h(3),
            p(1),
            CardTypeId::new("monster"),
            counters(i64::MAX),
        )],
        lasting_effects: Vec::new(),
    })
}

/// The Game over: Player 1 lost, so Player 0 won (a winner is not written).
fn ended_state() -> ObservedGameState {
    let losses = vec![Loss {
        player: p(1),
        reason: LossReason::WinCondition(WinConditionId::new("life_points_zero")),
    }];
    let outcome = TerminalOutcome::of(&order(&[0, 1]), &losses).expect("a Terminal Outcome");
    let mut parts = mid_game_state().to_parts();
    parts.outcome = Some(outcome);
    parts.pending = None;
    parts.stack = Vec::new();
    ObservedGameState::from_parts(parts)
}

fn step_of(state: ObservedGameState, events: Vec<ObservedEvent>) -> ObservedStep {
    ObservedStep {
        viewer: state.viewer(),
        events,
        taken: None,
        state,
        derived_reads: Vec::new(),
        legal_actions: Vec::new(),
    }
}

/// The document of `step` reads back as an equal value and writes back the same bytes.
fn assert_round_trips(step: &ObservedStep) -> String {
    let text = write_observed_step(step);
    let read = read_observed_step(&text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    assert_eq!(&read, step, "{text}");
    assert_eq!(write_observed_step(&read), text, "written back");
    vocabulary::assert_in_vocabulary(&text, "the written document");
    text
}

// ---- every Observed Event variant

/// The index and the `kind` of an Observed Event's variant. The match has no `_`: a new variant
/// does not compile until it is listed here, and then `every_observed_event` must hold one.
fn variant(event: &ObservedEvent) -> (usize, &'static str) {
    match event {
        ObservedEvent::CardCreated { .. } => (0, "card_created"),
        ObservedEvent::UnseenCardCreated { .. } => (1, "unseen_card_created"),
        ObservedEvent::CardMoved { .. } => (2, "card_moved"),
        ObservedEvent::CardMovedIntoSight { .. } => (3, "card_moved_into_sight"),
        ObservedEvent::CardMovedOutOfSight { .. } => (4, "card_moved_out_of_sight"),
        ObservedEvent::UnseenCardMoved { .. } => (5, "unseen_card_moved"),
        ObservedEvent::CardMovedFaceDown { .. } => (6, "card_moved_face_down"),
        ObservedEvent::CardMovedFaceDownIntoSight { .. } => (7, "card_moved_face_down_into_sight"),
        ObservedEvent::ConcealedCardMovedIntoSight { .. } => (8, "concealed_card_moved_into_sight"),
        ObservedEvent::CardMovedFaceDownConcealed { .. } => (9, "card_moved_face_down_concealed"),
        ObservedEvent::CardTurned { .. } => (10, "card_turned"),
        ObservedEvent::CardTurnedConcealed { .. } => (11, "card_turned_concealed"),
        ObservedEvent::ConcealedCardTurnedFaceUp { .. } => (12, "concealed_card_turned_face_up"),
        ObservedEvent::ConcealedCardMovedFaceUp { .. } => (13, "concealed_card_moved_face_up"),
        ObservedEvent::ZoneShuffled { .. } => (14, "zone_shuffled"),
        ObservedEvent::UnseenZoneShuffled { .. } => (15, "unseen_zone_shuffled"),
        ObservedEvent::CardStateChanged { .. } => (16, "card_state_changed"),
        ObservedEvent::PlayerStateChanged { .. } => (17, "player_state_changed"),
        ObservedEvent::TurnBegan { .. } => (18, "turn_began"),
        ObservedEvent::PhaseBegan { .. } => (19, "phase_began"),
        ObservedEvent::DrawFromEmptyZone { .. } => (20, "draw_from_empty_zone"),
        ObservedEvent::GameEnded { .. } => (21, "game_ended"),
        ObservedEvent::DecisionPending { .. } => (22, "decision_pending"),
        ObservedEvent::DecisionAnswered { .. } => (23, "decision_answered"),
        ObservedEvent::ItemPushed { .. } => (24, "item_pushed"),
        ObservedEvent::ItemResolved { .. } => (25, "item_resolved"),
        ObservedEvent::ItemFizzled { .. } => (26, "item_fizzled"),
        ObservedEvent::OpeningItemRebound { .. } => (27, "opening_item_rebound"),
        ObservedEvent::LastingEffectBegan { .. } => (28, "lasting_effect_began"),
        ObservedEvent::LastingEffectEnded { .. } => (29, "lasting_effect_ended"),
        ObservedEvent::MomentReached { .. } => (30, "moment_reached"),
    }
}

/// How many variants `ObservedEvent` has: the largest index of `variant`, plus one.
const VARIANTS: usize = 31;

/// A text that needs escaping: quotes, a backslash, a line break, a tab, a control character and
/// characters beyond ASCII.
const AWKWARD_TEXT: &str = "say \"hi\" \\ back\nnew\tline \u{1} \u{1f} é日本🙂";

/// One value of every variant, in the order of `variant`.
fn every_observed_event() -> Vec<ObservedEvent> {
    let item = || stack_items().remove(0);
    vec![
        ObservedEvent::CardCreated {
            card: h(0),
            owner: p(0),
            definition: CardId::new("ember_wisp"),
            zone: z("hand"),
            state: vec![
                (StateName::new("counters"), int(0)),
                (StateName::new("shielded"), FieldValue::Bool(true)),
                (
                    StateName::new("note"),
                    FieldValue::Text(AWKWARD_TEXT.to_string()),
                ),
            ],
        },
        ObservedEvent::UnseenCardCreated {
            owner: p(1),
            zone: z("deck"),
        },
        ObservedEvent::CardMoved {
            card: h(1),
            player: p(0),
            from: z("hand"),
            to: z("field"),
        },
        ObservedEvent::CardMovedIntoSight {
            card: h(2),
            player: p(1),
            from: z("deck"),
            to: z("hand"),
            definition: CardId::new("tide_mage"),
            state: counters(i64::MIN),
        },
        ObservedEvent::CardMovedOutOfSight {
            card: h(2),
            player: p(1),
            from: z("hand"),
            to: z("deck"),
        },
        ObservedEvent::UnseenCardMoved {
            player: p(1),
            from: z("deck"),
            to: z("hand"),
        },
        ObservedEvent::CardMovedFaceDown {
            card: h(3),
            player: p(0),
            from: z("hand"),
            to: z("field"),
        },
        ObservedEvent::CardMovedFaceDownIntoSight {
            card: h(4),
            player: p(0),
            from: z("deck"),
            to: z("field"),
            definition: CardId::new("burrow_mole"),
            state: counters(i64::MAX),
        },
        ObservedEvent::ConcealedCardMovedIntoSight {
            card: h(5),
            player: p(1),
            from: z("hand"),
            to: z("field"),
            card_type: CardTypeId::new("monster"),
            state: counters(-1),
        },
        ObservedEvent::CardMovedFaceDownConcealed {
            card: h(5),
            player: p(1),
            from: z("hand"),
            to: z("field"),
            card_type: CardTypeId::new("monster"),
        },
        ObservedEvent::CardTurned {
            card: h(3),
            face: Face::Down,
        },
        ObservedEvent::CardTurnedConcealed {
            card: h(3),
            card_type: CardTypeId::new("monster"),
        },
        ObservedEvent::ConcealedCardTurnedFaceUp {
            card: h(5),
            definition: CardId::new("lantern_seer"),
        },
        ObservedEvent::ConcealedCardMovedFaceUp {
            card: h(5),
            player: p(1),
            from: z("field"),
            to: z("graveyard"),
            definition: CardId::new("lantern_seer"),
        },
        ObservedEvent::ZoneShuffled {
            player: p(0),
            zone: z("deck"),
            order: vec![h(3), h(0), h(2)],
        },
        ObservedEvent::UnseenZoneShuffled {
            player: p(1),
            zone: z("deck"),
        },
        ObservedEvent::CardStateChanged {
            card: h(0),
            state: StateName::new("note"),
            value: FieldValue::Text(AWKWARD_TEXT.to_string()),
        },
        ObservedEvent::PlayerStateChanged {
            player: p(1),
            state: PlayerStateId::new("life_points"),
            value: int(-2000),
        },
        ObservedEvent::TurnBegan {
            player: p(1),
            turn: TurnNumber::new(2).expect("a Turn Number"),
        },
        ObservedEvent::PhaseBegan {
            phase: PhaseId::new("main"),
        },
        ObservedEvent::DrawFromEmptyZone {
            player: p(0),
            zone: z("deck"),
        },
        ObservedEvent::GameEnded {
            losses: vec![
                Loss {
                    player: p(0),
                    reason: LossReason::WinCondition(WinConditionId::new("deck_out")),
                },
                Loss {
                    player: p(1),
                    reason: LossReason::WinCondition(WinConditionId::new("life_points_zero")),
                },
            ],
        },
        ObservedEvent::DecisionPending {
            decider: p(0),
            kind: DecisionKind::Card,
        },
        ObservedEvent::DecisionAnswered {
            player: p(0),
            answer: ObservedAnswer::Card(TakenArgument::Card(h(7))),
        },
        ObservedEvent::ItemPushed { item: item() },
        ObservedEvent::ItemResolved { item: item() },
        ObservedEvent::ItemFizzled {
            item: stack_items().remove(1),
        },
        // The Opening Item's `target` was replaced by the blocker, in the field (ADR-0074).
        ObservedEvent::OpeningItemRebound {
            param: ParamName::new("target"),
            card: h(4),
            zone: z("field"),
        },
        ObservedEvent::LastingEffectBegan {
            effect: lasting_effects().remove(0),
        },
        ObservedEvent::LastingEffectEnded {
            effect: lasting_effects().remove(1),
        },
        ObservedEvent::MomentReached {
            player: p(0),
            moment: MomentId::new("turn_start"),
        },
    ]
}

/// More values of the variants that have a choice inside: every `FieldValue`, both Faces, both
/// kinds of decision, every answer, a Turn Number at its largest, and the empty lists.
fn more_observed_events() -> Vec<ObservedEvent> {
    let changed = |value: FieldValue| ObservedEvent::CardStateChanged {
        card: h(u32::MAX),
        state: StateName::new("counters"),
        value,
    };
    vec![
        changed(int(i64::MIN)),
        changed(int(i64::MAX)),
        changed(int(-1)),
        changed(int(0)),
        changed(int(9_007_199_254_740_993)),
        changed(FieldValue::Bool(true)),
        changed(FieldValue::Bool(false)),
        changed(FieldValue::Text(String::new())),
        changed(FieldValue::Text(AWKWARD_TEXT.to_string())),
        ObservedEvent::CardTurned {
            card: h(0),
            face: Face::Up,
        },
        ObservedEvent::CardCreated {
            card: h(0),
            owner: p(u32::MAX),
            definition: CardId::new("ember_wisp"),
            zone: z("hand"),
            state: Vec::new(),
        },
        ObservedEvent::ZoneShuffled {
            player: p(0),
            zone: z("deck"),
            order: Vec::new(),
        },
        ObservedEvent::TurnBegan {
            player: p(0),
            turn: TurnNumber::new(u32::MAX).expect("a Turn Number"),
        },
        ObservedEvent::GameEnded { losses: Vec::new() },
        ObservedEvent::DecisionPending {
            decider: p(1),
            kind: DecisionKind::Option,
        },
        ObservedEvent::DecisionAnswered {
            player: p(1),
            answer: ObservedAnswer::Option(2),
        },
        ObservedEvent::DecisionAnswered {
            player: p(1),
            answer: ObservedAnswer::Card(TakenArgument::HiddenCard),
        },
        ObservedEvent::ItemResolved {
            item: stack_items().remove(2),
        },
        ObservedEvent::GameEnded {
            losses: vec![Loss {
                player: p(1),
                reason: LossReason::Conceded,
            }],
        },
        ObservedEvent::DecisionPending {
            decider: p(0),
            kind: DecisionKind::Redraw,
        },
        ObservedEvent::DecisionAnswered {
            player: p(0),
            answer: ObservedAnswer::Redraw(true),
        },
        ObservedEvent::DecisionAnswered {
            player: p(1),
            answer: ObservedAnswer::Redraw(false),
        },
    ]
}

#[test]
fn every_observed_event_round_trips() {
    let events = every_observed_event();

    // One value per variant, no variant twice, none missing.
    let mut indexes: Vec<usize> = events.iter().map(|event| variant(event).0).collect();
    let expected: Vec<usize> = (0..VARIANTS).collect();
    assert_eq!(indexes, expected, "one value per variant, in order");
    indexes.dedup();
    assert_eq!(indexes.len(), VARIANTS);

    // Each one alone: equal value, same bytes, and its `kind` is the snake_case of its variant.
    for event in events.iter().chain(&more_observed_events()) {
        let text = assert_round_trips(&step_of(opening_state(0), vec![event.clone()]));
        let kind = variant(event).1;
        assert!(
            text.contains(&format!("      \"kind\": \"{kind}\",\n"))
                || text.contains(&format!("      \"kind\": \"{kind}\"\n")),
            "the event is tagged `{kind}`:\n{text}"
        );
    }

    // All of them in one document, in order, and the values with a choice in another.
    assert_round_trips(&step_of(opening_state(0), events));
    assert_round_trips(&step_of(opening_state(1), more_observed_events()));
}

#[test]
fn an_int_is_a_decimal_string_and_a_bool_and_a_text_are_themselves() {
    let event = |value: FieldValue| ObservedEvent::PlayerStateChanged {
        player: p(0),
        state: PlayerStateId::new("life_points"),
        value,
    };
    let text_of =
        |value: FieldValue| write_observed_step(&step_of(opening_state(0), vec![event(value)]));
    let value_lines = |text: &str| -> Vec<String> {
        // The two lines of the value: its `kind` and its `value`.
        let lines: Vec<&str> = text.lines().collect();
        let at = lines
            .iter()
            .position(|line| line.trim() == "\"value\": {")
            .expect("the value is an object");
        vec![
            lines[at + 1].trim().to_string(),
            lines[at + 2].trim().to_string(),
        ]
    };
    for (value, kind, written) in [
        (int(i64::MIN), "\"int\"", "\"-9223372036854775808\""),
        (int(i64::MAX), "\"int\"", "\"9223372036854775807\""),
        (int(-1), "\"int\"", "\"-1\""),
        (int(0), "\"int\"", "\"0\""),
        (FieldValue::Bool(true), "\"bool\"", "true"),
        (FieldValue::Bool(false), "\"bool\"", "false"),
        (
            FieldValue::Text("a\nb".to_string()),
            "\"text\"",
            "\"a\\nb\"",
        ),
    ] {
        assert_eq!(
            value_lines(&text_of(value)),
            vec![
                format!("\"kind\": {kind},"),
                format!("\"value\": {written}")
            ]
        );
    }
}

// ---- the Observed GameState

#[test]
fn an_observed_game_state_with_a_concealed_card_round_trips() {
    let mid_game = mid_game_state();
    // The state is as the brief says: seen and unseen zones, a Concealed Card, a pending decision,
    // a stack with an ability whose card has left and a bound card that has left.
    assert_eq!(mid_game.concealed_cards().len(), 1);
    assert!(mid_game.pending_decision().is_some());
    assert!(mid_game.zones(p(0)).expect("zones")[0].cards().is_some());
    assert!(mid_game.zones(p(0)).expect("zones")[3].cards().is_none());

    let text = assert_round_trips(&step_of(mid_game.clone(), Vec::new()));
    // A Concealed Card has no Card Definition and no face on the wire, and the unseen zone no cards.
    assert!(text.contains("\"card_type\": \"monster\""));
    assert!(text.contains("\"count\": 4294967295"));
    // An absent value is `null`: the ability's card and the bound card that left.
    assert!(text.contains("\"card\": null"));

    // The null variants: no Turn, no phase, no outcome, nothing pending, an empty Stack.
    let opening = step_of(opening_state(1), Vec::new());
    let text = assert_round_trips(&opening);
    for field in ["turn_number", "phase", "outcome", "pending"] {
        assert!(text.contains(&format!("\"{field}\": null,")), "{field}");
    }

    // A Terminal Outcome: the losses are written, the winners are recomputed from the Player order.
    let ended = ended_state();
    let text = assert_round_trips(&step_of(ended.clone(), Vec::new()));
    assert!(text.contains("\"reason\": \"life_points_zero\""));
    assert!(!text.contains("winners"));
    let read = read_observed_step(&text).expect("reads").state;
    assert_eq!(
        read.outcome().expect("an outcome").winners(),
        [p(0)].as_slice()
    );
    assert_eq!(read, ended);

    // Parts in, parts out.
    for state in [mid_game, opening.state, ended] {
        assert_eq!(ObservedGameState::from_parts(state.to_parts()), state);
    }
}

#[test]
fn the_viewer_of_the_state_is_the_viewer_of_the_step() {
    // The Observed GameState inside an Observed Step is not written with a viewer of its own: the
    // reader takes it from the step's `viewer`.
    let step = step_of(opening_state(1), Vec::new());
    let text = assert_round_trips(&step);
    assert_eq!(text.matches("\"viewer\"").count(), 1);
    assert_eq!(
        read_observed_step(&text).expect("reads").state.viewer(),
        viewer(1)
    );
}

// ---- Lasting Effects

#[test]
fn an_observed_game_state_with_lasting_effects_round_trips() {
    let mut parts = mid_game_state().to_parts();
    parts.lasting_effects = lasting_effects();
    let state = ObservedGameState::from_parts(parts);
    assert_eq!(state.lasting_effects(), lasting_effects());

    let text = assert_round_trips(&step_of(state, Vec::new()));
    for written in [
        "\"lasting_effects\": [",
        "\"duration\": \"opponents_next_turn\"",
        "\"kind\": \"modify\"",
        "\"field\": \"power\"",
        "\"amount\": \"-9223372036854775808\"",
        "\"kind\": \"prohibit\"",
        "\"prohibition\": \"attack\"",
    ] {
        assert!(text.contains(written), "{written}:\n{text}");
    }
    // The member is the last one of the Observed GameState.
    let at = |key: &str| text.find(&format!("\"{key}\"")).expect(key);
    assert!(at("cards") < at("lasting_effects"));
    assert!(at("concealed") < at("lasting_effects"));
}

#[test]
fn a_state_without_lasting_effects_is_written_as_before() {
    let step = step_of(mid_game_state(), Vec::new());
    let text = assert_round_trips(&step);
    assert!(
        !text.contains("lasting"),
        "no member when there is none:\n{text}"
    );
    let read = read_observed_step(&text).expect("reads").state;
    assert!(read.lasting_effects().is_empty());
}

// ---- the Observed Step

#[test]
fn an_observed_step_is_written_in_the_canonical_layout() {
    let state = ObservedGameState::from_parts(ObservedGameStateParts {
        viewer: viewer(0),
        player_order: order(&[0]),
        active_player: p(0),
        turn_number: None,
        phase: Some(PhaseId::new("main")),
        outcome: None,
        pending: None,
        stack: Vec::new(),
        player_state: vec![(p(0), vec![(PlayerStateId::new("life_points"), int(8000))])],
        zones: vec![(
            p(0),
            vec![
                ObservedZone::seen(z("hand"), vec![h(0)]),
                ObservedZone::unseen(z("deck"), 2),
            ],
        )],
        cards: vec![VisibleCard::new(
            h(0),
            p(0),
            CardId::new("ember_wisp"),
            Vec::new(),
            Face::Up,
        )],
        concealed: Vec::new(),
        lasting_effects: Vec::new(),
    });
    let step = ObservedStep {
        viewer: viewer(0),
        events: vec![ObservedEvent::PhaseBegan {
            phase: PhaseId::new("main"),
        }],
        taken: Some(TakenAction::Pass { player: p(0) }),
        state,
        derived_reads: vec![(h(0), FieldName::new("atk"), 1500)],
        legal_actions: vec![ObservedAction::Pass { player: p(0) }],
    };
    assert_eq!(
        write_observed_step(&step),
        r#"{
  "format_version": 1,
  "viewer": {
    "kind": "player",
    "player": 0
  },
  "events": [
    {
      "kind": "phase_began",
      "phase": "main"
    }
  ],
  "taken": {
    "kind": "pass",
    "player": 0
  },
  "state": {
    "players": [
      0
    ],
    "active_player": 0,
    "turn_number": null,
    "phase": "main",
    "outcome": null,
    "pending": null,
    "stack": [],
    "player_state": [
      {
        "player": 0,
        "states": [
          {
            "state": "life_points",
            "value": {
              "kind": "int",
              "value": "8000"
            }
          }
        ]
      }
    ],
    "zones": [
      {
        "player": 0,
        "zones": [
          {
            "kind": "seen",
            "zone": "hand",
            "cards": [
              0
            ]
          },
          {
            "kind": "unseen",
            "zone": "deck",
            "count": 2
          }
        ]
      }
    ],
    "cards": [
      {
        "card": 0,
        "owner": 0,
        "definition": "ember_wisp",
        "state": [],
        "face": "up"
      }
    ],
    "concealed": []
  },
  "derived_reads": [
    {
      "card": 0,
      "field": "atk",
      "value": "1500"
    }
  ],
  "legal_actions": [
    {
      "kind": "pass",
      "player": 0
    }
  ]
}
"#
    );
    assert_round_trips(&step);
}

#[test]
fn the_taken_action_and_the_derived_reads_round_trip_in_every_shape() {
    let takens = vec![
        None,
        Some(TakenAction::Declared {
            player: p(0),
            action: ActionId::new("attack"),
            arguments: vec![TakenArgument::Card(h(4)), TakenArgument::HiddenCard],
        }),
        Some(TakenAction::Declared {
            player: p(1),
            action: ActionId::new("end_turn"),
            arguments: Vec::new(),
        }),
        Some(TakenAction::Answer {
            player: p(0),
            answer: ObservedAnswer::Option(1),
        }),
        Some(TakenAction::Answer {
            player: p(0),
            answer: ObservedAnswer::Card(TakenArgument::Card(h(2))),
        }),
        Some(TakenAction::Answer {
            player: p(0),
            answer: ObservedAnswer::Card(TakenArgument::HiddenCard),
        }),
        Some(TakenAction::Pass { player: p(1) }),
        Some(TakenAction::Answer {
            player: p(0),
            answer: ObservedAnswer::Redraw(true),
        }),
        Some(TakenAction::Concede { player: p(1) }),
        Some(TakenAction::Activate {
            player: p(0),
            card: h(9),
            ability: 2,
        }),
    ];
    for taken in takens {
        let mut step = step_of(opening_state(0), Vec::new());
        step.taken = taken;
        step.derived_reads = vec![
            (h(0), FieldName::new("atk"), i64::MIN),
            (h(0), FieldName::new("def"), i64::MAX),
            (h(1), FieldName::new("atk"), -1),
            (h(1), FieldName::new("def"), 0),
        ];
        assert_round_trips(&step);
    }
}

// ---- the Observed Action

fn every_observed_action() -> Vec<ObservedAction> {
    vec![
        ObservedAction::Declared {
            player: p(0),
            action: ActionId::new("end_turn"),
            arguments: Vec::new(),
        },
        ObservedAction::Declared {
            player: p(1),
            action: ActionId::new("attack"),
            arguments: vec![ObservedArgument::Card(h(3)), ObservedArgument::Card(h(61))],
        },
        ObservedAction::Declared {
            player: p(u32::MAX),
            action: ActionId::new("attack"),
            arguments: vec![ObservedArgument::Card(h(u32::MAX))],
        },
        ObservedAction::Answer {
            player: p(0),
            answer: ObservedAnswer::Option(2),
        },
        ObservedAction::Answer {
            player: p(0),
            answer: ObservedAnswer::Card(TakenArgument::Card(h(5))),
        },
        ObservedAction::Answer {
            player: p(0),
            answer: ObservedAnswer::Card(TakenArgument::HiddenCard),
        },
        ObservedAction::Pass { player: p(1) },
        ObservedAction::Activate {
            player: p(1),
            card: h(77),
            ability: 0,
        },
        ObservedAction::Activate {
            player: p(u32::MAX),
            card: h(u32::MAX),
            ability: u32::MAX,
        },
        ObservedAction::Answer {
            player: p(0),
            answer: ObservedAnswer::Redraw(false),
        },
        ObservedAction::Answer {
            player: p(1),
            answer: ObservedAnswer::Redraw(true),
        },
        ObservedAction::Concede { player: p(0) },
    ]
}

#[test]
fn a_loss_reason_and_the_redraw_have_their_wire_text() {
    let losses = vec![
        Loss {
            player: p(0),
            reason: LossReason::WinCondition(WinConditionId::new("deck_out")),
        },
        Loss {
            player: p(1),
            reason: LossReason::Conceded,
        },
    ];
    let mut step = step_of(
        opening_state(0),
        vec![
            ObservedEvent::GameEnded { losses },
            ObservedEvent::DecisionPending {
                decider: p(0),
                kind: DecisionKind::Redraw,
            },
            ObservedEvent::DecisionAnswered {
                player: p(0),
                answer: ObservedAnswer::Redraw(true),
            },
        ],
    );
    step.taken = Some(TakenAction::Concede { player: p(1) });
    let text = write_observed_step(&step);
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    for part in [
        // A win condition is written as it always was, a concession as an object.
        r#""reason":"deck_out""#,
        r#""reason":{"kind":"conceded"}"#,
        r#""decision":"redraw""#,
        r#""answer":{"kind":"redraw","redraw":true}"#,
        r#""taken":{"kind":"concede","player":1}"#,
    ] {
        assert!(compact.contains(part), "`{part}` is not in {text}");
    }
    assert_round_trips(&step);
}

#[test]
fn an_observed_action_of_each_shape_round_trips() {
    // Declared with no argument and with two, an Answer of an option, of a card and of a hidden
    // card, a Pass and an Activate.
    for action in every_observed_action() {
        let text = write_observed_action(&action);
        assert_eq!(read_observed_action(&text), Ok(action.clone()), "{text}");
        assert_eq!(
            write_observed_action(&read_observed_action(&text).expect("reads")),
            text,
            "written back"
        );
        vocabulary::assert_in_vocabulary(&text, "the written Observed Action");
    }
}

#[test]
fn an_observed_action_document_is_written_in_the_canonical_layout() {
    assert_eq!(
        write_observed_action(&ObservedAction::Declared {
            player: p(0),
            action: ActionId::new("attack"),
            arguments: vec![ObservedArgument::Card(h(3)), ObservedArgument::Card(h(61))],
        }),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "declared",
    "player": 0,
    "action": "attack",
    "arguments": [
      {
        "kind": "card",
        "card": 3
      },
      {
        "kind": "card",
        "card": 61
      }
    ]
  }
}
"#
    );
    // The answer's `Card(TakenArgument)` is flattened: a card, or `hidden_card`.
    assert_eq!(
        write_observed_action(&ObservedAction::Answer {
            player: p(1),
            answer: ObservedAnswer::Card(TakenArgument::HiddenCard),
        }),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "answer",
    "player": 1,
    "answer": {
      "kind": "hidden_card"
    }
  }
}
"#
    );
    assert_eq!(
        write_observed_action(&ObservedAction::Answer {
            player: p(1),
            answer: ObservedAnswer::Card(TakenArgument::Card(h(8))),
        }),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "answer",
    "player": 1,
    "answer": {
      "kind": "card",
      "card": 8
    }
  }
}
"#
    );
    assert_eq!(
        write_observed_action(&ObservedAction::Activate {
            player: p(1),
            card: h(77),
            ability: 0,
        }),
        r#"{
  "format_version": 1,
  "action": {
    "kind": "activate",
    "player": 1,
    "card": 77,
    "ability": 0
  }
}
"#
    );
}

#[test]
fn the_reader_accepts_any_whitespace_and_any_field_order() {
    let reordered = r#"{"action":{"player":1,"kind":"pass"},"format_version":1}"#;
    assert_eq!(
        read_observed_action(reordered),
        Ok(ObservedAction::Pass { player: p(1) })
    );

    // An Observed Step in another field order is the same value.
    let step = step_of(mid_game_state(), vec![every_observed_event().remove(0)]);
    let text = write_observed_step(&step);
    let compact: String = text
        .lines()
        .map(|line| line.trim_start())
        .collect::<Vec<_>>()
        .join("");
    assert_eq!(read_observed_step(&compact), Ok(step));
}

#[test]
fn the_writing_of_an_observed_step_is_deterministic() {
    let step = step_of(mid_game_state(), every_observed_event());
    assert_eq!(
        write_observed_step(&step),
        write_observed_step(&step.clone())
    );
}
