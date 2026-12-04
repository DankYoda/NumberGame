//! The overworld of Eldmere: zones the hero walks between, with monsters roaming each one.
//!
//! The hero wakes in the village of Bramblewick, having stumbled through the Waking Door from
//! another world. Its folk are talking beasts, and they have troubles: since the Great Stag Aurelion
//! fell silent, a gloom called the Hush has crept over the land.
//!
//! The world is split into zones, each a small tile map in `assets/zones/`. Where a road runs off
//! the edge of one zone, walking off it leads into the next. Every zone has its own monsters and
//! danger level. Only the zone the hero is in is alive: its monsters wander, and chase the hero when
//! they get close. Walking into one (or getting caught) starts a battle. Leave and come back, and a
//! fresh set has moved in. Roads, bridges, waystones and the village are always safe.
//!
//! Every zone has a waystone. Face one and press the action button to light it; from any lit
//! waystone the hero can travel to any other. The world also remembers every tile that has been on
//! screen, for the minimap and the world map.

use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;

use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::gear::{Item, Rarity, CATALOG};
use crate::hero::Blessing;
use crate::monster::{Monster, Quirk, HEART};
use crate::shop::Supply;

/// Tiles shown across and down around the hero. Odd, so the hero can stand in the middle.
pub const VIEW_COLS: i32 = 17;
pub const VIEW_ROWS: i32 = 11;

/// Monsters within this many steps of the hero spot them and give chase.
const CHASE_RANGE: u32 = 4;
/// Hunter-type monsters (like Dire Wolves) spot the hero from farther away.
const HUNTER_CHASE_RANGE: u32 = 6;
/// Once alerted, a monster keeps chasing until the hero gets farther than this (or reaches safe ground).
const LOSE_INTEREST_RANGE: u32 = 6;
/// Extra detection range while the hero is sprinting (footsteps carry farther).
const SPRINT_NOISE_RANGE: u32 = 1;
/// Brief reaction pause (ms) when a monster first spots the hero, so the `!` alert is readable.
const ALERT_PAUSE_MS: u32 = 280;
/// Chance an idle monster takes a random step when its wander timer fires.
const WANDER_CHANCE: f64 = 0.65;
/// Every this many milliseconds, if the zone is short of monsters, a new one turns up.
const RESPAWN_INTERVAL_MS: u32 = 6000;
/// Maximum tiles explored when routing a chasing monster around obstacles.
const CHASE_SEARCH_LIMIT: usize = 80;
/// The tide comes in and goes out on a cycle this many hero steps long...
const TIDE_CYCLE: u32 = 24;
/// ...and is in, flooding the tide flats, for the last this-many steps of it.
const HIGH_TIDE_STEPS: u32 = 8;
/// A mirage vanishes once the hero gets this close.
const MIRAGE_RANGE: u32 = 2;
/// New monsters appear at least this far from the hero.
const SPAWN_DISTANCE: u32 = 7;
/// Chance a newly spawned roamer is a shimmering Rare Elite (at most one per zone at a time).
const ELITE_CHANCE: f64 = 0.15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
}

impl Pos {
    pub fn step(self, dir: Dir) -> Pos {
        let (dx, dy) = dir.delta();
        Pos { x: self.x + dx, y: self.y + dy }
    }

    /// Steps apart, moving only up, down, left and right.
    pub fn distance(self, other: Pos) -> u32 {
        self.x.abs_diff(other.x) + self.y.abs_diff(other.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::Up, Dir::Down, Dir::Left, Dir::Right];

    fn delta(self) -> (i32, i32) {
        match self {
            Dir::Up => (0, -1),
            Dir::Down => (0, 1),
            Dir::Left => (-1, 0),
            Dir::Right => (1, 0),
        }
    }

    fn opposite(self) -> Dir {
        match self {
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
            Dir::Left => Dir::Right,
            Dir::Right => Dir::Left,
        }
    }

    /// The way it points in a mirror: left and right swap, up and down stay put.
    pub fn mirrored(self) -> Dir {
        match self {
            Dir::Left => Dir::Right,
            Dir::Right => Dir::Left,
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Grass,
    Flowers,
    Forest,
    Ruins,
    Cave,
    /// Soggy marsh grass.
    Marsh,
    /// Deep, sucking mud. Wading through it slows the hero down.
    Bog,
    Snow,
    /// Slippery: step onto it and the hero slides until something stops them.
    Ice,
    /// Scorching: every step across it burns the hero a little.
    Ash,
    /// Beach sand.
    Sand,
    /// Tide flats: wet sand at low tide, sea at high tide.
    Shallows,
    /// Desert sand.
    Dune,
    /// Every other step across it drags the hero one tile toward the middle of the pit.
    Quicksand,
    /// Looks like a waystone from afar, but it's only sand: it vanishes when the hero gets close.
    Mirage,
    /// The crater floor. Gravity is weak here: every step carries the hero a second tile.
    Starstone,
    /// The floor of Glowcap Hollow: soft, pale threads of fungus.
    Mycelium,
    /// A cluster of glowing mushrooms: the only light in Glowcap Hollow besides the hero's own.
    Glowcap,
    /// A hollow stump, or the root tunnel beneath it: walk in to climb between the Darkwood and Glowcap Hollow.
    Hollow,
    /// The windswept red rock of the mesa.
    Redrock,
    /// Moonlit grass by the fey lake.
    Feygrass,
    /// Flagstones of mirror glass: standing on them, left and right swap.
    Mirror,
    /// A pool so still it reflects another sky. Once the hero knows the secret, it's a door.
    StillPool,
    /// The rusted iron plating of the Rustworks.
    Metal,
    /// A brass pressure plate: stepping onto it swaps every gate in the works, open for shut.
    Plate,
    /// A gate that starts open, and shuts when a plate is pressed.
    GateOpen,
    /// A gate that starts shut, and opens when a plate is pressed.
    GateShut,
    /// What either kind of gate is while it's shut: solid iron bars. Never in a map file.
    ShutBars,
    Road,
    Bridge,
    Boardwalk,
    Cobbles,
    Lawn,
    FlowerBed,
    InnDoor,
    ShopDoor,
    ForgeDoor,
    ArenaDoor,
    BankDoor,
    LibraryDoor,
    CottageDoor,
    WakingDoor,
    Well,
    Waystone,
    Tree,
    Water,
    Mountain,
    Wall,
    Lava,
    Fence,
    Roof,
    HouseWall,
}

impl Tile {
    /// The zone map legend.
    ///
    /// `.` meadow, `,` flowers, `f` forest, `:` ruins, `c` caverns, `m` marsh, `b` bog, `s` snow,
    /// `i` ice, `a` ash, `n` sand, `t` tide flats, `u` dunes, `q` quicksand, `M` a mirage, `z` starstone, `k` mycelium, `r` red rock, `v` feygrass, `Z` mirror glass, `e` iron plating, `P` a pressure plate, `J` / `D` a gate that starts open / shut: wild ground, where monsters roam.
    /// `=` road, `H` bridge, `B` boardwalk, `o` cobbles, `g` lawn, `p` flower bed: safe ground.
    /// `I` inn door, `S` shop door, `K` forge door, `X` arena door, `V` bank door, `Y` library door: walk in (or press the action button) to go inside.
    /// `h` cottage door, `A` the Waking Door, `O` well, `W` waystone: face them and press the action button.
    /// `T` tree, `~` water, `^` mountain, `#` ruin wall, `L` lava, `F` fence, `R` roof, `w` house wall: blocked.
    fn from_char(ch: char) -> Option<Tile> {
        Some(match ch {
            '.' => Tile::Grass,
            ',' => Tile::Flowers,
            'f' => Tile::Forest,
            ':' => Tile::Ruins,
            'c' => Tile::Cave,
            'm' => Tile::Marsh,
            'b' => Tile::Bog,
            's' => Tile::Snow,
            'i' => Tile::Ice,
            'a' => Tile::Ash,
            'n' => Tile::Sand,
            't' => Tile::Shallows,
            'u' => Tile::Dune,
            'q' => Tile::Quicksand,
            'M' => Tile::Mirage,
            'z' => Tile::Starstone,
            'k' => Tile::Mycelium,
            'r' => Tile::Redrock,
            'v' => Tile::Feygrass,
            'Z' => Tile::Mirror,
            'Q' => Tile::StillPool,
            'e' => Tile::Metal,
            'P' => Tile::Plate,
            'J' => Tile::GateOpen,
            'D' => Tile::GateShut,
            'G' => Tile::Glowcap,
            'U' => Tile::Hollow,
            '=' => Tile::Road,
            'H' => Tile::Bridge,
            'B' => Tile::Boardwalk,
            'o' => Tile::Cobbles,
            'g' => Tile::Lawn,
            'p' => Tile::FlowerBed,
            'I' => Tile::InnDoor,
            'S' => Tile::ShopDoor,
            'K' => Tile::ForgeDoor,
            'X' => Tile::ArenaDoor,
            'V' => Tile::BankDoor,
            'Y' => Tile::LibraryDoor,
            'h' => Tile::CottageDoor,
            'A' => Tile::WakingDoor,
            'O' => Tile::Well,
            'W' => Tile::Waystone,
            'T' => Tile::Tree,
            '~' => Tile::Water,
            '^' => Tile::Mountain,
            '#' => Tile::Wall,
            'L' => Tile::Lava,
            'F' => Tile::Fence,
            'R' => Tile::Roof,
            'w' => Tile::HouseWall,
            _ => return None,
        })
    }

    pub fn walkable(self) -> bool {
        matches!(
            self,
            Tile::Grass
                | Tile::Flowers
                | Tile::Forest
                | Tile::Ruins
                | Tile::Cave
                | Tile::Marsh
                | Tile::Bog
                | Tile::Snow
                | Tile::Ice
                | Tile::Ash
                | Tile::Sand
                | Tile::Shallows
                | Tile::Dune
                | Tile::Quicksand
                | Tile::Mirage
                | Tile::Starstone
                | Tile::Mycelium
                | Tile::Redrock
                | Tile::Feygrass
                | Tile::Mirror
                | Tile::Metal
                | Tile::Plate
                | Tile::GateOpen
                | Tile::GateShut
                | Tile::Road
                | Tile::Bridge
                | Tile::Boardwalk
                | Tile::Cobbles
                | Tile::Lawn
                | Tile::FlowerBed
        )
    }

    /// Ground where monsters roam. Everywhere else that's walkable is safe.
    pub fn wild(self) -> bool {
        matches!(
            self,
            Tile::Grass
                | Tile::Flowers
                | Tile::Forest
                | Tile::Ruins
                | Tile::Cave
                | Tile::Marsh
                | Tile::Bog
                | Tile::Snow
                | Tile::Ice
                | Tile::Ash
                | Tile::Sand
                | Tile::Shallows
                | Tile::Dune
                | Tile::Quicksand
                | Tile::Mirage
                | Tile::Starstone
                | Tile::Mycelium
                | Tile::Redrock
                | Tile::Feygrass
                | Tile::Mirror
                | Tile::Metal
                | Tile::Plate
                | Tile::GateOpen
                | Tile::GateShut
        )
    }

    /// Part of Bramblewick.
    #[cfg(test)]
    fn in_village(self) -> bool {
        matches!(
            self,
            Tile::Cobbles
                | Tile::Lawn
                | Tile::FlowerBed
                | Tile::InnDoor
                | Tile::ShopDoor
                | Tile::ForgeDoor
                | Tile::ArenaDoor
                | Tile::BankDoor
                | Tile::LibraryDoor
                | Tile::CottageDoor
                | Tile::WakingDoor
                | Tile::Well
        )
    }
}

/// One zone's tiles.
pub struct ZoneMap {
    pub width: i32,
    pub height: i32,
    tiles: Vec<Tile>,
}

impl ZoneMap {
    fn parse(file: &str, text: &str) -> ZoneMap {
        let rows: Vec<&str> = text.lines().filter(|row| !row.is_empty()).collect();
        let width = rows.first().map_or(0, |row| row.chars().count());
        let mut tiles = Vec::with_capacity(width * rows.len());
        for (y, row) in rows.iter().enumerate() {
            assert_eq!(row.chars().count(), width, "{file}: row {y} isn't as wide as the first row");
            for (x, ch) in row.chars().enumerate() {
                tiles.push(Tile::from_char(ch).unwrap_or_else(|| panic!("{file}: unknown tile {ch:?} at ({x}, {y})")));
            }
        }
        ZoneMap { width: width as i32, height: rows.len() as i32, tiles }
    }

    pub fn contains(&self, pos: Pos) -> bool {
        (0..self.width).contains(&pos.x) && (0..self.height).contains(&pos.y)
    }

    /// The tile at `pos`. Off the edge of the map counts as mountains.
    pub fn tile(&self, pos: Pos) -> Tile {
        if self.contains(pos) {
            self.tiles[self.index(pos)]
        } else {
            Tile::Mountain
        }
    }

    /// Where `pos` is in a list of one thing per tile, like [`World::explored`].
    pub fn index(&self, pos: Pos) -> usize {
        (pos.y * self.width + pos.x) as usize
    }

    pub fn positions(&self) -> impl Iterator<Item = Pos> + use<> {
        let (width, height) = (self.width, self.height);
        (0..height).flat_map(move |y| (0..width).map(move |x| Pos { x, y }))
    }

    /// Where the glowcaps are: the light sources of a dark zone.
    pub fn glowcaps(&self) -> Vec<Pos> {
        self.positions().filter(|&pos| self.tile(pos) == Tile::Glowcap).collect()
    }

    fn find(&self, tile: Tile) -> Option<Pos> {
        self.positions().find(|&pos| self.tile(pos) == tile)
    }

    /// The map position of the top-left corner of the screen, in fractional tiles, when the hero is at
    /// (`x`, `y`) and the screen is `view` tiles across and down. The hero is kept in the middle, but the
    /// view stops scrolling at the edges of the map; a map smaller than the screen sits in its middle.
    pub fn view_corner(&self, (x, y): (f32, f32), view: (f32, f32)) -> (f32, f32) {
        let follow = |at: f32, view: f32, size: i32| {
            let size = size as f32;
            if size <= view {
                (size - view) / 2.0
            } else {
                (at + 0.5 - view / 2.0).clamp(0.0, size - view)
            }
        };
        (follow(x, view.0, self.width), follow(y, view.1, self.height))
    }
}

/// When a wisp wanders, this often it blinks instead of walking, up to this many tiles away.
const BLINK_CHANCE: f64 = 0.35;
const BLINK_RANGE: u32 = 3;
/// On the mesa, the wind gusts every this many steps.
const GUST_STEPS: u32 = 6;
/// How far the hero's own light reaches in the dark: fully lit within the first distance, fading
/// to nothing at the second.
const HERO_LIGHT: (f32, f32) = (2.0, 4.0);
/// The same for a glowcap.
const GLOWCAP_LIGHT: (f32, f32) = (1.0, 3.0);
/// Tiles at least this well lit count as seen.
pub const SEEN_LIGHT: f32 = 0.35;

/// How brightly lit `at` is in a dark zone, from 0 (pitch black) to 1, with the hero standing (or
/// partway through a step) at `hero` and glowcaps at `glowcaps`.
pub fn light_level(glowcaps: &[Pos], at: Pos, hero: (f32, f32)) -> f32 {
    let falloff = |dx: f32, dy: f32, (full, none): (f32, f32)| ((none - (dx * dx + dy * dy).sqrt()) / (none - full)).clamp(0.0, 1.0);
    let from_hero = falloff(at.x as f32 - hero.0, at.y as f32 - hero.1, HERO_LIGHT);
    glowcaps.iter().fold(from_hero, |light, glow| light.max(falloff((at.x - glow.x) as f32, (at.y - glow.y) as f32, GLOWCAP_LIGHT)))
}

/// A way out of a zone: walking off the map from `from` leads to `arrive` in zone `to`.
pub struct Exit {
    pub from: Pos,
    pub to: Zone,
    pub arrive: Pos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Zone {
    Bramblewick,
    Greenhollow,
    Darkwood,
    SunkenRuins,
    /// A beach where the tide comes and goes, south of Greenhollow.
    SaltglassCoast,
    /// A harbor town of otters and seabirds, east along the coast.
    Saltmarrow,
    /// Pitch-dark mushroom caves beneath the Darkwood, reached through a hollow stump.
    GlowcapHollow,
    TrollCaverns,
    /// A mole city in a great cavern, west through a tunnel from the Troll Caverns.
    Burrowdeep,
    FenmireMarsh,
    /// A town of frogs on stilts, east of the marsh.
    Croakwater,
    /// A hidden fey lake, reached through a still pool in Greenhollow by those who know the secret.
    Mirrormere,
    FrostspinePeaks,
    /// A walled town of hedgehogs and porcupines, east of the peaks.
    Quillhaven,
    /// An aerie of owls and eagles on a snowy summit, east of Quillhaven.
    Highroost,
    /// A windswept red mesa below Highroost, where gusts shove travellers about.
    WindscourMesa,
    AshenWastes,
    /// A lizardfolk town ringed by basalt and lava, east of the wastes.
    Emberhold,
    /// Open desert south of Emberhold, with quicksand and mirages.
    SunscorchDunes,
    /// The half-buried ruins of an ancient machine works, south of the dunes.
    Rustworks,
    /// Where the final boss waits. No roads lead here: its waystone wakes once every zone's
    /// mini boss has fallen.
    StarfallCrater,
}

impl Zone {
    /// Roughly in the order the hero should take them on.
    pub const ALL: [Zone; 21] = [
        Zone::Bramblewick,
        Zone::Greenhollow,
        Zone::Darkwood,
        Zone::SunkenRuins,
        Zone::SaltglassCoast,
        Zone::Saltmarrow,
        Zone::GlowcapHollow,
        Zone::TrollCaverns,
        Zone::Burrowdeep,
        Zone::FenmireMarsh,
        Zone::Croakwater,
        Zone::Mirrormere,
        Zone::FrostspinePeaks,
        Zone::Quillhaven,
        Zone::Highroost,
        Zone::WindscourMesa,
        Zone::AshenWastes,
        Zone::Emberhold,
        Zone::SunscorchDunes,
        Zone::Rustworks,
        Zone::StarfallCrater,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Zone::Bramblewick => "Bramblewick",
            Zone::Greenhollow => "Greenhollow Meadow",
            Zone::Darkwood => "Darkwood",
            Zone::SunkenRuins => "Sunken Ruins",
            Zone::SaltglassCoast => "Saltglass Coast",
            Zone::Saltmarrow => "Saltmarrow",
            Zone::GlowcapHollow => "Glowcap Hollow",
            Zone::TrollCaverns => "Troll Caverns",
            Zone::Burrowdeep => "Burrowdeep",
            Zone::FenmireMarsh => "Fenmire Marsh",
            Zone::Croakwater => "Croakwater",
            Zone::Mirrormere => "Mirrormere",
            Zone::FrostspinePeaks => "Frostspine Peaks",
            Zone::Quillhaven => "Quillhaven",
            Zone::Highroost => "Highroost",
            Zone::WindscourMesa => "Windscour Mesa",
            Zone::AshenWastes => "Ashen Wastes",
            Zone::Emberhold => "Emberhold",
            Zone::SunscorchDunes => "Sunscorch Dunes",
            Zone::Rustworks => "Rustworks",
            Zone::StarfallCrater => "Starfall Crater",
        }
    }

    pub fn map(self) -> &'static ZoneMap {
        static MAPS: LazyLock<Vec<ZoneMap>> = LazyLock::new(|| {
            Zone::ALL
                .map(|zone| {
                    let (file, text) = zone.source();
                    ZoneMap::parse(file, text)
                })
                .into()
        });
        &MAPS[self.index()]
    }

    fn source(self) -> (&'static str, &'static str) {
        macro_rules! zone_file {
            ($file:literal) => {
                ($file, include_str!(concat!("../assets/zones/", $file)))
            };
        }
        match self {
            Zone::Bramblewick => zone_file!("bramblewick.txt"),
            Zone::Greenhollow => zone_file!("greenhollow.txt"),
            Zone::Darkwood => zone_file!("darkwood.txt"),
            Zone::SunkenRuins => zone_file!("sunken-ruins.txt"),
            Zone::SaltglassCoast => zone_file!("saltglass-coast.txt"),
            Zone::Saltmarrow => zone_file!("saltmarrow.txt"),
            Zone::GlowcapHollow => zone_file!("glowcap-hollow.txt"),
            Zone::TrollCaverns => zone_file!("troll-caverns.txt"),
            Zone::Burrowdeep => zone_file!("burrowdeep.txt"),
            Zone::FenmireMarsh => zone_file!("fenmire-marsh.txt"),
            Zone::Croakwater => zone_file!("croakwater.txt"),
            Zone::Mirrormere => zone_file!("mirrormere.txt"),
            Zone::FrostspinePeaks => zone_file!("frostspine-peaks.txt"),
            Zone::Quillhaven => zone_file!("quillhaven.txt"),
            Zone::Highroost => zone_file!("highroost.txt"),
            Zone::WindscourMesa => zone_file!("windscour-mesa.txt"),
            Zone::AshenWastes => zone_file!("ashen-wastes.txt"),
            Zone::Emberhold => zone_file!("emberhold.txt"),
            Zone::SunscorchDunes => zone_file!("sunscorch-dunes.txt"),
            Zone::Rustworks => zone_file!("rustworks.txt"),
            Zone::StarfallCrater => zone_file!("starfall-crater.txt"),
        }
    }

    /// Where the zone's top-left tile sits on the world map. Zones are laid out so the roads
    /// between them line up.
    pub fn origin(self) -> Pos {
        let (x, y) = match self {
            Zone::Bramblewick => (0, 20),
            Zone::Greenhollow => (0, 40),
            Zone::Darkwood => (36, 20),
            Zone::SunkenRuins => (36, 42),
            Zone::SaltglassCoast => (0, 60),
            Zone::Saltmarrow => (36, 62),
            // Underground, so it doesn't border anything: it sits below the world, under the Darkwood's columns.
            Zone::GlowcapHollow => (36, 80),
            Zone::TrollCaverns => (39, 2),
            Zone::Burrowdeep => (13, 0),
            Zone::FenmireMarsh => (70, 20),
            Zone::Croakwater => (104, 20),
            // A pool in Greenhollow leads here, not a road, so it sits wherever there's room.
            Zone::Mirrormere => (135, 39),
            Zone::FrostspinePeaks => (75, 1),
            Zone::Quillhaven => (109, 1),
            Zone::Highroost => (135, 1),
            Zone::WindscourMesa => (135, 19),
            Zone::AshenWastes => (75, 43),
            Zone::Emberhold => (109, 40),
            Zone::SunscorchDunes => (109, 58),
            Zone::Rustworks => (109, 80),
            Zone::StarfallCrater => (68, 64),
        };
        Pos { x, y }
    }

    /// Width and height of the world map, in tiles.
    pub fn world_size() -> (i32, i32) {
        Zone::ALL.iter().fold((0, 0), |(w, h), zone| {
            let (origin, map) = (zone.origin(), zone.map());
            (w.max(origin.x + map.width), h.max(origin.y + map.height))
        })
    }

    pub fn exits(self) -> &'static [Exit] {
        const fn exit(x: i32, y: i32, to: Zone, arrive_x: i32, arrive_y: i32) -> Exit {
            Exit { from: Pos { x, y }, to, arrive: Pos { x: arrive_x, y: arrive_y } }
        }
        const BRAMBLEWICK: &[Exit] = &[exit(25, 9, Zone::Darkwood, 0, 9), exit(10, 17, Zone::Greenhollow, 10, 0)];
        const GREENHOLLOW: &[Exit] =
            &[exit(10, 0, Zone::Bramblewick, 10, 17), exit(33, 11, Zone::SunkenRuins, 0, 10), exit(10, 19, Zone::SaltglassCoast, 10, 0)];
        const SALTGLASS_COAST: &[Exit] = &[exit(10, 0, Zone::Greenhollow, 10, 19), exit(35, 14, Zone::Saltmarrow, 0, 12)];
        const SALTMARROW: &[Exit] = &[exit(0, 12, Zone::SaltglassCoast, 35, 14)];
        const DARKWOOD: &[Exit] = &[
            exit(0, 9, Zone::Bramblewick, 25, 9),
            exit(15, 0, Zone::TrollCaverns, 12, 15),
            exit(15, 19, Zone::SunkenRuins, 15, 0),
            exit(29, 10, Zone::FenmireMarsh, 0, 10),
        ];
        const SUNKEN_RUINS: &[Exit] = &[exit(15, 0, Zone::Darkwood, 15, 19), exit(0, 10, Zone::Greenhollow, 33, 11)];
        const TROLL_CAVERNS: &[Exit] = &[exit(12, 15, Zone::Darkwood, 15, 0), exit(0, 9, Zone::Burrowdeep, 25, 11)];
        const BURROWDEEP: &[Exit] = &[exit(25, 11, Zone::TrollCaverns, 0, 9)];
        const FENMIRE_MARSH: &[Exit] = &[
            exit(0, 10, Zone::Darkwood, 29, 10),
            exit(22, 0, Zone::FrostspinePeaks, 17, 17),
            exit(31, 21, Zone::AshenWastes, 26, 0),
            exit(33, 12, Zone::Croakwater, 0, 12),
        ];
        const CROAKWATER: &[Exit] = &[exit(0, 12, Zone::FenmireMarsh, 33, 12)];
        const FROSTSPINE_PEAKS: &[Exit] = &[exit(17, 17, Zone::FenmireMarsh, 22, 0), exit(33, 12, Zone::Quillhaven, 0, 12)];
        const QUILLHAVEN: &[Exit] = &[exit(0, 12, Zone::FrostspinePeaks, 33, 12), exit(25, 9, Zone::Highroost, 0, 9)];
        const HIGHROOST: &[Exit] = &[exit(0, 9, Zone::Quillhaven, 25, 9), exit(12, 17, Zone::WindscourMesa, 12, 0)];
        const WINDSCOUR_MESA: &[Exit] = &[exit(12, 0, Zone::Highroost, 12, 17)];
        const ASHEN_WASTES: &[Exit] = &[exit(26, 0, Zone::FenmireMarsh, 31, 21), exit(33, 4, Zone::Emberhold, 0, 7)];
        const EMBERHOLD: &[Exit] = &[exit(0, 7, Zone::AshenWastes, 33, 4), exit(12, 17, Zone::SunscorchDunes, 12, 0)];
        const SUNSCORCH_DUNES: &[Exit] = &[exit(12, 0, Zone::Emberhold, 12, 17), exit(8, 21, Zone::Rustworks, 8, 0)];
        const RUSTWORKS: &[Exit] = &[exit(8, 0, Zone::SunscorchDunes, 8, 21)];
        match self {
            Zone::Bramblewick => BRAMBLEWICK,
            Zone::Greenhollow => GREENHOLLOW,
            Zone::Darkwood => DARKWOOD,
            Zone::SunkenRuins => SUNKEN_RUINS,
            Zone::SaltglassCoast => SALTGLASS_COAST,
            Zone::Saltmarrow => SALTMARROW,
            Zone::GlowcapHollow => &[],
            Zone::TrollCaverns => TROLL_CAVERNS,
            Zone::Burrowdeep => BURROWDEEP,
            Zone::FenmireMarsh => FENMIRE_MARSH,
            Zone::Croakwater => CROAKWATER,
            Zone::Mirrormere => &[],
            Zone::FrostspinePeaks => FROSTSPINE_PEAKS,
            Zone::Quillhaven => QUILLHAVEN,
            Zone::Highroost => HIGHROOST,
            Zone::WindscourMesa => WINDSCOUR_MESA,
            Zone::AshenWastes => ASHEN_WASTES,
            Zone::Emberhold => EMBERHOLD,
            Zone::SunscorchDunes => SUNSCORCH_DUNES,
            Zone::Rustworks => RUSTWORKS,
            Zone::StarfallCrater => &[],
        }
    }

    /// Where the zone's waystone stands.
    pub fn waystone(self) -> Pos {
        self.map().find(Tile::Waystone).unwrap_or_else(|| panic!("{} has a waystone", self.name()))
    }

    /// Where a traveller steps out of the waystone's light, and which way they face: onto safe
    /// ground beside it if there is any, looking at the stone.
    fn waystone_arrival(self) -> (Pos, Dir) {
        let (map, stone) = (self.map(), self.waystone());
        let beside = [Dir::Down, Dir::Left, Dir::Right, Dir::Up].map(|dir| (stone.step(dir), dir.opposite()));
        beside
            .iter()
            .find(|(pos, _)| map.tile(*pos).walkable() && !map.tile(*pos).wild())
            .or_else(|| beside.iter().find(|(pos, _)| map.tile(*pos).walkable()))
            .copied()
            .unwrap_or_else(|| panic!("there's room beside the waystone in {}", self.name()))
    }

    /// Monsters here are 10% tougher per point.
    pub fn danger(self) -> u32 {
        match self {
            Zone::Bramblewick
            | Zone::Croakwater
            | Zone::Quillhaven
            | Zone::Saltmarrow
            | Zone::Emberhold
            | Zone::Burrowdeep
            | Zone::Highroost
            | Zone::Greenhollow => 0,
            Zone::Darkwood => 2,
            Zone::SunkenRuins => 4,
            Zone::SaltglassCoast => 5,
            Zone::GlowcapHollow => 6,
            Zone::TrollCaverns => 7,
            Zone::FenmireMarsh => 9,
            Zone::Mirrormere => 10,
            Zone::FrostspinePeaks => 11,
            Zone::WindscourMesa => 12,
            Zone::AshenWastes => 13,
            Zone::SunscorchDunes => 15,
            Zone::Rustworks => 16,
            Zone::StarfallCrater => 17,
        }
    }

    pub fn danger_label(self) -> &'static str {
        match self {
            Zone::Bramblewick
            | Zone::Croakwater
            | Zone::Quillhaven
            | Zone::Saltmarrow
            | Zone::Emberhold
            | Zone::Burrowdeep
            | Zone::Highroost => "Safe",
            Zone::Greenhollow => "Danger: low",
            Zone::Darkwood => "Danger: moderate",
            Zone::SunkenRuins => "Danger: high",
            Zone::SaltglassCoast => "Danger: high",
            Zone::GlowcapHollow => "Danger: high",
            Zone::TrollCaverns => "Danger: deadly",
            Zone::FenmireMarsh => "Danger: dire",
            Zone::Mirrormere => "Danger: dire",
            Zone::FrostspinePeaks => "Danger: extreme",
            Zone::WindscourMesa => "Danger: extreme",
            Zone::AshenWastes => "Danger: infernal",
            Zone::SunscorchDunes => "Danger: lethal",
            Zone::Rustworks => "Danger: lethal",
            Zone::StarfallCrater => "Danger: cataclysmic",
        }
    }

