//! Acceptance tests for ticket #141: the Uniform Random Policy in the engine (ADR-0020, ADR-0059).
//!
//! Every expectation is derived here by hand from the documented rule: a policy `RandomState`
//! from `Seed(seed.0 ^ POLICY_STREAM)`, then index `next_below(len)` of the Legal Actions in
//! Listing Order. Nothing is derived by the policy itself.

mod common;

use std::num::NonZeroU64;

use common::{creature_id, path, small_catalog, small_definition, small_draft};
use tcg_engine::deck_list::{DeckEntryDraft, DeckInputCardsDraft, DeckList, DeckListDraft};
use tcg_engine::declarative::DeclarativeRuleset;
use tcg_engine::policy::{UniformRandomPolicy, POLICY_STREAM};
use tcg_engine::random::{RandomState, Seed};
use tcg_engine::ruleset::{LegalActions as _, Ruleset as _};
use tcg_engine::ruleset_definition::{
    ActionDraft, EffectDraft, PhaseDraft, RulesetDefinition, RulesetDraft, TurnDraft,
};

const SEEDS: [u64; 5] = [0, 1, 42, 0x706f_6c69_6379_5f31, u64::MAX];

fn manual_stream(seed: Seed) -> RandomState {
    RandomState::from_seed(Seed(seed.0 ^ POLICY_STREAM))
}

fn below(random: &mut RandomState, len: usize) -> usize {
    let bound = NonZeroU64::new(u64::try_from(len).expect("a small length")).expect("non-empty");
    usize::try_from(random.next_below(bound)).expect("a small index")
}

#[test]
fn the_uniform_random_policy_draws_index_next_below_len_of_the_policy_stream() {
    let mixed = [1_usize, 2, 7, 3, 1, 1, 12, 2, 5, 1, 40, 7];
    for seed in SEEDS.map(Seed) {
        for len in [1_usize, 2, 7] {
            let listing: Vec<usize> = (0..len).map(|n| n * 10 + 1).collect();
            let mut policy = UniformRandomPolicy::for_seed(seed);
            let mut manual = manual_stream(seed);
            for _ in 0..16 {
                let expected = below(&mut manual, len);
                assert_eq!(policy.choose(&listing), listing.get(expected));
            }
        }

        let mut policy = UniformRandomPolicy::for_seed(seed);
        let mut manual = manual_stream(seed);
        for len in mixed {
            let listing: Vec<usize> = (0..len).collect();
            let expected = below(&mut manual, len);
            assert_eq!(policy.choose(&listing), listing.get(expected));
        }
    }
}

#[test]
fn a_listing_of_one_action_still_draws_from_the_policy_stream() {
    for seed in SEEDS.map(Seed) {
        let mut policy = UniformRandomPolicy::for_seed(seed);
        let mut manual = manual_stream(seed);

        assert_eq!(policy.choose(&["only"]), Some(&"only"));
        let _ = below(&mut manual, 1);

        // The stream advanced by the draw on the one-Action listing: the next draw matches the
        // manual stream after exactly one draw.
        let listing: Vec<usize> = (0..1000).collect();
        let expected = below(&mut manual, listing.len());
        assert_eq!(policy.choose(&listing), listing.get(expected));
    }
}

#[test]
fn an_empty_listing_chooses_nothing_and_draws_nothing() {
    for seed in SEEDS.map(Seed) {
        let mut policy = UniformRandomPolicy::for_seed(seed);
        let listing: [u32; 0] = [];
        assert_eq!(policy.choose(&listing), None);
        assert_eq!(policy, UniformRandomPolicy::for_seed(seed));

        // And later draws are the ones of a policy that never saw the empty listing.
        let mut manual = manual_stream(seed);
        let listing: Vec<usize> = (0..1000).collect();
        let expected = below(&mut manual, listing.len());
        assert_eq!(policy.choose(&listing), listing.get(expected));
    }
}

fn entry(card: &str, count: u32) -> DeckEntryDraft {
    DeckEntryDraft {
        card: card.to_string(),
        count,
    }
}

fn provided(input: &str, cards: Vec<DeckEntryDraft>) -> DeckInputCardsDraft {
    DeckInputCardsDraft {
        input: input.to_string(),
        cards,
    }
}

fn deck(leader: &str) -> DeckList {
    let mut main: Vec<DeckEntryDraft> = (1..=12).map(|n| entry(&creature_id(n), 4)).collect();
    main.push(entry(&creature_id(13), 2));
    DeckList::validate(
        &small_definition(),
        &small_catalog(),
        DeckListDraft {
            inputs: vec![
                provided("leader", vec![entry(leader, 1)]),
                provided("main_deck", main),
                provided("mana_deck", vec![entry("mana", 10)]),
            ],
        },
    )
    .expect("a legal deck")
}

/// The code-built Small Ruleset with one action phase offering two Actions, so that a Game has a
/// listing with a choice.
fn ruleset_with_a_choice() -> DeclarativeRuleset {
    let mut draft: RulesetDraft = small_draft();
    draft.actions = vec![
        ActionDraft {
            id: "pass_turn".to_string(),
            params: vec![],
            cost: vec![],
            effects: vec![EffectDraft::EndTurn],
            on_fizzle: Vec::new(),
        },
        ActionDraft {
            id: "idle".to_string(),
            params: vec![],
            cost: vec![],
            effects: vec![],
            on_fizzle: Vec::new(),
        },
    ];
    draft.turn = Some(TurnDraft {
        phases: vec![PhaseDraft {
            id: "main".to_string(),
            automatic: None,
            actions: Some(vec!["pass_turn".to_string(), "idle".to_string()]),
            abilities: false,
            moment: None,
        }],
    });
    // A rejected draft would be reported at the root of the definition: `path` is the shared
    // fixture that names it.
    let definition = RulesetDefinition::validate(draft).unwrap_or_else(|error| {
        assert_eq!(error.path, path());
        panic!("a valid draft, rejected as {:?}", error.kind)
    });
    DeclarativeRuleset::new(definition, small_catalog())
}

#[test]
fn the_uniform_random_policy_never_advances_the_game_states_random_state() {
    let ruleset = ruleset_with_a_choice();
    let decks = vec![deck("hero"), deck("second_hero")];

    for seed in [Seed(7), Seed(0), Seed(u64::MAX)] {
        let created = ruleset
            .create_game(&decks, seed)
            .expect("a Game is created");
        // Play a few Actions first, so the GameState is not the opening one.
        let mut state = created.opening.state;
        for _ in 0..3 {
            let legal = ruleset.legal_actions(&state);
            let first = legal.first().expect("the Game offers a Legal Action");
            state = ruleset
                .transition(&state, first)
                .expect("a Legal Action is accepted")
                .state;
        }
        let legal = ruleset.legal_actions(&state);
        assert!(legal.len() > 1, "a listing with a choice");
        let before = state.clone();

        // The Game's own stream and the policy's stream give different indices here, so the
        // policy cannot be reading the GameState's Random State.
        let mut game_stream = state.random_state().clone();
        let mut policy_stream = manual_stream(seed);
        let game_indices: Vec<usize> = (0..16)
            .map(|_| below(&mut game_stream, legal.len()))
            .collect();
        let policy_indices: Vec<usize> = (0..16)
            .map(|_| below(&mut policy_stream, legal.len()))
            .collect();
        assert_ne!(game_indices, policy_indices);

        let mut policy = UniformRandomPolicy::for_seed(seed);
        for expected in &policy_indices {
            assert_eq!(policy.choose(&legal), legal.get(*expected));
        }

        assert_eq!(state, before);
        assert_eq!(state.random_state(), before.random_state());
    }
}
