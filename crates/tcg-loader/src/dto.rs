//! The private data-transfer types that mirror the ruleset file, and their conversion into the
//! engine's plain-data draft.
//!
//! Rules for every type here: `deny_unknown_fields`, no `flatten`, no `untagged`, no `HashMap`.
//! Anything where order matters is a `Vec`.

use std::fmt;
use std::marker::PhantomData;

use crate::scalar::{self, ScalarDto};
use serde::de::{self, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;
use tcg_engine::content_hash::ContentHash;
use tcg_engine::ruleset_definition::{
    ActionDraft, AutomaticStepDraft, CardTypeDraft, ConditionDraft, CostDraft, DeckInputDraft,
    DrawnStateDraft, EffectDraft, EffectsDraft, EnumDraft, ExpressionDraft, FieldDraft,
    FieldTypeDraft, FieldValue, InitializerDraft, InstanceStateDraft, LastingChangeDraft,
    MetaDraft, ParamAlternativeDraft, ParamCardsDraft, ParamDraft, ParametersDraft, PhaseDraft,
    PlayerStateDraft, RefDraft, RulesetDraft, SetupCountDraft, SetupStepDraft, SharesDraft,
    TurnDraft, Visibility, WinConditionDraft, WinConditionWhenDraft, WindowDraft, ZoneDraft,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RulesetDto {
    meta: MetaDto,
    parameters: ParametersDto,
    zones: Vec<ZoneDto>,
    // The closed lists of values an Enum Set field holds (ADR-0101).
    #[serde(default)]
    enums: Vec<EnumDto>,
    card_types: Vec<CardTypeDto>,
    #[serde(default)]
    player_state: Vec<PlayerStateDto>,
    inputs: Vec<InputDto>,
    #[serde(default)]
    setup: Vec<SetupStepDto>,
    #[serde(default)]
    actions: Vec<ActionDto>,
    #[serde(default)]
    windows: Vec<WindowDto>,
    // An absent key is `None`; a present key must be a turn, so `turn:` with nothing after it is an
    // error, not `None`.
    #[serde(default, deserialize_with = "some")]
    turn: Option<TurnDto>,
    #[serde(default)]
    win_conditions: Vec<WinConditionDto>,
    // An absent key is `None`; a present key must be a block.
    #[serde(default, deserialize_with = "some")]
    effects: Option<EffectsDto>,
    // The Duration and Prohibition ids (ADR-0086).
    #[serde(default)]
    durations: Vec<String>,
    #[serde(default)]
    prohibitions: Vec<String>,
    // The names of Named Card Effects (ADR-0090).
    #[serde(default)]
    named_effects: Vec<String>,
    // The Moment ids (ADR-0096).
    #[serde(default)]
    moments: Vec<String>,
}

/// An Enum: `{ id, values }` (ADR-0101).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnumDto {
    id: String,
    values: Vec<String>,
}

/// A Player-State Schema: `{ id, type, init }`. `init` is a scalar that keeps its YAML type; the
/// engine checks it against the declared type without coercion (ADR-0041).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlayerStateDto {
    id: String,
    #[serde(rename = "type")]
    state_type: FieldTypeDto,
    init: ScalarDto,
}

/// The `effects` block: the zone where Card Effects act (`active_zone`, ADR-0024) or the zones
/// (`active_zones`, ADR-0075). A key that is present must have a value (a null is not accepted);
/// which forms are given, and whether they mix, is the engine's to decide.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectsDto {
    #[serde(default, deserialize_with = "some")]
    active_zone: Option<String>,
    #[serde(default, deserialize_with = "some")]
    active_zones: Option<Vec<String>>,
    /// Whether a queued trigger is lost when its card moves (ADR-0097); an unquoted bool.
    #[serde(default, deserialize_with = "scalar::strict_bool")]
    lost_when_moved: bool,
}

/// A value of a key that is present: unlike `Option`, a null is not accepted as `None`.
pub(crate) fn some<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WinConditionDto {
    id: String,
    when: WinConditionWhenDto,
    loser: String,
}

/// The `when` of a win condition: a single-key map. `draw_from_empty: <zone>` and
/// `zone_empty: <zone>` are the conditions that are not expressions; any other key is the operator
/// of an expression, and an unknown operator is an unknown key of the map.
enum WinConditionWhenDto {
    DrawFromEmpty(String),
    ZoneEmpty(String),
    Expression(ExpressionDto),
}

impl<'de> Deserialize<'de> for WinConditionWhenDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct WhenVisitor;

        impl<'de> Visitor<'de> for WhenVisitor {
            type Value = WinConditionWhenDto;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("`draw_from_empty: <zone>`, `zone_empty: <zone>` or an expression")
            }

            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<WinConditionWhenDto, A::Error> {
                let Some(key) = map.next_key::<String>()? else {
                    return Err(de::Error::custom("a `when` names one condition"));
                };
                let zone_condition: fn(String) -> WinConditionWhenDto = match key.as_str() {
                    "draw_from_empty" => WinConditionWhenDto::DrawFromEmpty,
                    "zone_empty" => WinConditionWhenDto::ZoneEmpty,
                    _ => return read_operator(&key, &mut map).map(WinConditionWhenDto::Expression),
                };
                let zone = map.next_value()?;
                only_one_key(&mut map, "a `when` names one condition")?;
                Ok(zone_condition(zone))
            }

            // A scalar is an expression too: validation rejects what is not a bool.
            fn visit_bool<E: de::Error>(self, value: bool) -> Result<WinConditionWhenDto, E> {
                Ok(literal_when(scalar::from_bool(value)))
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<WinConditionWhenDto, E> {
                Ok(literal_when(scalar::from_i64(value)))
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<WinConditionWhenDto, E> {
                scalar::from_u64(value).map(literal_when)
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<WinConditionWhenDto, E> {
                Ok(literal_when(scalar::from_str(value)))
            }
        }

        deserializer.deserialize_any(WhenVisitor)
    }
}

fn literal_when(value: FieldValue) -> WinConditionWhenDto {
    WinConditionWhenDto::Expression(ExpressionDto::Literal(value))
}

/// Fails if the map has another key: a single-key map names one operator.
fn only_one_key<'de, A: MapAccess<'de>>(
    map: &mut A,
    message: &'static str,
) -> Result<(), A::Error> {
    if map.next_key::<IgnoredAny>()?.is_some() {
        return Err(de::Error::custom(message));
    }
    Ok(())
}

