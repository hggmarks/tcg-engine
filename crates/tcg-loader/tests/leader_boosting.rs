//! Acceptance tests for ticket [64] (ADR-0072, ADR-0073): boosting with mana in the Leader Ruleset v1
//! (`rulesets/leader-ruleset/`). The Active Player moves one untapped mana card of their Mana Zone
//! to their Boost Zone and counts it on a Host, their Leader or one of their creatures on the Field
//! (the Action `boost`, in Main only). A Host's `boosts` adds to its power in the attack comparison
//! only, so it counts during its owner's Turn alone; the attached cards go back to their owner's Mana
//! Zone untapped at their owner's Start, and tapped when their Host is defeated (the `draw` effect's
//! `count` is an int Expression, `{ ref: target.boosts }`).
//!
//! The tests that need an attacker and a target of chosen powers load the real ruleset with the real
//! catalog plus test-only cards appended to its text (`leader_with_test_cards`): per seat one Leader of a given power
//! and life, and one creature of cost 1 and a given power that fills the whole main deck (the ruleset
//! text edited to allow 50 copies), so every card of a hand is that creature and no Seed is searched.
//! The Game is `Game`: a state and every Event so far.

#[path = "common/liveness.rs"]
mod liveness;

use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Argument, CardInstanceId, DeclarativeRuleset, Event, GameState, Rejection, Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, AutomaticStep, FieldValue, ParamName, PhaseId, PhaseKind, PlayerSelector, Position,
    StateName, ZoneId,
};
use tcg_engine::turn::TurnNumber;
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};

const RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");

// ---- helpers

fn p(seat: u32) -> PlayerId {
    PlayerId(seat)
}

fn zone(id: &str) -> ZoneId {
    ZoneId::new(id)
}

/// `text` with the one occurrence of `from` replaced by `to`.
fn edit(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "`{from}` occurs exactly once in the text"
    );
    text.replacen(from, to, 1)
}

fn declared(player: u32, id: &str, cards: &[CardInstanceId]) -> Action {
    Action::Declared {
        player: p(player),
        action: ActionId::new(id),
        arguments: cards.iter().copied().map(Argument::Card).collect(),
    }
}

fn pass_turn(player: u32) -> Action {
    declared(player, "pass_turn", &[])
}

fn play(player: u32, card: CardInstanceId) -> Action {
    declared(player, "play_creature", &[card])
}

fn attack(player: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    declared(player, "attack", &[attacker, target])
}

fn boost(player: u32, mana: CardInstanceId, host: CardInstanceId) -> Action {
    declared(player, "boost", &[mana, host])
}

fn tapped(card: CardInstanceId) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("tapped"),
        value: FieldValue::Bool(true),
    }
}

fn untapped(card: CardInstanceId) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("tapped"),
        value: FieldValue::Bool(false),
    }
}

/// The Event of a card's `boosts` taking the value `value`.
fn boosts_became(card: CardInstanceId, value: i64) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("boosts"),
        value: FieldValue::Int(value),
    }
}

fn moved(card: CardInstanceId, seat: u32, from: &str, to: &str) -> Event {
    Event::CardMoved {
        card,
        player: p(seat),
        from: zone(from),
        to: zone(to),
    }
}

fn phase(id: &str) -> Event {
    Event::PhaseBegan {
        phase: PhaseId::new(id),
    }
}

