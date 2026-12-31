//! Observed Events: what one Viewer observes of each Event of a transition (ADR-0029).
//!
//! No variant carries a Card Instance Id or a Random State. A card is named by the Observed Card
//! the Viewer holds for it, and only while the Viewer sees it; what the Viewer cannot see is
//! anonymous (an owner and zones, never a card, never an order). A Concealed Card (a face-down card
//! in a public zone, as a Viewer other than its owner sees it, ADR-0048) is named by its handle too,
//! but no Observed Event carries its Card Definition until it stops being concealed to the Viewer.

use std::fmt;

use super::observed_state::{ObservedGameState, ObservedLastingEffect, ObservedStackItem};
use super::viewer::ObservedCard;
use crate::card_catalog::CardId;
use crate::declarative::decision::DecisionKind;
use crate::declarative::state::Loss;
use crate::player::PlayerId;
use crate::ruleset_definition::{
    ActionId, CardTypeId, Face, FieldValue, MomentId, ParamName, PhaseId, PlayerStateId, StateName,
    ZoneId,
};
use crate::turn::TurnNumber;

/// One Event as a Viewer observes it (ADR-0029). No variant carries a Card Instance Id or a Random
/// State.
///
/// Every move variant keeps the order the Viewer sees: a zone's cards bottom first, the moved card
/// pushed onto the end of `to`, as `CardMoved` does to the GameState.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObservedEvent {
    /// A card was created in a zone the Viewer sees: its new Observed Card, owner, Card Definition
    /// and instance state.
    CardCreated {
        card: ObservedCard,
        owner: PlayerId,
        definition: CardId,
        zone: ZoneId,
        state: Vec<(StateName, FieldValue)>,
    },
    /// A card was created in a zone the Viewer cannot see: only that one was, in whose zone.
    UnseenCardCreated { owner: PlayerId, zone: ZoneId },
    /// A card the Viewer sees, before and after, moved; it keeps its Observed Card.
    CardMoved {
        card: ObservedCard,
        player: PlayerId,
        from: ZoneId,
        to: ZoneId,
    },
    /// A card came into the Viewer's sight: a new Observed Card, with its Card Definition and its
    /// instance state at that point of the transition (the real `CardMoved` carries neither).
    CardMovedIntoSight {
        card: ObservedCard,
        player: PlayerId,
        from: ZoneId,
        to: ZoneId,
        definition: CardId,
        state: Vec<(StateName, FieldValue)>,
    },
    /// A card left the Viewer's sight: its Observed Card is retired and never named again.
    CardMovedOutOfSight {
        card: ObservedCard,
        player: PlayerId,
        from: ZoneId,
        to: ZoneId,
    },
    /// A card the Viewer sees neither before nor after moved: only the owner and the two zones.
    UnseenCardMoved {
        player: PlayerId,
        from: ZoneId,
        to: ZoneId,
    },
    /// A card moved face-down (`CardMovedFaceDown`, ADR-0047) that the Viewer saw before and sees
    /// after, and holds the same handle for: for its owner, a Visible Card that is now face-down,
    /// and for any other Viewer a Concealed Card that was one already (a face-down move between
    /// public zones).
    CardMovedFaceDown {
        card: ObservedCard,
        player: PlayerId,
        from: ZoneId,
        to: ZoneId,
    },
    /// A card came into the sight of its owner face-down: a new Observed Card, with its Card
    /// Definition and its instance state at that point of the transition.
    CardMovedFaceDownIntoSight {
        card: ObservedCard,
        player: PlayerId,
        from: ZoneId,
        to: ZoneId,
        definition: CardId,
        state: Vec<(StateName, FieldValue)>,
    },
    /// A card came into the sight of a Viewer other than its owner face-down: a new Observed Card of
    /// a Concealed Card, with its card type and its instance state at that point, never its Card
    /// Definition.
    ConcealedCardMovedIntoSight {
        card: ObservedCard,
        player: PlayerId,
        from: ZoneId,
        to: ZoneId,
        card_type: CardTypeId,
        state: Vec<(StateName, FieldValue)>,
    },
    /// A card the Viewer held as a Visible Card, in a zone it sees, was moved face-down into a
    /// public zone and so became a Concealed Card to a Viewer other than its owner. The handle is
    /// kept and the Card Definition is dropped from the Observed GameState; `card_type` is what the
    /// Concealed Card keeps of it.
    CardMovedFaceDownConcealed {
        card: ObservedCard,
        player: PlayerId,
        from: ZoneId,
        to: ZoneId,
        card_type: CardTypeId,
    },
    /// A card a Viewer knew the definition of, or its owner, turned in place to `face`. A card turned
    /// down that a Viewer other than its owner knew is `CardTurnedConcealed` instead. A turn to the
    /// Face the card has is observed too, and changes nothing.
    CardTurned { card: ObservedCard, face: Face },
    /// A Visible Card of the Viewer, which is not its owner's, turned face-down in a public zone: it
    /// becomes a Concealed Card under the same handle and its Card Definition is dropped.
    CardTurnedConcealed {
        card: ObservedCard,
        card_type: CardTypeId,
    },
    /// A Concealed Card was turned face-up, the reveal: the same handle, now a Visible Card of
    /// `definition`.
    ConcealedCardTurnedFaceUp {
        card: ObservedCard,
        definition: CardId,
    },
    /// A Concealed Card was moved by a `CardMoved`, which lands its card face-up, into a zone the
    /// Viewer sees: the reveal, under the same handle. (Into a zone it cannot see, it is
    /// `CardMovedOutOfSight` and the definition is not revealed.)
    ConcealedCardMovedFaceUp {
        card: ObservedCard,
        player: PlayerId,
        from: ZoneId,
        to: ZoneId,
        definition: CardId,
    },
    /// A zone the Viewer sees was reordered: its new order, bottom first. Never the Random State.
    ZoneShuffled {
        player: PlayerId,
        zone: ZoneId,
        order: Vec<ObservedCard>,
    },
    /// A zone the Viewer cannot see was reordered: no order, no Random State.
    UnseenZoneShuffled { player: PlayerId, zone: ZoneId },
    /// An instance state of a card the Viewer sees changed. A card the Viewer cannot see produces
    /// no Observed Event.
    CardStateChanged {
        card: ObservedCard,
        state: StateName,
        value: FieldValue,
    },
    /// A Lasting Effect began on a card the Viewer sees (ADR-0086). On a card the Viewer cannot
    /// see it produces no Observed Event.
    LastingEffectBegan { effect: ObservedLastingEffect },
    /// A Lasting Effect of a card the Viewer sees ended (ADR-0086). A card that moves loses its
    /// Lasting Effects with the move, without this Event.
    LastingEffectEnded { effect: ObservedLastingEffect },
    /// A Player state of a Player changed. Player state is fully public (ADR-0041): every Viewer
    /// sees every Player's state, so the Event is observed in full.
    PlayerStateChanged {
        player: PlayerId,
        state: PlayerStateId,
        value: FieldValue,
    },
    /// A Turn began.
    TurnBegan { player: PlayerId, turn: TurnNumber },
    /// A phase began.
    PhaseBegan { phase: PhaseId },
    /// A Moment was reached (ADR-0096).
    MomentReached { player: PlayerId, moment: MomentId },
    /// A draw found the zone empty.
    DrawFromEmptyZone { player: PlayerId, zone: ZoneId },
    /// The Game ended: who lost and why.
    GameEnded { losses: Vec<Loss> },
    /// A decision became pending: who is asked and what kind. Never the Paused Resolution.
    DecisionPending {
        decider: PlayerId,
        kind: DecisionKind,
    },
    /// The Deciding Player answered the pending decision.
    DecisionAnswered {
        player: PlayerId,
        answer: ObservedAnswer,
    },
    /// An Action was pushed onto the Stack, which is fully public (ADR-0037): the whole item.
    ItemPushed { item: ObservedStackItem },
    /// The top item resolved: the item as it was.
    ItemResolved { item: ObservedStackItem },
    /// The top item Fizzled, a card it bound having left: the item as it was.
    ItemFizzled { item: ObservedStackItem },
    /// The Opening Item's Bound Card for `param` was replaced by `card`, in `zone` (ADR-0074). The
    /// Stack is public and the card is in a public zone, so the Viewer holds a handle for it.
    OpeningItemRebound {
        param: ParamName,
        card: ObservedCard,
        zone: ZoneId,
    },
}

