# Ruleset: Leader

A duel between two Players, each led by a Leader who has Life Cards: a Player plays creatures with mana and attacks with their creatures and their Leader. A winning attack on a Leader sends the top Life Card of its Player to that Player's Hand, and a winning attack on a Leader whose Life Zone is empty makes its Player lose. It is the Small Ruleset's game with a Leader that attacks, a Life Zone, a first Turn without attacks, a one-card first mana move and boosting with mana, written under original names. Version 4 (`meta.version: 4`, ticket [67], ADR-0076) adds activated abilities used in Main, once per Turn or not, to version 3 (ticket [66], ADR-0075), which adds creature and Leader abilities and rush to version 2 (ticket [65], ADR-0074), which adds blockers and counters in the defender's window to version 1 (ticket [64], ADR-0072 and ADR-0073), which adds boosting to version 0 (ticket [63], ADR-0069). Only the Leaders and the creatures carry card effects.

This is the ruleset where rule decisions are mirrored from Phase K's ticket [63] (ADR-0069); boosting is ticket [64], blockers and counters are ticket [65], abilities are ticket [66] and abilities used in Main are ticket [67]. The Duel Ruleset is frozen since ticket [63]. The encoding is `leader-ruleset.yaml`, the cards are in `leader-catalog.yaml` and two sample decks are in `decks/`. Formats: `../formats.md`. How far it follows the rules it is written after is listed section by section in `conformance.md`.

## Parameters

| Parameter | Value |
|---|---|
| Players | 2 |
| Starting player | Player 0 |
| Starting hand size | 5 |
| Hand size limit | No limit |
| Mana cards | 10 per Player |

## Player state

Each Player holds four values (ADR-0041), public:

| Name | Type | Starts at | Meaning |
|---|---|---|---|
| `first_turn_over` | bool | false | Whether the Player's own first Turn is over. It is set when that Turn's End phase runs, and no Player attacks before it is. It is the Player's own first Turn (Turn 1 for Player 0, Turn 2 for Player 1): the Game's Turn 1 alone is `first_turn`, which cannot say this. |
| `attacking` | bool | false | Whether the Player's attack is in its window (see *Battle*). |
| `blocked` | bool | false | Whether that attack was blocked. |
| `battle_bonus` | int | 0 | The counter values added to the defending card since it last changed (see *Battle*). |

The last three are the **Battle**. It is kept on the attacking Player, who is the Active Player, and not on the defending card or the defender (ADR-0074).

## Zones

Per Player:

| Zone | Visibility | Order matters |
|---|---|---|
| Deck | Hidden for everyone | Yes (the top card is the last card; cards are drawn from the top) |
| Hand | Visible to its owner only | No |
| Field | Public | No |
| Trash | Public | Yes (the top card is the last card put there) |
| Mana Deck | Hidden for everyone | Yes (cards are moved from the top) |
| Mana Zone | Public | No |
| Leader Zone | Public | No |
| Life Zone | Hidden for everyone | Yes (the top card is the last card dealt) |
| Boost Zone | Public | Yes (the top card is the last card boosted) |

The **Life Zone** is face-down and unseen by both Players: each Player sees only how many cards it holds, and the identity of a card enters their sight when it is moved to its owner's Hand by a hit. Its cards are the Life Cards. A face-down move must go into a public zone (ADR-0047), and a Life Card must be seen by nobody, so the zone is hidden, not public, and nothing is moved into it face-down.

## Cards

| Type | Fields | Instance state | Effects |
|---|---|---|---|
| Leader | `name`, `power`, `life` | `tapped`, `boosts`, `ability_used` | allowed (see *Abilities*) |
| Creature | `name`, `cost`, `power`, `counter`, `blocker`, `rush` | `tapped`, `recently_played`, `boosts`, `ability_used` | allowed (see *Abilities*) |
| Mana | none | `tapped` | none |

