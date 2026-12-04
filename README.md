# Iced Battler

A small turn-based fantasy battle game I'm using to learn Rust and iced.
(It started out as the classic number guessing game.)

## Getting started

- Pick one of **3 save slots**, then choose a **male or female hero**. You wake in **Bramblewick**, a village of
  talking beasts in the land of Eldmere, having stumbled through the Waking Door from another world, with a
  random Common weapon and armor.
- Progress **autosaves** as you play. **F5** quick-saves, and **Esc** opens the pause and save menu.
- Each save counts its **playtime** (not the title screen or the pause menu) and shows it on its slot. Beat the
  game and the slot and ending screen also show how long it took.
- If your hero falls, you start over with a new one in the same slot. Gold in the Deepcoin Vault (see
  Burrowdeep) is still there for them.
- Press **H** out in the world for a help screen with all the controls.

## Controls

| Key | Out in the world | In battle |
| --- | --- | --- |
| Arrow keys / WASD | Walk (hold to keep going) | |
| Shift | Sprint while held | |
| Space | Talk, look, light a waystone, carry on | Carry on after a battle |
| M | World map; at a waystone, travel | |
| I | Bag: equip gear, check supplies | |
| H | Help | |
| F5 / Esc | Quick save / pause and save menu | |
| Q / W / E | | Attack, Power Attack, Defend |
| R / T / Y | | Advance, Retreat, Flee |
| 1 to 5 | | Potion, Whetstone, Ironbark Tonic, Stamina Draught, Antidote |

## Exploring Eldmere

- Eldmere is split into areas. Follow a road off the edge of the screen to walk into the next one. Each area is
  harder than the last:

