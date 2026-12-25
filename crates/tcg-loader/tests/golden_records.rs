//! Acceptance tests for ticket #125 (ADR-0055): a committed Golden Record, `tests/golden/<name>.record.json`,
//! for each of the nine Golden Games, next to its Golden Snapshot. Reading one and writing it
//! gives the same bytes, and Replay of what was read reproduces the Golden Snapshot byte for byte.
//! The records change only by the ignored test `regenerate_golden_records`, never by a normal run.
//!
//! The nine Golden Games are the nine `.trace` files of `tests/golden` that no Player observed:
//! `small-deck-out`, `small-leader-kill`, `effects-leader-kill`, `effects-pausing`,
//! `effects-aura-combat`, `response-fizzle`, `duel-direct-kill`, `duel-flip-ambush` and (ticket [63],
//! ADR-0069) `leader-life-out`. Their
//! scripts are defined once, in `tests/common/scripts`, and shared with the tests that play them
//! against their snapshots.

#[path = "common/scripts/aura_combat.rs"]
mod aura_combat_script;
#[path = "common/scripts/duel.rs"]
mod duel_script;
#[path = "common/scripts/effects.rs"]
mod effects_script;
#[path = "common/scripts/leader.rs"]
mod leader_script;
#[path = "common/played.rs"]
mod played;
#[path = "common/scripts/response_fizzle.rs"]
mod response_fizzle_script;
#[path = "common/scripts/small_deck_out.rs"]
mod small_deck_out_script;
#[path = "common/scripts/small_leader_kill.rs"]
mod small_leader_kill_script;

#[path = "common/liveness.rs"]
mod liveness;

use played::{decks, play_game, render, render_with_header, GoldenGame, Played};
use tcg_engine::deck_list::DeckList;
use tcg_engine::declarative::{Action, DeclarativeRuleset, GameRecord};
use tcg_engine::random::Seed;
use tcg_loader::{load_card_catalog, load_deck_list, load_ruleset_definition};
use tcg_wire::{read_game_record, write_game_record};

const SMALL_RULESET: &str = include_str!("../../../rulesets/small-ruleset/small-ruleset.yaml");
const SMALL_CATALOG: &str = include_str!("../../../rulesets/small-ruleset/small-catalog.yaml");
const SMALL_DECK_A: &str = include_str!("../../../rulesets/small-ruleset/decks/deck-a.yaml");
const SMALL_DECK_B: &str = include_str!("../../../rulesets/small-ruleset/decks/deck-b.yaml");
const EFFECTS_RULESET: &str =
    include_str!("../../../rulesets/effects-ruleset/effects-ruleset.yaml");
const EFFECTS_CATALOG: &str =
    include_str!("../../../rulesets/effects-ruleset/effects-catalog.yaml");
const EFFECTS_DECK_A: &str = include_str!("../../../rulesets/effects-ruleset/decks/deck-a.yaml");
const EFFECTS_DECK_B: &str = include_str!("../../../rulesets/effects-ruleset/decks/deck-b.yaml");
const RESPONSE_RULESET: &str =
    include_str!("../../../rulesets/response-ruleset/response-ruleset.yaml");
const RESPONSE_CATALOG: &str =
    include_str!("../../../rulesets/response-ruleset/response-catalog.yaml");
const RESPONSE_DECK_A: &str = include_str!("../../../rulesets/response-ruleset/decks/deck-a.yaml");
const RESPONSE_DECK_B: &str = include_str!("../../../rulesets/response-ruleset/decks/deck-b.yaml");
const LEADER_RULESET: &str = include_str!("../../../rulesets/leader-ruleset/leader-ruleset.yaml");
const LEADER_CATALOG: &str = include_str!("../../../rulesets/leader-ruleset/leader-catalog.yaml");
const LEADER_DECK_A: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-a.yaml");
const LEADER_DECK_B: &str = include_str!("../../../rulesets/leader-ruleset/decks/deck-b.yaml");
const DUEL_RULESET: &str = include_str!("../../../rulesets/duel-ruleset/duel-ruleset.yaml");
const DUEL_CATALOG: &str = include_str!("../../../rulesets/duel-ruleset/duel-catalog.yaml");
const DUEL_DECK_A: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-a.yaml");
const DUEL_DECK_B: &str = include_str!("../../../rulesets/duel-ruleset/decks/deck-b.yaml");

