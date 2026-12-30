//! Writing an Observed Step and an Observed Action as canonical JSON (ADR-0056), by hand, with the
//! tree and the layout of the Game Record (`write.rs`). It takes only observation values: a Card
//! Instance Id is not a type this module names.
//!
//! An absent value is `null`; an enum with fields is an object whose first field is `kind`; an enum
//! without fields (a Face, a decision kind) is a snake_case string; an `i64` is a decimal string.
//! A derived value is not written: a Concealed Card's face (always down), the winners of a Terminal
//! Outcome, and the Observed GameState's viewer inside an Observed Step (the step's `viewer`).

use tcg_engine::declarative::{
    ActiveChange, DecisionKind, Loss, LossReason, ObservedAction, ObservedAnswer, ObservedArgument,
    ObservedCard, ObservedEvent, ObservedLastingEffect, ObservedPendingDecision, ObservedStackItem,
    ObservedStackSource, ObservedStep, ObservedZone, TakenAction, TakenArgument, TerminalOutcome,
    Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::ruleset_definition::{Face, FieldValue, StateName};

use crate::write::{render, text, Out};
use crate::FORMAT_VERSION;

pub(crate) fn write_observed_step(step: &ObservedStep) -> String {
    render(&Out::Object(vec![
        ("format_version", Out::Number(FORMAT_VERSION)),
        ("viewer", viewer_out(step.viewer)),
        ("events", list(&step.events, event_out)),
        ("taken", nullable(step.taken.as_ref(), taken_out)),
        ("state", state_out(step)),
        (
            "derived_reads",
            list(&step.derived_reads, |(card, field, value)| {
                Out::Object(vec![
                    ("card", card_out(*card)),
                    ("field", text(field.as_str())),
                    ("value", int_out(*value)),
                ])
            }),
        ),
        ("legal_actions", list(&step.legal_actions, action_out)),
    ]))
}

pub(crate) fn write_observed_action(action: &ObservedAction) -> String {
    render(&Out::Object(vec![
        ("format_version", Out::Number(FORMAT_VERSION)),
        ("action", action_out(action)),
    ]))
}

// ---- small pieces

fn list<'a, T: 'a>(items: impl IntoIterator<Item = &'a T>, one: impl Fn(&'a T) -> Out) -> Out {
    Out::Array(items.into_iter().map(one).collect())
}

fn nullable<T>(value: Option<T>, one: impl FnOnce(T) -> Out) -> Out {
    value.map_or(Out::Null, one)
}

/// An object with its `kind` first.
fn tagged(kind: &'static str, mut fields: Vec<(&'static str, Out)>) -> Out {
    fields.insert(0, ("kind", text(kind)));
    Out::Object(fields)
}

fn player_out(player: PlayerId) -> Out {
    Out::Number(player.0)
}

fn card_out(card: ObservedCard) -> Out {
    Out::Number(card.0)
}

/// A signed 64-bit value is a decimal string: exact in JavaScript.
fn int_out(value: i64) -> Out {
    text(value.to_string())
}

fn viewer_out(viewer: Viewer) -> Out {
    match viewer {
        Viewer::Player(player) => tagged("player", vec![("player", player_out(player))]),
        // `Viewer` is non-exhaustive: a kind of Viewer added later has no kind in Format Version 1,
        // so it is written as one the reader rejects as an unknown kind.
        _ => tagged("unsupported", Vec::new()),
    }
}

fn face_out(face: Face) -> Out {
    text(face.as_str())
}

fn decision_out(kind: DecisionKind) -> Out {
    text(match kind {
        DecisionKind::Option => "option",
        DecisionKind::Card => "card",
        DecisionKind::Redraw => "redraw",
    })
}

fn value_out(value: &FieldValue) -> Out {
    match value {
        FieldValue::Int(value) => tagged("int", vec![("value", int_out(*value))]),
        FieldValue::Bool(value) => tagged("bool", vec![("value", Out::Bool(*value))]),
        FieldValue::Text(value) => tagged("text", vec![("value", text(value.as_str()))]),
    }
}

