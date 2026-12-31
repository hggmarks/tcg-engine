//! Acceptance tests for ticket [73] (#192, ADR-0084) in the Leader Ruleset
//! (`rulesets/leader-ruleset/`): the Character limit and Stage cards. A Player with 5 Characters
//! plays another only by trashing one of their own in the same Action (`replace_character`), which is
//! no K.O. A Stage is played from the Hand for its cost into the Stage area, which holds 1: another
//! one trashes the one there (`replace_stage`). A Stage's effects act from the Stage area, and a
//! Stage neither fights nor takes a DON!! card.
//!
//! The tests load the real ruleset with the real catalog and the v12 sample decks, kept as fixtures
//! (ADR-0098). A scene is arranged by
//! applying Events to the GameState, as an arrangement is not a transition and wakes no trigger: the
//! hands are put back in the deck, both Players' first Turns are over, and each test brings the cards
//! it needs into the zones it needs. Turn 1, seat 0 acts, in the Main Phase, with one active DON!!
//! card. Seat 0 plays deck A and seat 1 deck B.
//!
//! The Event Traces are asserted whole, as literals read off the rules of the ticket.

#[path = "common/leader_scene.rs"]
mod leader_scene;
#[path = "common/leader_uses.rs"]
mod leader_uses;
#[path = "common/liveness.rs"]
mod liveness;

use leader_scene::{counted, declared, moved, p, set, zone, Game};
use leader_uses::{activate, play};

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{Action, CardInstanceId, DeclarativeRuleset, Rejection, Viewer};
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Observations, Ruleset};
use tcg_engine::ruleset_definition::{CardTypeId, FieldName, FieldValue, ParamName};
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const DECK_A: &str = include_str!("fixtures/leader-deck-a-v12.yaml");
const DECK_B: &str = include_str!("fixtures/leader-deck-b-v12.yaml");

// ---- helpers

/// The real Leader Ruleset with its two sample decks.
fn real() -> (DeclarativeRuleset, Vec<DeckList>) {
    let definition = load_ruleset_definition(RULESET).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<DeckList> = [DECK_A, DECK_B]
        .iter()
        .map(|yaml| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                .expect("the sample deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    (ruleset, decks)
}

/// The scene over a new Game of `decks`.
fn new_game<'a>(ruleset: &'a DeclarativeRuleset, decks: &[DeckList]) -> Game<'a> {
    let creation = ruleset
        .create_game(decks, Seed(1))
        .expect("the decks create a game");
    Game::arranged(ruleset, creation)
}

fn replace_character(card: CardInstanceId, trashed: CardInstanceId) -> Action {
    declared(0, "replace_character", &[card, trashed])
}

fn play_stage(card: CardInstanceId) -> Action {
    declared(0, "play_stage", &[card])
}

fn replace_stage(card: CardInstanceId, replaced: CardInstanceId) -> Action {
    declared(0, "replace_stage", &[card, replaced])
}

fn pass_turn(seat: u32) -> Action {
    declared(seat, "pass_turn", &[])
}

fn attack(attacker: CardInstanceId, target: CardInstanceId) -> Action {
    declared(0, "attack", &[attacker, target])
}

fn where_not_met(param: &str, card: CardInstanceId) -> Rejection {
    Rejection::WhereConditionNotMet {
        param: ParamName::new(param),
        card,
    }
}

fn no_alternative(param: &str, card: CardInstanceId) -> Rejection {
    Rejection::NoAlternativeMatched {
        param: ParamName::new(param),
        card,
    }
}

fn not_in_zone(param: &str, card: CardInstanceId, id: &str) -> Rejection {
    Rejection::CardNotInZone {
        param: ParamName::new(param),
        card,
        zone: zone(id),
    }
}

fn too_few_don(required: u64, available: u64) -> Rejection {
    Rejection::NotEnoughUntappedCards {
        zone: zone("cost_area"),
        required,
        available,
    }
}

fn rested(value: bool) -> FieldValue {
    FieldValue::Bool(value)
}

