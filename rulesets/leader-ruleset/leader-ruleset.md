# Ruleset: Leader

A duel between two Players, each led by a Leader who has Life Cards: a Player plays Characters with DON!! cards and attacks with their Characters and their Leader. A winning attack on a Leader deals damage: the top Life Card of its Player is taken by that Player into their hand, or used for its [Trigger] (see *[Trigger]*), two Life Cards one after the other for [Double Attack], to the trash for [Banish] (see *Attack keywords*), and a winning attack on a Leader whose Life area is empty makes its Player lose. It is the Small Ruleset's game with a Leader that attacks, a Life area, a first Turn without attacks, one DON!! card on the first Turn and DON!! cards given to a Leader or a Character, in the terms and numbers of the game it follows, with our own card names. Version 15 (`meta.version: 15`, ticket [82], ADR-0101 and ADR-0102) gives every card but a DON!! card colours and types, and a Leader and a Character attributes, holds each card of a main deck to a colour of its Leader, and adds seven Characters that ask about them (see *Types, attributes and colours*). It changes version 14 (ticket [81], ADR-0099 and ADR-0100), which adds DON!! conditions ([DON!! xX]), DON!! -X, and effects that place a DON!! card rested or give a rested one, with six Characters that use them (see *DON!! conditions and DON!! -X*). That version changes version 13 (ticket [80], ADR-0096, ADR-0097 and ADR-0098), which adds the timings and conditions of abilities: [On Block], [On Your Opponent's Attack], [End of Your Turn], [End of Your Opponent's Turn], [Opponent's Turn] and effects at the start of a Turn or of a Main Phase, at the end of a battle and on the use of an Event card, ten Characters that use them, the loss of an automatic effect whose card changes area, and a Battle that ends where its attacker or its target leaves in the Attack or the Block Step. It changes version 12 (ticket [78], ADR-0092, ADR-0093 and ADR-0094), which adds the mulligan, a redraw of the opening hand that each Player may take once before the Life Cards are dealt (see *Setup*), and a Player may concede at any moment (see *Concede*). It changes version 11 (ticket [77], ADR-0090 and ADR-0091), which adds [Trigger]: the owner of each Life Card a hit takes is asked, and may use its effect (see *[Trigger]*). That version changes version 10 (ticket [76], ADR-0089), which adds Event cards with [Main] or [Counter], five of them (see *Event cards*), and an attack whose attacker or target left the Battle ends it with no comparison (see *Attack*, ADR-0088). It changes version 9 (ticket [75], ADR-0087), which adds effects that last a battle, a Turn or until a later Turn (see *Lasting effects*), lets a counter help any card of the defender and adds eight Characters. That version changes version 8 (ticket [74], ADR-0085), which adds four attack keywords: [Double Attack], [Banish], [Unblockable] and [Rush: Character]. That version changes version 7 (ticket [73], ADR-0084), which adds Stage cards and two limits: a Player has at most 5 Characters and 1 Stage card, and plays another only by trashing one of theirs. That version changes version 6 (ticket [72], ADR-0083), which changes four rules of play: a Player whose Deck has no card left loses, the block comes before the counters, only a K.O. wakes [On K.O.], and a Character that leaves the Character area is a new card where it arrives. That version changes version 5 (ticket [70], ADR-0081), which takes those terms, multiplies power and counter by 1,000 and splits the old start of a Turn into the Refresh, Draw and DON!! Phases, with no rule of play changed from version 4 (ticket [67], ADR-0076), which adds [Activate: Main] abilities, once per Turn or not, to version 3 (ticket [66], ADR-0075), which adds Character and Leader abilities and [Rush] to version 2 (ticket [65], ADR-0074), which adds blockers and counters in the defender's window to version 1 (ticket [64], ADR-0072 and ADR-0073), which adds giving DON!! cards to version 0 (ticket [63], ADR-0069). The Leaders, the Characters, the Stage cards and the Event cards carry card effects.

This is the ruleset where rule decisions are mirrored from Phase K's ticket [63] (ADR-0069); given DON!! cards are ticket [64], blockers and counters are ticket [65], abilities are ticket [66], abilities used in the Main Phase are ticket [67], the terms and numbers are ticket [70], the rules of version 6 are ticket [72], Stage cards and the limits are ticket [73], the attack keywords are ticket [74], the effects that last are ticket [75], the Event cards are ticket [76], [Trigger] is ticket [77], the mulligan is ticket [78], the timings and conditions are ticket [80], the DON!! conditions and DON!! -X are ticket [81] and the types, attributes and colours are ticket [82]. The Duel Ruleset is frozen since ticket [63]. The encoding is `leader-ruleset.yaml`, the cards are in `leader-catalog.yaml` and two sample decks are in `decks/`. Formats: `../formats.md`. How far it follows the rules it is written after is listed section by section in `conformance.md`.

## Parameters

| Parameter | Value |
|---|---|
| Players | 2 |
| Starting player | Player 0 |
| Starting hand size | 5 |
| Hand size limit | No limit |
| DON!! cards | 10 per Player |

A card is **rested** or **active**: the instance state `tapped` means rested, and an active card is one whose `tapped` is false. The ids say `don` where the prose says DON!!.

## Player state

Each Player holds three values (ADR-0041), public:

| Name | Type | Starts at | Meaning |
|---|---|---|---|
| `first_turn_over` | bool | false | Whether the Player's own first Turn is over. It is set when that Turn's End Phase runs, and no Player attacks before it is. It is the Player's own first Turn (Turn 1 for Player 0, Turn 2 for Player 1): the Game's Turn 1 alone is `first_turn`, which cannot say this. |
| `attacking` | bool | false | Whether the Player's attack is in its window (see *Battle*). |
| `block_step_over` | bool | false | Whether the defender can no longer block in that attack: they blocked, or they countered with a Character or a [Counter] Event card, or the attacker has [Unblockable] (see *Battle*). |

The last two are the **Battle**. It is kept on the attacking Player, who is the Active Player, and not on the defending card or the defender (ADR-0074).

## Zones

Per Player:

| Zone | Visibility | Order matters |
|---|---|---|
| Deck | Hidden for everyone | Yes (the top card is the last card; cards are drawn from the top) |
| Hand | Visible to its owner only | No |
| Character area (`character_area`) | Public | No |
| Trash | Public | Yes (the top card is the last card put there) |
| DON!! deck (`don_deck`) | Hidden for everyone | Yes (cards are moved from the top) |
| Cost area (`cost_area`) | Public | No |
| Leader area (`leader_area`) | Public | No |
| Life area (`life_area`) | Hidden for everyone | Yes (the top card is the last card dealt) |
| Given DON!! cards (`given_don`) | Public | Yes (the top card is the last card given) |
| Stage area (`stage_area`) | Public | No |
| Damage area (`damage_area`) | Visible to its owner only | Yes |
| Trigger area (`trigger_area`) | Public | Yes |

The **Character area** holds at most 5 Characters of its Player and the **Stage area** at most 1 Stage card. No zone has a capacity: the limits are conditions of the actions that play cards (see *Play Character* and *Play Stage*, ADR-0084).

The **Life area** is face-down and unseen by both Players: each Player sees only how many cards it holds, and the identity of a card enters their sight when a hit moves it to its owner's Damage area, or both Players' sight when a [Banish] hit moves it to the trash. Its cards are the Life Cards. A face-down move must go into a public zone (ADR-0047), and a Life Card must be seen by nobody, so the zone is hidden, not public, and nothing is moved into it face-down.

The **Damage area** holds the Life Card a hit took while its owner decides about its [Trigger], and the **Trigger area** holds a Life Card whose [Trigger] is being used, revealed to both Players (see *[Trigger]*). Both are empty between two transitions, except while a question about a Life Card, or a Choice of its [Trigger], is pending.

## Cards

| Type | Fields | Instance state | Effects |
|---|---|---|---|
| Leader (`leader`) | `name`, `power`, `life`, `double_attack`, `banish`, `rush`, `don_minus`, `colours`, `types`, `attributes` | `tapped`, `recently_played`, `given_don_count`, `given_don_power`, `ability_used` | allowed (see *Abilities*) |
| Character (`character`) | `name`, `cost`, `power`, `counter`, `blocker`, `rush`, `rush_character`, `double_attack`, `banish`, `trigger`, `don_minus`, `colours`, `types`, `attributes` | `tapped`, `recently_played`, `given_don_count`, `given_don_power`, `ability_used`, `knocked_out` | allowed (see *Abilities*) |
| Stage card (`stage`) | `name`, `cost`, `trigger`, `colours`, `types` | `tapped` | allowed (see *Abilities*) |
| Event card (`event_card`) | `name`, `cost`, `main_timing`, `counter_timing`, `trigger`, `colours`, `types` | none | allowed (see *Event cards*) |
| DON!! card (`don`) | none | `tapped` | none |

