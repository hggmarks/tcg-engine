//! Reading an Observed Step and an Observed Action (ADR-0056), in the two stages of ADR-0055.
//!
//! Stage 1 is every shape error of the whole document: types, ranges, decimals and kinds, in the
//! order the fields are declared. The first one found is the error. Stage 2 is every engine check,
//! in the same order: the identifier grammar of each id, the Player Order of `state.players`, and
//! the Terminal Outcome of `state.outcome`. They are made while the document is read, and the first
//! is kept in `Reader::deferred` and reported only if the whole document had no stage 1 error, so
//! every stage 1 error precedes every stage 2 error wherever it is. The read values are built with
//! the engine's non-validating constructors.
//!
//! Nothing is checked against a ruleset or an Observer: whether a handle is held, whether an event
//! applies, whether a card is where it is said to be, is the Observer's and `translate_action`'s.

use tcg_engine::card_catalog::CardId;
use tcg_engine::declarative::{
    ActiveChange, ConcealedCard, DecisionKind, Loss, LossReason, ObservedAction, ObservedAnswer,
    ObservedArgument, ObservedBoundCard, ObservedCard, ObservedEvent, ObservedGameState,
    ObservedGameStateParts, ObservedLastingEffect, ObservedPendingDecision, ObservedStackItem,
    ObservedStackSource, ObservedStep, ObservedZone, TakenAction, TakenArgument, TerminalOutcome,
    Viewer, VisibleCard,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::{PlayerId, PlayerOrder};
use tcg_engine::ruleset_definition::{
    ActionId, CardTypeId, DurationId, Face, FieldName, FieldValue, MomentId, ParamName, PhaseId,
    PlayerStateId, ProhibitionId, StateName, WinConditionId, ZoneId,
};
use tcg_engine::turn::TurnNumber;

use crate::error::{WireError, WireErrorKind};
use crate::fields::{
    array, boolean, decimal_i64, kind, object, present, string, take, take_with_optional,
    unknown_kind, unsigned_32,
};
use crate::node::Node;
use crate::read::open;

pub(crate) fn read_observed_action(text: &str) -> Result<ObservedAction, WireError> {
    let tree = open(text)?;
    let root = DefinitionPath::root();
    let [_, action] = take(object(&tree, &root)?, &root, ["format_version", "action"])?;
    let mut reader = Reader::default();
    let at = root.key("action");
    let action = reader.action(action, &at)?;
    match reader.deferred.into_iter().next() {
        Some(error) => Err(error),
        None => Ok(action),
    }
}

pub(crate) fn read_observed_step(text: &str) -> Result<ObservedStep, WireError> {
    let tree = open(text)?;
    let root = DefinitionPath::root();
    let [_, viewer, events, taken, state, reads, legal] = take(
        object(&tree, &root)?,
        &root,
        [
            "format_version",
            "viewer",
            "events",
            "taken",
            "state",
            "derived_reads",
            "legal_actions",
        ],
    )?;
    let mut reader = Reader::default();
    let viewer = reader.viewer(viewer, &root.clone().key("viewer"))?;
    let events_at = root.clone().key("events");
    let mut read_events = Vec::new();
    for (index, event) in array(events, &events_at)?.iter().enumerate() {
        read_events.push(reader.event(event, &events_at.clone().index(index))?);
    }
    let taken = match present(taken) {
        None => None,
        Some(node) => Some(reader.taken(node, &root.clone().key("taken"))?),
    };
    let state = reader.state(viewer, state, &root.clone().key("state"))?;
    let reads_at = root.clone().key("derived_reads");
    let mut derived_reads = Vec::new();
    for (index, read) in array(reads, &reads_at)?.iter().enumerate() {
        derived_reads.push(reader.derived_read(read, &reads_at.clone().index(index))?);
    }
    let legal_at = root.clone().key("legal_actions");
    let mut legal_actions = Vec::new();
    for (index, action) in array(legal, &legal_at)?.iter().enumerate() {
        legal_actions.push(reader.action(action, &legal_at.clone().index(index))?);
    }
    // Stage 2: the first engine error of the document, in declared order. A state that is an
    // error is also in `deferred`, in its place, so the second pattern is the same error.
    match (reader.deferred.into_iter().next(), state) {
        (Some(error), _) | (None, Err(error)) => Err(error),
        (None, Ok(state)) => Ok(ObservedStep {
            viewer,
            events: read_events,
            taken,
            state,
            derived_reads,
            legal_actions,
        }),
    }
}

/// What reading has found wrong at stage 2 so far, in reading order.
#[derive(Default)]
struct Reader {
    deferred: Vec<WireError>,
}

type Fields = Vec<(StateName, FieldValue)>;

impl Reader {
    fn defer(&mut self, path: &DefinitionPath, kind: WireErrorKind) {
        self.deferred.push(WireError::new(path.clone(), kind));
    }

    /// An id: the text is parsed by the grammar. A text that fails is deferred (stage 2), and the id
    /// is the text as it is, which is never used: the document is rejected.
    fn ident<T>(
        &mut self,
        node: &Node,
        at: &DefinitionPath,
        parse: fn(&str) -> Option<T>,
        make: fn(&str) -> T,
    ) -> Result<T, WireError> {
        let text = string(node, at)?;
        Ok(parse(text).unwrap_or_else(|| {
            self.defer(
                at,
                WireErrorKind::InvalidIdentifier {
                    id: text.to_owned(),
                },
            );
            make(text)
        }))
    }

    fn zone(&mut self, node: &Node, at: &DefinitionPath) -> Result<ZoneId, WireError> {
        self.ident(node, at, ZoneId::parse, |text| ZoneId::new(text))
    }

    fn card_id(&mut self, node: &Node, at: &DefinitionPath) -> Result<CardId, WireError> {
        self.ident(node, at, CardId::parse, |text| CardId::new(text))
    }

    fn card_type(&mut self, node: &Node, at: &DefinitionPath) -> Result<CardTypeId, WireError> {
        self.ident(node, at, CardTypeId::parse, |text| CardTypeId::new(text))
    }

    fn state_name(&mut self, node: &Node, at: &DefinitionPath) -> Result<StateName, WireError> {
        self.ident(node, at, StateName::parse, |text| StateName::new(text))
    }

    fn player_state_id(
        &mut self,
        node: &Node,
        at: &DefinitionPath,
    ) -> Result<PlayerStateId, WireError> {
        self.ident(node, at, PlayerStateId::parse, |text| {
            PlayerStateId::new(text)
        })
    }

    fn phase(&mut self, node: &Node, at: &DefinitionPath) -> Result<PhaseId, WireError> {
        self.ident(node, at, PhaseId::parse, |text| PhaseId::new(text))
    }

    fn moment(&mut self, node: &Node, at: &DefinitionPath) -> Result<MomentId, WireError> {
        self.ident(node, at, MomentId::parse, |text| MomentId::new(text))
    }

    fn action_id(&mut self, node: &Node, at: &DefinitionPath) -> Result<ActionId, WireError> {
        self.ident(node, at, ActionId::parse, |text| ActionId::new(text))
    }

    fn param(&mut self, node: &Node, at: &DefinitionPath) -> Result<ParamName, WireError> {
        self.ident(node, at, ParamName::parse, |text| ParamName::new(text))
    }

    /// Why a Player lost: the id of a win condition, as a string, or an object, today only
    /// `{ "kind": "conceded" }` (ADR-0093).
    fn reason(&mut self, node: &Node, at: &DefinitionPath) -> Result<LossReason, WireError> {
        if let Node::Object(members) = node {
            return match kind(members, at)? {
                "conceded" => {
                    take(members, at, ["kind"])?;
                    Ok(LossReason::Conceded)
                }
                other => Err(unknown_kind(other, at)),
            };
        }
        self.ident(node, at, WinConditionId::parse, |text| {
            WinConditionId::new(text)
        })
        .map(LossReason::WinCondition)
    }

    fn field(&mut self, node: &Node, at: &DefinitionPath) -> Result<FieldName, WireError> {
        self.ident(node, at, FieldName::parse, |text| FieldName::new(text))
    }

    // ---- numbers and small enums (stage 1 only)

    fn player(node: &Node, at: &DefinitionPath) -> Result<PlayerId, WireError> {
        unsigned_32(node, at).map(PlayerId)
    }

    fn card(node: &Node, at: &DefinitionPath) -> Result<ObservedCard, WireError> {
        unsigned_32(node, at).map(ObservedCard)
    }

    /// A card that may be absent: `null` is `None`.
    fn maybe_card(node: &Node, at: &DefinitionPath) -> Result<Option<ObservedCard>, WireError> {
        match present(node) {
            None => Ok(None),
            Some(node) => Self::card(node, at).map(Some),
        }
    }

    fn turn(node: &Node, at: &DefinitionPath) -> Result<TurnNumber, WireError> {
        let number = unsigned_32(node, at)?;
        TurnNumber::new(number).ok_or_else(|| WireError::new(at.clone(), WireErrorKind::OutOfRange))
    }

    fn face(node: &Node, at: &DefinitionPath) -> Result<Face, WireError> {
        match string(node, at)? {
            "up" => Ok(Face::Up),
            "down" => Ok(Face::Down),
            other => Err(WireError::new(
                at.clone(),
                WireErrorKind::UnknownKind {
                    kind: other.to_owned(),
                },
            )),
        }
    }

    fn decision(node: &Node, at: &DefinitionPath) -> Result<DecisionKind, WireError> {
        match string(node, at)? {
            "option" => Ok(DecisionKind::Option),
            "card" => Ok(DecisionKind::Card),
            "redraw" => Ok(DecisionKind::Redraw),
            other => Err(WireError::new(
                at.clone(),
                WireErrorKind::UnknownKind {
                    kind: other.to_owned(),
                },
            )),
        }
    }

    fn viewer(&mut self, node: &Node, at: &DefinitionPath) -> Result<Viewer, WireError> {
        let members = object(node, at)?;
        match kind(members, at)? {
            "player" => {
                let [_, player] = take(members, at, ["kind", "player"])?;
                Ok(Viewer::Player(Self::player(
                    player,
                    &at.clone().key("player"),
                )?))
            }
            other => Err(unknown_kind(other, at)),
        }
    }

    // ---- values

    fn value(&mut self, node: &Node, at: &DefinitionPath) -> Result<FieldValue, WireError> {
        let members = object(node, at)?;
        let value_at = at.clone().key("value");
        match kind(members, at)? {
            "int" => {
                let [_, value] = take(members, at, ["kind", "value"])?;
                decimal_i64(value, &value_at).map(FieldValue::Int)
            }
            "bool" => {
                let [_, value] = take(members, at, ["kind", "value"])?;
                boolean(value, &value_at).map(FieldValue::Bool)
            }
            "text" => {
                let [_, value] = take(members, at, ["kind", "value"])?;
                string(value, &value_at).map(|text| FieldValue::Text(text.to_owned()))
            }
            other => Err(unknown_kind(other, at)),
        }
    }

    /// A list of `{ state, value }` entries.
    fn entries(&mut self, node: &Node, at: &DefinitionPath) -> Result<Fields, WireError> {
        let mut entries = Vec::new();
        for (index, entry) in array(node, at)?.iter().enumerate() {
            let entry_at = at.clone().index(index);
            let [name, value] = take(object(entry, &entry_at)?, &entry_at, ["state", "value"])?;
            let name = self.state_name(name, &entry_at.clone().key("state"))?;
            let value = self.value(value, &entry_at.key("value"))?;
            entries.push((name, value));
        }
        Ok(entries)
    }

    fn losses(&mut self, node: &Node, at: &DefinitionPath) -> Result<Vec<Loss>, WireError> {
        let mut losses = Vec::new();
        for (index, loss) in array(node, at)?.iter().enumerate() {
            let loss_at = at.clone().index(index);
            let [player, reason] = take(object(loss, &loss_at)?, &loss_at, ["player", "reason"])?;
            let player = Self::player(player, &loss_at.clone().key("player"))?;
            let reason = self.reason(reason, &loss_at.key("reason"))?;
            losses.push(Loss { player, reason });
        }
        Ok(losses)
    }

    // ---- actions

    fn taken_argument(
        &mut self,
        node: &Node,
        at: &DefinitionPath,
    ) -> Result<TakenArgument, WireError> {
        let members = object(node, at)?;
        match kind(members, at)? {
            "card" => {
                let [_, card] = take(members, at, ["kind", "card"])?;
                Self::card(card, &at.clone().key("card")).map(TakenArgument::Card)
            }
            "hidden_card" => {
                take(members, at, ["kind"])?;
                Ok(TakenArgument::HiddenCard)
            }
            other => Err(unknown_kind(other, at)),
        }
    }

    fn answer(&mut self, node: &Node, at: &DefinitionPath) -> Result<ObservedAnswer, WireError> {
        let members = object(node, at)?;
        match kind(members, at)? {
            "option" => {
                let [_, index] = take(members, at, ["kind", "index"])?;
                unsigned_32(index, &at.clone().key("index")).map(ObservedAnswer::Option)
            }
            "card" | "hidden_card" => self.taken_argument(node, at).map(ObservedAnswer::Card),
            "redraw" => {
                let [_, redraw] = take(members, at, ["kind", "redraw"])?;
                boolean(redraw, &at.clone().key("redraw")).map(ObservedAnswer::Redraw)
            }
            other => Err(unknown_kind(other, at)),
        }
    }

    fn action(&mut self, node: &Node, at: &DefinitionPath) -> Result<ObservedAction, WireError> {
        let members = object(node, at)?;
        match kind(members, at)? {
            "declared" => {
                let [_, player, action, arguments] =
                    take(members, at, ["kind", "player", "action", "arguments"])?;
                let player = Self::player(player, &at.clone().key("player"))?;
                let action = self.action_id(action, &at.clone().key("action"))?;
                let arguments_at = at.clone().key("arguments");
                let mut read = Vec::new();
                for (index, argument) in array(arguments, &arguments_at)?.iter().enumerate() {
                    let argument_at = arguments_at.clone().index(index);
                    let members = object(argument, &argument_at)?;
                    match kind(members, &argument_at)? {
                        "card" => {
                            let [_, card] = take(members, &argument_at, ["kind", "card"])?;
                            read.push(ObservedArgument::Card(Self::card(
                                card,
                                &argument_at.key("card"),
                            )?));
                        }
                        other => return Err(unknown_kind(other, &argument_at)),
                    }
                }
                Ok(ObservedAction::Declared {
                    player,
                    action,
                    arguments: read,
                })
            }
            "answer" => {
                let [_, player, answer] = take(members, at, ["kind", "player", "answer"])?;
                let player = Self::player(player, &at.clone().key("player"))?;
                let answer = self.answer(answer, &at.clone().key("answer"))?;
                Ok(ObservedAction::Answer { player, answer })
            }
            "pass" => {
                let [_, player] = take(members, at, ["kind", "player"])?;
                Ok(ObservedAction::Pass {
                    player: Self::player(player, &at.clone().key("player"))?,
                })
            }
            "activate" => {
                let [_, player, card, ability] =
                    take(members, at, ["kind", "player", "card", "ability"])?;
                Ok(ObservedAction::Activate {
                    player: Self::player(player, &at.clone().key("player"))?,
                    card: Self::card(card, &at.clone().key("card"))?,
                    ability: unsigned_32(ability, &at.clone().key("ability"))?,
                })
            }
            "concede" => {
                let [_, player] = take(members, at, ["kind", "player"])?;
                Ok(ObservedAction::Concede {
                    player: Self::player(player, &at.clone().key("player"))?,
                })
            }
            other => Err(unknown_kind(other, at)),
        }
    }

    fn taken(&mut self, node: &Node, at: &DefinitionPath) -> Result<TakenAction, WireError> {
        let members = object(node, at)?;
        match kind(members, at)? {
            "declared" => {
                let [_, player, action, arguments] =
                    take(members, at, ["kind", "player", "action", "arguments"])?;
                let player = Self::player(player, &at.clone().key("player"))?;
                let action = self.action_id(action, &at.clone().key("action"))?;
                let arguments_at = at.clone().key("arguments");
                let mut read = Vec::new();
                for (index, argument) in array(arguments, &arguments_at)?.iter().enumerate() {
                    read.push(self.taken_argument(argument, &arguments_at.clone().index(index))?);
                }
                Ok(TakenAction::Declared {
                    player,
                    action,
                    arguments: read,
                })
            }
            "answer" => {
                let [_, player, answer] = take(members, at, ["kind", "player", "answer"])?;
                let player = Self::player(player, &at.clone().key("player"))?;
                let answer = self.answer(answer, &at.clone().key("answer"))?;
                Ok(TakenAction::Answer { player, answer })
            }
            "pass" => {
                let [_, player] = take(members, at, ["kind", "player"])?;
                Ok(TakenAction::Pass {
                    player: Self::player(player, &at.clone().key("player"))?,
                })
            }
            "activate" => {
                let [_, player, card, ability] =
                    take(members, at, ["kind", "player", "card", "ability"])?;
                Ok(TakenAction::Activate {
                    player: Self::player(player, &at.clone().key("player"))?,
                    card: Self::card(card, &at.clone().key("card"))?,
                    ability: unsigned_32(ability, &at.clone().key("ability"))?,
                })
            }
            "concede" => {
                let [_, player] = take(members, at, ["kind", "player"])?;
                Ok(TakenAction::Concede {
                    player: Self::player(player, &at.clone().key("player"))?,
                })
            }
            other => Err(unknown_kind(other, at)),
        }
    }

    // ---- the Stack

    fn item(&mut self, node: &Node, at: &DefinitionPath) -> Result<ObservedStackItem, WireError> {
        let [controller, source, bound] =
            take(object(node, at)?, at, ["controller", "source", "bound"])?;
        let controller = Self::player(controller, &at.clone().key("controller"))?;
        let source_at = at.clone().key("source");
        let members = object(source, &source_at)?;
        let source = match kind(members, &source_at)? {
            "action" => {
                let [_, action] = take(members, &source_at, ["kind", "action"])?;
                ObservedStackSource::Action(self.action_id(action, &source_at.key("action"))?)
            }
            "ability" => {
                let [_, card, ability] = take(members, &source_at, ["kind", "card", "ability"])?;
                let card = Self::maybe_card(card, &source_at.clone().key("card"))?;
                let ability = unsigned_32(ability, &source_at.key("ability"))?;
                ObservedStackSource::Ability { card, ability }
            }
            other => return Err(unknown_kind(other, &source_at)),
        };
        let bound_at = at.clone().key("bound");
        let mut held = Vec::new();
        for (index, one) in array(bound, &bound_at)?.iter().enumerate() {
            let one_at = bound_at.clone().index(index);
            let [param, zone, card] =
                take(object(one, &one_at)?, &one_at, ["param", "zone", "card"])?;
            let param = self.param(param, &one_at.clone().key("param"))?;
            let zone = self.zone(zone, &one_at.clone().key("zone"))?;
            let card = Self::maybe_card(card, &one_at.key("card"))?;
            held.push(ObservedBoundCard { param, zone, card });
        }
        Ok(ObservedStackItem {
            controller,
            source,
            bound: held,
        })
    }

    // ---- the Observed Events

    /// `card`, `player`, `from`, `to`: the fields every move variant starts with.
    fn moved(
        &mut self,
        fields: [&Node; 4],
        at: &DefinitionPath,
    ) -> Result<(ObservedCard, PlayerId, ZoneId, ZoneId), WireError> {
        let [card, player, from, to] = fields;
        let card = Self::card(card, &at.clone().key("card"))?;
        let player = Self::player(player, &at.clone().key("player"))?;
        let from = self.zone(from, &at.clone().key("from"))?;
        let to = self.zone(to, &at.clone().key("to"))?;
        Ok((card, player, from, to))
    }

    fn event(&mut self, node: &Node, at: &DefinitionPath) -> Result<ObservedEvent, WireError> {
        let members = object(node, at)?;
        let name = kind(members, at)?;
        let key = |field: &str| at.clone().key(field);
        match name {
            "card_created" => {
                let [_, card, owner, definition, zone, state] = take(
                    members,
                    at,
                    ["kind", "card", "owner", "definition", "zone", "state"],
                )?;
                let card = Self::card(card, &key("card"))?;
                let owner = Self::player(owner, &key("owner"))?;
                let definition = self.card_id(definition, &key("definition"))?;
                let zone = self.zone(zone, &key("zone"))?;
                let state = self.entries(state, &key("state"))?;
                Ok(ObservedEvent::CardCreated {
                    card,
                    owner,
                    definition,
                    zone,
                    state,
                })
            }
            "unseen_card_created" => {
                let [_, owner, zone] = take(members, at, ["kind", "owner", "zone"])?;
                let owner = Self::player(owner, &key("owner"))?;
                let zone = self.zone(zone, &key("zone"))?;
                Ok(ObservedEvent::UnseenCardCreated { owner, zone })
            }
            "card_moved" | "card_moved_out_of_sight" | "card_moved_face_down" => {
                let [_, card, player, from, to] =
                    take(members, at, ["kind", "card", "player", "from", "to"])?;
                let (card, player, from, to) = self.moved([card, player, from, to], at)?;
                Ok(match name {
                    "card_moved" => ObservedEvent::CardMoved {
                        card,
                        player,
                        from,
                        to,
                    },
                    "card_moved_out_of_sight" => ObservedEvent::CardMovedOutOfSight {
                        card,
                        player,
                        from,
                        to,
                    },
                    _ => ObservedEvent::CardMovedFaceDown {
                        card,
                        player,
                        from,
                        to,
                    },
                })
            }
            "card_moved_into_sight" | "card_moved_face_down_into_sight" => {
                let [_, card, player, from, to, definition, state] = take(
                    members,
                    at,
                    [
                        "kind",
                        "card",
                        "player",
                        "from",
                        "to",
                        "definition",
                        "state",
                    ],
                )?;
                let (card, player, from, to) = self.moved([card, player, from, to], at)?;
                let definition = self.card_id(definition, &key("definition"))?;
                let state = self.entries(state, &key("state"))?;
                Ok(if name == "card_moved_into_sight" {
                    ObservedEvent::CardMovedIntoSight {
                        card,
                        player,
                        from,
                        to,
                        definition,
                        state,
                    }
                } else {
                    ObservedEvent::CardMovedFaceDownIntoSight {
                        card,
                        player,
                        from,
                        to,
                        definition,
                        state,
                    }
                })
            }
            "unseen_card_moved" => {
                let [_, player, from, to] = take(members, at, ["kind", "player", "from", "to"])?;
                let player = Self::player(player, &key("player"))?;
                let from = self.zone(from, &key("from"))?;
                let to = self.zone(to, &key("to"))?;
                Ok(ObservedEvent::UnseenCardMoved { player, from, to })
            }
            "concealed_card_moved_into_sight" => {
                let [_, card, player, from, to, card_type, state] = take(
                    members,
                    at,
                    ["kind", "card", "player", "from", "to", "card_type", "state"],
                )?;
                let (card, player, from, to) = self.moved([card, player, from, to], at)?;
                let card_type = self.card_type(card_type, &key("card_type"))?;
                let state = self.entries(state, &key("state"))?;
                Ok(ObservedEvent::ConcealedCardMovedIntoSight {
                    card,
                    player,
                    from,
                    to,
                    card_type,
                    state,
                })
            }
            "card_moved_face_down_concealed" => {
                let [_, card, player, from, to, card_type] = take(
                    members,
                    at,
                    ["kind", "card", "player", "from", "to", "card_type"],
                )?;
                let (card, player, from, to) = self.moved([card, player, from, to], at)?;
                let card_type = self.card_type(card_type, &key("card_type"))?;
                Ok(ObservedEvent::CardMovedFaceDownConcealed {
                    card,
                    player,
                    from,
                    to,
                    card_type,
                })
            }
            "card_turned" => {
                let [_, card, face] = take(members, at, ["kind", "card", "face"])?;
                let card = Self::card(card, &key("card"))?;
                let face = Self::face(face, &key("face"))?;
                Ok(ObservedEvent::CardTurned { card, face })
            }
            "card_turned_concealed" => {
                let [_, card, card_type] = take(members, at, ["kind", "card", "card_type"])?;
                let card = Self::card(card, &key("card"))?;
                let card_type = self.card_type(card_type, &key("card_type"))?;
                Ok(ObservedEvent::CardTurnedConcealed { card, card_type })
            }
            "concealed_card_turned_face_up" => {
                let [_, card, definition] = take(members, at, ["kind", "card", "definition"])?;
                let card = Self::card(card, &key("card"))?;
                let definition = self.card_id(definition, &key("definition"))?;
                Ok(ObservedEvent::ConcealedCardTurnedFaceUp { card, definition })
            }
            "concealed_card_moved_face_up" => {
                let [_, card, player, from, to, definition] = take(
                    members,
                    at,
                    ["kind", "card", "player", "from", "to", "definition"],
                )?;
                let (card, player, from, to) = self.moved([card, player, from, to], at)?;
                let definition = self.card_id(definition, &key("definition"))?;
                Ok(ObservedEvent::ConcealedCardMovedFaceUp {
                    card,
                    player,
                    from,
                    to,
                    definition,
                })
            }
            "zone_shuffled" => {
                let [_, player, zone, order] =
                    take(members, at, ["kind", "player", "zone", "order"])?;
                let player = Self::player(player, &key("player"))?;
                let zone = self.zone(zone, &key("zone"))?;
                let order_at = key("order");
                let mut cards = Vec::new();
                for (index, card) in array(order, &order_at)?.iter().enumerate() {
                    cards.push(Self::card(card, &order_at.clone().index(index))?);
                }
                Ok(ObservedEvent::ZoneShuffled {
                    player,
                    zone,
                    order: cards,
                })
            }
            "unseen_zone_shuffled" => {
                let [_, player, zone] = take(members, at, ["kind", "player", "zone"])?;
                let player = Self::player(player, &key("player"))?;
                let zone = self.zone(zone, &key("zone"))?;
                Ok(ObservedEvent::UnseenZoneShuffled { player, zone })
            }
            "card_state_changed" => {
                let [_, card, state, value] =
                    take(members, at, ["kind", "card", "state", "value"])?;
                let card = Self::card(card, &key("card"))?;
                let state = self.state_name(state, &key("state"))?;
                let value = self.value(value, &key("value"))?;
                Ok(ObservedEvent::CardStateChanged { card, state, value })
            }
            "lasting_effect_began" | "lasting_effect_ended" => {
                let [_, effect] = take(members, at, ["kind", "effect"])?;
                let effect = self.lasting_effect(effect, &key("effect"))?;
                Ok(if name == "lasting_effect_began" {
                    ObservedEvent::LastingEffectBegan { effect }
                } else {
                    ObservedEvent::LastingEffectEnded { effect }
                })
            }
            "player_state_changed" => {
                let [_, player, state, value] =
                    take(members, at, ["kind", "player", "state", "value"])?;
                let player = Self::player(player, &key("player"))?;
                let state = self.player_state_id(state, &key("state"))?;
                let value = self.value(value, &key("value"))?;
                Ok(ObservedEvent::PlayerStateChanged {
                    player,
                    state,
                    value,
                })
            }
            "turn_began" => {
                let [_, player, turn] = take(members, at, ["kind", "player", "turn"])?;
                let player = Self::player(player, &key("player"))?;
                let turn = Self::turn(turn, &key("turn"))?;
                Ok(ObservedEvent::TurnBegan { player, turn })
            }
            "phase_began" => {
                let [_, phase] = take(members, at, ["kind", "phase"])?;
                Ok(ObservedEvent::PhaseBegan {
                    phase: self.phase(phase, &key("phase"))?,
                })
            }
            "moment_reached" => {
                let [_, player, moment] = take(members, at, ["kind", "player", "moment"])?;
                let player = Self::player(player, &key("player"))?;
                let moment = self.moment(moment, &key("moment"))?;
                Ok(ObservedEvent::MomentReached { player, moment })
            }
            "draw_from_empty_zone" => {
                let [_, player, zone] = take(members, at, ["kind", "player", "zone"])?;
                let player = Self::player(player, &key("player"))?;
                let zone = self.zone(zone, &key("zone"))?;
                Ok(ObservedEvent::DrawFromEmptyZone { player, zone })
            }
            "game_ended" => {
                let [_, losses] = take(members, at, ["kind", "losses"])?;
                Ok(ObservedEvent::GameEnded {
                    losses: self.losses(losses, &key("losses"))?,
                })
            }
            "decision_pending" => {
                let [_, decider, decision] = take(members, at, ["kind", "decider", "decision"])?;
                let decider = Self::player(decider, &key("decider"))?;
                let kind = Self::decision(decision, &key("decision"))?;
                Ok(ObservedEvent::DecisionPending { decider, kind })
            }
            "decision_answered" => {
                let [_, player, answer] = take(members, at, ["kind", "player", "answer"])?;
                let player = Self::player(player, &key("player"))?;
                let answer = self.answer(answer, &key("answer"))?;
                Ok(ObservedEvent::DecisionAnswered { player, answer })
            }
            "item_pushed" | "item_resolved" | "item_fizzled" => {
                let [_, item] = take(members, at, ["kind", "item"])?;
                let item = self.item(item, &key("item"))?;
                Ok(match name {
                    "item_pushed" => ObservedEvent::ItemPushed { item },
                    "item_resolved" => ObservedEvent::ItemResolved { item },
                    _ => ObservedEvent::ItemFizzled { item },
                })
            }
            "opening_item_rebound" => {
                let [_, param, card, zone] = take(members, at, ["kind", "param", "card", "zone"])?;
                let param = self.param(param, &key("param"))?;
                let card = Self::card(card, &key("card"))?;
                let zone = self.zone(zone, &key("zone"))?;
                Ok(ObservedEvent::OpeningItemRebound { param, card, zone })
            }
            other => Err(unknown_kind(other, at)),
        }
    }

    // ---- the Derived Reads

    fn derived_read(
        &mut self,
        node: &Node,
        at: &DefinitionPath,
    ) -> Result<(ObservedCard, FieldName, i64), WireError> {
        let [card, field, value] = take(object(node, at)?, at, ["card", "field", "value"])?;
        let card = Self::card(card, &at.clone().key("card"))?;
        let field = self.field(field, &at.clone().key("field"))?;
        let value = decimal_i64(value, &at.clone().key("value"))?;
        Ok((card, field, value))
    }

    // ---- the Observed GameState

    fn lasting_effect(
        &mut self,
        node: &Node,
        at: &DefinitionPath,
    ) -> Result<ObservedLastingEffect, WireError> {
        let [card, controller, duration, change, turn] = take(
            object(node, at)?,
            at,
            ["card", "controller", "duration", "change", "turn"],
        )?;
        let key = |field: &str| at.clone().key(field);
        let card = Self::card(card, &key("card"))?;
        let controller = Self::player(controller, &key("controller"))?;
        let duration = self.ident(duration, &key("duration"), DurationId::parse, |text| {
            DurationId::new(text)
        })?;
        let change = self.change(change, &key("change"))?;
        let turn = Self::turn(turn, &key("turn"))?;
        Ok(ObservedLastingEffect {
            card,
            controller,
            duration,
            change,
            turn,
        })
    }

    fn change(&mut self, node: &Node, at: &DefinitionPath) -> Result<ActiveChange, WireError> {
        let members = object(node, at)?;
        match kind(members, at)? {
            "modify" => {
                let [_, field, amount] = take(members, at, ["kind", "field", "amount"])?;
                let field = self.field(field, &at.clone().key("field"))?;
                let amount = decimal_i64(amount, &at.clone().key("amount"))?;
                Ok(ActiveChange::Modify { field, amount })
            }
            "prohibit" => {
                let [_, prohibition] = take(members, at, ["kind", "prohibition"])?;
                let prohibition = self.ident(
                    prohibition,
                    &at.clone().key("prohibition"),
                    ProhibitionId::parse,
                    |text| ProhibitionId::new(text),
                )?;
                Ok(ActiveChange::Prohibit { prohibition })
            }
            other => Err(unknown_kind(other, at)),
        }
    }

    fn zone_view(&mut self, node: &Node, at: &DefinitionPath) -> Result<ObservedZone, WireError> {
        let members = object(node, at)?;
        match kind(members, at)? {
            "seen" => {
                let [_, zone, cards] = take(members, at, ["kind", "zone", "cards"])?;
                let zone = self.zone(zone, &at.clone().key("zone"))?;
                let cards_at = at.clone().key("cards");
                let mut held = Vec::new();
                for (index, card) in array(cards, &cards_at)?.iter().enumerate() {
                    held.push(Self::card(card, &cards_at.clone().index(index))?);
                }
                Ok(ObservedZone::seen(zone, held))
            }
            "unseen" => {
                let [_, zone, count] = take(members, at, ["kind", "zone", "count"])?;
                let zone = self.zone(zone, &at.clone().key("zone"))?;
                let count = unsigned_32(count, &at.clone().key("count"))?;
                Ok(ObservedZone::unseen(zone, count))
            }
            other => Err(unknown_kind(other, at)),
        }
    }

    /// The Observed GameState, with the step's `viewer`. The outer `Err` is a stage 1 error. The
    /// inner `Err` is `players` not being a Player Order: a state needs one, so there is none to
    /// return, and the error is also deferred, in its place among the stage 2 errors.
    fn state(
        &mut self,
        viewer: Viewer,
        node: &Node,
        at: &DefinitionPath,
    ) -> Result<Result<ObservedGameState, WireError>, WireError> {
        let (
            [players, active_player, turn_number, phase, outcome, pending, stack, player_state, zones, cards, concealed],
            lasting_effects,
        ) = take_with_optional(
            object(node, at)?,
            at,
            [
                "players",
                "active_player",
                "turn_number",
                "phase",
                "outcome",
                "pending",
                "stack",
                "player_state",
                "zones",
                "cards",
                "concealed",
            ],
            "lasting_effects",
        )?;
        let key = |field: &str| at.clone().key(field);

        let players_at = key("players");
        let mut seats = Vec::new();
        for (index, player) in array(players, &players_at)?.iter().enumerate() {
            seats.push(Self::player(player, &players_at.clone().index(index))?);
        }
        // Stage 2, here in reading order: the Player Order.
        let order = PlayerOrder::new(seats).map_err(|error| {
            WireError::new(
                players_at.clone(),
                WireErrorKind::InvalidPlayerOrder { error },
            )
        });
        if let Err(error) = &order {
            self.deferred.push(error.clone());
        }

        let active_player = Self::player(active_player, &key("active_player"))?;
        let turn_number = match present(turn_number) {
            None => None,
            Some(node) => Some(Self::turn(node, &key("turn_number"))?),
        };
        let phase = match present(phase) {
            None => None,
            Some(node) => Some(self.phase(node, &key("phase"))?),
        };
        let outcome_at = key("outcome");
        let outcome = match present(outcome) {
            None => None,
            Some(node) => {
                let [losses] = take(object(node, &outcome_at)?, &outcome_at, ["losses"])?;
                let losses = self.losses(losses, &outcome_at.clone().key("losses"))?;
                // Stage 2: the winners are rebuilt from the Player Order and the losses.
                match &order {
                    Ok(order) => match TerminalOutcome::of(order, &losses) {
                        Ok(outcome) => Some(outcome),
                        Err(error) => {
                            self.defer(
                                &outcome_at,
                                WireErrorKind::InvalidTerminalOutcome { error },
                            );
                            None
                        }
                    },
                    Err(_) => None,
                }
            }
        };
        let pending = match present(pending) {
            None => None,
            Some(node) => {
                let pending_at = key("pending");
                let [decider, decision] = take(
                    object(node, &pending_at)?,
                    &pending_at,
                    ["decider", "decision"],
                )?;
                Some(ObservedPendingDecision {
                    decider: Self::player(decider, &pending_at.clone().key("decider"))?,
                    kind: Self::decision(decision, &pending_at.key("decision"))?,
                })
            }
        };
        let stack_at = key("stack");
        let mut items = Vec::new();
        for (index, item) in array(stack, &stack_at)?.iter().enumerate() {
            items.push(self.item(item, &stack_at.clone().index(index))?);
        }
        let player_state_at = key("player_state");
        let mut player_states = Vec::new();
        for (index, one) in array(player_state, &player_state_at)?.iter().enumerate() {
            let one_at = player_state_at.clone().index(index);
            let [player, states] = take(object(one, &one_at)?, &one_at, ["player", "states"])?;
            let player = Self::player(player, &one_at.clone().key("player"))?;
            let states_at = one_at.key("states");
            let mut entries = Vec::new();
            for (position, entry) in array(states, &states_at)?.iter().enumerate() {
                let entry_at = states_at.clone().index(position);
                let [name, value] = take(object(entry, &entry_at)?, &entry_at, ["state", "value"])?;
                let name = self.player_state_id(name, &entry_at.clone().key("state"))?;
                let value = self.value(value, &entry_at.key("value"))?;
                entries.push((name, value));
            }
            player_states.push((player, entries));
        }
        let zones_at = key("zones");
        let mut held_zones = Vec::new();
        for (index, one) in array(zones, &zones_at)?.iter().enumerate() {
            let one_at = zones_at.clone().index(index);
            let [player, list] = take(object(one, &one_at)?, &one_at, ["player", "zones"])?;
            let player = Self::player(player, &one_at.clone().key("player"))?;
            let list_at = one_at.key("zones");
            let mut views = Vec::new();
            for (position, zone) in array(list, &list_at)?.iter().enumerate() {
                views.push(self.zone_view(zone, &list_at.clone().index(position))?);
            }
            held_zones.push((player, views));
        }
        let cards_at = key("cards");
        let mut visible = Vec::new();
        for (index, one) in array(cards, &cards_at)?.iter().enumerate() {
            let one_at = cards_at.clone().index(index);
            let [card, owner, definition, state, face] = take(
                object(one, &one_at)?,
                &one_at,
                ["card", "owner", "definition", "state", "face"],
            )?;
            let card = Self::card(card, &one_at.clone().key("card"))?;
            let owner = Self::player(owner, &one_at.clone().key("owner"))?;
            let definition = self.card_id(definition, &one_at.clone().key("definition"))?;
            let state = self.entries(state, &one_at.clone().key("state"))?;
            let face = Self::face(face, &one_at.key("face"))?;
            visible.push(VisibleCard::new(card, owner, definition, state, face));
        }
        let concealed_at = key("concealed");
        let mut hidden = Vec::new();
        for (index, one) in array(concealed, &concealed_at)?.iter().enumerate() {
            let one_at = concealed_at.clone().index(index);
            let [card, owner, card_type, state] = take(
                object(one, &one_at)?,
                &one_at,
                ["card", "owner", "card_type", "state"],
            )?;
            let card = Self::card(card, &one_at.clone().key("card"))?;
            let owner = Self::player(owner, &one_at.clone().key("owner"))?;
            let card_type = self.card_type(card_type, &one_at.clone().key("card_type"))?;
            let state = self.entries(state, &one_at.key("state"))?;
            hidden.push(ConcealedCard::new(card, owner, card_type, state));
        }
        let effects_at = key("lasting_effects");
        let mut effects = Vec::new();
        if let Some(node) = lasting_effects {
            for (index, one) in array(node, &effects_at)?.iter().enumerate() {
                effects.push(self.lasting_effect(one, &effects_at.clone().index(index))?);
            }
        }

        Ok(order.map(|player_order| {
            ObservedGameState::from_parts(ObservedGameStateParts {
                viewer,
                player_order,
                active_player,
                turn_number,
                phase,
                outcome,
                pending,
                stack: items,
                player_state: player_states,
                zones: held_zones,
                cards: visible,
                concealed: hidden,
                lasting_effects: effects,
            })
        }))
    }
}
