//! Acting from an Observation (ADR-0030): a Viewer's Legal Actions with Observed Cards, and an
//! Observed Action turned back into the engine Action. The mapping is read only through the
//! Observer; legality stays with `transition`.

use super::error::ObservationError;
use super::observed_event::{ObservedAnswer, TakenArgument};
use super::observer::{conceals, sees, Observer};
use super::viewer::{ObservedCard, Viewer};
use crate::declarative::action::{Action, Argument};
use crate::declarative::creation::DeclarativeRuleset;
use crate::declarative::decision::Answer;
use crate::declarative::state::{CardInstanceId, GameState};
use crate::player::PlayerId;
use crate::ruleset::LegalActions;
use crate::ruleset_definition::ActionId;

/// An Action as a Viewer expresses it (ADR-0030): the engine Action with an Observed Card for each
/// card argument of a Declared Action, and the option index of an Answer (ADR-0033). A Concede is
/// one too, though it is never in the Observed Legal Actions (ADR-0093).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObservedAction {
    Declared {
        player: PlayerId,
        action: ActionId,
        /// One per param of the action, in param order.
        arguments: Vec<ObservedArgument>,
    },
    Answer {
        player: PlayerId,
        answer: ObservedAnswer,
    },
    /// The Player with Priority passes.
    Pass { player: PlayerId },
    /// The Player with Priority in a window, or the Active Player in a Phase Activate (ADR-0076),
    /// uses the activated ability of `card`, an Observed Card (it is in an Active Zone the Viewer
    /// sees), at Ability Index `ability` (ADR-0038).
    Activate {
        player: PlayerId,
        card: ObservedCard,
        ability: u32,
    },
    /// The Player gives up, at any time (ADR-0093).
    Concede { player: PlayerId },
}

/// The value an Observed Action supplies for one param.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservedArgument {
    /// An Observed Card.
    Card(ObservedCard),
}

/// What groups the consecutive Legal Actions that the Observed Listing Order sorts together: the
/// same Declared action id, or Answers. A Pass and an Activate are in no run: they keep their
/// place.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Run {
    Declared(ActionId),
    Answers,
    Fixed,
}

/// The sort key of one card argument in the Observed Listing Order (ADR-0048): `(0, card instance
/// id)` for a card the Viewer sees as a Visible Card, `(1, handle)` for a Concealed Card. A
/// Concealed Card has no key but its handle, so nothing of the Card Instance Id, which follows the
/// order the decks were listed in, shows in the order of the list.
type ArgumentKey = (u8, u32);

/// The key of the card `id`, held as `handle`, as one argument of a Legal Action of the Viewer.
fn argument_key(
    ruleset: &DeclarativeRuleset,
    viewer: Viewer,
    state: &GameState,
    id: CardInstanceId,
    handle: ObservedCard,
) -> Result<ArgumentKey, ObservationError> {
    let instance = state.card(id).ok_or(ObservationError::ObserverOutOfStep)?;
    let zone = state
        .zone_of(id)
        .ok_or(ObservationError::ObserverOutOfStep)?;
    Ok(
        if conceals(ruleset, viewer, instance.owner(), zone, instance.face())? {
            (1, handle.0)
        } else {
            (0, id.0)
        },
    )
}

/// Stable-sorts each run of consecutive entries of the same shape by its key, and drops the keys.
/// A `Fixed` entry is in no run.
fn sort_runs(entries: Vec<(Run, Vec<ArgumentKey>, ObservedAction)>) -> Vec<ObservedAction> {
    let mut sorted = Vec::with_capacity(entries.len());
    let mut run: Vec<(Vec<ArgumentKey>, ObservedAction)> = Vec::new();
    let mut shape: Option<Run> = None;
    let mut flush = |run: &mut Vec<(Vec<ArgumentKey>, ObservedAction)>| {
        run.sort_by(|one, other| one.0.cmp(&other.0));
        sorted.extend(run.drain(..).map(|(_, action)| action));
    };
    for (entry_shape, key, action) in entries {
        if shape.as_ref() != Some(&entry_shape) || entry_shape == Run::Fixed {
            flush(&mut run);
            shape = Some(entry_shape);
        }
        run.push((key, action));
    }
    flush(&mut run);
    sorted
}

