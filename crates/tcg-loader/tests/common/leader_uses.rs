//! What a scene of `leader_scene` plays with its cards, and the check of a new card, shared by the
//! test files that include it beside that module with
//! `#[path = "common/leader_uses.rs"] mod leader_uses;`.

use tcg_engine::declarative::{Action, CardInstanceId};
use tcg_engine::ruleset_definition::{CardTypeId, FieldValue, Initializer, StateName};
use tcg_selfplay::{state_failures, Stateful};

use crate::leader_scene::{declared, p, state_became, Game};

/// Seat 0 plays `card` as a Character.
pub fn play(card: CardInstanceId) -> Action {
    declared(0, "play_character", &[card])
}

/// Seat 0 uses the activated ability of `card`.
pub fn activate(card: CardInstanceId) -> Action {
    Action::Activate {
        player: p(0),
        card,
        ability: 0,
    }
}

impl<'a> Game<'a> {
    /// The Card Type of `card`.
    fn card_type(&self, card: CardInstanceId) -> &'a CardTypeId {
        self.state
            .card(card)
            .and_then(|instance| self.ruleset.catalog().card(instance.definition()))
            .expect("the card is in the catalog")
            .card_type()
    }

    /// Sets away from its initial value every instance state of `card` that still has it,
    /// `knocked_out` excepted: a bool is flipped and an int is one more. The states are read from
    /// the definition, so a state the ruleset adds later is set too.
    pub fn use_up(&mut self, card: CardInstanceId) {
        let card_type = self.card_type(card);
        let states = self
            .ruleset
            .definition()
            .card_type(card_type)
            .expect("the card's type is declared")
            .instance_state();
        let events = states
            .iter()
            .filter(|state| state.name().as_str() != "knocked_out")
            .filter_map(|state| {
                let name = state.name().as_str();
                let Initializer::Literal(initial) = state.init() else {
                    panic!("`{name}` starts at a field, which this scene does not read");
                };
                let away = match initial {
                    FieldValue::Bool(value) => FieldValue::Bool(!value),
                    FieldValue::Int(value) => FieldValue::Int(value + 1),
                    other => panic!("`{name}` starts at {other:?}, which this scene does not set"),
                };
                (self.value(card, name) == *initial).then(|| state_became(card, name, away))
            })
            .collect();
        self.arrange(events);
    }

    /// Asserts that every instance state of `card` is its initial one, `knocked_out` apart, which is
    /// `ko` on a card that has it.
    pub fn assert_new_card(&self, card: CardInstanceId, ko: bool, what: &str) {
        let card_type = self.card_type(card);
        let has_knocked_out =
            self.ruleset
                .definition()
                .card_type(card_type)
                .is_some_and(|declared| {
                    declared
                        .instance_state()
                        .iter()
                        .any(|state| state.name().as_str() == "knocked_out")
                });
        let exceptions: Vec<(&str, FieldValue)> = has_knocked_out
            .then_some(("knocked_out", FieldValue::Bool(ko)))
            .into_iter()
            .collect();
        let failures = state_failures(
            self.ruleset.definition(),
            Stateful::Card(card_type),
            |name| {
                self.state
                    .card(card)
                    .and_then(|instance| instance.state_value(&StateName::new(name)))
                    .cloned()
            },
            &exceptions,
        );
        assert_eq!(failures, Vec::<String>::new(), "{what}");
    }
}
