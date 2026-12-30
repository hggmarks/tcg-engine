//! The Observed GameState: what one Viewer sees of a GameState (ADR-0028).
//!
//! It holds base facts only, never a derived value (Derived Reads are offered beside it), and no
//! Card Instance Id, no Random State and no order of a zone the Viewer cannot see.

use super::error::ObservationError;
use super::observed_event::{ObservedApplyError, ObservedEvent};
use super::observer::{conceals, sees, Observer};
use super::viewer::{ObservedCard, Viewer};
use crate::card_catalog::CardId;
use crate::declarative::creation::DeclarativeRuleset;
use crate::declarative::decision::DecisionKind;
use crate::declarative::lasting::{ActiveChange, LastingEffect};
use crate::declarative::stack::{StackItem, StackSource};
use crate::declarative::state::CardInstanceId;
use crate::declarative::state::{GameState, TerminalOutcome};
use crate::player::{PlayerId, PlayerOrder};
use crate::ruleset_definition::{
    ActionId, CardTypeId, DurationId, Face, FieldValue, ParamName, PhaseId, PlayerStateId,
    StateName, ZoneId,
};
use crate::turn::TurnNumber;

/// A GameState as one Viewer sees it: the facts every Viewer sees, each zone as the Viewer's
/// Observed Cards or as a count, the Visible Cards and the Concealed Cards. A handle the Viewer
/// holds is in exactly one of the two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedGameState {
    viewer: Viewer,
    player_order: PlayerOrder,
    active_player: PlayerId,
    turn_number: Option<TurnNumber>,
    phase: Option<PhaseId>,
    outcome: Option<TerminalOutcome>,
    pending: Option<ObservedPendingDecision>,
    stack: Vec<ObservedStackItem>,
    /// The Player state of every Player, which is fully public (ADR-0041).
    player_state: Vec<(PlayerId, Vec<(PlayerStateId, FieldValue)>)>,
    zones: Vec<(PlayerId, Vec<ObservedZone>)>,
    cards: Vec<VisibleCard>,
    /// The face-down cards of a public zone that the Viewer does not own, by ascending handle.
    concealed: Vec<ConcealedCard>,
    /// The Lasting Effects on the cards the Viewer holds, in the order they began (ADR-0086).
    lasting_effects: Vec<ObservedLastingEffect>,
}

/// The fields of an [`ObservedGameState`], for building one from what a Wire Format document holds
/// (ADR-0056). Public fields, so the reader names each one: `ObservedGameState::from_parts` takes
/// them as they are and does not check that they are consistent with each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedGameStateParts {
    pub viewer: Viewer,
    pub player_order: PlayerOrder,
    pub active_player: PlayerId,
    pub turn_number: Option<TurnNumber>,
    pub phase: Option<PhaseId>,
    pub outcome: Option<TerminalOutcome>,
    pub pending: Option<ObservedPendingDecision>,
    pub stack: Vec<ObservedStackItem>,
    /// The Player state of every Player, in the order of `zones`.
    pub player_state: Vec<(PlayerId, Vec<(PlayerStateId, FieldValue)>)>,
    pub zones: Vec<(PlayerId, Vec<ObservedZone>)>,
    /// By ascending Observed Card.
    pub cards: Vec<VisibleCard>,
    /// By ascending Observed Card.
    pub concealed: Vec<ConcealedCard>,
    /// In the order they began.
    pub lasting_effects: Vec<ObservedLastingEffect>,
}

/// A Lasting Effect as a Viewer that holds its card sees it (ADR-0086): the effect, with the
/// Observed Card for the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedLastingEffect {
    pub card: ObservedCard,
    pub controller: PlayerId,
    pub duration: DurationId,
    pub change: ActiveChange,
    /// The Turn it began in.
    pub turn: TurnNumber,
}

/// The Observed Lasting Effect of `effect`, on the Observed Card `card`.
pub(super) fn observed_lasting_effect(
    card: ObservedCard,
    effect: &LastingEffect,
) -> ObservedLastingEffect {
    ObservedLastingEffect {
        card,
        controller: effect.controller,
        duration: effect.duration.clone(),
        change: effect.change.clone(),
        turn: effect.turn,
    }
}

impl ObservedGameState {
    /// The Observed GameState with exactly these parts. It validates nothing: the Wire Format's
    /// reader checks the shape and the grammar of a document and no more (ADR-0056), and whether
    /// the parts describe a Game is for `apply` and the Observer to say. Observing a GameState
    /// (`observe`) is how a consistent one is built.
    pub fn from_parts(parts: ObservedGameStateParts) -> Self {
        Self {
            viewer: parts.viewer,
            player_order: parts.player_order,
            active_player: parts.active_player,
            turn_number: parts.turn_number,
            phase: parts.phase,
            outcome: parts.outcome,
            pending: parts.pending,
            stack: parts.stack,
            player_state: parts.player_state,
            zones: parts.zones,
            cards: parts.cards,
            concealed: parts.concealed,
            lasting_effects: parts.lasting_effects,
        }
    }

    /// The parts of this Observed GameState; `from_parts` of them is an equal one.
    pub fn to_parts(&self) -> ObservedGameStateParts {
        ObservedGameStateParts {
            viewer: self.viewer,
            player_order: self.player_order.clone(),
            active_player: self.active_player,
            turn_number: self.turn_number,
            phase: self.phase.clone(),
            outcome: self.outcome.clone(),
            pending: self.pending,
            stack: self.stack.clone(),
            player_state: self.player_state.clone(),
            zones: self.zones.clone(),
            cards: self.cards.clone(),
            concealed: self.concealed.clone(),
            lasting_effects: self.lasting_effects.clone(),
        }
    }
}

