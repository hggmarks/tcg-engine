//! Acceptance tests for ticket [82] (#201, ADR-0101, ADR-0102) in the Leader Ruleset
//! (`rulesets/leader-ruleset/`): the types, attributes and colours of its cards, a deck that holds
//! only cards sharing a colour with its Leader, and effects that ask for a type, an attribute, a
//! colour or a card name.
//!
//! The scenes load the real ruleset with the real catalog plus test-only cards appended to its text
//! (`test_cards`), both seats playing a 50-card main deck (the ruleset text edited to allow 50
//! copies) under `oracle_brisel`, who is red and blue. A scene is arranged by applying Events to the
//! GameState, as an arrangement is not a transition and wakes no trigger. Turn 1, seat 0 acts, in
//! the Main Phase, with two active DON!! cards, the cost of the card that is played.

#[path = "common/leader_scene.rs"]
mod leader_scene;
#[path = "common/liveness.rs"]
mod liveness;

use leader_scene::{declared, p, Game};

use tcg_engine::card_catalog::{CardDefinition, CardEffect, CardId};
use tcg_engine::deck_list::{DeckErrorKind, DeckList};
use tcg_engine::declarative::{Action, Answer, CardInstanceId, DeclarativeRuleset, Viewer};
use tcg_engine::random::Seed;
use tcg_engine::ruleset::Observations;
use tcg_engine::ruleset_definition::{Effect, Expression, FieldName, FieldValue};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition, DeckLoadError};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const DECK_A: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-a.yaml");

/// The vanilla Characters only these tests need: id, name, colours, types, attributes.
const VANILLA: [(&str, &str, &str, &str, &str); 6] = [
    (
        "red_river",
        "Red River",
        "[red]",
        "[river_guild]",
        "[slash]",
    ),
    (
        "blue_forge",
        "Blue Forge",
        "[blue]",
        "[forge_guild]",
        "[strike]",
    ),
    (
        "duo_wild",
        "Duo Wild",
        "[red, blue]",
        "[wildkin, river_guild]",
        "[ranged, slash]",
    ),
    ("plain_red", "Plain Red", "[red]", "[wildkin]", "[special]"),
    // Holds `hound` and not `Hound`.
    (
        "bloodhound",
        "Bloodhound",
        "[red]",
        "[wildkin]",
        "[special]",
    ),
    // Holds `Ink Scholar` and is not named so.
    (
        "scholar_apprentice",
        "Ink Scholar Apprentice",
        "[blue]",
        "[archivist]",
        "[wisdom]",
    ),
];

/// How many of each card a main deck holds: 50 cards in all.
const DECK_COUNTS: [(&str, u32); 15] = [
    ("ferry_captain", 4),
    ("cinder_censor", 4),
    ("kennel_warden", 4),
    ("mirror_duelist", 4),
    ("prism_binder", 4),
    ("margin_clerk", 4),
    ("guild_steward", 4),
    ("spark_hound", 2),
    ("ink_scholar", 2),
    ("red_river", 3),
    ("blue_forge", 3),
    ("duo_wild", 3),
    ("plain_red", 5),
    ("bloodhound", 2),
    ("scholar_apprentice", 2),
];

/// The seven cards of the ticket.
const NEW_CARDS: [&str; 7] = [
    "ferry_captain",
    "cinder_censor",
    "kennel_warden",
    "mirror_duelist",
    "prism_binder",
    "margin_clerk",
    "guild_steward",
];

// ---- helpers