| Area | Monsters | Toughness | Mini boss |
| --- | --- | --- | --- |
| Bramblewick (the village) | none | safe | |
| Greenhollow Meadow (south gate) | Goblin, Skeleton | base | Goblin Chieftain |
| Darkwood (east, across the Old Bridge) | Dire Wolf, Goblin | +20% | Alpha Dire Wolf |
| Sunken Ruins (south of the Darkwood, or east along the meadow road) | Skeleton, Orc Brute | +40% | Skeleton Warden |
| Saltglass Coast (south of Greenhollow, down the meadow road) | Reefclaw, Siren | +50% | Reefclaw Matriarch |
| Saltmarrow (east along the coast road) | none | safe | |
| Glowcap Hollow (down a hollow stump in the Darkwood) | Sporeling, Mycelid Shaman | +60% | Elder Mycelid |
| Troll Caverns (north of the Darkwood, through the mountains) | Cave Troll, Orc Brute | +70% | Elder Cave Troll |
| Burrowdeep (west of the Troll Caverns, through a tunnel) | none | safe | |
| Fenmire Marsh (east of the Darkwood) | Marsh Leech, Bog Wraith | +90% | Elder Bog Wraith |
| Croakwater (east of Fenmire, along the boardwalk) | none | safe | |
| Mirrormere (hidden: see the Roost Library's old maps) | Will-o'-Wisp, Doppelganger | +100% | Grand Doppelganger |
| Frostspine Peaks (north of Fenmire, up the boardwalk) | Yeti, Ice Wyrm | +110% | Great Yeti |
| Quillhaven (east of the Frostspine waystone, along the road) | none | safe | |
| Highroost (through Quillhaven's east gate) | none | safe | |
| Windscour Mesa (south of Highroost, down the road) | Harpy, Thunderbird | +120% | Great Thunderbird |
| Ashen Wastes (south of Fenmire, down the boardwalk) | Fire Imp, Salamander | +130% | Elder Salamander |
| Emberhold (east of the Ashen Wastes waystone, along the cinder road) | none | safe | |
| Sunscorch Dunes (south of Emberhold) | Dune Scorpion, Sandworm | +150% | Great Sandworm |
| Rustworks (south of the Sunscorch Dunes) | Brass Sentinel, Gearwasp | +160% | Clockwork Colossus |
| Starfall Crater (no road leads here) | Starspawn, Crater Golem | +170% | The Crater's Heart |

- **Roads, bridges and towns are safe**: monsters never set foot on them and break off any chase.
- Every area has a **waystone**. Face it and press **space** to light it. From any lit waystone you can travel to
  any other lit one.
- The **minimap** in the corner shows what you've seen of the area, including unopened chests and active
  shrines. Press **M** for the world map: every area you've explored, roads you've spotted into new areas, your
  lit waystones, and how many mini bosses you've beaten.

### Monsters out in the world

- Monsters roam on their own. When one spots you (**!**) it gives chase, and if you slip out of sight it checks
  where it last saw you (**?**). Catch one off guard and you start the battle with +1 stamina; get caught
  yourself and the battle starts in melee.
- Different beasts hunt differently: Dire Wolves spot you from farther away, Bog Wraiths drift through trees and
  ponds, and outmatched Goblins run (**!!**) when they see you.
- **Sprinting** (hold Shift) outruns chasers and gets you through bog faster, but it uses Sprint energy (which
  recharges when you slow down) and your loud footsteps draw monsters from a tile farther away.
- **Rare Elites** shimmer with a violet outline. They're tougher than the usual kind, but pay more and always
  drop Rare or better gear.
- New monsters wander in over time to replace the ones you beat.

### Treasure chests and shrines

- **Treasure chests** sit in off-road corners. Each holds gold, a supply, and a guaranteed Rare or better piece
  of gear (Legendary or better from the Ashen Wastes on). Once opened, a chest stays empty.
- **Shrines** glow in each wild area. Touch one for a blessing that lasts **3 battles**. Shrines recharge each
  time you come back to their area.

| Shrine | Blessing |
| --- | --- |
| Mending | Full HP and cures poison at once, then heals 10% of max HP after each win |
| Keenness | +15% attack damage and +25% crit chance |
| Ward | -20% damage taken, and start each battle braced |
| Wind | +5 speed, and start each battle with +1 stamina |

### Terrain

- **Fenmire Marsh**: keep to the boardwalks if you can. Wading through bog slows you right down while monsters
  keep coming. Marsh Leeches heal by draining you, and a quarter of your blows pass straight through a Bog
  Wraith.
- **Frostspine Peaks**: frozen lakes are slippery. Step onto the ice and you slide until something stops you,
  whether that's the far shore, a rock, or a monster. Yetis fly into a rage when hurt, and Ice Wyrms shrug off
  normal strikes but crack under Power Attacks.
- **Windscour Mesa**: every 6 steps the wind gusts and shoves you a step, usually from the west and every third
  time from the north (a note on the map counts down to the next one). Put rock or scrub at your back to shelter
  from it, and beware: a gust can throw you straight into a monster. Harpies are so quick on the wing that Power
  Attacks often miss them. Thunderbirds gather lightning for a turn, then always strike with it: Defend to
  ground it completely, or step back out of reach.
- **Mirrormere**: a hidden fey lake. Its way in is a still pool in Greenhollow's pond, which only works as a door
  once you've studied the old map in the Roost Library. On mirror-glass flagstones, left and right are swapped,
  and the only way across the lake is a long mirror-glass causeway. Will-o'-Wisps blink about the shore and often
  blink back out of reach when you hit them, and Doppelgangers fight with a copy of your own strength and armor.
- **Ashen Wastes**: the ground burns. Every step across open ash costs 2% of your max HP (the heat never takes
  your last point). The cinder road is cool. Fire Imps burst into flame when they die, and Salamanders regrow
  what you cut off.
- **Glowcap Hollow**: walk into the hollow stump in the western Darkwood to climb down. It's pitch dark: you see
  only a few tiles around you, and glowcaps light their own small patches. Anything outside the light is hidden,
  monsters included, and your minimap only fills in what you've lit. Sporelings burst when they fall and a
  smaller one carries on the fight, and every unguarded hit from a Mycelid Shaman hexes you, weakening your blows
  (up to 30%) for the rest of the fight.
- **Saltglass Coast**: the tide comes and goes. At low tide you can wade across the tide flats to the sandbars;
  at high tide the flats are sea and nobody can step onto them, so watch the tide note on the map or you may be
  stranded until it goes out. Reefclaws sometimes pull into their shells, and while they're in, nothing gets
  through. Sirens sing: Defend to resist the song, or lose your next turn.
- **Sunscorch Dunes**: every other step across quicksand drags you a tile toward the middle of the pit, so keep
  walking and you'll get out. Waystones shining out in the open sand may be mirages that melt away when you get
  close. Dune Scorpions poison you unless you Defend, and the poison keeps hurting after the fight until it
  wears off or you rest at an inn. Sandworms dive out of reach, then erupt beneath you the next turn: Defend to
  brace, or Retreat.
- **Rustworks**: ancient machine halls, split by iron gates. Some gates start open and some shut, and stepping
  onto any brass pressure plate swaps every one of them. The way to the deepest hall opens only when the way
  back shuts, but there's a plate in every hall, so you're never locked in. Brass Sentinels are heavily armored
  but brittle: hammers and fists hit them hard, while blades and arrows glance off. Gearwasps sting three
  times at once, so armor and Defend count for more against them.
- **Starfall Crater**: gravity is weak, so every step carries you two tiles unless something's in the way.
  Starspawn bend the starlight around you, draining your stamina unless you Defend.

## Mini bosses and the crater

- Each wild area has a **mini boss** standing guard somewhere far from its waystone. Mini bosses wear a crown,
  never wander or chase, and wait for you to walk up when you're ready. They're much tougher than the usual
  kind, pay far more, and stay beaten once you beat them.
- **Starfall Crater** has no roads in or out. Beat all 13 mini bosses and its waystone wakes up, and you can
  travel there from any lit waystone.
- At the crater's center waits **The Crater's Heart**, the final boss. It fights in three phases, each borrowing
  tricks from monsters you've met: shells first, then songs and venom, then a burrowing, regenerating rage.
  Each new phase is announced and refills your stamina. Beat it to see the ending, then keep exploring if you
  like.

## Towns

Every town has an inn (rest to full HP, cure poison, and change gear), a shop (supplies and selling gear), a
waystone, and three villagers to talk to. See `docs/friendly-npcs.md` for everyone you can meet.

| Town | Inn | Shop | Also |
| --- | --- | --- | --- |
| Bramblewick | The Sleeping Stag | The Copper Kettle | |
| Saltmarrow | The Gull's Rest | The Salted Net | |
| Burrowdeep | The Deep Rest | The Lantern Stall | The Pit (arena), the Deepcoin Vault (bank) |
| Croakwater | The Drowsy Lily | The Reed Basket | |
| Quillhaven | The Hearthstone | Prickle's Provisions | The Quillforge (forge) |
| Highroost | The Eyrie | Feather & Flint | The Roost Library (bestiary) |
| Emberhold | The Cinder Hearth | Scale & Salve | Cooling Salve |

- **The Quillforge** (Quillhaven): pay to temper any piece of gear, worn or in your bag, one rarity higher, up to
  Mythic. Tempered weapons hit harder, and tempered armor gains protection and movement to match its new rarity.
  Tempering to Uncommon costs 40 gold, to Rare 100, to Legendary 220, and to Mythic 400.
- **The Roost Library** (Highroost): its bestiary has a page for every creature and crowned beast in Eldmere,
  filled in as you beat them (the Pit counts too). Pages you haven't earned show only a dark outline and where the
  creature is said to roam. Beat one once to learn how it fights and where it lives, and five times to learn its
  full strength and moves. The library also keeps a few old maps, and one of them holds a secret worth studying.
- **The Pit** (Burrowdeep): an arena. Fight wave after wave, each tougher than the last, for a purse that grows
  every wave (15 gold times the wave number, on top of the usual rewards). Your wounds carry over between waves,
  and leaving the Pit ends the run. Nobody dies in the Pit: lose a bout and you yield, hauled out with 1 HP. You
  can't flee from a bout. Your best run earns a title: Pit Scrapper (3 waves), Pit Veteran (6), Champion of the
  Pit (10) and Legend of the Pit (15).
- **The Deepcoin Vault** (Burrowdeep): a bank. Gold in the vault survives anything, even death: when you start a
  new hero, they can withdraw it.
- **Cooling Salve** (Emberhold's shop, 20 gold): rub it on, and the ash can't burn you for your next 60 steps
  across it.

## Battle

- Battles start with you and the monster **2 steps apart**. Monsters must close to melee to attack. Melee
  weapons need you to be in melee too; bows can shoot from a distance (but do 60% damage point-blank).
- Every monster **telegraphs its next move** on its panel, so you can answer it. Heavy attacks, pounces, songs,
  burrows and the like are worth a Defend.
- Each turn, pick an action. Defending, moving, fleeing, potions and supplies always go first; otherwise the
  faster side acts first.

| Action | What it does |
| --- | --- |
| Attack | A reliable hit with your weapon. +1 stamina |
| Power Attack | Double damage at 75% accuracy, and twice as likely to trigger your weapon's effect. Costs 3 stamina |
| Defend | Take half damage, and riposte light attacks for half your attack. Against a heavy attack, take a quarter and brace: your next strike does double. +2 stamina |
| Potion | Heal 35% of max HP. You get 3 free potions per battle, then bought ones |
| Advance / Retreat | Step toward the monster, or back out of its reach (costs 2 stamina) |
| Flee | Escape the battle: 45% in melee, 65% at 1 step, 85% at 2 (faster heroes do better), and certain at 3 steps or while the monster is stunned |
| Supplies (1 to 5) | Use a supply from your pack |

- Stamina starts at 2 and tops out at 4.
- Weapons can trigger an effect on a hit: daggers make monsters **bleed**, swords **weaken** them, greatsword blows
  **sunder** their defenses, hammers **stun** them, and arrows **pin** them in place.
- Winning drops gold, and half the time a piece of loot. Rare Elites and mini bosses always drop Rare or better
  gear. Equip it at an inn or from your bag, or sell it at a shop. Each bag item shows how your stats would change
  if you equipped it.
- Loot gets better the deeper you go. The first zones drop mostly Common and Uncommon gear, and Starfall Crater
  drops nothing below Rare:

| Danger | Zones | Common | Uncommon | Rare | Legendary | Mythic |
| --- | --- | --- | --- | --- | --- | --- |
| 0 to 3 | Greenhollow, Darkwood | 70% | 25% | 5% | | |
| 4 to 6 | Sunken Ruins, Saltglass Coast, Glowcap Hollow | 45% | 40% | 13% | 2% | |
| 7 to 10 | Troll Caverns, Fenmire Marsh, Mirrormere | 20% | 45% | 30% | 5% | |
| 11 to 14 | Frostspine Peaks, Windscour Mesa, Ashen Wastes | 5% | 30% | 45% | 18% | 2% |
| 15 and 16 | Sunscorch Dunes, Rustworks | | 12% | 43% | 37% | 8% |
| 17 | Starfall Crater | | | 30% | 50% | 20% |

- Gear also comes in four **qualities**, so two pieces of the same rarity can differ. Quality scales a weapon's
  damage or a piece of armor's protection, keeps through tempering, and sells for a little more or less. Standard
  pieces don't show their quality:

| Quality | Chance | Damage or protection |
| --- | --- | --- |
| Crude | 20% | x0.85 |
| Standard | 50% | x1 |
| Fine | 22% | x1.08 |
| Masterwork | 8% | x1.15 |

## Gold and supplies

- Every monster drops gold (tougher ones drop more). Spare gear sells for 5 to 80 gold by rarity, a little more or
  less by quality.
- Every shop sells supplies for your pack (carry up to 3 of each). Unused supplies stay in your pack between
  battles:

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
| `name` | Shown without any rarity word ("The Legendary Shortbow of ..." becomes "The Shortbow of ..."), since the rarity is shown beside it |
| Weapon `hands` + `rarity` | Damage: 8 base, x1.5 if two-handed, x1 to x2.5 by rarity, x0.85 to x1.15 by quality |
| Weapon `attack_speed` | Adds to your speed. Faster side acts first each turn |
| Weapon `attack_range` | Bows can shoot from that many steps away |
| Armor/helmet `protection` | Reduces damage taken |
| Armor/helmet `movement` | Dodge chance (2% per point, max 30%) |
| `rarity` | Colored by rarity. A drop rolls its rarity first, then picks gear of that rarity; when a gear file has none (every helmet in it is Rare), a piece of another rarity is reforged to it, with armor stats scaled to match |

## Run

```sh
cargo run
cargo test
```

More commands are in `docs/build-commands.md`:

- **Map export:** `cargo run -- --export-map docs/world-map.png` saves a picture of every area, laid out as on
  the world map, with each area's name and every town's villagers.
- **Balance report:** `cargo test balance_report --release -- --ignored --nocapture` simulates fights against
  every area's monsters and boss.
