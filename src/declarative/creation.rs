//! Game creation: the opening position of a declarative Game.
//!
//! A `redraw` Setup Step asks each selected Player a question, so creation may stop in the middle
//! of setup (ADR-0092): the Opening Position then has a Pending Decision, and no Turn has begun.
//! Each Answer goes on with setup, and the last one runs the rest of it, the first Turn and the win
//! conditions in its own transition.
//!
//! Creation starts from the Empty GameState and applies Events, one at a time, each generated from
//! the state the previous one produced (ADR-0010). First every card of every Deck List is created
//! (seat 0 first; within a seat, the ruleset's Deck Inputs in order, then the Deck List entries in
//! file order, each entry `count` times), then the Setup Steps run (ADR-0011). If the ruleset has a
//! turn, the first Turn then begins and runs until the phase that waits for actions (ADR-0012). The
//! win conditions are then evaluated over the whole creation trace (ADR-0014).

use std::fmt;

use super::action::Rejection;
use super::decision::{DecisionKind, EffectPath, EffectSource, PausedResolution};
use super::event::Event;
use super::execution::{Execution, StepError};
use super::expression;
use super::game_end;
use super::state::{ApplyError, CardInstanceId, GameState};
use super::triggers;
use super::turn_cycle;
use crate::card_catalog::{CardCatalog, CardId};
use crate::deck_list::DeckList;
use crate::player::{PlayerId, PlayerOrder};
use crate::random::{RandomState, Seed};
use crate::ruleset::{EventTrace, Transition};
use crate::ruleset_definition::{
    CardValue, FieldValue, Initializer, PlayerStateId, RulesetDefinition, RulesetId,
    RulesetVersion, SetupCount, SetupStep, StateName, ZoneId,
};

/// A Ruleset that interprets a [`RulesetDefinition`] and a [`CardCatalog`] (ADR-0004, ADR-0005).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclarativeRuleset {
    definition: RulesetDefinition,
    catalog: CardCatalog,
}

/// The outcome of Game creation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameCreation {
    /// The Empty GameState: Players by seat, the Active Player, the Random State of the Seed and
    /// every zone empty.
    pub empty: GameState,
    /// The Opening Position and the Event Trace that, applied to `empty`, produces it. If setup
    /// asks a Player, it is the position at the first question, with a Pending Decision and no
    /// Turn (ADR-0092); else, if the ruleset has a turn, the first Turn has begun and the Game
    /// waits in its action phase.
    pub opening: Transition<GameState, Event>,
}

/// Why a Game cannot be created. The first error wins, in this order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameCreationError {
    /// The catalog was written for another ruleset id or version; these are the catalog's own.
    CatalogForAnotherRuleset {
        ruleset: RulesetId,
        ruleset_version: RulesetVersion,
    },
    /// The number of Deck Lists is not the number of Players.
    WrongDeckCount { players: u32, decks: usize },
    /// The Deck List of `player` has inputs that differ from the ruleset's Deck Inputs (ids or
    /// order), or lists a card that is not in the catalog.
    DeckListMismatch { player: PlayerId },
    /// The card's Card Type, or a field its instance state copies, is missing from the definition
    /// or the card.
    CardDoesNotFitDefinition { card: CardId },
    /// There are more card instances than a `CardInstanceId` can number.
    TooManyCards,
    /// A setup draw found its source empty. `step` is the index in the ruleset's setup.
    SetupDrawFromEmptyZone {
        step: usize,
        player: PlayerId,
        zone: ZoneId,
    },
    /// A Setup Count read a negative value (ADR-0070). `step` is the index in the ruleset's setup.
    SetupCountNegative {
        step: usize,
        player: PlayerId,
        value: i64,
    },
    /// Reading a Setup Count failed, as a derived read past an int does (ADR-0070). `step` is the
    /// index in the ruleset's setup.
    SetupCountRejected {
        step: usize,
        player: PlayerId,
        rejection: Rejection,
    },
    /// A setup step or a step of the first Turn's start added to the int Player state `state` of
    /// `player` past what an int can hold (ADR-0041).
    PlayerStateOverflow {
        player: PlayerId,
        state: PlayerStateId,
    },
    /// An Event creation generated was rejected: an internal inconsistency, never expected.
    EventRejected(ApplyError),
    /// Evaluating a win condition at the end of creation failed: the GameState or the catalog does
    /// not fit the ruleset, an internal inconsistency that is never expected.
    WinConditionRejected(Rejection),
}

