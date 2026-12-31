//! The declarative GameState and Event Application.
//!
//! The fields are private and [`GameState::apply`] is the only function that changes a GameState
//! (ADR-0010). A zone is a list; its top is the end of the list.

use std::fmt;
use std::sync::Arc;

use super::decision::PendingDecision;
use super::event::Event;
use super::lasting::LastingEffect;
use super::stack::{BoundCard, StackItem};
use crate::card_catalog::CardId;
use crate::player::{PlayerId, PlayerOrder};
use crate::random::RandomState;
use crate::ruleset_definition::{
    Face, FieldType, FieldValue, ParamName, PhaseId, PlayerStateId, PlayerStateSchema, StateName,
    WinConditionId, ZoneId,
};
use crate::turn::TurnNumber;

/// The identity of a card instance, unique within one Game. Ids are dense from 0, in creation
/// order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CardInstanceId(pub u32);

/// A card in a running Game: its owner, the Card Definition it was made from, and its mutable
/// instance state. Where it is lives in the GameState's zones, not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardInstance {
    id: CardInstanceId,
    owner: PlayerId,
    definition: CardId,
    /// Shared between a GameState and its clones; an Event that changes it copies it first
    /// (ADR-0021), so a clone never sees a change made to another GameState.
    state: Arc<Vec<(StateName, FieldValue)>>,
    /// Which way the card faces; every card is created `Up` (ADR-0047).
    face: Face,
}

impl CardInstance {
    /// Which way the card faces. It changes only by `CardMovedFaceDown` and `CardTurned`; a
    /// `CardMoved` lands the card face-up (ADR-0047).
    pub fn face(&self) -> Face {
        self.face
    }

    /// The id of this instance.
    pub fn id(&self) -> CardInstanceId {
        self.id
    }

    /// The Player who owns this card for the whole Game.
    pub fn owner(&self) -> PlayerId {
        self.owner
    }

    /// The immutable Card Definition this instance was made from.
    pub fn definition(&self) -> &CardId {
        &self.definition
    }

    /// The instance state in the order of the card type's schema.
    pub fn state(&self) -> &[(StateName, FieldValue)] {
        &self.state
    }

    /// The value of the instance-state entry `name`, if the card type has one.
    pub fn state_value(&self, name: &StateName) -> Option<&FieldValue> {
        self.state
            .iter()
            .find(|(entry, _)| entry == name)
            .map(|(_, value)| value)
    }
}

/// The cards of one zone of one Player, bottom first: the last card is the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneCards {
    zone: ZoneId,
    cards: Vec<CardInstanceId>,
}

impl ZoneCards {
    /// The zone these cards are in.
    pub fn zone(&self) -> &ZoneId {
        &self.zone
    }

    /// The cards, bottom first.
    pub fn cards(&self) -> &[CardInstanceId] {
        &self.cards
    }
}

/// Why a Player lost: a win condition of the ruleset held for them (ADR-0014), or they conceded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LossReason {
    /// The id of the win condition that made them lose.
    WinCondition(WinConditionId),
    /// The Player took the Action Concede. It is no win condition, so no ruleset declares it.
    Conceded,
}

impl LossReason {
    /// The id of the win condition that made the Player lose, or `None` for a concession.
    pub fn win_condition(&self) -> Option<&WinConditionId> {
        match self {
            Self::WinCondition(id) => Some(id),
            Self::Conceded => None,
        }
    }
}

/// A Player who lost, and why (ADR-0014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loss {
    pub player: PlayerId,
    pub reason: LossReason,
}

/// How a Game ended: who lost and why, and who won. It is built only by applying `GameEnded`
/// (ADR-0014), so its winners are always the Players who did not lose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalOutcome {
    winners: Vec<PlayerId>,
    losses: Vec<Loss>,
}

impl TerminalOutcome {
    /// The Players who did not lose, in seat order. Empty for a drawn game.
    pub fn winners(&self) -> &[PlayerId] {
        &self.winners
    }

