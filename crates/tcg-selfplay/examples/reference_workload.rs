//! The Reference Workload of the test-time budget (ticket #188, ADR-0080): a fixed piece of work
//! shaped like the self-play harness, timed on the CI runner beside the `selfplay` test binary so
//! that a slow runner is not read as slow code. It uses nothing of this repository: std only, one
//! thread, no clock, no input, and the same checksum on every run.
//!
//! Changing this file, or the profile `cargo test` builds it with, changes how long it takes and so
//! invalidates the budget: measure both again and give the reason in an ADR.

use std::collections::BTreeMap;

/// The number of steps, chosen for about 5 s for one copy alone on the development machine.
const STEPS: u64 = 100_000;
const CARDS: u64 = 128;
/// The Events kept: each step copies and folds them all, as the harness copies and folds the Events
/// of a Game so far.
const EVENTS: usize = 600;

#[derive(Clone)]
struct Card {
    definition: String,
    zone: u64,
    state: Vec<(String, u64)>,
}

#[derive(Clone)]
struct Moved {
    card: u64,
    zone: u64,
    definition: String,
}

/// The FNV-1a step.
fn mixed(checksum: u64, value: u64) -> u64 {
    (checksum ^ value).wrapping_mul(0x0000_0100_0000_01b3)
}

/// The xorshift step.
fn next(random: u64) -> u64 {
    let random = random ^ (random << 13);
    let random = random ^ (random >> 7);
    random ^ (random << 17)
}

fn main() {
    let mut cards: BTreeMap<u64, Card> = (0..CARDS)
        .map(|id| {
            let card = Card {
                definition: format!("card_{id}"),
                zone: id % 8,
                state: vec![("tapped".to_owned(), 0), ("boosts".to_owned(), 0)],
            };
            (id, card)
        })
        .collect();
    let mut events: Vec<Moved> = Vec::new();
    let mut random = 0x9e37_79b9_7f4a_7c15;
    let mut checksum = 0xcbf2_9ce4_8422_2325;
    for _ in 0..STEPS {
        random = next(random);
        // A new state from the old one, with one card moved.
        let mut after = cards.clone();
        let moved = random % CARDS;
        if let Some(card) = after.get_mut(&moved) {
            card.zone = (card.zone + 1 + (random >> 32) % 7) % 8;
            for (_, value) in &mut card.state {
                *value = value.wrapping_add(1);
            }
            events.push(Moved {
                card: moved,
                zone: card.zone,
                definition: card.definition.clone(),
            });
        }
        if events.len() > EVENTS {
            events.remove(0);
        }
        // The Events copied and folded into where each card is.
        let mut zones: BTreeMap<u64, (u64, String)> = BTreeMap::new();
        for event in events.clone() {
            zones.insert(event.card, (event.zone, event.definition));
        }
        for (card, (zone, definition)) in &zones {
            checksum = mixed(mixed(checksum, *card), *zone);
            checksum = mixed(checksum, definition.len() as u64);
        }
        cards = after;
    }
    for card in cards.values() {
        let sum = card.state.iter().map(|(_, value)| *value).sum();
        checksum = mixed(mixed(checksum, card.zone), sum);
    }
    println!("reference workload checksum {checksum:016x}");
}