/// An expression: a literal scalar, `{ ref: <text> }`, or a single-key map with an operator
/// (`eq`, `gt`, `gte`, `lt`, `lte`, `add`, `sub` over two expressions, `and` over a list, `is_card_type` over a card ref and
/// a card type id, `has_any` over a set ref and a list of values, `value_count` over one set ref,
/// `contains_text` over an expression and a text; ADR-0101). The operands of all but `and` and
/// `value_count` are exactly two. An
/// unknown operator is an unknown key of the map. No `untagged`: a visitor reads the shape.
pub(crate) enum ExpressionDto {
    Literal(FieldValue),
    Ref(String),
    /// `{ ref: <text>, player: <selector> }`: a ref with the `player:` key of a Player ref.
    PlayerRef(String, String),
    Eq(Box<ExpressionDto>, Box<ExpressionDto>),
    Gt(Box<ExpressionDto>, Box<ExpressionDto>),
    Gte(Box<ExpressionDto>, Box<ExpressionDto>),
    Lt(Box<ExpressionDto>, Box<ExpressionDto>),
    Lte(Box<ExpressionDto>, Box<ExpressionDto>),
    /// `add: [a, b]` (ADR-0043).
    Add(Box<ExpressionDto>, Box<ExpressionDto>),
    /// `sub: [a, b]` (ADR-0043).
    Sub(Box<ExpressionDto>, Box<ExpressionDto>),
    And(Vec<ExpressionDto>),
    IsCardType(String, String),
    /// `count: { zone, player }` (ADR-0042).
    Count(CountDto),
    /// `first_turn: {}` (ADR-0042).
    FirstTurn,
    /// `own_turn: {}` (ADR-0075).
    OwnTurn,
    /// `prohibited: [<card ref>, <prohibition id>]` (ADR-0086).
    Prohibited(String, String),
    /// `has_any: [<set ref>, [<value>, ..]]` (ADR-0101).
    HasAny(String, Vec<String>),
    /// `value_count: <set ref>` (ADR-0101).
    ValueCount(String),
    /// `contains_text: [<expression>, <text>]` (ADR-0101).
    ContainsText(Box<ExpressionDto>, String),
}

/// The map of `count`: the zone and, which validation requires, the `player` whose zone it is.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CountDto {
    zone: String,
    #[serde(default, deserialize_with = "some")]
    player: Option<String>,
}

/// `ref`, `player` and the operators, for the error of an unknown one.
const EXPRESSION_KEYS: &[&str] = &[
    "ref",
    "player",
    "eq",
    "gt",
    "gte",
    "lt",
    "lte",
    "add",
    "sub",
    "and",
    "is_card_type",
    "count",
    "first_turn",
    "own_turn",
    "prohibited",
    "has_any",
    "value_count",
    "contains_text",
];

/// Reads the value of the operator `key`, whose key was just read from `map`, and checks that it
/// was the only key.
fn read_operator<'de, A: MapAccess<'de>>(
    key: &str,
    map: &mut A,
) -> Result<ExpressionDto, A::Error> {
    let expression = match key {
        // The one map with two keys: `ref` and `player`, in either order (ADR-0041).
        "ref" | "player" => {
            let first: String = map.next_value()?;
            match map.next_key::<String>()? {
                None if key == "ref" => return Ok(ExpressionDto::Ref(first)),
                None => return Err(de::Error::custom("a `player` key needs a `ref` key")),
                Some(other) if other == "ref" && key == "player" => {
                    let reference: String = map.next_value()?;
                    only_one_key(map, "an expression names one operator")?;
                    return Ok(ExpressionDto::PlayerRef(reference, first));
                }
                Some(other) if other == "player" && key == "ref" => {
                    let selector: String = map.next_value()?;
                    only_one_key(map, "an expression names one operator")?;
                    return Ok(ExpressionDto::PlayerRef(first, selector));
                }
                Some(_) => return Err(de::Error::custom("an expression names one operator")),
            }
        }
        "eq" => {
            let Pair(left, right) = map.next_value()?;
            ExpressionDto::Eq(Box::new(left), Box::new(right))
        }
        "gt" => {
            let Pair(left, right) = map.next_value()?;
            ExpressionDto::Gt(Box::new(left), Box::new(right))
        }
        "gte" => {
            let Pair(left, right) = map.next_value()?;
            ExpressionDto::Gte(Box::new(left), Box::new(right))
        }
        "lt" => {
            let Pair(left, right) = map.next_value()?;
            ExpressionDto::Lt(Box::new(left), Box::new(right))
        }
        "lte" => {
            let Pair(left, right) = map.next_value()?;
            ExpressionDto::Lte(Box::new(left), Box::new(right))
        }
        "add" => {
            let Pair(left, right) = map.next_value()?;
            ExpressionDto::Add(Box::new(left), Box::new(right))
        }
        "sub" => {
            let Pair(left, right) = map.next_value()?;
            ExpressionDto::Sub(Box::new(left), Box::new(right))
        }
        "and" => ExpressionDto::And(map.next_value()?),
        "is_card_type" => {
            let (card, card_type) =
                map.next_value_seed(CardAndId("a list of a card ref and a card type id"))?;
            ExpressionDto::IsCardType(card, card_type)
        }
        "prohibited" => {
            let (card, prohibition) =
                map.next_value_seed(CardAndId("a list of a card ref and a prohibition id"))?;
            ExpressionDto::Prohibited(card, prohibition)
        }
        "count" => ExpressionDto::Count(map.next_value()?),
        "has_any" => {
            let Two::<RefDto, Vec<String>>(set, values) = map.next_value()?;
            ExpressionDto::HasAny(set.reference, values)
        }
        "value_count" => ExpressionDto::ValueCount(map.next_value::<RefDto>()?.reference),
        "contains_text" => {
            let Two::<ExpressionDto, String>(text, part) = map.next_value()?;
            ExpressionDto::ContainsText(Box::new(text), part)
        }
        "first_turn" => {
            let EmptyDto {} = map.next_value()?;
            ExpressionDto::FirstTurn
        }
        "own_turn" => {
            let EmptyDto {} = map.next_value()?;
            ExpressionDto::OwnTurn
        }
        other => return Err(de::Error::unknown_variant(other, EXPRESSION_KEYS)),
    };
    only_one_key(map, "an expression names one operator")?;
    Ok(expression)
}

impl<'de> Deserialize<'de> for ExpressionDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ExpressionVisitor;

        impl<'de> Visitor<'de> for ExpressionVisitor {
            type Value = ExpressionDto;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an expression: a bool, an integer, a text or a map with an operator")
            }

            fn visit_bool<E: de::Error>(self, value: bool) -> Result<ExpressionDto, E> {
                Ok(ExpressionDto::Literal(scalar::from_bool(value)))
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<ExpressionDto, E> {
                Ok(ExpressionDto::Literal(scalar::from_i64(value)))
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<ExpressionDto, E> {
                scalar::from_u64(value).map(ExpressionDto::Literal)
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<ExpressionDto, E> {
                Ok(ExpressionDto::Literal(scalar::from_str(value)))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<ExpressionDto, A::Error> {
                let Some(key) = map.next_key::<String>()? else {
                    return Err(de::Error::custom("an expression names one operator"));
                };
                read_operator(&key, &mut map)
            }
        }

        deserializer.deserialize_any(ExpressionVisitor)
    }
}

/// The two operands of `eq`, `gt`, `gte`, `lt`, `lte`, `add` and `sub`: a list of exactly two expressions.
struct Pair(ExpressionDto, ExpressionDto);

impl<'de> Deserialize<'de> for Pair {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PairVisitor;

        impl<'de> Visitor<'de> for PairVisitor {
            type Value = Pair;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list of exactly two operands")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Pair, A::Error> {
                let left = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(0, &self))?;
                let right = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(1, &self))?;
                if seq.next_element::<IgnoredAny>()?.is_some() {
                    return Err(de::Error::invalid_length(3, &self));
                }
                Ok(Pair(left, right))
            }
        }

        deserializer.deserialize_seq(PairVisitor)
    }
}

/// The two operands of `has_any` and of `contains_text`: a list of exactly two, of two kinds.
struct Two<L, R>(L, R);

