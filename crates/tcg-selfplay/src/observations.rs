//! The correctness net over Observations (ADR-0031, ADR-0048): the three Invariants that hold for
//! every Viewer at every step, and the Relabelling the leak check is made of.
//!
//! - *Observations stay consistent*: the Observed Events of a transition, applied to the previous
//!   Observed GameState, give the next one ([`check_observed_consistency`]).
//! - *Observations ignore hidden cards*: what a Viewer observes does not change when the cards it
//!   cannot see are relabelled in the GameState and the trace alike, as do its observed Legal
//!   Actions ([`check_hidden_cards_ignored`], fed by [`HiddenCardsFold`], [`relabel`] and
//!   [`replay_observed_step`]).
//! - *Observed Actions round-trip*: translating a Viewer's Observed Legal Actions back gives its
//!   Actions from `legal_actions`, in the same order ([`check_observed_actions`]).
//!
//! Like the rest of the crate it uses only the public API of `tcg-engine`. Nothing here reads the
//! Observer except through its public accessors, and the Hidden Cards are computed from the Events
//! and the zones' Visibility, never from the Observer, so the check does not trust what it tests.

use std::collections::{BTreeMap, BTreeSet};

use tcg_engine::card_catalog::CardId;
use tcg_engine::declarative::{
    Action, Answer, Argument, CardInstanceId, Continuation, DeclarativeRuleset, EffectSource,
    Event, GameState, ObservationError, ObservedEvent, ObservedGameState, ObservedGameStateParts,
    ObservedStep, Observer, PausedFrame, StackSource, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::RandomState;
use tcg_engine::ruleset::{EventTrace, Observations, Transition};
use tcg_engine::ruleset_definition::{CardTypeId, Face, FieldValue, StateName, Visibility, ZoneId};

use crate::invariants::{Invariant, InvariantViolation};

/// The constant the Relabelling's generator is derived with: one
/// `RandomState::from_seed(Seed(seed.0 ^ RELABEL_STREAM))` per Game, separate from the GameState's
/// Random State and from the policy's ([`POLICY_STREAM`](tcg_engine::policy::POLICY_STREAM)). The Relabelling
/// never touches either of those, so verifying a record reproduces the same Relabelling.
pub const RELABEL_STREAM: u64 = 0x7265_6c61_6265_6c31;

/// The Events of a Game so far, in order: the creation trace, then the trace of each accepted
/// transition. The last trace is the current step's, or the creation is when there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GameEvents {
    pub(crate) creation: Vec<Event>,
    pub(crate) traces: Vec<Vec<Event>>,
}

#[cfg(test)]
impl GameEvents {
    /// Every Event of the Game so far, in order.
    fn all(&self) -> impl Iterator<Item = &Event> {
        self.creation.iter().chain(self.traces.iter().flatten())
    }
}

/// A Game replayed from the Empty GameState to the end of one step, and the Observed Step of a
/// Viewer there: the Relabelled Game when the Events were relabelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplayedStep {
    /// The GameState at the end of the step, folded from the Empty GameState.
    pub(crate) state: GameState,
    pub(crate) step: ObservedStep,
}

/// The Events and the Action of a step after the Relabelling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Relabelled {
    pub(crate) events: GameEvents,
    pub(crate) action: Option<Action>,
}

/// Whether `viewer` sees the cards of `owner`'s zone `zone` (ADR-0004, ADR-0028): `public` every
/// Viewer, `owner` that zone's Player only, `hidden` nobody, its owner included. A zone the
/// Ruleset does not declare is not seen, and neither is any Viewer this crate does not know.
fn sees(ruleset: &DeclarativeRuleset, viewer: Viewer, owner: PlayerId, zone: &ZoneId) -> bool {
    let Some(declared) = ruleset.definition().zone(zone) else {
        return false;
    };
    match (declared.visibility(), viewer) {
        (Visibility::Public, _) => true,
        (Visibility::Owner, Viewer::Player(player)) => player == owner,
        _ => false,
    }
}

/// Whether `viewer` knows the identity of a card of `owner` that is `face` in `owner`'s zone
/// `zone`: the zone is seen and the card is face-up or the Viewer is its owner (ADR-0048). A
/// face-down card of another Player is seen, as a Concealed Card, but not known.
fn knows(
    ruleset: &DeclarativeRuleset,
    viewer: Viewer,
    owner: PlayerId,
    zone: &ZoneId,
    face: Face,
) -> bool {
    sees(ruleset, viewer, owner, zone) && (face == Face::Up || viewer == Viewer::Player(owner))
}

