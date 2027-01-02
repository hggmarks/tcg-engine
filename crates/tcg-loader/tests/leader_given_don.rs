//! Acceptance tests for ticket [64] (ADR-0072, ADR-0073), in the terms and numbers of ticket [70]
//! (ADR-0081): giving DON!! cards in the Leader Ruleset (`rulesets/leader-ruleset/`). The Active
//! Player moves one active DON!! card of their cost area to their given DON!! cards and counts it on
//! a Host, their Leader or one of their Characters in the Character area (the Action `give_don`, in
//! the Main Phase only). Each given card adds 1,000 to its Host's power in the attack comparison and
//! in a power threshold that can resolve on its owner's Turn (ADR-0091), so it counts during its
//! owner's Turn alone; the given cards go back to their owner's cost area active in their owner's
//! Refresh Phase, and rested when their Host is K.O.'d (the `draw` effect's `count` is an int
//! Expression, `{ ref: target.given_don_count }`).
//!
//! The tests that need an attacker and a target of chosen powers load the real ruleset with the real
//! catalog plus test-only cards appended to its text (`leader_with_test_cards`): per seat one Leader of a given power
//! and life, and one Character of cost 1 and a given power that fills the whole main deck (the ruleset
//! text edited to allow 50 copies), so every card of a hand is that Character and no Seed is searched.
//! The Game is `Game`: a state and every Event so far.

#[path = "common/liveness.rs"]
mod liveness;
#[path = "common/opening.rs"]
mod opening;