impl fmt::Display for GameCreationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CatalogForAnotherRuleset {
                ruleset,
                ruleset_version,
            } => write!(
                f,
                "the catalog is for the ruleset `{}` version {}",
                ruleset.as_str(),
                ruleset_version.get()
            ),
            Self::WrongDeckCount { players, decks } => {
                write!(f, "{players} Players need {players} Deck Lists, found {decks}")
            }
            Self::DeckListMismatch { player } => write!(
                f,
                "the Deck List of Player {} does not match the ruleset's Deck Inputs and the catalog",
                player.0
            ),
            Self::CardDoesNotFitDefinition { card } => write!(
                f,
                "the card `{}` does not fit the ruleset definition",
                card.as_str()
            ),
            Self::TooManyCards => write!(f, "there are too many cards to number"),
            Self::SetupDrawFromEmptyZone { step, player, zone } => write!(
                f,
                "setup step {step}: zone `{}` of Player {} is empty",
                zone.as_str(),
                player.0
            ),
            Self::SetupCountNegative {
                step,
                player,
                value,
            } => write!(
                f,
                "setup step {step}: the count of Player {} is {value}",
                player.0
            ),
            Self::SetupCountRejected {
                step,
                player,
                rejection,
            } => write!(
                f,
                "setup step {step}: the count of Player {} could not be read: {rejection}",
                player.0
            ),
            Self::PlayerStateOverflow { player, state } => write!(
                f,
                "adding to the state `{}` of Player {} overflows",
                state.as_str(),
                player.0
            ),
            Self::EventRejected(error) => write!(f, "an Event was rejected: {error}"),
            Self::WinConditionRejected(rejection) => {
                write!(f, "a win condition could not be evaluated: {rejection}")
            }
        }
    }
}

impl std::error::Error for GameCreationError {}

impl From<StepError> for GameCreationError {
    fn from(error: StepError) -> Self {
        match error {
            StepError::Apply(error) => GameCreationError::EventRejected(error),
            StepError::PlayerStateOverflow { player, state } => {
                GameCreationError::PlayerStateOverflow { player, state }
            }
        }
    }
}

/// Where setup goes on: the step `step` of the ruleset's setup, and, at a step that asks, the
/// Player who was asked last.
#[derive(Debug, Clone, Copy)]
struct SetupPosition {
    step: usize,
    after: Option<PlayerId>,
}

impl SetupPosition {
    const START: Self = Self {
        step: 0,
        after: None,
    };

    /// Right after the question of `pause` was answered.
    fn after(pause: &triggers::Pause) -> Self {
        Self {
            step: usize::try_from(pause.paused.at.choice).unwrap_or(usize::MAX),
            after: Some(pause.decider),
        }
    }
}

/// The Rejection of an Answer after which setup fails with `error`. `asked` is the index of the
/// step that asked.
fn setup_rejection(error: GameCreationError, asked: u32) -> Rejection {
    let step_of = |step: usize| u32::try_from(step).unwrap_or(u32::MAX);
    match error {
        GameCreationError::EventRejected(error) => Rejection::EventRejected(error),
        GameCreationError::PlayerStateOverflow { player, state } => {
            Rejection::PlayerStateOverflow { player, state }
        }
        GameCreationError::SetupCountRejected { rejection, .. }
        | GameCreationError::WinConditionRejected(rejection) => rejection,
        GameCreationError::SetupDrawFromEmptyZone { step, .. }
        | GameCreationError::SetupCountNegative { step, .. } => Rejection::SetupNotCompleted {
            step: step_of(step),
        },
        GameCreationError::CatalogForAnotherRuleset { .. }
        | GameCreationError::WrongDeckCount { .. }
        | GameCreationError::DeckListMismatch { .. }
        | GameCreationError::CardDoesNotFitDefinition { .. }
        | GameCreationError::TooManyCards => Rejection::SetupNotCompleted { step: asked },
    }
}

impl DeclarativeRuleset {
    /// Builds the Ruleset from a validated definition and a catalog. A catalog for another ruleset
    /// is reported by [`DeclarativeRuleset::create_game`].
    pub fn new(definition: RulesetDefinition, catalog: CardCatalog) -> Self {
        Self {
            definition,
            catalog,
        }
    }

    /// The Ruleset Definition.
    pub fn definition(&self) -> &RulesetDefinition {
        &self.definition
    }

    /// The Card Catalog.
    pub fn catalog(&self) -> &CardCatalog {
        &self.catalog
    }

