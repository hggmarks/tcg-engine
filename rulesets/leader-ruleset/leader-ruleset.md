# Ruleset: Leader

A duel between two Players, each led by a Leader who has Life cards: a Player plays creatures with mana and attacks with their creatures and their Leader. A winning attack on a Leader sends the top Life card of its Player to that Player's Hand, and a winning attack on a Leader whose Life Zone is empty makes its Player lose. It is the Small Ruleset's game with a Leader that attacks, a Life Zone, a first Turn without attacks and a one-card first mana move, written under original names. Version 0 has no card effects, no blocking, no counters and no boosts; later tickets of Phase K add them.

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

The **Life Zone** is face-down and unseen by both Players: each Player sees only how many cards it holds, and the identity of a card enters their sight when it is moved to its owner's Hand by a hit. Its cards are the Life cards. The engine has no face-down move from a hidden zone (ADR-0047), so the zone is hidden, not public.

## Cards

| Type | Fields | Instance state | Effects |
|---|---|---|---|
| Leader | `name`, `power`, `life` | `tapped` | none |
| Creature | `name`, `cost`, `power` | `tapped`, `recently_played` | none |
| Mana | none | `tapped` | none |

`life` of a Leader is the number of cards dealt to its Player's Life Zone at setup (the Setup Count, ADR-0070). `power` of a Leader or a creature is compared in an attack. `cost` is the number of Mana cards a creature taps to be played.

The catalog has two Leaders with different `life`, `marshal_veyra` (power 5, life 4) and `oracle_tamsin` (power 5, life 5), and sixteen creatures of cost 1 to 6 and power 1 to 8: some cost 1, so a creature can be played on Turn 1, and the powers span ties with the Leaders' power 5.

## Decks

Each Deck List has three inputs:

| Input | Cards | Size | Copies |
|---|---|---|---|
| `leader` | Leader | 1 | one card |
| `main_deck` | creatures | 50 | at most 4 of each |
| `mana_deck` | mana | 10 | any |

Deck A holds `marshal_veyra` and is Player 0's; deck B holds `oracle_tamsin` and is Player 1's.

## Game Inputs

Each Player's Leader starts in the Leader Zone, the main deck in the Deck, the mana cards in the Mana Deck. Nothing starts in the other zones.

## Setup

For each Player, Player 0 first:

1. The Deck is shuffled.
2. 5 cards are drawn to the Hand.
3. As many cards are dealt from the top of the Deck to the Life Zone, one at a time, as the Player's Leader has `life`: the Setup Count (ADR-0070), the value of the `life` field of the Player's one Leader. The Leaders have different `life`, so the Life Zones differ in size. A Setup Count of 0 deals nothing; a Deck with fewer cards than the count fails Game creation, as any setup draw from an empty zone does.

## Turn

Player 0 begins. A Turn has three phases.

### 1. Start (automatic)

1. Every card of the Active Player in the Mana Zone, on the Field and in the Leader Zone is untapped.
2. Every creature of the Active Player on the Field is no longer recently played.
3. On the Game's first Turn the Active Player moves 1 card from the top of their Mana Deck to their Mana Zone and does not draw. On every other Turn they draw 1 card from the Deck to the Hand and then move 2 cards from the top of their Mana Deck to their Mana Zone, as long as the Mana Deck has them (the Mana Deck is 10 cards, so it stops giving mana after 10).

A draw from an empty Deck is a loss for `deck_out` (see *Win Conditions*).

### 2. Main

The Active Player takes any number of Play Creature and Attack actions, then Pass Turn.

### 3. End (automatic)

The Active Player's `first_turn_over` becomes true: they may attack from their next Turn on.

## Actions

### Play Creature

Cost: tap as many cards of the Mana Zone as the creature's `cost`. Effect: move a creature from the Hand to the Field; it is recently played until the Start phase of its Player's next Turn, so it cannot attack this Turn.

### Attack

Listed only when the Active Player's `first_turn_over` is true: no Player attacks on their own first Turn (Turn 1 for Player 0, Turn 2 for Player 1), and this holds for both kinds of attacker below.

- The **attacker** is an untapped creature of the acting Player that was not played this Turn, or the acting Player's untapped Leader.
- The **target** is a tapped creature of the opponent, or the opponent's Leader.

The attacker taps even when nothing else happens. The attack **wins** when the attacker's `power` is at least the target's (a tie wins). Then:
- a creature target goes to the top of its owner's Trash;
- a Leader target sends the top card of its owner's Life Zone to its owner's Hand (the Life card is moved, face-up in the Hand, so its owner sees it; the other Player sees only that a card moved). If the Life Zone is empty the draw finds no card and the owner loses (see *Win Conditions*).

An attack whose attacker's power is below the target's changes nothing but the attacker's tap.

### Pass Turn

Ends the Turn: the Active Player's End phase runs, then the next Player in seat order begins their Turn.

## Win Conditions

In this order, both for the Player whose zone was found empty (`loser: owner`):

1. `life_out`: a draw from an empty Life Zone, which a winning attack on a Leader with no Life card left makes. A Life Zone that is at 0 is not a loss by itself: the Player loses by the hit that finds it empty, so a Leader of `life` 4 is taken by five winning hits.
2. `deck_out`: a draw from an empty Deck, which the Start phase makes.

**No Game is drawn.** A drawn Game needs two Players to lose in one transition. A draw from the Deck happens only in the Start phase, which an `end_turn` transition runs for its new Active Player alone (the starting Player does not draw on Turn 1, and a setup draw from an empty zone fails creation instead); a draw from the Life Zone happens only in an `attack`, for the defender alone, and an `attack` runs no Start phase. So no transition holds both, and each holds one Player's loss at most.

## Not yet

Boosting, blocking and counters, creature abilities, several Active Zones, the `effects` block, activated abilities, a revealed Life card's effect, events and non-creature cards, a field limit and a mulligan: later tickets of Phase K.

## Glossary: Leader Ruleset

- **Leader**: the card that leads a Player. It attacks like a creature, and a winning attack on it moves a Life card.
- **Life Zone**: the hidden zone of a Player's Life cards, dealt at setup by the Leader's `life`.
- **Life card**: a card of a Life Zone.
- **Setup Count**: the `count` of a setup draw when it is the `life` of the Player's Leader (ADR-0070).
- **Mana**: the cards of the Mana Zone, tapped to pay a creature's `cost`.