use opening::keep_opening_hands;
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{
    Action, Answer, Argument, CardInstanceId, DeclarativeRuleset, Event, GameState, Rejection,
    Viewer,
};
use tcg_engine::player::PlayerId;
use tcg_engine::random::Seed;
use tcg_engine::ruleset::{LegalActions, Observations, Ruleset};
use tcg_engine::ruleset_definition::{
    ActionId, AutomaticStep, FieldValue, MomentId, ParamName, PhaseId, PhaseKind, PlayerSelector,
    Position, StateName, ZoneId,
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

/// The Answer by which seat 1 takes a damaged Life card: its Leader (ADR-0091).
fn took(leader: CardInstanceId) -> Event {
    Event::DecisionAnswered {
        player: p(1),
        answer: Answer::Card(leader),
    }
}

fn pass_turn(player: u32) -> Action {
    declared(player, "pass_turn", &[])
}

fn play(player: u32, card: CardInstanceId) -> Action {
    declared(player, "play_character", &[card])
}

fn attack(player: u32, attacker: CardInstanceId, target: CardInstanceId) -> Action {
    declared(player, "attack", &[attacker, target])
}

fn give_don(player: u32, don: CardInstanceId, host: CardInstanceId) -> Action {
    declared(player, "give_don", &[don, host])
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

/// The Event of a Character being K.O.'d: its `knocked_out`, set just before it moves to the trash
/// (ADR-0083).
fn knocked_out(card: CardInstanceId) -> Event {
    Event::CardStateChanged {
        card,
        state: StateName::new("knocked_out"),
        value: FieldValue::Bool(true),
    }
}

/// The Event of the Moment `moment`, reached for `seat`'s Player (ADR-0096).
fn reached(seat: u32, moment: &str) -> Event {
    Event::MomentReached {
        player: p(seat),
        moment: MomentId::new(moment),
    }
}

/// The two Events of a Host counting `count` given DON!! cards: its `given_don_count`, then its
/// `given_don_power`, 1,000 for each.
fn counts(card: CardInstanceId, count: i64) -> [Event; 2] {
    [
        ("given_don_count", count),
        ("given_don_power", 1000 * count),
    ]
    .map(|(name, value)| Event::CardStateChanged {
        card,
        state: StateName::new(name),
        value: FieldValue::Int(value),
    })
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
/// Leader `test_leader_n` (`leaders[n]` is its power and life) and the Character `test_character_n`
/// (cost 1, power `powers[n]`), which makes up the whole main deck of seat `n` (up to 50 copies).
fn leader_with_test_cards(
    powers: [i64; 2],
    leaders: [(i64, u32); 2],
) -> (DeclarativeRuleset, Vec<DeckList>) {
    let mut catalog = CATALOG.to_string();
    for seat in 0..2 {
        let (leader_power, life) = leaders[seat];
        catalog.push_str(&format!(
            "  - {{ id: test_leader_{seat}, type: leader, fields: {{ name: \"Test Leader {seat}\", power: {leader_power}, life: {life}, double_attack: false, banish: false, rush: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }} }}\n"
        ));
        catalog.push_str(&format!(
            "  - {{ id: test_character_{seat}, type: character, fields: {{ name: \"Test Character {seat}\", cost: 1, power: {}, counter: 0, blocker: false, rush: false, rush_character: false, double_attack: false, banish: false, trigger: false, don_minus: 0, colours: [red, blue], types: [wayfarer], attributes: [unknown] }} }}\n",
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
      - {{ card: test_character_{seat}, count: 50 }}
  - input: don_deck
    cards:
      - {{ card: don, count: 10 }}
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
        let (state, events) = keep_opening_hands(ruleset, &creation.opening);
        Game {
            ruleset,
            empty: creation.empty.clone(),
            state,
            events,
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
    /// [`Game::act`], then the Answers that take each Life card a hit moved (ADR-0091; `leader_trigger`
    /// tests the question): the Events of it all, the pauses left out.
    fn act_and_take(&mut self, action: Action) -> Vec<Event> {
        let mut events = self.act(action);
        while let Some(decider) = self
            .state
            .pending_decision()
            .map(|pending| pending.decider())
        {
            if self.zone(decider.0, "damage_area").is_empty() {
                break;
            }
            let leader = self.zone(decider.0, "leader_area")[0];
            events.extend(self.act(Action::Answer {
                player: decider,
                answer: Answer::Card(leader),
            }));
        }
        events.retain(|event| !matches!(event, Event::DecisionPending { .. }));
        events
    }

    fn attack_through(
        &mut self,
        player: u32,
        attacker: CardInstanceId,
        target: CardInstanceId,
    ) -> Vec<Event> {
        let mut events = self.act(attack(player, attacker, target));
        events.extend(self.act_and_take(Action::Pass {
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
        self.zone(seat, "leader_area")[0]
    }

    /// The `given_don_count` of `card`, after checking that its `given_don_power` is 1,000 for each.
    fn given(&self, card: CardInstanceId) -> Option<FieldValue> {
        let count = given_of(&self.state, card, "given_don_count");
        if let Some(FieldValue::Int(count)) = count {
            assert_eq!(
                given_of(&self.state, card, "given_don_power"),
                Some(FieldValue::Int(1000 * count)),
                "`given_don_power` against `given_don_count` of {card:?}"
            );
        }
        count
    }

    fn is_tapped(&self, card: CardInstanceId) -> bool {
        self.state
            .card(card)
            .and_then(|instance| instance.state_value(&StateName::new("tapped")))
            == Some(&FieldValue::Bool(true))
    }

    /// Turn 3, seat 0 to act, with seat 0's Character in play since Turn 1 and seat 1's Character in
    /// play since Turn 2; neither has attacked. Returns the Characters `(c, e)`.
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

fn given_of(state: &GameState, card: CardInstanceId, name: &str) -> Option<FieldValue> {
    state
        .card(card)
        .and_then(|instance| instance.state_value(&StateName::new(name)))
        .cloned()
}

/// The `give_don` Actions of the Legal Actions of `game`, as `(don, host)` pairs.
fn gives_listed(game: &Game<'_>) -> Vec<(CardInstanceId, CardInstanceId)> {
    let mut listed: Vec<_> = game
        .ruleset
        .legal_actions(&game.state)
        .into_iter()
        .filter_map(|action| match action {
            Action::Declared {
                action, arguments, ..
            } if action == ActionId::new("give_don") => match arguments.as_slice() {
                [Argument::Card(don), Argument::Card(host)] => Some((*don, *host)),
                other => panic!("a `give_don` names a DON!! card and a host: {other:?}"),
            },
            _ => None,
        })
        .collect();
    listed.sort();
    listed
}

/// Each Player's given DON!! cards are as many as the `given_don_count` of their Leader and Characters
/// in the Character area add up to: the net's Invariant for giving a DON!! card.
fn given_don_matches_hosts(state: &GameState) -> bool {
    (0..2).all(|seat| {
        let hosts: Vec<CardInstanceId> = ["leader_area", "character_area"]
            .iter()
            .flat_map(|id| state.zone(p(seat), &zone(id)).expect("the zone").to_vec())
            .collect();
        let sum: i64 = hosts
            .iter()
            .map(|&host| match given_of(state, host, "given_don_count") {
                Some(FieldValue::Int(count)) => count,
                other => panic!("the host {host:?} has the count {other:?}"),
            })
            .sum();
        let held = state
            .zone(p(seat), &zone("given_don"))
            .expect("the given DON!! cards' zone exists")
            .len();
        i64::try_from(held).ok() == Some(sum)
    })
}

// ---- giving a DON!! card is legal

#[test]
fn giving_an_active_don_card_moves_it_to_the_given_don_cards_and_counts_it_on_the_host() {
    let (ruleset, decks) = leader_with_test_cards([1000, 1000], [(5000, 4), (5000, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, _) = game.at_turn_3();
    let leader = game.leader(0);
    // A second Character, played now: it rests the first active DON!! card.
    let d = game.zone(0, "hand")[0];
    let don = game.zone(0, "cost_area");
    assert_eq!(don.len(), 3);
    game.act(play(0, d));
    assert!(game.is_tapped(don[0]));

    // Legal Actions: every active DON!! card of the Player on every host of the Player (the Leader and
    // both Characters), never the rested one, never a card of the opponent.
    let mut expected: Vec<_> = don[1..]
        .iter()
        .flat_map(|&m| [leader, c, d].map(|host| (m, host)))
        .collect();
    expected.sort();
    assert_eq!(gives_listed(&game), expected);

    // The Character host: the cost rests the DON!! card, the card moves to the given DON!! cards, and
    // the host counts it, 0 to 1, and its power, 0 to 1,000. Exactly these Events, in this order.
    let events = game.act(give_don(0, don[1], c));
    let [count, power] = counts(c, 1);
    assert_eq!(
        events,
        vec![
            tapped(don[1]),
            moved(don[1], 0, "cost_area", "given_don"),
            count,
            power,
        ]
    );
    assert_eq!(game.zone(0, "given_don"), vec![don[1]]);
    assert_eq!(game.zone(0, "cost_area"), vec![don[0], don[2]]);
    assert!(game.is_tapped(don[1]));
    assert_eq!(game.given(c), Some(FieldValue::Int(1)));
    assert_eq!(game.given(d), Some(FieldValue::Int(0)));

    // The Leader host, and any number of times: the same Events with the Leader; the top of the given
    // DON!! cards is the last one.
    let events = game.act(give_don(0, don[2], leader));
    let [count, power] = counts(leader, 1);
    assert_eq!(
        events,
        vec![
            tapped(don[2]),
            moved(don[2], 0, "cost_area", "given_don"),
            count,
            power,
        ]
    );
    assert_eq!(game.zone(0, "given_don"), vec![don[1], don[2]]);
    assert_eq!(game.given(leader), Some(FieldValue::Int(1)));
    // Every active DON!! card has been given: the one left in the cost area is rested, so no
    // `give_don` is listed.
    assert!(gives_listed(&game).is_empty());
    assert!(given_don_matches_hosts(&game.state));
}

// ---- giving a DON!! card is rejected

#[test]
fn giving_a_don_card_is_rejected_for_every_case_the_ticket_names_with_the_state_unchanged() {
    let (ruleset, decks) = leader_with_test_cards([1000, 1000], [(5000, 4), (5000, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, e) = game.at_turn_3();
    let leader = game.leader(0);
    let opposing_leader = game.leader(1);
    let hand_card = game.zone(0, "hand")[0];
    let opposing_don = game.zone(1, "cost_area")[0];
    let deck_don = game.zone(0, "don_deck")[0];
    let don = game.zone(0, "cost_area");

    // A rested DON!! card of the cost area: the cost refuses it. A `give_don` has put another with the
    // given DON!! cards.
    game.act(play(0, hand_card));
    let tapped_don = don[0];
    assert!(game.is_tapped(tapped_don));
    let given_card = don[1];
    game.act(give_don(0, given_card, c));
    let free_don = don[2];

    let cases: Vec<(&str, Action, Rejection)> = vec![
        (
            "a rested DON!! card",
            give_don(0, tapped_don, leader),
            Rejection::CardAlreadyTapped { card: tapped_don },
        ),
        (
            "a DON!! card of the opponent",
            give_don(0, opposing_don, leader),
            Rejection::NotCardOwner {
                param: ParamName::new("card"),
                card: opposing_don,
                owner: p(1),
            },
        ),
        (
            "a DON!! card already given",
            give_don(0, given_card, leader),
            Rejection::CardNotInZone {
                param: ParamName::new("card"),
                card: given_card,
                zone: zone("cost_area"),
            },
        ),
        (
            "a DON!! card of the DON!! deck",
            give_don(0, deck_don, leader),
            Rejection::CardNotInZone {
                param: ParamName::new("card"),
                card: deck_don,
                zone: zone("cost_area"),
            },
        ),
        (
            "the Leader of the opponent as a host",
            give_don(0, free_don, opposing_leader),
            Rejection::NoAlternativeMatched {
                param: ParamName::new("host"),
                card: opposing_leader,
            },
        ),
        (
            "a Character of the opponent as a host",
            give_don(0, free_don, e),
            Rejection::NoAlternativeMatched {
                param: ParamName::new("host"),
                card: e,
            },
        ),
        (
            "a Character of the Hand as a host",
            give_don(0, free_don, game.zone(0, "hand")[0]),
            Rejection::NoAlternativeMatched {
                param: ParamName::new("host"),
                card: game.zone(0, "hand")[0],
            },
        ),
        (
            "a DON!! card as a host",
            give_don(0, free_don, don[0]),
            Rejection::NoAlternativeMatched {
                param: ParamName::new("host"),
                card: don[0],
            },
        ),
        (
            "a Player who is not the Active Player",
            give_don(1, opposing_don, opposing_leader),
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

    // The same `give_don`, with an active DON!! card and a host of the Player, is accepted: the cases
    // above fail for what they name.
    game.act(give_don(0, free_don, leader));
}

#[test]
fn give_don_is_an_action_of_the_main_phase_and_of_no_other_phase() {
    let (ruleset, _) = leader_with_test_cards([1000, 1000], [(5000, 4), (5000, 4)]);
    let turn = ruleset.definition().turn().expect("the ruleset has a Turn");
    let mut action_phases = Vec::new();
    for phase in turn.phases() {
        if let PhaseKind::Actions(listed) = phase.kind() {
            action_phases.push(phase.id().as_str().to_string());
            assert_eq!(
                listed.contains(&ActionId::new("give_don")),
                phase.id().as_str() == "main",
                "phase {}",
                phase.id().as_str()
            );
        }
    }
    assert_eq!(action_phases, ["main"], "Main is the only action phase");
}

// ---- a given DON!! card decides a comparison

#[test]
fn an_attacker_with_a_given_don_card_wins_a_comparison_it_would_lose_without() {
    // The Character of seat 0 has power 1000, the Leader of seat 1 power 2000 and the Character of
    // seat 1 power 2000: alone it loses to both, with one DON!! card (1000 + 1000) it wins both.
    let (ruleset, decks) = leader_with_test_cards([1000, 2000], [(5000, 4), (2000, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, e) = game.at_turn_3();
    let leader_1 = game.leader(1);

    // Turn 3, against the Leader. Alone: the attack changes nothing but the attacker's rest.
    let mut control = game.clone();
    assert_eq!(
        control.attack_through(0, c, leader_1),
        vec![tapped(c), reached(0, "battle_end"),]
    );
    // With the DON!! card: the Life card goes to the hand of seat 1.
    let top_life = *game.zone(1, "life_area").last().expect("a Life card");
    let mut given = game.clone();
    let don = given.zone(0, "cost_area")[0];
    given.act(give_don(0, don, c));
    assert_eq!(
        given.attack_through(0, c, leader_1),
        vec![
            tapped(c),
            moved(top_life, 1, "life_area", "damage_area"),
            took(leader_1),
            moved(top_life, 1, "damage_area", "hand"),
            reached(0, "battle_end"),
        ]
    );

    // Turn 5, against the Character of seat 1, which attacked on Turn 4 (and so is rested, a target).
    // Seat 0's own Refresh Phase returned any given card, so the DON!! card is given again.
    game.act(pass_turn(0));
    let leader_0 = game.leader(0);
    game.attack_through(1, e, leader_0);
    game.act(pass_turn(1));
    assert!(game.is_tapped(e));
    let mut control = game.clone();
    assert_eq!(
        control.attack_through(0, c, e),
        vec![tapped(c), reached(0, "battle_end"),]
    );
    assert_eq!(
        control.zone(1, "character_area"),
        vec![e],
        "the Character survives"
    );
    let mut given = game.clone();
    let don = given.zone(0, "cost_area")[0];
    given.act(give_don(0, don, c));
    assert_eq!(
        given.attack_through(0, c, e),
        vec![
            tapped(c),
            untapped(e),
            knocked_out(e),
            moved(e, 1, "character_area", "trash"),
            reached(0, "battle_end"),
        ]
    );
    assert!(given_don_matches_hosts(&given.state));
}

#[test]
fn a_given_don_card_does_not_count_during_the_opponents_turn() {
    // Seat 1's Character and Leader have power 2000; seat 0's Character and Leader have power 3000.
    // Seat 1 gives its Character two DON!! cards (2000 + 2000 = 4000) and its Leader two (4000) on its
    // own Turn 4: during Turn 5 those cards are not read, so power 3000 beats the base 2000, and would
    // not beat 4000.
    let (ruleset, decks) = leader_with_test_cards([3000, 2000], [(3000, 4), (2000, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, e) = game.at_turn_3();
    let (leader_0, leader_1) = (game.leader(0), game.leader(1));
    game.act(pass_turn(0));
    // Turn 4: seat 1's Character attacks (and fails against power 3000), which rests it, then seat 1
    // gives its DON!! cards.
    game.attack_through(1, e, leader_0);
    let don = game.zone(1, "cost_area");
    assert_eq!(don.len(), 4);
    game.act(give_don(1, don[0], e));
    game.act(give_don(1, don[1], e));
    game.act(give_don(1, don[2], leader_1));
    game.act(give_don(1, don[3], leader_1));
    assert_eq!(game.given(e), Some(FieldValue::Int(2)));
    assert_eq!(game.given(leader_1), Some(FieldValue::Int(2)));
    game.act(pass_turn(1));
    // The given cards of seat 1 stand through Turn 5: seat 1's Refresh Phase has not come.
    assert_eq!(game.given(e), Some(FieldValue::Int(2)));
    assert_eq!(game.zone(1, "given_don").len(), 4);

    let top_life = *game.zone(1, "life_area").last().expect("a Life card");
    let mut character_hit = game.clone();
    let events = character_hit.attack_through(0, c, e);
    assert!(
        events.contains(&moved(e, 1, "character_area", "trash"))
            && events.contains(&knocked_out(e)),
        "power 3000 beats the base 2000 of the Character with DON!! cards: {events:?}"
    );
    let mut leader_hit = game.clone();
    assert_eq!(
        leader_hit.attack_through(0, leader_0, leader_1),
        vec![
            tapped(leader_0),
            moved(top_life, 1, "life_area", "damage_area"),
            took(leader_1),
            moved(top_life, 1, "damage_area", "hand"),
            reached(0, "battle_end"),
        ],
        "power 3000 beats the base 2000 of the Leader with DON!! cards"
    );
}

// ---- the given cards return

#[test]
fn given_don_cards_return_active_in_their_owners_refresh_phase() {
    let (ruleset, decks) = leader_with_test_cards([1000, 1000], [(5000, 4), (5000, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, _) = game.at_turn_3();
    let leader = game.leader(0);
    let don = game.zone(0, "cost_area");
    game.act(give_don(0, don[0], c));
    game.act(give_don(0, don[1], leader));
    assert_eq!(game.zone(0, "given_don"), vec![don[0], don[1]]);

    // Not in the opponent's Refresh Phase: seat 1's Turn 4 begins and nothing leaves seat 0's given
    // DON!! cards.
    let events = game.act(pass_turn(0));
    assert!(!events.iter().any(|event| matches!(
        event,
        Event::CardMoved { from, .. } if from == &zone("given_don")
    )));
    assert_eq!(game.zone(0, "given_don"), vec![don[0], don[1]]);
    assert_eq!(game.given(c), Some(FieldValue::Int(1)));
    assert_eq!(game.given(leader), Some(FieldValue::Int(1)));
    assert!(game.is_tapped(don[0]) && game.is_tapped(don[1]));
    game.act(pass_turn(1));

    // In seat 0's Refresh Phase (Turn 5): in the given order, top first, the cards go back to the cost
    // area, before the untap; the hosts count none; then the untap (cost area order: the card that
    // stayed, which is active already, then the two returned, top first), the Draw Phase's draw and
    // the DON!! Phase's two cards.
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
    let [c_count, c_power] = counts(c, 0);
    let [leader_count, leader_power] = counts(leader, 0);
    let expected_head = [
        Event::TurnBegan {
            player: p(0),
            turn: TurnNumber::new(5).expect("Turn 5"),
        },
        phase("refresh"),
        reached(0, "turn_start"),
        moved(don[1], 0, "given_don", "cost_area"),
        moved(don[0], 0, "given_don", "cost_area"),
        c_count,
        c_power,
        leader_count,
        leader_power,
        untapped(don[1]),
        untapped(don[0]),
        phase("draw"),
    ];
    assert_eq!(begun[..expected_head.len()], expected_head[..]);
    // After them: the draw, the DON!! Phase with its two cards and the Main Phase.
    assert!(matches!(
        begun[expected_head.len()],
        Event::CardMoved { ref from, ref to, .. } if from == &zone("deck") && to == &zone("hand")
    ));
    assert_eq!(begun[expected_head.len() + 1], phase("don"));
    assert!(matches!(
        begun[expected_head.len() + 2],
        Event::CardMoved { ref from, ref to, .. } if from == &zone("don_deck") && to == &zone("cost_area")
    ));
    assert!(matches!(
        begun[expected_head.len() + 3],
        Event::CardMoved { ref from, ref to, .. } if from == &zone("don_deck") && to == &zone("cost_area")
    ));
    assert_eq!(begun[expected_head.len() + 4], phase("main"));
    assert_eq!(begun[expected_head.len() + 5], reached(0, "main_start"));
    assert_eq!(begun.len(), expected_head.len() + 6);

    assert!(game.zone(0, "given_don").is_empty());
    assert_eq!(game.given(c), Some(FieldValue::Int(0)));
    assert_eq!(game.given(leader), Some(FieldValue::Int(0)));
    for card in [don[0], don[1]] {
        assert!(game.zone(0, "cost_area").contains(&card));
        assert!(!game.is_tapped(card), "returned active");
    }
    assert!(given_don_matches_hosts(&game.state));
}

#[test]
fn a_ko_hosts_given_don_cards_return_to_its_owners_cost_area_rested() {
    // Seat 1 has two Characters, each of power 2000, and gives `e1` two DON!! cards and `e2` one on
    // Turn 4, after both have attacked (so both are rested and targets). Seat 0's Character has power
    // 3000: on Turn 5 it K.O.'s `e1`, whose count, 2, of the top given DON!! cards return to seat 1's
    // cost area, rested.
    let (ruleset, decks) = leader_with_test_cards([3000, 2000], [(5000, 4), (5000, 4)]);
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
    let don = game.zone(1, "cost_area");
    game.act(give_don(1, don[0], e1));
    game.act(give_don(1, don[1], e1));
    game.act(give_don(1, don[2], e2));
    game.act(pass_turn(1));
    assert_eq!(
        game.zone(1, "given_don"),
        vec![don[0], don[1], don[2]],
        "the top of the given DON!! cards is the last one"
    );
    assert_eq!(game.given(e1), Some(FieldValue::Int(2)));
    assert_eq!(game.given(e2), Some(FieldValue::Int(1)));

    let events = game.attack_through(0, c, e1);
    let [count, power] = counts(e1, 0);
    assert_eq!(
        events,
        vec![
            tapped(c),
            moved(don[2], 1, "given_don", "cost_area"),
            moved(don[1], 1, "given_don", "cost_area"),
            count,
            power,
            untapped(e1),
            knocked_out(e1),
            moved(e1, 1, "character_area", "trash"),
            reached(0, "battle_end"),
        ]
    );
    // Only e1's count returned, and rested; e2 and its card stay.
    assert_eq!(game.zone(1, "given_don"), vec![don[0]]);
    assert!(game.zone(1, "cost_area").contains(&don[1]));
    assert!(game.zone(1, "cost_area").contains(&don[2]));
    assert!(game.is_tapped(don[1]) && game.is_tapped(don[2]));
    assert_eq!(game.zone(1, "trash"), vec![e1]);
    assert_eq!(
        game.given(e1),
        Some(FieldValue::Int(0)),
        "a move keeps the instance state: it was reset before"
    );
    assert_eq!(game.given(e2), Some(FieldValue::Int(1)));
    assert!(given_don_matches_hosts(&game.state));
}

#[test]
fn a_ko_of_a_character_with_no_given_don_card_returns_none() {
    let (ruleset, decks) = leader_with_test_cards([3000, 2000], [(5000, 4), (5000, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, e) = game.at_turn_3();
    game.act(pass_turn(0));
    let leader_0 = game.leader(0);
    game.attack_through(1, e, leader_0);
    game.act(pass_turn(1));
    assert_eq!(game.given(e), Some(FieldValue::Int(0)));

    // A count of 0: no `draw` Event, no draw-from-empty fact (no DON!! card is given), no change of the
    // host's two states; the attacker rests and the Character goes to the trash.
    let events = game.attack_through(0, c, e);
    assert_eq!(
        events,
        vec![
            tapped(c),
            untapped(e),
            knocked_out(e),
            moved(e, 1, "character_area", "trash"),
            reached(0, "battle_end"),
        ]
    );
    assert!(!events
        .iter()
        .any(|event| matches!(event, Event::DrawFromEmptyZone { .. })));
    assert!(game.state.outcome().is_none());
}

// ---- observations

#[test]
fn observations_show_each_visible_hosts_given_don_count() {
    let (ruleset, decks) = leader_with_test_cards([1000, 1000], [(5000, 4), (5000, 4)]);
    let mut game = Game::new(&ruleset, &decks);
    let (c, _) = game.at_turn_3();
    let leader = game.leader(0);
    let don = game.zone(0, "cost_area");
    game.act(give_don(0, don[0], c));
    game.act(give_don(0, don[1], leader));
    game.act(give_don(0, don[2], leader));

    // The two states of each card of a zone, `(given_don_count, given_don_power)`.
    let seen =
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
                    let state = |wanted: &str| {
                        visible
                            .state()
                            .iter()
                            .find(|(name, _)| name.as_str() == wanted)
                            .map(|(_, value)| value.clone())
                    };
                    (state("given_don_count"), state("given_don_power"))
                })
                .collect::<Vec<_>>()
        };
    let both = |count: i64| {
        (
            Some(FieldValue::Int(count)),
            Some(FieldValue::Int(1000 * count)),
        )
    };
    for seat in 0..2 {
        let observer = ruleset
            .observer(Viewer::Player(p(seat)), &game.empty, &game.events)
            .expect("the Observer is built");
        let observed = ruleset
            .observe(&observer, &game.state)
            .expect("the state is observed");

        // The host Leader and the host Character of seat 0 show their counts to both Viewers.
        assert_eq!(
            seen(&observed, 0, "leader_area"),
            vec![both(2)],
            "Viewer {seat}: the Leader"
        );
        assert_eq!(
            seen(&observed, 0, "character_area"),
            vec![both(1)],
            "Viewer {seat}: the Character"
        );
        // The hosts of seat 1 have none given.
        assert_eq!(seen(&observed, 1, "leader_area"), vec![both(0)]);

        // The given DON!! cards are public: both Viewers see the three, DON!! cards, in order.
        let given = observed
            .zone(p(0), &zone("given_don"))
            .expect("the given DON!! cards are observed");
        let handles = given.cards().expect("the zone is public");
        assert_eq!(handles.len(), 3, "Viewer {seat}");
        for &handle in handles {
            let visible = observed.card(handle).expect("a seen card is visible");
            assert_eq!(visible.definition().as_str(), "don");
            assert_eq!(visible.owner(), p(0));
        }
        assert_eq!(
            observed
                .zone(p(1), &zone("given_don"))
                .expect("the given DON!! cards are observed")
                .count(),
            0
        );
    }
}

// ---- the definition

#[test]
fn the_refresh_return_moves_as_many_cards_as_the_don_deck_holds() {
    // The Refresh Phase's return is an automatic `move` with a literal count (no Expression count stands
    // in an automatic step): it moves the cards there are, so its count must be at least the number of
    // cards of the DON!! deck input, the most that can be given.
    let (ruleset, _) = leader_with_test_cards([1000, 1000], [(5000, 4), (5000, 4)]);
    let definition = ruleset.definition();
    let turn = definition.turn().expect("the ruleset has a Turn");
    let refresh = turn
        .phases()
        .iter()
        .find(|phase| phase.id().as_str() == "refresh")
        .expect("the Refresh Phase");
    let PhaseKind::Automatic(steps) = refresh.kind() else {
        panic!("Refresh is automatic");
    };
    let Some(AutomaticStep::Move {
        player,
        from,
        to,
        count,
        position,
    }) = steps.get(2)
    else {
        panic!("the step of Refresh after the effects end and the `turn_start` Moment is the return move: {steps:?}");
    };
    assert_eq!(*player, PlayerSelector::Active);
    assert_eq!(from, &zone("given_don"));
    assert_eq!(to, &zone("cost_area"));
    assert_eq!(*position, Position::Top);
    let don_deck = definition
        .deck_inputs()
        .iter()
        .find(|input| input.zone() == &zone("don_deck"))
        .expect("the DON!! deck input");
    assert!(
        count.get() >= don_deck.size(),
        "the return moves {} cards at most, the DON!! deck has {}",
        count.get(),
        don_deck.size()
    );
    // It runs before the untap, or the returned cards stay rested.
    let untap = steps
        .iter()
        .position(|step| matches!(step, AutomaticStep::Untap { .. }))
        .expect("Refresh untaps");
    assert!(untap > 0, "the return comes before the untap");
}
