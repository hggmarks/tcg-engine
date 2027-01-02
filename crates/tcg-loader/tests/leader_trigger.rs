//! Acceptance tests for ticket [77] (#196, ADR-0090, ADR-0091) in the Leader Ruleset
//! (`rulesets/leader-ruleset/`): [Trigger]. Each damage that moves a Life card puts it in its owner's
//! Damage Area and asks the owner with a Card Choice: their Leader to take the card to the Hand, or,
//! for a card with [Trigger], the card to use it. A used [Trigger] shows the card in the Trigger
//! Area, runs its Named Card Effect `trigger` and puts it in the trash, unless the effect moved it.
//! With [Double Attack] the first card is settled before the second one moves; with [Banish] nothing
//! is asked. The effects the damage wakes wait until all of it is resolved.
//!
//! The Characters with [Trigger]: `tide_herald` ([On Play] draw 1; [Trigger] play this card) and
//! `reef_lancer` ([Trigger] K.O. an opponent's Character of 4000 power or less). The Event cards:
//! `scouts_ledger` ([Trigger] use this card's [Main]) and `shield_hymn` ([Trigger] use this card's
//! [Counter]).
//!
//! The tests load the real ruleset with the real catalog and the v12 sample decks, kept as fixtures
//! (ADR-0098). A scene is arranged by
//! applying Events to the GameState, as an arrangement is not a transition and wakes no trigger.
//! Turn 1, seat 0 acts and attacks with a Character of deck A; seat 1 plays deck B and its Life area
//! holds exactly the cards a test names, top first. Both hands are empty.
//!
//! The Event Traces are asserted whole, as literals read off the rules of the ticket. A trace that
//! ends at a Card Choice has its last Event, `DecisionPending`, asserted by its decider and kind.

#[path = "common/leader_scene.rs"]
mod leader_scene;
#[path = "common/leader_uses.rs"]
mod leader_uses;
#[path = "common/liveness.rs"]
mod liveness;

use leader_scene::{counted, declared, moved, p, set, zone, Game};
use leader_uses::{activate, play};

use tcg_engine::card_catalog::{CardCatalog, CardEffect, CardId};
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, ActiveChange, Answer, CardInstanceId, DecisionKind, DeclarativeRuleset, Event,
    LastingEffect, Loss, LossReason, ObservedEvent, Rejection, StackItem, StackSource, Viewer,
};
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, DurationId, FieldName, FieldValue, MomentId, ParamName, PlayerStateId, WinConditionId,
};
use tcg_engine::turn::TurnNumber;
use tcg_loader::{
    load_card_catalog, load_deck_list, load_ruleset_definition, parse_card_catalog_draft,
};
use tcg_wire::write_observed_step;

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const DECK_A: &str = include_str!("fixtures/leader-deck-a-v12.yaml");
const DECK_B: &str = include_str!("fixtures/leader-deck-b-v12.yaml");

// ---- helpers

fn decks_of(ruleset: &DeclarativeRuleset) -> Vec<DeckList> {
    let decks: Vec<DeckList> = [DECK_A, DECK_B]
        .iter()
        .map(|yaml| {
            load_deck_list(ruleset.definition(), ruleset.catalog(), yaml)
                .expect("the sample deck is legal")
        })
        .collect();
    liveness::assert_live(ruleset, &decks);
    decks
}

/// The real Leader Ruleset with the real catalog and the sample decks.
fn real() -> (DeclarativeRuleset, Vec<DeckList>) {
    let definition = load_ruleset_definition(RULESET).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, CATALOG).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks = decks_of(&ruleset);
    (ruleset, decks)
}

/// The same with a catalog in which the card `id` has no [Trigger]: its field `trigger` is false and
/// it has no Named Card Effect. Nothing else differs.
fn without_the_trigger_of(id: &str) -> (DeclarativeRuleset, Vec<DeckList>) {
    let definition = load_ruleset_definition(RULESET).expect("the Leader Ruleset loads");
    let mut draft = parse_card_catalog_draft(CATALOG).expect("the catalog parses");
    let card = draft
        .cards
        .iter_mut()
        .find(|card| card.id == id)
        .expect("the catalog holds the card");
    let field = card
        .fields
        .iter_mut()
        .find(|(name, _)| name == "trigger")
        .expect("the card states whether it has a [Trigger]");
    assert_eq!(
        field.1,
        FieldValue::Bool(true).into(),
        "{id} has a [Trigger]"
    );
    field.1 = FieldValue::Bool(false).into();
    let effects = card.effects.len();
    card.effects.retain(|effect| {
        effect.on.is_some() || effect.while_condition.is_some() || effect.activated.is_some()
    });
    assert_eq!(
        card.effects.len(),
        effects - 1,
        "one Named Card Effect goes"
    );
    let catalog = CardCatalog::validate(&definition, draft).expect("the catalog is valid");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks = decks_of(&ruleset);
    (ruleset, decks)
}

