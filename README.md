# Iced Battler

A small turn-based fantasy battle game I'm using to learn Rust and iced.
(It started out as the classic number guessing game.)

## How to play

- You wake in **Bramblewick**, a village of talking beasts in the land of Eldmere, having stumbled through
  the Waking Door from another world. You have a random Common weapon and armor.
- Walk into villagers to talk (Mother Brisk the badger, Pip Thistledown the hare, and Elder Ashgrove the owl
  know the lore), and walk into doors to go inside:
  - **The Sleeping Stag** (inn): rest to fully heal, and equip or unequip gear.
  - **The Copper Kettle** (shop): buy supplies and sell spare gear.
- Press **H** out in the world for a help screen with all the controls.
- Walk the world map with the **arrow keys or WASD**. Monsters roam the wilds: walk into one to
  fight it. Monsters that spot you (within 4 steps) give chase, and if one catches you, it ambushes you.
- **Roads, the bridge and the village are safe**: monsters never set foot on them.
- Your HP carries over between fights. Rest at the inn to heal.
- Eldmere is split into areas. Follow a road off the edge of the screen to walk into the next one.
  Each area is harder than the last, and new monsters wander in over time to replace the ones you beat:

| Area | Monsters | Toughness |
| --- | --- | --- |
| Bramblewick (the village) | none | safe |
| Greenhollow Meadow (south gate) | Goblin, Skeleton | base |
| Darkwood (east, across the Old Bridge) | Dire Wolf, Goblin | +20% |
| Sunken Ruins (south of the Darkwood, or east along the meadow road) | Skeleton, Orc Brute | +40% |
| Saltglass Coast (south of Greenhollow, down the meadow road) | Reefclaw, Siren | +50% |
| Saltmarrow (east along the coast road) | none | safe |
| Troll Caverns (north of the Darkwood, through the mountains) | Cave Troll, Orc Brute | +70% |
| Burrowdeep (west of the Troll Caverns, through a tunnel) | none | safe |
| Fenmire Marsh (east of the Darkwood) | Marsh Leech, Bog Wraith | +90% |
| Croakwater (east of Fenmire, along the boardwalk) | none | safe |
| Frostspine Peaks (north of Fenmire, up the boardwalk) | Yeti, Ice Wyrm | +110% |
| Quillhaven (east of the Frostspine waystone, along the road) | none | safe |
| Ashen Wastes (south of Fenmire, down the boardwalk) | Fire Imp, Salamander | +130% |
| Emberhold (east of the Ashen Wastes waystone, along the cinder road) | none | safe |
| Sunscorch Dunes (south of Emberhold) | Dune Scorpion, Sandworm | +150% |

- **Burrowdeep** is a mole city in a great cavern, through a tunnel west of the Troll Caverns, with an inn
  (**The Deep Rest**), a shop (**The Lantern Stall**), a waystone, and villagers (Old Tunnelby the mole, Flitch
  the bat, and Nibs the shrew). It also has:
  - **The Pit**, an arena. Fight wave after wave, each tougher than the last, for a purse that grows every wave
    (15 gold times the wave number, on top of the usual rewards). Your wounds carry over between waves, and
    leaving the Pit ends the run. Nobody dies in the Pit: lose a bout and you yield, hauled out with 1 HP. Your
    best run earns a title: Pit Scrapper (3 waves), Pit Veteran (6), Champion of the Pit (10) and Legend of the
    Pit (15).
  - **The Deepcoin Vault**, a bank. Gold in the vault survives anything, even death: when you start a new
    hero, they can withdraw it.
- **Croakwater** is a town of frogs on stilts at the east end of Fenmire's boardwalk. Like Bramblewick, it has
  an inn (**The Drowsy Lily**) and a shop (**The Reed Basket**), a waystone, and villagers to talk to
  (Granny Murk the toad, Tad Reedwhistle the frog, and Old Mossback the turtle), so you can rest without
  going all the way back west.
- **Quillhaven** is a walled town of hedgehogs and porcupines in the snow east of the Frostspine Peaks. It has
  an inn (**The Hearthstone**), a shop (**Prickle's Provisions**), a waystone, and villagers (Old Nettle the
  hedgehog, Sergeant Spindle the porcupine, and Wisp the ermine).
  Quillhaven also has the only forge in Eldmere, **the Quillforge**: pay to temper any piece of gear, worn or in
  your bag, one rarity higher (up to Mythic). Tempered weapons hit harder, and tempered armor gains protection
  and movement to match its new rarity.

