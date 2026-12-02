//! The overworld: a tile map the hero walks around, with monsters roaming each region.
//!
//! Every region has its own monsters and danger level. Monsters stay inside their home region,
//! wander around, and chase the hero when they get close. Walking into one (or getting caught)
//! starts a battle. Roads, bridges and camp belong to no region, so they're always safe.

use rand::Rng;

use crate::monster::Monster;

pub const WIDTH: usize = 44;
pub const HEIGHT: usize = 30;

/// Monsters within this many steps of the hero come after them.
const CHASE_RANGE: u32 = 4;
/// Chance an idle monster takes a random step.
const WANDER_CHANCE: f64 = 0.4;
/// Every this many hero steps, one region that's short of monsters gets a new one.
const RESPAWN_STEPS: u32 = 10;
/// New monsters appear at least this far from the hero.
const SPAWN_DISTANCE: u32 = 7;

/// `.` meadow, `,` flowers, `f` forest, `:` ruins, `c` caverns: where monsters roam.
/// `=` road, `H` bridge, `C` camp: safe ground.
/// `T` tree, `~` water, `^` mountain, `#` ruin wall: blocked.
#[rustfmt::skip]
const MAP: [&str; HEIGHT] = [
    "^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
    "^TT.T,..,...T.,....~~.TffffTTTfff^^^^^^^^^^^",
    "^TT..T..T.,........~~.ffTffTfTfff^^ccccc^c^^",
    "^T.,.,.....T.......~~.Tffffffffff^^c^ccccc^^",
    "^TT.......,T,...T..~~.ffffffffTff^^ccccccc^^",
    "^T................,~~.fffTffffffT^^cccc^cc^^",
    "^TT.....,.T.,,.....~~.fTffTfffTff^^ccccccc^^",
    "^TT.........,......~~.fTfTffffffT^^^^c^^^^^^",
    "^T...........,..T..~~.fff=TTfffff^^^^c^^^^^^",
    "^TT....,.....,..,..~~.fff=TfffffTffffffffTT^",
    "^T...........,......~~Tff=fffffTTfffffffTff^",
    "^TT,,........T....,.~~fff=TffffffffffTfTTfT^",
    "^TT.................~~fff=fffTfffffffffffff^",
    "^T.......C==========HH====fffffffTTfTfTfffT^",
    "^T.T...........,T...~~^^T=^T^^^^^^^TT^T^T^T^",
    "^TT..............,..~~ffT=fTfTffTfTfTTTTfTf^",
    "^TT....,.T..........~~.::=:::::::::::::::::^",
    "^T.............T.T..~~.::=:::::::::::::::::^",
    "^T..........,..T....~~.:#:###:###:###:####:^",
    "^T.........,,....,..~~.:#::::::::::::::::#:^",
    "^TT.....T.........,~~..:#::::::::::::::::#:^",
    "^T......T...T,.....~~..::::::##::::::::::::^",
    "^TT,~~~~.......,...~~..::::::::::::::::::::^",
    "^T..~~~~...........~~..:#:::::::::##:::::#:^",
    "^TT.~~~~...........~~..:#:::#::::::#:::::#:^",
    "^TT,,..........,...~~..:#::::::::::::::::#:^",
    "^TT..,...T......,..~~..:#:###:###:###:####:^",
    "^TT....,...,,,.....~~..::::::::::::::::::::^",
    "^T........,....,...~~..::::::::::::::::::::^",
    "^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Grass,
    Flowers,
    Forest,
    Ruins,
    Cave,
    Road,
    Bridge,
    Camp,
    Tree,
    Water,
    Mountain,
    Wall,
}

impl Tile {
    fn from_char(ch: char) -> Tile {
        match ch {
            '.' => Tile::Grass,
            ',' => Tile::Flowers,
            'f' => Tile::Forest,
            ':' => Tile::Ruins,
            'c' => Tile::Cave,
            '=' => Tile::Road,
            'H' => Tile::Bridge,
            'C' => Tile::Camp,
            'T' => Tile::Tree,
            '~' => Tile::Water,
            '#' => Tile::Wall,
            _ => Tile::Mountain,
        }
    }

    pub fn walkable(self) -> bool {
        !matches!(self, Tile::Tree | Tile::Water | Tile::Mountain | Tile::Wall)
    }

    /// The region whose monsters roam this tile. `None` for safe ground and obstacles.
    pub fn region(self) -> Option<Region> {
        match self {
            Tile::Grass | Tile::Flowers => Some(Region::Meadow),
            Tile::Forest => Some(Region::Forest),
            Tile::Ruins => Some(Region::Ruins),
            Tile::Cave => Some(Region::Caverns),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Meadow,
    Forest,
    Ruins,
    Caverns,
}

impl Region {
    pub const ALL: [Region; 4] = [Region::Meadow, Region::Forest, Region::Ruins, Region::Caverns];

    pub fn name(self) -> &'static str {
        match self {
            Region::Meadow => "Greenhollow Meadow",
            Region::Forest => "Darkwood",
            Region::Ruins => "Sunken Ruins",
            Region::Caverns => "Troll Caverns",
        }
    }

    /// Monsters here are 10% tougher per point.
    pub fn danger(self) -> u32 {
        match self {
            Region::Meadow => 0,
            Region::Forest => 2,
            Region::Ruins => 4,
            Region::Caverns => 7,
        }
    }

    pub fn danger_label(self) -> &'static str {
        match self {
            Region::Meadow => "Danger: low",
            Region::Forest => "Danger: moderate",
            Region::Ruins => "Danger: high",
            Region::Caverns => "Danger: deadly",
        }
    }

