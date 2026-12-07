//! Creating a Local Game. The errors of creation quote the client's own input (the documents it
//! passed), so this is the one module that builds a Session Error from a text (`session_error`).
//! After creation every Session Error comes from `PlayError` (ADR-0063).

use tcg_engine::declarative::{DeclarativeRuleset, GameRecord, Viewer};
use tcg_engine::definition_path::{DefinitionPath, PathSegment};
use tcg_engine::policy::UniformRandomPolicy;
use tcg_engine::ruleset::Observations;
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, CatalogLoadError, DeckLoadError,
    LoadError,
};
use tcg_wire::{
    read_player_id, read_seed, write_observed_step, SessionError, SessionErrorKind, WireError,
};

use super::play_error::{Fault, PlayError};
use super::LocalGame;

/// A Session Error of creation. Only here is its message built from a text: what creation reads is
/// the client's own documents, which it wrote.
fn session_error(kind: SessionErrorKind, path: Option<String>, message: String) -> SessionError {
    SessionError {
        kind,
        path,
        message,
    }
}

/// The engine failed where it must not, in creation.
fn fault(fault: Fault) -> SessionError {
    PlayError::Fault(fault).into_session_error()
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

/// A text of creation that does not read, named by the input it came from (`seed`, `human_seat`).
fn wire_failure(input: &str, error: &WireError) -> SessionError {
    session_error(
        SessionErrorKind::Wire,
        Some(input.to_owned()),
        error.to_string(),
    )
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
        let seed = read_seed(seed).map_err(|error| wire_failure("seed", &error))?;
        let human_seat =
            read_player_id(human_seat).map_err(|error| wire_failure("human_seat", &error))?;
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
                .map_err(|_| fault(Fault::NoObserverBuilt))?;
            let events = ruleset
                .follow_events(
                    &mut observer,
                    &creation.empty,
                    creation.opening.trace.events(),
                )
                .map_err(|_| fault(Fault::ObserverCouldNotFollowCreation))?;
            if player == human_seat {
                let next = ruleset
                    .observe(&observer, &creation.opening.state)
                    .map_err(|_| fault(Fault::OpeningPositionNotObserved))?;
                let step = ruleset
                    .observed_step(&observer, &creation.opening.state, events, None, next)
                    .map_err(|_| fault(Fault::OpeningStepNotBuilt))?;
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
}