/// An entry of instance state: `{ state, value }`.
fn state_entry_out((name, value): &(StateName, FieldValue)) -> Out {
    Out::Object(vec![
        ("state", text(name.as_str())),
        ("value", value_out(value)),
    ])
}

fn card_state_out(state: &[(StateName, FieldValue)]) -> Out {
    list(state, state_entry_out)
}

/// The id of the win condition as a string, as it was before a Player could concede, or
/// `{ "kind": "conceded" }` (ADR-0093).
fn reason_out(reason: &LossReason) -> Out {
    match reason {
        LossReason::WinCondition(id) => text(id.as_str()),
        LossReason::Conceded => tagged("conceded", Vec::new()),
    }
}

fn losses_out(losses: &[Loss]) -> Out {
    list(losses, |loss| {
        Out::Object(vec![
            ("player", player_out(loss.player)),
            ("reason", reason_out(&loss.reason)),
        ])
    })
}

// ---- actions

fn taken_argument_out(argument: &TakenArgument) -> Out {
    match argument {
        TakenArgument::Card(card) => tagged("card", vec![("card", card_out(*card))]),
        TakenArgument::HiddenCard => tagged("hidden_card", Vec::new()),
    }
}

/// The answer, with `Card(TakenArgument)` flattened: `card` or `hidden_card`.
fn answer_out(answer: &ObservedAnswer) -> Out {
    match answer {
        ObservedAnswer::Option(index) => tagged("option", vec![("index", Out::Number(*index))]),
        ObservedAnswer::Card(argument) => taken_argument_out(argument),
        ObservedAnswer::Redraw(redraw) => tagged("redraw", vec![("redraw", Out::Bool(*redraw))]),
    }
}

fn action_out(action: &ObservedAction) -> Out {
    match action {
        ObservedAction::Declared {
            player,
            action,
            arguments,
        } => tagged(
            "declared",
            vec![
                ("player", player_out(*player)),
                ("action", text(action.as_str())),
                (
                    "arguments",
                    list(arguments, |argument| match argument {
                        ObservedArgument::Card(card) => {
                            tagged("card", vec![("card", card_out(*card))])
                        }
                    }),
                ),
            ],
        ),
        ObservedAction::Answer { player, answer } => tagged(
            "answer",
            vec![
                ("player", player_out(*player)),
                ("answer", answer_out(answer)),
            ],
        ),
        ObservedAction::Pass { player } => tagged("pass", vec![("player", player_out(*player))]),
        ObservedAction::Activate {
            player,
            card,
            ability,
        } => tagged(
            "activate",
            vec![
                ("player", player_out(*player)),
                ("card", card_out(*card)),
                ("ability", Out::Number(*ability)),
            ],
        ),
        ObservedAction::Concede { player } => {
            tagged("concede", vec![("player", player_out(*player))])
        }
    }
}

fn taken_out(taken: &TakenAction) -> Out {
    match taken {
        TakenAction::Declared {
            player,
            action,
            arguments,
        } => tagged(
            "declared",
            vec![
                ("player", player_out(*player)),
                ("action", text(action.as_str())),
                ("arguments", list(arguments, taken_argument_out)),
            ],
        ),
        TakenAction::Answer { player, answer } => tagged(
            "answer",
            vec![
                ("player", player_out(*player)),
                ("answer", answer_out(answer)),
            ],
        ),
        TakenAction::Pass { player } => tagged("pass", vec![("player", player_out(*player))]),
        TakenAction::Activate {
            player,
            card,
            ability,
        } => tagged(
            "activate",
            vec![
                ("player", player_out(*player)),
                ("card", card_out(*card)),
                ("ability", Out::Number(*ability)),
            ],
        ),
        TakenAction::Concede { player } => tagged("concede", vec![("player", player_out(*player))]),
    }
}

// ---- the Stack

