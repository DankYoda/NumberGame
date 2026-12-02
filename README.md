# Iced Battler

A small turn-based fantasy battle game I'm using to learn Rust and iced.
(It started out as the classic number guessing game.)

## How to play

- You start at **camp** with a random Common weapon and armor.
- Hit **Fight!** to take on a monster. Each win makes the next monster a little tougher,
  and stronger monsters (Orc Brute, Cave Troll) start showing up.
- Each turn, pick an action:
  - **Attack**: reliable hit with your weapon.
  - **Power Attack**: 1.6x damage, but only 70% accuracy.
  - **Defend**: take half damage this turn. Always goes first.
  - **Potion**: heal 35% of max HP (3 per battle). Always goes first.
- Winning drops 1 or 2 pieces of loot plus some gold. Back at camp you can equip, unequip, or sell gear.
  Each bag item shows how your stats would change if you equipped it.
- You fully heal between battles. If you lose, you start over with a new hero.

## Gold and the shop

- Every monster drops gold (tougher ones drop more). Spare gear sells for 5 to 80 gold by rarity.
- The camp shop sells supplies for your pack (carry up to 3 of each). Unused supplies stay in your pack
  between battles. In battle, using one takes your turn but always goes first:

| Supply | Price | Effect |
| --- | --- | --- |
| Healing Potion | 15 | An extra potion, drunk after your 3 free ones run out |
| Whetstone | 30 | +25% damage for the rest of the fight |
| Ironbark Tonic | 30 | -25% damage taken for the rest of the fight |
| Stamina Draught | 20 | Refill stamina |

## XP and levels

- Each monster is worth XP (shown on its panel), and tougher monsters are worth more.
- Each level takes more XP than the last: 25 XP to reach level 2, then 60 more, then 105, and so on.
- Every level up gives **+8 max HP** and **+2 ATK**, and fully heals you.

## Gear

The loot comes from my **GearGenerator** project. Its `GeneratedWeapons/*.json` output is copied into
`assets/gear/` and built into the game. To use a freshly generated batch:

```sh
cp ~/PycharmProjects/GearGenerator/GeneratedWeapons/*.json assets/gear/
cargo run
```

How the stats turn into combat numbers (see `src/gear.rs` and `src/hero.rs`):

| Stat | Effect |
| --- | --- |
| Weapon `hands` + `rarity` | Damage: 8 base, x1.5 if two-handed, x1 to x2.5 by rarity |
| Weapon `attack_speed` | Adds to your speed. Faster side acts first each turn |
| Weapon `attack_range` | Ranged weapons get a free opening shot at the start of each battle |
| Armor/helmet `protection` | Reduces damage taken |
| Armor/helmet `movement` | Dodge chance (2% per point, max 30%) |
| `rarity` | Rarer items drop less often and are colored by rarity |

## Run

```sh
cargo run
cargo test
```