fn new_game<'a>(ruleset: &'a DeclarativeRuleset, decks: &[DeckList]) -> Game<'a> {
    let creation = ruleset
        .create_game(decks, Seed(1))
        .expect("the decks create a game");
    Game::arranged(ruleset, creation)
}

/// Makes seat 1's Life area hold exactly the cards of `top_first`, and returns them in that order.
fn life(game: &mut Game, top_first: &[&str]) -> Vec<CardInstanceId> {
    for card in game.zone(1, "life_area") {
        game.arrange(vec![moved(card, 1, "life_area", "deck")]);
    }
    let mut cards: Vec<CardInstanceId> = top_first
        .iter()
        .rev()
        .map(|definition| game.bring(definition, 1, "life_area"))
        .collect();
    cards.reverse();
    cards
}

fn leader(game: &Game, seat: u32) -> CardInstanceId {
    game.top(seat, "leader_area")
}

fn pass(seat: u32) -> Action {
    Action::Pass { player: p(seat) }
}

fn answer(seat: u32, card: CardInstanceId) -> Action {
    Action::Answer {
        player: p(seat),
        answer: Answer::Card(card),
    }
}

fn answered(card: CardInstanceId) -> Event {
    Event::DecisionAnswered {
        player: p(1),
        answer: Answer::Card(card),
    }
}

/// The Answers of seat 1 for `candidates`, in ascending Card Instance Id, as they are listed.
fn answers(candidates: &[CardInstanceId]) -> Vec<Action> {
    let mut candidates = candidates.to_vec();
    candidates.sort();
    candidates.into_iter().map(|card| answer(1, card)).collect()
}

/// Seat 0 attacks seat 1's Leader with `attacker`.
fn declare_attack(game: &mut Game, attacker: CardInstanceId) {
    let target = leader(game, 1);
    game.act(declared(0, "attack", &[attacker, target]));
}

/// Seat 0 attacks seat 1's Leader with `attacker` and seat 1 passes: the Events of the Pass.
fn hit(game: &mut Game, attacker: CardInstanceId) -> Vec<Event> {
    declare_attack(game, attacker);
    game.act(pass(1))
}

/// The resolution of `attacker`'s attack on seat 1's Leader.
fn resolved(game: &Game, attacker: CardInstanceId) -> Event {
    let bound = |param: &str, card, area: &str| tcg_engine::declarative::BoundCard {
        param: ParamName::new(param),
        card,
        zone: zone(area),
        left: false,
    };
    Event::ItemResolved {
        item: StackItem {
            controller: p(0),
            source: StackSource::Action(ActionId::new("attack")),
            bound: vec![
                bound("attacker", attacker, "character_area"),
                bound("target", leader(game, 1), "leader_area"),
            ],
        },
    }
}

/// A damage: the Life card `card` moves to the Damage Area.
fn damaged(card: CardInstanceId) -> Event {
    moved(card, 1, "life_area", "damage_area")
}

/// The owner takes `card` to the Hand.
fn taken(card: CardInstanceId) -> Event {
    moved(card, 1, "damage_area", "hand")
}

/// The owner uses the [Trigger] of `card`, which is shown.
fn revealed(card: CardInstanceId) -> Event {
    moved(card, 1, "damage_area", "trigger_area")
}

fn spent(card: CardInstanceId) -> Event {
    moved(card, 1, "trigger_area", "trash")
}

fn drew(card: CardInstanceId) -> Event {
    moved(card, 1, "deck", "hand")
}

/// The last Events of an attack: seat 0 is attacking no more.
fn battle_over() -> Event {
    Event::PlayerStateChanged {
        player: p(0),
        state: PlayerStateId::new("attacking"),
        value: FieldValue::Bool(false),
    }
}

fn lasting(card: CardInstanceId, controller: u32, duration: &str, amount: i64) -> LastingEffect {
    LastingEffect {
        card,
        controller: p(controller),
        duration: DurationId::new(duration),
        change: ActiveChange::Modify {
            field: FieldName::new("power"),
            amount,
        },
        turn: TurnNumber::new(1).expect("a Turn Number is at least 1"),
    }
}