fn item_out(item: &ObservedStackItem) -> Out {
    let source = match &item.source {
        ObservedStackSource::Action(action) => {
            tagged("action", vec![("action", text(action.as_str()))])
        }
        ObservedStackSource::Ability { card, ability } => tagged(
            "ability",
            vec![
                ("card", nullable(*card, card_out)),
                ("ability", Out::Number(*ability)),
            ],
        ),
    };
    Out::Object(vec![
        ("controller", player_out(item.controller)),
        ("source", source),
        (
            "bound",
            list(&item.bound, |bound| {
                Out::Object(vec![
                    ("param", text(bound.param.as_str())),
                    ("zone", text(bound.zone.as_str())),
                    ("card", nullable(bound.card, card_out)),
                ])
            }),
        ),
    ])
}

// ---- the Observed Events

fn event_out(event: &ObservedEvent) -> Out {
    match event {
        ObservedEvent::CardCreated {
            card,
            owner,
            definition,
            zone,
            state,
        } => tagged(
            "card_created",
            vec![
                ("card", card_out(*card)),
                ("owner", player_out(*owner)),
                ("definition", text(definition.as_str())),
                ("zone", text(zone.as_str())),
                ("state", card_state_out(state)),
            ],
        ),
        ObservedEvent::UnseenCardCreated { owner, zone } => tagged(
            "unseen_card_created",
            vec![("owner", player_out(*owner)), ("zone", text(zone.as_str()))],
        ),
        ObservedEvent::CardMoved {
            card,
            player,
            from,
            to,
        } => move_fields("card_moved", card, player, from, to, Vec::new()),
        ObservedEvent::CardMovedIntoSight {
            card,
            player,
            from,
            to,
            definition,
            state,
        } => move_fields(
            "card_moved_into_sight",
            card,
            player,
            from,
            to,
            vec![
                ("definition", text(definition.as_str())),
                ("state", card_state_out(state)),
            ],
        ),
        ObservedEvent::CardMovedOutOfSight {
            card,
            player,
            from,
            to,
        } => move_fields(
            "card_moved_out_of_sight",
            card,
            player,
            from,
            to,
            Vec::new(),
        ),
        ObservedEvent::UnseenCardMoved { player, from, to } => tagged(
            "unseen_card_moved",
            vec![
                ("player", player_out(*player)),
                ("from", text(from.as_str())),
                ("to", text(to.as_str())),
            ],
        ),
        ObservedEvent::CardMovedFaceDown {
            card,
            player,
            from,
            to,
        } => move_fields("card_moved_face_down", card, player, from, to, Vec::new()),
        ObservedEvent::CardMovedFaceDownIntoSight {
            card,
            player,
            from,
            to,
            definition,
            state,
        } => move_fields(
            "card_moved_face_down_into_sight",
            card,
            player,
            from,
            to,
            vec![
                ("definition", text(definition.as_str())),
                ("state", card_state_out(state)),
            ],
        ),
        ObservedEvent::ConcealedCardMovedIntoSight {
            card,
            player,
            from,
            to,
            card_type,
            state,
        } => move_fields(
            "concealed_card_moved_into_sight",
            card,
            player,
            from,
            to,
            vec![
                ("card_type", text(card_type.as_str())),
                ("state", card_state_out(state)),
            ],
        ),
        ObservedEvent::CardMovedFaceDownConcealed {
            card,
            player,
            from,
            to,
            card_type,
        } => move_fields(
            "card_moved_face_down_concealed",
            card,
            player,
            from,
            to,
            vec![("card_type", text(card_type.as_str()))],
        ),
        ObservedEvent::CardTurned { card, face } => tagged(
            "card_turned",
            vec![("card", card_out(*card)), ("face", face_out(*face))],
        ),
        ObservedEvent::CardTurnedConcealed { card, card_type } => tagged(
            "card_turned_concealed",
            vec![
                ("card", card_out(*card)),
                ("card_type", text(card_type.as_str())),
            ],
        ),
        ObservedEvent::ConcealedCardTurnedFaceUp { card, definition } => tagged(
            "concealed_card_turned_face_up",
            vec![
                ("card", card_out(*card)),
                ("definition", text(definition.as_str())),
            ],
        ),
        ObservedEvent::ConcealedCardMovedFaceUp {
            card,
            player,
            from,
            to,
            definition,
        } => move_fields(
            "concealed_card_moved_face_up",
            card,
            player,
            from,
            to,
            vec![("definition", text(definition.as_str()))],
        ),
        ObservedEvent::ZoneShuffled {
            player,
            zone,
            order,
        } => tagged(
            "zone_shuffled",
            vec![
                ("player", player_out(*player)),
                ("zone", text(zone.as_str())),
                ("order", list(order, |card| card_out(*card))),
            ],
        ),
        ObservedEvent::UnseenZoneShuffled { player, zone } => tagged(
            "unseen_zone_shuffled",
            vec![
                ("player", player_out(*player)),
                ("zone", text(zone.as_str())),
            ],
        ),
        ObservedEvent::CardStateChanged { card, state, value } => tagged(
            "card_state_changed",
            vec![
                ("card", card_out(*card)),
                ("state", text(state.as_str())),
                ("value", value_out(value)),
            ],
        ),
        ObservedEvent::LastingEffectBegan { effect } => tagged(
            "lasting_effect_began",
            vec![("effect", lasting_effect_out(effect))],
        ),
        ObservedEvent::LastingEffectEnded { effect } => tagged(
            "lasting_effect_ended",
            vec![("effect", lasting_effect_out(effect))],
        ),
        ObservedEvent::PlayerStateChanged {
            player,
            state,
            value,
        } => tagged(
            "player_state_changed",
            vec![
                ("player", player_out(*player)),
                ("state", text(state.as_str())),
                ("value", value_out(value)),
            ],
        ),
        ObservedEvent::TurnBegan { player, turn } => tagged(
            "turn_began",
            vec![
                ("player", player_out(*player)),
                ("turn", Out::Number(turn.get())),
            ],
        ),
        ObservedEvent::PhaseBegan { phase } => {
            tagged("phase_began", vec![("phase", text(phase.as_str()))])
        }
        ObservedEvent::MomentReached { player, moment } => tagged(
            "moment_reached",
            vec![
                ("player", player_out(*player)),
                ("moment", text(moment.as_str())),
            ],
        ),
        ObservedEvent::DrawFromEmptyZone { player, zone } => tagged(
            "draw_from_empty_zone",
            vec![
                ("player", player_out(*player)),
                ("zone", text(zone.as_str())),
            ],
        ),
        ObservedEvent::GameEnded { losses } => {
            tagged("game_ended", vec![("losses", losses_out(losses))])
        }
        ObservedEvent::DecisionPending { decider, kind } => tagged(
            "decision_pending",
            vec![
                ("decider", player_out(*decider)),
                ("decision", decision_out(*kind)),
            ],
        ),
        ObservedEvent::DecisionAnswered { player, answer } => tagged(
            "decision_answered",
            vec![
                ("player", player_out(*player)),
                ("answer", answer_out(answer)),
            ],
        ),
        ObservedEvent::ItemPushed { item } => tagged("item_pushed", vec![("item", item_out(item))]),
        ObservedEvent::ItemResolved { item } => {
            tagged("item_resolved", vec![("item", item_out(item))])
        }
        ObservedEvent::ItemFizzled { item } => {
            tagged("item_fizzled", vec![("item", item_out(item))])
        }
        ObservedEvent::OpeningItemRebound { param, card, zone } => tagged(
            "opening_item_rebound",
            vec![
                ("param", text(param.as_str())),
                ("card", card_out(*card)),
                ("zone", text(zone.as_str())),
            ],
        ),
    }
}

