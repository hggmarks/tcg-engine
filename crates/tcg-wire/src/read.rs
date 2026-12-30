//! Reading a document in two stages (ADR-0055).
//!
//! Stage 1 turns the whole tree into plain wire values: types, ranges, decimals, hexadecimal
//! digits and kinds, with ids still text. Stage 2 turns those into engine values: the identifier
//! grammar, then the Deck Lists through `DeckList::validate`, in declared field order. Every
//! stage 1 error therefore precedes every stage 2 error, wherever it is in the document.
//!
//! Identity is not checked: whether the record is of the ruleset it is read with is Replay's
//! question (ADR-0054). Neither is the legality of the Actions.

use tcg_engine::card_catalog::CatalogMeta;
use tcg_engine::content_hash::ContentHash;
use tcg_engine::deck_list::{DeckEntryDraft, DeckInputCardsDraft, DeckList, DeckListDraft};
use tcg_engine::declarative::{
    Action, Answer, Argument, CardInstanceId, DeclarativeRuleset, GameRecord,
};
use tcg_engine::definition_path::DefinitionPath;
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset_definition::{ActionId, RulesetId, RulesetVersion};

use crate::error::{WireError, WireErrorKind};
use crate::fields::{
    array, boolean, content_hash, decimal_64, kind, object, string, take, unknown_kind, unsigned_32,
};
use crate::node::{self, Node};
use crate::FORMAT_VERSION;

// ---- the document

/// Parses `text` and checks its Format Version before anything else, so that a document of
/// another version, whatever else it holds, reports its version. Returns the members of the
/// top-level object.
pub(crate) fn open(text: &str) -> Result<Node, WireError> {
    let root = DefinitionPath::root();
    let tree = node::parse(text)?;
    let members = object(&tree, &root)?;
    let at = root.key("format_version");
    let Some((_, version)) = members.iter().find(|(name, _)| name == "format_version") else {
        return Err(WireError::new(
            DefinitionPath::root(),
            WireErrorKind::MissingField {
                field: "format_version".to_owned(),
            },
        ));
    };
    let found = unsigned_32(version, &at)?;
    if found != FORMAT_VERSION {
        return Err(WireError::new(
            at,
            WireErrorKind::UnsupportedFormatVersion { found },
        ));
    }
    Ok(tree)
}

pub(crate) fn read_action(text: &str) -> Result<Action, WireError> {
    let tree = open(text)?;
    let root = DefinitionPath::root();
    let [_, action] = take(object(&tree, &root)?, &root, ["format_version", "action"])?;
    let at = root.key("action");
    let raw = raw_action(action, &at)?;
    action_from(raw, &at)
}

pub(crate) fn read_game_record(
    text: &str,
    ruleset: &DeclarativeRuleset,
) -> Result<GameRecord, WireError> {
    let tree = open(text)?;
    let root = DefinitionPath::root();
    let [_, ruleset_node, catalog_node, decks_node, seed_node, actions_node] = take(
        object(&tree, &root)?,
        &root,
        [
            "format_version",
            "ruleset",
            "catalog",
            "decks",
            "seed",
            "actions",
        ],
    )?;

    // Stage 1, the whole document.
    let ruleset_at = root.clone().key("ruleset");
    let raw_ruleset = raw_ruleset(ruleset_node, &ruleset_at)?;
    let catalog_at = root.clone().key("catalog");
    let raw_catalog = raw_catalog(catalog_node, &catalog_at)?;
    let decks_at = root.clone().key("decks");
    let mut raw_decks = Vec::new();
    for (seat, deck) in array(decks_node, &decks_at)?.iter().enumerate() {
        raw_decks.push(raw_deck(deck, &decks_at.clone().index(seat))?);
    }
    let seed = decimal_64(seed_node, &root.clone().key("seed"))?;
    let actions_at = root.key("actions");
    let mut raw_actions = Vec::new();
    for (index, action) in array(actions_node, &actions_at)?.iter().enumerate() {
        raw_actions.push(raw_action(action, &actions_at.clone().index(index))?);
    }

    // Stage 2, in declared field order.
    let ruleset_id = identifier(
        RulesetId::parse,
        &raw_ruleset.id,
        &ruleset_at.clone().key("id"),
    )?;
    let catalog_ruleset = identifier(
        RulesetId::parse,
        &raw_catalog.ruleset,
        &catalog_at.clone().key("ruleset"),
    )?;
    let mut decks = Vec::new();
    for (seat, deck) in raw_decks.into_iter().enumerate() {
        let at = decks_at.clone().index(seat);
        let list = DeckList::validate(ruleset.definition(), ruleset.catalog(), deck)
            .map_err(|error| WireError::new(at, WireErrorKind::InvalidDeckList { error }))?;
        decks.push(list);
    }
    let mut actions = Vec::new();
    for (index, action) in raw_actions.into_iter().enumerate() {
        actions.push(action_from(action, &actions_at.clone().index(index))?);
    }
    Ok(GameRecord::from_parts(
        ruleset_id,
        RulesetVersion::new(raw_ruleset.version),
        raw_ruleset.content_hash,
        CatalogMeta::new(
            catalog_ruleset,
            RulesetVersion::new(raw_catalog.ruleset_version),
            raw_catalog.content_hash,
        ),
        decks,
        Seed(seed),
        actions,
    ))
}