    /// Bestiary names of the monsters that live here.
    pub fn monsters(self) -> &'static [&'static str] {
        match self {
            Zone::Bramblewick
            | Zone::Croakwater
            | Zone::Quillhaven
            | Zone::Saltmarrow
            | Zone::Emberhold
            | Zone::Burrowdeep
            | Zone::Highroost => &[],
            Zone::Greenhollow => &["Goblin", "Skeleton"],
            Zone::Darkwood => &["Dire Wolf", "Goblin"],
            Zone::SunkenRuins => &["Skeleton", "Orc Brute"],
            Zone::SaltglassCoast => &["Reefclaw", "Siren"],
            Zone::GlowcapHollow => &["Sporeling", "Mycelid Shaman"],
            Zone::TrollCaverns => &["Cave Troll", "Orc Brute"],
            Zone::FenmireMarsh => &["Marsh Leech", "Bog Wraith"],
            Zone::Mirrormere => &["Will-o'-Wisp", "Doppelganger"],
            Zone::FrostspinePeaks => &["Yeti", "Ice Wyrm"],
            Zone::WindscourMesa => &["Harpy", "Thunderbird"],
            Zone::AshenWastes => &["Fire Imp", "Salamander"],
            Zone::SunscorchDunes => &["Dune Scorpion", "Sandworm"],
            Zone::Rustworks => &["Brass Sentinel", "Gearwasp"],
            Zone::StarfallCrater => &["Starspawn", "Crater Golem"],
        }
    }

    /// The zone's boss: a mini boss guarding each wild zone, and The Crater's Heart in the crater.
    pub fn boss(self) -> Option<Boss> {
        // `hp` and `attack`: how many times tougher each mini boss is than the usual kind. Tuned with
        // the balance report (`cargo test balance_report -- --ignored --nocapture`).
        const fn boss(x: i32, y: i32, species: &'static str, name: &'static str, hp: f32, attack: f32) -> Option<Boss> {
            Some(Boss { pos: Pos { x, y }, species, name, strength: (hp, attack) })
        }
        match self {
            Zone::Greenhollow => boss(31, 15, "Goblin", "Goblin Chieftain", 5.0, 1.6),
            Zone::Darkwood => boss(27, 15, "Dire Wolf", "Alpha Dire Wolf", 2.4, 1.25),
            Zone::SunkenRuins => boss(4, 15, "Skeleton", "Skeleton Warden", 2.5, 1.25),
            Zone::SaltglassCoast => boss(33, 12, "Reefclaw", "Reefclaw Matriarch", 1.6, 1.0),
            Zone::TrollCaverns => boss(3, 3, "Cave Troll", "Elder Cave Troll", 1.5, 0.95),
            Zone::FenmireMarsh => boss(31, 4, "Bog Wraith", "Elder Bog Wraith", 1.8, 1.15),
            Zone::FrostspinePeaks => boss(31, 7, "Yeti", "Great Yeti", 1.6, 1.1),
            Zone::AshenWastes => boss(2, 13, "Salamander", "Elder Salamander", 1.35, 0.8),
            Zone::SunscorchDunes => boss(37, 16, "Sandworm", "Great Sandworm", 1.6, 0.95),
            Zone::GlowcapHollow => boss(23, 15, "Mycelid Shaman", "Elder Mycelid", 1.7, 0.9),
            Zone::WindscourMesa => boss(22, 17, "Thunderbird", "Great Thunderbird", 2.0, 1.25),
            Zone::Mirrormere => boss(23, 9, "Doppelganger", "Grand Doppelganger", 1.3, 1.0),
            Zone::Rustworks => boss(27, 7, "Brass Sentinel", "Clockwork Colossus", 1.35, 0.9),
            Zone::StarfallCrater => boss(24, 8, HEART, HEART, 0.8, 0.9),
            _ => None,
        }
    }

    /// A fresh copy of the zone's boss, ready to fight.
    pub fn boss_monster(self, rng: &mut impl Rng) -> Option<Monster> {
        let boss = self.boss()?;
        let danger = self.danger();
        Some(if boss.is_heart() {
            Monster::spawn_heart(danger, boss.strength, rng)
        } else {
            Monster::spawn_boss(boss.species, boss.name, danger, boss.strength, rng)
        })
    }

    /// A monster that always lives here. Whenever the zone gets a new monster and this one isn't
    /// around, it's this one.
    fn guardian(self) -> Option<&'static str> {
        match self {
            Zone::TrollCaverns => Some("Cave Troll"),
            _ => None,
        }
    }

    /// How many monsters roam here at once.
    pub fn population(self) -> usize {
        match self {
            Zone::Bramblewick
            | Zone::Croakwater
            | Zone::Quillhaven
            | Zone::Saltmarrow
            | Zone::Emberhold
            | Zone::Burrowdeep
            | Zone::Highroost => 0,
            Zone::Greenhollow => 6,
            Zone::Darkwood => 6,
            Zone::SunkenRuins => 6,
            Zone::SaltglassCoast => 6,
            Zone::GlowcapHollow => 6,
            Zone::TrollCaverns => 3,
            Zone::FenmireMarsh => 6,
            Zone::Mirrormere => 6,
            Zone::FrostspinePeaks => 5,
            Zone::WindscourMesa => 6,
            Zone::AshenWastes => 6,
            Zone::SunscorchDunes => 6,
            Zone::Rustworks => 6,
            Zone::StarfallCrater => 5,
        }
    }

    /// Hidden one-time treasure chests tucked around this zone.
    pub fn chests(self) -> &'static [Pos] {
        const fn at(x: i32, y: i32) -> Pos {
            Pos { x, y }
        }
        const GREENHOLLOW: &[Pos] = &[at(2, 1), at(31, 3)];
        const DARKWOOD: &[Pos] = &[at(2, 2), at(27, 4)];
        const SUNKEN_RUINS: &[Pos] = &[at(5, 5), at(26, 14)];
        const SALTGLASS_COAST: &[Pos] = &[at(7, 15), at(31, 2)];
        const TROLL_CAVERNS: &[Pos] = &[at(20, 2), at(22, 10)];
        const FENMIRE_MARSH: &[Pos] = &[at(3, 17), at(26, 17)];
        const FROSTSPINE_PEAKS: &[Pos] = &[at(4, 2), at(29, 2)];
        const ASHEN_WASTES: &[Pos] = &[at(30, 17), at(14, 11)];
        const SUNSCORCH_DUNES: &[Pos] = &[at(36, 10), at(3, 19)];
        const STARFALL_CRATER: &[Pos] = &[at(3, 2), at(33, 13)];
        const GLOWCAP_HOLLOW: &[Pos] = &[at(3, 13), at(26, 6)];
        const WINDSCOUR_MESA: &[Pos] = &[at(28, 1), at(1, 18)];
        const MIRRORMERE: &[Pos] = &[at(5, 2), at(25, 15)];
        const RUSTWORKS: &[Pos] = &[at(13, 17), at(29, 2)];
        match self {
            Zone::Greenhollow => GREENHOLLOW,
            Zone::Darkwood => DARKWOOD,
            Zone::SunkenRuins => SUNKEN_RUINS,
            Zone::SaltglassCoast => SALTGLASS_COAST,
            Zone::TrollCaverns => TROLL_CAVERNS,
            Zone::FenmireMarsh => FENMIRE_MARSH,
            Zone::FrostspinePeaks => FROSTSPINE_PEAKS,
            Zone::AshenWastes => ASHEN_WASTES,
            Zone::SunscorchDunes => SUNSCORCH_DUNES,
            Zone::StarfallCrater => STARFALL_CRATER,
            Zone::GlowcapHollow => GLOWCAP_HOLLOW,
            Zone::WindscourMesa => WINDSCOUR_MESA,
            Zone::Mirrormere => MIRRORMERE,
            Zone::Rustworks => RUSTWORKS,
            _ => &[],
        }
    }

    /// Mysterious shrines standing in this zone that grant a temporary blessing.
    pub fn shrines(self) -> &'static [Shrine] {
        const fn shrine(x: i32, y: i32, blessing: Blessing) -> Shrine {
            Shrine { pos: Pos { x, y }, blessing }
        }
        const GREENHOLLOW: &[Shrine] = &[shrine(2, 15, Blessing::Mending)];
        const DARKWOOD: &[Shrine] = &[shrine(2, 15, Blessing::Keenness)];
        const SUNKEN_RUINS: &[Shrine] = &[shrine(24, 5, Blessing::Ward)];
        const SALTGLASS_COAST: &[Shrine] = &[shrine(2, 4, Blessing::Wind)];
        const TROLL_CAVERNS: &[Shrine] = &[shrine(17, 6, Blessing::Mending)];
        const FENMIRE_MARSH: &[Shrine] = &[shrine(17, 18, Blessing::Ward)];
        const FROSTSPINE_PEAKS: &[Shrine] = &[shrine(14, 2, Blessing::Keenness)];
        const ASHEN_WASTES: &[Shrine] = &[shrine(16, 2, Blessing::Mending)];
        const SUNSCORCH_DUNES: &[Shrine] = &[shrine(19, 19, Blessing::Wind)];
        const STARFALL_CRATER: &[Shrine] = &[shrine(31, 3, Blessing::Keenness)];
        const GLOWCAP_HOLLOW: &[Shrine] = &[shrine(15, 6, Blessing::Ward)];
        const WINDSCOUR_MESA: &[Shrine] = &[shrine(7, 8, Blessing::Wind)];
        const MIRRORMERE: &[Shrine] = &[shrine(24, 5, Blessing::Keenness)];
        const RUSTWORKS: &[Shrine] = &[shrine(2, 8, Blessing::Mending)];
        match self {
            Zone::Greenhollow => GREENHOLLOW,
            Zone::Darkwood => DARKWOOD,
            Zone::SunkenRuins => SUNKEN_RUINS,
            Zone::SaltglassCoast => SALTGLASS_COAST,
            Zone::TrollCaverns => TROLL_CAVERNS,
            Zone::FenmireMarsh => FENMIRE_MARSH,
            Zone::FrostspinePeaks => FROSTSPINE_PEAKS,
            Zone::AshenWastes => ASHEN_WASTES,
            Zone::SunscorchDunes => SUNSCORCH_DUNES,
            Zone::StarfallCrater => STARFALL_CRATER,
            Zone::GlowcapHollow => GLOWCAP_HOLLOW,
            Zone::WindscourMesa => WINDSCOUR_MESA,
            Zone::Mirrormere => MIRRORMERE,
            Zone::Rustworks => RUSTWORKS,
            _ => &[],
        }
    }

    /// Ways down (or up) that aren't at the edge of the map: walk into `from` to come out at
    /// `arrive` in `to`.
    pub fn portals(self) -> &'static [Exit] {
        const fn portal(x: i32, y: i32, to: Zone, arrive_x: i32, arrive_y: i32) -> Exit {
            Exit { from: Pos { x, y }, to, arrive: Pos { x: arrive_x, y: arrive_y } }
        }
        const DARKWOOD: &[Exit] = &[portal(6, 12, Zone::GlowcapHollow, 3, 4)];
        const GLOWCAP_HOLLOW: &[Exit] = &[portal(3, 3, Zone::Darkwood, 6, 13)];
        const GREENHOLLOW: &[Exit] = &[portal(8, 7, Zone::Mirrormere, 2, 8)];
        const MIRRORMERE: &[Exit] = &[portal(1, 8, Zone::Greenhollow, 9, 7)];
        match self {
            Zone::Darkwood => DARKWOOD,
            Zone::GlowcapHollow => GLOWCAP_HOLLOW,
            Zone::Greenhollow => GREENHOLLOW,
            Zone::Mirrormere => MIRRORMERE,
            _ => &[],
        }
    }

    /// Whether it's pitch dark here, so the hero only sees what their own light or a glowcap reaches.
    pub fn dark(self) -> bool {
        self == Zone::GlowcapHollow
    }

    /// Whether gusts of wind sweep through here, shoving the hero about.
    pub fn windy(self) -> bool {
        self == Zone::WindscourMesa
    }
}