fn test_cards() -> String {
    VANILLA
        .iter()
        .map(|(id, name, colours, types, attributes)| {
            format!(
                "
  - id: {id}
    type: character
    fields: {{ name: \"{name}\", cost: 2, power: 5000, counter: 1000, blocker: false, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: {colours}, types: {types}, attributes: {attributes} }}"
            )
        })
        .collect()
}

fn ruleset_of(ruleset: &str, catalog: &str) -> DeclarativeRuleset {
    let definition = load_ruleset_definition(ruleset).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, catalog).expect("the catalog loads");
    DeclarativeRuleset::new(definition, catalog)
}

/// The real ruleset with the real catalog.
fn real() -> DeclarativeRuleset {
    ruleset_of(RULESET, CATALOG)
}

/// The real ruleset, whose main deck allows 50 copies, with the catalog and the test cards.
fn with_test_cards() -> DeclarativeRuleset {
    assert_eq!(
        RULESET.matches("size: 50, max_copies: 4").count(),
        1,
        "the main deck input is written once"
    );
    let text = RULESET.replacen("size: 50, max_copies: 4", "size: 50, max_copies: 50", 1);
    ruleset_of(&text, &format!("{CATALOG}{}", test_cards()))
}

/// The Deck List of `leader` with `main_deck` as its main deck.
fn deck_of(
    ruleset: &DeclarativeRuleset,
    leader: &str,
    main_deck: &[(&str, u32)],
) -> Result<DeckList, DeckLoadError> {
    let main_deck: String = main_deck
        .iter()
        .map(|(id, count)| format!("      - {{ card: {id}, count: {count} }}\n"))
        .collect();
    let yaml = format!(
        "inputs:
  - input: leader
    cards:
      - {{ card: {leader}, count: 1 }}
  - input: main_deck
    cards:
{main_deck}  - input: don_deck
    cards:
      - {{ card: don, count: 10 }}
"
    );
    load_deck_list(ruleset.definition(), ruleset.catalog(), &yaml)
}

/// The ruleset with the test cards, and a legal Deck List per seat.
fn fixture() -> (DeclarativeRuleset, Vec<DeckList>) {
    let ruleset = with_test_cards();
    let decks: Vec<DeckList> = (0..2)
        .map(|_| deck_of(&ruleset, "oracle_brisel", &DECK_COUNTS).expect("the test deck is legal"))
        .collect();
    liveness::assert_live(&ruleset, &decks);
    (ruleset, decks)
}

fn power_of(game: &Game<'_>, card: CardInstanceId) -> i64 {
    let observer = game
        .ruleset
        .observer(Viewer::Player(p(0)), &game.empty, &game.events)
        .expect("the Observer follows the Events");
    let observed = observer
        .observed_card(card)
        .unwrap_or_else(|| panic!("seat 0 sees {card:?}"));
    game.ruleset
        .derived_read(&observer, &game.state, observed, &FieldName::new("power"))
        .expect("the power is read")
}

fn powers(game: &Game<'_>, cards: &[CardInstanceId]) -> Vec<i64> {
    cards.iter().map(|card| power_of(game, *card)).collect()
}

/// The Answers of seat 0 for `candidates`, in ascending Card Instance Id, as they are listed.
fn answers(candidates: &[CardInstanceId]) -> Vec<Action> {
    let mut candidates = candidates.to_vec();
    candidates.sort();
    candidates
        .into_iter()
        .map(|card| Action::Answer {
            player: p(0),
            answer: Answer::Card(card),
        })
        .collect()
}

/// A scene of one [On Play]: `played` enters from the Hand of seat 0 with the Characters `own` and
/// `theirs` already in the Character areas. The flag of each says whether the effect reaches it.
struct OnPlay {
    played: &'static str,
    own: &'static [(&'static str, bool)],
    theirs: &'static [(&'static str, bool)],
    amount: i64,
}

/// The scene before the play: the cards in the Character areas, those the effect reaches, and
/// `played` in the Hand.
struct Arranged<'a> {
    game: Game<'a>,
    cards: Vec<CardInstanceId>,
    reached: Vec<CardInstanceId>,
    played: CardInstanceId,
}

fn arrange<'a>(
    ruleset: &'a DeclarativeRuleset,
    decks: &[DeckList],
    scene: &OnPlay,
    only_unreached: bool,
) -> Arranged<'a> {
    let creation = ruleset
        .create_game(decks, Seed(1))
        .expect("the decks create a game");
    let mut game = Game::arranged(ruleset, creation);
    let mut cards = Vec::new();
    let mut reached = Vec::new();
    for (seat, side) in [(0, scene.own), (1, scene.theirs)] {
        for (definition, is_reached) in side {
            if only_unreached && *is_reached {
                continue;
            }
            let card = game.bring(definition, seat, "character_area");
            cards.push(card);
            if *is_reached {
                reached.push(card);
            }
        }
    }
    let played = game.bring(scene.played, 0, "hand");
    game.add_don(0, 1);
    Arranged {
        game,
        cards,
        reached,
        played,
    }
}

