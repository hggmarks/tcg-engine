# Conformance table of the Leader Ruleset

The Leader Ruleset follows the Comprehensive Rules, version 1.2.2. This table lists the sections of
them that state a rule of play, in our own words, and says where the engine stands on each. No text
of the source rules is here.

A row stands for the subsections of its section as long as none of them has a row or a place in the
list at the end; once one has, so has each earlier one. `tests/conformance_table.rs` sees a number
skipped that way and not a missing last subsection, so that no section is missing stays in review.

A row has one of three statuses:

- `done`: the rule holds, and the named tests show it: one or more `file_stem::test_name`, separated by
  commas. A test on another ruleset may show a rule of the engine that the Leader Ruleset uses.
- `different on purpose`: the engine does something else, for the reason in the last column.
- `deferred`: not there yet. The Ticket column names the ticket that brings it, or says
  `after this phase`.

A ticket that brings a rule changes its rows in the same pull request: the status becomes `done`,
its own number stays in the Ticket column, and the last column names the tests.

| Section | Rule, in our words | Status | Ticket | Covered by, or why it differs |
|---|---|---|---|---|
| 1-1-1 | A Game has exactly two Players | done | [63] #166 | `leader_ruleset::the_leader_ruleset_and_its_sample_decks_load` |
| 1-2-1 | The Game ends when a Player loses, and the other Player wins | done | [63] #166 | `leader_ruleset::a_winning_hit_on_a_leader_with_an_empty_life_area_loses` |
| 1-2-1-1-1 | One defeat condition: a Leader with no Life card left takes damage | done | [63] #166 | `leader_ruleset::a_winning_hit_on_a_leader_with_an_empty_life_area_loses` |
| 1-2-1-1-2 | The other defeat condition: a Player has no card left in the deck | done | [72] #191 | `zone_empty::a_player_whose_deck_reaches_0_cards_loses_in_the_transition_that_emptied_it`, `leader_ruleset::a_player_whose_last_deck_card_is_drawn_loses_by_deck_out` |
| 1-2-2-1 | A Leader damaged with no Life card left is a defeat | done | [63] #166 | `leader_ruleset::a_winning_hit_on_a_leader_with_an_empty_life_area_loses` |
| 1-2-2-2 | An empty deck is a defeat by itself, without a draw | done | [72] #191 | `zone_empty::a_player_whose_deck_reaches_0_cards_loses_in_the_transition_that_emptied_it`, `zone_empty::a_deck_emptied_by_setup_loses_at_creation`, `zone_empty::a_deck_of_1_card_does_not_lose` |
| 1-2-3 | A Player may concede at any moment and loses at once | done | [78] #197 | `concede::a_player_may_concede_at_any_moment` |
| 1-2-4 | No card forces, stops or replaces a concession (it holds in every state: conceding reads no card and no effect) | done | [78] #197 | `concede::a_player_may_concede_at_any_moment` |
| 1-2-5 | A card effect may make a Player win or lose | deferred | after this phase |  |
| 1-3-1 | Card text wins over the general rules | deferred | after this phase |  |
| 1-3-2 | The impossible part of an instruction is skipped and the rest is carried out | deferred | [83] #202 |  |
| 1-3-2-1 | Changing a card to the state it is already in does nothing | deferred | [83] #202 |  |
| 1-3-2-2 | Doing something zero or fewer times does nothing | deferred | [83] #202 |  |
| 1-3-3 | A prohibition beats an effect that asks for the forbidden thing | done | [75] #194 | `leader_durations::a_character_that_cannot_attack_is_no_attacker`, `leader_durations::a_rush_card_and_the_leader_that_cannot_attack_are_no_attackers`, `leader_durations::rune_scribe_under_that_prohibition_stays_rested`, `leader_durations::a_character_that_cannot_block_is_no_blocker`, `leader_durations::a_character_that_cannot_be_made_active_stays_rested_in_the_refresh_phase` |
| 1-3-4 | When both Players choose together, the Turn player chooses first | deferred | [84] #203 |  |
| 1-3-5 | A chosen number is a whole number, zero or more; "up to" allows zero | deferred | [83] #202 |  |
| 1-3-6 | A changed number that is not power counts as zero when it falls below zero | deferred | [85] #204 |  |
| 1-3-6-1 | Power may be negative, and that alone moves no card | done | [75] #194 | `leader_durations::a_character_with_negative_power_stays_in_play` |
| 1-3-6-2 | A cost may be negative inside a calculation and counts as zero outside it | deferred | [85] #204 |  |
| 1-3-7 | The steps of an effect run in the order written | done | [66] #169 | `leader_abilities::a_when_ko_d_ability_resolves_from_the_trash_after_an_effect_k_o` |
| 1-3-8 | Resting wins over making active when both are asked at once | different on purpose | [75] #194 | The effects of one list run one after another, so no card is asked to rest and to become active at once: the later of two such effects holds (ADR-0087). |
| 1-3-9-1 | Playing a card has a cost, its printed number | done | [63] #166 | `leader_abilities::an_on_play_ability_draws_when_the_character_enters_the_character_area` |
| 1-3-9-2 | Using an effect may have its own activation cost | done | [67] #170 | `leader_main_abilities::a_phase_activate_of_the_leader_pays_its_cost_and_resolves_at_once` |
| 1-3-10 | When both Players act together, the Turn player acts first | deferred | [84] #203 |  |
| 2-1-2 | An effect can ask for a card by its name, or by part of it | done | [82] #201 | `leader_types_and_colours::an_effect_that_names_a_card_reaches_that_name_and_no_other`, `leader_types_and_colours::an_effect_that_names_part_of_a_card_name_reaches_the_names_that_hold_it` |
| 2-1-3 | A card may have further names from its text | deferred | after this phase |  |
| 2-2-2 | The five kinds of card | done | [76] #195 | `leader_ruleset::the_leader_ruleset_and_its_sample_decks_load`, `leader_event_cards::the_catalog_has_two_event_cards_of_each_kind_and_both_decks_play_them` |
| 2-2-3 | Leader cards are in the Leader area | done | [63] #166 | `leader_ruleset::the_leader_ruleset_and_its_sample_decks_load` |
| 2-2-4 | Character cards are played into the Character area | done | [66] #169 | `leader_abilities::an_on_play_ability_draws_when_the_character_enters_the_character_area` |
| 2-2-5 | An Event card is used by moving it from the hand to the trash | done | [76] #195 | `leader_event_cards::a_main_event_card_is_paid_for_and_trashed_before_its_effect_resolves`, `leader_event_cards::a_counter_event_card_raises_the_power_for_that_battle_only`, `leader_event_cards::a_banished_event_card_does_not_wake_its_effect` |
| 2-2-6 | Stage cards are played into the Stage area | done | [73] #192 | `leader_limits_and_stages::a_stage_is_played_for_its_cost_and_stays_in_the_stage_area` |
| 2-3-1 | Cards have colours, and effects can ask for them | done | [82] #201 | `leader_types_and_colours::an_effect_that_names_a_colour_reaches_the_cards_that_have_it_and_no_other` |
| 2-3-5 | A card of several colours counts as each of them | done | [82] #201 | `leader_types_and_colours::an_effect_that_names_a_colour_reaches_the_cards_that_have_it_and_no_other`, `leader_types_and_colours::a_multicolour_leader_allows_each_of_its_colours` |
| 2-3-6 | Effects can ask whether a card has several colours | done | [82] #201 | `leader_types_and_colours::an_effect_that_asks_for_a_multicolour_card_reaches_the_cards_of_two_colours` |
| 2-4-1 | Cards have types, and effects can ask for them, or for part of one | done | [82] #201 | `leader_types_and_colours::an_effect_that_names_a_type_reaches_the_cards_that_have_it_and_no_other`, `leader_types_and_colours::an_effect_that_names_part_of_a_type_reaches_every_type_that_holds_it` |
| 2-4-2 | A card may have several types | done | [82] #201 | `leader_types_and_colours::an_effect_that_names_a_type_reaches_the_cards_that_have_it_and_no_other`, `leader_types_and_colours::every_card_has_the_enum_sets_its_card_type_asks_for` |
| 2-4-4 | A card may have further types from its text | deferred | after this phase |  |
| 2-5-1 | Leaders and Characters have attributes, and effects can ask for them | done | [82] #201 | `leader_types_and_colours::an_effect_that_names_an_attribute_reaches_the_cards_that_have_it_and_no_other`, `leader_types_and_colours::every_card_has_the_enum_sets_its_card_type_asks_for` |
| 2-5-4 | A card of several attributes counts as each of them | done | [82] #201 | `leader_types_and_colours::an_effect_that_names_an_attribute_reaches_the_cards_that_have_it_and_no_other` |
| 2-5-5 | Only Leaders and Characters have attributes | done | [82] #201 | `leader_types_and_colours::every_card_has_the_enum_sets_its_card_type_asks_for` |
| 2-5-7 | A card may have further attributes from its text | deferred | after this phase |  |
| 2-6-1 | Power is the strength compared in a battle | done | [63] #166 | `leader_ruleset::a_winning_hit_on_a_leader_moves_the_top_life_card_to_the_hand` |
| 2-6-2 | Only Leaders and Characters have power | done | [63] #166 | `leader_ruleset::only_the_card_types_the_rules_name_have_power_counter_cost_and_life` |
| 2-6-3 | An effect may raise or lower power | done | [66] #169 | `leader_abilities::a_during_your_turn_effect_is_active_on_its_owners_turn_only`, `continuous_effects::a_negative_modifier_lowers_the_derived_value` |
| 2-7-2 | A Character is played by resting as many active DON!! cards as its cost | done | [64] #167 | `leader_abilities::an_on_play_ability_draws_when_the_character_enters_the_character_area` |
| 2-7-3 | An Event card is paid for, trashed, and then its effect runs | done | [76] #195 | `leader_event_cards::a_main_event_card_is_paid_for_and_trashed_before_its_effect_resolves`, `leader_event_cards::an_unpaid_event_card_is_rejected` |
| 2-7-4 | A Stage card is played by paying its cost | done | [73] #192 | `leader_limits_and_stages::a_stage_is_played_for_its_cost_and_stays_in_the_stage_area` |
| 2-7-5 | Among Leaders, Characters, Stage cards, Event cards and DON!! cards, only Characters, Stage cards and Event cards have a cost | done | [63] #166 | `leader_ruleset::only_the_card_types_the_rules_name_have_power_counter_cost_and_life`, `leader_limits_and_stages::a_stage_is_played_for_its_cost_and_stays_in_the_stage_area` |
| 2-7-6 | An effect may raise or lower a cost | deferred | [85] #204 |  |
| 2-8-2 | The text of a Leader, Character or Stage card works only in its own area (the named test of the Leaders and Characters also moves cards to areas where no play puts them, and the text works there too) | done | [66] #169 | `leader_abilities::a_field_modifier_is_active_in_every_active_zone_and_no_other`, `leader_limits_and_stages::a_continuous_effect_of_a_stage_acts_from_the_stage_area` |
| 2-8-3 | The text of a card resolves from top to bottom | done | [66] #169 | `leader_abilities::a_when_ko_d_ability_resolves_from_the_trash_after_an_effect_k_o` |
| 2-8-5 | An effect can ask for a card printed with no effect | deferred | [86] #205 |  |
| 2-9-1 | The Leader's Life value sets the number of Life cards | done | [63] #166 | `leader_ruleset::life_cards_are_dealt_from_the_deck_top_by_the_leaders_life` |
| 2-9-2 | Life cards are dealt face-down from the top of the deck, the first one at the bottom | done | [63] #166 | `leader_ruleset::life_cards_are_dealt_from_the_deck_top_by_the_leaders_life`, `leader_ruleset::life_cards_are_unseen_by_both_players` |
| 2-9-3 | Only Leaders have a Life value | done | [63] #166 | `leader_ruleset::only_the_card_types_the_rules_name_have_power_counter_cost_and_life` |
| 2-9-4 | An effect may raise a Life value | deferred | after this phase |  |
| 2-10-1 | The counter value of a Character adds power in the Counter Step | done | [65] #168 | `leader_battle::counters_add_up_over_one_battle_and_save_the_defending_card` |
| 2-10-2 | Only Characters have a counter value | done | [65] #168 | `leader_ruleset::only_the_card_types_the_rules_name_have_power_counter_cost_and_life` |
| 2-10-3 | An effect may change a counter value | deferred | after this phase |  |
| 2-10-4 | Of several counter values, only the highest is applied | deferred | after this phase |  |
| 2-11-1 | The [Trigger] effect of a Life card may be used in place of taking the card | done | [77] #196 | `leader_trigger::a_used_trigger_reveals_the_card_runs_its_effect_and_puts_it_in_the_trash`, `leader_trigger::each_hit_that_moves_a_life_card_asks_its_owner` |
| 2-14-2 | At most four copies of a card are in a deck | done | [63] #166 | `leader_games::the_leader_sample_decks_are_legal` |
| 3-1-1 | The areas of a Player | done | [73] #192 | `leader_ruleset::the_leader_ruleset_and_its_sample_decks_load`, `leader_limits_and_stages::a_stage_is_played_for_its_cost_and_stays_in_the_stage_area` |
| 3-1-3 | Each Player has one of each area | done | [63] #166 | `leader_ruleset::the_leader_ruleset_and_its_sample_decks_load`, `declarative_game::each_player_has_every_zone_of_the_ruleset_definition`, `observations::each_player_observes_their_hand_and_the_public_zones_at_the_opening_position`, `leader_limits_and_stages::a_stage_is_played_for_its_cost_and_stays_in_the_stage_area` |
| 3-1-4 | The number of cards in every area is public | done | [63] #166 | `leader_ruleset::life_cards_are_unseen_by_both_players`, `observations::each_player_observes_their_hand_and_the_public_zones_at_the_opening_position`, `leader_given_don::observations_show_each_visible_hosts_given_don_count` |
| 3-1-5 | An area is open or secret | done | [63] #166 | `leader_battle::the_attacker_sees_counter_cards_in_the_trash_and_never_the_defenders_hand` |
| 3-1-6 | A card that leaves the Character or Stage area is a new card where it arrives | done | [72] #191 | `leader_differences::a_character_returned_to_the_hand_has_its_initial_states`, `leader_differences::a_character_that_leaves_the_character_area_keeps_only_whether_it_was_ko_d`, `leader_differences::an_opponent_loses_sight_of_a_character_returned_to_the_hand`, `leader_limits_and_stages::a_second_stage_replaces_the_first`, `lasting_effects::a_card_that_changes_zone_loses_every_lasting_effect_on_it`, `leader_durations::a_character_returned_to_the_hand_and_played_again_has_no_effect` |
| 3-1-6-1 | A DON!! card that changes area keeps no effect applied to it | done | [75] #194 | `lasting_effects::a_card_that_changes_zone_loses_every_lasting_effect_on_it` |
| 3-1-7 | The owner orders the cards that enter an area together | deferred | [83] #202 |  |
| 3-1-8 | The other Player does not learn that order when the area is secret | deferred | [83] #202 |  |
| 3-2-1 | The deck starts in the deck area | done | [63] #166 | `leader_ruleset::life_cards_are_dealt_from_the_deck_top_by_the_leaders_life` |
| 3-2-2 | The deck is secret for both Players and keeps its order | done | [63] #166 | `leader_golden_game::the_leader_life_out_golden_game_as_observed_by_each_player_matches_its_snapshot`, `observations::each_player_observes_their_hand_and_the_public_zones_at_the_opening_position`, `leader_ruleset::life_cards_are_dealt_from_the_deck_top_by_the_leaders_life` |
| 3-2-3 | Cards leave the deck one at a time | done | [63] #166 | `leader_ruleset::life_cards_are_dealt_from_the_deck_top_by_the_leaders_life` |
| 3-2-4 | A shuffle puts the deck in a random order | done | [63] #166 | `create_game::game_creation_shuffles_the_main_deck_with_the_random_state` |
| 3-3-1 | The DON!! deck starts in its own area | done | [63] #166 | `leader_ruleset::the_leader_ruleset_and_its_sample_decks_load` |
| 3-3-2 | The DON!! deck is an open area | different on purpose | [63] #166 | Our DON!! deck is a hidden zone. Its cards are all alike and their number is public, so nothing is kept from a Player. |
| 3-3-3 | DON!! cards leave their deck one at a time | done | [63] #166 | `leader_ruleset::a_player_whose_last_deck_card_is_drawn_loses_by_deck_out` |
| 3-4-1 | Drawn cards go to the hand | done | [63] #166 | `leader_abilities::an_on_play_ability_draws_when_the_character_enters_the_character_area` |
| 3-4-2 | A hand is seen by its owner only | done | [65] #168 | `leader_ruleset::a_life_card_that_is_hit_comes_into_sight_of_its_owner_only` |
| 3-5-1 | Defeated and used cards go to the trash | done | [65] #168 | `leader_battle::the_attacker_sees_counter_cards_in_the_trash_and_never_the_defenders_hand`, `leader_event_cards::a_main_event_card_is_paid_for_and_trashed_before_its_effect_resolves` |
| 3-5-2 | The trash is open, and a new card goes on top | different on purpose | [65] #168 | The trash is open and a new card goes on top: that part holds. The rules also let a Player reorder their own trash. Ours is ordered, and no Action reorders it. |
| 3-6-1 | The Leader starts face-up in the Leader area | done | [63] #166 | `leader_ruleset::the_leader_ruleset_and_its_sample_decks_load`, `leader_golden_game::the_leader_life_out_golden_game_as_observed_by_each_player_matches_its_snapshot` |
| 3-6-2 | The Leader area is open | done | [63] #166 | `leader_given_don::observations_show_each_visible_hosts_given_don_count` |
| 3-6-3 | A Leader never leaves the Leader area (it holds because no card tries to move a Leader) | done | [63] #166 | `leader_ruleset::a_winning_hit_on_a_leader_moves_the_top_life_card_to_the_hand` |
| 3-7-2 | The Character area is open | done | [64] #167 | `leader_given_don::observations_show_each_visible_hosts_given_don_count` |
| 3-7-3 | Putting a Character into the Character area is playing it | done | [66] #169 | `leader_abilities::an_on_play_ability_draws_when_the_character_enters_the_character_area` |
| 3-7-4 | A Character does not attack on the Turn it is played, unless something says so | done | [66] #169 | `leader_abilities::a_rush_character_attacks_on_the_turn_it_was_played` |
| 3-7-5 | A Character enters active | done | [66] #169 | `leader_abilities::a_rush_character_attacks_on_the_turn_it_was_played` |
| 3-7-6 | At most five Characters; one is trashed to play a sixth | done | [73] #192 | `leader_limits_and_stages::a_sixth_character_is_played_only_by_trashing_one_of_the_players_own`, `leader_checks::area_limit_failure_names_a_state_with_a_sixth_character_or_a_second_stage` |
| 3-7-6-1-1 | The Character trashed for the limit is trashed by a rule, and no effect applies to it | done | [73] #192 | `leader_limits_and_stages::a_character_trashed_for_the_limit_returns_its_given_don_rested_and_is_not_ko_d` |
| 3-8-1 | The Stage area is open and holds Stage cards, which enter active | done | [73] #192 | `leader_limits_and_stages::a_stage_is_played_for_its_cost_and_stays_in_the_stage_area`, `leader_limits_and_stages::a_stage_cannot_attack_block_be_attacked_counter_or_be_given_a_don_card` |
| 3-8-3 | Putting a Stage card into the Stage area is playing it | done | [73] #192 | `leader_limits_and_stages::a_stage_is_played_for_its_cost_and_stays_in_the_stage_area` |
| 3-8-4 | A Stage card enters active | done | [73] #192 | `leader_limits_and_stages::a_stage_is_played_for_its_cost_and_stays_in_the_stage_area` |
| 3-8-5 | At most one Stage; the old one is trashed to play another | done | [73] #192 | `leader_limits_and_stages::a_second_stage_replaces_the_first` |
| 3-9-1 | DON!! cards are placed in the cost area | done | [63] #166 | `leader_ruleset::the_starting_player_places_one_don_card_on_turn_1_and_two_after` |
| 3-9-2 | The cost area is open, and its Player chooses which cards pay | different on purpose | [63] #166 | The cost area is open, and its Player may reorder it and chooses which cards pay. The engine rests the first active DON!! cards, and no Action reorders the area. The cards are all alike, so neither choice changes anything. |
| 3-9-3 | A DON!! card enters the cost area active | done | [63] #166 | `leader_main_abilities::the_legal_actions_of_main_list_the_phase_activates_after_the_declared_actions` |
| 3-10-1 | Life cards are in the Life area | done | [63] #166 | `leader_ruleset::life_cards_are_dealt_from_the_deck_top_by_the_leaders_life` |
| 3-10-2 | The Life area is secret for both Players, and cards leave it from the top | done | [63] #166 | `leader_ruleset::life_cards_are_unseen_by_both_players`, `leader_ruleset::a_winning_hit_on_a_leader_moves_the_top_life_card_to_the_hand` |
| 3-10-2-1 | An effect may put a card face-up into the Life area | deferred | after this phase |  |
| 3-10-3 | Looking at Life cards leaves them as they were | deferred | [83] #202 |  |
| 4-2-1-1 | The owner of a card is the Player it started with | done | [63] #166 | `leader_given_don::observations_show_each_visible_hosts_given_don_count` |
| 4-3-1 | One Player at a time is the Turn player | done | [63] #166 | `leader_ruleset::no_player_attacks_on_their_own_first_turn` |
| 4-4-1 | A card in play is active or rested | done | [65] #168 | `leader_battle::an_attack_taps_the_attacker_and_opens_the_battle_window_for_the_defender` |
| 4-4-2 | A given DON!! card is neither active nor rested for any rule | different on purpose | [64] #167 | A given DON!! card stays marked rested. No rule of play reads the mark while the card is given, but both Players see it, tests read it, and it is why the cards of a defeated host return rested. In its owner's Refresh Phase a given card returns and is set active. |
| 4-5-1 | Drawing moves the top card of the deck to the hand, unseen by the other Player | done | [66] #169 | `leader_abilities::an_on_play_ability_draws_when_the_character_enters_the_character_area`, `observed_events::an_opponents_draw_is_an_unseen_move_and_the_drawer_sees_a_new_observed_card` |
| 4-5-3 | Drawing several cards repeats one draw | done | [63] #166 | `leader_ruleset::life_cards_are_dealt_from_the_deck_top_by_the_leaders_life` |
| 4-5-4 | Drawing up to a number may stop after each card | deferred | [83] #202 |  |
| 4-6-2 | Damage of more than one is taken one Life card at a time | done | [74] #193 | `leader_attack_keywords::a_double_attack_hit_moves_two_life_cards_one_after_the_other`, `leader_attack_keywords::a_double_attack_hit_on_exactly_1_life_card_moves_it_and_the_game_goes_on` |
| 4-6-2-1 | One damage moves the top Life card to its owner's hand | done | [63] #166 | `leader_ruleset::a_winning_hit_on_a_leader_moves_the_top_life_card_to_the_hand` |
| 4-6-3 | A damaged Player may use the [Trigger] of the Life card | done | [77] #196 | `leader_trigger::each_hit_that_moves_a_life_card_asks_its_owner`, `leader_trigger::a_used_trigger_reveals_the_card_runs_its_effect_and_puts_it_in_the_trash` |
| 4-6-3-1 | No [Trigger] when an effect keeps the Life card from the hand | deferred | [87] #206 |  |
| 4-8-1 | "Up to" a number lets the Player choose from none to that number | deferred | [83] #202 |  |
| 4-9-2 | The base value is the printed one | deferred | [85] #204 |  |
| 4-9-2-1 | Of several effects that set a base power, the highest wins | deferred | [85] #204 |  |
| 4-9-2-2 | Of several effects that set a base cost, the highest wins | deferred | [85] #204 |  |
| 4-10-1 | When the "if" part of a text fails, the part that hangs on it is skipped | deferred | [83] #202 |  |
| 4-10-2 | When the part before "then" fails, the part after it still runs | deferred | [83] #202 |  |
| 4-12-1 | Setting power to zero takes away the power the card has at that moment, for a time | done | [75] #194 | `leader_durations::setting_power_to_0_subtracts_the_power_of_that_moment` |
| 4-12-2 | Setting power to zero does nothing to a negative power | done | [75] #194 | `leader_durations::setting_power_to_0_does_nothing_below_0` |
| 5-1-2 | A Player brings one Leader, a deck of 50 cards and 10 DON!! cards | done | [63] #166 | `leader_games::the_leader_sample_decks_are_legal`, `leader_ruleset::the_leader_ruleset_and_its_sample_decks_load`, `leader_ruleset::life_cards_are_dealt_from_the_deck_top_by_the_leaders_life` |
| 5-1-2-1 | A deck holds Characters, Events and Stages | done | [76] #195 | `leader_ruleset::the_leader_ruleset_and_its_sample_decks_load`, `leader_event_cards::the_catalog_has_two_event_cards_of_each_kind_and_both_decks_play_them` |
| 5-1-2-2 | A deck holds only colours of its Leader; a card of several colours needs one in common | done | [82] #201 | `deck_list::a_deck_card_that_shares_no_colour_with_its_leader_is_refused_by_name`, `leader_types_and_colours::a_sample_deck_with_a_card_of_another_colour_is_refused_by_name`, `leader_types_and_colours::a_multicolour_leader_allows_each_of_its_colours`, `leader_types_and_colours::a_card_of_two_colours_is_legal_when_its_leader_has_one_of_them` |
| 5-1-2-3 | A deck holds at most four cards of one number | done | [63] #166 | `leader_games::the_leader_sample_decks_are_legal` |
| 5-1-2-4 | An effect may change the rules for building a deck | deferred | after this phase |  |
| 5-2-1-1 | The decks follow the building rules when the Game is created | done | [63] #166 | `leader_games::the_leader_sample_decks_are_legal` |
| 5-2-1-2 | Each deck is shuffled before the Game | done | [63] #166 | `leader_ruleset::life_cards_are_dealt_from_the_deck_top_by_the_leaders_life` |
| 5-2-1-3 | Each Leader is placed face-up before the Game | done | [63] #166 | `leader_ruleset::the_leader_ruleset_and_its_sample_decks_load`, `leader_golden_game::the_leader_life_out_golden_game_as_observed_by_each_player_matches_its_snapshot` |
| 5-2-1-4 | The Players settle who decides the order of play | different on purpose | [63] #166 | Player 0 always starts (decided for [78]). The seats are given by the caller, who may choose who sits first. |
| 5-2-1-5 | That Player says who goes first | different on purpose | [63] #166 | Player 0 always starts (decided for [78]). |
| 5-2-1-5-1 | An effect of a Leader may run at the start of the Game | deferred | after this phase |  |
| 5-2-1-5-2 | A deck changed by an effect at the start of the Game is shuffled again | deferred | after this phase |  |
| 5-2-1-6 | After the opening five cards, each Player may redraw the hand once | done | [78] #197 | `leader_mulligan::game_creation_waits_for_each_players_redraw_decision_before_life_and_turn_1`, `setup_redraw::a_redraw_returns_the_whole_hand_shuffles_and_draws_as_many`, `setup_redraw::each_player_is_asked_to_redraw_once` |
| 5-2-1-7 | Life cards are dealt after the opening hands | done | [63] #166 | `leader_ruleset::life_cards_are_dealt_from_the_deck_top_by_the_leaders_life` |
| 5-2-1-8 | The first Player's Turn begins the Game | done | [63] #166 | `leader_abilities::a_rush_character_never_attacks_on_its_owners_first_turn` |
| 6-1-1 | A Turn has the Refresh, Draw, DON!!, Main and End Phases, in that order | done | [70] #189 | `leader_ruleset::the_refresh_draw_and_don_phases_run_in_order_what_start_ran` |
| 6-2-1 | Effects that last until your next Turn end as it starts | done | [75] #194 | `leader_durations::an_effect_until_the_start_of_your_next_turn_ends_before_the_refresh` |
| 6-2-2 | Effects at the start of a Turn | done | [80] #199 | `leader_timings::a_start_of_turn_effect_resolves_after_your_next_turn_effects_end_and_before_the_don_cards_return`, `leader_timings::no_leader_of_the_catalog_has_an_effect_at_the_start_of_a_turn_or_main_phase` |
| 6-2-3 | Given DON!! cards go back to the cost area | done | [64] #167 | `leader_given_don::given_don_cards_return_active_in_their_owners_refresh_phase`, `leader_ruleset::the_refresh_draw_and_don_phases_run_in_order_what_start_ran` |
| 6-2-4 | The Turn player's rested cards become active | done | [64] #167 | `leader_given_don::given_don_cards_return_active_in_their_owners_refresh_phase`, `leader_ruleset::the_leader_attacks_a_leader_and_a_rested_character`, `leader_ruleset::the_refresh_draw_and_don_phases_run_in_order_what_start_ran`, `leader_limits_and_stages::an_activated_ability_of_a_stage_rests_it_until_the_refresh_phase` |
| 6-3-1 | The Turn player draws one card, but not on the first Turn of the Game | done | [63] #166 | `leader_golden_game::the_leader_life_out_golden_game_matches_its_snapshot`, `leader_ruleset::the_refresh_draw_and_don_phases_run_in_order_what_start_ran` |
| 6-4-1 | Two DON!! cards are placed, and one on the first Turn of the Game | done | [63] #166 | `leader_ruleset::the_starting_player_places_one_don_card_on_turn_1_and_two_after`, `leader_ruleset::the_refresh_draw_and_don_phases_run_in_order_what_start_ran` |
| 6-4-2 | The last DON!! card is placed alone | done | [64] #167 | `leader_ruleset::the_starting_player_places_one_don_card_on_turn_1_and_two_after` |
| 6-4-3 | An empty DON!! deck places nothing | done | [67] #170 | `leader_ruleset::the_starting_player_places_one_don_card_on_turn_1_and_two_after` |
| 6-5-1 | Effects at the start of the Main Phase | done | [80] #199 | `leader_timings::a_start_of_main_effect_resolves_after_the_don_phase`, `leader_timings::no_leader_of_the_catalog_has_an_effect_at_the_start_of_a_turn_or_main_phase` |
| 6-5-2 | The actions of the Main Phase are taken in any order, any number of times, until its Player ends it | done | [67] #170 | `leader_main_abilities::the_legal_actions_of_main_list_the_phase_activates_after_the_declared_actions` |
| 6-5-3-1 | Characters, Stages and Event cards with [Main] are played in the Main Phase | done | [76] #195 | `leader_event_cards::a_main_event_card_is_paid_for_and_trashed_before_its_effect_resolves`, `leader_event_cards::a_main_event_card_in_a_battle_is_rejected` |
| 6-5-4-1 | The Turn player uses activated effects in the Main Phase | done | [67] #170 | `leader_main_abilities::a_phase_activate_of_a_character_resolves_at_once` |
| 6-5-5-1 | An active DON!! card may be given to a Leader or a Character | done | [64] #167 | `leader_given_don::giving_an_active_don_card_moves_it_to_the_given_don_cards_and_counts_it_on_the_host` |
| 6-5-5-2 | Each given DON!! card adds 1000 power during its owner's Turn | done | [70] #189 | `leader_given_don::an_attacker_with_a_given_don_card_wins_a_comparison_it_would_lose_without`, `leader_given_don::a_given_don_card_does_not_count_during_the_opponents_turn`, `leader_ruleset::power_and_counter_take_the_games_scale`, `leader_trigger::a_trigger_reads_the_given_don_cards_of_the_attackers_characters` |
| 6-5-5-3 | DON!! cards may be given any number of times | done | [64] #167 | `leader_given_don::giving_an_active_don_card_moves_it_to_the_given_don_cards_and_counts_it_on_the_host` |
| 6-5-5-4 | DON!! cards given to a card that leaves return rested to the cost area | done | [64] #167 | `leader_given_don::a_ko_hosts_given_don_cards_return_to_its_owners_cost_area_rested` |
| 6-5-6-1 | No Player attacks on their own first Turn | done | [63] #166 | `leader_ruleset::no_player_attacks_on_their_own_first_turn` |
| 6-6-1-1 | Effects at the end of your Turn and at the end of the opponent's Turn wake in the End Phase | done | [80] #199 | `leader_timings::end_of_turn_effects_of_the_turn_player_resolve_before_those_of_the_opponent`, `leader_timings::a_choice_in_the_end_phase_pauses_the_turn_and_the_answer_ends_it` |
| 6-6-1-1-1 | Each end-of-Turn effect wakes and resolves once only | done | [80] #199 | `leader_timings::end_of_turn_effects_of_the_turn_player_resolve_before_those_of_the_opponent`, `leader_timings::a_choice_in_the_end_phase_pauses_the_turn_and_the_answer_ends_it` |
| 6-6-1-1-2 | All effects at the end of your Turn resolve before those at the end of the opponent's Turn | done | [80] #199 | `leader_timings::end_of_turn_effects_of_the_turn_player_resolve_before_those_of_the_opponent` |
| 6-6-1-1-3 | The Turn player chooses the order of their own end-of-Turn effects | deferred | [84] #203 |  |
| 6-6-1-1-4 | The other Player chooses the order of their own end-of-Turn effects | deferred | [84] #203 |  |
| 6-6-1-2 | Effects that last to the end of the Turn stop, the Turn player's first | done | [75] #194 | `leader_durations::an_effect_until_the_end_of_the_opponents_next_turn_lasts_through_that_turn`, `leader_durations::effects_that_end_together_end_the_turn_players_first`, `lasting_effects::an_effect_begun_in_the_opponents_turn_lasts_until_the_end_of_their_next_one` |
| 6-6-1-3 | Effects that last during the Turn stop after them, the Turn player's first | done | [75] #194 | `leader_durations::an_effect_during_this_turn_ends_in_the_end_phase`, `leader_durations::effects_that_end_together_end_the_turn_players_first` |
| 6-6-1-4 | The other Player's Turn follows | done | [63] #166 | `leader_ruleset::no_player_attacks_on_their_own_first_turn` |
| 7-1-1-1 | An attack is declared by resting an active Leader or Character | done | [65] #168 | `leader_ruleset::the_leader_attacks_a_leader_and_a_rested_character` |
| 7-1-1-2 | The target is the opponent's Leader or a rested Character of theirs | done | [63] #166 | `leader_ruleset::the_leader_attacks_a_leader_and_a_rested_character` |
| 7-1-1-3 | Effects of both Players wake when an attack is declared | done | [80] #199 | `leader_timings::an_on_your_opponents_attack_effect_resolves_after_when_attacking` |
| 7-1-1-4 | The battle ends when the attacker or the target leaves in the Attack Step | done | [80] #199 | `leader_timings::the_battle_ends_in_the_attack_step_when_the_target_leaves`, `leader_timings::the_battle_ends_in_the_attack_step_when_the_attacker_leaves` |
| 7-1-2-1 | The defender may block once in a battle | done | [65] #168 | `leader_battle::a_second_block_is_rejected`, `leader_battle::a_block_after_a_counter_is_rejected`, `leader_battle::a_block_is_possible_again_in_the_next_battle` |
| 7-1-2-2 | Effects wake when a block is made | done | [80] #199 | `leader_timings::an_on_block_effect_resolves_after_the_block_took_effect` |
| 7-1-2-3 | The battle ends when the attacker or the target leaves in the Block Step | done | [80] #199 | `leader_timings::the_battle_ends_in_the_block_step_when_the_attacker_leaves`, `leader_timings::the_battle_ends_in_the_block_step_when_the_blocker_leaves`, `leader_timings::a_first_target_that_leaves_in_the_block_step_does_not_end_the_battle` |
| 7-1-3 | The Counter Step comes after the Block Step | done | [72] #191 | `leader_battle::a_block_after_a_counter_is_rejected`, `leader_battle::a_block_after_the_defender_declined_is_rejected`, `leader_battle::counters_after_a_block_apply_to_the_blocker` |
| 7-1-3-1-1 | The defender may trash Characters from the hand to add their counter value | done | [75] #194 | `leader_durations::a_counter_for_the_defending_card_saves_it`, `leader_durations::a_counter_for_another_card_leaves_the_result_of_the_battle`, `leader_durations::a_counter_for_a_card_that_is_not_the_defenders_is_rejected` |
| 7-1-3-1-2 | The defender may pay for and use Event cards with [Counter] | done | [76] #195 | `leader_event_cards::a_counter_event_card_raises_the_power_for_that_battle_only`, `leader_event_cards::counter_event_cards_and_character_counters_mix_in_any_order`, `leader_event_cards::a_counter_event_card_follows_a_block_and_ends_the_block_step` |
| 7-1-3-1-3 | The battle ends when the attacker or the target leaves in the Counter Step | done | [76] #195 | `leader_event_cards::the_battle_ends_with_no_comparison_when_the_attacker_leaves`, `leader_event_cards::the_battle_ends_with_no_comparison_when_the_target_leaves`, `leader_event_cards::a_blocker_that_leaves_ends_the_battle_and_the_first_target_that_leaves_does_not` |
| 7-1-4-1 | The attacker wins when its power is at least the target's | done | [65] #168 | `leader_battle::an_attacker_with_a_given_don_card_and_the_counters_are_both_in_the_comparison` |
| 7-1-4-1-1-1 | A hit on a Leader with no Life card wins the Game | done | [63] #166 | `leader_ruleset::a_winning_hit_on_a_leader_with_an_empty_life_area_loses` |
| 7-1-4-1-1-2 | A hit on a Leader with Life cards moves the top one to the hand, unless its [Trigger] is used | done | [63] #166 | `leader_ruleset::a_winning_hit_on_a_leader_moves_the_top_life_card_to_the_hand`, `leader_trigger::a_used_trigger_reveals_the_card_runs_its_effect_and_puts_it_in_the_trash` |
| 7-1-4-1-1-3 | Damage of two or more repeats the move of a Life card | done | [74] #193 | `leader_attack_keywords::a_double_attack_hit_moves_two_life_cards_one_after_the_other`, `leader_attack_keywords::a_double_attack_hit_on_exactly_1_life_card_moves_it_and_the_game_goes_on`, `leader_attack_keywords::a_double_attack_hit_on_an_empty_life_area_loses_once` |
| 7-1-4-1-2 | A Character that loses the comparison is K.O.'d | done | [66] #169 | `leader_abilities::a_when_ko_d_ability_resolves_from_the_trash_after_a_battle_k_o` |
| 7-1-4-2 | An attacker with less power changes nothing | done | [65] #168 | `leader_ruleset::a_winning_hit_on_a_leader_moves_the_top_life_card_to_the_hand` |
| 7-1-5-2 | Effects at the end of a battle | done | [80] #199 | `leader_timings::an_end_of_battle_effect_resolves_before_the_battle_effects_end` |
| 7-1-5-3 | The Turn player's effects that last during the battle stop | done | [75] #194 | `leader_durations::an_effect_during_this_battle_ends_as_the_battle_ends`, `leader_durations::battle_effects_of_both_players_end_the_attackers_first` |
| 7-1-5-4 | The other Player's effects that last during the battle stop after them | done | [75] #194 | `leader_durations::battle_effects_of_both_players_end_the_attackers_first` |
| 7-1-5-5 | The Main Phase goes on after a battle | done | [65] #168 | `leader_battle::the_counter_effects_are_gone_after_the_battle_whatever_the_result` |
| 8-1-2 | An effect that says "may" can be declined; any other runs as far as it can | deferred | [83] #202 |  |
| 8-1-3-1 | An automatic effect wakes each time its moment happens | done | [66] #169 | `leader_abilities::a_character_with_a_when_attacking_ability_draws_when_it_attacks`, `triggered_effects::exceeding_the_trigger_cap_rejects_the_transition` |
| 8-1-3-1-2 | An automatic effect may have a condition (an activation cost on one comes with [83]) | done | [66] #169 | `leader_abilities::a_when_attacking_ability_resolves_before_the_defender_has_priority` |
| 8-1-3-1-3 | An automatic effect that woke is lost when its card changes area before it resolves | done | [80] #199 | `leader_timings::an_automatic_effect_is_lost_when_its_card_leaves_before_it_resolves`, `moments::a_queued_trigger_of_a_card_that_moved_is_lost_only_with_lost_when_moved` |
| 8-1-3-2 | An activated effect is used by the Turn player in the Main Phase | done | [67] #170 | `leader_main_abilities::a_phase_activate_outside_main_is_rejected` |
| 8-1-3-3 | A permanent effect works as long as it is valid | done | [66] #169 | `leader_abilities::a_during_your_turn_effect_is_active_on_its_owners_turn_only` |
| 8-1-3-3-3 | A permanent effect "under the rules" works from a secret area too | deferred | after this phase |  |
| 8-1-3-3-5 | Permanent effects that change each other are settled in a fixed order, repeated until nothing changes | deferred | [85] #204 |  |
| 8-1-3-4 | A replacement effect puts one thing in place of another | deferred | [87] #206 |  |
| 8-1-3-4-1 | A replacement may be declined | deferred | [87] #206 |  |
| 8-1-3-4-2 | The order in which several replacements apply | deferred | [87] #206 |  |
| 8-1-3-4-3 | A replacement is not applied twice to the same thing | deferred | [87] #206 |  |
| 8-1-3-4-4 | A replacement takes over only its part of an effect, and the rest goes on | deferred | [87] #206 |  |
| 8-1-3-4-5 | A replacement that cannot be carried out does not apply | deferred | [87] #206 |  |
| 8-1-3-4-6 | A replacement may open the way for another one | deferred | [87] #206 |  |
| 8-1-3-4-7 | The replaced part counts as an effect of the replacement's owner | deferred | [87] #206 |  |
| 8-1-4 | An effect is done at once, or lasts for a stated time | done | [75] #194 | `leader_durations::an_effect_during_this_battle_ends_as_the_battle_ends`, `leader_durations::an_effect_during_this_turn_ends_in_the_end_phase`, `leader_durations::an_effect_until_the_start_of_your_next_turn_ends_before_the_refresh` |
| 8-2-1-1 | An invalid effect does not happen, asks nothing and cannot be paid for | deferred | [86] #205 |  |
| 8-2-1-2 | An effect valid under a condition is invalid without it | deferred | [86] #205 |  |
| 8-2-2 | A card whose effect is invalid is not a card without an effect | deferred | [86] #205 |  |
| 8-2-3 | An effect that has resolved is not undone | deferred | [86] #205 |  |
| 8-2-4 | An effect gained later is not invalid | deferred | [86] #205 |  |
| 8-3-1 | The activation cost is paid before the effect | done | [67] #170 | `leader_main_abilities::a_phase_activate_of_the_leader_pays_its_cost_and_resolves_at_once` |
| 8-3-1-1 | The parts of an activation cost are paid in the order written | done | [81] #200 | `leader_don_effects::the_parts_of_an_activation_cost_are_paid_in_the_order_written` |
| 8-3-1-2 | Activation costs added by other effects are paid after the printed one | deferred | after this phase |  |
| 8-3-1-3 | A cost that cannot be paid in full is not paid at all | done | [67] #170 | `leader_main_abilities::a_phase_activate_with_an_unpaid_cost_is_rejected` |
| 8-3-1-3-1 | A cost that becomes impossible midway is paid as far as it goes, and the effect is lost | deferred | [87] #206 |  |
| 8-3-1-4 | An optional cost may be refused, and then the effect does not happen | deferred | [83] #202 |  |
| 8-3-1-5 | A cost may be to rest a number of DON!! cards | done | [67] #170 | `leader_main_abilities::a_phase_activate_of_the_leader_pays_its_cost_and_resolves_at_once` |
| 8-3-1-6 | A cost may be to return DON!! cards to their deck | done | [81] #200 | `leader_don_effects::don_minus_two_returns_two_cards_the_player_names_one_by_one`, `leader_don_effects::a_given_don_card_that_returns_lowers_its_hosts_count`, `leader_don_effects::a_returned_don_card_is_placed_active_again` |
| 8-3-1-7 | An activation cost may be replaced, and then the effect is lost | deferred | [87] #206 |  |
| 8-3-2-1 | Every condition of an effect must hold | done | [80] #199 | `leader_timings::every_condition_of_an_effect_must_hold` |
| 8-3-2-2 | Conditions added by other effects must hold too | deferred | after this phase |  |
| 8-3-2-3 | A condition on the number of DON!! cards given to the card | done | [81] #200 | `leader_don_effects::a_don_condition_turns_a_continuous_effect_on_at_x_and_off_below`, `leader_don_effects::a_don_condition_of_a_triggered_effect_is_read_when_it_would_activate`, `leader_don_effects::a_don_condition_refuses_an_activated_effect_below_x` |
| 8-3-2-4 | A condition on your own Turn | done | [66] #169 | `leader_abilities::a_during_your_turn_effect_is_active_on_its_owners_turn_only` |
| 8-3-2-5 | A condition on the opponent's Turn | done | [80] #199 | `leader_timings::an_opponents_turn_effect_counts_when_its_card_is_attacked` |
| 8-3-3 | What follows an "if" that does not hold is not carried out | done | [66] #169 | `leader_abilities::a_when_attacking_ability_resolves_before_the_defender_has_priority` |
| 8-4-1-1 | An effect whose conditions do not hold cannot be used | done | [67] #170 | `leader_main_abilities::a_once_per_turn_ability_used_twice_in_a_turn_is_rejected` |
| 8-4-1-2 | The effect to use is named, and a card used from the hand is revealed (an Event card is used from the Hand for one effect, its [Main] or its [Counter], and a [Trigger] is asked about on its own, so there is none to name) | done | [76] #195 | `leader_event_cards::the_opponent_sees_the_definition_of_a_used_event_card` |
| 8-4-1-3 | Using an effect is: check, pay, resolve | done | [67] #170 | `leader_main_abilities::a_phase_activate_of_the_leader_pays_its_cost_and_resolves_at_once`, `leader_main_abilities::a_phase_activate_reports_the_earlier_of_each_adjacent_pair_of_checks` |
| 8-4-2 | Using an Event card trashes it and carries out its effect | done | [76] #195 | `leader_event_cards::a_main_event_card_is_paid_for_and_trashed_before_its_effect_resolves`, `leader_event_cards::a_counter_event_card_raises_the_power_for_that_battle_only` |
| 8-4-3 | The effect of a card in play is carried out from where it is | done | [67] #170 | `leader_main_abilities::a_phase_activate_of_a_character_resolves_at_once`, `leader_limits_and_stages::an_activated_ability_of_a_stage_rests_it_until_the_refresh_phase` |
| 8-4-4 | Choices are made while the effect resolves | deferred | [83] #202 |  |
| 8-4-4-1 | As many as possible are chosen, up to the number asked | deferred | [83] #202 |  |
| 8-4-4-2 | A Player may decline to find a card in a secret area | deferred | [83] #202 |  |
| 8-4-4-3 | Where a text names no card or Player, the effect means its source card or its Player | done | [66] #169 | `leader_abilities::a_during_your_turn_effect_is_active_on_its_owners_turn_only`, `leader_abilities::an_on_play_ability_draws_when_the_character_enters_the_character_area` |
| 8-4-4-4 | Choosing from the deck means looking at its cards | deferred | [83] #202 |  |
| 8-4-5 | An effect that wakes on a move needs the card to arrive in an open area | done | [80] #199 | `leader_timings::every_move_that_wakes_an_effect_ends_in_an_open_area` |
| 8-4-6 | An effect resolves with the effects already in force | done | [66] #169 | `leader_abilities::a_during_your_turn_effect_counts_in_the_battle_comparison_of_its_owners_turn_only` |
| 8-5-2 | Using an Event card and using an effect are different moments | done | [80] #199 | `leader_timings::an_effect_that_reacts_to_an_event_card_resolves_after_the_cards_own_effect`, `leader_timings::a_trigger_that_runs_a_main_effect_is_not_the_use_of_an_event_card` |
| 8-6-1 | Of effects that wake together, the Turn player's resolve first | deferred | [84] #203 |  |
| 8-6-1-1 | An effect woken by the first of several waits for the others | deferred | [84] #203 |  |
| 8-6-2 | Effects woken by damage wait until all the damage is taken | done | [77] #196 | `leader_trigger::effects_woken_by_the_damage_wait_until_all_of_it_is_resolved` |
| 8-6-2-1 | A [Trigger] interrupts the damage | done | [77] #196 | `leader_trigger::with_double_attack_the_first_card_is_settled_before_the_second_moves`, `leader_trigger::the_second_damage_comes_even_if_the_first_trigger_kos_the_attacker` |
| 8-6-3 | An effect woken by another one waits until that one has resolved | done | [67] #170 | `leader_main_abilities::a_phase_activate_wakes_triggers` |
| 9-1-1 | Some rules apply by themselves when something happens | done | [63] #166 | `leader_ruleset::a_winning_hit_on_a_leader_with_an_empty_life_area_loses` |
| 9-1-2 | Such a rule applies at once, even in the middle of an effect | different on purpose | [72] #191 | Win Conditions are judged once, at the end of a transition (ADR-0014, ADR-0083). No card of the ruleset can tell the two apart: after setup, nothing puts a card back into a deck, and no transition can empty one Player's deck and defeat the other |
| 9-2-1 | Every Player who meets a defeat condition loses at that moment, both if both do | done | [72] #191 | `zone_empty::both_decks_reaching_0_cards_in_one_transition_is_a_drawn_game`, `zone_empty::a_player_meeting_two_defeat_conditions_has_one_loss` |
| 9-2-1-1 | Defeat by damage with no Life card | done | [63] #166 | `leader_ruleset::a_winning_hit_on_a_leader_with_an_empty_life_area_loses` |
| 9-2-1-2 | Defeat by an empty deck | done | [72] #191 | `zone_empty::a_player_whose_deck_reaches_0_cards_loses_in_the_transition_that_emptied_it`, `leader_ruleset::a_player_whose_last_deck_card_is_drawn_loses_by_deck_out`, `leader_ruleset::a_player_whose_when_attacking_draw_empties_the_deck_loses_before_the_attack_resolves`, `leader_main_abilities::a_phase_activate_draw_of_the_last_deck_card_loses_by_deck_out` |
| 10-1-1 | [Rush] | done | [66] #169 | `leader_abilities::a_rush_character_attacks_on_the_turn_it_was_played` |
| 10-1-2 | [Double Attack] | done | [74] #193 | `leader_attack_keywords::a_double_attack_hit_moves_two_life_cards_one_after_the_other`, `leader_attack_keywords::a_double_attack_hit_on_exactly_1_life_card_moves_it_and_the_game_goes_on`, `leader_attack_keywords::a_double_attack_hit_on_an_empty_life_area_loses_once`, `leader_attack_keywords::a_double_attack_that_loses_the_comparison_or_hits_a_character_moves_no_life_card` |
| 10-1-3 | [Banish] | done | [74] #193 | `leader_attack_keywords::a_banish_hit_moves_the_life_card_to_the_trash_where_both_players_see_it`, `leader_attack_keywords::a_banish_double_attack_moves_both_life_cards_to_the_trash` |
| 10-1-4 | [Blocker] | done | [65] #168 | `leader_battle::a_block_makes_the_blocker_the_target_and_taps_it` |
| 10-1-5 | [Trigger] | done | [77] #196 | `leader_trigger::a_used_trigger_reveals_the_card_runs_its_effect_and_puts_it_in_the_trash`, `leader_trigger::the_catalog_has_trigger_on_characters_and_on_event_cards` |
| 10-1-5-1 | On damage, the Life card may be revealed and its [Trigger] used instead of taking the card | done | [77] #196 | `leader_trigger::each_hit_that_moves_a_life_card_asks_its_owner`, `leader_trigger::a_used_trigger_reveals_the_card_runs_its_effect_and_puts_it_in_the_trash` |
| 10-1-5-2 | A Player who declines the [Trigger] takes the card without revealing it | done | [77] #196 | `leader_trigger::the_opponent_observes_the_same_for_a_declined_trigger_and_for_no_trigger` |
| 10-1-5-3 | The card is in no area while its [Trigger] resolves, and is trashed after it unless the effect says otherwise | done | [77] #196 | `leader_trigger::a_used_trigger_reveals_the_card_runs_its_effect_and_puts_it_in_the_trash`, `leader_trigger::a_trigger_that_plays_its_card_leaves_it_in_the_character_area` |
| 10-1-6 | [Rush: Character] | done | [74] #193 | `leader_attack_keywords::a_rush_character_character_attacks_a_rested_character_and_not_the_leader_on_the_turn_it_was_played`, `leader_attack_keywords::a_rush_character_character_attacks_the_leader_on_its_next_turn`, `leader_attack_keywords::no_attack_keyword_works_on_its_owners_first_turn` |
| 10-1-7 | [Unblockable] | done | [74] #193 | `leader_attack_keywords::an_unblockable_attack_cannot_be_blocked_and_can_be_countered`, `leader_attack_keywords::a_block_is_possible_again_after_an_unblockable_attack` |
| 10-2-1 | A K.O. is a defeat in battle or by an effect that says so, and no other trashing | done | [72] #191 | `leader_differences::an_on_ko_ability_does_not_wake_for_a_character_trashed_otherwise`, `leader_abilities::a_when_ko_d_ability_resolves_from_the_trash_after_a_battle_k_o`, `leader_abilities::a_when_ko_d_ability_resolves_from_the_trash_after_an_effect_k_o` |
| 10-2-1-3 | [On K.O.] and "cannot be K.O.'d" count only a K.O., not another way of being trashed | done | [72] #191 | `leader_differences::an_on_ko_ability_does_not_wake_for_a_character_trashed_otherwise`, `leader_durations::a_character_that_cannot_be_ko_d_survives_a_lost_battle`, `leader_durations::a_character_that_cannot_be_ko_d_survives_a_ko_effect`, `leader_durations::a_character_that_cannot_be_ko_d_is_still_trashed_by_another_effect` |
| 10-2-2 | [Activate: Main], never during a battle | done | [67] #170 | `leader_main_abilities::a_phase_activate_in_the_battle_window_is_rejected` |
| 10-2-3 | [Main] on an Event card | done | [76] #195 | `leader_event_cards::a_main_event_card_is_paid_for_and_trashed_before_its_effect_resolves`, `leader_event_cards::ember_volley_kos_the_chosen_character`, `leader_event_cards::a_main_event_card_in_a_battle_is_rejected` |
| 10-2-3-1-1 | A [Trigger] or another effect may use a [Main] effect at another moment | done | [77] #196 | `leader_trigger::a_trigger_may_use_its_cards_main_effect` |
| 10-2-4 | [Counter] on an Event card | done | [76] #195 | `leader_event_cards::a_counter_event_card_raises_the_power_for_that_battle_only`, `leader_event_cards::a_counter_event_card_in_the_main_phase_is_rejected` |
| 10-2-4-1-1 | A [Trigger] or another effect may use a [Counter] effect at another moment | done | [77] #196 | `leader_trigger::a_trigger_that_uses_a_counter_effect_ends_with_its_battle` |
| 10-2-4-1-2 | An effect uses a [Counter] effect only when it says so | done | [77] #196 | `leader_trigger::a_trigger_that_uses_a_counter_effect_ends_with_its_battle`, `leader_trigger::a_life_card_without_trigger_has_one_answer_the_owners_leader` |
| 10-2-5 | [When Attacking] | done | [66] #169 | `leader_abilities::a_when_attacking_ability_resolves_before_the_defender_has_priority` |
| 10-2-6 | [On Play] | done | [66] #169 | `leader_abilities::an_on_play_ability_draws_when_the_character_enters_the_character_area` |
| 10-2-7 | [End of Your Turn] | done | [80] #199 | `leader_timings::end_of_turn_effects_of_the_turn_player_resolve_before_those_of_the_opponent` |
| 10-2-8 | [End of Your Opponent's Turn] | done | [80] #199 | `leader_timings::end_of_turn_effects_of_the_turn_player_resolve_before_those_of_the_opponent` |
| 10-2-9 | [DON!! xX] | done | [81] #200 | `leader_don_effects::a_don_condition_turns_a_continuous_effect_on_at_x_and_off_below`, `leader_don_effects::a_don_condition_of_a_triggered_effect_is_read_when_it_would_activate`, `leader_don_effects::a_don_condition_refuses_an_activated_effect_below_x` |
| 10-2-10 | DON!! −X | done | [81] #200 | `leader_don_effects::don_minus_offers_every_don_card_of_the_cost_area_and_every_host`, `leader_don_effects::don_minus_with_too_few_don_cards_is_refused`, `leader_don_effects::a_don_minus_effect_resolves_after_its_cost` |
| 10-2-11 | [Your Turn] | done | [66] #169 | `leader_abilities::a_during_your_turn_effect_is_active_on_its_owners_turn_only` |
| 10-2-12 | [Opponent's Turn] | done | [80] #199 | `leader_timings::an_opponents_turn_effect_counts_when_its_card_is_attacked` |
| 10-2-13-1 | [Once Per Turn]: one use in a Turn | done | [67] #170 | `leader_main_abilities::a_once_per_turn_ability_used_twice_in_a_turn_is_rejected`, `leader_timings::a_once_per_turn_effect_used_in_the_opponents_turn_is_available_in_the_next_turn` |
| 10-2-13-2 | [Once Per Turn] is counted for each card | done | [67] #170 | `leader_main_abilities::once_per_turn_is_counted_for_each_card` |
| 10-2-13-3 | A second use in the Turn is refused, and its cost is not paid | done | [67] #170 | `leader_main_abilities::a_once_per_turn_ability_used_twice_in_a_turn_is_rejected` |
| 10-2-13-4 | A card that left and came back may use its effect again | done | [72] #191 | `leader_differences::a_character_returned_and_played_again_may_use_its_once_per_turn_ability_again` |
| 10-2-13-5 | A use lost to a cost that became impossible still counts | deferred | [87] #206 |  |
| 10-2-14 | Trashing a card chosen from the hand | deferred | [83] #202 |  |
| 10-2-15 | [On Block] | done | [80] #199 | `leader_timings::an_on_block_effect_resolves_after_the_block_took_effect` |
| 10-2-16 | [On Your Opponent's Attack] | done | [80] #199 | `leader_timings::an_on_your_opponents_attack_effect_resolves_after_when_attacking` |
| 10-2-17 | [On K.O.] resolves with its card in the trash (what counts as a K.O. is 10-2-1) | done | [66] #169 | `leader_abilities::a_when_ko_d_ability_resolves_from_the_trash_after_a_battle_k_o` |
| 11-1-1 | What happens to an endless loop | different on purpose | [63] #166 | The Trigger Cap refuses an Action whose effects never end, so no loop has to be settled (decided at checkpoint #171). |
| 11-2-1 | A card moved between secret areas because of what it is must be shown | deferred | [83] #202 |  |
| 11-2-2 | A revealed card is hidden again when the effect ends | deferred | [83] #202 |  |
| 11-3-1 | Only the Player of the effect looks at a secret area | deferred | [83] #202 |  |
| 11-3-2 | A card that is looked at stays where it is | deferred | [83] #202 |  |
| 11-3-3 | Cards that were looked at go back as they were | deferred | [83] #202 |  |

**Sections without a row.** These only define a word, describe the print of a card or repeat another
section:
2-1-1, 2-2-1, 2-3-2, 2-3-3, 2-3-3-1, 2-3-4, 2-4-3, 2-4-3-1, 2-5-2, 2-5-3, 2-5-6, 2-7-1, 2-8-1,
2-8-4, 2-8-4-1, 2-8-4-2, 2-11-2, 2-12, 2-12-1, 2-13, 2-13-1, 2-14-1, 2-14-3, 2-15, 2-15-1, 2-16,
2-16-1, 2-17, 2-17-1, 3-1-2, 3-1-2-1, 3-4-3, 3-7-1, 3-8-2, 4-1, 4-1-1, 4-1-2, 4-2-2, 4-3-2, 4-5-2,
4-6-1, 4-6-2-2, 4-7, 4-7-1, 4-7-2, 4-8-2, 4-9-1, 4-11, 4-11-1, 4-11-2, 5-1-1, 6-1-2, 6-5-6-2, 7-1-5-1, 8-1-1,
8-1-3-1-1, 8-1-3-3-1, 8-1-3-3-2, 8-1-3-3-4, 8-3-1-8, 8-4-1-4, 8-4-1-5, 8-5-1, 8-5-3, 8-5-4, 10-2-1-1,
10-2-1-2.
