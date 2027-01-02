//! The private data-transfer types that mirror the card catalog file, and their conversion into the
//! engine's plain-data draft. The same rules as in `dto.rs` apply.

use std::fmt;

use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;
use tcg_engine::card_catalog::{
    ActivatedDraft, CardCatalogDraft, CardDraft, CardEffectDraft, CardFieldDraft, CatalogMetaDraft,
    ModifyDraft, NamedDraft, ScopeDraft, TriggerMatcherDraft,
};
use tcg_engine::content_hash::ContentHash;

use crate::dto::{some, CostDto, EffectDto, ExpressionDto, ParamDto};
use crate::scalar;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CatalogDto {
    meta: CatalogMetaDto,
    cards: Vec<CardDto>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogMetaDto {
    ruleset: String,
    #[serde(deserialize_with = "scalar::strict_u32")]
    ruleset_version: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CardDto {
    id: String,
    #[serde(rename = "type")]
    card_type: String,
    fields: FieldsDto,
    #[serde(default)]
    effects: Vec<CardEffectDto>,
}

/// The `fields` mapping, read into a list so that the order of the file is kept.
struct FieldsDto(Vec<(String, CardFieldDraft)>);

impl<'de> Deserialize<'de> for FieldsDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct FieldsVisitor;

        impl<'de> Visitor<'de> for FieldsVisitor {
            type Value = FieldsDto;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(
                    "a mapping from field names to bools, integers, texts or lists of texts",
                )
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<FieldsDto, A::Error> {
                let mut fields = Vec::new();
                while let Some(name) = map.next_key::<String>()? {
                    let value: CardFieldDto = map.next_value()?;
                    fields.push((name, value.0));
                }
                Ok(FieldsDto(fields))
            }
        }

        deserializer.deserialize_map(FieldsVisitor)
    }
}

/// The value of one field: a scalar, or the list of the values of an Enum Set (ADR-0101). Which of
/// the two the field takes is the engine's to decide.
struct CardFieldDto(CardFieldDraft);

impl<'de> Deserialize<'de> for CardFieldDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct CardFieldVisitor;

        impl<'de> Visitor<'de> for CardFieldVisitor {
            type Value = CardFieldDto;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a bool, an integer, a text or a list of texts")
            }

            fn visit_bool<E: de::Error>(self, value: bool) -> Result<CardFieldDto, E> {
                Ok(CardFieldDto(scalar::from_bool(value).into()))
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<CardFieldDto, E> {
                Ok(CardFieldDto(scalar::from_i64(value).into()))
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<CardFieldDto, E> {
                scalar::from_u64(value).map(|value| CardFieldDto(value.into()))
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<CardFieldDto, E> {
                Ok(CardFieldDto(scalar::from_str(value).into()))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<CardFieldDto, A::Error> {
                let mut values = Vec::new();
                while let Some(value) = seq.next_element::<String>()? {
                    values.push(value);
                }
                Ok(CardFieldDto(CardFieldDraft::Set(values)))
            }
        }

        deserializer.deserialize_any(CardFieldVisitor)
    }
}

/// A Card Effect, one element of `effects`: the keys of the triggered shape (`on`, `if`, `do`), of
/// the continuous shape (`while`, `modify`, `scope`), of the activated shape (`activated`) and of
/// the named shape (`named`), all optional. Which shape it is, and
/// whether the keys mix, is the engine's to decide; only an unknown key is a syntax error. A key
/// that is present must have a value, so `on:` with nothing after it is an error, not an absent
/// key.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CardEffectDto {
    #[serde(default, deserialize_with = "some")]
    on: Option<MatcherDto>,
    #[serde(default, rename = "if", deserialize_with = "some")]
    condition: Option<ExpressionDto>,
    #[serde(default, rename = "do", deserialize_with = "some")]
    body: Option<Vec<EffectDto>>,
    #[serde(default, rename = "while", deserialize_with = "some")]
    while_condition: Option<ExpressionDto>,
    #[serde(default, deserialize_with = "some")]
    modify: Option<ModifyDto>,
    #[serde(default, deserialize_with = "some")]
    scope: Option<ScopeDto>,
    #[serde(default, deserialize_with = "some")]
    activated: Option<ActivatedDto>,
    #[serde(default, deserialize_with = "some")]
    named: Option<NamedDto>,
}