    /// Bestiary names of the monsters that live here.
    pub fn monsters(self) -> &'static [&'static str] {
        match self {
            Region::Meadow => &["Goblin", "Skeleton"],
            Region::Forest => &["Dire Wolf", "Goblin"],
            Region::Ruins => &["Skeleton", "Orc Brute"],
            Region::Caverns => &["Cave Troll", "Orc Brute"],
        }
    }

    /// How many monsters roam here at once.
    fn population(self) -> usize {
        match self {
            Region::Meadow => 5,
            Region::Forest => 6,
            Region::Ruins => 6,
            Region::Caverns => 3,
        }
    }
}

/// A monster out on the map.
pub struct Roamer {
    pub pos: Pos,
    pub home: Region,
    pub monster: Monster,
}

/// What happened when the hero tried to take a step.
pub enum Event {
    /// Something's in the way. No time passes.
    Blocked,
    Moved,
    ReachedCamp,
    /// A battle starts. `ambush` is true when the monster caught the hero, not the other way around.
    Encounter { monster: Monster, ambush: bool },
}

pub struct World {
    pub hero: Pos,
    pub roamers: Vec<Roamer>,
    steps: u32,
}

impl World {
    pub fn new(rng: &mut impl Rng) -> Self {
        let mut world = World { hero: World::camp(), roamers: Vec::new(), steps: 0 };
        for region in Region::ALL {
            for _ in 0..region.population() {
                world.spawn_in(region, rng);
            }
        }
        world
    }

    /// The tile at `pos`. Off the edge of the map counts as mountains.
    pub fn tile(pos: Pos) -> Tile {
        if pos.x < 0 || pos.y < 0 {
            return Tile::Mountain;
        }
        MAP.get(pos.y as usize)
            .and_then(|row| row.as_bytes().get(pos.x as usize))
            .map_or(Tile::Mountain, |&b| Tile::from_char(b as char))
    }

    pub fn camp() -> Pos {
        all_positions().find(|&pos| World::tile(pos) == Tile::Camp).expect("the map has a camp")
    }

    /// Name of the place the hero is standing.
    pub fn place_name(&self) -> &'static str {
        match World::tile(self.hero) {
            Tile::Camp => "Camp",
            Tile::Bridge => "Old Bridge",
            Tile::Road => "The Road",
            tile => tile.region().map_or("The Wilds", Region::name),
        }
    }

    pub fn region(&self) -> Option<Region> {
        World::tile(self.hero).region()
    }

    /// Moves the hero one step, then lets every monster move.
    pub fn step(&mut self, dir: Dir, rng: &mut impl Rng) -> Event {
        let target = self.hero.step(dir);
        if !World::tile(target).walkable() {
            return Event::Blocked;
        }
        if let Some(i) = self.roamer_at(target) {
            return Event::Encounter { monster: self.roamers.remove(i).monster, ambush: false };
        }

        self.hero = target;
        self.steps += 1;
        if World::tile(target) == Tile::Camp {
            return Event::ReachedCamp;
        }

        if self.steps.is_multiple_of(RESPAWN_STEPS) {
            self.respawn(rng);
        }
        match self.move_roamers(rng) {
            Some(i) => Event::Encounter { monster: self.roamers.remove(i).monster, ambush: true },
            None => Event::Moved,
        }
    }

    /// Each monster chases the hero if close, otherwise maybe wanders. Returns the index of a
    /// monster that caught the hero.
    fn move_roamers(&mut self, rng: &mut impl Rng) -> Option<usize> {
        for i in 0..self.roamers.len() {
            let Roamer { pos, home, .. } = self.roamers[i];
            let can_enter = |world: &World, to: Pos| World::tile(to).region() == Some(home) && world.roamer_at(to).is_none();

            let next = if pos.distance(self.hero) <= CHASE_RANGE {
                // Take whichever step gets closest, as long as it actually gets closer.
                let mut options: Vec<Pos> = Dir::ALL.map(|d| pos.step(d)).into_iter().filter(|&to| to.distance(self.hero) < pos.distance(self.hero)).collect();
                options.sort_by_key(|to| to.distance(self.hero));
                options.into_iter().find(|&to| to == self.hero || can_enter(self, to))
            } else if rng.random_bool(WANDER_CHANCE) {
                Some(pos.step(Dir::ALL[rng.random_range(0..4)])).filter(|&to| to != self.hero && can_enter(self, to))
            } else {
                None
            };

            match next {
                Some(to) if to == self.hero => return Some(i),
                Some(to) => self.roamers[i].pos = to,
                None => {}
            }
        }
        None
    }

    /// Tops up one region that's lost monsters.
    fn respawn(&mut self, rng: &mut impl Rng) {
        let short: Vec<Region> = Region::ALL
            .into_iter()
            .filter(|&r| self.roamers.iter().filter(|m| m.home == r).count() < r.population())
            .collect();
        if !short.is_empty() {
            self.spawn_in(short[rng.random_range(0..short.len())], rng);
        }
    }

    /// Adds a monster somewhere in `region`, out of the hero's sight. Does nothing if there's no room.
    fn spawn_in(&mut self, region: Region, rng: &mut impl Rng) {
        let spots: Vec<Pos> = all_positions()
            .filter(|&pos| World::tile(pos).region() == Some(region))
            .filter(|&pos| pos.distance(self.hero) >= SPAWN_DISTANCE && self.roamer_at(pos).is_none())
            .collect();
        if spots.is_empty() {
            return;
        }
        let pos = spots[rng.random_range(0..spots.len())];
        let monster = Monster::spawn(region.monsters(), region.danger(), rng);
        self.roamers.push(Roamer { pos, home: region, monster });
    }

    fn roamer_at(&self, pos: Pos) -> Option<usize> {
        self.roamers.iter().position(|m| m.pos == pos)
    }
}