    /// Creates a Game: the Empty GameState and the Opening Position with its setup Event Trace.
    /// `decks[i]` belongs to seat `i`. Creation trusts that each Deck List is legal; it checks only
    /// what it needs in order to place cards and never to panic.
    pub fn create_game(
        &self,
        decks: &[DeckList],
        seed: Seed,
    ) -> Result<GameCreation, GameCreationError> {
        let definition = &self.definition;

        let meta = self.catalog.meta();
        if meta.ruleset() != definition.meta().id()
            || meta.ruleset_version() != definition.meta().version()
        {
            return Err(GameCreationError::CatalogForAnotherRuleset {
                ruleset: meta.ruleset().clone(),
                ruleset_version: meta.ruleset_version(),
            });
        }

        let player_count = definition.parameters().player_count();
        if usize::try_from(player_count.get()).ok() != Some(decks.len()) {
            return Err(GameCreationError::WrongDeckCount {
                players: player_count.get(),
                decks: decks.len(),
            });
        }

        let order = PlayerOrder::by_seat(player_count);
        for (&player, deck) in order.players().iter().zip(decks) {
            if !self.deck_matches(deck) {
                return Err(GameCreationError::DeckListMismatch { player });
            }
        }

        let zone_ids: Vec<ZoneId> = definition
            .zones()
            .iter()
            .map(|zone| zone.id().clone())
            .collect();
        let active_player = PlayerId(definition.parameters().starting_player().get());
        let empty = GameState::empty(
            order.clone(),
            active_player,
            &zone_ids,
            definition.player_state(),
            RandomState::from_seed(seed),
        );

        let mut execution = Execution::new(empty.clone());
        for (&player, deck) in order.players().iter().zip(decks) {
            self.create_cards(&mut execution, player, deck)?;
        }
        if let Some(pause) = self.complete_setup(&mut execution, SetupPosition::START)? {
            self.try_setup(&execution, &pause)?;
            execution
                .apply(pause.into_event())
                .map_err(GameCreationError::EventRejected)?;
        }

        Ok(GameCreation {
            empty,
            opening: Transition {
                state: execution.state,
                trace: EventTrace::new(execution.events),
            },
        })
    }

    /// Whether the Deck List has exactly the ruleset's Deck Inputs, in order, and only cards of the
    /// catalog.
    fn deck_matches(&self, deck: &DeckList) -> bool {
        let declared = self.definition.deck_inputs();
        deck.inputs().len() == declared.len()
            && deck.inputs().iter().zip(declared).all(|(provided, input)| {
                provided.input() == input.id()
                    && provided
                        .entries()
                        .iter()
                        .all(|entry| self.catalog.card(entry.card()).is_some())
            })
    }

    /// Creates the cards of one Player's Deck List, onto the zone of their Deck Input.
    fn create_cards(
        &self,
        execution: &mut Execution,
        player: PlayerId,
        deck: &DeckList,
    ) -> Result<(), GameCreationError> {
        for (provided, input) in deck.inputs().iter().zip(self.definition.deck_inputs()) {
            for entry in provided.entries() {
                let card = entry.card();
                let state = self.initial_state(card)?;
                for _ in 0..entry.count().get() {
                    let id = u32::try_from(execution.state.cards().len())
                        .map(CardInstanceId)
                        .map_err(|_| GameCreationError::TooManyCards)?;
                    execution
                        .apply(Event::CardCreated {
                            card: id,
                            owner: player,
                            definition: card.clone(),
                            zone: input.zone().clone(),
                            state: state.clone(),
                        })
                        .map_err(GameCreationError::EventRejected)?;
                }
            }
        }
        Ok(())
    }

    /// The instance state of a new card of Card Definition `card`, in its card type's schema order.
    fn initial_state(
        &self,
        card: &CardId,
    ) -> Result<Vec<(StateName, FieldValue)>, GameCreationError> {
        let misfit = || GameCreationError::CardDoesNotFitDefinition { card: card.clone() };
        let definition = self.catalog.card(card).ok_or_else(misfit)?;
        let card_type = self
            .definition
            .card_type(definition.card_type())
            .ok_or_else(misfit)?;
        let mut state = Vec::with_capacity(card_type.instance_state().len());
        for schema in card_type.instance_state() {
            let value = match schema.init() {
                Initializer::Literal(value) => value.clone(),
                Initializer::FromField(field) => {
                    definition.field(field).cloned().ok_or_else(misfit)?
                }
            };
            if value.field_type() != schema.state_type() {
                return Err(misfit());
            }
            state.push((schema.name().clone(), value));
        }
        Ok(state)
    }