/// The Card Choice of the [On Play] lists the cards the effect reaches and no other; the one chosen
/// has `amount` more power, until the end of the Turn. With only cards it does not reach, the card
/// is played, nothing is asked and no power changes.
fn assert_on_play_reaches(scene: &OnPlay) {
    let (ruleset, decks) = fixture();

    let arranged = arrange(&ruleset, &decks, scene, false);
    let mut game = arranged.game;
    let mut cards = arranged.cards;
    let before = powers(&game, &cards);
    game.act(declared(0, "play_character", &[arranged.played]));
    assert_eq!(game.legal(), answers(&arranged.reached), "{}", scene.played);
    cards.push(arranged.played);
    let mut before = before;
    before.push(power_of(&game, arranged.played));
    for chosen in &arranged.reached {
        let mut answered = game.clone();
        answered.act(Action::Answer {
            player: p(0),
            answer: Answer::Card(*chosen),
        });
        let expected: Vec<i64> = cards
            .iter()
            .zip(&before)
            .map(|(card, power)| {
                if card == chosen {
                    power + scene.amount
                } else {
                    *power
                }
            })
            .collect();
        assert_eq!(powers(&answered, &cards), expected, "{}", scene.played);
        answered.act(declared(0, "pass_turn", &[]));
        assert_eq!(powers(&answered, &cards), before, "the Turn is over");
    }

    let arranged = arrange(&ruleset, &decks, scene, true);
    let mut game = arranged.game;
    let before = powers(&game, &arranged.cards);
    game.act(declared(0, "play_character", &[arranged.played]));
    assert_eq!(game.state.pending_decision(), None, "{}", scene.played);
    assert!(
        game.zone(0, "character_area").contains(&arranged.played),
        "the card is played"
    );
    assert_eq!(
        game.value(arranged.played, "recently_played"),
        FieldValue::Bool(true)
    );
    assert_eq!(powers(&game, &arranged.cards), before);
}

// ---- one scene per effect of the ticket

#[test]
fn an_effect_that_names_a_type_reaches_the_cards_that_have_it_and_no_other() {
    let (ruleset, decks) = fixture();
    // `ferry_captain`: [Your Turn] your other Characters of type river_guild get +1000.
    let creation = ruleset
        .create_game(&decks, Seed(1))
        .expect("the decks create a game");
    let mut game = Game::arranged(&ruleset, creation);
    let river = game.bring("red_river", 0, "character_area");
    let duo = game.bring("duo_wild", 0, "character_area");
    let plain = game.bring("plain_red", 0, "character_area");
    let forge = game.bring("blue_forge", 0, "character_area");
    let theirs = game.bring("red_river", 1, "character_area");
    let cards = [river, duo, plain, forge, theirs];
    assert_eq!(powers(&game, &cards), [5000; 5]);

    let captain = game.bring("ferry_captain", 0, "character_area");
    let definition = ruleset
        .catalog()
        .card(&CardId::new("ferry_captain"))
        .expect("the catalog holds the card");
    assert!(
        enum_set(definition, "types").is_some_and(|types| types.contains(&"river_guild")),
        "the captain has the type it names"
    );
    let printed = definition.field(&FieldName::new("power")).cloned();
    assert_eq!(
        powers(&game, &cards),
        [6000, 6000, 5000, 5000, 5000],
        "the types of a card, among several, and only its owner's"
    );
    assert_eq!(
        Some(FieldValue::Int(power_of(&game, captain))),
        printed,
        "`other`: not the captain itself, which has the type"
    );

    // A given DON!! card is counted apart from `power`, and takes nothing from the bonus.
    game.give(0, river, 1);
    assert_eq!(game.value(river, "given_don_power"), FieldValue::Int(1000));
    assert_eq!(powers(&game, &cards), [6000, 6000, 5000, 5000, 5000]);

    game.act(declared(0, "pass_turn", &[]));
    assert_eq!(powers(&game, &cards), [5000; 5], "[Your Turn]");
}

#[test]
fn an_effect_that_names_a_colour_reaches_the_cards_that_have_it_and_no_other() {
    // `cinder_censor`: [On Play] a blue Character of the opponent gets -2000.
    assert_on_play_reaches(&OnPlay {
        played: "cinder_censor",
        own: &[("blue_forge", false)],
        theirs: &[
            ("blue_forge", true),
            ("duo_wild", true),
            ("red_river", false),
        ],
        amount: -2000,
    });
}