    /// The losses, one per Player who lost, in seat order.
    pub fn losses(&self) -> &[Loss] {
        &self.losses
    }

    /// Whether every Player lost at the same time, so nobody won.
    pub fn is_drawn_game(&self) -> bool {
        self.winners.is_empty()
    }

    /// The Terminal Outcome of a Game of `players` that ends with `losses`: the winners are the
    /// Players who did not lose. Shared by `GameState::apply` and the Observed GameState's apply
    /// (ADR-0029), so both reject the same losses, and by the Wire Format's reader, which rebuilds
    /// the outcome from the Player order and the losses (ADR-0056).
    pub fn of(players: &PlayerOrder, losses: &[Loss]) -> Result<TerminalOutcome, ApplyError> {
        if losses.is_empty() {
            return Err(ApplyError::NoLoser);
        }
        let seats = players.players();
        let mut previous: Option<usize> = None;
        for loss in losses {
            let Some(seat) = seats.iter().position(|&member| member == loss.player) else {
                return Err(ApplyError::UnknownPlayer {
                    player: loss.player,
                });
            };
            if previous.is_some_and(|before| seat <= before) {
                return Err(ApplyError::LosersOutOfSeatOrder {
                    player: loss.player,
                });
            }
            previous = Some(seat);
        }
        let winners = seats
            .iter()
            .copied()
            .filter(|player| !losses.iter().any(|loss| loss.player == *player))
            .collect();
        Ok(TerminalOutcome {
            winners,
            losses: losses.to_vec(),
        })
    }
}

/// The complete state of one declarative Game: Players by seat, the Active Player, the Turn Number
/// and phase, each Player's zones and Player state, every card instance, the Random State, the
/// Pending Decision while a Resolution or setup is paused and, once the Game has ended, its Terminal
/// Outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameState {
    player_order: PlayerOrder,
    active_player: PlayerId,
    turn_number: Option<TurnNumber>,
    phase: Option<PhaseId>,
    zones: Vec<(PlayerId, Vec<ZoneCards>)>,
    /// The Player state of each Player in seat order, each in the order of the ruleset's
    /// Player-State Schemas (ADR-0041).
    player_state: Vec<(PlayerId, Vec<(PlayerStateId, FieldValue)>)>,
    cards: Vec<CardInstance>,
    random_state: RandomState,
    outcome: Option<TerminalOutcome>,
    /// The decision a Resolution or setup is paused at, if any (ADR-0033, ADR-0092).
    pending: Option<PendingDecision>,
    /// The Stack Items waiting to resolve, bottom first (ADR-0037). A Response Window is open
    /// exactly while it is not empty.
    stack: Vec<StackItem>,
    /// The Lasting Effects, in the order they began (ADR-0086).
    pub(super) lasting_effects: Vec<LastingEffect>,
}