    /// How many cards `player` draws in the setup step `step` (ADR-0070): a Fixed count, or the int
    /// field of the Player's one card of the card type, read as a `ref` reads it, with the active
    /// Field Modifiers. A negative value is an error; 0 is a draw of nothing.
    fn setup_count(
        &self,
        state: &GameState,
        step: usize,
        player: PlayerId,
        count: &SetupCount,
    ) -> Result<i64, GameCreationError> {
        let (card_type, field) = match count {
            SetupCount::Fixed(count) => return Ok(i64::from(count.get())),
            SetupCount::Field { card_type, field } => (card_type, field),
        };
        // Deck Lists are checked against the Deck Inputs, and a Setup Count names a card type
        // that exactly one Deck Input of size 1 takes alone: the card is there.
        let card = state
            .cards()
            .iter()
            .find(|instance| {
                instance.owner() == player
                    && self
                        .catalog
                        .card(instance.definition())
                        .is_some_and(|definition| definition.card_type() == card_type)
            })
            .map(|instance| instance.id())
            .ok_or(GameCreationError::DeckListMismatch { player })?;
        let value = expression::read(self, state, card, &CardValue::Field(field.clone())).map_err(
            |rejection| GameCreationError::SetupCountRejected {
                step,
                player,
                rejection,
            },
        )?;
        match value {
            FieldValue::Int(value) if value >= 0 => Ok(value),
            FieldValue::Int(value) => Err(GameCreationError::SetupCountNegative {
                step,
                player,
                value,
            }),
            _ => Err(GameCreationError::SetupCountRejected {
                step,
                player,
                rejection: Rejection::ExpressionTypeMismatch,
            }),
        }
    }

    /// Rest of setup, then the first Turn, then the win conditions; or the next pause.
    fn complete_setup(
        &self,
        execution: &mut Execution,
        from: SetupPosition,
    ) -> Result<Option<triggers::Pause>, GameCreationError> {
        if let Some(pause) = self.run_setup(execution, from)? {
            return Ok(Some(pause));
        }
        if self.definition.turn().is_some() {
            let starting = execution.state.active_player();
            turn_cycle::begin_first_turn(&self.definition, execution, starting)
                .map_err(GameCreationError::from)?;
        }
        game_end::end_game_if_lost(self, execution).map_err(|rejection| match rejection {
            Rejection::EventRejected(error) => GameCreationError::EventRejected(error),
            other => GameCreationError::WinConditionRejected(other),
        })?;
        Ok(None)
    }

    /// Runs the rest of setup after `pause` on a copy of `execution`, every remaining question
    /// answered "keep", so that what fails then fails Game creation and not an Answer. The copy is
    /// thrown away.
    fn try_setup(
        &self,
        execution: &Execution,
        pause: &triggers::Pause,
    ) -> Result<(), GameCreationError> {
        let mut trial = Execution::new(execution.state.clone());
        let mut position = SetupPosition::after(pause);
        while let Some(next) = self.complete_setup(&mut trial, position)? {
            position = SetupPosition::after(&next);
        }
        Ok(())
    }

    /// Goes on with setup after `player` answered the question of the step `step`: the redraw, if
    /// they take it, then the rest of setup up to the next question or to its end. `execution`
    /// holds the `DecisionAnswered` of the transition.
    pub(super) fn answer_setup(
        &self,
        mut execution: Execution,
        step: u32,
        player: PlayerId,
        redraw: bool,
    ) -> Result<Transition<GameState, Event>, Rejection> {
        let index = usize::try_from(step).map_err(|_| Rejection::PausedEffectMismatch)?;
        if redraw {
            let Some(SetupStep::Redraw { from, to, .. }) = self.definition.setup().get(index)
            else {
                return Err(Rejection::PausedEffectMismatch);
            };
            Self::redraw(&mut execution, index, player, from, to)
                .map_err(|error| setup_rejection(error, step))?;
        }
        let from = SetupPosition {
            step: index,
            after: Some(player),
        };
        let pause = self
            .complete_setup(&mut execution, from)
            .map_err(|error| setup_rejection(error, step))?;
        if let Some(pause) = pause {
            execution
                .apply(pause.into_event())
                .map_err(Rejection::EventRejected)?;
        }
        Ok(Transition {
            state: execution.state,
            trace: EventTrace::new(execution.events),
        })
    }