/// The fields every move variant starts with (`card`, `player`, `from`, `to`), then `rest`.
fn move_fields(
    kind: &'static str,
    card: &ObservedCard,
    player: &PlayerId,
    from: &tcg_engine::ruleset_definition::ZoneId,
    to: &tcg_engine::ruleset_definition::ZoneId,
    rest: Vec<(&'static str, Out)>,
) -> Out {
    let mut fields = vec![
        ("card", card_out(*card)),
        ("player", player_out(*player)),
        ("from", text(from.as_str())),
        ("to", text(to.as_str())),
    ];
    fields.extend(rest);
    tagged(kind, fields)
}

// ---- the Observed GameState

fn lasting_effect_out(effect: &ObservedLastingEffect) -> Out {
    let change = match &effect.change {
        ActiveChange::Modify { field, amount } => tagged(
            "modify",
            vec![
                ("field", text(field.as_str())),
                ("amount", int_out(*amount)),
            ],
        ),
        ActiveChange::Prohibit { prohibition } => tagged(
            "prohibit",
            vec![("prohibition", text(prohibition.as_str()))],
        ),
    };
    Out::Object(vec![
        ("card", card_out(effect.card)),
        ("controller", player_out(effect.controller)),
        ("duration", text(effect.duration.as_str())),
        ("change", change),
        ("turn", Out::Number(effect.turn.get())),
    ])
}

fn pending_out(pending: &ObservedPendingDecision) -> Out {
    Out::Object(vec![
        ("decider", player_out(pending.decider)),
        ("decision", decision_out(pending.kind)),
    ])
}

fn outcome_out(outcome: &TerminalOutcome) -> Out {
    // The winners are derived from the Player order and the losses, so only the losses are written.
    Out::Object(vec![("losses", losses_out(outcome.losses()))])
}

fn zone_out(zone: &ObservedZone) -> Out {
    match zone.unseen_count() {
        Some(count) => tagged(
            "unseen",
            vec![
                ("zone", text(zone.zone().as_str())),
                ("count", Out::Number(count)),
            ],
        ),
        None => tagged(
            "seen",
            vec![
                ("zone", text(zone.zone().as_str())),
                (
                    "cards",
                    list(zone.cards().unwrap_or(&[]), |card| card_out(*card)),
                ),
            ],
        ),
    }
}

/// The Observed GameState of `step`. Its viewer is the step's, so it is not written again.
fn state_out(step: &ObservedStep) -> Out {
    let parts = step.state.to_parts();
    let mut fields = vec![
        (
            "players",
            list(parts.player_order.players(), |player| player_out(*player)),
        ),
        ("active_player", player_out(parts.active_player)),
        (
            "turn_number",
            nullable(parts.turn_number, |turn| Out::Number(turn.get())),
        ),
        (
            "phase",
            nullable(parts.phase.as_ref(), |phase| text(phase.as_str())),
        ),
        ("outcome", nullable(parts.outcome.as_ref(), outcome_out)),
        ("pending", nullable(parts.pending.as_ref(), pending_out)),
        ("stack", list(&parts.stack, item_out)),
        (
            "player_state",
            list(&parts.player_state, |(player, states)| {
                Out::Object(vec![
                    ("player", player_out(*player)),
                    (
                        "states",
                        list(states, |(name, value)| {
                            Out::Object(vec![
                                ("state", text(name.as_str())),
                                ("value", value_out(value)),
                            ])
                        }),
                    ),
                ])
            }),
        ),
        (
            "zones",
            list(&parts.zones, |(player, zones)| {
                Out::Object(vec![
                    ("player", player_out(*player)),
                    ("zones", list(zones, zone_out)),
                ])
            }),
        ),
        (
            "cards",
            list(&parts.cards, |card| {
                Out::Object(vec![
                    ("card", card_out(card.card())),
                    ("owner", player_out(card.owner())),
                    ("definition", text(card.definition().as_str())),
                    ("state", card_state_out(card.state())),
                    ("face", face_out(card.face())),
                ])
            }),
        ),
        (
            "concealed",
            list(&parts.concealed, |card| {
                Out::Object(vec![
                    ("card", card_out(card.card())),
                    ("owner", player_out(card.owner())),
                    ("card_type", text(card.card_type().as_str())),
                    ("state", card_state_out(card.state())),
                ])
            }),
        ),
    ];
    // Written only when there is one, so a state without them is written as before (ADR-0086).
    if !parts.lasting_effects.is_empty() {
        fields.push((
            "lasting_effects",
            list(&parts.lasting_effects, lasting_effect_out),
        ));
    }
    Out::Object(fields)
}