/// The Action as a Viewer observes it taken (ADR-0029): the acting Player and, for a Declared
/// Action, the declared action and each card argument as an Observed Card or hidden; for an
/// Answer, its [`ObservedAnswer`]. It is the observed form of the `Action` of a transition, not an
/// Action the Viewer can take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TakenAction {
    Declared {
        player: PlayerId,
        action: ActionId,
        /// One per argument of the Action, in order.
        arguments: Vec<TakenArgument>,
    },
    Answer {
        player: PlayerId,
        answer: ObservedAnswer,
    },
    /// The Player with Priority passed.
    Pass { player: PlayerId },
    /// The Player with Priority in a window, or the Active Player in a Phase Activate (ADR-0076),
    /// used the activated ability of `card` at Ability Index `ability` (ADR-0038). The card was in a public Active Zone, so it is a plain Observed Card: the one
    /// the Viewer holds after the transition, else the one it held before (now retired).
    Activate {
        player: PlayerId,
        card: ObservedCard,
        ability: u32,
    },
    /// The Player conceded (ADR-0093).
    Concede { player: PlayerId },
}

/// An Answer as a Viewer observes it (ADR-0033, ADR-0034, ADR-0092): the index of the option
/// picked, the card picked as the Taken Action rule names a card, or whether the Player redraws.
/// Every Viewer sees every Answer, and a card only as far as it sees the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservedAnswer {
    /// The option at this index.
    Option(u32),
    /// The card picked: the Observed Card the Viewer holds after the transition, else the one it
    /// held before, else hidden. The handle may be one issued later in the same trace.
    Card(TakenArgument),
    /// Whether the Player redraws: every Viewer sees it, and no card (ADR-0092).
    Redraw(bool),
}