`boosts` is an int that starts at 0: how many mana cards are attached to the card (see *Boosting*). `ability_used` is a bool that starts at false: whether the card's once-per-Turn ability was used this Turn (see *Abilities*). Instance state does not reset when a card changes zone, and no rule of this ruleset returns a card from the Field to the Hand, so a creature's `ability_used` is true in the Trash if it died after using its ability, and no rule reads it there. `life` of a Leader is the number of cards dealt to its Player's Life Zone at setup (the Setup Count, ADR-0070). `power` of a Leader or a creature is compared in an attack. `cost` is the number of Mana cards a creature taps to be played. `counter` is an int, the **Counter Value** the creature adds to the Battle Bonus when it counters from the Hand: 2 for a creature of cost 1 or 2, 1 for cost 3 or 4 and 0 for cost 5 or 6, and 0 cannot counter. `blocker` is a bool, whether the creature may block: `quartz_golem`, `tide_warden` and `glacier_elk` do. `rush` is a bool, whether the creature may attack on the Turn it was played: `spark_hound` may (see *Rush*). The Leader has no `current_life`: the number of cards in the Life Zone is its life, and no win condition reads the Leader.

The catalog has three Leaders, `marshal_veyra` (power 5, life 4), `oracle_brisel` (power 5, life 5) and `keeper_odran` (power 5, life 5), and twenty-four creatures of cost 1 to 6 and power 1 to 8, eight of them with abilities (see *Abilities*): some cost 1, so a creature can be played on Turn 1, and the powers span ties with the Leaders' power 5.

## Decks

Each Deck List has three inputs:

| Input | Cards | Size | Copies |
|---|---|---|---|
| `leader` | Leader | 1 | one card |
| `main_deck` | creatures | 50 | at most 4 of each |
| `mana_deck` | mana | 10 | any |

Deck A holds `marshal_veyra` and is Player 0's; deck B holds `keeper_odran` and is Player 1's. Each deck holds two `tinker_mole` and two `rune_scribe`.

## Game Inputs

Each Player provides exactly one Leader, a main deck of 50 creatures and a mana deck of 10 mana cards. The Leader starts in the Leader Zone, the main deck in the Deck, the mana cards in the Mana Deck. Nothing starts in the other zones.

## Setup

Before the first Turn, in this order. Each step runs for both Players, Player 0 first and then Player 1, before the next step starts:

1. **Placement.** Each Player's cards are placed in their zones: the Leader in the Leader Zone, the 50 main deck cards in the Deck and the 10 mana cards in the Mana Deck. Cards are placed in the order of the Deck List, one after another, so the first card listed ends at the bottom.
2. **Shuffle.** Each Player's Deck is shuffled with the Game's seeded random state. The Mana Deck is **not** shuffled.
3. **Draw.** Each Player draws 5 cards from the top of the Deck into the Hand (Player 0 draws all 5, then Player 1 draws all 5). The top of the Deck is its last card.
4. **Life.** Each Player has as many cards dealt, one at a time, from the top of the Deck to the Life Zone as their Leader has `life`: the Setup Count (see *Glossary*). The Leaders have different `life`, so the Life Zones differ in size. A count of 0 deals nothing; a Deck with fewer cards than the count fails Game creation, as any setup draw from an empty zone does.

Player 0 then takes the first Turn.

## Turn

A Turn has three phases, in order: Start, Main and End. Player 0's first Turn begins as soon as setup ends. Turns are numbered from 1.

### 1. Start (automatic)