/// The Hidden Cards of one Viewer, followed one list of Events at a time (ADR-0080): the cards
/// whose identity was never revealed to the Viewer by any Event of the Game so far, the step's own
/// trace included (ADR-0048), once the creation trace and each trace up to the step are followed, in
/// order. The Viewer learns a card's identity when the card is in a zone it sees while it is face-up
/// or the Viewer is its owner:
///
/// - at its `CardCreated` (a card is created face-up);
/// - at a `CardMoved`, if the Viewer knew it at `from` with the Face it had before, or `to` is
///   seen (the move lands it face-up);
/// - at a `CardMovedFaceDown`, if the Viewer knew it at `from` with the Face it had before, or is
///   its owner and sees `to`;
/// - at a `CardTurned`, if the Viewer knows it in the zone it is in with the new Face.
///
/// What was learned stays learned: a card turned down again is not hidden again. They are computed
/// from the Events, folded into a zone and a Face per card, and the zones' Visibility, never from
/// the Observer.
pub(crate) struct HiddenCardsFold {
    viewer: Viewer,
    created: BTreeSet<CardInstanceId>,
    revealed: BTreeSet<CardInstanceId>,
    /// The Face of each card, folded from the Events (a card is created face-up) and, with the
    /// owner, the zone it is in.
    faces: BTreeMap<CardInstanceId, (PlayerId, ZoneId, Face)>,
}

impl HiddenCardsFold {
    /// The fold of `viewer` before any Event.
    pub(crate) fn new(viewer: Viewer) -> Self {
        HiddenCardsFold {
            viewer,
            created: BTreeSet::new(),
            revealed: BTreeSet::new(),
            faces: BTreeMap::new(),
        }
    }

    /// Follows `events`, the next Events of the Game.
    pub(crate) fn follow(&mut self, ruleset: &DeclarativeRuleset, events: &[Event]) {
        let viewer = self.viewer;
        for event in events {
            match event {
                Event::CardCreated {
                    card, owner, zone, ..
                } => {
                    self.created.insert(*card);
                    self.faces.insert(*card, (*owner, zone.clone(), Face::Up));
                    if knows(ruleset, viewer, *owner, zone, Face::Up) {
                        self.revealed.insert(*card);
                    }
                }
                Event::CardMoved {
                    card,
                    player,
                    from,
                    to,
                } => {
                    let before = self.faces.get(card).map_or(Face::Up, |(_, _, face)| *face);
                    if knows(ruleset, viewer, *player, from, before)
                        || knows(ruleset, viewer, *player, to, Face::Up)
                    {
                        self.revealed.insert(*card);
                    }
                    self.faces.insert(*card, (*player, to.clone(), Face::Up));
                }
                Event::CardMovedFaceDown {
                    card,
                    player,
                    from,
                    to,
                } => {
                    let before = self.faces.get(card).map_or(Face::Up, |(_, _, face)| *face);
                    if knows(ruleset, viewer, *player, from, before)
                        || (viewer == Viewer::Player(*player) && sees(ruleset, viewer, *player, to))
                    {
                        self.revealed.insert(*card);
                    }
                    self.faces.insert(*card, (*player, to.clone(), Face::Down));
                }
                Event::CardTurned { card, face } => {
                    if let Some((owner, zone, held)) = self.faces.get_mut(card) {
                        if knows(ruleset, viewer, *owner, zone, *face) {
                            self.revealed.insert(*card);
                        }
                        *held = *face;
                    }
                }
                _ => {}
            }
        }
    }

    /// The Hidden Cards after the Events followed so far.
    pub(crate) fn hidden(&self) -> BTreeSet<CardInstanceId> {
        self.created.difference(&self.revealed).copied().collect()
    }
}

/// The Hidden Cards of `viewer` after `events`, computed from every Event of the Game at once: the
/// oracle of [`HiddenCardsFold`] in the unit tests, written apart from it. The harness does not call
/// it: it would scan the whole Game again at every step (ADR-0080).
#[cfg(test)]
pub(crate) fn hidden_cards(
    ruleset: &DeclarativeRuleset,
    viewer: Viewer,
    events: &GameEvents,
) -> BTreeSet<CardInstanceId> {
    let mut created = BTreeSet::new();
    let mut revealed = BTreeSet::new();
    // The Face of each card, folded from the Events (a card is created face-up) and, with the
    // owner, the zone it is in.
    let mut faces: BTreeMap<CardInstanceId, (PlayerId, ZoneId, Face)> = BTreeMap::new();
    for event in events.all() {
        match event {
            Event::CardCreated {
                card, owner, zone, ..
            } => {
                created.insert(*card);
                faces.insert(*card, (*owner, zone.clone(), Face::Up));
                if knows(ruleset, viewer, *owner, zone, Face::Up) {
                    revealed.insert(*card);
                }
            }
            Event::CardMoved {
                card,
                player,
                from,
                to,
            } => {
                let before = faces.get(card).map_or(Face::Up, |(_, _, face)| *face);
                if knows(ruleset, viewer, *player, from, before)
                    || knows(ruleset, viewer, *player, to, Face::Up)
                {
                    revealed.insert(*card);
                }
                faces.insert(*card, (*player, to.clone(), Face::Up));
            }
            Event::CardMovedFaceDown {
                card,
                player,
                from,
                to,
            } => {
                let before = faces.get(card).map_or(Face::Up, |(_, _, face)| *face);
                if knows(ruleset, viewer, *player, from, before)
                    || (viewer == Viewer::Player(*player) && sees(ruleset, viewer, *player, to))
                {
                    revealed.insert(*card);
                }
                faces.insert(*card, (*player, to.clone(), Face::Down));
            }
            Event::CardTurned { card, face } => {
                if let Some((owner, zone, held)) = faces.get_mut(card) {
                    if knows(ruleset, viewer, *owner, zone, *face) {
                        revealed.insert(*card);
                    }
                    *held = *face;
                }
            }
            _ => {}
        }
    }
    created.difference(&revealed).copied().collect()
}