const GOLDEN_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");
const REGENERATE_COMMAND: &str =
    "cargo test -p tcg-loader --test golden_records -- --ignored regenerate_golden_records";

/// The nine Golden Games, by name.
const GOLDEN_GAMES: [&str; 9] = [
    "duel-direct-kill",
    "duel-flip-ambush",
    "effects-aura-combat",
    "effects-leader-kill",
    "effects-pausing",
    "leader-life-out",
    "response-fizzle",
    "small-deck-out",
    "small-leader-kill",
];

/// A Golden Game with everything that plays it: its ruleset, its two Deck Lists, its Seed and its
/// script.
struct Case {
    game: GoldenGame,
    ruleset: DeclarativeRuleset,
    decks: Vec<DeckList>,
    /// The first part of its Golden Snapshot when it is not the usual one.
    header: Option<String>,
}

impl Case {
    /// The Game Record of the Game, built from its script, every Action of which is accepted.
    fn record(&self) -> GameRecord {
        let played = play_game(&self.ruleset, &self.decks, &self.game);
        let mut record = GameRecord::new(&self.ruleset, &self.decks, Seed(self.game.seed));
        for (action, _) in &played.steps {
            record.push_accepted(action.clone());
        }
        record
    }
}

fn ruleset(ruleset_yaml: &str, catalog_yaml: &str) -> DeclarativeRuleset {
    let definition = load_ruleset_definition(ruleset_yaml).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, catalog_yaml).expect("the catalog loads");
    DeclarativeRuleset::new(definition, catalog)
}

fn case(
    ruleset: DeclarativeRuleset,
    yamls: [&str; 2],
    name: &'static str,
    seed: u64,
    script: Vec<Action>,
) -> Case {
    Case {
        game: GoldenGame { name, seed, script },
        decks: decks(&ruleset, yamls),
        ruleset,
        header: None,
    }
}

/// The `effects-aura-combat` Game: the Effects Ruleset with the test cards appended to its catalog,
/// and two decks the test builds; its script reads its cards from the Opening Position.
fn aura_combat_case() -> Case {
    let ruleset = ruleset(
        EFFECTS_RULESET,
        &format!("{EFFECTS_CATALOG}\n{}", aura_combat_script::TEST_CARDS),
    );
    let decks: Vec<DeckList> = ["captain_ardel", "frail_leader"]
        .iter()
        .map(|leader| {
            load_deck_list(
                ruleset.definition(),
                ruleset.catalog(),
                &aura_combat_script::deck_yaml(leader),
            )
            .expect("the test deck is legal")
        })
        .collect();
    liveness::assert_live(&ruleset, &decks);
    let opening = ruleset
        .create_game(&decks, Seed(aura_combat_script::SEED))
        .expect("the test decks create a game")
        .opening
        .state;
    let (script, ..) = aura_combat_script::script(&opening);
    Case {
        game: GoldenGame {
            name: aura_combat_script::NAME,
            seed: aura_combat_script::SEED,
            script,
        },
        ruleset,
        decks,
        header: Some(aura_combat_script::header()),
    }
}

