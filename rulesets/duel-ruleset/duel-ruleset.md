# Ruleset: Duel

A duel between two Players, whose monsters may be set face-down: each holds Life Points, draws from a deck of monsters and spells, summons or sets the monsters, plays the spells (Play Spell), and attacks the other Player's monsters, or the Player directly when they have none, until one has no Life Points left or no card to draw. It is the second, independent ruleset of the engine (ticket [39] of the Phase G roadmap, #94): written from scratch, with names of its own, and the test that the engine's primitives are not shaped around one game. The first version of the rules (**v0**; `meta.version` of the files is 1) was the smallest game that plays. **v1** (`meta.version` 2, ticket [40], #97, ADR-0042) added a Battle phase, a Monster Zone of at most 3 monsters, a direct attack only on an empty Monster Zone and no attack on Turn 1. **v2** (`meta.version` 3, ticket [41], #98, ADR-0043) added monster positions, changing position and combat between monsters. **v3** (`meta.version` 4, ticket [42], #99, ADR-0044) adds tribute summons, normal spells, the Spell/Trap Zone and the first real catalog. **v4** (`meta.version` 5, ticket [46], #111, ADR-0047 to ADR-0049) sets monsters face-down, adds the Flip Summon and turns a face-down monster up when it is attacked. **v5** (`meta.version` 6, ticket [47], #112, ADR-0050) adds flip effects: two monsters whose Card Effect fires when they are turned face-up. The *Not yet* section says what is left. The encoding is `duel-ruleset.yaml`, the cards are in `duel-catalog.yaml` and two sample decks are in `decks/`.

## Parameters

| Parameter | Value |
|---|---|
| Players | 2 |
| Starting player | Player 0 |
| Starting hand size | 5 |
| Hand size limit | No limit |
| Starting Life Points | 4000 |

## Player state

Each Player holds two values (ADR-0041), both public:

| Name | Type | Starts at | Meaning |
|---|---|---|---|
| `life_points` | int | 4000 | The Player's Life Points. They may go below 0 (the Game ends then). |
| `normal_summoned` | bool | false | Whether the Player has made their Normal Summon, Set, Tribute Summon or Tribute Set this Turn. |

## Zones

Per Player:

| Zone | Visibility | Order matters |
|---|---|---|
| Deck | Hidden for everyone | Yes (the top card is the last card; cards are drawn from the top) |
| Hand | Visible to its owner only | No |
| Graveyard | Public | Yes (the top card is the last card put there) |
| Monster Zone | Public | No |
| Spell/Trap Zone | Public | No |

A card goes to its owner's Graveyard when it leaves play: a monster destroyed in combat, by Breaking Bolt or by Burrow Mole's flip effect, a monster sent as a tribute, and a spell once played (see *Normal Spells* and *Flip Effects*). **Every card arrives there face-up** (a move lands its card face-up, ADR-0047), so a face-down monster that is tributed, sent by Breaking Bolt or Burrow Mole, or destroyed in combat is revealed. A monster keeps its instance state as it was when it left the Monster Zone, and nothing reads it in the Graveyard. The Spell/Trap Zone holds **at most 3 cards**: a spell is in it only while its Play Spell resolves, so it is empty whenever a Player acts and the capacity rule states the rule rather than filters, as the Monster Zone's room does for a tribute summon (the zone holds 3 at most, so it cannot fail).

## Cards

| Type | Fields | Instance state | Effects |
|---|---|---|---|
| **Monster** | `name` (text), `level` (int), `atk` (int), `def` (int) | `attacked` (bool, starts false), `position` (text, starts `"attack"`: the value of a card that has not arrived, since every monster arrives by a summon or a set that gives its own), `position_fixed` (bool, starts false) | Yes, only a **flip effect**, see *Flip Effects* (the type may carry Card Effects, ADR-0050) |
| **Spell** | `name` (text) | None | Yes: a triggered Card Effect, see *Normal Spells* |

`def` is the monster's defence, read when a monster attacks a monster in defence position. `position` is `"attack"` or `"defence"`; `position_fixed` is true while the monster has arrived or changed position this Turn (see *Position Change*). A monster also has a **Face**, `up` or `down` (ADR-0047), which the engine keeps and which is not an instance state: it is `up` when the card is created, `down` when it is set, and a rule reads it as `monster.face` (`"up"` or `"down"`). The catalog lists twenty-five monsters: eighteen of level 1 to 4 (ATK from 300 to 1800, two of them with a flip effect), four of level 5 to 6 (ATK 2000 to 2400) and three of level 7 to 8 (ATK 2600 to 3000), and three spells. A catalog must keep to these constraints: **level at least 1, ATK and DEF at least 0**. The rules rely on them (a monster of level 0 or below is not summonable, and an ATK below 0 would heal the opponent). **A monster carries at most a flip effect**, a Triggered Card Effect on `turned_face_up`: the card type is `effects: true`, which the loader does not narrow, so this is a rule of authoring this catalog and not one the loader checks (ADR-0050).

## Decks

A deck is a Player's **main deck**: 40 cards, monsters and spells, at most 3 copies of each, placed in the Deck. There is no other deck: no extra deck, no side deck, no leader.

## Game Inputs

| Input | Card types | Size | Copies | Zone |
|---|---|---|---|---|
| Main deck | Monster, Spell | 40 | at most 3 | Deck |

## Setup

1. Each Player's deck is shuffled, Player 0 first, with the Game's seeded random state.
2. Each Player draws 5 cards into their Hand.

## Turn

The Turn of a Player has four phases, in order. The first Turn is Player 0's, and Turns then alternate.

### 1. Draw (automatic)

The Active Player draws 1 card into their Hand. **The starting Player does not draw on the Game's first Turn.** A Player who must draw from an empty Deck loses (see *Win Conditions*).

### 2. Main

The first phase where the Active Player acts. They may take any of these Actions, in any order, as the rules allow (To Battle once, since it leaves Main):

- **Normal Summon**
- **Set**
- **Tribute Summon** and **Tribute Set**, with 1 or 2 tributes
- **Flip Summon**
- **Play Spell**
- **Change Position**
- **To Battle**
- **End Turn**

### 3. Battle

The second phase where the Active Player acts, entered from Main by **To Battle**; there is no way back to Main. They may take any of these Actions, as the rules allow:

- **Attack**
- **Direct Attack**
- **End Turn**

An Action of Main is not legal in Battle and the other way round. A Player who never goes to Battle ends the Turn from Main, and Battle is passed over.

### 4. End (automatic)

Runs when the Turn ends, from Main or from Battle. The Active Player's `normal_summoned` becomes false, and the `attacked` and `position_fixed` states of every monster in their Monster Zone become false. Then the other Player's Turn begins.

## Actions

### Normal Summon

The acting Player chooses a monster in their Hand whose **level is from 1 to 4**. It moves to their Monster Zone, and their `normal_summoned` becomes true. A Player may Normal Summon **once per Turn**: while `normal_summoned` is true, no Normal Summon is legal. A Monster Zone holds **at most 3 monsters**: with 3 in it, no Normal Summon is legal (the rule reads the number of monsters in the zone, which must be at most 2 before the summon). A Normal Summon puts the monster face-up in **attack position**, and it has arrived this Turn (`position_fixed` is true).

### Set

The same as a Normal Summon, with the same level, once-per-Turn and Monster Zone rules, and it uses the same `normal_summoned` flag: a Player makes one Normal Summon, Set, Tribute Summon **or** Tribute Set a Turn. The monster is put in **defence position** (`position` is `"defence"`) and **face-down** (its Face is `down`, ADR-0047), in one move, and has arrived this Turn. **A face-down monster is always in defence position.** Its owner sees it, and the opponent sees only that a monster stands there: its owner, its card type (monster), that it faces down and its instance state (`attacked`, `position`, `position_fixed`), never which monster it is (a Concealed Card, ADR-0048). The Action taken is public, though: the opponent sees that a Set or a Tribute Set was taken and with which tributes, so it learns the level band of the monster (1 to 4, 5 to 6, or 7 and more), not the monster. It is still in the Monster Zone, so it counts as a monster for the room of the zone and for every rule that reads that zone, and the opponent attacks it by naming it.

### Tribute Summon and Tribute Set

A monster of **level 5 or 6** is summoned with **1 tribute**, one of **level 7 or more** with **2 tributes** (four Actions: Tribute Summon with one or two tributes, and Tribute Set with one or two, which is the same in defence position and face-down, as a Set is). The acting Player chooses the monster in their Hand and the tributes, which are **monsters of their own Monster Zone**, and **different cards**. The tributes are sent to the Graveyard first, as the cost, in the order they were named; then the monster moves to the Monster Zone, in attack position and face-up (Summon) or defence position and face-down (Set), and has arrived this Turn. The Monster Zone's room is checked **after the tributes have left**: the Monster Zone must hold at most 2 monsters once they are gone, so a summon with 2 tributes from a full Monster Zone is legal, and so is one with 1 (the rule states the capacity and cannot fail in today's play: the Monster Zone holds 3 monsters at most and the tributes are some of them). All of them share the Normal Summon's once-per-Turn flag: a Player makes **one Normal Summon, Set, Tribute Summon or Tribute Set a Turn**. A monster of level 1 to 4 is never tribute summoned, a level 7 monster cannot be summoned with 1 tribute, and a level 5 or 6 monster not with 2. Naming the same monster twice as tributes is not legal; the two orders of two tributes are two Actions, which differ in the order of the two cards in the Graveyard.