/// Asserts that `events` are `before` and then the pause at a Card Choice of seat 1.
fn assert_asks(events: &[Event], before: &[Event]) {
    let (last, rest) = events.split_last().expect("the transition has Events");
    assert_eq!(rest, before);
    assert!(
        matches!(
            last,
            Event::DecisionPending { decider, kind: DecisionKind::Card, .. } if *decider == p(1)
        ),
        "the Card Choice of seat 1 is pending: {last:?}"
    );
}

/// Asserts that both Damage Areas and both Trigger Areas are empty, as whenever no decision is
/// pending.
fn assert_nothing_set_aside(game: &Game) {
    assert!(game.state.pending_decision().is_none());
    for seat in 0..2 {
        for area in ["damage_area", "trigger_area"] {
            assert_eq!(game.zone(seat, area), [], "seat {seat}'s `{area}`");
        }
    }
}

/// The Event of the `battle_end` Moment of an attack of `seat`'s Player (ADR-0096).
fn battle_end_reached(seat: u32) -> Event {
    Event::MomentReached {
        player: p(seat),
        moment: MomentId::new("battle_end"),
    }
}

fn attacking<'a>(game: &'a Game) -> Option<&'a FieldValue> {
    game.state
        .player_state_value(p(0), &PlayerStateId::new("attacking"))
}

/// Asserts that `action` is refused with `rejection` and leaves the GameState as it was. A refused
/// Action has no transition, so no Events.
fn assert_refused(game: &Game, action: &Action, rejection: Rejection) {
    let before = game.state.clone();
    assert_eq!(
        game.ruleset.transition(&game.state, action),
        Err(rejection),
        "{action:?}"
    );
    assert_eq!(game.state, before, "{action:?} changes nothing");
}

/// What seat 0 observes of the transition of `action`, which is taken.
fn seen_by_the_opponent(game: &mut Game, action: Action) -> Vec<ObservedEvent> {
    let mut observer = game
        .ruleset
        .observer(Viewer::Player(p(0)), &game.empty, &game.events)
        .expect("the Observer follows the Events");
    let transition = game
        .ruleset
        .transition(&game.state, &action)
        .expect("the Action is accepted");
    let followed = game
        .ruleset
        .follow_transition(&mut observer, &game.state, &action, &transition)
        .expect("the transition is followed");
    game.act(action);
    followed.events
}

/// Takes `action` and returns, for each seat, its Observed Step document of the transition.
fn documents(game: &mut Game, action: Action) -> [String; 2] {
    let transition = game
        .ruleset
        .transition(&game.state, &action)
        .expect("the Action is accepted");
    let written = [0, 1].map(|seat| {
        let mut observer = game
            .ruleset
            .observer(Viewer::Player(p(seat)), &game.empty, &game.events)
            .expect("the Observer follows the Events");
        let followed = game
            .ruleset
            .follow_transition(&mut observer, &game.state, &action, &transition)
            .expect("the transition is followed");
        let step = game
            .ruleset
            .observed_step(
                &observer,
                &transition.state,
                followed.events,
                Some(followed.action),
                followed.state,
            )
            .expect("the Observed Step");
        write_observed_step(&step)
    });
    game.act(action);
    written
}

// ---- the question

#[test]
fn each_hit_that_moves_a_life_card_asks_its_owner() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["tinker_mole", "tide_herald", "quartz_golem"]);
    let attackers = [
        game.bring("harbor_crane", 0, "character_area"),
        game.bring("pyre_keeper", 0, "character_area"),
    ];
    let own = leader(&game, 1);

    // Without [Trigger] and then with it.
    for (attacker, card) in attackers.into_iter().zip(cards.clone()) {
        let resolution = resolved(&game, attacker);
        let events = hit(&mut game, attacker);
        assert_asks(&events, &[resolution, damaged(card)]);
        let pending = game.state.pending_decision().expect("the owner is asked");
        assert_eq!(
            (pending.decider(), pending.kind()),
            (p(1), DecisionKind::Card)
        );
        assert_eq!(game.zone(1, "damage_area"), [card]);
        assert_eq!(
            game.act(answer(1, own)),
            [
                answered(own),
                taken(card),
                battle_end_reached(0),
                battle_over()
            ]
        );
        assert_nothing_set_aside(&game);
    }
    assert_eq!(game.zone(1, "hand"), cards[..2]);
    assert_eq!(game.zone(1, "life_area"), cards[2..]);
}