/// One of the places a `CardCreated` can be: a list of Events and a position in it.
type At = (usize, usize);

/// Relabels the cards of `to_relabel` in `events` and `action`. `to_relabel` is the set of Hidden
/// Cards in a real check; a test passes a seen card to see what a leak looks like.
///
/// It draws from `rng` in this fixed order, with Fisher-Yates:
/// 1. *Definitions*: the `CardCreated.definition` values of those cards are shuffled among the cards
///    of the same card type, each with the `CardCreated.state` that goes with it, one shuffle per
///    card type in the ruleset's declaration order (ADR-0048; before it, definitions were shuffled
///    among all of them and the state stayed behind). A definition the catalog does not know is
///    its own last class.
/// 2. *Ids*: within each class of those cards created in the creation trace with the same owner
///    and the same creation zone, the classes by smallest id, the ids are shuffled. Ids stay dense
///    in creation order and a moved card still starts in its owner's zone. Each `CardCreated`
///    keeps its position and id and takes the definition and state of the card that is renamed to
///    that id; every other Event, and the Action's arguments, map their ids through the same
///    permutation.
/// 3. *Unseen order*: in each `ZoneShuffled` of a zone `viewer` cannot see, in Event order, the
///    positions that hold those cards are shuffled among themselves. A `ZoneShuffled` carried in
///    the `unscanned` Events of a `DecisionPending` is visited at the position of that Event, the
///    carried Events in their own order, and shuffled by the same code (ADR-0036).
pub(crate) fn relabel(
    ruleset: &DeclarativeRuleset,
    viewer: Viewer,
    to_relabel: &BTreeSet<CardInstanceId>,
    events: &GameEvents,
    action: Option<&Action>,
    rng: &mut RandomState,
) -> Relabelled {
    let mut out = events.clone();
    let mut lists: Vec<&mut Vec<Event>> = std::iter::once(&mut out.creation)
        .chain(out.traces.iter_mut())
        .collect();

    // 1. Definitions with their instance state, among the `CardCreated` of the cards to relabel
    // that are of one card type.
    let card_type_of = |definition: &CardId| -> Option<CardTypeId> {
        ruleset
            .catalog()
            .card(definition)
            .map(|found| found.card_type().clone())
    };
    let mut classes_of_type: Vec<(Option<CardTypeId>, Vec<At>)> = ruleset
        .definition()
        .card_types()
        .iter()
        .map(|card_type| (Some(card_type.id().clone()), Vec::new()))
        .collect();
    classes_of_type.push((None, Vec::new()));
    for (list, events) in lists.iter().enumerate() {
        for (index, event) in events.iter().enumerate() {
            if let Event::CardCreated {
                card, definition, ..
            } = event
            {
                if to_relabel.contains(card) {
                    let kind = card_type_of(definition);
                    if let Some((_, slots)) =
                        classes_of_type.iter_mut().find(|(class, _)| *class == kind)
                    {
                        slots.push((list, index));
                    }
                }
            }
        }
    }
    for (_, slots) in &classes_of_type {
        let mut pairs: Vec<(CardId, Vec<(StateName, FieldValue)>)> = slots
            .iter()
            .filter_map(|&(list, index)| match lists[list].get(index) {
                Some(Event::CardCreated {
                    definition, state, ..
                }) => Some((definition.clone(), state.clone())),
                _ => None,
            })
            .collect();
        rng.shuffle(&mut pairs);
        for (&(list, index), (shuffled, shuffled_state)) in slots.iter().zip(pairs) {
            if let Some(Event::CardCreated {
                definition, state, ..
            }) = lists[list].get_mut(index)
            {
                *definition = shuffled;
                *state = shuffled_state;
            }
        }
    }

    // 2. Ids, within the classes of the creation trace.
    let mut classes: BTreeMap<(PlayerId, ZoneId), Vec<CardInstanceId>> = BTreeMap::new();
    let mut created: BTreeMap<CardInstanceId, (CardId, Vec<(StateName, FieldValue)>)> =
        BTreeMap::new();
    for event in lists[0].iter() {
        if let Event::CardCreated {
            card,
            owner,
            definition,
            zone,
            state,
        } = event
        {
            if to_relabel.contains(card) {
                classes
                    .entry((*owner, zone.clone()))
                    .or_default()
                    .push(*card);
                created.insert(*card, (definition.clone(), state.clone()));
            }
        }
    }
    let mut classes: Vec<Vec<CardInstanceId>> = classes.into_values().collect();
    for class in &mut classes {
        class.sort();
    }
    classes.sort_by_key(|class| class.first().copied());
    let mut permutation: BTreeMap<CardInstanceId, CardInstanceId> = BTreeMap::new();
    let mut renamed_from: BTreeMap<CardInstanceId, CardInstanceId> = BTreeMap::new();
    for class in &classes {
        let mut shuffled = class.clone();
        rng.shuffle(&mut shuffled);
        for (&card, &renamed) in class.iter().zip(&shuffled) {
            permutation.insert(card, renamed);
            renamed_from.insert(renamed, card);
        }
    }
    let map = |card: CardInstanceId| permutation.get(&card).copied().unwrap_or(card);
    for (list, events) in lists.iter_mut().enumerate() {
        for event in events.iter_mut() {
            match event {
                Event::CardCreated {
                    card,
                    definition,
                    state,
                    ..
                } if list == 0 => {
                    if let Some((own_definition, own_state)) =
                        renamed_from.get(card).and_then(|from| created.get(from))
                    {
                        *definition = own_definition.clone();
                        *state = own_state.clone();
                    }
                }
                other => relabel_ids(other, &map),
            }
        }
    }
    let action = action.map(|action| match action {
        Action::Declared {
            player,
            action,
            arguments,
        } => Action::Declared {
            player: *player,
            action: action.clone(),
            arguments: arguments
                .iter()
                .map(|&Argument::Card(card)| Argument::Card(map(card)))
                .collect(),
        },
        // A Pass and a Concede name no card.
        Action::Pass { .. } | Action::Concede { .. } => action.clone(),
        // An Activate names the card that carries the ability, through the same permutation.
        Action::Activate {
            player,
            card,
            ability,
        } => Action::Activate {
            player: *player,
            card: map(*card),
            ability: *ability,
        },
        // An option Answer and a redraw Answer name no card; a card Answer names one, through the
        // same permutation.
        Action::Answer {
            player,
            answer: Answer::Card(card),
        } => Action::Answer {
            player: *player,
            answer: Answer::Card(map(*card)),
        },
        Action::Answer {
            answer: Answer::Option(_) | Answer::Redraw(_),
            ..
        } => action.clone(),
    });

    // 3. The order of the zones the Viewer cannot see.
    for events in lists.iter_mut() {
        for event in events.iter_mut() {
            match event {
                Event::DecisionPending { paused, .. } => {
                    for carried in &mut paused.unscanned {
                        reshuffle_unseen_order(ruleset, viewer, to_relabel, carried, rng);
                    }
                }
                other => reshuffle_unseen_order(ruleset, viewer, to_relabel, other, rng),
            }
        }
    }

    Relabelled {
        events: out,
        action,
    }
}