/// Why an Event cannot be applied. The GameState is unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyError {
    /// The Event names a Player who is not in the Game.
    UnknownPlayer { player: PlayerId },
    /// The Event names a zone the Player does not have.
    UnknownZone { player: PlayerId, zone: ZoneId },
    /// A created card's id is not the next unused id.
    CardIdOutOfSequence { found: CardInstanceId },
    /// The card is not in the named zone of the named Player.
    CardNotInZone {
        card: CardInstanceId,
        player: PlayerId,
        zone: ZoneId,
    },
    /// A shuffle's order is not a permutation of the cards in the zone.
    NotAPermutation { player: PlayerId, zone: ZoneId },
    /// The Event names a card instance that does not exist.
    UnknownCard { card: CardInstanceId },
    /// The card has no instance-state entry named `state`.
    UnknownState {
        card: CardInstanceId,
        state: StateName,
    },
    /// The new value of the state is not of the type of its current value.
    StateTypeMismatch {
        card: CardInstanceId,
        state: StateName,
        expected: FieldType,
        found: FieldType,
    },
    /// A draw-from-empty fact names a zone that holds cards.
    ZoneNotEmpty { player: PlayerId, zone: ZoneId },
    /// The Player has no Player state named `state` (ADR-0041).
    UnknownPlayerState {
        player: PlayerId,
        state: PlayerStateId,
    },
    /// The new value of the Player state is not of the type of its current value.
    PlayerStateTypeMismatch {
        player: PlayerId,
        state: PlayerStateId,
        expected: FieldType,
        found: FieldType,
    },
    /// A phase began, but no Turn has begun.
    NoTurnInProgress,
    /// The Game has ended: no Event applies after `GameEnded`.
    GameAlreadyEnded,
    /// `GameEnded` names no loser.
    NoLoser,
    /// `GameEnded` lists `player` at or before the position of the loser before them in seat
    /// order: a Player listed twice, or the losses not in seat order.
    LosersOutOfSeatOrder { player: PlayerId },
    /// A decision became pending while another one is (ADR-0033).
    DecisionAlreadyPending,
    /// A decision was answered, but none is pending.
    NoDecisionPending,
    /// The decision was answered by `player`, but `decider` is the one asked.
    AnswerFromAnotherPlayer { player: PlayerId, decider: PlayerId },
    /// An Event other than `DecisionAnswered` and `GameEnded` was applied while a decision is
    /// pending: the Resolution or setup is paused and nothing else happens until it is answered.
    DecisionPending,
    /// An item resolved or Fizzled, but the Stack is empty (ADR-0037).
    StackEmpty,
    /// An item resolved or Fizzled, but it is not the top item of the Stack, or differs from it.
    NotTopItem,
    /// The flags of the item disagree with the Event: `ItemFizzled` of an item that does not
    /// Fizzle, `ItemResolved` of one that does, or `ItemPushed` of one that already has a card that
    /// left.
    FizzleMismatch,
    /// A Turn or a phase began while the Stack is not empty: a window closes before the Turn goes
    /// on.
    StackNotEmpty,
    /// A rebind names a param the Opening Item, the bottom Stack Item, does not bind (ADR-0074).
    RebindParamNotBound { param: ParamName },
    /// `LastingEffectEnded` names a Lasting Effect that is not on the card (ADR-0086).
    LastingEffectNotFound { card: CardInstanceId },
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownPlayer { player } => write!(f, "Player {} is not in the Game", player.0),
            Self::UnknownZone { player, zone } => {
                write!(f, "Player {} has no zone `{}`", player.0, zone.as_str())
            }
            Self::CardIdOutOfSequence { found } => {
                write!(f, "card instance id {} is not the next unused id", found.0)
            }
            Self::CardNotInZone { card, player, zone } => write!(
                f,
                "card instance {} is not in zone `{}` of Player {}",
                card.0,
                zone.as_str(),
                player.0
            ),
            Self::NotAPermutation { player, zone } => write!(
                f,
                "the new order is not a permutation of zone `{}` of Player {}",
                zone.as_str(),
                player.0
            ),
            Self::UnknownCard { card } => write!(f, "card instance {} does not exist", card.0),
            Self::UnknownState { card, state } => write!(
                f,
                "card instance {} has no state `{}`",
                card.0,
                state.as_str()
            ),
            Self::StateTypeMismatch {
                card,
                state,
                expected,
                found,
            } => write!(
                f,
                "the state `{}` of card instance {} is {expected:?}, not {found:?}",
                state.as_str(),
                card.0
            ),
            Self::ZoneNotEmpty { player, zone } => write!(
                f,
                "zone `{}` of Player {} is not empty",
                zone.as_str(),
                player.0
            ),
            Self::UnknownPlayerState { player, state } => {
                write!(f, "Player {} has no state `{}`", player.0, state.as_str())
            }
            Self::PlayerStateTypeMismatch {
                player,
                state,
                expected,
                found,
            } => write!(
                f,
                "the state `{}` of Player {} is {expected:?}, not {found:?}",
                state.as_str(),
                player.0
            ),
            Self::NoTurnInProgress => write!(f, "no Turn is in progress"),
            Self::GameAlreadyEnded => write!(f, "the Game has already ended"),
            Self::NoLoser => write!(f, "a Game cannot end without a loser"),
            Self::LosersOutOfSeatOrder { player } => write!(
                f,
                "Player {} is not listed after the previous loser in seat order",
                player.0
            ),
            Self::DecisionAlreadyPending => write!(f, "a decision is already pending"),
            Self::NoDecisionPending => write!(f, "no decision is pending"),
            Self::AnswerFromAnotherPlayer { player, decider } => write!(
                f,
                "Player {} answered, but the decision is Player {}'s",
                player.0, decider.0
            ),
            Self::DecisionPending => write!(f, "a decision is pending: only its Answer applies"),
            Self::StackEmpty => write!(f, "the Stack is empty"),
            Self::NotTopItem => write!(f, "the item is not the top item of the Stack"),
            Self::FizzleMismatch => {
                write!(f, "the item's Fizzle state does not fit the Event")
            }
            Self::StackNotEmpty => write!(f, "the Stack is not empty"),
            Self::RebindParamNotBound { param } => write!(
                f,
                "the Opening Item binds no param `{}` to rebind",
                param.as_str()
            ),
            Self::LastingEffectNotFound { card } => {
                write!(f, "card instance {} has no such Lasting Effect", card.0)
            }
        }
    }
}