1. Return the Active Player's Boost Zone: every card in it moves to their Mana Zone, top first (the step moves up to 10 cards, the size of the `mana_deck` input, so it moves all there are), and `boosts` becomes 0 on their cards on the Field and in the Leader Zone.
2. Untap the Active Player's cards in the Mana Zone, on the Field and in the Leader Zone (a card that has no `tapped` state is not affected). The cards returned by step 1 are in the Mana Zone, so they are untapped here.
3. Clear `recently_played` on the Active Player's cards on the Field.
4. On the Game's first Turn, Turn 1, and only then, the Active Player moves 1 card from the top of their Mana Deck to their Mana Zone and does not draw. On every other Turn they draw 1 card from the top of the Deck to the Hand, and then move 2 cards from the top of the Mana Deck to the Mana Zone, one at a time. Player 1 therefore draws on Turn 2 and Player 0 on Turn 3.
   - If the Deck is empty, nothing is drawn and the Player is considered to have needed to draw from an empty deck (see *Win Conditions*); the rest of the Start phase still runs.
   - If the Mana Deck has fewer cards than it should move, the cards that are there move (a Mana Deck of 1 card still moves its last card); when it is empty nothing moves, the Mana Zone does not grow, and an empty Mana Deck never makes a Player lose. Each Player has 10 mana cards: Player 0 moves 1 on Turn 1 and 2 on each of Turns 3, 5, 7 and 9, so its tenth and last mana card moves on Turn 11 (one card); Player 1 moves 2 on each of Turns 2, 4, 6, 8 and 10, so its Mana Deck is empty after Turn 10. Each then has 10 mana cards, in the Mana Zone or the Boost Zone, for the rest of the Game.

### 2. Main

The Active Player may take Play Creature, Boost and Attack actions and use the activated abilities of their Leader and their creatures on the Field (see *Activate*), in any order, and Pass Turn, which ends Main and is the only way to leave it. Only the Active Player acts in Main, except in the window of their own attack, where only the defender responds and the attacker's only Action is the Pass that resolves each response (see *Battle*).

### 3. End (automatic)

The Active Player's `first_turn_over` becomes true: they may attack from their next Turn on. Their `ability_used` becomes false on their Leader and on their creatures on the Field, so their once-per-Turn abilities may be used again on their next Turn.

## Actions

### Play Creature

A creature of the acting Player's own Hand. Cost: tap as many untapped cards of the acting Player's own Mana Zone as the creature's `cost`; the Player needs at least that many untapped, otherwise the play is refused (the opponent's mana does not count). The mana tapped is the first untapped cards, in the order they entered the Mana Zone (mana cards are interchangeable, so the engine chooses). A cost of 0 taps nothing. Effect: the creature moves from the Hand to the Field and is recently played until the Start phase of its Player's next Turn, so it cannot attack this Turn (unless it has `rush`, see *Rush*).

### Boost

A mana card of the acting Player's own Mana Zone and a **host**: the acting Player's own Leader, or one of their own creatures on the Field. Cost: tap the mana card, which must be untapped. Effect: the mana card moves from the Mana Zone to the acting Player's Boost Zone, and the host's `boosts` goes up by 1. The Action may be taken any number of times in Main, one mana card each. It is rejected, with the GameState unchanged, for a tapped mana card, a mana card of the opponent or not in the Mana Zone, a host that is not the acting Player's Leader or creature on the Field, and a Player who is not the Active Player. See *Boosting*.

### Attack

Listed only when the Active Player's `first_turn_over` is true: no Player attacks on their own first Turn (Turn 1 for Player 0, Turn 2 for Player 1), and this holds for both kinds of attacker below.

- The **attacker** is an untapped creature of the acting Player that was not played this Turn (or that has `rush`, see *Rush*), or the acting Player's untapped Leader.
- The **target** is a tapped creature of the opponent, or the opponent's Leader. A Leader can always be attacked, tapped or not.

Cost: the attacker taps, even when nothing else happens, and the Player's `attacking` becomes true. The rest of the attack does not happen yet: it is pushed onto the Stack and opens the window `battle` for the defender (see *Battle*); the abilities that wake when the attack is declared resolve right after it is pushed (see *Abilities*), before the defender can act, and the attack **resolves** when the defender passes with the attack on top of the Stack. Then the attack **wins** when the attacker's **boosted power**, its `power` plus its `boosts`, is at least the **defending power**, the target's `power` plus the Battle Bonus (a tie wins; the target's `boosts` are not added). The target is the one the attack names, or the blocker if the attack was blocked. Then:
- a creature target returns as many cards from the top of its owner's Boost Zone to its owner's Mana Zone as its `boosts` (tapped, as they were tapped by the cost; none when `boosts` is 0, and then no card moves and nothing is drawn from an empty Boost Zone), its `boosts` becomes 0, and it goes to the top of its owner's Trash and keeps its instance state there;
- a Leader target makes its owner draw: the top card of their Life Zone moves to their Hand (the Life Card is moved face-up, so its owner sees it and the other Player sees only that a card moved). "Their" is the target's owner, which with exactly 2 Players is the attack's controller's opponent (`player: opponent`, ADR-0071; the attack resolves in the defender's `Pass`, so the acting Player there is the defender). If the Life Zone is empty the draw finds no card and the owner loses (see *Win Conditions*).