| Temper to | Price |
| --- | --- |
| Uncommon | 40 |
| Rare | 100 |
| Legendary | 220 |
| Mythic | 400 |
- On the Saltglass Coast, the tide comes and goes. At low tide you can wade across the tide flats to the
  sandbars; at high tide the flats are sea and nobody can step onto them, so watch the tide note on the map or
  you may be stranded until it goes out. Reefclaws sometimes pull into their shells, and while they're in,
  nothing gets through. Sirens sing: Defend to resist the song, or lose your next turn.
- **Emberhold** is a lizardfolk town ringed by basalt and lava, east of the Ashen Wastes, with an inn (**The
  Cinder Hearth**), a shop (**Scale & Salve**), a waystone, and villagers (Mira Shiftscale the chameleon, Tikka
  the gecko, and Sable the fennec fox). Its shop also sells **Cooling Salve** (20 gold): rub it on, and the
  ash can't burn you for your next 60 steps across it.
- In the Sunscorch Dunes, every other step across quicksand drags you a tile toward the middle of the pit:
  keep walking and you'll get out. Waystones shining out in the open sand may be mirages that melt away when
  you get close. Dune Scorpions poison you unless you Defend, and the poison keeps hurting after the fight
  until it wears off or you rest at an inn; **Antidotes** (25 gold, at every shop) cure it mid-fight.
  Sandworms dive out of reach, then erupt beneath you the next turn: Defend to brace, or Retreat.
- **Saltmarrow** is a harbor town of otters and seabirds east along the coast, with an inn (**The Gull's
  Rest**), a shop (**The Salted Net**), a waystone, and villagers (Nell Saltwhisker the otter, Captain Squall
  the gull, and Pelly the pelican).
- In Fenmire Marsh, keep to the boardwalks if you can. Wading through bog is so slow that monsters
  get two moves for every step you take. Marsh Leeches heal by draining you, and a quarter of your
  blows pass straight through a Bog Wraith.
- In the Frostspine Peaks, frozen lakes are slippery: step onto the ice and you slide until something
  stops you, whether that's the far shore, a rock, or a monster. Yetis fly into a rage when hurt, and
  Ice Wyrms shrug off normal strikes but crack under Power Attacks.
- In the Ashen Wastes, the ground burns: every step across open ash costs 2% of your max HP (the heat
  never takes your last point). The cinder road is cool. Fire Imps burst into flame when they die,
  and Salamanders regrow what you cut off.

- Every area has a **waystone**. Face it and press **space** to light it. From any lit waystone you can
  travel to any other lit one.
- The **minimap** in the corner shows the parts of the area you've seen. Press **M** for the world map:
  every area you've explored, roads you've spotted into new areas, and your lit waystones.
- `cargo run -- --export-map [file.png]` saves a picture of every area, laid out as on the world map.

- Each turn in battle, pick an action:
  - **Attack**: reliable hit with your weapon.
  - **Power Attack**: 1.6x damage, but only 70% accuracy.
  - **Defend**: take half damage this turn. Always goes first.
  - **Potion**: heal 35% of max HP (3 per battle). Always goes first.
- Winning drops 1 or 2 pieces of loot plus some gold. Equip it at the inn or sell it at the shop.
  Each bag item shows how your stats would change if you equipped it.
- If you lose, you start over with a new hero.

## Gold and the shop

- Every monster drops gold (tougher ones drop more). Spare gear sells for 5 to 80 gold by rarity.
- The Copper Kettle sells supplies for your pack (carry up to 3 of each). Unused supplies stay in your pack
  between battles. In battle, using one takes your turn but always goes first:

| Supply | Price | Effect |
| --- | --- | --- |
| Healing Potion | 15 | An extra potion, drunk after your 3 free ones run out |
| Whetstone | 30 | +25% damage for the rest of the fight |
| Ironbark Tonic | 30 | -25% damage taken for the rest of the fight |
| Stamina Draught | 20 | Refill stamina |
| Antidote | 25 | Cure poison |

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