/// An ancient shrine out in the wilds that bestows a temporary blessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shrine {
    pub pos: Pos,
    pub blessing: Blessing,
}

/// A boss standing guard somewhere in its zone. Bosses never wander: the hero walks up to one
/// when they're ready.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Boss {
    pub pos: Pos,
    /// Which bestiary monster it is.
    pub species: &'static str,
    pub name: &'static str,
    /// How many times tougher than the usual kind it is: (HP, attack).
    pub strength: (f32, f32),
}

impl Boss {
    /// Whether this is The Crater's Heart rather than a zone's mini boss.
    pub fn is_heart(&self) -> bool {
        self.species == HEART
    }
}

/// A place in a town you can go into. Every town has an inn and a shop, under its own names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Building {
    /// Rest and change gear.
    Inn,
    /// Buy supplies and sell gear.
    Shop,
    /// Temper gear to a higher rarity. Only Quillhaven has one.
    Forge,
    /// Fight wave after wave for gold and titles. Only Burrowdeep has one.
    Arena,
    /// Keep gold safe, even past death. Only Burrowdeep has one.
    Bank,
    /// Read the bestiary of every monster the hero has beaten. Only Highroost has one.
    Library,
}

impl Building {
    /// What it's called in `zone`.
    pub fn name(self, zone: Zone) -> &'static str {
        match (self, zone) {
            (Building::Inn, Zone::Croakwater) => "The Drowsy Lily",
            (Building::Shop, Zone::Croakwater) => "The Reed Basket",
            (Building::Inn, Zone::Saltmarrow) => "The Gull's Rest",
            (Building::Shop, Zone::Saltmarrow) => "The Salted Net",
            (Building::Inn, Zone::Emberhold) => "The Cinder Hearth",
            (Building::Shop, Zone::Emberhold) => "Scale & Salve",
            (Building::Inn, Zone::Burrowdeep) => "The Deep Rest",
            (Building::Shop, Zone::Burrowdeep) => "The Lantern Stall",
            (Building::Forge, _) => "The Quillforge",
            (Building::Inn, Zone::Highroost) => "The Eyrie",
            (Building::Shop, Zone::Highroost) => "Feather & Flint",
            (Building::Arena, _) => "The Pit",
            (Building::Library, _) => "The Roost Library",
            (Building::Bank, _) => "Deepcoin Vault",
            (Building::Inn, Zone::Quillhaven) => "The Hearthstone",
            (Building::Shop, Zone::Quillhaven) => "Prickle's Provisions",
            (Building::Inn, _) => "The Sleeping Stag",
            (Building::Shop, _) => "The Copper Kettle",
        }
    }

    /// What greets the hero as they walk in.
    pub fn welcome(self, zone: Zone) -> &'static str {
        match (self, zone) {
            (Building::Inn, Zone::Croakwater) => {
                "Granny Murk ladles out a bowl of reed-root soup and points you to a hammock strung between two posts. \
                 The whole inn rocks gently on its stilts. You sleep like a stone and wake fully healed."
            }
            (Building::Shop, Zone::Croakwater) => {
                "Baskets of every size hang from the rafters. A bullfrog with a pencil behind one ear looks up from his ledger. \
                 \"Mind the floor, it's damp. Buying or selling?\""
            }
            (Building::Inn, Zone::Quillhaven) => {
                "Old Nettle sits you down by a roaring fire, wraps you in three blankets and won't hear a word until you've \
                 finished your porridge. You sleep like a stone and wake fully healed."
            }
            (Building::Shop, Zone::Quillhaven) => {
                "Shelves of jars and bundles climb to the rafters. A porcupine in fingerless gloves looks up from the counter. \
                 \"Careful where you lean. Buying or selling?\""
            }
            (Building::Inn, Zone::Saltmarrow) => {
                "Nell Saltwhisker hands you a bowl of chowder and a blanket that smells of the sea. The window looks out over \
                 the harbor, and the waves rock you to sleep. You wake fully healed."
            }
            (Building::Shop, Zone::Saltmarrow) => {
                "Nets, floats and coils of rope hang everywhere. A grey seal in an oilskin coat leans on the counter. \
                 \"Fresh in off the boats. Buying or selling?\""
            }
            (Building::Inn, Zone::Emberhold) => {
                "Mira Shiftscale turns from green to a welcoming orange and shows you to a cool stone room, dug deep into \
                 the basalt where the heat can't reach. You sleep like a stone and wake fully healed."
            }
            (Building::Shop, Zone::Emberhold) => {
                "Jars of pale blue salve line the shelves, beside strings of dried peppers. A gecko in a leather satchel \
                 hops onto the counter. \"Heading for the ash? You'll want salve. Buying or selling?\""
            }
            (Building::Inn, Zone::Burrowdeep) => {
                "A plump mole in a nightcap leads you down a side tunnel to a round little room lined with moss. \
                 It's dark, warm and perfectly quiet. You sleep like a stone and wake fully healed."
            }
            (Building::Shop, Zone::Burrowdeep) => {
                "Lanterns of every size glow along the walls. A mole with very thick spectacles squints in your direction. \
                 \"Is someone there? Buying or selling?\""
            }
            (Building::Inn, Zone::Highroost) => {
                "A tall heron in a woollen shawl shows you to a nest of blankets by a round window. Far below, the clouds \
                 drift over the peaks. You sleep like a stone and wake fully healed."
            }
            (Building::Shop, Zone::Highroost) => {
                "Arrows, flints and bundles of goose quills fill every shelf. A kestrel in a leather apron hops along the \
                 counter. \"Everything up here comes by wing. Buying or selling?\""
            }
            (Building::Library, _) => {
                "Shelves of books climb into the dark rafters, and ladders lean against every one. A snowy owl looks up \
                 from an enormous open book. \"Every creature you've beaten, written down and drawn. Have a look.\""
            }
            (Building::Arena, _) => {
                "Tiered stone benches ring a sandy pit, and the crowd of moles, bats and shrews roars as you step down. \
                 A bat in a red bow tie flaps overhead. \"A challenger! Wave after wave, and the purse grows with every one!\""
            }
            (Building::Bank, _) => {
                "Iron doors as thick as a troll stand open on a vault cut deep into the rock. An old mole with a ledger \
                 the size of a door looks up. \"Whatever you leave here stays here, whatever happens to you out there.\""
            }
            (Building::Forge, _) => {
                "Heat rolls out of the doorway. A broad-shouldered hedgehog in a scorched leather apron sets down her hammer. \
                 \"Bring me what you've got and I'll make it better than it was. Good work isn't cheap, mind.\""
            }
            (Building::Inn, _) => {
                "Mother Brisk sets down a bowl of stew and shoos you up to a feather bed. \
                 You sleep like a stone and wake fully healed."
            }
            (Building::Shop, _) => {
                "Copper pots hang from every beam. A squirrel in spectacles peers at you over the counter. \"Buying or selling?\""
            }
        }
    }
}

/// The talking beasts who live in the towns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Villager {
    /// Mother Brisk, the badger who keeps the inn in Bramblewick.
    Badger,
    /// Pip Thistledown, a hare just back from the Darkwood.
    Hare,
    /// Elder Ashgrove, the oldest owl in Eldmere.
    Owl,
    /// Granny Murk, the toad who keeps the inn in Croakwater.
    Toad,
    /// Tad Reedwhistle, a young frog who fishes off the Croakwater pier.
    Frog,
    /// Old Mossback, a turtle who has poled a punt around the marsh for longer than anyone remembers.
    Turtle,
    /// Old Nettle, the hedgehog who keeps the inn in Quillhaven.
    Hedgehog,
    /// Sergeant Spindle, a porcupine who guards Quillhaven's gate.
    Porcupine,
    /// Wisp, an ermine who scouts the snowfields.
    Ermine,
    /// Nell Saltwhisker, the otter who keeps the inn in Saltmarrow.
    Otter,
    /// Captain Squall, a gull who says he's a sea captain.
    Gull,
    /// Pelly, a pelican who fishes off the end of the pier.
    Pelican,
    /// Mira Shiftscale, the chameleon who keeps the inn in Emberhold.
    Chameleon,
    /// Tikka, a gecko who mixes cooling salve.
    Gecko,
    /// Sable, a fennec fox who guides travellers across the dunes.
    Fox,
    /// Old Tunnelby, who dug the first tunnel of Burrowdeep.
    Mole,
    /// Flitch, a bat who calls the fights at the Pit.
    Bat,
    /// Nibs, a shrew who runs messages through the tunnels.
    Shrew,
    /// Old Ironbeak, an eagle who keeps watch from the summit.
    Eagle,
    /// Kess, a falcon who carries the post between towns.
    Falcon,
    /// Hollis, a snowy owl who keeps the Roost Library's bestiary.
    SnowyOwl,
}

impl Villager {
    pub fn name(self) -> &'static str {
        match self {
            Villager::Badger => "Mother Brisk",
            Villager::Hare => "Pip Thistledown",
            Villager::Owl => "Elder Ashgrove",
            Villager::Toad => "Granny Murk",
            Villager::Frog => "Tad Reedwhistle",
            Villager::Turtle => "Old Mossback",
            Villager::Hedgehog => "Old Nettle",
            Villager::Porcupine => "Sergeant Spindle",
            Villager::Ermine => "Wisp",
            Villager::Otter => "Nell Saltwhisker",
            Villager::Gull => "Captain Squall",
            Villager::Pelican => "Pelly",
            Villager::Chameleon => "Mira Shiftscale",
            Villager::Gecko => "Tikka",
            Villager::Fox => "Sable",
            Villager::Mole => "Old Tunnelby",
            Villager::Bat => "Flitch",
            Villager::Shrew => "Nibs",
            Villager::Eagle => "Old Ironbeak",
            Villager::Falcon => "Kess",
            Villager::SnowyOwl => "Hollis",
        }
    }

    /// What they say, one line each time you talk to them, round and round.
    fn lines(self) -> &'static [&'static str] {
        match self {
            Villager::Badger => &[
                "Well now, another one through the Door! Don't stand there gawping, dear. There's stew at the Sleeping Stag.",
                "Folk who come through the Waking Door are always needed for something. That's what my grandmother said, and she was never wrong about stew or prophecy.",
                "You come back to the inn whenever you're battered. A bed and a bowl will put you right.",
            ],
            Villager::Hare => &[
                "Don't go east into the Darkwood unless you mean it! The wolves there have forgotten how to talk. They only bite now.",
                "The wolves used to be beasts like us, you know. Then the Hush came. They stopped speaking, and then they stopped remembering.",
                "Keep to the road if you're tired. Nothing wild will set paw on it. Old magic, that.",
                "See the old stone by the well? There's one like it in every corner of Eldmere. Wake them up and they'll carry you between each other.",
                "There's a hollow stump deep in the Darkwood, west of the road, that goes down and down. Glowing mushrooms grow at the bottom, they say. I've never been brave enough to look.",
            ],
            Villager::Owl => &[
                "Hoo. So the Door has opened again. It has not opened since the Great Stag Aurelion walked these lands.",
                "Aurelion has been silent for a hundred winters. Without him the Hush spreads: goblins in the meadow, dead things in the Sunken Ruins.",
                "Beneath the peaks north of the Darkwood, the Troll King stirs. I fear you were brought here for him. Grow strong before you go looking.",
                "The Sunken Ruins were once Castle Velmora, until the river turned. Old bones guard it still.",
                "East of the Darkwood lies Fenmire, where the Hush pools like fog. Keep to the boardwalks. The bog swallows boots, and wraiths are patient.",
                "North of the marsh the land climbs into the Frostspine. The lakes up there freeze smooth as glass. Step onto one and you won't stop until something stops you.",
                "South of the marsh, the ground itself burns. They call it the Ashen Wastes. Keep to the cinder road, or the heat will flay you thin.",
            ],
            Villager::Toad => &[
                "Dry folk! Come in, come in, before you sink. The Drowsy Lily has a hammock with your name on it.",
                "You've come all the way out from Bramblewick? On foot? Through the bog? Well, you'll be wanting soup, then.",
                "No need to trudge back west to rest your bones, dearie. My door's open any hour.",
            ],
            Villager::Frog => &[
                "Shh, you'll scare the fish! ...Oh, never mind, they weren't biting anyway.",
                "Leeches can't climb the stilts, so we're safe up here. Out in the bog, though, they'll latch on and drink till they're fat.",
                "Those pale things drifting over the bog? Swing at them all you like. Half the time your blade goes straight through.",
                "If you get stuck in the mud, don't thrash! That's how the leeches find you. Get back to the boardwalk.",
            ],
            Villager::Turtle => &[
                "Hrrm. Another traveller. Mind your step. The boards are older than they look, and so am I.",
                "North of the marsh, the boardwalk climbs into the peaks. Wrap up warm, and keep off the frozen lakes unless you like sliding.",
                "South, the boardwalk runs down into the ash. My shell's thick, but even I won't go there. The ground's hot enough to cook an egg.",
                "Light our waystone, young one. Then you can hop back here any time without wading through the bog.",
            ],
            Villager::Hedgehog => &[
                "Look at you, frozen half solid! Into the Hearthstone with you, and don't argue.",
                "Folk come down off the peaks blue in the face and leave pink as a radish. Soup and a fire, that's all it takes.",
                "No sense hiking back down to the marsh for a bed. You rest here whenever the cold gets into your bones.",
                "If your gear's letting you down, take it to the Quillforge across the square. The smith can make anything better, for a price.",
            ],
            Villager::Porcupine => &[
                "Halt! ...Ah, you're not a Yeti. Carry on, then. Wipe your boots.",
                "The Yetis are worst when they're bleeding. Wound one and it'll fly into a rage. Finish it fast, or brace yourself.",
                "Ice Wyrms have hides like armor. A plain swing just skids off. Put your back into a Power Attack and you'll crack them.",
                "These quills? Standard issue. Well, not issue. I grew them. But they're very regulation.",
            ],
            Villager::Ermine => &[
                "I've run every slope of the Frostspine. The secret to the frozen lakes is knowing where you'll stop before you start.",
                "Out on the ice, a boulder's your best friend. Aim for one and you'll stop right where you meant to.",
                "Snow shows tracks. If you see big ones, go the other way. I always do.",
                "In winter my coat turns white so I can't be seen. In summer I just have to hide behind things like everyone else.",
            ],
            Villager::Otter => &[
                "Salt in your hair and sand in your boots! You've come up the coast road, haven't you? Come in and dry off.",
                "Mind the tide out on the flats. It comes in fast, and it doesn't care who's standing there.",
                "The Gull's Rest has the best view in Saltmarrow. Well, the only view. It's all sea.",
            ],
            Villager::Gull => &[
                "Captain Squall, at your service! Twenty years at sea. Well, above the sea. Same thing.",
                "Watch the tide, landlubber. When it's in, the flats are sea. When it's out, you can walk to the sandbars.",
                "Reefclaws pull into their shells when they're scared. Hit a shell and you'll only hurt your hand. Wait for them to come out.",
                "Hear singing out on the water? Don't listen! Cover your ears, raise your guard, anything. Lose yourself to that song and you'll stand there gawping while she strikes.",
            ],
            Villager::Pelican => &[
                "...",
                "Mmf. Sorry. Mouth full. Fishing's good today.",
                "When the tide goes out, the flats are full of crabs. Big ones. I don't eat those.",
            ],
            Villager::Chameleon => &[
                "Oh! You startled me into turning purple. Welcome to Emberhold, traveller. The Cinder Hearth is just there.",
                "Our rooms are dug right down into the basalt. Cool as a cave, even with the lava next door.",
                "Rest with me if anything's got its venom in you. A night's sleep and a cup of cactus tea will draw it right out.",
            ],
            Villager::Gecko => &[
                "Cooling salve! Rub it on and the ash can't burn you, not for sixty steps across it. I mix every jar myself.",
                "Scorpions out in the dunes? Pack an antidote. Their sting keeps working on you long after the fight's done.",
                "I can stick to walls, you know. Not useful in a shop. Very useful for getting the jars off the top shelf.",
            ],
            Villager::Fox => &[
                "Going south into the dunes? Watch your feet. Quicksand drags you toward the middle, a little at a time. Keep walking and you'll get out.",
                "See a waystone shining out in the open sand? Don't trust it. Get close and it'll melt away into the heat. A mirage.",
                "When a sandworm dives under, it's coming back up right where you're standing. Step back, or brace for it.",
                "Scorpions only poison you if the sting goes in. Raise your guard and it'll skid off your armor.",
            ],
            Villager::Mole => &[
                "Mind your head, surface-dweller. We dig our ceilings for moles, not for you lot.",
                "Dug the very first tunnel of Burrowdeep with these two paws. Took me forty years. The trolls next door didn't help.",
                "Put your gold in the Deepcoin Vault. Whatever becomes of you out there, the vault keeps it for whoever comes after.",
            ],
            Villager::Bat => &[
                "Step right up to the Pit! Every wave you beat pays more than the last!",
                "Nobody dies in the Pit, friend. Go down and you yield, and we haul you out. Your purse and your pride take the beating.",
                "Beat three waves and the crowd'll know your name. Beat ten, and they'll be chanting it!",
                "Your wounds come with you from wave to wave. Know when to walk away with your winnings.",
            ],
            Villager::Shrew => &[
                "Can't stop, can't stop! Messages to deliver! ...Alright, I can stop for a second.",
                "I've run every tunnel in Burrowdeep. Most of them twice. Some of them three times, because I got lost.",
                "The Troll Caverns are just east through the tunnel. We bricked up the rest. The trolls aren't great neighbors.",
            ],
            Villager::Eagle => &[
                "From up here I can see half of Eldmere. Most days, the half I can see is clouds.",
                "Every wild land has one beast that rules it. Mighty things, crowned, and they never stray from their ground. Go to them when you're ready, not before.",
                "Beat every one of those crowned beasts, and somewhere far off, a waystone nobody's ever touched will wake up. I've seen its light from here, on clear nights.",
            ],
            Villager::Falcon => &[
                "Post for Quillhaven, post for Croakwater, post for Bramblewick... I'm the fastest thing in the sky, and I'm still behind.",
                "On the ground, you're slow. Hold Shift and run! Just don't expect to sneak anywhere: everything hears you coming.",
                "Things that see you will chase you. Get off their ground and onto a road, and they'll give up. They always do.",
            ],
            Villager::SnowyOwl => &[
                "Hoo. Welcome to the Roost Library. I keep the bestiary: every creature you defeat, written down for good.",
                "Beat a creature once and I'll write down where it lives and how it fights. Beat it five times and I'll know its strength to the last scale.",
                "Some pages are still blank. Bring me news of the beasts I haven't drawn yet. I'm terribly curious.",
                "Have you looked at our old maps? There's one of Greenhollow with a note by the pond that nobody's ever made sense of.",
            ],
        }
    }
}