#[test]
fn an_effect_that_names_part_of_a_card_name_reaches_the_names_that_hold_it() {
    // `kennel_warden`: [On Play] one of your Characters with "Hound" in its name gets +2000.
    assert_on_play_reaches(&OnPlay {
        played: "kennel_warden",
        own: &[
            ("spark_hound", true),
            ("bloodhound", false),
            ("plain_red", false),
        ],
        theirs: &[("spark_hound", false)],
        amount: 2000,
    });
}

#[test]
fn an_effect_that_names_an_attribute_reaches_the_cards_that_have_it_and_no_other() {
    // `mirror_duelist`: [On Play] a Character of the opponent with the attribute slash gets -3000.
    assert_on_play_reaches(&OnPlay {
        played: "mirror_duelist",
        own: &[("red_river", false)],
        theirs: &[
            ("red_river", true),
            ("duo_wild", true),
            ("blue_forge", false),
        ],
        amount: -3000,
    });
}

#[test]
fn an_effect_that_asks_for_a_multicolour_card_reaches_the_cards_of_two_colours() {
    // `prism_binder`: [On Play] one of your multicolour Characters gets +2000.
    assert_on_play_reaches(&OnPlay {
        played: "prism_binder",
        own: &[
            ("duo_wild", true),
            ("red_river", false),
            ("blue_forge", false),
        ],
        theirs: &[("duo_wild", false)],
        amount: 2000,
    });
}

#[test]
fn an_effect_that_names_a_card_reaches_that_name_and_no_other() {
    // `margin_clerk`: [On Play] one of your [Ink Scholar] gets +2000.
    assert_on_play_reaches(&OnPlay {
        played: "margin_clerk",
        own: &[
            ("ink_scholar", true),
            ("scholar_apprentice", false),
            ("blue_forge", false),
        ],
        theirs: &[("ink_scholar", false)],
        amount: 2000,
    });
}

#[test]
fn an_effect_that_names_part_of_a_type_reaches_every_type_that_holds_it() {
    // `guild_steward`: [On Play] one of your Characters with a type including "guild" gets +1000.
    assert_on_play_reaches(&OnPlay {
        played: "guild_steward",
        own: &[
            ("red_river", true),
            ("blue_forge", true),
            ("duo_wild", true),
            ("plain_red", false),
        ],
        theirs: &[("red_river", false)],
        amount: 1000,
    });
}