/// Step 3 of the Relabelling for one Event: if it is a `ZoneShuffled` of a zone `viewer` cannot
/// see, the positions that hold cards of `to_relabel` are shuffled among themselves. Any other
/// Event, and a shuffle of a zone the Viewer sees, is left as it is and draws nothing.
fn reshuffle_unseen_order(
    ruleset: &DeclarativeRuleset,
    viewer: Viewer,
    to_relabel: &BTreeSet<CardInstanceId>,
    event: &mut Event,
    rng: &mut RandomState,
) {
    if let Event::ZoneShuffled {
        player,
        zone,
        order,
        ..
    } = event
    {
        if sees(ruleset, viewer, *player, zone) {
            return;
        }
        let held: Vec<usize> = (0..order.len())
            .filter(|&index| to_relabel.contains(&order[index]))
            .collect();
        let mut cards: Vec<CardInstanceId> = held.iter().map(|&index| order[index]).collect();
        rng.shuffle(&mut cards);
        for (&index, card) in held.iter().zip(cards) {
            order[index] = card;
        }
    }
}

/// Maps the card a paused list of effects names through `map`; an action's and setup's name none.
fn relabel_source(source: &mut EffectSource, map: &impl Fn(CardInstanceId) -> CardInstanceId) {
    match source {
        EffectSource::Trigger(trigger) => trigger.card = map(trigger.card),
        EffectSource::Named { card, .. } => *card = map(*card),
        EffectSource::Action { .. } | EffectSource::Setup { .. } | EffectSource::Fizzled { .. } => {
        }
    }
}

/// Maps the cards a list that waits names through `map`: its source and its bound names.
fn relabel_frame(frame: &mut PausedFrame, map: &impl Fn(CardInstanceId) -> CardInstanceId) {
    relabel_source(&mut frame.source, map);
    for bound in &mut frame.bound {
        bound.card = map(bound.card);
    }
}

