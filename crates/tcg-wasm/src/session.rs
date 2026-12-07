//! The Local Game (ADR-0060): the Human Seat plays against the Uniform Random Policy through a
//! pull API of documents.
//!
//! **One policy for the whole Game.** The policy draws exactly once per accepted decision of every
//! seat, as `self_play` does: on a policy seat's turn it picks the Action it plays, on an accepted
//! Action of the Human Seat it picks from the same listing and discards the pick. So when the Human
//! Seat takes the Action self-play's policy would pick, every other seat takes the Action self-play
//! picks, and the Game and its record are the self-played ones. A rejected `act` draws nothing.
//!
//! **At most one pending step.** The session keeps the Observed Step of the last transition until
//! `next_step` hands it over. `act` is accepted only when `next_step` would return nothing with
//! the Game on and the Human Seat deciding.
//!
//! **Every method is all-or-nothing.** What can fail is done on copies of the policy and the
//! Observers, then committed in one infallible step: on an error the session equals its value
//! before the call.

use tcg_engine::declarative::{
    Action, DeclarativeRuleset, Event, GameRecord, GameState, ObservationError, Observer, Viewer,
};
use tcg_engine::definition_path::{DefinitionPath, PathSegment};
use tcg_engine::player::PlayerId;
use tcg_engine::policy::UniformRandomPolicy;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset, Transition};
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, CatalogLoadError, DeckLoadError,
    LoadError,
};
use tcg_wire::{
    read_observed_action, read_player_id, read_seed, write_game_record, write_observed_step, SessionError,
    SessionErrorKind, WireError,
};

/// A Game in which one person, the Human Seat, plays against the Uniform Random Policy.
///
/// It has no `Debug`: the text of a derived one would print the GameState, the Seed and every
/// seat's Observer. `Clone` and `PartialEq` exist for tests and in-process callers; a binding does
/// not export them (a copy of a session is an undo and a lookahead against the policy, ADR-0060).
#[derive(Clone, PartialEq, Eq)]
pub struct LocalGame {
    ruleset: DeclarativeRuleset,
    state: GameState,
    /// One Observer per Player, in seat order.
    observers: Vec<Observer>,
    human: PlayerId,
    policy: UniformRandomPolicy,
    record: GameRecord,
    /// The Observed Step document `next_step` hands over next, if any.
    pending: Option<String>,
}

/// What one accepted transition does to the session, built before anything is changed.
struct Followed {
    observers: Vec<Observer>,
    /// The Human Seat's Observed Step document of the transition.
    step: String,
}

fn session_error(kind: SessionErrorKind, path: Option<String>, message: String) -> SessionError {
    SessionError {
        kind,
        path,
        message,
    }
}

/// The engine failed where it must not. The message is a fixed text of the fault site: after the
/// Game is created, no Session Error message holds an engine value, which could name a hidden card
/// (a Card Instance Id leads to a Card Definition through the Deck Lists, ADR-0028, ADR-0060).
fn fault(message: &'static str) -> SessionError {
    session_error(SessionErrorKind::EngineFault, None, message.to_owned())
}

/// `path` below `base`, as text such as `decks[1].inputs[0]`.
fn below(base: DefinitionPath, path: &DefinitionPath) -> String {
    let mut joined = base;
    for segment in path.segments() {
        joined = match segment {
            PathSegment::Key(key) => joined.key(key.as_str()),
            PathSegment::Id(id) => joined.id(id.as_str()),
            PathSegment::Index(index) => joined.index(*index),
        };
    }
    joined.to_string()
}

fn load_failure(document: &str, path: Option<&DefinitionPath>, message: String) -> SessionError {
    let base = DefinitionPath::root().key(document);
    let path = match path {
        Some(path) => below(base, path),
        None => base.to_string(),
    };
    session_error(SessionErrorKind::Load, Some(path), message)
}

fn wire_failure(error: &WireError) -> SessionError {
    let path = (!error.path.segments().is_empty()).then(|| error.path.to_string());
    session_error(SessionErrorKind::Wire, path, error.to_string())
}