// The `where` of a scope reads the carrying card's Player, not the reached card's: the carrier is the
// opponent's of the Turn player, whose Characters are the ones reached.
#[test]
fn a_where_that_reads_a_player_reads_the_carrying_cards_player() {
    let watch = "
  - id: night_watch
    type: character
    fields: { name: \"Night Watch\", cost: 2, power: 5000, counter: 1000, blocker: false, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red], types: [wildkin], attributes: [slash] }
    effects:
      - { while: true, scope: { zone: character_area, card_type: character, owner: opponent, where: { eq: [ { own_turn: {} }, false ] } }, modify: { field: power, amount: 1000 } }
";
    let text = RULESET.replacen("size: 50, max_copies: 4", "size: 50, max_copies: 50", 1);
    let ruleset = ruleset_of(&text, &format!("{CATALOG}{}{watch}", test_cards()));
    let counts: Vec<(&str, u32)> = DECK_COUNTS
        .iter()
        .map(|(id, count)| {
            let id = if *id == "ferry_captain" {
                "night_watch"
            } else {
                id
            };
            (id, *count)
        })
        .collect();
    let decks: Vec<DeckList> = (0..2)
        .map(|_| deck_of(&ruleset, "oracle_brisel", &counts).expect("the test deck is legal"))
        .collect();
    liveness::assert_live(&ruleset, &decks);

    let creation = ruleset
        .create_game(&decks, Seed(1))
        .expect("the decks create a game");
    let mut game = Game::arranged(&ruleset, creation);
    let mine = game.bring("red_river", 0, "character_area");
    let theirs = game.bring("red_river", 1, "character_area");
    assert_eq!(powers(&game, &[mine, theirs]), [5000, 5000]);

    // Seat 0's Turn is not the Turn of the carrier's Player, seat 1, though it is that of the Player
    // of the card reached.
    game.bring("night_watch", 1, "character_area");
    assert_eq!(powers(&game, &[mine, theirs]), [6000, 5000]);

    game.act(declared(0, "pass_turn", &[]));
    assert_eq!(powers(&game, &[mine, theirs]), [5000, 5000]);
}

// ---- the decks

/// The kind of the refusal of a Deck List.
fn refusal(deck: Result<DeckList, DeckLoadError>) -> DeckErrorKind {
    match deck {
        Err(DeckLoadError::Deck(error)) => error.kind,
        other => panic!("the Deck List is refused, not {other:?}"),
    }
}

fn no_shared_colour(card: &str, leader: &str) -> DeckErrorKind {
    DeckErrorKind::NoSharedValue {
        card: CardId::new(card),
        field: FieldName::new("colours"),
        with: CardId::new(leader),
    }
}

#[test]
fn a_sample_deck_with_a_card_of_another_colour_is_refused_by_name() {
    let ruleset = real();
    assert_eq!(DECK_A.matches("card: ferry_captain,").count(), 1);
    let text = DECK_A.replacen("card: ferry_captain,", "card: mirror_duelist,", 1);
    let Err(DeckLoadError::Deck(error)) =
        load_deck_list(ruleset.definition(), ruleset.catalog(), &text)
    else {
        panic!("the Deck List is refused");
    };
    assert_eq!(
        error.kind,
        no_shared_colour("mirror_duelist", "marshal_veyra")
    );
    assert!(
        error.to_string().contains("mirror_duelist"),
        "the message names the card: {error}"
    );
}

#[test]
fn a_multicolour_leader_allows_each_of_its_colours() {
    // Red, blue, and red and blue cards.
    let ruleset = with_test_cards();
    deck_of(&ruleset, "oracle_brisel", &DECK_COUNTS).expect("each colour of the Leader");
    // The first card, in file order, that has no colour of the Leader.
    assert_eq!(
        refusal(deck_of(&ruleset, "marshal_veyra", &DECK_COUNTS)),
        no_shared_colour("mirror_duelist", "marshal_veyra")
    );
    assert_eq!(
        refusal(deck_of(&ruleset, "keeper_odran", &DECK_COUNTS)),
        no_shared_colour("ferry_captain", "keeper_odran")
    );
}

#[test]
fn a_card_of_two_colours_is_legal_when_its_leader_has_one_of_them() {
    let ruleset = with_test_cards();
    for leader in ["marshal_veyra", "keeper_odran"] {
        deck_of(&ruleset, leader, &[("duo_wild", 50)]).expect("one colour in common");
    }
}

// ---- the catalog

fn enum_set<'a>(card: &'a CardDefinition, field: &str) -> Option<Vec<&'a str>> {
    card.enum_set(&FieldName::new(field))
        .map(|values| values.iter().map(|value| value.as_str()).collect())
}

#[test]
fn every_card_has_the_enum_sets_its_card_type_asks_for() {
    let ruleset = real();
    let mut most = [0; 3];
    for card in ruleset.catalog().cards() {
        let sets = ["colours", "types", "attributes"].map(|field| enum_set(card, field));
        let expected = match card.card_type().as_str() {
            "leader" | "character" => [true, true, true],
            "event_card" | "stage" => [true, true, false],
            "don" => [false, false, false],
            other => panic!("unknown Card Type {other}"),
        };
        assert_eq!(
            sets.each_ref().map(Option::is_some),
            expected,
            "{}",
            card.id().as_str()
        );
        for (most, set) in most.iter_mut().zip(&sets) {
            *most = (*most).max(set.as_ref().map_or(0, Vec::len));
        }
    }
    assert!(
        most.iter().all(|most| *most >= 2),
        "some card has several colours, some several types and some several attributes: {most:?}"
    );
}