#[test]
fn a_life_card_without_trigger_has_one_answer_the_owners_leader() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["tinker_mole", "tide_herald", "vanishing_act"]);
    let attacker = game.bring("harbor_crane", 0, "character_area");
    let other = game.bring("pyre_keeper", 0, "character_area");
    let third = game.bring("harbor_crane", 0, "character_area");
    let mole = game.bring("tinker_mole", 0, "character_area");
    let own = leader(&game, 1);

    hit(&mut game, attacker);
    assert_eq!(game.legal(), answers(&[own]));
    assert_refused(
        &game,
        &answer(0, own),
        Rejection::NotDecidingPlayer {
            player: p(0),
            deciding: p(1),
        },
    );
    assert_refused(
        &game,
        &answer(1, cards[0]),
        Rejection::CardNotCandidate { card: cards[0] },
    );
    assert_refused(
        &game,
        &Action::Answer {
            player: p(1),
            answer: Answer::Option(0),
        },
        Rejection::WrongAnswerKind {
            kind: DecisionKind::Card,
        },
    );
    assert_refused(&game, &pass(1), Rejection::PassWhileDecisionPending);
    // The attacker takes no other action either.
    for action in [declared(0, "pass_turn", &[]), activate(mole)] {
        assert_refused(
            &game,
            &action,
            Rejection::NotDecidingPlayer {
                player: p(0),
                deciding: p(1),
            },
        );
    }
    game.act(answer(1, own));

    // A card with [Trigger] has two: the Leader, to take it, and the card, to use it.
    hit(&mut game, other);
    assert_eq!(game.legal(), answers(&[own, cards[1]]));
    game.act(answer(1, own));

    // An Event card with a [Counter] effect and no [Trigger] has one: an effect uses a [Counter]
    // effect only when it says so.
    hit(&mut game, third);
    assert_eq!(game.zone(1, "damage_area"), [cards[2]]);
    assert_eq!(game.legal(), answers(&[own]));
    assert_refused(
        &game,
        &answer(1, cards[2]),
        Rejection::CardNotCandidate { card: cards[2] },
    );
}

#[test]
fn the_opponent_observes_the_same_for_a_declined_trigger_and_for_no_trigger() {
    // Two Games alike but for the top Life card of seat 1 having a [Trigger]: an Event card and
    // then a Character.
    for card in ["scouts_ledger", "tide_herald"] {
        let games = [real(), without_the_trigger_of(card)];
        let [with, without] = games.each_ref().map(|(ruleset, decks)| {
            let mut game = new_game(ruleset, decks);
            life(&mut game, &[card, "tinker_mole"]);
            let attacker = game.bring("harbor_crane", 0, "character_area");
            let own = leader(&game, 1);
            declare_attack(&mut game, attacker);
            let question = documents(&mut game, pass(1));
            assert!(
                game.state.pending_decision().is_some(),
                "the owner is asked"
            );
            let declined = documents(&mut game, answer(1, own));
            assert_nothing_set_aside(&game);
            [question, declined]
        });

        for (step, (with, without)) in with.iter().zip(&without).enumerate() {
            assert_eq!(with[0], without[0], "{card}, step {step} of the opponent");
            assert!(
                !with[0].contains(card),
                "{card}, step {step}: the opponent is not shown the card"
            );
        }
        assert!(
            with.iter().all(|seats| seats[1].contains(card)),
            "{card}: the owner sees the card"
        );
    }
}

// ---- a used [Trigger]

#[test]
fn a_used_trigger_reveals_the_card_runs_its_effect_and_puts_it_in_the_trash() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["reef_lancer", "tinker_mole"]);
    let lancer = cards[0];
    let attacker = game.bring("harbor_crane", 0, "character_area");
    // 1000 power, a Candidate; the attacker, of 5000, is none.
    let mole = game.bring("tinker_mole", 0, "character_area");

    hit(&mut game, attacker);
    let shown = seen_by_the_opponent(&mut game, answer(1, lancer));
    assert!(
        shown.iter().any(|event| matches!(
            event,
            ObservedEvent::CardMovedIntoSight { from, to, definition, .. }
                if from == &zone("damage_area") && to == &zone("trigger_area")
                    && definition.as_str() == "reef_lancer"
        )),
        "the opponent sees the card from the reveal on: {shown:?}"
    );
    // The Choice inside the [Trigger]: the card is in the Trigger Area meanwhile.
    assert_eq!(game.zone(1, "trigger_area"), [lancer]);
    assert_eq!(game.legal(), answers(&[mole]));
    assert_eq!(
        game.act(answer(1, mole)),
        [
            answered(mole),
            set(mole, "knocked_out", true),
            moved(mole, 0, "character_area", "trash"),
            spent(lancer),
            battle_end_reached(0),
            battle_over(),
        ]
    );
    assert_eq!(game.zone(1, "trash"), [lancer]);
    assert_nothing_set_aside(&game);
}