/// `named: { name, do }` (ADR-0090): a missing `do` is the engine's error, as for a triggered
/// effect.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NamedDto {
    name: String,
    #[serde(default, rename = "do", deserialize_with = "some")]
    body: Option<Vec<EffectDto>>,
}

/// `activated: { if?, params?, cost?, do }`: a condition, params that bind from the item below, the
/// cost steps of an action and the effects of a Card Effect. A missing `cost` is no steps; a missing `do` is the engine's error, as for a triggered effect.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActivatedDto {
    #[serde(default, rename = "if", deserialize_with = "some")]
    condition: Option<ExpressionDto>,
    #[serde(default)]
    params: Vec<ParamDto>,
    #[serde(default)]
    cost: Vec<CostDto>,
    #[serde(default, rename = "do", deserialize_with = "some")]
    body: Option<Vec<EffectDto>>,
}

/// `modify: { field, amount }`; `amount` is an unquoted integer.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModifyDto {
    field: String,
    #[serde(deserialize_with = "scalar::strict_i64")]
    amount: i64,
}

/// `scope: { zone, card_type, owner?, include_self?, where? }`: the cards a modifier reaches.
/// `owner` is `opponent` or absent; the engine rejects any other text. `include_self` is an unquoted
/// bool. `where` is an expression (ADR-0101).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeDto {
    zone: String,
    card_type: String,
    #[serde(default, deserialize_with = "some")]
    owner: Option<String>,
    #[serde(default, deserialize_with = "scalar::strict_present_bool")]
    include_self: Option<bool>,
    #[serde(default, rename = "where", deserialize_with = "some")]
    condition: Option<ExpressionDto>,
}

/// `{}`: the value of a matcher that takes no argument.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyDto {}

/// The value of `on`: a single-key map, `{ enter: <zone> }`, `{ moved: { from, to } }`, `{ pushed: { action, param | by } }`, `{ moment: { id, player? } }`, `{ rebound: { param } }`, `{ turn_start: {} }` or `{ turned_face_up: {} }`. The key of any
/// other matcher is kept, so that the engine rejects it and a code frontend gets the same error.
enum MatcherDto {
    Enter(String),
    TurnStart,
    TurnedFaceUp,
    Moved(MovedDto),
    Pushed(PushedDto),
    Moment(MomentDto),
    Rebound(ReboundDto),
    Other(String),
}

/// `moved: { from, to }` (ADR-0075).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MovedDto {
    from: String,
    to: String,
}

/// `pushed: { action, param }` (ADR-0075) or `pushed: { action, by }` (ADR-0097).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PushedDto {
    action: String,
    #[serde(default, deserialize_with = "some")]
    param: Option<String>,
    #[serde(default, deserialize_with = "some")]
    by: Option<String>,
}

/// `moment: { id, player? }` (ADR-0096).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MomentDto {
    id: String,
    #[serde(default, deserialize_with = "some")]
    player: Option<String>,
}

/// `rebound: { param }` (ADR-0097).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReboundDto {
    param: String,
}

impl<'de> Deserialize<'de> for MatcherDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MatcherVisitor;

        impl<'de> Visitor<'de> for MatcherVisitor {
            type Value = MatcherDto;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a mapping with exactly one key, the name of the matcher")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<MatcherDto, A::Error> {
                let Some(key) = map.next_key::<String>()? else {
                    return Err(de::Error::custom("`on` must name a matcher"));
                };
                let matcher = match key.as_str() {
                    "enter" => MatcherDto::Enter(map.next_value()?),
                    "turn_start" => {
                        let EmptyDto {} = map.next_value()?;
                        MatcherDto::TurnStart
                    }
                    "turned_face_up" => {
                        let EmptyDto {} = map.next_value()?;
                        MatcherDto::TurnedFaceUp
                    }
                    "moved" => MatcherDto::Moved(map.next_value()?),
                    "pushed" => MatcherDto::Pushed(map.next_value()?),
                    "moment" => MatcherDto::Moment(map.next_value()?),
                    "rebound" => MatcherDto::Rebound(map.next_value()?),
                    _ => {
                        map.next_value::<IgnoredAny>()?;
                        MatcherDto::Other(key)
                    }
                };
                if map.next_key::<IgnoredAny>()?.is_some() {
                    return Err(de::Error::custom("`on` must name exactly one matcher"));
                }
                Ok(matcher)
            }
        }

        deserializer.deserialize_map(MatcherVisitor)
    }
}