`don_minus` is the X of the card's DON!! -X, 0 for none (see *DON!! conditions and DON!! -X*). `given_don_count` is an int that starts at 0: how many DON!! cards are given to the card (see *Given DON!! cards*). `given_don_power` is an int that starts at 0: the power they add, 1,000 each, always 1,000 times the count. `ability_used` is a bool that starts at false: whether the card's once-per-Turn ability was used this Turn (see *Abilities*). The engine resets no instance state when a card changes zone (it ends the card's Lasting Effects and nothing else, see *Lasting effects*), so this ruleset does it: a Character that leaves the Character area is a new card where it arrives (see *Leaving the Character area*). `knocked_out` is a bool that starts at false: whether the card left the Character area by a K.O.; it is the one state that a card in the trash can hold at a value other than its initial one. `life` of a Leader is the number of cards dealt to its Player's Life area at setup (the Setup Count, ADR-0070). `power` of a Leader or a Character is compared in an attack. `cost` is the number of DON!! cards a Character or a Stage card rests to be played. A Stage card has no power, no Counter Value and no given DON!! cards. An Event card has none of the three either: its `cost` is the number of DON!! cards it rests to be used, and `main_timing` and `counter_timing` are bools, its [Main] and [Counter] (each card here has one of the two). `counter` is an int, the **Counter Value**, the power the Character gives to the card it helps when it counters from the hand: 2000 for a Character of cost 1 or 2, 1000 for cost 3 or 4 and 0 for cost 5 or 6, and 0 cannot counter. `blocker` is a bool, whether the Character has [Blocker]: `quartz_golem`, `tide_warden`, `glacier_elk`, `bramble_guard` and `hearth_keeper` do. `rush` is a bool, whether the Character may attack on the Turn it was played: `spark_hound` may (see *[Rush]*). `rush_character`, `double_attack` and `banish` are bools, the keywords [Rush: Character], [Double Attack] and [Banish] (see *Attack keywords*); a Leader has `double_attack` and `banish` too. A Leader also has `rush`, false on all three, and the state `recently_played`, which stays false: the conditions of the attack's target read them of the attacker, a Leader or a Character, and no `where` of a param narrows by card type. [Unblockable] is no field: it is an effect of the card. `trigger` is a bool, whether the card has [Trigger]: it is true exactly for the cards that have the effect named `trigger` (see *[Trigger]*). The Leader has no `current_life`: the number of cards in the Life area is its life, and no win condition reads the Leader.

The catalog has three Leaders, `marshal_veyra` (power 5000, life 4), `oracle_brisel` (power 5000, life 5) and `keeper_odran` (power 5000, life 5), and sixty-four Characters of cost 1 to 6 and power 1000 to 8000, forty-two of them with abilities (see *Abilities*), two with [Trigger] (`tide_herald`, one of the forty-two, and `reef_lancer`) and five with an attack keyword (`mist_adder` [Unblockable], `cinder_shrike` [Banish], `dune_jackal` [Rush: Character], `twin_boar` [Double Attack] and `storm_maw` [Double Attack] and [Banish]): some cost 1, so a Character can be played on Turn 1, and the powers span ties with the Leaders' power 5000. It has two Stage cards, `banner_hall` (cost 2) and `archive_tower` (cost 1), and five Event cards, `ember_volley` and `scouts_ledger` with [Main] and `shield_hymn`, `undertow` and `vanishing_act` with [Counter] (see *Event cards*).

## Types, attributes and colours

Every card but a DON!! card has one or more **colours** and one or more **types**; a Leader and a Character have one or more **attributes** too (ADR-0101, ADR-0102). A card with several matches a question about any one of them. They are printed data of the card: no effect changes them. Each list is an Enum of the ruleset:

| Field | Enum | Values |
|---|---|---|
| `colours` | `colour` | `red`, `green`, `blue`, `purple`, `black`, `yellow` |
| `attributes` | `attribute` | `slash`, `strike`, `ranged`, `special`, `wisdom`, `unknown` |
| `types` | `card_trait` | `river_guild`, `forge_guild`, `tidefolk`, `wildkin`, `stoneborn`, `skyborne`, `emberfolk`, `grovekin`, `archivist`, `wayfarer` |

The colours and the attributes are those of the game this ruleset follows; the types are our own names. The attribute `unknown` stands for the printed "?". `marshal_veyra` is red, `keeper_odran` blue and `oracle_brisel` red and blue.

**Deck colours.** Each card of a main deck shares at least one colour with the Leader of its deck; a card that also has a colour the Leader lacks is legal. A Deck List with a card that shares none is refused when it is loaded, and the error names the card. A DON!! card has no colour, and the DON!! deck has no colour rule.

**Effects that ask.** An effect that names a type, an attribute, a colour or a card name applies to the cards that have it and to no other. A **type including** a word lists every declared type that holds the word; a name **including** a word is matched character for character in the card's name; a name in brackets is the whole name. Seven Characters of cost 2, power 3000 and Counter Value 2000 ask:

| Card | Colour, type, attribute | Text |
|---|---|---|
| `ferry_captain` | red, `river_guild`, strike | [Your Turn] your other Characters of type `river_guild` have +1000 power |
| `cinder_censor` | red, `emberfolk`, special | [On Play] a blue Character of an opponent has -2000 power during this turn |
| `kennel_warden` | red, `wildkin`, wisdom | [On Play] one of your Characters with "Hound" in its name has +2000 power during this turn |
| `mirror_duelist` | blue, `wayfarer`, slash | [On Play] a Character of an opponent with the attribute slash has -3000 power during this turn |
| `prism_binder` | blue, `archivist`, special | [On Play] one of your Characters of two or more colours has +2000 power during this turn |
| `margin_clerk` | blue, `archivist`, wisdom | [On Play] one of your [Ink Scholar] has +2000 power during this turn |
| `guild_steward` | blue, `wayfarer`, wisdom | [On Play] one of your Characters with a type including "guild" (`river_guild`, `forge_guild`) has +1000 power during this turn |

Each [On Play] asks its controller to choose the Character; with none to choose it asks nothing, and the rest of it is skipped.

## Decks

Each Deck List has three inputs:

| Input | Cards | Size | Copies |
|---|---|---|---|
| `leader` | Leader | 1 | one card |
| `main_deck` | Characters, Stage cards and Event cards, each sharing a colour with the Leader | 50 | at most 4 of each |
| `don_deck` | DON!! cards | 10 | any |

Deck A holds `marshal_veyra` and is Player 0's; deck B holds `keeper_odran` and is Player 1's. Every card of the main deck of A is red and every card of the main deck of B is blue; a card of both decks is red and blue. Both hold two `banner_hall`, two `archive_tower`, two `tide_herald` and two `reef_lancer`, and one each of `grave_beetle`, `spark_hound`, `harbor_crane` and `pyre_keeper`. Both hold `tinker_mole` (two in deck A, one in deck B) and `shield_hymn` (one in deck A, two in deck B). Deck A also holds two each of `rune_scribe`, `bramble_guard`, `squall_kite`, `vigil_owl`, `dawn_cantor`, `spark_tender`, `tidal_ram`, `storm_caller`, `quartermaster`, `ferry_captain`, `cinder_censor` and `kennel_warden`, and one each of `quartz_golem`, `ash_viper`, `dune_jackal`, `twin_boar`, `undertow`, `ember_volley`, `storm_maw`, `gale_piper`, `frost_weaver`, `chain_warden` and `stone_ward`. Deck B also holds two each of `scouts_ledger`, `null_sage`, `hearth_keeper`, `dusk_reaper`, `forge_adept`, `bulwark_tortoise`, `ink_scholar`, `gust_sparrow`, `anvil_smith`, `vault_warden`, `mirror_duelist`, `prism_binder`, `margin_clerk` and `guild_steward`, and one each of `herald_finch`, `banner_squire`, `mist_adder`, `vanishing_act`, `hush_moth`, `frost_binder` and `cairn_wisp`.

## Game Inputs

Each Player provides exactly one Leader, a main deck of 50 Characters, Stage cards and Event cards, each sharing a colour with the Leader, and a DON!! deck of 10 DON!! cards. The Leader starts in the Leader area, the main deck in the Deck, the DON!! cards in the DON!! deck. Nothing starts in the other zones.

## Setup

Before the first Turn, in this order. Each step runs for both Players, Player 0 first and then Player 1, before the next step starts. The Game waits for a decision in step 4 only:

1. **Placement.** Each Player's cards are placed in their zones: the Leader in the Leader area, the 50 main deck cards in the Deck and the 10 DON!! cards in the DON!! deck. Cards are placed in the order of the Deck List, one after another, so the first card listed ends at the bottom.
2. **Shuffle.** Each Player's Deck is shuffled with the Game's seeded random state. The DON!! deck is **not** shuffled.
3. **Draw.** Each Player draws 5 cards from the top of the Deck into the hand (Player 0 draws all 5, then Player 1 draws all 5). The top of the Deck is its last card.
4. **Mulligan.** Player 0 is asked whether to take a mulligan, and then Player 1, who decides after seeing that Player 0 did or did not take it, but none of its cards. It is a `Redraw` decision (the engine's word, ADR-0092): a Player who answers yes returns all 5 cards of the hand to the Deck, the bottom card of the hand first, the Deck is shuffled with the Game's random state, and they draw 5 cards from its top. A Player who answers no does nothing. Each Player is asked once, so a second mulligan does not exist. The opponent sees that the Player redrew, and no card. No win condition is judged while a Player is being asked.
5. **Life.** Each Player has as many cards dealt, one at a time, from the top of the Deck to the Life area as their Leader has `life`: the Setup Count (see *Glossary*). The Leaders have different `life`, so the Life areas differ in size. A count of 0 deals nothing; a Deck with fewer cards than the count fails Game creation, as any setup draw from an empty zone does.

Player 0 then takes the first Turn, in the same transition that takes the last of the two Answers.

## Turn

A Turn has five phases, in order: Refresh, Draw, DON!!, Main and End. Player 0's first Turn begins as soon as setup ends, with the last Answer of step 4. It begins inside setup, so nothing wakes at its start or at the start of its Main Phase: no Character or Stage is in play then, and no shipped Leader has such an ability. Turns are numbered from 1. The first three are automatic and run, in this order, what one Start phase ran before version 5 (ADR-0081).

### 1. Refresh Phase (automatic)

1. End the Active Player's effects that last until the start of their Turn (`own_next_turn`, see *Lasting effects*).
2. The effects at the start of a Turn resolve (the Moment `turn_start`), before anything else of the phase.
3. Return the Active Player's given DON!! cards: every card in that zone moves to their cost area, top first (the step moves up to 10 cards, the size of the `don_deck` input, so it moves all there are), and `given_don_count` and `given_don_power` become 0 on their cards in the Character area and then in the Leader area.
4. Set the Active Player's cards in the cost area, in the Character area, in the Leader area and in the Stage area active (a card that has no `tapped` state is not affected). The cards returned by step 3 are in the cost area, so they become active here. A card that cannot be made active (`become_active`, see *Lasting effects*) stays rested.
5. Clear `recently_played` on the Active Player's cards in the Character area.

### 2. Draw Phase (automatic)

On the Game's first Turn, Turn 1, and only then, nothing is drawn. On every other Turn the Active Player draws 1 card from the top of the Deck to the hand. Player 1 therefore draws on Turn 2 and Player 0 on Turn 3.
- A Player whose Deck is emptied by this draw has lost (see *Win Conditions*); the Turn goes on to the DON!! Phase and Main, and the Game ends at the end of the transition.

### 3. DON!! Phase (automatic)

On the Game's first Turn the Active Player moves 1 card from the top of their DON!! deck to their cost area. On every other Turn they move 2 cards, one at a time. If the DON!! deck has fewer cards than it should move, the cards that are there move (a DON!! deck of 1 card still moves its last card); when it is empty nothing moves, the cost area does not grow, and an empty DON!! deck never makes a Player lose. Each Player has 10 DON!! cards: Player 0 moves 1 on Turn 1 and 2 on each of Turns 3, 5, 7 and 9, so its tenth and last DON!! card moves on Turn 11 (one card); Player 1 moves 2 on each of Turns 2, 4, 6, 8 and 10, so its DON!! deck is empty after Turn 10. Each then has 10 DON!! cards, in the cost area or given, until a DON!! -X returns some to the DON!! deck, from where this phase moves them again, active (see *DON!! conditions and DON!! -X*).

### 4. Main Phase

The effects at the start of the Main Phase resolve first (the Moment `main_start`), before the Player acts; a condition on the Hand is read then, after the Draw Phase. The Active Player may take Play Character, Replace Character, Play Stage, Replace Stage, Use an Event card, Give DON!!, Use DON!! -X and Attack actions and use the [Activate: Main] abilities of their Leader, their Characters in the Character area and their Stage (see *Activate*), in any order, and Pass Turn, which ends the Main Phase and is the only way to leave it. Only the Active Player acts in the Main Phase, with two exceptions besides conceding (see *Concede*). The `Answer` to a Card Choice is the chooser's, who may be the other Player (a `cairn_wisp` that an effect K.O.'d). In the window of their own attack only the defender responds (with a Block, a Counter or a [Counter] Event card), and the attacker's only Action is the Pass that resolves each response (see *Battle*). With the attack on the Stack and before anyone holds Priority, the attacker answers the Card Choice of a [When Attacking] ability (`hush_moth`, `squall_kite`) and the defender that of an [On Your Opponent's Attack] ability (`vigil_owl`); after the attacker's Pass has resolved a Block, the defender answers that of an [On Block] ability (`bramble_guard`) before Priority goes on.