impl<'de, L: Deserialize<'de>, R: Deserialize<'de>> Deserialize<'de> for Two<L, R> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TwoVisitor<L, R>(PhantomData<(L, R)>);

        impl<'de, L: Deserialize<'de>, R: Deserialize<'de>> Visitor<'de> for TwoVisitor<L, R> {
            type Value = Two<L, R>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list of exactly two operands")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Two<L, R>, A::Error> {
                let left = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(0, &self))?;
                let right = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(1, &self))?;
                if seq.next_element::<IgnoredAny>()?.is_some() {
                    return Err(de::Error::invalid_length(3, &self));
                }
                Ok(Two(left, right))
            }
        }

        deserializer.deserialize_seq(TwoVisitor(PhantomData))
    }
}

/// The operands of `is_card_type` and of `prohibited`: a list of exactly a card ref and an id. The
/// text is what the error of another shape says it expected.
struct CardAndId(&'static str);

impl<'de> DeserializeSeed<'de> for CardAndId {
    type Value = (String, String);

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for CardAndId {
    type Value = (String, String);

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let card: RefDto = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(0, &self))?;
        let id = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(1, &self))?;
        if seq.next_element::<IgnoredAny>()?.is_some() {
            return Err(de::Error::invalid_length(3, &self));
        }
        Ok((card.reference, id))
    }
}

impl ExpressionDto {
    pub(crate) fn into_draft(self) -> ExpressionDraft {
        let boxed = |expression: Box<ExpressionDto>| Box::new(expression.into_draft());
        match self {
            Self::Literal(value) => ExpressionDraft::Literal(value),
            Self::Ref(reference) => ExpressionDraft::Ref(RefDraft(reference)),
            Self::PlayerRef(reference, selector) => ExpressionDraft::PlayerRef {
                reference: RefDraft(reference),
                selector,
            },
            Self::Eq(left, right) => ExpressionDraft::Eq(boxed(left), boxed(right)),
            Self::Gt(left, right) => ExpressionDraft::Gt(boxed(left), boxed(right)),
            Self::Gte(left, right) => ExpressionDraft::Gte(boxed(left), boxed(right)),
            Self::Lt(left, right) => ExpressionDraft::Lt(boxed(left), boxed(right)),
            Self::Lte(left, right) => ExpressionDraft::Lte(boxed(left), boxed(right)),
            Self::Add(left, right) => ExpressionDraft::Add(boxed(left), boxed(right)),
            Self::Sub(left, right) => ExpressionDraft::Sub(boxed(left), boxed(right)),
            Self::And(operands) => ExpressionDraft::And(
                operands
                    .into_iter()
                    .map(ExpressionDto::into_draft)
                    .collect(),
            ),
            Self::IsCardType(card, card_type) => ExpressionDraft::IsCardType {
                card: RefDraft(card),
                card_type,
            },
            Self::Count(count) => ExpressionDraft::Count {
                zone: count.zone,
                player: count.player,
            },
            Self::FirstTurn => ExpressionDraft::FirstTurn,
            Self::OwnTurn => ExpressionDraft::OwnTurn,
            Self::Prohibited(card, prohibition) => ExpressionDraft::Prohibited {
                card: RefDraft(card),
                prohibition,
            },
            Self::HasAny(set, values) => ExpressionDraft::HasAny {
                set: RefDraft(set),
                values,
            },
            Self::ValueCount(set) => ExpressionDraft::ValueCount { set: RefDraft(set) },
            Self::ContainsText(text, part) => ExpressionDraft::ContainsText {
                text: boxed(text),
                part,
            },
        }
    }
}

/// One Setup Step: a single-key map `{ <primitive>: { ... } }`. An unknown primitive is an unknown
/// key of the list element.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum SetupStepDto {
    Shuffle(ShuffleDto),
    Redraw(RedrawDto),
    Draw(SetupDrawDto),
    SetState(SetPlayerStateDto),
    AddState(AddPlayerStateDto),
}

/// `set_state: { player, state, value }` of a Player state, in a setup step, a cost or an
/// automatic step without `zone` (ADR-0041).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetPlayerStateDto {
    player: String,
    state: String,
    value: ScalarDto,
}

/// `add_state: { player, state, amount }` of a Player state (ADR-0041).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddPlayerStateDto {
    player: String,
    state: String,
    amount: ExpressionDto,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShuffleDto {
    player: String,
    zone: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DrawDto {
    player: String,
    from: String,
    to: String,
    #[serde(deserialize_with = "scalar::strict_u32")]
    count: u32,
}

/// `redraw: { player, from, to }`, a setup step that asks each selected Player (ADR-0092). It has
/// no `count`: as many cards are drawn as go back.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RedrawDto {
    player: String,
    from: String,
    to: String,
}

/// `draw: { player, from, to, count }` of a setup step: its `count` is a Setup Count (ADR-0070).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetupDrawDto {
    player: String,
    from: String,
    to: String,
    count: SetupCountDto,
}

/// The `count` of a setup `draw`: an unquoted integer or `{ ref: <card type>.<field> }`. No
/// `untagged`: a visitor reads the shape, so a quoted integer is an error at the key.
enum SetupCountDto {
    Fixed(u32),
    Field(String),
}

impl<'de> Deserialize<'de> for SetupCountDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct CountVisitor;

        impl<'de> Visitor<'de> for CountVisitor {
            type Value = SetupCountDto;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an unquoted non-negative integer or `{ ref: <card type>.<field> }`")
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<SetupCountDto, E> {
                u32::try_from(value)
                    .map(SetupCountDto::Fixed)
                    .map_err(|_| E::custom("the integer does not fit in 32 bits"))
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<SetupCountDto, E> {
                u32::try_from(value)
                    .map(SetupCountDto::Fixed)
                    .map_err(|_| E::custom("the integer must be between 0 and 4294967295"))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<SetupCountDto, A::Error> {
                let reference = RefDto::deserialize(de::value::MapAccessDeserializer::new(map))?;
                Ok(SetupCountDto::Field(reference.reference))
            }
        }

        deserializer.deserialize_any(CountVisitor)
    }
}

/// A Response Window: `{ id, opened_by: [action ids], actions: [action ids], abilities? }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowDto {
    id: String,
    opened_by: Vec<String>,
    actions: Vec<String>,
    /// Whether activated abilities may be used while the window is open; an unquoted bool.
    #[serde(default, deserialize_with = "scalar::strict_bool")]
    abilities: bool,
    /// The actions of the window after which the Opening Item is checked (ADR-0097).
    #[serde(default)]
    fizzles_after: Vec<String>,
}

/// `{}`: the argument of a primitive that has none.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyDto {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionDto {
    id: String,
    #[serde(default)]
    params: Vec<ParamDto>,
    #[serde(default)]
    cost: Vec<CostDto>,
    effects: Vec<EffectDto>,
    #[serde(default)]
    on_fizzle: Vec<EffectDto>,
}

/// A param: the simple form `{ name, zone, card_type, owner?, where? }` or `{ name, one_of: [...] }`
/// with alternatives `{ zone, card_type, owner?, where? }`. The two forms cannot be mixed and one
/// of them is needed. The keys are read into `RawParamDto` and the combination is checked when it
/// becomes a `ParamDto`, so a wrong one is a syntax error at the param.
pub(crate) struct ParamDto(pub(crate) ParamDraft);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawParamDto {
    name: String,
    #[serde(default, deserialize_with = "some")]
    zone: Option<String>,
    #[serde(default, deserialize_with = "some")]
    card_type: Option<String>,
    #[serde(default, deserialize_with = "some")]
    owner: Option<String>,
    #[serde(default, rename = "where", deserialize_with = "some")]
    condition: Option<ExpressionDto>,
    #[serde(default, deserialize_with = "some")]
    one_of: Option<Vec<AlternativeDto>>,
    #[serde(default, deserialize_with = "some")]
    from_item_below: Option<String>,
}