impl DeclarativeRuleset {
    /// The Viewer's Legal Actions in the Observed Listing Order, each card argument as its Observed
    /// Card and each Answer as its option index.
    ///
    /// **The Observed Listing Order** is `legal_actions(state)` filtered to the Actions whose Player
    /// is the Viewer, so that a Player that is not the Deciding Player gets an empty list, and then
    /// put through one stable sort: each run of consecutive Legal Actions of the same shape (the same
    /// Declared action id, or Answers; a Pass and an Activate are in no run and keep their place)
    /// is sorted by its key, which is, for each card argument in param order, `(0, Card Instance
    /// Id)` for a card the Viewer sees as a Visible Card and `(1, Observed Card)` for a Concealed
    /// Card (ADR-0048). The engine lists candidates by ascending Card Instance Id, and the ids
    /// follow the order the decks were listed in, so the order of a Concealed Card among the
    /// candidates would tell the Viewer something about its definition: the Concealed Cards go
    /// after the Visible ones, in the order of their handles, which the Viewer knows. **With no
    /// Concealed Card among the arguments the result is exactly the engine's order**, since the
    /// engine's order is the ascending order of those keys.
    ///
    /// The checks come in this order: the Viewer is a Player of `state` (`UnknownViewer`); then, per
    /// Legal Action in order and per argument in param order, a card in a zone the Viewer cannot
    /// see is `LegalActionNamesUnseenCard`, and a seen card the Observer holds no handle for, or a
    /// card absent from `state`, is `ObserverOutOfStep`. The first failure fails the whole call.
    pub fn observed_legal_actions(
        &self,
        observer: &Observer,
        state: &GameState,
    ) -> Result<Vec<ObservedAction>, ObservationError> {
        let viewer = observer.viewer();
        let Viewer::Player(me) = viewer;
        if !state.player_order().contains(me) {
            return Err(ObservationError::UnknownViewer { viewer });
        }
        // Each Legal Action of the Viewer with the run it is in and its sort key, in the engine's
        // order.
        let mut listed: Vec<(Run, Vec<ArgumentKey>, ObservedAction)> = Vec::new();
        for legal in self.legal_actions(state) {
            if legal.player() != me {
                continue;
            }
            let (player, action, arguments) = match legal {
                Action::Pass { player } => {
                    listed.push((Run::Fixed, Vec::new(), ObservedAction::Pass { player }));
                    continue;
                }
                // Never listed (ADR-0093): kept in its place should it ever be.
                Action::Concede { player } => {
                    listed.push((Run::Fixed, Vec::new(), ObservedAction::Concede { player }));
                    continue;
                }
                Action::Answer {
                    player,
                    answer: Answer::Redraw(redraw),
                } => {
                    listed.push((
                        Run::Answers,
                        Vec::new(),
                        ObservedAction::Answer {
                            player,
                            answer: ObservedAnswer::Redraw(redraw),
                        },
                    ));
                    continue;
                }
                // The card is in an Active Zone, which the Viewer must see to hold a handle for
                // it; a missing one is an inconsistency, not a leak.
                Action::Activate {
                    player,
                    card,
                    ability,
                } => {
                    let handle = observer
                        .observed_card(card)
                        .ok_or(ObservationError::ObserverOutOfStep)?;
                    listed.push((
                        Run::Fixed,
                        Vec::new(),
                        ObservedAction::Activate {
                            player,
                            card: handle,
                            ability,
                        },
                    ));
                    continue;
                }
                Action::Answer {
                    player,
                    answer: Answer::Option(index),
                } => {
                    listed.push((
                        Run::Answers,
                        Vec::new(),
                        ObservedAction::Answer {
                            player,
                            answer: ObservedAnswer::Option(index),
                        },
                    ));
                    continue;
                }
                // The decider sees every candidate (checked when the ruleset loads), so it holds a
                // handle for each; a missing one is an inconsistency, not a leak.
                Action::Answer {
                    player,
                    answer: Answer::Card(id),
                } => {
                    let handle = observer
                        .observed_card(id)
                        .ok_or(ObservationError::ObserverOutOfStep)?;
                    let key = argument_key(self, viewer, state, id, handle)?;
                    listed.push((
                        Run::Answers,
                        vec![key],
                        ObservedAction::Answer {
                            player,
                            answer: ObservedAnswer::Card(TakenArgument::Card(handle)),
                        },
                    ));
                    continue;
                }
                Action::Declared {
                    player,
                    action,
                    arguments,
                } => (player, action, arguments),
            };
            let mut observed = Vec::with_capacity(arguments.len());
            let mut keys = Vec::with_capacity(arguments.len());
            for &Argument::Card(id) in &arguments {
                let instance = state.card(id).ok_or(ObservationError::ObserverOutOfStep)?;
                let zone = state
                    .zone_of(id)
                    .ok_or(ObservationError::ObserverOutOfStep)?;
                if !sees(self, viewer, instance.owner(), zone)? {
                    return Err(ObservationError::LegalActionNamesUnseenCard { action });
                }
                let handle = observer
                    .observed_card(id)
                    .ok_or(ObservationError::ObserverOutOfStep)?;
                keys.push(argument_key(self, viewer, state, id, handle)?);
                observed.push(ObservedArgument::Card(handle));
            }
            listed.push((
                Run::Declared(action.clone()),
                keys,
                ObservedAction::Declared {
                    player,
                    action,
                    arguments: observed,
                },
            ));
        }
        Ok(sort_runs(listed))
    }