### 5. End Phase (automatic)

First every [End of Your Turn] effect of the Active Player resolves (the Moment `own_turn_end`), then every [End of Your Opponent's Turn] effect of the other Player (`opponents_turn_end`); an effect that asks a question pauses the phase, which goes on with the Answer. Then the Active Player's `first_turn_over` becomes true: they may attack from their next Turn on. `ability_used` becomes false on both Players' Leaders and on their Characters in the Character area, so every [Once Per Turn] ability, one used in the opponent's Turn included, may be used again in the next Turn. Then the effects that end with this Turn end, in this order: the non-Turn Player's effects that last until the end of their opponent's next Turn (`opponents_next_turn`), the ones they gave in an earlier Turn only (the Active Player has no effect in that group: theirs end in their opponent's End Phase); the Active Player's `turn` effects; the other Player's `turn` effects (see *Lasting effects*).

## Actions

A Player may always concede (see *Concede*); the Actions below are those of the Main Phase and of a Battle window.

### Play Character

A Character of the acting Player's own hand, while the Player has fewer than 5 Characters in the Character area (with 5 the play is refused, and *Replace Character* is the way to play it). Cost: rest as many active cards of the acting Player's own cost area as the Character's `cost`; the Player needs at least that many active, otherwise the play is refused (the opponent's DON!! cards do not count). The DON!! cards rested are the first active cards, in the order they entered the cost area (DON!! cards are interchangeable, so the engine chooses). A cost of 0 rests nothing. Effect: the Character moves from the hand to the Character area and is recently played until the Refresh Phase of its Player's next Turn, so it cannot attack this Turn (unless it has `rush`, see *[Rush]*, or, for a Character target only, `rush_character`, see *Attack keywords*).

### Replace Character

A Character of the acting Player's own hand and one of the Player's own Characters in the Character area, the one to trash, while the Player has 5 Characters there (`replace_character`; with fewer than 5 it is refused). Cost: as for *Play Character*, paid first. Effect: the trashed Character leaves the Character area (see *Leaving the Character area*) with `knocked_out` false, so the DON!! cards given to it return rested and pay nothing of this play, and its [On K.O.] does not wake: trashing a Character for the limit is rule processing and no K.O. It goes to the top of its owner's trash, and then the new Character enters the Character area and is recently played. Its [On Play] ability resolves after the Action. No Player ever has a 6th Character.

### Play Stage

A Stage card of the acting Player's own hand, while the Player's Stage area is empty. Cost: rest as many active cards of the cost area as the Stage card's `cost`. Effect: it moves to the Stage area, where it is active.

### Replace Stage

A Stage card of the acting Player's own hand and the Stage card in the Player's Stage area (`replace_stage`; with an empty Stage area there is none, so it is not listed). Cost: as for *Play Stage*. Effect: the old Stage card is set active, as a new card is, and goes to the top of its owner's trash, and then the new one moves to the Stage area. A Player never has 2 Stage cards in play.

A Stage card cannot attack, block, be attacked, counter or be given a DON!! card: no parameter of those actions admits it, so each is refused with a typed error, the GameState unchanged.

### Use an Event card

A [Main] Event card of the acting Player's own hand (`use_event_card`), in the Main Phase. Cost: rest as many active cards of the cost area as the card's `cost`. Effect: the card goes to the top of its owner's trash, and its effect, which this move wakes, resolves in the same Action, pausing at its Card Choice. So the card is in the trash before the effect starts (see *Event cards*). After the effect, the abilities that react to the use of an Event card resolve (the Moment `event_card_used`). A [Counter] Event card is refused here (`WhereConditionNotMet`).

### Give DON!!

A DON!! card of the acting Player's own cost area and a **host**: the acting Player's own Leader, or one of their own Characters in the Character area. Cost: rest the DON!! card, which must be active. Effect: the DON!! card moves from the cost area to the acting Player's given DON!! cards, the host's `given_don_count` goes up by 1 and its `given_don_power` by 1,000. The Action (`give_don`) may be taken any number of times in the Main Phase, one DON!! card each. It is rejected, with the GameState unchanged, for a rested DON!! card, a DON!! card of the opponent or not in the cost area, a host that is not the acting Player's Leader or Character in the Character area, and a Player who is not the Active Player. See *Given DON!! cards*.

### Use DON!! -X

The acting Player's own Leader or one of their own Characters in the Character area that has a DON!! -X, in the Main Phase (`use_don_minus`): its `ability_used` is false, that is, no [Once Per Turn] ability of it was used this Turn, and the Player has at least X DON!! cards in their cost area and given DON!! cards together. The Player names the X cards one by one: a DON!! card of their cost area, active or rested, or a host with a given DON!! card, one of which then returns. Each returns to the DON!! deck, active. Then the effect happens. It is rejected, with the GameState unchanged, for a card with no DON!! -X, a card whose [Once Per Turn] ability was used this Turn, that is, whose `ability_used` is true, fewer than X DON!! cards, or a card of the opponent or outside the Leader area and the Character area (`NoAlternativeMatched` at `card`), and for a Player who is not the Active Player (`NotDecidingPlayer`). A Choice that names another card than one offered is rejected too (`CardNotCandidate`).

### Attack

Listed only when the Active Player's `first_turn_over` is true: no Player attacks on their own first Turn (Turn 1 for Player 0, Turn 2 for Player 1), and this holds for both kinds of attacker below.

- The **attacker** is an active Character of the acting Player that was not played this Turn (or that has `rush`, see *[Rush]*, or `rush_character`, see *Attack keywords*), or the acting Player's active Leader. A card that cannot attack (`attack`, see *Lasting effects*) is no attacker.
- The **target** is a rested Character of the opponent, or the opponent's Leader. A Leader can be attacked, rested or not, except by a [Rush: Character] Character (without [Rush]) on the Turn it was played.

Cost: the attacker rests, even when nothing else happens, and the Player's `attacking` becomes true. The rest of the attack does not happen yet: it is pushed onto the Stack and opens the window `battle` for the defender (see *Battle*); the abilities that wake when the attack is declared resolve right after it is pushed (see *Abilities*), before the defender can act, and the attack **resolves** when the defender passes with the attack on top of the Stack. Then the attack **wins** when the attacker's **attack power**, its `power` plus its `given_don_power`, is at least the **defending power**, the target's `power` (a tie wins; the target's given DON!! cards are not added). Both powers are read with the Lasting Effects on the card at that moment, so what a counter gave is in the target's. The target is the one the attack names, or the blocker if the attack was blocked. An attack whose attacker or target left its area is not compared: it **Fizzles**, and nothing of it happens but the effects at the end of the battle and the last four steps below (`on_fizzle`, ADR-0088). It does so at once, with no Pass, when the card left in the Attack Step (by an ability of the declaration) or in the Block Step (by a block), and at the defender's Pass when it left in the Counter Step (see *Battle*). Otherwise:
- a Character target is **K.O.'d**, unless it cannot be K.O.'d (`be_koed`, see *Lasting effects*): it leaves the Character area (see *Leaving the Character area*) with `knocked_out` true and goes to the top of its owner's trash;
- a Leader target takes damage, one Life Card at a time: the top card of its owner's Life area moves to their Damage area (the Life Card is moved face-up, so its owner sees it and the other Player sees only that a card moved), where its owner takes it to their hand or uses its [Trigger] before anything else happens (see *[Trigger]*), or, for an attacker with [Banish], to their trash, where both see it; an attacker with [Double Attack] does this a second time if a Life Card is left (see *Attack keywords*). "Their" is the target's owner, which with exactly 2 Players is the attack's controller's opponent (`player: opponent`, ADR-0071; the attack resolves in the defender's `Pass`, so the acting Player there is the defender). If the Life area is empty when the damage starts, the draw finds no card and the owner loses (see *Win Conditions*).

An attack whose attacker's attack power is below the defending power itself changes nothing, when it resolves, but the attacker's resting (its cost) and the Battle states (a [When Attacking] draw may already have happened when the attack was declared): whatever the result, the effects at the end of the battle resolve (the Moment `battle_end`), and then the last effects of the attack end the effects that last during this battle, the attacker's first and then the defender's, and set `block_step_over` to false and `attacking` to false, in that order. An attack that Fizzles reaches the same Moment and runs the same four steps, so no Battle state and no `battle` effect stays; its cost is not paid back (the attacker rests, if it is still in play) and no Life card moves. An attack that never resolves because the Game ended (a [When Attacking] draw of the last card of the Deck) leaves `attacking` set, which nothing can read, as the Game is over.

### Block

A Character of the acting Player's own Character area that has [Blocker] and can block (`block`, see *Lasting effects*), in the window of an attack of the opponent, once per Battle and only before any counter: the Player's opponent has `attacking` true and that opponent's `block_step_over` (the attacker's, the Player who holds the Battle) is false, which only the defender of an attack in its window satisfies (a second block, a block after a counter, a block of an [Unblockable] attacker, a Character without [Blocker] and the attacker are rejected, with the GameState unchanged). Cost: the blocker rests, which must be active, and `block_step_over` becomes true. Effect, when the item resolves: the blocker becomes the target of the attack (the Rebind effect, ADR-0074). No action declines the block: the defender's first counter, or the Pass that resolves the attack, does (ADR-0083).