/// An alternative of a `one_of`: `{ zone, card_type, owner?, where? }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AlternativeDto {
    zone: String,
    card_type: String,
    #[serde(default, deserialize_with = "some")]
    owner: Option<String>,
    #[serde(default, rename = "where", deserialize_with = "some")]
    condition: Option<ExpressionDto>,
}

impl AlternativeDto {
    fn into_draft(self) -> ParamAlternativeDraft {
        ParamAlternativeDraft {
            zone: self.zone,
            card_type: self.card_type,
            owner: self.owner,
            condition: self.condition.map(ExpressionDto::into_draft),
        }
    }
}

/// The keys that say which cards a param takes, shared by a param and a `choose_card`: the simple
/// form `zone`, `card_type`, `owner?`, `where?`, or `one_of`.
struct ParamCardsDto {
    zone: Option<String>,
    card_type: Option<String>,
    owner: Option<String>,
    condition: Option<ExpressionDto>,
    one_of: Option<Vec<AlternativeDto>>,
    from_item_below: Option<String>,
}

impl ParamCardsDto {
    /// The param named `name`: the three forms cannot be mixed and one of them is needed.
    fn into_param<E: de::Error>(self, name: String) -> Result<ParamDraft, E> {
        if let Some(below) = self.from_item_below {
            let mixed = self.one_of.is_some()
                || self.zone.is_some()
                || self.card_type.is_some()
                || self.owner.is_some()
                || self.condition.is_some();
            if mixed {
                return Err(E::custom(
                    "a param with `from_item_below` takes no `zone`, `card_type`, `owner`, `where` or `one_of`",
                ));
            }
            return Ok(ParamDraft {
                name,
                cards: ParamCardsDraft::FromItemBelow(below),
            });
        }
        let cards = match (self.one_of, self.zone, self.card_type) {
            (Some(listed), None, None) if self.owner.is_none() && self.condition.is_none() => {
                ParamCardsDraft::OneOf(listed.into_iter().map(AlternativeDto::into_draft).collect())
            }
            (Some(_), _, _) => {
                return Err(E::custom(
                    "a param with `one_of` takes no `zone`, `card_type`, `owner` or `where`",
                ))
            }
            (None, Some(zone), Some(card_type)) => ParamCardsDraft::Single(ParamAlternativeDraft {
                zone,
                card_type,
                owner: self.owner,
                condition: self.condition.map(ExpressionDto::into_draft),
            }),
            (None, _, _) => {
                return Err(E::custom(
                    "a param needs `zone` and `card_type`, `one_of`, or `from_item_below`",
                ))
            }
        };
        Ok(ParamDraft { name, cards })
    }
}

impl<'de> Deserialize<'de> for ParamDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawParamDto::deserialize(deserializer)?;
        let cards = ParamCardsDto {
            zone: raw.zone,
            card_type: raw.card_type,
            owner: raw.owner,
            condition: raw.condition,
            one_of: raw.one_of,
            from_item_below: raw.from_item_below,
        };
        Ok(ParamDto(cards.into_param(raw.name)?))
    }
}

/// `choose_card: { name, decider, zone, card_type, owner?, where? }` or `{ name, decider, one_of }`:
/// the keys of a param and a `decider`, read like a param. The engine checks the decider and the
/// rest.
pub(crate) struct ChooseCardDto {
    decider: String,
    param: ParamDraft,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawChooseCardDto {
    name: String,
    decider: String,
    #[serde(default, deserialize_with = "some")]
    zone: Option<String>,
    #[serde(default, deserialize_with = "some")]
    card_type: Option<String>,
    #[serde(default, deserialize_with = "some")]
    owner: Option<String>,
    #[serde(default, rename = "where", deserialize_with = "some")]
    condition: Option<ExpressionDto>,
    #[serde(default, deserialize_with = "some")]
    one_of: Option<Vec<AlternativeDto>>,
}

impl<'de> Deserialize<'de> for ChooseCardDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawChooseCardDto::deserialize(deserializer)?;
        let cards = ParamCardsDto {
            zone: raw.zone,
            card_type: raw.card_type,
            owner: raw.owner,
            condition: raw.condition,
            one_of: raw.one_of,
            from_item_below: None,
        };
        Ok(ChooseCardDto {
            decider: raw.decider,
            param: cards.into_param(raw.name)?,
        })
    }
}

/// `{ ref: <param> }` or `{ ref: <param>.<name> }`. The text is kept as is: the engine parses it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RefDto {
    #[serde(rename = "ref")]
    reference: String,
}

/// One cost of an action, or of an activated ability: a single-key map `{ <primitive>: { ... } }`.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CostDto {
    Tap(TapDto),
    Move(MoveEffectDto),
    Turn(TurnEffectDto),
    SetState(SetPlayerStateDto),
    AddState(AddPlayerStateDto),
    /// `moment: <id>` (ADR-0096).
    Moment(String),
}

/// `tap: { zone, count }` taps mana, `tap: { card }` taps one card. The keys are read into
/// `RawTapDto` and the combination is checked when it becomes a `TapDto`, so a wrong one is a
/// syntax error at the `tap`, and a missing key is reported as it always was.
pub(crate) struct TapDto(CostDraft);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTapDto {
    #[serde(default, deserialize_with = "some")]
    zone: Option<String>,
    #[serde(default, deserialize_with = "some")]
    count: Option<ExpressionDto>,
    #[serde(default, deserialize_with = "some")]
    card: Option<RefDto>,
}

impl<'de> Deserialize<'de> for TapDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawTapDto::deserialize(deserializer)?;
        let cost = match (raw.zone, raw.count, raw.card) {
            (Some(zone), Some(count), None) => CostDraft::Tap {
                zone,
                count: count.into_draft(),
            },
            (None, None, Some(card)) => CostDraft::TapCard {
                card: RefDraft(card.reference),
            },
            (Some(_), None, None) => return Err(de::Error::missing_field("count")),
            (None, Some(_), None) | (None, None, None) => {
                return Err(de::Error::missing_field("zone"))
            }
            _ => {
                return Err(de::Error::custom(
                    "a `tap` takes `zone` and `count`, or `card`, not both",
                ))
            }
        };
        Ok(TapDto(cost))
    }
}

/// One effect of an action: either a single-key map `{ <primitive>: { ... } }`, or the sibling-key
/// form `{ if: <expression>, then: [...], else: [...] }` where `then` is required and `else` is
/// optional, like an `if` step.
pub(crate) enum EffectDto {
    EndTurn,
    /// `moment: <id>` (ADR-0096).
    Moment(String),
    AdvancePhase,
    Move(MoveEffectDto),
    Turn(TurnEffectDto),
    Rebind(RebindEffectDto),
    SetState(SetStateEffectDto),
    AddState(AddStateEffectDto),
    Draw(DrawEffectDto),
    If {
        condition: ExpressionDto,
        then: Vec<EffectDto>,
        otherwise: Vec<EffectDto>,
    },
    ChooseOne(ChooseOneDto),
    ChooseCard(ChooseCardDto),
    Lasting(LastingDto),
    EndLasting(EndLastingDto),
    UseEffect(UseEffectDto),
}