### Flip Summon

The acting Player chooses one of **their own face-down monsters** in their Monster Zone whose **`position_fixed` is false**, which is to say one that has been on the field since an earlier Turn (a monster set this Turn has arrived this Turn, and the End phase lifts the lock). The monster is **turned face-up** (`CardTurned`), put in **attack position**, and `position_fixed` becomes true: it counts as its position change for the Turn, so it may not change position again that Turn. **A Flip Summon does not use the Normal Summon**: it neither reads nor sets `normal_summoned`, so a Player may Flip Summon and still make their Normal Summon, Set, Tribute Summon or Tribute Set in the same Turn, in either order. It is a Main action; a face-up monster cannot be Flip Summoned. A monster with a flip effect does it when it is turned face-up by a Flip Summon (see *Flip Effects*).

### Flip Effects

A **flip effect** is a Triggered Card Effect on `turned_face_up: {}` (ADR-0050): it fires when **its own card is turned face-up**, by a Flip Summon or by an attack on it, and for no other reason. A card that moves into a zone face-up (a Normal Summon, a move to the Graveyard) is not turned, and a card turned face-down does not wake it. It fires **wherever its card is when its `CardTurned` is scanned**, like an `enter` trigger: the Monster Zone is not an Active Zone, and a monster that an attack turns face-up and destroys in the same Action still does its effect (it is in the Graveyard by then). The flip effect is resolved after the Events of the Action that turned the card, like any trigger, and its **controller** is the owner of the card, so it is asked and draws on its owner's side, whoever's Turn it is.