### Counter

A Character of the acting Player's own hand with a `counter` above 0 (`card`) and the card it helps (`helped`), the acting Player's own Leader or one of their Characters in the Character area, in the window of an attack of the opponent, any number of times. The defender chooses `helped`: it need not be the card that is attacked, and a counter that helps another card leaves the result of the battle as it was. Cost: `card` moves to the top of its owner's trash, which is public, so the Stack shows it, and `block_step_over` becomes true: after a counter nobody blocks in this Battle. Effect, when the item resolves: `helped` has the Counter Value of `card` more power during this battle (a Lasting Effect of Duration `battle`). It is rejected, with the GameState unchanged, for a card with `counter` 0, a card not in the hand and the attacker, and for a `helped` that is not the acting Player's own Leader or Character in the Character area.

### Counter with an Event card

A [Counter] Event card of the acting Player's own hand (`counter_with_event_card`), in the window of an attack of the opponent, any number of times and in any order with *Counter*, also after a Block. Cost: rest as many active cards of the cost area as the card's `cost`, move the card to the top of its owner's trash, and `block_step_over` becomes true. Effect: the card's effect, which the move to the trash wakes, resolves **as the card is used**, pausing at its Card Choice, before the attacker has Priority. A Character counter adds its power at the attacker's Pass instead. The two differ in timing and in no result: nothing of either Player happens between them. The Stack Item this Action pushes has no effect of its own, and the attacker's Pass takes it off. The abilities that react to the use of an Event card resolve after the card's effect (`event_card_used`). A [Main] Event card is refused here (`WhereConditionNotMet`).

### Activate

The Active Player uses an [Activate: Main] ability of their Leader, of one of their Characters in the Character area or of their Stage card, in the Main Phase, while the Stack is empty, with `Action::Activate { player, card, ability }` (ADR-0076): a **Phase Activate**. The phase `main` declares `abilities: true`; no other phase and no window does, so an Activate is rejected in the window `battle` (`AbilitiesNotInWindow`), in the Refresh, Draw, DON!! and End Phases (no Player acts there) and by the other Player (`NotDecidingPlayer`). The ability must exist (`NotAnActivatedAbility`), the card must be the acting Player's own (`NotCardOwner`) and in the Leader area, the Character area or the Stage area (`CardNotInZone`, naming the Leader area, otherwise), in this order. The ability's `if` must hold (`AbilityConditionNotMet`), then its cost is paid in order (`CardAlreadyTapped`, `NotEnoughUntappedCards`), and the rejection of any of them changes nothing and has no Events.

A Phase Activate **resolves at once**, in its own transition: the cost Events, then the ability's effects with the card as `self`, then the triggers they wake, then the win conditions. Nothing is pushed on the Stack, no window opens, Priority is not set, and the ability does not Fizzle, even if a cost moved its card. The Active Player is still in the Main Phase afterwards and may take another action.

**[Once Per Turn]** is the ability's own rule, not the engine's: it reads the card's `ability_used`, its first effect sets it to true, and the End Phase sets it back to false for both Players' Leaders and Characters in the Character area, so it may be used again in the next Turn (`AbilityConditionNotMet` for a second use of an [Activate: Main] in a Turn). An ability without that state is limited by its cost alone. A DON!! -X is refused by its action and not by an `if`: the `where` of *Use DON!! -X* takes no card whose `ability_used` is true, so a second use of a [Once Per Turn] DON!! -X is `NoAlternativeMatched`, and a DON!! -X that is not [Once Per Turn] never sets the state and may be used again in the Turn. The state is one for each card, so a card may not print two [Once Per Turn] abilities, nor a [Once Per Turn] ability beside a DON!! -X that is not one; no card does.

The shipped abilities:
- `keeper_odran` (Leader), [Once Per Turn]: the cost rests 2 active cards of the cost area, and the Player draws 1 card from the Deck to the hand.
- `anvil_smith` (Character), [DON!! x1] [Once Per Turn]: no cost; a DON!! card of the DON!! deck is placed in the cost area, rested (nothing with an empty DON!! deck).
- `tinker_mole` (Character, not once per Turn): the cost rests the mole itself, and the Player moves 1 card from the top of the DON!! deck to the cost area, so it is limited to once between two Refresh Phases, which set it active. With the DON!! deck empty the cost is still paid and nothing moves (the transition records `DrawFromEmptyZone`); that is no loss.
- `rune_scribe` (Character), [Once Per Turn]: the cost rests 1 active card of the cost area, and the scribe sets itself active, unless it cannot be made active (`become_active`: the cost is paid all the same), so it may attack again this Turn (being active does not lift the rule that a Character played this Turn does not attack, unless it has `rush`, or `rush_character` against a Character).
- `archive_tower` (Stage card, not once per Turn): the cost rests the tower itself and 1 active card of the cost area, and the Player draws 1 card from the Deck to the hand. Its rest limits it to once between two Refresh Phases.

The Legal Actions of the Main Phase are the Declared Actions, then the Activates of the Active Player's cards in the three Active Zones that `transition` accepts, in ascending Card Instance Id and then Ability Index. An ability that is used up, whose cost rests its own card while that card is rested (`tinker_mole`, `archive_tower`) or whose cost cannot be paid is not listed.

### Concede

