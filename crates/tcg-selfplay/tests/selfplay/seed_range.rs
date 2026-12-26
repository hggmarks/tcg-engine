//! The Seed Range mechanism shared by the Effects, Response and Duel 1,000-Seed tests (ADR-0040,
//! ADR-0046, amended by ADR-0053): the pinned Seeds are split into `PARTS` contiguous Seed Ranges,
//! one test each, run on parallel threads by the test harness. Each range is a pure function of its
//! Seeds, played at most once per test process, by whichever test reaches it first, while any other
//! caller waits. Test scaffolding only; no engine state.
//!
//! What a range checks per Game, and what it counts, stays in each ruleset's file: this module is
//! the arithmetic of the ranges, the write-once cache and the shape of what a range gives.

use std::ops::Range;
use std::sync::OnceLock;

/// The number of Seed Ranges the pinned Seeds are split into. Chosen by measurement (ADR-0045).
/// The part tests are written by hand for four ranges: changing it means renaming them.
pub const PARTS: usize = 4;

/// The Seeds of Seed Range `part` of `total` Seeds: `part * LEN .. (part + 1) * LEN`, contiguous
/// and in order, with `LEN = total / PARTS`. `total` must be a multiple of `PARTS`
/// ([`the_seed_ranges_partition_total_seeds_evenly`] shows it for the pinned Seeds).
pub fn seeds_of_range(total: u64, part: usize) -> Range<u64> {
    let len = total / (PARTS as u64);
    let part = part as u64;
    part * len..(part + 1) * len
}

/// What one Seed Range's Games gave, computed once per test process (ADR-0040). `U` is the
/// ruleset's coverage counts of the range, summed.
pub struct SeedRangePlay<U> {
    /// One line per failed check.
    pub failures: Vec<String>,
    /// The most Actions of any Game of the range.
    pub longest: usize,
    /// The `digest_line` of every Seed of the range, in Seed order.
    pub digests: Vec<String>,
    /// The coverage counts of the range's Games, summed.
    pub used: U,
    /// The Game Records round-tripped over the Wire Format (`record_round_trip_failure`): one per
    /// Game that ended, whatever the answer; a round trip that fails is also a line of `failures`.
    pub round_trips: usize,
}

/// A write-once cache of the `PARTS` Seed Ranges of one ruleset's `total` pinned Seeds.
pub struct SeedRangeCache<P> {
    total: u64,
    parts: [OnceLock<P>; PARTS],
}

impl<P> SeedRangeCache<P> {
    /// A cache for `total` pinned Seeds. `total` must be a multiple of `PARTS`: the check runs at
    /// compile time for each `static` cache (ADR-0040's "the count divides 1,000" guard).
    pub const fn new(total: u64) -> Self {
        assert!(
            total.is_multiple_of(PARTS as u64),
            "the Seed Ranges partition the pinned Seeds evenly"
        );
        Self {
            total,
            parts: [const { OnceLock::new() }; PARTS],
        }
    }

    /// The play of Seed Range `part`: `play` runs with the range's Seeds the first time any caller
    /// asks, and every later caller reads the same value. A `part` past the last range is a
    /// programming error of the test that asks.
    pub fn get(&'static self, part: usize, play: impl FnOnce(Range<u64>) -> P) -> &'static P {
        self.parts
            .get(part)
            .unwrap_or_else(|| panic!("Seed Range {part} does not exist: there are {PARTS}"))
            .get_or_init(|| play(seeds_of_range(self.total, part)))
    }
}

/// Every Seed Range of one joining test, asked for from the last to the first and returned in Seed
/// order. The range tests start from the first range on other threads, and a test thread blocks on
/// a range that another thread is computing: a joining test that asked in the same order would
/// wait for them.
pub fn every_range<P>(range: impl FnMut(usize) -> P) -> Vec<P> {
    let mut parts: Vec<P> = (0..PARTS).rev().map(range).collect();
    parts.reverse();
    parts
}

/// The ranges cover `0..total` once, in order, none empty: the property the joining tests of each
/// ruleset assert for its pinned Seeds.
pub fn assert_ranges_cover_once(total: u64) {
    let mut next = 0;
    for part in 0..PARTS {
        let seeds = seeds_of_range(total, part);
        assert_eq!(
            seeds.start, next,
            "the Seed Range {part} starts where the last one ended"
        );
        assert!(
            seeds.start < seeds.end,
            "the Seed Range {part} is not empty"
        );
        next = seeds.end;
    }
    assert_eq!(next, total, "the Seed Ranges end at the last pinned Seed");
}

#[test]
fn the_seed_ranges_partition_total_seeds_evenly() {
    assert!(1000u64.is_multiple_of(PARTS as u64));
    assert_eq!(seeds_of_range(1000, 0), 0..250);
    assert_eq!(seeds_of_range(1000, 3), 750..1000);
    assert_ranges_cover_once(1000);
}

#[test]
fn a_joining_test_asks_for_the_seed_ranges_last_to_first_and_reads_them_in_seed_order() {
    let mut asked = Vec::new();
    let parts = every_range(|part| {
        asked.push(part);
        part * 10
    });
    assert_eq!(asked, [3, 2, 1, 0], "the order the ranges are asked for");
    assert_eq!(
        parts,
        [0, 10, 20, 30],
        "the order the joining test reads them"
    );
}

#[test]
fn a_seed_range_is_played_once_and_read_by_every_caller() {
    static CACHE: SeedRangeCache<u64> = SeedRangeCache::new(1000);
    let first = CACHE.get(1, |seeds| seeds.start);
    let second = CACHE.get(1, |_| unreachable_in_test());
    assert_eq!(*first, 250);
    assert!(std::ptr::eq(first, second), "one value per range");
}

fn unreachable_in_test() -> u64 {
    panic!("a played range is not played again")
}