/// Every tile of `tile` you can walk to from `from` without leaving it.
fn connected(map: &ZoneMap, from: Pos, tile: Tile) -> Vec<Pos> {
    let mut seen = vec![from];
    let mut i = 0;
    while i < seen.len() {
        for next in Dir::ALL.map(|dir| seen[i].step(dir)) {
            if map.tile(next) == tile && !seen.contains(&next) {
                seen.push(next);
            }
        }
        i += 1;
    }
    seen
}

/// A villager standing somewhere.
pub struct Npc {
    pub zone: Zone,
    pub pos: Pos,
    pub villager: Villager,
    /// Which of their lines comes next.
    said: usize,
}

/// Milliseconds between steps when a monster is chasing, scaled by its speed stat.
/// Fast predators (Dire Wolf, speed 18) move rapidly; heavy brutes (Cave Troll, speed 5) lumber.
pub fn chase_interval_ms(speed: u32) -> u32 {
    700_u32.saturating_sub(speed * 24).clamp(240, 620)
}

/// Milliseconds between idle wandering steps, with slight jitter so monsters move organically.
fn wander_interval_ms(speed: u32, rng: &mut impl Rng) -> u32 {
    let base = chase_interval_ms(speed) * 2;
    let jitter = rng.random_range(80..=130);
    (base * jitter) / 100
}

/// What a roaming monster is currently doing on the overworld.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoamerMood {
    /// Wandering the wilds at its own pace.
    Idle,
    /// Just spotted the hero: hesitating briefly with a bright `!` before giving chase.
    Spotted,
    /// Actively pursuing the hero.
    Chasing,
    /// Lost sight of the hero and investigating their last known spot (`?`).
    Searching,
    /// Outmatched goblin trying to run away from a much stronger hero.
    Fleeing,
}

/// A monster roaming the hero's zone.
pub struct Roamer {
    pub id: u64,
    pub pos: Pos,
    pub monster: Monster,
    /// Current overworld awareness state (`Idle`, `Spotted`, `Chasing`, `Searching`, `Fleeing`).
    pub mood: RoamerMood,
    /// Whether the sprite should face left (tracks last horizontal step).
    pub facing_left: bool,
    /// Last tile where this monster saw the hero, used to investigate when line of pursuit breaks.
    last_seen: Option<Pos>,
    /// Milliseconds until this monster next moves.
    cooldown_ms: u32,
}

impl Roamer {
    /// Whether this monster is actively locked onto the hero.
    pub fn alerted(&self) -> bool {
        matches!(self.mood, RoamerMood::Spotted | RoamerMood::Chasing)
    }

    /// How long one visual step glide should take for this monster, in milliseconds.
    pub fn glide_ms(&self) -> u32 {
        chase_interval_ms(self.monster.speed).clamp(160, 240)
    }

    /// How far away this monster spots a walking hero.
    fn aggro_range(&self) -> u32 {
        if self.monster.has(Quirk::Pouncer) {
            HUNTER_CHASE_RANGE
        } else {
            CHASE_RANGE
        }
    }

    /// How far the hero must pull away before this monster loses direct sight and starts searching.
    fn lose_interest_range(&self) -> u32 {
        if self.monster.has(Quirk::Pouncer) {
            HUNTER_CHASE_RANGE + 2
        } else {
            LOSE_INTEREST_RANGE
        }
    }
}

/// What happened when the hero tried to take a step or interact with something.
pub enum Event {
    /// Something's in the way (or there's nothing to interact with). No time passes.
    Blocked,
    Moved,
    /// The hero walked off the edge of one zone and into another.
    Arrived(Zone),
    Enter(Building),
    /// A villager speaks (`speaker` is their name), or the hero looks at something (`speaker` is `None`).
    Talk {
        speaker: Option<&'static str>,
        line: &'static str,
    },
    /// The hero is at a waystone and can travel. `newly_lit` is true the first time.
    Waystone {
        newly_lit: bool,
    },
    /// The hero moved, and a waystone they were nearing turned out to be a mirage.
    Mirage,
    /// A gust of wind shoved the hero a tile the way it blows.
    Gust(Dir),
    /// The hero stepped onto a pressure plate, and every gate swapped.
    Plate,
    /// A battle starts. `ambush` is true when the monster caught the hero; `surprised` is true
    /// when the hero walked into an unalerted monster; `boss` is true when it's the zone's boss.
    Encounter {
        monster: Monster,
        ambush: bool,
        surprised: bool,
        boss: bool,
    },
    /// The hero opened an overworld treasure chest.
    OpenChest {
        item: Item,
        gold: u32,
        supply: Supply,
    },
    /// The hero activated an overworld shrine and received its blessing.
    UseShrine(Blessing),
}

pub struct World {
    pub zone: Zone,
    pub hero: Pos,
    /// The way the hero last tried to move. The action button interacts with whatever is there.
    pub facing: Dir,
    /// The monsters in the hero's zone.
    pub roamers: Vec<Roamer>,
    /// Next unique ID assigned to a spawned roamer.
    next_roamer_id: u64,
    /// Elapsed milliseconds waiting to respawn a missing monster in the current zone.
    respawn_ms: u32,
    pub npcs: Vec<Npc>,
    /// Which zones' waystones have been lit, by [`Zone::index`].
    lit: [bool; Zone::ALL.len()],
    /// Which zones' bosses have been beaten, by [`Zone::index`].
    beaten: [bool; Zone::ALL.len()],
    /// One-time treasure chests already opened across the world.
    opened_chests: Vec<(Zone, Pos)>,
    /// Shrines already claimed during this visit to the current zone.
    used_shrines: Vec<Pos>,
    /// For each zone (by [`Zone::index`]), which of its tiles have been on screen.
    explored: Vec<Vec<bool>>,
    /// How many tiles fit on screen, across and down. Exploring reveals everything in view.
    view: (f32, f32),
    steps: u32,
    /// The hero is sinking: their next step across quicksand gets dragged toward the middle.
    sinking: bool,
    /// Mirages in the hero's zone that the hero has got close to, and so have vanished. They
    /// shimmer back into view whenever the hero comes back to the zone.
    vanished: Vec<Pos>,
    /// The hero has learned the secret of Greenhollow's still pool, so it leads to Mirrormere.
    mirrormere_found: bool,
    /// A pressure plate has swapped the gates in this zone: the ones that start open are shut,
    /// and the ones that start shut are open. Every visit starts with the gates as they're built.
    gates_swapped: bool,
}

/// The persistent state of the world, stored in a save file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldSave {
    pub zone: Zone,
    pub hero: Pos,
    pub facing: Dir,
    #[serde(default)]
    pub lit: Vec<Zone>,
    #[serde(default)]
    pub beaten: Vec<Zone>,
    /// Each zone with explored tiles, stored as `'1'` / `'0'` in [`ZoneMap::index`] order.
    #[serde(default)]
    pub explored: Vec<(Zone, String)>,
    /// Villagers the hero has spoken to and how many lines they've delivered.
    #[serde(default)]
    pub npc_said: Vec<(Villager, usize)>,
    #[serde(default)]
    pub steps: u32,
    #[serde(default)]
    pub sinking: bool,
    #[serde(default)]
    pub vanished: Vec<Pos>,
    #[serde(default)]
    pub opened_chests: Vec<(Zone, Pos)>,
    #[serde(default)]
    pub mirrormere_found: bool,
}

impl WorldSave {
    /// How many wild-zone mini bosses have been beaten in this save.
    pub fn mini_bosses_beaten(&self) -> usize {
        self.beaten.iter().filter(|&&z| z != Zone::StarfallCrater && z.boss().is_some()).count()
    }

    /// Total number of wild-zone mini bosses in the world.
    pub fn total_mini_bosses() -> usize {
        Zone::ALL.iter().filter(|&&z| z != Zone::StarfallCrater && z.boss().is_some()).count()
    }

    /// Whether The Crater's Heart has been defeated in this save.
    pub fn heart_beaten(&self) -> bool {
        self.beaten.contains(&Zone::StarfallCrater)
    }
}

impl World {
    fn blank() -> Self {
        let npcs = [
            (Zone::Bramblewick, Villager::Badger, Pos { x: 4, y: 7 }),
            (Zone::Bramblewick, Villager::Hare, Pos { x: 15, y: 10 }),
            (Zone::Bramblewick, Villager::Owl, Pos { x: 12, y: 7 }),
            (Zone::Croakwater, Villager::Toad, Pos { x: 6, y: 7 }),
            (Zone::Croakwater, Villager::Frog, Pos { x: 21, y: 18 }),
            (Zone::Croakwater, Villager::Turtle, Pos { x: 11, y: 8 }),
            (Zone::Quillhaven, Villager::Hedgehog, Pos { x: 10, y: 6 }),
            (Zone::Quillhaven, Villager::Porcupine, Pos { x: 7, y: 11 }),
            (Zone::Quillhaven, Villager::Ermine, Pos { x: 18, y: 8 }),
            (Zone::Saltmarrow, Villager::Otter, Pos { x: 6, y: 5 }),
            (Zone::Saltmarrow, Villager::Gull, Pos { x: 26, y: 5 }),
            (Zone::Saltmarrow, Villager::Pelican, Pos { x: 11, y: 16 }),
            (Zone::Emberhold, Villager::Chameleon, Pos { x: 6, y: 5 }),
            (Zone::Emberhold, Villager::Gecko, Pos { x: 13, y: 5 }),
            (Zone::Emberhold, Villager::Fox, Pos { x: 14, y: 14 }),
            (Zone::Burrowdeep, Villager::Mole, Pos { x: 7, y: 6 }),
            (Zone::Burrowdeep, Villager::Bat, Pos { x: 14, y: 13 }),
            (Zone::Burrowdeep, Villager::Shrew, Pos { x: 20, y: 7 }),
            (Zone::Highroost, Villager::Eagle, Pos { x: 7, y: 6 }),
            (Zone::Highroost, Villager::Falcon, Pos { x: 18, y: 8 }),
            (Zone::Highroost, Villager::SnowyOwl, Pos { x: 15, y: 6 }),
        ]
        .map(|(zone, villager, pos)| Npc { zone, pos, villager, said: 0 })
        .into();
        let explored = Zone::ALL.iter().map(|zone| vec![false; zone.map().tiles.len()]).collect();
        World {
            zone: Zone::Bramblewick,
            hero: World::start(),
            facing: Dir::Up,
            roamers: Vec::new(),
            next_roamer_id: 1,
            respawn_ms: 0,
            npcs,
            lit: Default::default(),
            beaten: Default::default(),
            opened_chests: Vec::new(),
            used_shrines: Vec::new(),
            explored,
            view: (VIEW_COLS as f32, VIEW_ROWS as f32),
            steps: 0,
            sinking: false,
            mirrormere_found: false,
            gates_swapped: false,
            vanished: Vec::new(),
        }
    }

    pub fn new(rng: &mut impl Rng) -> Self {
        let mut world = Self::blank();
        world.populate(rng);
        world.look_around();
        world
    }

    /// Captures the world's persistent state for saving to disk.
    pub fn to_save(&self) -> WorldSave {
        let lit = Zone::ALL.into_iter().filter(|&z| self.is_lit(z)).collect();
        let beaten = Zone::ALL.into_iter().filter(|&z| self.boss_beaten(z)).collect();
        let explored = Zone::ALL
            .into_iter()
            .filter_map(|z| {
                let tiles = &self.explored[z.index()];
                tiles.iter().any(|&seen| seen).then(|| {
                    let bits: String = tiles.iter().map(|&seen| if seen { '1' } else { '0' }).collect();
                    (z, bits)
                })
            })
            .collect();
        let npc_said = self.npcs.iter().filter(|npc| npc.said > 0).map(|npc| (npc.villager, npc.said)).collect();
        WorldSave {
            zone: self.zone,
            hero: self.hero,
            facing: self.facing,
            lit,
            beaten,
            explored,
            npc_said,
            steps: self.steps,
            sinking: self.sinking,
            vanished: self.vanished.clone(),
            opened_chests: self.opened_chests.clone(),
            mirrormere_found: self.mirrormere_found,
        }
    }

    /// Restores a world from saved state, populating fresh monsters out of sight of the hero.
    pub fn from_save(save: &WorldSave, rng: &mut impl Rng) -> Self {
        let mut world = Self::blank();
        if save.zone.map().contains(save.hero) {
            world.zone = save.zone;
            world.hero = save.hero;
        }
        world.facing = save.facing;
        for &zone in &save.lit {
            world.lit[zone.index()] = true;
        }
        for &zone in &save.beaten {
            world.beaten[zone.index()] = true;
        }
        for (zone, bits) in &save.explored {
            let tiles = &mut world.explored[zone.index()];
            for (slot, ch) in tiles.iter_mut().zip(bits.chars()) {
                *slot = ch == '1';
            }
        }
        for &(villager, said) in &save.npc_said {
            if let Some(npc) = world.npcs.iter_mut().find(|npc| npc.villager == villager) {
                npc.said = said;
            }
        }
        world.steps = save.steps;
        world.sinking = save.sinking;
        world.vanished = save.vanished.iter().copied().filter(|&p| world.map().contains(p)).collect();
        world.opened_chests = save.opened_chests.iter().copied().filter(|&(z, p)| z.chests().contains(&p)).collect();
        world.mirrormere_found = save.mirrormere_found;
        world.populate(rng);
        world.look_around();
        world
    }

    /// Where the hero wakes: in Bramblewick, just in front of the Waking Door.
    pub fn start() -> Pos {
        let door = Zone::Bramblewick.map().find(Tile::WakingDoor).expect("Bramblewick has the Waking Door");
        door.step(Dir::Down)
    }