    /// The engine Action an Observed Action stands for. The checks come in this order: the
    /// Observed Action's Player is the Viewer (`ActionOfAnotherPlayer`); then each argument in
    /// order, a handle the Viewer does not hold is `UnknownObservedCard`; an Answer that names a
    /// hidden card is `AnswerNamesHiddenCard`. The action id, the arity, the option index and the
    /// legality are not checked: `transition` decides them.
    pub fn translate_action(
        &self,
        observer: &Observer,
        action: &ObservedAction,
    ) -> Result<Action, ObservationError> {
        let Viewer::Player(me) = observer.viewer();
        match action {
            ObservedAction::Concede { player } => {
                if *player != me {
                    return Err(ObservationError::ActionOfAnotherPlayer { player: *player });
                }
                Ok(Action::Concede { player: *player })
            }
            ObservedAction::Pass { player } => {
                if *player != me {
                    return Err(ObservationError::ActionOfAnotherPlayer { player: *player });
                }
                Ok(Action::Pass { player: *player })
            }
            ObservedAction::Activate {
                player,
                card,
                ability,
            } => {
                if *player != me {
                    return Err(ObservationError::ActionOfAnotherPlayer { player: *player });
                }
                let id = observer
                    .card_instance(*card)
                    .ok_or(ObservationError::UnknownObservedCard { card: *card })?;
                Ok(Action::Activate {
                    player: *player,
                    card: id,
                    ability: *ability,
                })
            }
            ObservedAction::Answer { player, answer } => {
                if *player != me {
                    return Err(ObservationError::ActionOfAnotherPlayer { player: *player });
                }
                let answer = match answer {
                    ObservedAnswer::Option(index) => Answer::Option(*index),
                    ObservedAnswer::Card(TakenArgument::Card(card)) => {
                        let id = observer
                            .card_instance(*card)
                            .ok_or(ObservationError::UnknownObservedCard { card: *card })?;
                        Answer::Card(id)
                    }
                    ObservedAnswer::Card(TakenArgument::HiddenCard) => {
                        return Err(ObservationError::AnswerNamesHiddenCard)
                    }
                    ObservedAnswer::Redraw(redraw) => Answer::Redraw(*redraw),
                };
                Ok(Action::Answer {
                    player: *player,
                    answer,
                })
            }
            ObservedAction::Declared {
                player,
                action,
                arguments,
            } => {
                if *player != me {
                    return Err(ObservationError::ActionOfAnotherPlayer { player: *player });
                }
                let mut translated = Vec::with_capacity(arguments.len());
                for &ObservedArgument::Card(card) in arguments {
                    let id = observer
                        .card_instance(card)
                        .ok_or(ObservationError::UnknownObservedCard { card })?;
                    translated.push(Argument::Card(id));
                }
                Ok(Action::Declared {
                    player: *player,
                    action: action.clone(),
                    arguments: translated,
                })
            }
        }
    }
}