fn all_positions() -> impl Iterator<Item = Pos> {
    (0..HEIGHT as i32).flat_map(|y| (0..WIDTH as i32).map(move |x| Pos { x, y }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashSet, VecDeque};

    #[test]
    fn map_rows_are_all_the_same_width() {
        for (y, row) in MAP.iter().enumerate() {
            assert_eq!(row.len(), WIDTH, "row {y}");
        }
    }

    #[test]
    fn every_open_tile_can_be_reached_from_camp() {
        let mut seen = HashSet::from([World::camp()]);
        let mut queue = VecDeque::from([World::camp()]);
        while let Some(pos) = queue.pop_front() {
            for dir in Dir::ALL {
                let next = pos.step(dir);
                if World::tile(next).walkable() && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        for pos in all_positions().filter(|&p| World::tile(p).walkable()) {
            assert!(seen.contains(&pos), "can't reach {pos:?} ({:?})", World::tile(pos));
        }
    }

    #[test]
    fn every_region_starts_with_monsters() {
        let world = World::new(&mut rand::rng());
        for region in Region::ALL {
            assert!(world.roamers.iter().any(|m| m.home == region), "no monsters in {}", region.name());
        }
        assert!(world.roamers.iter().all(|m| m.pos.distance(world.hero) >= SPAWN_DISTANCE));
    }

    /// The hero standing on `hero`, with one goblin at `monster`.
    fn world_with_one_monster(hero: Pos, monster: Pos) -> World {
        let goblin = Monster::spawn(&["Goblin"], 0, &mut rand::rng());
        let home = World::tile(monster).region().expect("monster spot is in a region");
        World { hero, roamers: vec![Roamer { pos: monster, home, monster: goblin }], steps: 1 }
    }

    #[test]
    fn walking_into_a_monster_starts_a_fight() {
        let mut world = world_with_one_monster(Pos { x: 5, y: 5 }, Pos { x: 6, y: 5 });
        assert!(matches!(world.step(Dir::Right, &mut rand::rng()), Event::Encounter { ambush: false, .. }));
        assert!(world.roamers.is_empty());
        assert_eq!(world.hero, Pos { x: 5, y: 5 });
    }

    #[test]
    fn nearby_monsters_chase_and_ambush() {
        let mut rng = rand::rng();
        // Open meadow: the hero steps right, next to the goblin, and it pounces on them.
        let mut world = world_with_one_monster(Pos { x: 3, y: 5 }, Pos { x: 5, y: 5 });
        assert!(matches!(world.step(Dir::Right, &mut rng), Event::Encounter { ambush: true, .. }));
    }

    #[test]
    fn monsters_never_leave_their_region() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        for _ in 0..300 {
            world.move_roamers(&mut rng);
            for m in &world.roamers {
                assert_eq!(World::tile(m.pos).region(), Some(m.home));
            }
        }
    }

    #[test]
    fn roads_and_camp_are_safe() {
        assert_eq!(World::tile(World::camp()).region(), None);
        assert!(all_positions().any(|p| World::tile(p) == Tile::Road));
        assert_eq!(Tile::Road.region(), None);
        assert_eq!(Tile::Bridge.region(), None);
    }

    #[test]
    fn walls_block_the_hero() {
        let mut world = world_with_one_monster(Pos { x: 2, y: 5 }, Pos { x: 10, y: 5 });
        // (1, 5) is a tree.
        assert!(matches!(world.step(Dir::Left, &mut rand::rng()), Event::Blocked));
        assert_eq!(world.hero, Pos { x: 2, y: 5 });
    }
}