/// The real Leader Ruleset with test-only cards appended to its catalog: for each seat `n`, the
/// Leader `test_leader_n` (`leaders[n]` is its power and life) and the creature `test_creature_n`
/// (cost 1, power `powers[n]`), which makes up the whole main deck of seat `n` (up to 50 copies).
fn leader_with_test_cards(
    powers: [i64; 2],
    leaders: [(i64, u32); 2],
) -> (DeclarativeRuleset, Vec<DeckList>) {
    let mut catalog = CATALOG.to_string();
    for seat in 0..2 {
        let (leader_power, life) = leaders[seat];
        catalog.push_str(&format!(
            "  - {{ id: test_leader_{seat}, type: leader, fields: {{ name: \"Test Leader {seat}\", power: {leader_power}, life: {life} }} }}\n"
        ));
        catalog.push_str(&format!(
            "  - {{ id: test_creature_{seat}, type: creature, fields: {{ name: \"Test Creature {seat}\", cost: 1, power: {}, counter: 0, blocker: false, rush: false }} }}\n",
            powers[seat]
        ));
    }
    let text = edit(
        RULESET,
        "size: 50, max_copies: 4",
        "size: 50, max_copies: 50",
    );
    let definition = load_ruleset_definition(&text).expect("the Leader Ruleset loads");
    let catalog = load_card_catalog(&definition, &catalog).expect("the catalog loads");
    let ruleset = DeclarativeRuleset::new(definition, catalog);
    let decks: Vec<DeckList> = (0..2)
        .map(|seat| {
            let yaml = format!(
                "inputs:
  - input: leader
    cards:
      - {{ card: test_leader_{seat}, count: 1 }}
  - input: main_deck
    cards:
      - {{ card: test_creature_{seat}, count: 50 }}
  - input: mana_deck
    cards:
      - {{ card: mana, count: 10 }}
"
            );
            load_deck_list(ruleset.definition(), ruleset.catalog(), &yaml)
                .expect("the test deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    (ruleset, decks)
}

/// A Game in progress: its GameState and every Event since the Empty GameState, which an Observer
/// follows. It is `Clone`, so a test can branch to compare two Actions from one position.
#[derive(Clone)]
struct Game<'a> {
    ruleset: &'a DeclarativeRuleset,
    empty: GameState,
    state: GameState,
    events: Vec<Event>,
}

impl<'a> Game<'a> {
    fn new(ruleset: &'a DeclarativeRuleset, decks: &[DeckList]) -> Self {
        let creation = ruleset
            .create_game(decks, Seed(1))
            .expect("the decks create a game");
        Game {
            ruleset,
            empty: creation.empty.clone(),
            state: creation.opening.state.clone(),
            events: creation.opening.trace.events().to_vec(),
        }
    }

    /// Takes `action`, which must be accepted, and returns its Events.
    fn act(&mut self, action: Action) -> Vec<Event> {
        let transition = self
            .ruleset
            .transition(&self.state, &action)
            .unwrap_or_else(|rejection| panic!("{action:?} is rejected: {rejection:?}"));
        let events = transition.trace.events().to_vec();
        self.events.extend(events.iter().cloned());
        self.state = transition.state;
        events
    }

    /// An attack of seat `player` through its window (ADR-0074): the Action pushes the item and the
    /// defender's Pass resolves it. Returns the Events of the attack's own rules: the cost's tap, then
    /// what the resolution does, without the window's bookkeeping (`ItemPushed`, `ItemResolved` and the
    /// Battle's Player state), which `leader_battle.rs` asserts.
    fn attack_through(
        &mut self,
        player: u32,
        attacker: CardInstanceId,
        target: CardInstanceId,
    ) -> Vec<Event> {
        let mut events = self.act(attack(player, attacker, target));
        events.extend(self.act(Action::Pass {
            player: p(1 - player),
        }));
        events.retain(|event| {
            !matches!(
                event,
                Event::PlayerStateChanged { .. }
                    | Event::ItemPushed { .. }
                    | Event::ItemResolved { .. }
            )
        });
        events
    }

    fn zone(&self, seat: u32, id: &str) -> Vec<CardInstanceId> {
        self.state
            .zone(p(seat), &zone(id))
            .expect("the zone exists")
            .to_vec()
    }

    fn leader(&self, seat: u32) -> CardInstanceId {
        self.zone(seat, "leader_zone")[0]
    }

    fn boosts(&self, card: CardInstanceId) -> Option<FieldValue> {
        boosts_of(&self.state, card)
    }

    fn is_tapped(&self, card: CardInstanceId) -> bool {
        self.state
            .card(card)
            .and_then(|instance| instance.state_value(&StateName::new("tapped")))
            == Some(&FieldValue::Bool(true))
    }

    /// Turn 3, seat 0 to act, with seat 0's creature in play since Turn 1 and seat 1's creature in
    /// play since Turn 2; neither has attacked. Returns the creatures `(c, e)`.
    fn at_turn_3(&mut self) -> (CardInstanceId, CardInstanceId) {
        let c = self.zone(0, "hand")[0];
        self.act(play(0, c));
        self.act(pass_turn(0));
        let e = self.zone(1, "hand")[0];
        self.act(play(1, e));
        self.act(pass_turn(1));
        assert_eq!(self.state.turn_number().map(TurnNumber::get), Some(3));
        (c, e)
    }
}

fn boosts_of(state: &GameState, card: CardInstanceId) -> Option<FieldValue> {
    state
        .card(card)
        .and_then(|instance| instance.state_value(&StateName::new("boosts")))
        .cloned()
}

/// The `boost` Actions of the Legal Actions of `game`, as `(mana, host)` pairs.
fn boosts_listed(game: &Game<'_>) -> Vec<(CardInstanceId, CardInstanceId)> {
    let mut listed: Vec<_> = game
        .ruleset
        .legal_actions(&game.state)
        .into_iter()
        .filter_map(|action| match action {
            Action::Declared {
                action, arguments, ..
            } if action == ActionId::new("boost") => match arguments.as_slice() {
                [Argument::Card(mana), Argument::Card(host)] => Some((*mana, *host)),
                other => panic!("a `boost` names a mana card and a host: {other:?}"),
            },
            _ => None,
        })
        .collect();
    listed.sort();
    listed
}

/// Each Player's Boost Zone holds as many cards as the `boosts` of their Leader and creatures on the
/// Field add up to: the net's Invariant for boosting.
fn boost_zone_matches_hosts(state: &GameState) -> bool {
    (0..2).all(|seat| {
        let hosts: Vec<CardInstanceId> = ["leader_zone", "field"]
            .iter()
            .flat_map(|id| state.zone(p(seat), &zone(id)).expect("the zone").to_vec())
            .collect();
        let sum: i64 = hosts
            .iter()
            .filter_map(|&host| match boosts_of(state, host) {
                Some(FieldValue::Int(count)) => Some(count),
                _ => None,
            })
            .sum();
        let held = state
            .zone(p(seat), &zone("boost_zone"))
            .expect("the Boost Zone exists")
            .len();
        i64::try_from(held).ok() == Some(sum)
    })
}

// ---- boosting is legal

#[test]
fn boosting_moves_an_untapped_mana_card_to_the_boost_zone_and_counts_it_on_the_host() {
    let (ruleset, decks) = leader_with_test_cards([1, 1], [(5, 4), (5, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, _) = game.at_turn_3();
    let leader = game.leader(0);
    // A second creature, played now: it taps the first untapped mana card.
    let d = game.zone(0, "hand")[0];
    let mana = game.zone(0, "mana_zone");
    assert_eq!(mana.len(), 3);
    game.act(play(0, d));
    assert!(game.is_tapped(mana[0]));

    // Legal Actions: every untapped mana card of the Player on every host of the Player (the Leader
    // and both creatures), never the tapped one, never a card of the opponent.
    let mut expected: Vec<_> = mana[1..]
        .iter()
        .flat_map(|&m| [leader, c, d].map(|host| (m, host)))
        .collect();
    expected.sort();
    assert_eq!(boosts_listed(&game), expected);

    // The creature host: the cost taps the mana card, the card moves to the Boost Zone, and the host
    // counts it, 0 to 1. Exactly these Events, in this order.
    let events = game.act(boost(0, mana[1], c));
    assert_eq!(
        events,
        vec![
            tapped(mana[1]),
            moved(mana[1], 0, "mana_zone", "boost_zone"),
            boosts_became(c, 1),
        ]
    );
    assert_eq!(game.zone(0, "boost_zone"), vec![mana[1]]);
    assert_eq!(game.zone(0, "mana_zone"), vec![mana[0], mana[2]]);
    assert!(game.is_tapped(mana[1]));
    assert_eq!(game.boosts(c), Some(FieldValue::Int(1)));
    assert_eq!(game.boosts(d), Some(FieldValue::Int(0)));

    // The Leader host, and any number of times: the same Events with the Leader; the Boost Zone's
    // top is its last card.
    let events = game.act(boost(0, mana[2], leader));
    assert_eq!(
        events,
        vec![
            tapped(mana[2]),
            moved(mana[2], 0, "mana_zone", "boost_zone"),
            boosts_became(leader, 1),
        ]
    );
    assert_eq!(game.zone(0, "boost_zone"), vec![mana[1], mana[2]]);
    assert_eq!(game.boosts(leader), Some(FieldValue::Int(1)));
    // Every untapped mana card has gone to the Boost Zone: the one left in the Mana Zone is tapped,
    // so no `boost` is listed.
    assert!(boosts_listed(&game).is_empty());
    assert!(boost_zone_matches_hosts(&game.state));
}

// ---- boosting is rejected

#[test]
fn boosting_is_rejected_for_every_case_the_ticket_names_with_the_state_unchanged() {
    let (ruleset, decks) = leader_with_test_cards([1, 1], [(5, 4), (5, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, e) = game.at_turn_3();
    let leader = game.leader(0);
    let opposing_leader = game.leader(1);
    let hand_card = game.zone(0, "hand")[0];
    let opposing_mana = game.zone(1, "mana_zone")[0];
    let deck_mana = game.zone(0, "mana_deck")[0];
    let mana = game.zone(0, "mana_zone");

    // A tapped mana card of the Mana Zone: the cost refuses it. A second boost has put another in the
    // Boost Zone.
    game.act(play(0, hand_card));
    let tapped_mana = mana[0];
    assert!(game.is_tapped(tapped_mana));
    let boosted_mana = mana[1];
    game.act(boost(0, boosted_mana, c));
    let free_mana = mana[2];

    let cases: Vec<(&str, Action, Rejection)> = vec![
        (
            "a tapped mana card",
            boost(0, tapped_mana, leader),
            Rejection::CardAlreadyTapped { card: tapped_mana },
        ),
        (
            "a mana card of the opponent",
            boost(0, opposing_mana, leader),
            Rejection::NotCardOwner {
                param: ParamName::new("card"),
                card: opposing_mana,
                owner: p(1),
            },
        ),
        (
            "a mana card already in the Boost Zone",
            boost(0, boosted_mana, leader),
            Rejection::CardNotInZone {
                param: ParamName::new("card"),
                card: boosted_mana,
                zone: zone("mana_zone"),
            },
        ),
        (
            "a mana card of the Mana Deck",
            boost(0, deck_mana, leader),
            Rejection::CardNotInZone {
                param: ParamName::new("card"),
                card: deck_mana,
                zone: zone("mana_zone"),
            },
        ),
        (
            "the Leader of the opponent as a host",
            boost(0, free_mana, opposing_leader),
            Rejection::NoAlternativeMatched {
                param: ParamName::new("host"),
                card: opposing_leader,
            },
        ),
        (
            "a creature of the opponent as a host",
            boost(0, free_mana, e),
            Rejection::NoAlternativeMatched {
                param: ParamName::new("host"),
                card: e,
            },
        ),
        (
            "a creature of the Hand as a host",
            boost(0, free_mana, game.zone(0, "hand")[0]),
            Rejection::NoAlternativeMatched {
                param: ParamName::new("host"),
                card: game.zone(0, "hand")[0],
            },
        ),
        (
            "a mana card as a host",
            boost(0, free_mana, mana[0]),
            Rejection::NoAlternativeMatched {
                param: ParamName::new("host"),
                card: mana[0],
            },
        ),
        (
            "a Player who is not the Active Player",
            boost(1, opposing_mana, opposing_leader),
            Rejection::NotDecidingPlayer {
                player: p(1),
                deciding: p(0),
            },
        ),
    ];
    for (name, action, rejection) in cases {
        let before = game.state.clone();
        assert_eq!(
            ruleset.transition(&game.state, &action),
            Err(rejection),
            "{name}"
        );
        assert_eq!(game.state, before, "{name}: the GameState is unchanged");
    }

    // The same boost, with an untapped mana card and a host of the Player, is accepted: the cases
    // above fail for what they name.
    game.act(boost(0, free_mana, leader));
}

#[test]
fn boost_is_an_action_of_main_and_of_no_other_phase() {
    let (ruleset, _) = leader_with_test_cards([1, 1], [(5, 4), (5, 4)]);
    let turn = ruleset.definition().turn().expect("the ruleset has a Turn");
    let mut action_phases = Vec::new();
    for phase in turn.phases() {
        if let PhaseKind::Actions(listed) = phase.kind() {
            action_phases.push(phase.id().as_str().to_string());
            assert_eq!(
                listed.contains(&ActionId::new("boost")),
                phase.id().as_str() == "main",
                "phase {}",
                phase.id().as_str()
            );
        }
    }
    assert_eq!(action_phases, ["main"], "Main is the only action phase");
}

// ---- a boost decides a comparison

#[test]
fn a_boosted_attacker_wins_a_comparison_it_would_lose_unboosted() {
    // The creature of seat 0 has power 1, the Leader of seat 1 power 2 and the creature of seat 1
    // power 2: unboosted it loses to both, boosted by one card (1 + 1) it wins both.
    let (ruleset, decks) = leader_with_test_cards([1, 2], [(5, 4), (2, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, e) = game.at_turn_3();
    let leader_1 = game.leader(1);

    // Turn 3, against the Leader. Unboosted: the attack changes nothing but the attacker's tap.
    let mut control = game.clone();
    assert_eq!(control.attack_through(0, c, leader_1), vec![tapped(c)]);
    // Boosted: the Life card goes to the hand of seat 1.
    let top_life = *game.zone(1, "life").last().expect("a Life card");
    let mut boosted = game.clone();
    let mana = boosted.zone(0, "mana_zone")[0];
    boosted.act(boost(0, mana, c));
    assert_eq!(
        boosted.attack_through(0, c, leader_1),
        vec![tapped(c), moved(top_life, 1, "life", "hand")]
    );

    // Turn 5, against the creature of seat 1, which attacked on Turn 4 (and so is tapped, a target).
    // Seat 0's own Start returned any boost, so the boost is taken again.
    game.act(pass_turn(0));
    let leader_0 = game.leader(0);
    game.attack_through(1, e, leader_0);
    game.act(pass_turn(1));
    assert!(game.is_tapped(e));
    let mut control = game.clone();
    assert_eq!(control.attack_through(0, c, e), vec![tapped(c)]);
    assert_eq!(control.zone(1, "field"), vec![e], "the creature survives");
    let mut boosted = game.clone();
    let mana = boosted.zone(0, "mana_zone")[0];
    boosted.act(boost(0, mana, c));
    assert_eq!(
        boosted.attack_through(0, c, e),
        vec![tapped(c), moved(e, 1, "field", "trash")]
    );
    assert!(boost_zone_matches_hosts(&boosted.state));
}

#[test]
fn a_boost_does_not_count_during_the_opponents_turn() {
    // Seat 1's creature and Leader have power 2; seat 0's creature and Leader have power 3. Seat 1
    // boosts its creature twice (2 + 2 = 4) and its Leader twice (4) on its own Turn 4: during Turn 5
    // those boosts are not read, so power 3 beats the base 2, and would not beat 4.
    let (ruleset, decks) = leader_with_test_cards([3, 2], [(3, 4), (2, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, e) = game.at_turn_3();
    let (leader_0, leader_1) = (game.leader(0), game.leader(1));
    game.act(pass_turn(0));
    // Turn 4: seat 1's creature attacks (and fails against power 3), which taps it, then seat 1 boosts.
    game.attack_through(1, e, leader_0);
    let mana = game.zone(1, "mana_zone");
    assert_eq!(mana.len(), 4);
    game.act(boost(1, mana[0], e));
    game.act(boost(1, mana[1], e));
    game.act(boost(1, mana[2], leader_1));
    game.act(boost(1, mana[3], leader_1));
    assert_eq!(game.boosts(e), Some(FieldValue::Int(2)));
    assert_eq!(game.boosts(leader_1), Some(FieldValue::Int(2)));
    game.act(pass_turn(1));
    // The boosts of seat 1 stand through Turn 5: seat 1's Start has not come.
    assert_eq!(game.boosts(e), Some(FieldValue::Int(2)));
    assert_eq!(game.zone(1, "boost_zone").len(), 4);

    let top_life = *game.zone(1, "life").last().expect("a Life card");
    let mut creature_hit = game.clone();
    let events = creature_hit.attack_through(0, c, e);
    assert!(
        events.contains(&moved(e, 1, "field", "trash")),
        "power 3 beats the boosted creature's base 2: {events:?}"
    );
    let mut leader_hit = game.clone();
    assert_eq!(
        leader_hit.attack_through(0, leader_0, leader_1),
        vec![tapped(leader_0), moved(top_life, 1, "life", "hand")],
        "power 3 beats the boosted Leader's base 2"
    );
}

// ---- the attached cards return

#[test]
fn boosted_cards_return_untapped_at_their_owners_start() {
    let (ruleset, decks) = leader_with_test_cards([1, 1], [(5, 4), (5, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, _) = game.at_turn_3();
    let leader = game.leader(0);
    let mana = game.zone(0, "mana_zone");
    game.act(boost(0, mana[0], c));
    game.act(boost(0, mana[1], leader));
    assert_eq!(game.zone(0, "boost_zone"), vec![mana[0], mana[1]]);

    // Not at the opponent's Start: seat 1's Turn 4 begins and nothing leaves seat 0's Boost Zone.
    let events = game.act(pass_turn(0));
    assert!(!events.iter().any(|event| matches!(
        event,
        Event::CardMoved { from, .. } if from == &zone("boost_zone")
    )));
    assert_eq!(game.zone(0, "boost_zone"), vec![mana[0], mana[1]]);
    assert_eq!(game.boosts(c), Some(FieldValue::Int(1)));
    assert_eq!(game.boosts(leader), Some(FieldValue::Int(1)));
    assert!(game.is_tapped(mana[0]) && game.is_tapped(mana[1]));
    game.act(pass_turn(1));

    // At seat 0's Start (Turn 5): in the Boost Zone's order, top first, the cards go back to the Mana
    // Zone, before the untap; the hosts' counts are 0; then the untap (Mana Zone order: the card
    // that stayed, then the two returned, top first) and the Start's draw and mana moves.
    // The events of the pass that began Turn 5 are the ones of the `pass_turn(1)` above, so this test
    // reads them from the Game's Events.
    let start = game
        .events
        .iter()
        .position(|event| {
            matches!(event, Event::TurnBegan { player, turn } if *player == p(0) && turn.get() == 5)
        })
        .expect("Turn 5 began");
    let begun = &game.events[start..];
    let expected_head = [
        Event::TurnBegan {
            player: p(0),
            turn: TurnNumber::new(5).expect("Turn 5"),
        },
        phase("start"),
        moved(mana[1], 0, "boost_zone", "mana_zone"),
        moved(mana[0], 0, "boost_zone", "mana_zone"),
        boosts_became(c, 0),
        boosts_became(leader, 0),
        untapped(mana[1]),
        untapped(mana[0]),
    ];
    assert_eq!(begun[..expected_head.len()], expected_head[..]);
    // After them: the draw, the two mana moves and Main.
    assert!(matches!(
        begun[expected_head.len()],
        Event::CardMoved { ref from, ref to, .. } if from == &zone("deck") && to == &zone("hand")
    ));
    assert!(matches!(
        begun[expected_head.len() + 1],
        Event::CardMoved { ref from, ref to, .. } if from == &zone("mana_deck") && to == &zone("mana_zone")
    ));
    assert!(matches!(
        begun[expected_head.len() + 2],
        Event::CardMoved { ref from, ref to, .. } if from == &zone("mana_deck") && to == &zone("mana_zone")
    ));
    assert_eq!(begun[expected_head.len() + 3], phase("main"));
    assert_eq!(begun.len(), expected_head.len() + 4);

    assert!(game.zone(0, "boost_zone").is_empty());
    assert_eq!(game.boosts(c), Some(FieldValue::Int(0)));
    assert_eq!(game.boosts(leader), Some(FieldValue::Int(0)));
    for card in [mana[0], mana[1]] {
        assert!(game.zone(0, "mana_zone").contains(&card));
        assert!(!game.is_tapped(card), "returned untapped");
    }
    assert!(boost_zone_matches_hosts(&game.state));
}

#[test]
fn a_defeated_hosts_boosted_cards_return_to_its_owners_mana_zone_tapped() {
    // Seat 1 has two creatures, each of power 2, and boosts `e1` twice and `e2` once on Turn 4, after
    // both have attacked (so both are tapped and targets). Seat 0's creature has power 3: on Turn 5 it
    // defeats `e1`, whose count, 2, of the Boost Zone's top cards return to seat 1's Mana Zone, tapped.
    let (ruleset, decks) = leader_with_test_cards([3, 2], [(5, 4), (5, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let c = game.zone(0, "hand")[0];
    game.act(play(0, c));
    game.act(pass_turn(0));
    let (e1, e2) = (game.zone(1, "hand")[0], game.zone(1, "hand")[1]);
    game.act(play(1, e1));
    game.act(play(1, e2));
    game.act(pass_turn(1));
    game.act(pass_turn(0));
    let leader_0 = game.leader(0);
    game.attack_through(1, e1, leader_0);
    game.attack_through(1, e2, leader_0);
    let mana = game.zone(1, "mana_zone");
    game.act(boost(1, mana[0], e1));
    game.act(boost(1, mana[1], e1));
    game.act(boost(1, mana[2], e2));
    game.act(pass_turn(1));
    assert_eq!(
        game.zone(1, "boost_zone"),
        vec![mana[0], mana[1], mana[2]],
        "the Boost Zone's top is its last card"
    );
    assert_eq!(game.boosts(e1), Some(FieldValue::Int(2)));
    assert_eq!(game.boosts(e2), Some(FieldValue::Int(1)));

    let events = game.attack_through(0, c, e1);
    assert_eq!(
        events,
        vec![
            tapped(c),
            moved(mana[2], 1, "boost_zone", "mana_zone"),
            moved(mana[1], 1, "boost_zone", "mana_zone"),
            boosts_became(e1, 0),
            moved(e1, 1, "field", "trash"),
        ]
    );
    // Only e1's count returned, and tapped; e2 and its card stay.
    assert_eq!(game.zone(1, "boost_zone"), vec![mana[0]]);
    assert!(game.zone(1, "mana_zone").contains(&mana[1]));
    assert!(game.zone(1, "mana_zone").contains(&mana[2]));
    assert!(game.is_tapped(mana[1]) && game.is_tapped(mana[2]));
    assert_eq!(game.zone(1, "trash"), vec![e1]);
    assert_eq!(
        game.boosts(e1),
        Some(FieldValue::Int(0)),
        "a move keeps the instance state: it was reset before"
    );
    assert_eq!(game.boosts(e2), Some(FieldValue::Int(1)));
    assert!(boost_zone_matches_hosts(&game.state));
}

#[test]
fn defeating_an_unboosted_creature_returns_no_boosted_card() {
    let (ruleset, decks) = leader_with_test_cards([3, 2], [(5, 4), (5, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, e) = game.at_turn_3();
    game.act(pass_turn(0));
    let leader_0 = game.leader(0);
    game.attack_through(1, e, leader_0);
    game.act(pass_turn(1));
    assert_eq!(game.boosts(e), Some(FieldValue::Int(0)));

    // A count of 0: no `draw` Event, no draw-from-empty fact (the Boost Zone is empty), no change of
    // `boosts`; the attacker taps and the creature goes to the trash.
    let events = game.attack_through(0, c, e);
    assert_eq!(events, vec![tapped(c), moved(e, 1, "field", "trash")]);
    assert!(!events
        .iter()
        .any(|event| matches!(event, Event::DrawFromEmptyZone { .. })));
    assert!(game.state.outcome().is_none());
}

// ---- observations

#[test]
fn observations_show_each_visible_hosts_boost_count() {
    let (ruleset, decks) = leader_with_test_cards([1, 1], [(5, 4), (5, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, _) = game.at_turn_3();
    let leader = game.leader(0);
    let mana = game.zone(0, "mana_zone");
    game.act(boost(0, mana[0], c));
    game.act(boost(0, mana[1], leader));
    game.act(boost(0, mana[2], leader));

    let boosts_seen =
        |observed: &tcg_engine::declarative::ObservedGameState, owner: u32, zone_id: &str| {
            let handles = observed
                .zone(p(owner), &zone(zone_id))
                .expect("the zone is observed")
                .cards()
                .expect("a public zone is seen")
                .to_vec();
            handles
                .iter()
                .map(|&handle| {
                    let visible = observed.card(handle).expect("a seen card is visible");
                    visible
                        .state()
                        .iter()
                        .find(|(name, _)| name.as_str() == "boosts")
                        .map(|(_, value)| value.clone())
                })
                .collect::<Vec<_>>()
        };
    for seat in 0..2 {
        let observer = ruleset
            .observer(Viewer::Player(p(seat)), &game.empty, &game.events)
            .expect("the Observer is built");
        let observed = ruleset
            .observe(&observer, &game.state)
            .expect("the state is observed");

        // The host Leader and the host creature of seat 0 show their counts to both Viewers.
        assert_eq!(
            boosts_seen(&observed, 0, "leader_zone"),
            vec![Some(FieldValue::Int(2))],
            "Viewer {seat}: the Leader"
        );
        assert_eq!(
            boosts_seen(&observed, 0, "field"),
            vec![Some(FieldValue::Int(1))],
            "Viewer {seat}: the creature"
        );
        // The hosts of seat 1 have none attached.
        assert_eq!(
            boosts_seen(&observed, 1, "leader_zone"),
            vec![Some(FieldValue::Int(0))]
        );

        // The Boost Zone is public: both Viewers see its three cards, mana cards, in order.
        let boost_zone = observed
            .zone(p(0), &zone("boost_zone"))
            .expect("the Boost Zone is observed");
        let handles = boost_zone.cards().expect("the Boost Zone is public");
        assert_eq!(handles.len(), 3, "Viewer {seat}");
        for &handle in handles {
            let visible = observed.card(handle).expect("a seen card is visible");
            assert_eq!(visible.definition().as_str(), "mana");
            assert_eq!(visible.owner(), p(0));
        }
        assert_eq!(
            observed
                .zone(p(1), &zone("boost_zone"))
                .expect("the Boost Zone is observed")
                .count(),
            0
        );
    }
}

// ---- the definition

#[test]
fn the_start_return_moves_as_many_cards_as_the_mana_deck_holds() {
    // The Start return is an automatic `move` with a literal count (no Expression count stands in an
    // automatic step): it moves the cards there are, so its count must be at least the number of
    // cards of the mana deck input, the most a Boost Zone can hold.
    let (ruleset, _) = leader_with_test_cards([1, 1], [(5, 4), (5, 4)]);
    let definition = ruleset.definition();
    let turn = definition.turn().expect("the ruleset has a Turn");
    let start = turn
        .phases()
        .iter()
        .find(|phase| phase.id().as_str() == "start")
        .expect("the Start phase");
    let PhaseKind::Automatic(steps) = start.kind() else {
        panic!("Start is automatic");
    };
    let Some(AutomaticStep::Move {
        player,
        from,
        to,
        count,
        position,
    }) = steps.first()
    else {
        panic!("the first step of Start is the return move: {steps:?}");
    };
    assert_eq!(*player, PlayerSelector::Active);
    assert_eq!(from, &zone("boost_zone"));
    assert_eq!(to, &zone("mana_zone"));
    assert_eq!(*position, Position::Top);
    let mana_deck = definition
        .deck_inputs()
        .iter()
        .find(|input| input.zone() == &zone("mana_deck"))
        .expect("the mana deck input");
    assert!(
        count.get() >= mana_deck.size(),
        "the return moves {} cards at most, the mana deck has {}",
        count.get(),
        mana_deck.size()
    );
    // It runs before the untap, or the returned cards stay tapped.
    let untap = steps
        .iter()
        .position(|step| matches!(step, AutomaticStep::Untap { .. }))
        .expect("Start untaps");
    assert!(untap > 0, "the return comes before the untap");
}