An attack whose attacker's boosted power is below the defending power itself changes nothing, when it resolves, but the attacker's tap (its cost) and the Battle states (a when-attacking draw may already have happened when the attack was declared): whatever the result, the last effects of the attack set `battle_bonus` to 0, `blocked` to false and `attacking` to false, in that order.

### Block

A creature of the acting Player's own Field that is a `blocker`, in the window of an attack of the opponent, once per Battle: the Player's opponent has `attacking` true and that opponent's `blocked` (the attacker's, the Player who holds the Battle) is false, which only the defender of an attack in its window satisfies (a second block, a creature that is not a `blocker` and the attacker are rejected, with the GameState unchanged). Cost: the blocker taps, which must be untapped, and `blocked` becomes true. Effect, when the item resolves: the blocker becomes the target of the attack (the Rebind effect, ADR-0074), and `battle_bonus` becomes 0, so a counter applies to the defending card of the moment it is played.

### Counter

A creature of the acting Player's own Hand with a `counter` above 0, in the window of an attack of the opponent, any number of times. Cost: the card moves to the top of its owner's Trash, which is public, so the Stack shows it. Effect, when the item resolves: `battle_bonus` goes up by the card's `counter`. It is rejected, with the GameState unchanged, for a card with `counter` 0, a card not in the Hand and the attacker.

### Activate

The Active Player uses an activated ability of their Leader or of one of their creatures on the Field, in Main, while the Stack is empty, with `Action::Activate { player, card, ability }` (ADR-0076): a **Phase Activate**. The phase `main` declares `abilities: true`; no other phase and no window does, so an Activate is rejected in the window `battle` (`AbilitiesNotInWindow`), in the Start and End phases (no Player acts there) and by the other Player (`NotDecidingPlayer`). The ability must exist (`NotAnActivatedAbility`), the card must be the acting Player's own (`NotCardOwner`) and in the Leader Zone or the Field (`CardNotInZone`, naming the Leader Zone, otherwise), in this order. The ability's `if` must hold (`AbilityConditionNotMet`), then its cost is paid in order (`CardAlreadyTapped`, `NotEnoughUntappedCards`), and the rejection of any of them changes nothing and has no Events.

A Phase Activate **resolves at once**, in its own transition: the cost Events, then the ability's effects with the card as `self`, then the triggers they wake, then the win conditions. Nothing is pushed on the Stack, no window opens, Priority is not set, and the ability does not Fizzle, even if a cost moved its card. The Active Player is still in Main afterwards and may take another action.

**Once per Turn** is the ability's own rule, not the engine's: it reads the card's `ability_used`, its first effect sets it to true, and the End phase sets it back to false for the Active Player's Leader and creatures on the Field, so the card's controller may use it again on their next Turn (`AbilityConditionNotMet` for a second use in a Turn). An ability without that state is limited by its cost alone.

The shipped abilities:
- `keeper_odran` (Leader), once per Turn: the cost taps 2 untapped cards of the Mana Zone, and the Player draws 1 card from the Deck to the Hand.
- `tinker_mole` (creature, not once per Turn): the cost taps the mole itself, and the Player moves 1 card from the top of the Mana Deck to the Mana Zone, so it is limited to once between two untaps, as the Start phase untaps it. With the Mana Deck empty the cost is still paid and nothing moves (the transition records `DrawFromEmptyZone`); that is no loss.
- `rune_scribe` (creature), once per Turn: the cost taps 1 untapped card of the Mana Zone, and the scribe untaps itself, so it may attack again this Turn (untapping does not lift the rule that a creature played this Turn does not attack, unless it has `rush`).