impl std::error::Error for ApplyError {}

impl GameState {
    /// The Empty GameState: every Player has every zone, all empty, every Player-State Schema at
    /// its `init`, and there are no card instances.
    pub(super) fn empty(
        player_order: PlayerOrder,
        active_player: PlayerId,
        zones: &[ZoneId],
        player_state: &[PlayerStateSchema],
        random_state: RandomState,
    ) -> GameState {
        let initial: Vec<(PlayerStateId, FieldValue)> = player_state
            .iter()
            .map(|schema| (schema.id().clone(), schema.init().clone()))
            .collect();
        let player_state = player_order
            .players()
            .iter()
            .map(|&player| (player, initial.clone()))
            .collect();
        let zones = player_order
            .players()
            .iter()
            .map(|&player| {
                let held = zones
                    .iter()
                    .map(|zone| ZoneCards {
                        zone: zone.clone(),
                        cards: Vec::new(),
                    })
                    .collect();
                (player, held)
            })
            .collect();
        GameState {
            player_order,
            active_player,
            turn_number: None,
            phase: None,
            zones,
            player_state,
            cards: Vec::new(),
            random_state,
            outcome: None,
            pending: None,
            stack: Vec::new(),
            lasting_effects: Vec::new(),
        }
    }

    /// The Players in seat order.
    pub fn player_order(&self) -> &PlayerOrder {
        &self.player_order
    }

    /// The Player whose Turn it is.
    pub fn active_player(&self) -> PlayerId {
        self.active_player
    }

    /// The Turn Number of the Turn in progress; `None` before the first Turn has begun (in the
    /// Empty GameState, while setup waits for a Player, or in a Game whose ruleset has no turn).
    pub fn turn_number(&self) -> Option<TurnNumber> {
        self.turn_number
    }

    /// The phase of the Turn in progress that began last; `None` when no phase has begun.
    pub fn phase(&self) -> Option<&PhaseId> {
        self.phase.as_ref()
    }

    /// The zones of `player` in declared order; `None` for a Player not in the Game.
    pub fn zones(&self, player: PlayerId) -> Option<&[ZoneCards]> {
        self.zones
            .iter()
            .find(|(owner, _)| *owner == player)
            .map(|(_, zones)| zones.as_slice())
    }