impl CardEffectDto {
    fn into_draft(self) -> CardEffectDraft {
        CardEffectDraft {
            on: self.on.map(|matcher| match matcher {
                MatcherDto::Enter(zone) => TriggerMatcherDraft::Enter(zone),
                MatcherDto::TurnStart => TriggerMatcherDraft::TurnStart,
                MatcherDto::TurnedFaceUp => TriggerMatcherDraft::TurnedFaceUp,
                MatcherDto::Moved(moved) => TriggerMatcherDraft::Moved {
                    from: moved.from,
                    to: moved.to,
                },
                MatcherDto::Pushed(pushed) => TriggerMatcherDraft::Pushed {
                    action: pushed.action,
                    param: pushed.param,
                    by: pushed.by,
                },
                MatcherDto::Moment(moment) => TriggerMatcherDraft::Moment {
                    id: moment.id,
                    player: moment.player,
                },
                MatcherDto::Rebound(rebound) => TriggerMatcherDraft::Rebound {
                    param: rebound.param,
                },
                MatcherDto::Other(key) => TriggerMatcherDraft::Other(key),
            }),
            condition: self.condition.map(ExpressionDto::into_draft),
            body: self.body.map(EffectDto::into_drafts),
            while_condition: self.while_condition.map(ExpressionDto::into_draft),
            modify: self.modify.map(|modify| ModifyDraft {
                field: modify.field,
                amount: modify.amount,
            }),
            scope: self.scope.map(|scope| ScopeDraft {
                zone: scope.zone,
                card_type: scope.card_type,
                owner: scope.owner,
                include_self: scope.include_self,
                condition: scope.condition.map(ExpressionDto::into_draft),
            }),
            activated: self.activated.map(|activated| ActivatedDraft {
                condition: activated.condition.map(ExpressionDto::into_draft),
                params: activated.params.into_iter().map(|param| param.0).collect(),
                cost: CostDto::into_drafts(activated.cost),
                body: activated.body.map(EffectDto::into_drafts),
            }),
            named: self.named.map(|named| NamedDraft {
                name: named.name,
                body: named.body.map(EffectDto::into_drafts),
            }),
        }
    }
}

impl CatalogDto {
    pub(crate) fn into_draft(self, content_hash: ContentHash) -> CardCatalogDraft {
        CardCatalogDraft {
            meta: CatalogMetaDraft {
                ruleset: self.meta.ruleset,
                ruleset_version: self.meta.ruleset_version,
                content_hash,
            },
            cards: self
                .cards
                .into_iter()
                .map(|card| CardDraft {
                    id: card.id,
                    card_type: card.card_type,
                    fields: card.fields.0,
                    effects: card
                        .effects
                        .into_iter()
                        .map(CardEffectDto::into_draft)
                        .collect(),
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde::de::value::{BoolDeserializer, Error};
    use serde::Deserialize;

    use super::FieldsDto;

    // The YAML reader refuses a `fields` that is no mapping before it asks the visitor, so the text
    // is read through a deserializer that does ask.
    #[test]
    fn a_fields_value_that_is_no_mapping_is_refused_naming_the_shapes_it_takes() {
        let message = FieldsDto::deserialize(BoolDeserializer::<Error>::new(true))
            .err()
            .map(|error| error.to_string());
        assert_eq!(
            message.as_deref(),
            Some(
                "invalid type: boolean `true`, expected a mapping from field names to bools, \
                 integers, texts or lists of texts"
            )
        );
    }
}