The Legal Actions of Main are the Declared Actions, then the Activates of the Active Player's cards in the Leader Zone and the Field that `transition` accepts, in ascending Card Instance Id and then Ability Index. An ability that is used up, whose cost taps its own card while that card is tapped (`tinker_mole`) or whose cost cannot be paid is not listed.

### Pass Turn

Ends the Turn: the Active Player's End phase runs, then the next Player in seat order begins their Turn, and their Start phase begins at once, in the same transition, so the Game always waits in the Active Player's Main until it ends, except in a Battle window, which is inside that Main and where the Player with Priority decides (the defender Blocks, Counters or Passes; after a response the attacker decides its Pass).

## Win Conditions

In this order, both for the Player whose zone was found empty (`loser: owner`):

1. `life_out`: a draw from an empty Life Zone, which a winning attack on a Leader with no Life Card left makes. A Life Zone that is at 0 is not a loss by itself: the Player loses by the hit that finds it empty, so a Leader of `life` 4 is taken by five winning hits.
2. `deck_out`: a draw from an empty Deck, which the Start phase makes, or a draw by an ability (`herald_finch` on play, `raider_wolf` or `marshal_veyra` when attacking, `keeper_odran` in Main).

The win conditions are checked after every action and at the end of Game creation, once per transition and after everything the transition runs, including the automatic phases it triggers. For example, if passing the Turn begins a Turn whose Start phase finds the Deck empty, that Turn's Start phase still finishes (its mana moves), the Game enters Main, and only then, at the end of the transition, the win conditions are checked and the Game ends. A draw by an ability finding the Deck empty ends the Game the same way, at the end of the transition that ran the ability. The Game ends at once: no action is accepted afterwards.