    /// The cards of one zone of `player`, bottom first (the top is the last card); `None` for an
    /// unknown Player or zone.
    pub fn zone(&self, player: PlayerId, zone: &ZoneId) -> Option<&[CardInstanceId]> {
        self.zones(player)?
            .iter()
            .find(|held| &held.zone == zone)
            .map(|held| held.cards.as_slice())
    }

    /// The zone of its owner that holds `card`; `None` for a card that does not exist. It is
    /// derived from the zones: a card instance does not store its location.
    pub fn zone_of(&self, card: CardInstanceId) -> Option<&ZoneId> {
        let owner = self.card(card)?.owner;
        self.zones(owner)?
            .iter()
            .find(|held| held.cards.contains(&card))
            .map(|held| &held.zone)
    }

    /// The Player state of `player` in the order of the ruleset's Player-State Schemas (ADR-0041);
    /// `None` for a Player not in the Game.
    pub fn player_state(&self, player: PlayerId) -> Option<&[(PlayerStateId, FieldValue)]> {
        self.player_state
            .iter()
            .find(|(owner, _)| *owner == player)
            .map(|(_, values)| values.as_slice())
    }

    /// The value of the Player state `state` of `player`; `None` for an unknown Player or state.
    pub fn player_state_value(
        &self,
        player: PlayerId,
        state: &PlayerStateId,
    ) -> Option<&FieldValue> {
        self.player_state(player)?
            .iter()
            .find(|(name, _)| name == state)
            .map(|(_, value)| value)
    }

    /// The opponent of `player`: the first Player in seat order other than `player`, the rule of
    /// Priority and of `decider: opponent`. It is the one opponent of a Game of 2 Players.
    pub(crate) fn opponent_of(&self, player: PlayerId) -> Option<PlayerId> {
        self.player_order
            .players()
            .iter()
            .copied()
            .find(|&other| other != player)
    }

    /// Every card instance, in id order.
    pub fn cards(&self) -> &[CardInstance] {
        &self.cards
    }

    /// The card instance with `id`.
    pub fn card(&self, id: CardInstanceId) -> Option<&CardInstance> {
        let position = usize::try_from(id.0).ok()?;
        self.cards.get(position)
    }

    /// The Random State, advanced by every shuffle.
    pub fn random_state(&self) -> &RandomState {
        &self.random_state
    }

    /// The Terminal Outcome; `None` while the Game is on.
    pub fn outcome(&self) -> Option<&TerminalOutcome> {
        self.outcome.as_ref()
    }

    /// The decision a Resolution or setup is paused at; `None` when nothing is pending.
    pub fn pending_decision(&self) -> Option<&PendingDecision> {
        self.pending.as_ref()
    }

    /// The Stack Items waiting to resolve, bottom first; empty when no Response Window is open.
    pub fn stack(&self) -> &[StackItem] {
        &self.stack
    }