// ---- stage 1: the wire values

struct RawRuleset {
    id: String,
    version: u32,
    content_hash: ContentHash,
}

struct RawCatalog {
    ruleset: String,
    ruleset_version: u32,
    content_hash: ContentHash,
}

enum RawAction {
    Declared {
        player: u32,
        action: String,
        /// The card of each argument, in order.
        arguments: Vec<u32>,
    },
    Answer {
        player: u32,
        answer: Answer,
    },
    Pass {
        player: u32,
    },
    Activate {
        player: u32,
        card: u32,
        ability: u32,
    },
    Concede {
        player: u32,
    },
}

fn raw_ruleset(node: &Node, at: &DefinitionPath) -> Result<RawRuleset, WireError> {
    let [id, version, hash] = take(object(node, at)?, at, ["id", "version", "content_hash"])?;
    Ok(RawRuleset {
        id: string(id, &at.clone().key("id"))?.to_owned(),
        version: unsigned_32(version, &at.clone().key("version"))?,
        content_hash: content_hash(hash, &at.clone().key("content_hash"))?,
    })
}

fn raw_catalog(node: &Node, at: &DefinitionPath) -> Result<RawCatalog, WireError> {
    let [ruleset, version, hash] = take(
        object(node, at)?,
        at,
        ["ruleset", "ruleset_version", "content_hash"],
    )?;
    Ok(RawCatalog {
        ruleset: string(ruleset, &at.clone().key("ruleset"))?.to_owned(),
        ruleset_version: unsigned_32(version, &at.clone().key("ruleset_version"))?,
        content_hash: content_hash(hash, &at.clone().key("content_hash"))?,
    })
}

/// A Deck List as a draft; `DeckList::validate` is stage 2.
fn raw_deck(node: &Node, at: &DefinitionPath) -> Result<DeckListDraft, WireError> {
    let [inputs] = take(object(node, at)?, at, ["inputs"])?;
    let inputs_at = at.clone().key("inputs");
    let mut inputs_draft = Vec::new();
    for (index, input) in array(inputs, &inputs_at)?.iter().enumerate() {
        let input_at = inputs_at.clone().index(index);
        let [name, cards] = take(object(input, &input_at)?, &input_at, ["input", "cards"])?;
        let name = string(name, &input_at.clone().key("input"))?.to_owned();
        let cards_at = input_at.key("cards");
        let mut entries = Vec::new();
        for (position, entry) in array(cards, &cards_at)?.iter().enumerate() {
            let entry_at = cards_at.clone().index(position);
            let [card, count] = take(object(entry, &entry_at)?, &entry_at, ["card", "count"])?;
            entries.push(DeckEntryDraft {
                card: string(card, &entry_at.clone().key("card"))?.to_owned(),
                count: unsigned_32(count, &entry_at.key("count"))?,
            });
        }
        inputs_draft.push(DeckInputCardsDraft {
            input: name,
            cards: entries,
        });
    }
    Ok(DeckListDraft {
        inputs: inputs_draft,
    })
}