**No Game is drawn.** A drawn Game needs two Players to lose in one transition. A draw from the Deck happens only in the Start phase, which an `end_turn` transition runs for its new Active Player alone (the starting Player does not draw on Turn 1, and a setup draw from an empty zone fails creation instead), and in the abilities that draw a card for their controller when it is the Active Player who acts (an on-play ability in their own `play_creature`, a when-attacking ability in their own `attack`, `keeper_odran` in their own Phase Activate; the abilities of the other Player draw from the Deck only when they enter the Field, attack or are used in Main, which only the Active Player does); a draw from the Life Zone happens only when an `attack` resolves, in the Pass of its defender, for the defender alone, and a Pass runs no Start phase and no ability draws from the Deck in it (a when K.O.'d ability and `tinker_mole` draw from the Mana Deck, whose empty zone is no loss). So no transition holds both, and each holds one Player's loss at most.

## Battle

An attack opens the Response Window `battle` for its defender (ADR-0037, ADR-0074). The attack is the **Opening Item** of the Stack: a Stack Item the attack's Action pushed, with the cards it names bound to its parameters. The Player with Priority is the first Player other than the controller of the top item, so the defender holds it after the attack is pushed, and the window is open exactly while the Stack is not empty. What each Player may do in it:
- **The defender** may Block (at most once), Counter (any number of times) and Pass. A Block or a Counter is an item of the defender's, pushed on top: the attacker then holds Priority.
- **The attacker's** only Action is the Pass that resolves each response of the defender. Their Pass **resolves** the top item, which is a block or a counter, and Priority returns to the defender. The attacker never responds.
- **A defender's Pass** with the attack on top of the Stack resolves the attack. A Pass with a block or a counter on top is the attacker's.

**Battle Bonus**: the counter values added to the defending card, `battle_bonus`, read in the comparison as part of the defending power. A block starts it again at 0, so a counter played before a block does not apply to the blocker, and a counter played after it does. The bonus is stored on the attacking Player (`battle_bonus`, see *Player state*), but it counts for the defending card of the moment, not for the defender or for the card. It is cleared when the attack resolves, so no bonus carries from a Battle to the next, and there is no duration modifier.

Outside an attack no window is open: the Stack is empty and `Pass` is not listed.

## Abilities

Card effects act in two Active Zones, the Leader Zone and the Field, in that order (ADR-0075): a Leader's or a creature's continuous, triggered and activated effects are active from either, and from no other zone. The shipped abilities are original and use the moments below.

| Moment | When it happens | Where the card is | Shipped by |
|---|---|---|---|
| **On play** | the creature enters the Field (`enter: field`) | the Field | `herald_finch` draws a card; `ash_viper` defeats an opponent's creature of power 3 or less that its controller chooses (nothing is asked when none qualifies), as an attack defeats it: its boosted cards return tapped to its owner's Mana Zone, its `boosts` become 0, and it goes to the Trash |
| **When attacking** | its card is declared as an attacker, so in the attack's own transition, after the cost and before the defender's window | the Leader Zone or the Field | `marshal_veyra` draws a card if she has at most 3 cards in her Hand; `raider_wolf` draws a card |
| **When K.O.'d** | the card moves from the Field to the Trash, whether a battle or an effect moved it | the Trash (wherever the card is when the move is scanned) | `grave_beetle`: its controller moves a card from the top of the Mana Deck to the Mana Zone (nothing happens when the Mana Deck is empty, and that is no loss) |
| **During your Turn** | the effect is active while it is its owner's Turn and its carrier is in an Active Zone | the Leader Zone or the Field | `oracle_brisel` has +1 power; `banner_squire` gives its controller's Leader +1 power |
| **In Main** | the Active Player uses it (see *Activate*), at once | the Leader Zone or the Field | `keeper_odran` (once per Turn), `tinker_mole`, `rune_scribe` (once per Turn) |

Order. A when-attacking ability resolves in the transition of the attack, before the defender holds Priority, so the defender sees its effects; a block does not wake it (a block pushes the `block` item, and the Rebind that makes the blocker the target pushes nothing). A when-K.O.'d ability resolves after the effects that defeated the card have run to their end: in a battle, after the attack's comparison, the return of its boosted cards, the move to the Trash and the clearing of the Battle, all in the defender's Pass; in an effect, after the effect's own Events, in the same transition. A card that moves from the Hand to the Trash (a counter, a discard) is not K.O.'d.

**During your Turn** reads the Turn: it holds while a Turn is in progress and the Active Player is the card's owner. It is a derived read, never a Player state. A modifier reads base values only, so `banner_squire` and `oracle_brisel` add to the power an attack compares (the attacker's Turn is its owner's, so a Leader that attacks has the bonus; a target never does).

## Rush

A creature with `rush` may attack on the Turn it was played. It never attacks on its owner's own first Turn (Turn 1 for Player 0, Turn 2 for Player 1): no Player attacks before their own first Turn is over, for any attacker. Rush changes nothing else: it must be untapped.

## Boosting

A boost is a mana card moved to the Boost Zone and counted on a host (the **Boost** action). Each card attached gives the host **+1 power**: the number is fixed at 1 (ADR-0073; powers are 1 to 8 and there is no multiplication, so no catalog field carries it). The power is read in the attack comparison only, as the **boosted power** of the attacker (the defending power adds the Battle Bonus, not a boost). The attacker is always the Active Player's and the target never is, so a boost counts **during its owner's Turn only**: a boosted target is hit by its base `power`, and the boost of an attacker disappears at its owner's next Start. It is not a Field Modifier: no card carries it and `modify.amount` stays an integer.

The attached cards are the Boost Zone's cards and the hosts hold only a count, `boosts`: which card is attached to which host is not kept, and the Boost Zone of a Player holds as many cards as the `boosts` of their Leader and creatures on the Field add up to. Three things return the cards to their owner's Mana Zone:
- **The owner's Start**: all of them, untapped, before the untap step, with every host's `boosts` set to 0.
- **A defeated host**: a creature defeated by an attack returns as many cards from the top of its owner's Boost Zone as its `boosts`, tapped (they were tapped by the cost), at the moment it is defeated, with its `boosts` set to 0 before it moves to the Trash. They are the top cards, whichever host they were counted on.
- **A host defeated by an effect**: a creature that `ash_viper` defeats returns its cards the same way, tapped, with its `boosts` set to 0 before it moves to the Trash.

A Leader is never removed from the Leader Zone, so a Leader's boosts return only at its owner's Start.

## Not yet

The rules this ruleset does not have yet are the `deferred` rows of the [conformance table](conformance.md), each with the roadmap ticket that brings it or `after this phase`. Among them: a hit of two damage and a hit that trashes the Life Card ([74]), a revealed Life Card's effect ([77]), Event cards, counter events included ([76]), Stage cards and the limit of creatures on the Field ([73]) and a redraw of the opening hand ([78]).

Activated abilities in the opponent's Turn, in a window or of a card that is neither a Leader nor a creature (except a Stage card's, which come with [73]), and a once-per-Turn ability in a window (it would need a cost on the card's own state: a window's ability goes on the Stack and its effects run later), are not planned, and nor are abilities of mana cards. The attacker responding to a block or a counter and windows opened by anything but an attack are not planned in version 4. An attack that cannot resolve (a Fizzle) would leave the Battle set: no rule of the Leader Ruleset moves a card of the Opening Item while the window is open (no ability is usable in `battle` (the window has no `abilities`, and a Phase Activate needs an empty Stack), the when-attacking abilities only draw, a when K.O.'d ability runs after the item resolved and a counter moves an unbound card), so it cannot happen, and `docs/adr/open-items.md` carries it for the first ticket whose catalog lets a bound card leave while the window is open. Boosting during the opponent's Turn and moving attached cards between hosts are not planned.

## Glossary: Leader Ruleset

- **Leader**: the card that leads a Player. It attacks like a creature, and a winning attack on it moves a Life Card.
- **Life Zone**: the hidden zone of a Player's Life Cards, dealt at setup by the Leader's `life`.
- **Life Card**: a card of a Life Zone.
- **Setup Count**: the `count` of a setup draw that is not a literal; here the `life` of the Player's one Leader. The general definition is in `CONTEXT.md` (ADR-0070).
- **Mana**: the cards of the Mana Zone, tapped to pay a creature's `cost` or to boost.
- **Boost**: the action that moves an untapped mana card to the Boost Zone and counts it on a host.
- **Boost Zone**: the public, ordered zone of the mana cards attached to a Player's hosts.
- **Host**: any Leader of a Player, or creature of a Player on the Field, that a Boost can target, with attached cards or not; it counts them in `boosts`.
- **Boosted power**: an attacker's `power` plus its `boosts`, read in the attack comparison.
- **Active Zones**: the Leader Zone and the Field, where card effects act (ADR-0075).
- **On play**, **When attacking**, **When K.O.'d**, **During your Turn**, **In Main**: the moments of abilities (see *Abilities*).
- **Phase Activate**: an `Activate` taken by the Active Player in Main, with the Stack empty, that resolves at once and pushes nothing (ADR-0076). The general definition is in `CONTEXT.md`.
- **Once-per-Turn Ability**: an ability that cannot be used a second time in a Turn: its `if` reads the card's `ability_used`, its `do` sets it, and the End phase clears it (ADR-0076). The general definition is in `CONTEXT.md`.
- **Rush**: the keyword `rush` of a creature, which lets it attack on the Turn it was played.
- **Battle**: the three Player states `attacking`, `blocked` and `battle_bonus` of an attacking Player, from the attack's cost to its resolution.
- **Battle Bonus**: the counter values added to the defending card since it last changed, `battle_bonus`; the defending power is the target's `power` plus it.
- **Blocker**: a creature with `blocker` true, which a defender may block an attack with.
- **Counter**, **Counter Value**: the action that trashes a creature of the defender's Hand to add its `counter` to the Battle Bonus; the `counter` field of a creature.
- **Opening Item**: the bottom item of the Stack, the one the attack pushed, whose target a Block rebinds. The general definition is in `CONTEXT.md` (ADR-0074).
- **Draw Count**: the `count` of a `draw` effect, an int Expression (`{ ref: target.boosts }` returns a defeated host's cards). The general definition is in `CONTEXT.md` (ADR-0072).