/// Maps every card id an Event names through `map`. The match is exhaustive, so a new Event must
/// say whether it names cards. A `CardCreated` is relabelled by position, where it is created, not
/// here. The Paused Resolution of a `DecisionPending` names cards too, its trigger, its queue, the
/// Events it carries (ADR-0033), the cards of its bound names and those of the lists that wait for it, and so does the card of a Card
/// Answer (ADR-0034): they go through the same permutation.
fn relabel_ids(event: &mut Event, map: &impl Fn(CardInstanceId) -> CardInstanceId) {
    match event {
        Event::CardMoved { card, .. }
        | Event::CardMovedFaceDown { card, .. }
        | Event::CardTurned { card, .. }
        | Event::CardStateChanged { card, .. }
        | Event::OpeningItemRebound { card, .. } => {
            *card = map(*card);
        }
        Event::LastingEffectBegan { effect } | Event::LastingEffectEnded { effect } => {
            effect.card = map(effect.card);
        }
        Event::ZoneShuffled { order, .. } => {
            for card in order.iter_mut() {
                *card = map(*card);
            }
        }
        Event::DecisionPending { paused, .. } => {
            relabel_source(&mut paused.source, map);
            for queued in &mut paused.queue {
                queued.card = map(queued.card);
            }
            for carried in &mut paused.unscanned {
                relabel_ids(carried, map);
            }
            for bound in &mut paused.bound {
                bound.card = map(bound.card);
            }
            // The lists that wait for the paused one (ADR-0090), and the one that waits for the
            // queue to empty (ADR-0096).
            for frame in &mut paused.outer {
                relabel_frame(frame, map);
            }
            for waiting in &mut paused.then {
                if let Continuation::Effects(frame) = waiting {
                    relabel_frame(frame, map);
                }
            }
        }
        Event::DecisionAnswered {
            answer: Answer::Card(card),
            ..
        } => {
            *card = map(*card);
        }
        // The Stack Items name the cards they bound, and an ability's source the card that carries
        // it (ADR-0037, ADR-0038).
        Event::ItemPushed { item } | Event::ItemResolved { item } | Event::ItemFizzled { item } => {
            for bound in &mut item.bound {
                bound.card = map(bound.card);
            }
            if let StackSource::Ability { card, .. } = &mut item.source {
                *card = map(*card);
            }
        }
        // Player state names no card (ADR-0041).
        Event::CardCreated { .. }
        | Event::PlayerStateChanged { .. }
        | Event::TurnBegan { .. }
        | Event::PhaseBegan { .. }
        | Event::MomentReached { .. }
        | Event::DrawFromEmptyZone { .. }
        | Event::GameEnded { .. }
        | Event::DecisionAnswered {
            answer: Answer::Option(_) | Answer::Redraw(_),
            ..
        } => {}
    }
}

/// The Observed Step of `viewer` at the end of the last step of `events`, built from scratch: the
/// Events folded from `empty` (`apply_trace`), a fresh Observer from `empty` over every Event
/// before the step, then the step itself followed with `action` (`None` at the Opening Position,
/// where the step is the creation trace).
///
/// An error is the text that names it: the Events do not apply, or the Observer cannot follow
/// them.
pub(crate) fn replay_observed_step(
    ruleset: &DeclarativeRuleset,
    viewer: Viewer,
    empty: &GameState,
    events: GameEvents,
    action: Option<&Action>,
) -> Result<ReplayedStep, String> {
    let observation = |error: ObservationError| {
        format!("the relabelled Game cannot be observed: {error} ({error:?})")
    };
    let apply = |from: &GameState, trace: &[Event]| {
        from.apply_trace(trace)
            .map_err(|error| format!("the relabelled Events do not apply: {error}"))
    };
    let mut observer = ruleset.observer(viewer, empty, &[]).map_err(observation)?;
    let GameEvents {
        creation,
        mut traces,
    } = events;
    let (state, observed_events, taken, observed) = match traces.pop() {
        None => {
            let observed_events = ruleset
                .follow_events(&mut observer, empty, &creation)
                .map_err(observation)?;
            let state = apply(empty, &creation)?;
            let observed = ruleset.observe(&observer, &state).map_err(observation)?;
            (state, observed_events, None, observed)
        }
        Some(last) => {
            let Some(action) = action else {
                return Err("the relabelled step has Events but no Action".to_string());
            };
            // The Events before the step, in one list: moved, not copied.
            let mut before = creation;
            before.extend(traces.into_iter().flatten());
            ruleset
                .follow_events(&mut observer, empty, &before)
                .map_err(observation)?;
            let previous = apply(empty, &before)?;
            let next = apply(&previous, &last)?;
            let transition = Transition {
                state: next,
                trace: EventTrace::new(last),
            };
            let followed = ruleset
                .follow_transition(&mut observer, &previous, action, &transition)
                .map_err(observation)?;
            (
                transition.state,
                followed.events,
                Some(followed.action),
                followed.state,
            )
        }
    };
    let step = ruleset
        .observed_step(&observer, &state, observed_events, taken, observed)
        .map_err(observation)?;
    Ok(ReplayedStep { state, step })
}

fn violation(invariant: Invariant, viewer: Viewer, detail: String) -> Vec<InvariantViolation> {
    vec![InvariantViolation {
        invariant,
        viewer: Some(viewer),
        detail,
    }]
}

/// Observations stay consistent: applying `events`, the Observed Events of a transition, to
/// `previous`, the Viewer's previous Observed GameState, gives `next`. A violation names the first
/// part that differs, or the Observed Event that does not apply.
pub fn check_observed_consistency(
    viewer: Viewer,
    previous: &ObservedGameState,
    events: &[ObservedEvent],
    next: &ObservedGameState,
) -> Vec<InvariantViolation> {
    let detail = match previous.apply_events(events) {
        Err(error) => Some(format!(
            "the Observed Events do not apply to the previous Observed GameState: {error}"
        )),
        Ok(applied) => observed_state_difference(&applied, "applying the Observed Events", next, "the next one")
            .map(|difference| {
                format!("applying the Observed Events does not give the next Observed GameState: {difference}")
            }),
    };
    detail
        .map(|detail| violation(Invariant::ObservationsStayConsistent, viewer, detail))
        .unwrap_or_default()
}