#[test]
fn a_trigger_that_plays_its_card_leaves_it_in_the_character_area() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["tide_herald", "tinker_mole"]);
    let herald = cards[0];
    let attacker = game.bring("harbor_crane", 0, "character_area");
    let top = game.top(1, "deck");

    hit(&mut game, attacker);
    // It pays no cost, is `recently_played` and wakes its [On Play], which resolves at the end of
    // the battle (ADR-0098).
    assert_eq!(
        game.act(answer(1, herald)),
        [
            answered(herald),
            revealed(herald),
            moved(herald, 1, "trigger_area", "character_area"),
            set(herald, "recently_played", true),
            battle_end_reached(0),
            drew(top),
            battle_over(),
        ]
    );
    assert_eq!(game.zone(1, "character_area"), [herald]);
    assert_eq!(game.zone(1, "trash"), []);
    assert_nothing_set_aside(&game);

    // Played from the Hand it only does its [On Play]: the Named Card Effect is no trigger.
    let held = game.bring("tide_herald", 0, "hand");
    game.add_don(0, 2);
    let don = game.zone(0, "cost_area");
    let drawn = game.top(0, "deck");
    assert_eq!(
        game.act(play(held)),
        [
            set(don[0], "tapped", true),
            set(don[1], "tapped", true),
            set(don[2], "tapped", true),
            moved(held, 0, "hand", "character_area"),
            set(held, "recently_played", true),
            moved(drawn, 0, "deck", "hand"),
        ]
    );
}

#[test]
fn a_trigger_that_plays_its_card_with_5_characters_trashes_one_first() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["tide_herald", "quartz_golem"]);
    let herald = cards[0];
    let five: Vec<CardInstanceId> = [
        "pebble_imp",
        "pebble_imp",
        "tinker_mole",
        "tinker_mole",
        "rune_scribe",
    ]
    .iter()
    .map(|definition| game.bring(definition, 1, "character_area"))
    .collect();
    let attacker = game.bring("harbor_crane", 0, "character_area");
    let top = game.top(1, "deck");
    let trashed = five[2];
    game.use_up(trashed);

    hit(&mut game, attacker);
    assert_asks(
        &game.act(answer(1, herald)),
        &[answered(herald), revealed(herald)],
    );
    assert_eq!(game.legal(), answers(&five));
    assert_eq!(
        game.act(answer(1, trashed)),
        [
            answered(trashed),
            // `use_up` counts a given DON!! card that the Character never got, so its return finds
            // no given DON!! card.
            Event::DrawFromEmptyZone {
                player: p(1),
                zone: zone("given_don"),
            },
            counted(trashed, "given_don_count", 0),
            counted(trashed, "given_don_power", 0),
            set(trashed, "tapped", false),
            set(trashed, "recently_played", false),
            set(trashed, "ability_used", false),
            moved(trashed, 1, "character_area", "trash"),
            moved(herald, 1, "trigger_area", "character_area"),
            set(herald, "recently_played", true),
            battle_end_reached(0),
            drew(top),
            battle_over(),
        ]
    );
    assert_eq!(game.zone(1, "character_area").len(), 5);
    assert_eq!(
        game.value(herald, "recently_played"),
        FieldValue::Bool(true)
    );
    game.assert_new_card(trashed, false, "trashed for the Character limit");
    assert_nothing_set_aside(&game);
}

#[test]
fn a_trigger_with_no_candidate_still_goes_to_the_trash() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["reef_lancer", "tinker_mole"]);
    let lancer = cards[0];
    // Of 5000 power: no Character of 4000 or less to K.O.
    let attacker = game.bring("harbor_crane", 0, "character_area");

    hit(&mut game, attacker);
    assert_eq!(
        game.act(answer(1, lancer)),
        [
            answered(lancer),
            revealed(lancer),
            spent(lancer),
            battle_end_reached(0),
            battle_over(),
        ]
    );
    assert_nothing_set_aside(&game);
}