    /// The redraw of `player` at the step `step`: every card of `to` goes back onto `from`, bottom
    /// first, `from` is shuffled, and as many cards as went back are drawn from its top.
    fn redraw(
        execution: &mut Execution,
        step: usize,
        player: PlayerId,
        from: &ZoneId,
        to: &ZoneId,
    ) -> Result<(), GameCreationError> {
        let rejected = GameCreationError::EventRejected;
        let returned = execution.cards_of(player, to).map_err(rejected)?;
        for &card in &returned {
            execution
                .apply(Event::CardMoved {
                    card,
                    player,
                    from: to.clone(),
                    to: from.clone(),
                })
                .map_err(rejected)?;
        }
        Self::shuffle(execution, player, from)?;
        for _ in &returned {
            Self::draw_one(execution, step, player, from, to)?;
        }
        Ok(())
    }

    /// Shuffles `zone` of `player` with the GameState's Random State.
    fn shuffle(
        execution: &mut Execution,
        player: PlayerId,
        zone: &ZoneId,
    ) -> Result<(), GameCreationError> {
        let mut order = execution
            .cards_of(player, zone)
            .map_err(GameCreationError::EventRejected)?;
        let mut random_state = execution.state.random_state().clone();
        random_state.shuffle(&mut order);
        execution
            .apply(Event::ZoneShuffled {
                player,
                zone: zone.clone(),
                order,
                random_state,
            })
            .map_err(GameCreationError::EventRejected)
    }

    /// Moves the top card of `from` of `player` onto the top of `to`, in the setup step `step`.
    fn draw_one(
        execution: &mut Execution,
        step: usize,
        player: PlayerId,
        from: &ZoneId,
        to: &ZoneId,
    ) -> Result<(), GameCreationError> {
        let top = execution
            .cards_of(player, from)
            .map_err(GameCreationError::EventRejected)?
            .last()
            .copied();
        let Some(top) = top else {
            return Err(GameCreationError::SetupDrawFromEmptyZone {
                step,
                player,
                zone: from.clone(),
            });
        };
        execution
            .apply(Event::CardMoved {
                card: top,
                player,
                from: from.clone(),
                to: to.clone(),
            })
            .map_err(GameCreationError::EventRejected)
    }

    /// Runs the Setup Steps from `from` on, in order; each step runs fully for one Player before
    /// the next. Returns the pause of the first question, or `None` when setup is over.
    fn run_setup(
        &self,
        execution: &mut Execution,
        from: SetupPosition,
    ) -> Result<Option<triggers::Pause>, GameCreationError> {
        let rejected = GameCreationError::EventRejected;
        for (step_index, step) in self.definition.setup().iter().enumerate().skip(from.step) {
            match step {
                SetupStep::Shuffle { player, zone } => {
                    for player in execution.select(*player) {
                        Self::shuffle(execution, player, zone)?;
                    }
                }
                SetupStep::Redraw { player, .. } => {
                    let selected = execution.select(*player);
                    // The Players up to the one asked last have had this question.
                    let answered = match from.after.filter(|_| step_index == from.step) {
                        Some(asked) => selected
                            .iter()
                            .position(|&player| player == asked)
                            .map_or(selected.len(), |at| at.saturating_add(1)),
                        None => 0,
                    };
                    if let Some(&next) = selected.get(answered) {
                        let choice = u32::try_from(step_index).unwrap_or(u32::MAX);
                        return Ok(Some(triggers::Pause {
                            decider: next,
                            kind: DecisionKind::Redraw,
                            paused: PausedResolution {
                                source: EffectSource::Setup { player: next },
                                at: EffectPath {
                                    branches: Vec::new(),
                                    choice,
                                },
                                queue: Vec::new(),
                                unscanned: Vec::new(),
                                resolutions: 0,
                                bound: Vec::new(),
                                outer: Vec::new(),
                                then: Vec::new(),
                            },
                        }));
                    }
                }
                SetupStep::SetPlayerState {
                    player,
                    state,
                    value,
                } => {
                    for player in execution.select(*player) {
                        execution
                            .set_player_state(player, state, value)
                            .map_err(rejected)?;
                    }
                }
                SetupStep::AddPlayerState {
                    player,
                    state,
                    amount,
                } => {
                    for player in execution.select(*player) {
                        execution
                            .add_player_state(player, state, *amount)
                            .map_err(GameCreationError::from)?;
                    }
                }
                SetupStep::Draw {
                    player,
                    from,
                    to,
                    count,
                } => {
                    for player in execution.select(*player) {
                        let count =
                            self.setup_count(&execution.state, step_index, player, count)?;
                        for _ in 0..count {
                            Self::draw_one(execution, step_index, player, from, to)?;
                        }
                    }
                }
            }
        }
        Ok(None)
    }
}