fn cases() -> Vec<Case> {
    let small = || ruleset(SMALL_RULESET, SMALL_CATALOG);
    let effects = || ruleset(EFFECTS_RULESET, EFFECTS_CATALOG);
    let duel = || ruleset(DUEL_RULESET, DUEL_CATALOG);
    let small_decks = [SMALL_DECK_A, SMALL_DECK_B];
    let effects_decks = [EFFECTS_DECK_A, EFFECTS_DECK_B];
    let duel_decks = [DUEL_DECK_A, DUEL_DECK_B];
    vec![
        case(
            duel(),
            duel_decks,
            duel_script::DIRECT_KILL_NAME,
            duel_script::DIRECT_KILL_SEED,
            duel_script::direct_kill_script(),
        ),
        case(
            duel(),
            duel_decks,
            duel_script::FLIP_AMBUSH_NAME,
            duel_script::FLIP_AMBUSH_SEED,
            duel_script::flip_ambush_script(),
        ),
        aura_combat_case(),
        case(
            effects(),
            effects_decks,
            effects_script::LEADER_KILL_NAME,
            effects_script::LEADER_KILL_SEED,
            effects_script::leader_kill_script(),
        ),
        case(
            effects(),
            effects_decks,
            effects_script::PAUSING_NAME,
            effects_script::PAUSING_SEED,
            effects_script::pausing_script(),
        ),
        case(
            ruleset(LEADER_RULESET, LEADER_CATALOG),
            [LEADER_DECK_A, LEADER_DECK_B],
            leader_script::NAME,
            leader_script::SEED,
            leader_script::script(),
        ),
        case(
            ruleset(RESPONSE_RULESET, RESPONSE_CATALOG),
            [RESPONSE_DECK_A, RESPONSE_DECK_B],
            response_fizzle_script::NAME,
            response_fizzle_script::SEED,
            response_fizzle_script::script(),
        ),
        case(
            small(),
            small_decks,
            small_deck_out_script::NAME,
            small_deck_out_script::SEED,
            small_deck_out_script::script(),
        ),
        case(
            small(),
            small_decks,
            small_leader_kill_script::NAME,
            small_leader_kill_script::SEED,
            small_leader_kill_script::script(),
        ),
    ]
}

fn path_of(name: &str, extension: &str) -> String {
    format!("{GOLDEN_DIR}/{name}.{extension}")
}

fn read_committed(name: &str, extension: &str) -> String {
    let path = path_of(name, extension);
    std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!("{path} cannot be read ({error}); write it with:\n  {REGENERATE_COMMAND}")
    })
}

/// The Golden Snapshot text of the Game as Replay of `record` produces it.
fn replayed_snapshot(case: &Case, record: &GameRecord) -> String {
    let replay = case.ruleset.replay(record).expect("the record replays");
    let played = Played {
        name: case.game.name,
        seed: record.seed().0,
        creation: replay.creation.opening.trace.events().to_vec(),
        steps: record
            .actions()
            .iter()
            .zip(&replay.traces)
            .map(|(action, trace)| (action.clone(), trace.events().to_vec()))
            .collect(),
        final_state: replay.state,
    };
    match &case.header {
        Some(header) => render_with_header(&played, header),
        None => render(&played),
    }
}

#[test]
fn each_golden_record_reads_writes_back_byte_identical_and_replays_to_its_golden_trace() {
    let cases = cases();

    // The nine Golden Games are the nine Golden Snapshots no Player observed.
    let names: Vec<&str> = cases.iter().map(|case| case.game.name).collect();
    assert_eq!(names, GOLDEN_GAMES);
    let mut snapshots: Vec<String> = std::fs::read_dir(GOLDEN_DIR)
        .expect("the golden directory is read")
        .map(|entry| {
            entry
                .expect("an entry of the golden directory")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|file| file.ends_with(".trace") && !file.contains(".observed-by-"))
        .map(|file| file.trim_end_matches(".trace").to_string())
        .collect();
    snapshots.sort();
    assert_eq!(snapshots, GOLDEN_GAMES);

    for case in &cases {
        let name = case.game.name;
        let text = read_committed(name, "record.json");
        let record = read_game_record(&text, &case.ruleset)
            .unwrap_or_else(|error| panic!("the Golden Record of {name} does not read: {error}"));

        // Reading and writing is the identity on the bytes.
        assert_eq!(write_game_record(&record), text, "{name}: written back");
        // The record is the Game the script plays.
        assert_eq!(record, case.record(), "{name}: the record of its script");
        // Replay of what was read reproduces the Golden Snapshot.
        let trace = read_committed(name, "trace");
        assert_eq!(
            replayed_snapshot(case, &record),
            trace,
            "{name}: Replay of its record against its Golden Snapshot"
        );
    }
}

/// Rewrites the nine Golden Records. Run it on purpose, and read the diff before committing it.
/// It touches no `.trace` file.
#[test]
#[ignore = "deliberate update: rewrites the golden records"]
fn regenerate_golden_records() {
    for case in cases() {
        std::fs::write(
            path_of(case.game.name, "record.json"),
            write_game_record(&case.record()),
        )
        .expect("the Golden Record is written");
    }
}