/// `use_effect: { card, effect }` (ADR-0090).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UseEffectDto {
    card: RefDto,
    effect: String,
}

/// `lasting: { card, duration, modify | prohibit }` (ADR-0086). The keys are read into
/// `RawLastingDto`, and exactly one of `modify` and `prohibit` is checked when it becomes a
/// `LastingDto`, so a wrong one is a syntax error at the `lasting`.
pub(crate) struct LastingDto {
    card: RefDto,
    duration: String,
    change: LastingChangeDto,
}

enum LastingChangeDto {
    Modify(ModifyDto),
    Prohibit(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLastingDto {
    card: RefDto,
    duration: String,
    #[serde(default, deserialize_with = "some")]
    modify: Option<ModifyDto>,
    #[serde(default, deserialize_with = "some")]
    prohibit: Option<String>,
}

/// `modify: { field, amount }` of a `lasting` effect: `amount` is an int Expression.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModifyDto {
    field: String,
    amount: ExpressionDto,
}

impl<'de> Deserialize<'de> for LastingDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawLastingDto::deserialize(deserializer)?;
        let change = match (raw.modify, raw.prohibit) {
            (Some(modify), None) => LastingChangeDto::Modify(modify),
            (None, Some(prohibition)) => LastingChangeDto::Prohibit(prohibition),
            _ => {
                return Err(de::Error::custom(
                    "a `lasting` effect takes exactly one of `modify` and `prohibit`",
                ))
            }
        };
        Ok(LastingDto {
            card: raw.card,
            duration: raw.duration,
            change,
        })
    }
}

/// `end_lasting: { duration, controller, from_earlier_turns? }`, an effect of an action or an
/// automatic step (ADR-0086). The engine checks the controller.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EndLastingDto {
    duration: String,
    controller: String,
    /// An unquoted bool; absent is false.
    #[serde(default, deserialize_with = "scalar::strict_bool")]
    from_earlier_turns: bool,
}

/// `choose_one: { decider, options }`: each option is a list of effects. The engine checks the
/// decider and that there are at least two options.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChooseOneDto {
    decider: String,
    options: Vec<Vec<EffectDto>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MoveEffectDto {
    card: RefDto,
    to: String,
    /// `up` or `down`; absent is today's move. The engine checks the value (ADR-0047).
    #[serde(default, deserialize_with = "some")]
    face: Option<String>,
}

/// `turn: { card, face }`: the engine checks `face` (ADR-0047).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TurnEffectDto {
    card: RefDto,
    face: String,
}

/// `rebind: { param, card }`: `card` replaces the Bound Card of `param` in the Opening Item (ADR-0074).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RebindEffectDto {
    param: String,
    card: RefDto,
}

/// `set_state: { card, state, value }` of an instance state, or `set_state: { player, state, value }`
/// of a Player state. The engine checks that exactly one of `card` and `player` is there
/// (ADR-0041).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetStateEffectDto {
    #[serde(default, deserialize_with = "some")]
    card: Option<RefDto>,
    #[serde(default, deserialize_with = "some")]
    player: Option<String>,
    state: String,
    value: ScalarDto,
}

/// `add_state: { card, state, amount }` or `add_state: { player, state, amount }`, like
/// [`SetStateEffectDto`].
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddStateEffectDto {
    #[serde(default, deserialize_with = "some")]
    card: Option<RefDto>,
    #[serde(default, deserialize_with = "some")]
    player: Option<String>,
    state: String,
    amount: ExpressionDto,
}

/// `draw: { player, from, to, count }` of an action's or a Card Effect's `effects`: its `count` is an
/// int Expression (ADR-0072).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DrawEffectDto {
    player: String,
    from: String,
    to: String,
    count: ExpressionDto,
    #[serde(default, deserialize_with = "some")]
    set: Option<DrawnStateDto>,
}

/// `set: { state, value }` of a `draw` effect (ADR-0099).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DrawnStateDto {
    state: String,
    value: ScalarDto,
}

/// The keys an effect may have, for the error of an unknown one.
const EFFECT_KEYS: &[&str] = &[
    "end_turn",
    "advance_phase",
    "move",
    "moment",
    "turn",
    "rebind",
    "set_state",
    "add_state",
    "draw",
    "choose_one",
    "choose_card",
    "lasting",
    "end_lasting",
    "use_effect",
    "if",
    "then",
    "else",
];

impl<'de> Deserialize<'de> for EffectDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct EffectVisitor;

        impl<'de> Visitor<'de> for EffectVisitor {
            type Value = EffectDto;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an effect: one primitive, or `if` with `then` and optionally `else`")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<EffectDto, A::Error> {
                let mut primitive: Option<EffectDto> = None;
                let mut condition: Option<ExpressionDto> = None;
                let mut then: Option<Vec<EffectDto>> = None;
                let mut otherwise: Option<Vec<EffectDto>> = None;

                // An unknown key is an unknown variant at the list element, like an unknown cost
                // or step primitive.
                while let Some(key) = map.next_key::<String>()? {
                    let found = match key.as_str() {
                        "end_turn" => {
                            let EmptyDto {} = map.next_value()?;
                            Some(EffectDto::EndTurn)
                        }
                        "advance_phase" => {
                            let EmptyDto {} = map.next_value()?;
                            Some(EffectDto::AdvancePhase)
                        }
                        "move" => Some(EffectDto::Move(map.next_value()?)),
                        "moment" => Some(EffectDto::Moment(map.next_value()?)),
                        "turn" => Some(EffectDto::Turn(map.next_value()?)),
                        "rebind" => Some(EffectDto::Rebind(map.next_value()?)),
                        "set_state" => Some(EffectDto::SetState(map.next_value()?)),
                        "add_state" => Some(EffectDto::AddState(map.next_value()?)),
                        "draw" => Some(EffectDto::Draw(map.next_value()?)),
                        "choose_one" => Some(EffectDto::ChooseOne(map.next_value()?)),
                        "choose_card" => Some(EffectDto::ChooseCard(map.next_value()?)),
                        "lasting" => Some(EffectDto::Lasting(map.next_value()?)),
                        "end_lasting" => Some(EffectDto::EndLasting(map.next_value()?)),
                        "use_effect" => Some(EffectDto::UseEffect(map.next_value()?)),
                        "if" => {
                            condition = Some(map.next_value()?);
                            None
                        }
                        "then" => {
                            then = Some(map.next_value()?);
                            None
                        }
                        "else" => {
                            otherwise = Some(map.next_value()?);
                            None
                        }
                        other => return Err(de::Error::unknown_variant(other, EFFECT_KEYS)),
                    };
                    if let Some(found) = found {
                        if primitive.replace(found).is_some() {
                            return Err(de::Error::custom("an effect names only one primitive"));
                        }
                    }
                }

                match (primitive, condition, then, otherwise) {
                    (Some(primitive), None, None, None) => Ok(primitive),
                    (None, Some(condition), Some(then), otherwise) => Ok(EffectDto::If {
                        condition,
                        then,
                        otherwise: otherwise.unwrap_or_default(),
                    }),
                    (None, Some(_), None, _) => {
                        Err(de::Error::custom("an `if` effect needs a `then` list"))
                    }
                    (Some(_), Some(_), _, _) => Err(de::Error::custom(
                        "an `if` effect cannot also name a primitive",
                    )),
                    (None, None, Some(_), _) | (None, None, None, Some(_)) => Err(
                        de::Error::custom("`then` and `else` belong to an `if` effect"),
                    ),
                    (Some(_), None, _, _) => Err(de::Error::custom(
                        "`then` and `else` belong to an `if` effect",
                    )),
                    (None, None, None, None) => {
                        Err(de::Error::custom("an effect names a primitive or an `if`"))
                    }
                }
            }
        }

        deserializer.deserialize_map(EffectVisitor)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TurnDto {
    phases: Vec<PhaseDto>,
}