A Player may concede at any moment of the Game: in their own Turn or the other's, in a Battle window, while a decision is pending (theirs or the other Player's) and before the first Turn. The Player loses at once and the other wins; the reason of the loss is that they conceded, not a win condition, and no win condition is judged. Nothing pending resolves. No card forces, stops or replaces a concession. Conceding is never listed among the Legal Actions (ADR-0093).

### Pass Turn

Ends the Turn: the Active Player's End Phase runs, then the next Player in seat order begins their Turn, and their Refresh, Draw and DON!! Phases run at once. All of it is one transition unless an effect asks a question on the way (`dusk_reaper` does, in the End Phase): the Game then waits for that Answer, in the phase that asked, and goes on from there in the transition of the Answer. So the Game waits in the Active Player's Main Phase, in a Battle window, which is inside that Main Phase and where the Player with Priority decides (the defender Blocks, Counters or Passes; after a response the attacker decides its Pass), or at the question of an effect, the End Phase included.

## Win Conditions

In this order, both `loser: owner`:

1. `life_out`: a draw from an empty Life area, which a winning attack on a Leader with no Life Card left makes. A Life area that is at 0 is not a loss by itself: the Player loses by the hit that finds it empty, so a Leader of `life` 4 is taken by five winning hits of one damage, and by fewer with [Double Attack].
2. `deck_out`: the Player has no card in their Deck, whatever emptied it: the draw of the last card is enough, and no draw from the empty Deck is waited for (`zone_empty: deck`, ADR-0083). The draws of this ruleset are the Draw Phase's, those of the abilities (`herald_finch` [On Play], `raider_wolf` or `marshal_veyra` [When Attacking], `keeper_odran` or `archive_tower` [Activate: Main], `pyre_keeper` and `tide_herald` [On Play], `gust_sparrow` [When Attacking], `vault_warden` with its DON!! -2, `forge_adept` at the start of a Main Phase), that of the Event card `scouts_ledger` and that of its [Trigger].

The win conditions are checked after every action and at the end of setup, which is the end of the transition that takes the last Answer of *Setup*, but not while setup waits for an Answer and not after a concession, which ends the Game by itself. They are checked once per transition and after everything the transition runs, including the automatic phases it triggers. For example, if passing the Turn begins a Turn whose Draw Phase draws the last card of the Deck, the DON!! Phase still runs (the DON!! cards move), the Game enters the Main Phase, and only then, at the end of the transition, the win conditions are checked and the Game ends. A draw by an ability of the last card ends the Game the same way, at the end of the transition that ran the ability. For a [When Attacking] ability that transition is the attack's own, so the Game ends before the attack resolves, with `attacking` still set, which nothing can read, as the Game is over. The Game ends at once: no action is accepted afterwards. No card of this ruleset can tell this from a condition that applies in the middle of an effect: after setup, nothing puts a card back into a Deck, and no transition can empty one Player's Deck and defeat the other.

A Player who concedes loses by no win condition (see *Concede*).

**No Game is drawn.** A drawn Game needs two Players to lose in one transition. After setup, a card leaves a Deck only by a draw or a move of the Player who acts or whose Turn begins: the Draw Phase, which runs for the new Active Player alone in the transition that changes the Turn, that of the `pass_turn` or of the Answer that ends an End Phase that asked (the starting Player does not draw on Turn 1), and the abilities that draw for their controller when it is the Active Player who acts (an [On Play] ability in their own `play_character` or `replace_character`, or in the `Answer` that resumes it after a Card Choice, as `pyre_keeper`'s draw is; a [When Attacking] ability in their own `attack`; `keeper_odran` or `archive_tower` in their own Phase Activate; `vault_warden` in their own Use DON!! -X), and `scouts_ledger`, a [Main] card that the Active Player alone uses (the abilities of the other Player draw from the Deck only when they enter the Character area, attack or are used in the Main Phase, which only the Active Player brings about, but for a `tide_herald` that its own [Trigger] plays, below). `forge_adept` draws for its owner at the start of their own Main Phase, in the transition that begins their Turn, after their own Draw Phase, and no other effect of a Moment draws from a Deck. No `on_fizzle` draws. A draw from the Life area happens only as an `attack` resolves, in the Pass of its defender or in the `Answer` that goes on with it, for the defender alone, and neither runs a Draw Phase. The only draws from a Deck there are the defender's own, of a [Trigger] (`scouts_ledger`) and of the [On Play] of a `tide_herald` that its [Trigger] played (an [On K.O.] ability draws from the DON!! deck, whose empty zone is no loss). Setup leaves cards in each shipped Deck. So no transition holds both, and each holds one Player's loss at most.

## Lasting effects

A card's power, or what it may do, can be changed by an effect that lasts (ADR-0086): an amount added to its `power`, or a prohibition. Several may be on one card at once, each with its own end and its own controller, the Player whose action or card gave it. Both Players see them. The values are read from the effects each time: a power may be below 0, and a Character with such a power stays in play.

**Durations.** An effect has one of four, and it ends:

| Duration | It reads | It ends |
|---|---|---|
| `battle` | during this battle | as the attack resolves or Fizzles: the attacker's effects first, then the defender's |
| `turn` | during this turn | in the End Phase of this Turn: the Active Player's effects first, then the other Player's |
| `opponents_next_turn` | until the end of your opponent's next Turn | in the End Phase of the next Turn of the controller's opponent, before the `turn` effects |
| `own_next_turn` | until the start of your next Turn | as the first step of the controller's next Refresh Phase, before anything becomes active |

"Your opponent's next Turn", for an effect that begins in the opponent's Turn, is not the current Turn but the one after. Among one Player's effects that end at the same time, the order is the order they began.

**Prohibitions.** A card under one of them cannot do the thing, whatever would otherwise allow it:

| Prohibition | What it forbids |
|---|---|
| `attack` | to be an attacker ([Rush] does not lift it); an attack already declared goes on |
| `block` | to block |
| `become_active` | to be set active by the Refresh Phase, by `rune_scribe`'s ability, whose cost is paid all the same, or by the [End of Your Turn] ability of `hearth_keeper` |
| `be_koed` | to be K.O.'d, by a battle or by an effect (`ash_viper`, `ember_volley`, the [Trigger] of `reef_lancer`); it may still be trashed (`pyre_keeper`, `replace_character`) or returned to the hand |

**Set power to 0** (`null_sage`) takes away the power the card has above 0 at that moment, so a later change still adds to what is left; a card at 0 or below is left as it is. A card that would set a card of the Turn Player to 0 would also have to count its `given_don_power`; `null_sage` acts in its controller's Turn, when the 1,000 of each of the opponent's given DON!! cards is not counted; what a [DON!! xX] adds, as `tidal_ram`'s does, already is, inside `power`.

**A power threshold** ("4000 power or less") counts the given DON!! cards of a Character on its owner's Turn: it reads `power` plus `given_don_power` wherever it can resolve on that Turn. The [Trigger] of `reef_lancer` runs on the attacker's Turn and does. The [On Play] of `ash_viper` and the [Main] of `ember_volley` resolve only on their controller's Turn, when the 1,000 of each of the opponent's given DON!! cards is not counted, so they read `power`, which already holds what a [DON!! xX] adds (`tidal_ram`).

A card that changes area loses every Lasting Effect on it. A card that leaves the Character area is set active by the steps of *Leaving the Character area*: that is the reset of a new card, not an effect that makes it active, so `become_active` does not stop it.

## Battle

An attack opens the Response Window `battle` for its defender (ADR-0037, ADR-0074). The attack is the **Opening Item** of the Stack: a Stack Item the attack's Action pushed, with the cards it names bound to its parameters. The Player with Priority is the first Player other than the controller of the top item, so the defender holds it after the attack is pushed, and the window is open exactly while the Stack is not empty. What each Player may do in it:
- **The defender** may Block (at most once, only before any Counter, and never against [Unblockable]), Counter with a Character or a [Counter] Event card (any number of times, in any order) and Pass. A Block or a counter of either kind is an item of the defender's, pushed on top: the attacker then holds Priority. So the window has two steps, the **Block Step** and then the **Counter Step**; the first counter, or the Pass that resolves the attack, declines the block.
- **The attacker's** only Action is the Pass that resolves each response of the defender (a Card Choice of their [When Attacking] ability is answered before, with `Answer`). Their Pass **resolves** the top item, which is a block or a counter, and Priority returns to the defender. The attacker never responds.
- **Questions around the window.** The Card Choice of a [When Attacking] ability is the attacker's and that of an [On Your Opponent's Attack] ability (`vigil_owl`) is the defender's, both answered before anyone holds Priority; that of an [On Block] ability (`bramble_guard`) is the defender's, asked once the attacker's Pass has resolved the Block.
- **A defender's Pass** with the attack on top of the Stack resolves the attack, or Fizzles it. A Pass with a block or a counter on top is the attacker's.