impl LocalGame {
    /// Creates a Game from the ruleset, catalog and Deck List texts (`deck_yamls[i]` for seat `i`),
    /// a Seed as decimal text and the Human Seat as the decimal text of its Player id (the same
    /// rules as the Seed, within a `u32`; a binding converts nothing, ADR-0061). The checks come in
    /// this order, the first failure is the error: the Seed (`wire`, path `seed`), the Human Seat
    /// text (`wire`, path `human_seat`), the ruleset (`load`, path `ruleset`, continued with the
    /// definition's path), the catalog (`load`, `catalog`), each Deck List in order (`deck`,
    /// `decks[i]`), the Game creation (`creation`), the Human Seat in the Player Order
    /// (`unknown_seat`, path `human_seat`). The Opening Position is the first step `next_step`
    /// hands over.
    pub fn new(
        ruleset_yaml: &str,
        catalog_yaml: &str,
        deck_yamls: &[&str],
        seed: &str,
        human_seat: &str,
    ) -> Result<LocalGame, SessionError> {
        let seed = read_seed(seed).map_err(|error| SessionError {
            path: Some("seed".to_owned()),
            ..wire_failure(&error)
        })?;
        let human_seat = read_player_id(human_seat).map_err(|error| SessionError {
            path: Some("human_seat".to_owned()),
            ..wire_failure(&error)
        })?;
        let definition = load_ruleset_definition(ruleset_yaml).map_err(|error| match &error {
            LoadError::Yaml(_) => load_failure("ruleset", None, error.to_string()),
            LoadError::Definition(inner) => {
                load_failure("ruleset", Some(&inner.path), error.to_string())
            }
        })?;
        let catalog =
            load_card_catalog(&definition, catalog_yaml).map_err(|error| match &error {
                CatalogLoadError::Yaml(_) => load_failure("catalog", None, error.to_string()),
                CatalogLoadError::Catalog(inner) => {
                    load_failure("catalog", Some(&inner.path), error.to_string())
                }
            })?;
        let ruleset = DeclarativeRuleset::new(definition, catalog);
        let mut decks = Vec::new();
        for (seat, yaml) in deck_yamls.iter().enumerate() {
            let base = DefinitionPath::root().key("decks").index(seat);
            let deck =
                load_deck_list(ruleset.definition(), ruleset.catalog(), yaml).map_err(|error| {
                    let path = match &error {
                        DeckLoadError::Yaml(_) => base.to_string(),
                        DeckLoadError::Deck(inner) => below(base.clone(), &inner.path),
                    };
                    session_error(SessionErrorKind::Deck, Some(path), error.to_string())
                })?;
            decks.push(deck);
        }
        let creation = ruleset
            .create_game(&decks, seed)
            .map_err(|error| session_error(SessionErrorKind::Creation, None, error.to_string()))?;
        if !creation.empty.player_order().contains(human_seat) {
            return Err(session_error(
                SessionErrorKind::UnknownSeat,
                Some("human_seat".to_owned()),
                format!("Player {} is not a seat of the Game", human_seat.0),
            ));
        }

        // The Opening Position, as `open_viewer` of self-play folds it: a fresh Observer from the
        // Empty GameState that follows the creation trace.
        let mut observers = Vec::new();
        let mut pending = None;
        for &player in creation.empty.player_order().players() {
            let viewer = Viewer::Player(player);
            let mut observer = ruleset
                .observer(viewer, &creation.empty, &[])
                .map_err(|_| fault("an Observer could not be built"))?;
            let events = ruleset
                .follow_events(
                    &mut observer,
                    &creation.empty,
                    creation.opening.trace.events(),
                )
                .map_err(|_| fault("an Observer could not follow the creation trace"))?;
            if player == human_seat {
                let next = ruleset
                    .observe(&observer, &creation.opening.state)
                    .map_err(|_| fault("the Opening Position could not be observed"))?;
                let step = ruleset
                    .observed_step(&observer, &creation.opening.state, events, None, next)
                    .map_err(|_| {
                        fault("the Opening Position's Observed Step could not be built")
                    })?;
                pending = Some(write_observed_step(&step));
            }
            observers.push(observer);
        }
        Ok(LocalGame {
            record: GameRecord::new(&ruleset, &decks, seed),
            policy: UniformRandomPolicy::for_seed(seed),
            state: creation.opening.state,
            ruleset,
            observers,
            human: human_seat,
            pending,
        })
    }

    /// The Human Seat's next Observed Step document: the one the last transition left pending (the
    /// Opening Position first); else, when the Game is on and another seat decides, the step of
    /// the one policy Action this call plays. `None` when the Game is over or the Human Seat
    /// decides. It never plays more than one Action.
    pub fn next_step(&mut self) -> Result<Option<String>, SessionError> {
        if let Some(step) = self.pending.take() {
            return Ok(Some(step));
        }
        if self.state.outcome().is_some() || self.state.deciding_player() == self.human {
            return Ok(None);
        }
        let legal = self.ruleset.legal_actions(&self.state);
        let mut policy = self.policy.clone();
        let action = policy
            .choose(&legal)
            .cloned()
            .ok_or_else(|| fault("the policy found no Legal Action"))?;
        let transition = self
            .ruleset
            .transition(&self.state, &action)
            .map_err(|_| fault("the transition rejected an Action the listing offered"))?;
        let followed = self.follow(&action, &transition)?;
        self.policy = policy;
        let step = followed.step.clone();
        self.commit(action, transition, followed);
        Ok(Some(step))
    }