/// A [Trigger] runs on the attacker's Turn, when each DON!! card given to a Character of theirs
/// adds 1000: a power threshold reads that too.
#[test]
fn a_trigger_reads_the_given_don_cards_of_the_attackers_characters() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["reef_lancer", "tinker_mole"]);
    let lancer = cards[0];
    let attacker = game.bring("harbor_crane", 0, "character_area");
    // Of 4000 with 1 given DON!! card: 5000, no Candidate.
    let jackal = game.bring("dune_jackal", 0, "character_area");
    game.give(0, jackal, 1);
    // Of 3000 with 1: 4000, a Candidate.
    let moth = game.bring("dusk_moth", 0, "character_area");
    let given = game.give(0, moth, 1)[0];

    hit(&mut game, attacker);
    game.act(answer(1, lancer));
    assert_eq!(game.legal(), answers(&[moth]));
    assert_eq!(
        game.act(answer(1, moth)),
        [
            answered(moth),
            moved(given, 0, "given_don", "cost_area"),
            counted(moth, "given_don_count", 0),
            counted(moth, "given_don_power", 0),
            set(moth, "knocked_out", true),
            moved(moth, 0, "character_area", "trash"),
            spent(lancer),
            battle_end_reached(0),
            battle_over(),
        ]
    );
    assert_eq!(game.value(given, "tapped"), FieldValue::Bool(true));
    assert_nothing_set_aside(&game);
}

// ---- [Double Attack] and [Banish]

#[test]
fn with_double_attack_the_first_card_is_settled_before_the_second_moves() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["tinker_mole", "quartz_golem", "rune_scribe"]);
    let boar = game.bring("twin_boar", 0, "character_area");
    let own = leader(&game, 1);

    let resolution = resolved(&game, boar);
    assert_asks(&hit(&mut game, boar), &[resolution, damaged(cards[0])]);
    assert_eq!(game.zone(1, "life_area").len(), 2, "one card has moved");
    assert_asks(
        &game.act(answer(1, own)),
        &[answered(own), taken(cards[0]), damaged(cards[1])],
    );
    assert_eq!(
        game.act(answer(1, own)),
        [
            answered(own),
            taken(cards[1]),
            battle_end_reached(0),
            battle_over()
        ]
    );
    assert_eq!(game.zone(1, "life_area"), cards[2..]);
    assert_nothing_set_aside(&game);
}

#[test]
fn the_second_damage_comes_even_if_the_first_trigger_kos_the_attacker() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["reef_lancer", "quartz_golem"]);
    let lancer = cards[0];
    let boar = game.bring("twin_boar", 0, "character_area");
    let own = leader(&game, 1);
    // 4000 power, so that the [Trigger] may K.O. it, against a Leader of 3000.
    for effect in [
        lasting(boar, 1, "turn", -2000),
        lasting(own, 0, "turn", -2000),
    ] {
        game.arrange(vec![Event::LastingEffectBegan { effect }]);
    }

    hit(&mut game, boar);
    game.act(answer(1, lancer));
    assert_asks(
        &game.act(answer(1, boar)),
        &[
            answered(boar),
            set(boar, "tapped", false),
            set(boar, "knocked_out", true),
            moved(boar, 0, "character_area", "trash"),
            spent(lancer),
            damaged(cards[1]),
        ],
    );
    assert_eq!(
        game.act(answer(1, own)),
        [
            answered(own),
            taken(cards[1]),
            battle_end_reached(0),
            battle_over()
        ]
    );
    assert_nothing_set_aside(&game);
}

#[test]
fn with_banish_nothing_is_asked() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(
        &mut game,
        &["tide_herald", "reef_lancer", "scouts_ledger", "tinker_mole"],
    );
    let shrike = game.bring("cinder_shrike", 0, "character_area");
    game.give(0, shrike, 1);
    let maw = game.bring("storm_maw", 0, "character_area");
    let banished = |card| moved(card, 1, "life_area", "trash");

    let resolution = resolved(&game, shrike);
    assert_eq!(
        hit(&mut game, shrike),
        [
            resolution,
            banished(cards[0]),
            battle_end_reached(0),
            battle_over()
        ]
    );
    assert_nothing_set_aside(&game);

    // With [Double Attack] too.
    let resolution = resolved(&game, maw);
    assert_eq!(
        hit(&mut game, maw),
        [
            resolution,
            banished(cards[1]),
            banished(cards[2]),
            battle_end_reached(0),
            battle_over()
        ]
    );
    assert_nothing_set_aside(&game);
}

