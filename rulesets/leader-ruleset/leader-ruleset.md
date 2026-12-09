# Ruleset: Leader

A duel between two Players, each led by a Leader who has Life Cards: a Player plays creatures with mana and attacks with their creatures and their Leader. A winning attack on a Leader sends the top Life Card of its Player to that Player's Hand, and a winning attack on a Leader whose Life Zone is empty makes its Player lose. It is the Small Ruleset's game with a Leader that attacks, a Life Zone, a first Turn without attacks and a one-card first mana move, written under original names. Version 0 has no card effects, no blocking, no counters and no boosts.

This is the ruleset where rule decisions are mirrored from Phase K's ticket [63] (ADR-0069). The Duel Ruleset is frozen since this ticket. The encoding is `leader-ruleset.yaml`, the cards are in `leader-catalog.yaml` and two sample decks are in `decks/`. Formats: `../formats.md`.

## Parameters

| Parameter | Value |
|---|---|
| Players | 2 |
| Starting player | Player 0 |
| Starting hand size | 5 |
| Hand size limit | No limit |
| Mana cards | 10 per Player |

## Player state

Each Player holds one value (ADR-0041), public:

| Name | Type | Starts at | Meaning |
|---|---|---|---|
| `first_turn_over` | bool | false | Whether the Player's own first Turn is over. It is set when that Turn's End phase runs, and no Player attacks before it is. It is the Player's own first Turn (Turn 1 for Player 0, Turn 2 for Player 1): the Game's Turn 1 alone is `first_turn`, which cannot say this. |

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

The **Life Zone** is face-down and unseen by both Players: each Player sees only how many cards it holds, and the identity of a card enters their sight when it is moved to its owner's Hand by a hit. Its cards are the Life Cards. A face-down move must go into a public zone (ADR-0047), and a Life Card must be seen by nobody, so the zone is hidden, not public, and nothing is moved into it face-down.

## Cards

| Type | Fields | Instance state | Effects |
|---|---|---|---|
| Leader | `name`, `power`, `life` | `tapped` | none |
| Creature | `name`, `cost`, `power` | `tapped`, `recently_played` | none |
| Mana | none | `tapped` | none |

`life` of a Leader is the number of cards dealt to its Player's Life Zone at setup (the Setup Count, ADR-0070). `power` of a Leader or a creature is compared in an attack. `cost` is the number of Mana cards a creature taps to be played. The Leader has no `current_life`: the number of cards in the Life Zone is its life, and no win condition reads the Leader.

The catalog has two Leaders with different `life`, `marshal_veyra` (power 5, life 4) and `oracle_brisel` (power 5, life 5), and sixteen creatures of cost 1 to 6 and power 1 to 8: some cost 1, so a creature can be played on Turn 1, and the powers span ties with the Leaders' power 5.

## Decks

Each Deck List has three inputs:

| Input | Cards | Size | Copies |
|---|---|---|---|
| `leader` | Leader | 1 | one card |
| `main_deck` | creatures | 50 | at most 4 of each |
| `mana_deck` | mana | 10 | any |

Deck A holds `marshal_veyra` and is Player 0's; deck B holds `oracle_brisel` and is Player 1's.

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

1. Untap the Active Player's cards in the Mana Zone, on the Field and in the Leader Zone (a card that has no `tapped` state is not affected).
2. Clear `recently_played` on the Active Player's cards on the Field.
3. On the Game's first Turn, Turn 1, and only then, the Active Player moves 1 card from the top of their Mana Deck to their Mana Zone and does not draw. On every other Turn they draw 1 card from the top of the Deck to the Hand, and then move 2 cards from the top of the Mana Deck to the Mana Zone, one at a time. Player 1 therefore draws on Turn 2 and Player 0 on Turn 3.
   - If the Deck is empty, nothing is drawn and the Player is considered to have needed to draw from an empty deck (see *Win Conditions*); the rest of the Start phase still runs.
   - If the Mana Deck has fewer cards than it should move, the cards that are there move (a Mana Deck of 1 card still moves its last card); when it is empty nothing moves, the Mana Zone does not grow, and an empty Mana Deck never makes a Player lose. Each Player has 10 mana cards: Player 0 moves 1 on Turn 1 and 2 on each of Turns 3, 5, 7 and 9, so its tenth and last mana card moves on Turn 11 (one card); Player 1 moves 2 on each of Turns 2, 4, 6, 8 and 10, so its Mana Deck is empty after Turn 10. Each then has 10 in the Mana Zone for the rest of the Game.

