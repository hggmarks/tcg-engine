//! The eight committed Golden Records (ADR-0055) with the ruleset each is read with, for the tests
//! that corrupt them (`wire_mutants.rs`, `wire_error_order.rs`). The ruleset of `effects-aura-combat`
//! is the Effects Ruleset with the test cards appended, as `golden_records.rs` builds it.

use tcg_engine::declarative::DeclarativeRuleset;
use tcg_loader::{load_card_catalog, load_ruleset_definition};

const SMALL_RULESET: &str = include_str!("../../../../rulesets/small-ruleset/small-ruleset.yaml");
const SMALL_CATALOG: &str = include_str!("../../../../rulesets/small-ruleset/small-catalog.yaml");
const EFFECTS_RULESET: &str =
    include_str!("../../../../rulesets/effects-ruleset/effects-ruleset.yaml");
const EFFECTS_CATALOG: &str =
    include_str!("../../../../rulesets/effects-ruleset/effects-catalog.yaml");
const AURA_COMBAT_CARDS: &str = include_str!("scripts/aura_combat_cards.yaml");
const RESPONSE_RULESET: &str =
    include_str!("../../../../rulesets/response-ruleset/response-ruleset.yaml");
const RESPONSE_CATALOG: &str =
    include_str!("../../../../rulesets/response-ruleset/response-catalog.yaml");
const DUEL_RULESET: &str = include_str!("../../../../rulesets/duel-ruleset/duel-ruleset.yaml");
const DUEL_CATALOG: &str = include_str!("../../../../rulesets/duel-ruleset/duel-catalog.yaml");

/// The directory of the committed goldens.
pub const GOLDEN_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");

/// A Golden Record: the name of its Golden Game, its committed text, and the ruleset it is read with.
pub struct GoldenRecord {
    pub name: &'static str,
    pub text: String,
    pub ruleset: DeclarativeRuleset,
}

fn ruleset(ruleset_yaml: &str, catalog_yaml: &str) -> DeclarativeRuleset {
    let definition = load_ruleset_definition(ruleset_yaml).expect("the ruleset loads");
    let catalog = load_card_catalog(&definition, catalog_yaml).expect("the catalog loads");
    DeclarativeRuleset::new(definition, catalog)
}

/// The eight Golden Records, in the alphabetical order of their names.
pub fn golden_records() -> Vec<GoldenRecord> {
    let small = || ruleset(SMALL_RULESET, SMALL_CATALOG);
    let effects = || ruleset(EFFECTS_RULESET, EFFECTS_CATALOG);
    let duel = || ruleset(DUEL_RULESET, DUEL_CATALOG);
    let aura = || {
        ruleset(
            EFFECTS_RULESET,
            &format!("{EFFECTS_CATALOG}\n{AURA_COMBAT_CARDS}"),
        )
    };
    let response = || ruleset(RESPONSE_RULESET, RESPONSE_CATALOG);
    let rulesets: [(&'static str, DeclarativeRuleset); 8] = [
        ("duel-direct-kill", duel()),
        ("duel-flip-ambush", duel()),
        ("effects-aura-combat", aura()),
        ("effects-leader-kill", effects()),
        ("effects-pausing", effects()),
        ("response-fizzle", response()),
        ("small-deck-out", small()),
        ("small-leader-kill", small()),
    ];
    rulesets
        .into_iter()
        .map(|(name, ruleset)| {
            let path = format!("{GOLDEN_DIR}/{name}.record.json");
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{path} cannot be read: {error}"));
            GoldenRecord {
                name,
                text,
                ruleset,
            }
        })
        .collect()
}