/// The decision a Resolution or setup is paused at, as every Viewer sees it (ADR-0033,
/// ADR-0092): who is asked and what kind. Never the Paused Resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservedPendingDecision {
    pub decider: PlayerId,
    pub kind: DecisionKind,
}

/// One card a Stack Item bound, as every Viewer sees it (ADR-0037): the param, the zone it was in
/// once the cost was paid, and its Observed Card; `None` once the card has left, which is what
/// makes the item Fizzle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedBoundCard {
    pub param: ParamName,
    pub zone: ZoneId,
    pub card: Option<ObservedCard>,
}

/// What put a Stack Item on the Stack, as every Viewer sees it (ADR-0037, ADR-0038). An ability's
/// card is an Observed Card while the card is in an Active Zone, and `None` once it has left: a
/// handle names a card only while the Viewer sees it, as for an Observed Bound Card, so the source
/// never shows a card that went to a zone the Viewer cannot see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObservedStackSource {
    /// A pushed Action of the ruleset.
    Action(ActionId),
    /// The activated ability at Ability Index `ability` of `card`.
    Ability {
        card: Option<ObservedCard>,
        ability: u32,
    },
}

/// A Stack Item as every Viewer sees it: the Stack is fully public (ADR-0037). The bound cards are
/// in param order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedStackItem {
    pub controller: PlayerId,
    pub source: ObservedStackSource,
    pub bound: Vec<ObservedBoundCard>,
}

impl ObservedStackItem {
    /// Whether the item Fizzles when it resolves: a card it bound has left.
    pub fn fizzles(&self) -> bool {
        self.bound.iter().any(|bound| bound.card.is_none())
    }
}

/// The Observed Stack Item of `item` for the Viewer of `observer`: a bound card that left is
/// `None`; any other is the Observed Card the Viewer holds, which it must (a bound card is public).
pub(super) fn observed_item(
    observer: &Observer,
    item: &StackItem,
) -> Result<ObservedStackItem, ObservationError> {
    let mut bound = Vec::with_capacity(item.bound.len());
    for held in &item.bound {
        let card = if held.left {
            None
        } else {
            Some(
                observer
                    .observed_card(held.card)
                    .ok_or(ObservationError::ObserverOutOfStep)?,
            )
        };
        bound.push(ObservedBoundCard {
            param: held.param.clone(),
            zone: held.zone.clone(),
            card,
        });
    }
    let source = match &item.source {
        StackSource::Action(id) => ObservedStackSource::Action(id.clone()),
        StackSource::Ability { card, ability } => ObservedStackSource::Ability {
            card: source_card(item, &bound, *card)?,
            ability: *ability,
        },
    };
    Ok(ObservedStackItem {
        controller: item.controller,
        source,
        bound,
    })
}

/// The Observed Card of the card that carries an ability, as its own bound card (`self`) shows it:
/// `None` once that card left. The item must bind it.
fn source_card(
    item: &StackItem,
    bound: &[ObservedBoundCard],
    card: CardInstanceId,
) -> Result<Option<ObservedCard>, ObservationError> {
    item.bound
        .iter()
        .zip(bound)
        .find(|(held, _)| held.card == card)
        .map(|(_, observed)| observed.card)
        .ok_or(ObservationError::ObserverOutOfStep)
}

impl ObservedGameState {
    /// The decision a Resolution or setup is paused at; `None` when nothing is pending.
    pub fn pending_decision(&self) -> Option<&ObservedPendingDecision> {
        self.pending.as_ref()
    }

    /// The Stack Items waiting to resolve, bottom first; empty when no Response Window is open.
    pub fn stack(&self) -> &[ObservedStackItem] {
        &self.stack
    }

    /// The Player with Priority: the first Player in seat order other than the controller of the
    /// top item; `None` when the Stack is empty.
    pub fn priority(&self) -> Option<PlayerId> {
        let top = self.stack.last()?;
        self.player_order
            .players()
            .iter()
            .copied()
            .find(|&player| player != top.controller)
    }

    /// The Player who acts next: the one asked while a decision is pending, else the Player with
    /// Priority while a window is open, else the Active Player.
    pub fn deciding_player(&self) -> PlayerId {
        self.pending
            .as_ref()
            .map(|pending| pending.decider)
            .or_else(|| self.priority())
            .unwrap_or(self.active_player)
    }
}

impl ObservedGameState {
    /// The Viewer this is the Observed GameState for.
    pub fn viewer(&self) -> Viewer {
        self.viewer
    }

    /// The Players in seat order.
    pub fn players(&self) -> &[PlayerId] {
        self.player_order.players()
    }

    /// The Player whose Turn it is.
    pub fn active_player(&self) -> PlayerId {
        self.active_player
    }

    /// The Turn Number of the Turn in progress; `None` before the first Turn has begun.
    pub fn turn_number(&self) -> Option<TurnNumber> {
        self.turn_number
    }

    /// The phase of the Turn in progress that began last; `None` when no phase has begun.
    pub fn phase(&self) -> Option<&PhaseId> {
        self.phase.as_ref()
    }

    /// The Terminal Outcome; `None` while the Game is on.
    pub fn outcome(&self) -> Option<&TerminalOutcome> {
        self.outcome.as_ref()
    }

    /// The Player state of `player` in the order of the ruleset's Player-State Schemas; `None` for
    /// a Player not in the Game. Every Viewer sees all of it (ADR-0041).
    pub fn player_state(&self, player: PlayerId) -> Option<&[(PlayerStateId, FieldValue)]> {
        self.player_state
            .iter()
            .find(|(owner, _)| *owner == player)
            .map(|(_, values)| values.as_slice())
    }