impl Game<'_> {
    /// Asserts that `action` is refused with `rejection` and leaves the GameState as it was. A
    /// refused Action has no transition, so no Events.
    fn assert_refused(&self, action: &Action, rejection: Rejection) {
        let before = self.state.clone();
        assert_eq!(
            self.ruleset.transition(&self.state, action),
            Err(rejection),
            "{action:?}"
        );
        assert_eq!(self.state, before, "{action:?} changes nothing");
    }

    /// The Legal Actions that are the declared action `id`.
    fn listed(&self, id: &str) -> Vec<Action> {
        self.legal()
            .into_iter()
            .filter(
                |action| matches!(action, Action::Declared { action, .. } if action.as_str() == id),
            )
            .collect()
    }

    /// The derived `power` of `card` as seat 0 reads it (ADR-0024).
    fn power(&self, card: CardInstanceId) -> i64 {
        let observer = self
            .ruleset
            .observer(Viewer::Player(p(0)), &self.empty, &self.events)
            .expect("the Observer follows the Events");
        let observed = observer
            .observed_card(card)
            .unwrap_or_else(|| panic!("seat 0 sees {card:?}"));
        self.ruleset
            .derived_read(&observer, &self.state, observed, &FieldName::new("power"))
            .expect("the power is read")
    }

    /// Brings one Character of seat 0 of each of `definitions` into the Character area.
    fn fill(&mut self, definitions: &[&str]) -> Vec<CardInstanceId> {
        definitions
            .iter()
            .map(|definition| self.bring(definition, 0, "character_area"))
            .collect()
    }
}

/// Four Characters of deck A with no ability.
const FOUR: [&str; 4] = ["pebble_imp", "pebble_imp", "quartz_golem", "quartz_golem"];

/// Five Characters of deck A with no ability that the scene wakes.
const FIVE: [&str; 5] = [
    "pebble_imp",
    "pebble_imp",
    "quartz_golem",
    "quartz_golem",
    "tinker_mole",
];

// ---- the Character limit

#[test]
fn a_sixth_character_is_played_only_by_trashing_one_of_the_players_own() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let theirs = game.bring("pebble_imp", 1, "character_area");
    let mut own = game.fill(&FOUR);
    let first = game.bring("spark_hound", 0, "hand");
    let second = game.bring("spark_hound", 0, "hand");
    let dear = game.bring("storm_maw", 0, "hand");

    // With 4 Characters no trash is asked.
    let legal = game.legal();
    assert!(legal.contains(&play(first)) && legal.contains(&play(second)));
    assert_eq!(game.listed("replace_character"), []);
    game.assert_refused(
        &replace_character(first, own[0]),
        where_not_met("card", first),
    );

    // With 5, a Character is played only by trashing one of the Player's own.
    own.push(game.bring("tinker_mole", 0, "character_area"));
    assert_eq!(game.listed("play_character"), []);
    let mut hand = [first, second];
    hand.sort();
    let mut area = own.clone();
    area.sort();
    let every_replacement: Vec<Action> = hand
        .iter()
        .flat_map(|&card| {
            area.iter()
                .map(move |&trashed| replace_character(card, trashed))
        })
        .collect();
    assert_eq!(game.listed("replace_character"), every_replacement);
    game.assert_refused(&play(first), where_not_met("card", first));
    game.assert_refused(
        &replace_character(first, theirs),
        Rejection::NotCardOwner {
            param: ParamName::new("trashed"),
            card: theirs,
            owner: p(1),
        },
    );
    game.assert_refused(&replace_character(dear, own[0]), too_few_don(6, 1));

    let trashed = own[2];
    game.act(replace_character(first, trashed));
    let after = game.zone(0, "character_area");
    assert_eq!(after.len(), 5);
    assert!(after.contains(&first) && !after.contains(&trashed));
    assert_eq!(game.top(0, "trash"), trashed);
    assert_eq!(game.zone(1, "character_area"), vec![theirs]);
}

#[test]
fn a_character_trashed_for_the_limit_returns_its_given_don_rested_and_is_not_ko_d() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    game.fill(&FOUR);
    let beetle = game.bring("grave_beetle", 0, "character_area");
    let given = game.give(0, beetle, 2);
    game.use_up(beetle);
    game.arrange(vec![set(beetle, "knocked_out", true)]);
    let finch = game.bring("herald_finch", 0, "hand");
    let hound = game.bring("spark_hound", 0, "hand");
    let paid = game.top(0, "cost_area");
    let don_deck = game.zone(0, "don_deck");

    // The DON!! cards that come back are rested, so they pay nothing of this play.
    game.assert_refused(&replace_character(finch, beetle), too_few_don(2, 1));

    assert_eq!(
        game.act(replace_character(hound, beetle)),
        vec![
            set(paid, "tapped", true),
            moved(given[1], 0, "given_don", "cost_area"),
            moved(given[0], 0, "given_don", "cost_area"),
            counted(beetle, "given_don_count", 0),
            counted(beetle, "given_don_power", 0),
            set(beetle, "tapped", false),
            set(beetle, "recently_played", false),
            set(beetle, "ability_used", false),
            set(beetle, "knocked_out", false),
            moved(beetle, 0, "character_area", "trash"),
            moved(hound, 0, "hand", "character_area"),
            set(hound, "recently_played", true),
        ],
        "no K.O.: the [On K.O.] of the beetle moves no DON!! card"
    );
    for card in given {
        assert!(game.zone(0, "cost_area").contains(&card));
        assert_eq!(game.value(card, "tapped"), rested(true));
    }
    assert_eq!(game.zone(0, "don_deck"), don_deck);
    game.assert_new_card(beetle, false, "trashed for the Character limit");
}