/// Observations ignore hidden cards: the Observed Step of a Viewer, and the Observed Step of the
/// Relabelled Game, must be equal. A violation names the first observed part that differs: an
/// Observed Event, the Taken Action, a field of the Observed GameState, a Derived Read or a Legal
/// Action.
pub fn check_hidden_cards_ignored(
    observed: &ObservedStep,
    relabelled: &ObservedStep,
) -> Vec<InvariantViolation> {
    observed_step_difference(observed, relabelled)
        .map(|difference| {
            violation(
                Invariant::ObservationsIgnoreHiddenCards,
                observed.viewer,
                format!(
                    "the Observed Step changes when the Viewer's hidden cards are relabelled: {difference}"
                ),
            )
        })
        .unwrap_or_default()
}

/// The first part in which two Observed Steps differ; the second is the relabelled one.
fn observed_step_difference(observed: &ObservedStep, relabelled: &ObservedStep) -> Option<String> {
    if let Some(index) = observed
        .events
        .iter()
        .zip(&relabelled.events)
        .position(|(one, other)| one != other)
    {
        return Some(format!(
            "the Observed Event at index {index} differs: {:?}, and {:?} when relabelled",
            observed.events[index], relabelled.events[index]
        ));
    }
    if observed.events.len() != relabelled.events.len() {
        return Some(format!(
            "the number of Observed Events differs: {}, and {} when relabelled",
            observed.events.len(),
            relabelled.events.len()
        ));
    }
    if observed.taken != relabelled.taken {
        return Some(format!(
            "the Taken Action differs: {:?}, and {:?} when relabelled",
            observed.taken, relabelled.taken
        ));
    }
    if let Some(difference) =
        observed_state_difference(&observed.state, "observed", &relabelled.state, "relabelled")
    {
        return Some(format!("the Observed GameState differs: {difference}"));
    }
    if let Some(index) = observed
        .derived_reads
        .iter()
        .zip(&relabelled.derived_reads)
        .position(|(one, other)| one != other)
    {
        let (card, field, read) = &observed.derived_reads[index];
        return Some(format!(
            "the Derived Read of {card:?} {} is {read}, and {:?} when relabelled",
            field.as_str(),
            relabelled.derived_reads[index].2
        ));
    }
    if observed.derived_reads.len() != relabelled.derived_reads.len() {
        return Some(format!(
            "the number of Derived Reads differs: {}, and {} when relabelled",
            observed.derived_reads.len(),
            relabelled.derived_reads.len()
        ));
    }
    if let Some(index) = observed
        .legal_actions
        .iter()
        .zip(&relabelled.legal_actions)
        .position(|(one, other)| one != other)
    {
        return Some(format!(
            "the Legal Action at index {index} differs: {:?}, and {:?} when relabelled",
            observed.legal_actions[index], relabelled.legal_actions[index]
        ));
    }
    (observed.legal_actions.len() != relabelled.legal_actions.len()).then(|| {
        format!(
            "the number of Legal Actions differs: {}, and {} when relabelled",
            observed.legal_actions.len(),
            relabelled.legal_actions.len()
        )
    })
}

