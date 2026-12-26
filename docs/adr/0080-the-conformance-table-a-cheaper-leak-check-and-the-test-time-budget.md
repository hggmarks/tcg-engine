# The conformance table, a cheaper leak check and the test-time budget

Amends ADR-0020 and ADR-0053 (the Response, Duel and Leader Observation Subsets are no longer one test each, and ADR-0053's "not split"), ADR-0031 (what observing costs, and the test profile), ADR-0040 and ADR-0046 (the order in which a joining test asks for the Seed Ranges), ADR-0058 (the test profile, what the budget job runs and measures, and the budget), ADR-0060 (the optimisation level of `tcg-wasm` and `tcg-loader` under `cargo test`), ADR-0069 (the Leader replay from the wire runs in Seed Ranges), ADR-0073 (the budget, and what a run over it requires), ADR-0074, ADR-0075 and ADR-0076 (the budget; this is the follow-up ADR that ADR-0076 asks for) and ADR-0078 (the `mutants` profile sets every override of `test` back). Ticket [69] (#188) of the Phase L roadmap #187. No rule of play, card, catalog, deck, Self-Play Pin, Golden Snapshot, digest, Golden Record or golden Observed Step file changes, nothing under `src/` changes and no dependency is added.

**1. The Conformance Table.** `rulesets/leader-ruleset/conformance.md` has one row for each section of the Comprehensive Rules (version 1.2.2) that states a rule of play: the section number, the rule in this repository's words (the text of the rules does not enter the repository), a status, the roadmap ticket where one owns it, and the tests or the reason. The statuses are done (the rule holds and the named tests show it), different on purpose (with the reason) and deferred (with the ticket). A row stands for the subsections of its section as long as none of them has a row or a place in the list of sections without one. That list, below the table, holds the numbers of sections that define a word, describe the print of a card or repeat another section. The table holds 283 rows (108 done, 8 different on purpose, 167 deferred) and lists 67 numbers. The Trigger Cap (11-1) is different on purpose (roadmap #187), and so is that a Player cannot reorder their own trash (3-5-2), a difference recorded here for the first time. A done row names one or more tests as `file_stem::test_name`; a test on another ruleset may show a rule of the engine that the Leader Ruleset uses. `tests/conformance_table.rs` checks the shape of each row, that no section is in it twice, that no number is skipped among the subsections of one section without a row or a place in the list, and that each named test is a `#[test]` of that file that is not ignored. **It does not check that the table is complete:** a missing last subsection is not seen, nor a section whose subsections are all absent. That, and that a named test shows the sentence, stay in review.

**2. Cheaper self-play, strictly equivalent.** No test, Seed Range, Seed or check is removed, and every coverage count, Self-Play Pin and digest is unchanged. In this order:
- **(a)** The Response, Duel and Leader Observation Subsets and the Leader replay from the wire are each played in four Seed Ranges, one test each, and the test over Seeds `0..100` joins them with the same exact counts.
- **(b)** The leak check folds each Viewer's Hidden Cards as the Events of each step arrive (`HiddenCardsFold`; the computation from every earlier Event is kept as the oracle of a test), and `replay_observed_step` takes the relabelled Events by value instead of copying the Event list. The Relabelling keeps its draws, their order and a fresh Relabelled Game at every step for each Viewer: digests of the relabelled Events, states and Observed Steps, taken before the change, pin that.
- **(c)** The test profile builds the six packages of ADR-0058 and ADR-0060 at `opt-level = 3` with `codegen-units = 1`. Overflow checks and debug assertions stay on, and `[profile.mutants]` sets each override back, so it builds as before.
- **(d)** The joining tests ask for the Seed Ranges from the last to the first and merge them in Seed order (`every_range`). A test thread blocks on a range that another thread is computing, and the range tests start from the first one.
- **(e)** The budget script, and nothing else, runs the binary with `--test-threads=16` (`selfplay_test_threads`), for the same reason: with a thread per core, a blocked thread leaves its core idle. A fixed number also keeps how the binary is run independent of the runner's core count. **This makes the same tests finish sooner and makes none of them cheaper**; the figures below separate the two.

**Figures, on the development machine** (12 threads, the built binary alone, the minimum of two runs):

| state, 12 threads, incremental compilation | wall s, two runs | minimum |
|---|---|---|
| `main` (f2e34ae) | 146.5, 155.8 | **146.5** |
| (a) | 114.8, 114.0 | **114.0** |
| (a), (b) | 107.7, 111.3 | **107.7** |
| (a) to (c) | 105.6, 100.3 | **100.3** |

(c) pays for itself in the build as well. With incremental compilation off, as CI builds, a clean `cargo test --workspace --no-run` on four cores took 290 s before (c) and 220 s with it (one build each), and the binary 103.8 s before (c) and 97.6 s with it (minima of 108.2, 103.8 and 99.8, 97.6). A rebuild after one edit of the engine took 84 s before and 30 s with it (one run each).

The state after (a) to (e) against `main`, both built with incremental compilation off:

| test threads | `main` wall s | branch wall s | `main` CPU s | branch CPU s |
|---|---|---|---|---|
| 12, the default | 137.8, 148.8 → **137.8** | 93.9, 93.5 → **93.5** | 721, 788 | 843, 837 |
| 16 | 148.3, 144.1 → **144.1** | 90.4, 92.5 → **90.4** | 903, 834 | 990, 1027 |

(d) and (e) were chosen with the binary held to four of the cores (`taskset`, one run each): `main` 191.1 s; (a) to (c) 183.7 s; with (e) 142.6 s; with (d) 152.3 s; with both 143.5 s.

**Figures, on the CI runner** (4 cores). Each job ran everything it compares on one runner. First matrix, ten jobs, the state after (a) to (c), against `main` (f2e34ae), default threads, wall seconds (CPU seconds are user plus system):

| job | reference before | reference after | `main` wall | `main` CPU | branch wall | branch CPU |
|---|---|---|---|---|---|---|
| 1 | 11.7 | 11.5 | 169.9 | 486 | 151.3 | 431 |
| 2 | 8.2 | 8.1 | 114.9 | 333 | 105.8 | 295 |
| 3 | 10.8 | 11.2 | 151.6 | 444 | 140.0 | 391 |
| 4 | 8.2 | 8.0 | 116.5 | 332 | 105.1 | 293 |
| 5 | 8.9 | 8.7 | 127.2 | 359 | 114.3 | 315 |
| 6 | 11.3 | 10.7 | 152.6 | 441 | 139.6 | 392 |
| 7 | 10.8 | 10.5 | 171.7 | 491 | 157.1 | 432 |
| 8 | 10.9 | 10.7 | 181.0 | 506 | 158.6 | 450 |
| 9 | 7.5 | 7.4 | 119.8 | 335 | 107.5 | 294 |
| 10 | 6.4 | 6.0 | 103.9 | 288 | 92.5 | 253 |

The median was 139.4 s for `main` and 127.0 s for the branch, 9% less, with 12% less CPU (400 s against 353 s): (a) shortens the critical path, which 12 threads wait for and 4 cores mostly do not. That led to (d) and (e). Second matrix, ten jobs, the state after (a) to (e):

| job | five reference times, s (between the runs) | `main`, default | `main`, 16 | branch, default | branch, 16 |
|---|---|---|---|---|---|
| 1 | 8.13, 8.04, 8.04, 8.02, 8.02 | 115.9 (334) | 119.7 (367) | 94.9 (322) | 89.2 (352) |
| 2 | 10.88, 11.16, 10.70, 10.72, 10.72 | 153.3 (446) | 154.9 (481) | 128.1 (431) | 120.8 (475) |
| 3 | 10.87, 10.79, 10.70, 10.71, 10.66 | 157.0 (448) | 147.1 (486) | 127.1 (439) | 121.0 (474) |
| 4 | 11.62, 11.50, 11.52, 11.45, 11.43 | 169.1 (485) | 170.8 (534) | 143.7 (489) | 137.4 (544) |
| 5 | 8.16, 8.03, 7.96, 8.00, 7.94 | 115.7 (333) | 117.2 (364) | 93.9 (326) | 91.0 (360) |
| 6 | 8.01, 8.00, 7.99, 7.97, 8.02 | 118.4 (335) | 116.4 (356) | 95.2 (323) | 88.9 (352) |
| 7 | 10.80, 10.86, 10.67, 10.78, 10.73 | 157.7 (450) | 148.1 (488) | 127.7 (437) | 121.4 (477) |
| 8 | 11.31, 10.64, 10.65, 10.72, 10.69 | 152.7 (442) | 148.7 (484) | 128.1 (435) | 121.2 (477) |
| 9 | 8.09, 7.95, 7.99, 7.96, 7.96 | 118.6 (334) | 118.9 (363) | 96.0 (320) | 88.5 (350) |
| 10 | 10.87, 10.87, 10.73, 11.17, 10.68 | 154.4 (445) | 154.9 (477) | 129.1 (432) | 121.1 (474) |
| median wall | | 153.0 | 147.6 | 127.4 | 120.9 |
| spread of wall | | 1.462 | 1.468 | 1.530 | 1.553 |
| median CPU | | 443 | 479 | 431 | 474 |

Wall seconds, CPU seconds (user plus system) in parentheses. **Like for like the branch is 17% below `main` with the default threads (153.0 to 127.4 s) and 18% below with 16 (147.6 to 120.9 s).** The thread count alone takes `main` 4% down and the branch 5%: that part is not cheaper tests. The CPU seconds are within 3% of `main`'s at the same thread count, but on these hyperthreaded runners they rise when more threads are busy at once (the local figures at 12 and at 16 threads show the same), so they do not measure the work: (d) keeps more threads busy than the state of the first matrix, whose branch used 12% less CPU than `main`.

Peak resident memory of the binary alone, on the development machine: 46 MB with 16 threads, 41 MB with its 12 threads by default and 30 MB with 4. On the runners (16 GB) the run of `cargo test` peaked at 51 MB with 16 and 37 MB by default. That is far under half of a runner's memory, so 16 it is.

**Refused.** The incremental Relabelled Game of ADR-0031 (one Relabelling kept across the steps of a Game): it would weaken the leak check, which draws a fresh one at every step, so it stays the open item it is. Fewer Seeds or Seed Ranges. Any change of the engine.

**3. A time that depends less on the runner.** `crates/tcg-selfplay/examples/reference_workload.rs` is the **Reference Workload**: std only, one thread, no clock, no code of this repository, shaped like the harness (a `BTreeMap` cloned and Events copied and folded at every step), about 5 s for one copy alone on the development machine, and it prints a checksum. The budget script runs one copy per core just before the binary and just after it, never beside it. The copies are one per core, unlike the binary's fixed 16 threads, so R holds for runners with as many cores as the ones measured (4; on the 12-thread development machine 12 copies take 18 s): a runner with another core count needs both numbers measured again. Changing the file, or the profile `cargo test` builds it with, invalidates the budget.

**The choice.** The rule: gate on the normalised time, `measured x R / reference`, if the spread (largest over smallest of the ten jobs) of wall over reference is at most 1 plus 60% of what the spread of wall is above 1, and else on the wall time, the minimum of up to three runs. For the branch at 16 threads the spread of wall, 1.553, allows 1.332, and wall over reference has **1.084** (the first matrix, default threads: 1.714 allows 1.428; the branch had 1.183 and `main` 1.216), so it is the normalised time. The reference of a job is the mean of the times just before and just after the binary, and R is their median in the second matrix, **10695 ms**. The ten normalised times run from 118.5 to 128.4 s, median 120.6 s. **The Test-Time Budget is 185 s**: 1.5 times the median, rounded up to 5 s, and above the largest of the ten. The file holds the budget and R. 185 s of a normalised time is not the 175 s of wall time it replaces: on a runner whose reference takes 8.0 s it allows about 138 s of wall time, on one that takes 11.4 s about 197 s.

**The CI budget job can read above the matrix.** Of the first four runs of the PR, the first three gave 132.0 s (81,415 ms at a reference of 6,598 ms), 136.3 s (116,114 ms at 9,110 ms) and 137.9 s (116,333 ms at 9,023 ms), all above the ten of the matrix: their median, 136.3 s, is about 13% above the matrix's 120.6 s. The fourth, 119.7 s (90,062 ms at 8,046 ms, on an AMD EPYC 9V74), is inside the matrix's range, so the offset is not constant. The cause is not known: runner hardware is likely, not proven. On the first three runs the margin of 185 s is 1.36 times their median and 1.34 times the worst of them, not 1.5 times. The job prints the CPU model of its runner before it measures (its step `CPU model of the runner`, which cannot fail the job), so that later runs can settle the cause.

ADR-0076 asks for a follow-up ADR if the CI job of its pull request reports more than 175 s. The job of PR #186 (#175), which changes no Rust source, measured 180 s at head 57773af with every test passing, and 153 s when it was run again (#138). This ADR is that follow-up.

The arithmetic and the decision are the function `judge` of `.github/scripts/selfplay-time-budget.sh`, which compares milliseconds by multiplication, so nothing is rounded in favour of the run; its cases are `.github/scripts/selfplay-time-budget.test.sh`, a step of the CI job. **A run over the budget is answered by making the tests cheaper, or by raising the budget in an ADR, never by re-running the job by hand.**

**Conflicts, amended in place.** ADR-0020, ADR-0031, ADR-0040, ADR-0046, ADR-0053, ADR-0058, ADR-0060, ADR-0069, ADR-0073, ADR-0074, ADR-0075, ADR-0076 and ADR-0078 carry an `Amended by ADR-0080:` line under their titles and a marker where each statement stands. ADR-0048 reports what the leak check cost in its own ticket and leaves a listing that is not repeated open; it is unchanged, as are the Seeds of the Seed Ranges of the 1,000-Seed tests (ADR-0040, ADR-0045, ADR-0046). `CONTEXT.md` (*Observation Subset*, *Hidden Cards*, *Seed Range*, *Test-Time Budget*, new *Conformance Table* and *Reference Workload*), `docs/guardrails.md` (the rows of the test-time budget and of the Conformance Table) and `tests/guardrail_registry.rs` are updated.

**Amended phrases.**
- ADR-0031: "it is not optimised here"
- ADR-0040: "The joining test reads the ranges in index order"
- ADR-0040: "usually range 0, and all of them under a name filter"
- ADR-0046: "The joining test reads the ranges in index order"
- ADR-0053: "it is not split"
- ADR-0058: "times only the run of the built binary"
- ADR-0060: "gets `opt-level = 2` under `cargo test`"
- ADR-0069: "a Leader row of `wire_replay.rs`"
- ADR-0073: "a run over 145 s is answered by raising the budget by an ADR"
- ADR-0074: "The **Test-Time Budget is raised to 175 s**"
- ADR-0075: "The **Test-Time Budget stays 175 s**"
- ADR-0076: "the budget is raised by a follow-up ADR with that measurement"
- ADR-0078: "`serde_json` stays at 2 by inheritance"

**Status**: accepted