/// One card argument of a Taken Action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakenArgument {
    /// The card the Viewer holds after the transition, else the one it held before (now retired).
    Card(ObservedCard),
    /// The Viewer sees the card neither before nor after the transition.
    HiddenCard,
}

/// A transition as a Viewer observes it (ADR-0029), mirroring `Transition`: the Taken Action, the
/// Observed Events in trace order and the next Observed GameState.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedTransition {
    pub action: TakenAction,
    pub events: Vec<ObservedEvent>,
    pub state: ObservedGameState,
}

/// Why an Observed Event cannot be applied to an Observed GameState. It is coarse: the fold needs
/// no Ruleset and no Observer. The Observed GameState is unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservedApplyError {
    /// The Game has ended: no Observed Event applies after `GameEnded`.
    GameAlreadyEnded,
    /// The Observed Event does not fit the Observed GameState: an unknown Player, zone, card or
    /// state, a zone seen or unseen the other way, a count that would go below zero, an order that
    /// is not a permutation, a value of the wrong type, a phase with no Turn, or bad losses.
    EventDoesNotFit,
}

impl fmt::Display for ObservedApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GameAlreadyEnded => write!(f, "the Game has already ended"),
            Self::EventDoesNotFit => {
                write!(f, "the Observed Event does not fit the Observed GameState")
            }
        }
    }
}

impl std::error::Error for ObservedApplyError {}
