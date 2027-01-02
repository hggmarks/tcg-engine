# Open items of the ADRs

The registry of guardrail #132 (ADR-0058). Each bullet is one open item an ADR names (a clause that says something is not decided, is left open, or is deferred), in this form:

    - ADR-NNNN: "<a verbatim short quote of ADR-NNNN, within one line>"
    - ADR-NNNN: "<a verbatim short quote of ADR-NNNN, within one line>" — decided by ADR-MMMM

When an ADR decides an open item, the entry gains ` — decided by ADR-MMMM` and ADR-NNNN is amended in the same PR: it gets an `Amended by ADR-MMMM` line and the clause is marked where it stands. `tests/adr_open_items.rs` fails when the quote is not in ADR-NNNN, when an ADR does not exist, when a bullet is malformed, or when a decided item's ADR has no `Amended by ADR-MMMM`. Lines that are not bullets are not entries. This file is not an ADR (its name has no number), so the ADR tests ignore it.

A new ADR that adds an open item adds its bullet here, and an entry that is added, removed or marked decided changes the two counts pinned in `every_decided_open_item_is_amended_in_its_adr` (the entries, and the decided ones): change them in the same PR.

- ADR-0004: "Validate item 6 with a second ruleset that has a different number of players."
- ADR-0004: "Effect resolution model and hidden information are not yet decided" — decided by ADR-0023
- ADR-0004: "Effect resolution model and hidden information are not yet decided" — decided by ADR-0028
- ADR-0004: "Still open: a smaller"
- ADR-0004: "ruleset and catalog must be identifiable by version" — decided by ADR-0054
- ADR-0004: "such as a wire format, is still not decided" — decided by ADR-0055
- ADR-0004: "catalog still has none"
- ADR-0009: "Int values are unconstrained for now"
- ADR-0012: "Validation did not check that the Action Phase can be left" — decided by ADR-0027
- ADR-0024: "Non-additive modifiers (set-to-X, granting abilities) and layering"
- ADR-0024: "and set scopes are not decided here" — decided by ADR-0025
- ADR-0028: "Known limit for [26]'s leak check" — decided by ADR-0031
- ADR-0031: "an incremental Relabelled Game is a later ticket if a measurement asks for it"
- ADR-0031: "so the leak check does not cover a leak of the Random State"
- ADR-0033: "the Card Choice is a later ticket's" — decided by ADR-0034
- ADR-0034: "a peek (look, reveal), which the Card Choice does not do and a later ticket would decide"
- ADR-0037: "Out of scope**, for later tickets: activated abilities" — decided by ADR-0038
- ADR-0037: "the Response Golden Game and a Response self-play pin" — decided by ADR-0039
- ADR-0037: "replacement effects, layering, durations"
  Still open after ADR-0086 (ticket [75]): replacement effects and layering. Durations are decided there, as Lasting Effects (ADR-0037 is Amended by ADR-0086).
- ADR-0038: "Out of scope**, for later tickets: abilities in the Action phase" — decided by ADR-0076
- ADR-0038: "coverage counts, the Response Golden Game and pins ([36])" — decided by ADR-0039
- ADR-0046: "splitting the Small test is the next step and is for a later ticket"
- ADR-0047: "what a face-down card does or does not do is not decided here" — decided by ADR-0051
- ADR-0048: "Known limit: the instance state of a Concealed Card is public"
- ADR-0048: "a listing that is not repeated are the options, for a later ticket"
- ADR-0051: "The param a `from_item_below` names is not checked at load time" — decided by ADR-0053
- ADR-0057: "Options for [56], none taken here" — decided by ADR-0058
- ADR-0068: "They are decided when a real client or the Format Version policy arrives."
- ADR-0074: "A Fizzling attack would leave `attacking` and `blocked` set" — decided by ADR-0088
  Still open after ADR-0075 (ticket [66]): Leader Ruleset v3 still cannot Fizzle an attack, since no ability is usable in the window `battle`, the when-attacking triggers only draw, a when-K.O.'d trigger runs after the item resolved, and a counter moves an unbound card. The item passes to the first ticket whose catalog lets a bound card leave while the window is open.
  Still open after ADR-0076 (ticket [67]): Leader Ruleset v4 still cannot Fizzle an attack. A Phase Activate needs an empty Stack, so no ability is usable in the window `battle`, and a Phase Activate never goes on the Stack, so no item of it can Fizzle either.
  Still open after ADR-0083 (ticket [72]): Leader Ruleset v6 still cannot Fizzle an attack. Neither `harbor_crane` nor `pyre_keeper`, which take a Character out of the Character area, can act while the Stack holds an attack: both are [On Play] abilities, and a Character is played in the Main Phase with the Stack empty. The state ADR-0074 calls `blocked` is `block_step_over`.
  Still open after ADR-0084 (ticket [73]): Leader Ruleset v7 still cannot Fizzle an attack. `replace_character` and `replace_stage`, which move a card to the trash, are Main Phase actions, taken with the Stack empty, so no bound card can leave while the window is open. A Stage is in no param of `attack`, `block` or `counter`, so no item binds one.
  Still open after ADR-0085 (ticket [74]): Leader Ruleset v8 still cannot Fizzle an attack. The effect of [Unblockable] only sets a state, and the second Life card of [Double Attack] moves as the attack resolves, so no bound card can leave while the window is open.
  Still open after ADR-0087 (ticket [75]): Leader Ruleset v9 still cannot Fizzle an attack. The [When Attacking] abilities of `gale_piper` and `hush_moth` begin a Lasting Effect and move no card, `cairn_wisp`'s [On K.O.] runs after the item resolved, the new [On Play] abilities act in the Main Phase, and a counter begins an effect on a card that stays where it is. There is no `battle_bonus` any more.
  Decided by ADR-0088 (ticket [76]): the effects of the attack that run when it Fizzles clear the Battle, and Leader Ruleset v10 can Fizzle an attack.
- ADR-0074: "would refuse the `Pass` that resolves the attack or the counter"
  Still open after ADR-0087 (ticket [75]): in v9 the defending side of the sum is the derived read of the target's `power`, so an overflow of the counter values refuses the `Pass` that resolves the attack; no shipped value reaches it.
- ADR-0089: "a ticket that brings discarding ([83]) must tell the two apart"
- ADR-0096: "wakes nothing, as nothing resolves in setup"
- ADR-0102: "A condition about another card in play"
