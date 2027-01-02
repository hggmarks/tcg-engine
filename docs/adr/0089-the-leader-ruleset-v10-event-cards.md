# The Leader Ruleset v10: Event cards

Amended by ADR-0102: the Leader Ruleset is v15: an Event card has colours and types, which were out of scope here (marked where the clauses stand).

Amended by ADR-0098: the Leader Ruleset is v13: effects react to using an Event card, and the battle ends through `battle_end` (marked where the clauses stand).

Amended by ADR-0091: the Leader Ruleset is v11, with [Trigger]; the figures of the net and the Seed are re-measured (marked where the clauses stand).

Amends ADR-0069 (the card types of a deck and its out-of-scope "events and non-creature cards"), ADR-0074 (the actions of the window `battle` and its out-of-scope "counter event cards"), ADR-0075 and ADR-0076 (no attack Fizzles), ADR-0083 (what sets `block_step_over` and what declines the block), ADR-0084 (the card types of a deck and its out-of-scope clause naming [76]), ADR-0085 (its out-of-scope clause naming [76]) and ADR-0087 (the version, the coverage table, the longest Game, the Golden Game's Seed, the Seeds of the Local Game test, the Observation Subset, what places the Life Cards and its out-of-scope clause naming [76]). Builds on ADR-0088 (the effects of an action that Fizzles), ADR-0037 (the Stack and the Response Window), ADR-0086 (Lasting Effects), ADR-0034 (a Card Choice with no candidate skips the rest of the `do`) and ADR-0080 (the Conformance Table and the Test-Time Budget). Ticket [76] (#195) of the Phase L roadmap #187. The Small, Effects, Response and Duel Rulesets, catalogs, decks, pins, Golden Games, Golden Records and Golden Observed Steps are byte-identical after this ticket.

**Decision.** The Leader Ruleset is v10 (`meta.version: 10`, the catalog's `ruleset_version: 10`). *(Amended by ADR-0091: it is v11 now.)* It gains the card type `event_card` (`name`, `cost`, `main_timing`, `counter_timing`; no instance state; card effects) *(Amended by ADR-0102: and, in v15, the Enum Sets `colours` and `types`)*, which the main deck admits, and the actions `use_event_card` and `counter_with_event_card`. In prose it is always an *Event card*; an **Event** is the engine's fact.

**The effect of an Event card** is a Triggered Card Effect `on: { moved: { from: hand, to: trash } }`. Using the card is the only thing that moves it that way. `on: { enter: trash }` would be wrong: a Life card that a [Banish] hit sends to the trash enters it too. In v10 nothing else moves a card from the hand to the trash; a ticket that brings discarding ([83]) must tell the two apart.

**[Main].** `use_event_card` is a Main Phase action: it rests DON!! cards as the card's cost, moves the card to the trash, and the effect resolves in the same transition, pausing at its Card Choice. So the card is in the trash before the effect starts.

**[Counter].** `counter_with_event_card` is an action of the window `battle`: its cost rests the DON!! cards, moves the card to the trash and sets `block_step_over`, so the effect resolves **as the card is used**, before the attacker has Priority. The item the action pushes has `effects: []`, and the attacker's `Pass` takes it off. A Character counter instead adds its power at the attacker's `Pass`. The two differ in timing and in no result, since nothing of either Player happens between them; the engine needs no way to hold a trigger until an item resolves.

**Leaving the Battle.** A [Counter] effect may make the attacker or the target leave (`undertow`, `vanishing_act`). The attack then Fizzles at the defender's `Pass`: no comparison is made, and `on_fizzle` (ADR-0088) runs the four steps that end a resolved attack, which end the `battle` effects and clear the two Battle states. *(Amended by ADR-0098: in v13 it reaches `battle_end` before them)* The **Counter Step ends with the defender's Pass**: until then the defender may still counter, to no effect on the battle. A card that leaves and is neither attacker nor target changes nothing of the attack.

**No Candidate.** An Event card may be used when its effect finds no Candidate: the cost is paid, the card is in the trash and the rest of the effect is skipped (ADR-0034). No Action reads ahead whether an effect can do something.

**The cards** are five, with our own names. [Main]: `ember_volley` (cost 3, K.O. an opponent's Character of 4000 power or less, not one under `be_koed`) and `scouts_ledger` (cost 1, draw 2). [Counter]: `shield_hymn` (cost 1, the defender's Leader or a Character +4000 during this battle), `undertow` (cost 2, an opponent's Character of cost 4 or less returns to its owner's hand) and `vanishing_act` (cost 1, one of the defender's Characters returns to their hand). A card with both timings is not planned yet.

**The decks** stay at 50 with at most 4 of each. Deck A takes two each of `ember_volley`, `shield_hymn` and `undertow` in place of one each of `pebble_imp`, `thistle_fox`, `herald_finch`, `banner_squire`, `mist_adder` and `cinder_shrike`. Deck B takes two each of `vanishing_act`, `shield_hymn` and `scouts_ledger` in place of one each of `herald_finch`, `raider_wolf`, `mist_adder`, `cinder_shrike`, `dune_jackal` and `twin_boar`. The six cards of each are listed together, in deck A right after `twin_boar` and in deck B right after `cinder_shrike`. The deck is shuffled, so only for a given Seed does the order of a list decide which cards are dealt to the Life area, and the place in the list was chosen: with the Event cards listed last the count `end_phases_ending_turn_effects_of_both_players`, which is rare, was 0 over the 1,000 Seeds (1 over v9), and as shipped it is 3. No rule depends on the order.

**The net over v10.** `LeaderUse` gains `main_event_cards_used`, `counter_event_cards_used`, `battles_with_event_card_and_character_counters`, `event_card_kos`, `battles_ended_by_a_leaving_attacker` and `battles_ended_by_a_leaving_target`, each at least 1, and `fizzled_attacks` is asserted at least 1 and no longer 0. Two checks walk every GameState: with an empty Stack in a Game that is not over, neither Player's `attacking` or `block_step_over` is true; and an Event card is only ever in the deck, the hand, the Life area or the trash. *(Amended by ADR-0091: or the Damage Area or the Trigger Area.)* Over the 1,000 pinned Seeds (`LeaderUse`, the Uniform Random Policy, the decks as shipped; asserted whole): *(Amended by ADR-0091: the table of v11 is there.)*

| Count | Over Seeds 0..1000 |
|---|---|
| `character_plays` | 10,108 |
| `character_attacks_character` | 2,663 |
| `character_attacks_leader` | 7,680 |
| `leader_attacks_character` | 2,358 |
| `leader_attacks_leader` | 6,429 |
| `ties` | 3,244 |
| `failed_attacks` | 7,175 |
| `life_cards_moved` | 7,275 |
| `don_given_to_leader` | 26,651 |
| `don_given_to_character` | 34,641 |
| `given_don_decided_attacks` | 2,944 |
| `hosts_with_given_don_defeated` | 3,064 |
| `given_don_returned_at_refresh` | 43,619 |
| `blocks` | 363 |
| `blocks_followed_by_counters` | 125 |
| `counters_that_ended_the_block_step` | 819 |
| `counters` | 20,198 |
| `counter_decided_battles` | 2,670 |
| `on_play_fired` | 1,668 |
| `when_attacking_fired_by_leader` | 2,111 |
| `when_attacking_fired_by_character` | 719 |
| `ko_fired_after_a_battle` | 69 |
| `ko_fired_after_an_effect` | 13 |
| `characters_returned_to_the_hand` | 928 |
| `returned_characters_played_again` | 157 |
| `characters_trashed_without_a_ko` | 284 |
| `on_ko_not_woken` | 31 |
| `own_turn_attacks` | 425 |
| `rush_attacks_on_the_turn_of_play` | 313 |
| `phase_activates_by_leader` | 2,144 |
| `phase_activates_by_character` | 832 |
| `once_per_turn_reused_on_a_later_turn` | 1,344 |
| `fizzled_attacks` | 154 |
| `main_event_cards_used` | 1,115 |
| `counter_event_cards_used` | 1,952 |
| `battles_with_event_card_and_character_counters` | 1,215 |
| `event_card_kos` | 322 |
| `battles_ended_by_a_leaving_attacker` | 109 |
| `battles_ended_by_a_leaving_target` | 45 |
| `life_out_losses` | 1,000 |
| `deck_out_losses` | 0 |
| `refresh_phases` | 17,590 |
| `draw_phases` | 17,590 |
| `don_phases` | 17,590 |
| `characters_trashed_for_the_limit` | 154 |
| `stage_plays` | 2,451 |
| `stages_replaced` | 935 |
| `phase_activates_by_stage` | 1,370 |
| `stage_modifier_attacks` | 2,475 |
| `double_attack_hits_on_two_or_more_life_cards` | 322 |
| `double_attack_hits_on_exactly_one_life_card` | 99 |
| `life_cards_banished` | 225 |
| `banish_double_attack_hits` | 68 |
| `unblockable_attacks_with_an_active_blocker` | 18 |
| `counters_against_unblockable_attacks` | 240 |
| `rush_character_attacks_on_the_turn_of_play` | 37 |
| `battle_effects_begun` | 21,472 |
| `turn_effects_begun` | 627 |
| `opponents_next_turn_effects_begun` | 321 |
| `own_next_turn_effects_begun` | 204 |
| `power_raised` | 21,472 |
| `power_lowered` | 273 |
| `power_set_to_0` | 126 |
| `attack_prohibitions_begun` | 145 |
| `block_prohibitions_begun` | 228 |
| `become_active_prohibitions_begun` | 176 |
| `be_koed_prohibitions_begun` | 204 |
| `counters_for_another_card` | 10,589 |
| `kos_prevented` | 28 |
| `untaps_prevented` | 27 |
| `end_phases_ending_turn_effects_of_both_players` | 3 |
| `transitions_with_both_defeats` | 0 |

No Game is drawn; the longest has 348 Actions (the Step Cap is 1,000 and `longest * 2 < MAX_STEPS`). The test with a main deck of 25 still ends 67 of 100 Games by `deck_out`. Over the Observation Subset (Seeds `0..100`) `life_cards_moved_to_a_hand_unseen` and `life_cards_moved_into_sight` go from 721 to 701, `life_cards_banished_into_sight` from 56 to 46, the 1,800 Life cards dealt unseen stay, `lasting_effects_seen_beginning` goes from 4,936 to 4,558 and `lasting_effects_seen_ending` from 4,640 to 4,274. *(Amended by ADR-0091: over v11 the longest Game has 373 Actions, 56 of 100 Games end by `deck_out` and the Observation Subset is re-measured there.)*

The Leader Self-Play Pin, the Golden Game, the Golden Snapshot, the two observed snapshots, the Golden Record and the Golden Observed Steps are re-taken, because the decks and the version changed. The Golden Game keeps the shape of its script, found again at Seed 2611 (it was Seed 1209). *(Amended by ADR-0091: Seed 729 over v11.)* The test of the Local Game in `tcg-wasm` plays Seeds `0..10` (it was `30..40`), which reach each situation it looks for under these decks. Scripted tests that named a card a deck has fewer of name another, or create their Game at another Seed.

**The test time.** The Test-Time Budget of ADR-0080 (185 s of the normalised time) is unchanged. On the development machine (12 threads), `selfplay-time-budget.sh` over the v10 `selfplay` binary measured 71.1 s of wall time at a reference of 14.5 s, **52.5 s normalised** (v9 had measured 48.8 s). The new counts are read from the records, traces and states already walked, so no Game is replayed once more. The CI job `selfplay-time-budget` judges the pull request.

**Conflicts, amended in place.** ADR-0069, ADR-0074, ADR-0075, ADR-0076, ADR-0083, ADR-0084, ADR-0085 and ADR-0087 carry an `Amended by ADR-0089:` line under their titles and a marker where each statement stands. `rulesets/leader-ruleset/` (the `.yaml`, the catalog, the decks, `leader-ruleset.md` and `conformance.md`), `rulesets/formats.md` and `CONTEXT.md` state v10.

**Amended phrases.**
- ADR-0074: "counter event cards"
- ADR-0075: "`fizzled_attacks` is asserted 0"
- ADR-0084: "Event cards ([76]); attack keywords"
- ADR-0087: "found again at Seed 1209"

**Out of scope, by design.** [Trigger] on an Event card ([77]) *(Amended by ADR-0091: done in v11.)*; effects that react to using an Event card ([80]) *(Amended by ADR-0098: done in v13)*; discarding ([83]); "up to" ([83]); colours and types ([82]) *(Amended by ADR-0102: done in v15.)*; a card with both timings; a general "battle ends" hook; `on_fizzle` for abilities; any change to a frozen ruleset; the check page.

**Status**: accepted