#[test]
fn a_character_that_replaces_another_wakes_its_on_play_ability() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let own = game.fill(&FIVE);
    let finch = game.bring("herald_finch", 0, "hand");
    game.add_don(0, 1);
    let don = game.zone(0, "cost_area");
    let drawn = game.top(0, "deck");

    assert_eq!(
        game.act(replace_character(finch, own[0])),
        vec![
            set(don[0], "tapped", true),
            set(don[1], "tapped", true),
            moved(own[0], 0, "character_area", "trash"),
            moved(finch, 0, "hand", "character_area"),
            set(finch, "recently_played", true),
            moved(drawn, 0, "deck", "hand"),
        ]
    );
    assert_eq!(game.value(finch, "recently_played"), rested(true));
}

// ---- Stage cards

#[test]
fn a_stage_is_played_for_its_cost_and_stays_in_the_stage_area() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let hall = game.bring("banner_hall", 0, "hand");
    game.assert_refused(&play_stage(hall), too_few_don(2, 1));
    assert_eq!(game.listed("play_stage"), []);

    game.add_don(0, 2);
    let don = game.zone(0, "cost_area");
    assert_eq!(game.listed("play_stage"), [play_stage(hall)]);
    assert_eq!(game.listed("replace_stage"), []);
    assert_eq!(
        game.act(play_stage(hall)),
        vec![
            set(don[0], "tapped", true),
            set(don[1], "tapped", true),
            moved(hall, 0, "hand", "stage_area"),
        ]
    );
    assert_eq!(game.zone(0, "stage_area"), vec![hall]);
    assert_eq!(
        game.value(hall, "tapped"),
        rested(false),
        "it enters active"
    );
    assert_eq!(game.value(don[2], "tapped"), rested(false));

    // Seat 0's Turn ends, seat 1 takes a Turn, and seat 0 takes their next one.
    for seat in [0, 1, 0] {
        game.act(pass_turn(seat));
        assert_eq!(game.zone(0, "stage_area"), vec![hall]);
    }
}

#[test]
fn a_continuous_effect_of_a_stage_acts_from_the_stage_area() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let imp = game.bring("pebble_imp", 0, "character_area");
    let leader = game.top(0, "leader_area");
    let their_imp = game.bring("pebble_imp", 1, "character_area");
    let hound = game.bring("spark_hound", 1, "character_area");
    game.arrange(vec![set(hound, "tapped", true)]);

    let hall = game.bring("banner_hall", 0, "hand");
    assert_eq!(game.power(imp), 1000, "the Stage is in the Hand");
    game.arrange(vec![moved(hall, 0, "hand", "trash")]);
    assert_eq!(game.power(imp), 1000, "the Stage is in the trash");
    game.arrange(vec![moved(hall, 0, "trash", "hand")]);
    let without = game.clone();

    game.add_don(0, 1);
    game.act(play_stage(hall));
    assert_eq!(game.power(imp), 2000);
    assert_eq!(game.power(leader), 5000, "a Leader is no Character");
    assert_eq!(game.power(their_imp), 1000);
    assert_eq!(game.power(hound), 2000);

    // The bonus decides an attack that would lose without it: the imp ties with the hound.
    for (mut branch, wins) in [(game.clone(), true), (without, false)] {
        branch.act(attack(imp, hound));
        branch.act(Action::Pass { player: p(1) });
        assert_eq!(branch.zone(1, "trash").contains(&hound), wins);
    }

    game.act(pass_turn(0));
    assert_eq!(game.power(imp), 1000, "not in the opponent's Turn");
    game.act(pass_turn(1));
    assert_eq!(game.power(imp), 2000);
}