| Monster | Effect |
|---|---|
| **Lantern Seer** (level 2, ATK 500, DEF 800) | Its controller draws 1 card (a draw from an empty Deck still loses, see *Win Conditions*). |
| **Burrow Mole** (level 3, ATK 600, DEF 400) | Its controller chooses a monster in the opponent's Monster Zone, a face-down one included, which goes to its owner's Graveyard. With no monster there, nothing is asked and nothing more happens. |

The Choice of the Burrow Mole lists its candidates by Card Instance Id, and a candidate that is face-down is a card its controller cannot identify: it is named by its handle and observed as a Concealed Card (ADR-0048), and the Visible candidates come first in what the controller observes. When an attack flips a Burrow Mole in the attacker's Turn, the Choice is asked of the Mole's controller, the defender, and the Game waits for that Player's Answer before the attacker's owner acts again.

### Play Spell

The acting Player chooses a spell in their Hand, only in Main, while their Spell/Trap Zone holds **at most 2 cards** (a clause that states the rule and cannot fail in today's play, since the zone is empty whenever a Player acts). The spell moves to the Spell/Trap Zone as the cost, which wakes its Card Effect (see *Normal Spells*). A spell has no once-per-Turn limit.

### Change Position

The acting Player chooses a **face-up** monster in their Monster Zone whose `position_fixed` is false: it becomes true and the monster moves to the other position (attack to defence, defence to attack). A face-down monster is not chosen: it is turned up by a Flip Summon. A monster therefore changes position **at most once per Turn** and **never on the Turn it arrived** (summoned or set); the End phase lifts the lock. Only in Main.

### To Battle

Moves the Turn from Main to Battle. The Turn, its number and the Active Player do not change.

### Normal Spells

A spell's Card Effect fires when it arrives in the Spell/Trap Zone (the zone is the ruleset's Active Zone, where Card Effects act), and does these in order: **the spell goes to its owner's Graveyard**, then the effect below. The spell leaves first, so that it ends in the Graveyard whether or not its effect finds a target. A spell is therefore in the Spell/Trap Zone only while its Play Spell resolves.