    /// The zones of `player` in declared order; `None` for a Player not in the Game.
    pub fn zones(&self, player: PlayerId) -> Option<&[ObservedZone]> {
        self.zones
            .iter()
            .find(|(owner, _)| *owner == player)
            .map(|(_, zones)| zones.as_slice())
    }

    /// One zone of `player`; `None` for an unknown Player or zone.
    pub fn zone(&self, player: PlayerId, zone: &ZoneId) -> Option<&ObservedZone> {
        self.zones(player)?.iter().find(|held| &held.zone == zone)
    }

    /// Every card the Viewer sees, by ascending Observed Card.
    pub fn cards(&self) -> &[VisibleCard] {
        &self.cards
    }

    /// The visible card the Viewer holds as `card`.
    pub fn card(&self, card: ObservedCard) -> Option<&VisibleCard> {
        self.cards
            .binary_search_by_key(&card, |visible| visible.card)
            .ok()
            .and_then(|position| self.cards.get(position))
    }

    /// Every Concealed Card the Viewer holds, by ascending Observed Card: the face-down cards of a
    /// public zone that belong to another Player (ADR-0048).
    pub fn concealed_cards(&self) -> &[ConcealedCard] {
        &self.concealed
    }

    /// The Concealed Card the Viewer holds as `card`.
    pub fn concealed_card(&self, card: ObservedCard) -> Option<&ConcealedCard> {
        self.concealed
            .binary_search_by_key(&card, |concealed| concealed.card)
            .ok()
            .and_then(|position| self.concealed.get(position))
    }

    /// The Lasting Effects on the cards the Viewer holds, in the order they began (ADR-0086).
    pub fn lasting_effects(&self) -> &[ObservedLastingEffect] {
        &self.lasting_effects
    }

    /// Whether the Viewer holds `card`, as a Visible Card or as a Concealed Card.
    fn holds(&self, card: ObservedCard) -> bool {
        self.card(card).is_some() || self.concealed_card(card).is_some()
    }
}

/// Where a zone is held: the position of its Player, then of the zone, in `zones`.
type ZoneAt = (usize, usize);