#[test]
fn an_activated_ability_of_a_stage_rests_it_until_the_refresh_phase() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let tower = game.bring("archive_tower", 0, "hand");
    // With the 1 of Turn 1: 1 to play it, 1 for the ability and 1 that stays active.
    game.add_don(0, 2);
    game.act(play_stage(tower));
    let don = game.zone(0, "cost_area");
    let drawn = game.top(0, "deck");
    assert!(game.legal().contains(&activate(tower)));

    assert_eq!(
        game.act(activate(tower)),
        vec![
            set(tower, "tapped", true),
            set(don[1], "tapped", true),
            moved(drawn, 0, "deck", "hand"),
        ]
    );
    game.assert_refused(
        &activate(tower),
        Rejection::CardAlreadyTapped { card: tower },
    );
    assert!(!game.legal().contains(&activate(tower)));

    game.act(pass_turn(0));
    assert_eq!(game.value(tower, "tapped"), rested(true));
    let events = game.act(pass_turn(1));
    assert!(
        events.contains(&set(tower, "tapped", false)),
        "its owner's Refresh Phase sets it active: {events:?}"
    );
    assert!(game.legal().contains(&activate(tower)));
    let events = game.act(activate(tower));
    assert_eq!(events.first(), Some(&set(tower, "tapped", true)));
}

#[test]
fn a_second_stage_replaces_the_first() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let imp = game.bring("pebble_imp", 0, "character_area");
    let hall = game.bring("banner_hall", 0, "hand");
    let tower = game.bring("archive_tower", 0, "hand");
    assert_eq!(game.listed("replace_stage"), []);

    // With the 1 of Turn 1: 2 for the hall and 1 for the tower.
    game.add_don(0, 2);
    game.act(play_stage(hall));
    game.arrange(vec![set(hall, "tapped", true)]);
    assert_eq!(game.power(imp), 2000);
    assert_eq!(game.listed("play_stage"), []);
    game.assert_refused(&play_stage(tower), where_not_met("card", tower));
    assert_eq!(game.listed("replace_stage"), [replace_stage(tower, hall)]);
    let don = game.zone(0, "cost_area");

    assert_eq!(
        game.act(replace_stage(tower, hall)),
        vec![
            set(don[2], "tapped", true),
            set(hall, "tapped", false),
            moved(hall, 0, "stage_area", "trash"),
            moved(tower, 0, "hand", "stage_area"),
        ]
    );
    assert_eq!(game.zone(0, "stage_area"), vec![tower]);
    assert_eq!(game.value(tower, "tapped"), rested(false));
    assert_eq!(game.top(0, "trash"), hall);
    game.assert_new_card(hall, false, "a replaced Stage");
    assert_eq!(game.power(imp), 1000, "the old one's effect is gone");
}

#[test]
fn a_stage_cannot_attack_block_be_attacked_counter_or_be_given_a_don_card() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let hall = game.bring("banner_hall", 0, "stage_area");
    let imp = game.bring("pebble_imp", 0, "character_area");
    let theirs = game.bring("banner_hall", 1, "stage_area");
    let golem = game.bring("quartz_golem", 1, "character_area");
    let held = game.bring("archive_tower", 1, "hand");
    let their_leader = game.top(1, "leader_area");
    let don = game.top(0, "cost_area");

    // It cannot attack.
    game.assert_refused(
        &attack(hall, their_leader),
        no_alternative("attacker", hall),
    );

    // It cannot be attacked, rested or active.
    for value in [false, true] {
        game.arrange(vec![set(theirs, "tapped", value)]);
        game.assert_refused(&attack(imp, theirs), no_alternative("target", theirs));
        assert!(!game.listed("attack").contains(&attack(imp, theirs)));
        assert!(!game.listed("attack").contains(&attack(hall, their_leader)));
    }

    // It cannot be given a DON!! card.
    let give = declared(0, "give_don", &[don, hall]);
    game.assert_refused(&give, no_alternative("host", hall));
    assert!(!game.listed("give_don").contains(&give));

    // It cannot block, rested or active, and cannot counter, from the Stage area or the Hand.
    game.act(attack(imp, their_leader));
    for value in [false, true] {
        game.arrange(vec![set(theirs, "tapped", value)]);
        game.assert_refused(
            &declared(1, "block", &[theirs]),
            not_in_zone("blocker", theirs, "character_area"),
        );
        assert_eq!(game.listed("block"), [declared(1, "block", &[golem])]);
    }
    game.assert_refused(
        &declared(1, "counter", &[held, golem]),
        Rejection::WrongCardType {
            param: ParamName::new("card"),
            card: held,
            expected: CardTypeId::new("character"),
            found: CardTypeId::new("stage"),
        },
    );
    game.assert_refused(
        &declared(1, "counter", &[theirs, golem]),
        not_in_zone("card", theirs, "hand"),
    );
    assert_eq!(game.listed("counter"), []);
}