**The Battle ends where a card left** in the Attack or the Block Step (ADR-0097). If a [When Attacking] or [On Your Opponent's Attack] ability takes the attacker or the target out of its area, the attack Fizzles in the transition that declared it, or in the Answer that finished those abilities: no window is played. If a Block or an [On Block] ability takes the attacker or the blocker out, the attack Fizzles when the attacker's Pass has resolved the Block and its abilities. A first target that leaves after the blocker took its place changes nothing.

A [Counter] Event card can make the attacker or the target leave its area (`undertow`, `vanishing_act`). Then the attack Fizzles at the defender's Pass: there is no comparison, so no card is K.O.'d and no Life card moves. The **Counter Step ends with the defender's Pass**, so until then the defender may still use counters, with no effect on the battle. A card that leaves and is neither the attacker nor the target (of the defender or of the attacker) changes nothing of the attack.

A counter adds to the power of the card it names until the battle ends (see *Counter*), as `shield_hymn` does. A block comes before every counter, so the defender knows which card defends when they choose whom to help. No counter carries from a Battle to the next: the attack ends the `battle` effects as it resolves or Fizzles.

One Game ends inside a Battle: a [When Attacking] draw of the last card of the attacker's Deck ends it in the attack's own transition, before the window is played (see *Win Conditions*). The attack never resolves and `attacking` stays true, which nothing can read, as the Game is over. It is not an attack that Fizzles, after which the Game goes on.

Outside an attack no window is open: the Stack is empty and `Pass` is not listed.

## Abilities

Card effects act in three Active Zones, the Leader area, the Character area and the Stage area, in that order (ADR-0075, ADR-0084): a Leader's, a Character's or a Stage card's continuous, triggered and activated effects are active from any of them, and from no other zone. The shipped abilities are our own and use the timings below.

| Timing | When it happens | Where the card is | Shipped by |
|---|---|---|---|
| **[On Play]** | the Character enters the Character area (`enter: character_area`) | the Character area | `herald_finch` and `tide_herald` draw a card; `quartermaster` gives 1 rested DON!! card of its controller's cost area to their Leader or one of their Characters, both chosen, and asks nothing with none rested; `ash_viper` K.O.s an opponent's Character of power 3000 or less that its controller chooses, as an attack K.O.s it (see *Leaving the Character area*), and does nothing to one that cannot be K.O.'d; `harbor_crane` returns one of its controller's Characters of cost 3 or less to their Hand; `pyre_keeper` trashes one of its controller's Characters of cost 2 or less, which is no K.O., and then draws 2 cards. Each of these last three asks nothing when no Character qualifies, and does nothing else then, `pyre_keeper`'s draw included. `cinder_censor`, `kennel_warden`, `mirror_duelist`, `prism_binder`, `margin_clerk` and `guild_steward` change the power of a Character that has the colour, the name, the attribute, the number of colours or the type they ask for (see *Types, attributes and colours*). `frost_weaver` gives an opponent's Character -2000 power during this turn; `null_sage` sets the power of an opponent's Character to 0 during this turn; `chain_warden` makes an opponent's Character unable to attack, and `frost_binder` unable to be made active, until the end of the opponent's next Turn; `stone_ward` makes one of its controller's Characters, itself included, unable to be K.O.'d until the start of its controller's next Turn. Each of these five asks its controller to choose the Character; `frost_weaver`, `null_sage`, `chain_warden` and `frost_binder` ask nothing when the opponent has no Character, and the rest of their ability is skipped |
| **[When Attacking]** | its card is declared as an attacker, so in the attack's own transition, or in the `Answer` to its Card Choice, after the cost and before the defender's window | the Leader area or the Character area | `marshal_veyra` draws a card if she has at most 3 cards in her hand; `raider_wolf` draws a card; `gust_sparrow` ([DON!! x1]) draws a card; `gale_piper` has +1000 power during this battle; `hush_moth` makes an opponent's Character, of its controller's choice, unable to block during this turn; it asks nothing when the opponent has no Character, and the rest of it is skipped; `squall_kite` returns an opponent's Character of cost 2 or less, of its controller's choice, to its owner's Hand; it asks nothing when no Character qualifies |
| **[On K.O.]** | the card is K.O.'d: by a battle or by an effect that says so (`ash_viper`, `ember_volley`, the [Trigger] of `reef_lancer`), and not by another way of being trashed (`pyre_keeper`, a counter, `replace_character` for the Character limit, a Life Card that a [Banish] hit moves) | the trash (wherever the card is when the move is scanned) | `grave_beetle`: its controller moves a card from the top of the DON!! deck to the cost area (nothing happens when the DON!! deck is empty, and that is no loss); `cairn_wisp`: an opponent's Character, of its controller's choice, has -1000 power during this turn; it asks nothing when the opponent has no Character, and the rest of it is skipped |
| **[Your Turn]** | the effect is active while it is its owner's Turn and its carrier is in an Active Zone | the Leader area, the Character area or the Stage area | `oracle_brisel` has +1000 power; `banner_squire` gives its controller's Leader +1000 power; `banner_hall` gives its controller's Characters +1000 power; `ferry_captain` gives its controller's other Characters of type `river_guild` +1000 power |
| **[Activate: Main]** | the Active Player uses it (see *Activate*), at once | the Leader area, the Character area or the Stage area | `keeper_odran` ([Once Per Turn]), `tinker_mole`, `rune_scribe` ([Once Per Turn]), `archive_tower`, `anvil_smith` ([DON!! x1] [Once Per Turn]) |
| **[On Block]** | a Block of this card takes effect, at the attacker's Pass | the Character area | `bramble_guard` returns an opponent's Character of cost 3 or less, of its controller's choice, to its owner's Hand; it asks nothing when no Character qualifies |
| **[On Your Opponent's Attack]** | the other Player declares an attack; after the attacker's [When Attacking] abilities | the Leader area, the Character area or the Stage area | `vigil_owl` ([Once Per Turn]): with 4 cards or fewer in Hand, an opponent's Character, of its controller's choice, has -1000 power during this turn; with no Character to choose it asks nothing, and its use of the Turn is spent all the same |
| **[End of Your Turn]** | the End Phase of its owner's Turn, first | an Active Zone | `hearth_keeper` becomes active, unless it cannot be made active |
| **[End of Your Opponent's Turn]** | the End Phase of the other Player's Turn, after their [End of Your Turn] effects | an Active Zone | `dusk_reaper` rests an active Character of an opponent of cost 3 or less, of its controller's choice; it asks nothing when no Character qualifies |
| **[Opponent's Turn]** | the effect is active while it is not its owner's Turn and its carrier is in an Active Zone | an Active Zone | `bulwark_tortoise` has +2000 power |
| at the start of your Turn | the Refresh Phase of its owner's Turn (not Turn 1, see *Turn*), after the effects that last until it | an Active Zone | `dawn_cantor` has +1000 power during this turn |
| at the start of your Main Phase | the Main Phase of its owner's Turn begins (not Turn 1, see *Turn*) | an Active Zone | `forge_adept`: with 2 cards or fewer in Hand, draw a card |
| at the end of a battle | a battle of either Player is resolved or Fizzled, before its `battle` effects end | an Active Zone | `spark_tender` ([Once Per Turn]) moves a card from the top of the DON!! deck to the cost area; with an empty DON!! deck nothing moves, and its use of the Turn is spent all the same |
| when you use an Event card | its owner used an Event card from the Hand; after the card's own effect | an Active Zone | `ink_scholar` has +1000 power during this turn |

The effect that makes [Unblockable] wakes at the same moment as [When Attacking], on the pushed attack (see *Attack keywords*).

**Conditions.** An ability may hold several conditions, and happens only if every one holds. A [Once Per Turn] ability that wakes on its own is used when it resolves, one in the opponent's Turn included.

**Lost abilities.** An ability that woke and has not resolved yet is lost if its card changes area first (ADR-0097). An ability that the move itself wakes, such as [On K.O.], is not lost by that move, but it is lost by a later one: an [On K.O.] ability whose card leaves the trash before it resolves is lost, as any automatic ability is (no shipped card does that).

Order. The abilities of the Turn player resolve first, then those of the other Player, and what one of them wakes waits behind those already waiting. Abilities resolve before anything else goes on at the start of a Turn or a Main Phase, at the two points of the End Phase, at the end of a battle and after the effect of a used Event card (ADR-0096). A [When Attacking] ability resolves in the transition of the attack, or in the `Answer` to its Card Choice, before the defender holds Priority, so the defender sees its effects; a block does not wake it (a block pushes the `block` item, and the Rebind that makes the blocker the target pushes nothing). An [On K.O.] ability wakes on the move from the Character area to the trash and reads `knocked_out`, and it resolves after the effects that K.O.'d the card have run to their end: in a battle, at the end of the battle, after the attack's comparison, the return of its given DON!! cards and the move to the trash, and before the end of the `battle` effects and the clearing of the Battle, in the defender's Pass, or in the `Answer` to its Card Choice; in an effect, after the effect's own Events, in the same transition, or in the `Answer` to its Card Choice. A card that moves from the hand to the trash (a counter, an Event card as it is used) is not K.O.'d, and neither is a Character that `pyre_keeper` trashes or that `replace_character` trashes for the Character limit, nor a Life Card that a [Banish] hit sends there from the Life area.

**[Your Turn]** reads the Turn: it holds while a Turn is in progress and the Active Player is the card's owner. It is a derived read, never a Player state. A modifier reads base values only, so `banner_squire`, `oracle_brisel`, `banner_hall` and `ferry_captain` add to the power an attack compares (the attacker's Turn is its owner's, so a Leader or a Character that attacks has its bonus; a target never does).

## Leaving the Character area

Every effect and action that takes a Character out of the Character area (a battle K.O., `ash_viper`, `harbor_crane`, `bramble_guard`, `squall_kite`, `pyre_keeper`, `ember_volley`, `undertow`, `vanishing_act`, the [Trigger] of `reef_lancer`, the limit's `replace_character` and that of a `tide_herald` its [Trigger] plays) does, before the move: as many cards from the top of its owner's given DON!! cards as its `given_don_count` return to its owner's cost area (rested, as they were rested by the cost; none when `given_don_count` is 0, and then no card moves and nothing is drawn from an empty zone); its `given_don_count`, `given_don_power`, `tapped`, `recently_played` and `ability_used` become their initial values; and `knocked_out` becomes true from a K.O. and false otherwise. Then the card moves, and it loses its Lasting Effects. So it is a new card where it arrives (ADR-0083): a Character returned to the hand and played again is recently played and may use its [Once Per Turn] ability again. The engine resets nothing on a move, so a later effect of the ruleset that takes a Character out writes the same steps, and one that takes a card out of the trash clears `knocked_out`.

`harbor_crane` and `pyre_keeper` cost 4, so neither can choose itself.

A Stage card leaves the Stage area only when another replaces it: it is set active and goes to its owner's trash.

## Event cards

An Event card is used from the hand: its cost is paid, it goes to its owner's trash and then its effect runs (ADR-0089). It is never in play: it has no instance state, is no attacker, blocker or target, cannot be given a DON!! card and has no Counter Value, so it is no Character counter. Its effect is a Triggered Card Effect on its own move from the hand to the trash, which only using it makes (a Life card that [Banish] sends to the trash moves from the Life area, and one whose [Trigger] was used moves from the Trigger area, so neither wakes it). In version 15 nothing else moves a card from the hand to the trash; a ticket that adds discarding must tell the two apart. Using a card whose effect finds no Candidate is allowed: the cost is paid, the card is in the trash and the rest of the effect is skipped. An effect that moves a Character out of the Character area takes the steps of *Leaving the Character area*.

| Card | Timing | Cost | Effect |
|---|---|---|---|
| `ember_volley` | [Main] | 3 | K.O. a Character of the opponent with 4000 power or less (a Character that cannot be K.O.'d stays, the cost paid) |
| `scouts_ledger` | [Main] | 1 | draw 2 cards |
| `shield_hymn` | [Counter] | 1 | the defender's Leader or one of their Characters has +4000 power during this battle |
| `undertow` | [Counter] | 2 | a Character of the opponent of cost 4 or less returns to its owner's hand |
| `vanishing_act` | [Counter] | 1 | one of the defender's Characters returns to their hand |

## [Trigger]

Some cards have **[Trigger]**, an effect their owner may use when a hit takes them from the Life area (ADR-0091). Only an attack takes a Life Card, so this is the only way to use it.

The damage is dealt one Life Card at a time:

1. The top card of the Life area moves to its owner's Damage area. Its owner sees it, the other Player sees only that a card moved.
2. Its owner is asked, **on every such card**, whether it has [Trigger] or not, so the other Player learns nothing from being made to wait. The question is a Card Choice whose Answers are the owner's **Leader**, which takes the card, and the **card** itself, which uses its [Trigger] and is an Answer only when the card has one.
3. **Take.** The card moves to its owner's hand, unrevealed. A card without [Trigger] and a card whose [Trigger] is declined look the same to the other Player.
4. **Use.** The card moves to its owner's Trigger area, where both Players see it, and its [Trigger] runs, with its owner deciding its Choices. A Choice with nothing to choose skips the rest of that [Trigger] alone. Then the card goes from the Trigger area to the top of its owner's trash, unless the [Trigger] moved it elsewhere (`tide_herald` plays itself).

With [Double Attack] the first card is settled, its [Trigger] run to its end if it is used, before the second moves; the second asks again, and is dealt even if the [Trigger] of the first took the attacker out of play. With [Banish] the Life Cards go to the trash and nothing is asked. A hit on an empty Life area moves no card and asks nothing.

Abilities that wake while the damage is dealt, by the [Trigger] itself among them, wait until all of it is resolved: they resolve at the end of the battle, before its `battle` effects end. A [Trigger] that uses a card's [Main] effect is no use of an Event card.

The question, and every Choice of a [Trigger], is a pause of the attack: the only Legal Actions are the owner's Answers, and the attack goes on in the transition of the Answer. A draw of a [Trigger] that empties the Deck ends the Game at the end of the transition, even with the next question pending.

The shipped cards:

| Card | [Trigger] |
|---|---|
| `scouts_ledger` | use this card's [Main] effect: draw 2 cards |
| `shield_hymn` | use this card's [Counter] effect: the Leader of its owner or one of their Characters has +4000 power during this battle. The battle is the one that dealt the damage, so it can change the comparison of nothing in it and ends with it |
| `tide_herald` | play this card: it pays no cost, is recently played and wakes its [On Play]; with 5 Characters its owner first trashes one of them, as *Replace Character* does (no K.O.) |
| `reef_lancer` | K.O. a Character of the opponent with 4000 power or less, its given DON!! cards counted (the steps of *Leaving the Character area*; one that cannot be K.O.'d stays) |

A card that says "use this card's [Main] effect" or "[Counter] effect" repeats that effect as its [Trigger], and using it this way pays no cost, as no [Trigger] does. A card with a [Counter] effect and no [Trigger] (`vanishing_act`) cannot be used this way.

## [Rush]

A Character with [Rush] (`rush`) may attack on the Turn it was played. It never attacks on its owner's own first Turn (Turn 1 for Player 0, Turn 2 for Player 1): no Player attacks before their own first Turn is over, for any attacker. Rush changes nothing else: it must be active. A card with both [Rush] and [Rush: Character] follows [Rush].

## Attack keywords

Ticket [74] (ADR-0085) adds four attack keywords: [Double Attack] and [Banish] of a Leader or a Character, [Unblockable] of a card that has its effect and [Rush: Character] of a Character only.

**[Double Attack]** (`double_attack`): a winning attack on a Leader deals two damage instead of one. The damage is taken card by card: the top Life Card moves and is settled, then the next, each by its own move. Whether the Player is defeated is judged once, before the damage is dealt, and not between its two cards. So a hit on a Leader with 0 Life Cards loses the Game for its Player (the first damage finds no card, and nothing further is moved), and a hit of two damage on a Leader with exactly 1 Life Card moves that card and the Game goes on: the Player loses by the next hit that finds the Life area empty. Against a Character it changes nothing.

**[Banish]** (`banish`): the Life Cards a hit moves go to their owner's trash, which is public, and nothing is asked about them, so no [Trigger] is used and both Players see them. An attacker with [Double Attack] and [Banish] sends both there. The empty Life area loses as for any hit.

**[Unblockable]**: an attack by the card cannot be blocked. It is written as an effect of the card that runs when the attack is declared (`pushed: attack`) and sets the attacking Player's `block_step_over`, so the Block Step is over before the defender has Priority: a Block is not listed and is rejected (`WhereConditionNotMet`), and Counters still work. The attack clears the state as it resolves or Fizzles, so the Player's next attack can be blocked.

**[Rush: Character]** (`rush_character`): the Character may attack on the Turn it was played, a rested Character of the opponent only; an attack on the Leader that Turn is rejected. From its next Turn it attacks as any Character does. It does not attack on its owner's own first Turn, and neither does [Rush].

## Given DON!! cards

A given DON!! card is a DON!! card moved to its Player's given DON!! cards and counted on a host (the **Give DON!!** action, or the [On Play] of `quartermaster`). Each card given adds **1,000 power** to the host: the number is fixed (ADR-0073, ADR-0081). The expression language has `add` and `sub` and no multiplication, so the host keeps two int states that change together: `given_don_count`, which the return of the cards of a host that leaves the Character area reads (the Refresh Phase returns them all and reads no count), and `given_don_power`, 1,000 times the count, which the attack comparison adds. The power is read in two places: the attack comparison, as the **attack power** of the attacker (the defending power is the target's `power`: the 1,000 of a given DON!! card is not counted there, and what a [DON!! xX] adds already is, inside `power`), and a power threshold that can resolve on the owner's Turn (the [Trigger] of `reef_lancer`, see *A power threshold*). The 1,000 of a given DON!! card counts **during its owner's Turn only**; a [DON!! xX] reads the given cards in either Player's Turn, so what its effect adds, such as the +2000 of `tidal_ram`, is part of `power` in both (see *DON!! conditions and DON!! -X*): the attacker is always the Active Player's and the target never is, so a target with given DON!! cards is hit by its `power`, without their 1,000 each, and those of an attacker go back at its owner's next Refresh Phase. It is not a Field Modifier: no card carries it and `modify.amount` stays an integer.

The given cards are the cards of the given DON!! zone and the hosts hold only a count: which card was given to which host is not kept, and the given DON!! cards of a Player are as many as the `given_don_count` of their Leader and Characters in the Character area add up to. Two things return the cards to their owner's cost area, and a DON!! -X returns one to the DON!! deck:
- **The owner's Refresh Phase**: all of them, active, before the step that sets the cards active, with every host's `given_don_count` and `given_don_power` set to 0.
- **A host that leaves the Character area**: a Character that a battle, `ash_viper`, `ember_volley` or the [Trigger] of `reef_lancer` K.O.s, that `harbor_crane`, `bramble_guard`, `squall_kite`, `undertow` or `vanishing_act` returns or that `pyre_keeper`, `replace_character` or the limit of a `tide_herald` its [Trigger] plays trashes returns as many cards from the top of its owner's given DON!! cards as its `given_don_count`, rested (they were rested by the cost), before it moves (see *Leaving the Character area*). They are the top cards, whichever host they were given to.

A Leader is never removed from the Leader area, so a Leader's given DON!! cards return only at its owner's Refresh Phase, or one by one to the DON!! deck by a DON!! -X.

## DON!! conditions and DON!! -X

**[DON!! xX]** (a **DON!! Condition**): the effect holds only while the card has at least X DON!! cards given to it. A continuous effect is on while it has them, an ability that wakes on its own reads them when it would happen, and an [Activate: Main] ability cannot be used without them (`AbilityConditionNotMet`). It reads the cards given, in either Player's Turn: they stay given until the owner's next Refresh Phase, though the power they add counts on the owner's Turn alone. A Character's given cards return before it moves to the trash, so an [On K.O.] ability with a [DON!! xX] would read none; no card has one.

**DON!! -X**: a cost. The Player returns X DON!! cards of their own to their DON!! deck, choosing them one by one among those of the cost area, active or rested, and those given to their Leader and Characters; a host that gives one up loses 1,000 power and 1 of its count. A returned card is active. With fewer than X such cards the cost cannot be paid and the ability cannot be used. It is written as the field `don_minus` and the Named Card Effect `don_minus`, used by the action *Use DON!! -X*; no card prints more than DON!! -2. Given cards are alike, so only the host is chosen.

**A rested DON!! card.** An effect may place a DON!! card in the cost area rested (`anvil_smith`), or give a rested one (`quartermaster`). The DON!! Phase and the other effects place theirs active.

| Card | Cost, power | Text |
|---|---|---|
| `tidal_ram` | 3, 3000 | [DON!! x2] +2000 power |
| `gust_sparrow` | 2, 3000 | [DON!! x1] [When Attacking], draw a card |
| `anvil_smith` | 2, 2000 | [DON!! x1] [Activate: Main] [Once Per Turn], place 1 DON!! card from the DON!! deck rested |
| `storm_caller` | 4, 5000 | DON!! -1 [Once Per Turn], a Character of an opponent has -2000 power during this turn; with no Character of the opponent it may still be used: the cost is paid, the use of the Turn is spent and nothing else happens |
| `vault_warden` | 4, 4000 | DON!! -2 [Once Per Turn], draw 2 cards |
| `quartermaster` | 3, 3000 | [On Play] give 1 rested DON!! card |

## Not yet

The rules this ruleset does not have yet are the `deferred` rows of the [conformance table](conformance.md), each with the roadmap ticket that brings it or `after this phase`. Among them: discarding ([83]). A card with both [Main] and [Counter] is not planned yet: version 15 has none. A condition about another card in play that asks no question, such as a modifier that holds "if your Leader has the type X", cannot be written yet. A name, a type or an attribute that a card gets from its text, and an effect that changes the deck rules, come after this phase.

Activated abilities in the opponent's Turn, in a window or of a card that is neither a Leader, a Character nor a Stage card, and a [Once Per Turn] ability in a window (it would need a cost on the card's own state: a window's ability goes on the Stack and its effects run later), are not planned, and nor are abilities of DON!! cards. The attacker responding to a block or a counter and windows opened by anything but an attack are not planned. Giving DON!! cards during the opponent's Turn and moving given cards between hosts are not planned.

## Glossary: Leader Ruleset

- **Leader**: the card that leads a Player. It attacks like a Character, and a winning attack on it moves Life Cards.
- **Life area**: the hidden zone of a Player's Life Cards, dealt at setup by the Leader's `life`.
- **Life Card**: a card of a Life area.
- **[Trigger]**: the effect a Life Card may have, which its owner may use instead of taking the card (ADR-0091).
- **Mulligan**: the once-per-Player redraw of the opening hand, before the Life Cards are dealt (ADR-0092).
- **Concede**: a Player ends the Game by losing it, at any moment (ADR-0093).
- **Damage area**: the zone of the Life Card a hit took, seen by its owner, while they decide.
- **Trigger area**: the public zone of a Life Card whose [Trigger] is being used.
- **Stage card**: a card played to the Stage area for its cost, whose effects act from there; it cannot attack, block, be attacked or be given a DON!! card (ADR-0084).
- **Stage area**: the public zone of a Player's one Stage card.
- **Event card**: a card used from the hand by paying its cost, with [Main] or [Counter]; it goes to the trash before its effect runs and is never in play (ADR-0089).
- **[Main]**, **[Counter]**: the two timings of an Event card: used by the Active Player in the Main Phase, or by the defender in the window of an attack.
- **Character limit**: a Player has at most 5 Characters; with 5, playing another trashes one of theirs (ADR-0084).
- **Setup Count**: the `count` of a setup draw that is not a literal; here the `life` of the Player's one Leader. The general definition is in `CONTEXT.md` (ADR-0070).
- **DON!! card**: a card of the DON!! deck or the cost area, rested to pay the `cost` of a Character, a Stage card or an Event card, or given to a host.
- **Give DON!!**: the action that moves an active DON!! card to the given DON!! cards and counts it on a host.
- **DON!! Condition** ([DON!! xX]) and **DON!! -X**: a condition on the DON!! cards given to a card, and a cost of DON!! cards returned to the DON!! deck (ADR-0100). The general definitions are in `CONTEXT.md`.
- **Given DON!! cards**: the public, ordered zone of the DON!! cards given to a Player's hosts.
- **Colour**, **Attribute**, **Type**: the values a card prints, each a list; a question about one matches a card that has it among its own (ADR-0102).
- **Host**: any Leader of a Player, or Character of a Player in the Character area, that can be given a DON!! card, with given cards or not; it counts them in `given_don_count`.
- **Attack power**: an attacker's `power` plus its `given_don_power`, read in the attack comparison. A power threshold that can resolve on the owner's Turn reads the same sum.
- **Active Zones**: the Leader area, the Character area and the Stage area, where card effects act (ADR-0075, ADR-0084).
- **[On Play]**, **[When Attacking]**, **[On K.O.]**, **[Your Turn]**, **[Activate: Main]**, **[On Block]**, **[On Your Opponent's Attack]**, **[End of Your Turn]**, **[End of Your Opponent's Turn]**, **[Opponent's Turn]**: the timings of abilities (see *Abilities*).
- **Moment**: a point of the rules where the abilities woken so far resolve before anything else goes on: the start of a Turn and of a Main Phase, the two points of the End Phase, the end of a battle and the use of an Event card. The general definition is in `CONTEXT.md` (ADR-0096).
- **Phase Activate**: an `Activate` taken by the Active Player in the Main Phase, with the Stack empty, that resolves at once and pushes nothing (ADR-0076). The general definition is in `CONTEXT.md`.
- **Once-per-Turn Ability** ([Once Per Turn]): an ability that cannot be used a second time in a Turn: its `if` reads the card's `ability_used`, or, for a DON!! -X, the `where` of *Use DON!! -X* does, its `do` sets it, and the End Phase clears it (ADR-0076, ADR-0100). The general definition is in `CONTEXT.md`.
- **[Rush]**: the keyword `rush` of a Character, which lets it attack on the Turn it was played.
- **[Rush: Character]**: the keyword `rush_character`, which lets a Character attack rested Characters on the Turn it was played.
- **[Double Attack]**: the keyword `double_attack`, by which a hit on a Leader deals two damage.
- **[Banish]**: the keyword `banish`, by which the Life Cards a hit moves go to the trash.
- **[Unblockable]**: the keyword, written as an effect, by which an attack has no Block Step.
- **Battle**: the two Player states `attacking` and `block_step_over` of an attacking Player, from the attack's cost until it resolves or Fizzles.
- **Counter Step**: the part of a Battle window after the Block Step, in which the defender may counter; it ends with the defender's Pass.
- **Lasting Effect**, **Duration**, **Prohibition**: an effect on one card until the ruleset ends it (see *Lasting effects*). The general definitions are in `CONTEXT.md` (ADR-0086).
- **Block Step**: the part of a Battle window in which the defender may still block: until they block, counter or resolve the attack. Against an [Unblockable] attacker it is over as the attack is declared.
- **K.O.**: a Character leaving the Character area for the trash by a battle or by an effect that says so; no other trashing is one, that of the Character limit included.
- **[Blocker]**: a Character with `blocker` true, which a defender may block an attack with.
- **Counter**, **Counter Value**: the action (not the [Counter] of an Event card) that trashes a Character of the defender's hand to give its `counter` as power, during this battle, to the Leader or Character of the defender it names; the `counter` field of a Character.
- **Opening Item**: the bottom item of the Stack, the one the attack pushed, whose target a Block rebinds. The general definition is in `CONTEXT.md` (ADR-0074).
- **Draw Count**: the `count` of a `draw` effect, an int Expression (`{ ref: target.given_don_count }`, or `chosen.given_don_count`, returns the cards of a host that leaves the Character area). The general definition is in `CONTEXT.md` (ADR-0072).