/// A phase has `automatic` (a list of steps) or `actions` (a list of action ids); the engine checks
/// that it has exactly one.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PhaseDto {
    id: String,
    #[serde(default, deserialize_with = "some")]
    automatic: Option<Vec<AutomaticStepDto>>,
    #[serde(default, deserialize_with = "some")]
    actions: Option<Vec<String>>,
    /// Whether the Active Player may use activated abilities in this action phase while the Stack
    /// is empty (ADR-0076); an unquoted bool.
    #[serde(default, deserialize_with = "scalar::strict_bool")]
    abilities: bool,
    /// `moment: <id>` of an action phase (ADR-0096).
    #[serde(default, deserialize_with = "some")]
    moment: Option<String>,
}

/// The condition of an `if` step: a single-key map `{ <condition>: {} }`.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ConditionDto {
    FirstTurn(EmptyDto),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UntapDto {
    player: String,
    zones: Vec<String>,
    /// The Prohibition that keeps a card as it is (ADR-0086).
    #[serde(default, deserialize_with = "some")]
    unless_prohibited: Option<String>,
}

/// `set_state: { player, zone, state, value }` sets an instance state on the cards of `zone`;
/// without `zone` it sets a Player state (ADR-0041).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetStateDto {
    player: String,
    #[serde(default, deserialize_with = "some")]
    zone: Option<String>,
    state: String,
    value: ScalarDto,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveDto {
    player: String,
    from: String,
    to: String,
    #[serde(deserialize_with = "scalar::strict_u32")]
    count: u32,
    position: String,
}

/// One step of an automatic phase: either a single-key map `{ <primitive>: { ... } }`, or the
/// sibling-key form `{ if: <condition>, then: [...], else: [...] }` where `then` is required and
/// `else` is optional.
enum AutomaticStepDto {
    Moment(String),
    Untap(UntapDto),
    SetState(SetStateDto),
    AddState(AddPlayerStateDto),
    Draw(DrawDto),
    Move(MoveDto),
    EndLasting(EndLastingDto),
    If {
        condition: ConditionDto,
        then: Vec<AutomaticStepDto>,
        otherwise: Vec<AutomaticStepDto>,
    },
}

/// The keys a step may have, for the error of an unknown one.
const STEP_KEYS: &[&str] = &[
    "moment",
    "untap",
    "set_state",
    "add_state",
    "draw",
    "move",
    "end_lasting",
    "if",
    "then",
    "else",
];