impl ObservedGameState {
    /// Applies one Observed Event: the facts of one Event of a transition, as this Viewer observes
    /// it (ADR-0029). It mirrors `GameState::apply`: a move takes the card out of `from` and puts
    /// it on the end of `to`; `TurnBegan` resets the phase; `GameEnded` records the Terminal
    /// Outcome, and nothing applies after it.
    ///
    /// Atomic: every check comes before the first change, so on `Err` the state is unchanged. After
    /// `GameEnded` the error is `GameAlreadyEnded`; every other misfit is `EventDoesNotFit`: an
    /// unknown Player, zone, card or state; a zone seen or unseen the other way from what the
    /// variant needs; a card not in `from`, or one that is visible already; a count that would go
    /// below zero or overflow; an order that is not a permutation; a value of the wrong type; a draw
    /// from a zone that is not empty; a phase before any Turn; or bad losses.
    pub fn apply(&mut self, event: &ObservedEvent) -> Result<(), ObservedApplyError> {
        if self.outcome.is_some() {
            return Err(ObservedApplyError::GameAlreadyEnded);
        }
        let misfit = ObservedApplyError::EventDoesNotFit;
        // While a decision is pending only its Answer, or the end of the Game, applies.
        if self.pending.is_some()
            && !matches!(
                event,
                ObservedEvent::DecisionAnswered { .. } | ObservedEvent::GameEnded { .. }
            )
        {
            return Err(misfit);
        }
        match event {
            ObservedEvent::CardCreated {
                card,
                owner,
                definition,
                zone,
                state,
            } => {
                let at = self.locate(*owner, zone).ok_or(misfit)?;
                self.seen_at(at).ok_or(misfit)?;
                let position = self.insertion_point(*card).ok_or(misfit)?;
                self.push_seen(at, *card);
                self.cards.insert(
                    position,
                    VisibleCard {
                        card: *card,
                        owner: *owner,
                        definition: definition.clone(),
                        state: state.clone(),
                        face: Face::Up,
                    },
                );
                Ok(())
            }
            ObservedEvent::UnseenCardCreated { owner, zone } => {
                let at = self.locate(*owner, zone).ok_or(misfit)?;
                let count = self.unseen_count(at).ok_or(misfit)?;
                let count = count.checked_add(1).ok_or(misfit)?;
                self.set_unseen_count(at, count);
                Ok(())
            }
            ObservedEvent::CardMoved {
                card,
                player,
                from,
                to,
            } => {
                let from = self.locate(*player, from).ok_or(misfit)?;
                let to = self.locate(*player, to).ok_or(misfit)?;
                if !self.seen_at(from).ok_or(misfit)?.contains(card) {
                    return Err(misfit);
                }
                self.seen_at(to).ok_or(misfit)?;
                // A Concealed Card is moved by `ConcealedCardMovedFaceUp`, never by this.
                let position = self.visible_position(*card).ok_or(misfit)?;
                self.remove_seen(from, *card);
                self.push_seen(to, *card);
                // A `CardMoved` lands its card face-up.
                if let Some(visible) = self.cards.get_mut(position) {
                    visible.face = Face::Up;
                }
                self.mark_left(*card);
                Ok(())
            }
            ObservedEvent::CardMovedIntoSight {
                card,
                player,
                from,
                to,
                definition,
                state,
            } => {
                let from = self.locate(*player, from).ok_or(misfit)?;
                let to = self.locate(*player, to).ok_or(misfit)?;
                let remaining = self
                    .unseen_count(from)
                    .ok_or(misfit)?
                    .checked_sub(1)
                    .ok_or(misfit)?;
                self.seen_at(to).ok_or(misfit)?;
                let position = self.insertion_point(*card).ok_or(misfit)?;
                self.set_unseen_count(from, remaining);
                self.push_seen(to, *card);
                self.cards.insert(
                    position,
                    VisibleCard {
                        card: *card,
                        owner: *player,
                        definition: definition.clone(),
                        state: state.clone(),
                        face: Face::Up,
                    },
                );
                Ok(())
            }
            ObservedEvent::CardMovedFaceDown {
                card,
                player,
                from,
                to,
            } => {
                let from = self.locate(*player, from).ok_or(misfit)?;
                let to = self.locate(*player, to).ok_or(misfit)?;
                if !self.seen_at(from).ok_or(misfit)?.contains(card) {
                    return Err(misfit);
                }
                self.seen_at(to).ok_or(misfit)?;
                // The Viewer's own card turns down as a Visible Card; a Concealed Card stays one.
                let visible = self.visible_position(*card);
                if let Some(position) = visible {
                    if !self.is_own(position) {
                        return Err(misfit);
                    }
                } else if self.concealed_position(*card).is_none() {
                    return Err(misfit);
                }
                self.remove_seen(from, *card);
                self.push_seen(to, *card);
                if let Some(visible) = visible.and_then(|position| self.cards.get_mut(position)) {
                    visible.face = Face::Down;
                }
                self.mark_left(*card);
                Ok(())
            }
            ObservedEvent::CardMovedFaceDownConcealed {
                card,
                player,
                from,
                to,
                card_type,
            } => {
                let from = self.locate(*player, from).ok_or(misfit)?;
                let to = self.locate(*player, to).ok_or(misfit)?;
                if !self.seen_at(from).ok_or(misfit)?.contains(card) {
                    return Err(misfit);
                }
                self.seen_at(to).ok_or(misfit)?;
                let position = self.visible_position(*card).ok_or(misfit)?;
                if self.is_own(position) {
                    return Err(misfit);
                }
                self.remove_seen(from, *card);
                self.push_seen(to, *card);
                self.conceal(position, card_type.clone());
                self.mark_left(*card);
                Ok(())
            }
            ObservedEvent::CardMovedFaceDownIntoSight {
                card,
                player,
                from,
                to,
                definition,
                state,
            } => {
                if Viewer::Player(*player) != self.viewer {
                    return Err(misfit);
                }
                let from = self.locate(*player, from).ok_or(misfit)?;
                let to = self.locate(*player, to).ok_or(misfit)?;
                let remaining = self
                    .unseen_count(from)
                    .ok_or(misfit)?
                    .checked_sub(1)
                    .ok_or(misfit)?;
                self.seen_at(to).ok_or(misfit)?;
                let position = self.insertion_point(*card).ok_or(misfit)?;
                self.set_unseen_count(from, remaining);
                self.push_seen(to, *card);
                self.cards.insert(
                    position,
                    VisibleCard {
                        card: *card,
                        owner: *player,
                        definition: definition.clone(),
                        state: state.clone(),
                        face: Face::Down,
                    },
                );
                Ok(())
            }
            ObservedEvent::ConcealedCardMovedIntoSight {
                card,
                player,
                from,
                to,
                card_type,
                state,
            } => {
                if Viewer::Player(*player) == self.viewer {
                    return Err(misfit);
                }
                let from = self.locate(*player, from).ok_or(misfit)?;
                let to = self.locate(*player, to).ok_or(misfit)?;
                let remaining = self
                    .unseen_count(from)
                    .ok_or(misfit)?
                    .checked_sub(1)
                    .ok_or(misfit)?;
                self.seen_at(to).ok_or(misfit)?;
                self.insertion_point(*card).ok_or(misfit)?;
                let position = self.concealed_insertion_point(*card).ok_or(misfit)?;
                self.set_unseen_count(from, remaining);
                self.push_seen(to, *card);
                self.concealed.insert(
                    position,
                    ConcealedCard {
                        card: *card,
                        owner: *player,
                        card_type: card_type.clone(),
                        state: state.clone(),
                    },
                );
                Ok(())
            }
            ObservedEvent::CardTurned { card, face } => {
                if let Some(position) = self.visible_position(*card) {
                    // A Visible Card of another Player's turns down as `CardTurnedConcealed`.
                    if *face == Face::Down && !self.is_own(position) {
                        return Err(misfit);
                    }
                    if let Some(visible) = self.cards.get_mut(position) {
                        visible.face = *face;
                    }
                    Ok(())
                } else if self.concealed_position(*card).is_some() && *face == Face::Down {
                    // Already face-down: nothing changes.
                    Ok(())
                } else {
                    Err(misfit)
                }
            }
            ObservedEvent::CardTurnedConcealed { card, card_type } => {
                let position = self.visible_position(*card).ok_or(misfit)?;
                if self.is_own(position) {
                    return Err(misfit);
                }
                self.conceal(position, card_type.clone());
                Ok(())
            }
            ObservedEvent::ConcealedCardTurnedFaceUp { card, definition } => {
                let position = self.concealed_position(*card).ok_or(misfit)?;
                self.reveal(position, definition.clone());
                Ok(())
            }
            ObservedEvent::ConcealedCardMovedFaceUp {
                card,
                player,
                from,
                to,
                definition,
            } => {
                let from = self.locate(*player, from).ok_or(misfit)?;
                let to = self.locate(*player, to).ok_or(misfit)?;
                if !self.seen_at(from).ok_or(misfit)?.contains(card) {
                    return Err(misfit);
                }
                self.seen_at(to).ok_or(misfit)?;
                let position = self.concealed_position(*card).ok_or(misfit)?;
                self.remove_seen(from, *card);
                self.push_seen(to, *card);
                self.reveal(position, definition.clone());
                self.mark_left(*card);
                Ok(())
            }
            ObservedEvent::CardMovedOutOfSight {
                card,
                player,
                from,
                to,
            } => {
                let from = self.locate(*player, from).ok_or(misfit)?;
                let to = self.locate(*player, to).ok_or(misfit)?;
                if !self.seen_at(from).ok_or(misfit)?.contains(card) {
                    return Err(misfit);
                }
                let grown = self
                    .unseen_count(to)
                    .ok_or(misfit)?
                    .checked_add(1)
                    .ok_or(misfit)?;
                let visible = self.visible_position(*card);
                let concealed = self.concealed_position(*card);
                if visible.is_none() && concealed.is_none() {
                    return Err(misfit);
                }
                self.remove_seen(from, *card);
                self.set_unseen_count(to, grown);
                if let Some(position) = visible {
                    self.cards.remove(position);
                }
                if let Some(position) = concealed {
                    self.concealed.remove(position);
                }
                self.mark_left(*card);
                Ok(())
            }
            ObservedEvent::UnseenCardMoved { player, from, to } => {
                let from = self.locate(*player, from).ok_or(misfit)?;
                let to = self.locate(*player, to).ok_or(misfit)?;
                let remaining = self
                    .unseen_count(from)
                    .ok_or(misfit)?
                    .checked_sub(1)
                    .ok_or(misfit)?;
                let held = self.unseen_count(to).ok_or(misfit)?;
                if from == to {
                    return Ok(());
                }
                let grown = held.checked_add(1).ok_or(misfit)?;
                self.set_unseen_count(from, remaining);
                self.set_unseen_count(to, grown);
                Ok(())
            }
            ObservedEvent::ZoneShuffled {
                player,
                zone,
                order,
            } => {
                let at = self.locate(*player, zone).ok_or(misfit)?;
                let mut before = self.seen_at(at).ok_or(misfit)?.clone();
                let mut after = order.clone();
                before.sort();
                after.sort();
                if before != after {
                    return Err(misfit);
                }
                if let Some(ZoneView::Seen(cards)) = self.view_mut_at(at) {
                    cards.clone_from(order);
                }
                Ok(())
            }
            ObservedEvent::UnseenZoneShuffled { player, zone } => {
                let at = self.locate(*player, zone).ok_or(misfit)?;
                self.unseen_count(at).ok_or(misfit)?;
                Ok(())
            }
            ObservedEvent::CardStateChanged { card, state, value } => {
                // The instance state of a Concealed Card is observed in full (ADR-0048).
                let held = if let Some(position) = self.visible_position(*card) {
                    self.cards
                        .get_mut(position)
                        .map(|visible| &mut visible.state)
                } else if let Some(position) = self.concealed_position(*card) {
                    self.concealed
                        .get_mut(position)
                        .map(|concealed| &mut concealed.state)
                } else {
                    None
                };
                let entry = held
                    .ok_or(misfit)?
                    .iter_mut()
                    .find(|(entry, _)| entry == state)
                    .map(|(_, current)| current)
                    .ok_or(misfit)?;
                if entry.field_type() != value.field_type() {
                    return Err(misfit);
                }
                entry.clone_from(value);
                Ok(())
            }
            ObservedEvent::PlayerStateChanged {
                player,
                state,
                value,
            } => {
                let values = self
                    .player_state
                    .iter_mut()
                    .find(|(owner, _)| owner == player)
                    .map(|(_, values)| values)
                    .ok_or(misfit)?;
                let current = values
                    .iter_mut()
                    .find(|(name, _)| name == state)
                    .map(|(_, current)| current)
                    .ok_or(misfit)?;
                if current.field_type() != value.field_type() {
                    return Err(misfit);
                }
                current.clone_from(value);
                Ok(())
            }
            ObservedEvent::TurnBegan { player, turn } => {
                if !self.stack.is_empty() || !self.player_order.contains(*player) {
                    return Err(misfit);
                }
                self.active_player = *player;
                self.turn_number = Some(*turn);
                self.phase = None;
                Ok(())
            }
            ObservedEvent::MomentReached { player, .. } => {
                if !self.player_order.contains(*player) {
                    return Err(misfit);
                }
                Ok(())
            }
            ObservedEvent::PhaseBegan { phase } => {
                if !self.stack.is_empty() || self.turn_number.is_none() {
                    return Err(misfit);
                }
                self.phase = Some(phase.clone());
                Ok(())
            }
            ObservedEvent::DrawFromEmptyZone { player, zone } => {
                let at = self.locate(*player, zone).ok_or(misfit)?;
                let empty = self
                    .view_at(at)
                    .map(|view| match view {
                        ZoneView::Seen(cards) => cards.is_empty(),
                        ZoneView::Unseen { count } => *count == 0,
                    })
                    .ok_or(misfit)?;
                if !empty {
                    return Err(misfit);
                }
                Ok(())
            }
            ObservedEvent::GameEnded { losses } => {
                let outcome =
                    TerminalOutcome::of(&self.player_order, losses).map_err(|_| misfit)?;
                self.outcome = Some(outcome);
                self.pending = None;
                self.stack.clear();
                Ok(())
            }
            ObservedEvent::DecisionPending { decider, kind } => {
                if !self.player_order.contains(*decider) {
                    return Err(misfit);
                }
                self.pending = Some(ObservedPendingDecision {
                    decider: *decider,
                    kind: *kind,
                });
                Ok(())
            }
            ObservedEvent::DecisionAnswered { player, .. } => {
                let pending = self.pending.as_ref().ok_or(misfit)?;
                if pending.decider != *player {
                    return Err(misfit);
                }
                self.pending = None;
                Ok(())
            }
            ObservedEvent::ItemPushed { item } => {
                // A card of the item that is not left is a card the Viewer sees, and the item has
                // not Fizzled yet.
                let sees_every_card = item
                    .bound
                    .iter()
                    .all(|bound| bound.card.is_some_and(|card| self.holds(card)));
                // An ability's card is seen too, and is one of the bound cards.
                let source_fits = match &item.source {
                    ObservedStackSource::Action(_) => true,
                    ObservedStackSource::Ability { card, .. } => {
                        card.is_some_and(|card| self.holds(card))
                            && item.bound.iter().any(|bound| bound.card == *card)
                    }
                };
                if !self.player_order.contains(item.controller) || !sees_every_card || !source_fits
                {
                    return Err(misfit);
                }
                self.stack.push(item.clone());
                Ok(())
            }
            ObservedEvent::LastingEffectBegan { effect } => {
                if !self.holds(effect.card) || !self.player_order.contains(effect.controller) {
                    return Err(misfit);
                }
                self.lasting_effects.push(effect.clone());
                Ok(())
            }
            ObservedEvent::LastingEffectEnded { effect } => {
                let position = self
                    .lasting_effects
                    .iter()
                    .position(|held| held == effect)
                    .ok_or(misfit)?;
                self.lasting_effects.remove(position);
                Ok(())
            }
            ObservedEvent::ItemResolved { item } => self.pop_top(item, false),
            ObservedEvent::ItemFizzled { item } => self.pop_top(item, true),
            ObservedEvent::OpeningItemRebound { param, card, zone } => {
                if !self.holds(*card) {
                    return Err(misfit);
                }
                let opening = self.stack.first_mut().ok_or(misfit)?;
                let bound = opening
                    .bound
                    .iter_mut()
                    .find(|bound| &bound.param == param)
                    .ok_or(misfit)?;
                *bound = ObservedBoundCard {
                    param: param.clone(),
                    zone: zone.clone(),
                    card: Some(*card),
                };
                Ok(())
            }
        }
    }