    /// The Player with Priority: the first Player in seat order other than the controller of the
    /// top item, the same rule as `decider: opponent`; `None` when the Stack is empty. It is
    /// derived, never stored.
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
            .map(PendingDecision::decider)
            .or_else(|| self.priority())
            .unwrap_or(self.active_player)
    }

    /// The single function through which a GameState changes.
    ///
    /// Atomic: the Event is fully checked first, so on `Err` the state is unchanged. Once the Game
    /// has ended no Event applies. `GameEnded` only records what the Ruleset decided, which
    /// Players lost; it holds no win-condition logic.
    pub fn apply(&mut self, event: &Event) -> Result<(), ApplyError> {
        if self.outcome.is_some() {
            return Err(ApplyError::GameAlreadyEnded);
        }
        // While a decision is pending the Resolution, or setup, is paused: only its Answer, or the
        // end of the Game, applies.
        if self.pending.is_some() {
            match event {
                Event::DecisionAnswered { .. } | Event::GameEnded { .. } => {}
                Event::DecisionPending { .. } => return Err(ApplyError::DecisionAlreadyPending),
                _ => return Err(ApplyError::DecisionPending),
            }
        }
        match event {
            Event::CardCreated {
                card,
                owner,
                definition,
                zone,
                state,
            } => {
                self.require_zone(*owner, zone)?;
                if usize::try_from(card.0).ok() != Some(self.cards.len()) {
                    return Err(ApplyError::CardIdOutOfSequence { found: *card });
                }
                self.cards.push(CardInstance {
                    id: *card,
                    owner: *owner,
                    definition: definition.clone(),
                    state: Arc::new(state.clone()),
                    face: Face::Up,
                });
                if let Some(held) = self.zone_mut(*owner, zone) {
                    held.cards.push(*card);
                }
                Ok(())
            }
            Event::CardMoved {
                card,
                player,
                from,
                to,
            } => {
                let in_from = self.require_zone(*player, from)?;
                self.require_zone(*player, to)?;
                if !in_from.contains(card) {
                    return Err(ApplyError::CardNotInZone {
                        card: *card,
                        player: *player,
                        zone: from.clone(),
                    });
                }
                self.relocate(*card, *player, from, to, Face::Up);
                Ok(())
            }
            Event::CardMovedFaceDown {
                card,
                player,
                from,
                to,
            } => {
                let in_from = self.require_zone(*player, from)?;
                self.require_zone(*player, to)?;
                if !in_from.contains(card) {
                    return Err(ApplyError::CardNotInZone {
                        card: *card,
                        player: *player,
                        zone: from.clone(),
                    });
                }
                self.relocate(*card, *player, from, to, Face::Down);
                Ok(())
            }
            Event::CardTurned { card, face } => {
                let instance = usize::try_from(card.0)
                    .ok()
                    .and_then(|position| self.cards.get_mut(position))
                    .ok_or(ApplyError::UnknownCard { card: *card })?;
                instance.face = *face;
                Ok(())
            }
            Event::ZoneShuffled {
                player,
                zone,
                order,
                random_state,
            } => {
                let current = self.require_zone(*player, zone)?;
                let mut before = current.to_vec();
                let mut after = order.clone();
                before.sort();
                after.sort();
                if before != after {
                    return Err(ApplyError::NotAPermutation {
                        player: *player,
                        zone: zone.clone(),
                    });
                }
                if let Some(held) = self.zone_mut(*player, zone) {
                    held.cards.clone_from(order);
                }
                self.random_state = random_state.clone();
                Ok(())
            }
            Event::TurnBegan { player, turn } => {
                if !self.stack.is_empty() {
                    return Err(ApplyError::StackNotEmpty);
                }
                if !self.player_order.contains(*player) {
                    return Err(ApplyError::UnknownPlayer { player: *player });
                }
                self.active_player = *player;
                self.turn_number = Some(*turn);
                self.phase = None;
                Ok(())
            }
            Event::MomentReached { player, .. } => {
                if !self.player_order.contains(*player) {
                    return Err(ApplyError::UnknownPlayer { player: *player });
                }
                Ok(())
            }
            Event::PhaseBegan { phase } => {
                if !self.stack.is_empty() {
                    return Err(ApplyError::StackNotEmpty);
                }
                if self.turn_number.is_none() {
                    return Err(ApplyError::NoTurnInProgress);
                }
                self.phase = Some(phase.clone());
                Ok(())
            }
            Event::CardStateChanged { card, state, value } => {
                let instance = usize::try_from(card.0)
                    .ok()
                    .and_then(|position| self.cards.get_mut(position))
                    .ok_or(ApplyError::UnknownCard { card: *card })?;
                // Check first, copy only when the value really changes: a rejected Event leaves the
                // state, and the sharing, untouched.
                let Some((position, expected)) = instance
                    .state
                    .iter()
                    .enumerate()
                    .find(|(_, (name, _))| name == state)
                    .map(|(position, (_, current))| (position, current.field_type()))
                else {
                    return Err(ApplyError::UnknownState {
                        card: *card,
                        state: state.clone(),
                    });
                };
                if expected != value.field_type() {
                    return Err(ApplyError::StateTypeMismatch {
                        card: *card,
                        state: state.clone(),
                        expected,
                        found: value.field_type(),
                    });
                }
                if let Some((_, current)) = Arc::make_mut(&mut instance.state).get_mut(position) {
                    current.clone_from(value);
                }
                Ok(())
            }
            Event::PlayerStateChanged {
                player,
                state,
                value,
            } => {
                let Some((_, values)) = self
                    .player_state
                    .iter_mut()
                    .find(|(owner, _)| owner == player)
                else {
                    return Err(ApplyError::UnknownPlayer { player: *player });
                };
                let Some((_, current)) = values.iter_mut().find(|(name, _)| name == state) else {
                    return Err(ApplyError::UnknownPlayerState {
                        player: *player,
                        state: state.clone(),
                    });
                };
                if current.field_type() != value.field_type() {
                    return Err(ApplyError::PlayerStateTypeMismatch {
                        player: *player,
                        state: state.clone(),
                        expected: current.field_type(),
                        found: value.field_type(),
                    });
                }
                current.clone_from(value);
                Ok(())
            }
            Event::DrawFromEmptyZone { player, zone } => {
                if !self.require_zone(*player, zone)?.is_empty() {
                    return Err(ApplyError::ZoneNotEmpty {
                        player: *player,
                        zone: zone.clone(),
                    });
                }
                Ok(())
            }
            Event::GameEnded { losses } => {
                self.outcome = Some(TerminalOutcome::of(&self.player_order, losses)?);
                self.pending = None;
                self.stack.clear();
                Ok(())
            }
            Event::DecisionPending {
                decider,
                kind,
                paused,
            } => {
                if !self.player_order.contains(*decider) {
                    return Err(ApplyError::UnknownPlayer { player: *decider });
                }
                self.pending = Some(PendingDecision::new(*decider, *kind, paused.clone()));
                Ok(())
            }
            Event::DecisionAnswered { player, .. } => {
                let Some(pending) = &self.pending else {
                    return Err(ApplyError::NoDecisionPending);
                };
                if pending.decider() != *player {
                    return Err(ApplyError::AnswerFromAnotherPlayer {
                        player: *player,
                        decider: pending.decider(),
                    });
                }
                self.pending = None;
                Ok(())
            }
            Event::ItemPushed { item } => {
                if !self.player_order.contains(item.controller) {
                    return Err(ApplyError::UnknownPlayer {
                        player: item.controller,
                    });
                }
                for bound in &item.bound {
                    let owner = self
                        .card(bound.card)
                        .ok_or(ApplyError::UnknownCard { card: bound.card })?
                        .owner;
                    let in_zone = self.require_zone(owner, &bound.zone)?.contains(&bound.card);
                    if !in_zone {
                        return Err(ApplyError::CardNotInZone {
                            card: bound.card,
                            player: owner,
                            zone: bound.zone.clone(),
                        });
                    }
                }
                if item.fizzles() {
                    return Err(ApplyError::FizzleMismatch);
                }
                self.stack.push(item.clone());
                Ok(())
            }
            Event::ItemResolved { item } => {
                self.pop_top(item, false)?;
                Ok(())
            }
            Event::ItemFizzled { item } => {
                self.pop_top(item, true)?;
                Ok(())
            }
            Event::OpeningItemRebound { param, card, zone } => {
                let opening = self.stack.first().ok_or(ApplyError::StackEmpty)?;
                if !opening.bound.iter().any(|bound| &bound.param == param) {
                    return Err(ApplyError::RebindParamNotBound {
                        param: param.clone(),
                    });
                }
                let owner = self
                    .card(*card)
                    .ok_or(ApplyError::UnknownCard { card: *card })?
                    .owner;
                if !self.require_zone(owner, zone)?.contains(card) {
                    return Err(ApplyError::CardNotInZone {
                        card: *card,
                        player: owner,
                        zone: zone.clone(),
                    });
                }
                if let Some(bound) = self
                    .stack
                    .first_mut()
                    .and_then(|item| item.bound.iter_mut().find(|bound| &bound.param == param))
                {
                    *bound = BoundCard {
                        param: param.clone(),
                        card: *card,
                        zone: zone.clone(),
                        left: false,
                    };
                }
                Ok(())
            }
            Event::LastingEffectBegan { effect } => {
                if self.card(effect.card).is_none() {
                    return Err(ApplyError::UnknownCard { card: effect.card });
                }
                if !self.player_order.contains(effect.controller) {
                    return Err(ApplyError::UnknownPlayer {
                        player: effect.controller,
                    });
                }
                self.lasting_effects.push(effect.clone());
                Ok(())
            }
            Event::LastingEffectEnded { effect } => {
                let Some(position) = self.lasting_effects.iter().position(|held| held == effect)
                else {
                    return Err(ApplyError::LastingEffectNotFound { card: effect.card });
                };
                self.lasting_effects.remove(position);
                Ok(())
            }
        }
    }

    /// Takes `card`, which the caller checked is in `from`, out of it and puts it on the Top of `to`
    /// with `face`. The card left, even if it comes back: every item that bound it will Fizzle.
    fn relocate(
        &mut self,
        card: CardInstanceId,
        player: PlayerId,
        from: &ZoneId,
        to: &ZoneId,
        face: Face,
    ) {
        if let Some(held) = self.zone_mut(player, from) {
            held.cards.retain(|member| *member != card);
        }
        if let Some(held) = self.zone_mut(player, to) {
            held.cards.push(card);
        }
        if let Some(instance) = usize::try_from(card.0)
            .ok()
            .and_then(|position| self.cards.get_mut(position))
        {
            instance.face = face;
        }
        for item in &mut self.stack {
            for bound in &mut item.bound {
                if bound.card == card {
                    bound.left = true;
                }
            }
        }
        // A card that changes zone is a new card: no Lasting Effect follows it (ADR-0086).
        self.lasting_effects.retain(|effect| effect.card != card);
    }

    /// Pops the top item of the Stack, which must be `item`; `item` Fizzles for `ItemFizzled` and
    /// does not for `ItemResolved`. Checked before anything changes.
    fn pop_top(&mut self, item: &StackItem, fizzles: bool) -> Result<(), ApplyError> {
        let Some(top) = self.stack.last() else {
            return Err(ApplyError::StackEmpty);
        };
        if top != item {
            return Err(ApplyError::NotTopItem);
        }
        if item.fizzles() != fizzles {
            return Err(ApplyError::FizzleMismatch);
        }
        self.stack.pop();
        Ok(())
    }

    /// Applies `events` in order to a clone of this state and returns the result; this state is
    /// untouched. Stops at the first Event that is rejected.
    pub fn apply_trace(&self, events: &[Event]) -> Result<GameState, ApplyError> {
        let mut next = self.clone();
        for event in events {
            next.apply(event)?;
        }
        Ok(next)
    }

    /// The cards of a zone of a Player, or the error that says which of the two is unknown.
    fn require_zone(
        &self,
        player: PlayerId,
        zone: &ZoneId,
    ) -> Result<&[CardInstanceId], ApplyError> {
        let Some(zones) = self.zones(player) else {
            return Err(ApplyError::UnknownPlayer { player });
        };
        zones
            .iter()
            .find(|held| &held.zone == zone)
            .map(|held| held.cards.as_slice())
            .ok_or_else(|| ApplyError::UnknownZone {
                player,
                zone: zone.clone(),
            })
    }

    fn zone_mut(&mut self, player: PlayerId, zone: &ZoneId) -> Option<&mut ZoneCards> {
        self.zones
            .iter_mut()
            .find(|(owner, _)| *owner == player)?
            .1
            .iter_mut()
            .find(|held| &held.zone == zone)
    }
}