impl<'de> Deserialize<'de> for AutomaticStepDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StepVisitor;

        impl<'de> Visitor<'de> for StepVisitor {
            type Value = AutomaticStepDto;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a step: one primitive, or `if` with `then` and optionally `else`")
            }

            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<AutomaticStepDto, A::Error> {
                let mut primitive: Option<AutomaticStepDto> = None;
                let mut condition: Option<ConditionDto> = None;
                let mut then: Option<Vec<AutomaticStepDto>> = None;
                let mut otherwise: Option<Vec<AutomaticStepDto>> = None;

                // An unknown key is an unknown variant at the list element, like an unknown Setup
                // Step primitive.
                while let Some(key) = map.next_key::<String>()? {
                    let found = match key.as_str() {
                        "moment" => Some(AutomaticStepDto::Moment(map.next_value()?)),
                        "untap" => Some(AutomaticStepDto::Untap(map.next_value()?)),
                        "set_state" => Some(AutomaticStepDto::SetState(map.next_value()?)),
                        "add_state" => Some(AutomaticStepDto::AddState(map.next_value()?)),
                        "draw" => Some(AutomaticStepDto::Draw(map.next_value()?)),
                        "move" => Some(AutomaticStepDto::Move(map.next_value()?)),
                        "end_lasting" => Some(AutomaticStepDto::EndLasting(map.next_value()?)),
                        "if" => {
                            condition = Some(map.next_value()?);
                            None
                        }
                        "then" => {
                            then = Some(map.next_value()?);
                            None
                        }
                        "else" => {
                            otherwise = Some(map.next_value()?);
                            None
                        }
                        other => return Err(de::Error::unknown_variant(other, STEP_KEYS)),
                    };
                    if let Some(found) = found {
                        if primitive.replace(found).is_some() {
                            return Err(de::Error::custom("a step names only one primitive"));
                        }
                    }
                }

                match (primitive, condition, then, otherwise) {
                    (Some(primitive), None, None, None) => Ok(primitive),
                    (None, Some(condition), Some(then), otherwise) => Ok(AutomaticStepDto::If {
                        condition,
                        then,
                        otherwise: otherwise.unwrap_or_default(),
                    }),
                    (None, Some(_), None, _) => {
                        Err(de::Error::custom("an `if` step needs a `then` list"))
                    }
                    (Some(_), Some(_), _, _) => Err(de::Error::custom(
                        "an `if` step cannot also name a primitive",
                    )),
                    (None, None, Some(_), _) | (None, None, None, Some(_)) => Err(
                        de::Error::custom("`then` and `else` belong to an `if` step"),
                    ),
                    (Some(_), None, _, _) => Err(de::Error::custom(
                        "`then` and `else` belong to an `if` step",
                    )),
                    (None, None, None, None) => {
                        Err(de::Error::custom("a step names a primitive or an `if`"))
                    }
                }
            }
        }

        deserializer.deserialize_map(StepVisitor)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MetaDto {
    id: String,
    #[serde(deserialize_with = "scalar::strict_u32")]
    version: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ParametersDto {
    #[serde(deserialize_with = "scalar::strict_u32")]
    players: u32,
    #[serde(deserialize_with = "scalar::strict_u32")]
    starting_player: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ZoneDto {
    id: String,
    visibility: VisibilityDto,
    #[serde(deserialize_with = "scalar::strict_bool")]
    ordered: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum VisibilityDto {
    Hidden,
    Owner,
    Public,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CardTypeDto {
    id: String,
    fields: Vec<FieldDto>,
    instance_state: Vec<StateDto>,
    #[serde(deserialize_with = "scalar::strict_bool")]
    effects: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldDto {
    name: String,
    #[serde(rename = "type")]
    field_type: FieldTypeDto,
    // The Enum of an `enum_set` (ADR-0101); which types take it is the engine's to decide.
    #[serde(default, deserialize_with = "some")]
    of: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum FieldTypeDto {
    Int,
    Bool,
    Text,
    // The spelling of the two types below is provisional until a ruleset needs them.
    Enum,
    EnumSet,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StateDto {
    name: String,
    #[serde(rename = "type")]
    state_type: FieldTypeDto,
    init: InitDto,
}

/// `init: false`, `init: 5`, `init: "text"` or `init: { from_field: life }`. A scalar keeps its
/// YAML type; the engine checks it against the declared type without coercion.
enum InitDto {
    Literal(FieldValue),
    FromField(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FromFieldDto {
    from_field: String,
}

impl<'de> Deserialize<'de> for InitDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct InitVisitor;

        impl<'de> Visitor<'de> for InitVisitor {
            type Value = InitDto;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a bool, an integer, a text or a map `{ from_field: <name> }`")
            }

            fn visit_bool<E: de::Error>(self, value: bool) -> Result<InitDto, E> {
                Ok(InitDto::Literal(scalar::from_bool(value)))
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<InitDto, E> {
                Ok(InitDto::Literal(scalar::from_i64(value)))
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<InitDto, E> {
                scalar::from_u64(value).map(InitDto::Literal)
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<InitDto, E> {
                Ok(InitDto::Literal(scalar::from_str(value)))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<InitDto, A::Error> {
                // The derived struct reports an unknown key as `unknown_field`, with the key in
                // the error path.
                let dto = FromFieldDto::deserialize(de::value::MapAccessDeserializer::new(map))?;
                Ok(InitDto::FromField(dto.from_field))
            }
        }

        deserializer.deserialize_any(InitVisitor)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InputDto {
    id: String,
    card_types: Vec<String>,
    #[serde(deserialize_with = "scalar::strict_u32")]
    size: u32,
    // An absent key means "no limit"; an explicit `~` is an error, which `Option<u32>` alone would
    // accept as `None`.
    #[serde(default, deserialize_with = "scalar::strict_present_u32")]
    max_copies: Option<u32>,
    zone: String,
    #[serde(default, deserialize_with = "some")]
    shares: Option<SharesDto>,
}

/// `shares: { field, with }`: the Enum Set a card of this input shares a value of with the one card
/// of the input `with` (ADR-0101).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SharesDto {
    field: String,
    with: String,
}

impl RulesetDto {
    pub(crate) fn into_draft(self, content_hash: ContentHash) -> RulesetDraft {
        RulesetDraft {
            durations: self.durations,
            prohibitions: self.prohibitions,
            named_effects: self.named_effects,
            moments: self.moments,
            meta: MetaDraft {
                id: self.meta.id,
                version: self.meta.version,
                content_hash,
            },
            parameters: ParametersDraft {
                players: self.parameters.players,
                starting_player: self.parameters.starting_player,
            },
            zones: self.zones.into_iter().map(ZoneDto::into_draft).collect(),
            enums: self
                .enums
                .into_iter()
                .map(|declared| EnumDraft {
                    id: declared.id,
                    values: declared.values,
                })
                .collect(),
            card_types: self
                .card_types
                .into_iter()
                .map(CardTypeDto::into_draft)
                .collect(),
            player_state: self
                .player_state
                .into_iter()
                .map(|schema| PlayerStateDraft {
                    id: schema.id,
                    state_type: schema.state_type.into_draft(),
                    init: schema.init.0,
                })
                .collect(),
            inputs: self.inputs.into_iter().map(InputDto::into_draft).collect(),
            setup: self
                .setup
                .into_iter()
                .map(SetupStepDto::into_draft)
                .collect(),
            actions: self
                .actions
                .into_iter()
                .map(ActionDto::into_draft)
                .collect(),
            windows: self
                .windows
                .into_iter()
                .map(|window| WindowDraft {
                    id: window.id,
                    opened_by: window.opened_by,
                    actions: window.actions,
                    abilities: window.abilities,
                    fizzles_after: window.fizzles_after,
                })
                .collect(),
            turn: self.turn.map(TurnDto::into_draft),
            win_conditions: self
                .win_conditions
                .into_iter()
                .map(WinConditionDto::into_draft)
                .collect(),
            effects: self.effects.map(|effects| EffectsDraft {
                active_zone: effects.active_zone,
                active_zones: effects.active_zones,
                lost_when_moved: effects.lost_when_moved,
            }),
        }
    }
}

impl WinConditionDto {
    fn into_draft(self) -> WinConditionDraft {
        WinConditionDraft {
            id: self.id,
            when: match self.when {
                WinConditionWhenDto::DrawFromEmpty(zone) => {
                    WinConditionWhenDraft::DrawFromEmpty { zone }
                }
                WinConditionWhenDto::ZoneEmpty(zone) => WinConditionWhenDraft::ZoneEmpty { zone },
                WinConditionWhenDto::Expression(expression) => {
                    WinConditionWhenDraft::Expression(expression.into_draft())
                }
            },
            loser: self.loser,
        }
    }
}

impl ActionDto {
    fn into_draft(self) -> ActionDraft {
        ActionDraft {
            id: self.id,
            params: self.params.into_iter().map(|param| param.0).collect(),
            cost: CostDto::into_drafts(self.cost),
            effects: EffectDto::into_drafts(self.effects),
            on_fizzle: EffectDto::into_drafts(self.on_fizzle),
        }
    }
}

impl CostDto {
    pub(crate) fn into_drafts(costs: Vec<CostDto>) -> Vec<CostDraft> {
        costs
            .into_iter()
            .map(|cost| match cost {
                CostDto::Tap(tap) => tap.0,
                CostDto::Moment(moment) => CostDraft::Moment { moment },
                CostDto::Move(step) => CostDraft::Move {
                    card: RefDraft(step.card.reference),
                    to: step.to,
                    face: step.face,
                },
                CostDto::Turn(step) => CostDraft::Turn {
                    card: RefDraft(step.card.reference),
                    face: step.face,
                },
                CostDto::SetState(step) => CostDraft::SetPlayerState {
                    player: step.player,
                    state: step.state,
                    value: step.value.0,
                },
                CostDto::AddState(step) => CostDraft::AddPlayerState {
                    player: step.player,
                    state: step.state,
                    amount: step.amount.into_draft(),
                },
            })
            .collect()
    }
}

impl EffectDto {
    pub(crate) fn into_drafts(effects: Vec<EffectDto>) -> Vec<EffectDraft> {
        effects.into_iter().map(EffectDto::into_draft).collect()
    }

    fn into_draft(self) -> EffectDraft {
        match self {
            Self::EndTurn => EffectDraft::EndTurn,
            Self::Moment(moment) => EffectDraft::Moment { moment },
            Self::AdvancePhase => EffectDraft::AdvancePhase,
            Self::Move(step) => EffectDraft::Move {
                card: RefDraft(step.card.reference),
                to: step.to,
                face: step.face,
            },
            Self::Turn(step) => EffectDraft::Turn {
                card: RefDraft(step.card.reference),
                face: step.face,
            },
            Self::Rebind(step) => EffectDraft::Rebind {
                param: step.param,
                card: RefDraft(step.card.reference),
            },
            Self::SetState(step) => match (step.card, step.player) {
                (Some(card), None) => EffectDraft::SetState {
                    card: RefDraft(card.reference),
                    state: step.state,
                    value: step.value.0,
                },
                (None, Some(player)) => EffectDraft::SetPlayerState {
                    player,
                    state: step.state,
                    value: step.value.0,
                },
                _ => EffectDraft::MalformedStateTarget {
                    primitive: "set_state",
                },
            },
            Self::AddState(step) => match (step.card, step.player) {
                (Some(card), None) => EffectDraft::AddState {
                    card: RefDraft(card.reference),
                    state: step.state,
                    amount: step.amount.into_draft(),
                },
                (None, Some(player)) => EffectDraft::AddPlayerState {
                    player,
                    state: step.state,
                    amount: step.amount.into_draft(),
                },
                _ => EffectDraft::MalformedStateTarget {
                    primitive: "add_state",
                },
            },
            Self::Draw(step) => EffectDraft::Draw {
                player: step.player,
                from: step.from,
                to: step.to,
                count: step.count.into_draft(),
                set: step.set.map(|set| DrawnStateDraft {
                    state: set.state,
                    value: set.value.0,
                }),
            },
            Self::If {
                condition,
                then,
                otherwise,
            } => EffectDraft::If {
                condition: condition.into_draft(),
                then: Self::into_drafts(then),
                otherwise: Self::into_drafts(otherwise),
            },
            Self::ChooseCard(choice) => EffectDraft::ChooseCard {
                decider: choice.decider,
                param: choice.param,
            },
            Self::Lasting(lasting) => EffectDraft::Lasting {
                card: RefDraft(lasting.card.reference),
                duration: lasting.duration,
                change: match lasting.change {
                    LastingChangeDto::Modify(modify) => LastingChangeDraft::Modify {
                        field: modify.field,
                        amount: modify.amount.into_draft(),
                    },
                    LastingChangeDto::Prohibit(prohibition) => {
                        LastingChangeDraft::Prohibit(prohibition)
                    }
                },
            },
            Self::EndLasting(end) => EffectDraft::EndLasting {
                duration: end.duration,
                controller: end.controller,
                from_earlier_turns: end.from_earlier_turns,
            },
            Self::UseEffect(used) => EffectDraft::UseEffect {
                card: RefDraft(used.card.reference),
                effect: used.effect,
            },
            Self::ChooseOne(choice) => EffectDraft::ChooseOne {
                decider: choice.decider,
                options: choice.options.into_iter().map(Self::into_drafts).collect(),
            },
        }
    }
}

impl TurnDto {
    fn into_draft(self) -> TurnDraft {
        TurnDraft {
            phases: self.phases.into_iter().map(PhaseDto::into_draft).collect(),
        }
    }
}

impl PhaseDto {
    fn into_draft(self) -> PhaseDraft {
        PhaseDraft {
            id: self.id,
            automatic: self.automatic.map(AutomaticStepDto::into_drafts),
            actions: self.actions,
            abilities: self.abilities,
            moment: self.moment,
        }
    }
}

impl AutomaticStepDto {
    fn into_drafts(steps: Vec<AutomaticStepDto>) -> Vec<AutomaticStepDraft> {
        steps
            .into_iter()
            .map(AutomaticStepDto::into_draft)
            .collect()
    }

    fn into_draft(self) -> AutomaticStepDraft {
        match self {
            Self::Moment(moment) => AutomaticStepDraft::Moment { moment },
            Self::Untap(step) => AutomaticStepDraft::Untap {
                player: step.player,
                zones: step.zones,
                unless_prohibited: step.unless_prohibited,
            },
            Self::EndLasting(step) => AutomaticStepDraft::EndLasting {
                duration: step.duration,
                controller: step.controller,
                from_earlier_turns: step.from_earlier_turns,
            },
            Self::SetState(step) => match step.zone {
                Some(zone) => AutomaticStepDraft::SetState {
                    player: step.player,
                    zone,
                    state: step.state,
                    value: step.value.0,
                },
                None => AutomaticStepDraft::SetPlayerState {
                    player: step.player,
                    state: step.state,
                    value: step.value.0,
                },
            },
            Self::AddState(step) => AutomaticStepDraft::AddPlayerState {
                player: step.player,
                state: step.state,
                amount: step.amount.into_draft(),
            },
            Self::Draw(step) => AutomaticStepDraft::Draw {
                player: step.player,
                from: step.from,
                to: step.to,
                count: step.count,
            },
            Self::Move(step) => AutomaticStepDraft::Move {
                player: step.player,
                from: step.from,
                to: step.to,
                count: step.count,
                position: step.position,
            },
            Self::If {
                condition,
                then,
                otherwise,
            } => AutomaticStepDraft::If {
                condition: match condition {
                    ConditionDto::FirstTurn(_) => ConditionDraft::FirstTurn,
                },
                then: Self::into_drafts(then),
                otherwise: Self::into_drafts(otherwise),
            },
        }
    }
}

impl ZoneDto {
    fn into_draft(self) -> ZoneDraft {
        ZoneDraft {
            id: self.id,
            visibility: match self.visibility {
                VisibilityDto::Hidden => Visibility::Hidden,
                VisibilityDto::Owner => Visibility::Owner,
                VisibilityDto::Public => Visibility::Public,
            },
            ordered: self.ordered,
        }
    }
}

impl FieldTypeDto {
    fn into_draft(self) -> FieldTypeDraft {
        match self {
            Self::Int => FieldTypeDraft::Int,
            Self::Bool => FieldTypeDraft::Bool,
            Self::Text => FieldTypeDraft::Text,
            Self::Enum => FieldTypeDraft::Enum,
            Self::EnumSet => FieldTypeDraft::EnumSet,
        }
    }
}

impl CardTypeDto {
    fn into_draft(self) -> CardTypeDraft {
        CardTypeDraft {
            id: self.id,
            fields: self
                .fields
                .into_iter()
                .map(|field| FieldDraft {
                    name: field.name,
                    field_type: field.field_type.into_draft(),
                    of: field.of,
                })
                .collect(),
            instance_state: self
                .instance_state
                .into_iter()
                .map(|state| InstanceStateDraft {
                    name: state.name,
                    state_type: state.state_type.into_draft(),
                    init: match state.init {
                        InitDto::Literal(value) => InitializerDraft::Literal(value),
                        InitDto::FromField(name) => InitializerDraft::FromField(name),
                    },
                })
                .collect(),
            effects: self.effects,
        }
    }
}

impl InputDto {
    fn into_draft(self) -> DeckInputDraft {
        DeckInputDraft {
            id: self.id,
            card_types: self.card_types,
            size: self.size,
            max_copies: self.max_copies,
            zone: self.zone,
            shares: self.shares.map(|shares| SharesDraft {
                field: shares.field,
                with: shares.with,
            }),
        }
    }
}

impl SetupStepDto {
    fn into_draft(self) -> SetupStepDraft {
        match self {
            Self::Shuffle(step) => SetupStepDraft::Shuffle {
                player: step.player,
                zone: step.zone,
            },
            Self::Redraw(step) => SetupStepDraft::Redraw {
                player: step.player,
                from: step.from,
                to: step.to,
            },
            Self::Draw(step) => SetupStepDraft::Draw {
                player: step.player,
                from: step.from,
                to: step.to,
                count: match step.count {
                    SetupCountDto::Fixed(count) => SetupCountDraft::Fixed(count),
                    SetupCountDto::Field(reference) => SetupCountDraft::Field(RefDraft(reference)),
                },
            },
            Self::SetState(step) => SetupStepDraft::SetPlayerState {
                player: step.player,
                state: step.state,
                value: step.value.0,
            },
            Self::AddState(step) => SetupStepDraft::AddPlayerState {
                player: step.player,
                state: step.state,
                amount: step.amount.into_draft(),
            },
        }
    }
}