    /// Pops the top item, which must be `item`, and Fizzle or not as `fizzles` says.
    fn pop_top(
        &mut self,
        item: &ObservedStackItem,
        fizzles: bool,
    ) -> Result<(), ObservedApplyError> {
        let misfit = ObservedApplyError::EventDoesNotFit;
        if self.stack.last() != Some(item) || item.fizzles() != fizzles {
            return Err(misfit);
        }
        self.stack.pop();
        Ok(())
    }

    /// A card the Viewer saw moved: every Stack Item that bound it shows it as gone, and no
    /// Lasting Effect follows it (ADR-0086).
    fn mark_left(&mut self, card: ObservedCard) {
        self.lasting_effects.retain(|effect| effect.card != card);
        for item in &mut self.stack {
            for bound in &mut item.bound {
                if bound.card == Some(card) {
                    bound.card = None;
                }
            }
            if let ObservedStackSource::Ability { card: source, .. } = &mut item.source {
                if *source == Some(card) {
                    *source = None;
                }
            }
        }
    }

    /// Applies `events` in order to a clone of this state and returns the result; this state is
    /// untouched. Stops at the first Observed Event that does not apply.
    pub fn apply_events(
        &self,
        events: &[ObservedEvent],
    ) -> Result<ObservedGameState, ObservedApplyError> {
        let mut next = self.clone();
        for event in events {
            next.apply(event)?;
        }
        Ok(next)
    }