fn raw_action(node: &Node, at: &DefinitionPath) -> Result<RawAction, WireError> {
    let members = object(node, at)?;
    match kind(members, at)? {
        "declared" => {
            let [_, player, action, arguments] =
                take(members, at, ["kind", "player", "action", "arguments"])?;
            let player = unsigned_32(player, &at.clone().key("player"))?;
            let action = string(action, &at.clone().key("action"))?.to_owned();
            let arguments_at = at.clone().key("arguments");
            let mut cards = Vec::new();
            for (index, argument) in array(arguments, &arguments_at)?.iter().enumerate() {
                cards.push(raw_card_argument(
                    argument,
                    &arguments_at.clone().index(index),
                )?);
            }
            Ok(RawAction::Declared {
                player,
                action,
                arguments: cards,
            })
        }
        "answer" => {
            let [_, player, answer] = take(members, at, ["kind", "player", "answer"])?;
            let player = unsigned_32(player, &at.clone().key("player"))?;
            let answer = raw_answer(answer, &at.clone().key("answer"))?;
            Ok(RawAction::Answer { player, answer })
        }
        "pass" => {
            let [_, player] = take(members, at, ["kind", "player"])?;
            Ok(RawAction::Pass {
                player: unsigned_32(player, &at.clone().key("player"))?,
            })
        }
        "activate" => {
            let [_, player, card, ability] =
                take(members, at, ["kind", "player", "card", "ability"])?;
            Ok(RawAction::Activate {
                player: unsigned_32(player, &at.clone().key("player"))?,
                card: unsigned_32(card, &at.clone().key("card"))?,
                ability: unsigned_32(ability, &at.clone().key("ability"))?,
            })
        }
        "concede" => {
            let [_, player] = take(members, at, ["kind", "player"])?;
            Ok(RawAction::Concede {
                player: unsigned_32(player, &at.clone().key("player"))?,
            })
        }
        other => Err(unknown_kind(other, at)),
    }
}

/// An argument: today only `{ "kind": "card", "card": n }`.
fn raw_card_argument(node: &Node, at: &DefinitionPath) -> Result<u32, WireError> {
    let members = object(node, at)?;
    match kind(members, at)? {
        "card" => {
            let [_, card] = take(members, at, ["kind", "card"])?;
            unsigned_32(card, &at.clone().key("card"))
        }
        other => Err(unknown_kind(other, at)),
    }
}

fn raw_answer(node: &Node, at: &DefinitionPath) -> Result<Answer, WireError> {
    let members = object(node, at)?;
    match kind(members, at)? {
        "option" => {
            let [_, index] = take(members, at, ["kind", "index"])?;
            Ok(Answer::Option(unsigned_32(
                index,
                &at.clone().key("index"),
            )?))
        }
        "card" => {
            let [_, card] = take(members, at, ["kind", "card"])?;
            Ok(Answer::Card(CardInstanceId(unsigned_32(
                card,
                &at.clone().key("card"),
            )?)))
        }
        "redraw" => {
            let [_, redraw] = take(members, at, ["kind", "redraw"])?;
            Ok(Answer::Redraw(boolean(redraw, &at.clone().key("redraw"))?))
        }
        other => Err(unknown_kind(other, at)),
    }
}

// ---- stage 2: the engine values

fn identifier<T>(
    parse: impl Fn(&str) -> Option<T>,
    text: &str,
    at: &DefinitionPath,
) -> Result<T, WireError> {
    parse(text).ok_or_else(|| {
        WireError::new(
            at.clone(),
            WireErrorKind::InvalidIdentifier {
                id: text.to_owned(),
            },
        )
    })
}

fn action_from(raw: RawAction, at: &DefinitionPath) -> Result<Action, WireError> {
    Ok(match raw {
        RawAction::Declared {
            player,
            action,
            arguments,
        } => Action::Declared {
            player: PlayerId(player),
            action: identifier(ActionId::parse, &action, &at.clone().key("action"))?,
            arguments: arguments
                .into_iter()
                .map(|card| Argument::Card(CardInstanceId(card)))
                .collect(),
        },
        RawAction::Answer { player, answer } => Action::Answer {
            player: PlayerId(player),
            answer,
        },
        RawAction::Pass { player } => Action::Pass {
            player: PlayerId(player),
        },
        RawAction::Activate {
            player,
            card,
            ability,
        } => Action::Activate {
            player: PlayerId(player),
            card: CardInstanceId(card),
            ability,
        },
        RawAction::Concede { player } => Action::Concede {
            player: PlayerId(player),
        },
    })
}