#[test]
fn a_hit_on_an_empty_life_area_asks_nothing_and_loses() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["tinker_mole"]);
    let boar = game.bring("twin_boar", 0, "character_area");
    let crane = game.bring("harbor_crane", 0, "character_area");
    let own = leader(&game, 1);

    // [Double Attack] on exactly 1 Life card: it is asked about and the Game goes on.
    hit(&mut game, boar);
    assert_eq!(
        game.act(answer(1, own)),
        [
            answered(own),
            taken(cards[0]),
            battle_end_reached(0),
            battle_over()
        ]
    );
    assert_eq!(game.state.outcome(), None);

    let resolution = resolved(&game, crane);
    assert_eq!(
        hit(&mut game, crane),
        [
            resolution,
            Event::DrawFromEmptyZone {
                player: p(1),
                zone: zone("life_area"),
            },
            battle_end_reached(0),
            battle_over(),
            Event::GameEnded {
                losses: vec![Loss {
                    player: p(1),
                    reason: LossReason::WinCondition(WinConditionId::new("life_out")),
                }],
            },
        ]
    );
    assert!(game.state.pending_decision().is_none());
}

#[test]
fn a_deck_emptied_by_a_trigger_loses_with_the_second_question_pending() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["scouts_ledger", "tinker_mole"]);
    let ledger = cards[0];
    let boar = game.bring("twin_boar", 0, "character_area");
    let mut deck = game.zone(1, "deck");
    let last = deck.split_off(deck.len() - 2);
    for card in deck {
        game.arrange(vec![moved(card, 1, "deck", "trash")]);
    }

    hit(&mut game, boar);
    let events = game.act(answer(1, ledger));
    let (end, events) = events.split_last().expect("the transition has Events");
    assert_eq!(
        end,
        &Event::GameEnded {
            losses: vec![Loss {
                player: p(1),
                reason: LossReason::WinCondition(WinConditionId::new("deck_out")),
            }],
        }
    );
    assert_asks(
        events,
        &[
            answered(ledger),
            revealed(ledger),
            drew(last[1]),
            drew(last[0]),
            spent(ledger),
            damaged(cards[1]),
        ],
    );
    assert_eq!(game.legal(), []);
}

// ---- the effects the damage wakes

#[test]
fn effects_woken_by_the_damage_wait_until_all_of_it_is_resolved() {
    // An [On Play]: `tide_herald`, played by the first [Trigger].
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["tide_herald", "tinker_mole"]);
    let herald = cards[0];
    let boar = game.bring("twin_boar", 0, "character_area");
    let own = leader(&game, 1);
    let top = game.top(1, "deck");

    hit(&mut game, boar);
    assert_asks(
        &game.act(answer(1, herald)),
        &[
            answered(herald),
            revealed(herald),
            moved(herald, 1, "trigger_area", "character_area"),
            set(herald, "recently_played", true),
            damaged(cards[1]),
        ],
    );
    assert_eq!(
        game.act(answer(1, own)),
        [
            answered(own),
            taken(cards[1]),
            battle_end_reached(0),
            drew(top),
            battle_over(),
        ]
    );

    // An [On K.O.]: `grave_beetle`, K.O.'d by the first [Trigger], moves a DON!! card.
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["reef_lancer", "tinker_mole"]);
    let lancer = cards[0];
    let boar = game.bring("twin_boar", 0, "character_area");
    let beetle = game.bring("grave_beetle", 0, "character_area");
    let own = leader(&game, 1);
    let don = game.top(0, "don_deck");

    hit(&mut game, boar);
    game.act(answer(1, lancer));
    assert_asks(
        &game.act(answer(1, beetle)),
        &[
            answered(beetle),
            set(beetle, "knocked_out", true),
            moved(beetle, 0, "character_area", "trash"),
            spent(lancer),
            damaged(cards[1]),
        ],
    );
    assert_eq!(
        game.act(answer(1, own)),
        [
            answered(own),
            taken(cards[1]),
            battle_end_reached(0),
            moved(don, 0, "don_deck", "cost_area"),
            battle_over(),
        ]
    );
}

// ---- a [Trigger] that uses the card's own effect

#[test]
fn a_trigger_may_use_its_cards_main_effect() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["scouts_ledger", "tinker_mole"]);
    let ledger = cards[0];
    let attacker = game.bring("harbor_crane", 0, "character_area");
    let deck = game.zone(1, "deck");
    let (first, second) = (deck[deck.len() - 1], deck[deck.len() - 2]);

    hit(&mut game, attacker);
    // The [Main] effect, "draw 2", and no cost.
    assert_eq!(
        game.act(answer(1, ledger)),
        [
            answered(ledger),
            revealed(ledger),
            drew(first),
            drew(second),
            spent(ledger),
            battle_end_reached(0),
            battle_over(),
        ]
    );
    assert_nothing_set_aside(&game);
}

