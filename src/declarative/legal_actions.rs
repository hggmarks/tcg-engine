//! Listing the Legal Actions of the declarative Ruleset (ADR-0018, ADR-0033, ADR-0037).

use super::action::{
    current_action_phase, current_phase_allows_abilities, Action, Argument, Rejection,
};
use super::arguments;
use super::creation::DeclarativeRuleset;
use super::decision::Answer;
use super::state::{CardInstance, CardInstanceId, GameState};
use super::triggers;
use crate::card_catalog::CardEffect;
use crate::ruleset::{LegalActions, Ruleset};

impl LegalActions for DeclarativeRuleset {
    fn legal_actions(&self, state: &GameState) -> Vec<Action> {
        self.walk(state, false)
            .into_iter()
            .map(|(action, _)| action)
            .collect()
    }
}

impl DeclarativeRuleset {
    /// A Concede is never a candidate (ADR-0093).
    ///
    /// Every candidate Action of `state` in Listing Order, each with the Rejection that refused
    /// it, or `None` when `transition` accepts it. Filtering to the `None`s and dropping the
    /// rejections gives exactly `legal_actions(state)`, in the same order: both walk the same
    /// candidates through the same `transition` (ADR-0018, ADR-0026).
    pub fn listing_with_rejections(&self, state: &GameState) -> Vec<(Action, Option<Rejection>)> {
        self.walk(state, true)
    }

    /// The one walk over the candidates, in Listing Order. With `keep_rejected` false a refused
    /// candidate is dropped on the spot, so `legal_actions` allocates nothing for it. While a
    /// decision is pending the candidates are the Answers of its Deciding Player, in index order
    /// (ADR-0033); otherwise, while a Response Window is open, they are a Pass and then the
    /// window's Declared Actions and then, if it allows abilities, the Activates of the Player's cards in
    /// any Active Zone, for the Player with Priority (ADR-0037, ADR-0038, ADR-0075); otherwise they are the
    /// Declared Actions the current phase lists, of the Active Player, and then, if the action phase allows
    /// abilities, the Activates of the Active Player's cards in any Active Zone, the Phase Activates (ADR-0076).
    fn walk(&self, state: &GameState, keep_rejected: bool) -> Vec<(Action, Option<Rejection>)> {
        if state.outcome().is_some() {
            return Vec::new();
        }
        let mut walked = Vec::new();
        let mut consider = |candidate: Action| match self.transition(state, &candidate) {
            Ok(_) => walked.push((candidate, None)),
            Err(rejection) if keep_rejected => walked.push((candidate, Some(rejection))),
            Err(_) => {}
        };
        if let Some(pending) = state.pending_decision() {
            // A path that does not lead to a Choice lists nothing: `transition` would refuse every
            // Answer as a data mismatch.
            let answers: Vec<Answer> = match triggers::asked(self, state, pending.paused()) {
                Ok(triggers::Asked::Options(options)) => (0..options).map(Answer::Option).collect(),
                Ok(triggers::Asked::Candidates(cards)) => {
                    cards.into_iter().map(Answer::Card).collect()
                }
                // Keep first, then redraw (ADR-0092).
                Ok(triggers::Asked::Redraw) => {
                    vec![Answer::Redraw(false), Answer::Redraw(true)]
                }
                Err(_) => Vec::new(),
            };
            for answer in answers {
                consider(Action::Answer {
                    player: pending.decider(),
                    answer,
                });
            }
            return walked;
        }
        // While a window is open the Player with Priority may Pass, then take the window's
        // Actions in the order it lists them (ADR-0037).
        let (listed, actor, abilities) = if let Some(window) = self.open_window(state) {
            let Some(priority) = state.priority() else {
                return Vec::new();
            };
            consider(Action::Pass { player: priority });
            (window.actions(), priority, window.abilities())
        } else {
            let Some(listed) = current_action_phase(self, state) else {
                return Vec::new();
            };
            (
                listed,
                state.active_player(),
                current_phase_allows_abilities(self, state),
            )
        };
        for id in listed {
            let Some(declared) = self.definition().action(id) else {
                continue;
            };
            for filling in arguments::fillings(self, state, actor, declared) {
                consider(Action::Declared {
                    player: actor,
                    action: id.clone(),
                    arguments: filling.into_iter().map(Argument::Card).collect(),
                });
            }
        }
        // Then, in a window or an action phase that allows abilities, the activated abilities of the
        // actor's cards in any Active Zone, in ascending Card Instance Id, then Ability Index
        // (ADR-0038, ADR-0075, ADR-0076).
        if abilities {
            let mut mine: Vec<CardInstanceId> = state
                .cards()
                .iter()
                .filter(|card| {
                    card.owner() == actor
                        && state
                            .zone_of(card.id())
                            .is_some_and(|zone| self.definition().is_effects_active_zone(zone))
                })
                .map(CardInstance::id)
                .collect();
            mine.sort();
            for card in mine {
                let Some(definition) = state
                    .card(card)
                    .and_then(|instance| self.catalog().card(instance.definition()))
                else {
                    continue;
                };
                for (index, effect) in definition.effects().iter().enumerate() {
                    if let (CardEffect::Activated(_), Ok(ability)) = (effect, u32::try_from(index))
                    {
                        consider(Action::Activate {
                            player: actor,
                            card,
                            ability,
                        });
                    }
                }
            }
        }
        walked
    }
}