### 2. Main

The Active Player may take Play Creature and Attack actions in any order, and Pass Turn, which ends Main and is the only way to leave it. Only the Active Player acts, and only in Main.

### 3. End (automatic)

The Active Player's `first_turn_over` becomes true: they may attack from their next Turn on.

## Actions

### Play Creature

A creature of the acting Player's own Hand. Cost: tap as many untapped cards of the acting Player's own Mana Zone as the creature's `cost`; the Player needs at least that many untapped, otherwise the play is refused (the opponent's mana does not count). The mana tapped is the first untapped cards, in the order they entered the Mana Zone (mana cards are interchangeable, so the engine chooses). A cost of 0 taps nothing. Effect: the creature moves from the Hand to the Field and is recently played until the Start phase of its Player's next Turn, so it cannot attack this Turn.

### Attack

Listed only when the Active Player's `first_turn_over` is true: no Player attacks on their own first Turn (Turn 1 for Player 0, Turn 2 for Player 1), and this holds for both kinds of attacker below.

- The **attacker** is an untapped creature of the acting Player that was not played this Turn, or the acting Player's untapped Leader.
- The **target** is a tapped creature of the opponent, or the opponent's Leader. A Leader can always be attacked, tapped or not.

The attacker taps even when nothing else happens. The attack **wins** when the attacker's `power` is at least the target's (a tie wins). Then:
- a creature target goes to the top of its owner's Trash and keeps its instance state there;
- a Leader target makes its owner draw: the top card of their Life Zone moves to their Hand (the Life Card is moved face-up, so its owner sees it and the other Player sees only that a card moved). "Their" is the target's owner, which with exactly 2 Players is the acting Player's opponent (`player: opponent`, ADR-0071). If the Life Zone is empty the draw finds no card and the owner loses (see *Win Conditions*).

An attack whose attacker's power is below the target's changes nothing but the attacker's tap.

### Pass Turn

Ends the Turn: the Active Player's End phase runs, then the next Player in seat order begins their Turn, and their Start phase begins at once, in the same transition, so the Game always waits in the Active Player's Main until it ends.

## Win Conditions

In this order, both for the Player whose zone was found empty (`loser: owner`):

1. `life_out`: a draw from an empty Life Zone, which a winning attack on a Leader with no Life Card left makes. A Life Zone that is at 0 is not a loss by itself: the Player loses by the hit that finds it empty, so a Leader of `life` 4 is taken by five winning hits.
2. `deck_out`: a draw from an empty Deck, which the Start phase makes.

The win conditions are checked after every action and at the end of Game creation, once per transition and after everything the transition runs, including the automatic phases it triggers. For example, if passing the Turn begins a Turn whose Start phase finds the Deck empty, that Turn's Start phase still finishes (its mana moves), the Game enters Main, and only then, at the end of the transition, the win conditions are checked and the Game ends. The Game ends at once: no action is accepted afterwards.

**No Game is drawn.** A drawn Game needs two Players to lose in one transition. A draw from the Deck happens only in the Start phase, which an `end_turn` transition runs for its new Active Player alone (the starting Player does not draw on Turn 1, and a setup draw from an empty zone fails creation instead); a draw from the Life Zone happens only in an `attack`, for the defender alone, and an `attack` runs no Start phase. So no transition holds both, and each holds one Player's loss at most.

## Not yet

Boosting is ticket [64] of Phase K, blocking and counters [65], creature abilities and several Active Zones [66], activated abilities [67]. A revealed Life Card's effect, events and non-creature cards, a field limit and a mulligan are deferred past Phase K.

## Glossary: Leader Ruleset

- **Leader**: the card that leads a Player. It attacks like a creature, and a winning attack on it moves a Life Card.
- **Life Zone**: the hidden zone of a Player's Life Cards, dealt at setup by the Leader's `life`.
- **Life Card**: a card of a Life Zone.
- **Setup Count**: the `count` of a setup draw that is not a literal; here the `life` of the Player's one Leader. The general definition is in `CONTEXT.md` (ADR-0070).
- **Mana**: the cards of the Mana Zone, tapped to pay a creature's `cost`.