/// The first part in which two Observed GameStates differ, or `None` when they are equal: the
/// Turn Number, the Active Player, the phase, the outcome, a Player's Player state (ADR-0041), a
/// Player's zone (its count, then its cards), then the Visible Cards (their number, then one's
/// owner, definition, state or Face), then the Concealed Cards (their number, then one), then the
/// Lasting Effects (ADR-0086).
fn observed_state_difference(
    one: &ObservedGameState,
    one_name: &str,
    other: &ObservedGameState,
    other_name: &str,
) -> Option<String> {
    if one == other {
        return None;
    }
    // Every member of the Observed GameState is named here with no `..`, so that a new one does not
    // compile until its comparison is added below (guardrail #222). The Viewer alone has none: the
    // two states of a comparison are observed for one Viewer.
    let ObservedGameStateParts {
        viewer: _,
        player_order: _,
        active_player: _,
        turn_number: _,
        phase: _,
        outcome: _,
        pending: _,
        stack: _,
        player_state: _,
        zones: _,
        cards: _,
        concealed: _,
        lasting_effects: _,
    } = one.to_parts();
    if one.turn_number() != other.turn_number() {
        return Some(format!(
            "the Turn Number is {:?} in {one_name} and {:?} in {other_name}",
            one.turn_number().map(|turn| turn.get()),
            other.turn_number().map(|turn| turn.get())
        ));
    }
    if one.active_player() != other.active_player() {
        return Some(format!(
            "the Active Player is {:?} in {one_name} and {:?} in {other_name}",
            one.active_player(),
            other.active_player()
        ));
    }
    if one.phase() != other.phase() {
        return Some(format!(
            "the phase is {:?} in {one_name} and {:?} in {other_name}",
            one.phase(),
            other.phase()
        ));
    }
    if one.outcome() != other.outcome() {
        return Some(format!(
            "the outcome is {:?} in {one_name} and {:?} in {other_name}",
            one.outcome(),
            other.outcome()
        ));
    }
    if one.pending_decision() != other.pending_decision() {
        return Some(format!(
            "the Pending Decision is {:?} in {one_name} and {:?} in {other_name}",
            one.pending_decision(),
            other.pending_decision()
        ));
    }
    if one.stack() != other.stack() {
        return Some(format!(
            "the Stack is {:?} in {one_name} and {:?} in {other_name}",
            one.stack(),
            other.stack()
        ));
    }
    if one.players() != other.players() {
        return Some(format!(
            "the Players are {:?} in {one_name} and {:?} in {other_name}",
            one.players(),
            other.players()
        ));
    }
    for &player in one.players() {
        let (values, other_values) = (
            one.player_state(player).unwrap_or_default(),
            other.player_state(player).unwrap_or_default(),
        );
        if values != other_values {
            return Some(match values
                .iter()
                .zip(other_values)
                .find(|(entry, other_entry)| entry != other_entry)
            {
                Some(((state, value), (_, other_value))) => format!(
                    "the Player state `{}` of Player {} is {value:?} in {one_name} and {other_value:?} in {other_name}",
                    state.as_str(),
                    player.0
                ),
                None => format!(
                    "Player {} has {} Player state values in {one_name} and {} in {other_name}",
                    player.0,
                    values.len(),
                    other_values.len()
                ),
            });
        }
        let (zones, other_zones) = (
            one.zones(player).unwrap_or_default(),
            other.zones(player).unwrap_or_default(),
        );
        if zones.len() != other_zones.len() {
            return Some(format!(
                "Player {} has {} zones in {one_name} and {} in {other_name}",
                player.0,
                zones.len(),
                other_zones.len()
            ));
        }
        for (zone, other_zone) in zones.iter().zip(other_zones) {
            if zone.zone() != other_zone.zone() {
                return Some(format!(
                    "Player {}'s zones are {:?} in {one_name} and {:?} in {other_name}",
                    player.0,
                    zone.zone(),
                    other_zone.zone()
                ));
            }
            if zone.count() != other_zone.count() {
                return Some(format!(
                    "the zone `{}` of Player {} holds {} cards in {one_name} and {} in {other_name}",
                    zone.zone().as_str(),
                    player.0,
                    zone.count(),
                    other_zone.count()
                ));
            }
            if zone.cards() != other_zone.cards() {
                return Some(format!(
                    "the zone `{}` of Player {} holds {:?} in {one_name} and {:?} in {other_name}",
                    zone.zone().as_str(),
                    player.0,
                    zone.cards(),
                    other_zone.cards()
                ));
            }
        }
    }
    let (cards, other_cards) = (one.cards(), other.cards());
    if cards.len() != other_cards.len() {
        return Some(format!(
            "there are {} Visible Cards in {one_name} and {} in {other_name}",
            cards.len(),
            other_cards.len()
        ));
    }
    for (card, other_card) in cards.iter().zip(other_cards) {
        if card.card() != other_card.card() {
            return Some(format!(
                "the Visible Card {:?} in {one_name} is {:?} in {other_name}",
                card.card(),
                other_card.card()
            ));
        }
        if card.owner() != other_card.owner() {
            return Some(format!(
                "the Visible Card {:?} has owner {:?} in {one_name} and {:?} in {other_name}",
                card.card(),
                card.owner(),
                other_card.owner()
            ));
        }
        if card.definition() != other_card.definition() {
            return Some(format!(
                "the Visible Card {:?} has definition {:?} in {one_name} and {:?} in {other_name}",
                card.card(),
                card.definition(),
                other_card.definition()
            ));
        }
        if card.state() != other_card.state() {
            return Some(format!(
                "the Visible Card {:?} has state {:?} in {one_name} and {:?} in {other_name}",
                card.card(),
                card.state(),
                other_card.state()
            ));
        }
        if card.face() != other_card.face() {
            return Some(format!(
                "the Visible Card {:?} faces {:?} in {one_name} and {:?} in {other_name}",
                card.card(),
                card.face(),
                other_card.face()
            ));
        }
    }
    let (concealed, other_concealed) = (one.concealed_cards(), other.concealed_cards());
    if concealed.len() != other_concealed.len() {
        return Some(format!(
            "there are {} Concealed Cards in {one_name} and {} in {other_name}",
            concealed.len(),
            other_concealed.len()
        ));
    }
    for (card, other_card) in concealed.iter().zip(other_concealed) {
        if card != other_card {
            return Some(format!(
                "the Concealed Card {:?} is {card:?} in {one_name} and {other_card:?} in {other_name}",
                card.card()
            ));
        }
    }
    if one.lasting_effects() != other.lasting_effects() {
        return Some(format!(
            "the Lasting Effects are {:?} in {one_name} and {:?} in {other_name}",
            one.lasting_effects(),
            other.lasting_effects()
        ));
    }
    Some("they differ".to_string())
}