    fn locate(&self, player: PlayerId, zone: &ZoneId) -> Option<ZoneAt> {
        let player_at = self.zones.iter().position(|(owner, _)| *owner == player)?;
        let zone_at = self
            .zones
            .get(player_at)?
            .1
            .iter()
            .position(|held| &held.zone == zone)?;
        Some((player_at, zone_at))
    }

    fn view_at(&self, at: ZoneAt) -> Option<&ZoneView> {
        self.zones
            .get(at.0)?
            .1
            .get(at.1)
            .map(|observed| &observed.view)
    }

    fn view_mut_at(&mut self, at: ZoneAt) -> Option<&mut ZoneView> {
        self.zones
            .get_mut(at.0)?
            .1
            .get_mut(at.1)
            .map(|observed| &mut observed.view)
    }

    /// The Observed Cards of a zone the Viewer sees.
    fn seen_at(&self, at: ZoneAt) -> Option<&Vec<ObservedCard>> {
        match self.view_at(at)? {
            ZoneView::Seen(cards) => Some(cards),
            ZoneView::Unseen { .. } => None,
        }
    }

    /// The count of a zone the Viewer cannot see.
    fn unseen_count(&self, at: ZoneAt) -> Option<u32> {
        match self.view_at(at)? {
            ZoneView::Seen(_) => None,
            ZoneView::Unseen { count } => Some(*count),
        }
    }

    fn push_seen(&mut self, at: ZoneAt, card: ObservedCard) {
        if let Some(ZoneView::Seen(cards)) = self.view_mut_at(at) {
            cards.push(card);
        }
    }

    fn remove_seen(&mut self, at: ZoneAt, card: ObservedCard) {
        if let Some(ZoneView::Seen(cards)) = self.view_mut_at(at) {
            cards.retain(|member| *member != card);
        }
    }

    fn set_unseen_count(&mut self, at: ZoneAt, count: u32) {
        if let Some(ZoneView::Unseen { count: held }) = self.view_mut_at(at) {
            *held = count;
        }
    }

