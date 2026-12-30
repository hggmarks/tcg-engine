//! Ending the Game: evaluating the win conditions (ADR-0014, ADR-0016, ADR-0041).
//!
//! The win conditions are evaluated once, at the end of an accepted transition or of Game creation,
//! never one Event at a time: so a loss that happens together with another is not turned into a win
//! for whoever lost second. They are not evaluated while setup waits for an Answer, but in the
//! transition that completes setup (ADR-0092), nor after a concession, which ends the Game by
//! itself (ADR-0093). `draw_from_empty` reads the Events of that transition; `zone_empty`
//! (ADR-0083) and an expression, of a card type or of Player state, read the GameState the
//! transition produced.

use super::action::Rejection;
use super::arguments::BoundCards;
use super::creation::DeclarativeRuleset;
use super::event::Event;
use super::execution::Execution;
use super::expression;
use super::state::{ApplyError, Loss, LossReason};
use crate::card_catalog::CardId;
use crate::player::PlayerId;
use crate::ruleset_definition::{Loser, ParamName, WinCondition, WinConditionWhen};

/// Ends the Game if some Player lost in the transition `execution` has run, by applying one
/// `GameEnded` Event.
///
/// For each Player in seat order, their reason is the first win condition, in declaration order,
/// that holds for them: a Player loses once. If any Player lost, the Game ends and the others win;
/// if all of them lost, it is a drawn game.
pub(super) fn end_game_if_lost(
    ruleset: &DeclarativeRuleset,
    execution: &mut Execution,
) -> Result<(), Rejection> {
    let mut losses: Vec<Loss> = Vec::new();
    for &player in execution.state.player_order().players() {
        for condition in ruleset.definition().win_conditions() {
            if loses(ruleset, execution, condition, player)? {
                losses.push(Loss {
                    player,
                    reason: LossReason::WinCondition(condition.id().clone()),
                });
                break;
            }
        }
    }
    if losses.is_empty() {
        return Ok(());
    }
    execution
        .apply(Event::GameEnded { losses })
        .map_err(Rejection::EventRejected)
}

/// Whether `condition` makes `player` lose, given the Events of the transition and the GameState
/// it produced.
fn loses(
    ruleset: &DeclarativeRuleset,
    execution: &Execution,
    condition: &WinCondition,
    player: PlayerId,
) -> Result<bool, Rejection> {
    match (condition.when(), condition.loser()) {
        // The Owner of a `draw_from_empty` is the Player who drew.
        (WinConditionWhen::DrawFromEmpty(zone), Loser::Owner) => {
            Ok(execution.events.iter().any(|event| {
                matches!(
                    event,
                    Event::DrawFromEmptyZone { player: drew, zone: from }
                        if *drew == player && from == zone
                )
            }))
        }
        // The Owner of a `zone_empty` is the Player whose zone it is.
        (WinConditionWhen::ZoneEmpty(zone), Loser::Owner) => execution
            .state
            .zone(player, zone)
            .map(<[_]>::is_empty)
            .ok_or_else(|| {
                Rejection::EventRejected(ApplyError::UnknownZone {
                    player,
                    zone: zone.clone(),
                })
            }),
        // The Owner of a Player-state condition is the Player whose state it reads: it holds for
        // the judged Player when it is true on their own state (ADR-0041).
        (WinConditionWhen::PlayerState(condition), Loser::Owner) => expression::holds(
            ruleset,
            &execution.state,
            &BoundCards::judging(player),
            condition,
        ),
        // The Owner of an expression is the owner of a card instance of the Subject, in any zone,
        // that makes it true.
        (WinConditionWhen::Expression { subject, condition }, Loser::Owner) => {
            let name = ParamName::new(subject.as_str());
            // Whether a card is of the Subject depends on its Card Definition alone, and the
            // copies of a card are numbered one after the other, so the answer for the previous
            // card is the answer for the next one while the definition is equal (ADR-0021). A
            // definition the catalog does not list is still an error at the first card that has it.
            let mut previous: Option<(&CardId, bool)> = None;
            for instance in execution.state.cards() {
                if instance.owner() != player {
                    continue;
                }
                let is_subject = match previous {
                    Some((definition, is_subject)) if definition == instance.definition() => {
                        is_subject
                    }
                    _ => {
                        let definition = ruleset.catalog().card(instance.definition()).ok_or(
                            Rejection::CardDataMismatch {
                                card: instance.id(),
                            },
                        )?;
                        let is_subject = definition.card_type() == subject;
                        previous = Some((instance.definition(), is_subject));
                        is_subject
                    }
                };
                if !is_subject {
                    continue;
                }
                let bound = BoundCards::of(name.clone(), instance.id());
                if expression::holds(ruleset, &execution.state, &bound, condition)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}