/// The Actions of `legal` whose Player is the Viewer, put through the sort of the Observed Listing
/// Order that `observed_legal_actions` documents (ADR-0048): the same runs, the same keys, except that
/// a run holding no Concealed Card is not sorted at all: on a listing the engine produces the sort
/// leaves it as it is, and a `legal` that is out of order is then still a violation. A card is
/// Concealed when the Viewer's Observed GameState `observed` holds it as a Concealed Card, which is
/// read there and not from the Observer's internals; `observer` only names the handle a card id has.
pub(crate) fn in_observed_listing_order<'a>(
    legal: &'a [Action],
    me: PlayerId,
    observer: &Observer,
    observed: &ObservedGameState,
) -> Vec<&'a Action> {
    /// What groups consecutive Actions into a run that is sorted: `None` for a Pass and an Activate.
    fn shape(action: &Action) -> Option<(bool, Option<&tcg_engine::ruleset_definition::ActionId>)> {
        match action {
            Action::Declared { action, .. } => Some((false, Some(action))),
            Action::Answer { .. } => Some((true, None)),
            Action::Pass { .. } | Action::Activate { .. } | Action::Concede { .. } => None,
        }
    }
    let key = |action: &Action| -> Vec<(u8, u32)> {
        let cards: Vec<CardInstanceId> = match action {
            Action::Declared { arguments, .. } => {
                arguments.iter().map(|&Argument::Card(card)| card).collect()
            }
            Action::Answer {
                answer: Answer::Card(card),
                ..
            } => vec![*card],
            _ => Vec::new(),
        };
        cards
            .into_iter()
            .map(|card| {
                let concealed = observer
                    .observed_card(card)
                    .filter(|&handle| observed.concealed_card(handle).is_some());
                match concealed {
                    Some(handle) => (1, handle.0),
                    None => (0, card.0),
                }
            })
            .collect()
    };
    let mut sorted = Vec::new();
    let mut run: Vec<&Action> = Vec::new();
    let mut run_shape = None;
    let flush = |run: &mut Vec<&'a Action>, sorted: &mut Vec<&'a Action>| {
        // A run with no Concealed Card is left as `legal` has it: the sort would put it in the
        // ascending order the engine lists in, and a misordered `legal` would go unnoticed.
        if run
            .iter()
            .any(|action| key(action).iter().any(|part| part.0 == 1))
        {
            run.sort_by_key(|action| key(action));
        }
        sorted.append(run);
    };
    for action in legal.iter().filter(|action| action.player() == me) {
        let this = shape(action);
        if this.is_none() || this != run_shape {
            flush(&mut run, &mut sorted);
            run_shape = this;
        }
        run.push(action);
    }
    flush(&mut run, &mut sorted);
    sorted
}

/// Observed Actions round-trip: the Observer's Observed Legal Actions in `state`, translated back,
/// are exactly the Actions of `legal` whose Player is the Viewer, in the Observed Listing Order
/// (`in_observed_listing_order`) and of the same number. `legal` is the Ruleset's listing of
/// `state`, the one the policy draws from; the Observer has followed `state`. An
/// `ObservationError` from any call is the violation. A violation names the first index at which
/// the two lists differ.
pub fn check_observed_actions(
    ruleset: &DeclarativeRuleset,
    observer: &Observer,
    state: &GameState,
    legal: &[Action],
) -> Vec<InvariantViolation> {
    let viewer = observer.viewer();
    let report = |detail: String| violation(Invariant::ObservedActionsRoundTrip, viewer, detail);
    let Viewer::Player(me) = viewer else {
        return report("the Viewer is not a Player".to_string());
    };
    let listed = match ruleset.observed_legal_actions(observer, state) {
        Ok(listed) => listed,
        Err(error) => {
            return report(format!(
                "the Observed Legal Actions cannot be listed: {error} ({error:?})"
            ));
        }
    };
    let mut translated = Vec::with_capacity(listed.len());
    for (index, observed) in listed.iter().enumerate() {
        match ruleset.translate_action(observer, observed) {
            Ok(action) => translated.push(action),
            Err(error) => {
                return report(format!(
                    "the Observed Legal Action at index {index} cannot be translated back: {error} ({error:?})"
                ));
            }
        }
    }
    let observed = match ruleset.observe(observer, state) {
        Ok(observed) => observed,
        Err(error) => {
            return report(format!(
                "the Observed GameState cannot be built: {error} ({error:?})"
            ));
        }
    };
    let expected = in_observed_listing_order(legal, me, observer, &observed);
    for index in 0..translated.len().max(expected.len()) {
        match (translated.get(index), expected.get(index)) {
            (Some(back), Some(listed)) if back == *listed => {}
            (Some(back), Some(listed)) => {
                return report(format!(
                    "the Legal Action at index {index} is {listed:?}, and translating the Observed Legal Action gives {back:?}"
                ));
            }
            (Some(back), None) => {
                return report(format!(
                    "the Legal Action at index {index} is missing, and translating the Observed Legal Action gives {back:?}"
                ));
            }
            (None, Some(listed)) => {
                return report(format!(
                    "the Legal Action at index {index} is {listed:?}, and it has no Observed Legal Action"
                ));
            }
            (None, None) => {}
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod concealed_tests;