    /// Where a card the Viewer does not see yet goes in `cards`, which stays sorted by handle;
    /// `None` when the Viewer holds the handle already, as a Visible or a Concealed Card.
    fn insertion_point(&self, card: ObservedCard) -> Option<usize> {
        if self.concealed_position(card).is_some() {
            return None;
        }
        self.cards
            .binary_search_by_key(&card, |visible| visible.card)
            .err()
    }

    /// Where a new Concealed Card goes in `concealed`, sorted by handle; `None` when it is held.
    fn concealed_insertion_point(&self, card: ObservedCard) -> Option<usize> {
        self.concealed
            .binary_search_by_key(&card, |concealed| concealed.card)
            .err()
    }

    fn visible_position(&self, card: ObservedCard) -> Option<usize> {
        self.cards
            .binary_search_by_key(&card, |visible| visible.card)
            .ok()
    }

    fn concealed_position(&self, card: ObservedCard) -> Option<usize> {
        self.concealed
            .binary_search_by_key(&card, |concealed| concealed.card)
            .ok()
    }

    /// Whether the Visible Card at `position` belongs to the Viewer.
    fn is_own(&self, position: usize) -> bool {
        self.cards
            .get(position)
            .is_some_and(|visible| Viewer::Player(visible.owner) == self.viewer)
    }

    /// The Visible Card at `position` becomes a Concealed Card of `card_type`, keeping its handle,
    /// owner and instance state, and dropping its Card Definition.
    fn conceal(&mut self, position: usize, card_type: CardTypeId) {
        let visible = self.cards.remove(position);
        let at = self
            .concealed
            .binary_search_by_key(&visible.card, |concealed| concealed.card)
            .unwrap_or_else(|insertion| insertion);
        self.concealed.insert(
            at,
            ConcealedCard {
                card: visible.card,
                owner: visible.owner,
                card_type,
                state: visible.state,
            },
        );
    }

    /// The Concealed Card at `position` becomes a Visible Card of `definition`, face-up, keeping its
    /// handle, owner and instance state.
    fn reveal(&mut self, position: usize, definition: CardId) {
        let concealed = self.concealed.remove(position);
        let at = self
            .cards
            .binary_search_by_key(&concealed.card, |visible| visible.card)
            .unwrap_or_else(|insertion| insertion);
        self.cards.insert(
            at,
            VisibleCard {
                card: concealed.card,
                owner: concealed.owner,
                definition,
                state: concealed.state,
                face: Face::Up,
            },
        );
    }
}

/// What the Viewer sees of one zone: its cards, or only how many there are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedZone {
    zone: ZoneId,
    view: ZoneView,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ZoneView {
    /// The Viewer sees the cards, bottom first.
    Seen(Vec<ObservedCard>),
    /// The Viewer sees only the count: not which cards, nor their order.
    Unseen { count: u32 },
}

impl ObservedZone {
    /// A zone the Viewer sees: its Observed Cards, bottom first.
    pub fn seen(zone: ZoneId, cards: Vec<ObservedCard>) -> Self {
        Self {
            zone,
            view: ZoneView::Seen(cards),
        }
    }

    /// A zone the Viewer cannot see: only how many cards it holds. The count is a `u32`, as the
    /// Card Instance Ids a zone holds are, so no zone of a Game holds more.
    pub fn unseen(zone: ZoneId, count: u32) -> Self {
        Self {
            zone,
            view: ZoneView::Unseen { count },
        }
    }

    /// The zone.
    pub fn zone(&self) -> &ZoneId {
        &self.zone
    }

    /// How many cards the zone holds, whether or not the Viewer sees them.
    pub fn count(&self) -> usize {
        match &self.view {
            ZoneView::Seen(cards) => cards.len(),
            ZoneView::Unseen { count } => usize::try_from(*count).unwrap_or(usize::MAX),
        }
    }

    /// The exact number of cards of a zone the Viewer cannot see; `None` when the Viewer sees the
    /// zone (its cards are then [`cards`](Self::cards)).
    pub fn unseen_count(&self) -> Option<u32> {
        match &self.view {
            ZoneView::Seen(_) => None,
            ZoneView::Unseen { count } => Some(*count),
        }
    }

    /// The Observed Cards of the zone, bottom first; `None` when the Viewer cannot see the zone.
    pub fn cards(&self) -> Option<&[ObservedCard]> {
        match &self.view {
            ZoneView::Seen(cards) => Some(cards),
            ZoneView::Unseen { .. } => None,
        }
    }
}

/// A card the Viewer sees: its Observed Card, its owner, its Card Definition, its instance state as
/// stored and its Face. A face-down card is a Visible Card to its owner only; to any other Viewer it
/// is a [`ConcealedCard`]. Fields of the definition are read from the catalog, and Derived Reads
/// are asked of the Ruleset; neither is held here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleCard {
    card: ObservedCard,
    owner: PlayerId,
    definition: CardId,
    state: Vec<(StateName, FieldValue)>,
    face: Face,
}

impl VisibleCard {
    /// A Visible Card with these facts, for the Wire Format's reader (ADR-0056). It validates
    /// nothing.
    pub fn new(
        card: ObservedCard,
        owner: PlayerId,
        definition: CardId,
        state: Vec<(StateName, FieldValue)>,
        face: Face,
    ) -> Self {
        Self {
            card,
            owner,
            definition,
            state,
            face,
        }
    }

    /// The Observed Card the Viewer holds for it.
    pub fn card(&self) -> ObservedCard {
        self.card
    }

    /// The Player who owns the card.
    pub fn owner(&self) -> PlayerId {
        self.owner
    }