/// The declared Enums, as (id, values).
fn enums(ruleset: &DeclarativeRuleset) -> Vec<(&str, Vec<&str>)> {
    ruleset
        .definition()
        .enums()
        .iter()
        .map(|declared| {
            (
                declared.id().as_str(),
                declared
                    .values()
                    .iter()
                    .map(|value| value.as_str())
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn the_colours_and_attributes_are_those_of_the_rules() {
    let ruleset = real();
    assert_eq!(
        enums(&ruleset),
        [
            (
                "colour",
                vec!["red", "green", "blue", "purple", "black", "yellow"]
            ),
            (
                "attribute",
                vec!["slash", "strike", "ranged", "special", "wisdom", "unknown"]
            ),
            (
                "card_trait",
                vec![
                    "river_guild",
                    "forge_guild",
                    "tidefolk",
                    "wildkin",
                    "stoneborn",
                    "skyborne",
                    "emberfolk",
                    "grovekin",
                    "archivist",
                    "wayfarer"
                ]
            ),
        ]
    );
    let sets: Vec<(&str, Vec<(&str, &str)>)> = ruleset
        .definition()
        .card_types()
        .iter()
        .map(|card_type| {
            (
                card_type.id().as_str(),
                card_type
                    .enum_sets()
                    .iter()
                    .map(|set| (set.name().as_str(), set.of().as_str()))
                    .collect(),
            )
        })
        .collect();
    let all = vec![
        ("colours", "colour"),
        ("types", "card_trait"),
        ("attributes", "attribute"),
    ];
    let no_attributes = all[..2].to_vec();
    assert_eq!(
        sets,
        [
            ("leader", all.clone()),
            ("character", all),
            ("don", vec![]),
            ("stage", no_attributes.clone()),
            ("event_card", no_attributes),
        ]
    );
}

#[test]
fn every_card_name_an_effect_asks_for_is_in_the_catalog() {
    let ruleset = real();
    let names: Vec<&str> = ruleset
        .catalog()
        .cards()
        .iter()
        .filter_map(|card| match card.field(&FieldName::new("name")) {
            Some(FieldValue::Text(name)) => Some(name.as_str()),
            _ => None,
        })
        .collect();
    // Each condition on a name is written `{ ref: <card>.name }, "<text>"`.
    let asked: Vec<(bool, &str)> = CATALOG
        .lines()
        .filter_map(|line| {
            let (before, after) = line.split_once(".name }, \"")?;
            let (text, _) = after.split_once('"')?;
            Some((before.contains("contains_text"), text))
        })
        .collect();
    assert_eq!(asked, [(true, "Hound"), (false, "Ink Scholar")]);
    for (part, text) in asked {
        assert!(
            names.iter().any(|name| if part {
                name.contains(text)
            } else {
                *name == text
            }),
            "no card is named `{text}`"
        );
    }
}

#[test]
fn an_effect_that_names_part_of_a_type_lists_every_type_that_contains_it() {
    let ruleset = real();
    let card = ruleset
        .catalog()
        .card(&CardId::new("guild_steward"))
        .expect("the catalog holds the card");
    let [CardEffect::Triggered(effect)] = card.effects() else {
        panic!("one triggered effect: {:?}", card.effects());
    };
    let listed: Vec<&str> = effect
        .body()
        .iter()
        .find_map(|effect| match effect {
            Effect::ChooseCard { param, .. } => match param.alternatives() {
                [alternative] => match alternative.condition() {
                    Some(Expression::HasAny { values, .. }) => {
                        Some(values.iter().map(|value| value.as_str()).collect())
                    }
                    other => panic!("a `has_any`: {other:?}"),
                },
                other => panic!("one alternative: {other:?}"),
            },
            _ => None,
        })
        .expect("the effect asks for a card");
    let declared = enums(&ruleset);
    let (_, types) = declared
        .iter()
        .find(|(id, _)| *id == "card_trait")
        .expect("the types are an Enum");
    let holding: Vec<&str> = types
        .iter()
        .copied()
        .filter(|value| value.contains("guild"))
        .collect();
    assert!(holding.len() >= 2, "two types hold `guild`");
    assert_eq!(listed, holding);
}

#[test]
fn the_cards_of_the_ticket_are_in_the_sample_decks() {
    let ruleset = real();
    let decks = [
        DECK_A,
        include_str!("../../../rulesets/leader-ruleset/decks/deck-b.yaml"),
    ];
    for id in NEW_CARDS {
        assert!(
            ruleset.catalog().card(&CardId::new(id)).is_some(),
            "{id} is in the catalog"
        );
        assert!(
            decks
                .iter()
                .any(|deck| deck.contains(&format!("card: {id},"))),
            "{id} is in a sample deck"
        );
    }
}