    /// The Human Seat takes the Action of an Observed Action document. It is accepted only with
    /// the Game on, no step pending and the Human Seat deciding. The checks come in this order:
    /// `game_over`; `not_your_decision`; `wire` (the document does not read); `other_seat`;
    /// `unseen_card`; `rejected` (the transition refuses it). Afterwards `next_step` hands over
    /// the step of this transition.
    pub fn act(&mut self, observed_action_json: &str) -> Result<(), SessionError> {
        if self.state.outcome().is_some() {
            return Err(session_error(
                SessionErrorKind::GameOver,
                None,
                "the Game is over".to_owned(),
            ));
        }
        if self.pending.is_some() || self.state.deciding_player() != self.human {
            return Err(session_error(
                SessionErrorKind::NotYourDecision,
                None,
                "it is not the Human Seat's decision".to_owned(),
            ));
        }
        let observed = read_observed_action(observed_action_json).map_err(|e| wire_failure(&e))?;
        let human = Viewer::Player(self.human);
        let observer = self
            .observers
            .iter()
            .find(|observer| observer.viewer() == human)
            .ok_or_else(|| fault("the Human Seat has no Observer"))?;
        let action =
            self.ruleset
                .translate_action(observer, &observed)
                .map_err(|error| match error {
                    ObservationError::ActionOfAnotherPlayer { .. } => session_error(
                        SessionErrorKind::OtherSeat,
                        None,
                        "the Observed Action is of another seat than the Human Seat".to_owned(),
                    ),
                    ObservationError::UnknownObservedCard { .. }
                    | ObservationError::AnswerNamesHiddenCard => session_error(
                        SessionErrorKind::UnseenCard,
                        None,
                        "the Observed Action names a card the Human Seat cannot see".to_owned(),
                    ),
                    _ => fault("an Observed Action could not be translated"),
                })?;
        let transition = self.ruleset.transition(&self.state, &action).map_err(|_| {
            session_error(
                SessionErrorKind::Rejected,
                None,
                "the transition rejected this Action".to_owned(),
            )
        })?;
        // The decision draws once, as every decision of self-play does; the Human Seat's pick is
        // its own, so the draw is discarded.
        let mut policy = self.policy.clone();
        let _ = policy.choose(&self.ruleset.legal_actions(&self.state));
        let followed = self.follow(&action, &transition)?;
        self.policy = policy;
        let step = followed.step.clone();
        self.commit(action, transition, followed);
        self.pending = Some(step);
        Ok(())
    }

    /// The Game Record document, once the Game has a Terminal Outcome. Before that it is
    /// `record_unavailable`: the record holds the Seed, which reveals every deck order.
    pub fn record(&self) -> Result<String, SessionError> {
        if self.state.outcome().is_none() {
            return Err(session_error(
                SessionErrorKind::RecordUnavailable,
                None,
                "the Game has no Terminal Outcome yet".to_owned(),
            ));
        }
        Ok(write_game_record(&self.record))
    }

    /// Every Observer follows the transition, and the Human Seat's Observed Step is built. The
    /// session is not changed.
    fn follow(
        &self,
        action: &Action,
        transition: &Transition<GameState, Event>,
    ) -> Result<Followed, SessionError> {
        let human = Viewer::Player(self.human);
        let mut observers = self.observers.clone();
        let mut step = None;
        for observer in &mut observers {
            let followed = self
                .ruleset
                .follow_transition(observer, &self.state, action, transition)
                .map_err(|_| fault("an Observer could not follow the transition"))?;
            if observer.viewer() == human {
                let observed = self
                    .ruleset
                    .observed_step(
                        observer,
                        &transition.state,
                        followed.events,
                        Some(followed.action),
                        followed.state,
                    )
                    .map_err(|_| fault("the Human Seat's Observed Step could not be built"))?;
                step = Some(write_observed_step(&observed));
            }
        }
        let step = step.ok_or_else(|| fault("no Observed Step was built for the Human Seat"))?;
        Ok(Followed { observers, step })
    }

    /// The infallible half of a transition: the record, the GameState and the Observers.
    fn commit(
        &mut self,
        action: Action,
        transition: Transition<GameState, Event>,
        followed: Followed,
    ) {
        self.record.push_accepted(action);
        self.state = transition.state;
        self.observers = followed.observers;
    }
}