    /// The Card Definition it was made from.
    pub fn definition(&self) -> &CardId {
        &self.definition
    }

    /// The instance state in the order of the card type's schema.
    pub fn state(&self) -> &[(StateName, FieldValue)] {
        &self.state
    }

    /// Which way the card faces. `Down` only for a card of the Viewer's own.
    pub fn face(&self) -> Face {
        self.face
    }
}

/// A face-down card in a public zone, as a Viewer other than its owner observes it (ADR-0048): the
/// Observed Card the Viewer holds, its owner, its card type, its Face (always down) and its
/// instance state, never its Card Definition or its fields. Derived Reads of it fail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConcealedCard {
    card: ObservedCard,
    owner: PlayerId,
    card_type: CardTypeId,
    state: Vec<(StateName, FieldValue)>,
}

impl ConcealedCard {
    /// A Concealed Card with these facts, for the Wire Format's reader (ADR-0056). It validates
    /// nothing; its Face is always down.
    pub fn new(
        card: ObservedCard,
        owner: PlayerId,
        card_type: CardTypeId,
        state: Vec<(StateName, FieldValue)>,
    ) -> Self {
        Self {
            card,
            owner,
            card_type,
            state,
        }
    }

    /// The Observed Card the Viewer holds for it.
    pub fn card(&self) -> ObservedCard {
        self.card
    }

    /// The Player who owns the card.
    pub fn owner(&self) -> PlayerId {
        self.owner
    }

    /// The card type of the card, which the Viewer knows: it has the instance state of that type.
    pub fn card_type(&self) -> &CardTypeId {
        &self.card_type
    }

    /// Which way the card faces: always down.
    pub fn face(&self) -> Face {
        Face::Down
    }

    /// The instance state in the order of the card type's schema.
    pub fn state(&self) -> &[(StateName, FieldValue)] {
        &self.state
    }
}

/// The Observed GameState of `state` for the Viewer of `observer`.
pub(super) fn observe(
    ruleset: &DeclarativeRuleset,
    observer: &Observer,
    state: &GameState,
) -> Result<ObservedGameState, ObservationError> {
    let viewer = observer.viewer();
    let Viewer::Player(me) = viewer;
    if !state.player_order().contains(me) {
        return Err(ObservationError::UnknownViewer { viewer });
    }

    let mut zones = Vec::new();
    let mut seen_total = 0usize;
    for &owner in state.player_order().players() {
        let held = state
            .zones(owner)
            .ok_or(ObservationError::ObserverOutOfStep)?;
        let mut observed = Vec::new();
        for stored in held {
            let view = if sees(ruleset, viewer, owner, stored.zone())? {
                let mut handles = Vec::new();
                for &id in stored.cards() {
                    let handle = observer
                        .observed_card(id)
                        .ok_or(ObservationError::ObserverOutOfStep)?;
                    handles.push(handle);
                }
                seen_total = seen_total
                    .checked_add(handles.len())
                    .ok_or(ObservationError::ObserverOutOfStep)?;
                ZoneView::Seen(handles)
            } else {
                ZoneView::Unseen {
                    count: u32::try_from(stored.cards().len())
                        .map_err(|_| ObservationError::ObserverOutOfStep)?,
                }
            };
            observed.push(ObservedZone {
                zone: stored.zone().clone(),
                view,
            });
        }
        zones.push((owner, observed));
    }
    // Every seen card has a handle, so the handles of the seen cards are distinct; the Observer
    // holds no other.
    if seen_total != observer.held() {
        return Err(ObservationError::ObserverOutOfStep);
    }

    let mut stack = Vec::with_capacity(state.stack().len());
    for item in state.stack() {
        stack.push(observed_item(observer, item)?);
    }

    let mut cards = Vec::new();
    let mut concealed = Vec::new();
    for (handle, id) in observer.held_cards() {
        let instance = state.card(id).ok_or(ObservationError::ObserverOutOfStep)?;
        let at = state
            .zone_of(id)
            .ok_or(ObservationError::ObserverOutOfStep)?;
        if conceals(ruleset, viewer, instance.owner(), at, instance.face())? {
            let card_type = ruleset
                .catalog()
                .card(instance.definition())
                .ok_or(ObservationError::ObserverOutOfStep)?
                .card_type()
                .clone();
            concealed.push(ConcealedCard {
                card: handle,
                owner: instance.owner(),
                card_type,
                state: instance.state().to_vec(),
            });
        } else {
            cards.push(VisibleCard {
                card: handle,
                owner: instance.owner(),
                definition: instance.definition().clone(),
                state: instance.state().to_vec(),
                face: instance.face(),
            });
        }
    }

    // A card the Viewer does not hold shows no Lasting Effect.
    let lasting_effects = state
        .lasting_effects()
        .iter()
        .filter_map(|effect| {
            observer
                .observed_card(effect.card)
                .map(|card| observed_lasting_effect(card, effect))
        })
        .collect();

    Ok(ObservedGameState {
        lasting_effects,
        viewer,
        player_order: state.player_order().clone(),
        active_player: state.active_player(),
        turn_number: state.turn_number(),
        phase: state.phase().cloned(),
        outcome: state.outcome().cloned(),
        pending: state
            .pending_decision()
            .map(|pending| ObservedPendingDecision {
                decider: pending.decider(),
                kind: pending.kind(),
            }),
        stack,
        player_state: state
            .player_order()
            .players()
            .iter()
            .map(|&player| {
                (
                    player,
                    state.player_state(player).unwrap_or_default().to_vec(),
                )
            })
            .collect(),
        zones,
        cards,
        concealed,
    })
}