    pub fn map(&self) -> &'static ZoneMap {
        self.zone.map()
    }

    /// The tile at `pos` in the hero's zone, as it is right now: at high tide, the tide flats are sea.
    pub fn tile(&self, pos: Pos) -> Tile {
        match self.map().tile(pos) {
            Tile::Shallows if self.high_tide() => Tile::Water,
            Tile::GateOpen if self.gates_swapped => Tile::ShutBars,
            Tile::GateShut if !self.gates_swapped => Tile::ShutBars,
            tile => tile,
        }
    }

    /// Whether the tide is in, flooding the tide flats so nobody can wade onto them.
    pub fn high_tide(&self) -> bool {
        self.steps % TIDE_CYCLE >= TIDE_CYCLE - HIGH_TIDE_STEPS
    }

    /// Steps until the tide turns, coming in or going out.
    pub fn tide_turns_in(&self) -> u32 {
        let into_cycle = self.steps % TIDE_CYCLE;
        let turn = if self.high_tide() { TIDE_CYCLE } else { TIDE_CYCLE - HIGH_TIDE_STEPS };
        turn - into_cycle
    }

    /// Whether the hero's zone has tide flats, so the tide matters here.
    pub fn tidal(&self) -> bool {
        let map = self.map();
        map.positions().any(|pos| map.tile(pos) == Tile::Shallows)
    }

    /// Name of the place the hero is standing.
    pub fn place_name(&self) -> &'static str {
        match self.tile(self.hero) {
            Tile::Bridge => "Old Bridge",
            _ => self.zone.name(),
        }
    }

    /// The zone, if the hero is standing where monsters roam.
    pub fn wilds(&self) -> Option<Zone> {
        // The ground underneath, tide or no tide: monsters still roam the flats around a hero caught by the tide.
        (self.map().tile(self.hero).wild() && self.zone.population() > 0).then_some(self.zone)
    }

    /// Which of a zone's tiles have been on screen, in [`ZoneMap::index`] order.
    pub fn explored(&self, zone: Zone) -> &[bool] {
        &self.explored[zone.index()]
    }

    pub fn is_lit(&self, zone: Zone) -> bool {
        self.lit[zone.index()]
    }

    /// The zones with lit waystones, in [`Zone::ALL`] order.
    pub fn lit_waystones(&self) -> Vec<Zone> {
        Zone::ALL.into_iter().filter(|&zone| self.is_lit(zone)).collect()
    }

    /// Whether the hero is wading through bog, which slows their movement while monsters keep closing in.
    pub fn mired(&self) -> bool {
        self.tile(self.hero) == Tile::Bog
    }

    /// Whether the hero is standing on scorching ash, which burns them with every step.
    pub fn scorching(&self) -> bool {
        self.tile(self.hero) == Tile::Ash
    }

    /// Whether the hero is facing a waystone, and so can travel.
    pub fn at_waystone(&self) -> bool {
        self.tile(self.hero.step(self.facing)) == Tile::Waystone
    }

    /// Whether the chest at `pos` in the current zone has already been opened.
    pub fn chest_opened(&self, pos: Pos) -> bool {
        self.opened_chests.contains(&(self.zone, pos))
    }

    /// Whether the shrine at `pos` in the current zone has already been used on this visit.
    pub fn shrine_used(&self, pos: Pos) -> bool {
        self.used_shrines.contains(&pos)
    }

    fn chest_at(&self, pos: Pos) -> bool {
        self.zone.chests().contains(&pos)
    }

    fn shrine_at(&self, pos: Pos) -> Option<Shrine> {
        self.zone.shrines().iter().copied().find(|s| s.pos == pos)
    }

    /// Opens an unopened chest or explains it is empty.
    fn open_chest(&mut self, pos: Pos, rng: &mut impl Rng) -> Event {
        if self.chest_opened(pos) {
            return Event::Talk { speaker: None, line: "An empty treasure chest. You've already cleared it out." };
        }
        self.opened_chests.push((self.zone, pos));
        let min_rarity = if self.zone.danger() >= 13 { Rarity::Legendary } else { Rarity::Rare };
        let item = CATALOG.roll_loot_min_rarity(min_rarity, self.zone.danger(), rng);
        let gold = 35 + self.zone.danger() * 12;
        let supplies = [Supply::Potion, Supply::Whetstone, Supply::IronbarkTonic, Supply::StaminaDraught];
        let supply = supplies[rng.random_range(0..supplies.len())];
        Event::OpenChest { item, gold, supply }
    }

    /// Activates an untouched shrine, or reports its quiet stone if already used this visit.
    fn activate_shrine(&mut self, shrine: Shrine) -> Event {
        if self.shrine_used(shrine.pos) {
            return Event::Talk {
                speaker: None,
                line: "The shrine's crystal rests dim and quiet. Leave and return later to draw on it again.",
            };
        }
        self.used_shrines.push(shrine.pos);
        Event::UseShrine(shrine.blessing)
    }

    /// Interacts with whatever the hero is facing: talks to a villager, goes through a door, lights
    /// a waystone, opens a chest, prays at a shrine, or takes a look at something. No time passes.
    pub fn interact(&mut self) -> Event {
        let target = self.hero.step(self.facing);
        let zone = self.zone;
        if let Some(npc) = self.npcs.iter_mut().find(|npc| npc.zone == zone && npc.pos == target) {
            let lines = npc.villager.lines();
            let line = lines[npc.said % lines.len()];
            npc.said += 1;
            return Event::Talk { speaker: Some(npc.villager.name()), line };
        }
        if self.chest_at(target) {
            return self.open_chest(target, &mut rand::rng());
        }
        if let Some(shrine) = self.shrine_at(target) {
            return self.activate_shrine(shrine);
        }
        let say = |line: &'static str| Event::Talk { speaker: None, line };
        match self.tile(target) {
            Tile::InnDoor => Event::Enter(Building::Inn),
            Tile::ShopDoor => Event::Enter(Building::Shop),
            Tile::ForgeDoor => Event::Enter(Building::Forge),
            Tile::ArenaDoor => Event::Enter(Building::Arena),
            Tile::BankDoor => Event::Enter(Building::Bank),
            Tile::LibraryDoor => Event::Enter(Building::Library),
            Tile::CottageDoor => say("The cottage door is latched. From inside comes the smell of baking and the sound of someone humming."),
            Tile::StillPool if self.mirrormere_found => say(
                "The still pool shows a moonlit sky, though it's day up here. Now you know its secret: walk in, and you'll rise out of it somewhere else.",
            ),
            Tile::StillPool => say("The pool is perfectly still. Its reflection shows a sky full of stars, though it's broad daylight overhead."),
            Tile::WakingDoor => say("The Waking Door: an old stone arch standing on its own. Through it you see only the square, but the air inside it shimmers faintly, like a memory of home."),
            Tile::Well => say("The village well. Someone has carved a stag's antlers into the stone rim."),
            Tile::Waystone => {
                let newly_lit = !self.is_lit(zone);
                self.lit[zone.index()] = true;
                Event::Waystone { newly_lit }
            }
            _ => Event::Blocked,
        }
    }

    /// Turns the hero to face `dir` and moves them one step. Monsters roam independently on their
    /// own clock via [`World::tick_roamers`]. Villagers and other things just block the way; use
    /// [`World::interact`] on them. Stepping off the map where a road leaves it takes the hero
    /// into the next zone.
    pub fn step(&mut self, dir: Dir, rng: &mut impl Rng) -> Event {
        // On mirror glass, left is right and right is left.
        let dir = if self.on_mirror() { dir.mirrored() } else { dir };
        self.facing = dir;
        let target = self.hero.step(dir);
        if !self.map().contains(target) {
            let Some(exit) = self.zone.exits().iter().find(|exit| exit.from == self.hero) else {
                return Event::Blocked;
            };
            self.enter(exit.to, exit.arrive, rng);
            return Event::Arrived(exit.to);
        }
        if self.npc_at(target) {
            return Event::Blocked;
        }
        if self.chest_at(target) {
            return self.open_chest(target, rng);
        }
        if let Some(shrine) = self.shrine_at(target) {
            return self.activate_shrine(shrine);
        }
        match self.tile(target) {
            // Shop, inn, forge, arena and bank doors open as you walk into them.
            Tile::InnDoor | Tile::ShopDoor | Tile::ForgeDoor | Tile::ArenaDoor | Tile::BankDoor | Tile::LibraryDoor => {
                return self.interact()
            }
            Tile::StillPool if !self.mirrormere_found => return Event::Blocked,
            Tile::Hollow | Tile::StillPool => {
                let Some(portal) = self.zone.portals().iter().find(|portal| portal.from == target) else {
                    return Event::Blocked;
                };
                self.enter(portal.to, portal.arrive, rng);
                return Event::Arrived(portal.to);
            }
            tile if !tile.walkable() => return Event::Blocked,
            _ => {}
        }
        if let Some(i) = self.roamer_at(target) {
            let roamer = self.roamers.remove(i);
            let surprised = !roamer.alerted();
            return Event::Encounter { monster: roamer.monster, ambush: false, surprised, boss: false };
        }
        if self.boss_at(target) {
            return self.boss_encounter(rng);
        }

        self.hero = target;
        self.look_around();
        // Ice is slippery: the hero keeps sliding the same way until something stops them.
        while self.tile(self.hero) == Tile::Ice {
            let next = self.hero.step(dir);
            if !self.tile(next).walkable() || self.npc_at(next) || self.chest_at(next) || self.shrine_at(next).is_some() {
                break;
            }
            if let Some(i) = self.roamer_at(next) {
                let roamer = self.roamers.remove(i);
                let surprised = !roamer.alerted();
                return Event::Encounter { monster: roamer.monster, ambush: false, surprised, boss: false };
            }
            if self.boss_at(next) {
                return self.boss_encounter(rng);
            }
            self.hero = next;
            self.look_around();
        }
        // Low gravity: on the crater floor, every step carries the hero a second tile, if there's room.
        if self.tile(self.hero) == Tile::Starstone {
            let next = self.hero.step(dir);
            if self.tile(next).walkable() && !self.npc_at(next) && !self.chest_at(next) && self.shrine_at(next).is_none() {
                if let Some(i) = self.roamer_at(next) {
                    let roamer = self.roamers.remove(i);
                    let surprised = !roamer.alerted();
                    return Event::Encounter { monster: roamer.monster, ambush: false, surprised, boss: false };
                }
                if self.boss_at(next) {
                    return self.boss_encounter(rng);
                }
                self.hero = next;
                self.look_around();
            }
        }
        // Quicksand: every other step across it, the hero gets dragged a tile toward the middle.
        if self.tile(self.hero) == Tile::Quicksand {
            if self.sinking {
                if let Some(to) = self.quicksand_pull() {
                    self.hero = to;
                    self.look_around();
                }
            }
            self.sinking = !self.sinking;
        } else {
            self.sinking = false;
        }
        let mirage = self.dispel_mirages();
        // Stepping onto a pressure plate swaps every gate, open for shut.
        let plate = self.map().tile(self.hero) == Tile::Plate;
        if plate {
            self.gates_swapped = !self.gates_swapped;
        }
        self.steps += 1;
        if self.zone.windy() && self.steps.is_multiple_of(GUST_STEPS) {
            if let Some(event) = self.gust(rng) {
                return event;
            }
        }
        if plate {
            Event::Plate
        } else if mirage {
            Event::Mirage
        } else {
            Event::Moved
        }
    }

    /// Whether a pressure plate has swapped the gates in the hero's zone from how they're built.
    pub fn gates_swapped(&self) -> bool {
        self.gates_swapped
    }

    /// The way the wind blows on the gust after `steps` steps: mostly out of the west, but every
    /// third gust comes down from the north.
    fn wind_for(steps: u32) -> Dir {
        if (steps / GUST_STEPS) % 3 == 2 {
            Dir::Down
        } else {
            Dir::Right
        }
    }

    /// Steps until the next gust, and the way it will blow.
    pub fn next_gust(&self) -> (u32, Dir) {
        let left = GUST_STEPS - self.steps % GUST_STEPS;
        (left, World::wind_for(self.steps + left))
    }

    /// A gust shoves the hero a tile the way the wind blows, unless something solid on their upwind
    /// side shelters them or there's no room. Shoved into a monster, the hero has a fight on their hands.
    fn gust(&mut self, rng: &mut impl Rng) -> Option<Event> {
        let dir = World::wind_for(self.steps);
        if !self.tile(self.hero.step(dir.opposite())).walkable() {
            return None;
        }
        let to = self.hero.step(dir);
        if !self.map().contains(to) || !self.tile(to).walkable() || self.npc_at(to) || self.chest_at(to) || self.shrine_at(to).is_some() {
            return None;
        }
        if let Some(i) = self.roamer_at(to) {
            let roamer = self.roamers.remove(i);
            return Some(Event::Encounter { monster: roamer.monster, ambush: true, surprised: false, boss: false });
        }
        if self.boss_at(to) {
            return Some(self.boss_encounter(rng));
        }
        self.hero = to;
        self.look_around();
        Some(Event::Gust(dir))
    }

    /// Where the quicksand drags the hero: one tile toward the middle of the pit they're in, if
    /// they aren't there already and nobody's in the way.
    fn quicksand_pull(&self) -> Option<Pos> {
        let map = self.map();
        let pit = connected(map, self.hero, Tile::Quicksand);
        let (sx, sy) = pit.iter().fold((0, 0), |(x, y), p| (x + p.x, y + p.y));
        let n = pit.len() as f32;
        let middle = (sx as f32 / n, sy as f32 / n);
        let (dx, dy) = (middle.0 - self.hero.x as f32, middle.1 - self.hero.y as f32);
        if dx.abs() < 0.5 && dy.abs() < 0.5 {
            return None;
        }
        let dir = if dx.abs() >= dy.abs() {
            if dx > 0.0 {
                Dir::Right
            } else {
                Dir::Left
            }
        } else if dy > 0.0 {
            Dir::Down
        } else {
            Dir::Up
        };
        let to = self.hero.step(dir);
        (map.tile(to) == Tile::Quicksand && self.roamer_at(to).is_none() && !self.npc_at(to) && !self.boss_at(to)).then_some(to)
    }

    /// Mirages near the hero vanish. Returns whether any did just now.
    fn dispel_mirages(&mut self) -> bool {
        let map = self.map();
        let near: Vec<Pos> = map
            .positions()
            .filter(|&pos| map.tile(pos) == Tile::Mirage && pos.distance(self.hero) <= MIRAGE_RANGE && !self.vanished.contains(&pos))
            .collect();
        let any = !near.is_empty();
        self.vanished.extend(near);
        any
    }

    /// The boss still standing in the hero's zone, if there is one.
    pub fn boss_here(&self) -> Option<Boss> {
        self.zone.boss().filter(|_| !self.beaten[self.zone.index()])
    }

    fn boss_at(&self, pos: Pos) -> bool {
        self.boss_here().is_some_and(|boss| boss.pos == pos)
    }

    /// The hero walks up to the zone's boss, and the fight begins.
    fn boss_encounter(&self, rng: &mut impl Rng) -> Event {
        let monster = self.zone.boss_monster(rng).expect("there's a boss here");
        Event::Encounter { monster, ambush: false, surprised: false, boss: true }
    }

    /// Whether `zone`'s boss has been beaten.
    pub fn boss_beaten(&self, zone: Zone) -> bool {
        self.beaten[zone.index()]
    }

    /// Mini bosses still standing, out in the zones.
    pub fn bosses_left(&self) -> usize {
        Zone::ALL.iter().filter(|&&zone| zone != Zone::StarfallCrater && zone.boss().is_some() && !self.boss_beaten(zone)).count()
    }

    /// Marks `zone`'s boss beaten. When the last mini boss falls, Starfall Crater's waystone wakes,
    /// and this returns true.
    pub fn defeat_boss(&mut self, zone: Zone) -> bool {
        self.beaten[zone.index()] = true;
        let crater = Zone::StarfallCrater.index();
        if zone != Zone::StarfallCrater && self.bosses_left() == 0 && !self.lit[crater] {
            self.lit[crater] = true;
            return true;
        }
        false
    }

    /// Mirages in the hero's zone that have vanished.
    pub fn vanished(&self) -> &[Pos] {
        &self.vanished
    }

    /// Whether the hero is standing in quicksand.
    pub fn in_quicksand(&self) -> bool {
        self.tile(self.hero) == Tile::Quicksand
    }

    /// Whether the hero is standing on mirror glass, where left and right swap.
    pub fn on_mirror(&self) -> bool {
        self.tile(self.hero) == Tile::Mirror
    }

    /// Whether the hero knows the secret of Greenhollow's still pool.
    pub fn mirrormere_found(&self) -> bool {
        self.mirrormere_found
    }

    /// Learns the secret of Greenhollow's still pool, so it leads to Mirrormere from now on.
    /// Returns true if it's news.
    pub fn find_mirrormere(&mut self) -> bool {
        !std::mem::replace(&mut self.mirrormere_found, true)
    }

    /// Travels by waystone to another zone whose waystone is lit. Only works while the hero is
    /// facing a waystone. Returns whether the hero went anywhere.
    pub fn travel(&mut self, to: Zone, rng: &mut impl Rng) -> bool {
        if !self.at_waystone() || !self.is_lit(to) || to == self.zone {
            return false;
        }
        let (pos, facing) = to.waystone_arrival();
        self.enter(to, pos, rng);
        self.facing = facing;
        true
    }

    /// Puts the hero at `pos` in `zone`, with a fresh set of the zone's monsters.
    fn enter(&mut self, zone: Zone, pos: Pos, rng: &mut impl Rng) {
        self.zone = zone;
        self.hero = pos;
        self.roamers.clear();
        self.respawn_ms = 0;
        self.sinking = false;
        self.vanished.clear();
        self.gates_swapped = false;
        self.used_shrines.clear();
        self.populate(rng);
        self.look_around();
    }

    /// How many tiles fit on screen, across and down.
    pub fn view(&self) -> (f32, f32) {
        self.view
    }

    /// Changes how many tiles fit on screen (when the window changes size), and explores what's newly in view.
    pub fn set_view(&mut self, view: (f32, f32)) {
        self.view = view;
        self.look_around();
    }

    /// Remembers every tile that's on screen, even partly.
    fn look_around(&mut self) {
        let map = self.map();
        let (left, top) = map.view_corner((self.hero.x as f32, self.hero.y as f32), self.view);
        let (right, bottom) = ((left + self.view.0).ceil() as i32, (top + self.view.1).ceil() as i32);
        // In the dark, only what's lit gets remembered: around the hero, and around glowcaps on screen.
        let glowcaps = if self.zone.dark() { map.glowcaps() } else { Vec::new() };
        let hero = (self.hero.x as f32, self.hero.y as f32);
        let dark = self.zone.dark();
        let explored = &mut self.explored[self.zone.index()];
        for y in (top.floor() as i32).max(0)..bottom.min(map.height) {
            for x in (left.floor() as i32).max(0)..right.min(map.width) {
                let pos = Pos { x, y };
                if !dark || light_level(&glowcaps, pos, hero) >= SEEN_LIGHT {
                    explored[map.index(pos)] = true;
                }
            }
        }
    }

    /// Briefly pauses all roaming monsters (for example, right after returning from a battle)
    /// so the player isn't ambushed on the very first frame back on the map.
    pub fn pause_roamers(&mut self, grace_ms: u32) {
        for roamer in &mut self.roamers {
            roamer.cooldown_ms = roamer.cooldown_ms.max(grace_ms);
        }
    }

    /// Calms and pauses nearby roamers after fleeing a battle so the hero has room to reposition.
    pub fn calm_roamers(&mut self, grace_ms: u32) {
        for roamer in &mut self.roamers {
            roamer.mood = RoamerMood::Idle;
            roamer.last_seen = None;
            roamer.cooldown_ms = roamer.cooldown_ms.max(grace_ms);
        }
    }

    /// Advances autonomous monster roaming and respawning by `elapsed_ms` milliseconds.
    /// Each monster moves on its own speed-based cadence, reacts with a brief `!` pause when
    /// spotting the hero, routes around obstacles (with species quirks like wide-sight wolves,
    /// phasing wraiths, and skittish outmatched goblins), and investigates the hero's last seen
    /// spot (`?`) if they slip out of sight. Returns an ambush encounter if a monster catches the hero.
    pub fn tick_roamers(&mut self, elapsed_ms: u32, hero_level: u32, sprinting: bool, rng: &mut impl Rng) -> Option<Event> {
        if self.zone.population() == 0 || elapsed_ms == 0 {
            return None;
        }
        if self.roamers.len() < self.zone.population() {
            self.respawn_ms = self.respawn_ms.saturating_add(elapsed_ms);
            if self.respawn_ms >= RESPAWN_INTERVAL_MS {
                self.respawn_ms = 0;
                self.spawn(rng);
            }
        } else {
            self.respawn_ms = 0;
        }

        // Roads, bridges, boardwalks and towns are safe: monsters break off pursuit if the hero retreats there.
        let hero_in_wilds = self.map().tile(self.hero).wild();
        let noise = if sprinting { SPRINT_NOISE_RANGE } else { 0 };
        let zone_danger = self.zone.danger();

        for i in 0..self.roamers.len() {
            let pos = self.roamers[i].pos;
            let dist = pos.distance(self.hero);
            let aggro = self.roamers[i].aggro_range() + noise;
            let lose_range = self.roamers[i].lose_interest_range() + noise;
            let skittish = self.roamers[i].monster.has(Quirk::Thief) && hero_level >= zone_danger + 4;
            let ethereal = self.roamers[i].monster.has(Quirk::Ethereal);

            if !hero_in_wilds {
                self.roamers[i].mood = RoamerMood::Idle;
                self.roamers[i].last_seen = None;
            } else if skittish {
                if dist <= aggro {
                    self.roamers[i].mood = RoamerMood::Fleeing;
                    self.roamers[i].last_seen = None;
                } else if self.roamers[i].mood == RoamerMood::Fleeing && dist > lose_range {
                    self.roamers[i].mood = RoamerMood::Idle;
                }
            } else {
                match self.roamers[i].mood {
                    RoamerMood::Idle | RoamerMood::Searching | RoamerMood::Fleeing if dist <= aggro => {
                        // First time spotting the hero: flash bright `!` and hesitate briefly before charging.
                        self.roamers[i].mood = RoamerMood::Spotted;
                        self.roamers[i].last_seen = Some(self.hero);
                        self.roamers[i].cooldown_ms = ALERT_PAUSE_MS;
                        continue;
                    }
                    RoamerMood::Spotted | RoamerMood::Chasing => {
                        if dist <= lose_range {
                            self.roamers[i].last_seen = Some(self.hero);
                        } else if self.roamers[i].last_seen.is_some() {
                            // Hero slipped out of sight: investigate their last known position (`?`).
                            self.roamers[i].mood = RoamerMood::Searching;
                        } else {
                            self.roamers[i].mood = RoamerMood::Idle;
                        }
                    }
                    _ => {}
                }
            }

            if self.roamers[i].cooldown_ms > elapsed_ms {
                self.roamers[i].cooldown_ms -= elapsed_ms;
                continue;
            }

            if self.roamers[i].mood == RoamerMood::Spotted {
                self.roamers[i].mood = RoamerMood::Chasing;
            }

            let speed = self.roamers[i].monster.speed;
            let mood = self.roamers[i].mood;

            let next = match mood {
                RoamerMood::Chasing if hero_in_wilds => {
                    self.roamers[i].cooldown_ms = chase_interval_ms(speed);
                    self.chase_step(pos, self.hero, true, ethereal)
                }
                RoamerMood::Searching => {
                    self.roamers[i].cooldown_ms = chase_interval_ms(speed) + 80;
                    match self.roamers[i].last_seen {
                        Some(target) if target != pos => {
                            let step = self.chase_step(pos, target, false, ethereal);
                            if step.is_none() || step == Some(target) {
                                self.roamers[i].last_seen = None;
                                if step.is_none() {
                                    self.roamers[i].mood = RoamerMood::Idle;
                                }
                            }
                            step
                        }
                        _ => {
                            self.roamers[i].last_seen = None;
                            self.roamers[i].mood = RoamerMood::Idle;
                            None
                        }
                    }
                }
                RoamerMood::Fleeing => {
                    self.roamers[i].cooldown_ms = chase_interval_ms(speed);
                    self.flee_step(pos, rng)
                }
                _ if self.roamers[i].monster.has(Quirk::Blink) && rng.random_bool(BLINK_CHANCE) => {
                    // Wisps don't walk: they wink out and reappear a little way off.
                    self.roamers[i].cooldown_ms = wander_interval_ms(speed, rng);
                    let options: Vec<Pos> = self
                        .map()
                        .positions()
                        .filter(|&to| to.distance(pos) <= BLINK_RANGE && to != pos && to != self.hero && self.can_roamer_enter(to))
                        .collect();
                    (!options.is_empty()).then(|| options[rng.random_range(0..options.len())])
                }
                _ => {
                    self.roamers[i].cooldown_ms = wander_interval_ms(speed, rng);
                    if rng.random_bool(WANDER_CHANCE) {
                        let options: Vec<Pos> =
                            Dir::ALL.map(|d| pos.step(d)).into_iter().filter(|&to| to != self.hero && self.can_roamer_enter(to)).collect();
                        (!options.is_empty()).then(|| options[rng.random_range(0..options.len())])
                    } else {
                        None
                    }
                }
            };

            match next {
                Some(to) if to == self.hero => {
                    let monster = self.roamers.remove(i).monster;
                    return Some(Event::Encounter { monster, ambush: true, surprised: false, boss: false });
                }
                Some(to) => {
                    if to.x < pos.x {
                        self.roamers[i].facing_left = true;
                    } else if to.x > pos.x {
                        self.roamers[i].facing_left = false;
                    }
                    self.roamers[i].pos = to;
                    if self.roamers[i].mood == RoamerMood::Searching && self.roamers[i].last_seen.is_none() {
                        self.roamers[i].mood = RoamerMood::Idle;
                    }
                }
                None => {}
            }
        }
        None
    }

    /// Whether a roaming monster may step onto `to`.
    fn can_roamer_enter(&self, to: Pos) -> bool {
        self.tile(to).wild() && self.roamer_at(to).is_none() && !self.boss_at(to) && !self.chest_at(to) && self.shrine_at(to).is_none()
    }

    /// Valid moves from `from` for a pursuing monster. Ethereal monsters (Bog Wraiths) can also
    /// phase straight across a single impassable obstacle (like a tree or pond) onto wild ground.
    fn pursue_neighbors(&self, from: Pos, target: Pos, allow_hero: bool, ethereal: bool) -> Vec<Pos> {
        let mut out = Vec::with_capacity(8);
        for dir in Dir::ALL {
            let step = from.step(dir);
            if (allow_hero && step == self.hero) || self.can_roamer_enter(step) {
                out.push(step);
            } else if ethereal && self.map().contains(step) && !self.tile(step).walkable() {
                // Phase through a 1-tile obstacle (tree, water, rock) onto wild ground beyond it.
                let beyond = step.step(dir);
                if (allow_hero && beyond == self.hero)
                    || (beyond == target && self.can_roamer_enter(beyond))
                    || self.can_roamer_enter(beyond)
                {
                    out.push(beyond);
                }
            }
        }
        out
    }

    /// Picks the best next tile for a pursuing monster at `from` to reach `target`, using a
    /// bounded breadth-first search so monsters route cleanly around trees, ponds and walls.
    fn chase_step(&self, from: Pos, target: Pos, allow_hero: bool, ethereal: bool) -> Option<Pos> {
        if allow_hero && target == self.hero && from.distance(self.hero) == 1 {
            return Some(self.hero);
        }
        let mut first_step: HashMap<Pos, Pos> = HashMap::new();
        let mut queue = VecDeque::new();
        for step in self.pursue_neighbors(from, target, allow_hero, ethereal) {
            if step == target {
                return Some(step);
            }
            if first_step.insert(step, step).is_none() {
                queue.push_back(step);
            }
        }
        let mut visited = queue.len();
        while let Some(curr) = queue.pop_front() {
            let origin_step = first_step[&curr];
            for next in self.pursue_neighbors(curr, target, allow_hero, ethereal) {
                if next == target {
                    return Some(origin_step);
                }
                if visited < CHASE_SEARCH_LIMIT && !first_step.contains_key(&next) {
                    first_step.insert(next, origin_step);
                    queue.push_back(next);
                    visited += 1;
                }
            }
        }
        // Fallback if blocked or out of search budget: take whichever valid step gets closest.
        self.pursue_neighbors(from, target, allow_hero, ethereal)
            .into_iter()
            .filter(|&to| to.distance(target) < from.distance(target))
            .min_by_key(|to| to.distance(target))
    }

    /// Picks an open wild neighbor that moves a fleeing monster farther away from the hero.
    fn flee_step(&self, from: Pos, rng: &mut impl Rng) -> Option<Pos> {
        let current = from.distance(self.hero);
        let candidates: Vec<Pos> =
            Dir::ALL.map(|d| from.step(d)).into_iter().filter(|&to| to != self.hero && self.can_roamer_enter(to)).collect();
        let best_dist = candidates.iter().map(|&to| to.distance(self.hero)).max()?;
        if best_dist < current {
            return None;
        }
        let best: Vec<Pos> = candidates.into_iter().filter(|&to| to.distance(self.hero) == best_dist).collect();
        Some(best[rng.random_range(0..best.len())])
    }

    /// Fills the hero's zone with its monsters.
    fn populate(&mut self, rng: &mut impl Rng) {
        for _ in 0..self.zone.population() {
            self.spawn(rng);
        }
    }

    /// Adds a monster somewhere wild in the hero's zone, out of their sight. Does nothing if
    /// there's no room.
    fn spawn(&mut self, rng: &mut impl Rng) {
        let zone = self.zone;
        let spots: Vec<Pos> = self
            .map()
            .positions()
            .filter(|&pos| self.tile(pos).wild())
            .filter(|&pos| {
                pos.distance(self.hero) >= SPAWN_DISTANCE
                    && self.roamer_at(pos).is_none()
                    && !self.boss_at(pos)
                    && !self.chest_at(pos)
                    && self.shrine_at(pos).is_none()
            })
            .collect();
        if spots.is_empty() || zone.monsters().is_empty() {
            return;
        }
        let pos = spots[rng.random_range(0..spots.len())];
        let missing_guardian = zone.guardian().filter(|&name| !self.roamers.iter().any(|m| m.monster.name == name));
        let has_elite = self.roamers.iter().any(|m| m.monster.elite);
        let monster = match missing_guardian {
            Some(name) => Monster::spawn(&[name], zone.danger(), rng),
            None if !has_elite && rng.random_bool(ELITE_CHANCE) => Monster::spawn_elite(zone.monsters(), zone.danger(), rng),
            None => Monster::spawn(zone.monsters(), zone.danger(), rng),
        };
        let id = self.next_roamer_id;
        self.next_roamer_id += 1;
        let max_delay = wander_interval_ms(monster.speed, rng).max(250);
        let cooldown_ms = rng.random_range(250..=max_delay);
        let facing_left = rng.random_bool(0.5);
        self.roamers.push(Roamer { id, pos, monster, mood: RoamerMood::Idle, facing_left, last_seen: None, cooldown_ms });
    }

    fn roamer_at(&self, pos: Pos) -> Option<usize> {
        self.roamers.iter().position(|m| m.pos == pos)
    }

    fn npc_at(&self, pos: Pos) -> bool {
        self.npcs.iter().any(|npc| npc.zone == self.zone && npc.pos == pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet, VecDeque};

    /// Every walkable tile in `zone` you can walk to from `from`.
    fn reachable(zone: Zone, from: Pos) -> HashSet<Pos> {
        let map = zone.map();
        let mut seen = HashSet::from([from]);
        let mut queue = VecDeque::from([from]);
        while let Some(pos) = queue.pop_front() {
            for dir in Dir::ALL {
                let next = pos.step(dir);
                if map.tile(next).walkable() && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        seen
    }

    #[test]
    fn every_zone_is_at_least_a_screen_big() {
        for zone in Zone::ALL {
            let map = zone.map();
            assert!(map.width >= VIEW_COLS && map.height >= VIEW_ROWS, "{} is too small", zone.name());
        }
    }

    #[test]
    fn every_open_tile_can_be_reached_from_the_waystone() {
        for zone in Zone::ALL {
            let (arrival, _) = zone.waystone_arrival();
            let seen = reachable(zone, arrival);
            let map = zone.map();
            for pos in map.positions().filter(|&p| map.tile(p).walkable()) {
                assert!(seen.contains(&pos), "can't reach {pos:?} in {}", zone.name());
            }
        }
    }

    #[test]
    fn exits_sit_on_roads_at_the_edge_and_lead_both_ways() {
        for zone in Zone::ALL {
            let map = zone.map();
            for exit in zone.exits() {
                let from = exit.from;
                assert!(map.tile(from).walkable() && !map.tile(from).wild(), "{} exit {from:?} isn't on safe ground", zone.name());
                assert!(Dir::ALL.iter().any(|&d| !map.contains(from.step(d))), "{} exit {from:?} isn't on the edge", zone.name());
                let back = exit
                    .to
                    .exits()
                    .iter()
                    .find(|e| e.to == zone)
                    .unwrap_or_else(|| panic!("no way back from {} to {}", exit.to.name(), zone.name()));
                assert_eq!((back.from, back.arrive), (exit.arrive, exit.from), "{} <-> {}", zone.name(), exit.to.name());
            }
        }
    }

    #[test]
    fn every_road_off_the_map_is_an_exit() {
        for zone in Zone::ALL {
            let map = zone.map();
            for pos in map.positions().filter(|&p| map.tile(p).walkable()) {
                let on_edge = Dir::ALL.iter().any(|&d| !map.contains(pos.step(d)));
                if on_edge {
                    assert!(zone.exits().iter().any(|e| e.from == pos), "{} has a dead end off the map at {pos:?}", zone.name());
                }
            }
        }
    }

    #[test]
    fn zones_dont_overlap_on_the_world_map() {
        let mut taken = HashSet::new();
        for zone in Zone::ALL {
            let origin = zone.origin();
            for pos in zone.map().positions() {
                assert!(taken.insert((origin.x + pos.x, origin.y + pos.y)), "{} overlaps another zone", zone.name());
            }
        }
    }

    #[test]
    fn every_zone_starts_with_its_monsters_out_of_sight() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        assert!(world.roamers.is_empty(), "Bramblewick should be safe");
        for zone in Zone::ALL.into_iter().filter(|&z| z.population() > 0) {
            let (pos, _) = zone.waystone_arrival();
            world.enter(zone, pos, &mut rng);
            assert_eq!(world.roamers.len(), zone.population(), "{}", zone.name());
            assert!(world.roamers.iter().all(|m| m.pos.distance(world.hero) >= SPAWN_DISTANCE));
        }
    }

    /// Builds a roamer with `id` at `pos` for tests.
    fn test_roamer(id: u64, pos: Pos, monster: Monster) -> Roamer {
        Roamer { id, pos, monster, mood: RoamerMood::Idle, facing_left: false, last_seen: None, cooldown_ms: 0 }
    }

    /// The hero standing on `hero` in Greenhollow, with one goblin at `monster`.
    fn world_with_one_monster(hero: Pos, monster: Pos) -> World {
        let mut world = World::new(&mut rand::rng());
        let goblin = Monster::spawn(&["Goblin"], 0, &mut rand::rng());
        assert!(Zone::Greenhollow.map().tile(monster).wild(), "monster spot is wild");
        world.zone = Zone::Greenhollow;
        world.hero = hero;
        world.roamers = vec![test_roamer(1, monster, goblin)];
        world.steps = 1;
        world
    }

    #[test]
    fn walking_into_a_monster_starts_a_fight() {
        let mut world = world_with_one_monster(Pos { x: 5, y: 3 }, Pos { x: 6, y: 3 });
        assert!(matches!(world.step(Dir::Right, &mut rand::rng()), Event::Encounter { ambush: false, surprised: true, .. }));
        assert!(world.roamers.is_empty());
        assert_eq!(world.hero, Pos { x: 5, y: 3 });
    }

    #[test]
    fn nearby_monsters_alert_then_chase_and_ambush_on_their_own() {
        let mut rng = rand::rng();
        // Open meadow: the hero steps right, next to the goblin, without moving again.
        let mut world = world_with_one_monster(Pos { x: 3, y: 3 }, Pos { x: 5, y: 3 });
        assert!(matches!(world.step(Dir::Right, &mut rng), Event::Moved));
        assert_eq!(world.hero, Pos { x: 4, y: 3 });
        // First tick spots the hero and briefly telegraphs `!` before charging.
        assert!(world.tick_roamers(50, 1, false, &mut rng).is_none());
        assert_eq!(world.roamers[0].mood, RoamerMood::Spotted);
        assert!(world.roamers[0].alerted());
        assert_eq!(world.roamers[0].pos, Pos { x: 5, y: 3 });
        // Once the alert pause elapses, the goblin lunges in and ambushes the hero on its own.
        assert!(matches!(
            world.tick_roamers(ALERT_PAUSE_MS, 1, false, &mut rng),
            Some(Event::Encounter { ambush: true, surprised: false, .. })
        ));
    }

    #[test]
    fn monsters_roam_autonomously_without_hero_input() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::Greenhollow, Zone::Greenhollow.waystone_arrival().0, &mut rng);
        let before: Vec<Pos> = world.roamers.iter().map(|r| r.pos).collect();
        for _ in 0..40 {
            world.tick_roamers(100, 1, false, &mut rng);
        }
        let after: Vec<Pos> = world.roamers.iter().map(|r| r.pos).collect();
        assert_ne!(before, after, "monsters should wander on their own over time");
    }

    #[test]
    fn fast_monsters_chase_quicker_than_slow_ones() {
        let mut rng = rand::rng();
        let wolf = Monster::spawn(&["Dire Wolf"], 0, &mut rng);
        let troll = Monster::spawn(&["Cave Troll"], 0, &mut rng);
        assert!(chase_interval_ms(wolf.speed) < chase_interval_ms(troll.speed));
    }

    #[test]
    fn stepping_onto_a_road_shakes_off_pursuing_monsters() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::Greenhollow, Pos { x: 10, y: 5 }, &mut rng);
        // (10, 5) is road; (9, 5) is wild meadow right beside it.
        assert!(!world.tile(Pos { x: 10, y: 5 }).wild());
        assert!(world.tile(Pos { x: 9, y: 5 }).wild());
        let goblin = Monster::spawn(&["Goblin"], 0, &mut rng);
        world.roamers = vec![Roamer {
            id: 1,
            pos: Pos { x: 9, y: 5 },
            monster: goblin,
            mood: RoamerMood::Chasing,
            facing_left: false,
            last_seen: Some(Pos { x: 9, y: 5 }),
            cooldown_ms: 0,
        }];
        // Standing on the road, monsters lose interest and never ambush you.
        for _ in 0..20 {
            assert!(world.tick_roamers(200, 1, false, &mut rng).is_none());
            assert_eq!(world.roamers[0].mood, RoamerMood::Idle);
        }
    }

    #[test]
    fn chasing_monsters_search_last_seen_spot_when_hero_pulls_away() {
        let mut rng = rand::rng();
        let mut world = world_with_one_monster(Pos { x: 3, y: 3 }, Pos { x: 6, y: 3 });
        // Spot the hero at (3, 3).
        world.tick_roamers(50, 1, false, &mut rng);
        assert_eq!(world.roamers[0].mood, RoamerMood::Spotted);
        // Hero slips far away on wild ground beyond lose_interest_range.
        world.hero = Pos { x: 18, y: 3 };
        assert!(world.tile(world.hero).wild());
        world.tick_roamers(50, 1, false, &mut rng);
        assert_eq!(world.roamers[0].mood, RoamerMood::Searching);
    }

    #[test]
    fn outmatched_goblins_flee_from_a_strong_hero() {
        let mut rng = rand::rng();
        let mut world = world_with_one_monster(Pos { x: 5, y: 3 }, Pos { x: 7, y: 3 });
        let before = world.roamers[0].pos.distance(world.hero);
        // Level 6 hero in danger-0 Greenhollow scares the goblin off.
        world.tick_roamers(50, 6, false, &mut rng);
        assert_eq!(world.roamers[0].mood, RoamerMood::Fleeing);
        assert!(world.roamers[0].pos.distance(world.hero) >= before);
    }

    #[test]
    fn dire_wolves_have_wider_aggro_and_sprinting_carries_farther() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.zone = Zone::Greenhollow;
        world.hero = Pos { x: 2, y: 3 };
        let wolf = Monster::spawn(&["Dire Wolf"], 0, &mut rng);
        let goblin = Monster::spawn(&["Goblin"], 0, &mut rng);
        // 5 tiles away: wolf spots a walking hero (range 6), goblin does not (range 4).
        world.roamers = vec![test_roamer(1, Pos { x: 7, y: 3 }, wolf), test_roamer(2, Pos { x: 7, y: 4 }, goblin)];
        world.tick_roamers(50, 1, false, &mut rng);
        assert_eq!(world.roamers[0].mood, RoamerMood::Spotted);
        assert_eq!(world.roamers[1].mood, RoamerMood::Idle);
        // Sprinting adds +1 noise range, so a goblin at distance 5 hears you!
        world.roamers[1].pos = Pos { x: 7, y: 3 };
        world.roamers[0].pos = Pos { x: 18, y: 15 };
        world.tick_roamers(50, 1, true, &mut rng);
        assert_eq!(world.roamers[1].mood, RoamerMood::Spotted);
    }

    #[test]
    fn missing_monsters_respawn_over_time() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::Greenhollow, Zone::Greenhollow.waystone_arrival().0, &mut rng);
        world.roamers.pop();
        let reduced = world.roamers.len();
        world.tick_roamers(RESPAWN_INTERVAL_MS, 1, false, &mut rng);
        assert_eq!(world.roamers.len(), reduced + 1);
    }

    fn has_a_troll(world: &World) -> bool {
        world.roamers.iter().any(|m| m.monster.name == "Cave Troll")
    }

    #[test]
    fn a_cave_troll_always_lives_in_the_caverns() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        for _ in 0..50 {
            world.enter(Zone::TrollCaverns, Pos { x: 12, y: 15 }, &mut rng);
            assert!(has_a_troll(&world));
        }
    }

    #[test]
    fn a_slain_cave_troll_comes_back() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::TrollCaverns, Pos { x: 12, y: 15 }, &mut rng);
        world.roamers.retain(|m| m.monster.name != "Cave Troll");
        world.spawn(&mut rng);
        assert!(has_a_troll(&world));
    }

    #[test]
    fn monsters_never_leave_the_wilds() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        for zone in [Zone::Greenhollow, Zone::Darkwood, Zone::SunkenRuins, Zone::TrollCaverns] {
            world.enter(zone, zone.waystone_arrival().0, &mut rng);
            for _ in 0..200 {
                world.tick_roamers(1000, 1, false, &mut rng);
                assert!(world.roamers.iter().all(|m| world.tile(m.pos).wild()), "{}", zone.name());
            }
        }
    }

    #[test]
    fn roads_and_the_village_are_safe() {
        let world = World::new(&mut rand::rng());
        assert_eq!(world.wilds(), None);
        let village = Zone::Bramblewick.map();
        assert!(village.positions().filter(|&p| village.tile(p).in_village()).all(|p| !village.tile(p).wild()));
        assert!(!Tile::Road.wild() && !Tile::Bridge.wild());
        assert_eq!(Zone::Bramblewick.population(), 0);
    }

    #[test]
    fn walking_off_a_road_at_the_edge_leads_to_the_next_zone() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.hero = Pos { x: 25, y: 9 };
        assert!(matches!(world.step(Dir::Right, &mut rng), Event::Arrived(Zone::Darkwood)));
        assert_eq!((world.zone, world.hero), (Zone::Darkwood, Pos { x: 0, y: 9 }));
        assert!(!world.roamers.is_empty());
        assert!(matches!(world.step(Dir::Left, &mut rng), Event::Arrived(Zone::Bramblewick)));
        assert_eq!(world.hero, Pos { x: 25, y: 9 });
        assert!(world.roamers.is_empty());
    }

    #[test]
    fn walking_around_explores_what_comes_into_view() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        let village = Zone::Bramblewick.map();
        let seen = |world: &World, pos| world.explored(Zone::Bramblewick)[village.index(pos)];
        assert!(seen(&world, world.hero));
        assert!(!world.explored(Zone::Darkwood).contains(&true));
        let far_corner = Pos { x: 2, y: 17 };
        assert!(!seen(&world, far_corner), "the bottom-left corner starts off screen");
        world.hero = Pos { x: 10, y: 16 };
        world.step(Dir::Up, &mut rng);
        world.step(Dir::Down, &mut rng);
        assert!(seen(&world, far_corner));
    }

    #[test]
    fn a_bigger_screen_explores_more() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        let explored = |world: &World| world.explored(Zone::Bramblewick).iter().filter(|&&seen| seen).count();
        let before = explored(&world);
        world.set_view((VIEW_COLS as f32 + 4.5, VIEW_ROWS as f32 + 3.0));
        assert!(explored(&world) > before);
        // A screen bigger than the whole village shows all of it.
        world.set_view((100.0, 100.0));
        assert_eq!(explored(&world), Zone::Bramblewick.map().tiles.len());
    }

    #[test]
    fn waystones_light_up_and_carry_you_between_each_other() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        let (pos, facing) = Zone::Bramblewick.waystone_arrival();
        world.hero = pos;
        world.facing = facing;
        assert!(!world.travel(Zone::Darkwood, &mut rng), "Darkwood's waystone isn't lit yet");
        assert!(matches!(world.interact(), Event::Waystone { newly_lit: true }));
        assert!(matches!(world.interact(), Event::Waystone { newly_lit: false }));

        // Walk to Darkwood and light its stone.
        world.enter(Zone::Darkwood, Pos { x: 0, y: 9 }, &mut rng);
        let (pos, facing) = Zone::Darkwood.waystone_arrival();
        world.hero = pos;
        world.facing = facing;
        world.roamers.clear();
        world.interact();
        assert_eq!(world.lit_waystones(), vec![Zone::Bramblewick, Zone::Darkwood]);

        assert!(world.travel(Zone::Bramblewick, &mut rng));
        assert_eq!((world.zone, world.hero), (Zone::Bramblewick, Zone::Bramblewick.waystone_arrival().0));
        assert!(world.at_waystone());

        // Away from a waystone, there's no travelling.
        world.facing = Dir::Down;
        assert!(!world.travel(Zone::Darkwood, &mut rng));
    }

    #[test]
    fn wading_into_bog_marks_the_hero_as_mired() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::FenmireMarsh, Pos { x: 0, y: 10 }, &mut rng);
        world.roamers.clear();
        assert_eq!((world.tile(Pos { x: 4, y: 4 }), world.tile(Pos { x: 5, y: 4 })), (Tile::Bog, Tile::Bog));
        world.hero = Pos { x: 4, y: 4 };
        assert!(world.mired());
        assert!(matches!(world.step(Dir::Right, &mut rng), Event::Moved));
        assert!(world.mired());

        assert_eq!(world.tile(Pos { x: 3, y: 3 }), Tile::Marsh);
        world.hero = Pos { x: 3, y: 3 };
        assert!(!world.mired());
    }

    /// The hero alone in the Frostspine, standing at `at`.
    fn alone_in_the_frostspine(at: Pos) -> World {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::FrostspinePeaks, Pos { x: 17, y: 17 }, &mut rng);
        world.roamers.clear();
        world.hero = at;
        world
    }

    #[test]
    fn stepping_onto_ice_slides_you_to_the_far_shore() {
        // The lake in rows 9 to 11 runs from x = 19 to x = 24, with snow on both sides.
        let mut world = alone_in_the_frostspine(Pos { x: 18, y: 11 });
        assert_eq!(world.tile(Pos { x: 19, y: 11 }), Tile::Ice);
        assert!(matches!(world.step(Dir::Right, &mut rand::rng()), Event::Moved));
        assert_eq!(world.hero, Pos { x: 25, y: 11 });
    }

    #[test]
    fn sliding_stops_against_rocks_on_the_ice() {
        // A crag stands at (8, 10) in the middle of the western lake.
        let mut world = alone_in_the_frostspine(Pos { x: 2, y: 10 });
        world.step(Dir::Right, &mut rand::rng());
        assert_eq!(world.hero, Pos { x: 7, y: 10 });
        assert_eq!(world.tile(world.hero), Tile::Ice);
    }

    #[test]
    fn sliding_into_a_monster_starts_a_fight() {
        let mut rng = rand::rng();
        let mut world = alone_in_the_frostspine(Pos { x: 18, y: 11 });
        let yeti = Monster::spawn(&["Yeti"], 0, &mut rng);
        world.roamers = vec![test_roamer(1, Pos { x: 23, y: 11 }, yeti)];
        assert!(matches!(world.step(Dir::Right, &mut rng), Event::Encounter { ambush: false, .. }));
        assert_eq!(world.hero, Pos { x: 22, y: 11 });
    }

    #[test]
    fn no_patch_of_ice_can_trap_you() {
        // Where one step (sliding included) takes you, ignoring monsters.
        fn slide(map: &ZoneMap, from: Pos, dir: Dir) -> Option<Pos> {
            let mut pos = from.step(dir);
            if !map.tile(pos).walkable() {
                return None;
            }
            while map.tile(pos) == Tile::Ice && map.tile(pos.step(dir)).walkable() {
                pos = pos.step(dir);
            }
            // Low gravity carries the hero a second tile across starstone.
            if map.tile(pos) == Tile::Starstone && map.tile(pos.step(dir)).walkable() {
                pos = pos.step(dir);
            }
            Some(pos)
        }
        for zone in Zone::ALL {
            let map = zone.map();
            let (home, _) = zone.waystone_arrival();
            // Every spot you can get to from the waystone, and the moves back the other way.
            let mut reached = HashSet::from([home]);
            let mut came_from: HashMap<Pos, Vec<Pos>> = HashMap::new();
            let mut queue = VecDeque::from([home]);
            while let Some(pos) = queue.pop_front() {
                for next in Dir::ALL.iter().filter_map(|&dir| slide(map, pos, dir)) {
                    came_from.entry(next).or_default().push(pos);
                    if reached.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
            // Every spot from which you can get back to the waystone.
            let mut can_return = HashSet::from([home]);
            let mut queue = VecDeque::from([home]);
            while let Some(pos) = queue.pop_front() {
                for &prev in came_from.get(&pos).into_iter().flatten() {
                    if can_return.insert(prev) {
                        queue.push_back(prev);
                    }
                }
            }
            for pos in &reached {
                assert!(can_return.contains(pos), "stuck at {pos:?} in {}", zone.name());
            }
        }
    }

    #[test]
    fn ash_scorches_but_the_cinder_road_is_cool() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::AshenWastes, Pos { x: 26, y: 0 }, &mut rng);
        assert!(!world.scorching());
        world.roamers.clear();
        world.hero = Pos { x: 27, y: 6 };
        assert_eq!(world.tile(world.hero), Tile::Ash);
        assert!(world.scorching());
        assert!(!Tile::Lava.walkable());
    }

    #[test]
    fn waystone_arrivals_are_safe() {
        for zone in Zone::ALL {
            let (pos, facing) = zone.waystone_arrival();
            let tile = zone.map().tile(pos);
            assert!(tile.walkable() && !tile.wild(), "{} arrival is on {tile:?}", zone.name());
            assert_eq!(pos.step(facing), zone.waystone());
        }
    }

    #[test]
    fn villagers_stand_on_open_safe_ground_in_a_town() {
        let world = World::new(&mut rand::rng());
        for npc in &world.npcs {
            let tile = npc.zone.map().tile(npc.pos);
            assert!(tile.walkable() && !tile.wild(), "{} is on {tile:?}", npc.villager.name());
            assert_eq!(npc.zone.population(), 0, "{} lives somewhere monsters roam", npc.villager.name());
        }
    }

    #[test]
    fn villagers_never_block_the_way() {
        // With every villager standing where they stand, you can still get everywhere in their town.
        let world = World::new(&mut rand::rng());
        for zone in Zone::ALL.into_iter().filter(|zone| zone.population() == 0) {
            let map = zone.map();
            let blocked: HashSet<Pos> = world.npcs.iter().filter(|npc| npc.zone == zone).map(|npc| npc.pos).collect();
            let (start, _) = zone.waystone_arrival();
            let mut seen = HashSet::from([start]);
            let mut queue = VecDeque::from([start]);
            while let Some(pos) = queue.pop_front() {
                for next in Dir::ALL.map(|dir| pos.step(dir)) {
                    if map.tile(next).walkable() && !blocked.contains(&next) && seen.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
            for pos in map.positions().filter(|p| map.tile(*p).walkable() && !blocked.contains(p)) {
                assert!(seen.contains(&pos), "villagers cut off {pos:?} in {}", zone.name());
            }
        }
    }

    #[test]
    fn quillhaven_is_a_safe_town_east_of_the_frostspine() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::FrostspinePeaks, Pos { x: 33, y: 12 }, &mut rng);
        world.roamers.clear();
        assert!(matches!(world.step(Dir::Right, &mut rng), Event::Arrived(Zone::Quillhaven)));
        assert!(world.roamers.is_empty());
        assert_eq!(world.wilds(), None);

        let town = Zone::Quillhaven.map();
        let shop = town.find(Tile::ShopDoor).expect("Quillhaven has a shop");
        assert!(town.find(Tile::InnDoor).is_some(), "Quillhaven has an inn");
        world.hero = shop.step(Dir::Down);
        assert!(matches!(world.step(Dir::Up, &mut rng), Event::Enter(Building::Shop)));
        assert_ne!(Building::Shop.name(Zone::Quillhaven), Building::Shop.name(Zone::Bramblewick));

        let forge = town.find(Tile::ForgeDoor).expect("Quillhaven has a forge");
        world.hero = forge.step(Dir::Down);
        assert!(matches!(world.step(Dir::Up, &mut rng), Event::Enter(Building::Forge)));
    }

    #[test]
    fn the_tide_floods_the_flats_and_then_drains_them() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::SaltglassCoast, Pos { x: 10, y: 0 }, &mut rng);
        world.roamers.clear();
        assert!(world.tidal());
        // The sandbar at (6, 14) is ringed by tide flats; (5, 14) is one of them.
        let (flats, sandbar) = (Pos { x: 5, y: 14 }, Pos { x: 6, y: 14 });
        assert_eq!(world.map().tile(flats), Tile::Shallows);

        world.steps = 0;
        assert!(!world.high_tide());
        assert_eq!(world.tile(flats), Tile::Shallows);
        assert_eq!(world.tide_turns_in(), TIDE_CYCLE - HIGH_TIDE_STEPS);

        world.steps = TIDE_CYCLE - HIGH_TIDE_STEPS;
        assert!(world.high_tide());
        assert_eq!(world.tile(flats), Tile::Water);
        assert_eq!(world.tide_turns_in(), HIGH_TIDE_STEPS);
        // Stranded on the sandbar: the way back across the flats is flooded.
        world.hero = sandbar;
        assert!(matches!(world.step(Dir::Left, &mut rng), Event::Blocked));
        assert_eq!(world.hero, sandbar);

        // Wait out the tide: once it's out, the flats can be crossed again.
        world.steps = TIDE_CYCLE - 1;
        world.step(Dir::Down, &mut rng);
        world.hero = sandbar;
        assert!(!world.high_tide());
        assert!(matches!(world.step(Dir::Left, &mut rng), Event::Moved));
        assert_eq!(world.hero, flats);
    }

    #[test]
    fn monsters_never_wade_into_a_flooded_flat() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::SaltglassCoast, Pos { x: 10, y: 0 }, &mut rng);
        world.hero = Pos { x: 10, y: 1 };
        // A crab on the beach right next to the flats, as the tide comes in.
        let crab = Monster::spawn(&["Reefclaw"], 0, &mut rng);
        world.roamers.push(test_roamer(99, Pos { x: 4, y: 9 }, crab));
        assert_eq!(world.map().tile(Pos { x: 5, y: 9 }), Tile::Shallows);
        world.steps = TIDE_CYCLE - HIGH_TIDE_STEPS;
        assert!(world.high_tide());
        // Monsters already out on the flats when the tide came in can stay there, but none wade in.
        let stranded: Vec<Pos> = world.roamers.iter().map(|r| r.pos).filter(|&pos| world.tile(pos) == Tile::Water).collect();
        for _ in 0..300 {
            world.tick_roamers(1000, 1, false, &mut rng);
            for roamer in &world.roamers {
                if world.tile(roamer.pos) == Tile::Water {
                    assert!(stranded.contains(&roamer.pos), "a monster waded into the flooded flats at {:?}", roamer.pos);
                }
            }
        }
    }

    #[test]
    fn saltmarrow_is_a_safe_town_east_along_the_coast() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::SaltglassCoast, Pos { x: 35, y: 14 }, &mut rng);
        world.roamers.clear();
        assert!(matches!(world.step(Dir::Right, &mut rng), Event::Arrived(Zone::Saltmarrow)));
        assert!(world.roamers.is_empty());
        assert_eq!(world.wilds(), None);

        let town = Zone::Saltmarrow.map();
        let inn = town.find(Tile::InnDoor).expect("Saltmarrow has an inn");
        assert!(town.find(Tile::ShopDoor).is_some(), "Saltmarrow has a shop");
        world.hero = inn.step(Dir::Down);
        assert!(matches!(world.step(Dir::Up, &mut rng), Event::Enter(Building::Inn)));
        assert_ne!(Building::Inn.name(Zone::Saltmarrow), Building::Inn.name(Zone::Bramblewick));
    }

    /// The hero alone in the dunes, standing at `at`.
    fn alone_in_the_dunes(at: Pos) -> World {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::SunscorchDunes, Pos { x: 12, y: 0 }, &mut rng);
        world.roamers.clear();
        world.hero = at;
        world
    }

    #[test]
    fn quicksand_drags_you_toward_the_middle_every_other_step() {
        // The pit centered on (8, 10) is a diamond: (6, 10) is its western tip.
        let mut world = alone_in_the_dunes(Pos { x: 5, y: 10 });
        let mut rng = rand::rng();
        world.step(Dir::Right, &mut rng);
        assert_eq!(world.hero, Pos { x: 6, y: 10 }, "the first step in isn't dragged");
        world.step(Dir::Up, &mut rng);
        // Stepped to (6, 9)... which isn't quicksand, so no drag.
        assert_eq!(world.hero, Pos { x: 6, y: 9 });
        assert!(!world.in_quicksand());

        // Walking in along the middle row: step, then step-and-drag.
        let mut world = alone_in_the_dunes(Pos { x: 5, y: 10 });
        world.step(Dir::Right, &mut rng);
        world.step(Dir::Right, &mut rng);
        assert_eq!(world.hero, Pos { x: 8, y: 10 }, "the second step is dragged a tile further in");
    }

    #[test]
    fn you_can_always_struggle_out_of_quicksand() {
        let map = Zone::SunscorchDunes.map();
        let mut rng = rand::rng();
        for start in map.positions().filter(|&p| map.tile(p) == Tile::Quicksand) {
            for dir in Dir::ALL {
                for sinking in [false, true] {
                    let mut world = alone_in_the_dunes(start);
                    world.sinking = sinking;
                    // Keep walking the same way; the drag can slow you down but never stop you.
                    for _ in 0..20 {
                        if !world.in_quicksand() {
                            break;
                        }
                        world.step(dir, &mut rng);
                        world.roamers.clear();
                    }
                    let blocked = !map.tile(world.hero.step(dir)).walkable();
                    assert!(!world.in_quicksand() || blocked, "stuck in quicksand from {start:?} walking {dir:?}");
                }
            }
        }
    }

    #[test]
    fn mirages_vanish_up_close_and_come_back_later() {
        let mirage = Pos { x: 35, y: 4 };
        let mut rng = rand::rng();
        let mut world = alone_in_the_dunes(Pos { x: 35, y: 8 });
        assert_eq!(world.map().tile(mirage), Tile::Mirage);
        assert!(matches!(world.step(Dir::Up, &mut rng), Event::Moved));
        assert!(world.vanished().is_empty(), "still three steps away");
        world.roamers.clear();
        assert!(matches!(world.step(Dir::Up, &mut rng), Event::Mirage));
        assert_eq!(world.vanished(), &[mirage]);
        world.roamers.clear();
        // It's only sand: walk right through where it stood.
        world.step(Dir::Up, &mut rng);
        world.roamers.clear();
        world.step(Dir::Up, &mut rng);
        assert_eq!(world.hero, mirage);
        // Leave and come back, and it's shimmering there again.
        world.enter(Zone::Emberhold, Pos { x: 12, y: 17 }, &mut rng);
        world.enter(Zone::SunscorchDunes, Pos { x: 12, y: 0 }, &mut rng);
        assert!(world.vanished().is_empty());
    }

    #[test]
    fn emberhold_is_a_safe_town_between_the_wastes_and_the_dunes() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::AshenWastes, Pos { x: 33, y: 4 }, &mut rng);
        world.roamers.clear();
        assert!(matches!(world.step(Dir::Right, &mut rng), Event::Arrived(Zone::Emberhold)));
        assert!(world.roamers.is_empty());
        assert_eq!(world.wilds(), None);
        assert!(!world.scorching(), "no ash underfoot in town");

        let town = Zone::Emberhold.map();
        let shop = town.find(Tile::ShopDoor).expect("Emberhold has a shop");
        assert!(town.find(Tile::InnDoor).is_some(), "Emberhold has an inn");
        world.hero = shop.step(Dir::Down);
        assert!(matches!(world.step(Dir::Up, &mut rng), Event::Enter(Building::Shop)));

        world.hero = Pos { x: 12, y: 17 };
        assert!(matches!(world.step(Dir::Down, &mut rng), Event::Arrived(Zone::SunscorchDunes)));
    }

    #[test]
    fn burrowdeep_is_a_safe_town_west_of_the_troll_caverns() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::TrollCaverns, Pos { x: 0, y: 9 }, &mut rng);
        world.roamers.clear();
        assert!(matches!(world.step(Dir::Left, &mut rng), Event::Arrived(Zone::Burrowdeep)));
        assert!(world.roamers.is_empty());
        assert_eq!(world.wilds(), None);

        let town = Zone::Burrowdeep.map();
        for (door, building) in [
            (Tile::InnDoor, Building::Inn),
            (Tile::ShopDoor, Building::Shop),
            (Tile::ArenaDoor, Building::Arena),
            (Tile::BankDoor, Building::Bank),
        ] {
            let at = town.find(door).unwrap_or_else(|| panic!("Burrowdeep has a {building:?}"));
            world.hero = at.step(Dir::Down);
            assert!(matches!(world.step(Dir::Up, &mut rng), Event::Enter(b) if b == building));
        }
    }

    #[test]
    fn every_wild_zone_has_a_mini_boss_that_blocks_nothing() {
        for zone in Zone::ALL.into_iter().filter(|zone| zone.population() > 0) {
            let boss = zone.boss().unwrap_or_else(|| panic!("{} has no boss", zone.name()));
            let map = zone.map();
            assert!(map.tile(boss.pos).walkable() && map.tile(boss.pos).wild(), "{} boss stands on {:?}", zone.name(), map.tile(boss.pos));
            assert!(zone.monsters().contains(&boss.species) || boss.is_heart(), "{} boss is a {}", zone.name(), boss.species);
            // With the boss standing there, every other open tile can still be reached.
            let (start, _) = zone.waystone_arrival();
            let mut seen = HashSet::from([start]);
            let mut queue = VecDeque::from([start]);
            while let Some(pos) = queue.pop_front() {
                for next in Dir::ALL.map(|dir| pos.step(dir)) {
                    if map.tile(next).walkable() && next != boss.pos && seen.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
            for pos in map.positions().filter(|&p| map.tile(p).walkable() && p != boss.pos) {
                assert!(seen.contains(&pos), "{}'s boss cuts off {pos:?}", zone.name());
            }
        }
    }

    #[test]
    fn walking_into_a_boss_starts_a_boss_fight_and_it_stays_beaten() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::Greenhollow, Pos { x: 10, y: 0 }, &mut rng);
        world.roamers.clear();
        let boss = world.boss_here().expect("a boss in Greenhollow");
        world.hero = boss.pos.step(Dir::Left);
        match world.step(Dir::Right, &mut rng) {
            Event::Encounter { monster, boss: true, ambush: false, .. } => assert_eq!(monster.name, "Goblin Chieftain"),
            _ => panic!("expected a boss fight"),
        }
        assert_eq!(world.hero, boss.pos.step(Dir::Left), "the boss holds its ground");
        // Monsters never wander onto the boss's spot.
        for _ in 0..200 {
            world.spawn(&mut rng);
            world.tick_roamers(1000, 1, false, &mut rng);
            assert!(world.roamers.iter().all(|r| r.pos != boss.pos));
            world.roamers.truncate(6);
        }
        world.defeat_boss(Zone::Greenhollow);
        assert_eq!(world.boss_here(), None);
        world.roamers.clear();
        assert!(matches!(world.step(Dir::Right, &mut rng), Event::Moved | Event::Encounter { boss: false, .. }));
    }

    #[test]
    fn beating_every_mini_boss_wakes_the_crater_waystone() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        let wild: Vec<Zone> = Zone::ALL.into_iter().filter(|z| z.population() > 0 && *z != Zone::StarfallCrater).collect();
        assert_eq!(world.bosses_left(), wild.len());
        for (i, &zone) in wild.iter().enumerate() {
            let last = i == wild.len() - 1;
            assert_eq!(world.defeat_boss(zone), last, "{}", zone.name());
            assert_eq!(world.is_lit(Zone::StarfallCrater), last);
        }
        assert_eq!(world.bosses_left(), 0);
        // From any lit waystone, the crater is now a journey away.
        let (pos, facing) = Zone::Bramblewick.waystone_arrival();
        world.hero = pos;
        world.facing = facing;
        world.interact();
        assert!(world.travel(Zone::StarfallCrater, &mut rng));
        assert_eq!(world.zone, Zone::StarfallCrater);
        assert!(world.boss_here().is_some_and(|boss| boss.is_heart()));
    }

    #[test]
    fn no_road_leads_to_the_crater() {
        assert!(Zone::StarfallCrater.exits().is_empty());
        assert!(Zone::ALL.iter().all(|zone| zone.exits().iter().all(|exit| exit.to != Zone::StarfallCrater)));
        let map = Zone::StarfallCrater.map();
        assert!(!map.positions().any(|p| map.tile(p) == Tile::Road));
    }

    #[test]
    fn low_gravity_carries_you_two_tiles() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::StarfallCrater, Zone::StarfallCrater.waystone_arrival().0, &mut rng);
        world.roamers.clear();
        world.hero = Pos { x: 8, y: 5 };
        assert_eq!(world.tile(Pos { x: 9, y: 5 }), Tile::Starstone);
        world.step(Dir::Right, &mut rng);
        assert_eq!(world.hero, Pos { x: 10, y: 5 });
        // Against a wall, you only get the one tile.
        world.roamers.clear();
        // A fallen star-rock stands at (13, 2).
        world.hero = Pos { x: 13, y: 4 };
        world.step(Dir::Up, &mut rng);
        assert_eq!(world.hero, Pos { x: 13, y: 3 }, "the rock stops the hop");
    }

    #[test]
    fn highroost_is_a_safe_town_east_of_quillhaven() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::Quillhaven, Pos { x: 25, y: 9 }, &mut rng);
        assert!(matches!(world.step(Dir::Right, &mut rng), Event::Arrived(Zone::Highroost)));
        assert!(world.roamers.is_empty());
        assert_eq!(world.wilds(), None);

        let town = Zone::Highroost.map();
        for (door, building) in [(Tile::InnDoor, Building::Inn), (Tile::ShopDoor, Building::Shop), (Tile::LibraryDoor, Building::Library)] {
            let at = town.find(door).unwrap_or_else(|| panic!("Highroost has a {building:?}"));
            world.hero = at.step(Dir::Down);
            assert!(matches!(world.step(Dir::Up, &mut rng), Event::Enter(b) if b == building));
        }
    }

    #[test]
    fn a_hollow_stump_leads_down_to_glowcap_hollow_and_back() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::Darkwood, Pos { x: 0, y: 9 }, &mut rng);
        world.roamers.clear();
        world.hero = Pos { x: 6, y: 13 };
        assert_eq!(world.tile(Pos { x: 6, y: 12 }), Tile::Hollow);
        assert!(matches!(world.step(Dir::Up, &mut rng), Event::Arrived(Zone::GlowcapHollow)));
        assert_eq!(world.hero, Pos { x: 3, y: 4 });
        world.roamers.clear();
        assert!(matches!(world.step(Dir::Up, &mut rng), Event::Arrived(Zone::Darkwood)));
        assert_eq!(world.hero, Pos { x: 6, y: 13 });
    }

    #[test]
    fn every_portal_has_a_way_back() {
        for zone in Zone::ALL {
            for portal in zone.portals() {
                assert!(
                    matches!(zone.map().tile(portal.from), Tile::Hollow | Tile::StillPool),
                    "{} portal at {:?}",
                    zone.name(),
                    portal.from
                );
                assert!(portal.to.map().tile(portal.arrive).walkable(), "{} portal lands somewhere solid", zone.name());
                let back = portal.to.portals().iter().find(|p| p.to == zone).unwrap_or_else(|| panic!("no way back to {}", zone.name()));
                assert_eq!(back.from.distance(portal.arrive), 1, "the way back is right beside where you land");
            }
        }
    }

    #[test]
    fn in_the_dark_you_only_remember_what_was_lit() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.set_view((17.0, 11.0));
        world.enter(Zone::GlowcapHollow, Pos { x: 3, y: 4 }, &mut rng);
        let map = Zone::GlowcapHollow.map();
        let seen = |world: &World, pos: Pos| world.explored(Zone::GlowcapHollow)[map.index(pos)];
        assert!(seen(&world, Pos { x: 4, y: 4 }), "right beside the hero");
        assert!(!seen(&world, Pos { x: 11, y: 5 }), "eight tiles away, in the dark");
        assert!(seen(&world, Pos { x: 7, y: 3 }), "a glowcap on screen lights itself up");
        // Lit by the hero, fully; far off, not at all; next to a glowcap, brightly.
        assert_eq!(light_level(&[], Pos { x: 1, y: 1 }, (0.0, 0.0)), 1.0);
        assert_eq!(light_level(&[], Pos { x: 9, y: 9 }, (0.0, 0.0)), 0.0);
        assert!(light_level(&[Pos { x: 9, y: 8 }], Pos { x: 9, y: 9 }, (0.0, 0.0)) >= 0.9);
    }

    /// The hero alone on the mesa, standing at `at`, with the next step bringing a gust.
    fn on_the_mesa_before_a_gust(at: Pos) -> World {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::WindscourMesa, Pos { x: 12, y: 0 }, &mut rng);
        world.roamers.clear();
        world.hero = at;
        world.steps = GUST_STEPS - 1; // The next step is the sixth: a gust from the west.
        world
    }

    #[test]
    fn a_gust_shoves_you_downwind() {
        let mut rng = rand::rng();
        let mut world = on_the_mesa_before_a_gust(Pos { x: 14, y: 6 });
        assert_eq!(world.next_gust(), (1, Dir::Right));
        assert!(matches!(world.step(Dir::Down, &mut rng), Event::Gust(Dir::Right)));
        assert_eq!(world.hero, Pos { x: 15, y: 7 }, "a step down, then shoved a step east");
        // One gust in three blows down from the north: the gusts after 6, 12, 18, 24 and 30 steps
        // come from the west, the north, the west, the west, and the north.
        let winds: Vec<Dir> = (1..=5).map(|gust| World::wind_for(gust * GUST_STEPS)).collect();
        assert_eq!(winds, [Dir::Right, Dir::Down, Dir::Right, Dir::Right, Dir::Down]);
        assert_eq!(world.next_gust(), (GUST_STEPS, Dir::Down));
    }

    #[test]
    fn rock_on_your_upwind_side_shelters_you() {
        let mut rng = rand::rng();
        // The butte at (16..=18, 8..=9) shelters (19, 9) from a west wind.
        let mut world = on_the_mesa_before_a_gust(Pos { x: 19, y: 10 });
        assert_eq!(world.tile(Pos { x: 18, y: 9 }), Tile::Mountain);
        assert!(matches!(world.step(Dir::Up, &mut rng), Event::Moved));
        assert_eq!(world.hero, Pos { x: 19, y: 9 });
    }

    #[test]
    fn a_gust_can_throw_you_into_a_monster() {
        let mut rng = rand::rng();
        let mut world = on_the_mesa_before_a_gust(Pos { x: 14, y: 6 });
        let harpy = Monster::spawn(&["Harpy"], 0, &mut rng);
        world.roamers.push(test_roamer(0, Pos { x: 15, y: 7 }, harpy));
        assert!(matches!(world.step(Dir::Down, &mut rng), Event::Encounter { ambush: true, .. }));
    }

    #[test]
    fn the_still_pool_is_only_a_door_once_you_know_its_secret() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::Greenhollow, Pos { x: 10, y: 0 }, &mut rng);
        world.roamers.clear();
        world.hero = Pos { x: 9, y: 7 };
        assert_eq!(world.tile(Pos { x: 8, y: 7 }), Tile::StillPool);
        assert!(matches!(world.step(Dir::Left, &mut rng), Event::Blocked), "just a pond, for now");
        assert!(world.find_mirrormere());
        assert!(!world.find_mirrormere(), "only news the first time");
        assert!(matches!(world.step(Dir::Left, &mut rng), Event::Arrived(Zone::Mirrormere)));
        assert_eq!(world.hero, Pos { x: 2, y: 8 });
        world.roamers.clear();
        assert!(matches!(world.step(Dir::Left, &mut rng), Event::Arrived(Zone::Greenhollow)));
        assert_eq!(world.hero, Pos { x: 9, y: 7 });
        // The secret is kept in saves.
        assert!(World::from_save(&world.to_save(), &mut rng).mirrormere_found());
    }

    #[test]
    fn on_mirror_glass_left_and_right_swap() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::Mirrormere, Pos { x: 2, y: 8 }, &mut rng);
        world.roamers.clear();
        world.hero = Pos { x: 12, y: 8 };
        assert!(world.on_mirror());
        world.step(Dir::Left, &mut rng);
        assert_eq!(world.hero, Pos { x: 13, y: 8 }, "pressing left on mirror glass goes right");
        world.roamers.clear();
        world.step(Dir::Down, &mut rng);
        assert_eq!(world.hero, Pos { x: 13, y: 9 }, "up and down are unchanged");
    }

    #[test]
    fn a_pressure_plate_swaps_every_gate() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::Rustworks, Pos { x: 8, y: 0 }, &mut rng);
        world.roamers.clear();
        let (west_gate, east_gate) = (Pos { x: 11, y: 9 }, Pos { x: 21, y: 9 });
        assert_eq!((world.tile(west_gate), world.tile(east_gate)), (Tile::GateOpen, Tile::ShutBars), "as built");
        world.hero = Pos { x: 16, y: 3 };
        assert!(matches!(world.step(Dir::Down, &mut rng), Event::Plate));
        assert_eq!((world.tile(west_gate), world.tile(east_gate)), (Tile::ShutBars, Tile::GateShut), "swapped");
        // Standing on the plate does nothing more; stepping off and back on swaps them back.
        world.roamers.clear();
        world.step(Dir::Up, &mut rng);
        world.roamers.clear();
        assert!(matches!(world.step(Dir::Down, &mut rng), Event::Plate));
        assert!(!world.gates_swapped());
    }

    #[test]
    fn the_gates_can_never_lock_you_in() {
        // Every place the hero can get to, with the gates either way, has a way back to the waystone.
        let map = Zone::Rustworks.map();
        let open = |pos: Pos, swapped: bool| match map.tile(pos) {
            Tile::GateOpen => !swapped,
            Tile::GateShut => swapped,
            tile => tile.walkable(),
        };
        let moves = |(pos, swapped): (Pos, bool)| -> Vec<(Pos, bool)> {
            Dir::ALL
                .iter()
                .map(|&d| pos.step(d))
                .filter(|&to| open(to, swapped))
                .map(|to| (to, if map.tile(to) == Tile::Plate { !swapped } else { swapped }))
                .collect()
        };
        let (home, _) = Zone::Rustworks.waystone_arrival();
        let mut reached = HashSet::from([(home, false)]);
        let mut came_from: HashMap<(Pos, bool), Vec<(Pos, bool)>> = HashMap::new();
        let mut queue = VecDeque::from([(home, false)]);
        while let Some(state) = queue.pop_front() {
            for next in moves(state) {
                came_from.entry(next).or_default().push(state);
                if reached.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        let boss = Zone::Rustworks.boss().expect("a boss").pos;
        assert!(reached.iter().any(|&(pos, _)| pos.distance(boss) == 1), "the boss's hall can be reached");
        let mut can_return: HashSet<(Pos, bool)> = HashSet::from([(home, false), (home, true)]);
        let mut queue: VecDeque<(Pos, bool)> = can_return.iter().copied().collect();
        while let Some(state) = queue.pop_front() {
            for &prev in came_from.get(&state).into_iter().flatten() {
                if can_return.insert(prev) {
                    queue.push_back(prev);
                }
            }
        }
        for state in &reached {
            assert!(can_return.contains(state), "locked in at {state:?}");
        }
    }

    #[test]
    fn croakwater_is_a_safe_town_east_of_fenmire() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::FenmireMarsh, Pos { x: 33, y: 12 }, &mut rng);
        world.roamers.clear();
        assert!(matches!(world.step(Dir::Right, &mut rng), Event::Arrived(Zone::Croakwater)));
        assert!(world.roamers.is_empty());
        assert_eq!(world.wilds(), None);

        let town = Zone::Croakwater.map();
        let inn = town.find(Tile::InnDoor).expect("Croakwater has an inn");
        assert!(town.find(Tile::ShopDoor).is_some(), "Croakwater has a shop");
        world.hero = inn.step(Dir::Down);
        assert!(matches!(world.step(Dir::Up, &mut rng), Event::Enter(Building::Inn)));
        assert_ne!(Building::Inn.name(Zone::Croakwater), Building::Inn.name(Zone::Bramblewick));
    }

    #[test]
    fn villagers_take_turns_through_their_lines() {
        let mut world = World::new(&mut rand::rng());
        let (npc_pos, villager) = (world.npcs[0].pos, world.npcs[0].villager);
        world.hero = npc_pos.step(Dir::Left);
        // Walking into them just turns the hero to face them.
        assert!(matches!(world.step(Dir::Right, &mut rand::rng()), Event::Blocked));
        assert_eq!(world.facing, Dir::Right);
        let mut heard = Vec::new();
        for _ in 0..villager.lines().len() + 1 {
            match world.interact() {
                Event::Talk { speaker, line } => {
                    assert_eq!(speaker, Some(villager.name()));
                    heard.push(line);
                }
                _ => panic!("expected the villager to talk"),
            }
        }
        assert_ne!(heard[0], heard[1]);
        assert_eq!(heard[0], heard[heard.len() - 1]);
    }

    #[test]
    fn doors_lead_inside() {
        let mut world = World::new(&mut rand::rng());
        let inn = world.map().find(Tile::InnDoor).unwrap();
        world.hero = inn.step(Dir::Down);
        assert!(matches!(world.step(Dir::Up, &mut rand::rng()), Event::Enter(Building::Inn)));
        assert_eq!(world.hero, inn.step(Dir::Down));
        assert!(matches!(world.interact(), Event::Enter(Building::Inn)));
    }

    #[test]
    fn nothing_to_interact_with_in_open_ground() {
        let mut world = world_with_one_monster(Pos { x: 5, y: 3 }, Pos { x: 12, y: 5 });
        world.facing = Dir::Down;
        assert!(matches!(world.interact(), Event::Blocked));
    }

    #[test]
    fn walls_block_the_hero() {
        let mut world = world_with_one_monster(Pos { x: 1, y: 5 }, Pos { x: 12, y: 5 });
        // (0, 5) is a tree.
        assert!(matches!(world.step(Dir::Left, &mut rand::rng()), Event::Blocked));
        assert_eq!(world.hero, Pos { x: 1, y: 5 });
    }

    #[test]
    fn every_chest_and_shrine_is_reachable_and_blocks_nothing() {
        for zone in Zone::ALL {
            let map = zone.map();
            let chests = zone.chests();
            let shrines = zone.shrines();
            if zone.population() > 0 {
                assert!(!chests.is_empty(), "{} should have treasure chests", zone.name());
                assert!(!shrines.is_empty(), "{} should have a shrine", zone.name());
            }
            let boss = zone.boss().map(|b| b.pos);
            let mut features: HashSet<Pos> = HashSet::new();
            for &pos in chests {
                assert!(map.tile(pos).walkable() && map.tile(pos).wild(), "{} chest at {pos:?} isn't wild", zone.name());
                assert_ne!(Some(pos), boss, "{} chest overlaps boss", zone.name());
                assert!(features.insert(pos), "{} duplicate feature at {pos:?}", zone.name());
            }
            for shrine in shrines {
                let pos = shrine.pos;
                assert!(map.tile(pos).walkable() && map.tile(pos).wild(), "{} shrine at {pos:?} isn't wild", zone.name());
                assert_ne!(Some(pos), boss, "{} shrine overlaps boss", zone.name());
                assert!(features.insert(pos), "{} duplicate feature at {pos:?}", zone.name());
            }
            // With all chests, shrines, and the boss standing there, every other open tile is still reachable.
            let mut solid = features.clone();
            if let Some(b) = boss {
                solid.insert(b);
            }
            let (start, _) = zone.waystone_arrival();
            let mut seen = HashSet::from([start]);
            let mut queue = VecDeque::from([start]);
            while let Some(pos) = queue.pop_front() {
                for next in Dir::ALL.map(|dir| pos.step(dir)) {
                    if map.tile(next).walkable() && !solid.contains(&next) && seen.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
            for &pos in &features {
                assert!(Dir::ALL.iter().any(|&d| seen.contains(&pos.step(d))), "{} feature at {pos:?} cannot be reached", zone.name());
            }
            for pos in map.positions().filter(|&p| map.tile(p).walkable() && !solid.contains(&p)) {
                assert!(seen.contains(&pos), "{} feature blocks access to {pos:?}", zone.name());
            }
        }
    }

    #[test]
    fn chests_open_once_persist_in_saves_and_shrines_refresh_on_reentry() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.enter(Zone::Greenhollow, Pos { x: 10, y: 1 }, &mut rng);
        world.roamers.clear();

        // Open Greenhollow's NW chest at (2, 1).
        let chest = Zone::Greenhollow.chests()[0];
        world.hero = chest.step(Dir::Right);
        assert!(!world.chest_opened(chest));
        match world.step(Dir::Left, &mut rng) {
            Event::OpenChest { item, gold, .. } => {
                assert!(item.rarity() >= Rarity::Rare);
                assert!(gold >= 35);
            }
            _ => panic!("expected chest reward"),
        }
        assert!(world.chest_opened(chest));
        assert!(matches!(world.step(Dir::Left, &mut rng), Event::Talk { .. }), "re-opening reports empty");

        // Opened chest persists across save/load.
        let restored = World::from_save(&world.to_save(), &mut rng);
        assert!(restored.chest_opened(chest));

        // Activate Greenhollow's shrine at (2, 15).
        let shrine = Zone::Greenhollow.shrines()[0];
        world.hero = shrine.pos.step(Dir::Right);
        assert!(!world.shrine_used(shrine.pos));
        assert!(matches!(world.step(Dir::Left, &mut rng), Event::UseShrine(b) if b == shrine.blessing));
        assert!(world.shrine_used(shrine.pos));
        assert!(matches!(world.step(Dir::Left, &mut rng), Event::Talk { .. }), "already claimed this visit");

        // Re-entering the zone refreshes the shrine.
        world.enter(Zone::Bramblewick, Pos { x: 10, y: 17 }, &mut rng);
        world.enter(Zone::Greenhollow, Pos { x: 10, y: 0 }, &mut rng);
        assert!(!world.shrine_used(shrine.pos));
    }

    #[test]
    fn rare_elites_spawn_in_wild_zones_at_most_one_at_a_time() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        let mut saw_elite = false;
        for _ in 0..80 {
            world.enter(Zone::Greenhollow, Zone::Greenhollow.waystone_arrival().0, &mut rng);
            let elites = world.roamers.iter().filter(|r| r.monster.elite).count();
            assert!(elites <= 1, "at most one Elite roamer per zone");
            if elites == 1 {
                saw_elite = true;
            }
        }
        assert!(saw_elite, "expected at least one Rare Elite across 80 zone entries");
    }
}