| Spell | Effect |
|---|---|
| **Breaking Bolt** | Its controller chooses a monster in the opponent's Monster Zone, which goes to its owner's Graveyard. With no monster there, nothing is asked and nothing more happens. |
| **Lucky Find** | Its controller draws 2 cards (a draw from an empty Deck still loses, see *Win Conditions*). |
| **Mending Light** | Its controller gains 1000 Life Points. |

### Attack

The acting Player chooses a monster in their Monster Zone, the **attacker**, that **has not attacked this Turn** (`attacked` is false), is in **attack position**, and a monster in the opponent's Monster Zone, the **target**. An attack is never legal on the Game's first Turn (no opponent monster can exist then, as the turn order leaves the opponent no Turn before it, so the rule only states what the turn order guarantees). The attacker becomes `attacked`, **a face-down target is turned face-up** (it stays in defence position) before anything is compared, and then:

- **Target in attack position.** The monster with the lower ATK is destroyed (it goes to its owner's Graveyard) and its owner loses Life Points equal to the difference of the two ATK. Equal ATK destroys both monsters (the target first, then the attacker) and nobody loses Life Points.
- **Target in defence position.** If the attacker's ATK is greater than the target's DEF the target is destroyed and nobody loses Life Points. If it is less, the attacker's owner loses Life Points equal to the difference. If they are equal nothing happens.

The Life Points change comes before the destruction in the Event Trace. A destroyed monster keeps its instance state as it was when it left the Monster Zone (as does a tribute), and nothing reads it in the Graveyard. A monster in defence position cannot attack, so the attack is not legal for it, and neither is a face-down one (it is always in defence position). A face-down defender that is destroyed goes to the Graveyard face-up, after the turn; one that is not stays on the field face-up and in defence position, the opponent having seen it. The attack reads the target's ATK and DEF after the turn, so no rule reads a face-down card's fields.

### Direct Attack

The acting Player chooses a monster in their Monster Zone that **has not attacked this Turn** (`attacked` is false) and is in **attack position**. The attack is legal only **while the opponent's Monster Zone holds no monster**, a face-down monster included, and **never on the Game's first Turn**. It becomes `attacked`, and the **opponent loses Life Points equal to the monster's ATK**. Each monster attacks at most once per Turn.

### End Turn

Ends the Turn from Main or from Battle: the End phase runs, then the next Player's Turn begins.

## Win Conditions

Checked after every Action and at the end of Game creation, for each Player in seat order.

1. **Life Points** (`life_out`): a Player whose Life Points are 0 or fewer loses.
2. **Deck out** (`deck_out`): a Player who draws from an empty Deck loses.

The first condition that holds for a Player is their reason. If both Players lose in the same transition the Game is drawn.

## Not yet

The v5 rules (`meta.version: 6`) are the sixth step of the Duel family and the second of Phase H (#109), the face-down game. What they leave out: choosing several cards at once as a Choice, special summons, quick-play and other kinds of spell, flip effects of other kinds (a monster whose effect is continuous or activated, or fires on another Event), and, still to come in Phase H, **traps** (ticket [48]: set face-down in the Spell/Trap Zone and activated in a window opened by an attack, which may also revisit the Active Zone chosen here). Nothing else of the Phase G roadmap (#94) is left out: the correctness net over these rules (the coverage counts, the 1,000-Seed net, the Duel pin and the Golden Game) is a test matter, recorded in ADR-0045, re-measured for v4 in ADR-0049 and for v5 in ADR-0050, and changes no rule.

## Glossary: Duel Ruleset

- **Life Points**: the Player state `life_points`. A Player starts at 4000 and loses at 0 or fewer.
- **Normal Summon**: moving a monster of level 1 to 4 from the Hand to the Monster Zone in attack position, once per Turn, while the Monster Zone holds at most 2 monsters.
- **Set**: a Normal Summon in defence position **and face-down**; it shares the Normal Summon's once-per-Turn flag. The opponent sees the set monster only as a Concealed Card (its owner, card type and instance state, not which monster it is), and it counts as a monster everywhere.
- **Face-down**: a card whose Face is `down` (the engine's Face, ADR-0047): a set monster. It is always in defence position, it is turned face-up by a Flip Summon or by being attacked, and a Position Change does not take it.
- **Flip Summon**: the Action that turns one's own face-down monster, on the field since an earlier Turn, face-up in attack position, as its position change for the Turn and without using the Normal Summon.
- **Monster Position**: a monster's `position`, `"attack"` or `"defence"`; **attack position** and **defence position** are its two values. A Normal Summon puts a monster in attack position and a Set in defence position, and a Position Change moves a **face-up** monster to the other; a face-down monster is always in defence position, and a Flip Summon puts it in attack position. Which way a monster faces is its Face, not its position. Not the `Position` of the engine's `move` step.
- **Position Change**: the Action that moves a face-up monster to the other position, once per Turn per monster, never on the Turn it arrived.
- **Attack**: an attack-position monster hitting a monster of the opponent's Monster Zone: ATK against ATK, or ATK against DEF, once per Turn per monster, in Battle. A face-down target is turned face-up first.
- **Battle**: the second phase where a Player acts, entered by To Battle from Main; attacks are taken there.
- **To Battle**: the Action that moves the Turn from Main to Battle.
- **Tie**: an Attack between two attack-position monsters of equal ATK: both are destroyed, the target first, and nobody loses Life Points.
- **Damage from a higher DEF**: an Attack whose attacker's ATK is below its defence-position target's DEF: nothing is destroyed and the attacker's owner loses Life Points equal to the difference.
- **Direct Attack**: an attack-position monster hitting the opponent for its ATK, once per Turn per monster, in Battle, when the opponent has no monster (a face-down one counts), and not on the Game's first Turn.
- **Monster Zone**: the public zone where a Player's summoned and set monsters stand.
- **Graveyard**: the public, ordered zone, where every card arrives face-up, for cards that leave play: monsters destroyed in combat, by Breaking Bolt or by Burrow Mole's flip effect, tributes, and spells once played. A card keeps its instance state when it leaves the Monster Zone.
- **Deck out**: drawing from an empty Deck, which makes the Player lose.
- **Tribute Summon**: moving a monster of level 5 or more from the Hand to the Monster Zone, with 1 tribute (level 5 or 6) or 2 (level 7 or more): monsters of the summoner's Monster Zone, sent to the Graveyard as the cost. Shares the Normal Summon's once-per-Turn flag; the Monster Zone's room is checked after the tributes leave. A **Tribute Set** is the same in defence position and face-down.
- **Spell/Trap Zone**: the public, unordered zone, at most 3 cards, where a spell stands while its Play Spell resolves. It is the ruleset's Active Zone.
- **Normal Spell**: a spell played from the Hand in Main: the cost moves it to the Spell/Trap Zone, and its `enter` trigger sends it to the Graveyard and does its effect (Breaking Bolt, Lucky Find, Mending Light).
- **Flip Effect**: a Triggered Card Effect on `turned_face_up`: it fires when its own card is turned face-up by a Flip Summon or by an attack, wherever the card is by then (Lantern Seer, Burrow Mole).
- **Play Spell**: the Action that moves a spell from the Hand to the Spell/Trap Zone as its cost, in Main, while the zone holds at most 2 cards; the spell's Card Effect does the rest.