#[test]
fn a_trigger_that_uses_a_counter_effect_ends_with_its_battle() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["shield_hymn", "tinker_mole"]);
    let hymn = cards[0];
    let attacker = game.bring("harbor_crane", 0, "character_area");
    let own = leader(&game, 1);

    hit(&mut game, attacker);
    assert_asks(
        &game.act(answer(1, hymn)),
        &[answered(hymn), revealed(hymn)],
    );
    let effect = lasting(own, 1, "battle", 4000);
    assert_eq!(
        game.act(answer(1, own)),
        [
            answered(own),
            Event::LastingEffectBegan {
                effect: effect.clone()
            },
            spent(hymn),
            battle_end_reached(0),
            Event::LastingEffectEnded { effect },
            battle_over(),
        ]
    );
    assert!(game.state.lasting_effects().is_empty());
    assert_nothing_set_aside(&game);
}

#[test]
fn the_battle_ends_after_the_last_answer() {
    let (ruleset, decks) = real();
    let mut game = new_game(&ruleset, &decks);
    let cards = life(&mut game, &["shield_hymn", "tinker_mole"]);
    let hymn = cards[0];
    let boar = game.bring("twin_boar", 0, "character_area");
    let own = leader(&game, 1);
    let effect = lasting(own, 1, "battle", 4000);
    let held = |game: &Game| {
        assert_eq!(attacking(game), Some(&FieldValue::Bool(true)));
        assert!(game.state.stack().is_empty(), "the attack has resolved");
    };

    hit(&mut game, boar);
    held(&game);
    game.act(answer(1, hymn));
    held(&game);
    assert_asks(
        &game.act(answer(1, own)),
        &[
            answered(own),
            Event::LastingEffectBegan {
                effect: effect.clone(),
            },
            spent(hymn),
            damaged(cards[1]),
        ],
    );
    held(&game);
    assert_eq!(game.state.lasting_effects(), std::slice::from_ref(&effect));
    assert_eq!(
        game.act(answer(1, own)),
        [
            answered(own),
            taken(cards[1]),
            battle_end_reached(0),
            Event::LastingEffectEnded { effect },
            battle_over(),
        ]
    );
    assert_eq!(attacking(&game), Some(&FieldValue::Bool(false)));
    assert!(game.state.lasting_effects().is_empty());
}

// ---- the catalog

#[test]
fn the_catalog_has_trigger_on_characters_and_on_event_cards() {
    let (ruleset, _) = real();
    let catalog = ruleset.catalog();
    let mut with_trigger = Vec::new();
    for card in catalog.cards() {
        let named: Vec<_> = card
            .effects()
            .iter()
            .filter_map(|effect| match effect {
                CardEffect::Named(named) if named.name().as_str() == "trigger" => Some(named),
                _ => None,
            })
            .collect();
        match card.card_type().as_str() {
            "character" | "stage" | "event_card" => assert_eq!(
                card.field(&FieldName::new("trigger")),
                Some(&FieldValue::Bool(!named.is_empty())),
                "`trigger` of {:?} states whether it has the effect",
                card.id()
            ),
            _ => assert!(named.is_empty(), "{:?} has no [Trigger]", card.id()),
        }
        if !named.is_empty() {
            with_trigger.push((card.card_type().as_str(), card.id().as_str()));
        }
    }
    with_trigger.sort_unstable();
    assert_eq!(
        with_trigger,
        [
            ("character", "reef_lancer"),
            ("character", "tide_herald"),
            ("event_card", "scouts_ledger"),
            ("event_card", "shield_hymn"),
        ]
    );

    // "Use this card's [Main]" and "[Counter]" repeat the text of that effect.
    for id in ["scouts_ledger", "shield_hymn"] {
        let card = catalog
            .card(&CardId::new(id))
            .expect("the card is in the catalog");
        let bodies: Vec<_> = card
            .effects()
            .iter()
            .filter_map(|effect| match effect {
                CardEffect::Named(named) => Some(named.body()),
                CardEffect::Triggered(triggered) => Some(triggered.body()),
                _ => None,
            })
            .collect();
        let [own, trigger] = bodies[..] else {
            panic!("`{id}` has its effect and its [Trigger]: {bodies:?}");
        };
        assert_eq!(own, trigger, "`{id}`");
    }
}
